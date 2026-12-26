//! Scripted repair loop. No model, token or external service is involved.
mod common;
use common::{Repo, checkout, environment};
use serde_json::{Value, json};
use std::io::{BufRead as _, BufReader, Write as _};
use std::process::{Child, Command, Stdio};

fn fixture() -> (Repo, String) {
    let repo = Repo::new();
    repo.write(
        ".drift/flow.toml",
        "[[require]]\nname='log'\ncapability='logging'\nonly_in=['lib.py']\n",
    );
    repo.write("lib.py", "def log(x):\n    print(x)\n");
    repo.write("src.py", "pass\n");
    repo.commit("first");
    let rev = repo.git(&["rev-parse", "HEAD"]).trim().to_owned();
    (repo, rev)
}

fn start(repo: &Repo, limit: &str) -> Child {
    Command::new(env!("CARGO_BIN_EXE_drift-check"))
        .args(["agent", "repair", "--retries", limit, "--show-diff"])
        .current_dir(repo.root())
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("TMPDIR", std::env::temp_dir())
        // The same of Windows, and what its programs do not start without.
        .env("TEMP", std::env::temp_dir())
        .envs(std::env::var_os("SystemRoot").map(|root| ("SystemRoot", root)))
        .envs(environment(&repo.top().join("home")))
        .env("DRIFT_PACKS", checkout().join("packs"))
        .env("DRIFT_GRAMMARS", checkout().join("build/grammars"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn propose(rev: &str, text: &str) -> Value {
    json!({"schema":1,"event":"proposed","revision":rev,"path":"src.py","content":text})
}

fn run(repo: &Repo, limit: &str, events: Vec<Value>, code: i32) -> (Vec<Value>, String) {
    let mut child = start(repo, limit);
    let mut input = child.stdin.take().unwrap();
    for event in events {
        writeln!(input, "{event}").unwrap();
    }
    drop(input);
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    (
        out.stdout
            .as_slice()
            .lines()
            .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
            .collect(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn correction_must_clear_the_gate_and_cannot_write_the_file() {
    let (repo, rev) = fixture();
    let (results, err) = run(
        &repo,
        "1",
        vec![
            propose(&rev, "print(5)\n"),
            propose(&rev, "from lib import log\nlog(5)\n"),
        ],
        0,
    );
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["decision"], "block");
    assert_eq!(results[0]["repairs"][0]["path"], "lib.py");
    assert_eq!(results[0]["state"], "retry");
    assert_eq!(results[1]["state"], "passed");
    assert!(err.is_empty());
    assert_eq!(repo.read("src.py"), "pass\n");
}

#[test]
fn zero_limit_repetition_exhaustion_and_cancellation_escalate() {
    let (repo, rev) = fixture();
    let bad = propose(&rev, "print(5)\n");
    for (n, next, reason, code) in [
        ("0", None, "exhausted", 1),
        ("4", Some(bad.clone()), "repeated", 1),
        ("1", Some(propose(&rev, "print(6)\n")), "exhausted", 1),
        (
            "3",
            Some(json!({"schema":1,"event":"cancelled","revision":rev,"path":"src.py"})),
            "cancelled",
            3,
        ),
    ] {
        let mut events = vec![bad.clone()];
        events.extend(next);
        let (results, diff) = run(&repo, n, events, code);
        assert_eq!(results.last().unwrap()["state"], reason);
        assert!(diff.contains("-pass") && diff.contains("+print("), "{diff}");
    }
    repo.write("src.py", "print(5)\n");
    repo.git(&["add", "src.py"]);
    assert_eq!(repo.check(&["check", "--staged", "--base", "HEAD"]).code, 1);
    repo.commit("still blocked");
    assert_eq!(
        repo.check(&["check", "--commit", "HEAD", "--base", &rev])
            .code,
        1
    );
}

#[test]
fn changed_head_stops_a_live_agent() {
    let (repo, rev) = fixture();
    let mut child = start(&repo, "2");
    let mut input = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    writeln!(input, "{}", propose(&rev, "print(5)\n")).unwrap();
    let mut line = String::new();
    stdout.read_line(&mut line).unwrap();
    assert!(line.contains("retry"), "{line}");
    repo.write("other.py", "pass\n");
    repo.commit("moved");
    writeln!(input, "{}", propose(&rev, "pass\n")).unwrap();
    drop(input);
    line.clear();
    stdout.read_line(&mut line).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&line).unwrap()["state"],
        "base_changed"
    );
    assert_eq!(child.wait().unwrap().code(), Some(2));
}
