//! `THIRD_PARTY_NOTICES.txt`, at the top of the repository, is what the
//! app is built from that drift did not write: every crate linked into
//! the engine (this crate and what it depends on, for a Mac), each with
//! the license files it ships, the language packs' grammars
//! (`packs/NOTICE.md`), and the folder tree's pictures
//! (`icons/NOTICE.md`). `Scripts/bundle.sh` puts it in the app, and
//! drift > Third-Party Notices shows it.
//!
//! The test writes it out again and fails if the file says anything
//! else, so a crate cannot come in, or change its version, without the
//! file following. Run `make notices` (or this test with
//! `DRIFT_WRITE_NOTICES=1`) to write it, and commit it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

/// The Mac the app runs on. Both of drift's architectures link the same
/// crates, and naming one keeps the file the same on any machine,
/// Linux CI included.
const TARGET: &str = "aarch64-apple-darwin";

/// The files in a crate's folder that say how it is licensed, by how
/// their names begin.
const LICENSE_FILES: [&str; 6] = [
    "license",
    "licence",
    "copying",
    "unlicense",
    "copyright",
    "notice",
];

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// A crate the engine is linked with.
struct Crate {
    name: String,
    version: String,
    license: String,
    folder: PathBuf,
}

/// What `cargo metadata` says of the workspace, for the Mac.
fn metadata() -> Value {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let manifest = repository().join("engine/Cargo.toml");
    let output = Command::new(cargo)
        .args(["metadata", "--format-version", "1", "--locked"])
        .args(["--filter-platform", TARGET])
        .arg("--manifest-path")
        .arg(&manifest)
        .output()
        .expect("run cargo metadata");
    assert!(
        output.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("cargo metadata's JSON")
}

/// Every crate from outside the workspace that drift-ffi reaches through
/// normal dependencies: what is compiled into libdrift.a, and the
/// macros that write some of it. Build scripts' and tests' own
/// dependencies are not in the app, so they are left out.
fn linked_crates(metadata: &Value) -> Vec<Crate> {
    let packages: BTreeMap<&str, &Value> = metadata["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .map(|p| (p["id"].as_str().expect("id"), p))
        .collect();
    let nodes: BTreeMap<&str, &Value> = metadata["resolve"]["nodes"]
        .as_array()
        .expect("resolve")
        .iter()
        .map(|n| (n["id"].as_str().expect("id"), n))
        .collect();
    let root = packages
        .values()
        .find(|p| p["name"] == "drift-ffi")
        .and_then(|p| p["id"].as_str())
        .expect("drift-ffi in the workspace");

    let mut seen = BTreeSet::from([root]);
    let mut todo = vec![root];
    while let Some(id) = todo.pop() {
        for dep in nodes[id]["deps"].as_array().expect("deps") {
            let normal = dep["dep_kinds"]
                .as_array()
                .expect("dep_kinds")
                .iter()
                .any(|k| k["kind"].is_null());
            let id = dep["pkg"].as_str().expect("pkg");
            if normal && seen.insert(id) {
                todo.push(id);
            }
        }
    }

    let mut crates: Vec<Crate> = seen
        .into_iter()
        .map(|id| packages[id])
        // The workspace's own crates have no source: they are drift.
        .filter(|p| !p["source"].is_null())
        .map(|p| Crate {
            name: p["name"].as_str().expect("name").into(),
            version: p["version"].as_str().expect("version").into(),
            license: p["license"].as_str().unwrap_or("").into(),
            folder: Path::new(p["manifest_path"].as_str().expect("manifest"))
                .parent()
                .expect("a crate's folder")
                .into(),
        })
        .collect();
    crates.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    crates
}

/// A crate's license files, by name, in order.
fn license_files(c: &Crate) -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = fs::read_dir(&c.folder)
        .expect("read a crate's folder")
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            let lower = name.to_lowercase();
            let wanted = LICENSE_FILES.iter().any(|p| lower.starts_with(p));
            if !wanted || !entry.file_type().ok()?.is_file() {
                return None;
            }
            let text = fs::read_to_string(entry.path()).ok()?;
            // Line ends and trailing space differ between copies of the
            // same license; nothing a reader sees does.
            let text: Vec<&str> = text.lines().map(str::trim_end).collect();
            Some((name, text.join("\n").trim_matches('\n').to_string()))
        })
        .collect();
    files.sort();
    files
}

/// The whole file.
fn notices() -> String {
    let crates = linked_crates(&metadata());
    let grammars =
        fs::read_to_string(repository().join("packs/NOTICE.md")).expect("read packs/NOTICE.md");
    let icons =
        fs::read_to_string(repository().join("icons/NOTICE.md")).expect("read icons/NOTICE.md");

    let mut out = String::new();
    out.push_str(
        "Third-party notices for drift\n\
         =============================\n\
         \n\
         drift is built with the open-source software below. Each part is\n\
         listed with the license it is used under, and every license text\n\
         follows, once, with the parts it covers.\n\
         \n\
         Language servers that drift fetches for a language (Settings >\n\
         Language Servers) are not part of the app; each comes with its\n\
         own license.\n\
         \n\
         This file is written by `make notices`; do not edit it by hand.\n\
         \n\
         \n\
         Rust crates in the engine\n\
         -------------------------\n\
         \n",
    );
    let width = crates
        .iter()
        .map(|c| c.name.len() + c.version.len() + 1)
        .max()
        .unwrap_or(0);
    for c in &crates {
        let label = format!("{} {}", c.name, c.version);
        out.push_str(&format!("{label:width$}  {}\n", c.license));
    }

    // Each text once, with every crate that ships it, in the order the
    // texts are first met.
    let mut texts: Vec<(String, Vec<String>)> = Vec::new();
    for c in &crates {
        let files = license_files(c);
        assert!(
            !files.is_empty(),
            "{} {} ships no license file to credit it with",
            c.name,
            c.version
        );
        for (file, text) in files {
            let by = format!("{} {} ({file})", c.name, c.version);
            match texts.iter_mut().find(|(t, _)| *t == text) {
                Some((_, users)) => users.push(by),
                None => texts.push((text, vec![by])),
            }
        }
    }
    out.push_str(
        "\n\
         \n\
         License texts of the crates\n\
         ---------------------------\n",
    );
    for (text, users) in &texts {
        out.push('\n');
        out.push_str(&"=".repeat(72));
        out.push_str("\nFrom:\n");
        for user in users {
            out.push_str(&format!("  {user}\n"));
        }
        out.push_str(&"=".repeat(72));
        out.push_str("\n\n");
        out.push_str(text);
        out.push('\n');
    }

    out.push_str(
        "\n\
         \n\
         Tree-sitter grammars and queries (packs/NOTICE.md)\n\
         --------------------------------------------------\n\
         \n",
    );
    out.push_str(grammars.trim_end());
    out.push('\n');

    out.push_str(
        "\n\
         \n\
         File icons (icons/NOTICE.md)\n\
         ----------------------------\n\
         \n",
    );
    out.push_str(icons.trim_end());
    out.push('\n');
    out
}

#[test]
fn the_notices_are_what_the_engine_is_built_from() {
    let path = repository().join("THIRD_PARTY_NOTICES.txt");
    let written = notices();
    if std::env::var_os("DRIFT_WRITE_NOTICES").is_some() {
        fs::write(&path, &written).expect("write THIRD_PARTY_NOTICES.txt");
    }
    let there = fs::read_to_string(&path).unwrap_or_default();
    assert!(
        there == written,
        "THIRD_PARTY_NOTICES.txt is not what the engine is built from: \
         run `make notices` and commit it"
    );
}

#[test]
fn every_linked_crate_is_under_a_license_drift_can_ship() {
    // What the dependency audit found every crate under. A crate under
    // anything else is a question for the owner before it comes in.
    let allowed = [
        "MIT",
        "Apache-2.0",
        "Unlicense",
        "Zlib",
        "BSD-2-Clause",
        "BSD-3-Clause",
        "ISC",
        "Unicode-3.0",
    ];
    for c in linked_crates(&metadata()) {
        let words: Vec<&str> = c
            .license
            .split(|ch: char| ch.is_whitespace() || "()/".contains(ch))
            .filter(|w| !w.is_empty() && *w != "OR" && *w != "AND")
            .collect();
        assert!(
            !words.is_empty() && words.iter().all(|w| allowed.contains(w)),
            "{} {} is under {:?}",
            c.name,
            c.version,
            c.license
        );
    }
}
