//! The control channel's words (docs/extending.md): how a program outside
//! drift drives a running drift, and adds to it. A port of the Mac's
//! `Control` and `ControlAccess` (DriftCore).
//!
//! A program connects to drift's socket and sends requests, a JSON object
//! to a line: `{"id": 1, "cmd": "doc.new", "args": {}}`. Each is answered
//! on its own line with the id it came with: `{"id": 1, "ok": true,
//! "result": ...}`, or `"ok": false` and an `"error"` with a code and a
//! message. An event is a line with an `"event"` and no id.

use std::collections::BTreeSet;
#[cfg(unix)]
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

/// Why a request was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// A word a program can act on: `bad_request`, `no_such_panel`...
    pub code: String,
    /// What is wrong, for a person.
    pub message: String,
}

impl Failure {
    /// A refusal with `code` and `message`.
    #[must_use]
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            message: message.into(),
        }
    }

    /// `bad_arguments`: what a command was given is not what it takes.
    #[must_use]
    pub fn wrong(message: impl Into<String>) -> Self {
        Self::new("bad_arguments", message)
    }
}

/// A request, read from a line.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    /// Whatever the program sent to know the answer by.
    pub id: Value,
    /// The command.
    pub cmd: String,
    /// Its arguments: always an object.
    pub args: Value,
}

/// What happens in the windows that a program can ask to be told of
/// (`events.subscribe`).
pub const HAPPENINGS: [&str; 4] = ["caret.moved", "doc.closed", "doc.opened", "doc.saved"];

/// How long the caret is still, in milliseconds, before where it came to
/// rest is said: it is said where it stops, not on its way.
pub const CARET_QUIET_MS: u64 = 200;

/// How long `app.run` waits on a feature to say its command is done,
/// unless the call says (`"timeout"`), in seconds.
pub const RUN_PATIENCE: f64 = 30.0;

/// What a program started by drift, or by the user, finds its token in.
pub const TOKEN_VARIABLE: &str = "DRIFT_TOKEN";

/// What names the socket outright, for drift and whatever talks to it.
pub const SOCKET_VARIABLE: &str = "DRIFT_SOCKET";

/// Reads a line as a request, or says why it is not one: the id it came
/// with, if that could be read, and what is wrong.
///
/// # Errors
///
/// `bad_request` for a line that is not a JSON object naming a command,
/// or whose `args` are not an object.
pub fn request(line: &[u8]) -> Result<Request, (Value, Failure)> {
    let read: Value = match serde_json::from_slice(line) {
        Ok(read @ Value::Object(_)) => read,
        _ => {
            return Err((
                Value::Null,
                Failure::new("bad_request", "a request is a JSON object on one line"),
            ));
        }
    };
    let id = read.get("id").cloned().unwrap_or(Value::Null);
    let Some(cmd) = read
        .get("cmd")
        .and_then(Value::as_str)
        .filter(|cmd| !cmd.is_empty())
    else {
        return Err((
            id,
            Failure::new("bad_request", "a request names a command: \"cmd\""),
        ));
    };
    let args = read.get("args").cloned().unwrap_or_else(|| json!({}));
    if !args.is_object() {
        return Err((
            id,
            Failure::new("bad_request", "a command's \"args\" are a JSON object"),
        ));
    }
    Ok(Request {
        id,
        cmd: cmd.to_owned(),
        args,
    })
}

/// The line that answers request `id` with `result`.
#[must_use]
pub fn answer(id: &Value, result: Value) -> String {
    json!({ "id": id, "ok": true, "result": result }).to_string()
}

/// The line that refuses request `id`.
#[must_use]
pub fn refusal(id: &Value, why: &Failure) -> String {
    json!({
        "id": id,
        "ok": false,
        "error": { "code": why.code, "message": why.message },
    })
    .to_string()
}

/// The line that tells a program of `event`, with what `about` says.
#[must_use]
pub fn event(event: &str, about: Map<String, Value>) -> String {
    let mut about = about;
    about.insert("event".to_owned(), json!(event));
    Value::Object(about).to_string()
}

/// Where drift's socket is: where `DRIFT_SOCKET` says; else beside the
/// session when `DRIFT_SESSION_FILE` keeps it somewhere of its own (as a
/// test run does), so that the usual socket is left to the usual drift;
/// else `$XDG_RUNTIME_DIR/drift/ctl.sock`, the user's own folder for such
/// things; else drift's state folder (`~/.local/state/drift/ctl.sock`).
#[must_use]
pub fn socket_path(env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |name: &str| env(name).filter(|value| !value.is_empty());
    if let Some(path) = set(SOCKET_VARIABLE) {
        return Some(PathBuf::from(path));
    }
    if let Some(file) = set("DRIFT_SESSION_FILE") {
        return Path::new(&file).parent().map(|dir| dir.join("ctl.sock"));
    }
    if let Some(runtime) = set("XDG_RUNTIME_DIR") {
        return Some(Path::new(&runtime).join("drift/ctl.sock"));
    }
    crate::places::state_dir(env).map(|dir| dir.join("ctl.sock"))
}

/// Where the user's own token is kept: beside the socket, `ctl.token`.
#[must_use]
pub fn token_path(socket: &Path) -> PathBuf {
    socket.with_extension("token")
}

/// A token nobody could guess: 48 letters and digits, from the system's
/// source of randomness.
#[must_use]
pub fn new_token() -> String {
    const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut bytes = [0u8; 48];
    #[cfg(windows)]
    let read = {
        #[link(name = "bcrypt")]
        unsafe extern "system" {
            fn BCryptGenRandom(
                algorithm: *mut std::ffi::c_void,
                data: *mut u8,
                size: u32,
                flags: u32,
            ) -> i32;
        }
        // SAFETY: system-preferred RNG takes no provider and fills this
        // entire writable byte array for the duration of the call.
        let status = unsafe { BCryptGenRandom(std::ptr::null_mut(), bytes.as_mut_ptr(), 48, 2) };
        if status == 0 { Ok(()) } else { Err(status) }
    };
    #[cfg(not(windows))]
    let read = std::fs::File::open("/dev/urandom")
        .and_then(|mut random| std::io::Read::read_exact(&mut random, &mut bytes));
    if read.is_err() {
        // No randomness to be had: what the hasher's keys are seeded with.
        use std::hash::{BuildHasher, Hasher};
        for chunk in bytes.chunks_mut(8) {
            let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
            hasher.write_u128(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |since| since.as_nanos()),
            );
            for (byte, from) in chunk.iter_mut().zip(hasher.finish().to_le_bytes()) {
                *byte = from;
            }
        }
    }
    bytes
        .iter()
        .map(|byte| char::from(LETTERS[usize::from(*byte) % LETTERS.len()]))
        .collect()
}

/// The token a program is to give: the one it was started with, or the
/// user's, from beside the socket. `None` if there is neither.
#[must_use]
pub fn token(socket: &Path, env: impl Fn(&str) -> Option<String>) -> Option<String> {
    if let Some(given) = env(TOKEN_VARIABLE).filter(|given| !given.is_empty()) {
        return Some(given);
    }
    let kept = std::fs::read_to_string(token_path(socket)).ok()?;
    let token = kept.trim();
    (!token.is_empty()).then(|| token.to_owned())
}

/// Writes the user's token beside the socket, where only the user can
/// read it: made closed, not made and then closed.
///
/// # Errors
///
/// What the system said when the file could not be written.
#[cfg(unix)]
pub fn keep_token(token: &str, socket: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = token_path(socket);
    let _ = std::fs::remove_file(&path);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    file.write_all(format!("{token}\n").as_bytes())
}

/// The lines that have come down a connection: bytes go in as they are
/// read, and whole lines come out.
#[derive(Debug, Default)]
pub struct Lines {
    pending: Vec<u8>,
}

impl Lines {
    /// The longest line that is taken. One longer is not a request: it is
    /// a mistake, or mischief.
    pub const LONGEST: usize = 16 * 1024 * 1024;

    /// Takes in `bytes` and gives the lines they complete, without their
    /// line feeds; empty lines are nothing. `None` if a line has grown
    /// longer than any may.
    pub fn take(&mut self, bytes: &[u8]) -> Option<Vec<Vec<u8>>> {
        self.pending.extend_from_slice(bytes);
        let mut lines = Vec::new();
        let mut start = 0;
        while let Some(end) = self.pending[start..].iter().position(|byte| *byte == b'\n') {
            let line = &self.pending[start..start + end];
            if !line.is_empty() {
                lines.push(line.to_vec());
            }
            start += end + 1;
        }
        self.pending.drain(..start);
        (self.pending.len() <= Self::LONGEST).then_some(lines)
    }
}

/// Something a feature may be allowed to do through drift.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Permission {
    /// Ask what drift holds: documents, cursors, folders, searches, what
    /// git and the language servers say.
    Read,
    /// Change open documents, their cursors, and what is picked out in
    /// them.
    Edit,
    /// Read and write files and folders: open, save, replace in files.
    Files,
    /// Change a repository: stage, commit, switch, push, discard.
    Git,
    /// Have programs run: the menus' commands, language servers, and
    /// where they are looked for.
    Run,
}

impl Permission {
    /// Every one, in the order they are listed.
    pub const ALL: [Self; 5] = [Self::Read, Self::Edit, Self::Files, Self::Git, Self::Run];

    /// Its word.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Edit => "edit",
            Self::Files => "files",
            Self::Git => "git",
            Self::Run => "run",
        }
    }

    /// The permission `word` is, if it is one.
    #[must_use]
    pub fn named(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|each| each.word() == word)
    }

    /// Every one, as words.
    fn words() -> String {
        Self::ALL.map(Self::word).join(", ")
    }

    /// What `permissions` in a feature.toml allows.
    ///
    /// # Errors
    ///
    /// `bad_permissions`, saying what is wrong with it.
    pub fn read(value: &crate::toml::Value) -> Result<BTreeSet<Self>, Failure> {
        let shape = || {
            Failure::new(
                "bad_permissions",
                format!(
                    "permissions is a list of any of {}: permissions = [\"read\"]",
                    Self::words()
                ),
            )
        };
        let crate::toml::Value::Array(listed) = value else {
            return Err(shape());
        };
        let mut allowed = BTreeSet::new();
        for word in listed {
            let crate::toml::Value::String(text) = word else {
                return Err(shape());
            };
            let Some(permission) = Self::named(text) else {
                return Err(Failure::new(
                    "bad_permissions",
                    format!(
                        "there is no permission called {text}: there are {}",
                        Self::words()
                    ),
                ));
            };
            allowed.insert(permission);
        }
        Ok(allowed)
    }
}

/// What a command a program sent may have changed, for the windows to
/// take in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Changed {
    /// One document, by its number.
    Document(u64),
    /// The document a view is of, by the view's number.
    View(u64),
    /// Anything.
    Everything,
}

/// Who a connection is, once it has given a token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    /// The feature's name: its folder's. For the user's own token, "you".
    pub name: String,
    /// What it is allowed. `None` is everything.
    pub permissions: Option<BTreeSet<Permission>>,
}

impl Identity {
    /// What it is allowed, in the order permissions are listed.
    #[must_use]
    pub fn allowed(&self) -> Vec<Permission> {
        Permission::ALL
            .into_iter()
            .filter(|each| {
                self.permissions
                    .as_ref()
                    .is_none_or(|allowed| allowed.contains(each))
            })
            .collect()
    }
}

/// What a window takes in after a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Changes {
    /// It only reads.
    Nothing,
    /// The document (or the view) it names.
    Document,
    /// Anything.
    Everything,
}

/// A command, as much as the server acts on: what a feature must be
/// allowed in order to send it, and what it may change.
#[derive(Clone, Debug, PartialEq)]
pub struct Described {
    /// Its name.
    pub name: String,
    /// `None` for one nobody is refused.
    pub access: Option<Permission>,
    /// What a window takes in after it.
    pub changes: Changes,
    /// As `commands.describe` gives it.
    pub whole: Value,
}

impl Described {
    /// Reads one of the descriptions `commands.describe` answers with.
    #[must_use]
    pub fn read(whole: &Value) -> Option<Self> {
        let name = whole.get("name")?.as_str()?.to_owned();
        let access = whole.get("access")?.as_str()?;
        // One that does not say is taken to need the most, and to change
        // the most.
        let access = match Permission::named(access) {
            Some(permission) => Some(permission),
            None if access == "always" => None,
            None => Some(Permission::Run),
        };
        let changes = match whole.get("changes").and_then(Value::as_str) {
            Some("nothing") => Changes::Nothing,
            Some("document") => Changes::Document,
            _ => Changes::Everything,
        };
        Some(Self {
            name,
            access,
            changes,
            whole: whole.clone(),
        })
    }
}

fn param(name: &str, kind: &str, required: bool, about: &str) -> Value {
    json!({ "name": name, "type": kind, "required": required, "about": about })
}

fn described(
    name: &str,
    title: &str,
    access: &str,
    about: &str,
    params: Vec<Value>,
    gives: &str,
) -> Described {
    // The shell's own change nothing a window has to take in from the
    // engine: what they change, the shell is told as they do it.
    Described::read(&json!({
        "name": name, "title": title, "about": about, "access": access,
        "changes": "nothing", "params": params, "result": gives,
    }))
    .expect("a shell command's description has a name and an access")
}

/// The commands that are the shell's and not the engine's, described as
/// the engine describes its own. A test holds this to the cases the
/// server has for them, and to the rows of docs/extending.md.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn shell_commands() -> Vec<Described> {
    vec![
        described(
            "app.add_folder",
            "Add a Folder to the Window",
            "files",
            "Adds a folder to the window in front, as Add Folder to Window does and as `drift --add` asks: one the window has, or one inside one it has, is shown in its tree instead. A window on no folder goes onto it.",
            vec![param(
                "path",
                "string",
                true,
                "The folder, by its path from the root.",
            )],
            "`{}`. Refused `no_such_file` if nothing is there, `not_a_folder` for a file, `not_added` if drift did not add it (it says why in the window).",
        ),
        described(
            "app.commands",
            "List Menu Commands",
            "read",
            "Every menu command, and every command a feature added.",
            vec![],
            "`{commands}`: each an `id` and a `title`; a menu command its `key` if it has one, a feature's its `feature`.",
        ),
        described(
            "app.open",
            "Open in a Window",
            "files",
            "Opens a file as a tab of the window in front, or a folder in a window on it, as the `drift` launcher does.",
            vec![param(
                "path",
                "string",
                true,
                "The file or the folder, by its path from the root.",
            )],
            "`{}`. Refused `no_such_file` if nothing is there, `not_opened` if drift could not open what is.",
        ),
        described(
            "app.run",
            "Run a Command",
            "run",
            "Runs a menu command, or a feature's, in the window in front, as choosing it from the menu would, and answers when it is done.",
            vec![
                param(
                    "command",
                    "string",
                    true,
                    "The command, by its id (`app.commands`).",
                ),
                param(
                    "wait",
                    "boolean",
                    false,
                    "False to be answered as soon as the command is handed over. True when left out.",
                ),
                param(
                    "timeout",
                    "number",
                    false,
                    "How many seconds to wait on a feature to say its command is done, before answering `timed_out`. 30 when left out.",
                ),
            ],
            "`{}` for a menu command; for a feature's, the `result` the feature gave with `command.done`, or `{}`. Refused `no_such_command`, `not_now`, `feature_gone`, or `timed_out`.",
        ),
        described(
            "app.say",
            "Say in the Status Line",
            "always",
            "Says something in the status line of the window in front, until the caret next moves.",
            vec![param("text", "string", true, "What to say.")],
            "`{}`.",
        ),
        described(
            "app.windows",
            "List Windows",
            "read",
            "The windows, the one in front first, and the tabs of each, by the numbers commands take.",
            vec![],
            "`{windows}`: each says whether it is in `front`, its `folder` and `workspace` if it is on a folder, and its `tabs`: each a `doc`, a `title`, a `path` if it has one, whether it is `current`, and whether it is `edited`.",
        ),
        described(
            "command.done",
            "Say a Command Is Done",
            "always",
            "A feature says that a run of one of its commands is done: whoever ran it with `app.run` is answered.",
            vec![
                param(
                    "run",
                    "number",
                    true,
                    "Which run: the number its `command` event carried.",
                ),
                param(
                    "result",
                    "any",
                    false,
                    "What to answer whoever ran it with. `{}` when left out.",
                ),
            ],
            "`{}`. Refused `not_yours` for a run of another program's command.",
        ),
        described(
            "commands.describe",
            "Describe Commands",
            "always",
            "What each command takes and gives, as data: every command of the engine's and the shell's, or the one named.",
            vec![param(
                "command",
                "string",
                false,
                "The one command to describe. Every command when left out.",
            )],
            "`{commands}`: each a `name`, a `title`, what it is `about`, the `access` it needs, what it `changes`, its `params` (each a `name`, a `type`, whether it is `required`, and what it is `about`), and its `result` in words.",
        ),
        described(
            "connection.identify",
            "Say Who Is Asking",
            "always",
            "Gives the token this program was started with (`DRIFT_TOKEN`), so that drift knows which feature it is and what it is allowed.",
            vec![param("token", "string", true, "The token.")],
            "`{name, permissions}`: who drift takes the program to be, and what it is allowed. Refused `bad_token`.",
        ),
        described(
            "events.subscribe",
            "Ask to Be Told",
            "read",
            "Says what this connection is to be told of in place of what it asked before: any of `doc.opened`, `doc.saved`, `doc.closed`, `caret.moved`.",
            vec![param(
                "events",
                "array",
                true,
                "The events' names. `[]` is none.",
            )],
            "`{events}`: what it will be told of.",
        ),
        described(
            "feature.register",
            "Add a Feature",
            "always",
            "Adds a feature with its commands and panels, or says again what one this program added is.",
            vec![
                param(
                    "id",
                    "string",
                    true,
                    "The feature's name: small letters, digits, `-` and `_`, starting with a letter.",
                ),
                param("title", "string", false, "What a person reads."),
                param(
                    "commands",
                    "array",
                    false,
                    "Its commands, each an `id` that starts with the feature's, a `title`, and if wanted a `key`.",
                ),
                param(
                    "panels",
                    "array",
                    false,
                    "Its panels, each an `id` that starts with the feature's, a `title`, and a `kind`: `list`, `text`, `tree`, `table`, or `form`.",
                ),
            ],
            "`{feature, commands, panels, settings}`: its name, how many of each it has, and its settings. Refused `feature_taken` if another program has the name.",
        ),
        described(
            "feature.unregister",
            "Take a Feature Away",
            "always",
            "Takes away a feature this program added.",
            vec![param("id", "string", true, "The feature's name.")],
            "`{}`. Refused `no_such_feature`, or `not_yours`.",
        ),
        described(
            "panel.set",
            "Set a Panel",
            "always",
            "Says what one of this program's panels shows.",
            vec![
                param("panel", "string", true, "The panel, by its id."),
                param(
                    "items",
                    "array",
                    false,
                    "For a list or a tree: its rows, each a `title`, and if wanted a `detail`, an `id`, and for a tree `children`.",
                ),
                param("text", "string", false, "For a text: the text."),
                param(
                    "columns",
                    "array",
                    false,
                    "For a table: the name of each column.",
                ),
                param(
                    "rows",
                    "array",
                    false,
                    "For a table: its rows, each its `cells` and if wanted an `id`.",
                ),
                param(
                    "fields",
                    "array",
                    false,
                    "For a form: its fields, each an `id`, and if wanted a `label`, a `kind`, a `value`, and `options`.",
                ),
                param(
                    "submit",
                    "string",
                    false,
                    "For a form: what its button says.",
                ),
            ],
            "`{}`. Refused `no_such_panel`, or `not_yours`.",
        ),
        described(
            "panel.show",
            "Show a Panel",
            "always",
            "Puts a panel down the side of the window in front. The keyboard stays where it was.",
            vec![param("panel", "string", true, "The panel, by its id.")],
            "`{}`. Refused `no_such_panel`.",
        ),
        described(
            "status.set",
            "Set a Status Item",
            "always",
            "Says what one of this program's features reads in the status line. Empty text takes it away.",
            vec![
                param("feature", "string", true, "The feature, by its name."),
                param("text", "string", true, "What it reads: one line."),
            ],
            "`{}`. Refused `no_such_feature`, or `not_yours`.",
        ),
        described(
            "marks.set",
            "Set Marks",
            "always",
            "Makes the marks of one of this program's features in a document the ones given, in place of those it had there.",
            vec![
                param("feature", "string", true, "The feature, by its name."),
                param("doc", "number", true, "The document, by its number."),
                param(
                    "marks",
                    "array",
                    false,
                    "The marks, each a `line` from 0, and if wanted a `note` and a `color`. None when left out.",
                ),
            ],
            "`{marks}`: how many it has there now. Refused `no_such_feature`, or `not_yours`.",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let pairs: Vec<(String, String)> = pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        move |name| {
            pairs
                .iter()
                .find(|(each, _)| each == name)
                .map(|(_, value)| value.clone())
        }
    }

    #[test]
    fn a_request_is_read_with_its_id_and_arguments() {
        let read = request(br#"{"id": 7, "cmd": "doc.new", "args": {"text": "hi"}}"#).unwrap();
        assert_eq!(read.id, json!(7));
        assert_eq!(read.cmd, "doc.new");
        assert_eq!(read.args, json!({"text": "hi"}));
        let bare = request(br#"{"cmd": "app.windows"}"#).unwrap();
        assert_eq!(bare.id, Value::Null);
        assert_eq!(bare.args, json!({}));
    }

    #[test]
    fn what_is_not_a_request_is_refused_with_the_id_it_came_with() {
        let (id, why) = request(b"not json").unwrap_err();
        assert_eq!((id, why.code.as_str()), (Value::Null, "bad_request"));
        let (id, why) = request(br#"{"id": "a"}"#).unwrap_err();
        assert_eq!(id, json!("a"));
        assert!(why.message.contains("cmd"));
        let (id, _) = request(br#"{"id": 2, "cmd": "x", "args": [1]}"#).unwrap_err();
        assert_eq!(id, json!(2));
        assert!(request(b"[1, 2]").is_err());
    }

    #[test]
    fn answers_refusals_and_events_are_lines_of_json() {
        let said: Value = serde_json::from_str(&answer(&json!(1), json!({"x": 1}))).unwrap();
        assert_eq!(said, json!({"id": 1, "ok": true, "result": {"x": 1}}));
        let said: Value =
            serde_json::from_str(&refusal(&json!(2), &Failure::new("nope", "no"))).unwrap();
        assert_eq!(
            said,
            json!({"id": 2, "ok": false, "error": {"code": "nope", "message": "no"}})
        );
        let mut about = Map::new();
        about.insert("doc".to_owned(), json!(3));
        let said: Value = serde_json::from_str(&event("doc.saved", about)).unwrap();
        assert_eq!(said, json!({"event": "doc.saved", "doc": 3}));
        assert!(!answer(&json!(1), json!("a\nb")).contains('\n'));
    }

    #[test]
    fn the_socket_is_where_it_is_said_to_be_or_beside_a_session_of_its_own() {
        assert_eq!(
            socket_path(env(&[
                ("DRIFT_SOCKET", "/x/s.sock"),
                ("XDG_RUNTIME_DIR", "/run/user/1")
            ])),
            Some(PathBuf::from("/x/s.sock"))
        );
        assert_eq!(
            socket_path(env(&[
                ("DRIFT_SESSION_FILE", "/t/state/session.json"),
                ("XDG_RUNTIME_DIR", "/run/user/1")
            ])),
            Some(PathBuf::from("/t/state/ctl.sock"))
        );
        assert_eq!(
            socket_path(env(&[
                ("XDG_RUNTIME_DIR", "/run/user/1"),
                ("HOME", "/home/me")
            ])),
            Some(PathBuf::from("/run/user/1/drift/ctl.sock"))
        );
        assert_eq!(
            socket_path(env(&[("HOME", "/home/me")])),
            Some(PathBuf::from("/home/me/.local/state/drift/ctl.sock"))
        );
        assert_eq!(
            token_path(Path::new("/run/user/1/drift/ctl.sock")),
            PathBuf::from("/run/user/1/drift/ctl.token")
        );
    }

    #[test]
    fn a_token_is_48_letters_and_digits_and_never_the_same() {
        let one = new_token();
        assert_eq!(one.len(), 48);
        assert!(one.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_ne!(one, new_token());
    }

    #[test]
    fn the_token_given_is_the_environment_s_or_the_one_kept_beside_the_socket() {
        let folder = std::env::temp_dir().join(format!("drift-token-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("ctl.sock");
        assert_eq!(token(&socket, env(&[])), None);
        keep_token("kept", &socket).unwrap();
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(token_path(&socket))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(token(&socket, env(&[])).as_deref(), Some("kept"));
        assert_eq!(
            token(&socket, env(&[("DRIFT_TOKEN", "given")])).as_deref(),
            Some("given")
        );
        keep_token("again", &socket).unwrap();
        assert_eq!(token(&socket, env(&[])).as_deref(), Some("again"));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn lines_come_whole_and_one_too_long_ends_it() {
        let mut lines = Lines::default();
        assert_eq!(lines.take(b"{\"a\"").unwrap(), Vec::<Vec<u8>>::new());
        assert_eq!(
            lines.take(b": 1}\n\n{\"b\": 2}\n{").unwrap(),
            vec![b"{\"a\": 1}".to_vec(), b"{\"b\": 2}".to_vec()]
        );
        assert_eq!(lines.take(b"}\n").unwrap(), vec![b"{}".to_vec()]);
        let mut long = Lines::default();
        assert!(long.take(&vec![b'x'; Lines::LONGEST + 1]).is_none());
    }

    #[test]
    fn permissions_are_read_from_a_list_of_their_words() {
        use crate::toml::Value as Toml;
        let words = |list: &[&str]| {
            Toml::Array(list.iter().map(|w| Toml::String((*w).to_owned())).collect())
        };
        assert_eq!(
            Permission::read(&words(&["read", "git"])).unwrap(),
            BTreeSet::from([Permission::Read, Permission::Git])
        );
        assert_eq!(Permission::read(&words(&[])).unwrap(), BTreeSet::new());
        let wrong = Permission::read(&words(&["write"])).unwrap_err();
        assert_eq!(wrong.code, "bad_permissions");
        assert!(
            wrong
                .message
                .contains("there is no permission called write")
        );
        assert!(Permission::read(&Toml::String("read".to_owned())).is_err());
    }

    #[test]
    fn a_description_that_does_not_say_needs_the_most() {
        let read = Described::read(&json!({"name": "x.y", "access": "who knows"})).unwrap();
        assert_eq!(read.access, Some(Permission::Run));
        assert_eq!(read.changes, Changes::Everything);
        let always =
            Described::read(&json!({"name": "x.y", "access": "always", "changes": "nothing"}))
                .unwrap();
        assert_eq!((always.access, always.changes), (None, Changes::Nothing));
        assert!(Described::read(&json!({"name": "x.y"})).is_none());
    }

    #[test]
    fn every_shell_command_has_a_row_in_extending_md_and_every_row_a_description() {
        let doc = include_str!("../../../../docs/extending.md");
        let rows: BTreeSet<String> = doc
            .lines()
            .filter_map(|line| line.strip_prefix("| `"))
            .filter_map(|rest| rest.split('`').next())
            .filter(|name| name.contains('.') && !name.contains(' '))
            .map(str::to_owned)
            .collect();
        let named: BTreeSet<String> = shell_commands().into_iter().map(|each| each.name).collect();
        // The rows of the tables of commands; the events' table names
        // events, which are not commands.
        let commands: BTreeSet<String> = rows
            .into_iter()
            .filter(|row| !HAPPENINGS.contains(&row.as_str()))
            .collect();
        assert_eq!(commands, named);
    }
}
