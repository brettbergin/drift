//! Unclaimed packages, as commands: the census suggests claiming a
//! package whose calls carry no capability but other network, or none
//! (`unclaimed` of `flow.capabilities_poll`,
//! `flow.capabilities_unclaimed`); `flow.capabilities_claim` writes the
//! claim, and the `dismiss_package` edit of `flow.config_edit` says a
//! package is not a capability's. What `drift-flow` works out is tested
//! there (`tests/unclaimed.rs`).
//!
//! These need the packs' grammars built: `make grammars`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use drift_kernel::Engine;
use serde_json::{Value, json};

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

fn refused(engine: &mut Engine, name: &str, args: Value) -> String {
    match engine.run(name, args) {
        Ok(answer) => panic!("{name} answered: {answer}"),
        Err(error) => error.code.to_string(),
    }
}

fn checkout() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A folder of the test's own: JavaScript calling a database driver
/// written in JavaScript (a socket) and a cipher written in
/// JavaScript (no door), installed in `node_modules`.
struct Tree(PathBuf);

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const FILES: &[(&str, &str)] = &[
    (
        "node_modules/pg/package.json",
        "{\"name\": \"pg\", \"version\": \"8.11.0\", \"main\": \"index.js\"}\n",
    ),
    (
        "node_modules/pg/index.js",
        "const net = require('net');\n\nclass Client {\n  connect(port) {\n    this.stream = net.connect(port);\n    return this.stream;\n  }\n\n  query(text) {\n    return this.stream.write(text);\n  }\n}\n\nexports.Client = Client;\n",
    ),
    (
        "node_modules/crypto-js/package.json",
        "{\"name\": \"crypto-js\", \"version\": \"4.2.0\", \"main\": \"index.js\"}\n",
    ),
    (
        "node_modules/crypto-js/index.js",
        "function encrypt(message, key) {\n  let out = '';\n  for (let i = 0; i < message.length; i++) {\n    out += String.fromCharCode(message.charCodeAt(i) ^ key.charCodeAt(i % key.length));\n  }\n  return out;\n}\n\nfunction decrypt(message, key) {\n  return encrypt(message, key);\n}\n\nexports.encrypt = encrypt;\nexports.decrypt = decrypt;\n",
    ),
    (
        "store.js",
        "const { Client } = require('pg');\n\nfunction open(port) {\n  const client = new Client();\n  return client.connect(port);\n}\n\nmodule.exports = { open };\n",
    ),
    (
        "seal.js",
        "const CryptoJS = require('crypto-js');\n\nfunction seal(data, key) {\n  return CryptoJS.encrypt(data, key);\n}\n\nmodule.exports = { seal };\n",
    ),
    (
        "open.js",
        "const CryptoJS = require('crypto-js');\n\nfunction unseal(data, key) {\n  return CryptoJS.decrypt(data, key);\n}\n\nmodule.exports = { unseal };\n",
    ),
];

impl Tree {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "drift-kernel-unclaimed-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let tree = Self(fs::canonicalize(&root).unwrap());
        for (path, text) in FILES {
            tree.write(path, text);
        }
        tree
    }

    fn write(&self, path: &str, text: &str) {
        let whole = self.0.join(path);
        fs::create_dir_all(whole.parent().unwrap()).unwrap();
        fs::write(whole, text).unwrap();
    }

    fn rules(&self) -> String {
        fs::read_to_string(self.0.join(".drift/flow.toml")).unwrap_or_default()
    }

    fn open(&self) -> (Engine, u64) {
        let root = checkout();
        let mut engine = Engine::new();
        run(
            &mut engine,
            "syntax.configure",
            json!({"packs": root.join("packs"), "grammars": root.join("build/grammars")}),
        );
        let opened = run(&mut engine, "workspace.open", json!({"path": self.0}));
        let id = opened["id"].as_u64().expect("an id");
        run(&mut engine, "workspace.wait", json!({"workspace": id}));
        (engine, id)
    }
}

/// Takes the census and waits for it: its number.
fn counted(engine: &mut Engine, workspace: u64) -> u64 {
    let id = run(
        engine,
        "flow.capabilities_start",
        json!({"workspace": workspace}),
    )["capabilities"]
        .as_u64()
        .expect("a census");
    run(
        engine,
        "flow.capabilities_wait",
        json!({"capabilities": id}),
    );
    id
}

fn packages(list: &Value) -> Vec<String> {
    list.as_array()
        .map(|all| {
            all.iter()
                .map(|one| one["package"].as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default()
}

fn ways(polled: &Value, name: &str) -> u64 {
    polled["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|found| found["name"] == name)
        .map_or(0, |found| found["ways_total"].as_u64().unwrap())
}

#[test]
fn the_census_suggests_packages_to_claim_and_counts_none_of_them() {
    let tree = Tree::new();
    let (mut engine, workspace) = tree.open();
    let id = counted(&mut engine, workspace);
    let polled = run(
        &mut engine,
        "flow.capabilities_poll",
        json!({"capabilities": id}),
    );
    assert_eq!(
        packages(&polled["unclaimed"]),
        ["crypto-js", "pg"],
        "{polled}"
    );
    assert_eq!(polled["unclaimed_more"], json!(0));
    let cipher = &polled["unclaimed"][0];
    assert_eq!(cipher["reaches"], json!("nothing"));
    assert_eq!(cipher["suggested"], json!(true));
    assert_eq!(cipher["could"][0]["capability"], json!("encryption"));
    let driver = &polled["unclaimed"][1];
    assert_eq!(driver["reaches"], json!("socket"));
    assert_eq!(driver["known"], json!("reaches only a socket"));
    assert_eq!(driver["could"][0]["capability"], json!("database"));
    assert_eq!(driver["could"][0]["claims"], json!(["net"]));
    // Suggestions are no ways: nothing is encryption, nothing database.
    assert_eq!(ways(&polled, "encryption"), 0);
    assert_eq!(ways(&polled, "database"), 0);
    assert_eq!(ways(&polled, "network"), 1);
    // A page of them.
    let page = run(
        &mut engine,
        "flow.capabilities_unclaimed",
        json!({"capabilities": id, "offset": 1, "limit": 1}),
    );
    assert_eq!(packages(&page["unclaimed"]), ["pg"]);
    assert_eq!(page["offset"], json!(1));
    assert_eq!(page["more"], json!(0));
    assert_eq!(
        refused(
            &mut engine,
            "flow.capabilities_unclaimed",
            json!({"capabilities": 999_999}),
        ),
        "no_such_capabilities"
    );
}

#[test]
fn claiming_writes_the_package_and_the_claim_then_holds() {
    let tree = Tree::new();
    let (mut engine, workspace) = tree.open();
    let id = counted(&mut engine, workspace);
    let claimed = run(
        &mut engine,
        "flow.capabilities_claim",
        json!({"capabilities": id, "package": "crypto-js", "capability": "encryption"}),
    );
    assert_eq!(claimed["written"], json!(true), "{claimed}");
    assert_eq!(claimed["claims"], json!([]));
    let claimed = run(
        &mut engine,
        "flow.capabilities_claim",
        json!({"capabilities": id, "package": "pg", "capability": "database"}),
    );
    // The database's own claims (`db`, the root of its effects), and the
    // socket's.
    assert_eq!(claimed["claims"], json!(["db", "net"]), "{claimed}");
    assert_eq!(
        tree.rules(),
        "[[capability]]\nname = \"encryption\"\npackages = [\"crypto-js\"]\n\n\
         [[capability]]\nname = \"database\"\npackages = [\"pg\"]\nclaims = [\"db\", \"net\"]\n"
    );
    // Claiming what is not a capability is refused, and writes nothing.
    assert_eq!(
        refused(
            &mut engine,
            "flow.capabilities_claim",
            json!({"capabilities": id, "package": "pg", "capability": "nothing-here"}),
        ),
        "no_such_capability"
    );
    // Taken again: no suggestion, and the calls are ways of each.
    let id = counted(&mut engine, workspace);
    let polled = run(
        &mut engine,
        "flow.capabilities_poll",
        json!({"capabilities": id}),
    );
    assert!(polled.get("unclaimed").is_none(), "{polled}");
    assert_eq!(ways(&polled, "encryption"), 2);
    assert_eq!(ways(&polled, "database"), 1);
    assert_eq!(ways(&polled, "network"), 0);
    // And a requirement holds them: the cipher's call outside its one
    // place breaks it, and blocks.
    tree.write(
        ".drift/flow.toml",
        &format!(
            "{}\n[[require]]\nname = \"one way to encrypt\"\ncapability = \"encryption\"\n\
             only_in = [\"seal.js::seal\"]\n",
            tree.rules()
        ),
    );
    let check = run(&mut engine, "arch.start", json!({"workspace": workspace}))["check"]
        .as_u64()
        .unwrap();
    run(&mut engine, "arch.wait", json!({"check": check}));
    let checked = run(&mut engine, "arch.poll", json!({"check": check}));
    let broken: Vec<(String, bool)> = checked["broken"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| {
            (
                one["file"].as_str().unwrap().to_string(),
                one["uncertain"].as_bool().unwrap_or(false),
            )
        })
        .collect();
    assert_eq!(broken, [("open.js".to_string(), false)], "{checked}");
}

#[test]
fn a_dismissed_package_is_not_suggested_for_that_capability_again() {
    let tree = Tree::new();
    let (mut engine, workspace) = tree.open();
    run(
        &mut engine,
        "flow.config_edit",
        json!({"workspace": workspace, "edits": [
            {"op": "dismiss_package", "capability": "encryption", "package": "crypto-js"},
        ]}),
    );
    assert_eq!(
        tree.rules(),
        "[[capability]]\nname = \"encryption\"\ndismissed_packages = [\"crypto-js\"]\n"
    );
    let id = counted(&mut engine, workspace);
    let polled = run(
        &mut engine,
        "flow.capabilities_poll",
        json!({"capabilities": id}),
    );
    assert_eq!(packages(&polled["unclaimed"]), ["pg"], "{polled}");
    // Claiming it after all takes it out of the dismissed.
    run(
        &mut engine,
        "flow.capabilities_claim",
        json!({"capabilities": id, "package": "crypto-js", "capability": "encryption"}),
    );
    assert_eq!(
        tree.rules(),
        "[[capability]]\nname = \"encryption\"\npackages = [\"crypto-js\"]\n"
    );
}
