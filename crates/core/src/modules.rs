//! Finding, checking, installing and removing modules.
//!
//! A module file is a zip with `module.json` and `module.wasm`. It can also hold the licenses
//! of the code inside it, which the app ignores.

use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

use crate::host::Host;
use crate::http;

pub const API_VERSION: &str = "0.1";
const MAX_PACKAGE: usize = 20 * 1024 * 1024;
const MAX_LIST: usize = 2 * 1024 * 1024;
const MAX_WASM: u64 = 40 * 1024 * 1024;
const MAX_MANIFEST: u64 = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Permission {
    /// Talk to the server whose address the person typed, and no other.
    #[serde(rename = "network:entered-address")]
    EnteredAddress,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub api: String,
    pub publisher: String,
    pub description: String,
    #[serde(default)]
    pub permissions: Vec<Permission>,
    /// A module adds either a request type or an importer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_type: Option<RequestType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub importer: Option<Importer>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Importer {
    pub label: String,
    /// Tells the person what to paste or open.
    pub hint: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RequestType {
    pub label: String,
    /// Live types stay connected and show a message log.
    #[serde(default)]
    pub live: bool,
    /// A live type that only receives, so there is no box for sending messages.
    #[serde(default)]
    pub listen_only: bool,
    #[serde(default)]
    pub url_placeholder: String,
    #[serde(default)]
    pub fields: Vec<InputField>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputField {
    pub id: String,
    pub label: String,
    pub kind: FieldKind,
    /// Text the field starts with.
    #[serde(default)]
    pub initial: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    Text,
    Code,
    Json,
}

impl Manifest {
    fn check(&self) -> Result<()> {
        let id_ok = (2..=40).contains(&self.id.len())
            && self.id.starts_with(|c: char| c.is_ascii_lowercase())
            && self.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !id_ok || self.id == "http" {
            bail!("The module's id isn't valid");
        }
        if self.request_type.is_some() == self.importer.is_some() {
            bail!("A module must add either a request type or an importer");
        }
        if self.importer.is_some() && !self.permissions.is_empty() {
            bail!("Importers can't ask for permissions");
        }
        if self.api != API_VERSION {
            bail!("{} needs module API {}, and this app has {API_VERSION}", self.name, self.api);
        }
        Ok(())
    }
}

/// A list of modules: one static JSON file, `index.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Registry {
    pub modules: Vec<Listing>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Listing {
    pub id: String,
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub description: String,
    /// Filled in by the app with the place the list came from.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub repository: String,
    /// A full address, or a file next to the list.
    pub download: String,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Installed {
    pub manifest: Manifest,
    pub sha256: String,
    pub source: String,
    pub reviewed: bool,
}

/// What the person sees before agreeing to install.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub manifest: Manifest,
    pub sha256: String,
    pub source: String,
    pub reviewed: bool,
    pub replaces: Option<String>,
    pub new_permissions: Vec<Permission>,
}

struct Pending {
    installed: Installed,
    wasm: Vec<u8>,
}

pub struct Modules {
    dir: PathBuf,
    client: reqwest::Client,
    pending: Mutex<HashMap<String, Pending>>,
}

impl Modules {
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self> {
        let dir = dir.into();
        fs::create_dir_all(&dir).with_context(|| format!("Can't create {}", dir.display()))?;
        Ok(Self { dir, client: http::client()?, pending: Mutex::default() })
    }

    pub fn installed(&self) -> Result<Vec<Installed>> {
        let mut found = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            // Names starting with a dot are half-finished installs.
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            // One damaged module must not hide the others.
            if let Ok(module) = read_installed(&entry.path()) {
                found.push(module);
            }
        }
        found.sort_by(|a, b| a.manifest.name.cmp(&b.manifest.name));
        Ok(found)
    }

    pub fn load(&self, id: &str) -> Result<(Installed, Vec<u8>)> {
        let installed = self
            .installed()?
            .into_iter()
            .find(|m| m.manifest.id == id)
            .ok_or_else(|| anyhow!("{id} isn't installed"))?;
        let wasm = fs::read(self.dir.join(&installed.manifest.id).join("module.wasm"))?;
        Ok((installed, wasm))
    }

    /// The modules a source offers.
    pub async fn list(&self, source: &Source) -> Result<Vec<Listing>> {
        if let Some(bytes) = self.fetch(&source.list, MAX_LIST).await? {
            let registry: Registry = serde_json::from_slice(&bytes).context("The module list isn't readable")?;
            return registry
                .modules
                .into_iter()
                .map(|module| {
                    let download = source.list.join(&module.download).context("The module list isn't readable")?;
                    // The list doesn't get to say who it comes from.
                    Ok(Listing { download: download.into(), repository: source.name.clone(), ..module })
                })
                .collect();
        }
        let Some(address) = &source.single else { bail!("There is no module list at {}", source.name) };
        let Some(bytes) = self.fetch(address, MAX_PACKAGE).await? else {
            bail!("No modules found in {}. It may be private, or its newest release has no modules", source.name);
        };
        let (manifest, _) = unpack(&bytes)?;
        Ok(vec![Listing {
            id: manifest.id,
            name: manifest.name,
            version: manifest.version,
            publisher: manifest.publisher,
            description: manifest.description,
            repository: source.name.clone(),
            download: address.to_string(),
            sha256: checksum(&bytes),
        }])
    }

    /// Downloads a module from a list and checks it against the checksum
    /// published there.
    pub async fn propose_listed(&self, host: &Host, listing: &Listing, reviewed: bool) -> Result<Proposal> {
        let address = Url::parse(&listing.download).context("That address isn't valid")?;
        let Some(bytes) = self.fetch(&address, MAX_PACKAGE).await? else {
            bail!("{} is no longer at {}. Load the list again", listing.name, listing.repository);
        };
        let actual = checksum(&bytes);
        if !actual.eq_ignore_ascii_case(&listing.sha256) {
            bail!("{} doesn't match its published checksum, so it was not installed", listing.name);
        }
        let proposal = self.propose_bytes(host, &bytes, &listing.repository, reviewed)?;
        if proposal.manifest.id != listing.id || proposal.manifest.version != listing.version {
            self.discard(&proposal.sha256);
            bail!("The file isn't the {} {} that the list promised", listing.name, listing.version);
        }
        Ok(proposal)
    }

    pub fn propose_bytes(&self, host: &Host, bytes: &[u8], source: &str, reviewed: bool) -> Result<Proposal> {
        let (manifest, wasm) = unpack(bytes)?;
        host.check(&manifest, &wasm).context("The module can't run in this version of the app")?;
        let previous = self.installed()?.into_iter().find(|m| m.manifest.id == manifest.id);
        let had = previous.as_ref().map(|p| p.manifest.permissions.clone()).unwrap_or_default();
        let sha256 = checksum(bytes);
        let proposal = Proposal {
            new_permissions: manifest.permissions.iter().filter(|p| !had.contains(p)).copied().collect(),
            replaces: previous.map(|p| p.manifest.version),
            manifest: manifest.clone(),
            sha256: sha256.clone(),
            source: source.to_string(),
            reviewed,
        };
        let installed = Installed { manifest, sha256: sha256.clone(), source: source.to_string(), reviewed };
        self.pending.lock().unwrap().insert(sha256, Pending { installed, wasm });
        Ok(proposal)
    }

    /// Installs exactly the file the person was shown.
    pub fn confirm(&self, sha256: &str) -> Result<Installed> {
        let pending = self
            .pending
            .lock()
            .unwrap()
            .remove(sha256)
            .ok_or_else(|| anyhow!("That install has expired. Start it again"))?;
        let id = &pending.installed.manifest.id;
        let fresh = self.dir.join(format!(".new-{id}"));
        let target = self.dir.join(id);
        if fresh.exists() {
            fs::remove_dir_all(&fresh)?;
        }
        fs::create_dir_all(&fresh)?;
        fs::write(fresh.join("module.wasm"), &pending.wasm)?;
        fs::write(fresh.join("installed.json"), serde_json::to_vec_pretty(&pending.installed)?)?;
        if target.exists() {
            fs::remove_dir_all(&target)?;
        }
        fs::rename(&fresh, &target)?;
        Ok(pending.installed)
    }

    pub fn discard(&self, sha256: &str) {
        self.pending.lock().unwrap().remove(sha256);
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        let (installed, _) = self.load(id)?;
        fs::remove_dir_all(self.dir.join(installed.manifest.id))?;
        Ok(())
    }

    /// Downloads a file, or gives `None` when there isn't one at that address.
    async fn fetch(&self, address: &Url, limit: usize) -> Result<Option<Vec<u8>>> {
        let local = matches!(address.host_str(), Some("127.0.0.1" | "localhost"));
        if address.scheme() != "https" && !local {
            bail!("Modules can only be downloaded over https");
        }
        let reply = self.client.get(address.clone()).send().await.map_err(|e| anyhow!(http::explain(&e)))?;
        if reply.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let reply = reply.error_for_status().map_err(|e| anyhow!(http::explain(&e)))?;
        let (bytes, cut) = http::read_limited(reply, limit).await?;
        if cut {
            bail!("The file is too large");
        }
        Ok(Some(bytes))
    }
}

fn read_installed(dir: &Path) -> Result<Installed> {
    let installed: Installed = serde_json::from_slice(&fs::read(dir.join("installed.json"))?)?;
    installed.manifest.check()?;
    if dir.file_name().and_then(|n| n.to_str()) != Some(installed.manifest.id.as_str()) {
        bail!("folder and id differ");
    }
    Ok(installed)
}

fn unpack(bytes: &[u8]) -> Result<(Manifest, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).context("This isn't a module file")?;
    let mut read = |name: &str, limit: u64| -> Result<Vec<u8>> {
        let entry = archive.by_name(name).with_context(|| format!("The module has no {name}"))?;
        let mut content = Vec::new();
        // The limit applies to unpacked bytes, whatever size the zip claims.
        entry.take(limit + 1).read_to_end(&mut content)?;
        if content.len() as u64 > limit {
            bail!("{name} is too large");
        }
        Ok(content)
    };
    let manifest: Manifest =
        serde_json::from_slice(&read("module.json", MAX_MANIFEST)?).context("module.json isn't valid")?;
    manifest.check()?;
    Ok((manifest, read("module.wasm", MAX_WASM)?))
}

pub fn checksum(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Where modules are downloaded from.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// "owner/repository", or the address of a list kept somewhere else.
    pub name: String,
    /// The module list. Files it names are looked up next to it.
    pub list: Url,
    /// Where a repository with one module and no list keeps that module.
    pub single: Option<Url>,
}

impl Source {
    /// Reads "owner/repo", a GitHub link, or the https address of a module list.
    pub fn parse(text: &str) -> Result<Self> {
        let text = text.trim().trim_end_matches('/');
        let github = ["https://github.com/", "https://www.github.com/", "github.com/"].iter().find_map(|p| text.strip_prefix(p));
        if github.is_none() && text.contains("://") {
            let list = Url::parse(text).context("That address isn't valid")?;
            return Ok(Self { name: text.into(), list, single: None });
        }
        let mut parts = github.unwrap_or(text).split('/');
        let valid = |s: &str| {
            !s.is_empty() && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        };
        match (parts.next(), parts.next().map(|repo| repo.trim_end_matches(".git"))) {
            (Some(owner), Some(repo)) if valid(owner) && valid(repo) => {
                // These links avoid the GitHub API, which allows only 60 requests
                // an hour without signing in.
                let files = Url::parse(&format!("https://github.com/{owner}/{repo}/releases/latest/download/"))?;
                Ok(Self {
                    name: format!("{owner}/{repo}"),
                    list: files.join("index.json")?,
                    single: Some(files.join("module.reqzap")?),
                })
            }
            _ => bail!("Enter a GitHub repository, such as owner/repository"),
        }
    }
}
