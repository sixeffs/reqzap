//! Shared by the tests. Not every test file uses every helper.
#![allow(dead_code)]

use std::path::PathBuf;

use reqzap_core::host::{Entry, Host, ModuleResponse, Run};
use reqzap_core::http::Field;
use reqzap_core::modules::Permission;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

pub fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn wasm(name: &str) -> Vec<u8> {
    let path = repo().join(format!("modules/target/wasm32-wasip2/release/reqzap_{name}.wasm"));
    std::fs::read(path).expect("build the modules first")
}

pub fn field(name: &str, value: &str) -> Field {
    Field { name: name.into(), value: value.into() }
}

/// The version in the module's own manifest.
pub fn version(name: &str) -> String {
    let manifest = std::fs::read(repo().join(format!("modules/{name}/module.json"))).unwrap();
    serde_json::from_slice::<serde_json::Value>(&manifest).unwrap()["version"].as_str().unwrap().into()
}

/// The module's own manifest and code, packed the way people download it.
pub fn package(name: &str) -> Vec<u8> {
    let manifest = std::fs::read(repo().join(format!("modules/{name}/module.json"))).unwrap();
    pack(&manifest, &wasm(&name.replace('-', "_")))
}

pub fn pack(manifest: &[u8], wasm: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, content) in [("module.json", manifest), ("module.wasm", wasm)] {
        archive.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        archive.write_all(content).unwrap();
    }
    archive.finish().unwrap().into_inner()
}

/// A tiny HTTP server that answers every request the same way.
/// It reports each request it receives.
pub async fn serve(status: &'static str, headers: String, body: Vec<u8>) -> (String, mpsc::UnboundedReceiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (seen, requests) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let n = stream.read(&mut buffer).await.unwrap_or(0);
                request.extend_from_slice(&buffer[..n]);
                let text = String::from_utf8_lossy(&request).to_ascii_lowercase();
                let complete = text.split_once("\r\n\r\n").is_some_and(|(head, rest)| {
                    let length = head.lines().find_map(|l| l.strip_prefix("content-length: ")?.trim().parse().ok());
                    rest.len() >= length.unwrap_or(0)
                });
                if n == 0 || complete {
                    break;
                }
            }
            let _ = seen.send(String::from_utf8_lossy(&request).into_owned());
            let head = format!(
                "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n{headers}\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(&body).await;
        }
    });
    (address, requests)
}

/// A tiny file server. Every other path answers 404.
pub async fn serve_files(files: Vec<(&'static str, Vec<u8>)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = stream.read(&mut buffer).await.unwrap_or(0);
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..n]);
            }
            let request = String::from_utf8_lossy(&request).into_owned();
            let path = request.split(' ').nth(1).unwrap_or_default().trim_start_matches('/');
            let found = files.iter().find(|(name, _)| *name == path).map(|(_, content)| content.as_slice());
            let status = if found.is_some() { "200 OK" } else { "404 Not Found" };
            let body = found.unwrap_or_default();
            let head = format!("HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(body).await;
        }
    });
    address
}

/// Runs a module to its end, and also gives the lines of its list as "kind text".
pub async fn watch(
    name: &str,
    url: &str,
    mut input: Vec<Field>,
    headers: Vec<Field>,
) -> (anyhow::Result<Option<ModuleResponse>>, Vec<String>) {
    input.push(field("url", url));
    let (entries, mut log) = mpsc::unbounded_channel::<Entry>();
    let (_out, outgoing) = mpsc::unbounded_channel();
    let run = Run { permissions: vec![Permission::EnteredAddress], url: url.into(), input, headers, entries, outgoing };
    let done = Host::new().unwrap().run(&wasm(name), run).await;
    let mut lines = Vec::new();
    while let Ok(entry) = log.try_recv() {
        lines.push(format!("{} {}", entry.kind, entry.text));
    }
    (done, lines)
}

pub async fn run(
    name: &str,
    permissions: Vec<Permission>,
    url: &str,
    mut input: Vec<Field>,
) -> anyhow::Result<Option<ModuleResponse>> {
    input.push(field("url", url));
    let (entries, _log) = mpsc::unbounded_channel();
    let (_out, outgoing) = mpsc::unbounded_channel();
    Host::new()?
        .run(&wasm(name), Run { permissions, url: url.into(), input, headers: vec![], entries, outgoing })
        .await
}
