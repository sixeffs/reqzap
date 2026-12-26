//! Fills `{{name}}` placeholders from a collection's variables.

use anyhow::{bail, Result};

use crate::http::Field;

/// Replaces every known placeholder. Values may use other variables, up to ten deep.
pub fn fill(text: &str, variables: &[Field]) -> String {
    let mut text = text.to_string();
    for _ in 0..10 {
        let next = pass(&text, variables);
        if next == text {
            break;
        }
        text = next;
    }
    text
}

/// Like `fill`, but stops when a placeholder has no value, because an address or
/// header that still holds one is always a mistake.
pub fn fill_all(text: &str, variables: &[Field]) -> Result<String> {
    let filled = fill(text, variables);
    if let Some((_, rest)) = filled.split_once("{{") {
        if let Some((name, _)) = rest.split_once("}}") {
            bail!("There is no value for {{{{{}}}}}. Add it under Variables", name.trim());
        }
    }
    Ok(filled)
}

fn pass(text: &str, variables: &[Field]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let Some(length) = rest[start..].find("}}") else { break };
        let name = rest[start + 2..start + length].trim();
        out.push_str(&rest[..start]);
        match variables.iter().find(|v| v.name == name) {
            Some(variable) => out.push_str(&variable.value),
            None => out.push_str(&rest[start..start + length + 2]),
        }
        rest = &rest[start + length + 2..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_known_names_and_reports_missing_ones() {
        let list = [("host", "https://{{name}}.test"), ("name", "api"), ("loop", "{{loop}}")]
            .map(|(name, value)| Field { name: name.into(), value: value.into() });
        assert_eq!(fill("{{ host }}/a?b={{name}}", &list), "https://api.test/a?b=api");
        assert_eq!(fill("{{other}} {{ {{name}}", &list), "{{other}} {{ {{name}}");
        assert_eq!(fill("{{loop}}", &list), "{{loop}}");
        assert!(fill_all("{{other}}", &list).unwrap_err().to_string().contains("{{other}}"));
        assert_eq!(fill_all("plain {", &list).unwrap(), "plain {");
    }
}
