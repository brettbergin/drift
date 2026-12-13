//! A pass says what it did not check (docs/gate.md, "What a check
//! does not read"; the audit's finding 8). A file a change touches
//! that no assertion was held in is counted and named, with why: not
//! UTF-8, too large, of a language drift has no table of effects for,
//! or text of no language it knows. It blocks only where the folder's
//! sealed rules say so (`[check]`), and only of what the change adds
//! or changes. A check that stopped at a bound is said by the hook,
//! and blocks where `[check] truncated = "block"`. And a door of
//! another effect that may carry the capability (a socket, a program
//! that is run) is said as not sure.
//!
//! These need the packs' grammars built: `make grammars`.

mod common;

use std::fs;

use common::{ANOTHER, APP, Repo, committed};
use serde_json::json;

const RULES: &str = r#"
[[capability]]
name = "http"
sanctioned = ["app/net/client.py::request"]

[[require]]
name = "one way to call out over HTTP"
capability = "http"
only_in = ["app/net/client.py::request"]
"#;

const CLIENT: &str = "\
import http.client


def request(host, path):
    connection = http.client.HTTPSConnection(host)
    connection.request(\"GET\", path)
    return connection.getresponse()
";

const DOOR: &str = "\
import http.client


def ping(host):
    return http.client.HTTPSConnection(host).request(\"HEAD\", \"/\")
";

// The same source is valid Groovy. Use .groovy where the control
// needs an undetected language. Java now has its own partial table.
const JAVA: &str = "\
import java.net.http.HttpClient;

public class Ping {
    public static HttpClient client() {
        return HttpClient.newHttpClient();
    }
}
";

/// A service that calls out over HTTP one way, committed.
fn service(rules: &str) -> Repo {
    let repo = Repo::new();
    repo.write(".drift/flow.toml", rules);
    repo.write("app/__init__.py", "");
    repo.write("app/net/__init__.py", "");
    repo.write("app/net/client.py", CLIENT);
    repo.write("app/billing/__init__.py", "");
    repo.commit("the service");
    repo
}

/// The door, in a Python file with one byte that is not UTF-8.
fn latin1(repo: &Repo, path: &str) {
    let mut bytes = DOOR
        .replace("def ping", "# caf\u{1}: a ping\ndef ping")
        .into_bytes();
    let at = bytes.iter().position(|byte| *byte == 1).unwrap();
    bytes[at] = 0xe9;
    assert!(std::str::from_utf8(&bytes).is_err());
    let whole = repo.root().join(path);
    fs::create_dir_all(whole.parent().unwrap()).unwrap();
    fs::write(whole, bytes).unwrap();
}

/// The door, in a Python file of more than 2 MB.
fn too_big(repo: &Repo, path: &str) {
    let mut text = DOOR.to_string();
    text.push_str("\n\nTABLE = [\n");
    for row in 0..2200 {
        text.push_str(&format!("    \"{row:01000}\",\n"));
    }
    text.push_str("]\n");
    assert!(text.len() > 2 * 1024 * 1024);
    repo.write(path, &text);
}

fn staged(repo: &Repo) -> common::Ran {
    repo.git(&["add", "-A"]);
    repo.check(&["check", "--staged", "--base", "HEAD"])
}

fn staged_json(repo: &Repo) -> serde_json::Value {
    repo.git(&["add", "-A"]);
    repo.check(&["check", "--staged", "--base", "HEAD", "--json"])
        .json()
}

/// The audit's table: each of these was let through without a word.
#[test]
fn a_pass_counts_and_names_each_file_the_change_touches_that_was_not_checked() {
    let repo = service(RULES);
    latin1(&repo, "app/billing/latin.py");
    too_big(&repo, "app/billing/big.py");
    repo.write("app/billing/ping", DOOR);
    repo.write("tools/Ping.groovy", JAVA);
    repo.write(
        "tools/ping.sh",
        "#!/bin/sh\ncurl -sI https://bank.example/\n",
    );
    // What is no program by any lookup is not counted: a binary, and
    // what a pack of data or markup detects.
    fs::write(
        repo.root().join("logo.png"),
        b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0",
    )
    .unwrap();
    repo.write("data.json", "{\"a\": 1}\n");
    repo.write("README.md", "# The service\n");
    repo.write("empty", "");
    let ran = staged(&repo);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out.contains(
            "Not checked: 5 files this change touches (1 not UTF-8, so not read; 1 over 2 MB, \
             so not read; 1 of a language drift has no table of effects for; 2 text of no \
             language drift knows).\n  \
             app/billing/big.py (size)\n  \
             app/billing/latin.py (encoding)\n  \
             app/billing/ping (unknown)\n  \
             tools/Ping.groovy (unknown)\n  \
             tools/ping.sh (language)\n"
        ),
        "{ran:?}"
    );
    let report = staged_json(&repo);
    assert_eq!(report["exit"], 0);
    assert_eq!(
        report["left_out"],
        json!({
            "of": "changed",
            "files": 5,
            "by_rule": {"ignore": 0, "name": 0, "tests": 0,
                        "encoding": 1, "size": 1, "language": 1, "unknown": 2},
            "not_checked": 5,
            "blocking": [],
            "listed": [
                {"file": "app/billing/big.py", "rule": "size"},
                {"file": "app/billing/latin.py", "rule": "encoding"},
                {"file": "app/billing/ping", "rule": "unknown"},
                {"file": "tools/Ping.groovy", "rule": "unknown"},
                {"file": "tools/ping.sh", "rule": "language"},
            ],
            "judged": [],
        })
    );
    assert_eq!(
        report["check"],
        json!({"unread": "say", "unsupported": "say", "truncated": "say"})
    );
    // The hook says it where it lets the commit through.
    let ran = repo.check(&["gate", "hook", "pre-commit"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    for line in [
        "drift gate: not checked: app/billing/big.py (size: over 2 MB, so not read)\n",
        "drift gate: not checked: app/billing/latin.py (encoding: not UTF-8, so not read)\n",
        "drift gate: not checked: tools/ping.sh (language: a language drift has no table of \
         effects for)\n",
        "drift gate: not checked: app/billing/ping, tools/Ping.groovy (unknown: text of no \
         language drift knows)\n",
        "drift gate: 5 files in this commit were not checked: no assertion was held there",
    ] {
        assert!(ran.err.contains(line), "{line}: {ran:?}");
    }
}

#[test]
fn a_change_that_touches_only_what_is_read_says_nothing_of_it() {
    let repo = service(RULES);
    repo.write("tools/Ping.groovy", JAVA);
    repo.commit("a tool, before");
    repo.write("app/billing/ok.py", "def ok():\n    return 1\n");
    let ran = staged(&repo);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(!ran.out.contains("Not checked"), "{ran:?}");
    let ran = repo.check(&["gate", "hook", "pre-commit"]);
    assert!(!ran.err.contains("not checked"), "{ran:?}");
    // Of the whole folder it is counted, and not listed in words.
    let ran = repo.check(&["check"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out
            .contains("Not checked: 1 file of the folder (1 text of no language drift knows).\n"),
        "{ran:?}"
    );
}

#[test]
fn what_could_not_be_read_blocks_only_where_the_sealed_rules_say_and_only_of_the_change() {
    // What is there at adoption is accepted: it blocks no commit that
    // leaves it alone.
    let repo = service(RULES);
    latin1(&repo, "app/billing/old.py");
    repo.write("tools/Ping.groovy", JAVA);
    repo.commit("what was there before");
    repo.write(
        ".drift/flow.toml",
        &format!("[check]\nunread = \"block\"\n{RULES}"),
    );
    repo.commit("the owner holds what cannot be read");
    repo.write("app/billing/ok.py", "def ok():\n    return 1\n");
    let ran = staged(&repo);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.commit("an honest change");

    // A working tree against its head, as the editors ask: what was
    // there is not the change's, and a file not yet added is.
    let ran = repo.check(&["check", "--base", "HEAD"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    latin1(&repo, "app/billing/draft.py");
    let ran = repo.check(&["check", "--base", "HEAD"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.out
            .contains("1 file this change adds or changes was not checked")
            && ran.out.contains("app/billing/draft.py (encoding"),
        "{ran:?}"
    );
    // With no base nothing is the change's.
    assert_eq!(repo.check(&["check"]).code, 0);
    fs::remove_file(repo.root().join("app/billing/draft.py")).unwrap();

    // A language drift has no table for is said, and is not what
    // `unread` holds.
    repo.write("tools/Other.groovy", JAVA);
    let ran = staged(&repo);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("tools/Other.groovy (unknown)"), "{ran:?}");
    repo.commit("another tool");

    // The door where drift cannot read it: refused.
    for add in [latin1 as fn(&Repo, &str), too_big] {
        add(&repo, "app/billing/ping.py");
        let ran = staged(&repo);
        assert_eq!(ran.code, 1, "{ran:?}");
        assert!(
            ran.out.contains(
                "drift check: blocked: 1 file this change adds or changes was not checked, and \
                 [check] in .drift/flow.toml says that blocks:\n  app/billing/ping.py ("
            ),
            "{ran:?}"
        );
        assert!(
            ran.out
                .contains("or an owner lists the file under ignore in .drift/flow.toml"),
            "{ran:?}"
        );
        let report = staged_json(&repo);
        assert_eq!(report["exit"], 1);
        assert_eq!(
            report["left_out"]["blocking"][0]["file"],
            "app/billing/ping.py"
        );
        assert_eq!(report["check"]["unread"], "block");
        // And by the hooks: the commit does not go in.
        let ran = repo.check(&["gate", "hook", "pre-commit"]);
        assert_eq!(ran.code, 1, "{ran:?}");
        assert!(ran.err.contains("was not checked"), "{ran:?}");
        fs::remove_file(repo.root().join("app/billing/ping.py")).unwrap();
    }

    // A change to what was there before is the change's.
    let old = repo.root().join("app/billing/old.py");
    let mut bytes = fs::read(&old).unwrap();
    bytes.extend_from_slice(b"\n\ndef more():\n    return 2\n");
    fs::write(&old, bytes).unwrap();
    let ran = staged(&repo);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains("app/billing/old.py (encoding"), "{ran:?}");

    // An owner opens it under seal: `ignore`.
    repo.write(
        ".drift/flow.toml",
        &format!("ignore = [\"app/billing/old.py\"]\n[check]\nunread = \"block\"\n{RULES}"),
    );
    let ran = staged(&repo);
    assert_eq!(ran.code, 0, "{ran:?}");
}

#[test]
fn a_language_drift_has_no_table_for_blocks_where_the_sealed_rules_say_unsupported() {
    let repo = service(&format!("[check]\nunsupported = \"block\"\n{RULES}"));
    repo.write("tools/Ping.groovy", JAVA);
    repo.write(
        "tools/ping.sh",
        "#!/bin/sh\ncurl -sI https://bank.example/\n",
    );
    fs::write(
        repo.root().join("logo.png"),
        b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0",
    )
    .unwrap();
    repo.write("docs/notes.md", "# Notes\n");
    let ran = staged(&repo);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.out.contains(
            "drift check: blocked: 2 files this change adds or changes were not checked, and \
             [check] in .drift/flow.toml says that blocks:\n  \
             tools/Ping.groovy (unknown: text of no language drift knows)\n  \
             tools/ping.sh (language: a language drift has no table of effects for)\n"
        ),
        "{ran:?}"
    );
    // What an owner lists is theirs to leave unread.
    repo.write(
        ".drift/flow.toml",
        &format!("ignore = [\"tools/**\"]\n[check]\nunsupported = \"block\"\n{RULES}"),
    );
    let ran = staged(&repo);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(!ran.out.contains("Not checked"), "{ran:?}");
}

#[test]
fn a_setting_that_is_neither_block_nor_say_is_refused() {
    let repo = service(&format!("[check]\nunread = \"maybe\"\n{RULES}"));
    let ran = repo.check(&["check"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(
        ran.err
            .contains("[check] unread is \"maybe\": it is block or say"),
        "{ran:?}"
    );
}

/// The hooks never passed `--strict`: a check that stopped at a bound
/// was a pass with nothing said.
#[test]
fn a_check_cut_short_is_said_by_the_hook_and_blocks_where_the_sealed_rules_say() {
    let repo = committed(&format!("{APP}{ANOTHER}"));
    repo.write(
        ".drift/flow.toml",
        &format!("[look]\nlimit = 1\n{}", common::RULES),
    );
    // Accept what is found, so that only being cut short is left.
    let report = repo.check(&["--format", "json"]).json();
    assert_eq!(report["truncated"], json!(true));
    let mut accepted = String::new();
    for broken in report["breaks"].as_array().unwrap() {
        accepted.push_str(&format!(
            "[[accepted]]\nfingerprint = \"{}\"\nby = \"Ada\"\nwhy = \"later\"\n\n",
            broken["fingerprint"].as_str().unwrap()
        ));
    }
    repo.write(".drift/accepted.toml", &accepted);
    repo.commit("a lower bound, and what it found accepted");
    repo.write("other.py", "def other():\n    return 1\n");
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["gate", "hook", "pre-commit"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.err.contains(
            "drift gate: not checked: the search stopped at a bound ([look] in .drift/flow.toml)"
        ),
        "{ran:?}"
    );

    repo.write(
        ".drift/flow.toml",
        &format!(
            "[check]\ntruncated = \"block\"\n[look]\nlimit = 1\n{}",
            common::RULES
        ),
    );
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["gate", "hook", "pre-commit"]);
    assert_eq!(ran.code, 3, "{ran:?}");
    assert!(
        ran.err.contains(
            "drift check: blocked: the check stopped at a bound before it could say ([look] in \
             .drift/flow.toml), and [check] truncated = \"block\" there says that blocks."
        ),
        "{ran:?}"
    );
    assert!(ran.err.contains("nothing was committed"), "{ran:?}");
    let report = repo
        .check(&["check", "--staged", "--base", "HEAD", "--json"])
        .json();
    assert_eq!(report["exit"], 3);
    assert_eq!(report["check"]["truncated"], "block");
}

/// Counted by the audit among what was let through: by the table a
/// socket and a program that is run are not HTTP, so they cannot
/// block; they are said.
#[test]
fn a_socket_and_a_program_that_is_run_are_said_as_not_sure_and_never_block() {
    let repo = service(RULES);
    repo.write(
        "app/billing/raw.py",
        "import socket\n\n\ndef ping(host):\n    s = socket.create_connection((host, 80))\n    \
         s.sendall(b\"HEAD / HTTP/1.1\\r\\n\\r\\n\")\n    return s.recv(4096)\n",
    );
    repo.write(
        "app/billing/curl.py",
        "import subprocess\n\n\ndef ping(url):\n    return subprocess.run([\"curl\", \"-sI\", \
         url], capture_output=True).stdout\n",
    );
    let ran = staged(&repo);
    assert_eq!(ran.code, 0, "{ran:?}");
    for said in [
        "app/billing/raw.py:5:9: one way to call out over HTTP: socket.create_connection may be \
         http here, outside app/net/client.py::request: drift cannot tell",
        "why: socket.create_connection reaches net.raw (a door of the runtime), which is \
         Other network and may carry HTTP calls: what goes through it is not read, so drift \
         cannot tell whether this is another way to call out over HTTP",
        "app/billing/curl.py:5:",
        "why: subprocess.run reaches proc (a door of the runtime), which is Subprocesses \
         and may carry HTTP calls",
    ] {
        assert!(ran.out.contains(said), "{said}: {ran:?}");
    }
    let report = staged_json(&repo);
    assert_eq!(report["counts"]["blocking"], 0);
    assert_eq!(report["counts"]["not_sure"], 2);
    let ran = repo.check(&["gate", "hook", "pre-commit"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.err
            .contains("drift gate: not sure: app/billing/raw.py:5:"),
        "{ran:?}"
    );
    assert!(
        ran.err.contains("passed; 2 not sure in this change"),
        "{ran:?}"
    );
    repo.commit("a socket and a curl");

    // What was there before is not said again, and a socket in the
    // sanctioned way is the way's own.
    repo.write(
        "app/net/client.py",
        &format!("import socket\n{CLIENT}    socket.create_connection((host, 443))\n"),
    );
    let ran = repo.check(&["gate", "hook", "pre-commit"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["gate", "hook", "pre-commit"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.err.contains("passed; 0 not sure in this change"),
        "{ran:?}"
    );
}

#[test]
fn gate_init_writes_that_what_cannot_be_read_blocks_unless_told_not_to() {
    let repo = service(RULES);
    let ran = repo.check(&["gate", "init"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out.contains(
            "drift gate init: wrote [check] unread = \"block\" to .drift/flow.toml: a commit that \
             adds or changes a file of a language drift reads, and that it cannot read"
        ),
        "{ran:?}"
    );
    let rules = repo.read(".drift/flow.toml");
    assert!(rules.contains("[check]\nunread = \"block\"\n"), "{rules}");
    assert!(!rules.contains("unsupported"), "{rules}");
    assert!(!rules.contains("truncated"), "{rules}");
    // What the folder says already is left as it is.
    let again = repo.check(&["gate", "init"]);
    assert!(!again.out.contains("[check]"), "{again:?}");
    assert_eq!(repo.read(".drift/flow.toml"), rules);

    let repo = service(RULES);
    let ran = repo.check(&["gate", "init", "--unread", "say"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        !repo.read(".drift/flow.toml").contains("[check]"),
        "{ran:?}"
    );
}

#[test]
fn config_coverage_cannot_certify_an_http_requirement() {
    for (file, contents) in [
        (
            "tools/ping.php",
            "<?php\nfunction ping($url) { return curl_init($url); }\n",
        ),
        (
            "tools/Ping.cs",
            "class Ping { static void Run() { new HttpClient(); } }\n",
        ),
        (
            "tools/ping.swift",
            "import Foundation\nfunc ping() { _ = URLSession.shared }\n",
        ),
        ("tools/ping.c", "int ping(void) { return 1; }\n"),
        ("tools/ping.cpp", "int ping() { return 1; }\n"),
        ("tools/Ping.java", JAVA),
        (
            "tools/Ping.kt",
            "fun ping() = java.net.URL(\"https://example.org\")\n",
        ),
    ] {
        let repo = service(&format!("[check]\nunsupported = \"block\"\n{RULES}"));
        repo.write(file, contents);
        let checked = staged(&repo);
        assert_eq!(checked.code, 1, "{file} {checked:?}");
        assert!(checked.out.contains(file), "{checked:?}");
    }
}

#[test]
fn partial_tables_report_an_advisory_for_a_missing_capability() {
    let repo = service(RULES);
    repo.write(
        "tools/ping.swift",
        "import Foundation\nfunc ping() { _ = URLSession.shared }\n",
    );
    let report = staged_json(&repo);
    assert_eq!(report["exit"], 0);
    assert_eq!(report["analysis"], "incomplete");
    assert_eq!(report["left_out"]["by_rule"]["language"], 1);
}

#[test]
fn missing_http_coverage_is_local_to_the_effective_rule() {
    let rules = "policy_version=1\n[check]\nunsupported='block'\n[[require]]\nname='HTTP'\nscope='directory'\nroot='service'\ncapability='http'\nonly_in=['app/net/client.py::request']\n";
    let repo = service(rules);
    repo.write("other/Ping.java", JAVA);
    let outside = staged_json(&repo);
    assert_eq!(outside["exit"], 0, "{outside:?}");
    assert_eq!(outside["left_out"]["not_checked"], 0);
    repo.write("service/Ping.java", JAVA);
    let inside = staged_json(&repo);
    assert_eq!(inside["exit"], 1, "{inside:?}");
    assert_eq!(
        inside["left_out"]["listed"],
        json!([{"file":"service/Ping.java","rule":"language"}])
    );
}
