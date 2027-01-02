//! Reads collections and environments exported from Postman (format 2.0 and 2.1).
wit_bindgen::generate!({ path: "../../wit", world: "importer" });

use base64::Engine;
use serde_json::Value;
use reqzap::module::importing::ImportedRequest;
use reqzap::module::types::Field;

struct Postman;

impl Guest for Postman {
    fn convert(text: String) -> Result<Imported, String> {
        let file: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("This isn't a Postman file: {e}"))?;
        // Files fetched through Postman's API wrap the collection once more.
        let file = if file["collection"].is_object() { &file["collection"] } else { &file };
        if file["values"].is_array() {
            return Err("This is a Postman environment. Import the collection, then add these values under Variables".into());
        }
        let Some(items) = file["item"].as_array() else {
            return Err("This isn't a Postman collection. In Postman, export it as Collection v2.1".into());
        };
        let mut reader = Reader::default();
        reader.read(items, &[], &file["auth"]);
        if !blank(&file["event"]) {
            reader.scripts += 1;
        }
        Ok(Imported {
            name: string(&file["info"]["name"]),
            variables: enabled(&file["variable"]).map(|v| field(&name_of(v), &plain(&v["value"]))).collect(),
            notes: reader.notes(),
            requests: reader.requests,
        })
    }
}

#[derive(Default)]
struct Reader {
    requests: Vec<ImportedRequest>,
    scripts: usize,
    forms: Vec<String>,
    files: Vec<String>,
    auth: Vec<String>,
    /// Requests that use values Postman makes up itself, such as {{$guid}}.
    made_up: Vec<String>,
}

impl Reader {
    fn read(&mut self, items: &[Value], folder: &[String], outer_auth: &Value) {
        for item in items {
            let name = string(&item["name"]);
            if !blank(&item["event"]) {
                self.scripts += 1;
            }
            if let Some(inner) = item["item"].as_array() {
                let mut path = folder.to_vec();
                path.push(name);
                let auth = if item["auth"].is_object() { &item["auth"] } else { outer_auth };
                self.read(inner, &path, auth);
            } else if !item["request"].is_null() {
                self.request(name, folder, &item["request"], outer_auth);
            }
        }
    }

    fn request(&mut self, name: String, folder: &[String], request: &Value, outer_auth: &Value) {
        // The shortest form of a request is only its address.
        let address = if request.is_string() { request } else { &request["url"] };
        let mut url = if address.is_string() { string(address) } else { string(&address["raw"]) };
        if url.is_empty() {
            url = from_parts(address);
        }
        for variable in enabled(&address["variable"]) {
            let value = plain(&variable["value"]);
            if !value.is_empty() {
                url = replace_part(&url, &format!(":{}", name_of(variable)), &value);
            }
        }
        let mut headers: Vec<Field> =
            enabled(&request["header"]).map(|h| field(&string(&h["key"]), &plain(&h["value"]))).collect();

        let auth = if request["auth"].is_object() { &request["auth"] } else { outer_auth };
        self.sign_in(&name, auth, &mut headers, &mut url);

        let body = &request["body"];
        let has_type = headers.iter().any(|h| h.name.eq_ignore_ascii_case("content-type"));
        let (text, kind) = match body["mode"].as_str().filter(|_| body["disabled"] != true) {
            Some("raw") => {
                let kind = match body["options"]["raw"]["language"].as_str() {
                    Some("json") => "application/json",
                    Some("xml") => "application/xml",
                    _ => "",
                };
                (string(&body["raw"]), kind)
            }
            Some("urlencoded") => {
                let pairs = enabled(&body["urlencoded"]);
                let pairs = pairs.map(|p| format!("{}={}", encode(&string(&p["key"])), encode(&plain(&p["value"]))));
                (pairs.collect::<Vec<_>>().join("&"), "application/x-www-form-urlencoded")
            }
            Some("graphql") => {
                let variables = &body["graphql"]["variables"];
                let variables = match variables.as_str() {
                    Some(text) => serde_json::from_str(text).unwrap_or(Value::Object(Default::default())),
                    None => variables.clone(),
                };
                let content = serde_json::json!({ "query": body["graphql"]["query"], "variables": variables });
                (serde_json::to_string_pretty(&content).unwrap_or_default(), "application/json")
            }
            Some("formdata") => {
                self.forms.push(name.clone());
                (String::new(), "")
            }
            Some("file") => {
                self.files.push(name.clone());
                (String::new(), "")
            }
            _ => (String::new(), ""),
        };
        if !has_type && !text.is_empty() && !kind.is_empty() {
            headers.push(field("Content-Type", kind));
        }
        let texts = headers.iter().map(|h| h.value.as_str()).chain([url.as_str(), text.as_str()]);
        let mut made_up: Vec<&str> = texts.flat_map(made_up_values).collect();
        made_up.sort();
        made_up.dedup();
        if !made_up.is_empty() {
            self.made_up.push(format!("{name} ({})", made_up.join(", ")));
        }
        self.requests.push(ImportedRequest {
            name,
            folder: folder.to_vec(),
            method: request["method"].as_str().unwrap_or("GET").to_uppercase(),
            url,
            headers,
            body: text,
        });
    }

    fn sign_in(&mut self, name: &str, auth: &Value, headers: &mut Vec<Field>, url: &mut String) {
        let kind = auth["type"].as_str().unwrap_or("noauth");
        // Format 2.1 lists the settings; 2.0 keeps them in an object.
        let part = &auth[kind];
        let get = |key: &str| match part.as_array() {
            Some(list) => list.iter().find(|p| p["key"] == key).map_or(String::new(), |p| plain(&p["value"])),
            None => plain(&part[key]),
        };
        let header = match kind {
            "noauth" => return,
            "bearer" => field("Authorization", &format!("Bearer {}", get("token"))),
            "basic" => {
                let pair = format!("{}:{}", get("username"), get("password"));
                if pair.contains("{{") {
                    // Encoding would hide the variables, so this one needs a person.
                    self.auth.push(format!("{name} (basic, with variables)"));
                    return;
                }
                let coded = base64::engine::general_purpose::STANDARD.encode(pair);
                field("Authorization", &format!("Basic {coded}"))
            }
            "apikey" if get("in") == "query" => {
                url.push(if url.contains('?') { '&' } else { '?' });
                url.push_str(&format!("{}={}", get("key"), get("value")));
                return;
            }
            "apikey" => field(&get("key"), &get("value")),
            "oauth2" if !get("accessToken").trim().is_empty() => {
                let token = get("accessToken");
                if get("addTokenTo") == "queryParams" {
                    url.push(if url.contains('?') { '&' } else { '?' });
                    url.push_str(&format!("access_token={}", token.trim()));
                    return;
                }
                // Postman leaves the prefix out of the file when it is the usual one.
                let prefix = Some(get("headerPrefix")).filter(|p| !p.trim().is_empty()).unwrap_or("Bearer".into());
                field("Authorization", &format!("{} {}", prefix.trim(), token.trim()))
            }
            other => {
                self.auth.push(format!("{name} ({other})"));
                return;
            }
        };
        if !headers.iter().any(|h| h.name.eq_ignore_ascii_case(&header.name)) {
            headers.push(header);
        }
    }

    fn notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        if self.scripts > 0 {
            notes.push("Scripts and tests were left out. They need the testing module, which comes later".into());
        }
        for (list, what) in [
            (&self.forms, "Form bodies aren't supported yet, so these have no body"),
            (&self.files, "File bodies aren't supported yet, so these have no body"),
            (&self.auth, "These need their sign-in added by hand"),
            (&self.made_up, "Postman fills in some values by itself, which Reqzap can't. Replace them in these"),
        ] {
            if !list.is_empty() {
                notes.push(format!("{what}: {}", list.join(", ")));
            }
        }
        notes
    }
}

/// Puts an address together when the file has only its parts.
fn from_parts(address: &Value) -> String {
    let join = |part: &Value, mark: &str| match part.as_array() {
        Some(list) => {
            let words = list.iter().map(|p| if p.is_object() { plain(&p["value"]) } else { plain(p) });
            words.collect::<Vec<_>>().join(mark)
        }
        None => plain(part),
    };
    let host = join(&address["host"], ".");
    if host.is_empty() {
        return String::new();
    }
    let protocol = string(&address["protocol"]);
    let mut url = match protocol.trim_end_matches("://") {
        // The variable usually holds the protocol as well.
        "" if host.starts_with("{{") || host.contains("://") => host,
        "" => format!("http://{host}"),
        protocol => format!("{protocol}://{host}"),
    };
    let port = plain(&address["port"]);
    if !port.is_empty() {
        url.push_str(&format!(":{port}"));
    }
    let path = join(&address["path"], "/");
    if !path.is_empty() {
        url.push_str(&format!("/{}", path.trim_start_matches('/')));
    }
    let query = enabled(&address["query"]).map(|q| match &q["value"] {
        Value::Null => string(&q["key"]),
        value => format!("{}={}", string(&q["key"]), plain(value)),
    });
    let query = query.collect::<Vec<_>>().join("&");
    if !query.is_empty() {
        url.push_str(&format!("?{query}"));
    }
    let hash = string(&address["hash"]);
    if !hash.is_empty() {
        url.push_str(&format!("#{hash}"));
    }
    url
}

/// Every {{$name}} in a text.
fn made_up_values(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices("{{$").filter_map(|(at, _)| Some(&text[at..at + text[at..].find("}}")? + 2]))
}

/// Replaces a path part such as `:id`, but not `:idea`.
fn replace_part(url: &str, part: &str, value: &str) -> String {
    url.split('/')
        .map(|piece| {
            let end = piece.find(['?', '#']).unwrap_or(piece.len());
            if &piece[..end] == part { format!("{value}{}", &piece[end..]) } else { piece.into() }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn blank(value: &Value) -> bool {
    value.as_array().is_none_or(|list| {
        list.iter().all(|e| {
            let code = &e["script"]["exec"];
            code.as_array().map_or(code.as_str().unwrap_or("").trim().is_empty(), |lines| {
                lines.iter().all(|l| l.as_str().unwrap_or("").trim().is_empty())
            })
        })
    })
}

fn enabled(list: &Value) -> impl Iterator<Item = &Value> {
    list.as_array().into_iter().flatten().filter(|v| v["disabled"] != true)
}

fn name_of(variable: &Value) -> String {
    let key = string(&variable["key"]);
    if key.is_empty() { string(&variable["id"]) } else { key }
}

fn string(value: &Value) -> String {
    value.as_str().unwrap_or_default().into()
}

/// Text as it is, and numbers or true/false as they are written.
fn plain(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn field(name: &str, value: &str) -> Field {
    Field { name: name.into(), value: value.into() }
}

/// Encodes a form value but leaves {{variables}} readable.
fn encode(text: &str) -> String {
    let safe = |b: u8| b.is_ascii_alphanumeric() || b"-_.~{}".contains(&b);
    text.bytes().map(|b| if safe(b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

export!(Postman);
