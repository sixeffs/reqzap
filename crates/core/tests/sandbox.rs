//! Runs the real compiled modules against small local servers.
//! Build the modules first: see README.md.

mod common;

use std::time::{Duration, Instant};

use common::*;
use futures_util::{SinkExt, StreamExt};
use reqzap_core::host::{Entry, Host, Run};
use reqzap_core::http::{self, Request};
use reqzap_core::modules::{checksum, Listing, Modules, Permission, Source};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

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
    let manifest = std::fs::read_to_string(repo().join("modules/graphql/module.json")).unwrap();
    pack(manifest.replace("\"graphql\"", &format!("\"{id}\"")).as_bytes(), wasm)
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
        version: version("graphql"),
        publisher: "Reqzap".into(),
        description: String::new(),
        repository: "example".into(),
        download,
        sha256: "0".repeat(64),
    };
    let refused = modules.propose_listed(&host, &listing, true).await.unwrap_err().to_string();
    assert!(refused.contains("checksum"), "{refused}");

    listing.sha256 = checksum(&file);
    let proposal = modules.propose_listed(&host, &listing, true).await.unwrap();
    assert_eq!(proposal.new_permissions, [Permission::EnteredAddress]);
    assert!(proposal.reviewed && modules.installed().unwrap().is_empty(), "nothing installs before approval");

    modules.confirm(&proposal.sha256).unwrap();
    assert_eq!(modules.installed().unwrap()[0].manifest.id, "graphql");
    let again = modules.propose_listed(&host, &listing, true).await.unwrap();
    assert_eq!((again.replaces.as_deref(), again.new_permissions.len()), (Some(version("graphql").as_str()), 0));

    modules.remove("graphql").unwrap();
    assert!(modules.installed().unwrap().is_empty());

    listing.version = "9.9.9".into();
    assert!(modules.propose_listed(&host, &listing, true).await.is_err(), "version must match the list");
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

/// A repository's release, served from this computer.
fn release(address: &str) -> Source {
    let files = url::Url::parse(address).unwrap();
    Source {
        name: "acme/tools".into(),
        list: files.join("index.json").unwrap(),
        single: Some(files.join("module.reqzap").unwrap()),
    }
}

#[tokio::test]
async fn lists_and_installs_every_module_in_one_release() {
    let folder = tempfile::tempdir().unwrap();
    let host = Host::new().unwrap();
    let modules = Modules::open(folder.path()).unwrap();
    let (graphql, soap) = (common::package("graphql"), common::package("soap"));
    let entry = |id: &str, file: &[u8]| {
        serde_json::json!({
            "id": id, "name": id, "version": version(id), "publisher": "Acme", "description": "",
            // A list can't pass itself off as another repository.
            "repository": "sixeffs/reqzap",
            "download": format!("{id}.reqzap"), "sha256": checksum(file),
        })
    };
    let index = serde_json::json!({ "modules": [entry("graphql", &graphql), entry("soap", &soap)] });
    let files = vec![
        ("index.json", index.to_string().into_bytes()),
        ("graphql.reqzap", graphql),
        ("soap.reqzap", soap),
    ];
    let listed = modules.list(&release(&serve_files(files).await)).await.unwrap();
    assert_eq!(listed.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["graphql", "soap"]);
    for listing in &listed {
        assert_eq!(listing.repository, "acme/tools");
        let proposal = modules.propose_listed(&host, listing, false).await.unwrap();
        assert!(!proposal.reviewed && proposal.source == "acme/tools");
        modules.confirm(&proposal.sha256).unwrap();
    }
    assert_eq!(modules.installed().unwrap().len(), 2);
}

#[tokio::test]
async fn lists_a_repository_with_a_single_module() {
    let folder = tempfile::tempdir().unwrap();
    let host = Host::new().unwrap();
    let modules = Modules::open(folder.path()).unwrap();
    let listed = modules.list(&release(&serve_files(vec![("module.reqzap", common::package("soap"))]).await)).await.unwrap();
    assert_eq!((listed.len(), listed[0].id.as_str()), (1, "soap"));
    modules.propose_listed(&host, &listed[0], false).await.unwrap();

    let empty = modules.list(&release(&serve_files(vec![]).await)).await.unwrap_err().to_string();
    assert!(empty.contains("No modules found in acme/tools"), "{empty}");
}

#[test]
fn understands_module_sources() {
    let files = "https://github.com/acme/soap/releases/latest/download";
    for link in ["acme/soap", "https://github.com/acme/soap/", " github.com/acme/soap.git ", "https://github.com/acme/soap/tree/main"] {
        let source = Source::parse(link).unwrap();
        assert_eq!(source.name, "acme/soap");
        assert_eq!(source.list.as_str(), format!("{files}/index.json"));
        assert_eq!(source.single.unwrap().as_str(), format!("{files}/module.reqzap"));
    }
    let elsewhere = Source::parse("https://example.com/modules/index.json").unwrap();
    assert_eq!((elsewhere.list.as_str(), elsewhere.single), ("https://example.com/modules/index.json", None));
    for link in ["", "acme", "acme/so ap", "../soap", "https://github.com/acme"] {
        assert!(Source::parse(link).is_err(), "{link}");
    }
}
