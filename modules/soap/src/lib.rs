//! Sends SOAP 1.1 and 1.2 messages.
wit_bindgen::generate!({ path: "../../wit", world: "request-type" });

use reqzap::module::host;
use reqzap::module::types::Request;

struct Soap;

const SOAP_12: &str = "http://www.w3.org/2003/05/soap-envelope";

fn value<'a>(input: &'a [Field], name: &str) -> &'a str {
    input.iter().find(|f| f.name == name).map_or("", |f| f.value.trim())
}

impl Guest for Soap {
    fn run(input: Vec<Field>, mut headers: Vec<Field>) -> Result<Option<Response>, String> {
        let message = value(&input, "message");
        if message.is_empty() {
            return Err("Write the message first".into());
        }
        // A bare body is wrapped, so people can paste only the part that matters.
        let envelope = if message.contains("Envelope") {
            message.to_string()
        } else {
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
        if envelope.contains(SOAP_12) {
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
