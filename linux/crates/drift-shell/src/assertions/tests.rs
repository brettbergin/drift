//! The Assertions models, held to the engine's and the gate's answers
//! as they are written (docs/commands.md, docs/gate.md).

use super::*;
use crate::flow_console::Config;
use serde_json::json;

fn requirement(value: Value) -> Requirement {
    serde_json::from_value(value).unwrap()
}

fn config() -> Config {
    serde_json::from_value(json!({
        "path": "/f/.drift/flow.toml",
        "exists": true,
        "version": "aa",
        "look": {"depth": 8, "returns": 1, "each": 3, "limit": 500},
        "usual": {"depth": 8, "returns": 1, "each": 3, "limit": 500},
        "most": {"depth": 32, "returns": 32, "each": 20, "limit": 5000},
        "rules": [
            {"as": "source", "name": "Flask request data", "kind": "request", "from": "pack", "on": true},
            {"as": "sink", "name": "SQL execution", "kind": "sql", "from": "pack", "on": true},
            {"as": "sink", "name": "Database writes", "kind": "datastore", "from": "folder", "on": true},
            {"as": "mark", "name": "Python cipher (cryptography, PyCryptodome, PyNaCl)", "kind": "cipher",
             "language": "python", "from": "pack", "on": true},
            {"as": "mark", "name": "Login check", "kind": "auth", "from": "folder", "on": true},
            {"as": "mark", "name": "seal (the one way to encrypt)", "kind": "sanctioned", "from": "folder", "on": true},
        ],
        "requirements": [
            {"name": "Logins are checked", "from": "request", "to": "sql", "through": "auth",
             "message": null, "by": "call", "calls": null, "only_in": [], "unknown": []},
            {"name": "One way to encrypt", "from": "", "to": "", "through": null,
             "message": "use app.security.crypto.seal", "calls": "cipher",
             "only_in": ["app/security/crypto.py::seal"], "by": "call", "unknown": []},
        ],
    }))
    .unwrap()
}

fn place(line: u64, column: u64) -> Value {
    json!({"line": line, "column": column, "end_line": line, "end_column": column + 6})
}

fn end(file: &str, line: u64) -> Value {
    json!({"rule": "", "kind": "", "file": file, "function": null, "at": place(line, 4), "text": ""})
}

fn broken(requirement: &str, file: &str, line: u64, fingerprint: &str, more: Value) -> Value {
    let callee = more["callee"].as_str().unwrap_or("Fernet");
    let mut broken = json!({
        "requirement": requirement,
        "through": null,
        "by": "call",
        "uncertain": false,
        "said": format!("{requirement}: {callee} is called here, outside app/security/crypto.py::seal"),
        "file": file,
        "at": place(line, 11),
        "fingerprint": fingerprint,
        "path": {"source": end(file, line), "hops": [], "sink": end(file, line), "confidence": 1.0,
                 "fingerprint": fingerprint},
    });
    for (key, value) in more.as_object().unwrap() {
        broken[key] = value.clone();
    }
    broken
}

/// A check of a folder with an Only Here broken three ways (one accepted)
/// and an every-write drift is not sure of, as `arch.poll` says them.
fn checked() -> arch::Progress {
    serde_json::from_value(json!({
        "done": true,
        "requirements": [
            {"name": "One way to encrypt", "from": "", "to": "", "through": null, "calls": "cipher",
             "only_in": ["app/security/crypto.py::seal"], "broken": 2, "accepted": 1},
            {"name": "Every write is encrypted", "from": "", "to": "datastore", "through": "encrypt",
             "calls": null, "only_in": [], "broken": 0, "by": "value", "uncertain": 1},
            {"name": "Logins are checked", "from": "request", "to": "sql", "through": "auth",
             "calls": null, "only_in": [], "broken": 0},
        ],
        "broken": [
            broken("One way to encrypt", "legacy/sync.py", 5, "fd1c", json!({"accepted": true,
                "calls": "cipher", "callee": "AES.new", "only_in": ["app/security/crypto.py::seal"]})),
            broken("One way to encrypt", "billing/export.py", 5, "1fa5", json!({
                "calls": "cipher", "callee": "Fernet", "only_in": ["app/security/crypto.py::seal"]})),
            broken("One way to encrypt", "utils/fields.py", 5, "0ef2", json!({
                "calls": "cipher", "callee": "AES.new", "only_in": ["app/security/crypto.py::seal"]})),
            broken("Every write is encrypted", "app/models.py", 9, "77aa", json!({
                "uncertain": true, "by": "value", "through": "encrypt",
                "said": "Every write is encrypted: drift cannot tell whether what is handed here passed encrypt"})),
        ],
    }))
    .unwrap()
}

#[test]
fn every_kind_reads_as_a_sentence() {
    let through =
        requirement(json!({"name": "a", "from": "request", "to": "sql", "through": "auth"}));
    assert_eq!(through.kind(), Kind::Through);
    assert_eq!(through.sentence(), "Paths from request to sql pass auth");
    let by_value = requirement(
        json!({"name": "a", "from": "request", "to": "sql", "through": "auth", "by": "value"}),
    );
    assert_eq!(
        by_value.sentence(),
        "Paths from request to sql pass auth, by value: what reaches sql came out of it"
    );
    let every = requirement(
        json!({"name": "a", "from": "", "to": "datastore", "through": "encrypt", "by": "value"}),
    );
    assert_eq!(every.kind(), Kind::EveryWrite);
    assert_eq!(
        every.sentence(),
        "Every call of datastore is handed what encrypt made"
    );
    let every_by_call =
        requirement(json!({"name": "a", "to": "datastore", "through": "encrypt", "by": "call"}));
    assert_eq!(
        every_by_call.sentence(),
        "Every call of datastore is handed what passed encrypt"
    );
    let written_out = requirement(json!({"name": "a", "from": "", "to": "datastore"}));
    assert_eq!(
        written_out.sentence(),
        "Every call of datastore is handed only what is written out"
    );
    let none = requirement(json!({"name": "a", "from": "request", "to": "eval", "through": null}));
    assert_eq!(none.kind(), Kind::NoPath);
    assert_eq!(none.sentence(), "No path from request to eval");
    let only = requirement(json!({"name": "a", "from": "", "to": "", "calls": "cipher",
        "only_in": ["app/security/crypto.py::seal"]}));
    assert_eq!(only.kind(), Kind::OnlyHere);
    assert_eq!(
        only.sentence(),
        "Calls of cipher are made only in app/security/crypto.py::seal"
    );
    // Several places, and what names anything.
    assert_eq!(
        sentence(
            "",
            "",
            None,
            false,
            Some("*"),
            &["a.py".into(), "b/**".into()]
        ),
        "Calls of any mark are made only in a.py, b/**"
    );
    assert_eq!(
        sentence("*", "*", Some("*"), false, None, &[]),
        "Paths from any source to any sink pass any mark"
    );
    // An empty end is never written as a hole in the sentence.
    assert_eq!(
        sentence("request", "", None, false, None, &[]),
        "No path from request to nothing named"
    );
    assert_eq!(
        sentence("", "", None, false, Some("cipher"), &[]),
        "Calls of cipher are made only in no place named"
    );
    assert_eq!(
        Kind::ALL.map(Kind::title),
        [
            "Must pass through",
            "Every write passes through",
            "Only allowed here",
            "Must never reach"
        ]
    );
}

#[test]
fn a_row_counts_broken_not_sure_and_accepted() {
    let config = config();
    let checked = checked();
    let only = &config.requirements[1];
    assert_eq!(standing(only, None).said(), "Not checked yet");
    let stands = standing(only, Some(&checked));
    assert_eq!((stands.broken, stands.unsure, stands.accepted), (2, 0, 1));
    assert_eq!(stands.said(), "2 violated  \u{b7}  1 allowed");
    assert!(!stands.holds());
    let every = requirement(json!({"name": "Every write is encrypted", "to": "datastore"}));
    let stands = standing(&every, Some(&checked));
    assert_eq!(stands.said(), "Holds  \u{b7}  1 not sure");
    assert!(stands.holds());
    assert_eq!(
        standing(&config.requirements[0], Some(&checked)).said(),
        "Holds"
    );
    let mut never = config.requirements[0].clone();
    never.unknown = vec!["no mark is called auth".to_owned()];
    assert_eq!(
        standing(&never, Some(&checked)).said(),
        "It can never be violated: no mark is called auth"
    );
    // The side counts what drift is sure of and nobody accepted.
    assert_eq!(side_count(&config, None), "2");
    assert_eq!(side_count(&config, Some(&checked)), "2 \u{b7} 2 violated");
}

#[test]
fn breaks_are_listed_broken_first_and_only_those_can_be_accepted() {
    let checked = checked();
    let rows = break_rows(Some(&checked), "One way to encrypt");
    assert_eq!(
        rows.iter().map(|row| row.state).collect::<Vec<_>>(),
        [BreakState::Broken, BreakState::Broken, BreakState::Accepted]
    );
    assert_eq!(
        rows[0].title,
        "Fernet is called here, outside app/security/crypto.py::seal"
    );
    assert_eq!(rows[0].detail, "billing/export.py:6");
    assert_eq!(
        (rows[0].file.as_str(), rows[0].at.line),
        ("billing/export.py", 5)
    );
    assert_eq!(
        rows[0].accept,
        Some(
            json!({"fingerprint": "1fa5", "requirement": "One way to encrypt",
                    "where": "billing/export.py:6"})
        )
    );
    assert_eq!(rows[2].detail, "legacy/sync.py:6  \u{b7}  allowed");
    assert_eq!(rows[2].accept, None);
    // Where the assertion has a message of its own, what is called is
    // still said.
    let mut worded = checked.clone();
    worded.broken[1].said = "One way to encrypt: use app.security.crypto.seal".to_owned();
    let rows = break_rows(Some(&worded), "One way to encrypt");
    assert_eq!(rows[0].title, "use app.security.crypto.seal");
    assert_eq!(rows[0].detail, "billing/export.py:6  \u{b7}  calls Fernet");
    let unsure = break_rows(Some(&checked), "Every write is encrypted");
    assert_eq!(unsure[0].state, BreakState::NotSure);
    assert_eq!(
        unsure[0].title,
        "drift cannot tell whether what is handed here passed encrypt"
    );
    assert_eq!(
        unsure[0].detail,
        "app/models.py:10  \u{b7}  not sure: it does not block"
    );
    assert_eq!(unsure[0].accept, None);
    assert!(break_rows(None, "One way to encrypt").is_empty());
}

#[test]
fn what_is_accepted_or_not_sure_is_not_news_and_does_not_count() {
    let checked = checked();
    // Two of the four are breaks the gate would block on.
    assert_eq!(arch::newly_broken(&checked, None).len(), 2);
    assert_eq!(
        arch::news(&checked, None).as_deref(),
        Some("Violates One way to encrypt: billing/export.py:6 (and 1 more)")
    );
    assert_eq!(
        arch::standing(&checked),
        "1 of 3 rules are violated, in 2 places."
    );
    assert_eq!(
        arch::standing_of(&checked.requirements[0]),
        "2 calls violate it"
    );
    assert_eq!(
        arch::summary(&checked).as_deref(),
        Some("1 rule violated: One way to encrypt")
    );
    // The list leaves out what is accepted, and says what it is not sure of.
    let rows = arch::rows(&checked);
    assert_eq!(rows.len(), 3);
    assert_eq!(
        rows[0].detail,
        "billing/export.py:6   Fernet is called here, outside app/security/crypto.py::seal"
    );
    assert!(rows[2].detail.ends_with("(not sure)"), "{}", rows[2].detail);
    // Each kind is said in the Flow panel's list of rules.
    assert_eq!(
        checked.requirements[0].said(),
        "Calls of cipher are made only in app/security/crypto.py::seal"
    );
    assert_eq!(
        checked.requirements[1].said(),
        "Every call of datastore is handed what encrypt made"
    );
    // With only accepted and unsure ones left, the last break has gone.
    let mut after = checked.clone();
    after.broken.retain(|broken| !broken.blocks());
    assert_eq!(
        arch::news(&after, Some(&checked)).as_deref(),
        Some("No rule is violated now")
    );
}

#[test]
fn the_form_offers_the_catalog_with_families_under_plain_titles() {
    let config = config();
    let titles = |what: &str, current: &str| -> Vec<String> {
        choices(&config, what, current)
            .into_iter()
            .map(|choice| choice.title)
            .collect()
    };
    assert_eq!(
        titles("source", "*"),
        ["Any source", "request", "Flask request data"]
    );
    assert_eq!(
        titles("mark", ""),
        [
            "Any mark",
            "auth",
            "Encryption (cipher)",
            "sanctioned",
            "Login check",
            "Python cipher (cryptography, PyCryptodome, PyNaCl)",
            "seal (the one way to encrypt)",
        ]
    );
    // The sanctioned way is not what an Only Here is about.
    let calls = choices(&config, "calls", "token");
    assert!(calls.iter().all(|choice| choice.value != "sanctioned"));
    assert_eq!(calls[2].value, "cipher");
    assert_eq!(calls.last().unwrap().title, "token (not known)");
    assert_eq!(family_title("password-hash"), Some("Password hashing"));
    assert_eq!(family_title("hash"), Some("Hashing"));
    assert_eq!(family_title("session"), None);
    assert_eq!(family_title("auth"), None);
}

#[test]
fn a_new_assertion_is_by_value_and_each_kind_writes_only_what_it_says() {
    let config = config();
    let mut draft = Draft::new();
    assert!(draft.by_value);
    assert_eq!(draft.kind, Kind::Through);
    assert_eq!(
        draft.problems(&config, None),
        ["Give it a name", "Choose the mark the paths are to pass"]
    );
    draft.name = " Logins first ".to_owned();
    draft.from = "request".to_owned();
    draft.to = "sql".to_owned();
    draft.through = "auth".to_owned();
    draft.message = " call require_login ".to_owned();
    assert!(draft.problems(&config, None).is_empty());
    assert_eq!(
        draft.sentence(),
        "Paths from request to sql pass auth, by value: what reaches sql came out of it"
    );
    assert_eq!(
        draft.edit(None),
        json!({"op": "require", "requirement": {"name": "Logins first", "from": "request",
            "to": "sql", "through": "auth", "by": "value", "message": "call require_login"}})
    );
    // Every write: no from at all, as the engine reads one.
    draft.set_kind(Kind::EveryWrite);
    draft.to = "datastore".to_owned();
    draft.through = "sanctioned".to_owned();
    assert!(draft.problems(&config, None).is_empty());
    assert_eq!(
        draft.edit(Some("Old")),
        json!({"op": "require", "was": "Old", "requirement": {"name": "Logins first",
            "to": "datastore", "through": "sanctioned", "by": "value",
            "message": "call require_login"}})
    );
    // With no mark it is only what is written out, which is not by value.
    draft.through.clear();
    assert_eq!(draft.edit(None)["requirement"]["by"], json!("call"));
    assert!(draft.edit(None)["requirement"].get("through").is_none());
    // No path: by call, so that a by = "value" the file had goes.
    draft.set_kind(Kind::NoPath);
    assert_eq!(draft.from, "request");
    draft.message.clear();
    assert_eq!(
        draft.edit(None),
        json!({"op": "require", "requirement": {"name": "Logins first", "from": "request",
            "to": "datastore", "by": "call"}})
    );
    // Only here: calls and only_in alone.
    draft.set_kind(Kind::OnlyHere);
    assert_eq!(
        draft.problems(&config, None),
        [
            "Choose what the calls are of",
            "Add at least one place the calls may be made"
        ]
    );
    draft.calls = "cipher".to_owned();
    assert!(draft.add_place(" app/security/crypto.py "));
    assert!(!draft.add_place("app/security/crypto.py"));
    assert!(draft.add_place("legacy/sync.py::Vault.seal"));
    assert!(draft.problems(&config, None).is_empty());
    assert_eq!(
        draft.edit(None),
        json!({"op": "require", "requirement": {"name": "Logins first", "calls": "cipher",
            "only_in": ["app/security/crypto.py", "legacy/sync.py::Vault.seal"]}})
    );
    draft.only_in.push("crypto.py::".to_owned());
    assert_eq!(
        draft.problems(&config, None),
        ["\"crypto.py::\" names no place: a file, a glob of files, or file::function"]
    );
}

#[test]
fn the_form_refuses_what_the_engine_would() {
    let config = config();
    // Two of one name, unless it is the one being changed.
    let mut draft = Draft::of(&config.requirements[0]);
    assert!(!draft.by_value);
    assert!(
        draft
            .problems(&config, Some("Logins are checked"))
            .is_empty()
    );
    assert_eq!(
        draft.problems(&config, None),
        ["Another rule is called \"Logins are checked\""]
    );
    draft.name = "One way to encrypt".to_owned();
    assert_eq!(
        draft.problems(&config, Some("Logins are checked")),
        ["Another rule is called \"One way to encrypt\""]
    );
    // An Only Here opens as one, and a missing from is every write.
    let only = Draft::of(&config.requirements[1]);
    assert_eq!(only.kind, Kind::OnlyHere);
    assert_eq!(only.calls, "cipher");
    assert_eq!(only.only_in, ["app/security/crypto.py::seal"]);
    assert!(
        only.problems(&config, Some("One way to encrypt"))
            .is_empty()
    );
    assert_eq!(
        only.edit(Some("One way to encrypt")),
        config.requirements[1].edit(None)
    );
    let every = Draft::of(&requirement(
        json!({"name": "Encrypted", "from": "", "to": "datastore", "through": "encrypt", "by": "value"}),
    ));
    assert_eq!(every.kind, Kind::EveryWrite);
    assert!(every.by_value);
    assert!(every.problems(&config, None).is_empty());
    let mut empty = every.clone();
    empty.to = " ".to_owned();
    assert_eq!(empty.problems(&config, None), ["Choose what is written to"]);
    // Places, as the engine reads them.
    for right in [
        "a.py",
        "app/**",
        "a.py::f",
        "a.py::Vault.seal",
        "a.rs::Vault::seal",
    ] {
        assert!(place_is_right(right), "{right}");
    }
    for wrong in ["", " ", "::f", "a.py::", "a.py::Vault..seal"] {
        assert!(!place_is_right(wrong), "{wrong}");
    }
}

/// The census of the fixture `engine/crates/drift-flow/tests/apps/census/python`,
/// as `flow.census_poll` says it (cut to what is read here).
fn census() -> Census {
    serde_json::from_value(json!({
        "done": true, "cancelled": false, "files": 13, "read": 13, "tests_left_out": 1,
        "problems": [],
        "families": [
            {"kind": "cipher", "title": "Encryption", "calls": 4, "uses": 10,
             "ways": [
                {"kind": "wrapper", "function": "seal", "file": "app/security/crypto.py",
                 "place": "app/security/crypto.py::seal", "at": place(8, 4), "calls": 1,
                 "direct": [{"callee": "Fernet", "rule": "Python cipher", "at": place(9, 11),
                             "text": "return Fernet(KEY).encrypt(data)"}],
                 "callers": 6, "unsure": 1,
                 "caller_sites": [
                    {"file": "app/accounts.py", "function": "register", "at": place(6, 26), "unsure": false},
                    {"file": "tools/cli.py", "function": null, "at": place(3, 0), "unsure": true}]},
                {"kind": "wrapper", "function": "encrypt_field", "file": "utils/fields.py",
                 "place": "utils/fields.py::encrypt_field", "at": place(4, 4), "calls": 2,
                 "direct": [{"callee": "AES.new", "rule": "Python cipher", "at": place(5, 13), "text": ""},
                            {"callee": "AES.new", "rule": "Python cipher", "at": place(7, 13), "text": ""}],
                 "callers": 1, "unsure": 0, "caller_sites": []},
                {"kind": "direct", "function": "export_rows", "file": "billing/export.py",
                 "place": "billing/export.py::export_rows", "at": place(4, 4), "calls": 1,
                 "direct": [{"callee": "Fernet", "rule": "Python cipher", "at": place(5, 11), "text": ""}],
                 "callers": 0, "unsure": 0, "caller_sites": []},
                {"kind": "direct", "function": null, "file": "legacy/sync.py", "place": "legacy/sync.py",
                 "at": null, "calls": 1,
                 "direct": [{"callee": "AES.new", "rule": "Python cipher", "at": place(5, 9), "text": ""}],
                 "callers": 0, "unsure": 0, "caller_sites": []}],
             "libraries": ["Python cipher"],
             "callees": [{"callee": "AES.new", "calls": 2}, {"callee": "Fernet", "calls": 2}]},
            {"kind": "vault", "title": "vault", "calls": 1, "uses": 1,
             "ways": [{"kind": "direct", "function": "seal", "file": "app/security/crypto.py",
                       "place": "app/security/crypto.py::seal", "at": place(8, 4), "calls": 1,
                       "direct": [{"callee": "vault.put", "rule": "Vault", "at": place(10, 4), "text": ""}],
                       "callers": 0, "unsure": 0, "caller_sites": []}],
             "libraries": ["Vault"], "callees": [{"callee": "vault.put", "calls": 1}]},
        ],
    }))
    .unwrap()
}

#[test]
fn the_census_lists_each_family_and_each_way() {
    let census = census();
    assert_eq!(
        census.said(),
        "2 families found in 13 files. 1 is done more than one way. 1 test file left out."
    );
    let cipher = &census.families[0];
    assert_eq!(cipher.heading(), "Encryption (cipher)");
    assert_eq!(cipher.counts(), "4 ways, 10 uses");
    assert_eq!(cipher.called(), "AES.new 2, Fernet 2");
    assert_eq!(census.families[1].heading(), "vault");
    assert_eq!(census.families[1].counts(), "1 way, 1 use");
    let ways = &cipher.ways;
    assert_eq!(ways[0].title(), "app/security/crypto.py::seal");
    assert_eq!(
        ways[0].detail(),
        "6 callers (1 not sure)  \u{b7}  calls Fernet"
    );
    assert_eq!(ways[1].detail(), "1 caller  \u{b7}  calls AES.new x2");
    assert_eq!(
        ways[2].detail(),
        "direct: nothing calls it  \u{b7}  calls Fernet"
    );
    assert_eq!(ways[3].title(), "legacy/sync.py (top level)");
    assert_eq!(
        ways[3].detail(),
        "direct: at the top of the file  \u{b7}  calls AES.new"
    );
    // Choosing a way goes to its name, or to its first call.
    assert_eq!(
        ways[0].jump().map(|(file, at)| (file, at.line)),
        Some(("app/security/crypto.py".into(), 8))
    );
    assert_eq!(
        ways[3].jump().map(|(file, at)| (file, at.line)),
        Some(("legacy/sync.py".into(), 5))
    );
    assert_eq!(
        ways[0].caller_sites[0].said(),
        "app/accounts.py:7  in register"
    );
    assert_eq!(
        ways[0].caller_sites[1].said(),
        "tools/cli.py:4  at the top of the file  (not sure)"
    );
    // Not done yet, and nothing found.
    let reading = Census {
        files: 40,
        read: 12,
        ..Census::default()
    };
    assert_eq!(reading.said(), "Counting the ways: 12 of 40 files read...");
    let none = Census {
        done: true,
        ..Census::default()
    };
    assert!(none.said().starts_with("Scan complete"));
}

fn proposal() -> Proposal {
    serde_json::from_value(json!({
        "kind": "cipher",
        "requirement": {"name": "One way to encrypt", "from": "", "to": "", "through": null,
            "message": "use app.security.crypto.seal", "calls": "cipher",
            "only_in": ["app/security/crypto.py::seal"], "by": null},
        "mark": {"name": "seal (the one way to encrypt)", "kind": "sanctioned"},
        "edits": [{"op": "put", "as": "mark", "rule": {"name": "seal (the one way to encrypt)"}},
                  {"op": "require", "requirement": {"name": "One way to encrypt"}}],
        "written": "[[require]]\nname = \"One way to encrypt\"\n",
        "allowed": 1,
        "breaks": [
            {"fingerprint": "1fa52a4e3eedb1bf", "requirement": "One way to encrypt",
             "file": "billing/export.py", "function": "export_rows", "at": place(5, 11),
             "callee": "Fernet", "text": "return Fernet(key).encrypt(rows)",
             "said": "One way to encrypt: use app.security.crypto.seal"},
            {"fingerprint": "fd1c27e87a1da07f", "requirement": "One way to encrypt",
             "file": "legacy/sync.py", "function": null, "at": place(5, 9),
             "callee": "AES.new", "text": "", "said": ""}],
        "already": [],
        "path": "/f/.drift/flow.toml",
        "problem": null,
    }))
    .unwrap()
}

#[test]
fn a_proposal_shows_what_it_writes_and_the_debt_it_accepts() {
    let proposal = proposal();
    let confirm = proposal.confirm();
    assert_eq!(confirm.heading, "One way to encrypt");
    assert_eq!(
        confirm.body,
        "Calls of cipher are made only in app/security/crypto.py::seal. The function is marked as the standard way."
    );
    assert_eq!(
        confirm.written,
        "[[require]]\nname = \"One way to encrypt\"\n"
    );
    assert_eq!(
        confirm.debt,
        "2 calls violate it today. They are allowed as exceptions in .drift/accepted.toml, so the commit check blocks only what is new:"
    );
    assert_eq!(
        confirm.breaks,
        [
            "billing/export.py:6  Fernet  in export_rows",
            "legacy/sync.py:6  AES.new  at the top of the file"
        ]
    );
    assert!(confirm.can_write);
    assert_eq!(confirm.button, "Write and Allow 2");
    // What flow.accept is handed, after flow.config_edit took the edits.
    assert_eq!(
        accept_args(3, proposal.accepts(), WHY_BEFORE, " Ada "),
        json!({"workspace": 3, "why": "there before the rule", "by": "Ada", "breaks": [
            {"fingerprint": "1fa52a4e3eedb1bf", "requirement": "One way to encrypt",
             "where": "billing/export.py:6"},
            {"fingerprint": "fd1c27e87a1da07f", "requirement": "One way to encrypt",
             "where": "legacy/sync.py:6"}]})
    );
    // Nothing breaks it; it is there already; it cannot be written.
    let mut clean = proposal.clone();
    clean.breaks.clear();
    clean.mark = None;
    clean.already = vec!["Ciphers stay put".to_owned()];
    let confirm = clean.confirm();
    assert_eq!(confirm.debt, "Nothing violates it today.");
    assert_eq!(confirm.button, "Write");
    assert!(
        confirm
            .body
            .ends_with("This folder already has a rule about the same calls: Ciphers stay put.")
    );
    let mut refused = proposal;
    refused.problem = Some("line 3: the file is not TOML".to_owned());
    let confirm = refused.confirm();
    assert!(!confirm.can_write);
    assert!(
        confirm
            .body
            .ends_with("It cannot be written: line 3: the file is not TOML")
    );
}

#[test]
fn who_accepts_is_gits_name_or_the_login() {
    assert_eq!(who(Some("Ada Lovelace"), Some("ada")), "Ada Lovelace");
    assert_eq!(who(Some("  "), Some("ada")), "ada");
    assert_eq!(who(None, None), "someone");
    assert_eq!(
        accepted_said(&json!({"written": 2, "waits_for_seal": false})),
        "2 violations allowed in .drift/accepted.toml"
    );
    assert_eq!(
        accepted_said(&json!({"written": 1, "waits_for_seal": true})),
        "1 violation allowed in .drift/accepted.toml. It waits for sign-off: Sign Off in the Flow Console, or drift gate seal"
    );
    assert_eq!(
        accepted_said(&json!({"written": 0, "waits_for_seal": true})),
        "Allowed already: nothing was written"
    );
}

fn symbol(name: &str, kind: &str, depth: usize, lines: (u64, u64)) -> Symbol {
    Symbol {
        name: name.to_owned(),
        kind: kind.to_owned(),
        depth,
        line: lines.0,
        column: 4,
        start: Spot {
            line: lines.0,
            column: 0,
        },
        end: Spot {
            line: lines.1,
            column: 0,
        },
    }
}

#[test]
fn the_sanctioned_way_is_the_function_the_caret_is_in() {
    let symbols = [
        symbol("KEY", "constant", 0, (2, 3)),
        symbol("Vault", "class", 0, (5, 30)),
        symbol("seal", "method", 1, (8, 20)),
        symbol("inner", "function", 2, (10, 12)),
        symbol("open", "method", 1, (22, 30)),
    ];
    let at = |line: u64| function_at(&symbols, Spot { line, column: 6 });
    let seal = at(8).unwrap();
    assert_eq!(
        (seal.name.as_str(), seal.last.as_str(), seal.line),
        ("Vault.seal", "seal", 8)
    );
    assert_eq!(
        seal.place("app/security/crypto.py"),
        "app/security/crypto.py::Vault.seal"
    );
    // In a function written inside it, it is still the outer one.
    assert_eq!(at(11).unwrap().name, "Vault.seal");
    assert_eq!(at(25).unwrap().name, "Vault.open");
    // On a class's own line, or at the top of the file, there is none.
    assert_eq!(at(6), None);
    assert_eq!(at(2), None);
    assert_eq!(at(40), None);
}

#[test]
fn a_function_is_offered_the_families_it_calls_or_words_of_ones_own() {
    let census = census();
    let seal = Function {
        name: "seal".into(),
        last: "seal".into(),
        line: 8,
        column: 4,
    };
    let offered = sanctions(&census, "app/security/crypto.py", &seal);
    assert_eq!(
        offered,
        [
            Sanction {
                kind: "cipher".into(),
                title: "Encryption (cipher): calls Fernet".into(),
                place: "app/security/crypto.py::seal".into(),
            },
            Sanction {
                kind: "vault".into(),
                title: "vault: calls vault.put".into(),
                place: "app/security/crypto.py::seal".into(),
            },
        ]
    );
    // A function that calls no family is offered none.
    let other = Function {
        name: "register".into(),
        last: "register".into(),
        line: 3,
        column: 4,
    };
    assert!(sanctions(&census, "app/accounts.py", &other).is_empty());
    // Words of one's own: the mark alone, tied to the definition, and the
    // form to finish. No assertion is guessed.
    assert_eq!(kind_word(" Check the  Login! "), "check-the-login");
    assert_eq!(kind_word("--"), "");
    let method = Function {
        name: "Guard.require_login".into(),
        last: "require_login".into(),
        line: 14,
        column: 8,
    };
    let own = own_words("auth.py", &method, " check the login ").unwrap();
    assert_eq!(own.kind, "check-the-login");
    assert_eq!(
        own.edit,
        json!({"op": "put", "as": "mark", "rule": {
            "name": "require_login (the one way to check the login)",
            "kind": "check-the-login",
            "symbols": ["require_login", "*.require_login"],
            "defined": {"file": "auth.py", "line": 14}}})
    );
    assert_eq!(own.draft.kind, Kind::Through);
    assert_eq!(own.draft.name, "One way to check the login");
    assert_eq!(own.draft.through, "check-the-login");
    assert!(own.draft.by_value);
    assert_eq!(own_words("auth.py", &method, " ?? "), None);
}

#[test]
fn accepted_breaks_say_who_when_why_and_where() {
    let entries: Vec<AcceptedEntry> = serde_json::from_value(json!([
        {"fingerprint": "gone", "requirement": "Logins are checked", "by": "Ada",
         "at": "2026-12-01T09:30:00Z", "why": "search is public", "where": "db.py:2"},
        {"fingerprint": "fd1c", "requirement": "One way to encrypt", "by": "Ada",
         "at": "2026-12-09T10:00:00Z", "why": "there before the rule", "where": "legacy/sync.py:9"},
        {"fingerprint": "bare", "requirement": null, "by": null, "at": null, "why": null, "where": null},
    ]))
    .unwrap();
    let checked = checked();
    let rows = accepted_rows(&entries, Some(&checked));
    // What is still broken first; where it is now, not where it was.
    assert_eq!(rows[0].fingerprint, "fd1c");
    assert_eq!(
        rows[0].title,
        "legacy/sync.py:6  \u{b7}  One way to encrypt"
    );
    assert_eq!(rows[0].detail, "Ada, 2026-12-09: there before the rule");
    assert_eq!(rows[0].current, Some(true));
    assert_eq!(rows[0].jump, Some(("legacy/sync.py".into(), 5, 11)));
    assert_eq!(rows[1].title, "db.py:2  \u{b7}  Logins are checked");
    assert_eq!(
        rows[1].detail,
        "Ada, 2026-12-01: search is public  \u{b7}  no longer violated"
    );
    assert_eq!(rows[1].jump, Some(("db.py".into(), 1, 0)));
    assert_eq!(rows[2].title, "Violation bare");
    assert_eq!(
        rows[2].detail,
        "Nobody named: no reason given  \u{b7}  no longer violated"
    );
    assert_eq!(rows[2].jump, None);
    // Before any check nothing is said to be gone.
    let unchecked = accepted_rows(&entries, None);
    assert_eq!(unchecked[0].fingerprint, "gone");
    assert_eq!(unchecked[0].current, None);
    assert_eq!(unchecked[0].detail, "Ada, 2026-12-01: search is public");
}

fn hook(name: &str, state: &str, present: bool) -> Value {
    json!({"name": name, "state": state, "program": "/usr/bin/drift-check",
           "program_present": present, "if_missing": "block", "chained": false})
}

fn gate(value: Value) -> Gate {
    Gate::Status(Box::new(serde_json::from_value(value).unwrap()))
}

#[test]
fn the_gate_strip_says_each_state() {
    let none = Gate::NoRepository.strip();
    assert_eq!(none.title, "This folder is not in a git repository");
    assert!(none.install.is_none() && !none.uninstall && !none.ok);
    assert_eq!(
        Gate::Unknown.strip().title,
        "Reading how the commit check stands"
    );
    assert_eq!(
        Gate::Failed("git is not installed".into()).strip().lines,
        ["git is not installed"]
    );

    let hooks = json!([
        hook("pre-commit", "missing", false),
        hook("reference-transaction", "missing", false),
        hook("pre-push", "missing", false)
    ]);
    let not = gate(
        json!({"schema": 1, "ok": false, "in_place": false, "installed": null,
        "hooks_dir": "/r/.git/hooks", "hooks_path": {"set": null, "away": false},
        "hooks": hooks, "branch": "main", "unchecked": [], "checked_now": [], "ledger": 0}),
    )
    .strip();
    assert_eq!(not.title, "The commit check is off");
    assert_eq!(not.install, Some("Turn On Commit Check"));
    assert!(!not.uninstall && !not.ok);
    assert!(not.lines[0].contains("pre-commit, reference-transaction and pre-push"));

    let good = json!([
        hook("pre-commit", "drift", true),
        hook("reference-transaction", "drift", true),
        hook("pre-push", "drift", true)
    ]);
    let installed = json!({"at": "2026-12-09T10:00:00Z", "drift": "0.1.49", "commit": "abc", "hooks": "/r/.git/hooks"});
    let placed = gate(json!({"ok": true, "in_place": true, "installed": installed,
        "hooks_dir": "/r/.git/hooks", "hooks_path": {"set": null, "away": false},
        "hooks": good, "branch": "main", "unchecked": [], "checked_now": [], "ledger": 4}))
    .strip();
    assert_eq!(placed.title, "The commit check is on");
    assert_eq!(
        placed.lines,
        [
            "pre-commit, reference-transaction and pre-push are drift's, and their program is there.",
            "Every commit of main made since was checked."
        ]
    );
    assert!(placed.ok && placed.uninstall && placed.install.is_none() && !placed.check);

    let round = gate(
        json!({"ok": false, "in_place": true, "installed": installed,
        "hooks_dir": "/r/.git/hooks", "hooks_path": {"set": null, "away": false},
        "hooks": good, "branch": null,
        "unchecked": [
            {"commit": "3f0c2a9b81d4e6770000", "subject": "skip the login", "checked": null},
            {"commit": "aaaabbbbccccdddd0000", "subject": "more", "checked": 1}],
        "checked_now": [], "ledger": 4}),
    )
    .strip();
    assert_eq!(
        round.title,
        "The commit check is on, and 2 commits went around it"
    );
    assert_eq!(
        round.lines[1],
        "Never checked on what is checked out: made around the commit check, or brought in from elsewhere."
    );
    assert_eq!(
        round.unchecked,
        [
            "3f0c2a9b81d4  skip the login",
            "aaaabbbbcccc  more  (checked now: it violates a rule, or its rules are not signed off)"
        ]
    );
    assert!(round.check && !round.ok && round.uninstall);

    let broken = gate(
        json!({"ok": false, "in_place": false, "installed": installed,
        "hooks_dir": "/r/hooks", "hooks_path": {"set": "hooks", "away": true},
        "hooks": [hook("pre-commit", "drift", false), hook("reference-transaction", "other", false),
                  hook("pre-push", "drift", true)],
        "branch": "main", "unchecked": [], "checked_now": [], "ledger": 4}),
    )
    .strip();
    assert_eq!(broken.title, "The commit check is NOT in place");
    assert_eq!(
        broken.lines,
        [
            "pre-commit: its program /usr/bin/drift-check is gone",
            "reference-transaction: there, and not drift's",
            "core.hooksPath points git at /r/hooks, not where the commit check put its hooks: git does not run its hooks.",
            "Commits are not checked until it is put back."
        ]
    );
    assert_eq!(broken.install, Some("Put It Back in Place"));
    assert!(broken.uninstall);
}

fn seal(value: Value) -> Seal {
    Seal::Status(serde_json::from_value(value).unwrap())
}

#[test]
fn the_seal_strip_says_each_state_with_what_is_weaker_first() {
    let none = seal(
        json!({"state": "none", "signer": null, "at": null, "serial": null,
        "blocks": false, "why": null, "files": [], "changes": [], "since": null,
        "first_use": false, "pinned": false, "how": "drift gate seal --init"}),
    );
    let strip = none.strip();
    assert_eq!(strip.title, "Not signed off");
    assert!(strip.start && !strip.approve && strip.ok);
    assert!(!none.waits());

    let sealed = seal(json!({"state": "sealed", "signer": "ada@example.com",
        "at": "2026-12-09T10:00:00Z", "serial": 3, "blocks": false, "why": null, "files": [],
        "changes": [], "since": null, "first_use": true, "pinned": false, "how": "drift gate seal"}));
    let strip = sealed.strip();
    assert_eq!(
        strip.title,
        "Signed off by ada@example.com at 2026-12-09T10:00:00Z"
    );
    assert!(strip.ok && !strip.approve && !strip.start);
    assert!(
        strip.lines[0]
            .text
            .starts_with("The owners were first set here")
    );

    let stale = seal(json!({"state": "stale", "signer": "ada@example.com",
        "at": "2026-12-09T10:00:00Z", "serial": 3, "blocks": false,
        "why": ".drift/flow.toml changed since the seal (by ada@example.com, 2026-12-09T10:00:00Z)",
        "files": [".drift/flow.toml", ".drift/accepted.toml"],
        "changes": [
            {"file": ".drift/flow.toml", "effect": "other", "said": "a comment changed"},
            {"file": ".drift/flow.toml", "effect": "stronger", "said": "requirement \"One way to encrypt\" added"},
            {"file": ".drift/accepted.toml", "effect": "weaker",
             "said": "break 1fa5 of \"One way to encrypt\" at billing/export.py:6 accepted by Ada: there before the assertion"},
            {"file": ".drift/flow.toml", "effect": "weaker", "said": "requirement \"Logins are checked\" taken out"}],
        "since": {"signer": "ada@example.com", "at": "2026-12-09T10:00:00Z"},
        "first_use": false, "pinned": false, "how": "drift gate seal"}));
    assert!(stale.waits());
    let strip = stale.strip();
    assert_eq!(strip.title, "CHANGED SINCE SIGN-OFF");
    assert!(strip.approve && !strip.start && !strip.ok);
    let texts: Vec<(&str, bool)> = strip
        .lines
        .iter()
        .map(|line| (line.text.as_str(), line.weaker))
        .collect();
    assert_eq!(
        texts,
        [
            (
                ".drift/flow.toml changed since the seal (by ada@example.com, 2026-12-09T10:00:00Z).",
                false
            ),
            (
                "What changed since the last sign-off by an owner (ada@example.com, 2026-12-09T10:00:00Z):",
                false
            ),
            (
                ".drift/accepted.toml: break 1fa5 of \"One way to encrypt\" at billing/export.py:6 accepted by Ada: there before the assertion (weaker)",
                true
            ),
            (
                ".drift/flow.toml: requirement \"Logins are checked\" taken out (weaker)",
                true
            ),
            (".drift/flow.toml: a comment changed", false),
            (
                ".drift/flow.toml: requirement \"One way to encrypt\" added (stronger)",
                false
            ),
            ("2 of these make the commit check weaker.", false),
            (
                "This waits for sign-off: until an owner signs it off, the commit check refuses every commit.",
                false
            ),
        ]
    );

    let unsealed = seal(
        json!({"state": "unsealed", "why": "there is no .drift/seal", "changes": [],
        "since": null}),
    )
    .strip();
    assert_eq!(unsealed.title, "NOT SIGNED OFF YET");
    assert_eq!(unsealed.lines[0].text, "There is no .drift/seal.");
    assert_eq!(
        unsealed.lines[1].text,
        "No sign-off by an owner is in the history before this, so all of it is new:"
    );
    assert_eq!(
        unsealed.lines[2].text,
        "Nothing in the three files: only the sign-off itself."
    );
    assert_eq!(
        seal(json!({"state": "not_owner", "why": "x"}))
            .strip()
            .title,
        "SIGNED OFF BY NO OWNER"
    );
    let failed = Seal::Failed("ssh-keygen could not be run".into()).strip();
    assert_eq!(failed.title, "How the sign-off stands could not be read");
    assert!(!failed.approve && !failed.start);
}

#[test]
fn a_seal_that_fails_says_why_and_the_command_to_run() {
    assert_eq!(
        seal_failed(
            "ssh-keygen did not sign with the key: incorrect passphrase\n",
            false
        ),
        "ssh-keygen did not sign with the key: incorrect passphrase\n\nA window cannot answer a key that asks at a terminal. Run this in a terminal, in the folder:\n\n    drift gate seal"
    );
    assert!(seal_failed("no key", true).ends_with("    drift gate seal --init"));
}

#[test]
fn the_gates_program_is_found_beside_drift_then_on_the_path_then_in_a_checkout() {
    use std::path::{Path, PathBuf};
    let there = |files: &'static [&'static str]| {
        move |path: &Path| files.iter().any(|file| Path::new(file) == path)
    };
    let exe = Path::new("/opt/drift/bin/drift");
    assert_eq!(
        gate_program(
            Some(exe),
            Some("/usr/bin"),
            there(&["/opt/drift/bin/drift-check", "/usr/bin/drift-check"])
        ),
        Some(PathBuf::from("/opt/drift/bin/drift-check"))
    );
    assert_eq!(
        gate_program(
            Some(exe),
            Some("/bin::/usr/bin"),
            there(&["/usr/bin/drift-check"])
        ),
        Some(PathBuf::from("/usr/bin/drift-check"))
    );
    let built = Path::new("/src/drift/linux/target/debug/drift");
    assert_eq!(
        gate_program(
            Some(built),
            None,
            there(&[
                "/src/drift/engine/Cargo.toml",
                "/src/drift/engine/target/debug/drift-check"
            ])
        ),
        Some(PathBuf::from("/src/drift/engine/target/debug/drift-check"))
    );
    assert_eq!(gate_program(Some(exe), Some("/usr/bin"), there(&[])), None);
}

#[test]
fn install_in_a_flatpak_is_refused_in_the_words_the_command_line_uses() {
    use std::path::PathBuf;
    let found = PathBuf::from("/app/bin/drift-check");
    let refused = gate_install_program(Some(found.clone()), true).unwrap_err();
    assert_eq!(refused, crate::gate_cli::SANDBOXED);
    assert!(refused.contains("Flatpak") && refused.contains("refuse every commit"));
    // With nothing found it is the sandbox that is said, the first
    // thing to mend.
    assert_eq!(
        gate_install_program(None, true),
        Err(crate::gate_cli::SANDBOXED)
    );
    assert_eq!(gate_install_program(Some(found.clone()), false), Ok(found));
    assert_eq!(gate_install_program(None, false), Err(NO_GATE_PROGRAM));
}

#[test]
fn taking_a_break_back_says_whether_it_waits_for_a_seal() {
    assert_eq!(
        unaccepted_said(&json!({"removed": ["abc"], "waits_for_seal": false})),
        "The violation is no longer allowed: the commit check blocks it again"
    );
    assert_eq!(
        unaccepted_said(&json!({"removed": ["abc"], "waits_for_seal": true})),
        "The violation is no longer allowed. This waits for sign-off"
    );
    assert_eq!(
        unaccepted_said(&json!({"removed": [], "waits_for_seal": true})),
        "It was not an allowed exception: nothing was removed"
    );
}

// MARK: Places that wrap where they are joined, and long lists

#[test]
fn a_place_breaks_at_its_separators_and_nowhere_inside_a_name() {
    let place = "lib/gitlab/encryption/db_key_base_lockbox_keys.rb::Gitlab.Encryption.DbKeyBaseLockboxKeys.db_key_base_lockbox";
    let soft = soft(place);
    // Nothing is lost or changed: without the breaks it is the place.
    assert_eq!(soft.replace(BREAK, ""), place);
    let parts: Vec<&str> = soft.split(BREAK).collect();
    // A file's ending stays with its name.
    assert_eq!(
        parts,
        [
            "lib/",
            "gitlab/",
            "encryption/",
            "db_key_base_lockbox_keys.rb::",
            "Gitlab.",
            "Encryption.",
            "DbKeyBaseLockboxKeys.",
            "db_key_base_lockbox"
        ]
    );
    // A line may end only after a separator: never inside a name,
    // where it would be hyphenated ("Encryp-tion").
    assert!(
        parts[..parts.len() - 1]
            .iter()
            .all(|part| part.ends_with(['/', '.', ':']))
    );
    // A line and a column, a version, a sentence and its end are left alone.
    assert_eq!(soft_plain("app/a.py:7"), "app/|a.py:7");
    assert_eq!(soft_plain("drift 0.1.51 is here."), "drift 0.1.51 is here.");
    assert_eq!(soft_plain("OpenSSL::Cipher.new"), "OpenSSL::|Cipher.|new");
    assert_eq!(
        soft_plain("Vault.seal in lib/a.rb"),
        "Vault.|seal in lib/|a.rb"
    );
    assert_eq!(soft_plain("a/"), "a/");
    assert_eq!(soft_plain("x ... y"), "x ... y");
    assert_eq!(soft_plain(""), "");
    // Breaks are not put in twice.
    assert_eq!(super::soft(&soft), soft);
}

/// `soft` with each break shown as a bar.
fn soft_plain(text: &str) -> String {
    soft(text).replace(BREAK, "|")
}

#[test]
fn a_way_is_its_function_first_and_its_file_under_it() {
    let census = census();
    let ways = &census.families[0].ways;
    assert_eq!(ways[0].name(), "seal");
    assert_eq!(ways[0].file_said(), "app/security/crypto.py");
    // The top of a file is said as that, by the file's own name.
    assert_eq!(ways[3].name(), "sync.py, at the top of the file");
    assert_eq!(ways[3].file_said(), "legacy/sync.py");
}

#[test]
fn what_is_called_is_shown_with_what_it_is_sent_to() {
    let family: Family = serde_json::from_value(json!({
        "kind": "cipher", "title": "Encryption", "calls": 3, "uses": 3,
        "ways": [{"kind": "direct", "function": "Vault.seal", "file": "lib/vault.rb",
                  "place": "lib/vault.rb::Vault.seal", "at": place(1, 6), "calls": 3,
                  "direct": [
                    {"callee": "new", "shown": "OpenSSL::Cipher.new", "rule": "Ruby cipher", "at": place(2, 4), "text": ""},
                    {"callee": "new", "shown": "OpenSSL::Cipher.new", "rule": "Ruby cipher", "at": place(3, 4), "text": ""},
                    {"callee": "new", "shown": "Lockbox.new", "rule": "Ruby cipher", "at": place(4, 4), "text": ""}],
                  "callers": 0, "unsure": 0, "caller_sites": []}],
        "libraries": ["Ruby cipher"],
        "callees": [{"callee": "new", "shown": "OpenSSL::Cipher.new", "calls": 2},
                    {"callee": "new", "shown": "Lockbox.new", "calls": 1}],
    }))
    .unwrap();
    assert_eq!(family.called(), "OpenSSL::Cipher.new 2, Lockbox.new 1");
    assert_eq!(
        family.ways[0].detail(),
        "direct: nothing calls it  \u{b7}  calls OpenSSL::Cipher.new x2, Lockbox.new"
    );
    // An engine that says no `shown` is read as before.
    assert_eq!(census().families[0].called(), "AES.new 2, Fernet 2");
    let broken: ProposedBreak = serde_json::from_value(json!({
        "fingerprint": "aa", "file": "lib/x.rb", "function": "run", "at": place(5, 2),
        "callee": "new", "shown": "OpenSSL::Cipher.new",
    }))
    .unwrap();
    assert_eq!(broken.line(), "lib/x.rb:6  OpenSSL::Cipher.new  in run");
    // On two lines, where one is too long to read: what, then where.
    assert_eq!(broken.what(), "OpenSSL::Cipher.new  in run");
    assert_eq!(broken.place(), "lib/x.rb:6");
}

#[test]
fn a_census_says_what_it_is_doing_by_the_engines_phase() {
    let mut census = Census {
        files: 0,
        read: 0,
        phase: "reading".to_owned(),
        ..Census::default()
    };
    assert!(census.working());
    assert_eq!(
        census.said(),
        "Counting the ways: listing the folder's files..."
    );
    census.files = 15_031;
    census.read = 120;
    assert_eq!(
        census.said(),
        "Counting the ways: 120 of 15031 files read..."
    );
    census.read = 15_031;
    // Every file read is still reading until the engine says otherwise.
    assert_eq!(
        census.said(),
        "Counting the ways: 15031 of 15031 files read..."
    );
    census.phase = "counting".to_owned();
    assert_eq!(
        census.said(),
        "Counting the ways: 15031 of 15031 files read, working out who calls what..."
    );
    census.done = true;
    census.phase = "done".to_owned();
    assert!(!census.working());
    assert!(census.said().contains("15031 files"));
    assert!(census.said().contains("project mark in Rules"));
    // Called off: not working, and said.
    let off = Census {
        cancelled: true,
        done: true,
        phase: "cancelled".to_owned(),
        ..Census::default()
    };
    assert!(!off.working());
    assert_eq!(off.said(), "The scan was stopped.");
    // An engine with no phase is read by its counts, as before.
    let old = Census {
        files: 40,
        read: 12,
        ..Census::default()
    };
    assert_eq!(old.said(), "Counting the ways: 12 of 40 files read...");
}

#[test]
fn a_long_list_is_shown_a_part_at_a_time() {
    // A short list is all there.
    assert_eq!(
        paged(7, 0),
        Paged {
            shown: 7,
            more: None
        }
    );
    assert_eq!(
        paged(WAYS_AT_FIRST, 0),
        Paged {
            shown: WAYS_AT_FIRST,
            more: None
        }
    );
    // A long one starts with its first few, and says what is left.
    let first = paged(426, 0);
    assert_eq!(first.shown, WAYS_AT_FIRST);
    assert_eq!(
        first.more,
        Some(More {
            label: format!("Show {WAYS_MORE} More"),
            said: format!("{} more, less called", 426 - WAYS_AT_FIRST),
        })
    );
    // Each asking shows the next part, and the last shows the rest.
    assert_eq!(paged(426, 1).shown, WAYS_AT_FIRST + WAYS_MORE);
    let last = paged(WAYS_AT_FIRST + WAYS_MORE + 3, 1);
    assert_eq!(
        last.more.as_ref().map(|more| more.label.as_str()),
        Some("Show 3 More")
    );
    assert_eq!(paged(WAYS_AT_FIRST + WAYS_MORE + 3, 2).more, None);
    assert_eq!(
        paged(30, 99),
        Paged {
            shown: 30,
            more: None
        }
    );
}

#[test]
fn a_seal_with_many_changes_lists_the_first_and_counts_the_rest() {
    assert_eq!(more_changes(3), None);
    assert_eq!(more_changes(CHANGES_SHOWN), None);
    assert_eq!(
        more_changes(CHANGES_SHOWN + 428).as_deref(),
        Some("and 428 more changes: drift gate seal in a terminal lists every one")
    );
    assert_eq!(
        more_changes(CHANGES_SHOWN + 1).as_deref(),
        Some("and 1 more change: drift gate seal in a terminal lists every one")
    );
}

// MARK: One check after a change, and no more

#[test]
fn a_change_the_check_under_way_already_read_asks_for_no_other() {
    let read = |flow: &str, accepted: &str| Inputs::of(flow, accepted);
    let mut checks = Rechecks::default();
    // Nothing checked yet: a change to the assertions asks for a check.
    let written = read("[[require]]\nname = \"One way\"\n", "");
    assert!(checks.wants(&written));
    checks.started(&written);
    assert_eq!(checks.count(), 1);
    // The write that asked for it is then seen by the folder's watch,
    // several times over: the check under way read that already.
    assert!(!checks.wants(&written));
    assert!(!checks.wants(&written));
    // Accepting changes what is let through: one more check, and the
    // watch's echo of it none.
    let accepted = read("[[require]]\nname = \"One way\"\n", "[[accepted]]\n");
    assert!(checks.wants(&accepted));
    checks.started(&accepted);
    assert!(!checks.wants(&accepted));
    assert_eq!(checks.count(), 2);
    // A change made by hand is a change.
    let by_hand = read("[[require]]\nname = \"Another\"\n", "[[accepted]]\n");
    assert!(checks.wants(&by_hand));
    // A check that was called off read nothing anyone has.
    checks.forget();
    assert!(checks.wants(&accepted));
}

#[test]
fn sealing_and_installing_ask_for_no_check() {
    // What a check reads of `.drift`: the assertions and what is
    // accepted. The seal, the owners and the hooks are not among them.
    assert!(checked_file("flow.toml"));
    assert!(checked_file("accepted.toml"));
    assert!(!checked_file("seal"));
    assert!(!checked_file("owners"));
    assert!(!checked_file("flow-reviews.toml"));
    // What the console reads again for each of its files, and no more.
    assert_eq!(reread("seal"), Reread::Stands);
    assert_eq!(reread("owners"), Reread::Stands);
    assert_eq!(reread("accepted.toml"), Reread::Stands);
    assert_eq!(reread("flow.toml"), Reread::Config);
    assert_eq!(reread("flow-reviews.toml"), Reread::Config);
    assert_eq!(reread(".drift"), Reread::Config);
    assert_eq!(reread("notes.txt"), Reread::Nothing);
    // Several changes at once are read once, as the most any asks.
    assert_eq!(
        [Reread::Stands, Reread::Nothing, Reread::Stands]
            .into_iter()
            .max(),
        Some(Reread::Stands)
    );
    assert_eq!(
        [Reread::Stands, Reread::Config].into_iter().max(),
        Some(Reread::Config)
    );
}

#[test]
fn what_is_under_way_is_said_and_its_button_waits() {
    // A check under way is said on the section, with how far it has read.
    assert_eq!(checking_said(None), "Checking the rules...");
    let progress = arch::Progress {
        files: 15_031,
        read: 9_000,
        ..arch::Progress::default()
    };
    assert_eq!(
        checking_said(Some(&progress)),
        "Checking the rules: 9000 of 15031 files read..."
    );
}

/// What `flow.config` and `flow.census_poll` say of a folder once the
/// families are read as capabilities (docs/capabilities.md, C10): a
/// family no pack lists any more is a mark of its kind with no symbols
/// and its `capability`; a requirement over a capability says it; a
/// family of the census says the capability it is read as.
#[test]
fn assertions_read_families_as_capabilities_and_requirements_over_one() {
    let config: Config = serde_json::from_value(json!({
        "path": "/f/.drift/flow.toml", "exists": true, "version": "aa",
        "look": {"depth": 8, "returns": 1, "each": 3, "limit": 500},
        "usual": {"depth": 8, "returns": 1, "each": 3, "limit": 500},
        "most": {"depth": 32, "returns": 32, "each": 20, "limit": 5000},
        "rules": [
            {"as": "mark", "name": "Python cipher (cryptography, PyCryptodome, PyNaCl)", "kind": "cipher",
             "framework": null, "language": "python", "symbols": ["Fernet"], "query": null,
             "defined": null, "argument": null, "builds": false, "from": "pack", "on": true,
             "overridden": false},
            {"as": "mark", "name": "Tokens (the capability random)", "kind": "token",
             "framework": null, "language": null, "symbols": [], "query": null, "defined": null,
             "argument": null, "builds": false, "from": "pack", "on": true, "overridden": false,
             "capability": "random"},
        ],
        "requirements": [
            {"name": "One way to encrypt", "from": "", "to": "", "through": null,
             "message": "use seal", "calls": "cipher", "only_in": ["app/crypto.py::seal"],
             "by": "call", "unknown": []},
            {"name": "one way to call out over HTTP", "from": "", "to": "", "through": null,
             "message": "call app.net.client.request", "calls": null,
             "only_in": ["app/net/client.py::request"], "by": "call", "unknown": [],
             "capability": "http", "no_unrecorded": true},
        ],
        "capabilities": [],
    }))
    .unwrap();
    // The family is offered by its kind, as it always was.
    let calls = choices(&config, "calls", "");
    assert!(
        calls
            .iter()
            .any(|choice| choice.value == "token" && choice.title == "Tokens (token)"),
        "{calls:?}"
    );
    let groups = config.groups("");
    assert_eq!(groups[0].title, "Every language \u{b7} Marks");
    let token = &config.rules[groups[0].rules[0]];
    assert_eq!(
        token.detail(),
        "token  \u{b7}  the pack's  \u{b7}  read as the capability random"
    );
    assert!(!token.is_folders());
    // The family's requirement reads as before; the capability's as
    // what it is, and stands by the check like any other.
    assert_eq!(
        config.requirements[0].sentence(),
        "Calls of cipher are made only in app/crypto.py::seal"
    );
    let http = &config.requirements[1];
    assert_eq!(
        http.sentence(),
        "Calls that carry http are made only in app/net/client.py::request"
    );
    assert_eq!(
        standing(http, None).said(),
        standing(&config.requirements[0], None).said()
    );
    assert!(!side_count(&config, None).is_empty());

    let census: Census = serde_json::from_value(json!({
        "done": true, "cancelled": false, "files": 3, "read": 3, "tests_left_out": 0,
        "problems": [],
        "families": [
            {"kind": "cipher", "title": "Encryption", "capability": "encryption", "calls": 1, "uses": 1,
             "ways": [{"kind": "direct", "function": "seal", "file": "app/crypto.py",
                       "place": "app/crypto.py::seal", "at": place(3, 4), "calls": 1,
                       "direct": [{"callee": "Fernet", "shown": "Fernet",
                                   "rule": "Python cipher (cryptography, PyCryptodome, PyNaCl)",
                                   "at": place(4, 11), "text": "return Fernet(KEY).encrypt(data)"}],
                       "callers": 0, "unsure": 0, "caller_sites": []}],
             "libraries": ["Python cipher (cryptography, PyCryptodome, PyNaCl)"],
             "callees": [{"callee": "Fernet", "shown": "Fernet", "calls": 1}]},
            {"kind": "auth", "title": "auth", "calls": 0, "uses": 0, "ways": [],
             "libraries": [], "callees": []},
        ],
    }))
    .unwrap();
    assert_eq!(census.families[0].heading(), "Encryption (cipher)");
    assert_eq!(
        census.families[0].counts_read_as(),
        "1 way, 1 use  \u{b7}  read as the capability encryption"
    );
    assert_eq!(census.families[1].counts_read_as(), "0 ways, 0 uses");
    assert_eq!(census.families[0].called(), "Fernet 1");
}

#[test]
fn the_gate_strip_says_new_packages() {
    let good = json!([
        hook("pre-commit", "drift", true),
        hook("reference-transaction", "drift", true),
        hook("pre-push", "drift", true)
    ]);
    let strip = |packages: Value| {
        let mut status = json!({"ok": true, "in_place": true,
            "installed": {"at": "2026-12-09T10:00:00Z", "drift": "0.1.64", "commit": "abc", "hooks": "/r/.git/hooks"},
            "hooks_dir": "/r/.git/hooks", "hooks_path": {"set": null, "away": false},
            "hooks": good, "branch": "main", "unchecked": [], "checked_now": [], "ledger": 4});
        for (key, value) in packages.as_object().unwrap() {
            status[key] = value.clone();
        }
        gate(status).strip()
    };
    let blocking = strip(
        json!({"unrecorded_dependencies": 2, "new_packages": "block", "unconfirmed_packages": 1}),
    );
    assert_eq!(
        blocking.lines,
        [
            "pre-commit, reference-transaction and pre-push are drift's, and their program is there.",
            "Every commit of main made since was checked.",
            "2 dependencies the manifests list are not recorded in .drift/effects.lock (new packages block: a commit that adds one is refused). Record them: drift capabilities sync, or drift capabilities record NAME --none.",
            "1 package drift read waits for a person to confirm what it does: its calls do not block until one does (drift capabilities review).",
        ]
    );
    let allowed = strip(json!({"unrecorded_dependencies": 1, "new_packages": "allow"}));
    assert_eq!(
        allowed.lines[2],
        "1 dependency the manifests list is not recorded in .drift/effects.lock (new packages do not block here: drift gate init holds them). Record them: drift capabilities sync, or drift capabilities record NAME --none."
    );
    let recorded = strip(
        json!({"unrecorded_dependencies": 0, "new_packages": "block", "unconfirmed_packages": 0}),
    );
    assert_eq!(
        recorded.lines[2],
        "New packages block, and every dependency the manifests list is recorded in .drift/effects.lock."
    );
    assert_eq!(recorded.lines.len(), 3);
    // An older drift-check says neither.
    assert_eq!(strip(json!({})).lines.len(), 2);
}

// MARK: The page

#[test]
fn the_summary_says_how_the_assertions_stand() {
    let config = config();
    let checked = checked();
    let none = summary(&[], Some(&checked));
    assert_eq!(none.tone, Tone::Info);
    assert_eq!(none.title, "No rules yet");
    assert_eq!(
        none.detail.as_deref(),
        Some(
            "Find the ways this folder does each thing today and choose one, or add a rule of your own."
        )
    );
    assert_eq!(
        summary(&config.requirements, None),
        Stand {
            tone: Tone::Unknown,
            title: "2 rules, not checked yet".to_owned(),
            detail: None
        }
    );
    let broken = summary(&config.requirements, Some(&checked));
    assert_eq!(broken.tone, Tone::Attention);
    assert_eq!(broken.title, "1 of 2 rules violated, in 2 places");
    assert_eq!(
        broken.detail.as_deref(),
        Some(
            "The commit check refuses a commit that adds a violation. Fix each, or allow it as an exception with a reason."
        )
    );
    assert_eq!(
        summary(&config.requirements[..1], Some(&checked)),
        Stand {
            tone: Tone::Good,
            title: "The rule holds".to_owned(),
            detail: None
        }
    );
    let every = requirement(json!({"name": "Every write is encrypted", "to": "datastore"}));
    let holding = summary(&[config.requirements[0].clone(), every], Some(&checked));
    assert_eq!(holding.tone, Tone::Good);
    assert_eq!(holding.title, "All 2 rules hold");
    assert_eq!(
        holding.detail.as_deref(),
        Some("1 not sure, which never blocks")
    );
}

#[test]
fn the_page_has_three_parts() {
    assert_eq!(
        Pane::ALL.map(Pane::title),
        ["Rules", "Allowed Exceptions", "Standardize"]
    );
    assert_eq!(Pane::Accepted.tab(Some(3)), "Allowed Exceptions (3)");
    assert_eq!(Pane::Accepted.tab(Some(0)), "Allowed Exceptions");
    assert_eq!(Pane::Ways.tab(None), "Standardize");
}

#[test]
fn a_row_opens_only_when_there_is_something_to_do() {
    let config = config();
    let checked = checked();
    assert!(opens_at_first(&standing(
        &config.requirements[1],
        Some(&checked)
    )));
    assert!(!opens_at_first(&standing(
        &config.requirements[0],
        Some(&checked)
    )));
    assert!(!opens_at_first(&standing(&config.requirements[0], None)));
}

#[test]
fn a_form_says_what_is_still_needed() {
    assert_eq!(still_needed(&[]), "");
    assert_eq!(
        still_needed(&["Give it a name".to_owned(), "Choose the mark".to_owned()]),
        "Still needed: Give it a name  \u{b7}  Choose the mark"
    );
}

#[test]
fn each_strip_has_a_summary() {
    let none = Gate::NoRepository.strip();
    assert_eq!(none.tone, Tone::Info);
    assert_eq!(none.summary.as_deref(), Some(none.lines[0].as_str()));
    assert!(none.details().is_empty());
    assert_eq!(Gate::Unknown.strip().tone, Tone::Unknown);
    assert_eq!(
        Gate::Failed("git is not installed".into()).strip().tone,
        Tone::Attention
    );
    let good = json!([
        hook("pre-commit", "drift", true),
        hook("reference-transaction", "drift", true),
        hook("pre-push", "drift", true)
    ]);
    let installed = gate(json!({"schema": 1, "ok": true, "in_place": true,
        "installed": {"at": "2026-12-09T10:00:00Z", "drift": "0.1.49", "commit": "abc", "hooks": "/r/.git/hooks"},
        "hooks_dir": "/r/.git/hooks", "hooks_path": {"set": null, "away": false},
        "hooks": good, "branch": "main", "unchecked": [], "checked_now": [], "ledger": 3,
        "unrecorded_dependencies": 19, "new_packages": "allow"}))
    .strip();
    assert_eq!(installed.tone, Tone::Good);
    assert_eq!(
        installed.summary.as_deref(),
        Some("Every commit of main made since was checked.")
    );
    assert_eq!(installed.notices.len(), 1);
    assert!(
        installed.notices[0].starts_with("19 dependencies the manifests list are not recorded")
    );
    assert_eq!(
        installed.details(),
        ["pre-commit, reference-transaction and pre-push are drift's, and their program is there."]
    );

    let unsealed = seal(json!({"state": "none", "changes": []})).strip();
    assert_eq!(unsealed.tone, Tone::Info);
    assert_eq!(
        unsealed.summary.as_deref(),
        Some(unsealed.lines[0].text.as_str())
    );
    assert!(unsealed.details().is_empty());
    let stale = seal(json!({"state": "stale", "why": "flow.toml changed",
        "changes": [{"file": "flow.toml", "effect": "weaker", "said": "an assertion was removed"}],
        "since": null}))
    .strip();
    assert_eq!(stale.tone, Tone::Attention);
    assert_eq!(
        stale.summary.as_deref(),
        Some(
            "This waits for sign-off: until an owner signs it off, the commit check refuses every commit."
        )
    );
    assert_eq!(stale.details().len(), stale.lines.len() - 1);
    assert!(stale.details().iter().any(|line| line.weaker));
}

#[test]
fn a_family_already_standardized_is_listed_last() {
    let census = census();
    let families = &census.families;
    let at = families
        .iter()
        .position(|family| family.kind == "cipher")
        .unwrap();
    let seal = families[at]
        .ways
        .iter()
        .find(|way| way.function.as_deref() == Some("seal"))
        .unwrap();
    let none = listed(families, &[]);
    assert_eq!(
        none.iter().map(|one| one.number).collect::<Vec<_>>(),
        (0..families.len()).collect::<Vec<_>>()
    );
    assert!(none.iter().all(|one| one.chosen.is_none()));
    assert_eq!(to_choose(families, &[]), families.len());
    let one = Requirement {
        name: "One way to encrypt".to_owned(),
        calls: Some("cipher".to_owned()),
        only_in: vec![seal.place.clone()],
        ..Requirement::default()
    };
    let requirements = [one];
    let listed = listed(families, &requirements);
    // The rest keep their order and their numbers; the one chosen is last.
    let mut numbers: Vec<usize> = (0..families.len()).filter(|number| *number != at).collect();
    numbers.push(at);
    assert_eq!(
        listed.iter().map(|one| one.number).collect::<Vec<_>>(),
        numbers
    );
    let last = listed.last().unwrap();
    assert_eq!(
        last.chosen
            .as_ref()
            .map(|chosen| chosen.requirement.as_str()),
        Some("One way to encrypt")
    );
    assert!(
        listed[..listed.len() - 1]
            .iter()
            .all(|one| one.chosen.is_none())
    );
    assert_eq!(to_choose(families, &requirements), families.len() - 1);
    assert_eq!(already_standardized(1), "Already standardized (1)");
}

#[test]
fn a_family_whose_way_is_chosen_does_not_offer_it_again() {
    let census = census();
    let family = census
        .families
        .iter()
        .find(|family| family.kind == "cipher")
        .unwrap();
    let seal = family
        .ways
        .iter()
        .find(|way| way.function.as_deref() == Some("seal"))
        .unwrap();
    let other = family
        .ways
        .iter()
        .find(|way| way.function.as_deref() != Some("seal"))
        .unwrap();
    assert_eq!(chosen(family, &[]), None);
    // An assertion about something else chooses nothing here.
    let elsewhere = Requirement {
        name: "One way to hash".to_owned(),
        calls: Some("hash".to_owned()),
        only_in: vec![seal.place.clone()],
        ..Requirement::default()
    };
    assert_eq!(chosen(family, std::slice::from_ref(&elsewhere)), None);
    let one = Requirement {
        name: "One way to encrypt".to_owned(),
        calls: Some("cipher".to_owned()),
        only_in: vec![seal.place.clone()],
        ..Requirement::default()
    };
    let found = chosen(family, &[elsewhere, one]).unwrap();
    assert_eq!(found.requirement, "One way to encrypt");
    assert!(!found.by_capability);
    assert!(found.is_chosen(seal) && !found.is_chosen(other));
    assert!(found.said().starts_with(
        "The standard way is chosen: only in app/security/crypto.py::seal (One way to encrypt)."
    ));
    // Held as the capability it is read as: chosen too, and changed there.
    let mut read = family.clone();
    read.capability = Some("encryption".to_owned());
    let over = Requirement {
        name: "one way to encrypt".to_owned(),
        capability: Some("encryption".to_owned()),
        only_in: vec![seal.place.clone()],
        ..Requirement::default()
    };
    let held = chosen(&read, std::slice::from_ref(&over)).unwrap();
    assert!(held.by_capability && held.is_chosen(seal));
    assert_eq!(chosen(family, &[over]), None);
}

#[test]
fn tied_calls_have_no_arbitrary_winner() {
    let mut f: Family = serde_json::from_str(
        r#"{"kind":"hash","title":"Hashing","calls":3,"uses":3,
         "callees":[{"callee":"a","calls":1},{"callee":"b","calls":1},{"callee":"c","calls":1}]}"#,
    )
    .unwrap();
    for _ in 0..2 {
        assert!(f.summary().ends_with("3 calls tied at 1 each"));
        assert_eq!(callees_by_calls(&f)[0].callee, f.callees[0].callee);
        f.callees.reverse();
    }
    f.callees[0].calls = 3;
    f.calls = 5;
    assert!(f.summary().ends_with("mostly a"));
}

#[test]
fn a_family_shut_says_itself_in_a_line_and_open_lists_what_it_calls() {
    let mut family: Family = serde_json::from_str(
        r#"{"kind": "hash", "title": "Hashing", "calls": 26, "uses": 26, "capability": "hashing",
            "callees": [{"callee": "a", "calls": 1},
                        {"callee": "hexdigest", "shown": "Digest::SHA256.hexdigest", "calls": 9},
                        {"callee": "c", "calls": 3}, {"callee": "d", "calls": 3},
                        {"callee": "e", "calls": 2}, {"callee": "f", "calls": 1},
                        {"callee": "g", "calls": 7}]}"#,
    )
    .unwrap();
    // Shut: the counts and the call made most, on one line.
    assert_eq!(
        family.summary(),
        "0 ways, 26 uses  \u{b7}  most frequent Digest::SHA256.hexdigest"
    );
    assert_eq!(
        family.read_as().as_deref(),
        Some("Read as the capability hashing")
    );
    // Open: the most called first, those called as often in the
    // engine's order.
    let top = callee_rows(&family, false);
    let said = |rows: &CalleeRows| -> Vec<(String, u64)> {
        rows.rows
            .iter()
            .map(|row| (row.said.clone(), row.calls))
            .collect()
    };
    assert_eq!(
        said(&top),
        [
            ("Digest::SHA256.hexdigest".to_owned(), 9),
            ("g".to_owned(), 7),
            ("c".to_owned(), 3),
            ("d".to_owned(), 3),
            ("e".to_owned(), 2)
        ]
    );
    assert_eq!(top.toggle.as_deref(), Some("Show All 7"));
    let all = callee_rows(&family, true);
    assert_eq!(all.rows.len(), 7);
    assert_eq!(all.rows[5].said, "a");
    assert_eq!(all.toggle.as_deref(), Some("Show Top 5"));
    assert_eq!(what_it_calls(&family), "What it calls (7)");
    assert_eq!(ways_heading(&family), "Ways (0)");

    // One call is the whole of it; few are all shown, with nothing to
    // ask for.
    family.callees.truncate(2);
    family.callees.remove(0);
    family.capability = None;
    assert_eq!(
        family.summary(),
        "0 ways, 26 uses  \u{b7}  calls Digest::SHA256.hexdigest"
    );
    assert_eq!(family.read_as(), None);
    assert_eq!(callee_rows(&family, false).toggle, None);
    family.callees.clear();
    assert_eq!(family.summary(), "0 ways, 26 uses");
    assert!(callee_rows(&family, false).rows.is_empty());
}
