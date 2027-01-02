//! Reads pasted .proto files.

use std::collections::BTreeMap;

use prost_reflect::DescriptorPool;
use protox::file::{ChainFileResolver, File, FileResolver, GoogleFileResolver};

/// The name of text that doesn't start with a "// file:" line.
const UNNAMED: &str = "pasted.proto";

/// Serves the pasted text as files, since a module has no real ones.
struct Pasted(BTreeMap<String, String>);

impl FileResolver for Pasted {
    fn open_file(&self, name: &str) -> Result<File, protox::Error> {
        match self.0.get(name) {
            Some(text) => File::from_source(name, text),
            None => Err(protox::Error::file_not_found(name)),
        }
    }
}

pub fn read(text: &str) -> Result<DescriptorPool, String> {
    let pasted = split(text)?;
    let names: Vec<String> = pasted.keys().cloned().collect();
    let mut files = ChainFileResolver::new();
    files.add(Pasted(pasted));
    files.add(GoogleFileResolver::new());
    let mut compiler = protox::Compiler::with_file_resolver(files);
    compiler.include_imports(true);
    for name in &names {
        compiler.open_file(name).map_err(|e| explain(&e, names.len()))?;
    }
    Ok(compiler.descriptor_pool())
}

fn explain(error: &protox::Error, files: usize) -> String {
    let mut text = format!("The .proto file has a problem: {error}");
    if error.is_file_not_found() {
        text.push_str(". Paste that file as well, and put a line such as // file: name.proto above each one");
    } else if files > 1 {
        if let Some(name) = error.file() {
            text = format!("{name} has a problem: {error}");
        }
    }
    text
}

/// Lines such as "// file: shop/money.proto" start another file.
fn split(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut files: Vec<(String, String)> = vec![(UNNAMED.into(), String::new())];
    for line in text.lines() {
        let name = line.trim().strip_prefix("//").and_then(|rest| rest.trim_start().strip_prefix("file:"));
        match name.map(str::trim).filter(|name| !name.is_empty()) {
            Some(name) => files.push((name.replace('\\', "/"), String::new())),
            None => {
                let (_, content) = files.last_mut().unwrap();
                content.push_str(line);
                content.push('\n');
            }
        }
    }
    files.retain(|(_, content)| !content.trim().is_empty());

    // People may write money.proto for a file that the others import as shop/money.proto, or the other way around.
    let wanted: Vec<String> = files.iter().flat_map(|(_, content)| imports(content)).collect();
    let names: Vec<String> = files.iter().map(|(name, _)| name.clone()).collect();
    let mut found = BTreeMap::new();
    for (name, content) in files {
        let same = |w: &&String| w.ends_with(&format!("/{name}")) || name.ends_with(&format!("/{w}"));
        let name = match wanted.iter().find(same) {
            Some(import) if !wanted.contains(&name) && !names.contains(import) => import.clone(),
            _ => name,
        };
        if found.insert(name.clone(), content).is_some() {
            return Err(format!("There are two files called {name}"));
        }
    }
    Ok(found)
}

fn imports(content: &str) -> Vec<String> {
    let lines = content.lines().filter_map(|line| line.trim().strip_prefix("import"));
    lines.filter_map(|rest| rest.split(['"', '\'']).nth(1).map(String::from)).collect()
}
