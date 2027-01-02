//! Sends SOAP 1.1 and 1.2 messages.
wit_bindgen::generate!({ path: "../../wit", world: "request-type" });

use reqzap::module::host;
use reqzap::module::types::Request;

struct Soap;

const SOAP_12: &str = "http://www.w3.org/2003/05/soap-envelope";

fn value<'a>(input: &'a [Field], name: &str) -> &'a str {
    input.iter().find(|f| f.name == name).map_or("", |f| f.value.trim())
}

fn after_declaration(message: &str) -> &str {
    let text = message.trim_start_matches('\u{feff}').trim_start();
    match text.strip_prefix("<?xml ").and_then(|rest| rest.split_once("?>")) {
        Some((_, rest)) => rest.trim_start(),
        None => text,
    }
}

/// What stands between < and > of the first element, after any declaration and comments.
fn root_tag(message: &str) -> &str {
    let mut text = after_declaration(message);
    loop {
        let end = if text.starts_with("<!--") {
            "-->"
        } else if text.starts_with("<?") {
            "?>"
        } else {
            break;
        };
        text = text.split_once(end).map_or("", |(_, rest)| rest.trim_start());
    }
    text.strip_prefix('<').and_then(|rest| rest.split('>').next()).unwrap_or_default()
}

impl Guest for Soap {
    fn run(input: Vec<Field>, mut headers: Vec<Field>) -> Result<Option<Response>, String> {
        let message = value(&input, "message");
        if message.is_empty() {
            return Err("Write the message first".into());
        }
        let root = root_tag(message);
        let name = root.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or_default();
        let complete = name.rsplit(':').next() == Some("Envelope");
        // A bare body is wrapped, so people can paste only the part that matters.
        let envelope = if complete {
            message.to_string()
        } else {
            // Only the very start of a document may hold an XML declaration.
            let message = after_declaration(message);
            format!(
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<soap:Envelope xmlns:soap=\"http://schemas.xmlsoap.org/soap/envelope/\">\n<soap:Body>\n{message}\n</soap:Body>\n</soap:Envelope>"
            )
        };
        let action = value(&input, "action").replace(['"', '\r', '\n'], "");
        let mut add = |name: &str, value: String| {
            if !headers.iter().any(|h| h.name.eq_ignore_ascii_case(name)) {
                headers.push(Field { name: name.into(), value });
            }
        };
        if complete && root.contains(SOAP_12) {
            let action = if action.is_empty() { String::new() } else { format!("; action=\"{action}\"") };
            add("content-type", format!("application/soap+xml; charset=utf-8{action}"));
        } else {
            add("content-type", "text/xml; charset=utf-8".into());
            add("soapaction", format!("\"{action}\""));
        }
        host::http_send(&Request {
            method: "POST".into(),
            url: value(&input, "url").into(),
            headers,
            body: Some(envelope),
        })
        .map(Some)
    }
}

export!(Soap);
