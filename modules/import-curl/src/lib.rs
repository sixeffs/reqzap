//! Reads a cURL command, such as one copied from a browser or API docs.
wit_bindgen::generate!({ path: "../../wit", world: "importer" });

use std::iter::Peekable;
use std::str::Chars;

use base64::Engine;
use reqzap::module::importing::ImportedRequest;
use reqzap::module::types::Field;

struct Curl;

/// Options that don't change what is sent, so nobody needs to hear that they were left out.
const IGNORED: [&str; 31] = [
    "-o", "--output", "-m", "--max-time", "--connect-timeout", "--retry", "-w", "--write-out", "-c", "--cookie-jar",
    "--max-redirs", "--retry-delay", "-s", "--silent", "-S", "--show-error", "-v", "--verbose", "-i", "--include", "-L",
    "--location", "-f", "--fail", "--compressed", "-N", "--no-buffer", "--globoff", "-g", "-#", "--progress-bar",
];
/// Short options that are followed by a value, as in -X POST or -XPOST.
const SHORT_WITH_VALUE: &str = "AbcCdDeEFHKmoPQrtTuUwxXyYz";
/// Long options that are followed by a value. Without this list, that value would look like the address.
const LONG_WITH_VALUE: &[&str] = &[
    "abstract-unix-socket", "alt-svc", "aws-sigv4", "cacert", "capath", "cert", "cert-type", "ciphers", "config",
    "connect-timeout", "connect-to", "continue-at", "cookie", "cookie-jar", "create-file-mode", "crlfile", "curves",
    "data", "data-ascii", "data-binary", "data-raw", "data-urlencode", "delegation", "dns-interface", "dns-ipv4-addr",
    "dns-ipv6-addr", "dns-servers", "doh-url", "dump-header", "ech", "egd-file", "engine", "etag-compare", "etag-save",
    "expect100-timeout", "form", "form-string", "ftp-account", "ftp-alternative-to-user", "ftp-method", "ftp-port",
    "ftp-ssl-ccc-mode", "happy-eyeballs-timeout-ms", "haproxy-clientip", "header", "hostpubmd5", "hostpubsha256", "hsts",
    "interface", "ip-tos", "ipfs-gateway", "json", "keepalive-cnt", "keepalive-time", "key", "key-type", "krb", "libcurl",
    "limit-rate", "local-port", "login-options", "mail-auth", "mail-from", "mail-rcpt", "max-filesize", "max-redirs",
    "max-time", "netrc-file", "noproxy", "oauth2-bearer", "output", "output-dir", "parallel-max", "pass", "pinnedpubkey",
    "preproxy", "proto", "proto-default", "proto-redir", "proxy", "proxy-cacert", "proxy-capath", "proxy-cert",
    "proxy-cert-type", "proxy-ciphers", "proxy-crlfile", "proxy-header", "proxy-key", "proxy-key-type", "proxy-pass",
    "proxy-pinnedpubkey", "proxy-service-name", "proxy-tls13-ciphers", "proxy-tlsauthtype", "proxy-tlspassword",
    "proxy-tlsuser", "proxy-user", "proxy1.0", "pubkey", "quote", "random-file", "range", "rate", "referer", "request",
    "request-target", "resolve", "retry", "retry-delay", "retry-max-time", "sasl-authzid", "service-name", "socks4",
    "socks4a", "socks5", "socks5-gssapi-service", "socks5-hostname", "speed-limit", "speed-time", "stderr",
    "telnet-option", "tftp-blksize", "time-cond", "tls-max", "tls13-ciphers", "tlsauthtype", "tlspassword", "tlsuser",
    "trace", "trace-ascii", "trace-config", "unix-socket", "upload-file", "url", "url-query", "user", "user-agent",
    "variable", "vlan-priority", "write-out",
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
        let words = shell_words::split(&plain_quotes(&joined)).map_err(|_| "A quote is never closed in that command".to_string())?;
        let mut words = words.into_iter();
        if !words.next().is_some_and(|w| w == "curl" || w == "curl.exe") {
            return Err("Paste a command that starts with curl".into());
        }

        let (mut method, mut url, mut data) = (None, None, Vec::new());
        let (mut headers, mut notes): (Vec<Field>, Vec<String>) = (vec![], vec![]);
        let (mut as_query, mut json) = (false, false);
        while let Some(word) = words.next() {
            if !word.starts_with('-') || word == "-" {
                match url {
                    None => url = Some(word),
                    Some(_) => notes.push(format!("Skipped {word}: only the first address is used")),
                }
                continue;
            }
            for (option, attached) in split_options(&word) {
                let needs_value = match option.strip_prefix("--") {
                    Some(long) => LONG_WITH_VALUE.contains(&long),
                    None => SHORT_WITH_VALUE.contains(&option[1..]),
                };
                let given = if needs_value { attached.or_else(|| words.next()) } else { None };
                let value = || given.ok_or(format!("{option} has no value"));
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
                    "-F" | "--form" | "--form-string" => notes.push(format!("Skipped the form field {}: forms aren't supported yet", value()?)),
                    "-k" | "--insecure" => notes.push("Skipped --insecure: Reqzap always checks certificates".into()),
                    "--oauth2-bearer" => headers.push(field("Authorization", &format!("Bearer {}", value()?))),
                    o if IGNORED.contains(&o) => {}
                    o => notes.push(format!("Skipped {o}, which isn't supported")),
                }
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

/// Takes apart --request=GET, -XPOST and short options that run together, such as -sSLX.
fn split_options(word: &str) -> Vec<(String, Option<String>)> {
    if let Some(long) = word.strip_prefix("--") {
        return vec![match long.split_once('=') {
            Some((name, value)) => (format!("--{name}"), Some(value.into())),
            None => (word.into(), None),
        }];
    }
    let mut options = Vec::new();
    for (at, letter) in word.char_indices().skip(1) {
        let rest = &word[at + letter.len_utf8()..];
        if SHORT_WITH_VALUE.contains(letter) {
            options.push((format!("-{letter}"), Some(rest.to_string()).filter(|r| !r.is_empty())));
            break;
        }
        options.push((format!("-{letter}"), None));
    }
    options
}

/// Rewrites Bash's $'...' as '...'. Browsers use it for text with line breaks, quotes or exclamation marks.
fn plain_quotes(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    let mut quote = None;
    while let Some(c) = chars.next() {
        match (quote, c) {
            (None, '$') if chars.peek() == Some(&'\'') => {
                chars.next();
                let Some(content) = unescape(&mut chars) else {
                    // It is never closed. The next step says so.
                    out.push('\'');
                    break;
                };
                out.push_str(&format!("'{}'", content.replace('\'', "'\\''")));
                continue;
            }
            (None | Some('"'), '\\') => {
                out.push(c);
                out.extend(chars.next());
                continue;
            }
            (None, '\'' | '"') => quote = Some(c),
            (Some(open), _) if open == c => quote = None,
            _ => {}
        }
        out.push(c);
    }
    out
}

/// Reads the inside of $'...' up to its closing quote.
fn unescape(chars: &mut Peekable<Chars>) -> Option<String> {
    let mut out: Vec<u8> = Vec::new();
    // Browsers write a character beyond U+FFFF as two halves.
    let mut half = None;
    loop {
        let c = chars.next()?;
        if c == '\'' {
            return Some(String::from_utf8_lossy(&out).into_owned());
        }
        let first_half = half.take();
        let mut put = |c: char| out.extend(c.encode_utf8(&mut [0; 4]).bytes());
        if c != '\\' {
            put(c);
            continue;
        }
        let kind = chars.next()?;
        match kind {
            'n' => put('\n'),
            't' => put('\t'),
            'r' => put('\r'),
            'a' => put('\x07'),
            'b' => put('\x08'),
            'e' | 'E' => put('\x1b'),
            'f' => put('\x0c'),
            'v' => put('\x0b'),
            '\\' | '\'' | '"' | '?' => put(kind),
            'x' => match digits(chars, 16, 2) {
                Some(byte) => out.push(byte as u8),
                None => out.extend(b"\\x"),
            },
            '0'..='7' => {
                let mut byte = kind as u32 - '0' as u32;
                for _ in 0..2 {
                    let Some(digit) = digits(chars, 8, 1) else { break };
                    byte = byte * 8 + digit;
                }
                out.push(byte as u8);
            }
            'u' | 'U' => match digits(chars, 16, if kind == 'u' { 4 } else { 8 }) {
                Some(code @ 0xd800..=0xdbff) => half = Some(code),
                Some(code) => {
                    let code = match first_half {
                        Some(first) if (0xdc00..=0xdfff).contains(&code) => 0x10000 + ((first - 0xd800) << 10) + (code - 0xdc00),
                        _ => code,
                    };
                    put(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER));
                }
                None => {
                    put('\\');
                    put(kind);
                }
            },
            other => {
                put('\\');
                put(other);
            }
        }
    }
}

/// Reads up to `most` digits.
fn digits(chars: &mut Peekable<Chars>, base: u32, most: usize) -> Option<u32> {
    let mut value = None;
    for _ in 0..most {
        let Some(digit) = chars.peek().and_then(|c| c.to_digit(base)) else { break };
        value = Some(value.unwrap_or(0) * base + digit);
        chars.next();
    }
    value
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
