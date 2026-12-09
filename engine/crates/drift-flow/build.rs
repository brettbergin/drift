//! Stamps what reads files (`drift-flow`'s and `drift-syntax`'s own
//! code) as a number, `DRIFT_FLOW_BUILD`: what is kept of a file beyond
//! one run (src/lasting.rs) is good only for the code that found it.

use std::fs;
use std::hash::Hasher;
use std::path::{Path, PathBuf};

fn sources(folder: &Path, into: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, into);
        } else if path.extension().is_some_and(|ending| ending == "rs") {
            into.push(path);
        }
    }
}

#[allow(deprecated)] // SipHash-2-4, fixed keys: the same in every build.
fn main() {
    let here = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let folders = [here.join("src"), here.join("../drift-syntax/src")];
    let mut files = Vec::new();
    for folder in &folders {
        println!("cargo:rerun-if-changed={}", folder.display());
        sources(folder, &mut files);
    }
    files.sort();
    let mut hasher = std::hash::SipHasher::new_with_keys(1, 2);
    for file in &files {
        hasher.write(file.file_name().unwrap_or_default().as_encoded_bytes());
        hasher.write(&fs::read(file).unwrap_or_default());
    }
    println!("cargo:rustc-env=DRIFT_FLOW_BUILD={:016x}", hasher.finish());
}
