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
        let temp = drift_gate::seal::Private::new().unwrap();
        let file = temp.file("sample.py", b"value = 1\n").unwrap();
        let root = file.parent().unwrap();
        let command = |program: &str| {
            let mut cmd = Command::new(program);
            cmd.current_dir(root)
                .env_clear()
                .env("HOME", root)
                .env("PATH", std::env::var_os("PATH").unwrap())
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("TMPDIR", std::env::temp_dir());
            cmd
        };
        for args in [
            &["init", "-q"][..],
            &["add", "sample.py"],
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
        fs::write(root.join(".curlrc"), "header = \"X-Unwanted: secret\"\n").unwrap();
        let mut child = command(env!("CARGO_BIN_EXE_drift-chat"))
            .env("ALL_PROXY", "http://127.0.0.1:1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let draft = json!({"provider":"local","port":port,"model":model,"mode":"ask",
            "path":"","include_source":false,"prompt":"Reply with hello."});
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
    let deadline = Instant::now() + Duration::from_secs(8);
    let socket = loop {
        if let Ok((socket, _)) = listener.accept() {
            break socket;
        }
        assert!(Instant::now() < deadline, "missing request");
        thread::sleep(Duration::from_millis(10));
    };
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
