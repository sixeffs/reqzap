//! The folder for saved requests: remembering another one, and moving collections there.

use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::library::{file_name, folders, Library, ROOT_FILE};

/// Remembers the folder the person chose. The Windows uninstaller reads the same file, which is
/// why it is UTF-16 with a byte order mark.
pub struct Choice {
    file: PathBuf,
}

impl Choice {
    pub fn at(file: impl Into<PathBuf>) -> Self {
        Self { file: file.into() }
    }

    /// Nothing when the person never chose one.
    pub fn read(&self) -> Result<Option<PathBuf>> {
        if !self.file.exists() {
            return Ok(None);
        }
        let bytes = fs::read(&self.file).with_context(|| format!("Can't read {}", self.file.display()))?;
        let units: Vec<u16> = bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        let text = String::from_utf16(&units).unwrap_or_default();
        let folder = PathBuf::from(text.trim_start_matches('\u{feff}').trim_end_matches(['\r', '\n']));
        if !folder.is_absolute() {
            bail!("{} doesn't hold a folder", self.file.display());
        }
        Ok(Some(folder))
    }

    pub fn write(&self, folder: Option<&Path>) -> Result<()> {
        let done = match folder.map(|f| f.to_str().context("Its name has characters that can't be saved")) {
            Some(text) => {
                let text = text?;
                let bytes: Vec<u8> = "\u{feff}".encode_utf16().chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect();
                let draft = self.file.with_extension("tmp");
                self.file.parent().map_or(Ok(()), fs::create_dir_all)
                    .and_then(|()| fs::write(&draft, bytes))
                    .and_then(|()| fs::rename(&draft, &self.file))
            }
            None if self.file.exists() => fs::remove_file(&self.file),
            None => Ok(()),
        };
        done.with_context(|| format!("Can't write {}", self.file.display()))
    }
}

/// Checks that requests can be saved in this folder, and creates it if needed.
pub fn prepare(typed: &str) -> Result<PathBuf> {
    let folder: PathBuf = Path::new(typed.trim()).components().collect();
    if !folder.is_absolute() || folder.components().any(|c| c == Component::ParentDir) {
        bail!("Enter the full path of a folder, or choose one with Browse");
    }
    if let Some(collection) = folder.ancestors().find(|f| f.join(ROOT_FILE).is_file()) {
        bail!("{} is a collection. Choose a folder that isn't inside one", collection.display());
    }
    fs::create_dir_all(&folder).with_context(|| format!("Can't create {}", folder.display()))?;
    let probe = folder.join(".write-test.tmp");
    fs::write(&probe, "").with_context(|| format!("Can't save files in {}", folder.display()))?;
    let _ = fs::remove_file(probe);
    Ok(folder)
}

pub fn same(a: &Path, b: &Path) -> bool {
    a == b || matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

/// Collections that are in their new place. Nothing is lost until `finish`, and `undo` puts them back.
#[derive(Default)]
pub struct Moved {
    done: Vec<Step>,
}

struct Step {
    from: PathBuf,
    to: PathBuf,
    /// On another drive, so the original is still there.
    copied: bool,
}

impl Moved {
    /// Where each collection was and is now.
    pub fn places(&self) -> Vec<(PathBuf, PathBuf)> {
        self.done.iter().map(|s| (s.from.clone(), s.to.clone())).collect()
    }

    pub fn undo(self) {
        for step in self.done.into_iter().rev() {
            let _ = if step.copied { fs::remove_dir_all(&step.to) } else { fs::rename(&step.to, &step.from) };
        }
    }

    /// Deletes the originals of copies. Returns whether any stayed behind.
    pub fn finish(self) -> bool {
        let copies = self.done.iter().filter(|s| s.copied);
        copies.filter(|s| fs::remove_dir_all(&s.from).is_err()).count() > 0
    }
}

/// Moves every collection, with all files in it, and nothing else. All of them move, or none.
pub fn move_collections(from: &Library, to: &Library) -> Result<Moved> {
    let mut moved = Moved::default();
    if same(from.root(), to.root()) {
        return Ok(moved);
    }
    let there = to.collections()?;
    let here = from.collections()?;
    for collection in &here {
        let taken = there.iter().any(|c| c.name.trim().to_lowercase() == collection.name.trim().to_lowercase());
        if taken || to.root().join(&collection.id).exists() {
            bail!("That folder already has {}. Choose an empty folder, or leave your requests where they are", collection.name);
        }
    }
    for dir in folders(from.root())?.into_iter().filter(|d| here.iter().any(|c| c.id == file_name(d))) {
        let target = to.root().join(file_name(&dir));
        let copied = fs::rename(&dir, &target).is_err();
        if copied {
            if let Err(error) = copy(&dir, &target) {
                let _ = fs::remove_dir_all(&target);
                moved.undo();
                return Err(error.context(format!("Can't move {}. Everything is still where it was", dir.display())));
            }
        }
        moved.done.push(Step { from: dir, to: target, copied });
    }
    Ok(moved)
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (kind, target) = (entry.file_type()?, to.join(entry.file_name()));
        if kind.is_dir() {
            copy(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), target)?;
        } else {
            bail!("{} is a link, which can't be moved to another drive", entry.path().display());
        }
    }
    Ok(())
}
