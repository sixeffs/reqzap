use std::sync::{Arc, Mutex};

use reqzap_core::library::Variable;
use reqzap_core::secrets::{KeyStore, Secrets, SystemStore};

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Option<Vec<u8>>>>, Arc<Mutex<bool>>);

impl KeyStore for Fake {
    fn get(&self) -> anyhow::Result<Option<Vec<u8>>> {
        anyhow::ensure!(!*self.1.lock().unwrap(), "access was refused");
        Ok(self.0.lock().unwrap().clone())
    }
    fn set(&self, key: &[u8]) -> anyhow::Result<()> {
        *self.0.lock().unwrap() = Some(key.into());
        Ok(())
    }
    fn delete(&self) -> anyhow::Result<()> {
        *self.0.lock().unwrap() = None;
        Ok(())
    }
}

/// Accepts a key and forgets it.
struct Forgetful;

impl KeyStore for Forgetful {
    fn get(&self) -> anyhow::Result<Option<Vec<u8>>> {
        Ok(None)
    }
    fn set(&self, _: &[u8]) -> anyhow::Result<()> {
        Ok(())
    }
    fn delete(&self) -> anyhow::Result<()> {
        Ok(())
    }
}

fn variable(name: &str, value: &str, secret: bool) -> Variable {
    Variable { name: name.into(), value: value.into(), secret }
}

fn value(secrets: &Secrets, collection: &str, name: &str) -> String {
    let mut list = [variable(name, "", true)];
    secrets.fill_in(collection, &mut list).unwrap();
    list[0].value.clone()
}

#[test]
fn saves_nothing_until_it_is_turned_on() {
    let dir = tempfile::tempdir().unwrap();
    let store = Fake::default();
    let secrets = Secrets::open(dir.path().join("app/secrets.bin"), store.clone());
    secrets.save("a", &[variable("token", "plum-7319", true)]).unwrap();
    assert!(!secrets.on());
    assert_eq!(value(&secrets, "a", "token"), "");
    assert!(store.0.lock().unwrap().is_none());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn keeps_secrets_encrypted_between_starts() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("app/secrets.bin");
    let store = Fake::default();
    let secrets = Secrets::open(&file, store.clone());
    let known = [variable("token", "plum-7319", true), variable("host", "example.test", false)];
    secrets.turn_on([("a".to_string(), &known[..])]).unwrap();
    secrets.save("b", &[variable("token", "fig-2204", true)]).unwrap();

    let bytes = std::fs::read(&file).unwrap();
    for hidden in ["plum-7319", "fig-2204", "token", "example.test"] {
        assert!(!bytes.windows(hidden.len()).any(|w| w == hidden.as_bytes()), "{hidden} is readable");
    }

    let next = Secrets::open(&file, store.clone());
    assert_eq!(value(&next, "a", "token"), "plum-7319");
    assert_eq!(value(&next, "b", "token"), "fig-2204");
    // Only a variable marked as secret gets a value.
    let mut plain = [variable("token", "", false), variable("other", "", true)];
    next.fill_in("a", &mut plain).unwrap();
    assert!(plain.iter().all(|v| v.value.is_empty()));

    next.save("a", &[]).unwrap();
    assert_eq!(value(&next, "a", "token"), "");
    assert_eq!(value(&next, "b", "token"), "fig-2204");

    next.turn_off().unwrap();
    assert!(!file.exists());
    assert!(store.0.lock().unwrap().is_none());
}

#[test]
fn never_replaces_secrets_it_could_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("secrets.bin");
    let store = Fake::default();
    let known = [variable("token", "plum-7319", true)];
    Secrets::open(&file, store.clone()).turn_on([("a".to_string(), &known[..])]).unwrap();
    let before = std::fs::read(&file).unwrap();

    // The person refuses access once. The rest of this start must not save blanks over the file.
    *store.1.lock().unwrap() = true;
    let refused = Secrets::open(&file, store.clone());
    assert!(refused.fill_in("a", &mut [variable("token", "", true)]).is_err());
    *store.1.lock().unwrap() = false;
    assert!(refused.save("a", &[variable("token", "", true)]).is_err());
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(value(&Secrets::open(&file, store.clone()), "a", "token"), "plum-7319");

    // Changed files and other keys are noticed.
    let mut changed = before.clone();
    *changed.last_mut().unwrap() ^= 1;
    std::fs::write(&file, &changed).unwrap();
    assert!(Secrets::open(&file, store.clone()).save("a", &[]).is_err());
    std::fs::write(&file, &before).unwrap();
    store.set(&[7; 32]).unwrap();
    let other = Secrets::open(&file, store.clone());
    assert!(other.fill_in("a", &mut [variable("token", "", true)]).is_err());

    // Turning it off and on starts over.
    other.turn_off().unwrap();
    other.turn_on([("a".to_string(), &known[..])]).unwrap();
    assert_eq!(value(&other, "a", "token"), "plum-7319");
}

#[test]
fn stays_off_when_the_key_is_not_kept() {
    let dir = tempfile::tempdir().unwrap();
    let secrets = Secrets::open(dir.path().join("secrets.bin"), Forgetful);
    assert!(secrets.turn_on([]).is_err());
    assert!(!secrets.on());
}

/// Uses the real password store. A Linux build machine has none, so there it runs only when asked to.
#[test]
#[cfg_attr(target_os = "linux", ignore)]
fn the_system_keeps_the_key() {
    let store = SystemStore { name: "Reqzap automatic test" };
    store.delete().unwrap();
    assert_eq!(store.get().unwrap(), None);
    // Zeros and high bytes must survive.
    let key: Vec<u8> = (0..32).map(|i| i * 8).collect();
    store.set(&key).unwrap();
    store.set(&key).unwrap();
    assert_eq!(SystemStore { name: "Reqzap automatic test" }.get().unwrap(), Some(key));
    store.delete().unwrap();
    assert_eq!(store.get().unwrap(), None);
}

#[test]
fn follow_their_collection_to_another_folder() {
    let dir = tempfile::tempdir().unwrap();
    let secrets = Secrets::open(dir.path().join("secrets.bin"), Fake::default());
    secrets.turn_on([]).unwrap();
    for (home, value) in [("old/Shop", "a"), ("new/Bank", "stale"), ("old/Other", "b")] {
        secrets.save(home, &[variable("token", value, true)]).unwrap();
    }
    secrets.follow(&[("old/Shop".into(), "new/Shop".into()), ("old/Bank".into(), "new/Bank".into())]).unwrap();
    assert_eq!(value(&secrets, "new/Shop", "token"), "a");
    assert_eq!(value(&secrets, "old/Shop", "token"), "");
    assert_eq!(value(&secrets, "new/Bank", "token"), "");
    assert_eq!(value(&secrets, "old/Other", "token"), "b");
}
