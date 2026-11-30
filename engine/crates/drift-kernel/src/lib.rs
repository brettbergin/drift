//! The drift engine kernel: what the shell talks to and what every feature
//! builds on.
//!
//! - An [`Engine`] owns the open documents.
//! - Everything the shell asks of it is a **named command** with JSON
//!   arguments and a JSON result ([`Engine::run`]). Menus, keys, the
//!   palette, and tests all go through the same names, and a feature adds
//!   to the engine by registering more of them ([`Engine::register`]).
//! - Drawing is the one thing too frequent for that: [`Engine::viewport`]
//!   hands back the visible lines with their carets and selections as
//!   plain data.
//!
//! Positions cross this boundary as a line and a UTF-16 column, or as a
//! UTF-16 offset into the whole text, because that is what AppKit counts
//! in. Inside, everything is bytes.

mod commands;
mod document;
mod viewport;

use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};

use document::Document;
pub use viewport::{LineCaret, LineSpan, MAX_LINE_BYTES, ViewLine, Viewport};

/// The engine's version as `MAJOR.MINOR.PATCH`.
///
/// It is the Cargo workspace version, which `Scripts/bundle.sh` also stamps
/// into the app bundle.
#[must_use]
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// The version of the C ABI between the engine and the Swift shell.
///
/// Bump it on any change to `Sources/CDrift/drift.h` that an older shell
/// could not call safely. The shell refuses to start on a mismatch.
///
/// 2: the engine object, `drift_send`, and `drift_viewport`.
pub const ABI_VERSION: u32 = 2;

/// Why a command did not run.
#[derive(Debug)]
pub struct CommandError {
    /// A stable word the shell can switch on: `unknown_command`,
    /// `bad_arguments`, `no_such_document`, `no_path`, `io`, `bad_request`.
    pub code: &'static str,
    /// For a person.
    pub message: String,
}

impl CommandError {
    /// An error with a code and a message.
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// A command: its name, what the palette calls it, and what it does.
#[derive(Clone, Copy)]
pub struct CommandSpec {
    /// Dotted and lower case: `edit.insert`.
    pub name: &'static str,
    /// What a person reads.
    pub title: &'static str,
    /// Runs it with JSON arguments.
    pub run: fn(&mut Engine, Value) -> Result<Value, CommandError>,
}

/// The engine: open documents and the commands that act on them.
///
/// Not thread-safe. The shell calls it from one thread.
pub struct Engine {
    documents: HashMap<u64, Document>,
    last_id: u64,
    commands: BTreeMap<&'static str, CommandSpec>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// An engine with the built-in commands and no documents.
    #[must_use]
    pub fn new() -> Self {
        let mut engine = Self {
            documents: HashMap::new(),
            last_id: 0,
            commands: BTreeMap::new(),
        };
        for command in commands::BUILT_IN {
            engine.register(*command);
        }
        engine
    }

    /// Adds a command, replacing any with the same name.
    pub fn register(&mut self, command: CommandSpec) {
        self.commands.insert(command.name, command);
    }

    /// Every command, in order of name.
    pub fn commands(&self) -> impl Iterator<Item = &CommandSpec> {
        self.commands.values()
    }

    /// Runs the command called `name`.
    pub fn run(&mut self, name: &str, args: Value) -> Result<Value, CommandError> {
        let Some(command) = self.commands.get(name).copied() else {
            return Err(CommandError::new(
                "unknown_command",
                format!("there is no command named {name:?}"),
            ));
        };
        (command.run)(self, args)
    }

    /// Runs a request of the form `{"cmd": name, "args": {...}}` and
    /// answers `{"ok": true, "result": ...}` or
    /// `{"ok": false, "error": {"code": ..., "message": ...}}`. Never
    /// fails: a request that cannot be read is answered with an error.
    pub fn run_json(&mut self, request: &str) -> String {
        let outcome = match serde_json::from_str::<Value>(request) {
            Ok(Value::Object(mut fields)) => match fields.remove("cmd") {
                Some(Value::String(name)) => {
                    self.run(&name, fields.remove("args").unwrap_or(Value::Null))
                }
                _ => Err(CommandError::new(
                    "bad_request",
                    "a request needs a \"cmd\" naming the command",
                )),
            },
            Ok(_) => Err(CommandError::new(
                "bad_request",
                "a request is a JSON object",
            )),
            Err(error) => Err(CommandError::new("bad_request", error.to_string())),
        };
        match outcome {
            Ok(result) => json!({"ok": true, "result": result}),
            Err(error) => {
                json!({"ok": false, "error": {"code": error.code, "message": error.message}})
            }
        }
        .to_string()
    }

    /// `count` lines of document `doc` from `first_line`, ready to draw.
    /// None if there is no such document.
    #[must_use]
    pub fn viewport(&self, doc: u64, first_line: u64, count: u32) -> Option<Viewport> {
        let mut viewport = Viewport::default();
        self.fill_viewport(doc, first_line, count, &mut viewport)
            .then_some(viewport)
    }

    /// As [`Engine::viewport`], into a viewport whose storage is reused.
    /// False if there is no such document.
    pub fn fill_viewport(
        &self,
        doc: u64,
        first_line: u64,
        count: u32,
        viewport: &mut Viewport,
    ) -> bool {
        match self.documents.get(&doc) {
            Some(document) => {
                viewport.fill(&document.buffer, first_line, count);
                true
            }
            None => false,
        }
    }

    fn next_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    fn document_mut(&mut self, id: u64) -> Result<&mut Document, CommandError> {
        self.documents.get_mut(&id).ok_or_else(|| {
            CommandError::new(
                "no_such_document",
                format!("there is no open document {id}"),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_the_workspace_version() {
        assert_eq!(version(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn version_is_three_numeric_parts() {
        let parts: Vec<&str> = version().split('.').collect();
        assert_eq!(
            parts.len(),
            3,
            "expected MAJOR.MINOR.PATCH, got {:?}",
            version()
        );
        for part in parts {
            assert!(
                !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()),
                "non-numeric part {part:?} in {:?}",
                version()
            );
        }
    }
}
