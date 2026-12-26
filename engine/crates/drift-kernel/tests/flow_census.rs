//! The census, as commands: how a folder does each thing today, taken
//! off to one side, and what choosing a sanctioned way would write and
//! would break. What `drift-flow` counts is tested there; the apps are
//! its fixtures (`drift-flow/tests/apps/census`), read and never run.
//!
//! These need the packs' grammars built: `make grammars`.

use std::fs;
use std::path::{Path, PathBuf};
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

/// A copy of a fixture app, gone when this is dropped.
struct Tree(PathBuf);

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let (path, target) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() {
            copy(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

impl Tree {
    fn app(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "drift-kernel-census-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        copy(
            &checkout()
                .join("engine/crates/drift-flow/tests/apps/census")
                .join(name),
            &root,
        );
        Self(drift_buffer::file::real_path(&root).unwrap())
    }

    fn write(&self, path: &str, text: &str) {
        let whole = self.0.join(path);
        fs::create_dir_all(whole.parent().unwrap()).unwrap();
        fs::write(whole, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap_or_default()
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

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Takes a census and waits for it: its number, and what it found.
fn census(engine: &mut Engine, args: Value) -> (u64, Value) {
    let id = run(engine, "flow.census_start", args)["census"]
        .as_u64()
        .expect("a census");
    run(engine, "flow.census_wait", json!({"census": id}));
    let polled = run(engine, "flow.census_poll", json!({"census": id}));
    assert_eq!(polled["done"], json!(true), "{polled}");
    assert_eq!(polled["phase"], json!("done"), "{polled}");
    assert_eq!(polled["problems"], json!([]), "{polled}");
    (id, polled)
}

fn family<'a>(polled: &'a Value, kind: &str) -> &'a Value {
    polled["families"]
        .as_array()
        .unwrap()
        .iter()
        .find(|family| family["kind"] == kind)
        .unwrap_or_else(|| panic!("no family {kind}: {polled}"))
}

/// Each way as `kind place callers(unsure)`.
fn ways(family: &Value) -> Vec<String> {
    family["ways"]
        .as_array()
        .unwrap()
        .iter()
        .map(|way| {
            format!(
                "{} {} {}({})",
                way["kind"].as_str().unwrap(),
                way["place"].as_str().unwrap(),
                way["callers"],
                way["unsure"]
            )
        })
        .collect()
}

#[test]
fn a_census_says_each_family_and_every_way_the_most_called_first() {
    let tree = Tree::app("python");
    let (mut engine, workspace) = tree.open();
    let (_, polled) = census(&mut engine, json!({"workspace": workspace}));
    let kinds: Vec<&str> = polled["families"]
        .as_array()
        .unwrap()
        .iter()
        .map(|family| family["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["cipher", "password-hash"]);
    let cipher = family(&polled, "cipher");
    assert_eq!(
        ways(cipher),
        [
            "wrapper app/security/crypto.py::seal 6(1)",
            "wrapper utils/fields.py::encrypt_field 2(0)",
            "direct billing/export.py::export_rows 0(0)",
            "direct legacy/sync.py 0(0)",
        ]
    );
    assert_eq!(cipher["title"], json!("Encryption"));
    assert_eq!(cipher["calls"], json!(4));
    assert_eq!(cipher["uses"], json!(10));
    assert_eq!(
        cipher["libraries"],
        json!(["Python cipher (cryptography, PyCryptodome, PyNaCl)"])
    );
    assert_eq!(
        cipher["callees"],
        // `shown` is what to show: the same, where what is called is
        // written whole.
        json!([
            {"callee": "AES.new", "shown": "AES.new", "calls": 2},
            {"callee": "Fernet", "shown": "Fernet", "calls": 2}
        ])
    );
    // A wrapper: where it is, what it calls, and who calls it.
    let seal = &cipher["ways"][0];
    assert_eq!(seal["function"], json!("seal"));
    assert_eq!(seal["file"], json!("app/security/crypto.py"));
    assert_eq!(seal["at"]["line"], json!(8));
    assert_eq!(seal["direct"][0]["callee"], json!("Fernet"));
    assert_eq!(seal["direct"][0]["at"]["line"], json!(9));
    assert_eq!(
        seal["direct"][0]["text"],
        json!("return Fernet(KEY).encrypt(data)")
    );
    assert_eq!(seal["caller_sites"].as_array().unwrap().len(), 5);
    assert_eq!(
        seal["caller_sites"][0],
        json!({
            "file": "app/accounts.py",
            "function": "register",
            "at": {"line": 6, "column": 26, "end_line": 6, "end_column": 30},
            "unsure": false,
        })
    );
    // The top of a file has no function.
    assert_eq!(cipher["ways"][3]["function"], Value::Null);
    assert_eq!(cipher["ways"][3]["at"], Value::Null);
    assert_eq!(
        ways(family(&polled, "password-hash")),
        [
            "wrapper app/security/passwords.py::hash_password 2(0)",
            "direct legacy/users.py::reset_password 0(0)",
        ]
    );
}

#[test]
fn a_census_can_be_of_some_kinds_and_a_folder_has_one_at_a_time() {
    let tree = Tree::app("node");
    let (mut engine, workspace) = tree.open();
    let (first, polled) = census(
        &mut engine,
        json!({"workspace": workspace, "kinds": ["cipher"]}),
    );
    assert_eq!(polled["families"].as_array().unwrap().len(), 1);
    assert_eq!(
        ways(family(&polled, "cipher")),
        [
            "wrapper lib/crypto.js::seal 2(0)",
            "direct routes/export.js::exportAll 0(0)",
        ]
    );
    let (second, _) = census(&mut engine, json!({"workspace": workspace}));
    assert_eq!(
        refused(&mut engine, "flow.census_poll", json!({"census": first})),
        "no_such_census"
    );
    run(&mut engine, "flow.census_cancel", json!({"census": second}));
    assert_eq!(
        refused(&mut engine, "flow.census_poll", json!({"census": second})),
        "no_such_census"
    );
}

#[test]
fn tests_are_left_out_unless_the_folder_says() {
    let tree = Tree::app("python");
    tree.write(
        "tests/test_crypto.py",
        "from cryptography.fernet import Fernet\n\ndef test_it():\n    Fernet(b'k')\n",
    );
    let (mut engine, workspace) = tree.open();
    let (_, polled) = census(&mut engine, json!({"workspace": workspace}));
    assert_eq!(polled["tests_left_out"], json!(1));
    assert_eq!(
        family(&polled, "cipher")["ways"].as_array().unwrap().len(),
        4
    );
    tree.write(".drift/flow.toml", "tests = true\n");
    let (_, polled) = census(&mut engine, json!({"workspace": workspace}));
    assert_eq!(
        family(&polled, "cipher")["ways"].as_array().unwrap().len(),
        5
    );
}

#[test]
fn proposing_writes_nothing_and_its_edits_break_what_it_said_they_would() {
    let tree = Tree::app("python");
    tree.write(".drift/flow.toml", "# ours, kept by hand\ntests = false\n");
    let (mut engine, workspace) = tree.open();
    let (id, _) = census(&mut engine, json!({"workspace": workspace}));
    let proposed = run(
        &mut engine,
        "flow.census_propose",
        json!({"census": id, "kind": "cipher", "places": ["app/security/crypto.py::seal"]}),
    );
    assert_eq!(
        proposed["requirement"],
        json!({
            "name": "One way to encrypt",
            "from": "",
            "to": "",
            "through": null,
            "message": "use app.security.crypto.seal",
            "calls": "cipher",
            "only_in": ["app/security/crypto.py::seal"],
            "by": null,
        })
    );
    assert_eq!(proposed["mark"]["kind"], json!("sanctioned"));
    assert_eq!(
        proposed["mark"]["defined"],
        json!({"file": "app/security/crypto.py", "line": 8})
    );
    assert_eq!(proposed["allowed"], json!(1));
    assert_eq!(proposed["problem"], Value::Null);
    assert_eq!(proposed["already"], json!([]));
    let written = proposed["written"].as_str().unwrap();
    assert!(written.contains("[[require]]"), "{written}");
    assert!(written.contains("calls = \"cipher\""), "{written}");
    let breaks = proposed["breaks"].as_array().unwrap();
    let places: Vec<String> = breaks
        .iter()
        .map(|broken| {
            format!(
                "{}:{} {}",
                broken["file"].as_str().unwrap(),
                broken["at"]["line"],
                broken["callee"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(
        places,
        [
            "billing/export.py:5 Fernet",
            "legacy/sync.py:5 AES.new",
            "utils/fields.py:5 AES.new",
        ]
    );
    assert_eq!(
        breaks[0]["said"],
        json!("One way to encrypt: use app.security.crypto.seal")
    );
    // Asking wrote nothing.
    assert_eq!(
        tree.read(".drift/flow.toml"),
        "# ours, kept by hand\ntests = false\n"
    );

    // The edits are `flow.config_edit`'s, and keep what the file says.
    let edited = run(
        &mut engine,
        "flow.config_edit",
        json!({"workspace": workspace, "edits": proposed["edits"]}),
    );
    assert_eq!(edited["changed"], json!(true));
    let text = tree.read(".drift/flow.toml");
    assert!(text.starts_with("# ours, kept by hand\n"), "{text}");
    // A check then breaks where it was said it would, by the same
    // fingerprints.
    let check = run(&mut engine, "arch.start", json!({"workspace": workspace}))["check"]
        .as_u64()
        .unwrap();
    run(&mut engine, "arch.wait", json!({"check": check}));
    let checked = run(&mut engine, "arch.poll", json!({"check": check}));
    assert_eq!(checked["problems"], json!([]), "{checked}");
    let found: Vec<&Value> = checked["broken"]
        .as_array()
        .unwrap()
        .iter()
        .map(|broken| &broken["fingerprint"])
        .collect();
    let said: Vec<&Value> = breaks.iter().map(|broken| &broken["fingerprint"]).collect();
    assert_eq!(found, said);
    assert_eq!(found.len(), 3);
}

#[test]
fn a_choice_that_cannot_be_is_refused_and_so_is_a_census_not_there() {
    let tree = Tree::app("python");
    let (mut engine, workspace) = tree.open();
    let (id, _) = census(&mut engine, json!({"workspace": workspace}));
    let propose = |engine: &mut Engine, kind: &str, place: &str| {
        refused(
            engine,
            "flow.census_propose",
            json!({"census": id, "kind": kind, "places": [place]}),
        )
    };
    assert_eq!(
        propose(&mut engine, "cipher", "tools/archive.py::seal"),
        "bad_choice"
    );
    assert_eq!(propose(&mut engine, "nothing", "app"), "bad_choice");
    assert_eq!(
        refused(
            &mut engine,
            "flow.census_propose",
            json!({"census": id + 100, "kind": "cipher", "places": ["app"]}),
        ),
        "no_such_census"
    );
    assert_eq!(
        refused(&mut engine, "flow.census_wait", json!({"census": id + 100})),
        "no_such_census"
    );
    // A file with rules that cannot take the edits says so, and still
    // says what would break.
    tree.write(".drift/flow.toml", "require = 3\n");
    let proposed = run(
        &mut engine,
        "flow.census_propose",
        json!({"census": id, "kind": "cipher", "places": ["app/security/crypto.py"]}),
    );
    assert!(
        proposed["problem"]
            .as_str()
            .unwrap()
            .contains(".drift/flow.toml")
    );
    assert_eq!(proposed["mark"], Value::Null);
    assert_eq!(proposed["breaks"].as_array().unwrap().len(), 3);
}
