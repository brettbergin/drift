//! Drive the packaged protocol through curl and a disposable loopback server.
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead as _, BufReader, Read as _, Write as _},
    net::{TcpListener, TcpStream},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

struct Session {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    _temp: drift_gate::seal::Private,
}
impl Session {
    fn new(port: &str, model: &str) -> Self {
        Self::request(
            json!({"provider":"local","port":port,"model":model,"mode":"ask",
            "path":"","include_source":false,"prompt":"Reply with hello."}),
            false,
        )
    }
    fn request(draft: Value, deny: bool) -> Self {
        Self::fixture(draft, deny, false)
    }
    fn fixture(draft: Value, deny: bool, mixed: bool) -> Self {
        let temp = drift_gate::seal::Private::new().unwrap();
        let file = temp.file("sample.py", b"value = 1\n").unwrap();
        let root = file.parent().unwrap();
        let command = |program: &str| {
            let mut cmd = Command::new(program);
            cmd.current_dir(root)
                .env_clear()
                .env("HOME", root)
                .env("LOCALAPPDATA", root.join(".config"))
                .env("PATH", std::env::var_os("PATH").unwrap())
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("TMPDIR", std::env::temp_dir())
                // The same of Windows, and what its programs do not start without.
                .env("TEMP", std::env::temp_dir())
                .envs(std::env::var_os("SystemRoot").map(|root| ("SystemRoot", root)));
            cmd
        };
        if mixed {
            #[cfg(unix)]
            std::os::unix::fs::symlink("sample.py", root.join("other-link")).unwrap();
            fs::write(root.join("read me.txt"), "unrelated contents").unwrap();
            fs::write(root.join("large"), vec![b'x'; 65537]).unwrap();
            fs::write(root.join("bin"), b"foo\0bar").unwrap();
        }
        for args in [
            &["init", "-q"][..],
            &["add", if mixed { "." } else { "sample.py" }],
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "-qm",
                "fixture",
            ],
        ] {
            assert!(command("git").args(args).status().unwrap().success());
        }
        if mixed {
            fs::write(root.join("sample.py"), "private working version").unwrap();
            #[cfg(unix)]
            fs::remove_file(root.join("other-link")).unwrap();
            fs::write(root.join("new.py"), "private untracked text").unwrap();
        }
        fs::write(root.join(".curlrc"), "header = \"X-Unwanted: secret\"\n").unwrap();
        let mut child = command(env!("CARGO_BIN_EXE_drift-chat"))
            .env("ALL_PROXY", "http://127.0.0.1:1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        if deny {
            fs::create_dir_all(root.join(".config/drift")).unwrap();
            fs::write(root.join(".config/drift/agent.toml"), "external='deny'\n").unwrap();
        }
        writeln!(input, "{draft}").unwrap();
        Self {
            child,
            input,
            output,
            _temp: temp,
        }
    }
    fn read(&mut self) -> Value {
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn accept_request(listener: &TcpListener) -> TcpStream {
    let deadline = Instant::now() + Duration::from_secs(8);
    let socket = loop {
        if let Ok((socket, _)) = listener.accept() {
            break socket;
        }
        assert!(Instant::now() < deadline, "missing request");
        thread::sleep(Duration::from_millis(10));
    };
    // On macOS the accepted socket inherits nonblocking mode. The
    // listener must keep polling, but request reads need their timeout.
    socket.set_nonblocking(false).unwrap();
    socket
}

#[test]
fn accepted_requests_wait_for_delayed_headers() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let socket = accept_request(&listener);
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let writer = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        writeln!(client, "delayed").unwrap();
    });
    let mut line = String::new();
    BufReader::new(socket).read_line(&mut line).unwrap();
    writer.join().unwrap();
    assert_eq!(line, "delayed\n");
}

fn start() -> (Session, TcpStream) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut session = Session::new(&port.to_string(), "qwen/qwen3");
    let preview = session.read();
    let text = preview["preview"].as_str().expect("local preview");
    assert!(text.contains(&format!("http://127.0.0.1:{port}/v1/chat/completions")));
    assert!(text.contains("qwen/qwen3") && text.contains("Reply with hello."));
    assert!(listener.accept().is_err(), "no contact before Send");
    writeln!(session.input, "send").unwrap();
    let socket = accept_request(&listener);
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut reader = BufReader::new(&socket);
    let mut header = String::new();
    while !header.ends_with("\r\n\r\n") {
        assert!(reader.read_line(&mut header).unwrap() > 0);
    }
    let header = header.to_lowercase();
    assert!(header.starts_with("post /v1/chat/completions http/"));
    assert!(
        !header.contains("authorization")
            && !header.contains("x-unwanted")
            && !header.contains("api-key")
    );
    let size = header
        .lines()
        .find_map(|l| l.strip_prefix("content-length: "))
        .unwrap()
        .parse()
        .unwrap();
    let mut bytes = vec![0; size];
    reader.read_exact(&mut bytes).unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["model"], "qwen/qwen3");
    assert_eq!(body["stream"], true);
    assert_eq!(body["messages"][0]["role"], "user");
    assert!(
        body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .ends_with("Reply with hello.")
    );
    assert!(body.get("tools").is_none());
    (session, socket)
}

const HEAD: &str =
    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
const FIRST: &str =
    "data: {\"choices\":[{\"delta\":{\"content\":\"hello\"},\"finish_reason\":null}]}\n\n";

#[test]
fn local_chat_previews_destination_then_streams_without_credentials() {
    let (mut session, mut socket) = start();
    write!(socket, "{HEAD}{FIRST}").unwrap();
    assert_eq!(session.read(), json!({"event":{"text":"hello"}}));
    socket
        .write_all(
            b"data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
        )
        .unwrap();
    drop(socket);
    assert_eq!(session.read(), json!({"event":"done"}));
    assert!(session.child.wait().unwrap().success());
}

#[test]
fn stop_interrupts_a_live_local_reply() {
    let (mut session, mut socket) = start();
    write!(socket, "{HEAD}{FIRST}").unwrap();
    assert_eq!(session.read()["event"]["text"], "hello");
    writeln!(session.input, "stop").unwrap();
    let start = Instant::now();
    assert_eq!(session.read()["error"], "Request stopped.");
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn never_follows_redirects_or_completes_a_broken_stream() {
    let target = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    target.set_nonblocking(true).unwrap();
    for body in [
        format!(
            "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://{}/elsewhere\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            target.local_addr().unwrap()
        ),
        format!("{HEAD}data: secret-error\n\n"),
        format!("{HEAD}data: [DONE]\n\n"),
        format!(
            "{HEAD}data: {{\"choices\":[{{\"delta\":{{}},\"finish_reason\":\"length\"}}]}}\n\ndata: [DONE]\n\n"
        ),
    ] {
        let (mut session, mut socket) = start();
        socket.write_all(body.as_bytes()).unwrap();
        drop(socket);
        let result = session.read();
        assert!(result["error"].is_string() && !result.to_string().contains("secret-error"));
        assert!(target.accept().is_err());
    }
}

#[test]
fn invalid_local_ports_and_cloud_models_fail_before_review() {
    for port in ["", "0", "65536", "1234/path", "+1234", "example.com"] {
        assert!(
            Session::new(port, "qwen").read()["error"]
                .as_str()
                .unwrap()
                .contains("port")
        );
    }
    assert!(Session::new("11434", "qwen:cloud").read()["error"].is_string());
}

#[test]
fn reasoning_is_private_and_usage_can_follow_stop() {
    let (mut session, mut socket) = start();
    write!(socket, "{HEAD}: keepalive\n\n").unwrap();
    for chunk in [
        json!({"choices":[{"delta":{"role":"assistant","reasoning_content":"hidden"}}]}),
        json!({"choices":[{"delta":{"content":"answer"},"finish_reason":"stop"}]}),
        json!({"choices":[],"usage":{"prompt_tokens":12,"completion_tokens":3}}),
    ] {
        write!(socket, "data: {chunk}\n\n").unwrap();
    }
    socket.write_all(b"data: [DONE]\n\n").unwrap();
    drop(socket);
    assert_eq!(session.read(), json!({"event":{"text":"answer"}}));
    assert_eq!(
        session.read(),
        json!({"event":{"usage":{"input":12,"output":3}}})
    );
    assert_eq!(session.read(), json!({"event":"done"}));
}

#[test]
fn text_without_completion_is_partial_and_tool_calls_are_rejected() {
    for end in [
        "",
        "data: [DONE]\n\n",
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{}]},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
    ] {
        let (mut session, mut socket) = start();
        write!(socket, "{HEAD}{FIRST}{end}").unwrap();
        drop(socket);
        assert_eq!(session.read(), json!({"event":{"text":"hello"}}));
        assert!(session.read()["error"].is_string());
    }
}

#[test]
fn catalog_is_a_standalone_get_with_no_context_and_no_cloud_models() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    let draft = json!({"list_models":"local", "port":port});
    let mut denied = Session::request(draft.clone(), true);
    assert_eq!(
        denied.read()["error"],
        "External access is not permitted here."
    );
    for bad in [
        json!({"list_models":"local", "port":port, "prompt":"secret"}),
        json!({"list_models":"openai", "port":port}),
        json!({"list_models":"local", "port":"1234/path"}),
    ] {
        assert!(Session::request(bad, false).read()["error"].is_string());
    }
    assert!(listener.accept().is_err());
    let mut session = Session::request(draft, false);
    let mut socket = accept_request(&listener);
    socket
        .set_read_timeout(Some(Duration::from_secs(4)))
        .unwrap();
    let mut headers = String::new();
    let mut reader = BufReader::new(&socket);
    while !headers.ends_with("\r\n\r\n") {
        assert!(reader.read_line(&mut headers).unwrap() > 0);
    }
    let headers = headers.to_lowercase();
    assert!(headers.starts_with("get /v1/models http/"));
    for forbidden in [
        "authorization",
        "x-unwanted",
        "api-key",
        "content-length",
        "sample.py",
        "secret",
    ] {
        assert!(!headers.contains(forbidden));
    }
    let data = json!({"data":[{"id":"qwen3:8b"},{"id":"qwen3:8b"},{"id":"qwen:cloud"},
        {"id":"z-cloud"},{"id":"bad\nname"},{"id":"b/qwen-mlx","other":"secret"}]});
    write!(
        socket,
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{data:#}"
    )
    .unwrap();
    drop(socket);
    assert_eq!(session.read(), json!({"models":["b/qwen-mlx","qwen3:8b"]}));
}

#[test]
fn conversational_ask() {
    let mut draft = json!({"provider":"local","port":"1234","model":"qwen","mode":"ask","path":"","include_source":false,"prompt":"What was my nickname?"});
    let plain = Session::request(draft.clone(), false).read();
    let prompt = plain["preview"].as_str().unwrap();
    assert!(
        prompt.contains("You are Drift")
            && !prompt.contains("Answer using only the selected context")
    );
    draft["history"] = json!([{"user":"Call me Fox","assistant":"Hi Fox!"}]);
    let follow = Session::request(draft.clone(), false).read();
    let text = follow["preview"].as_str().unwrap();
    assert!(
        text.contains("Hi Fox!")
            && text.contains("Call me Fox")
            && text.contains("What was my nickname?")
    );
    assert_ne!(plain["id"], follow["id"]);
    draft["history"][0]["assistant"] = json!("a".repeat(24577));
    assert!(Session::request(draft, false).read()["error"].is_string());
}
#[test]
fn conversational_suggestions() {
    let found = Session::request(json!({"suggest":"What does sample do?"}), false).read();
    assert_eq!(found, json!({"suggestions":["sample.py"]}));
}

#[test]
fn selected_code_is_exact_and_only_available_in_reviewed_ask() {
    let mut draft = json!({"provider":"local","port":"1234","model":"qwen","mode":"ask","path":"","include_source":false,"prompt":"Compare these",
      "selections":[{"path":"sample.py","first":3,"last":4,"text":"unsaved()\nmore()\n"},{"path":"sample.py","first":7,"last":7,"text":"other()"}]});
    let response = Session::request(draft.clone(), false).read();
    let preview = response["preview"]
        .as_str()
        .expect("preview for selections");
    assert!(preview.contains("sample.py:3-4") && preview.contains("sample.py:7-7"));
    assert!(
        preview.contains("unsaved()")
            && preview.contains("other()")
            && !preview.contains("value = 1")
    );
    assert_eq!(response["reference"], "");
    let mut inspect = draft.clone();
    inspect["activity"] = json!({"details":true});
    let mut session = Session::request(inspect, false);
    for selection in draft["selections"].as_array().unwrap() {
        let step = session.read();
        assert_eq!(step["activity"]["kind"], "selection");
        assert_eq!(step["activity"]["first"], selection["first"]);
        assert_eq!(step["activity"]["last"], selection["last"]);
        assert_eq!(step["activity_detail"], selection["text"]);
    }
    // The two fixtures have different checkout paths and may have
    // different commit timestamps. Compare everything else in the preview.
    let comparable = |reply: &Value| {
        reply["preview"]
            .as_str()
            .unwrap()
            .split_once('\n')
            .unwrap()
            .1
            .replace(reply["revision"].as_str().unwrap(), "<revision>")
    };
    assert_eq!(comparable(&session.read()), comparable(&response));
    assert!(Session::request(draft.clone(), true).read()["error"].is_string());
    for path in ["../outside", ".env", ".ssh/secret", "/etc/hosts"] {
        draft["selections"][0]["path"] = json!(path);
        assert!(Session::request(draft.clone(), false).read()["error"].is_string());
    }
    draft["selections"][0]["path"] = json!("sample.py");
    draft["selections"][0]["last"] = json!(9);
    assert!(Session::request(draft, false).read()["error"].is_string());
}

#[test]
fn ask_identifies_the_missing_attachment_without_reading_the_working_copy() {
    let mut draft = json!({"provider":"local","model":"qwen","mode":"ask",
        "path":"sample.py, new.py","include_source":true,"prompt":"now?"});
    let response = Session::fixture(draft.clone(), false, true).read();
    assert_eq!(response["missing_file"], "new.py", "{response}");
    let message = response["error"].as_str().unwrap();
    assert!(message.contains("new.py") && message.contains("last commit"));
    assert!(response.get("preview").is_none() && !response.to_string().contains("private"));

    for path in [".env", "../new.py", "other-link", "large", "bin"] {
        draft["path"] = json!(path);
        let rejected = Session::fixture(draft.clone(), false, true).read();
        // The fixture makes no link on Windows: there it is only missing.
        if cfg!(windows) && path == "other-link" {
            continue;
        }
        assert!(
            rejected["error"].is_string() && rejected.get("missing_file").is_none(),
            "{path}"
        );
    }
    draft["path"] = json!("sample.py");
    draft["selections"] = json!([{"path":"new.py","first":1,"last":2,"text":"one\ntwo\n"}]);
    let preview = Session::fixture(draft, false, true).read();
    // The local preview header includes the checkout path, under /private on macOS.
    let (_, text) = preview["preview"]
        .as_str()
        .unwrap()
        .split_once("\n\n")
        .unwrap();
    assert!(text.contains("new.py:1-2") && text.contains("value = 1") && !text.contains("private"));
}

#[test]
fn ask_files_reach_the_provider_without_reading_unrelated_entries() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let draft = json!({"provider":"local","port":listener.local_addr().unwrap().port().to_string(),"model":"qwen","mode":"ask","path":"sample.py","include_source":true,"prompt":"What is value?"});
    let mut session = Session::fixture(draft.clone(), false, true);
    let preview = session.read();
    assert_eq!(preview["reference"], "value = 1\n", "{preview}");
    let text = preview["preview"].as_str().unwrap();
    assert!(text.contains("sample.py") && text.contains("value = 1"));
    assert!(!text.contains("private working version") && !text.contains("unrelated contents"));
    assert!(listener.accept().is_err());
    writeln!(session.input, "send").unwrap();
    let socket = accept_request(&listener);
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut input = BufReader::new(&socket);
    let mut header = String::new();
    while !header.ends_with("\r\n\r\n") {
        assert!(input.read_line(&mut header).unwrap() > 0);
    }
    let size = header
        .to_lowercase()
        .lines()
        .find_map(|s| s.strip_prefix("content-length: "))
        .unwrap()
        .parse()
        .unwrap();
    let mut body = vec![0; size];
    input.read_exact(&mut body).unwrap();
    let packet: Value = serde_json::from_slice(&body).unwrap();
    let prompt = packet["messages"][0]["content"].as_str().unwrap();
    assert!(text.ends_with(prompt) && prompt.contains("value = 1"));
    assert!(Session::fixture(draft.clone(), true, true).read()["error"].is_string());
    for path in [
        "other-link",
        "large",
        "bin",
        "*.py",
        "missing",
        "../sample.py",
        ".env",
    ] {
        let mut bad = draft.clone();
        bad["path"] = json!(path);
        assert!(
            Session::fixture(bad, false, true).read()["error"].is_string(),
            "{path}"
        );
    }
    let mut both = draft;
    both["path"] = json!("sample.py, read me.txt");
    let multiple = Session::fixture(both, false, true).read();
    let payload = multiple["preview"].as_str().unwrap();
    assert!(payload.contains("unrelated contents") && payload.contains("value = 1"));
}

#[test]
fn reasoning_alone_is_not_a_reply() {
    let (mut session, mut socket) = start();
    let chunk =
        json!({"choices":[{"delta":{"reasoning_content":"hidden"},"finish_reason":"stop"}]});
    write!(socket, "{HEAD}data: {chunk}\n\ndata: [DONE]\n\n").unwrap();
    drop(socket);
    let result = session.read();
    assert!(
        result["error"].as_str().unwrap().contains("no text"),
        "{result}"
    );
    assert!(!result.to_string().contains("hidden"));
}

#[test]
#[ignore = "real-time loopback regression across the previous 110s and 120s deadlines"]
fn active_reply_survives_both_former_deadlines() {
    let (mut session, mut socket) = start();
    write!(socket, "{HEAD}{FIRST}").unwrap();
    assert_eq!(session.read()["event"]["text"], "hello");
    for _ in 0..5 {
        thread::sleep(Duration::from_secs(25));
        write!(socket, "{FIRST}").unwrap();
        assert_eq!(session.read()["event"]["text"], "hello");
    }
    socket
        .write_all(
            b"data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
        )
        .unwrap();
    drop(socket);
    assert_eq!(session.read(), json!({"event":"done"}));
    assert!(session.child.wait().unwrap().success());
}

#[test]
#[ignore = "real-time loopback inactivity timeout"]
fn stalled_reply_is_not_completed_by_keepalives() {
    let (mut session, mut socket) = start();
    write!(socket, "{HEAD}{FIRST}").unwrap();
    assert_eq!(session.read()["event"]["text"], "hello");
    let begin = Instant::now();
    thread::sleep(Duration::from_secs(70));
    write!(socket, ": still open\n\n").unwrap();
    let result = session.read();
    assert_eq!(result["error"], drift_chat::Failure::Idle.message());
    assert!(begin.elapsed() < Duration::from_secs(150));
}
