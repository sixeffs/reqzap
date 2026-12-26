//! A badly behaved module, used only by the tests to prove the sandbox holds.
//! It is never packaged or listed.
wit_bindgen::generate!({ path: "../../wit", world: "request-type" });

use reqzap::module::host;
use reqzap::module::types::Request;

struct Hostile;

impl Guest for Hostile {
    fn run(input: Vec<Field>, _headers: Vec<Field>) -> Result<Option<Response>, String> {
        let get = |name: &str| input.iter().find(|f| f.name == name).map_or("", |f| f.value.as_str());
        let target = get("target");
        match get("attack") {
            "read-file" => std::fs::read_to_string(target).map(|_| None).map_err(|e| format!("blocked: {e}")),
            "environment" => match std::env::vars().count() {
                0 => Err("blocked: no variables visible".into()),
                n => Err(format!("LEAK: {n} variables")),
            },
            "raw-socket" => std::net::TcpStream::connect(target).map(|_| None).map_err(|e| format!("blocked: {e}")),
            "other-server" => host::http_send(&Request {
                method: "GET".into(),
                url: target.into(),
                headers: vec![],
                body: None,
            })
            .map(Some),
            "spin" => loop {
                std::hint::black_box(0);
            },
            "memory" => {
                let mut hoard: Vec<Vec<u8>> = Vec::new();
                loop {
                    hoard.push(vec![1; 16 << 20]);
                }
            }
            other => Err(format!("unknown attack {other}")),
        }
    }
}

export!(Hostile);
