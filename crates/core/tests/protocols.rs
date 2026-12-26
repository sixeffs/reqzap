//! Runs the protocol modules against small local servers.

mod common;

use std::time::Duration;

use common::*;
use reqzap_core::host::{Entry, Host, Run};
use reqzap_core::modules::Permission::EnteredAddress;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

#[tokio::test]
async fn events_arrive_one_by_one_while_the_stream_is_open() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/feed", listener.local_addr().unwrap());
    let (go, mut wait) = mpsc::unbounded_channel::<()>();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = [0; 2048];
        let n = stream.read(&mut request).await.unwrap();
        assert!(String::from_utf8_lossy(&request[..n]).contains("accept: text/event-stream"));
        let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream; charset=utf-8\r\nconnection: close\r\n\r\n";
        stream.write_all(head.as_bytes()).await.unwrap();
        stream.write_all(b": a comment\n\ndata: first\n\n").await.unwrap();
        wait.recv().await;
        // Two lines, Windows line ends, and a character cut in half between pieces.
        stream.write_all(b"event: price\r\nid: 7\r\ndata: 5 \xe2\x82").await.unwrap();
        stream.flush().await.unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        stream.write_all(b"\xac\r\ndata:more\r\n\r\ndata: unfinished").await.unwrap();
    });
    let (entries, mut log) = mpsc::unbounded_channel::<Entry>();
    let run = Run {
        permissions: vec![EnteredAddress],
        input: vec![field("url", &url)],
        url,
        headers: vec![],
        entries,
        outgoing: mpsc::unbounded_channel().1,
    };
    let task = tokio::spawn(async move { Host::new().unwrap().run(&wasm("events"), run).await });
    let mut next = async || {
        let entry = tokio::time::timeout(Duration::from_secs(10), log.recv()).await.unwrap().unwrap();
        (entry.kind, entry.text)
    };
    assert_eq!(next().await, ("info", "Listening".into()));
    // The server is still holding the connection open here.
    assert_eq!(next().await, ("received", "first".into()));
    go.send(()).unwrap();
    assert_eq!(next().await, ("received", "price\n5 €\nmore".into()));
    assert_eq!(next().await, ("info", "The server ended the stream".into()));
    assert!(task.await.unwrap().unwrap().is_none());
}

#[tokio::test]
async fn events_module_shows_ordinary_answers() {
    let (url, _r) = serve("401 Unauthorized", "content-type: application/json\r\n".into(), b"{\"no\":1}".to_vec()).await;
    let reply = run("events", vec![EnteredAddress], &url, vec![]).await.unwrap().unwrap();
    assert_eq!((reply.status, reply.body.as_str()), (401, "{\"no\":1}"));
}

#[tokio::test]
async fn soap_picks_the_right_headers_for_each_version() {
    let (url, mut requests) = serve("200 OK", String::new(), b"<ok/>".to_vec()).await;
    let mut send = async |message: &str| {
        let input = vec![field("action", "urn:Add"), field("message", message)];
        run("soap", vec![EnteredAddress], &url, input).await.unwrap();
        requests.recv().await.unwrap()
    };
    let old = send("<Add><a>1</a></Add>").await;
    assert!(old.contains("soapaction: \"urn:Add\"") && old.contains("content-type: text/xml"), "{old}");
    assert!(old.contains("<soap:Body>\n<Add><a>1</a></Add>\n</soap:Body>"), "{old}");
    let new = send("<e:Envelope xmlns:e=\"http://www.w3.org/2003/05/soap-envelope\"/>").await;
    assert!(new.contains("content-type: application/soap+xml; charset=utf-8; action=\"urn:Add\""), "{new}");
    assert!(!new.contains("soapaction") && new.ends_with("soap-envelope\"/>"), "{new}");
}

const PROTO: &str = r#"
syntax = "proto3";
package shop.v1;
import "google/protobuf/timestamp.proto";
service Orders {
  rpc Get (Ask) returns (Order);
  rpc Watch (Ask) returns (stream Order);
}
message Ask { int32 id = 1; }
message Order { int32 id = 1; string item = 2; google.protobuf.Timestamp at = 3; }
"#;

/// Answers every call with the given messages, split at awkward places, then trailers.
async fn grpc_server(messages: Vec<Vec<u8>>, status: &'static str, note: &'static str) -> (String, mpsc::UnboundedReceiver<(String, Vec<u8>)>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (seen, calls) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let mut connection = h2::server::handshake(stream).await.unwrap();
            while let Some(Ok((request, mut respond))) = connection.accept().await {
                let (messages, seen) = (messages.clone(), seen.clone());
                tokio::spawn(async move {
                    let path = request.uri().path().to_string();
                    assert_eq!(request.headers()["te"], "trailers");
                    let mut body = request.into_body();
                    let mut bytes = Vec::new();
                    while let Some(Ok(piece)) = body.data().await {
                        bytes.extend_from_slice(&piece);
                    }
                    let _ = seen.send((path, bytes));
                    let reply = http::Response::builder().header("content-type", "application/grpc").body(()).unwrap();
                    let mut out = respond.send_response(reply, false).unwrap();
                    let mut all = Vec::new();
                    for m in messages {
                        all.push(0);
                        all.extend((m.len() as u32).to_be_bytes());
                        all.extend(m);
                    }
                    for piece in all.chunks(3) {
                        out.send_data(piece.to_vec().into(), false).unwrap();
                    }
                    let mut trailers = http::HeaderMap::new();
                    trailers.insert("grpc-status", status.parse().unwrap());
                    trailers.insert("grpc-message", note.parse().unwrap());
                    out.send_trailers(trailers).unwrap();
                });
            }
        }
    });
    (url, calls)
}

async fn call(url: &str, method: &str, message: &str) -> Result<String, String> {
    let input = vec![field("proto", PROTO), field("method", method), field("message", message)];
    match run("grpc", vec![EnteredAddress], url, input).await {
        Ok(reply) => Ok(reply.unwrap().body),
        Err(e) => Err(e.to_string()),
    }
}

#[tokio::test]
async fn grpc_calls_a_method_and_reads_the_answer() {
    // Order { id: 7, item: "Vase", at: 1970-01-01T00:00:05Z }
    let order = b"\x08\x07\x12\x04Vase\x1a\x02\x08\x05".to_vec();
    let (url, mut calls) = grpc_server(vec![order.clone()], "0", "").await;
    let expected = serde_json::json!({"id": 7, "item": "Vase", "at": "1970-01-01T00:00:05Z"});
    let body = call(&url, "shop.v1.Orders/Get", "{\"id\": 7}").await.unwrap();
    assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap(), expected);
    assert_eq!(calls.recv().await.unwrap(), ("/shop.v1.Orders/Get".into(), b"\0\0\0\0\x02\x08\x07".to_vec()));

    let (url, _c) = grpc_server(vec![order.clone(), order], "0", "").await;
    let body = call(&url, "Watch", "").await.unwrap();
    assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap(), serde_json::json!([expected, expected]));
}

#[tokio::test]
async fn grpc_explains_what_went_wrong() {
    let (url, _c) = grpc_server(vec![], "5", "no order%207").await;
    assert_eq!(call(&url, "Get", "{}").await.unwrap_err(), "Not found: no order 7");
    let names = call(&url, "", "{}").await.unwrap_err();
    assert!(names.contains("shop.v1.Orders/Get, shop.v1.Orders/Watch"), "{names}");
    let wrong = call(&url, "Get", "{\"idd\": 1}").await.unwrap_err();
    assert!(wrong.contains("doesn't match Ask") && wrong.contains("idd"), "{wrong}");
}
