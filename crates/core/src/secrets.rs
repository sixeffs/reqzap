//! Keeps the values of secret variables between starts, if the person asks for it.
//!
//! They go into one encrypted file. Its key is random and stays in the system's own
//! place for passwords, so a copy of the file is useless on another computer or account.
//! The option is on for as long as the file exists.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use anyhow::{anyhow, bail, Context, Result};
use aws_lc_rs::aead::{Aad, Nonce, RandomizedNonceKey, AES_256_GCM, NONCE_LEN};
use aws_lc_rs::rand;

use crate::library::Variable;

/// Says what the file is, and is checked along with its contents.
const HEADER: &[u8] = b"secrets 1\n";
const KEY_LENGTH: usize = 32;

/// Secret values by collection, then by variable.
type Values = BTreeMap<String, BTreeMap<String, String>>;

/// Where the key is kept.
pub trait KeyStore: Send + Sync {
    /// Nothing when there is no key.
    fn get(&self) -> Result<Option<Vec<u8>>>;
    fn set(&self, key: &[u8]) -> Result<()>;
    fn delete(&self) -> Result<()>;
}

pub struct Secrets {
    file: PathBuf,
    store: Box<dyn KeyStore>,
    key: Mutex<KeyState>,
}

#[derive(Default)]
enum KeyState {
    #[default]
    NotAsked,
    Known(Vec<u8>),
    /// Asked once per start. Otherwise a value that couldn't be read could be saved over as blank.
    Failed(String),
}

impl Secrets {
    pub fn open(file: impl Into<PathBuf>, store: impl KeyStore + 'static) -> Self {
        Self { file: file.into(), store: Box::new(store), key: Mutex::default() }
    }

    /// Whether secrets are being saved.
    pub fn on(&self) -> bool {
        self.file.exists()
    }

    /// Starts saving with a new key and these values, by collection.
    pub fn turn_on<'a>(&self, known: impl IntoIterator<Item = (String, &'a [Variable])>) -> Result<()> {
        let mut state = self.lock();
        if self.on() {
            return Ok(());
        }
        let mut key = vec![0; KEY_LENGTH];
        rand::fill(&mut key).map_err(|_| anyhow!("Can't make a key"))?;
        self.store.set(&key)?;
        // Without a key that can be read back, everything saved now would be lost.
        if self.store.get()?.as_ref() != Some(&key) {
            bail!("This system didn't keep the key");
        }
        let values: Values =
            known.into_iter().map(|(collection, list)| (collection, secrets_in(list))).filter(|(_, v)| !v.is_empty()).collect();
        if let Err(error) = self.write(&key, &values) {
            let _ = self.store.delete();
            return Err(error);
        }
        *state = KeyState::Known(key);
        Ok(())
    }

    /// Deletes every saved value, and the key.
    pub fn turn_off(&self) -> Result<()> {
        let mut state = self.lock();
        if self.on() {
            fs::remove_file(&self.file).with_context(|| format!("Can't delete {}", self.file.display()))?;
        }
        *state = KeyState::NotAsked;
        // A key without its file opens nothing, so one that stays behind does no harm.
        let _ = self.store.delete();
        Ok(())
    }

    /// Fills in the saved values of a collection's secrets.
    pub fn fill_in(&self, collection: &str, variables: &mut [Variable]) -> Result<()> {
        let mut state = self.lock();
        if !self.on() || !variables.iter().any(|v| v.secret) {
            return Ok(());
        }
        let values = self.read(self.key(&mut state)?)?;
        let Some(saved) = values.get(collection) else { return Ok(()) };
        for variable in variables.iter_mut().filter(|v| v.secret && v.value.is_empty()) {
            if let Some(value) = saved.get(&variable.name) {
                variable.value.clone_from(value);
            }
        }
        Ok(())
    }

    /// Replaces what is saved for a collection. An empty list forgets it.
    pub fn save(&self, collection: &str, variables: &[Variable]) -> Result<()> {
        let mut state = self.lock();
        if !self.on() {
            return Ok(());
        }
        let key = self.key(&mut state)?;
        let mut values = self.read(key)?;
        let new = secrets_in(variables);
        let old = if new.is_empty() { values.remove(collection) } else { values.insert(collection.into(), new.clone()) };
        if old.unwrap_or_default() == new {
            return Ok(());
        }
        self.write(key, &values)
    }

    /// Follows collections to another place, given as pairs of old and new.
    pub fn follow(&self, moved: &[(String, String)]) -> Result<()> {
        let mut state = self.lock();
        if !self.on() || moved.is_empty() {
            return Ok(());
        }
        let key = self.key(&mut state)?;
        let old = self.read(key)?;
        let mut values = old.clone();
        for (from, to) in moved {
            // Whatever was saved for that place belonged to a collection that is gone.
            values.remove(to);
            if let Some(secrets) = values.remove(from) {
                values.insert(to.clone(), secrets);
            }
        }
        if values == old {
            return Ok(());
        }
        self.write(key, &values)
    }

    fn lock(&self) -> MutexGuard<'_, KeyState> {
        self.key.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn key<'a>(&self, state: &'a mut KeyState) -> Result<&'a [u8]> {
        if let KeyState::NotAsked = state {
            *state = match self.store.get() {
                Ok(Some(key)) => KeyState::Known(key),
                Ok(None) => KeyState::Failed("the key is gone".into()),
                Err(error) => KeyState::Failed(format!("{error:#}")),
            };
        }
        match state {
            KeyState::Known(key) => Ok(key),
            KeyState::Failed(reason) => Err(anyhow!("{reason}")),
            KeyState::NotAsked => unreachable!(),
        }
    }

    fn read(&self, key: &[u8]) -> Result<Values> {
        let bytes = fs::read(&self.file).with_context(|| format!("Can't read {}", self.file.display()))?;
        let damaged = || anyhow!("{} is damaged, or belongs to another key", self.file.display());
        let sealed = bytes.strip_prefix(HEADER).ok_or_else(damaged)?;
        let (nonce, sealed) = sealed.split_at_checked(NONCE_LEN).ok_or_else(damaged)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| damaged())?;
        let mut sealed = sealed.to_vec();
        let plain = cipher(key)?.open_in_place(nonce, Aad::from(HEADER), &mut sealed).map_err(|_| damaged())?;
        serde_json::from_slice(plain).map_err(|_| damaged())
    }

    /// Writes beside the file first, so a crash can't leave half of it behind.
    fn write(&self, key: &[u8], values: &Values) -> Result<()> {
        let mut sealed = serde_json::to_vec(values)?;
        let nonce = cipher(key)?
            .seal_in_place_append_tag(Aad::from(HEADER), &mut sealed)
            .map_err(|_| anyhow!("Can't encrypt the secrets"))?;
        let save = || {
            if let Some(folder) = self.file.parent() {
                fs::create_dir_all(folder)?;
            }
            let draft = self.file.with_extension("tmp");
            fs::write(&draft, [HEADER, nonce.as_ref(), &sealed].concat())?;
            fs::rename(&draft, &self.file)
        };
        save().with_context(|| format!("Can't write {}", self.file.display()))
    }
}

fn cipher(key: &[u8]) -> Result<RandomizedNonceKey> {
    RandomizedNonceKey::new(&AES_256_GCM, key).map_err(|_| anyhow!("the key isn't usable"))
}

fn secrets_in(variables: &[Variable]) -> BTreeMap<String, String> {
    let secrets = variables.iter().filter(|v| v.secret && !v.name.trim().is_empty() && !v.value.is_empty());
    secrets.map(|v| (v.name.trim().into(), v.value.clone())).collect()
}

/// Windows Credential Manager, the macOS Keychain, or the Secret Service on Linux.
pub struct SystemStore {
    /// What people see it called there.
    pub name: &'static str,
}

impl SystemStore {
    fn entry(&self) -> Result<keyring_core::Entry> {
        #[cfg(windows)]
        let (store, extra) = (
            windows_native_keyring_store::Store::new(),
            [("target", self.name), ("persistence", "Local")].into(),
        );
        #[cfg(target_os = "macos")]
        let (store, extra) = (apple_native_keyring_store::keychain::Store::new(), Default::default());
        #[cfg(target_os = "linux")]
        let (store, extra) = (zbus_secret_service_keyring_store::Store::new(), [("label", self.name)].into());

        let store: std::sync::Arc<keyring_core::CredentialStore> = store.map_err(unavailable)?;
        store.build(self.name, "key", Some(&extra)).map_err(unavailable)
    }
}

fn unavailable(error: keyring_core::Error) -> anyhow::Error {
    let place = if cfg!(windows) {
        "Windows Credential Manager"
    } else if cfg!(target_os = "macos") {
        "the macOS Keychain"
    } else {
        "a password store, such as GNOME Keyring or KWallet"
    };
    anyhow!("Can't use {place}: {error}")
}

impl KeyStore for SystemStore {
    fn get(&self) -> Result<Option<Vec<u8>>> {
        match self.entry()?.get_secret() {
            Ok(key) => Ok(Some(key)),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(error) => Err(unavailable(error)),
        }
    }

    fn set(&self, key: &[u8]) -> Result<()> {
        self.entry()?.set_secret(key).map_err(unavailable)
    }

    fn delete(&self) -> Result<()> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(error) => Err(unavailable(error)),
        }
    }
}
