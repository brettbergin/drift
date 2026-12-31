//! One language server, from being started to being let go.
//!
//! A client owns three threads beside the one that uses it: one reads
//! what the server writes, one writes what the server is to read, and
//! one keeps the last of what it complains of. So nothing here waits
//! on the server unless asked to: `request` and `notify` hand their
//! message over and return, and `poll` takes in whatever has arrived.

use std::collections::{HashSet, VecDeque};
use std::ffi::OsStr;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::framing::{Frame, encoded, read_frame};
use crate::uri::file_uri;

/// How many lines of a server's complaints are kept.
const COMPLAINTS_KEPT: usize = 20;

/// How long a server that has closed its output is given to finish
/// complaining and go, before what is known of why is taken as all
/// there is.
const LAST_WORDS: Duration = Duration::from_millis(250);

/// The protocol's number for a request that failed for a reason that
/// is not the request's.
const SERVER_NOT_THERE: i64 = -32000;

/// How a server is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Introduced to, and not yet heard from.
    Starting,
    /// Answering.
    Running,
    /// Told to go, and gone.
    Stopped,
    /// Gone without being told to, with what is known of why.
    Failed(String),
}

/// A server's refusal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RpcError {
    /// The protocol's number for what went wrong.
    pub code: i64,
    /// What went wrong, in the server's words.
    pub message: String,
}

impl RpcError {
    fn read(error: &Value) -> Self {
        Self {
            code: error["code"].as_i64().unwrap_or(0),
            message: error["message"].as_str().unwrap_or("").to_owned(),
        }
    }
}

/// Something that has arrived from a server.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The server has answered its introduction: it can be asked what
    /// it can do.
    Ready,
    /// The answer to a request.
    Response {
        /// The request's number, as `request` gave it.
        id: u64,
        /// What was answered, or the refusal.
        result: Result<Value, RpcError>,
    },
    /// Something the server said without being asked.
    Notification {
        /// What kind of thing.
        method: String,
        /// The thing.
        params: Value,
    },
    /// Something the server asks; `respond` answers it.
    Request {
        /// The server's number for it, to answer with.
        id: Value,
        /// What it asks.
        method: String,
        /// About what.
        params: Value,
    },
    /// The server went without being told to.
    Exited {
        /// What is known of why: the last of what it complained of.
        message: String,
    },
}

/// What a client says of itself when it is introduced: where the
/// project is, who is asking, and what it can take.
///
/// What it can take is what drift does something with. A server sends
/// no more than it is told can be taken, so nothing is claimed here
/// that is not read: no snippets, for one, so that what a completion
/// inserts is plain text.
#[must_use]
pub fn initialize_params(root: &Path, name: &str, version: &str) -> Value {
    let uri = file_uri(root);
    let folder = root
        .file_name()
        .map_or_else(|| uri.clone(), |name| name.to_string_lossy().into_owned());
    let text = json!(["markdown", "plaintext"]);
    json!({
        "processId": std::process::id(),
        "clientInfo": {"name": name, "version": version},
        "rootUri": uri,
        "rootPath": root,
        "workspaceFolders": [{"uri": uri, "name": folder}],
        "capabilities": {
            "general": {
                // Columns as the editor counts them.
                "positionEncodings": crate::sync::Encoding::OFFERED
                    .iter()
                    .map(|offered| offered.name())
                    .collect::<Vec<_>>(),
            },
            "window": {"workDoneProgress": true},
            "workspace": {
                "applyEdit": true,
                "workspaceEdit": {
                    "documentChanges": true,
                    // An edit may make, rename, and delete files.
                    "resourceOperations": ["create", "rename", "delete"],
                },
                "configuration": true,
                "workspaceFolders": true,
            },
            "textDocument": {
                "synchronization": {"didSave": true},
                "publishDiagnostics": {"versionSupport": true},
                "hover": {"contentFormat": text},
                "definition": {"linkSupport": true},
                "typeDefinition": {"linkSupport": true},
                "implementation": {"linkSupport": true},
                "references": {},
                "callHierarchy": {},
                "rename": {"prepareSupport": false},
                "completion": {
                    "contextSupport": true,
                    "completionItem": {
                        "snippetSupport": false,
                        "documentationFormat": text,
                    },
                },
                "signatureHelp": {
                    "signatureInformation": {
                        "documentationFormat": text,
                        "parameterInformation": {"labelOffsetSupport": true},
                    },
                },
                "codeAction": {
                    "codeActionLiteralSupport": {
                        "codeActionKind": {"valueSet": [
                            "", "quickfix", "refactor", "refactor.extract",
                            "refactor.inline", "refactor.rewrite", "source",
                            "source.organizeImports", "source.fixAll",
                        ]},
                    },
                },
                "formatting": {},
                "rangeFormatting": {},
                "semanticTokens": {
                    "requests": {"full": true},
                    "formats": ["relative"],
                    "tokenTypes": crate::read::TOKEN_TYPES,
                    "tokenModifiers": crate::read::TOKEN_MODIFIERS,
                },
            },
        },
    })
}

/// What has come from the server and not been taken in.
enum Incoming {
    Message(Value),
    /// The server's output has ended.
    Closed,
}

#[derive(Default)]
struct Inbox {
    queue: Mutex<VecDeque<Incoming>>,
    arrived: Condvar,
}

impl Inbox {
    fn put(&self, incoming: Incoming) {
        self.queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(incoming);
        self.arrived.notify_all();
    }
}

/// The last of what a server complained of.
#[derive(Default)]
struct Complaints {
    lines: Mutex<(VecDeque<String>, bool)>,
    finished: Condvar,
}

/// One language server.
pub struct Client {
    state: State,
    capabilities: Value,
    inbox: Arc<Inbox>,
    /// What the server is to read goes here; nowhere, once it has
    /// been let go.
    outbox: Option<Sender<Vec<u8>>>,
    next_id: u64,
    /// The request that is the introduction.
    introduction: u64,
    /// What was asked or told before the server was ready, to send
    /// once it is.
    held: Vec<Value>,
    /// Requests not yet answered.
    pending: HashSet<u64>,
    /// Requests to refuse at the next `poll`: asked of a server that
    /// is not there.
    refused: Vec<u64>,
    child: Option<Child>,
    complaints: Arc<Complaints>,
}

impl Client {
    /// A client of the server at the other end of `reader` and
    /// `writer`, introduced with `initialize`.
    pub fn over(
        reader: impl Read + Send + 'static,
        writer: impl Write + Send + 'static,
        initialize: Value,
    ) -> Self {
        Self::connect(reader, writer, initialize, None)
    }

    /// Starts `program` with `arguments` in `directory` and introduces
    /// a client to it. `path`, if given, is the `PATH` it runs with.
    ///
    /// # Errors
    /// The program could not be started.
    pub fn spawn(
        program: &Path,
        arguments: &[String],
        directory: &Path,
        path: Option<&OsStr>,
        initialize: Value,
    ) -> io::Result<Self> {
        let mut command = Command::new(program);
        command
            .args(arguments)
            .current_dir(directory)
            .stderr(Stdio::piped());
        if let Some(path) = path {
            command.env("PATH", path);
        }
        let mut child = start_piped(&mut command)?;
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other("the server has no pipes"));
        };
        let client = Self::connect(stdout, stdin, initialize, Some(child));
        let complaints = client.complaints.clone();
        let listening = thread::Builder::new()
            .name("drift-lsp-complaints".to_owned())
            .spawn(move || {
                for line in BufReader::new(stderr).lines() {
                    let Ok(line) = line else { break };
                    let mut kept = complaints
                        .lines
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    if kept.0.len() == COMPLAINTS_KEPT {
                        kept.0.pop_front();
                    }
                    kept.0.push_back(line);
                }
                complaints
                    .lines
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .1 = true;
                complaints.finished.notify_all();
            });
        if listening.is_err() {
            // Nobody is listening, so nothing more is coming.
            client
                .complaints
                .lines
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .1 = true;
        }
        Ok(client)
    }

    fn connect(
        reader: impl Read + Send + 'static,
        mut writer: impl Write + Send + 'static,
        initialize: Value,
        child: Option<Child>,
    ) -> Self {
        let inbox = Arc::new(Inbox::default());
        let reading = inbox.clone();
        let read = thread::Builder::new()
            .name("drift-lsp-read".to_owned())
            .spawn(move || {
                let mut input = BufReader::new(reader);
                loop {
                    match read_frame(&mut input) {
                        Ok(Some(Frame::Message(message))) => {
                            reading.put(Incoming::Message(message));
                        }
                        // Not JSON, though the stream is still good.
                        Ok(Some(Frame::Garbled(_))) => {}
                        Ok(None) | Err(_) => {
                            reading.put(Incoming::Closed);
                            return;
                        }
                    }
                }
            });
        let (outbox, to_write) = mpsc::channel::<Vec<u8>>();
        let wrote = thread::Builder::new()
            .name("drift-lsp-write".to_owned())
            .spawn(move || {
                for bytes in to_write {
                    if writer.write_all(&bytes).is_err() || writer.flush().is_err() {
                        return;
                    }
                }
            });
        if read.is_err() || wrote.is_err() {
            // No thread to be had: a server that cannot be heard.
            inbox.put(Incoming::Closed);
        }
        let mut client = Self {
            state: State::Starting,
            capabilities: Value::Null,
            inbox,
            outbox: Some(outbox),
            next_id: 1,
            introduction: 0,
            held: Vec::new(),
            pending: HashSet::new(),
            refused: Vec::new(),
            child,
            complaints: Arc::new(Complaints::default()),
        };
        if client.child.is_none() {
            // Nothing complains but a program.
            client
                .complaints
                .lines
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .1 = true;
        }
        client.introduction = client.take_id();
        let introduction = json!({
            "jsonrpc": "2.0",
            "id": client.introduction,
            "method": "initialize",
            "params": initialize,
        });
        client.send(&introduction);
        client
    }

    fn take_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Hands `message` to the thread that writes.
    fn send(&self, message: &Value) {
        if let Some(outbox) = &self.outbox {
            let _ = outbox.send(encoded(message));
        }
    }

    /// Sends `message` if the server is ready for it, and holds it
    /// until then if not.
    fn send_when_ready(&mut self, message: Value) {
        match self.state {
            State::Running => self.send(&message),
            State::Starting => self.held.push(message),
            State::Stopped | State::Failed(_) => {}
        }
    }

    fn is_there(&self) -> bool {
        matches!(self.state, State::Starting | State::Running)
    }

    /// How the server is doing, as of the last `poll`.
    #[must_use]
    pub fn state(&self) -> &State {
        &self.state
    }

    /// What the server said it can do. Null until it is ready.
    #[must_use]
    pub fn capabilities(&self) -> &Value {
        &self.capabilities
    }

    /// Asks the server something. The answer is an event, later, with
    /// the number this gives. A server that is not there answers with
    /// a refusal.
    pub fn request(&mut self, method: &str, params: Value) -> u64 {
        let id = self.take_id();
        if self.is_there() {
            self.pending.insert(id);
            self.send_when_ready(json!({
                "jsonrpc": "2.0", "id": id, "method": method, "params": params,
            }));
        } else {
            self.refused.push(id);
        }
        id
    }

    /// Tells the server something that needs no answer.
    pub fn notify(&mut self, method: &str, params: Value) {
        self.send_when_ready(json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    /// Answers something the server asked.
    pub fn respond(&mut self, id: &Value, result: Result<Value, RpcError>) {
        let mut answer = json!({"jsonrpc": "2.0", "id": id});
        match result {
            Ok(result) => answer["result"] = result,
            Err(error) => {
                answer["error"] = json!({"code": error.code, "message": error.message});
            }
        }
        // Not held: a server may ask before it has been told that its
        // introduction was heard.
        self.send(&answer);
    }

    /// Calls a request off: the server is told, and whatever it
    /// answers is thrown away.
    pub fn cancel(&mut self, id: u64) {
        if !self.pending.remove(&id) {
            return;
        }
        let before = self.held.len();
        self.held.retain(|message| message["id"] != id);
        if self.held.len() == before {
            // It was sent; the server is told to stop.
            self.send_when_ready(json!({
                "jsonrpc": "2.0", "method": "$/cancelRequest", "params": {"id": id},
            }));
        }
    }

    /// What the server last complained of, a line each.
    #[must_use]
    pub fn complaints(&self) -> Vec<String> {
        self.complaints
            .lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .0
            .iter()
            .cloned()
            .collect()
    }

    /// Why a server that has gone went, as far as can be told: how it
    /// exited, and the last of what it complained of.
    fn why_it_went(&mut self) -> String {
        let mut why = String::from("the server exited");
        if let Some(child) = &mut self.child {
            // It has closed its output; give it a moment to go, and to
            // finish saying why.
            let deadline = Instant::now() + LAST_WORDS;
            let lines = self
                .complaints
                .lines
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let _ = self
                .complaints
                .finished
                .wait_timeout_while(lines, LAST_WORDS, |lines| !lines.1);
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        if let Some(code) = status.code() {
                            why = format!("the server exited with status {code}");
                        }
                        break;
                    }
                    Ok(None) if Instant::now() < deadline => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    _ => break,
                }
            }
        }
        let said = self.complaints();
        if !said.is_empty() {
            let last: Vec<&str> = said
                .iter()
                .rev()
                .take(5)
                .rev()
                .map(String::as_str)
                .collect();
            why = format!("{why}: {}", last.join("\n"));
        }
        why
    }

    /// Refuses everything not yet answered: the server will not.
    fn fail_pending(&mut self, events: &mut Vec<Event>, message: &str) {
        let mut ids: Vec<u64> = self.pending.drain().collect();
        ids.sort_unstable();
        events.extend(ids.into_iter().map(|id| Event::Response {
            id,
            result: Err(RpcError {
                code: SERVER_NOT_THERE,
                message: message.to_owned(),
            }),
        }));
    }

    /// Takes in what has arrived since the last time.
    pub fn poll(&mut self) -> Vec<Event> {
        let mut events: Vec<Event> = self
            .refused
            .drain(..)
            .map(|id| Event::Response {
                id,
                result: Err(RpcError {
                    code: SERVER_NOT_THERE,
                    message: "the server is not running".to_owned(),
                }),
            })
            .collect();
        let arrived: Vec<Incoming> = self
            .inbox
            .queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drain(..)
            .collect();
        for incoming in arrived {
            if !self.is_there() {
                // Whatever a server that has gone left behind.
                break;
            }
            match incoming {
                Incoming::Message(message) => self.take_in(message, &mut events),
                Incoming::Closed => {
                    let why = self.why_it_went();
                    self.state = State::Failed(why.clone());
                    self.outbox = None;
                    self.held.clear();
                    self.fail_pending(&mut events, &why);
                    events.push(Event::Exited { message: why });
                }
            }
        }
        events
    }

    fn take_in(&mut self, mut message: Value, events: &mut Vec<Event>) {
        if let Some(method) = message["method"].as_str().map(str::to_owned) {
            let params = message["params"].take();
            match message.get("id") {
                Some(id) if !id.is_null() => events.push(Event::Request {
                    id: id.clone(),
                    method,
                    params,
                }),
                _ => events.push(Event::Notification { method, params }),
            }
            return;
        }
        let Some(id) = message["id"].as_u64() else {
            return;
        };
        let result = match message.get("error") {
            Some(error) if !error.is_null() => Err(RpcError::read(error)),
            _ => Ok(message["result"].take()),
        };
        if id == self.introduction {
            match result {
                Ok(mut result) => {
                    self.capabilities = result["capabilities"].take();
                    self.state = State::Running;
                    self.send(&json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));
                    for held in std::mem::take(&mut self.held) {
                        self.send(&held);
                    }
                    events.push(Event::Ready);
                }
                Err(error) => {
                    let why = format!("the server would not start: {}", error.message);
                    self.state = State::Failed(why.clone());
                    self.held.clear();
                    self.fail_pending(events, &why);
                    events.push(Event::Exited { message: why });
                    self.let_go(Duration::ZERO);
                }
            }
        } else if self.pending.remove(&id) {
            events.push(Event::Response { id, result });
        }
        // Anything else is the answer to a request that was called off.
    }

    /// Waits until something has arrived or `timeout` has passed.
    /// Whether something has.
    pub fn wait(&self, timeout: Duration) -> bool {
        if !self.refused.is_empty() {
            return true;
        }
        let queue = self
            .inbox
            .queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (queue, _) = self
            .inbox
            .arrived
            .wait_timeout_while(queue, timeout, |queue| queue.is_empty())
            .unwrap_or_else(PoisonError::into_inner);
        !queue.is_empty()
    }

    /// Lets the server go: asks it to shut down, waits up to `patience`
    /// for it to say it has, tells it to exit, and then makes sure.
    /// What it had not answered is refused.
    pub fn shutdown(&mut self, patience: Duration) {
        if !self.is_there() {
            return;
        }
        if self.state == State::Running {
            let asked = self.take_id();
            self.send(
                &json!({"jsonrpc": "2.0", "id": asked, "method": "shutdown", "params": null}),
            );
            // Its answer is looked for where it arrives, so that
            // nothing else waiting there is taken out of turn.
            let queue = self
                .inbox
                .queue
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let _ = self
                .inbox
                .arrived
                .wait_timeout_while(queue, patience, |queue| {
                    !queue.iter().any(|incoming| match incoming {
                        Incoming::Message(message) => message["id"] == asked,
                        Incoming::Closed => true,
                    })
                });
        }
        self.state = State::Stopped;
        self.held.clear();
        self.refused.extend(self.pending.drain());
        self.refused.sort_unstable();
        self.let_go(patience);
    }

    /// Tells the server to exit, stops writing to it, and, if it is a
    /// program, sees that it has gone: by itself within `patience`, or
    /// not by itself.
    fn let_go(&mut self, patience: Duration) {
        self.send(&json!({"jsonrpc": "2.0", "method": "exit", "params": null}));
        // The thread that writes sends what it has, and then closes
        // the server's input.
        self.outbox = None;
        let Some(mut child) = self.child.take() else {
            return;
        };
        let deadline = Instant::now() + patience;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(2)),
                _ => break,
            }
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // A server is not left running because nobody said goodbye.
        self.shutdown(Duration::from_millis(100));
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// The two accounts available to the editor's provider client.
#[derive(Clone, Copy)]
pub enum Account {
    /// Personal Anthropic key.
    Anthropic,
    /// Personal OpenAI key.
    OpenAi,
}

/// Fixed editor services that share the language client's pipe lifecycle.
/// Unlike a language server supplied by a pack, an editor service cannot
/// name its own executable, add flags or choose a search path.
pub enum EditorService<'a> {
    /// The installed sibling helper, with the project as its working directory.
    Assistant(&'a Path),
    /// The pinned SDK runtime in the desktop installation.
    Copilot {
        /// Private session directory outside the repository.
        scratch: &'a Path,
        /// The signed-in user's home.
        home: &'a Path,
        /// Suppress automatic credential discovery when starting a new login.
        login: bool,
    },
    /// One account lookup. No key material in arguments or logs.
    Credential(Account),
    /// System HTTPS transport. Read the private request from stdin.
    Stream,
    /// Credential-free streaming to a fixed loopback path.
    LocalChat(std::num::NonZeroU16),
    /// Credential-free, read-only loopback model discovery.
    LocalModels(std::num::NonZeroU16),
}

/// The same destination for the consent screen and the transport.
#[must_use]
pub fn local_chat_url(port: std::num::NonZeroU16) -> String {
    format!("http://127.0.0.1:{port}/v1/chat/completions")
}

/// Run a Windows project task explicitly selected and approved by the user.
/// This entry point is only for the native shell. Agent checks always
/// use the fixed target runner with its own environment and limits.
///
/// # Errors
/// Fails if the command is empty or has more than one line, or when
/// creation of a pipe, suspended process or kill-on-close job fails.
#[cfg(windows)]
pub fn project_task(
    folder: &Path,
    command: &str,
) -> io::Result<(Child, std::os::windows::io::OwnedHandle, io::PipeReader)> {
    use std::os::windows::process::CommandExt as _;
    if command.trim().is_empty() || command.contains(['\0', '\r', '\n']) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected a single task command",
        ));
    }
    let (read, write) = io::pipe()?;
    let mut child = Command::new(system_dir()?.join("cmd.exe"))
        .args(["/d", "/s", "/c"])
        .raw_arg(format!("\"{command}\""))
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(write.try_clone()?)
        .stderr(write)
        .creation_flags(0x0800_0004)
        .spawn()?;
    match win_job::assign(&child) {
        Ok(job) => Ok((child, job, read)),
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(error)
        }
    }
}

#[cfg(windows)]
fn system_dir() -> io::Result<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    }
    let mut buffer = vec![0u16; 32768];
    // SAFETY: the writable buffer covers the exact length passed to Win32.
    let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if len == 0 || len >= buffer.len() {
        return Err(io::Error::last_os_error());
    }
    Ok(std::ffi::OsString::from_wide(&buffer[..len]).into())
}

fn transport() -> io::Result<Command> {
    #[cfg(windows)]
    let mut cmd = Command::new(system_dir()?.join("curl.exe"));
    #[cfg(unix)]
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.env_clear();
    #[cfg(windows)]
    if let Some(root) = system_dir()?.parent() {
        cmd.env("SystemRoot", root);
    }
    Ok(cmd)
}

fn service_command(service: EditorService<'_>) -> io::Result<Command> {
    let mut command = match service {
        EditorService::Assistant(folder) => {
            let mut cmd = Command::new(std::env::current_exe()?.with_file_name(if cfg!(windows) {
                "drift-chat.exe"
            } else {
                "drift-chat"
            }));
            cmd.current_dir(folder);
            cmd
        }
        EditorService::Copilot {
            scratch,
            home,
            login,
        } => {
            let helper = std::env::current_exe()?;
            #[cfg(target_os = "linux")]
            let runtime = helper.with_file_name("../libexec/drift/copilot-runtime");
            #[cfg(windows)]
            let runtime = helper.with_file_name("copilot-runtime.exe");
            #[cfg(not(any(windows, target_os = "linux")))]
            let runtime = helper.with_file_name("copilot-runtime");
            let mut cmd = Command::new(runtime);
            cmd.env_clear()
                .env("HOME", home)
                .env("COPILOT_TELEMETRY_DISABLED", "true")
                .current_dir(scratch)
                .args([
                    "--server",
                    "--stdio",
                    "--no-auto-update",
                    "--log-level",
                    "error",
                ]);
            if login {
                cmd.arg("--no-auto-login");
            }
            #[cfg(unix)]
            cmd.env("PATH", "/usr/bin:/bin");
            #[cfg(windows)]
            {
                cmd.env("USERPROFILE", home).env("PATH", system_dir()?);
                for key in ["SystemRoot", "APPDATA", "LOCALAPPDATA", "TEMP", "TMP"] {
                    if let Some(v) = std::env::var_os(key) {
                        cmd.env(key, v);
                    }
                }
            }
            // Preserve the credential store and managed-network settings, never
            // tokens, runtime overrides or project search paths.
            for key in [
                "DBUS_SESSION_BUS_ADDRESS",
                "XDG_RUNTIME_DIR",
                "HTTPS_PROXY",
                "HTTP_PROXY",
                "NO_PROXY",
                "https_proxy",
                "http_proxy",
                "no_proxy",
            ] {
                if let Some(v) = std::env::var_os(key) {
                    cmd.env(key, v);
                }
            }
            cmd
        }
        #[cfg(any(windows, target_os = "macos"))]
        EditorService::Credential(_) => return Err(io::ErrorKind::Unsupported.into()),
        #[cfg(not(any(windows, target_os = "macos")))]
        EditorService::Credential(account) => {
            let id = match account {
                Account::OpenAi => "openai",
                Account::Anthropic => "anthropic",
            };
            let mut cmd = Command::new("/usr/bin/secret-tool");
            cmd.args(["lookup", "application", "drift", "provider", id]);
            cmd
        }
        EditorService::LocalChat(port) | EditorService::LocalModels(port) => {
            let mut cmd = transport()?;
            cmd.args([
                "-q",
                "--silent",
                "--no-buffer",
                "--include",
                "--noproxy",
                "*",
                "--proto",
                "=http",
                "--max-redirs",
                "0",
                "--connect-timeout",
                "3",
            ]);
            if matches!(service, EditorService::LocalModels(_)) {
                cmd.args(["--max-time", "15", "--header", "Accept: application/json"])
                    .arg(format!("http://127.0.0.1:{port}/v1/models"));
            } else {
                cmd.args([
                    "--header",
                    "Content-Type: application/json",
                    "--header",
                    "Accept: text/event-stream",
                    "--data-binary",
                    "@-",
                ])
                .arg(local_chat_url(port));
            }
            cmd
        }
        EditorService::Stream => {
            let mut cmd = transport()?;
            cmd.args([
                "-q",
                "--silent",
                "--no-buffer",
                "--include",
                "--proto",
                "=https",
                "--connect-timeout",
                "15",
                "--config",
                "-",
            ]);
            cmd
        }
    };
    command.stderr(Stdio::null());
    Ok(command)
}

// Both the LSP and line-oriented services require paired pipes. Keep
// pipe setup, broken-pipe handling and failed-start cleanup in one place.
fn start_piped(command: &mut Command) -> io::Result<Child> {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, 0x08000000);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    if let (Some(stdin), Some(_)) = (&child.stdin, &child.stdout) {
        crate::pipe::quiet(stdin);
        return Ok(child);
    }
    let _ = child.kill();
    let _ = child.wait();
    Err(io::Error::other("the service has no pipes"))
}

impl EditorService<'_> {
    /// Start a built-in service. The caller must close input and reap the child.
    ///
    /// # Errors
    /// Returns the OS error when the service or pipes cannot be opened.
    pub fn spawn(self) -> io::Result<Child> {
        start_piped(&mut service_command(self)?)
    }
}

#[cfg(windows)]
mod win_job;

/// Run a trusted user-installed feature with a private control identity.
/// The executable is resolved before starting, without an implicit search
/// in the editor's current project. Dropping the job stops its descendants.
///
/// # Errors
/// Returns an error for a missing program, invalid paths, or failed isolation.
#[cfg(windows)]
pub fn start_feature(
    folder: &Path,
    run: &[String],
    pipe: &str,
    token: &str,
) -> io::Result<(Child, std::os::windows::io::OwnedHandle)> {
    use std::os::windows::process::CommandExt as _;
    let Some((exe, args)) = run.split_first() else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    let name = Path::new(exe);
    if !folder.is_absolute()
        || exe.is_empty()
        || !pipe.starts_with(r"\\.\pipe\drift-")
        || token.is_empty()
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let path = if name.is_absolute() {
        name.to_owned()
    } else if name.components().count() > 1 {
        let root = folder.canonicalize()?;
        let resolved = root.join(name).canonicalize()?;
        if !resolved.starts_with(&root) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        resolved
    } else {
        let name = if name.extension().is_some() {
            name.to_owned()
        } else {
            name.with_extension("exe")
        };
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join(&name))
            .find(|p| p.is_file())
            .ok_or(io::ErrorKind::NotFound)?
    };
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        return Err(io::Error::other(
            "Use an executable, or name a script interpreter explicitly.",
        ));
    }
    let mut child = Command::new(path)
        .args(args)
        .current_dir(folder)
        .env("DRIFT_SOCKET", pipe)
        .env("DRIFT_TOKEN", token)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .creation_flags(0x0800_0004) // CREATE_NO_WINDOW | CREATE_SUSPENDED
        .spawn()?;
    match win_job::assign(&child) {
        Ok(job) => Ok((child, job)),
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(error)
        }
    }
}

/// Run one user-selected verification target in the disposable candidate.
/// Project recipes are executable code. The caller must obtain approval.
///
/// # Errors
/// Missing tools, failed process management, cancellation or timeout.
pub fn verify_target(
    folder: &Path,
    home: &Path,
    target: &str,
    stop: impl Fn() -> bool,
) -> io::Result<(bool, String)> {
    if !matches!(target, "test" | "lint" | "build") || stop() || !folder.join("Makefile").is_file()
    {
        return Err(io::Error::other("unavailable task"));
    }
    #[cfg(unix)]
    let mut command = {
        use std::os::unix::process::CommandExt as _;
        let mut cmd = Command::new("/usr/bin/make");
        cmd.env_clear()
            .env(
                "PATH",
                "/usr/bin:/bin:/usr/sbin:/sbin:/usr/local/bin:/opt/homebrew/bin",
            )
            .process_group(0);
        cmd
    };
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt as _;
        let (exe, paths) = win_job::programs(folder)?;
        let system = system_dir()?;
        let mut cmd = Command::new(exe);
        cmd.env_clear()
            .env("PATH", paths)
            .env("TEMP", home)
            .env("TMP", home)
            .env("USERPROFILE", home)
            .env(
                "SystemRoot",
                system.parent().ok_or(io::ErrorKind::NotFound)?,
            )
            .env("COMSPEC", system.join("cmd.exe"))
            .creation_flags(0x0800_0004); // CREATE_NO_WINDOW | CREATE_SUSPENDED
        cmd
    };
    let mut child = command
        .current_dir(folder)
        .args(["-f", "Makefile", target])
        .env("HOME", home)
        .env("TMPDIR", home)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    #[cfg(windows)]
    let _job = match win_job::assign(&child) {
        Ok(job) => job,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    fn drain(mut pipe: impl Read + Send + 'static) -> mpsc::Receiver<Vec<u8>> {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut buffer = [0; 4096];
            let mut output = Vec::new();
            while let Ok(n) = pipe.read(&mut buffer) {
                if n == 0 {
                    break;
                }
                output.extend_from_slice(&buffer[..n]);
                if output.len() > 8192 {
                    output.drain(..output.len() - 8192);
                }
            }
            let _ = tx.send(output);
        });
        rx
    }
    let stdout = drain(child.stdout.take().expect("piped"));
    let stderr = drain(child.stderr.take().expect("piped"));
    let start = Instant::now();
    let success = loop {
        if let Some(status) = child.try_wait()? {
            break status.success();
        }
        if stop() || start.elapsed() >= Duration::from_secs(120) {
            #[cfg(unix)]
            let _ = Command::new("/bin/kill")
                .args(["-KILL", "--", &format!("-{}", child.id())])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other("task stopped"));
        }
        thread::sleep(Duration::from_millis(40));
    };
    let mut log = String::new();
    for pipe in [stdout, stderr] {
        let bytes = pipe
            .recv_timeout(Duration::from_secs(1))
            .map_err(|_| io::Error::other("task still running"))?;
        log.extend(
            String::from_utf8_lossy(&bytes)
                .chars()
                .filter(|c| !c.is_control() || *c == '\n' || *c == '\t'),
        );
        log.push('\n');
    }
    Ok((success, log))
}

#[cfg(test)]
mod service_policy {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn windows_task_runs_only_fixed_targets_in_the_disposable_copy() {
        let root = std::env::temp_dir().join(format!("drift-make-test-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("Makefile"), "test:\n\t@echo Verified\n").unwrap();
        let result = verify_target(&root, &root, "test", || false);
        assert!(verify_target(&root, &root, "test & x", || false).is_err());
        assert!(verify_target(&root, &root, "test", || true).is_err());
        std::fs::remove_dir_all(root).unwrap();
        assert!(result.is_ok_and(|(ok, text)| ok && text.contains("Verified")));
    }

    #[test]
    fn active_chat_is_timed_by_the_stream_reader() {
        let port = std::num::NonZeroU16::new(1234).unwrap();
        for service in [EditorService::LocalChat(port), EditorService::Stream] {
            let curl = service_command(service).unwrap();
            assert!(curl.get_args().any(|arg| arg == "--connect-timeout"));
            assert!(!curl.get_args().any(|arg| arg == "--max-time"));
        }
        let catalog = service_command(EditorService::LocalModels(port)).unwrap();
        assert!(catalog.get_args().any(|arg| arg == "--max-time"));
    }

    #[test]
    fn local_services_use_fixed_programs_and_private_pipes() {
        let curl = service_command(EditorService::Stream).unwrap();
        #[cfg(windows)]
        assert_eq!(curl.get_program(), system_dir().unwrap().join("curl.exe"));
        #[cfg(unix)]
        assert_eq!(curl.get_program(), "/usr/bin/curl");
        assert_eq!(curl.get_args().next().unwrap(), "-q");
        assert!(curl.get_args().any(|arg| arg == "=https"));
        assert!(!curl.get_args().any(|arg| arg == "--location"));
        #[cfg(any(windows, target_os = "macos"))]
        assert!(service_command(EditorService::Credential(Account::OpenAi)).is_err());
        #[cfg(not(any(windows, target_os = "macos")))]
        let lookup = service_command(EditorService::Credential(Account::OpenAi)).unwrap();
        #[cfg(not(any(windows, target_os = "macos")))]
        assert!(Path::new(lookup.get_program()).is_absolute());
        #[cfg(not(any(windows, target_os = "macos")))]
        assert!(lookup.get_args().any(|arg| arg == "openai"));
        let helper = service_command(EditorService::Assistant(Path::new("/tmp/sample"))).unwrap();
        assert_eq!(
            helper.get_program(),
            std::env::current_exe()
                .unwrap()
                .with_file_name(if cfg!(windows) {
                    "drift-chat.exe"
                } else {
                    "drift-chat"
                })
        );
        assert_eq!(helper.get_current_dir(), Some(Path::new("/tmp/sample")));
        assert_eq!(helper.get_args().count(), 0);
    }
}
