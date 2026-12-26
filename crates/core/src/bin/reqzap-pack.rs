//! Packs modules and writes the module list.
//!
//! reqzap-pack OUT_DIR DOWNLOAD_BASE REPOSITORY MODULE_DIR...
//!
//! Each MODULE_DIR holds module.json; its compiled code is expected at
//! MODULE_DIR/../target/wasm32-wasip2/release/reqzap_ID.wasm. The licenses of the code
//! inside it go into the package too, from MODULE_DIR/../target/notices/ID.txt if that exists.

use std::io::Write;
use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use reqzap_core::modules::{checksum, Listing, Manifest, Registry};
use zip::write::SimpleFileOptions;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [out, base, repository, dirs @ ..] = args.as_slice() else {
        bail!("usage: reqzap-pack OUT_DIR DOWNLOAD_BASE REPOSITORY MODULE_DIR...");
    };
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out)?;
    let mut modules = Vec::new();
    for dir in dirs.iter().map(PathBuf::from) {
        let json = std::fs::read(dir.join("module.json"))?;
        let manifest: Manifest = serde_json::from_slice(&json).context("module.json isn't valid")?;
        let code = dir
            .join("../target/wasm32-wasip2/release")
            .join(format!("reqzap_{}.wasm", manifest.id.replace('-', "_")));
        let wasm = std::fs::read(&code).with_context(|| format!("Build the module first: {}", code.display()))?;

        let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        // A fixed date in the zip keeps the checksum the same for the same input.
        let options = SimpleFileOptions::default().last_modified_time(zip::DateTime::default());
        let mut files = vec![("module.json", json), ("module.wasm", wasm)];
        match std::fs::read(dir.join(format!("../target/notices/{}.txt", manifest.id))) {
            Ok(notices) => files.push(("THIRD-PARTY.txt", notices)),
            Err(_) => eprintln!("{} has no license notices. Run `npm run licenses` before sharing it.", manifest.id),
        }
        for (name, content) in &files {
            archive.start_file(*name, options)?;
            archive.write_all(content)?;
        }
        let bytes = archive.finish()?.into_inner();
        let file = format!("{}-{}.reqzap", manifest.id, manifest.version);
        std::fs::write(out.join(&file), &bytes)?;
        println!("{file}  {} KB", bytes.len() / 1024);
        modules.push(Listing {
            id: manifest.id,
            name: manifest.name,
            version: manifest.version,
            publisher: manifest.publisher,
            description: manifest.description,
            repository: repository.clone(),
            download: format!("{}/{file}", base.trim_end_matches('/')),
            sha256: checksum(&bytes),
        });
    }
    std::fs::write(out.join("index.json"), serde_json::to_string_pretty(&Registry { modules })? + "\n")?;
    Ok(())
}
