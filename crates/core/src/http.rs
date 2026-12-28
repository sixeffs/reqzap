//! Plain HTTP requests, the one request type built into the app.

use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use base64::Engine as _;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};

/// Bodies above this size are cut off so one huge download can't freeze the app.
pub const MAX_BODY: usize = 20 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Request {
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: Vec<Field>,
    #[serde(default)]
    pub body: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Response {
    pub status: u16,
    pub status_text: String,
    pub headers: Vec<Field>,
    pub body: String,
    /// "text", or "base64" when the body isn't readable text.
    pub encoding: &'static str,
    pub size: usize,
    pub truncated: bool,
    /// Milliseconds until the first byte of the answer.
    pub wait_ms: f64,
    /// Milliseconds spent downloading the body.
    pub download_ms: f64,
}

pub use reqwest::Client;

pub fn client() -> Result<reqwest::Client> {
    client_with(reqwest::redirect::Policy::limited(10))
}

pub fn client_with(redirects: reqwest::redirect::Policy) -> Result<reqwest::Client> {
    Ok(builder(redirects).timeout(Duration::from_secs(120)).build()?)
}

/// For answers that may stay open for hours, so there is no overall time limit.
pub fn stream_client(redirects: reqwest::redirect::Policy, http2: bool) -> Result<reqwest::Client> {
    let builder = builder(redirects);
    Ok(if http2 { builder.http2_prior_knowledge() } else { builder }.build()?)
}

fn builder(redirects: reqwest::redirect::Policy) -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .user_agent(concat!("Reqzap/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .redirect(redirects)
}

/// Error text with its causes, since reqwest hides the useful part underneath.
pub fn explain(error: &(dyn std::error::Error + 'static)) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        let cause_text = cause.to_string();
        if !text.contains(&cause_text) {
            text.push_str(": ");
            text.push_str(&cause_text);
        }
        source = cause.source();
    }
    text
}

pub async fn send(client: &reqwest::Client, request: Request) -> Result<Response> {
    let method = reqwest::Method::from_bytes(request.method.trim().as_bytes()).context("That method isn't valid")?;
    let url = url::Url::parse(request.url.trim()).context("Enter a full address, such as https://api.example.com")?;
    if !matches!(url.scheme(), "http" | "https") {
        bail!("Only http and https addresses work here");
    }
    let mut builder = with_headers(client.request(method, url), &request.headers);
    if let Some(body) = request.body.filter(|b| !b.is_empty()) {
        builder = builder.body(body);
    }

    let started = Instant::now();
    let reply = builder.send().await.map_err(|e| anyhow::anyhow!(explain(&e)))?;
    let wait_ms = started.elapsed().as_secs_f64() * 1000.0;

    let status = reply.status();
    let headers = fields(reply.headers());
    let (bytes, truncated) = read_limited(reply, MAX_BODY).await?;
    let download_ms = started.elapsed().as_secs_f64() * 1000.0 - wait_ms;

    let size = bytes.len();
    let (body, encoding) = into_text(bytes, truncated);
    Ok(Response {
        status: status.as_u16(),
        status_text: status.canonical_reason().unwrap_or("").to_string(),
        headers,
        body,
        encoding,
        size,
        truncated,
        wait_ms,
        download_ms,
    })
}

pub fn with_headers(mut builder: reqwest::RequestBuilder, headers: &[Field]) -> reqwest::RequestBuilder {
    for header in headers.iter().filter(|h| !h.name.trim().is_empty()) {
        builder = builder.header(header.name.trim(), &header.value);
    }
    builder
}

pub fn fields(headers: &reqwest::header::HeaderMap) -> Vec<Field> {
    headers
        .iter()
        .map(|(name, value)| Field {
            name: name.to_string(),
            value: String::from_utf8_lossy(value.as_bytes()).into_owned(),
        })
        .collect()
}

/// Reads at most `limit` bytes. The flag says whether anything was left out.
pub async fn read_limited(reply: reqwest::Response, limit: usize) -> Result<(Vec<u8>, bool)> {
    let mut bytes = Vec::new();
    let mut stream = reply.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| anyhow::anyhow!(explain(&e)))?;
        let room = limit - bytes.len();
        if chunk.len() > room {
            bytes.extend_from_slice(&chunk[..room]);
            return Ok((bytes, true));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok((bytes, false))
}

fn into_text(bytes: Vec<u8>, truncated: bool) -> (String, &'static str) {
    match String::from_utf8(bytes) {
        Ok(text) => (text, "text"),
        // A cut can land inside a multi-byte character; that is still text.
        Err(e) if truncated && e.utf8_error().error_len().is_none() => {
            (String::from_utf8_lossy(e.as_bytes()).into_owned(), "text")
        }
        Err(e) => (base64::engine::general_purpose::STANDARD.encode(e.as_bytes()), "base64"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window recognizes these parts of an error (ui/src/problems.ts) to explain it in plain words.
    #[tokio::test]
    async fn errors_keep_the_words_the_window_looks_for() {
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let get = async |url: &str| {
            let request = Request { method: "GET".into(), url: url.into(), headers: vec![], body: None };
            send(&client, request).await.unwrap_err().to_string()
        };
        let lookup = get("https://no-such-host.invalid/").await;
        assert!(lookup.contains("for url (https://no-such-host.invalid/)") && lookup.contains("dns error"), "{lookup}");

        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let refused = get(&format!("http://{free}/")).await;
        assert!(["os error 111", "os error 61", "os error 10061"].iter().any(|e| refused.contains(e)), "{refused}");
    }
}
