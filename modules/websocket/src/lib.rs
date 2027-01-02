//! Keeps a WebSocket open and logs messages both ways.
wit_bindgen::generate!({ path: "../../wit", world: "request-type" });

use reqzap::module::host::{emit, EntryKind, LiveConnection, LiveEvent};

struct WebSocket;

impl Guest for WebSocket {
    fn run(input: Vec<Field>, headers: Vec<Field>) -> Result<Option<Response>, String> {
        let value = |name: &str| input.iter().find(|f| f.name == name).map_or("", |f| f.value.as_str());
        let connection = LiveConnection::open(value("url"), &headers)?;
        emit(EntryKind::Info, "Connected");
        for text in messages(value("messages")) {
            say(&connection, &text);
        }
        loop {
            match connection.next() {
                LiveEvent::Outgoing(text) => say(&connection, &text),
                LiveEvent::Incoming(text) => emit(EntryKind::Received, &text),
                LiveEvent::Closed(reason) => {
                    emit(EntryKind::Info, &reason);
                    return Ok(None);
                }
            }
        }
    }
}

/// A failure is a line in the list. Returning it as an error would hide every earlier message.
fn say(connection: &LiveConnection, text: &str) {
    match connection.send(text) {
        Ok(()) => emit(EntryKind::Sent, text),
        Err(error) => emit(EntryKind::Info, &format!("This message couldn't be sent: {error}\n{text}")),
    }
}

/// The saved messages, which a line with only --- separates.
fn messages(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let parts = lines.split(|line| line.trim() == "---").map(|part| part.join("\n").trim().to_string());
    parts.filter(|message| !message.is_empty()).collect()
}

export!(WebSocket);
