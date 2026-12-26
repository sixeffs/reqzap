//! Runs the real compiled modules against small local servers.
//! Build the modules first: see README.md.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use reqzap_core::host::{Entry, Host, ModuleResponse, Run};
use reqzap_core::http::{self, Field, Request};
use reqzap_core::modules::{checksum, github_download, Listing, Modules, Permission};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn wasm(name: &str) -> Vec<u8> {
    let path = repo().join(format!("modules/target/wasm32-wasip2/release/reqzap_{name}.wasm"));
    std::fs::read(path).expect("build the modules first")
}

fn field(name: &str, value: &str) -> Field {
    Field { name: name.into(), value: value.into() }
}

/// A tiny HTTP server that answers every request the same way.
/// It reports each request it receives.
async fn serve(status: &'static str, headers: String, body: Vec<u8>) -> (String, mpsc::UnboundedReceiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (seen, requests) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let n = stream.read(&mut buffer).await.unwrap_or(0);
                request.extend_from_slice(&buffer[..n]);
                let text = String::from_utf8_lossy(&request).to_ascii_lowercase();
                let complete = text.split_once("\r\n\r\n").is_some_and(|(head, rest)| {
                    let length = head.lines().find_map(|l| l.strip_prefix("content-length: ")?.trim().parse().ok());
                    rest.len() >= length.unwrap_or(0)
                });
                if n == 0 || complete {
                    break;
                }
            }
            let _ = seen.send(String::from_utf8_lossy(&request).into_owned());
            let head = format!(
                "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n{headers}\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(&body).await;
        }
    });
    (address, requests)
}

async fn run(
    name: &str,
    permissions: Vec<Permission>,
    url: &str,
    mut input: Vec<Field>,
) -> anyhow::Result<Option<ModuleResponse>> {
    input.push(field("url", url));
    let (entries, _log) = mpsc::unbounded_channel();
    let (_out, outgoing) = mpsc::unbounded_channel();
    Host::new()?
        .run(&wasm(name), Run { permissions, url: url.into(), input, headers: vec![], entries, outgoing })
        .await
}

async fn attack(kind: &str, target: &str, url: &str) -> String {
    let input = vec![field("attack", kind), field("target", target)];
    match run("hostile", vec![Permission::EnteredAddress], url, input).await {
        Ok(_) => panic!("{kind} got through"),
        Err(e) => format!("{e:#}"),
    }
}

#[tokio::test]
async fn sends_a_plain_request() {
    let (url, mut requests) = serve("201 Created", "x-test: yes\r\n".into(), b"{\"ok\":true}".to_vec()).await;
    let request = Request {
        method: "POST".into(),
        url,
        headers: vec![field("X-Token", "abc"), field("", "ignored")],
        body: Some("hello".into()),
    };
    let reply = http::send(&http::client().unwrap(), request).await.unwrap();
    assert_eq!((reply.status, reply.body.as_str(), reply.encoding), (201, "{\"ok\":true}", "text"));
    assert!(reply.headers.iter().any(|h| h.name == "x-test" && h.value == "yes"));
    let seen = requests.recv().await.unwrap();
    assert!(seen.starts_with("POST / ") && seen.contains("x-token: abc") && seen.ends_with("hello"), "{seen}");
}

#[tokio::test]
async fn binary_answers_survive() {
    let (url, _r) = serve("200 OK", String::new(), vec![0xff, 0x00, 0xfe]).await;
    let request = Request { method: "GET".into(), url, headers: vec![], body: None };
    let reply = http::send(&http::client().unwrap(), request).await.unwrap();
    assert_eq!((reply.encoding, reply.body.as_str(), reply.size), ("base64", "/wD+", 3));
}

#[tokio::test]
async fn graphql_module_sends_query_and_variables() {
    let (url, mut requests) = serve("200 OK", String::new(), b"{\"data\":{}}".to_vec()).await;
    let input = vec![field("query", "query($n:Int){a(n:$n)}"), field("variables", "{\"n\":3}")];
    let reply = run("graphql", vec![Permission::EnteredAddress], &url, input).await.unwrap().unwrap();
    assert_eq!((reply.status, reply.body.as_str()), (200, "{\"data\":{}}"));
    let seen = requests.recv().await.unwrap();
    let body: serde_json::Value = serde_json::from_str(seen.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(body, serde_json::json!({"query": "query($n:Int){a(n:$n)}", "variables": {"n": 3}}));
}

#[tokio::test]
async fn websocket_module_stays_open_both_ways() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();
        // The server speaks first, so the module must listen without being asked.
        socket.send("welcome".into()).await.unwrap();
        while let Some(Ok(message)) = socket.next().await {
            match message.to_text() {
                Ok("bye") => break,
                Ok(text) if message.is_text() => socket.send(format!("echo {text}").into()).await.unwrap(),
                _ => {}
            }
        }
        let _ = socket.close(None).await;
    });

    let (entries, mut log) = mpsc::unbounded_channel::<Entry>();
    let (say, outgoing) = mpsc::unbounded_channel();
    let task = tokio::spawn(async move {
        let run = Run {
            permissions: vec![Permission::EnteredAddress],
            input: vec![field("url", &url)],
            url,
            headers: vec![],
            entries,
            outgoing,
        };
        Host::new().unwrap().run(&wasm("websocket"), run).await
    });
    let mut expect = async |kind: &str, text: &str| {
        let entry = tokio::time::timeout(Duration::from_secs(10), log.recv()).await.unwrap().unwrap();
        assert_eq!((entry.kind, entry.text.as_str()), (kind, text));
    };
    expect("info", "Connected").await;
    expect("received", "welcome").await;
    say.send("one".into()).unwrap();
    expect("sent", "one").await;
    expect("received", "echo one").await;
    // Longer than the busy limit would allow if waiting counted as work.
    tokio::time::sleep(Duration::from_secs(11)).await;
    say.send("bye".into()).unwrap();
    expect("sent", "bye").await;
    expect("info", "The server closed the connection").await;
    assert!(task.await.unwrap().unwrap().is_none());
}

#[tokio::test]
async fn modules_cannot_read_files_or_variables_or_open_sockets() {
    let secret = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(secret.path(), "secret").unwrap();
    let (other, mut requests) = serve("200 OK", String::new(), vec![]).await;
    let path = secret.path().to_str().unwrap();
    assert!(attack("read-file", path, "http://127.0.0.1:9").await.contains("blocked"));
    assert!(attack("environment", "", "http://127.0.0.1:9").await.contains("no variables visible"));
    let raw = attack("raw-socket", other.trim_start_matches("http://"), "http://127.0.0.1:9").await;
    assert!(raw.contains("blocked"), "{raw}");
    assert!(requests.try_recv().is_err());
}

#[tokio::test]
async fn modules_reach_only_the_entered_server() {
    let (other, mut requests) = serve("200 OK", String::new(), b"private".to_vec()).await;
    assert!(attack("other-server", &other, "http://127.0.0.1:9").await.contains("Blocked"));

    // A redirect must not carry a module to another server either.
    let (entered, _r) = serve("302 Found", format!("location: {other}\r\n"), vec![]).await;
    let input = vec![field("attack", "other-server"), field("target", &entered)];
    let reply = run("hostile", vec![Permission::EnteredAddress], &entered, input).await.unwrap().unwrap();
    assert_eq!((reply.status, reply.body.as_str()), (302, ""));

    // Without the permission, even the entered server is off limits.
    let input = vec![field("attack", "other-server"), field("target", &other)];
    let refused = run("hostile", vec![], &other, input).await.unwrap_err().to_string();
    assert!(refused.contains("no permission"), "{refused}");
    assert!(requests.try_recv().is_err());
}

#[tokio::test]
async fn runaway_modules_are_stopped() {
    let started = Instant::now();
    assert!(attack("spin", "", "http://127.0.0.1:9").await.contains("stuck"));
    assert!(started.elapsed() < Duration::from_secs(30));
    assert!(attack("memory", "", "http://127.0.0.1:9").await.contains("crashed"));
}

fn package(id: &str, wasm: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let manifest = std::fs::read_to_string(repo().join("modules/graphql/module.json")).unwrap();
    let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    archive.start_file("module.json", options).unwrap();
    archive.write_all(manifest.replace("\"graphql\"", &format!("\"{id}\"")).as_bytes()).unwrap();
    archive.start_file("module.wasm", options).unwrap();
    archive.write_all(wasm).unwrap();
    archive.finish().unwrap().into_inner()
}

#[tokio::test]
async fn installs_from_a_list_only_when_the_checksum_matches() {
    let folder = tempfile::tempdir().unwrap();
    let host = Host::new().unwrap();
    let modules = Modules::open(folder.path()).unwrap();
    let file = package("graphql", &wasm("graphql"));
    let (download, _r) = serve("200 OK", String::new(), file.clone()).await;
    let mut listing = Listing {
        id: "graphql".into(),
        name: "GraphQL".into(),
        version: "0.1.0".into(),
        publisher: "Reqzap".into(),
        description: String::new(),
        repository: "example".into(),
        download,
        sha256: "0".repeat(64),
    };
    let refused = modules.propose_listed(&host, &listing).await.unwrap_err().to_string();
    assert!(refused.contains("checksum"), "{refused}");

    listing.sha256 = checksum(&file);
    let proposal = modules.propose_listed(&host, &listing).await.unwrap();
    assert_eq!(proposal.new_permissions, [Permission::EnteredAddress]);
    assert!(proposal.reviewed && modules.installed().unwrap().is_empty(), "nothing installs before approval");

    modules.confirm(&proposal.sha256).unwrap();
    assert_eq!(modules.installed().unwrap()[0].manifest.id, "graphql");
    let again = modules.propose_listed(&host, &listing).await.unwrap();
    assert_eq!((again.replaces.as_deref(), again.new_permissions.len()), (Some("0.1.0"), 0));

    modules.remove("graphql").unwrap();
    assert!(modules.installed().unwrap().is_empty());

    listing.version = "9.9.9".into();
    assert!(modules.propose_listed(&host, &listing).await.is_err(), "version must match the list");
}

#[test]
fn refuses_damaged_or_sneaky_packages() {
    let folder = tempfile::tempdir().unwrap();
    let host = Host::new().unwrap();
    let modules = Modules::open(folder.path()).unwrap();
    let propose = |bytes: &[u8]| modules.propose_bytes(&host, bytes, "test", false);
    assert!(propose(b"not a zip").is_err());
    assert!(propose(&package("graphql", b"not wasm")).is_err());
    assert!(propose(&package("../outside", &wasm("graphql"))).is_err());
}

#[test]
fn understands_github_links() {
    let expected = "https://github.com/acme/soap/releases/latest/download/module.reqzap";
    for link in ["acme/soap", "https://github.com/acme/soap", " github.com/acme/soap.git ", "https://github.com/acme/soap/tree/main"] {
        assert_eq!(github_download(link).unwrap(), expected);
    }
    for link in ["acme", "https://example.com/acme/soap", "acme/so ap", "../soap"] {
        assert!(github_download(link).is_err(), "{link}");
    }
}
