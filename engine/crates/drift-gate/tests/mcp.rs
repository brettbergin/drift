//! Scripted stdio client. The only repository it can name is its working directory.
mod common;
use common::{Repo, checkout, environment};
use serde_json::{Value, json};
use std::io::{BufRead as _, BufReader, Write as _};
use std::process::{Command, Stdio};

fn call(id: usize, rev: &str, path: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"drift_inspect","arguments":{"revision":rev,"path":path}}})
}

fn exchange(repo: &Repo, requests: &[Value]) -> Vec<Value> {
    let mut server = Command::new(env!("CARGO_BIN_EXE_drift-check"))
        .args(["agent", "mcp"])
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
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(server.stdout.take().unwrap());
    let mut input = server.stdin.take().unwrap();
    let init = json!({"jsonrpc":"2.0","id":"hello","method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}});
    writeln!(input, "{init}").unwrap();
    let mut line = String::new();
    out.read_line(&mut line).unwrap();
    let hello: Value = serde_json::from_str(&line).expect("initialize response");
    assert_eq!(hello["id"], "hello");
    assert_eq!(hello["result"]["protocolVersion"], "2025-11-25");
    assert!(hello["result"]["capabilities"]["tools"].is_object());
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/initialized"})
    )
    .unwrap();
    for request in requests {
        writeln!(input, "{request}").unwrap();
    }
    drop(input);
    let replies = out
        .lines()
        .map(|s| serde_json::from_str::<Value>(&s.unwrap()).unwrap())
        .collect();
    assert!(server.wait().unwrap().success());
    replies
}

#[test]
fn discover_one_read_tool_and_compare_uncertain_evidence() {
    let repo = Repo::new();
    repo.write(
        ".drift/flow.toml",
        "[[require]]\nname='Settings'\ncapability='config'\nonly_in=['settings.py']\n",
    );
    repo.write(
        "settings.py",
        "import os\ndef read(key):\n    return os.getenv(key)\n",
    );
    repo.write("main.py","try:\n    from os import getenv as lookup\nexcept ImportError:\n    from other import get as lookup\nport = lookup('PORT')\n");
    repo.commit("choice");
    let head = repo.git(&["rev-parse", "HEAD"]);
    let rev = head.trim();
    let cli = repo
        .check(&["agent", "inspect", "--revision", rev, "--path", "main.py"])
        .json();
    assert_eq!(cli["diagnostics"][0]["confidence"], "unknown");
    let replies = exchange(
        &repo,
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
            call(2, rev, "main.py"),
        ],
    );
    assert_eq!(replies.len(), 2);
    let tools = replies[0]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 2);
    assert_eq!(tools[0]["name"], "drift_inspect");
    assert_eq!(tools[1]["name"], "drift_live");
    assert_eq!(tools[1]["annotations"]["readOnlyHint"], true);
    assert_eq!(tools[0]["annotations"]["readOnlyHint"], true);
    let result = &replies[1]["result"];
    assert_eq!(result["structuredContent"], cli);
    assert_eq!(
        serde_json::from_str::<Value>(result["content"][0]["text"].as_str().unwrap()).unwrap(),
        cli
    );
}

#[test]
fn refuse_outside_scope_unexpected_arguments_unknown_tools_and_overlong_input() {
    let repo = Repo::new();
    repo.write("main.py", "pass\n");
    repo.commit("one");
    let head = repo.git(&["rev-parse", "HEAD"]);
    let rev = head.trim();
    let mut extra = call(1, rev, "main.py");
    extra["params"]["arguments"]["root"] = json!("/");
    let mut unknown = call(2, rev, "main.py");
    unknown["params"]["name"] = json!("flow.accept");
    let replies = exchange(
        &repo,
        &[
            extra,
            unknown,
            call(3, rev, &"x".repeat(70000)),
            call(4, rev, "../main.py"),
        ],
    );
    assert_eq!(replies.len(), 4);
    for response in &replies[..3] {
        assert!(response["error"].is_object(), "{response}");
    }
    assert_eq!(replies[3]["result"]["isError"], true);
    assert_eq!(
        replies[3]["result"]["structuredContent"]["error"],
        "invalid_path"
    );
    assert!(!repo.root().join(".drift").exists());
}

#[test]
fn cancelled_read_does_not_reply_and_the_connection_still_answers_ping() {
    let repo = Repo::new();
    repo.write("main.py", "pass\n");
    repo.commit("one");
    let head = repo.git(&["rev-parse", "HEAD"]);
    let replies = exchange(
        &repo,
        &[
            call(1, head.trim(), "main.py"),
            json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}),
            json!({"jsonrpc":"2.0","method":"ping","id":2}),
        ],
    );
    assert_eq!(replies, vec![json!({"jsonrpc":"2.0","id":2,"result":{}})]);
}

#[test]
fn the_live_check_sees_any_write_and_changes_nothing() {
    let repo = Repo::new();
    repo.write(
        ".drift/flow.toml",
        "[[require]]\nname='log'\ncapability='logging'\nonly_in=['lib.py']\n",
    );
    repo.write("lib.py", "def log(data):\n    print(data)\n");
    repo.write("main.py", "pass\n");
    repo.commit("approved");
    let live = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"drift_live","arguments":{}}});
    let replies = exchange(&repo, std::slice::from_ref(&live));
    assert_eq!(
        replies[0]["result"]["structuredContent"]["decision"], "clean",
        "{replies:?}"
    );
    // A new file written by anything (here, as a shell would), never
    // added to git.
    repo.write("tools/report.py", "print('x')\n");
    let replies = exchange(&repo, std::slice::from_ref(&live));
    let answer = &replies[0]["result"]["structuredContent"];
    assert_eq!(answer["decision"], "broken", "{answer}");
    assert_eq!(answer["findings"][0]["rule"], "log");
    assert_eq!(answer["findings"][0]["path"], "tools/report.py");
    assert_eq!(repo.read("tools/report.py"), "print('x')\n");
    let mut extra = live;
    extra["params"]["arguments"] = json!({"path": "/"});
    assert!(exchange(&repo, &[extra])[0]["error"].is_object());

    // The watcher, once: the same answer, kept for any agent to read.
    let ran = repo.check(&["agent", "watch", "--once"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    let said: Value = serde_json::from_str(ran.out.trim()).unwrap();
    assert_eq!(said["decision"], "broken");
    let kept = std::fs::read_to_string(repo.root().join(".git/drift/live.json")).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&kept).unwrap()["decision"],
        "broken"
    );
    std::fs::remove_file(repo.root().join("tools/report.py")).unwrap();
    assert_eq!(repo.check(&["agent", "watch", "--once"]).code, 0);
}
