//! Architecture rules, as commands: a folder's requirements of its
//! paths are checked off to one side, and what breaks one is handed
//! over, marked where it is in what is open, and said as a problem.
//! What `drift-flow` finds is tested there.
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

/// The code a command refuses with.
fn refused(engine: &mut Engine, name: &str, args: Value) -> String {
    match engine.run(name, args) {
        Ok(answer) => panic!("{name} answered: {answer}"),
        Err(error) => error.code.to_string(),
    }
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A folder of files, gone when this is dropped.
struct Tree(PathBuf);

impl Tree {
    fn new(files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "drift-kernel-arch-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let tree = Self(drift_buffer::file::real_path(&root).unwrap());
        for (path, text) in files {
            tree.write(path, text);
        }
        tree
    }

    fn write(&self, path: &str, text: &str) {
        let whole = self.0.join(path);
        fs::create_dir_all(whole.parent().unwrap()).unwrap();
        fs::write(whole, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap_or_default()
    }

    fn path(&self, path: &str) -> String {
        self.0
            .join(path.replace('/', std::path::MAIN_SEPARATOR_STR))
            .to_string_lossy()
            .into_owned()
    }

    /// Opens the folder in an engine that knows the packs, and waits
    /// for its files to be listed.
    fn open(&self) -> (Engine, u64) {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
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

use drift_kernel::{MARK_ERROR, MARK_HINT, MARK_WARNING};

const APP: &str = "\
from flask import request

import db


def search():
    q = request.args.get('q')
    return db.run_query(q)
";
const DB: &str = "\
def run_query(q):
    cursor.execute(q)
";
const RULES: &str = r#"
[[mark]]
name = "Login check"
kind = "auth"
symbols = ["require_login"]

[[require]]
name = "Logins are checked"
from = "request"
to = "sql"
through = "auth"
"#;

fn app() -> Tree {
    Tree::new(&[
        ("app.py", APP),
        ("store/db.py", DB),
        (".drift/flow.toml", RULES),
    ])
}

/// Checks the folder's requirements, waits, and gives what was found.
fn checked(engine: &mut Engine, workspace: u64) -> Value {
    let check = run(engine, "arch.start", json!({"workspace": workspace}))["check"]
        .as_u64()
        .expect("a number");
    run(engine, "arch.wait", json!({"check": check}));
    run(engine, "arch.poll", json!({"check": check}))
}

/// What breaks a requirement, as its name, its place, and what it says.
fn broken(found: &Value) -> Vec<String> {
    found["broken"]
        .as_array()
        .unwrap_or_else(|| panic!("broken: {found}"))
        .iter()
        .map(|broken| {
            format!(
                "{} at {}:{}:{}: {}",
                broken["requirement"].as_str().unwrap(),
                broken["file"].as_str().unwrap(),
                broken["at"]["line"],
                broken["at"]["column"],
                broken["said"].as_str().unwrap()
            )
        })
        .collect()
}

/// The marks of what is wrong on the first `count` lines of a view.
fn problems_marked(engine: &Engine, view: u64, count: u32) -> Vec<Vec<(u32, u32, u8)>> {
    let viewport = engine.viewport(view, 0, count).expect("a viewport");
    viewport
        .lines
        .iter()
        .map(|line| {
            viewport
                .marks(line)
                .iter()
                .filter(|mark| (MARK_ERROR..=MARK_HINT).contains(&mark.kind))
                .map(|mark| (mark.start, mark.end, mark.kind))
                .collect()
        })
        .collect()
}

fn open(engine: &mut Engine, path: &str) -> (u64, u64) {
    let opened = run(engine, "doc.open", json!({"path": path}));
    (
        opened["id"].as_u64().expect("an id"),
        opened["view"].as_u64().expect("a view"),
    )
}

#[test]
fn a_path_that_skips_the_check_breaks_the_requirement_at_its_sink() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let found = checked(&mut engine, workspace);
    assert_eq!(found["done"], json!(true));
    assert_eq!(found["problems"], json!([]));
    assert_eq!(
        broken(&found),
        [
            "Logins are checked at store/db.py:1:4: Logins are checked: Flask request data at app.py:7 reaches here by calls, passing no auth"
        ]
    );
    assert_eq!(
        found["requirements"],
        json!([{"name": "Logins are checked", "from": "request", "to": "sql", "through": "auth",
                "calls": null, "only_in": [], "broken": 1}])
    );
    // The path is a path as a look gives one.
    assert_eq!(
        found["broken"][0]["path"]["source"]["file"],
        json!("app.py")
    );
    assert_eq!(
        found["broken"][0]["path"]["hops"].as_array().map(Vec::len),
        Some(1)
    );
}

#[test]
fn a_check_on_the_way_keeps_it_and_what_is_not_saved_is_read_as_it_is() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let (doc, _) = open(&mut engine, &tree.path("app.py"));
    let at = APP.find("    return db.run_query(q)").expect("the call") as u64;
    run(
        &mut engine,
        "edit.replace",
        json!({"doc": doc, "start": at, "end": at, "text": "    require_login()\n"}),
    );
    assert!(broken(&checked(&mut engine, workspace)).is_empty());
    assert!(
        !tree.read("app.py").contains("require_login"),
        "nothing is saved"
    );
    run(&mut engine, "edit.undo", json!({"doc": doc}));
    assert_eq!(broken(&checked(&mut engine, workspace)).len(), 1);
}

#[test]
fn what_breaks_a_requirement_is_marked_where_it_is_and_is_said_as_a_problem() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let (doc, view) = open(&mut engine, &tree.path("store/db.py"));
    checked(&mut engine, workspace);
    assert_eq!(
        problems_marked(&engine, view, 2),
        [vec![], vec![(4, 18, MARK_WARNING)]]
    );
    let said = run(&mut engine, "lsp.diagnostics", json!({"doc": doc}));
    assert_eq!(said["diagnostics"][0]["source"], json!("drift"));
    assert_eq!(said["diagnostics"][0]["code"], json!("Logins are checked"));
    assert_eq!(said["diagnostics"][0]["severity"], json!("warning"));
    assert_eq!(said["diagnostics"][0]["line"], json!(1));
    // The mark stays on its text as lines are written above it.
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "# first\n"}),
    );
    assert_eq!(
        problems_marked(&engine, view, 3),
        [vec![], vec![], vec![(4, 18, MARK_WARNING)]]
    );
    // Once nothing breaks it, the mark goes.
    tree.write(".drift/flow.toml", "");
    checked(&mut engine, workspace);
    assert_eq!(problems_marked(&engine, view, 3), [vec![], vec![], vec![]]);
    assert_eq!(
        run(&mut engine, "lsp.diagnostics", json!({"doc": doc}))["diagnostics"],
        json!([])
    );
}

#[test]
fn a_file_opened_after_the_check_is_marked_and_every_file_is_listed() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    checked(&mut engine, workspace);
    let problems = run(&mut engine, "lsp.problems", json!({}));
    assert_eq!(
        problems["files"][0]["path"],
        json!(tree.path("store/db.py"))
    );
    assert_eq!(problems["files"][0]["warnings"], json!(1));
    let (_, view) = open(&mut engine, &tree.path("store/db.py"));
    assert_eq!(
        problems_marked(&engine, view, 2),
        [vec![], vec![(4, 18, MARK_WARNING)]]
    );
}

#[test]
fn a_folder_with_no_requirements_reads_nothing() {
    let tree = app();
    tree.write(".drift/flow.toml", "");
    let (mut engine, workspace) = tree.open();
    let found = checked(&mut engine, workspace);
    assert_eq!(found["done"], json!(true));
    assert_eq!(found["files"], json!(0));
    assert_eq!(found["requirements"], json!([]));
    assert_eq!(found["broken"], json!([]));
}

#[test]
fn what_is_wrong_with_the_requirements_is_said() {
    let tree = app();
    tree.write(
        ".drift/flow.toml",
        "[[require]]\nname = \"Typo\"\nfrom = \"requst\"\nto = \"sql\"\n",
    );
    let (mut engine, workspace) = tree.open();
    let found = checked(&mut engine, workspace);
    assert_eq!(
        found["problems"],
        json!(["the requirement \"Typo\" is from \"requst\", which no source is called or is of"])
    );
    tree.write(".drift/flow.toml", "[[require]]\nname = 3\n");
    let found = checked(&mut engine, workspace);
    let problems = found["problems"].as_array().expect("problems");
    assert!(
        problems[0]
            .as_str()
            .unwrap()
            .starts_with(".drift/flow.toml: line 2"),
        "{problems:?}"
    );
}

#[test]
fn a_check_can_be_called_off_and_is_then_no_more() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let check = run(&mut engine, "arch.start", json!({"workspace": workspace}))["check"]
        .as_u64()
        .unwrap();
    run(&mut engine, "arch.cancel", json!({"check": check}));
    assert_eq!(
        refused(&mut engine, "arch.poll", json!({"check": check})),
        "no_such_check"
    );
}

#[test]
fn a_name_is_marked_as_being_for_something() {
    let tree = app();
    tree.write(
        ".drift/flow.toml",
        RULES
            .replace(
                "symbols = [\"require_login\"]",
                "symbols = [\"nothing_at_all\"]",
            )
            .as_str(),
    );
    let (mut engine, workspace) = tree.open();
    let marked = run(
        &mut engine,
        "flow.mark",
        json!({"workspace": workspace, "name": "check_user", "as": "mark", "kind": "auth"}),
    );
    assert_eq!(marked["changed"], json!(true));
    assert!(tree.read(".drift/flow.toml").contains(
        "[[mark]]\nname = \"check_user (marked auth)\"\nkind = \"auth\"\nsymbols = [\"check_user\", \"*.check_user\"]\n"
    ));
    assert_eq!(
        refused(
            &mut engine,
            "flow.mark",
            json!({"workspace": workspace, "name": "check_user", "as": "mark"})
        ),
        "bad_arguments"
    );
    let catalog = run(&mut engine, "flow.catalog", json!({"workspace": workspace}));
    let python = catalog["languages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|language| language["pack"] == json!("python"))
        .expect("python");
    let marks: Vec<&str> = python["marks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|mark| mark["name"].as_str().unwrap())
        .collect();
    // The pack's marks first, then the folder's own. The families are
    // no pack's marks now (they are made of capabilities): what the
    // pack still ships is its unsafe loading.
    assert!(marks[0].starts_with("Python unsafe loading"), "{marks:?}");
    assert_eq!(
        marks[marks.len() - 2..],
        ["Login check", "check_user (marked auth)"]
    );
    assert_eq!(
        catalog["requirements"][0]["name"],
        json!("Logins are checked")
    );
}

#[test]
fn closing_the_folder_takes_its_marks_back() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let (doc, view) = open(&mut engine, &tree.path("store/db.py"));
    checked(&mut engine, workspace);
    assert_eq!(problems_marked(&engine, view, 2)[1].len(), 1);
    run(
        &mut engine,
        "workspace.close",
        json!({"workspace": workspace}),
    );
    assert_eq!(problems_marked(&engine, view, 2), [vec![], vec![]]);
    assert_eq!(
        run(&mut engine, "lsp.diagnostics", json!({"doc": doc}))["diagnostics"],
        json!([])
    );
    assert_eq!(
        run(&mut engine, "lsp.problems", json!({}))["files"],
        json!([])
    );
}

#[test]
fn a_call_made_outside_where_it_may_be_breaks_it_at_the_call_with_a_fingerprint() {
    let crypto = "\
from cryptography.fernet import Fernet


def encrypt(key, data):
    return Fernet(key).encrypt(data)
";
    // Imported, as a call is a cipher's by what it is a call of.
    let billing = "\
from cryptography.fernet import Fernet


def export(key, rows):
    return Fernet(key).encrypt(rows)
";
    let tree = Tree::new(&[
        ("app/security/crypto.py", crypto),
        ("app/billing/export.py", billing),
        (
            ".drift/flow.toml",
            "[[require]]\nname = \"One way to encrypt\"\ncalls = \"cipher\"\n\
             only_in = [\"app/security/crypto.py\"]\n",
        ),
    ]);
    let (mut engine, workspace) = tree.open();
    let (doc, view) = open(&mut engine, &tree.path("app/billing/export.py"));
    let found = checked(&mut engine, workspace);
    assert_eq!(found["problems"], json!([]));
    assert_eq!(
        broken(&found),
        [
            "One way to encrypt at app/billing/export.py:4:11: One way to encrypt: Fernet is called \
          here, outside app/security/crypto.py"
        ]
    );
    assert_eq!(
        found["requirements"],
        json!([{"name": "One way to encrypt", "from": "", "to": "", "through": null,
                "calls": "cipher", "only_in": ["app/security/crypto.py"], "broken": 1}])
    );
    let entry = &found["broken"][0];
    let fingerprint = entry["fingerprint"]
        .as_str()
        .expect("a fingerprint")
        .to_string();
    assert_eq!(fingerprint.len(), 16);
    assert_eq!(entry["calls"], json!("cipher"));
    assert_eq!(entry["callee"], json!("Fernet"));
    // A shell that reads only paths still reads it: the call alone, at
    // both ends.
    assert_eq!(
        entry["path"]["sink"]["file"],
        json!("app/billing/export.py")
    );
    assert_eq!(entry["path"]["hops"], json!([]));
    assert_eq!(entry["path"]["fingerprint"], json!(fingerprint));
    // Marked at the call, and said as a problem.
    assert_eq!(
        problems_marked(&engine, view, 5),
        [vec![], vec![], vec![], vec![], vec![(11, 17, MARK_WARNING)]]
    );
    let said = run(&mut engine, "lsp.diagnostics", json!({"doc": doc}));
    assert_eq!(said["diagnostics"][0]["code"], json!("One way to encrypt"));
    // Lines written above it leave its fingerprint as it was.
    tree.write("app/billing/export.py", &format!("import os\n\n{billing}"));
    run(&mut engine, "doc.close", json!({"doc": doc}));
    let again = checked(&mut engine, workspace);
    assert_eq!(again["broken"][0]["at"]["line"], json!(6));
    assert_eq!(again["broken"][0]["fingerprint"], json!(fingerprint));
}

const SEALED: &str = "\
from flask import request

from app import crypto


def create():
    row = request.form
    db.save(crypto.encrypt(row))


def update():
    row = request.form
    crypto.encrypt(other)
    db.save(row)


def store(record):
    db.save(record)


class Cache:
    def flush(self):
        db.save(self.pending)
";
const SEALED_RULES: &str = r#"
[[sink]]
name = "Datastore"
kind = "datastore"
symbols = ["*.save"]

[[mark]]
name = "Encryption"
kind = "encrypt"
symbols = ["*.encrypt"]

[[require]]
name = "Encrypted"
to = "datastore"
through = "encrypt"
by = "value"

[[require]]
name = "Sealed"
from = "request"
to = "datastore"
through = "encrypt"
by = "value"
"#;

#[test]
fn every_write_and_by_value_are_checked_and_what_cannot_be_told_is_uncertain() {
    let tree = Tree::new(&[("app.py", SEALED), (".drift/flow.toml", SEALED_RULES)]);
    let (mut engine, workspace) = tree.open();
    let found = checked(&mut engine, workspace);
    assert_eq!(found["done"], json!(true));
    assert_eq!(found["problems"], json!([]));
    assert_eq!(
        broken(&found),
        [
            "Encrypted at app.py:13:4: Encrypted: handed here from app.py:12, not as what encrypt made",
            "Encrypted at app.py:17:4: Encrypted: handed here from app.py:17, not as what encrypt made",
            "Encrypted at app.py:22:8: Encrypted: drift cannot tell whether what is handed here passed encrypt",
            "Sealed at app.py:13:4: Sealed: Flask request data at app.py:12 reaches here by calls, not as what encrypt made"
        ]
    );
    let uncertain: Vec<bool> = found["broken"]
        .as_array()
        .unwrap()
        .iter()
        .map(|broken| broken["uncertain"].as_bool().unwrap())
        .collect();
    assert_eq!(uncertain, [false, false, true, false]);
    // Each is known by a fingerprint, as any break is, and no two alike.
    let mut fingerprints: Vec<&str> = found["broken"]
        .as_array()
        .unwrap()
        .iter()
        .map(|broken| broken["fingerprint"].as_str().expect("a fingerprint"))
        .collect();
    assert!(fingerprints.iter().all(|one| one.len() == 16));
    fingerprints.sort_unstable();
    fingerprints.dedup();
    assert_eq!(fingerprints.len(), 4);
    assert_eq!(found["broken"][3]["by"], json!("value"));
    assert_eq!(
        found["requirements"],
        json!([
            {"name": "Encrypted", "from": "", "to": "datastore", "through": "encrypt",
             "calls": null, "only_in": [], "by": "value", "broken": 2, "uncertain": 1},
            {"name": "Sealed", "from": "request", "to": "datastore", "through": "encrypt",
             "calls": null, "only_in": [], "by": "value", "broken": 1}
        ])
    );
    // flow.config shows them as the file says, `from` empty for none.
    let config = run(&mut engine, "flow.config", json!({"workspace": workspace}));
    let said: Vec<(Value, Value)> = config["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|requirement| (requirement["from"].clone(), requirement["by"].clone()))
        .collect();
    assert_eq!(
        said,
        [
            (json!(""), json!("value")),
            (json!("request"), json!("value"))
        ]
    );
    assert_eq!(config["requirements"][0]["unknown"], json!([]));
}

#[test]
fn an_accepted_break_is_said_as_accepted_and_is_not_marked_nor_counted() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let (doc, view) = open(&mut engine, &tree.path("store/db.py"));
    let found = checked(&mut engine, workspace);
    let fingerprint = found["broken"][0]["fingerprint"]
        .as_str()
        .expect("a fingerprint")
        .to_string();
    assert!(found["broken"][0].get("accepted").is_none(), "{found}");
    assert!(found["requirements"][0].get("accepted").is_none());
    // As the gate reads the file: by the fingerprint alone.
    tree.write(
        ".drift/accepted.toml",
        &format!("# Debt.\n[[accepted]]\nfingerprint = \"{fingerprint}\"\nwhy = \"public\"\n"),
    );
    let found = checked(&mut engine, workspace);
    assert_eq!(found["problems"], json!([]));
    assert_eq!(broken(&found).len(), 1, "it is still said");
    assert_eq!(found["broken"][0]["accepted"], json!(true));
    assert_eq!(found["broken"][0]["fingerprint"], json!(fingerprint));
    assert_eq!(
        found["requirements"],
        json!([{"name": "Logins are checked", "from": "request", "to": "sql", "through": "auth",
                "calls": null, "only_in": [], "broken": 0, "accepted": 1}])
    );
    assert_eq!(problems_marked(&engine, view, 2), [vec![], vec![]]);
    assert_eq!(
        run(&mut engine, "lsp.diagnostics", json!({"doc": doc}))["diagnostics"],
        json!([])
    );
    // Another break's fingerprint accepts nothing here; a file that
    // cannot be read accepts nothing, and says so.
    tree.write(
        ".drift/accepted.toml",
        "[[accepted]]\nfingerprint = \"0000000000000000\"\n",
    );
    let found = checked(&mut engine, workspace);
    assert!(found["broken"][0].get("accepted").is_none());
    assert_eq!(found["requirements"][0]["broken"], json!(1));
    tree.write(".drift/accepted.toml", "[[accepted]\n");
    let found = checked(&mut engine, workspace);
    assert_eq!(found["requirements"][0]["broken"], json!(1));
    assert!(
        found["problems"][0]
            .as_str()
            .is_some_and(|problem| problem.starts_with(".drift/accepted.toml: ")),
        "{found}"
    );
    assert_eq!(
        problems_marked(&engine, view, 2),
        [vec![], vec![(4, 18, MARK_WARNING)]]
    );
}

#[test]
fn accepting_a_break_writes_it_as_the_gate_does_and_takes_its_mark_away() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let (doc, view) = open(&mut engine, &tree.path("store/db.py"));
    let check = run(&mut engine, "arch.start", json!({"workspace": workspace}))["check"]
        .as_u64()
        .expect("a number");
    run(&mut engine, "arch.wait", json!({"check": check}));
    let found = run(&mut engine, "arch.poll", json!({"check": check}));
    let fingerprint = found["broken"][0]["fingerprint"]
        .as_str()
        .expect("a fingerprint")
        .to_string();
    assert_eq!(
        problems_marked(&engine, view, 2),
        [vec![], vec![(4, 18, MARK_WARNING)]]
    );
    // What a person keeps in the file stays as it is written.
    let before =
        "# What we let through, and why.\n\n[[accepted]]\nfingerprint = \"abc\"  # the search\n";
    tree.write(".drift/accepted.toml", before);
    let accepted = run(
        &mut engine,
        "flow.accept",
        json!({
            "workspace": workspace,
            "breaks": [{"fingerprint": fingerprint}, {"fingerprint": "abc"},
                       {"fingerprint": "feed", "requirement": "Another", "where": "x.py:3"}],
            "why": "the search is \"public\"",
            "by": "Ada",
        }),
    );
    assert_eq!(accepted["path"], json!(".drift/accepted.toml"));
    assert_eq!(accepted["written"], json!(2));
    assert_eq!(accepted["already"], json!(["abc"]));
    assert_eq!(accepted["waits_for_seal"], json!(false));
    // What was not said of the break is what the last check says.
    assert_eq!(
        accepted["accepted"][0]["requirement"],
        json!("Logins are checked")
    );
    assert_eq!(accepted["accepted"][0]["where"], json!("store/db.py:2"));
    let at = accepted["accepted"][0]["at"].as_str().expect("a time");
    let written = tree.read(".drift/accepted.toml");
    assert_eq!(
        written,
        format!(
            "{before}\n[[accepted]]\nfingerprint = \"{fingerprint}\"\n\
             requirement = \"Logins are checked\"\nby = \"Ada\"\nat = {at}\n\
             why = 'the search is \"public\"'\nwhere = \"store/db.py:2\"\n\n\
             [[accepted]]\nfingerprint = \"feed\"\nrequirement = \"Another\"\nby = \"Ada\"\n\
             at = {at}\nwhy = 'the search is \"public\"'\nwhere = \"x.py:3\"\n"
        )
    );
    // The mark is gone at once, and the check already made says it is
    // accepted.
    assert_eq!(problems_marked(&engine, view, 2), [vec![], vec![]]);
    assert_eq!(
        run(&mut engine, "lsp.diagnostics", json!({"doc": doc}))["diagnostics"],
        json!([])
    );
    let found = run(&mut engine, "arch.poll", json!({"check": check}));
    assert_eq!(found["broken"][0]["accepted"], json!(true));
    assert_eq!(found["requirements"][0]["broken"], json!(0));
    assert_eq!(found["requirements"][0]["accepted"], json!(1));
    // Again writes nothing.
    let again = run(
        &mut engine,
        "flow.accept",
        json!({"workspace": workspace, "breaks": [{"fingerprint": fingerprint}],
               "why": "again", "by": "Ada"}),
    );
    assert_eq!(again["written"], json!(0));
    assert_eq!(tree.read(".drift/accepted.toml"), written);
    // Where the folder's assertions are sealed, what is written waits.
    tree.write(".drift/owners", "ada@example.com ssh-ed25519 AAAA\n");
    let waits = run(
        &mut engine,
        "flow.accept",
        json!({"workspace": workspace, "breaks": [{"fingerprint": "beef"}],
               "why": "later", "by": "Ada"}),
    );
    assert_eq!(waits["waits_for_seal"], json!(true));
}

#[test]
fn accepting_needs_a_reason_and_a_file_that_can_be_read() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let ask = |why: &str, by: &str, breaks: Value| json!({"workspace": workspace, "breaks": breaks, "why": why, "by": by});
    let one = json!([{"fingerprint": "abc"}]);
    assert_eq!(
        refused(&mut engine, "flow.accept", ask(" ", "Ada", one.clone())),
        "bad_arguments"
    );
    assert_eq!(
        refused(&mut engine, "flow.accept", ask("why", "", one.clone())),
        "bad_arguments"
    );
    assert_eq!(
        refused(&mut engine, "flow.accept", ask("why", "Ada", json!([]))),
        "bad_arguments"
    );
    assert_eq!(
        refused(
            &mut engine,
            "flow.accept",
            json!({"workspace": 99, "breaks": one, "why": "why", "by": "Ada"})
        ),
        "no_such_workspace"
    );
    assert_eq!(tree.read(".drift/accepted.toml"), "");
    // A file that cannot be read is not written over.
    tree.write(".drift/accepted.toml", "[[accepted]\n");
    assert_eq!(
        refused(&mut engine, "flow.accept", ask("why", "Ada", one)),
        "not_written"
    );
    assert_eq!(tree.read(".drift/accepted.toml"), "[[accepted]\n");
}

#[test]
fn taking_an_accepted_break_back_removes_its_entry_and_marks_it_again() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let (_, view) = open(&mut engine, &tree.path("store/db.py"));
    let check = run(&mut engine, "arch.start", json!({"workspace": workspace}))["check"]
        .as_u64()
        .expect("a number");
    run(&mut engine, "arch.wait", json!({"check": check}));
    let found = run(&mut engine, "arch.poll", json!({"check": check}));
    let fingerprint = found["broken"][0]["fingerprint"]
        .as_str()
        .expect("a fingerprint")
        .to_string();
    let kept =
        "# What we let through, and why.\n\n[[accepted]]\nfingerprint = \"abc\"  # the search\n";
    tree.write(".drift/accepted.toml", kept);
    run(
        &mut engine,
        "flow.accept",
        json!({"workspace": workspace, "breaks": [{"fingerprint": &fingerprint}],
               "why": "for now", "by": "Ada"}),
    );
    assert_eq!(problems_marked(&engine, view, 2), [vec![], vec![]]);
    // Taken back: the entry goes, the rest stays as written, and the
    // break is marked and counted as broken again.
    let back = run(
        &mut engine,
        "flow.unaccept",
        json!({"workspace": workspace,
               "fingerprints": [&fingerprint, "never-accepted", format!(" {fingerprint} ")]}),
    );
    assert_eq!(back["path"], json!(".drift/accepted.toml"));
    assert_eq!(back["removed"], json!([&fingerprint]));
    assert_eq!(back["waits_for_seal"], json!(false));
    assert_eq!(tree.read(".drift/accepted.toml"), kept);
    assert_eq!(
        problems_marked(&engine, view, 2),
        [vec![], vec![(4, 18, MARK_WARNING)]]
    );
    let found = run(&mut engine, "arch.poll", json!({"check": check}));
    assert_ne!(found["broken"][0]["accepted"], json!(true));
    assert_eq!(found["requirements"][0]["broken"], json!(1));
    assert_eq!(found["requirements"][0]["accepted"], json!(null));
    // Again removes nothing and writes nothing.
    let again = run(
        &mut engine,
        "flow.unaccept",
        json!({"workspace": workspace, "fingerprints": [&fingerprint]}),
    );
    assert_eq!(again["removed"], json!([]));
    assert_eq!(tree.read(".drift/accepted.toml"), kept);
    // Where the folder's assertions are sealed, the change waits.
    tree.write(".drift/owners", "ada@example.com ssh-ed25519 AAAA\n");
    let waits = run(
        &mut engine,
        "flow.unaccept",
        json!({"workspace": workspace, "fingerprints": ["abc"]}),
    );
    assert_eq!(waits["removed"], json!(["abc"]));
    assert_eq!(waits["waits_for_seal"], json!(true));
    assert!(!tree.read(".drift/accepted.toml").contains("abc"));
}

#[test]
fn taking_back_needs_a_fingerprint_and_a_file_that_can_be_read() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let ask = |fingerprints: Value| json!({"workspace": workspace, "fingerprints": fingerprints});
    assert_eq!(
        refused(&mut engine, "flow.unaccept", ask(json!([]))),
        "bad_arguments"
    );
    assert_eq!(
        refused(&mut engine, "flow.unaccept", ask(json!(["abc", " "]))),
        "bad_arguments"
    );
    assert_eq!(
        refused(
            &mut engine,
            "flow.unaccept",
            json!({"workspace": 99, "fingerprints": ["abc"]})
        ),
        "no_such_workspace"
    );
    // With no file there is nothing to take out, and none is made.
    let none = run(&mut engine, "flow.unaccept", ask(json!(["abc"])));
    assert_eq!(none["removed"], json!([]));
    assert!(!std::path::Path::new(&tree.path(".drift/accepted.toml")).exists());
    // A file that cannot be read is not written over.
    tree.write(".drift/accepted.toml", "[[accepted]\n");
    assert_eq!(
        refused(&mut engine, "flow.unaccept", ask(json!(["abc"]))),
        "not_written"
    );
    assert_eq!(tree.read(".drift/accepted.toml"), "[[accepted]\n");
}

/// FNV-1a, 64 bits, as a fingerprint is made.
fn fnv(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[test]
fn a_retired_familys_call_is_accepted_under_any_rule_its_family_had() {
    // Ruby's cipher was three rules in the pack; a call is known by the
    // first, and what was accepted under another is accepted still,
    // and said by the fingerprint it was accepted under.
    let legacy = "\
require 'openssl'

class Legacy
  def seal
    OpenSSL::Cipher.new('aes-256-gcm')
  end
end
";
    let tree = Tree::new(&[
        ("lib/legacy.rb", legacy),
        (
            ".drift/flow.toml",
            "[[require]]\nname = \"One way to encrypt\"\ncalls = \"cipher\"\n\
             only_in = [\"lib/crypto.rb\"]\n",
        ),
    ]);
    let (mut engine, workspace) = tree.open();
    let found = checked(&mut engine, workspace);
    assert_eq!(found["problems"], json!([]));
    assert_eq!(broken(&found).len(), 1, "{found}");
    let first = found["broken"][0]["fingerprint"]
        .as_str()
        .unwrap()
        .to_string();
    let known = |rule: &str| {
        fnv(&format!(
            "only\nOne way to encrypt\n{rule}\nlib/legacy.rb\nseal\nnew"
        ))
    };
    assert_eq!(
        first,
        known("Ruby cipher (OpenSSL::Cipher, RbNaCl, MessageEncryptor, Lockbox)")
    );
    let other = known("Ruby encryptor gem (Encryptor.encrypt, Encryptor.decrypt)");
    tree.write(
        ".drift/accepted.toml",
        &format!("[[accepted]]\nfingerprint = \"{other}\"\nwhy = \"debt\"\n"),
    );
    let found = checked(&mut engine, workspace);
    assert_eq!(found["broken"][0]["accepted"], json!(true), "{found}");
    assert_eq!(found["broken"][0]["fingerprint"], json!(other));
    assert_eq!(found["requirements"][0]["broken"], json!(0));
}

#[test]
fn a_secure_finding_is_visible_in_the_editor_and_cannot_be_waived() {
    let tree = Tree::new(&[
        ("app.py", "def update(row):\n    db.save(row)\n"),
        (
            "guards.py",
            "def validate_record(row):\n    return row.strip()\n",
        ),
        (
            ".drift/flow.toml",
            r#"policy_version = 1
[[sink]]
name = "Stored record"
kind = "record-write"
symbols = ["*.save"]

[[mark]]
name = "Record validator"
kind = "approved-validation"
symbols = ["validate_record"]
defined = { file = "guards.py", line = 0 }

[[require]]
name = "Validate records"
secure = true
to = "record-write"
through = "approved-validation"
by = "value"
"#,
        ),
    ]);
    let (mut engine, workspace) = tree.open();
    let check = run(&mut engine, "arch.start", json!({"workspace": workspace}))["check"].clone();
    run(&mut engine, "arch.wait", json!({"check": check}));
    let found = run(&mut engine, "arch.poll", json!({"check": check}));
    let item = &found["broken"][0];
    assert_eq!(item["would_block"], true, "{found}");
    assert_eq!(item["evidence"]["example"], "guards.py::validate_record");
    let args = json!({"workspace": workspace, "breaks": [{"fingerprint": item["fingerprint"], "requirement":"another"}], "why":"waive","by":"Agent"});
    assert_eq!(refused(&mut engine, "flow.accept", args), "not_written");
    assert_eq!(tree.read(".drift/accepted.toml"), "");
}
