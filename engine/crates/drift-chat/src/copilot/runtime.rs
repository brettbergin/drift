//! One SDK v2 process per operation. The same length-prefixed JSON-RPC
//! transport as a language server, with no reverse requests or tools.
use crate::Failure;
use drift_gate::seal::Private;
use drift_lsp::{
    client::EditorService,
    framing::{Frame, read_frame, write_message},
};
use serde_json::{Value, json};
use std::{
    io::{BufReader, Read},
    path::{Path, PathBuf},
    process::Child,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

pub(super) struct Runtime<'a> {
    child: Child,
    messages: Receiver<Value>,
    scratch: Private,
    pub(super) selection: PathBuf,
    cancel: &'a AtomicBool,
    id: u32,
}

impl Drop for Runtime<'_> {
    fn drop(&mut self) {
        // Closing the connection abandons any SDK-owned sign-in, including
        // its loopback listener. Never leave a helper waiting on a browser.
        drop(self.child.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl<'a> Runtime<'a> {
    pub(super) fn start(login: bool, cancel: &'a AtomicBool) -> Result<Self, Failure> {
        if cancel.load(Ordering::Acquire) {
            return Err(Failure::Cancelled);
        }
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or(Failure::Auth)?;
        let scratch = Private::new().map_err(|_| Failure::CopilotSdkLoad)?;
        let mut child = EditorService::Copilot {
            home: &home,
            scratch: scratch.root(),
            login,
        }
        .spawn()
        .map_err(|_| Failure::CopilotSdkMissing)?;
        let mut input = BufReader::new(child.stdout.take().expect("pipe"));
        let (tx, messages) = mpsc::sync_channel(4);
        thread::spawn(move || {
            let mut input = input.by_ref().take(32 * 1024 * 1024);
            while let Ok(Some(Frame::Message(value))) = read_frame(&mut input) {
                if tx.send(value).is_err() {
                    break;
                }
            }
        });
        let mut sdk = Self {
            child,
            messages,
            scratch,
            cancel,
            id: 0,
            selection: home.join(".local/share/drift/copilot-account"),
        };
        let hello = sdk.call("connect", json!({})).map_err(|err| match err {
            Failure::Interrupted => Failure::CopilotSdkLoad,
            other => other,
        })?;
        if hello["ok"] != true || hello["protocolVersion"] != 4 || hello["version"] != "1.0.129" {
            return Err(Failure::CopilotSdkLoad);
        }
        Ok(sdk)
    }

    pub(super) fn dir(&self) -> &Path {
        self.scratch.root()
    }

    fn request(&mut self, method: &str, params: Value) -> Result<(), Failure> {
        self.id += 1;
        write_message(
            self.child.stdin.as_mut().expect("pipe"),
            &json!({
                "jsonrpc":"2.0","id":self.id,"method":method,"params":params
            }),
        )
        .map_err(|_| Failure::Interrupted)
    }

    pub(super) fn call(&mut self, method: &str, params: Value) -> Result<Value, Failure> {
        self.listen(method, params, |_| Ok(()))
    }

    pub(super) fn listen(
        &mut self,
        method: &str,
        params: Value,
        mut event: impl FnMut(&Value) -> Result<(), Failure>,
    ) -> Result<Value, Failure> {
        let browser = method == "account.authenticate.advance";
        let end = Instant::now() + Duration::from_secs(if browser { 300 } else { 1800 });
        let mut idle = Instant::now();
        if self.cancel.load(Ordering::Acquire) {
            return Err(Failure::Cancelled);
        }
        self.request(method, params)?;
        loop {
            if self.cancel.load(Ordering::Acquire) {
                return Err(Failure::Cancelled);
            }
            if Instant::now() >= end {
                return Err(if browser {
                    Failure::CopilotLogin
                } else {
                    Failure::TimeLimit
                });
            }
            if !browser && idle.elapsed() > Duration::from_secs(120) {
                return Err(Failure::Idle);
            }
            let mut msg = match self.messages.recv_timeout(Duration::from_millis(25)) {
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Err(Failure::Interrupted),
                Ok(m) => m,
            };
            if msg.get("method").is_some() {
                // Fail closed on any SDK request for a tool, permission or input.
                if msg.get("id").is_some() {
                    return Err(Failure::Unsupported);
                }
                if msg["method"] == "session.event" {
                    event(&msg["params"])?;
                    idle = Instant::now();
                }
                continue;
            }
            if msg["id"] != self.id {
                return Err(Failure::Interrupted);
            }
            if let Some(error) = msg.get("error") {
                return Err(classify(error));
            }
            return msg
                .get_mut("result")
                .map(Value::take)
                .ok_or(Failure::Interrupted);
        }
    }
}

// Classify locally. Never return the SDK's error, which may contain account data.
pub(super) fn classify(error: &Value) -> Failure {
    let message = error.to_string().to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| message.contains(w));
    if has(&["429", "rate limit", "quota"]) {
        Failure::Rate
    } else if has(&[
        "401",
        "403",
        "authenticat",
        "sign in",
        "forbidden",
        "unauthorized",
    ]) {
        Failure::Auth
    } else if has(&[
        "network",
        "connect",
        "econn",
        "enotfound",
        "timeout",
        "timed out",
        "proxy",
        "certificate",
        "fetch failed",
    ]) {
        Failure::Offline
    } else {
        Failure::Interrupted
    }
}
