//! What macOS calls each language's files: the types a pack names, and
//! the lists the app's bundle is built with from them.
//!
//! Quick Look offers a file to an extension only if the extension names
//! the file's type exactly, so the list is every type the packs name
//! and nothing wider. Three things are left out on purpose, and a test
//! here says so: plain text and HTML, which macOS keeps for itself
//! whatever is claimed; files with no type at all, which could be had
//! only by taking every such file, text or not; and `.ts`, which macOS
//! calls video.

mod common;

use std::fs;
use std::path::PathBuf;

use drift_syntax::{Packs, TypeDeclaration, types};
use serde_json::Value;

/// The repository's packs.
fn packs() -> Packs {
    let root = common::root();
    let (packs, problems) = Packs::load(&root.join("packs"), &root.join("build/grammars"));
    assert!(problems.is_empty(), "{problems:?}");
    packs
}

/// One pack, in a folder made for the test and removed after it.
fn one_pack(name: &str, toml: &str) -> (Packs, Vec<String>) {
    let root: PathBuf = std::env::temp_dir().join(format!(
        "drift-types-{}-{:?}-{name}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join(name)).unwrap();
    fs::write(root.join(name).join("language.toml"), toml).unwrap();
    let loaded = Packs::load(&root, &root.join("grammars"));
    let _ = fs::remove_dir_all(&root);
    loaded
}

fn json(packs: &Packs, kind: &str) -> Value {
    let text = types::plist_json(packs, kind).unwrap_or_else(|| panic!("no list called {kind}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{kind} is not JSON: {error}"))
}

// MARK: What a pack says

#[test]
fn a_pack_names_the_types_macos_has_for_its_files() {
    let (packs, problems) = one_pack(
        "c",
        r#"
name = "c"

[detect]
extensions = ["c", "h"]

[types]
known = ["public.c-source", "public.c-header"]
"#,
    );
    assert!(problems.is_empty(), "{problems:?}");
    let pack = packs.pack("c").expect("the pack loads");
    assert_eq!(pack.types.known, vec!["public.c-source", "public.c-header"]);
    assert!(pack.types.declare.is_empty());
}

#[test]
fn a_pack_declares_a_type_macos_lacks() {
    let (packs, problems) = one_pack(
        "rust",
        r#"
name = "rust"
title = "Rust"

[detect]
extensions = ["rs"]

[[types.declare]]
identifier = "com.brettbergin.drift.rust-source"
extensions = ["rs"]
"#,
    );
    assert!(problems.is_empty(), "{problems:?}");
    let pack = packs.pack("rust").expect("the pack loads");
    assert_eq!(
        pack.types.declare,
        vec![TypeDeclaration {
            identifier: "com.brettbergin.drift.rust-source".to_string(),
            // What it is called and what kind of thing it is, unless
            // the pack says.
            description: "Rust source".to_string(),
            extensions: vec!["rs".to_string()],
            conforms: vec!["public.source-code".to_string()],
        }]
    );
}

#[test]
fn a_pack_with_no_types_has_none() {
    let (packs, problems) = one_pack("plain", "name = \"plain\"\n");
    assert!(problems.is_empty(), "{problems:?}");
    let pack = packs.pack("plain").expect("the pack loads");
    assert!(pack.types.known.is_empty() && pack.types.declare.is_empty());
    assert!(packs.type_identifiers().is_empty());
}

#[test]
fn a_type_that_is_not_shaped_like_one_is_a_mistake_in_the_pack() {
    for bad in ["Public.C-Source", "c source", "nodots", ""] {
        let toml = format!("name = \"c\"\n\n[types]\nknown = [\"{bad}\"]\n");
        let (packs, problems) = one_pack("c", &toml);
        assert!(packs.pack("c").is_none(), "{bad:?} was taken");
        assert_eq!(problems.len(), 1, "{bad:?}: {problems:?}");
        assert!(problems[0].contains("types"), "{}", problems[0]);
    }
}

#[test]
fn a_declared_type_must_be_drifts_own_and_for_extensions_the_pack_detects() {
    let declare = |identifier: &str, extensions: &str| {
        format!(
            "name = \"rust\"\n\n[detect]\nextensions = [\"rs\"]\n\n[[types.declare]]\nidentifier = \"{identifier}\"\nextensions = [{extensions}]\n"
        )
    };
    // Someone else's name is not drift's to declare.
    let (_, problems) = one_pack("rust", &declare("org.rust-lang.source", "\"rs\""));
    assert_eq!(problems.len(), 1, "{problems:?}");
    // An extension the pack does not say is its own.
    let (_, problems) = one_pack(
        "rust",
        &declare("com.brettbergin.drift.rust-source", "\"rlib\""),
    );
    assert_eq!(problems.len(), 1, "{problems:?}");
    // And a type for no extension is a type for no file.
    let (_, problems) = one_pack("rust", &declare("com.brettbergin.drift.rust-source", ""));
    assert_eq!(problems.len(), 1, "{problems:?}");
}

// MARK: What the repository's packs say

#[test]
fn the_packs_name_what_macos_calls_their_files() {
    let identifiers = packs().type_identifiers();
    for wanted in [
        "public.python-script",
        "public.swift-source",
        "public.c-source",
        "public.c-header",
        "public.json",
        "public.yaml",
        "public.toml",
        "public.css",
        "public.shell-script",
        "public.make-source",
        "net.daringfireball.markdown",
        "com.netscape.javascript-source",
        "com.microsoft.typescript",
        "com.brettbergin.drift.rust-source",
        "com.brettbergin.drift.go-source",
    ] {
        assert!(
            identifiers.iter().any(|identifier| identifier == wanted),
            "{wanted} is not named by any pack: {identifiers:?}"
        );
    }
    let mut sorted = identifiers.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(identifiers, sorted, "in order, each once");
}

#[test]
fn what_is_left_to_macos_or_to_the_owner_is_not_claimed() {
    let identifiers = packs().type_identifiers();
    for left in [
        // macOS keeps these whatever is claimed.
        "public.plain-text",
        "public.html",
        // Every file with no type at all, text or not.
        "public.data",
        // Too wide to mean anything: types are matched exactly.
        "public.text",
        "public.source-code",
        // What macOS calls `.ts`: video.
        "public.mpeg-2-transport-stream",
    ] {
        assert!(
            !identifiers.iter().any(|identifier| identifier == left),
            "{left} is claimed"
        );
    }
}

#[test]
fn types_macos_lacks_are_declared_with_their_extensions() {
    let declared = packs().type_declarations();
    let rust = declared
        .iter()
        .find(|declaration| declaration.identifier == "com.brettbergin.drift.rust-source")
        .expect("Rust's type is declared");
    assert_eq!(rust.extensions, vec!["rs"]);
    assert_eq!(rust.conforms, vec!["public.source-code"]);
    assert_eq!(rust.description, "Rust source");
    let go = declared
        .iter()
        .find(|declaration| declaration.identifier == "com.brettbergin.drift.go-source")
        .expect("Go's type is declared");
    assert_eq!(go.extensions, vec!["go"]);
    for declaration in &declared {
        assert!(
            declaration.identifier.starts_with("com.brettbergin.drift."),
            "{} is not drift's to declare",
            declaration.identifier
        );
    }
}

// MARK: The lists the bundle is built with

#[test]
fn the_quick_look_list_is_every_type_the_packs_name() {
    let packs = packs();
    let listed: Vec<String> = serde_json::from_value(json(&packs, "quicklook")).unwrap();
    assert_eq!(listed, packs.type_identifiers());
}

#[test]
fn the_declarations_are_shaped_as_macos_reads_them() {
    let packs = packs();
    let declared = json(&packs, "declarations");
    let entries = declared.as_array().expect("a list");
    assert_eq!(entries.len(), packs.type_declarations().len());
    let rust = entries
        .iter()
        .find(|entry| entry["UTTypeIdentifier"] == "com.brettbergin.drift.rust-source")
        .expect("Rust's type");
    assert_eq!(rust["UTTypeDescription"], "Rust source");
    assert_eq!(
        rust["UTTypeConformsTo"],
        serde_json::json!(["public.source-code"])
    );
    assert_eq!(
        rust["UTTypeTagSpecification"]["public.filename-extension"],
        serde_json::json!(["rs"])
    );
}

#[test]
fn the_documents_entry_offers_drift_as_an_editor_and_takes_nothing_over() {
    let packs = packs();
    let documents = json(&packs, "documents");
    let entries = documents.as_array().expect("a list");
    assert_eq!(entries.len(), 1);
    let entry = &entries[0];
    assert_eq!(entry["CFBundleTypeRole"], "Editor");
    assert_eq!(
        entry["LSHandlerRank"], "Alternate",
        "offered in Open With, and never made the default by being installed"
    );
    let types: Vec<String> = serde_json::from_value(entry["LSItemContentTypes"].clone()).unwrap();
    for identifier in packs.type_identifiers() {
        assert!(types.contains(&identifier), "{identifier} cannot be opened");
    }
    // Opening is not previewing: any text, and a file with no type,
    // can be opened in an editor.
    for wide in ["public.plain-text", "public.source-code", "public.data"] {
        assert!(types.iter().any(|identifier| identifier == wide), "{wide}");
    }
}

#[test]
fn there_are_three_lists_and_no_other() {
    let packs = packs();
    assert!(types::plist_json(&packs, "quicklook").is_some());
    assert!(types::plist_json(&packs, "declarations").is_some());
    assert!(types::plist_json(&packs, "documents").is_some());
    assert!(types::plist_json(&packs, "everything").is_none());
}
