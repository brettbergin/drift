//! The other end of the control channel: `drift ctl`, which runs one
//! command in a running drift and prints its answer, and `drift --wait`,
//! which opens files in it and returns when their tabs have closed. Ports
//! of the Mac's `ControlCommandLine` and `drift-wait`, over the socket.
//!
//! `drift ctl` exits 0 when the command was run, 1 when drift refused it
//! (the code and the reason on standard error), 64 when it was not asked
//! properly, and 69 when no drift is listening. `drift --wait` exits 0
//! once every tab has closed, 64 with no file, 66 for a file that is not
//! there or that drift could not open, 69 when drift could not be started
//! or never answered, and 70 when drift went away with a tab still open.

use std::collections::{BTreeSet, VecDeque};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::control::{self, Failure, Lines};

/// What went wrong with the connection.
#[derive(Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Nothing is listening there.
    NobodyListening(PathBuf),
    /// The other end went away.
    Closed,
    /// Nothing came in the time allowed.
    TimedOut,
}

impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NobodyListening(path) => {
                write!(f, "no drift is listening at {}", path.display())
            }
            Self::Closed => f.write_str("the other end closed the connection"),
            Self::TimedOut => f.write_str("nothing came in the time allowed"),
        }
    }
}

/// A connection to a running drift.
pub struct Client {
    stream: UnixStream,
    lines: Lines,
    waiting: VecDeque<Vec<u8>>,
    asked: u64,
    /// Events that came while an answer was waited for.
    pub events: VecDeque<Value>,
}

impl Client {
    /// Connects to the drift listening at `path`.
    ///
    /// # Errors
    ///
    /// `NobodyListening` when nothing takes the connection.
    pub fn connect(path: &Path) -> Result<Self, Trouble> {
        let stream =
            UnixStream::connect(path).map_err(|_| Trouble::NobodyListening(path.to_path_buf()))?;
        Ok(Self {
            stream,
            lines: Lines::default(),
            waiting: VecDeque::new(),
            asked: 0,
            events: VecDeque::new(),
        })
    }

    /// Sends `line`, and a line feed after it.
    ///
    /// # Errors
    ///
    /// `Closed` when it could not be written.
    pub fn send(&mut self, line: &str) -> Result<(), Trouble> {
        self.stream
            .write_all(format!("{line}\n").as_bytes())
            .map_err(|_| Trouble::Closed)
    }

    /// The next line that comes, read, waiting up to `timeout`.
    ///
    /// # Errors
    ///
    /// `TimedOut`, or `Closed` when the other end goes.
    pub fn receive(&mut self, timeout: Duration) -> Result<Value, Trouble> {
        let deadline = Instant::now() + timeout;
        let mut buffer = vec![0u8; 64 * 1024];
        while self.waiting.is_empty() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Trouble::TimedOut);
            }
            let _ = self.stream.set_read_timeout(Some(left));
            match self.stream.read(&mut buffer) {
                Ok(0) => return Err(Trouble::Closed),
                Ok(count) => {
                    let whole = self.lines.take(&buffer[..count]).ok_or(Trouble::Closed)?;
                    self.waiting.extend(whole);
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    return Err(Trouble::TimedOut);
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return Err(Trouble::Closed),
            }
        }
        let line = self.waiting.pop_front().unwrap_or_default();
        Ok(serde_json::from_slice(&line).unwrap_or(Value::Null))
    }

    /// Runs `cmd` with `args` and gives its answer: the result, or drift's
    /// refusal. Events that come meanwhile are kept in `events`.
    ///
    /// # Errors
    ///
    /// What went wrong with the connection.
    pub fn call(
        &mut self,
        cmd: &str,
        args: Value,
        timeout: Duration,
    ) -> Result<Result<Value, Failure>, Trouble> {
        self.asked += 1;
        let id = self.asked;
        self.send(&json!({ "id": id, "cmd": cmd, "args": args }).to_string())?;
        loop {
            let line = self.receive(timeout)?;
            if line.get("event").is_some() {
                self.events.push_back(line);
                continue;
            }
            if line.get("id") != Some(&json!(id)) {
                continue;
            }
            return Ok(answer_of(&line));
        }
    }

    /// The next event: one kept, or the next that comes.
    ///
    /// # Errors
    ///
    /// What went wrong with the connection.
    pub fn event(&mut self, timeout: Duration) -> Result<Value, Trouble> {
        if let Some(event) = self.events.pop_front() {
            return Ok(event);
        }
        loop {
            let line = self.receive(timeout)?;
            if line.get("event").is_some() {
                return Ok(line);
            }
        }
    }

    /// Says who is asking: the token `env` gives (`DRIFT_TOKEN`), or the
    /// user's beside the socket. What comes of it is the next command's
    /// to make clear.
    ///
    /// # Errors
    ///
    /// What went wrong with the connection.
    pub fn identify(
        &mut self,
        socket: &Path,
        env: impl Fn(&str) -> Option<String>,
    ) -> Result<(), Trouble> {
        if let Some(token) = control::token(socket, env) {
            self.call(
                "connection.identify",
                json!({ "token": token }),
                Duration::from_secs(60),
            )?
            .ok();
        }
        Ok(())
    }
}

/// An answer's result, or its refusal.
fn answer_of(line: &Value) -> Result<Value, Failure> {
    if line.get("ok") == Some(&Value::Bool(true)) {
        return Ok(line.get("result").cloned().unwrap_or(Value::Null));
    }
    let error = line.get("error");
    let said = |key: &str, otherwise: &str| {
        error
            .and_then(|error| error.get(key))
            .and_then(Value::as_str)
            .unwrap_or(otherwise)
            .to_owned()
    };
    Err(Failure {
        code: said("code", "refused"),
        message: said("message", "drift did not say why"),
    })
}

/// What a command line did: what to print, what to complain of, and the
/// status to exit with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// For standard output.
    pub output: String,
    /// For standard error.
    pub complaint: String,
    /// The exit status.
    pub status: i32,
}

impl Outcome {
    fn failed(complaint: impl Into<String>, status: i32) -> Self {
        Self {
            output: String::new(),
            complaint: format!("drift: {}\n", complaint.into()),
            status,
        }
    }
}

/// How `drift ctl` is used.
pub const USAGE: &str = "usage: drift ctl <command> [<arguments, as a JSON object>]
       drift ctl app.commands      what drift's menus can do
       drift ctl --socket <path> <command> ...";

fn wrong(complaint: &str) -> Outcome {
    Outcome {
        output: String::new(),
        complaint: format!("drift: {complaint}\n{USAGE}\n"),
        status: 64,
    }
}

/// `drift ctl`: does what `arguments` (the words after `ctl`) ask.
#[must_use]
pub fn run(arguments: &[String], env: impl Fn(&str) -> Option<String> + Copy) -> Outcome {
    let mut words: &[String] = arguments;
    let mut path = control::socket_path(env);
    if words.first().map(String::as_str) == Some("--socket") {
        let Some(named) = words.get(1) else {
            return wrong("--socket needs a path");
        };
        path = Some(PathBuf::from(named));
        words = &words[2..];
    }
    let Some(command) = words.first().filter(|word| !word.starts_with('-')) else {
        return wrong(&words.first().map_or_else(
            || "which command?".to_owned(),
            |word| format!("unknown option {word}"),
        ));
    };
    if words.len() > 2 {
        return wrong("the arguments are one JSON object: quote it");
    }
    let mut args = json!({});
    if let Some(given) = words.get(1) {
        match serde_json::from_str::<Value>(given) {
            Ok(read @ Value::Object(_)) => args = read,
            _ => {
                return wrong("the arguments are a JSON object, like '{\"text\": \"hello\"}'");
            }
        }
    }
    let Some(path) = path else {
        return Outcome::failed(
            "there is no telling where drift listens: set DRIFT_SOCKET",
            69,
        );
    };
    let asked = (|| {
        let mut client = Client::connect(&path)?;
        if command != "connection.identify" {
            client.identify(&path, env)?;
        }
        // A minute, or as long as the command itself was told to wait and
        // a little over.
        let patience = args
            .get("timeout")
            .and_then(Value::as_f64)
            .map_or(60.0, |timeout| (timeout + 5.0).max(60.0));
        client.call(command, args.clone(), Duration::from_secs_f64(patience))
    })();
    let answer = match asked {
        Ok(answer) => answer,
        Err(trouble) => {
            return Outcome::failed(format!("{trouble}: is drift running?"), 69);
        }
    };
    match answer {
        Err(why) => Outcome::failed(format!("{}: {}", why.code, why.message), 1),
        Ok(result) => {
            // An answer with nothing in it is not spread over lines.
            let printed = match &result {
                Value::Object(map) if map.is_empty() => "{}".to_owned(),
                Value::Array(list) if list.is_empty() => "[]".to_owned(),
                _ => serde_json::to_string_pretty(&sorted(result.clone()))
                    .unwrap_or_else(|_| "null".to_owned()),
            };
            Outcome {
                output: format!("{printed}\n"),
                complaint: String::new(),
                status: 0,
            }
        }
    }
}

/// `value` with every object's keys in order, as the Mac's prints them,
/// whatever order serde_json keeps.
fn sorted(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<(String, Value)> = map.into_iter().collect();
            keys.sort_by(|a, b| a.0.cmp(&b.0));
            Value::Object(
                keys.into_iter()
                    .map(|(key, value)| (key, sorted(value)))
                    .collect(),
            )
        }
        Value::Array(list) => Value::Array(list.into_iter().map(sorted).collect()),
        other => other,
    }
}

/// How long `drift --wait` waits for a drift it started to listen.
pub const START_PATIENCE: Duration = Duration::from_secs(30);

/// Whether two paths name one file.
fn same_file(a: &Path, b: &Path) -> bool {
    a == b
        || matches!(
            (std::fs::canonicalize(a), std::fs::canonicalize(b)),
            (Ok(a), Ok(b)) if a == b
        )
}

/// The documents of `windows` (`app.windows`'s answer) whose files are
/// `files`.
fn docs_of(windows: &Value, files: &[PathBuf]) -> BTreeSet<u64> {
    windows
        .get("windows")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|window| {
            window
                .get("tabs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        })
        .filter(|tab| {
            tab.get("path")
                .and_then(Value::as_str)
                .is_some_and(|path| files.iter().any(|file| same_file(Path::new(path), file)))
        })
        .filter_map(|tab| tab.get("doc").and_then(Value::as_u64))
        .collect()
}

/// `drift --wait`: opens `files` (as named, from `cwd`) in the drift
/// listening where `env` says, starting one with `start` if none is, and
/// returns once every tab on them has closed.
#[must_use]
pub fn wait(
    files: &[String],
    cwd: &Path,
    env: impl Fn(&str) -> Option<String> + Copy,
    start: &dyn Fn() -> std::io::Result<()>,
) -> Outcome {
    if files.is_empty() {
        return Outcome::failed("usage: drift --wait <file>...", 64);
    }
    let mut paths = Vec::new();
    for file in files {
        let path = cwd.join(file);
        if path.is_dir() {
            return Outcome::failed("--wait is for files; a folder has no tab to wait on", 64);
        }
        if !path.is_file() {
            return Outcome::failed(format!("{file} does not exist"), 66);
        }
        paths.push(std::fs::canonicalize(&path).unwrap_or(path));
    }
    let Some(socket) = control::socket_path(env) else {
        return Outcome::failed(
            "there is no telling where drift listens: set DRIFT_SOCKET",
            69,
        );
    };
    let mut client = match Client::connect(&socket) {
        Ok(client) => client,
        Err(_) => {
            if let Err(error) = start() {
                return Outcome::failed(format!("cannot start drift: {error}"), 69);
            }
            let began = Instant::now();
            loop {
                if let Ok(client) = Client::connect(&socket) {
                    break client;
                }
                if began.elapsed() > START_PATIENCE {
                    return Outcome::failed("drift did not answer", 69);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    };
    let gone = || Outcome::failed("drift went away before the tab was closed", 70);
    let minute = Duration::from_secs(60);
    if client.identify(&socket, env).is_err() {
        return gone();
    }
    match client.call(
        "events.subscribe",
        json!({ "events": ["doc.closed"] }),
        minute,
    ) {
        Ok(Ok(_)) => {}
        Ok(Err(why)) => return Outcome::failed(format!("{}: {}", why.code, why.message), 69),
        Err(_) => return gone(),
    }
    for path in &paths {
        match client.call(
            "app.open",
            json!({ "path": path.to_string_lossy(), "waiter": true }),
            minute,
        ) {
            Ok(Ok(_)) => {}
            Ok(Err(_)) => {
                return Outcome::failed(format!("drift could not open {}", path.display()), 66);
            }
            Err(_) => return gone(),
        }
    }
    let mut open = match client.call("app.windows", json!({}), minute) {
        Ok(Ok(windows)) => docs_of(&windows, &paths),
        Ok(Err(why)) => return Outcome::failed(format!("{}: {}", why.code, why.message), 69),
        Err(_) => return gone(),
    };
    while !open.is_empty() {
        let event = match client.event(Duration::from_secs(3600)) {
            Ok(event) => event,
            Err(Trouble::TimedOut) => continue,
            Err(_) => return gone(),
        };
        let Some(doc) = event.get("doc").and_then(Value::as_u64) else {
            continue;
        };
        if event.get("event").and_then(Value::as_str) != Some("doc.closed") || !open.contains(&doc)
        {
            continue;
        }
        // A tab taken to another window closes in one and opens in the
        // other: what is open is asked again. A drift that quits says its
        // tabs closed, and then is not there to ask.
        open = match client.call("app.windows", json!({}), minute) {
            Ok(Ok(windows)) => docs_of(&windows, &paths),
            _ => {
                open.remove(&doc);
                open
            }
        };
    }
    Outcome {
        output: String::new(),
        complaint: String::new(),
        status: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;
    use std::os::unix::net::UnixListener;

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("drift-ctl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// A stand-in for drift: answers each request with what `answer`
    /// makes of it, the lines it gives sent in turn.
    fn stand_in(
        socket: &Path,
        answer: impl Fn(&Value) -> Vec<Value> + Send + 'static,
    ) -> std::thread::JoinHandle<Vec<Value>> {
        let listener = UnixListener::bind(socket).unwrap();
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut writer = stream.try_clone().unwrap();
            let mut heard = Vec::new();
            for line in std::io::BufReader::new(stream).lines() {
                let Ok(line) = line else { break };
                let request: Value = serde_json::from_str(&line).unwrap();
                let said = answer(&request);
                heard.push(request);
                if said.is_empty() {
                    break;
                }
                for each in said {
                    writer.write_all(format!("{each}\n").as_bytes()).unwrap();
                }
            }
            heard
        })
    }

    fn env_for(socket: &Path) -> impl Fn(&str) -> Option<String> + Copy + '_ {
        move |name| (name == "DRIFT_SOCKET").then(|| socket.display().to_string())
    }

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn ctl_prints_the_result_and_gives_the_user_s_token_first() {
        let dir = scratch("print");
        let socket = dir.join("ctl.sock");
        control::keep_token("mine", &socket).unwrap();
        let heard = stand_in(&socket, |request| {
            vec![
                json!({"event": "doc.saved", "doc": 1}),
                json!({"id": request["id"], "ok": true, "result": {"b": 1, "a": "/x/y"}}),
            ]
        });
        let outcome = run(&words(&["doc.info", r#"{"doc": 3}"#]), env_for(&socket));
        assert_eq!(outcome.status, 0, "{outcome:?}");
        assert_eq!(outcome.output, "{\n  \"a\": \"/x/y\",\n  \"b\": 1\n}\n");
        let heard = heard.join().unwrap();
        assert_eq!(heard[0]["cmd"], json!("connection.identify"));
        assert_eq!(heard[0]["args"], json!({"token": "mine"}));
        assert_eq!(heard[1]["cmd"], json!("doc.info"));
        assert_eq!(heard[1]["args"], json!({"doc": 3}));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn ctl_says_drift_s_refusal_and_exits_1() {
        let dir = scratch("refused");
        let socket = dir.join("ctl.sock");
        let _ = stand_in(&socket, |request| {
            vec![
                json!({"id": request["id"], "ok": false, "error": {"code": "nope", "message": "not that"}}),
            ]
        });
        let outcome = run(&words(&["x.y"]), env_for(&socket));
        assert_eq!(outcome.status, 1);
        assert_eq!(outcome.complaint, "drift: nope: not that\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn ctl_with_nobody_listening_exits_69_and_asked_wrong_64() {
        let dir = scratch("nobody");
        let socket = dir.join("ctl.sock");
        let outcome = run(&words(&["app.windows"]), env_for(&socket));
        assert_eq!(outcome.status, 69);
        assert!(outcome.complaint.contains("is drift running?"));
        assert_eq!(run(&words(&[]), env_for(&socket)).status, 64);
        assert_eq!(run(&words(&["-x"]), env_for(&socket)).status, 64);
        assert_eq!(run(&words(&["a.b", "[1]"]), env_for(&socket)).status, 64);
        assert_eq!(
            run(&words(&["a.b", "{}", "{}"]), env_for(&socket)).status,
            64
        );
        assert_eq!(run(&words(&["--socket"]), env_for(&socket)).status, 64);
        let named = run(
            &words(&["--socket", "/no/such.sock", "a.b"]),
            env_for(&socket),
        );
        assert!(named.complaint.contains("/no/such.sock"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn wait_opens_the_file_and_returns_when_its_tab_closes() {
        let dir = scratch("wait");
        let socket = dir.join("ctl.sock");
        let file = dir.join("COMMIT_EDITMSG");
        std::fs::write(&file, "x").unwrap();
        let path = std::fs::canonicalize(&file).unwrap().display().to_string();
        let windows = std::sync::Mutex::new(0);
        let heard = stand_in(&socket, move |request| {
            let id = &request["id"];
            match request["cmd"].as_str().unwrap() {
                "app.windows" => {
                    let mut asked = windows.lock().unwrap();
                    *asked += 1;
                    if *asked == 1 {
                        // Open, and then closed.
                        vec![
                            json!({"id": id, "ok": true, "result": {"windows": [{"tabs": [{"doc": 4, "path": path}]}]}}),
                            json!({"event": "doc.closed", "doc": 9}),
                            json!({"event": "doc.closed", "doc": 4, "path": path}),
                        ]
                    } else {
                        vec![json!({"id": id, "ok": true, "result": {"windows": []}})]
                    }
                }
                _ => vec![json!({"id": id, "ok": true, "result": {}})],
            }
        });
        let outcome = wait(&words(&["COMMIT_EDITMSG"]), &dir, env_for(&socket), &|| {
            panic!("drift is running: nothing to start")
        });
        assert_eq!(outcome.status, 0, "{outcome:?}");
        let heard: Vec<String> = heard
            .join()
            .unwrap()
            .iter()
            .map(|request| request["cmd"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(
            heard,
            vec!["events.subscribe", "app.open", "app.windows", "app.windows"]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn wait_says_what_is_wrong_with_what_it_was_given() {
        let dir = scratch("wait-wrong");
        let socket = dir.join("ctl.sock");
        let never = || -> std::io::Result<()> { panic!("not to be started") };
        assert_eq!(wait(&[], &dir, env_for(&socket), &never).status, 64);
        assert_eq!(
            wait(&words(&["."]), &dir, env_for(&socket), &never).status,
            64
        );
        assert_eq!(
            wait(&words(&["gone.txt"]), &dir, env_for(&socket), &never).status,
            66
        );
        std::fs::write(dir.join("a.txt"), "").unwrap();
        let outcome = wait(&words(&["a.txt"]), &dir, env_for(&socket), &|| {
            Err(std::io::Error::other("no display"))
        });
        assert_eq!(outcome.status, 69);
        assert!(outcome.complaint.contains("no display"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn wait_with_drift_gone_while_a_tab_is_open_exits_70() {
        let dir = scratch("wait-gone");
        let socket = dir.join("ctl.sock");
        std::fs::write(dir.join("a.txt"), "").unwrap();
        let path = std::fs::canonicalize(dir.join("a.txt"))
            .unwrap()
            .display()
            .to_string();
        let _ = stand_in(&socket, move |request| {
            let id = &request["id"];
            match request["cmd"].as_str().unwrap() {
                // Answered, and then the connection goes.
                "app.windows" => Vec::new(),
                _ => vec![
                    json!({"id": id, "ok": true, "result": {"windows": [{"tabs": [{"doc": 1, "path": path}]}]}}),
                ],
            }
        });
        let outcome = wait(&words(&["a.txt"]), &dir, env_for(&socket), &|| Ok(()));
        assert_eq!(outcome.status, 70);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
