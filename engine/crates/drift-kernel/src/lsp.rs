//! Language servers (`lsp.*`).
//!
//! A language's pack names the servers that can serve it. The first one
//! whose program is found (in the project, then on the search path) is
//! started for the folder a document is in, and every document of that
//! folder it can serve is shown to it. drift does not fetch a server
//! that is missing; it says which one, and how to get it.
//!
//! Nothing here waits on a server. A request answers at once with a
//! number; the answer is an event, taken in when events are asked for
//! (`lsp.poll`). What is typed reaches the server then too, and before
//! anything is asked of it: only what changed, to a server that says it
//! can take that, and the whole text to one that does not. A server is
//! never asked about text it has not been shown. Only `lsp.wait` waits,
//! and that is for tests.
//!
//! What a server finds wrong with an open document is kept on the text
//! it was found in, so that it moves as the text does until the server
//! says again.
//!
//! A server has settings: what its pack keeps for it, yours over
//! those, from drift's settings file, and over them a folder's own,
//! from its `.drift/servers.toml`. It is given them as its options when
//! it starts. It is told all
//! of them when it starts and when they change, and answered from them
//! when it asks. Yours can also say how it is started, instead of how
//! its pack says; a folder's cannot, so that opening a folder does not
//! choose what is run.
//!
//! A server that goes without being told to is started again, a little
//! later each time, and shown again what it had been shown; one that
//! goes too often in a short while is left gone, and said to have
//! failed. One that drift lets go of stays gone.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use drift_buffer::{Buffer, IndentStyle, file};
use drift_lsp::client::{Client, Event, RpcError, State, initialize_params};
use drift_lsp::columns::{self, Texts};
use drift_lsp::read::{
    self, Diagnostic, FileOperation, Location, OperationKind, Severity, Span, TextEdit,
    WorkspaceEdit,
};
use drift_lsp::sync::{Encoding, Kind, Synced};
use drift_lsp::uri::{file_uri, uri_path};
use drift_rope::Rope;
use drift_syntax::Role;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::{Target, parse, reload};
use crate::document::{Document, Load};
use crate::{CommandError, CommandSpec, Engine};

/// The layer of a buffer's tracked ranges that holds what a server
/// found wrong.
pub(crate) const LAYER_PROBLEMS: u32 = 0;

/// The layer of a buffer's tracked ranges that holds what a server
/// said each name is.
pub(crate) const LAYER_TOKENS: u32 = 1;

/// A document with more tokens than this keeps the grammar's colors: a
/// file that long is data, and its tokens would be carried through
/// every key typed in it.
const MOST_TOKENS: usize = 200_000;

/// What a server's word for a token is, as a color. None for a word
/// drift has no color for.
fn token_role(kind: &str, modifiers: &[String]) -> Option<Role> {
    Some(match kind {
        "namespace" | "type" | "class" | "enum" | "interface" | "struct" | "typeParameter" => {
            Role::Type
        }
        // A name that is not to be changed is a constant, whatever
        // else it is.
        "variable" | "parameter" if modifiers.iter().any(|also| also == "readonly") => {
            Role::Constant
        }
        "variable" => Role::Variable,
        "parameter" => Role::Parameter,
        "property" | "event" => Role::Property,
        "enumMember" => Role::Constant,
        "function" | "method" | "macro" => Role::Function,
        "keyword" | "modifier" => Role::Keyword,
        "comment" => Role::Comment,
        "string" | "regexp" => Role::String,
        "number" => Role::Number,
        "operator" => Role::Operator,
        "decorator" => Role::Attribute,
        _ => return None,
    })
}

/// How long a server is given to answer, unless the shell says.
const USUAL_TIMEOUT: Duration = Duration::from_secs(20);

/// How long a server is given to go when it is told to.
const GOODBYE: Duration = Duration::from_millis(300);

/// How long after a server goes without being told to it is started
/// again: this, doubled for each other time it has gone in the last
/// `EXITS_KEPT`.
const START_AGAIN_AFTER: Duration = Duration::from_millis(200);

/// How far back the times a server went without being told to are
/// counted.
const EXITS_KEPT: Duration = Duration::from_secs(60);

/// How many times a server is started again after going without being
/// told to, within `EXITS_KEPT`. The next time, it is left gone.
const MOST_STARTS_AGAIN: usize = 3;

/// Where in a project a server's program may be, before the search
/// path: where npm puts programs, and a virtual environment.
#[cfg(windows)]
const PROJECT_BINS: &[&str] = &["node_modules/.bin", ".venv/Scripts", "venv/Scripts"];
#[cfg(unix)]
const PROJECT_BINS: &[&str] = &["node_modules/.bin", ".venv/bin", "venv/bin"];

/// The protocol's number for "no such thing to ask".
const METHOD_NOT_FOUND: i64 = -32601;

/// Where in a folder its own settings for servers are.
const FOLDER_SETTINGS: &str = ".drift/servers.toml";

/// What a settings file says of one server.
#[derive(Clone, Default, PartialEq)]
struct ServerSettings {
    /// How to start it, instead of how its pack says.
    command: Option<Vec<String>>,
    /// Its own settings, which only it reads. Null for none.
    settings: Value,
}

/// What the settings file at `path` says of each server, by name
/// (`[servers.<name>]`), and what is wrong with the file, if anything.
/// A file that is not there says nothing and has nothing wrong with it.
fn read_settings(path: &Path) -> (BTreeMap<String, ServerSettings>, Vec<String>) {
    let mut servers = BTreeMap::new();
    let mut wrong = Vec::new();
    let Ok(text) = fs::read_to_string(path) else {
        return (servers, wrong);
    };
    let file: toml::Table = match toml::from_str(&text) {
        Ok(file) => file,
        Err(error) => {
            wrong.push(format!(
                "{} could not be read: {}",
                path.display(),
                error.message()
            ));
            return (servers, wrong);
        }
    };
    let Some(named) = file.get("servers").and_then(toml::Value::as_table) else {
        return (servers, wrong);
    };
    let place = path.display().to_string();
    for (name, said) in named {
        let said = serde_json::to_value(said).unwrap_or(Value::Null);
        servers.insert(name.clone(), said_of(name, &said, &place, &mut wrong));
    }
    (servers, wrong)
}

/// What `said` says of the server called `name`: how it is started
/// (`command`) and its own settings (`settings`). What is wrong with it
/// is said as being in `place`.
fn said_of(name: &str, said: &Value, place: &str, wrong: &mut Vec<String>) -> ServerSettings {
    let mut server = ServerSettings::default();
    if let Some(command) = said.get("command") {
        let words: Option<Vec<String>> = command.as_array().and_then(|words| {
            words
                .iter()
                .map(|word| word.as_str().map(str::to_owned))
                .collect()
        });
        match words {
            Some(words) if !words.is_empty() => server.command = Some(words),
            _ => wrong.push(format!(
                "{place}: servers.{name}.command is a list of words, the program first"
            )),
        }
    }
    if let Some(settings) = said.get("settings") {
        server.settings = settings.clone();
    }
    server
}

/// `over` laid over `under`, a setting at a time: a table's settings
/// are laid over the table's, and anything else replaces what was
/// there.
fn laid_over(under: &Value, over: &Value) -> Value {
    match (under, over) {
        (_, Value::Null) => under.clone(),
        (Value::Object(under), Value::Object(over)) => {
            let mut both = under.clone();
            for (name, setting) in over {
                let laid = laid_over(both.get(name).unwrap_or(&Value::Null), setting);
                both.insert(name.clone(), laid);
            }
            Value::Object(both)
        }
        _ => over.clone(),
    }
}

/// The part of `settings` a server asks for as `section`: a name for
/// each table on the way down, with dots between. All of it for no
/// section; none where there is no such part.
fn section_of(settings: &Value, section: Option<&str>) -> Value {
    let Some(section) = section.filter(|section| !section.is_empty()) else {
        return settings.clone();
    };
    section
        .split('.')
        .try_fold(settings, |inside, name| inside.get(name))
        .cloned()
        .unwrap_or(Value::Null)
}

/// One thing a server found wrong, and the server's own words for it:
/// what it is handed back when it is asked what can be done about it.
#[derive(Clone)]
pub(crate) struct Found {
    pub(crate) diagnostic: Diagnostic,
    pub(crate) raw: Value,
}

/// A document as a server has been shown it.
struct Shown {
    uri: String,
    /// What the language servers call its language.
    language: String,
    /// The number of the last version it was told of.
    version: i64,
    /// Which text it was last told of: which reading of the file, and
    /// which revision.
    stamp: (u64, u64),
    /// That text.
    synced: Synced,
    /// Whether what its names are is to be asked for: it has been
    /// shown text since it was last asked.
    wants_tokens: bool,
}

/// What can be asked of a server.
#[derive(Clone, Copy, PartialEq, Eq)]
enum What {
    Hover,
    Definition,
    TypeDefinition,
    Implementation,
    References,
    Completion,
    /// More about one thing a completion offered: its documentation.
    ResolveCompletion,
    SignatureHelp,
    Rename,
    CodeActions,
    Format,
    CallHierarchy,
    IncomingCalls,
    OutgoingCalls,
    Execute,
    /// What each name in a document is. Asked by the engine for itself:
    /// its answer is not an answer to anyone, but colors.
    Tokens,
}

impl What {
    /// Everything that can be asked for by name, in the order it is
    /// listed in.
    const ASKED: &[What] = &[
        Self::Hover,
        Self::Definition,
        Self::TypeDefinition,
        Self::Implementation,
        Self::References,
        Self::Completion,
        Self::ResolveCompletion,
        Self::SignatureHelp,
        Self::Rename,
        Self::CodeActions,
        Self::Format,
        Self::CallHierarchy,
        Self::IncomingCalls,
        Self::OutgoingCalls,
        Self::Execute,
    ];

    /// What an answer says it is an answer to.
    fn name(self) -> &'static str {
        match self {
            Self::Hover => "hover",
            Self::Definition => "definition",
            Self::TypeDefinition => "type_definition",
            Self::Implementation => "implementation",
            Self::References => "references",
            Self::Completion => "completion",
            Self::ResolveCompletion => "resolve_completion",
            Self::SignatureHelp => "signature_help",
            Self::Rename => "rename",
            Self::CodeActions => "code_actions",
            Self::Format => "format",
            Self::CallHierarchy => "call_hierarchy",
            Self::IncomingCalls => "incoming_calls",
            Self::OutgoingCalls => "outgoing_calls",
            Self::Execute => "execute",
            Self::Tokens => "tokens",
        }
    }

    /// What a server says it can do, if it can do this.
    fn capability(self) -> &'static str {
        match self {
            Self::Hover => "hoverProvider",
            Self::Definition => "definitionProvider",
            Self::TypeDefinition => "typeDefinitionProvider",
            Self::Implementation => "implementationProvider",
            Self::References => "referencesProvider",
            Self::Completion | Self::ResolveCompletion => "completionProvider",
            Self::SignatureHelp => "signatureHelpProvider",
            Self::Rename => "renameProvider",
            Self::CodeActions => "codeActionProvider",
            Self::Format => "documentFormattingProvider",
            Self::CallHierarchy | Self::IncomingCalls | Self::OutgoingCalls => {
                "callHierarchyProvider"
            }
            Self::Execute => "executeCommandProvider",
            Self::Tokens => "semanticTokensProvider",
        }
    }

    /// What the protocol calls asking for it.
    fn method(self) -> &'static str {
        match self {
            Self::Hover => "textDocument/hover",
            Self::Definition => "textDocument/definition",
            Self::TypeDefinition => "textDocument/typeDefinition",
            Self::Implementation => "textDocument/implementation",
            Self::References => "textDocument/references",
            Self::Completion => "textDocument/completion",
            Self::ResolveCompletion => "completionItem/resolve",
            Self::SignatureHelp => "textDocument/signatureHelp",
            Self::Rename => "textDocument/rename",
            Self::CodeActions => "textDocument/codeAction",
            Self::Format => "textDocument/formatting",
            Self::CallHierarchy => "textDocument/prepareCallHierarchy",
            Self::IncomingCalls => "callHierarchy/incomingCalls",
            Self::OutgoingCalls => "callHierarchy/outgoingCalls",
            Self::Execute => "workspace/executeCommand",
            Self::Tokens => "textDocument/semanticTokens/full",
        }
    }
}

/// Something asked of a server and not yet answered.
struct Asked {
    server: u64,
    /// The client's number for it.
    client_id: u64,
    what: What,
    doc: Option<u64>,
    since: Instant,
    /// The text it was asked about, for an answer that is only good
    /// for that text.
    at: Option<(u64, u64)>,
    /// The file it was asked about, as the server names it: where a
    /// place in the answer is, unless the answer says otherwise.
    about: Option<String>,
}

/// Something asked of a server before it had said how it counts
/// columns: kept, with its places counted the editor's way, to be sent
/// counted the server's way once it has said.
struct Waiting {
    /// The engine's number for it.
    request: u64,
    what: What,
    params: Value,
}

/// A server a pack names whose program was looked for and not found.
struct Missing {
    name: String,
    language: String,
    program: String,
    install: Option<String>,
    /// How drift gets it itself, if it can: not when your settings
    /// start it some other way.
    provide: Option<drift_syntax::Provide>,
}

/// How drift gets a server itself, as the shell is told it.
fn provide_described(provide: &drift_syntax::Provide) -> Value {
    let mut described = json!({"by": provide.by, "package": provide.package});
    if let Some(version) = &provide.version {
        described["version"] = json!(version);
    }
    described
}

impl Missing {
    fn described(&self) -> Value {
        let mut described = json!({
            "name": self.name,
            "language": self.language,
            "program": self.program,
            "install": self.install,
        });
        if let Some(provide) = &self.provide {
            described["provide"] = provide_described(provide);
        }
        described
    }
}

/// A server that has been started.
struct Server {
    id: u64,
    name: String,
    /// How it was started.
    program: PathBuf,
    arguments: Vec<String>,
    /// The open folder that owns the server, its settings and program lookup.
    workspace: PathBuf,
    /// The folder it serves, possibly a module inside the open folder.
    root: PathBuf,
    /// How your settings said to start it, if it was started that way
    /// and not as its pack says.
    overridden: Option<Vec<String>>,
    /// What its pack keeps as its settings; null for none. Yours and
    /// the folder's are laid over these.
    pack: Value,
    /// Its settings, as it was last told them: its pack's, yours over
    /// those, and the folder's over yours. Null for none.
    settings: Value,
    client: Client,
    /// The documents it has been shown.
    open: BTreeMap<u64, Shown>,
    /// What it last said is wrong, by file.
    problems: BTreeMap<String, Vec<Found>>,
    /// What it is in the middle of, by its own token for it.
    progress: BTreeMap<String, String>,
    /// What has been asked of it and not sent: it has not yet said how
    /// it counts columns.
    waiting: Vec<Waiting>,
    /// When it went without being told to, lately.
    exits: Vec<Instant>,
    /// When it is to be started again, having gone without being told
    /// to.
    again_at: Option<Instant>,
}

impl Server {
    fn is_there(&self) -> bool {
        matches!(self.client.state(), State::Starting | State::Running)
    }

    fn described(&self) -> Value {
        let (state, message) = match self.client.state() {
            State::Starting => ("starting", None),
            State::Running => ("running", None),
            State::Stopped => ("stopped", None),
            // Gone, and to be started again.
            State::Failed(why) if self.again_at.is_some() => ("starting", Some(why.clone())),
            State::Failed(why) => ("failed", Some(why.clone())),
        };
        // What it can be asked, once it has said what it can do.
        let can: Option<Vec<&str>> = (*self.client.state() == State::Running).then(|| {
            What::ASKED
                .iter()
                .filter(|what| self.can(**what))
                .map(|what| what.name())
                .collect()
        });
        json!({
            "id": self.id,
            "name": self.name,
            "root": self.root,
            "state": state,
            "message": message,
            "progress": self.progress.values().next(),
            "can": can,
            "triggers": self.triggers(),
            // How it counts columns, once it has said.
            "encoding": (*self.client.state() == State::Running).then(|| self.encoding().name()),
        })
    }

    /// The keys it wants to hear of as they are typed, once it has said:
    /// those that ask it what could be typed, those that ask how a
    /// function is called, and those that ask that again while it is
    /// being shown.
    fn triggers(&self) -> Value {
        if *self.client.state() != State::Running {
            return Value::Null;
        }
        let can = self.client.capabilities();
        let keys = |said: &Value| -> Vec<String> {
            said.as_array()
                .into_iter()
                .flatten()
                .filter_map(|key| key.as_str().map(str::to_owned))
                .collect()
        };
        json!({
            "completion": keys(&can["completionProvider"]["triggerCharacters"]),
            "signature": keys(&can["signatureHelpProvider"]["triggerCharacters"]),
            "signature_again": keys(&can["signatureHelpProvider"]["retriggerCharacters"]),
        })
    }

    /// Whether it can do `what`. Until it has said what it can do, it
    /// is taken to be able to: what is asked is held until then.
    fn can(&self, what: What) -> bool {
        if *self.client.state() != State::Running {
            return true;
        }
        let said = &self.client.capabilities()[what.capability()];
        if what == What::ResolveCompletion {
            return said["resolveProvider"] == true;
        }
        !said.is_null() && *said != Value::Bool(false)
    }

    /// Shows it `document`, as the language servers call `language`.
    fn show(&mut self, document: &Document, language: &str) {
        let Some(path) = document.path() else {
            return;
        };
        let uri = file_uri(path);
        self.client.notify(
            "textDocument/didOpen",
            json!({"textDocument": {
                "uri": uri,
                "languageId": language,
                "version": 1,
                "text": document.buffer.text().to_string(),
            }}),
        );
        self.open.insert(
            document.id,
            Shown {
                uri,
                language: language.to_owned(),
                version: 1,
                stamp: document.text_stamp(),
                synced: Synced::new(document.buffer.text().clone()),
                wants_tokens: true,
            },
        );
    }

    /// How it counts columns: what was agreed when it was introduced.
    fn encoding(&self) -> Encoding {
        Encoding::negotiated(self.client.capabilities())
    }

    /// Whether it gives what every name in a document is, all at once.
    fn gives_tokens(&self) -> bool {
        let gives = &self.client.capabilities()["semanticTokensProvider"];
        *self.client.state() == State::Running
            && gives["legend"].is_object()
            && !gives["full"].is_null()
            && gives["full"] != Value::Bool(false)
    }

    /// Tells it what `document`'s text is now, if that is not what it
    /// was last told: only what changed, if it says it can take that,
    /// and the whole text if not.
    fn tell(&mut self, document: &Document) {
        let Some(shown) = self.open.get_mut(&document.id) else {
            return;
        };
        let now = document.text_stamp();
        if shown.stamp == now {
            return;
        }
        shown.stamp = now;
        shown.wants_tokens = true;
        let can = self.client.capabilities();
        let Some(changes) = shown.synced.change(
            document.buffer.text(),
            Kind::of(can),
            Encoding::negotiated(can),
        ) else {
            // Edited back to what it was told.
            return;
        };
        shown.version += 1;
        self.client.notify(
            "textDocument/didChange",
            json!({
                "textDocument": {"uri": shown.uri, "version": shown.version},
                "contentChanges": changes,
            }),
        );
    }

    /// Stops showing it document `id`.
    fn close(&mut self, id: u64) {
        if let Some(shown) = self.open.remove(&id) {
            self.client.notify(
                "textDocument/didClose",
                json!({"textDocument": {"uri": shown.uri}}),
            );
        }
    }
}

/// Every language server the engine has started, and what has been
/// asked of them.
pub(crate) struct Lsp {
    approval: Option<(Value, Vec<ReviewPath>)>,
    /// Where to look for a server's program after the project's own
    /// folders. Unless the shell says, wherever this process looks.
    path: Option<Vec<PathBuf>>,
    timeout: Duration,
    servers: Vec<Server>,
    last_server: u64,
    missing: Vec<Missing>,
    last_request: u64,
    requests: BTreeMap<u64, Asked>,
    /// What has happened and not yet been asked for.
    events: VecDeque<Value>,
    /// The last list of completions answered, as its server gave it.
    listed: Option<Listed>,
    /// What your settings file says of each server, by name.
    mine: BTreeMap<String, ServerSettings>,
    supplied: BTreeMap<String, Vec<String>>,
    /// What has been said to be wrong with a settings file, so that it
    /// is said once.
    said_wrong: BTreeSet<String>,
    /// Requests the engine asked for itself (a look's calls), whose
    /// answers are kept here and not told to the shell.
    kept: BTreeSet<u64>,
    kept_answers: BTreeMap<u64, Value>,
}

/// A list of completions, kept as its server gave it so that one of
/// them can be asked about again.
struct Listed {
    /// The request it answered.
    request: u64,
    server: u64,
    items: Vec<Value>,
    /// The file it was asked about, as the server names it.
    about: Option<String>,
}

impl Default for Lsp {
    fn default() -> Self {
        Self {
            path: None,
            timeout: USUAL_TIMEOUT,
            servers: Vec::new(),
            approval: None,
            last_server: 0,
            missing: Vec::new(),
            last_request: 0,
            requests: BTreeMap::new(),
            events: VecDeque::new(),
            listed: None,
            mine: BTreeMap::new(),
            supplied: BTreeMap::new(),
            said_wrong: BTreeSet::new(),
            kept: BTreeSet::new(),
            kept_answers: BTreeMap::new(),
        }
    }
}

/// Starts `program` with `arguments` for the folder `root`, its program
/// having been looked for in `folders`, and introduces a client to it.
fn spawn(
    program: &Path,
    arguments: &[String],
    root: &Path,
    folders: &[PathBuf],
    settings: &Value,
) -> std::io::Result<Client> {
    // What it runs with: the folders its own program was looked for
    // in, so that a script finds the interpreter beside it, and then
    // whatever this process has.
    let path = std::env::join_paths(folders.iter().cloned().chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .ok();
    let mut initialize = initialize_params(root, "drift", env!("CARGO_PKG_VERSION"));
    if !settings.is_null() {
        initialize["initializationOptions"] = settings.clone();
    }
    Client::spawn(program, arguments, root, path.as_deref(), initialize)
}

/// Whether `path` is a program.
fn is_program(path: &Path) -> bool {
    #[cfg(windows)]
    {
        path.is_file()
            && path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("exe"))
    }
    #[cfg(unix)]
    {
        fs::metadata(path)
            .is_ok_and(|found| found.is_file() && found.permissions().mode() & 0o111 != 0)
    }
}

/// The program a pack calls `named`, for a project in `root`: itself,
/// if it is given with a folder, and otherwise the first of that name
/// in `folders`.
fn find_program(named: &str, root: &Path, folders: &[PathBuf]) -> Option<PathBuf> {
    #[cfg(windows)]
    let named = if named.to_ascii_lowercase().ends_with(".exe") {
        named.to_string()
    } else {
        format!("{named}.exe")
    };
    #[cfg(windows)]
    let named = named.as_str();
    if Path::new(named).components().count() > 1 || named.contains('/') {
        let given = root.join(named);
        return is_program(&given).then_some(given);
    }
    folders
        .iter()
        .map(|folder| folder.join(named))
        .find(|candidate| is_program(candidate))
}

impl Lsp {
    fn supplied_command(&self, name: &str, command: &[String]) -> Option<Vec<String>> {
        let mut found = self.supplied.get(name)?.clone();
        found.extend_from_slice(command.get(1..)?);
        Some(found)
    }
    /// Where a server's program is looked for, for a project in `root`.
    fn folders(&self, root: &Path) -> Vec<PathBuf> {
        let mut folders: Vec<PathBuf> = PROJECT_BINS
            .iter()
            .map(|inside| root.join(inside))
            .filter(|folder| folder.is_dir())
            .collect();
        match &self.path {
            Some(path) => folders.extend(path.iter().cloned()),
            None => folders.extend(std::env::split_paths(
                &std::env::var_os("PATH").unwrap_or_default(),
            )),
        }
        folders
    }

    /// Says, once, each thing in `wrong` that is wrong with a settings
    /// file.
    fn say_wrong(&mut self, wrong: Vec<String>) {
        for text in wrong {
            if self.said_wrong.insert(text.clone()) {
                self.events.push_back(json!({
                    "type": "message", "server": null, "level": "warning", "text": text,
                }));
            }
        }
    }

    /// The settings of the server called `name` that serves `root`:
    /// what its pack keeps for it (`pack`), yours laid over that, and
    /// the folder's own laid over yours. Null for none.
    fn settings_for(&mut self, name: &str, root: &Path, pack: &Value) -> Value {
        let file = root.join(FOLDER_SETTINGS);
        let (mut theirs, mut wrong) = read_settings(&file);
        let theirs = theirs.remove(name).unwrap_or_default();
        if theirs.command.is_some() {
            wrong.push(format!(
                "{} cannot say how {name} is started: only your own settings can",
                file.display()
            ));
        }
        self.say_wrong(wrong);
        let mine = self
            .mine
            .get(name)
            .map_or(&Value::Null, |mine| &mine.settings);
        laid_over(&laid_over(pack, mine), &theirs.settings)
    }

    /// Starts a server, and says which of `servers` it is. With it
    /// come how your settings said to start it, if they did, and what
    /// its pack keeps as its settings.
    fn start(
        &mut self,
        name: &str,
        program: PathBuf,
        arguments: Vec<String>,
        (workspace, root): (PathBuf, PathBuf),
        folders: &[PathBuf],
        (overridden, pack): (Option<Vec<String>>, Value),
    ) -> std::io::Result<usize> {
        // Its settings are given as its options when it starts, and
        // told to it before it is shown anything.
        let settings = self.settings_for(name, &workspace, &pack);
        let mut client = spawn(&program, &arguments, &root, folders, &settings)?;
        if !settings.is_null() {
            client.notify(
                "workspace/didChangeConfiguration",
                json!({"settings": settings}),
            );
        }
        self.last_server += 1;
        self.servers.push(Server {
            id: self.last_server,
            name: name.to_owned(),
            program,
            arguments,
            workspace,
            root,
            overridden,
            pack,
            settings,
            client,
            open: BTreeMap::new(),
            problems: BTreeMap::new(),
            progress: BTreeMap::new(),
            waiting: Vec::new(),
            exits: Vec::new(),
            again_at: None,
        });
        Ok(self.servers.len() - 1)
    }

    /// Records that something was asked, and answers with its number.
    fn asked(
        &mut self,
        server: u64,
        client_id: u64,
        what: What,
        doc: Option<u64>,
        at: Option<(u64, u64)>,
        about: Option<String>,
    ) -> Value {
        self.last_request += 1;
        self.requests.insert(
            self.last_request,
            Asked {
                server,
                client_id,
                what,
                doc,
                since: Instant::now(),
                at,
                about,
            },
        );
        json!({"request": self.last_request})
    }

    /// Lets go of every server for which `which` holds. What they had
    /// been asked is answered with that.
    fn stop_where(&mut self, which: impl Fn(&Server) -> bool) {
        let mut kept = Vec::new();
        for mut server in std::mem::take(&mut self.servers) {
            if !which(&server) {
                kept.push(server);
                continue;
            }
            server.client.shutdown(GOODBYE);
            let asked: Vec<u64> = self
                .requests
                .iter()
                .filter(|(_, asked)| asked.server == server.id)
                .map(|(request, _)| *request)
                .collect();
            for request in asked {
                if let Some(asked) = self.requests.remove(&request) {
                    self.events.push_back(json!({
                        "type": "answer",
                        "request": request,
                        "what": asked.what.name(),
                        "doc": asked.doc,
                        "error": "the server was stopped",
                    }));
                }
            }
        }
        self.servers = kept;
    }

    fn server_by_id(&mut self, id: u64) -> Option<&mut Server> {
        self.servers.iter_mut().find(|server| server.id == id)
    }
}

/// Anything that can be written as JSON, written.
fn to_json(value: &impl Serialize) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// The byte a line and a UTF-16 column name in `text`: no further than
/// the end of the line, or of the text.
pub(crate) fn offset_in(text: &Rope, line: u64, column: u64) -> usize {
    let Ok(line) = usize::try_from(line) else {
        return text.len_bytes();
    };
    if line >= text.len_lines() {
        return text.len_bytes();
    }
    let range = text.line_range(line);
    let units = text.byte_to_utf16(range.start);
    let column = usize::try_from(column).unwrap_or(usize::MAX);
    text.floor_char_boundary(
        text.utf16_to_byte(units.saturating_add(column))
            .min(range.end),
    )
}

/// `edits` as ranges of `text`.
fn in_bytes(text: &Rope, edits: &[TextEdit]) -> Vec<(std::ops::Range<usize>, String)> {
    edits
        .iter()
        .map(|edit| {
            let start = offset_in(text, edit.span.line, edit.span.column);
            let end = offset_in(text, edit.span.end_line, edit.span.end_column);
            (start..end.max(start), edit.text.clone())
        })
        .collect()
}

/// A line longer than this is shown in part: the part around the place
/// on it that is being shown.
const MOST_LINE_SHOWN: usize = 300;

/// The line of `text` numbered `line`, to show a place on it at
/// `column`: the line, and where in it the place is, in UTF-16 units.
/// Of a very long line, the part around the place. None if there is no
/// such line.
fn line_around(text: &Rope, line: u64, column: u64) -> Option<(String, u64)> {
    let number = usize::try_from(line).ok()?;
    if number >= text.len_lines() {
        return None;
    }
    let range = text.line_range(number);
    let at = offset_in(text, line, column);
    let (start, end) = if range.len() <= MOST_LINE_SHOWN {
        (range.start, range.end)
    } else {
        // Some of what is before it, to read it by, and more of what
        // is after.
        let start =
            text.floor_char_boundary(at.saturating_sub(MOST_LINE_SHOWN / 4).max(range.start));
        let end = text.floor_char_boundary((start + MOST_LINE_SHOWN).min(range.end));
        (start, end)
    };
    let before = text.slice_to_string(start..at.clamp(start, end));
    Some((
        text.slice_to_string(start..end),
        before.encode_utf16().count() as u64,
    ))
}

/// Why changes could not be made to a text.
const NOT_MADE: &str = "its changes run into each other, or change nothing";

/// Makes `edits` to the file at `path`, which is not open.
fn rewrite(path: &Path, edits: &[TextEdit]) -> Result<(), String> {
    let loaded = file::load(path).map_err(|error| error.to_string())?;
    if loaded.is_binary {
        return Err("it is not text".to_owned());
    }
    let mut buffer = Buffer::from_rope(loaded.text);
    let ranges = in_bytes(buffer.text(), edits);
    if !buffer.apply_edits(ranges) {
        return Err(NOT_MADE.to_owned());
    }
    file::save(path, buffer.text(), loaded.format)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

impl Document {
    /// Which text the document holds: which reading of its file, and
    /// which revision of that.
    pub(crate) fn text_stamp(&self) -> (u64, u64) {
        (self.generation, self.buffer.revision())
    }

    /// A byte offset as a line and a UTF-16 column.
    fn place(&self, offset: usize) -> (u64, u64) {
        let text = self.buffer.text();
        let line = text.byte_to_line(offset);
        let column = text.byte_to_utf16(offset) - text.byte_to_utf16(text.line_to_byte(line));
        (line as u64, column as u64)
    }

    /// Takes `found` as what is wrong with the text as it is now.
    fn set_problems(&mut self, found: Vec<Found>) {
        let text = self.buffer.text();
        let ranges = found
            .iter()
            .map(|found| {
                let span = &found.diagnostic.span;
                let start = offset_in(text, span.line, span.column);
                start..offset_in(text, span.end_line, span.end_column).max(start)
            })
            .collect();
        self.buffer.set_tracked(LAYER_PROBLEMS, ranges);
        self.problems = found;
    }

    /// What is wrong, each with where its text is now and the server's
    /// own words for it, in the order they were given.
    pub(crate) fn problems_here(&self) -> Vec<(std::ops::Range<usize>, &Found)> {
        let tracked = self.buffer.tracked(LAYER_PROBLEMS);
        if tracked.len() != self.problems.len() {
            return Vec::new();
        }
        tracked.iter().cloned().zip(&self.problems).collect()
    }

    /// What is wrong, where its text is now, in the order of the text.
    pub(crate) fn problems_now(&self) -> Vec<Diagnostic> {
        let mut now: Vec<Diagnostic> = self
            .problems_here()
            .into_iter()
            .map(|(range, found)| {
                let (line, column) = self.place(range.start);
                let (end_line, end_column) = self.place(range.end);
                Diagnostic {
                    span: Span {
                        line,
                        column,
                        end_line,
                        end_column,
                    },
                    ..found.diagnostic.clone()
                }
            })
            .collect();
        // And what breaks the folder's requirements.
        now.extend(self.arch_here().into_iter().map(|(range, found)| {
            let (line, column) = self.place(range.start);
            let (end_line, end_column) = self.place(range.end);
            Diagnostic {
                span: Span {
                    line,
                    column,
                    end_line,
                    end_column,
                },
                ..found.clone()
            }
        }));
        now.sort_by_key(|found| (found.span.line, found.span.column));
        now
    }

    /// Takes `tokens` as what the names in the text as it is now are.
    fn set_tokens(&mut self, tokens: &[read::Token]) {
        let text = self.buffer.text();
        let mut placed: Vec<(std::ops::Range<usize>, Role)> = tokens
            .iter()
            .filter_map(|token| {
                let role = token_role(&token.kind, &token.modifiers)?;
                let start = offset_in(text, token.line, token.column);
                let end = offset_in(text, token.line, token.column.saturating_add(token.length));
                (start < end).then_some((start..end, role))
            })
            .collect();
        placed.sort_by_key(|(range, _)| range.start);
        // One stretch has one color: of two that run into each other,
        // the first.
        let mut end = 0;
        placed.retain(|(range, _)| {
            let apart = range.start >= end;
            if apart {
                end = range.end;
            }
            apart
        });
        let (ranges, roles) = placed.into_iter().unzip();
        self.buffer.set_tracked(LAYER_TOKENS, ranges);
        self.token_roles = roles;
    }

    /// Makes `edits` to the text as one step. False if they could not
    /// be made.
    fn apply_text_edits(&mut self, edits: &[TextEdit]) -> bool {
        let ranges = in_bytes(self.buffer.text(), edits);
        self.buffer.apply_edits(ranges)
    }
}

fn counts(found: &[Diagnostic]) -> (usize, usize) {
    let of = |severity: Severity| {
        found
            .iter()
            .filter(|found| found.severity == severity)
            .count()
    };
    (of(Severity::Error), of(Severity::Warning))
}

/// A version belongs to one server. Carry its identity with the edit
/// through a rename preview, code action, or confirmation in a shell.
fn from_server(mut edit: WorkspaceEdit, server: u64) -> WorkspaceEdit {
    if edit.files.iter().any(|file| file.version.is_some()) {
        edit.server = Some(server);
    }
    edit
}

/// What was done with an edit across files.
#[derive(Default)]
struct Applied {
    /// The open documents that were changed.
    changed: Vec<u64>,
    /// The files that were written.
    written: Vec<String>,
    /// What could not be done, and why.
    failed: Vec<(String, String)>,
    /// The files that were made.
    created: Vec<String>,
    /// What was renamed: the name it had, the name it has, and the
    /// open document that went with it, if one did. A folder's
    /// renaming is here once for itself, with no document, unless
    /// documents were open in it: then once for each.
    renamed: Vec<(String, String, Option<u64>)>,
    /// The files and folders that were deleted.
    deleted: Vec<String>,
    /// What to ask before the edit is made, it having not been: it
    /// would lose something for good.
    asked: Option<(String, String)>,
}

impl Applied {
    /// What an answer or an event says of it. What an edit does to
    /// files themselves is said only where it did something.
    fn described(&self) -> Value {
        let failed: Vec<Value> = self
            .failed
            .iter()
            .map(|(path, why)| json!({"path": path, "why": why}))
            .collect();
        let mut said = json!({"changed": self.changed, "written": self.written, "failed": failed});
        if !self.created.is_empty() {
            said["created"] = json!(self.created);
        }
        if !self.renamed.is_empty() {
            said["renamed"] = self
                .renamed
                .iter()
                .map(|(from, to, doc)| json!({"from": from, "to": to, "doc": doc}))
                .collect();
        }
        if !self.deleted.is_empty() {
            said["deleted"] = json!(self.deleted);
        }
        if let Some((message, detail)) = &self.asked {
            said["asked"] = json!({"message": message, "detail": detail});
        }
        said
    }
}

/// Why what follows a failure was not done.
const NOT_REACHED: &str = "what was to be done before it could not be";

/// `path` with every folder above its last name followed to where it
/// really is, so that it can be set beside a document's path. The last
/// name is left as it is: a link is renamed or deleted itself, not
/// what it leads to.
fn settled(path: &Path) -> PathBuf {
    let Some(name) = path.file_name() else {
        return path.to_path_buf();
    };
    let mut above = path.parent().unwrap_or(Path::new("/")).to_path_buf();
    let mut below = Vec::new();
    // The nearest folder above that exists; what is under it is as
    // it was written.
    let real = loop {
        if let Ok(real) = drift_buffer::file::real_path(&above) {
            break real;
        }
        match (above.file_name(), above.parent()) {
            (Some(part), Some(parent)) => {
                below.push(part.to_os_string());
                above = parent.to_path_buf();
            }
            _ => break above.clone(),
        }
    };
    let mut whole = real;
    whole.extend(below.iter().rev());
    whole.join(name)
}

/// Whether there is a link at `path`, wherever it leads.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|found| found.file_type().is_symlink())
}

/// Whether there is anything at `path`, a link that leads nowhere
/// included.
fn is_there(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// A file's name, for a question.
fn name_of(path: &str) -> String {
    Path::new(path).file_name().map_or_else(
        || path.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[derive(PartialEq)]
struct ReviewPath {
    resolved: PathBuf,
    identity: Option<(u64, u64, u64, i64, i64)>,
    target: Option<file::FileStamp>,
}

fn review_paths(edit: &WorkspaceEdit) -> std::io::Result<Vec<ReviewPath>> {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt as _;
    edit.operations
        .iter()
        .flat_map(|op| std::iter::once(&op.path).chain(op.to.iter()))
        .chain(edit.files.iter().map(|f| &f.path))
        .map(|name| {
            let resolved = settled(Path::new(name));
            let identity = match resolved.symlink_metadata() {
                #[cfg(unix)]
                Ok(m) => Some((m.dev(), m.ino(), m.len(), m.ctime(), m.ctime_nsec())),
                #[cfg(windows)]
                Ok(_) => Some(drift_buffer::win_file::review_identity(&resolved, false)?),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(e),
            };
            let target = file::stamp(&resolved).ok();
            Ok(ReviewPath {
                resolved,
                identity,
                target,
            })
        })
        .collect()
}

/// What to ask before `edit` is made, if making it would lose
/// something for good: a file or folder it deletes, or one it makes
/// or renames another over.
fn question_before(edit: &WorkspaceEdit) -> Option<(String, String)> {
    let mut deleted = Vec::new();
    let mut overwritten = Vec::new();
    for operation in &edit.operations {
        match operation.kind {
            OperationKind::Delete => {
                if is_there(&settled(Path::new(&operation.path))) {
                    deleted.push(operation.path.clone());
                }
            }
            OperationKind::Create => {
                if operation.overwrite && is_there(&settled(Path::new(&operation.path))) {
                    overwritten.push(operation.path.clone());
                }
            }
            OperationKind::Rename => {
                if let Some(to) = &operation.to
                    && operation.overwrite
                    && is_there(&settled(Path::new(to)))
                {
                    overwritten.push(to.clone());
                }
            }
        }
    }
    let files = |count: usize| {
        if count == 1 {
            "1 file".to_owned()
        } else {
            format!("{count} files")
        }
    };
    let message = match (deleted.as_slice(), overwritten.as_slice()) {
        ([], []) => return None,
        ([one], []) => format!("Delete {}?", name_of(one)),
        ([], [one]) => format!("Overwrite {}?", name_of(one)),
        (deleted, []) => format!("Delete {}?", files(deleted.len())),
        ([], overwritten) => format!("Overwrite {}?", files(overwritten.len())),
        (deleted, overwritten) => format!(
            "Delete {} and overwrite {}?",
            files(deleted.len()),
            files(overwritten.len())
        ),
    };
    let mut detail = String::from("A language server's change ");
    if !deleted.is_empty() {
        detail += &format!("deletes {}", deleted.join(", "));
    }
    if !overwritten.is_empty() {
        if !deleted.is_empty() {
            detail += " and ";
        }
        detail += &format!("overwrites {}", overwritten.join(", "));
    }
    detail += ". This cannot be undone.";
    Some((message, detail))
}

impl Engine {
    /// Supply a missing server for the duration of this editor process.
    /// Only the embedding shell can register one. Explicit settings and
    /// every installed alternative in the language pack take precedence.
    pub fn supply_language_server(&mut self, name: &str, command: Vec<String>) {
        if command
            .first()
            .is_some_and(|s| Path::new(s).is_absolute() && is_program(Path::new(s)))
        {
            self.lsp.supplied.insert(name.to_owned(), command);
        }
    }

    /// The folder a server for the file at `path` serves: the open
    /// folder the file is in, the innermost if several; or for a file
    /// of no open folder, the project it is part of (the nearest folder
    /// above it that is one, short of the home folder); or else the
    /// folder the file is in.
    fn lsp_root(&self, path: &Path) -> PathBuf {
        let open = self
            .workspaces
            .values()
            .map(drift_workspace::Workspace::root)
            .filter(|root| path.starts_with(root))
            .max_by_key(|root| root.as_os_str().len());
        if let Some(open) = open {
            return open.to_path_buf();
        }
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let detectors = crate::workspace::detectors(self.languages.borrow().packs());
        drift_workspace::project_root_with(path, home.as_deref(), &detectors)
            .or_else(|| path.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("/"))
    }

    /// Shows document `id` to the server for its language, starting
    /// one if need be, and says which server that is, or which is
    /// missing.
    pub(crate) fn lsp_attach(&mut self, id: u64) -> Result<Value, CommandError> {
        let document = self.documents.get(&id).ok_or_else(|| {
            CommandError::new(
                "no_such_document",
                format!("there is no open document {id}"),
            )
        })?;
        let (Some(path), Some((language, _))) = (
            document.path().map(Path::to_path_buf),
            document.language.clone(),
        ) else {
            return Ok(json!({"server": null}));
        };
        let named = self
            .languages
            .borrow()
            .packs()
            .pack(&language)
            .map(|pack| pack.lsp.clone())
            .filter(|lsp| !lsp.servers.is_empty());
        let Some(named) = named else {
            return Ok(json!({"server": null}));
        };
        if let Some(server) = self
            .lsp
            .servers
            .iter()
            .find(|server| server.open.contains_key(&id))
        {
            return Ok(json!({"server": server.described()}));
        }
        let workspace = self.lsp_root(&path);
        let folders = self.lsp.folders(&workspace);
        // A Windows server may need an interpreter and a script. Try
        // the supplied command for the primary server only as a fallback.
        let fallback = (!self.lsp.supplied.is_empty()).then(|| &named.servers[0]);
        for (spec, managed) in named
            .servers
            .iter()
            .map(|s| (s, false))
            .chain(fallback.map(|s| (s, true)))
        {
            // As your settings say to start it, if they say.
            let overridden = self
                .lsp
                .mine
                .get(&spec.name)
                .and_then(|mine| mine.command.clone());
            let supplied;
            let command = if managed {
                if overridden.is_some() || spec.provide.is_none() {
                    continue;
                }
                let Some(cmd) = self.lsp.supplied_command(&spec.name, &spec.command) else {
                    continue;
                };
                supplied = cmd;
                &supplied
            } else {
                overridden.as_ref().unwrap_or(&spec.command)
            };
            let Some(program) = find_program(&command[0], &workspace, &folders) else {
                continue;
            };
            self.lsp
                .missing
                .retain(|missing| missing.language != language);
            let arguments = command[1..].to_vec();
            let root = path
                .ancestors()
                .skip(1)
                .take_while(|folder| folder.starts_with(&workspace))
                .find(|folder| {
                    spec.root_markers
                        .iter()
                        .any(|name| folder.join(name).is_file())
                })
                .unwrap_or(&workspace);
            let running = self.lsp.servers.iter().position(|server| {
                server.program == program
                    && server.arguments == arguments
                    && server.workspace == workspace
                    && server.root == root
            });
            let index = match running {
                Some(index) => index,
                None => match self.lsp.start(
                    &spec.name,
                    program,
                    arguments,
                    (workspace.clone(), root.to_path_buf()),
                    &folders,
                    (overridden, spec.settings.clone()),
                ) {
                    Ok(index) => index,
                    Err(error) => {
                        return Ok(json!({
                            "server": null,
                            "problem": format!("{} could not be started: {error}", spec.name),
                        }));
                    }
                },
            };
            let server = &mut self.lsp.servers[index];
            // One that is to be started again is shown it then.
            if (server.is_there() || server.again_at.is_some())
                && let Some(document) = self.documents.get(&id)
            {
                server.show(document, &named.language_id);
            }
            let described = server.described();
            // What it found wrong with the file before it was open.
            let known = self.lsp.servers[index]
                .problems
                .get(path.to_string_lossy().as_ref())
                .cloned();
            if let (Some(known), Some(document)) = (known, self.documents.get_mut(&id)) {
                document.set_problems(known);
            }
            return Ok(json!({"server": described}));
        }
        // None of them is here. The first is the one to get.
        let first = &named.servers[0];
        let yours = self
            .lsp
            .mine
            .get(&first.name)
            .and_then(|mine| mine.command.clone());
        let missing = Missing {
            name: first.name.clone(),
            language: language.clone(),
            program: yours.as_ref().unwrap_or(&first.command)[0].clone(),
            install: first.install.clone(),
            provide: first.provide.clone().filter(|_| yours.is_none()),
        };
        let described = missing.described();
        self.lsp
            .missing
            .retain(|missing| missing.language != language);
        self.lsp.missing.push(missing);
        Ok(json!({"server": null, "missing": described}))
    }

    /// Which server document `id` can be asked about, or why there is
    /// none.
    fn lsp_server_of(&self, id: u64) -> Result<usize, CommandError> {
        let shown = |server: &&Server| server.open.contains_key(&id);
        if let Some(index) = self
            .lsp
            .servers
            .iter()
            .position(|server| shown(&server) && server.is_there())
        {
            return Ok(index);
        }
        let why = if let Some(server) = self.lsp.servers.iter().find(shown) {
            match server.client.state() {
                State::Failed(why) => format!("{} is not running: {why}", server.name),
                _ => format!("{} is not running", server.name),
            }
        } else if let Some(missing) = self
            .documents
            .get(&id)
            .and_then(|document| document.language.as_ref())
            .and_then(|(language, _)| {
                self.lsp
                    .missing
                    .iter()
                    .find(|missing| missing.language == *language)
            })
        {
            match &missing.install {
                Some(install) => format!(
                    "{} is not installed ({} was not found). To get it: {install}",
                    missing.name, missing.program
                ),
                None => format!(
                    "{} is not installed ({} was not found)",
                    missing.name, missing.program
                ),
            }
        } else {
            "no language server has been shown this document".to_owned()
        };
        Err(CommandError::new("no_server", why))
    }

    /// A document is about to close: its servers are told.
    pub(crate) fn lsp_closing(&mut self, id: u64) {
        for server in &mut self.lsp.servers {
            server.close(id);
        }
    }

    /// Document `id` has been saved; `before` is the path it had.
    pub(crate) fn lsp_saved(&mut self, id: u64, before: Option<&Path>) {
        let Some(document) = self.documents.get(&id) else {
            return;
        };
        // A folder's settings for its servers: they are told.
        if document
            .path()
            .is_some_and(|path| path.ends_with(FOLDER_SETTINGS))
        {
            self.lsp_settle();
        }
        let Some(document) = self.documents.get(&id) else {
            return;
        };
        if !self
            .lsp
            .servers
            .iter()
            .any(|server| server.open.contains_key(&id))
        {
            return;
        }
        if document.path() == before {
            for server in &mut self.lsp.servers {
                let Some(uri) = server.open.get(&id).map(|shown| shown.uri.clone()) else {
                    continue;
                };
                // What was typed is told before the save is.
                server.tell(document);
                server.client.notify(
                    "textDocument/didSave",
                    json!({"textDocument": {"uri": uri}}),
                );
            }
        } else {
            // Another name is another document, to a server.
            self.lsp_closing(id);
            let _ = self.lsp_attach(id);
        }
    }

    /// Works out every running server's settings again, and tells each
    /// one whose settings are no longer what it was told.
    fn lsp_settle(&mut self) {
        for index in 0..self.lsp.servers.len() {
            if !self.lsp.servers[index].is_there() {
                continue;
            }
            let (name, root, pack) = {
                let server = &self.lsp.servers[index];
                (
                    server.name.clone(),
                    server.workspace.clone(),
                    server.pack.clone(),
                )
            };
            let settings = self.lsp.settings_for(&name, &root, &pack);
            let server = &mut self.lsp.servers[index];
            if settings != server.settings {
                server.settings = settings;
                server.client.notify(
                    "workspace/didChangeConfiguration",
                    json!({"settings": server.settings}),
                );
            }
        }
    }

    /// Your settings file is at `file`, and may have changed: it is
    /// read again. A server whose settings changed is told; one that
    /// is now to be started another way is let go and started that way,
    /// with what it had been shown.
    fn lsp_settings_read(&mut self, file: &Path) {
        let (mine, wrong) = read_settings(file);
        self.lsp_settings_are(mine, wrong);
    }

    /// Your settings for servers are in the settings database
    /// (`config.open`), each server an entry of kind `server`, and may
    /// have changed: they are read again, as a file's are.
    fn lsp_settings_kept(&mut self) -> Result<(), CommandError> {
        let mut mine = BTreeMap::new();
        let mut wrong = Vec::new();
        for (name, said) in self.config_entries("server")? {
            let server = said_of(&name, &said, "your settings", &mut wrong);
            mine.insert(name, server);
        }
        self.lsp_settings_are(mine, wrong);
        Ok(())
    }

    /// Your settings of each server are now `mine`.
    fn lsp_settings_are(&mut self, mine: BTreeMap<String, ServerSettings>, wrong: Vec<String>) {
        self.lsp.say_wrong(wrong);
        self.lsp.mine = mine;
        let another_way: Vec<u64> = self
            .lsp
            .servers
            .iter()
            .filter(|server| {
                let now = self
                    .lsp
                    .mine
                    .get(&server.name)
                    .and_then(|mine| mine.command.as_ref());
                now != server.overridden.as_ref()
            })
            .map(|server| server.id)
            .collect();
        let shown: Vec<u64> = self
            .lsp
            .servers
            .iter()
            .filter(|server| another_way.contains(&server.id))
            .flat_map(|server| server.open.keys().copied())
            .collect();
        self.lsp
            .stop_where(|server| another_way.contains(&server.id));
        for id in shown {
            let _ = self.lsp_attach(id);
        }
        self.lsp_settle();
    }

    /// A folder is closing: the servers started for it are let go.
    pub(crate) fn lsp_folder_closing(&mut self, root: &Path) {
        self.lsp.stop_where(|server| server.workspace == root);
    }

    /// Makes an edit across files: to what is open, in place and as one
    /// step each; to what is not, on disk; and what it does to files
    /// themselves, each in its turn.
    ///
    /// An edit that would lose something for good, by deleting a file
    /// or putting one over another, is not made unless `confirmed`
    /// says it was asked about: none of it, and what comes back is the
    /// question.
    ///
    /// Once something cannot be done to a file itself, nothing after
    /// it is done: what follows was written for a folder in which it
    /// had been.
    fn lsp_apply(&mut self, edit: &WorkspaceEdit, confirmed: bool) -> Applied {
        let mut applied = Applied::default();
        // Validate the entire batch before even the first file operation.
        // Recheck on confirmation, including edits not yet sent by didChange.
        for file in &edit.files {
            let Some(version) = file.version else {
                continue;
            };
            let real = drift_buffer::file::real_path(&file.path)
                .unwrap_or_else(|_| PathBuf::from(&file.path));
            let current = self
                .lsp
                .servers
                .iter()
                .find(|server| Some(server.id) == edit.server)
                .is_some_and(|server| {
                    self.documents.values().any(|doc| {
                        doc.path() == Some(real.as_path())
                            && server.open.get(&doc.id).is_some_and(|shown| {
                                shown.version == version
                                    && shown.stamp == doc.text_stamp()
                                    && shown.uri == file_uri(&real)
                            })
                    })
                });
            if !current {
                applied.failed.push((
                    file.path.clone(),
                    format!("document version {version} is no longer current for this server"),
                ));
            }
        }
        if !applied.failed.is_empty() {
            return applied;
        }
        // Treat confirmation as a single use of a particular reviewed request.
        // A late second response must not authorize the next pending edit.
        if confirmed
            && !self.lsp.approval.take().is_some_and(|(request, paths)| {
                request == json!(edit) && review_paths(edit).ok().as_ref() == Some(&paths)
            })
        {
            applied.failed.push((
                String::new(),
                "The files changed during review. Request the edit again.".into(),
            ));
            return applied;
        }
        if !confirmed && let Some(asked) = question_before(edit) {
            match review_paths(edit) {
                Ok(paths) => {
                    self.lsp.approval = Some((json!(edit), paths));
                    applied.asked = Some(asked);
                }
                Err(e) => applied.failed.push((String::new(), e.to_string())),
            }
            return applied;
        }
        // Fail before a destructive resource operation for text failures
        // that can already be determined. A prior create/rename may supply
        // a different buffer, so check those edits in sequence below.
        if edit
            .operations
            .iter()
            .any(|op| op.overwrite || matches!(op.kind, OperationKind::Delete))
        {
            for (index, file) in edit.files.iter().enumerate() {
                if edit.operations.iter().any(|op| {
                    op.before <= index
                        && (op.path == file.path || op.to.as_ref() == Some(&file.path))
                }) || edit.files[..index]
                    .iter()
                    .any(|prior| prior.path == file.path)
                {
                    continue;
                }
                let path = Path::new(&file.path);
                let real = drift_buffer::file::real_path(path).unwrap_or_else(|_| path.to_owned());
                let source = if let Some(doc) = self
                    .documents
                    .values()
                    .find(|d| d.path() == Some(real.as_path()))
                {
                    Some(doc.buffer.text().clone())
                } else {
                    file::load(path)
                        .ok()
                        .filter(|v| {
                            !v.is_binary
                                && path.metadata().is_ok_and(|m| !m.permissions().readonly())
                        })
                        .map(|v| v.text)
                };
                if !source.is_some_and(|rope| {
                    let edits = in_bytes(&rope, &file.edits);
                    Buffer::from_rope(rope).apply_edits(edits)
                }) {
                    applied.failed.push((
                        file.path.clone(),
                        "Cannot apply this text edit. No files were changed.".into(),
                    ));
                    applied.failed.extend(
                        edit.operations
                            .iter()
                            .map(|operation| (operation.path.clone(), NOT_REACHED.to_owned())),
                    );
                    return applied;
                }
            }
        }
        let mut operations = edit.operations.iter().peekable();
        let mut stopped = false;
        for index in 0..=edit.files.len() {
            while let Some(operation) = operations.next_if(|next| next.before <= index) {
                if stopped {
                    applied
                        .failed
                        .push((operation.path.clone(), NOT_REACHED.to_owned()));
                } else if let Err(why) = self.lsp_operate(operation, &mut applied) {
                    applied.failed.push((operation.path.clone(), why));
                    stopped = true;
                }
            }
            let Some(file) = edit.files.get(index) else {
                break;
            };
            if stopped {
                applied
                    .failed
                    .push((file.path.clone(), NOT_REACHED.to_owned()));
                continue;
            }
            let path = Path::new(&file.path);
            let real = drift_buffer::file::real_path(path).unwrap_or_else(|_| path.to_path_buf());
            if let Some(document) = self
                .documents
                .values_mut()
                .find(|document| document.path() == Some(real.as_path()))
            {
                if document.apply_text_edits(&file.edits) {
                    if !applied.changed.contains(&document.id) {
                        applied.changed.push(document.id);
                    }
                } else {
                    stopped = !edit.operations.is_empty();
                    applied
                        .failed
                        .push((file.path.clone(), NOT_MADE.to_owned()));
                }
                continue;
            }
            match rewrite(&real, &file.edits) {
                Ok(()) => {
                    if !applied.written.contains(&file.path) {
                        applied.written.push(file.path.clone());
                    }
                }
                Err(why) => {
                    stopped = !edit.operations.is_empty();
                    applied.failed.push((file.path.clone(), why));
                }
            }
        }
        for wanted in &edit.unsupported {
            applied.failed.push((
                wanted.clone(),
                "drift changes only files, and this is not one".to_owned(),
            ));
        }
        applied.changed.sort_unstable();
        applied
    }

    /// Does one thing to a file itself, and says in `applied` what it
    /// did. An error is why it could not.
    fn lsp_operate(
        &mut self,
        operation: &FileOperation,
        applied: &mut Applied,
    ) -> Result<(), String> {
        let said = |error: std::io::Error| error.to_string();
        let path = settled(Path::new(&operation.path));
        match operation.kind {
            OperationKind::Create => {
                if is_there(&path) && !operation.overwrite {
                    return if operation.ignore_if_exists {
                        Ok(())
                    } else {
                        Err("it is already there".to_owned())
                    };
                }
                // A link is written through: what is open is of the
                // file it leads to.
                let real = drift_buffer::file::real_path(&path).unwrap_or_else(|_| path.clone());
                let open = self.lsp_open_of(&real, false);
                if let Some(why) = self.lsp_held(&open) {
                    return Err(why);
                }
                if let Some(folder) = path.parent() {
                    fs::create_dir_all(folder).map_err(said)?;
                }
                fs::write(&path, "").map_err(said)?;
                applied.created.push(operation.path.clone());
                // What it had is gone from the file, and so from it:
                // what follows is written in the file as it is now.
                self.lsp_read_again(&open, applied);
            }
            OperationKind::Rename => {
                let Some(wanted) = &operation.to else {
                    return Err("it was not said what to rename it to".to_owned());
                };
                let to = settled(Path::new(wanted));
                if !is_there(&path) {
                    return Err("it is not there".to_owned());
                }
                if is_there(&to) && !operation.overwrite {
                    return if operation.ignore_if_exists {
                        Ok(())
                    } else {
                        Err(format!("{wanted} is already there"))
                    };
                }
                // Where it really was, to find what is open of it. A
                // link is moved itself and not what it leads to, so
                // nothing open goes with it: a document is of the file
                // as it really is, never of a link.
                let link = is_link(&path);
                let before = if link {
                    path.clone()
                } else {
                    drift_buffer::file::real_path(&path).unwrap_or_else(|_| path.clone())
                };
                // What is open where it is going is of a file it takes
                // the place of: one document to a file, and nothing
                // unsaved lost.
                let replaced: Vec<u64> = self
                    .lsp_open_of(&to, true)
                    .into_iter()
                    .filter(|id| {
                        self.documents
                            .get(id)
                            .and_then(Document::path)
                            .is_none_or(|had| !had.starts_with(&before))
                    })
                    .collect();
                if let Some(why) = self.lsp_held(&replaced) {
                    return Err(why);
                }
                if !replaced.is_empty() && !self.lsp_open_of(&before, true).is_empty() {
                    return Err(format!(
                        "{} is open, and so is {}, which it would take the place of: close one first",
                        name_of(&operation.path),
                        name_of(wanted)
                    ));
                }
                if let Some(folder) = to.parent() {
                    fs::create_dir_all(folder).map_err(said)?;
                }
                fs::rename(&path, &to).map_err(said)?;
                let after = if link {
                    to
                } else {
                    drift_buffer::file::real_path(&to).unwrap_or(to)
                };
                self.lsp_read_again(&replaced, applied);
                let moved = self.lsp_follow(&before, &after);
                if moved.is_empty() {
                    applied
                        .renamed
                        .push((operation.path.clone(), wanted.clone(), None));
                }
                for (id, from, to) in moved {
                    applied.renamed.push((
                        from.to_string_lossy().into_owned(),
                        to.to_string_lossy().into_owned(),
                        Some(id),
                    ));
                }
            }
            OperationKind::Delete => {
                let Ok(found) = fs::symlink_metadata(&path) else {
                    return if operation.ignore_if_not_exists {
                        Ok(())
                    } else {
                        Err("it is not there".to_owned())
                    };
                };
                if !found.is_dir() {
                    fs::remove_file(&path).map_err(said)?;
                } else if operation.recursive {
                    fs::remove_dir_all(&path).map_err(said)?;
                } else {
                    fs::remove_dir(&path).map_err(|error| {
                        format!("it is a folder, and the change does not say to delete what is in it ({error})")
                    })?;
                }
                applied.deleted.push(operation.path.clone());
            }
        }
        Ok(())
    }

    /// The documents open of the file at `path` as it really is, in
    /// the order of their ids; with `within`, those of a file in the
    /// folder at `path` too.
    fn lsp_open_of(&self, path: &Path, within: bool) -> Vec<u64> {
        let mut open: Vec<u64> = self
            .documents
            .values()
            .filter(|document| {
                document
                    .path()
                    .is_some_and(|had| had == path || (within && had.starts_with(path)))
            })
            .map(|document| document.id)
            .collect();
        open.sort_unstable();
        open
    }

    /// Why the files of the documents `open` may not have another put
    /// in their place, if they may not: what would be lost.
    fn lsp_held(&self, open: &[u64]) -> Option<String> {
        open.iter().find_map(|id| {
            let document = self.documents.get(id)?;
            let name = document
                .path()
                .and_then(Path::file_name)
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
            if document.buffer.is_dirty() {
                Some(format!(
                    "{name} is open with changes that are not saved, which it would lose"
                ))
            } else if matches!(document.load, Some(Load::Running(_))) {
                Some(format!("{name} is open and still being read"))
            } else {
                None
            }
        })
    }

    /// Reads again the files of the documents `open`, which another has
    /// taken the place of; says in `applied` of one that could not be.
    fn lsp_read_again(&mut self, open: &[u64], applied: &mut Applied) {
        for id in open {
            let Some(document) = self.documents.get_mut(id) else {
                continue;
            };
            if let Err(error) = reload(document) {
                let path = document
                    .path()
                    .map_or_else(String::new, |path| path.to_string_lossy().into_owned());
                applied.failed.push((path, error.message));
            }
        }
    }

    /// The file or folder at `before` is now at `after`: every open
    /// document that was that file, or a file in that folder, is of
    /// the file where it is now, with its text and what is unsaved in
    /// it as they were. Each one's id, the path it had, and the path it
    /// has, in the order of the ids.
    fn lsp_follow(&mut self, before: &Path, after: &Path) -> Vec<(u64, PathBuf, PathBuf)> {
        let mut moved: Vec<(u64, PathBuf, PathBuf)> = self
            .documents
            .values()
            .filter_map(|document| {
                let had = document.path()?;
                let under = had.strip_prefix(before).ok()?;
                let has = if under.as_os_str().is_empty() {
                    after.to_path_buf()
                } else {
                    after.join(under)
                };
                Some((document.id, had.to_path_buf(), has))
            })
            .collect();
        moved.sort_by_key(|(id, _, _)| *id);
        for (id, had, has) in &moved {
            let _ = self.with_languages(*id, |document, languages| {
                if let Some(file) = &mut document.file {
                    file.path.clone_from(has);
                }
                // Its name may have changed, and with it what it is.
                document.detect_language(languages);
            });
            // Another name is another document, to a server.
            self.lsp_saved(*id, Some(had));
        }
        moved
    }

    /// Takes in what has happened: tells the servers what was typed,
    /// hears what they have said, and gives up on what has taken too
    /// long.
    fn lsp_pump(&mut self) {
        let now = Instant::now();
        for index in 0..self.lsp.servers.len() {
            if self.lsp.servers[index].again_at.is_some_and(|at| at <= now) {
                self.lsp_start_again(index);
            }
        }
        for server in &mut self.lsp.servers {
            if !server.is_there() {
                continue;
            }
            let shown: Vec<u64> = server.open.keys().copied().collect();
            for id in shown {
                if let Some(document) = self.documents.get(&id) {
                    server.tell(document);
                }
            }
        }
        for index in 0..self.lsp.servers.len() {
            for event in self.lsp.servers[index].client.poll() {
                self.lsp_took(index, event);
            }
        }
        // What the names are, asked of each server that says, for each
        // document it has been shown text of since it was last asked:
        // one asking at a time for each.
        for index in 0..self.lsp.servers.len() {
            let server = &mut self.lsp.servers[index];
            if !server.gives_tokens() {
                continue;
            }
            let server_id = server.id;
            let wanting: Vec<u64> = server
                .open
                .iter()
                .filter(|(_, shown)| shown.wants_tokens)
                .map(|(id, _)| *id)
                .collect();
            for id in wanting {
                let asked_already = self.lsp.requests.values().any(|asked| {
                    asked.server == server_id && asked.doc == Some(id) && asked.what == What::Tokens
                });
                let Some(document) = self.documents.get(&id) else {
                    continue;
                };
                if asked_already {
                    continue;
                }
                let server = &mut self.lsp.servers[index];
                let Some(shown) = server.open.get_mut(&id) else {
                    continue;
                };
                shown.wants_tokens = false;
                let params = json!({"textDocument": {"uri": shown.uri}});
                let client_id = server.client.request(What::Tokens.method(), params);
                self.lsp.asked(
                    server_id,
                    client_id,
                    What::Tokens,
                    Some(id),
                    Some(document.text_stamp()),
                    None,
                );
            }
        }
        let timeout = self.lsp.timeout;
        let late: Vec<u64> = self
            .lsp
            .requests
            .iter()
            .filter(|(_, asked)| asked.since.elapsed() > timeout)
            .map(|(request, _)| *request)
            .collect();
        for request in late {
            let Some(asked) = self.lsp.requests.remove(&request) else {
                continue;
            };
            if let Some(server) = self.lsp.server_by_id(asked.server) {
                server.client.cancel(asked.client_id);
            }
            if asked.what == What::Tokens {
                // Nobody asked but the engine.
                continue;
            }
            self.lsp.events.push_back(json!({
                "type": "answer",
                "request": request,
                "what": asked.what.name(),
                "doc": asked.doc,
                "error": "the server took too long to answer",
            }));
        }
    }

    /// Starts server number `index` again, having gone without being
    /// told to, and shows it what it had been shown, as it is now.
    fn lsp_start_again(&mut self, index: usize) {
        let folders = self.lsp.folders(&self.lsp.servers[index].workspace);
        let server = &mut self.lsp.servers[index];
        server.again_at = None;
        match spawn(
            &server.program,
            &server.arguments,
            &server.root,
            &folders,
            &server.settings,
        ) {
            Ok(client) => {
                server.client = client;
                if !server.settings.is_null() {
                    server.client.notify(
                        "workspace/didChangeConfiguration",
                        json!({"settings": server.settings}),
                    );
                }
                let shown: Vec<(u64, String)> = std::mem::take(&mut server.open)
                    .into_iter()
                    .map(|(id, shown)| (id, shown.language))
                    .collect();
                for (id, language) in shown {
                    if let Some(document) = self.documents.get(&id) {
                        server.show(document, &language);
                    }
                }
            }
            Err(error) => {
                let (id, name) = (server.id, server.name.clone());
                self.lsp.events.push_back(json!({
                    "type": "server", "id": id, "name": name, "state": "failed",
                    "message": format!("it could not be started again: {error}"),
                }));
            }
        }
    }

    /// Takes in one thing from server number `index`.
    fn lsp_took(&mut self, index: usize, event: Event) {
        let (server_id, name) = {
            let server = &self.lsp.servers[index];
            (server.id, server.name.clone())
        };
        match event {
            Event::Ready => {
                // It has said how it counts: what was waiting for that
                // is sent, unless it has been called off since.
                for waiting in std::mem::take(&mut self.lsp.servers[index].waiting) {
                    if !self.lsp.requests.contains_key(&waiting.request) {
                        continue;
                    }
                    let client_id = self.lsp_send(index, waiting.what, waiting.params);
                    if let Some(asked) = self.lsp.requests.get_mut(&waiting.request) {
                        asked.client_id = client_id;
                    }
                }
                self.lsp.events.push_back(json!({
                    "type": "server", "id": server_id, "name": name, "state": "running",
                }));
            }
            Event::Exited { message } => {
                // Gone without being told to: started again, after a
                // while that is longer each time, unless it has gone
                // too often lately.
                // What was waiting for it to say how it counts will
                // not be answered.
                for waiting in std::mem::take(&mut self.lsp.servers[index].waiting) {
                    if let Some(asked) = self.lsp.requests.remove(&waiting.request) {
                        self.lsp_answered(
                            waiting.request,
                            json!({
                                "type": "answer",
                                "request": waiting.request,
                                "what": asked.what.name(),
                                "doc": asked.doc,
                                "error": message,
                            }),
                        );
                    }
                }
                let server = &mut self.lsp.servers[index];
                server.progress.clear();
                let now = Instant::now();
                server
                    .exits
                    .retain(|went| now.duration_since(*went) < EXITS_KEPT);
                server.exits.push(now);
                let times = server.exits.len();
                let state = if times <= MOST_STARTS_AGAIN {
                    let exponent = u32::try_from(times - 1).unwrap_or(u32::MAX);
                    server.again_at = Some(now + START_AGAIN_AFTER * 2_u32.pow(exponent));
                    "starting"
                } else {
                    "failed"
                };
                self.lsp.events.push_back(json!({
                    "type": "server", "id": server_id, "name": name, "state": state,
                    "message": message,
                }));
            }
            Event::Response { id, result } => {
                let Some(request) = self
                    .lsp
                    .requests
                    .iter()
                    .find(|(_, asked)| asked.server == server_id && asked.client_id == id)
                    .map(|(request, _)| *request)
                else {
                    return;
                };
                let Some(asked) = self.lsp.requests.remove(&request) else {
                    return;
                };
                if asked.what == What::Tokens {
                    self.lsp_colored(index, &asked, result.ok().as_ref());
                    return;
                }
                let mut answer = json!({
                    "type": "answer",
                    "request": request,
                    "what": asked.what.name(),
                    "doc": asked.doc,
                });
                match result {
                    Ok(value) => {
                        if asked.what == What::Completion {
                            self.lsp.listed = Some(Listed {
                                request,
                                server: asked.server,
                                items: read::completion_sources(&value),
                                about: asked.about.clone(),
                            });
                        }
                        answer["result"] = self.lsp_result(&asked, &value);
                    }
                    Err(error) => answer["error"] = json!(error.message),
                }
                self.lsp_answered(request, answer);
            }
            Event::Notification { method, params } => self.lsp_told(index, &method, &params),
            Event::Request { id, method, params } => {
                let answer = self.lsp_asked(index, &method, &params);
                self.lsp.servers[index].client.respond(&id, answer);
            }
        }
    }

    /// The answer to `request`: kept, if the engine asked it for itself,
    /// and told to the shell if not.
    fn lsp_answered(&mut self, request: u64, answer: Value) {
        if self.lsp.kept.remove(&request) {
            self.lsp.kept_answers.insert(request, answer);
        } else {
            self.lsp.events.push_back(answer);
        }
    }

    /// Asks the server of document `id` where the name at `line` and
    /// `column` (UTF-16, from 0) is defined, for the engine itself: the
    /// answer is kept for [`Engine::lsp_kept_answer`].
    pub(crate) fn lsp_ask_definition(
        &mut self,
        id: u64,
        line: u64,
        column: u64,
    ) -> Result<u64, CommandError> {
        let asked = ask(
            self,
            json!({"doc": id, "line": line, "column": column}),
            What::Definition,
        )?;
        let request = asked["request"].as_u64().unwrap_or_default();
        self.lsp.kept.insert(request);
        Ok(request)
    }

    /// The answer to a request [`Engine::lsp_ask_definition`] made, once
    /// there is one: the places it names, by their whole paths, or None
    /// for an error.
    pub(crate) fn lsp_kept_answer(
        &mut self,
        request: u64,
    ) -> Option<Option<Vec<(String, u64, u64)>>> {
        let answer = self.lsp.kept_answers.remove(&request)?;
        if answer.get("error").is_some_and(|error| !error.is_null()) {
            return Some(None);
        }
        let places = answer["result"]["locations"]
            .as_array()
            .map(|places| {
                places
                    .iter()
                    .filter_map(|place| {
                        Some((
                            place["path"].as_str()?.to_owned(),
                            place["line"].as_u64()?,
                            place["column"].as_u64()?,
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(Some(places))
    }

    /// Forgets the engine's own requests that were not answered.
    pub(crate) fn lsp_forget_kept(&mut self, requests: &[u64]) {
        for request in requests {
            self.lsp.kept.remove(request);
            self.lsp.kept_answers.remove(request);
            self.lsp.requests.remove(request);
        }
    }

    /// Lets every server see what it should and say what it has.
    pub(crate) fn lsp_pump_now(&mut self) {
        self.lsp_pump();
    }

    /// Server number `index` has said what the names in a document
    /// are, or that it cannot.
    fn lsp_colored(&mut self, index: usize, asked: &Asked, answer: Option<&Value>) {
        let (Some(id), Some(answer)) = (asked.doc, answer) else {
            return;
        };
        let Some(document) = self.documents.get_mut(&id) else {
            return;
        };
        let server = &mut self.lsp.servers[index];
        if asked.at != Some(document.text_stamp()) {
            // About text that has since changed: asked again, of the
            // text as it is.
            if let Some(shown) = server.open.get_mut(&id) {
                shown.wants_tokens = true;
            }
            return;
        }
        let legend = &server.client.capabilities()["semanticTokensProvider"]["legend"];
        let mut tokens = read::semantic_tokens(answer, legend);
        if tokens.len() > MOST_TOKENS {
            return;
        }
        // Where each is and how long, counted the editor's way.
        let counted = server.encoding();
        if counted != Encoding::Utf16 {
            let text = document.buffer.text();
            for token in &mut tokens {
                let recounted = |column: u64| {
                    columns::column(text, token.line, column, counted, Encoding::Utf16)
                };
                let (start, end) = (
                    recounted(token.column),
                    recounted(token.column.saturating_add(token.length)),
                );
                token.column = start;
                token.length = end.saturating_sub(start);
            }
        }
        document.set_tokens(&tokens);
        self.lsp
            .events
            .push_back(json!({"type": "tokens", "doc": id}));
    }

    /// Asks server number `index` for `what` with `params`, whose
    /// places are counted the editor's way, and answers with the
    /// request's number. The places are counted the server's way as
    /// they are sent: now, if it has said how it counts, and when it
    /// has, if not. `at` and `doc` are as `Lsp::asked` takes them.
    fn lsp_request(
        &mut self,
        index: usize,
        what: What,
        params: Value,
        doc: Option<u64>,
        at: Option<(u64, u64)>,
    ) -> Value {
        // The file a place in the answer is in, unless it says.
        let about = params["textDocument"]["uri"]
            .as_str()
            .or_else(|| params["item"]["uri"].as_str())
            .map(str::to_owned);
        let server = &self.lsp.servers[index];
        let server_id = server.id;
        if *server.client.state() == State::Starting {
            let asked = self.lsp.asked(server_id, 0, what, doc, at, about);
            let request = self.lsp.last_request;
            self.lsp.servers[index].waiting.push(Waiting {
                request,
                what,
                params,
            });
            return asked;
        }
        let client_id = self.lsp_send(index, what, params);
        self.lsp.asked(server_id, client_id, what, doc, at, about)
    }

    /// Sends server number `index` a request for `what` with `params`,
    /// each place in them counted its way, and answers with the
    /// client's number for it.
    fn lsp_send(&mut self, index: usize, what: What, mut params: Value) -> u64 {
        // A place asked about, a stretch asked about, and a function
        // asked about. What else there is (what is wrong, a
        // completion, a command) is the server's own, as it gave it.
        if !matches!(what, What::ResolveCompletion | What::Execute) {
            let about = params["textDocument"]["uri"].as_str().map(str::to_owned);
            for part in ["position", "range", "item"] {
                if let Some(places) = params.get(part).cloned() {
                    params[part] = self.lsp_recounted(index, places, about.as_deref(), false);
                }
            }
        }
        self.lsp.servers[index]
            .client
            .request(what.method(), params)
    }

    /// `value`, which holds places, with each column counted again:
    /// the editor's way, if `from_server` (it is something server
    /// number `index` said), and the server's way if not (it is to be
    /// sent to it). A place is in the file `value` says it is in, or in
    /// the one at `about`; an open file's text is as it is in the
    /// editor, and another's as it is on disk. Nothing is read for a
    /// server that counts as the editor does.
    fn lsp_recounted(
        &self,
        index: usize,
        mut value: Value,
        about: Option<&str>,
        from_server: bool,
    ) -> Value {
        let counted = self.lsp.servers[index].encoding();
        if counted == Encoding::Utf16 {
            return value;
        }
        let (from, to) = if from_server {
            (counted, Encoding::Utf16)
        } else {
            (Encoding::Utf16, counted)
        };
        let mut texts = Texts::new(|uri: &str| {
            let path = uri_path(uri)?;
            let open = self
                .documents
                .values()
                .find(|document| document.path() == Some(path.as_path()))
                .map(|document| document.buffer.text().clone());
            open.or_else(|| {
                file::load(&path)
                    .ok()
                    .filter(|loaded| !loaded.is_binary)
                    .map(|loaded| loaded.text)
            })
        });
        columns::recount(&mut value, about, from, to, &mut texts);
        value
    }

    /// `places`, each with the line it is on, to show: as the text is
    /// in the editor for a file that is open, and as it is on disk for
    /// one that is not.
    fn lsp_shown(&self, places: &[Location]) -> Vec<Value> {
        // Each file that is not open is read once.
        let mut read: HashMap<&str, Option<Rope>> = HashMap::new();
        places
            .iter()
            .map(|place| {
                let path = Path::new(&place.path);
                let open = self
                    .documents
                    .values()
                    .find(|document| document.path() == Some(path))
                    .map(|document| document.buffer.text());
                let text = match open {
                    Some(text) => Some(text),
                    None => read
                        .entry(place.path.as_str())
                        .or_insert_with(|| {
                            file::load(path)
                                .ok()
                                .filter(|loaded| !loaded.is_binary)
                                .map(|loaded| loaded.text)
                        })
                        .as_ref(),
                };
                let around =
                    text.and_then(|text| line_around(text, place.span.line, place.span.column));
                let mut shown = to_json(place);
                shown["text"] = json!(around.as_ref().map(|(line, _)| line));
                shown["text_column"] = json!(around.as_ref().map(|(_, column)| column));
                shown
            })
            .collect()
    }

    /// What a server answered, in drift's shape for what was asked.
    fn lsp_result(&mut self, asked: &Asked, value: &Value) -> Value {
        let server = asked.server;
        // Every place in it, counted the editor's way from here on.
        let recounted;
        let value = match self
            .lsp
            .servers
            .iter()
            .position(|running| running.id == server)
        {
            // Nothing is copied for a server that counts as the editor
            // does.
            Some(index)
                if asked.what != What::Execute
                    && self.lsp.servers[index].encoding() != Encoding::Utf16 =>
            {
                recounted = self.lsp_recounted(index, value.clone(), asked.about.as_deref(), true);
                &recounted
            }
            _ => value,
        };
        let whose = |described: Value| {
            let mut described = described;
            described["server"] = json!(server);
            described
        };
        let calls = |calls: Vec<read::Call>| {
            let calls: Vec<Value> = calls
                .iter()
                .map(|call| {
                    let mut call = to_json(call);
                    call["item"]["server"] = json!(server);
                    call
                })
                .collect();
            json!({"calls": calls})
        };
        match asked.what {
            What::Hover => to_json(&read::hover(value)),
            What::Definition | What::TypeDefinition | What::Implementation | What::References => {
                json!({"locations": self.lsp_shown(&read::locations(value))})
            }
            What::Completion => to_json(&read::completions(value)),
            What::ResolveCompletion => to_json(&read::resolved(value)),
            What::SignatureHelp => to_json(&read::signature_help(value)),
            What::Rename => json!({"edit": from_server(read::workspace_edit(value), server)}),
            What::CodeActions => {
                let actions: Vec<Value> = read::code_actions(value)
                    .into_iter()
                    .map(|mut action| {
                        action.edit = action.edit.map(|edit| from_server(edit, server));
                        whose(to_json(&action))
                    })
                    .collect();
                json!({"actions": actions})
            }
            What::Format => {
                // Good only for the text it was asked about.
                let edits = read::text_edits(value);
                let applied = asked
                    .doc
                    .and_then(|id| self.documents.get_mut(&id))
                    .is_some_and(|document| {
                        asked.at == Some(document.text_stamp()) && document.apply_text_edits(&edits)
                    });
                json!({"applied": applied, "edits": edits.len()})
            }
            What::CallHierarchy => {
                let items: Vec<Value> = read::call_items(value)
                    .iter()
                    .map(|item| whose(to_json(item)))
                    .collect();
                json!({"items": items})
            }
            What::IncomingCalls => calls(read::incoming_calls(value)),
            What::OutgoingCalls => calls(read::outgoing_calls(value)),
            // The engine's own asking is answered elsewhere.
            What::Execute | What::Tokens => value.clone(),
        }
    }

    /// Something server number `index` said without being asked.
    fn lsp_told(&mut self, index: usize, method: &str, params: &Value) {
        let server_id = self.lsp.servers[index].id;
        match method {
            "textDocument/publishDiagnostics" => self.lsp_published(index, params),
            "window/showMessage" => self.lsp.events.push_back(json!({
                "type": "message",
                "server": server_id,
                "level": match params["type"].as_u64() {
                    Some(1) => "error",
                    Some(2) => "warning",
                    Some(4) => "log",
                    _ => "info",
                },
                "text": params["message"],
            })),
            "$/progress" => {
                let token = match &params["token"] {
                    Value::String(token) => token.clone(),
                    other => other.to_string(),
                };
                let value = &params["value"];
                let server = &mut self.lsp.servers[index];
                let said = match value["kind"].as_str() {
                    Some("begin") => {
                        let title = value["title"].as_str().unwrap_or("").to_owned();
                        server.progress.insert(token, title.clone());
                        Some((json!(title), &value["message"], &value["percentage"]))
                    }
                    Some("report") => server
                        .progress
                        .get(&token)
                        .map(|title| (json!(title), &value["message"], &value["percentage"])),
                    Some("end") => {
                        server.progress.remove(&token);
                        Some((Value::Null, &Value::Null, &Value::Null))
                    }
                    _ => None,
                };
                if let Some((title, message, percent)) = said {
                    self.lsp.events.push_back(json!({
                        "type": "progress",
                        "server": server_id,
                        "title": title,
                        "message": message,
                        "percent": percent,
                    }));
                }
            }
            // What a server says to its own log, and anything else, is
            // not for anyone here.
            _ => {}
        }
    }

    /// Server number `index` has said what is wrong with a file.
    fn lsp_published(&mut self, index: usize, params: &Value) {
        // Where each thing is, counted the editor's way; what is handed
        // back to the server is its own words, counted its way.
        let said = params;
        let recounted;
        let params = if self.lsp.servers[index].encoding() == Encoding::Utf16 {
            params
        } else {
            recounted = self.lsp_recounted(index, params.clone(), None, true);
            &recounted
        };
        let Some(published) = read::published(params) else {
            return;
        };
        let found: Vec<Found> = params["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .zip(said["diagnostics"].as_array().into_iter().flatten())
            .filter_map(|(read, raw)| {
                Some(Found {
                    diagnostic: read::diagnostic(read)?,
                    raw: raw.clone(),
                })
            })
            .collect();
        let path = Path::new(&published.path);
        let doc = self
            .documents
            .values()
            .find(|document| document.path() == Some(path))
            .map(|document| document.id);
        // What was found in text that has since changed is about text
        // that is no longer there; the server will say again.
        if let (Some(version), Some(id)) = (published.version, doc)
            && let Some(shown) = self.lsp.servers[index].open.get(&id)
            && version < shown.version
        {
            return;
        }
        let (errors, warnings) = counts(&published.diagnostics);
        if let Some(document) = doc.and_then(|id| self.documents.get_mut(&id)) {
            document.set_problems(found.clone());
        }
        let server = &mut self.lsp.servers[index];
        if found.is_empty() {
            server.problems.remove(&published.path);
        } else {
            server.problems.insert(published.path.clone(), found);
        }
        self.lsp.events.push_back(json!({
            "type": "diagnostics",
            "path": published.path,
            "doc": doc,
            "errors": errors,
            "warnings": warnings,
        }));
    }

    /// Something server number `index` asks, answered: a server must
    /// not be left waiting.
    fn lsp_asked(&mut self, index: usize, method: &str, params: &Value) -> Result<Value, RpcError> {
        match method {
            // The part of its settings each item names, in order; none
            // for a part it has no settings for.
            "workspace/configuration" => {
                let settings = &self.lsp.servers[index].settings;
                Ok(Value::Array(
                    params["items"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|item| section_of(settings, item["section"].as_str()))
                        .collect(),
                ))
            }
            "client/registerCapability"
            | "client/unregisterCapability"
            | "window/workDoneProgress/create" => Ok(Value::Null),
            "window/showMessageRequest" => {
                self.lsp_told(index, "window/showMessage", params);
                Ok(Value::Null)
            }
            "workspace/workspaceFolders" => {
                let root = &self.lsp.servers[index].root;
                let name = root
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned());
                Ok(json!([{"uri": file_uri(root), "name": name}]))
            }
            "workspace/applyEdit" => {
                let edit = self.lsp_recounted(index, params["edit"].clone(), None, true);
                let edit = from_server(read::workspace_edit(&edit), self.lsp.servers[index].id);
                // What would lose something is asked about first, and
                // a server is not kept waiting on a person: it is told
                // no, and whoever shows the question makes the edit
                // (`lsp.apply`) if the answer is yes.
                let applied = self.lsp_apply(&edit, false);
                if let Some((message, detail)) = &applied.asked {
                    self.lsp.events.push_back(json!({
                        "type": "edit_asked",
                        "server": self.lsp.servers[index].id,
                        "label": params["label"],
                        "edit": edit,
                        "message": message,
                        "detail": detail,
                    }));
                    return Ok(json!({
                        "applied": false,
                        "failureReason": "it deletes or overwrites a file, which drift asks its user about first",
                    }));
                }
                let mut event = applied.described();
                event["type"] = json!("edited");
                if let Some(said) = event.as_object_mut() {
                    said.remove("failed");
                }
                self.lsp.events.push_back(event);
                match applied.failed.first() {
                    Some((_, reason)) => Ok(json!({"applied": false, "failureReason": reason})),
                    None => Ok(json!({"applied": true})),
                }
            }
            _ => Err(RpcError {
                code: METHOD_NOT_FOUND,
                message: format!("drift does not answer {method}"),
            }),
        }
    }

    fn lsp_events(&mut self) -> Value {
        let events: Vec<Value> = self.lsp.events.drain(..).collect();
        json!({"events": events})
    }
}

// MARK: Commands

#[derive(Deserialize)]
struct DocArgs {
    #[serde(flatten)]
    target: Target,
}

/// Shows a document to the server for its language, starting one if
/// need be. Answers with the server, or with the one that is missing
/// and how to get it, or with neither for a document no server serves.
fn lsp_open(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    let id = engine.target(&target)?.0.id;
    engine.lsp_attach(id)
}

/// Stops showing a document to its server, as closing it would, while
/// it stays open: one put in another language (`doc.set_language`) is
/// let go of by the server of the language it had, and `lsp.open` then
/// shows it to its new language's. The server keeps running, with what
/// else it was shown.
fn lsp_close(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    let (document, _) = engine.target(&target)?;
    let id = document.id;
    let path = document
        .path()
        .map(|path| path.to_string_lossy().into_owned());
    let shown = engine
        .lsp
        .servers
        .iter()
        .any(|server| server.open.contains_key(&id));
    engine.lsp_closing(id);
    if !shown {
        return Ok(Value::Null);
    }
    // What that server found wrong is not this language's to show.
    if let Some(path) = &path {
        for server in &mut engine.lsp.servers {
            server.problems.remove(path);
        }
    }
    if let Some(document) = engine.documents.get_mut(&id) {
        document.set_problems(Vec::new());
    }
    engine.lsp.events.push_back(json!({
        "type": "diagnostics",
        "path": path,
        "doc": id,
        "errors": 0,
        "warnings": 0,
    }));
    Ok(Value::Null)
}

#[derive(Deserialize)]
struct AskArgs {
    #[serde(flatten)]
    target: Target,
    /// Where to ask about: the view's caret, unless both are given.
    line: Option<u64>,
    column: Option<u64>,
    /// For a rename: what to call it.
    name: Option<String>,
    /// For a completion: the key that asked for it, if a key did.
    trigger: Option<String>,
    /// For references: whether the definition is one of them.
    include_declaration: Option<bool>,
}

/// Asks the server of a document `what` about a place in it.
fn ask(engine: &mut Engine, args: Value, what: What) -> Result<Value, CommandError> {
    let asked: AskArgs = parse(args)?;
    let (document, view) = engine.target(&asked.target)?;
    let id = document.id;
    let primary = document.selections(view).primary();
    let (line, column) = match (asked.line, asked.column) {
        (Some(line), Some(column)) => (line, column),
        _ => document.place(primary.head),
    };
    let selected = primary.start()..primary.end();
    let (from, to) = (document.place(selected.start), document.place(selected.end));
    let options = match document.buffer.indent_style() {
        IndentStyle::Tabs => json!({"tabSize": 4, "insertSpaces": false}),
        IndentStyle::Spaces(width) => json!({"tabSize": width, "insertSpaces": true}),
    };
    // What is wrong where the selection is, in the server's own words.
    let wrong_there: Vec<Value> = document
        .problems_here()
        .into_iter()
        .filter(|(range, _)| range.start <= selected.end && selected.start <= range.end)
        .map(|(_, found)| found.raw.clone())
        .collect();
    let stamp = document.text_stamp();

    let index = engine.lsp_server_of(id)?;
    let server = &mut engine.lsp.servers[index];
    if !server.can(what) {
        return Err(CommandError::new(
            "unsupported",
            format!("{} cannot do that", server.name),
        ));
    }
    if what == What::Rename && asked.name.is_none() {
        return Err(CommandError::new(
            "bad_arguments",
            "name: a rename needs one",
        ));
    }
    // It is asked about the text as it is.
    if let Some(document) = engine.documents.get(&id) {
        server.tell(document);
    }
    let uri = server
        .open
        .get(&id)
        .map(|shown| shown.uri.clone())
        .unwrap_or_default();
    let mut params = json!({
        "textDocument": {"uri": uri},
        "position": {"line": line, "character": column},
    });
    match what {
        What::References => {
            params["context"] =
                json!({"includeDeclaration": asked.include_declaration.unwrap_or(true)});
        }
        What::Completion => {
            params["context"] = match &asked.trigger {
                Some(key) => json!({"triggerKind": 2, "triggerCharacter": key}),
                None => json!({"triggerKind": 1}),
            };
        }
        What::Rename => params["newName"] = json!(asked.name),
        What::CodeActions => {
            params = json!({
                "textDocument": {"uri": uri},
                "range": {
                    "start": {"line": from.0, "character": from.1},
                    "end": {"line": to.0, "character": to.1},
                },
                "context": {"diagnostics": wrong_there},
            });
        }
        What::Format => {
            params = json!({"textDocument": {"uri": uri}, "options": options});
        }
        _ => {}
    }
    let at = (what == What::Format).then_some(stamp);
    Ok(engine.lsp_request(index, what, params, Some(id), at))
}

fn lsp_hover(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    ask(engine, args, What::Hover)
}

fn lsp_definition(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    ask(engine, args, What::Definition)
}

fn lsp_type_definition(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    ask(engine, args, What::TypeDefinition)
}

fn lsp_implementation(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    ask(engine, args, What::Implementation)
}

fn lsp_references(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    ask(engine, args, What::References)
}

fn lsp_completion(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    ask(engine, args, What::Completion)
}

fn lsp_signature_help(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    ask(engine, args, What::SignatureHelp)
}

/// Asks what a rename would change. It changes nothing: the answer is
/// the edit, for `lsp.apply`.
fn lsp_rename(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    ask(engine, args, What::Rename)
}

fn lsp_code_actions(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    ask(engine, args, What::CodeActions)
}

/// Asks for the document to be laid out as its language's formatter
/// would. The answer is made to the text when it comes, as one step,
/// unless more has been typed by then.
fn lsp_format(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    ask(engine, args, What::Format)
}

fn lsp_call_hierarchy(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    ask(engine, args, What::CallHierarchy)
}

/// A server that is there, by its number.
fn server_named(engine: &mut Engine, id: u64) -> Result<&mut Server, CommandError> {
    engine
        .lsp
        .servers
        .iter_mut()
        .find(|server| server.id == id && server.is_there())
        .ok_or_else(|| CommandError::new("no_server", format!("there is no running server {id}")))
}

#[derive(Deserialize)]
struct CallsArgs {
    server: u64,
    /// The function, as the server gave it (`raw`).
    item: Value,
}

fn calls(engine: &mut Engine, args: Value, what: What) -> Result<Value, CommandError> {
    let CallsArgs { server, item } = parse(args)?;
    let asked = server_named(engine, server)?;
    if !asked.can(what) {
        return Err(CommandError::new(
            "unsupported",
            format!("{} cannot do that", asked.name),
        ));
    }
    // The function is sent counted the server's way again: as it gave
    // it.
    let index = engine
        .lsp
        .servers
        .iter()
        .position(|running| running.id == server)
        .unwrap_or_default();
    Ok(engine.lsp_request(index, what, json!({"item": item}), None, None))
}

#[derive(Deserialize)]
struct ResolveArgs {
    /// The request the list of completions answered.
    request: u64,
    /// Which of its items, in the order it listed them.
    index: usize,
}

/// Asks the server of the last list of completions for more about one
/// of them: its documentation, which a server may leave out of a list.
fn lsp_resolve_completion(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ResolveArgs { request, index } = parse(args)?;
    let Some(listed) = engine
        .lsp
        .listed
        .as_ref()
        .filter(|listed| listed.request == request)
    else {
        return Err(CommandError::new(
            "no_such_list",
            format!("{request} is not the last list of completions"),
        ));
    };
    let about = listed.about.clone();
    let (server, item) = match listed.items.get(index) {
        Some(item) => (listed.server, item.clone()),
        None => {
            return Err(CommandError::new(
                "bad_arguments",
                format!("index: the list has no item {index}"),
            ));
        }
    };
    let asked = server_named(engine, server)?;
    if !asked.can(What::ResolveCompletion) {
        return Err(CommandError::new(
            "unsupported",
            format!("{} cannot say more about a completion", asked.name),
        ));
    }
    let client_id = asked.client.request(What::ResolveCompletion.method(), item);
    Ok(engine.lsp.asked(
        server,
        client_id,
        What::ResolveCompletion,
        None,
        None,
        about,
    ))
}

fn lsp_incoming_calls(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    calls(engine, args, What::IncomingCalls)
}

fn lsp_outgoing_calls(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    calls(engine, args, What::OutgoingCalls)
}

#[derive(Deserialize)]
struct ExecuteArgs {
    server: u64,
    command: String,
    arguments: Option<Value>,
}

/// Has a server run one of its own commands: what a code action that
/// is a command asks for.
fn lsp_execute(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ExecuteArgs {
        server,
        command,
        arguments,
    } = parse(args)?;
    let asked = server_named(engine, server)?;
    let mut params = json!({"command": command});
    if let Some(arguments) = arguments {
        params["arguments"] = arguments;
    }
    let client_id = asked.client.request(What::Execute.method(), params);
    Ok(engine
        .lsp
        .asked(server, client_id, What::Execute, None, None, None))
}

/// What has happened since the last time: answers, what is wrong,
/// servers starting and failing, what they say.
fn lsp_poll(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let _: Value = parse(args)?;
    engine.lsp_pump();
    Ok(engine.lsp_events())
}

#[derive(Deserialize)]
struct WaitArgs {
    /// Wait for the answer to this; without it, for anything at all.
    request: Option<u64>,
    #[serde(default = "usual_wait")]
    timeout_ms: u64,
}

fn usual_wait() -> u64 {
    5000
}

/// Does not answer until something has happened, or the answer to one
/// request has come, or the time is up. For tests; a window asks with
/// `lsp.poll` and is never kept waiting.
fn lsp_wait(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WaitArgs {
        request,
        timeout_ms,
    } = parse(args)?;
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        engine.lsp_pump();
        let done = match request {
            Some(request) => engine
                .lsp
                .events
                .iter()
                .any(|event| event["type"] == "answer" && event["request"] == request),
            None => !engine.lsp.events.is_empty(),
        };
        let left = deadline.saturating_duration_since(Instant::now());
        if done || left.is_zero() {
            break;
        }
        // Not long: what has taken too long is looked for each time.
        let nap = left.min(Duration::from_millis(5));
        match engine.lsp.servers.iter().find(|server| server.is_there()) {
            Some(server) if engine.lsp.servers.len() == 1 => {
                server.client.wait(nap);
            }
            _ => thread::sleep(nap.min(Duration::from_millis(2))),
        }
    }
    Ok(engine.lsp_events())
}

#[derive(Deserialize)]
struct RequestArgs {
    request: u64,
}

/// Calls a request off. There will be no answer.
fn lsp_cancel(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let RequestArgs { request } = parse(args)?;
    if let Some(asked) = engine.lsp.requests.remove(&request)
        && let Some(server) = engine.lsp.server_by_id(asked.server)
    {
        server.client.cancel(asked.client_id);
    }
    Ok(Value::Null)
}

#[derive(Deserialize)]
struct ConfigureArgs {
    /// The folders to look for servers' programs in, after a project's
    /// own.
    path: Option<Vec<PathBuf>>,
    /// How long a server is given to answer.
    timeout_ms: Option<u64>,
    /// Where your settings file is. Given again whenever the file may
    /// have changed: it is read each time.
    settings: Option<PathBuf>,
    /// Your settings are in the settings database, not a file. Given
    /// again whenever they may have changed.
    #[serde(default)]
    database: bool,
}

fn lsp_configure(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ConfigureArgs {
        path,
        timeout_ms,
        settings,
        database,
    } = parse(args)?;
    if let Some(path) = path {
        engine.lsp.path = Some(path);
    }
    if let Some(timeout) = timeout_ms {
        engine.lsp.timeout = Duration::from_millis(timeout);
    }
    if let Some(file) = settings {
        engine.lsp_settings_read(&file);
    }
    if database {
        engine.lsp_settings_kept()?;
    }
    Ok(Value::Null)
}

/// The servers that have been started, and the ones that are missing.
fn lsp_status(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let _: Value = parse(args)?;
    engine.lsp_pump();
    let servers: Vec<Value> = engine.lsp.servers.iter().map(Server::described).collect();
    let missing: Vec<Value> = engine.lsp.missing.iter().map(Missing::described).collect();
    Ok(json!({"servers": servers, "missing": missing}))
}

/// Every server the packs name, each with how it is started (as your
/// settings say, if they say), how to get it, and where its program
/// is on the search path, if it is there.
fn lsp_servers(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let _: Value = parse(args)?;
    let folders: Vec<PathBuf> = match &engine.lsp.path {
        Some(path) => path.clone(),
        None => std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect(),
    };
    let languages = engine.languages.borrow();
    let mut listed = Vec::new();
    for pack in languages.packs().all() {
        for server in &pack.lsp.servers {
            let yours = engine
                .lsp
                .mine
                .get(&server.name)
                .and_then(|mine| mine.command.clone());
            let mut command = yours.clone().unwrap_or_else(|| server.command.clone());
            let mut found = if Path::new(&command[0]).is_absolute() {
                let given = PathBuf::from(&command[0]);
                is_program(&given).then_some(given)
            } else {
                find_program(&command[0], Path::new("/"), &folders)
            };
            if found.is_none()
                && yours.is_none()
                && server.provide.is_some()
                && let Some(supplied) = engine.lsp.supplied_command(&server.name, &server.command)
                && is_program(Path::new(&supplied[0]))
            {
                found = Some(PathBuf::from(&supplied[0]));
                command = supplied;
            }
            listed.push(json!({
                "language": pack.name,
                "title": pack.title,
                "name": server.name,
                "command": command,
                "yours": yours.is_some(),
                "install": server.install,
                "provide": server.provide.as_ref().map(provide_described),
                "found": found,
            }));
        }
    }
    Ok(json!({"servers": listed}))
}

/// What is wrong with a document, where its text is now.
fn lsp_diagnostics(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    let (document, _) = engine.target(&target)?;
    Ok(json!({"diagnostics": document.problems_now()}))
}

/// What is wrong, in every file a server has said anything about.
fn lsp_problems(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let _: Value = parse(args)?;
    let mut by_file: BTreeMap<String, Vec<Diagnostic>> = BTreeMap::new();
    for server in &engine.lsp.servers {
        for (path, found) in &server.problems {
            by_file
                .entry(path.clone())
                .or_default()
                .extend(found.iter().map(|found| found.diagnostic.clone()));
        }
    }
    // What breaks a folder's requirements, as it was last checked.
    for (path, found) in engine.arch_problems() {
        by_file
            .entry(path.to_string_lossy().into_owned())
            .or_default()
            .extend(found.iter().cloned());
    }
    let files: Vec<Value> = by_file
        .into_iter()
        .filter_map(|(path, found)| {
            // What is open says where its own text is now.
            let open = engine
                .documents
                .values()
                .find(|document| document.path() == Some(Path::new(&path)));
            let found = open.map_or(found, Document::problems_now);
            if found.is_empty() {
                return None;
            }
            let (errors, warnings) = counts(&found);
            Some(json!({
                "path": path,
                "doc": open.map(|document| document.id),
                "errors": errors,
                "warnings": warnings,
                "diagnostics": found,
            }))
        })
        .collect();
    Ok(json!({"files": files}))
}

#[derive(Deserialize)]
struct ApplyArgs {
    edit: WorkspaceEdit,
    /// Whether what the edit would lose for good has been asked about.
    #[serde(default)]
    confirmed: bool,
}

/// Makes an edit across files: what a rename answered with, or a code
/// action holds. One that deletes a file, or puts one over another,
/// does nothing without `"confirmed": true` and answers with the
/// question to ask: `{"asked": {"message": ..., "detail": ...}}`.
fn lsp_apply(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ApplyArgs { edit, confirmed } = parse(args)?;
    Ok(engine.lsp_apply(&edit, confirmed).described())
}

#[derive(Deserialize)]
struct ServerArgs {
    server: Option<u64>,
}

/// Lets a server go, or all of them.
fn lsp_stop(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ServerArgs { server } = parse(args)?;
    engine
        .lsp
        .stop_where(|running| server.is_none_or(|id| running.id == id));
    Ok(Value::Null)
}

/// Lets a server go and starts it again, with what it had been shown.
fn lsp_restart(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ServerArgs { server } = parse(args)?;
    let shown: Vec<u64> = engine
        .lsp
        .servers
        .iter()
        .filter(|running| server.is_none_or(|id| running.id == id))
        .flat_map(|running| running.open.keys().copied())
        .collect();
    engine
        .lsp
        .stop_where(|running| server.is_none_or(|id| running.id == id));
    for id in shown {
        let _ = engine.lsp_attach(id);
    }
    Ok(Value::Null)
}

/// The commands for language servers.
pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "lsp.apply",
        title: "Make an Edit Across Files",
        run: lsp_apply,
    },
    CommandSpec {
        name: "lsp.call_hierarchy",
        title: "Start a Call Hierarchy",
        run: lsp_call_hierarchy,
    },
    CommandSpec {
        name: "lsp.cancel",
        title: "Call a Request Off",
        run: lsp_cancel,
    },
    CommandSpec {
        name: "lsp.close",
        title: "Stop Showing a Document to Its Server",
        run: lsp_close,
    },
    CommandSpec {
        name: "lsp.code_actions",
        title: "What Can Be Done Here",
        run: lsp_code_actions,
    },
    CommandSpec {
        name: "lsp.completion",
        title: "What Could Be Typed Here",
        run: lsp_completion,
    },
    CommandSpec {
        name: "lsp.configure",
        title: "Configure Language Servers",
        run: lsp_configure,
    },
    CommandSpec {
        name: "lsp.definition",
        title: "Where a Name Is Defined, by Its Server",
        run: lsp_definition,
    },
    CommandSpec {
        name: "lsp.diagnostics",
        title: "What Is Wrong With a Document",
        run: lsp_diagnostics,
    },
    CommandSpec {
        name: "lsp.execute",
        title: "Run a Server's Command",
        run: lsp_execute,
    },
    CommandSpec {
        name: "lsp.format",
        title: "Format a Document",
        run: lsp_format,
    },
    CommandSpec {
        name: "lsp.hover",
        title: "What a Server Says of a Name",
        run: lsp_hover,
    },
    CommandSpec {
        name: "lsp.implementation",
        title: "Where a Name Is Implemented",
        run: lsp_implementation,
    },
    CommandSpec {
        name: "lsp.incoming_calls",
        title: "Who Calls a Function",
        run: lsp_incoming_calls,
    },
    CommandSpec {
        name: "lsp.open",
        title: "Show a Document to Its Server",
        run: lsp_open,
    },
    CommandSpec {
        name: "lsp.outgoing_calls",
        title: "Whom a Function Calls",
        run: lsp_outgoing_calls,
    },
    CommandSpec {
        name: "lsp.poll",
        title: "What Language Servers Have Said",
        run: lsp_poll,
    },
    CommandSpec {
        name: "lsp.problems",
        title: "What Is Wrong, in Every File",
        run: lsp_problems,
    },
    CommandSpec {
        name: "lsp.references",
        title: "Where a Name Is Used, by Its Server",
        run: lsp_references,
    },
    CommandSpec {
        name: "lsp.rename",
        title: "What a Rename Would Change",
        run: lsp_rename,
    },
    CommandSpec {
        name: "lsp.resolve_completion",
        title: "More About a Completion",
        run: lsp_resolve_completion,
    },
    CommandSpec {
        name: "lsp.restart",
        title: "Restart a Language Server",
        run: lsp_restart,
    },
    CommandSpec {
        name: "lsp.servers",
        title: "The Servers the Packs Name",
        run: lsp_servers,
    },
    CommandSpec {
        name: "lsp.signature_help",
        title: "How a Function Is Called",
        run: lsp_signature_help,
    },
    CommandSpec {
        name: "lsp.status",
        title: "Language Server Status",
        run: lsp_status,
    },
    CommandSpec {
        name: "lsp.stop",
        title: "Stop a Language Server",
        run: lsp_stop,
    },
    CommandSpec {
        name: "lsp.type_definition",
        title: "Where a Name's Type Is Defined",
        run: lsp_type_definition,
    },
    CommandSpec {
        name: "lsp.wait",
        title: "Wait for a Language Server",
        run: lsp_wait,
    },
];
