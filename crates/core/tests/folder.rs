use std::fs;
use std::path::Path;

use tempfile::tempdir;
use reqzap_core::folder::{move_collections, prepare, Choice};
use reqzap_core::library::Library;

fn library(root: &Path, names: &[&str]) -> Library {
    let library = Library::open(root);
    for name in names {
        library.create(name).unwrap();
    }
    library
}

fn names(library: &Library) -> Vec<String> {
    library.collections().unwrap().into_iter().map(|c| c.name).collect()
}

#[test]
fn remembers_a_folder_until_it_is_forgotten() {
    let dir = tempdir().unwrap();
    let choice = Choice::at(dir.path().join("app/library-folder.txt"));
    assert_eq!(choice.read().unwrap(), None);
    let folder = dir.path().join("My süße 日本 & files");
    choice.write(Some(&folder)).unwrap();
    assert_eq!(choice.read().unwrap(), Some(folder));
    // The Windows uninstaller expects this exact form.
    let bytes = fs::read(dir.path().join("app/library-folder.txt")).unwrap();
    assert_eq!(bytes[..2], [0xff, 0xfe]);
    assert_ne!(bytes[bytes.len() - 2..], [b'\n', 0]);
    choice.write(None).unwrap();
    choice.write(None).unwrap();
    assert_eq!(choice.read().unwrap(), None);
}

#[test]
fn moves_collections_with_their_files_and_nothing_else() {
    let dir = tempdir().unwrap();
    let old = library(&dir.path().join("old"), &["Shop", "Bank"]);
    fs::create_dir_all(old.root().join("Shop/.git")).unwrap();
    fs::write(old.root().join("Shop/.git/HEAD"), "x").unwrap();
    fs::create_dir(old.root().join("Photos")).unwrap();
    fs::write(old.root().join("note.txt"), "mine").unwrap();
    let new = library(&dir.path().join("new"), &["Other"]);

    let moved = move_collections(&old, &new).unwrap();
    assert_eq!(moved.places().len(), 2);
    assert!(!moved.finish());
    assert_eq!(names(&new), ["Bank", "Other", "Shop"]);
    assert!(new.root().join("Shop/.git/HEAD").is_file());
    assert!(names(&old).is_empty());
    assert!(old.root().join("Photos").is_dir() && old.root().join("note.txt").is_file());
}

#[test]
fn moves_everything_or_nothing() {
    let dir = tempdir().unwrap();
    let old = library(&dir.path().join("old"), &["Bank", "Shop"]);
    let new = library(&dir.path().join("new"), &["shop"]);
    assert!(move_collections(&old, &new).err().unwrap().to_string().contains("already has Shop"));
    assert_eq!(names(&old), ["Bank", "Shop"]);

    let empty = library(&dir.path().join("empty"), &[]);
    fs::create_dir(empty.root()).unwrap();
    move_collections(&old, &empty).unwrap().undo();
    assert_eq!(names(&old), ["Bank", "Shop"]);
    assert!(names(&empty).is_empty());
}

/// Linux has a second file system here, which stands for another drive.
#[cfg(target_os = "linux")]
#[test]
fn moves_to_another_drive() {
    use std::os::unix::fs::MetadataExt;
    let (dir, Ok(other)) = (tempdir().unwrap(), tempfile::tempdir_in("/dev/shm")) else { return };
    if fs::metadata(dir.path()).unwrap().dev() == fs::metadata(other.path()).unwrap().dev() {
        return;
    }
    let old = library(&dir.path().join("old"), &["Bank", "Shop"]);
    let new = library(other.path(), &[]);
    // A link can't be copied faithfully, so nothing moves.
    std::os::unix::fs::symlink("/nowhere", old.root().join("Shop/link")).unwrap();
    assert!(move_collections(&old, &new).is_err());
    assert_eq!(names(&old), ["Bank", "Shop"]);
    assert_eq!(fs::read_dir(new.root()).unwrap().count(), 0);

    fs::remove_file(old.root().join("Shop/link")).unwrap();
    let moved = move_collections(&old, &new).unwrap();
    // The originals stay until the change is certain.
    assert_eq!(names(&old), ["Bank", "Shop"]);
    assert!(!moved.finish());
    assert!(names(&old).is_empty());
    assert_eq!(names(&new), ["Bank", "Shop"]);
}

#[test]
fn refuses_folders_that_cannot_work() {
    let dir = tempdir().unwrap();
    let library = library(dir.path(), &["Shop"]);
    for bad in ["", "requests", "../requests"] {
        assert!(prepare(bad).is_err(), "{bad}");
    }
    let inside = library.root().join("Shop/deeper");
    assert!(prepare(inside.to_str().unwrap()).unwrap_err().to_string().contains("is a collection"));
    assert!(!inside.exists());
    let file = dir.path().join("file");
    fs::write(&file, "").unwrap();
    assert!(prepare(file.to_str().unwrap()).is_err());
    let good = dir.path().join("a/b");
    assert_eq!(prepare(&format!(" {}/ ", good.display())).unwrap(), good);
    assert_eq!(fs::read_dir(good).unwrap().count(), 0);
}
