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

#[tokio::test]
async fn soap_wraps_only_what_is_not_an_envelope() {
    let (url, mut requests) = serve("200 OK", String::new(), b"<ok/>".to_vec()).await;
    let mut send = async |message: &str| {
        run("soap", vec![EnteredAddress], &url, vec![field("message", message)]).await.unwrap();
        let request = requests.recv().await.unwrap();
        request.split_once("\r\n\r\n").map(|(head, body)| (head.to_string(), body.to_string())).unwrap()
    };
    for bare in ["<GetEnvelopeStatus/>", "<a:Get xmlns:a=\"urn:a\"><Envelope/></a:Get>", "<Get v=\"http://www.w3.org/2003/05/soap-envelope\"/>"] {
        let (head, body) = send(bare).await;
        assert!(body.contains(&format!("<soap:Body>\n{bare}\n</soap:Body>")) && head.contains("text/xml"), "{head}\n{body}");
    }
    let (_, body) = send("\u{feff}<?xml version=\"1.0\"?>\n<Add/>").await;
    assert!(body.contains("<soap:Body>\n<Add/>\n</soap:Body>") && body.matches("<?xml").count() == 1, "{body}");
    for whole in [
        "<?xml version=\"1.0\"?><!-- <Get> --><S:Envelope xmlns:S=\"http://schemas.xmlsoap.org/soap/envelope/\"/>",
        "<Envelope\n xmlns=\"http://schemas.xmlsoap.org/soap/envelope/\"></Envelope>",
    ] {
        assert_eq!(send(whole).await.1, whole);
    }
}

#[tokio::test]
async fn events_can_ask_with_a_body() {
    let answer = b"data: {\"word\":\"hi\"}\n\ndata: [DONE]\n\n".to_vec();
    let (url, mut requests) = serve("200 OK", "content-type: text/event-stream\r\n".into(), answer).await;
    let (done, log) = watch("events", &url, vec![field("content", "{\"stream\":true}")], vec![]).await;
    assert!(done.unwrap().is_none());
    assert_eq!(log[1..], ["received {\"word\":\"hi\"}", "received [DONE]", "info The server ended the stream"]);
    let request = requests.recv().await.unwrap();
    assert!(request.starts_with("POST ") && request.ends_with("\r\n\r\n{\"stream\":true}"), "{request}");
    assert!(request.contains("content-type: application/json") && request.contains("accept: text/event-stream"), "{request}");
    watch("events", &url, vec![field("content", " \n")], vec![]).await.0.unwrap();
    assert!(requests.recv().await.unwrap().starts_with("GET "));
}

#[tokio::test]
async fn events_that_arrived_stay_when_the_connection_breaks() {
    // The server promises more than it sends.
    let head = "content-type: text/event-stream\r\ntransfer-encoding: chunked\r\n";
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let _ = stream.read(&mut [0; 2048]).await;
        stream.write_all(format!("HTTP/1.1 200 OK\r\n{head}\r\n9\r\ndata: 1\n\n\r\n").as_bytes()).await.unwrap();
    });
    let (done, log) = watch("events", &url, vec![], vec![]).await;
    assert!(done.unwrap().is_none(), "an error would hide the list");
    assert_eq!(log[..2], ["info Listening", "received 1"]);
    assert!(log[2].starts_with("info The connection broke: "), "{log:?}");
}

#[tokio::test]
async fn websocket_sends_its_saved_messages_first() {
    use futures_util::StreamExt;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();
        while let Some(Ok(message)) = socket.next().await {
            if message.to_text().is_ok_and(|text| text == "last") {
                break;
            }
        }
        let _ = socket.close(None).await;
    });
    let saved = "{\r\n  \"join\": \"room --- 1\"\r\n}\r\n---\r\n\r\n ---\nlast\n";
    let (done, log) = watch("websocket", &url, vec![field("messages", saved)], vec![]).await;
    assert!(done.unwrap().is_none());
    let expected =
        ["info Connected", "sent {\n  \"join\": \"room --- 1\"\n}", "sent last", "info The server closed the connection"];
    assert_eq!(log, expected);
}

#[tokio::test]
async fn websocket_keeps_its_list_when_a_message_cannot_be_sent() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        drop(tokio_tungstenite::accept_async(stream).await.unwrap());
    });
    // Together too large for the connection to take, and the server is gone. Windows takes one message of any size
    // before it notices, so a single one isn't enough.
    let large = vec!["x".repeat(8_000_000); 5].join("\n---\n");
    let (done, log) = watch("websocket", &url, vec![field("messages", &large)], vec![]).await;
    assert!(done.unwrap().is_none(), "an error would hide the list");
    assert_eq!(log[0], "info Connected");
    let starts: Vec<String> = log.iter().map(|line| line.chars().take(80).collect()).collect();
    assert!(starts.iter().any(|line| line.starts_with("info This message couldn't be sent: ")), "{starts:?}");
}

#[tokio::test]
async fn graphql_names_an_operation_only_when_asked() {
    let (url, mut requests) = serve("200 OK", String::new(), b"{}".to_vec()).await;
    for (operation, expected) in [("", None), (" B ", Some("B"))] {
        let input = vec![field("query", "query A { a } query B { b }"), field("operation", operation)];
        run("graphql", vec![EnteredAddress], &url, input).await.unwrap();
        let request = requests.recv().await.unwrap();
        let body: serde_json::Value = serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(body.get("operationName").and_then(|n| n.as_str()), expected);
        assert_eq!(body["variables"], serde_json::json!({}));
    }
}

const PROTO: &str = r#"
syntax = "proto3";
package shop.v1;
import "google/protobuf/timestamp.proto";
service Orders {
  rpc Get (Ask) returns (Order);
  rpc Watch (Ask) returns (stream Order);
  rpc Add (stream Ask) returns (Order);
  rpc Chat (stream Ask) returns (stream Order);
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
    assert!(names.contains("shop.v1.Orders/Get, shop.v1.Orders/Watch, shop.v1.Orders/Add"), "{names}");
    let wrong = call(&url, "Get", "{\"idd\": 1}").await.unwrap_err();
    assert!(wrong.contains("doesn't match Ask") && wrong.contains("idd"), "{wrong}");
}

#[tokio::test]
async fn grpc_sends_a_list_to_methods_that_take_a_stream() {
    let order = b"\x08\x07".to_vec();
    let (url, mut calls) = grpc_server(vec![order], "0", "").await;
    let framed = b"\0\0\0\0\x02\x08\x01\0\0\0\0\x02\x08\x02".to_vec();
    assert!(call(&url, "Add", "[{\"id\": 1}, {\"id\": 2}]").await.unwrap().contains("\"id\":7"));
    assert_eq!(calls.recv().await.unwrap(), ("/shop.v1.Orders/Add".into(), framed.clone()));
    assert!(call(&url, "Chat", "[{\"id\": 1}, {\"id\": 2}]").await.unwrap().starts_with('['));
    assert_eq!(calls.recv().await.unwrap().1, framed);
    call(&url, "Add", "{\"id\": 1}").await.unwrap();
    assert_eq!(calls.recv().await.unwrap().1, framed[..7]);
    call(&url, "Add", "[]").await.unwrap();
    assert!(calls.recv().await.unwrap().1.is_empty());
    let wrong = call(&url, "Add", "[{\"id\": 1}, {\"no\": 2}]").await.unwrap_err();
    assert!(wrong.contains("Message 2 doesn't match Ask"), "{wrong}");
    assert!(call(&url, "Get", "[{\"id\": 1}]").await.is_err(), "a list is only for streams");
}

#[tokio::test]
async fn grpc_keeps_answers_that_came_before_an_error() {
    let (url, _c) = grpc_server(vec![b"\x08\x07".to_vec()], "14", "gone").await;
    let body: serde_json::Value = serde_json::from_str(&call(&url, "Watch", "").await.unwrap()).unwrap();
    assert_eq!((&body["error"], &body["answers"][0]["id"]), (&"Unavailable: gone".into(), &7.into()));
    assert_eq!(call(&url, "Get", "").await.unwrap_err(), "Unavailable: gone");
}

#[tokio::test]
async fn grpc_reads_several_files_that_import_each_other() {
    let (url, mut calls) = grpc_server(vec![b"\x0a\x02\x08\x05".to_vec()], "0", "").await;
    let main = "syntax = \"proto3\";\npackage a;\nimport \"shop/money.proto\";\nservice S { rpc Pay (shop.Money) returns (Bill); }\nmessage Bill { shop.Money total = 1; }\n";
    let money = "syntax = \"proto3\";\npackage shop;\nmessage Money { int32 cents = 1; }\n";
    let pay = async |proto: String| {
        let input = vec![field("proto", &proto), field("method", "Pay"), field("message", "{\"cents\": 5}")];
        run("grpc", vec![EnteredAddress], &url, input).await.map(|r| r.unwrap().body).map_err(|e| e.to_string())
    };
    for proto in [
        format!("{main}// file: shop/money.proto\n{money}"),
        format!("// file: money.proto\r\n{money}//file: main.proto\r\n{main}"),
        format!("{main}// file: protos/shop/money.proto\n{money}"),
    ] {
        assert_eq!(pay(proto.clone()).await.unwrap(), "{\"total\":{\"cents\":5}}", "{proto}");
        assert_eq!(calls.recv().await.unwrap().0, "/a.S/Pay");
    }
    let missing = pay(main.into()).await.unwrap_err();
    assert!(missing.contains("shop/money.proto") && missing.contains("// file: name.proto"), "{missing}");
    let broken = pay(format!("{main}// file: shop/money.proto\n{}", money.replace("int32", "int33"))).await.unwrap_err();
    assert!(broken.contains("money.proto"), "{broken}");
}

/// One length-delimited protobuf field.
fn part(number: u8, content: impl AsRef<[u8]>) -> Vec<u8> {
    let content = content.as_ref();
    let mut out = vec![number << 3 | 2];
    let mut length = content.len();
    while length > 127 {
        out.push(length as u8 | 128);
        length >>= 7;
    }
    out.push(length as u8);
    out.extend(content);
    out
}

/// A server that describes itself in `version` of the reflection service and answers each Get with id 7.
async fn describing_server(version: &'static str) -> String {
    let text = |list: &[(u8, &str)]| list.iter().flat_map(|(n, t)| part(*n, t)).collect::<Vec<u8>>();
    // message Ask { int32 id = 1; }
    let id = [text(&[(1, "id")]), vec![3 << 3, 1, 4 << 3, 1, 5 << 3, 5]].concat();
    let message = [text(&[(1, "Ask")]), part(2, id)].concat();
    let types = [text(&[(1, "types.proto"), (2, "shop")]), part(4, message), text(&[(12, "proto3")])].concat();
    let method = text(&[(1, "Get"), (2, ".shop.Ask"), (3, ".shop.Ask")]);
    let service = [text(&[(1, "Orders")]), part(2, method)].concat();
    let imports = text(&[(1, "main.proto"), (2, "shop"), (3, "types.proto"), (3, "google/protobuf/empty.proto")]);
    let main = [imports, part(6, service), text(&[(12, "proto3")])].concat();
    let listed = ["grpc.reflection.v1.ServerReflection", "shop.Orders"].map(|name| part(1, part(1, name))).concat();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let mut connection = h2::server::handshake(stream).await.unwrap();
            while let Some(Ok((request, mut respond))) = connection.accept().await {
                let (types, main, listed) = (types.clone(), main.clone(), listed.clone());
                tokio::spawn(async move {
                    let path = request.uri().path().to_string();
                    assert_eq!(request.headers()["authorization"], "Bearer t", "the person's headers go along");
                    let mut body = request.into_body();
                    let mut bytes = Vec::new();
                    while let Some(Ok(piece)) = body.data().await {
                        bytes.extend_from_slice(&piece);
                    }
                    let (answer, status) = if path == "/shop.Orders/Get" {
                        (vec![8, 7], "0")
                    } else if path != format!("/grpc.reflection.{version}.ServerReflection/ServerReflectionInfo") {
                        (vec![], "12")
                    } else if bytes[5] == 7 << 3 | 2 {
                        (part(6, listed), "0")
                    } else if bytes.ends_with(b"types.proto") {
                        (part(4, part(1, types)), "0")
                    } else {
                        assert!(bytes.ends_with(b"shop.Orders"), "{bytes:?}");
                        (part(4, part(1, main)), "0")
                    };
                    let reply = http::Response::builder().header("content-type", "application/grpc").body(()).unwrap();
                    let mut out = respond.send_response(reply, false).unwrap();
                    if status == "0" {
                        out.send_data([&[0], &(answer.len() as u32).to_be_bytes()[..], &answer].concat().into(), false).unwrap();
                    }
                    let mut trailers = http::HeaderMap::new();
                    trailers.insert("grpc-status", status.parse().unwrap());
                    out.send_trailers(trailers).unwrap();
                });
            }
        }
    });
    url
}

#[tokio::test]
async fn grpc_asks_the_server_for_its_methods() {
    let get = async |url: &str, method: &str| {
        let headers = vec![field("authorization", "Bearer t")];
        let input = vec![field("method", method), field("message", "{\"id\": 1}")];
        watch("grpc", url, input, headers).await.0.map(|r| r.unwrap().body).map_err(|e| e.to_string())
    };
    for version in ["v1", "v1alpha"] {
        let url = describing_server(version).await;
        assert_eq!(get(&url, "Get").await.unwrap(), "{\"id\":7}");
        assert_eq!(get(&url, "shop.Orders/Get").await.unwrap(), "{\"id\":7}");
        let names = get(&url, "").await.unwrap_err();
        assert!(names.ends_with(": shop.Orders/Get"), "{names}");
    }
    let url = describing_server("none").await;
    let none = get(&url, "Get").await.unwrap_err();
    assert!(none.contains("Paste its .proto file"), "{none}");
}
