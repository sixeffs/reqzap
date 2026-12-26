//! Saved requests: one readable YAML file each, in folders the person can keep in Git.
//!
//! HTTP requests follow the OpenCollection layout. Requests for a module keep the
//! module's id as their type and its inputs under `module`. Parts of a file that
//! Reqzap doesn't know are left as they were.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_yaml_ng::{Mapping, Value};

use crate::host::ImportedRequest;
use crate::http::Field;

const ROOT_FILE: &str = "opencollection.yml";
const VARIABLES_FILE: &str = "environments/Default.yml";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub name: String,
    /// "http" or the id of a module.
    pub kind: String,
    #[serde(default)]
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: Vec<Field>,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub requests: Vec<Entry>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    /// Location inside the library, always with forward slashes.
    pub path: String,
    pub folder: String,
    pub name: String,
    pub kind: String,
    pub method: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Stored {
    pub path: String,
    /// Headers whose secret values were left out of the file.
    pub withheld: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Variable {
    pub name: String,
    #[serde(default)]
    pub value: String,
    /// The value of a secret is never written to disk.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secret: bool,
}

pub struct Library {
    root: PathBuf,
}

impl Library {
    pub fn open(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn collections(&self) -> Result<Vec<Collection>> {
        let mut found = Vec::new();
        for dir in folders(&self.root)? {
            let Ok(root) = read_yaml(&dir.join(ROOT_FILE)) else { continue };
            let id = file_name(&dir);
            let mut requests = Vec::new();
            collect(&dir, &id, "", &mut requests)?;
            let name = root["info"]["name"].as_str().unwrap_or(&id).to_string();
            found.push(Collection { name, id, requests });
        }
        found.sort_by_key(|c| c.name.to_lowercase());
        Ok(found)
    }

    pub fn read(&self, path: &str) -> Result<Saved> {
        let file = self.resolve(path)?;
        from_yaml(&read_yaml(&file)?).ok_or_else(|| anyhow!("{path} isn't a request"))
    }

    /// Creates an empty collection and returns its id.
    pub fn create(&self, name: &str) -> Result<String> {
        if name.trim().is_empty() {
            bail!("Give the collection a name");
        }
        fs::create_dir_all(&self.root).with_context(|| format!("Can't create {}", self.root.display()))?;
        let dir = free_path(&self.root, &safe_name(name), "");
        fs::create_dir(&dir)?;
        let info = mapping([("name", name.trim().into())]);
        write_yaml(&dir.join(ROOT_FILE), &mapping([("opencollection", "1.0.0".into()), ("info", info)]))?;
        Ok(file_name(&dir))
    }

    pub fn save_new(&self, collection: &str, folder: &[String], request: &Saved) -> Result<Stored> {
        let mut dir = self.collection_dir(collection)?;
        for part in folder.iter().filter(|p| !p.trim().is_empty()) {
            dir.push(safe_name(part));
        }
        fs::create_dir_all(&dir)?;
        let file = free_path(&dir, &safe_name(&request.name), ".yml");
        self.write(&file, Value::Null, request)
    }

    pub fn update(&self, path: &str, request: &Saved) -> Result<Stored> {
        let file = self.resolve(path)?;
        let old = read_yaml(&file)?;
        self.write(&file, old, request)
    }

    pub fn delete(&self, path: &str) -> Result<()> {
        // Reading first makes sure only a request can be deleted, never another file.
        self.read(path)?;
        fs::remove_file(self.resolve(path)?)?;
        Ok(())
    }

    /// Saves converted requests as a new collection.
    pub fn import(&self, name: &str, requests: &[ImportedRequest], variables: &[Variable]) -> Result<(String, Vec<String>)> {
        let id = self.create(if name.trim().is_empty() { "Imported" } else { name })?;
        let mut withheld = Vec::new();
        for r in requests {
            let saved = Saved {
                name: if r.name.trim().is_empty() { "Untitled".into() } else { r.name.clone() },
                kind: "http".into(),
                method: r.method.clone(),
                url: r.url.clone(),
                headers: r.headers.clone(),
                body: r.body.clone(),
                fields: BTreeMap::new(),
            };
            let stored = self.save_new(&id, &r.folder, &saved)?;
            withheld.extend(stored.withheld.into_iter().map(|h| format!("{}: {h}", saved.name)));
        }
        if !variables.is_empty() {
            self.set_variables(&id, variables)?;
        }
        Ok((id, withheld))
    }

    pub fn variables(&self, collection: &str) -> Result<Vec<Variable>> {
        let file = self.collection_dir(collection)?.join(VARIABLES_FILE);
        if !file.exists() {
            return Ok(vec![]);
        }
        let list = read_yaml(&file)?["variables"].clone();
        serde_yaml_ng::from_value(list).with_context(|| format!("{VARIABLES_FILE} isn't readable"))
    }

    pub fn set_variables(&self, collection: &str, variables: &[Variable]) -> Result<()> {
        let file = self.collection_dir(collection)?.join(VARIABLES_FILE);
        let kept: Vec<Variable> = variables
            .iter()
            .filter(|v| !v.name.trim().is_empty())
            .map(|v| Variable {
                name: v.name.trim().into(),
                value: if v.secret { String::new() } else { v.value.clone() },
                secret: v.secret,
            })
            .collect();
        fs::create_dir_all(file.parent().unwrap())?;
        let mut yaml = read_yaml(&file).unwrap_or(mapping([("name", "Default".into())]));
        yaml["variables"] = serde_yaml_ng::to_value(kept)?;
        write_yaml(&file, &yaml)
    }

    fn write(&self, file: &Path, old: Value, request: &Saved) -> Result<Stored> {
        let mut withheld = Vec::new();
        write_yaml(file, &into_yaml(old, request, &mut withheld))?;
        let path = file.strip_prefix(&self.root)?;
        let path = path.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("/");
        Ok(Stored { path, withheld })
    }

    fn collection_dir(&self, id: &str) -> Result<PathBuf> {
        let dir = self.resolve(id)?;
        if id.contains('/') || !dir.join(ROOT_FILE).is_file() {
            bail!("That collection no longer exists");
        }
        Ok(dir)
    }

    /// Keeps every path inside the library.
    fn resolve(&self, path: &str) -> Result<PathBuf> {
        let relative = Path::new(path);
        if path.is_empty() || !relative.components().all(|c| matches!(c, Component::Normal(_))) {
            bail!("That location isn't inside the library");
        }
        Ok(self.root.join(relative))
    }
}

/// Headers that usually carry a password or token.
pub fn is_secret_header(name: &str) -> bool {
    let name = name.trim().to_ascii_lowercase();
    ["authorization", "cookie", "token", "secret", "password", "api-key", "apikey", "api_key", "credential"]
        .iter()
        .any(|word| name.contains(word))
}

/// A secret may be saved when it only names a variable, such as `Bearer {{token}}`.
fn only_placeholder(value: &str) -> bool {
    let value = value.trim();
    let value = ["Bearer ", "Basic ", "Token "].iter().find_map(|p| value.strip_prefix(p)).unwrap_or(value);
    value.is_empty() || (value.starts_with("{{") && value.ends_with("}}") && value.matches("{{").count() == 1)
}

fn into_yaml(old: Value, request: &Saved, withheld: &mut Vec<String>) -> Value {
    let mut yaml = if old.is_mapping() { old } else { Value::Mapping(Mapping::new()) };
    if !yaml["info"].is_mapping() {
        yaml["info"] = Value::Mapping(Mapping::new());
    }
    yaml["info"]["name"] = request.name.clone().into();
    yaml["info"]["type"] = request.kind.clone().into();

    let section = if request.kind == "http" { "http" } else { "module" };
    if !yaml[section].is_mapping() {
        yaml[section] = Value::Mapping(Mapping::new());
    }
    let part = &mut yaml[section];

    let mut headers = Vec::new();
    for header in request.headers.iter().filter(|h| !h.name.trim().is_empty()) {
        let mut value = header.value.clone();
        if is_secret_header(&header.name) && !only_placeholder(&value) {
            withheld.push(header.name.clone());
            value.clear();
        }
        headers.push(mapping([("name", header.name.clone().into()), ("value", value.into())]));
    }
    // Switched-off headers aren't shown in Reqzap, so keep them for other apps.
    let off = part["headers"].as_sequence().into_iter().flatten().filter(|h| h["disabled"] == Value::Bool(true));
    headers.extend(off.cloned().collect::<Vec<_>>());

    if request.kind == "http" {
        part["method"] = request.method.clone().into();
    }
    part["url"] = request.url.clone().into();
    set_or_remove(part, "headers", (!headers.is_empty()).then(|| Value::Sequence(headers)));
    if request.kind == "http" {
        // Leave a form or file body alone when nothing was typed over it.
        if !request.body.is_empty() || part["body"]["data"].is_string() {
            let json = serde_json::from_str::<serde_json::Value>(&request.body).is_ok();
            let kind = part["body"]["type"].as_str().filter(|k| ["json", "text", "xml"].contains(k)).map(String::from);
            let kind = kind.unwrap_or(if json { "json" } else { "text" }.into());
            let body = mapping([("type", kind.into()), ("data", request.body.clone().into())]);
            set_or_remove(part, "body", (!request.body.is_empty()).then_some(body));
        }
    } else {
        let fields = request.fields.iter().map(|(k, v)| (Value::from(k.clone()), Value::from(v.clone())));
        part["fields"] = Value::Mapping(fields.collect());
    }
    yaml
}

fn from_yaml(yaml: &Value) -> Option<Saved> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let kind = yaml["info"]["type"].as_str()?.to_string();
    let part = &yaml[if kind == "http" { "http" } else { "module" }];
    part.as_mapping()?;
    let headers = part["headers"].as_sequence().into_iter().flatten();
    let fields = part["fields"].as_mapping().into_iter().flatten();
    Some(Saved {
        name: text(&yaml["info"]["name"]),
        method: if kind == "http" { part["method"].as_str().unwrap_or("GET").to_uppercase() } else { String::new() },
        url: text(&part["url"]),
        headers: headers
            .filter(|h| h["disabled"] != Value::Bool(true))
            .map(|h| Field { name: text(&h["name"]), value: text(&h["value"]) })
            .collect(),
        body: text(&part["body"]["data"]),
        fields: fields.map(|(k, v)| (text(k), text(v))).collect(),
        kind,
    })
}

fn collect(dir: &Path, path: &str, folder: &str, found: &mut Vec<Entry>) -> Result<()> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)?.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.is_file()).collect();
    files.sort();
    for file in files {
        if file.extension().is_none_or(|e| e != "yml") {
            continue;
        }
        // Files that aren't requests, or are damaged, don't hide the rest.
        let Some(saved) = read_yaml(&file).ok().as_ref().and_then(from_yaml) else { continue };
        found.push(Entry {
            path: format!("{path}/{}", file_name(&file)),
            folder: folder.to_string(),
            name: saved.name,
            kind: saved.kind,
            method: saved.method,
        });
    }
    for sub in folders(dir)? {
        let name = file_name(&sub);
        if folder.is_empty() && name == "environments" {
            continue;
        }
        let inner = if folder.is_empty() { name.clone() } else { format!("{folder} / {name}") };
        collect(&sub, &format!("{path}/{name}"), &inner, found)?;
    }
    Ok(())
}

fn folders(dir: &Path) -> Result<Vec<PathBuf>> {
    if !dir.exists() {
        return Ok(vec![]);
    }
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).with_context(|| format!("Can't read {}", dir.display()))? {
        let entry = entry?;
        // Links are skipped, so a loop of links can't trap the app.
        if entry.file_type()?.is_dir() && !entry.file_name().to_string_lossy().starts_with('.') {
            found.push(entry.path());
        }
    }
    found.sort();
    Ok(found)
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// A name that works as a file on Windows, macOS and Linux.
fn safe_name(name: &str) -> String {
    let clean: String = name
        .trim()
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '-' } else { c })
        .take(80)
        .collect();
    let clean = clean.trim_matches(|c| c == '.' || c == ' ');
    let stem = clean.split('.').next().unwrap_or_default().trim().to_ascii_uppercase();
    let numbered = |p: &str| stem.strip_prefix(p).is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
    if clean.is_empty() {
        "Untitled".into()
    } else if ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || numbered("COM")
        || numbered("LPT")
        || ["opencollection", "folder", "environments"].contains(&clean.to_lowercase().as_str())
    {
        format!("{clean}_")
    } else {
        clean.into()
    }
}

fn free_path(dir: &Path, name: &str, extension: &str) -> PathBuf {
    let first = dir.join(format!("{name}{extension}"));
    if !first.exists() {
        return first;
    }
    (2..).map(|n| dir.join(format!("{name} {n}{extension}"))).find(|p| !p.exists()).unwrap()
}

fn read_yaml(file: &Path) -> Result<Value> {
    let text = fs::read_to_string(file).with_context(|| format!("Can't read {}", file.display()))?;
    serde_yaml_ng::from_str(&text).with_context(|| format!("{} isn't valid YAML", file.display()))
}

/// Writes beside the file first, so a crash can't leave half a request behind.
fn write_yaml(file: &Path, yaml: &Value) -> Result<()> {
    let draft = file.with_extension("yml.tmp");
    fs::write(&draft, serde_yaml_ng::to_string(yaml)?)?;
    fs::rename(&draft, file)?;
    Ok(())
}

fn mapping<const N: usize>(pairs: [(&str, Value); N]) -> Value {
    Value::Mapping(pairs.into_iter().map(|(k, v)| (k.into(), v)).collect())
}

fn set_or_remove(part: &mut Value, key: &str, value: Option<Value>) {
    match value {
        Some(value) => part[key] = value,
        None => drop(part.as_mapping_mut().and_then(|m| m.remove(key))),
    }
}
