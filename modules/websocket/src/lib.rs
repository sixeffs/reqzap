//! Keeps a WebSocket open and logs messages both ways.
wit_bindgen::generate!({ path: "../../wit", world: "request-type" });

use reqzap::module::host::{emit, EntryKind, LiveConnection, LiveEvent};

struct WebSocket;

impl Guest for WebSocket {
    fn run(input: Vec<Field>, headers: Vec<Field>) -> Result<Option<Response>, String> {
        let url = input.iter().find(|f| f.name == "url").map_or("", |f| f.value.as_str());
        let connection = LiveConnection::open(url, &headers)?;
        emit(EntryKind::Info, "Connected");
        loop {
            match connection.next() {
                LiveEvent::Outgoing(text) => {
                    connection.send(&text)?;
                    emit(EntryKind::Sent, &text);
                }
                LiveEvent::Incoming(text) => emit(EntryKind::Received, &text),
                LiveEvent::Closed(reason) => {
                    emit(EntryKind::Info, &reason);
                    return Ok(None);
                }
            }
        }
    }
}

export!(WebSocket);
