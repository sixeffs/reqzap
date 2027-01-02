//! Calls gRPC methods from pasted .proto files or the server's own description, with messages written as JSON.
wit_bindgen::generate!({ path: "../../wit", world: "request-type" });

mod protos;
mod reflection;

use prost::Message;
use prost_reflect::{DescriptorPool, DynamicMessage, MethodDescriptor, SerializeOptions};
use reqzap::module::host::{HttpStream, StreamRequest};

struct Grpc;

fn find_method(pool: &DescriptorPool, wanted: &str) -> Result<MethodDescriptor, String> {
    let all: Vec<_> = pool.services().flat_map(|s| s.methods().collect::<Vec<_>>()).collect();
    let path = |m: &MethodDescriptor| format!("{}/{}", m.parent_service().full_name(), m.name());
    let wanted = wanted.trim().trim_start_matches('/');
    let matches: Vec<_> = all.iter().filter(|m| path(m) == wanted || m.name() == wanted || m.full_name() == wanted).collect();
    match matches[..] {
        [one] => Ok(one.clone()),
        _ if all.is_empty() => Err("There are no services in the .proto files".into()),
        _ => {
            let names: Vec<_> = all.iter().map(path).collect();
            Err(format!("Enter one of these methods: {}", names.join(", ")))
        }
    }
}

fn decode(method: &MethodDescriptor, bytes: &[u8]) -> Result<serde_json::Value, String> {
    let message = DynamicMessage::decode(method.output(), bytes)
        .map_err(|e| format!("The answer doesn't match the .proto file: {e}"))?;
    let options = SerializeOptions::new().skip_default_fields(false);
    message.serialize_with_options(serde_json::value::Serializer, &options).map_err(|e| e.to_string())
}

fn status_name(code: &str) -> &str {
    let names = [
        "OK", "Cancelled", "Unknown", "Invalid argument", "Deadline exceeded", "Not found", "Already exists",
        "Permission denied", "Resource exhausted", "Failed precondition", "Aborted", "Out of range", "Unimplemented",
        "Internal", "Unavailable", "Data loss", "Unauthenticated",
    ];
    code.parse::<usize>().ok().and_then(|n| names.get(n)).copied().unwrap_or(code)
}

/// gRPC sends error text with special characters written as %XX.
fn unescape(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What a server sent back for one call.
struct Call {
    status: u16,
    headers: Vec<Field>,
    /// What arrived, also when the call ended badly.
    answers: Vec<Vec<u8>>,
    end: Result<(), Failure>,
}

struct Failure {
    /// Empty when the problem didn't come from the server as a gRPC status.
    code: String,
    text: String,
}

fn failure(text: impl Into<String>) -> Failure {
    Failure { code: String::new(), text: text.into() }
}

/// Sends all messages at once, and then reads every answer.
fn call(address: &str, path: &str, headers: &[Field], messages: &[Vec<u8>]) -> Result<Call, String> {
    let mut body = Vec::new();
    for message in messages {
        body.push(0);
        body.extend((message.len() as u32).to_be_bytes());
        body.extend(message);
    }
    let mut headers = headers.to_vec();
    for (name, value) in [("content-type", "application/grpc"), ("te", "trailers")] {
        headers.retain(|h| !h.name.eq_ignore_ascii_case(name));
        headers.push(Field { name: name.into(), value: value.into() });
    }
    let stream = HttpStream::open(&StreamRequest {
        method: "POST".into(),
        url: format!("{}/{path}", address.trim().trim_end_matches('/')),
        headers,
        body,
        http2: true,
    })?;
    let mut answers = Vec::new();
    let read = read_answers(&stream, &mut answers);
    let mut headers = stream.headers();
    headers.extend(stream.trailers());
    let end = read.map_err(failure).and_then(|()| check_status(stream.status(), &headers));
    Ok(Call { status: stream.status(), headers, answers, end })
}

fn read_answers(stream: &HttpStream, answers: &mut Vec<Vec<u8>>) -> Result<(), String> {
    let mut waiting = Vec::new();
    while let Some(piece) = stream.next()? {
        // Another kind of server may send a page here. Its HTTP status says enough.
        if stream.status() != 200 {
            continue;
        }
        waiting.extend(piece);
        while let Some(head) = waiting.get(..5) {
            let length = u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize;
            if head[0] != 0 {
                return Err("The server compressed its answer, which isn't supported yet".into());
            }
            let Some(message) = waiting.get(5..5 + length) else { break };
            answers.push(message.to_vec());
            waiting.drain(..5 + length);
        }
    }
    Ok(())
}

fn check_status(http: u16, headers: &[Field]) -> Result<(), Failure> {
    let find = |name: &str| headers.iter().rev().find(|h| h.name == name).map(|h| h.value.as_str());
    match find("grpc-status") {
        Some("0") => Ok(()),
        Some(code) => {
            let detail = unescape(find("grpc-message").unwrap_or_default());
            let text = format!("{}: {detail}", status_name(code)).trim_end_matches(": ").into();
            Err(Failure { code: code.into(), text })
        }
        None if http != 200 => Err(failure(format!("The server answered with HTTP {http} instead of gRPC"))),
        None => Err(failure("The server closed the call without a gRPC status")),
    }
}

/// Turns the written JSON into messages. A method that takes a stream gets one for each item of a list.
fn encode(method: &MethodDescriptor, json: &str) -> Result<Vec<Vec<u8>>, String> {
    let name = method.input().name().to_string();
    let json = if json.trim().is_empty() { "{}" } else { json };
    if method.is_client_streaming() && json.trim_start().starts_with('[') {
        let list: Vec<serde_json::Value> =
            serde_json::from_str(json).map_err(|e| format!("The list of messages isn't valid JSON: {e}"))?;
        let pack = |(i, item)| match DynamicMessage::deserialize(method.input(), item) {
            Ok(message) => Ok(message.encode_to_vec()),
            Err(e) => Err(format!("Message {} doesn't match {name}: {e}", i + 1)),
        };
        return list.into_iter().enumerate().map(pack).collect();
    }
    let mut reader = serde_json::Deserializer::from_str(json);
    let message = DynamicMessage::deserialize(method.input(), &mut reader)
        .and_then(|m| reader.end().map(|_| m))
        .map_err(|e| format!("The message doesn't match {name}: {e}"))?;
    Ok(vec![message.encode_to_vec()])
}

impl Guest for Grpc {
    fn run(input: Vec<Field>, headers: Vec<Field>) -> Result<Option<Response>, String> {
        let value = |name: &str| input.iter().find(|f| f.name == name).map_or("", |f| f.value.as_str());
        let (address, wanted) = (value("url"), value("method"));
        let pool = if value("proto").trim().is_empty() {
            reflection::ask(address, &headers, wanted)?
        } else {
            protos::read(value("proto"))?
        };
        let method = find_method(&pool, wanted)?;
        let messages = encode(&method, value("message"))?;
        let path = format!("{}/{}", method.parent_service().full_name(), method.name());
        let call = call(address, &path, &headers, &messages)?;

        let mut end = call.end.map_err(|f| f.text);
        let mut answers = Vec::new();
        for bytes in &call.answers {
            match decode(&method, bytes) {
                Ok(answer) => answers.push(answer),
                Err(problem) => {
                    end = Err(problem);
                    break;
                }
            }
        }
        let body = match end {
            Ok(()) if method.is_server_streaming() => serde_json::Value::Array(answers).to_string(),
            Ok(()) => answers.into_iter().next().ok_or("The server sent no message")?.to_string(),
            // What did arrive is worth seeing, so the problem stands above it.
            Err(problem) if method.is_server_streaming() && !answers.is_empty() => {
                format!("{{\"error\":{},\"answers\":{}}}", serde_json::json!(problem), serde_json::Value::Array(answers))
            }
            Err(problem) => return Err(problem),
        };
        Ok(Some(Response { status: call.status, headers: call.headers, body }))
    }
}

export!(Grpc);
