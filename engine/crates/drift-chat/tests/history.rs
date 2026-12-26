//! Native helper sessions survive process restarts and never cross checkout boundaries.
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::Path,
    process::{Command, Stdio},
};

fn helper(home: &Path, folder: &str, input: Value) -> Value {
    let mut child = cmd(home, folder, env!("CARGO_BIN_EXE_drift-chat"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.as_mut().unwrap(), "{input}").unwrap();
    let mut line = String::new();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    output.read_line(&mut line).unwrap();
    drop(child.stdin.take());
    for remaining in output.lines() {
        remaining.unwrap();
    }
    assert!(matches!(child.wait().unwrap().code(), Some(0 | 2)));
    serde_json::from_str(&line).unwrap()
}

fn cmd(home: &Path, folder: &str, exe: &str) -> Command {
    let mut c = Command::new(exe);
    c.current_dir(home.join(folder))
        .env_clear()
        .env("HOME", home)
        .env("LOCALAPPDATA", home.join(".config"))
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("GIT_CONFIG_NOSYSTEM", "1");
    c
}

#[test]
fn saved_sessions_search_archive_and_resume_without_implicit_recall() {
    let temp = drift_gate::seal::Private::new().unwrap();
    let path = temp.file("marker", b"").unwrap();
    let home = path.parent().unwrap();
    for project in ["one", "two"] {
        fs::create_dir(home.join(project)).unwrap();
        for args in [
            &["init", "-q"][..],
            &[
                "-c",
                "user.name=Demo",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "--allow-empty",
                "-qm",
                "test",
            ],
        ] {
            assert!(
                cmd(home, project, "git")
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        }
    }
    let log = |op: Value| helper(home, "one", json!({"log":op}))["log"].clone();
    let first = log(json!({"action":"new"}));
    assert!(first["id"].is_i64(), "{first}");
    let id = &first["id"];
    let second = log(json!({"action":"new"}));
    assert_ne!(id, &second["id"]);
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut draft = json!({"mode":"ask","provider":"local","model":"example","port":listener.local_addr().unwrap().port().to_string(),"path":"","include_source":false,"prompt":"What color is the tulip?","save_chat":true,"chat_id":id});
    let body = send_locally(home, "one", &listener, &draft, id);
    assert!(!body.contains("Read-only Drift policy summary"));
    let found = log(json!({"action":"list","query":"purple"}));
    assert_eq!(found["rows"].as_array().unwrap().len(), 1);
    assert_eq!(found["rows"][0]["id"], *id);
    assert_eq!(
        log(json!({"action":"open","id":id}))["turns"][0]["assistant"],
        "PURPLE-528 🦀"
    );
    assert!(helper(home, "two", json!({"log":{"action":"open","id":id}}))["error"].is_string());
    log(json!({"action":"archive","id":id}));
    assert_eq!(
        log(json!({"action":"list"}))["rows"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        log(json!({"action":"list","archived":true}))["rows"][0]["eligible"],
        false
    );
    assert!(log(json!({"action":"delete","id":id,"confirmed":true})).is_null());
    draft["chat_id"] = second["id"].clone();
    let normal = helper(home, "one", draft.clone());
    assert!(!normal["preview"].as_str().unwrap().contains("PURPLE-528"));
    draft["search_history"] = json!(true);
    let searched = helper(home, "one", draft.clone());
    assert!(searched["preview"].as_str().unwrap().contains("PURPLE-528"));
    draft["chat_id"] = Value::Null;
    assert!(
        !helper(home, "two", draft)["preview"]
            .as_str()
            .unwrap()
            .contains("PURPLE-528")
    );
    assert_eq!(log(json!({"action":"restore","id":id}))["id"], *id);
    assert_eq!(
        log(json!({"action":"open","id":id}))["turns"][0]["user"],
        "What color is the tulip?"
    );
}

#[test]
fn ask_can_see_committed_drift_rules_without_a_file() {
    let temp = drift_gate::seal::Private::new().unwrap();
    let marker = temp.file("marker", b"").unwrap();
    let root = marker.parent().unwrap();
    let git = |args: &[&str]| assert!(cmd(root, ".", "git").args(args).status().unwrap().success());
    git(&["init", "-q"]);
    let commit = || {
        git(&["add", ".drift"]);
        git(&[
            "-c",
            "user.name=Demo",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "private-commit-title",
        ]);
    };
    let ask = |question: &str| {
        helper(
            root,
            ".",
            json!({"mode":"ask","provider":"local","model":"qwen","port":"1234","path":"","include_source":false,"prompt":question}),
        )
    };
    fs::create_dir(root.join(".drift")).unwrap();
    fs::write(root.join(".drift/notes"), "private-notes").unwrap();
    commit();
    let question = "can you see my drift rules?";
    let empty = ask(question);
    assert!(
        empty["preview"]
            .as_str()
            .unwrap()
            .contains("No committed Drift rules"),
        "{empty}"
    );
    let policy = root.join(".drift/flow.toml");
    fs::write(
        &policy,
        r#"# private-comment
[[require]]
name="Use shared logging"
capability="logging"
only_in=["lib.py"]
message="private-message"
"#,
    )
    .unwrap();
    commit();
    fs::write(&policy, "private-uncommitted").unwrap();
    for query in [
        question,
        "What rules does Drift enforce?",
        "List our project rules",
        "What Drift rules do I have?",
        "Which rules apply to this repo?",
        "@rules explain logging",
    ] {
        let result = ask(query);
        assert_eq!(result["rule_reference"], "Project rules · 1", "{result}");
        assert_eq!(result["confirm_rules"], false);
        let preview = result["preview"].as_str().unwrap();
        assert!(
            preview.contains("Use shared logging")
                && preview.contains("lib.py")
                && preview.contains(query)
        );
        assert!(!preview.contains("private-") && !preview.contains("No project files attached."));
    }
    for query in [
        "What are the rules of chess?",
        "Explain this code",
        "What are Drift rules?",
        "Do not share my Drift rules",
        "Translate: can you see my Drift rules?",
    ] {
        let result = ask(query);
        assert!(
            result["rule_reference"].is_null()
                && result["preview"]
                    .as_str()
                    .unwrap()
                    .contains("No project files attached.")
        );
    }
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let log = |op: Value| helper(root, ".", json!({"log":op}))["log"].clone();
    let id = log(json!({"action":"new"}))["id"].clone();
    let draft = json!({"mode":"ask","provider":"local","model":"qwen","port":listener.local_addr().unwrap().port().to_string(),"path":"","include_source":false,"prompt":question,"save_chat":true,"chat_id":id});
    let body = send_locally(root, ".", &listener, &draft, &id);
    assert!(
        body.contains("Use shared logging")
            && body.contains("lib.py")
            && !body.contains("private-")
    );
    let turn = log(json!({"action":"open","id":id}))["turns"][0].clone();
    assert_eq!(turn["references"], "Project rules · 1");
    assert_eq!(turn["plain"], false);
    for (query, confirm) in [(question, true), ("@rules explain logging", false)] {
        let result = helper(
            root,
            ".",
            json!({"mode":"ask","provider":"openai","model":"fixture","path":"","include_source":false,"prompt":query}),
        );
        assert_eq!(result["confirm_rules"], confirm);
    }
    let past = helper(
        root,
        ".",
        json!({"mode":"ask","provider":"openai","model":"fixture","path":"","include_source":false,"prompt":"Thanks","history":[{"user":question,"assistant":"@rules"}]}),
    );
    assert!(
        !past["preview"]
            .as_str()
            .unwrap()
            .contains("Use shared logging")
    );
    commit();
    assert!(ask(question)["error"].is_string());
    assert!(ask("hello")["error"].is_string());
    #[cfg(unix)]
    {
        fs::remove_file(&policy).unwrap();
        std::os::unix::fs::symlink("notes", &policy).unwrap();
        commit();
        assert!(ask(question)["error"].is_string());
    }
}

fn send_locally(
    home: &Path,
    folder: &str,
    listener: &TcpListener,
    draft: &Value,
    id: &Value,
) -> String {
    let mut process = cmd(home, folder, env!("CARGO_BIN_EXE_drift-chat"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut writer = process.stdin.take().unwrap();
    writeln!(writer, "{draft}").unwrap();
    let mut lines = BufReader::new(process.stdout.take().unwrap()).lines();
    let mut read = || serde_json::from_str::<Value>(&lines.next().unwrap().unwrap()).unwrap();
    assert!(read()["preview"].is_string());
    writeln!(writer, "send").unwrap();
    listener.set_nonblocking(true).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    let (mut socket, _) = loop {
        if let Ok(s) = listener.accept() {
            break s;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    socket.set_nonblocking(false).unwrap();
    socket
        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    let mut reader = BufReader::new(&socket);
    let mut headers = String::new();
    while !headers.ends_with("\r\n\r\n") {
        assert!(reader.read_line(&mut headers).unwrap() > 0);
    }
    let size: usize = headers
        .to_ascii_lowercase()
        .lines()
        .find_map(|l| l.strip_prefix("content-length: "))
        .unwrap()
        .parse()
        .unwrap();
    let mut body = vec![0; size];
    std::io::Read::read_exact(&mut reader, &mut body).unwrap();
    write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {{\"choices\":[{{\"delta\":{{\"content\":\"PURPLE-528 🦀\"}},\"finish_reason\":\"stop\"}}]}}\n\ndata: [DONE]\n\n").unwrap();
    drop(socket);
    assert_eq!(read()["event"]["text"], "PURPLE-528 🦀");
    assert_eq!(read()["chat_id"], *id);
    assert!(process.wait().unwrap().success());
    String::from_utf8(body).unwrap()
}
