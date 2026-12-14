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
    let mut process = cmd(home, "one", env!("CARGO_BIN_EXE_drift-chat"))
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
    std::io::Read::read_exact(&mut reader, &mut vec![0; size]).unwrap();
    write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {{\"choices\":[{{\"delta\":{{\"content\":\"PURPLE-528 🦀\"}},\"finish_reason\":\"stop\"}}]}}\n\ndata: [DONE]\n\n").unwrap();
    drop(socket);
    assert_eq!(read()["event"]["text"], "PURPLE-528 🦀");
    assert_eq!(read()["chat_id"], *id);
    assert!(process.wait().unwrap().success());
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
