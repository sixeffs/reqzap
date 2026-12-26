//! Reads a cURL command, such as one copied from a browser or API docs.
wit_bindgen::generate!({ path: "../../wit", world: "importer" });

use base64::Engine;
use reqzap::module::importing::ImportedRequest;
use reqzap::module::types::Field;

struct Curl;

/// Options that take a value but don't change what is sent.
const IGNORED_WITH_VALUE: [&str; 12] = [
    "-o", "--output", "-m", "--max-time", "--connect-timeout", "--retry", "-w", "--write-out", "-c", "--cookie-jar",
    "--max-redirs", "--retry-delay",
];
const IGNORED: [&str; 16] = [
    "-s", "--silent", "-S", "--show-error", "-v", "--verbose", "-i", "--include", "-L", "--location", "-f", "--fail",
    "--compressed", "-N", "--no-buffer", "--globoff",
];

impl Guest for Curl {
    fn convert(text: String) -> Result<Imported, String> {
        let text = text.trim().trim_start_matches("$ ");
        // Line breaks inside a command: \ in most shells, ^ on Windows, ` in PowerShell.
        let joined = ["\\", "^", "`"]
            .iter()
            .fold(text.replace("\r\n", "\n"), |t, mark| t.replace(&format!("{mark}\n"), " "));
        // Windows copies also put ^ before special characters.
        let windows = joined.contains("^\"");
        let joined = if windows { undo_carets(&joined) } else { joined };
        let words = shell_words::split(&joined).map_err(|_| "A quote is never closed in that command".to_string())?;
        let mut words = words.into_iter();
        if !words.next().is_some_and(|w| w == "curl" || w == "curl.exe") {
            return Err("Paste a command that starts with curl".into());
        }

        let (mut method, mut url, mut data) = (None, None, Vec::new());
        let (mut headers, mut notes): (Vec<Field>, Vec<String>) = (vec![], vec![]);
        let (mut as_query, mut json) = (false, false);
        while let Some(word) = words.next() {
            // Split joined forms: --request=GET, -XPOST and -H'...'.
            let (option, mut attached) = split_option(&word);
            let mut value = || attached.take().or_else(|| words.next()).ok_or(format!("{option} has no value"));
            match option.as_str() {
                "-X" | "--request" => method = Some(value()?.to_uppercase()),
                "--url" => url = Some(value()?),
                "-H" | "--header" => {
                    let line = value()?;
                    match line.split_once(':') {
                        Some((name, v)) => headers.push(field(name, v)),
                        None => notes.push(format!("Skipped a header that isn't readable: {line}")),
                    }
                }
                "-d" | "--data" | "--data-raw" | "--data-ascii" | "--data-binary" | "--data-urlencode" => {
                    let part = value()?;
                    if part.starts_with('@') && option != "--data-raw" {
                        notes.push(format!("Skipped the file {}: importers can't read files", &part[1..]));
                    } else if option == "--data-urlencode" {
                        let (name, v) = part.split_once('=').map_or((None, part.as_str()), |(n, v)| (Some(n), v));
                        let name = name.filter(|n| !n.is_empty()).map_or(String::new(), |n| format!("{n}="));
                        data.push(format!("{name}{}", encode(v)));
                    } else {
                        data.push(part);
                    }
                }
                "--json" => {
                    json = true;
                    data.push(value()?);
                }
                "-u" | "--user" => {
                    let coded = base64::engine::general_purpose::STANDARD.encode(value()?);
                    headers.push(field("Authorization", &format!("Basic {coded}")));
                }
                "-A" | "--user-agent" => headers.push(field("User-Agent", &value()?)),
                "-e" | "--referer" => headers.push(field("Referer", &value()?)),
                "-b" | "--cookie" => headers.push(field("Cookie", &value()?)),
                "-G" | "--get" => as_query = true,
                "-I" | "--head" => method = Some("HEAD".into()),
                "-F" | "--form" => notes.push(format!("Skipped the form field {}: forms aren't supported yet", value()?)),
                "-k" | "--insecure" => notes.push("Skipped --insecure: Reqzap always checks certificates".into()),
                o if IGNORED_WITH_VALUE.contains(&o) => drop(value()?),
                o if IGNORED.contains(&o) || is_ignored_group(o) => {}
                o if o.starts_with('-') && o.len() > 1 => notes.push(format!("Skipped {o}, which isn't supported")),
                _ if url.is_none() => url = Some(word),
                _ => notes.push(format!("Skipped {word}: only the first address is used")),
            }
        }

        let mut url = url.ok_or("The command has no address")?;
        if !url.contains("://") && !url.starts_with("{{") {
            url = format!("http://{url}");
        }
        let has = |headers: &[Field], name: &str| headers.iter().any(|h| h.name.eq_ignore_ascii_case(name));
        let mut body = data.join(if json { "" } else { "&" });
        if as_query && !body.is_empty() {
            url.push(if url.contains('?') { '&' } else { '?' });
            url.push_str(&std::mem::take(&mut body));
        } else if !body.is_empty() && !has(&headers, "content-type") {
            let kind = if json { "application/json" } else { "application/x-www-form-urlencoded" };
            headers.push(field("Content-Type", kind));
        }
        if json && !has(&headers, "accept") {
            headers.push(field("Accept", "application/json"));
        }
        let method = method.unwrap_or_else(|| if body.is_empty() { "GET" } else { "POST" }.into());
        let path = url.split("://").last().unwrap_or(&url).split(['?', '#']).next().unwrap_or_default();
        let name = path.trim_end_matches('/').to_string();
        Ok(Imported {
            name: name.clone(),
            requests: vec![ImportedRequest { name, folder: vec![], method, url, headers, body }],
            variables: vec![],
            notes,
        })
    }
}

fn field(name: &str, value: &str) -> Field {
    Field { name: name.trim().into(), value: value.trim().into() }
}

fn split_option(word: &str) -> (String, Option<String>) {
    if let Some((name, value)) = word.strip_prefix("--").and_then(|w| w.split_once('=')) {
        return (format!("--{name}"), Some(value.into()));
    }
    let takes_value = ["-X", "-H", "-d", "-u", "-A", "-e", "-b", "-F", "-o", "-m", "-w", "-c"];
    match word.get(..2) {
        Some(short) if word.len() > 2 && takes_value.contains(&short) => (short.into(), Some(word[2..].into())),
        _ => (word.into(), None),
    }
}

/// Short options run together, such as -sSL.
fn is_ignored_group(option: &str) -> bool {
    option.len() > 2 && !option.starts_with("--") && option.starts_with('-') && option[1..].chars().all(|c| "sSviLfN".contains(c))
}

fn undo_carets(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        out.extend(if c == '^' { chars.next() } else { Some(c) });
    }
    out
}

fn encode(text: &str) -> String {
    let safe = |b: u8| b.is_ascii_alphanumeric() || b"-_.~".contains(&b);
    text.bytes().map(|b| if safe(b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

export!(Curl);
