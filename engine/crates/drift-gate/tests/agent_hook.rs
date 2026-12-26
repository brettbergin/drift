//! Run the provider-independent adapter and the Claude Code adapter
//! against a repository with an independently checked commit.
mod common;
use common::{Repo, checkout, environment};
use serde_json::{Value, json};
use std::{
    io::Write as _,
    process::{Command, Output, Stdio},
};

fn fixture() -> (Repo, String) {
    let repo = Repo::new();
    repo.write(
        ".drift/flow.toml",
        "[[require]]\nname='log'\ncapability='logging'\nonly_in=['lib.py']\n",
    );
    repo.write("lib.py", "def log(data):\n    print(data)\n");
    repo.write("main.py", "pass\n");
    repo.commit("approved");
    let rev = repo.git(&["rev-parse", "HEAD"]).trim().to_owned();
    (repo, rev)
}

fn send(repo: &Repo, adapter: &str, msg: Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_drift-check"))
        .args(["agent", adapter])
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
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{msg}").unwrap();
    child.wait_with_output().unwrap()
}

fn hook(repo: &Repo, request: Value, code: i32) -> Value {
    let ran = send(repo, "hook", request);
    assert_eq!(ran.status.code(), Some(code), "{ran:?}");
    serde_json::from_slice(&ran.stdout).unwrap()
}

fn proposed(rev: &str, content: &str) -> Value {
    json!({"schema":1,"revision":rev,"event":"proposed","path":"main.py","content":content})
}

#[test]
fn proposals_do_not_write_and_completed_edits_are_rechecked() {
    let (repo, rev) = fixture();
    let answer = hook(&repo, proposed(&rev, "print('private')\n"), 1);
    assert_eq!(answer["decision"], "block");
    assert_eq!(answer["revision"], rev);
    assert_eq!(answer["path"], "main.py");
    assert_eq!(answer["findings"][0]["rule"], "log");
    assert_eq!(answer["findings"][0]["confidence"], "confirmed");
    assert_eq!(answer["repairs"][0]["path"], "lib.py");
    assert!(!answer.to_string().contains("private"));
    assert_eq!(repo.read("main.py"), "pass\n");
    assert_eq!(
        hook(&repo, proposed(&rev, "from lib import log\nlog(0)\n"), 0)["decision"],
        "allow"
    );
    repo.write("main.py", "print(0)\n");
    assert_eq!(
        hook(
            &repo,
            json!({"schema":1,"revision":rev,"event":"completed","path":"main.py"}),
            1
        )["decision"],
        "block"
    );
    repo.git(&["add", "main.py"]);
    assert_eq!(repo.check(&["check", "--staged", "--base", "HEAD"]).code, 1);
    repo.commit("bypass");
    assert_eq!(
        repo.check(&["check", "--commit", "HEAD", "--base", &rev])
            .code,
        1
    );
}

#[test]
fn unavailable_cancelled_denied_and_unknown_never_pass() {
    let (repo, rev) = fixture();
    assert_eq!(
        hook(&repo, proposed("HEAD", "pass\n"), 2)["decision"],
        "unavailable"
    );
    let event = |name: &str| json!({"schema":1,"revision":rev,"event":name,"path":"main.py"});
    assert_eq!(hook(&repo, event("cancelled"), 3)["decision"], "cancelled");
    assert_eq!(hook(&repo, event("shell"), 2)["decision"], "unsupported");
    let mut escape = proposed(&rev, "pass\n");
    escape["path"] = json!("../main.py");
    assert_ne!(hook(&repo, escape, 2)["decision"], "allow");
    repo.write(".drift/flow.toml", "[agent]\nedit='deny'\n");
    repo.commit("deny");
    let head = repo.git(&["rev-parse", "HEAD"]);
    assert_eq!(
        hook(&repo, proposed(head.trim(), "pass\n"), 2)["decision"],
        "denied"
    );
}

#[test]
fn claude_edit_and_write_have_no_permission_override() {
    let (repo, _) = fixture();
    let file = repo.root().join("main.py");
    let edit = json!({"hook_event_name":"PreToolUse","tool_name":"Edit","tool_input":{"file_path":file,"old_string":"pass","new_string":"print(5)"}});
    let refused = send(&repo, "claude", edit);
    assert_eq!(refused.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("lib.py"));
    let write = json!({"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":file,"content":"pass\n"}});
    let allowed = send(&repo, "claude", write);
    assert_eq!(allowed.status.code(), Some(0), "{allowed:?}");
    assert!(allowed.stdout.is_empty());
    repo.write("main.py", "print(0)\n");
    let post =
        json!({"hook_event_name":"PostToolUse","tool_name":"Edit","tool_input":{"file_path":file}});
    assert_eq!(send(&repo, "claude", post).status.code(), Some(2));
    assert_eq!(repo.read("main.py"), "print(0)\n");
}

#[test]
fn a_new_file_is_checked_as_an_addition_not_refused() {
    let (repo, rev) = fixture();
    let new = |path: &str, content: &str| json!({"schema":1,"revision":rev,"event":"proposed","path":path,"content":content});
    // Clean: allowed, and nothing is written.
    let answer = hook(
        &repo,
        new("app/report.py", "from lib import log\nlog(1)\n"),
        0,
    );
    assert_eq!(answer["decision"], "allow", "{answer}");
    assert!(!repo.root().join("app").exists());
    // A break: blocked, with the sanctioned way to use instead.
    let answer = hook(&repo, new("app/report.py", "print(1)\n"), 1);
    assert_eq!(answer["decision"], "block", "{answer}");
    assert_eq!(answer["findings"][0]["path"], "app/report.py");
    assert_eq!(answer["repairs"][0]["path"], "lib.py");
    // Where a tracked file stands in the way, or a folder is named, or
    // the rules: refused, as before.
    assert_ne!(
        hook(&repo, new("main.py/x.py", "pass\n"), 2)["decision"],
        "allow"
    );
    assert_ne!(
        hook(&repo, new(".drift/new.toml", "x = 1\n"), 2)["decision"],
        "allow"
    );
    // The same through Claude Code's Write, before and after.
    for tool in ["Write", "Edit"] {
        let outside = json!({"hook_event_name":"PreToolUse","tool_name":tool,"tool_input":{"file_path":repo.root().parent().unwrap().join("outside.py"),"content":"pass","old_string":"a","new_string":"b"}});
        assert_eq!(send(&repo, "claude", outside).status.code(), Some(2));
    }
    let file = repo.root().join("report.py");
    let write = |content: &str| json!({"hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{"file_path":file,"content":content}});
    assert_eq!(
        send(&repo, "claude", write("from lib import log\nlog(2)\n"))
            .status
            .code(),
        Some(0)
    );
    let refused = send(&repo, "claude", write("print(2)\n"));
    assert_eq!(refused.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("lib.py"));
    repo.write("report.py", "print(3)\n");
    let post = json!({"hook_event_name":"PostToolUse","tool_name":"Write","tool_input":{"file_path":file}});
    assert_eq!(send(&repo, "claude", post).status.code(), Some(2));
}
