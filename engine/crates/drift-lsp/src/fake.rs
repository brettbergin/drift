//! A scripted server: a stand-in for a language server, for tests.
//!
//! It answers what its script says to answer, says what its script
//! says to say, and writes down everything it is sent. A script is
//! JSON:
//!
//! ```json
//! {
//!   "capabilities": {"hoverProvider": true},
//!   "log": "/tmp/what-it-was-sent.jsonl",
//!   "replies": {
//!     "textDocument/hover": {"result": {"contents": "a thing"}},
//!     "textDocument/rename": {"error": {"code": -32602, "message": "no"}},
//!     "x/count": [{"result": 1}, {"result": 2}]
//!   },
//!   "after": {
//!     "textDocument/didOpen": [
//!       {"notify": "textDocument/publishDiagnostics",
//!        "params": {"uri": "$uri", "diagnostics": []}}
//!     ]
//!   }
//! }
//! ```
//!
//! - `capabilities` is what it says it can do when it is introduced
//!   to. It answers `initialize` and `shutdown` without being told how.
//! - `replies` says how to answer each kind of request: with a
//!   `result` or an `error`; after `delay_ms`; not at all (`silent`);
//!   or by dying (`exit`, with the status to die with). A list of
//!   answers is given in order, and the last one again after that. A
//!   request that is not named is refused, as a server refuses what it
//!   does not know.
//! - `after` says what to send, each time a kind of message has been
//!   dealt with: a notification (`notify`) or a request of its own
//!   (`request`); or to die there (`exit`, with the status to die
//!   with), having sent what comes before.
//! - In an answer or in what it sends, `$uri` stands for the document
//!   the message it is answering was about, `$root` for the folder it
//!   was introduced to, and a string that is just `$version` for that
//!   document's version, as a number.
//! - `log`, if given, is a file to which every message it receives is
//!   added, a line of JSON each.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use crate::framing::{read_message, write_message};

/// What the server was last told of that its script can refer to.
#[derive(Default)]
struct Known {
    /// The folder it was introduced to.
    root: Value,
    /// The document the message being answered is about.
    uri: Value,
    /// That document's version.
    version: Value,
}

impl Known {
    /// Takes in what `message` says of a document.
    fn learn(&mut self, message: &Value) {
        let params = &message["params"];
        if message["method"] == "initialize" {
            self.root = params["rootUri"].clone();
        }
        let about = [
            &params["textDocument"]["uri"],
            &params["item"]["uri"],
            &params["uri"],
        ];
        self.uri = about
            .into_iter()
            .find(|uri| uri.is_string())
            .cloned()
            .unwrap_or(Value::Null);
        self.version = params["textDocument"]["version"].clone();
    }

    /// `value` with what the script left to be filled in, filled in.
    fn filled(&self, value: &Value) -> Value {
        match value {
            Value::String(text) if text == "$version" => self.version.clone(),
            Value::String(text) => {
                let mut text = text.clone();
                if let Some(uri) = self.uri.as_str() {
                    text = text.replace("$uri", uri);
                }
                if let Some(root) = self.root.as_str() {
                    text = text.replace("$root", root);
                }
                Value::String(text)
            }
            Value::Array(items) => {
                Value::Array(items.iter().map(|item| self.filled(item)).collect())
            }
            Value::Object(fields) => Value::Object(
                fields
                    .iter()
                    .map(|(name, field)| {
                        let name = match self.filled(&Value::String(name.clone())) {
                            Value::String(filled) => filled,
                            _ => name.clone(),
                        };
                        (name, self.filled(field))
                    })
                    .collect(),
            ),
            other => other.clone(),
        }
    }
}

/// Why serving stopped.
enum Stopped {
    /// It was told to exit, or its input ended.
    Done,
    /// Its script said to die with this status.
    Died(u8),
}

fn serve_until(
    mut input: impl BufRead,
    mut output: impl Write,
    script: &Value,
) -> io::Result<Stopped> {
    let mut log = match script["log"].as_str() {
        Some(path) => Some(OpenOptions::new().create(true).append(true).open(path)?),
        None => None,
    };
    let mut known = Known::default();
    // How many times each kind of request has been answered, for a
    // list of answers.
    let mut asked: HashMap<String, usize> = HashMap::new();
    // What it asks has numbers of its own, well away from the client's.
    let mut next_request = 1000_u64;

    while let Some(message) = read_message(&mut input)? {
        if let Some(log) = &mut log {
            // Several module servers can append to one log concurrently.
            // Render the entire line before writing it to the shared file.
            log.write_all(format!("{message}\n").as_bytes())?;
            log.flush()?;
        }
        let Some(method) = message["method"].as_str() else {
            // An answer to something it asked: written down, and that
            // is all.
            continue;
        };
        if method == "exit" {
            return Ok(Stopped::Done);
        }
        known.learn(&message);

        if let Some(id) = message.get("id") {
            let scripted = &script["replies"][method];
            let reply = match scripted {
                Value::Array(replies) if !replies.is_empty() => {
                    let count = asked.entry(method.to_owned()).or_insert(0);
                    let reply = &replies[(*count).min(replies.len() - 1)];
                    *count += 1;
                    reply.clone()
                }
                Value::Object(_) => scripted.clone(),
                _ => match method {
                    "initialize" => json!({"result": {
                        "capabilities": script.get("capabilities").cloned().unwrap_or_else(|| json!({})),
                        "serverInfo": {"name": "drift-fake-lsp"},
                    }}),
                    "shutdown" => json!({"result": null}),
                    _ => json!({"error": {
                        "code": -32601,
                        "message": format!("the script has no answer for {method}"),
                    }}),
                },
            };
            if let Some(status) = reply["exit"].as_u64() {
                return Ok(Stopped::Died(u8::try_from(status).unwrap_or(1)));
            }
            if let Some(delay) = reply["delay_ms"].as_u64() {
                thread::sleep(Duration::from_millis(delay));
            }
            if reply["silent"] != true {
                let mut answer = json!({"jsonrpc": "2.0", "id": id});
                if let Some(error) = reply.get("error") {
                    answer["error"] = known.filled(error);
                } else {
                    answer["result"] = known.filled(&reply["result"]);
                }
                write_message(&mut output, &answer)?;
            }
        }

        for say in script["after"][method].as_array().into_iter().flatten() {
            if let Some(status) = say["exit"].as_u64() {
                return Ok(Stopped::Died(u8::try_from(status).unwrap_or(1)));
            }
            let params = known.filled(&say["params"]);
            if let Some(notify) = say["notify"].as_str() {
                write_message(
                    &mut output,
                    &json!({"jsonrpc": "2.0", "method": notify, "params": params}),
                )?;
            } else if let Some(request) = say["request"].as_str() {
                write_message(
                    &mut output,
                    &json!({"jsonrpc": "2.0", "id": next_request, "method": request, "params": params}),
                )?;
                next_request += 1;
            }
        }
    }
    Ok(Stopped::Done)
}

/// Serves `input` as its script says, writing to `output`, until it is
/// told to exit, its script says to die, or `input` ends.
///
/// # Errors
/// Whatever reading `input` or writing `output` fails with.
pub fn serve(input: impl BufRead, output: impl Write, script: &Value) -> io::Result<()> {
    serve_until(input, output, script).map(|_| ())
}

/// The scripted server as a program: its script is the file named by
/// its first argument, and it serves its standard input and output.
pub fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: drift-fake-lsp <script.json>");
        return ExitCode::from(2);
    };
    let script: Value = match fs::read_to_string(&path)
        .map_err(|error| error.to_string())
        .and_then(|text| serde_json::from_str(&text).map_err(|error| error.to_string()))
    {
        Ok(script) => script,
        Err(error) => {
            eprintln!("drift-fake-lsp: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    // Something for whoever reads its complaints to read.
    if let Some(says) = script["stderr"].as_str() {
        eprintln!("{says}");
    }
    let input = BufReader::new(io::stdin().lock());
    match serve_until(input, io::stdout().lock(), &script) {
        Ok(Stopped::Done) => ExitCode::SUCCESS,
        Ok(Stopped::Died(status)) => ExitCode::from(status),
        Err(error) => {
            eprintln!("drift-fake-lsp: {error}");
            ExitCode::FAILURE
        }
    }
}
