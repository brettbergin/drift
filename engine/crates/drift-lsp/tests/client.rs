//! A server's life as the client sees it: introduced to, asked, told,
//! listened to, and let go. The server here is the scripted one, on a
//! thread, at the other end of a pair of pipes.

use std::fs;
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use drift_lsp::client::{Client, Event, RpcError, State, initialize_params};
use drift_lsp::fake;
use serde_json::{Value, json};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A client and the scripted server it is talking to.
struct Pair {
    client: Client,
    server: Option<JoinHandle<io::Result<()>>>,
    log: PathBuf,
    /// Every event the client has given up so far.
    seen: Vec<Event>,
}

impl Pair {
    fn new(mut script: Value) -> Self {
        let log = std::env::temp_dir().join(format!(
            "drift-lsp-client-{}-{}.log",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_file(&log);
        script["log"] = json!(log);
        let (server_reads, client_writes) = io::pipe().expect("a pipe");
        let (client_reads, server_writes) = io::pipe().expect("a pipe");
        let server = thread::spawn(move || {
            fake::serve(BufReader::new(server_reads), server_writes, &script)
        });
        let client = Client::over(
            client_reads,
            client_writes,
            initialize_params(Path::new("/p"), "drift", "0.0.1"),
        );
        Self {
            client,
            server: Some(server),
            log,
            seen: Vec::new(),
        }
    }

    /// Takes in what has arrived for up to a second, until `found`
    /// says one of the events seen so far is the one waited for, and
    /// gives that one back.
    fn until(&mut self, found: impl Fn(&Event) -> bool) -> Option<Event> {
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            self.seen.extend(self.client.poll());
            if let Some(event) = self.seen.iter().find(|event| found(event)) {
                return Some(event.clone());
            }
            let now = Instant::now();
            if now >= deadline {
                return None;
            }
            self.client.wait(deadline - now);
        }
    }

    fn ready(&mut self) {
        assert!(
            self.until(|event| matches!(event, Event::Ready)).is_some(),
            "the server never answered its introduction"
        );
    }

    /// The answer to request `id`.
    fn answer(&mut self, id: u64) -> Option<Result<Value, RpcError>> {
        match self.until(|event| matches!(event, Event::Response { id: of, .. } if *of == id)) {
            Some(Event::Response { result, .. }) => Some(result),
            _ => None,
        }
    }

    /// What the server has been sent, once it has had time to read it:
    /// waits for a message for which `last` holds.
    fn sent(&self, last: impl Fn(&Value) -> bool) -> Vec<Value> {
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            let lines: Vec<Value> = fs::read_to_string(&self.log)
                .unwrap_or_default()
                .lines()
                .filter_map(|line| serde_json::from_str(line).ok())
                .collect();
            if lines.iter().any(&last) || Instant::now() >= deadline {
                return lines;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Pair {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.log);
    }
}

fn methods(messages: &[Value]) -> Vec<&str> {
    messages
        .iter()
        .filter_map(|message| message["method"].as_str())
        .collect()
}

fn is(method: &'static str) -> impl Fn(&Value) -> bool {
    move |message| message["method"] == method
}

// MARK: Starting

#[test]
fn a_client_introduces_itself_and_is_ready_once_it_is_answered() {
    let mut pair = Pair::new(json!({"capabilities": {"hoverProvider": true}}));
    assert_eq!(*pair.client.state(), State::Starting);
    pair.ready();
    assert_eq!(*pair.client.state(), State::Running);
    assert_eq!(*pair.client.capabilities(), json!({"hoverProvider": true}));
    let sent = pair.sent(is("initialized"));
    assert_eq!(methods(&sent), vec!["initialize", "initialized"]);
    let said = &sent[0]["params"];
    assert_eq!(said["rootUri"], "file:///p");
    assert_eq!(said["processId"], std::process::id());
    assert_eq!(
        said["clientInfo"],
        json!({"name": "drift", "version": "0.0.1"})
    );
    assert_eq!(
        said["workspaceFolders"],
        json!([{"uri": "file:///p", "name": "p"}])
    );
}

#[test]
fn it_says_what_it_can_take_so_that_servers_send_no_more() {
    let said = initialize_params(Path::new("/p"), "drift", "0.0.1");
    let can = &said["capabilities"];
    // Columns counted the way the editor counts them, for a server
    // that can; and in bytes or characters for one that cannot.
    assert_eq!(
        can["general"]["positionEncodings"],
        json!(["utf-16", "utf-8", "utf-32"])
    );
    // No snippets: what a completion inserts is plain text.
    assert_eq!(
        can["textDocument"]["completion"]["completionItem"]["snippetSupport"],
        false
    );
    assert_eq!(
        can["textDocument"]["hover"]["contentFormat"],
        json!(["markdown", "plaintext"])
    );
    assert_eq!(can["textDocument"]["definition"]["linkSupport"], true);
    assert_eq!(can["workspace"]["applyEdit"], true);
    assert_eq!(can["workspace"]["workspaceEdit"]["documentChanges"], true);
    assert_eq!(
        can["workspace"]["workspaceEdit"]["resourceOperations"],
        json!(["create", "rename", "delete"]),
        "an edit may make, rename, and delete files"
    );
    for asked in [
        "synchronization",
        "publishDiagnostics",
        "references",
        "implementation",
        "callHierarchy",
        "rename",
        "signatureHelp",
        "codeAction",
        "formatting",
        "semanticTokens",
    ] {
        assert!(can["textDocument"][asked].is_object(), "{asked}");
    }
}

#[test]
fn what_is_asked_before_the_server_is_ready_is_sent_once_it_is() {
    let mut pair = Pair::new(json!({"replies": {"x/a": {"result": "answered"}}}));
    // Asked and told at once, before anything has come back.
    pair.client.notify("x/told", json!({"n": 1}));
    let id = pair.client.request("x/a", json!(null));
    assert_eq!(pair.answer(id), Some(Ok(json!("answered"))));
    let sent = pair.sent(is("x/a"));
    assert_eq!(
        methods(&sent),
        vec!["initialize", "initialized", "x/told", "x/a"],
        "in the order they were given, after the introduction"
    );
}

// MARK: Asking and being told

#[test]
fn each_request_gets_its_own_answer() {
    let mut pair = Pair::new(json!({"replies": {
        "x/slow": {"delay_ms": 30, "result": "slow"},
        "x/quick": {"result": "quick"},
    }}));
    pair.ready();
    let slow = pair.client.request("x/slow", json!(null));
    let quick = pair.client.request("x/quick", json!(null));
    assert_ne!(slow, quick);
    assert_eq!(pair.answer(quick), Some(Ok(json!("quick"))));
    assert_eq!(pair.answer(slow), Some(Ok(json!("slow"))));
}

#[test]
fn a_refusal_is_an_answer() {
    let mut pair = Pair::new(json!({"replies": {
        "x/a": {"error": {"code": -32602, "message": "not like that"}},
    }}));
    pair.ready();
    let id = pair.client.request("x/a", json!(null));
    assert_eq!(
        pair.answer(id),
        Some(Err(RpcError {
            code: -32602,
            message: "not like that".to_owned()
        }))
    );
}

#[test]
fn what_the_server_says_unasked_is_passed_on() {
    let mut pair = Pair::new(json!({"after": {"textDocument/didOpen": [
        {"notify": "textDocument/publishDiagnostics", "params": {"uri": "$uri", "diagnostics": []}},
    ]}}));
    pair.ready();
    pair.client.notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": "file:///p/a.py"}}),
    );
    let said = pair.until(|event| matches!(event, Event::Notification { .. }));
    assert_eq!(
        said,
        Some(Event::Notification {
            method: "textDocument/publishDiagnostics".to_owned(),
            params: json!({"uri": "file:///p/a.py", "diagnostics": []}),
        })
    );
}

#[test]
fn what_the_server_asks_can_be_answered() {
    let mut pair = Pair::new(json!({"after": {"x/go": [
        {"request": "workspace/applyEdit", "params": {"edit": {}}},
    ]}}));
    pair.ready();
    pair.client.notify("x/go", json!(null));
    let Some(Event::Request { id, method, params }) =
        pair.until(|event| matches!(event, Event::Request { .. }))
    else {
        panic!("the server's question never arrived");
    };
    assert_eq!(method, "workspace/applyEdit");
    assert_eq!(params, json!({"edit": {}}));
    pair.client.respond(&id, Ok(json!({"applied": true})));
    let sent = pair.sent(|message| message.get("result").is_some());
    let answer = sent
        .iter()
        .find(|message| message.get("result").is_some())
        .expect("the answer reached the server");
    assert_eq!(answer["id"], id);
    assert_eq!(answer["result"], json!({"applied": true}));
    // And a refusal reaches it as one.
    pair.client.notify("x/go", json!(null));
    let again =
        pair.until(|event| matches!(event, Event::Request { id: other, .. } if *other != id));
    let Some(Event::Request { id: second, .. }) = again else {
        panic!("the second question never arrived");
    };
    pair.client.respond(
        &second,
        Err(RpcError {
            code: -32601,
            message: "no".to_owned(),
        }),
    );
    let sent = pair.sent(|message| message.get("error").is_some());
    let refusal = sent
        .iter()
        .find(|message| message.get("error").is_some())
        .expect("the refusal reached the server");
    assert_eq!(refusal["error"], json!({"code": -32601, "message": "no"}));
}

#[test]
fn a_request_called_off_is_never_answered() {
    let mut pair = Pair::new(json!({"replies": {
        "x/slow": {"delay_ms": 60, "result": "late"},
        "x/after": {"result": "after"},
    }}));
    pair.ready();
    let slow = pair.client.request("x/slow", json!(null));
    pair.client.cancel(slow);
    // Something asked later is answered after the late answer has come
    // and been thrown away.
    let after = pair.client.request("x/after", json!(null));
    assert_eq!(pair.answer(after), Some(Ok(json!("after"))));
    assert!(
        !pair
            .seen
            .iter()
            .any(|event| matches!(event, Event::Response { id, .. } if *id == slow)),
        "{:?}",
        pair.seen
    );
    let sent = pair.sent(is("$/cancelRequest"));
    let called_off = sent
        .iter()
        .find(|message| message["method"] == "$/cancelRequest")
        .expect("the server was told");
    assert_eq!(called_off["params"], json!({"id": slow}));
}

// MARK: Ending

#[test]
fn a_server_that_goes_away_fails_what_it_was_asked() {
    let mut pair = Pair::new(json!({"replies": {
        "x/wait": {"silent": true},
        "x/die": {"exit": 3},
    }}));
    pair.ready();
    let waiting = pair.client.request("x/wait", json!(null));
    let fatal = pair.client.request("x/die", json!(null));
    assert!(
        pair.until(|event| matches!(event, Event::Exited { .. }))
            .is_some(),
        "the client never noticed"
    );
    assert!(matches!(pair.client.state(), State::Failed(_)));
    for id in [waiting, fatal] {
        let Some(Err(error)) = pair.answer(id) else {
            panic!("request {id} was left hanging");
        };
        assert!(error.message.contains("server"), "{}", error.message);
    }
    // What is asked of a server that has gone is refused at once.
    let late = pair.client.request("x/wait", json!(null));
    assert!(matches!(pair.answer(late), Some(Err(_))));
}

#[test]
fn shutting_down_asks_first_and_then_says_to_go() {
    let mut pair = Pair::new(json!({}));
    pair.ready();
    pair.client.shutdown(Duration::from_secs(1));
    assert_eq!(*pair.client.state(), State::Stopped);
    let served = pair
        .server
        .take()
        .expect("a server")
        .join()
        .expect("the server's thread");
    assert!(served.is_ok(), "{served:?}");
    let sent = pair.sent(is("exit"));
    assert_eq!(
        methods(&sent),
        vec!["initialize", "initialized", "shutdown", "exit"]
    );
    // And after that nothing is an event, and nothing can be asked.
    assert!(
        !pair
            .client
            .poll()
            .iter()
            .any(|event| matches!(event, Event::Exited { .. })),
        "a server told to go has not failed"
    );
    let late = pair.client.request("x/a", json!(null));
    assert!(matches!(pair.answer(late), Some(Err(_))));
}

#[test]
fn a_server_that_will_not_go_is_not_waited_for_forever() {
    let mut pair = Pair::new(json!({"replies": {"shutdown": {"silent": true}}}));
    pair.ready();
    let began = Instant::now();
    pair.client.shutdown(Duration::from_millis(50));
    assert!(
        began.elapsed() < Duration::from_millis(500),
        "{:?}",
        began.elapsed()
    );
    assert_eq!(*pair.client.state(), State::Stopped);
    // It is told to go all the same.
    let sent = pair.sent(is("exit"));
    assert!(methods(&sent).contains(&"exit"), "{sent:?}");
}

// MARK: A server is a program

#[test]
fn a_program_that_is_not_there_cannot_be_started() {
    let started = Client::spawn(
        Path::new("/nonexistent/drift-no-such-server"),
        &[],
        Path::new("/"),
        None,
        initialize_params(Path::new("/p"), "drift", "0.0.1"),
    );
    assert!(started.is_err());
}

#[test]
fn a_program_that_exits_without_a_word_is_a_server_that_failed() {
    // `false` is a program; it is not a language server.
    let mut client = Client::spawn(
        Path::new(if cfg!(windows) {
            "where.exe"
        } else {
            "/usr/bin/false"
        }),
        &[],
        Path::new("/"),
        None,
        initialize_params(Path::new("/p"), "drift", "0.0.1"),
    )
    .expect("it starts");
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut exited = false;
    while !exited && Instant::now() < deadline {
        exited = client
            .poll()
            .iter()
            .any(|event| matches!(event, Event::Exited { .. }));
        if !exited {
            client.wait(Duration::from_millis(50));
        }
    }
    assert!(exited);
    assert!(matches!(client.state(), State::Failed(_)));
}

#[test]
fn what_a_program_complains_of_is_kept_for_whoever_asks_why_it_failed() {
    // A shell that says why and goes.
    let mut client = Client::spawn(
        Path::new(if cfg!(windows) { "cmd.exe" } else { "/bin/sh" }),
        &if cfg!(windows) {
            ["/C", "echo no config found>&2&exit 4"]
        } else {
            ["-c", "echo 'no config found' >&2; exit 4"]
        }
        .map(str::to_owned),
        Path::new("/"),
        None,
        initialize_params(Path::new("/p"), "drift", "0.0.1"),
    )
    .expect("it starts");
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut message = None;
    while message.is_none() && Instant::now() < deadline {
        for event in client.poll() {
            if let Event::Exited { message: why } = event {
                message = Some(why);
            }
        }
        if message.is_none() {
            client.wait(Duration::from_millis(50));
        }
    }
    let message = message.expect("it was seen to go");
    assert!(message.contains("no config found"), "{message}");
}
