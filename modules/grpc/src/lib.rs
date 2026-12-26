//! Calls gRPC methods from a pasted .proto file, with messages written as JSON.
wit_bindgen::generate!({ path: "../../wit", world: "request-type" });

use prost::Message;
use prost_reflect::{DescriptorPool, DynamicMessage, MethodDescriptor, SerializeOptions};
use protox::file::{ChainFileResolver, File, FileResolver, GoogleFileResolver};
use reqzap::module::host::{HttpStream, StreamRequest};

struct Grpc;

const FILE: &str = "pasted.proto";

/// Serves the pasted text as a file, since a module has no real ones.
struct Pasted(String);

impl FileResolver for Pasted {
    fn open_file(&self, name: &str) -> Result<File, protox::Error> {
        if name == FILE {
            File::from_source(name, &self.0)
        } else {
            Err(protox::Error::file_not_found(name))
        }
    }
}

fn read_proto(text: &str) -> Result<DescriptorPool, String> {
    if text.trim().is_empty() {
        return Err("Paste the service's .proto file first".into());
    }
    let mut files = ChainFileResolver::new();
    files.add(Pasted(text.into()));
    files.add(GoogleFileResolver::new());
    let mut compiler = protox::Compiler::with_file_resolver(files);
    compiler.include_imports(true).open_file(FILE).map_err(|e| format!("The .proto file has a problem: {e}"))?;
    Ok(compiler.descriptor_pool())
}

fn find_method(pool: &DescriptorPool, wanted: &str) -> Result<MethodDescriptor, String> {
    let all: Vec<_> = pool.services().flat_map(|s| s.methods().collect::<Vec<_>>()).collect();
    let path = |m: &MethodDescriptor| format!("{}/{}", m.parent_service().full_name(), m.name());
    let wanted = wanted.trim().trim_start_matches('/');
    let matches: Vec<_> = all.iter().filter(|m| path(m) == wanted || m.name() == wanted || m.full_name() == wanted).collect();
    match matches[..] {
        [one] => Ok(one.clone()),
        _ if all.is_empty() => Err("The .proto file has no services".into()),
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

impl Guest for Grpc {
    fn run(input: Vec<Field>, mut headers: Vec<Field>) -> Result<Option<Response>, String> {
        let value = |name: &str| input.iter().find(|f| f.name == name).map_or("", |f| f.value.as_str());
        let method = find_method(&read_proto(value("proto"))?, value("method"))?;
        if method.is_client_streaming() {
            return Err("Methods that take a stream of messages aren't supported yet".into());
        }

        let json = if value("message").trim().is_empty() { "{}" } else { value("message") };
        let mut reader = serde_json::Deserializer::from_str(json);
        let message = DynamicMessage::deserialize(method.input(), &mut reader)
            .and_then(|m| reader.end().map(|_| m))
            .map_err(|e| format!("The message doesn't match {}: {e}", method.input().name()))?;

        let packed = message.encode_to_vec();
        let mut body = vec![0];
        body.extend((packed.len() as u32).to_be_bytes());
        body.extend(packed);
        for (name, value) in [("content-type", "application/grpc"), ("te", "trailers")] {
            headers.retain(|h| !h.name.eq_ignore_ascii_case(name));
            headers.push(Field { name: name.into(), value: value.into() });
        }
        let stream = HttpStream::open(&StreamRequest {
            method: "POST".into(),
            url: format!(
                "{}/{}/{}",
                value("url").trim().trim_end_matches('/'),
                method.parent_service().full_name(),
                method.name()
            ),
            headers,
            body,
            http2: true,
        })?;

        let mut waiting = Vec::new();
        let mut answers = Vec::new();
        while let Some(piece) = stream.next()? {
            waiting.extend(piece);
            while let Some(head) = waiting.get(..5) {
                let length = u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize;
                if head[0] != 0 {
                    return Err("The server compressed its answer, which isn't supported yet".into());
                }
                let Some(message) = waiting.get(5..5 + length) else { break };
                answers.push(decode(&method, message)?);
                waiting.drain(..5 + length);
            }
        }

        let mut headers = stream.headers();
        headers.extend(stream.trailers());
        let find = |name: &str| headers.iter().rev().find(|h| h.name == name).map(|h| h.value.as_str());
        match find("grpc-status") {
            Some("0") => {}
            Some(code) => {
                let detail = unescape(find("grpc-message").unwrap_or_default());
                return Err(format!("{}: {detail}", status_name(code)).trim_end_matches(": ").into());
            }
            None if stream.status() != 200 => {
                return Err(format!("The server answered with HTTP {} instead of gRPC", stream.status()));
            }
            None => return Err("The server closed the call without a gRPC status".into()),
        }
        let body = if method.is_server_streaming() {
            serde_json::Value::Array(answers)
        } else {
            answers.into_iter().next().ok_or("The server sent no message")?
        };
        Ok(Some(Response { status: stream.status(), headers, body: body.to_string() }))
    }
}

export!(Grpc);
