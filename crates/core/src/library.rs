//! Saved requests: one readable YAML file each, in folders the person can keep in Git.
//!
//! HTTP requests follow the OpenCollection layout. Requests for a module keep the
//! module's id as their type and its inputs under `module`. Parts of a file that
//! Reqzap doesn't know are left as they were.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_yaml_ng::{Mapping, Value};

use crate::host::ImportedRequest;
use crate::http::Field;

pub(crate) const ROOT_FILE: &str = "opencollection.yml";
const FOLDER_FILE: &str = "folder.yml";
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
    /// No requests, and no file that might be one Reqzap can't read.
    pub empty: bool,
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

/// What an import did.
#[derive(Clone, Debug, Default, Serialize)]
pub struct ImportDone {
    pub collection: String,
    pub withheld: Vec<String>,
    pub added: usize,
    /// Requests left as they were, because one with the same name was already saved.
    pub kept: usize,
    /// Where the requests are that the import wrote over.
    pub replaced: Vec<String>,
    /// Requests that got a number, because the import had their name twice.
    pub numbered: usize,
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
            let empty = requests.is_empty() && !leftover_yaml(&dir, true);
            found.push(Collection { name, id, requests, empty });
        }
        found.sort_by_key(|c| c.name.to_lowercase());
        Ok(found)
    }

    pub fn read(&self, path: &str) -> Result<Saved> {
        let file = self.resolve(path)?;
        from_yaml(&read_yaml(&file)?).ok_or_else(|| anyhow!("{path} isn't a request"))
    }

    /// Creates an empty collection and returns its id. No two collections share a name.
    pub fn create(&self, name: &str) -> Result<String> {
        if name.trim().is_empty() {
            bail!("Give the collection a name");
        }
        for dir in folders(&self.root)? {
            let Ok(root) = read_yaml(&dir.join(ROOT_FILE)) else { continue };
            let taken = root["info"]["name"].as_str().map_or_else(|| file_name(&dir), String::from);
            if same_name(&taken) == same_name(name) {
                bail!("You already have a collection called {taken}");
            }
        }
        fs::create_dir_all(&self.root).with_context(|| format!("Can't create {}", self.root.display()))?;
        let dir = free_path(&self.root, &safe_name(name), "");
        fs::create_dir(&dir)?;
        let info = mapping([("name", name.trim().into())]);
        write_yaml(&dir.join(ROOT_FILE), &mapping([("opencollection", "1.0.0".into()), ("info", info)]))?;
        Ok(file_name(&dir))
    }

    /// Saves a request in a folder of a collection. When the folder already has a request with
    /// this name, that one is either replaced or left alone, and then this is an error.
    pub fn save_new(&self, collection: &str, folder: &[String], request: &Saved, replace: bool) -> Result<Stored> {
        let taken = self.taken(collection)?;
        match taken.get(&place(collection, folder, &request.name)) {
            Some(path) if replace => self.write(&self.resolve(path)?, Value::Null, request),
            Some(_) => bail!("There is already a request called {} here", request.name.trim()),
            None => self.add(collection, folder, request),
        }
    }

    fn add(&self, collection: &str, folder: &[String], request: &Saved) -> Result<Stored> {
        let mut dir = self.collection_dir(collection)?;
        dir.extend(folder_names(folder));
        fs::create_dir_all(&dir)?;
        let file = free_path(&dir, &safe_name(&request.name), ".yml");
        self.write(&file, Value::Null, request)
    }

    /// Where each saved request of a collection is, by its place and name.
    fn taken(&self, collection: &str) -> Result<HashMap<Place, String>> {
        let mut entries = Vec::new();
        collect(&self.collection_dir(collection)?, collection, "", &mut entries)?;
        let mut taken = HashMap::new();
        for entry in entries {
            let dir = entry.path.rsplit_once('/').map_or("", |(dir, _)| dir);
            taken.entry((dir.to_lowercase(), same_name(&entry.name))).or_insert(entry.path);
        }
        Ok(taken)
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

    /// Removes a collection that has no requests, with its variables. Files that Reqzap
    /// didn't make stay where they are. Returns whether there were any.
    pub fn delete_collection(&self, id: &str) -> Result<bool> {
        let dir = self.collection_dir(id)?;
        let mut requests = Vec::new();
        collect(&dir, id, "", &mut requests)?;
        if !requests.is_empty() {
            bail!("That collection still has requests in it");
        }
        if leftover_yaml(&dir, true) {
            bail!("The folder {} has files that Reqzap can't read, so nothing was deleted", dir.display());
        }
        let variables = dir.join(VARIABLES_FILE);
        if variables.exists() {
            fs::remove_file(variables)?;
        }
        fs::remove_file(dir.join(ROOT_FILE))?;
        remove_empty_folders(&dir);
        Ok(dir.exists())
    }

    /// The names of converted requests that a collection already has.
    pub fn already_saved(&self, collection: &str, requests: &[ImportedRequest]) -> Result<Vec<String>> {
        let taken = self.taken(collection)?;
        let names = distinct_names(requests);
        let known = requests.iter().zip(names).filter(|(r, name)| taken.contains_key(&place(collection, &r.folder, name)));
        Ok(known.map(|(_, name)| name).collect())
    }

    /// Saves converted requests, in a new collection called `name` or in an existing one.
    /// `replace` decides about requests that the existing one already has.
    pub fn import(
        &self,
        name: &str,
        into: Option<&str>,
        requests: &[ImportedRequest],
        variables: &[Variable],
        replace: bool,
    ) -> Result<ImportDone> {
        let id = match into {
            Some(id) => id.to_string(),
            None => self.create(if name.trim().is_empty() { "Imported" } else { name })?,
        };
        let taken = self.taken(&id)?;
        let mut done = ImportDone { collection: id.clone(), ..ImportDone::default() };
        for (r, name) in requests.iter().zip(distinct_names(requests)) {
            let there = taken.get(&place(&id, &r.folder, &name));
            if there.is_some() && !replace {
                done.kept += 1;
                continue;
            }
            done.numbered += usize::from(name != given_name(r));
            let saved = Saved {
                name,
                kind: "http".into(),
                method: r.method.clone(),
                url: r.url.clone(),
                headers: r.headers.clone(),
                body: r.body.clone(),
                fields: BTreeMap::new(),
            };
            let stored = match there {
                Some(path) => {
                    done.replaced.push(path.clone());
                    self.write(&self.resolve(path)?, Value::Null, &saved)?
                }
                None => {
                    done.added += 1;
                    self.add(&id, &r.folder, &saved)?
                }
            };
            done.withheld.extend(stored.withheld.into_iter().map(|h| format!("{}: {h}", saved.name)));
        }
        if !variables.is_empty() {
            self.set_variables(&id, variables)?;
        }
        Ok(done)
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

/// The folder a request is in and its name, in the form used to compare them.
type Place = (String, String);

fn place(collection: &str, folder: &[String], name: &str) -> Place {
    let path: Vec<String> = std::iter::once(collection.to_string()).chain(folder_names(folder)).collect();
    (path.join("/").to_lowercase(), same_name(name))
}

/// Names that differ only in capitals or outer spaces count as the same.
fn same_name(name: &str) -> String {
    name.trim().to_lowercase()
}

fn folder_names(folder: &[String]) -> impl Iterator<Item = String> + '_ {
    folder.iter().filter(|p| !p.trim().is_empty()).map(|p| safe_name(p))
}

fn given_name(request: &ImportedRequest) -> &str {
    Some(request.name.trim()).filter(|n| !n.is_empty()).unwrap_or("Untitled")
}

/// A name for each request, with a number where an import has one twice in the same folder.
fn distinct_names(requests: &[ImportedRequest]) -> Vec<String> {
    // Every given name is spoken for, so a number never takes the name of a later request.
    let given: HashSet<Place> = requests.iter().map(|r| place("", &r.folder, given_name(r))).collect();
    let mut used = HashSet::new();
    let mut next = HashMap::new();
    let name = |r: &ImportedRequest| {
        let name = given_name(r);
        let first = place("", &r.folder, name);
        if used.insert(first.clone()) {
            return name.to_string();
        }
        let n = next.entry(first).or_insert(2);
        loop {
            let numbered = format!("{name} {n}");
            *n += 1;
            let place = place("", &r.folder, &numbered);
            if !given.contains(&place) && used.insert(place) {
                return numbered;
            }
        }
    };
    requests.iter().map(name).collect()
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

/// Whether a folder without requests still has a YAML file that isn't one of the usual
/// extras. It may be a damaged request, or one that can't be read right now.
fn leftover_yaml(dir: &Path, top: bool) -> bool {
    let Ok(entries) = fs::read_dir(dir) else { return true };
    for entry in entries {
        let Ok(entry) = entry else { return true };
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.starts_with('.') || (top && name == "environments") {
            continue;
        }
        let path = entry.path();
        let extra = name == FOLDER_FILE || (top && name == ROOT_FILE);
        let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
        if (is_dir && leftover_yaml(&path, false)) || (!is_dir && !extra && path.extension().is_some_and(|e| e == "yml")) {
            return true;
        }
    }
    false
}

/// Removes a folder and the folders in it, as far as they hold nothing but folder settings.
fn remove_empty_folders(dir: &Path) {
    for sub in folders(dir).unwrap_or_default() {
        remove_empty_folders(&sub);
    }
    let only_settings = fs::read_dir(dir).is_ok_and(|mut all| all.all(|e| e.is_ok_and(|e| e.file_name() == FOLDER_FILE)));
    if only_settings {
        let _ = fs::remove_file(dir.join(FOLDER_FILE));
        // This only ever removes an empty folder.
        let _ = fs::remove_dir(dir);
    }
}

pub(crate) fn folders(dir: &Path) -> Result<Vec<PathBuf>> {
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

pub(crate) fn file_name(path: &Path) -> String {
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
