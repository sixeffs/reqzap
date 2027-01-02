//! Sends GraphQL queries over HTTP.
wit_bindgen::generate!({ path: "../../wit", world: "request-type" });

use reqzap::module::host;
use reqzap::module::types::Request;

struct GraphQl;

fn value<'a>(input: &'a [Field], name: &str) -> &'a str {
    input.iter().find(|f| f.name == name).map_or("", |f| f.value.as_str())
}

impl Guest for GraphQl {
    fn run(input: Vec<Field>, mut headers: Vec<Field>) -> Result<Option<Response>, String> {
        let variables = match value(&input, "variables").trim() {
            "" => serde_json::json!({}),
            text => serde_json::from_str(text).map_err(|e| format!("Variables are not valid JSON: {e}"))?,
        };
        let mut body = serde_json::json!({ "query": value(&input, "query"), "variables": variables });
        // Needed only when the text holds several operations.
        let operation = value(&input, "operation").trim();
        if !operation.is_empty() {
            body["operationName"] = operation.into();
        }
        if !headers.iter().any(|h| h.name.eq_ignore_ascii_case("content-type")) {
            headers.push(Field { name: "content-type".into(), value: "application/json".into() });
        }
        host::http_send(&Request {
            method: "POST".into(),
            url: value(&input, "url").into(),
            headers,
            body: Some(body.to_string()),
        })
        .map(Some)
    }
}

export!(GraphQl);
