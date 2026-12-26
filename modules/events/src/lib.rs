//! Listens to server-sent events and logs each one as it arrives.
wit_bindgen::generate!({ path: "../../wit", world: "request-type" });

use reqzap::module::host::{emit, EntryKind, HttpStream, StreamRequest};

struct Events;

impl Guest for Events {
    fn run(input: Vec<Field>, mut headers: Vec<Field>) -> Result<Option<Response>, String> {
        let url = input.iter().find(|f| f.name == "url").map_or("", |f| f.value.as_str());
        if !headers.iter().any(|h| h.name.eq_ignore_ascii_case("accept")) {
            headers.push(Field { name: "accept".into(), value: "text/event-stream".into() });
        }
        let stream = HttpStream::open(&StreamRequest {
            method: "GET".into(),
            url: url.into(),
            headers,
            body: vec![],
            http2: false,
        })?;
        let kind = stream.headers().into_iter().find(|h| h.name == "content-type").map_or(String::new(), |h| h.value);
        if stream.status() != 200 || !kind.to_ascii_lowercase().starts_with("text/event-stream") {
            // An ordinary answer, usually an error. Show it as one.
            let mut body = Vec::new();
            while let Some(piece) = stream.next()? {
                body.extend(piece);
                if body.len() > 5_000_000 {
                    break;
                }
            }
            return Ok(Some(Response {
                status: stream.status(),
                headers: stream.headers(),
                body: String::from_utf8_lossy(&body).into_owned(),
            }));
        }
        emit(EntryKind::Info, "Listening");
        let mut reader = Reader::default();
        while let Some(piece) = stream.next()? {
            for event in reader.push(&piece) {
                emit(EntryKind::Received, &event);
            }
        }
        emit(EntryKind::Info, "The server ended the stream");
        Ok(None)
    }
}

/// Collects bytes into events, following the rules browsers use.
#[derive(Default)]
struct Reader {
    line: Vec<u8>,
    after_return: bool,
    name: String,
    data: Vec<String>,
}

impl Reader {
    fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut events = Vec::new();
        for &byte in bytes {
            // Lines may end with \r, \n or both.
            let second_half = self.after_return && byte == b'\n';
            self.after_return = byte == b'\r';
            match byte {
                _ if second_half => {}
                b'\r' | b'\n' => {
                    let line = String::from_utf8_lossy(&std::mem::take(&mut self.line)).into_owned();
                    events.extend(self.take_line(line.trim_start_matches('\u{feff}')));
                }
                _ => self.line.push(byte),
            }
        }
        events
    }

    fn take_line(&mut self, line: &str) -> Option<String> {
        if line.is_empty() {
            let name = std::mem::take(&mut self.name);
            let data = std::mem::take(&mut self.data);
            return match (name.as_str(), data.is_empty()) {
                (_, true) => None,
                ("" | "message", _) => Some(data.join("\n")),
                _ => Some(format!("{name}\n{}", data.join("\n"))),
            };
        }
        let (field, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match field {
            "event" => self.name = value.into(),
            "data" => self.data.push(value.into()),
            _ => {}
        }
        None
    }
}

export!(Events);
