//! The language servers a pack names: which programs can serve its
//! language, how each is started, how to get one that is missing, and
//! what servers call the language.
//!
//! A pack is data. drift starts a server a pack names if it finds the
//! program. The pack says how a person would get one, and, for the
//! servers drift ships with, how drift gets it itself (`provide`).

mod common;

use std::fs;
use std::path::PathBuf;

use drift_syntax::{Packs, Provide, Server};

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
        "drift-servers-{}-{:?}-{name}",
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

// MARK: What a pack says

#[test]
fn a_pack_names_its_servers_in_the_order_to_try_them() {
    let (packs, problems) = one_pack(
        "python",
        r#"
name = "python"

[[lsp.servers]]
name = "pyright"
command = ["pyright-langserver", "--stdio"]
install = "npm install -g pyright"

[[lsp.servers]]
name = "pylsp"
command = ["pylsp"]
"#,
    );
    assert!(problems.is_empty(), "{problems:?}");
    let pack = packs.pack("python").expect("the pack loads");
    assert_eq!(
        pack.lsp.servers,
        vec![
            Server {
                name: "pyright".to_string(),
                command: vec!["pyright-langserver".to_string(), "--stdio".to_string()],
                install: Some("npm install -g pyright".to_string()),
                root_markers: Vec::new(),
                provide: None,
                settings: serde_json::Value::Null,
            },
            Server {
                name: "pylsp".to_string(),
                command: vec!["pylsp".to_string()],
                install: None,
                root_markers: Vec::new(),
                provide: None,
                settings: serde_json::Value::Null,
            },
        ]
    );
    // What servers call the language is the pack's name unless it
    // says otherwise.
    assert_eq!(pack.lsp.language_id, "python");
}

#[test]
fn a_pack_can_say_what_servers_call_its_language() {
    let (packs, problems) = one_pack(
        "bash",
        "name = \"bash\"\n\n[lsp]\nlanguage_id = \"shellscript\"\n",
    );
    assert!(problems.is_empty(), "{problems:?}");
    let pack = packs.pack("bash").expect("the pack loads");
    assert_eq!(pack.lsp.language_id, "shellscript");
    assert!(pack.lsp.servers.is_empty());
}

#[test]
fn a_pack_with_no_servers_has_none() {
    let (packs, problems) = one_pack("plain", "name = \"plain\"\n");
    assert!(problems.is_empty(), "{problems:?}");
    let pack = packs.pack("plain").expect("the pack loads");
    assert!(pack.lsp.servers.is_empty());
    assert_eq!(pack.lsp.language_id, "plain");
}

#[test]
fn a_server_that_could_not_be_started_or_told_apart_is_a_mistake_in_the_pack() {
    let server = |fields: &str| format!("name = \"x\"\n\n[[lsp.servers]]\n{fields}\n");
    for (bad, why) in [
        ("name = \"s\"\ncommand = []", "no program to run"),
        ("name = \"s\"\ncommand = [\"\"]", "a program with no name"),
        ("name = \"\"\ncommand = [\"s\"]", "a server with no name"),
        (
            "name = \"s\"\ncommand = [\"s\"]\ninstall = \"\"",
            "an empty way to get it",
        ),
    ] {
        let (packs, problems) = one_pack("x", &server(bad));
        assert!(packs.pack("x").is_none(), "{why}: was taken");
        assert_eq!(problems.len(), 1, "{why}: {problems:?}");
        assert!(problems[0].contains("lsp"), "{why}: {}", problems[0]);
    }
    for bad in [
        "",
        "  ",
        ".",
        "..",
        "nested/go.mod",
        "/go.mod",
        "../go.mod",
        "go.mod/",
    ] {
        let (packs, problems) = one_pack(
            "x",
            &server(&format!(
                "name = \"s\"\ncommand = [\"s\"]\nroot_markers = [{bad:?}]"
            )),
        );
        assert!(packs.pack("x").is_none(), "{bad:?} was taken");
        assert!(problems[0].contains("root marker"), "{problems:?}");
    }
    // Two servers of one name could not be told apart.
    let twice = "name = \"x\"\n\n[[lsp.servers]]\nname = \"s\"\ncommand = [\"a\"]\n\n[[lsp.servers]]\nname = \"s\"\ncommand = [\"b\"]\n";
    let (packs, problems) = one_pack("x", twice);
    assert!(packs.pack("x").is_none());
    assert_eq!(problems.len(), 1, "{problems:?}");
    // And what servers call a language is not nothing.
    let (_, problems) = one_pack("x", "name = \"x\"\n\n[lsp]\nlanguage_id = \"\"\n");
    assert_eq!(problems.len(), 1, "{problems:?}");
}

#[test]
fn a_pack_says_how_drift_gets_a_server_itself() {
    let (packs, problems) = one_pack(
        "x",
        r#"
name = "x"

[[lsp.servers]]
name = "a"
command = ["a-server", "--stdio"]
install = "npm install -g a"
provide = { by = "npm", package = "a" }

[[lsp.servers]]
name = "b"
command = ["b-server"]
install = "go install example.com/b@latest"
provide = { by = "go", package = "example.com/b", version = "v1.2.3" }

[[lsp.servers]]
name = "c"
command = ["c-server"]
install = "gem install c"
provide = { by = "gem", package = "c", version = "0.1.0" }

[[lsp.servers]]
name = "d"
command = ["d-server"]
install = "brew install d"
"#,
    );
    assert!(problems.is_empty(), "{problems:?}");
    let pack = packs.pack("x").expect("the pack loads");
    let provided: Vec<Option<Provide>> = pack
        .lsp
        .servers
        .iter()
        .map(|server| server.provide.clone())
        .collect();
    assert_eq!(
        provided,
        vec![
            Some(Provide {
                by: "npm".to_string(),
                package: "a".to_string(),
                version: None,
            }),
            Some(Provide {
                by: "go".to_string(),
                package: "example.com/b".to_string(),
                version: Some("v1.2.3".to_string()),
            }),
            Some(Provide {
                by: "gem".to_string(),
                package: "c".to_string(),
                version: Some("0.1.0".to_string()),
            }),
            None,
        ]
    );
}

#[test]
fn a_way_to_get_a_server_drift_does_not_know_or_cannot_pin_is_a_mistake_in_the_pack() {
    let server = |provide: &str| {
        format!(
            "name = \"x\"\n\n[[lsp.servers]]\nname = \"s\"\ncommand = [\"s\"]\ninstall = \"get s\"\nprovide = {provide}\n"
        )
    };
    for (bad, why) in [
        (
            "{ by = \"brew\", package = \"s\" }",
            "a way drift has not got",
        ),
        ("{ by = \"npm\", package = \"\" }", "no package"),
        (
            "{ by = \"npm\", package = \"s\", version = \"1\" }",
            "an npm version, which drift's own lockfile pins",
        ),
        (
            "{ by = \"go\", package = \"example.com/s\" }",
            "go with no version",
        ),
        (
            "{ by = \"go\", package = \"example.com/s\", version = \"latest\" }",
            "go with no pin",
        ),
        (
            "{ by = \"gem\", package = \"s\", version = \"\" }",
            "gem with no version",
        ),
    ] {
        let (packs, problems) = one_pack("x", &server(bad));
        assert!(packs.pack("x").is_none(), "{why}: was taken");
        assert_eq!(problems.len(), 1, "{why}: {problems:?}");
        assert!(problems[0].contains("provide"), "{why}: {}", problems[0]);
    }
}

// MARK: What the repository's packs say

#[test]
fn drift_gets_the_servers_it_ships_with_itself() {
    let packs = packs();
    for (pack, by) in [
        ("python", "npm"),
        ("typescript", "npm"),
        ("tsx", "npm"),
        ("javascript", "npm"),
        ("html", "npm"),
        ("css", "npm"),
        ("json", "npm"),
        ("go", "go"),
        ("ruby", "gem"),
    ] {
        let first = packs
            .pack(pack)
            .unwrap_or_else(|| panic!("no {pack} pack"))
            .lsp
            .servers
            .first()
            .unwrap_or_else(|| panic!("the {pack} pack names no server"))
            .clone();
        let provide = first
            .provide
            .unwrap_or_else(|| panic!("drift does not get {} for {pack}", first.name));
        assert_eq!(provide.by, by, "{pack}");
    }
}

#[test]
fn every_npm_package_drift_gets_is_pinned_in_its_own_lockfile() {
    let root = common::root();
    let manifest: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(root.join("servers/npm/package.json"))
            .expect("servers/npm/package.json"),
    )
    .expect("it is JSON");
    let lock: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(root.join("servers/npm/package-lock.json"))
            .expect("servers/npm/package-lock.json"),
    )
    .expect("it is JSON");
    let packs = packs();
    let mut named = 0;
    for pack in packs.all() {
        for server in &pack.lsp.servers {
            let Some(provide) = server
                .provide
                .as_ref()
                .filter(|provide| provide.by == "npm")
            else {
                continue;
            };
            named += 1;
            let pinned = manifest["dependencies"][&provide.package]
                .as_str()
                .unwrap_or_else(|| {
                    panic!("{} is not in servers/npm/package.json", provide.package)
                });
            assert!(
                pinned.chars().all(|c| c.is_ascii_digit() || c == '.'),
                "{} is not pinned to one version: {pinned}",
                provide.package
            );
            let locked = &lock["packages"][format!("node_modules/{}", provide.package)];
            assert_eq!(
                locked["version"], pinned,
                "{}: the lockfile",
                provide.package
            );
            assert!(
                locked["integrity"]
                    .as_str()
                    .is_some_and(|sum| sum.starts_with("sha512-")),
                "{}: the lockfile has no checksum for it",
                provide.package
            );
        }
    }
    assert!(named >= 7, "only {named} servers are got by npm");
}

#[test]
fn ruby_has_a_pack_and_ruby_lsp_serves_it() {
    let packs = packs();
    let ruby = packs.pack("ruby").expect("a ruby pack");
    assert_eq!(ruby.lsp.servers[0].command, vec!["ruby-lsp"]);
    assert_eq!(ruby.lsp.language_id, "ruby");
}

#[test]
fn the_packs_name_the_usual_server_for_each_language() {
    let packs = packs();
    let first = |pack: &str| -> Vec<String> {
        packs
            .pack(pack)
            .unwrap_or_else(|| panic!("no {pack} pack"))
            .lsp
            .servers
            .first()
            .unwrap_or_else(|| panic!("the {pack} pack names no server"))
            .command
            .clone()
    };
    assert_eq!(first("python"), vec!["pyright-langserver", "--stdio"]);
    assert_eq!(
        first("typescript"),
        vec!["typescript-language-server", "--stdio"]
    );
    assert_eq!(first("rust"), vec!["rust-analyzer"]);
    assert_eq!(first("go"), vec!["gopls"]);
    assert_eq!(
        packs.pack("go").unwrap().lsp.servers[0].root_markers,
        ["go.work", "go.mod"]
    );
    assert_eq!(first("c"), vec!["clangd"]);
    assert_eq!(first("swift"), vec!["sourcekit-lsp"]);
    // One server reads all of these, so one is started for them all.
    assert_eq!(first("javascript"), first("typescript"));
    assert_eq!(first("tsx"), first("typescript"));
}

#[test]
fn the_packs_say_what_servers_call_their_languages() {
    let packs = packs();
    let id = |pack: &str| packs.pack(pack).unwrap().lsp.language_id.clone();
    assert_eq!(id("python"), "python");
    assert_eq!(id("typescript"), "typescript");
    assert_eq!(id("tsx"), "typescriptreact");
    assert_eq!(id("javascript"), "javascript");
    assert_eq!(id("bash"), "shellscript");
    assert_eq!(id("c"), "c");
}

#[test]
fn every_server_a_pack_names_comes_with_how_to_get_it() {
    let packs = packs();
    let mut named = 0;
    for pack in packs.all() {
        for server in &pack.lsp.servers {
            named += 1;
            let install = server.install.as_deref().unwrap_or("");
            assert!(
                !install.trim().is_empty(),
                "the {} pack does not say how to get {}",
                pack.name,
                server.name
            );
        }
    }
    assert!(named >= 12, "only {named} servers are named");
}

#[test]
fn a_pack_no_file_is_in_by_itself_names_no_server() {
    let packs = packs();
    for pack in packs.all().iter().filter(|pack| pack.hidden) {
        assert!(
            pack.lsp.servers.is_empty(),
            "{} is never a file's language",
            pack.name
        );
    }
}

#[test]
fn a_pack_keeps_settings_for_a_server() {
    let (packs, problems) = one_pack(
        "python",
        r#"
name = "python"
title = "Python"

[[lsp.servers]]
name = "pyright"
command = ["pyright-langserver", "--stdio"]

[lsp.servers.settings.python.analysis]
typeCheckingMode = "strict"
extraPaths = ["src"]

[[lsp.servers]]
name = "pylsp"
command = ["pylsp"]
"#,
    );
    assert!(problems.is_empty(), "{problems:?}");
    let pack = packs.pack("python").expect("the pack loads");
    assert_eq!(
        pack.lsp.servers[0].settings,
        serde_json::json!({"python": {"analysis": {"typeCheckingMode": "strict", "extraPaths": ["src"]}}})
    );
    assert!(pack.lsp.servers[1].settings.is_null());
}
