//! Importing requests, saving them and reading them back.

mod common;

use common::*;
use reqzap_core::host::{Host, Imported, ImportedRequest};
use reqzap_core::library::{Library, Saved, Variable};
use reqzap_core::modules::Modules;

async fn import(module: &str, text: &str) -> anyhow::Result<Imported> {
    Host::new()?.import(&wasm(module), text).await
}

const POSTMAN: &str = r#"{
  "info": {"name": "Shop", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"},
  "auth": {"type": "bearer", "bearer": [{"key": "token", "value": "{{token}}"}]},
  "variable": [{"key": "host", "value": "https://shop.test"}, {"key": "port", "value": 8080}],
  "event": [{"listen": "test", "script": {"exec": ["pm.test('x')"]}}],
  "item": [
    {"name": "Orders", "item": [
      {"name": "One / order", "request": {"method": "get", "url": {"raw": "{{host}}/orders/:id?full=1",
        "variable": [{"key": "id", "value": "42"}]}, "header": [{"key": "X-A", "value": "1"}, {"key": "X-B", "value": "2", "disabled": true}]}},
      {"name": "Add", "request": {"method": "POST", "url": "{{host}}/orders", "auth": {"type": "basic", "basic": {"username": "u", "password": "p"}},
        "body": {"mode": "raw", "raw": "{\"a\":1}", "options": {"raw": {"language": "json"}}}}}
    ]},
    {"name": "Form", "request": {"method": "POST", "auth": {"type": "noauth"}, "url": {"raw": "{{host}}/f"},
      "body": {"mode": "urlencoded", "urlencoded": [{"key": "a b", "value": "{{x}}&"}, {"key": "n", "value": 3}]}}},
    {"name": "Upload", "request": {"method": "POST", "url": {"raw": "{{host}}/u"}, "body": {"mode": "formdata", "formdata": []}}},
    {"name": "Short", "request": "https://a.test"}
  ]
}"#;

#[tokio::test]
async fn postman_collections_convert_with_folders_and_sign_in() {
    let found = import("import_postman", POSTMAN).await.unwrap();
    assert_eq!((found.name.as_str(), found.requests.len()), ("Shop", 5));
    let [one, add, form, _, short] = &found.requests[..] else { panic!() };
    assert_eq!((one.folder.join("/"), one.method.as_str()), ("Orders".into(), "GET"));
    assert_eq!(one.url, "{{host}}/orders/42?full=1");
    assert_eq!(one.headers, [field("X-A", "1"), field("Authorization", "Bearer {{token}}")]);
    assert_eq!(add.headers, [field("Authorization", "Basic dTpw"), field("Content-Type", "application/json")]);
    assert_eq!((form.body.as_str(), form.headers.len()), ("a%20b={{x}}%26&n=3", 1));
    assert_eq!(short.url, "https://a.test");
    assert_eq!(found.variables, [field("host", "https://shop.test"), field("port", "8080")]);
    assert!(found.notes.iter().any(|n| n.contains("Scripts")) && found.notes.iter().any(|n| n.contains("Upload")));
    assert!(import("import_postman", "{\"values\": []}").await.unwrap_err().to_string().contains("environment"));
    assert!(import("import_postman", "hello").await.is_err());
}

#[tokio::test]
async fn curl_commands_convert_from_every_kind_of_shell() {
    let one = async |text: &str| {
        let mut found = import("import_curl", text).await.unwrap();
        (found.requests.remove(0), found.notes)
    };
    let (r, notes) = one("curl 'https://a.test/x?y=1' \\\n  -H 'Accept: */*' -H 'X-Time: 10:30' \\\n --data-raw '{\"q\":\"it'\\''s\"}' --compressed -sSL").await;
    assert_eq!((r.method.as_str(), r.url.as_str(), r.body.as_str()), ("POST", "https://a.test/x?y=1", "{\"q\":\"it's\"}"));
    assert_eq!(r.headers[1], field("X-Time", "10:30"));
    assert!(notes.is_empty(), "{notes:?}");

    let (r, _) = one("curl ^\"https://a.test/x?a=1^&b=2^\" ^\r\n  -H ^\"accept: text/html^\" ^\r\n  -X PUT").await;
    assert_eq!((r.method.as_str(), r.url.as_str()), ("PUT", "https://a.test/x?a=1&b=2"));
    assert_eq!(r.headers, [field("accept", "text/html")]);

    let (r, _) = one("curl -G a.test/s --data-urlencode 'q=a b' -d n=1 -u me:pw").await;
    assert_eq!((r.method.as_str(), r.url.as_str()), ("GET", "http://a.test/s?q=a%20b&n=1"));
    assert_eq!(r.headers, [field("Authorization", "Basic bWU6cHc=")]);

    let (r, notes) = one("curl --json '{\"a\":1}' https://a.test -F file=@x -k --request=PATCH").await;
    assert_eq!((r.method.as_str(), r.headers.len(), notes.len()), ("PATCH", 2, 2));
    assert!(import("import_curl", "wget https://a.test").await.is_err());
}

#[tokio::test]
async fn curl_commands_keep_their_address_and_odd_characters() {
    let one = async |text: &str| {
        let mut found = import("import_curl", text).await.unwrap();
        (found.requests.remove(0), found.notes)
    };
    // What Chrome copies when the body holds a quote, a line break, an exclamation mark or an emoji.
    let (r, notes) = one(r#"curl 'https://a.test/x' \
  -H 'content-type: application/json' \
  --data-raw $'{"t":"it\'s \u0021\n\ud83d\ude00 \x41\101 \\n","p":"$\'"}'"#)
    .await;
    assert_eq!(r.body, "{\"t\":\"it's !\n\u{1f600} AA \\n\",\"p\":\"$'\"}");
    assert_eq!((r.url.as_str(), notes.len()), ("https://a.test/x", 0));
    // Inside other quotes, $' is ordinary text.
    let (r, _) = one("curl https://a.test -d 'cost $' -d \"it$'s\" -d \\$'x'").await;
    assert_eq!(r.body, "cost $&it$'s&$x");
    assert!(import("import_curl", "curl https://a.test -d $'open").await.unwrap_err().to_string().contains("never closed"));

    for command in ["-sX POST https://a.test/x", "-sXPOST https://a.test/x", "https://a.test/x -sSLX POST"] {
        let (r, notes) = one(&format!("curl {command}")).await;
        assert_eq!((r.method.as_str(), r.url.as_str(), notes.len()), ("POST", "https://a.test/x", 0), "{command}");
    }
    for option in ["--proxy http://p.test:1", "-x p.test:1", "--cacert ca.pem", "-E me.pem", "--resolve a:1:b", "-sx p.test"] {
        let (r, notes) = one(&format!("curl {option} https://a.test/x")).await;
        assert_eq!(r.url, "https://a.test/x", "{option}");
        assert_eq!(notes.len(), 1, "{option}: {notes:?}");
    }
    // These have no value, so what follows is the address.
    for option in ["--http1.1", "--http2", "-4", "--location-trusted", "-sS", "--fail-with-body"] {
        assert_eq!(one(&format!("curl {option} https://a.test/x")).await.0.url, "https://a.test/x", "{option}");
    }
    let (r, _) = one("curl --oauth2-bearer abc https://a.test").await;
    assert_eq!(r.headers, [field("Authorization", "Bearer abc")]);
}

#[tokio::test]
async fn postman_addresses_in_parts_tokens_and_made_up_values() {
    let found = import("import_postman", r#"{"info": {"name": "P"}, "item": [
      {"name": "Parts", "request": {"method": "GET", "url": {"host": ["{{base}}"], "path": ["pets", ":id"],
        "query": [{"key": "q", "value": "1"}, {"key": "off", "value": "2", "disabled": true}, {"key": "flag", "value": null}],
        "variable": [{"key": "id", "value": "7"}]}}},
      {"name": "Full", "request": {"method": "GET", "url": {"protocol": "https", "host": ["api", "a", "test"], "port": "8443",
        "path": ["v1", {"type": "string", "value": "x"}], "hash": "top"}}},
      {"name": "Plain host", "request": {"method": "GET", "url": {"host": "a.test"}}},
      {"name": "Token", "request": {"method": "GET", "url": "https://a.test",
        "auth": {"type": "oauth2", "oauth2": [{"key": "accessToken", "value": "tok"}, {"key": "addTokenTo", "value": "header"}]}}},
      {"name": "Prefix", "request": {"method": "GET", "url": "https://a.test",
        "auth": {"type": "oauth2", "oauth2": {"accessToken": "{{t}}", "headerPrefix": "Token "}}}},
      {"name": "In address", "request": {"method": "GET", "url": "https://a.test?a=1",
        "auth": {"type": "oauth2", "oauth2": [{"key": "accessToken", "value": "tok"}, {"key": "addTokenTo", "value": "queryParams"}]}}},
      {"name": "No token", "request": {"method": "GET", "url": "https://a.test", "auth": {"type": "oauth2", "oauth2": []}}},
      {"name": "Made up", "request": {"method": "POST", "url": "https://a.test/{{$timestamp}}", "header": [{"key": "X-Id", "value": "{{$guid}}"}],
        "body": {"mode": "raw", "raw": "{{$guid}} {{real}} {{$"}}}
    ]}"#).await.unwrap();
    let urls: Vec<_> = found.requests.iter().map(|r| r.url.as_str()).collect();
    assert_eq!(urls[..3], ["{{base}}/pets/7?q=1&flag", "https://api.a.test:8443/v1/x#top", "http://a.test"]);
    assert_eq!(found.requests[3].headers, [field("Authorization", "Bearer tok")]);
    assert_eq!(found.requests[4].headers, [field("Authorization", "Token {{t}}")]);
    assert_eq!((urls[5], found.requests[5].headers.len()), ("https://a.test?a=1&access_token=tok", 0));
    let [sign_in, made_up] = &found.notes[..] else { panic!("{:?}", found.notes) };
    assert!(sign_in.ends_with("by hand: No token (oauth2)"), "{sign_in}");
    assert!(made_up.ends_with(": Made up ({{$guid}}, {{$timestamp}})"), "{made_up}");
}

fn request(name: &str) -> Saved {
    Saved { name: name.into(), kind: "http".into(), method: "GET".into(), url: "{{host}}/x".into(), ..Saved::default() }
}

#[tokio::test]
async fn an_import_survives_a_round_trip_without_leaking_secrets() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path().join("Reqzap"));
    assert!(library.collections().unwrap().is_empty(), "a missing folder is just empty");

    let found = import("import_postman", POSTMAN).await.unwrap();
    let variables = [Variable { name: "token".into(), value: "s3cret".into(), secret: true }];
    let done = library.import(&found.name, None, &found.requests, &variables, false).unwrap();
    let id = done.collection;
    assert_eq!(done.withheld, ["Add: Authorization"], "a real password is withheld and a placeholder is kept");

    let collection = &library.collections().unwrap()[0];
    assert_eq!((collection.name.as_str(), collection.requests.len()), ("Shop", 5));
    let entry = collection.requests.iter().find(|r| r.name == "One / order").unwrap();
    assert_eq!((entry.folder.as_str(), entry.path.as_str()), ("Orders", "Shop/Orders/One - order.yml"));
    let saved = library.read(&entry.path).unwrap();
    assert_eq!(saved.headers[1], field("Authorization", "Bearer {{token}}"));
    assert_eq!(library.variables(&id).unwrap(), [Variable { name: "token".into(), value: String::new(), secret: true }]);

    let everything: String = walk(folder.path()).iter().map(|f| std::fs::read_to_string(f).unwrap()).collect();
    assert!(!everything.contains("dTpw") && !everything.contains("s3cret"));

    // A second import never makes a second Shop.
    assert!(library.import(" shop", None, &found.requests, &[], false).is_err());
    assert_eq!(library.already_saved(&id, &found.requests).unwrap().len(), 5);
    let mut changed = found.requests.clone();
    changed[0].url = "https://new.test".into();
    changed[1].name = "Remove".into();
    let done = library.import("", Some(&id), &changed, &[], false).unwrap();
    assert_eq!((done.added, done.kept, done.replaced.len()), (1, 4, 0));
    assert_eq!(library.read(&entry.path).unwrap(), saved, "what was there is kept");
    let done = library.import("", Some(&id), &changed, &[], true).unwrap();
    assert_eq!((done.added, done.kept, done.replaced.len()), (0, 0, 5));
    assert_eq!(library.read(&entry.path).unwrap().url, "https://new.test");
    let all = library.collections().unwrap();
    assert_eq!((all.len(), all[0].requests.len()), (1, 6));
}

#[test]
fn names_are_never_repeated() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path());
    let id = library.create("Demo").unwrap();
    assert!(library.create("demo ").is_err());
    let first = library.save_new(&id, &[], &request("Get"), false).unwrap();
    assert!(library.save_new(&id, &[], &request("get"), false).is_err());
    // The same name in another folder is another request.
    library.save_new(&id, &["Sub".into()], &request("Get"), false).unwrap();
    let other = Saved { url: "https://b.test".into(), ..request("Get") };
    assert_eq!(library.save_new(&id, &[], &other, true).unwrap().path, first.path);
    assert_eq!(library.read(&first.path).unwrap(), other);

    // Repeats inside one import get a number that nothing else uses.
    let named = |name: &str| ImportedRequest {
        name: name.into(),
        folder: vec![],
        method: "GET".into(),
        url: "https://a.test".into(),
        headers: vec![],
        body: String::new(),
    };
    let twice = ["Ping", "Ping", "Ping 2", "ping"].map(named);
    let done = library.import("Twice", None, &twice, &[], false).unwrap();
    assert_eq!((done.added, done.numbered), (4, 2));
    let names = || -> Vec<String> {
        let all = library.collections().unwrap();
        all.iter().find(|c| c.name == "Twice").unwrap().requests.iter().map(|r| r.name.clone()).collect()
    };
    assert_eq!(names(), ["Ping 2", "Ping 3", "Ping", "ping 4"]);
    assert_eq!(library.import("", Some("Twice"), &twice, &[], true).unwrap().replaced.len(), 4);
    assert_eq!(names().len(), 4, "importing it again finds the numbered ones");
}

#[test]
fn only_an_empty_collection_can_be_deleted() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path());
    let id = library.create("Demo").unwrap();
    let stored = library.save_new(&id, &["Sub".into()], &request("Get"), false).unwrap();
    library.set_variables(&id, &[Variable { name: "a".into(), value: "1".into(), secret: false }]).unwrap();
    assert!(!library.collections().unwrap()[0].empty);
    assert!(library.delete_collection(&id).is_err());
    library.delete(&stored.path).unwrap();
    assert!(library.collections().unwrap()[0].empty);

    // A damaged request isn't thrown away unseen.
    let damaged = folder.path().join("Demo/Broken.yml");
    std::fs::write(&damaged, "info: [").unwrap();
    assert!(!library.collections().unwrap()[0].empty);
    assert!(library.delete_collection(&id).is_err() && damaged.exists());
    std::fs::remove_file(&damaged).unwrap();
    assert!(!library.delete_collection(&id).unwrap());
    assert!(!folder.path().join("Demo").exists());

    // Files from elsewhere stay.
    let id = library.create("Notes").unwrap();
    std::fs::write(folder.path().join("Notes/readme.txt"), "mine").unwrap();
    assert!(library.delete_collection(&id).unwrap());
    assert!(folder.path().join("Notes/readme.txt").exists() && library.collections().unwrap().is_empty());
    assert!(library.delete_collection("../x").is_err() && library.delete_collection(&id).is_err());
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let paths = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    paths.flat_map(|p| if p.is_dir() { walk(&p) } else { vec![p] }).collect()
}

#[test]
fn saving_keeps_what_other_apps_wrote() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path());
    let id = library.create("Mine").unwrap();
    let path = format!("{id}/Get.yml");
    let original = "info:\n  name: Get\n  type: http\n  seq: 4\nhttp:\n  method: GET\n  url: https://a.test\n  headers:\n  - name: On\n    value: '1'\n  - name: Off\n    value: '2'\n    disabled: true\n  body:\n    type: multipart-form\n    data:\n    - name: f\n  auth: inherit\nruntime:\n  scripts:\n  - type: tests\n    code: expect(1)\n";
    std::fs::write(folder.path().join(&path), original).unwrap();
    let mut saved = library.read(&path).unwrap();
    assert_eq!(saved.headers, [field("On", "1")]);
    saved.url = "https://b.test".into();
    library.update(&path, &saved).unwrap();
    let text = std::fs::read_to_string(folder.path().join(&path)).unwrap();
    let mut expected: serde_yaml_ng::Value = serde_yaml_ng::from_str(original).unwrap();
    expected["http"]["url"] = "https://b.test".into();
    assert_eq!(serde_yaml_ng::from_str::<serde_yaml_ng::Value>(&text).unwrap(), expected);
}

#[test]
fn module_requests_keep_their_fields() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path());
    let id = library.create("Mine").unwrap();
    let fields = [("message".to_string(), "{}".to_string()), ("proto".into(), "line\nline".into())].into();
    let saved = Saved { kind: "grpc".into(), method: String::new(), fields, ..request("Call") };
    let stored = library.save_new(&id, &[], &saved, false).unwrap();
    assert_eq!(library.read(&stored.path).unwrap(), saved);
}

#[test]
fn names_and_paths_cannot_escape_the_library() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path().join("lib"));
    let id = library.create("../..\\up").unwrap();
    std::fs::write(folder.path().join("outside.yml"), "info: {type: http}\nhttp: {url: x}").unwrap();
    for bad in ["../outside.yml", "/etc/hosts", "", "."] {
        assert!(library.read(bad).is_err() && library.delete(bad).is_err(), "{bad}");
    }
    let odd = ["..".to_string(), "a/b".into(), "NUL".into()];
    let stored = library.save_new(&id, &odd, &request("con.txt"), false).unwrap();
    assert_eq!(stored.path, format!("{id}/Untitled/a-b/NUL_/con.txt_.yml"));
    assert_eq!(library.save_new(&id, &odd, &request("CON-txt"), false).unwrap().path.ends_with("yml"), true);
    assert!(library.delete(&format!("{id}/opencollection.yml")).is_err(), "only requests can be deleted");
}

#[tokio::test]
async fn every_published_module_installs() {
    let folder = tempfile::tempdir().unwrap();
    let modules = Modules::open(folder.path()).unwrap();
    let host = Host::new().unwrap();
    let names = ["events", "graphql", "grpc", "import-curl", "import-postman", "soap", "websocket"];
    for name in names {
        let proposal = modules.propose_bytes(&host, &package(name), "test", false).unwrap();
        modules.confirm(&proposal.sha256).unwrap();
    }
    assert_eq!(modules.installed().unwrap().len(), names.len());
    // An importer's code can't pass as a request type, or the other way round.
    let manifest = std::fs::read(repo().join("modules/soap/module.json")).unwrap();
    assert!(modules.propose_bytes(&host, &pack(&manifest, &wasm("import_curl")), "test", false).is_err());
    let manifest = std::fs::read(repo().join("modules/import-curl/module.json")).unwrap();
    assert!(modules.propose_bytes(&host, &pack(&manifest, &wasm("soap")), "test", false).is_err());
}
