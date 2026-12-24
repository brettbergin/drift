//! drift's end of the control channel, without the socket: what each line
//! that comes down a connection does, what is sent back, and what the
//! windows are told. A port of the Mac's `ControlServer`.
//!
//! The socket itself is the shell's (`drift-gtk`, `control.rs`): it hands
//! each line here with the connection it came down, sends what
//! [`Server::take_outbox`] gives, and calls [`Server::fire`] when a timer
//! [`Server::take_timers`] asked for is due. What is a window's to do (the
//! windows, opening a file, running a menu command) and the engine are
//! reached through [`Shell`].

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use serde_json::{Map, Value, json};

use crate::control::{
    self, CARET_QUIET_MS, Changed, Changes, Described, Failure, HAPPENINGS, Identity, RUN_PATIENCE,
    Request,
};
use crate::features::{Connection, Features};

/// A window, as a program outside drift is told of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowInfo {
    /// Whether it is the window in front.
    pub front: bool,
    /// The folder it is on, and the number commands know that folder by.
    pub folder: Option<String>,
    /// The folder's number.
    pub workspace: Option<u64>,
    /// Its tabs.
    pub tabs: Vec<TabInfo>,
}

/// A tab of a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabInfo {
    /// The number commands know its document by.
    pub doc: u64,
    /// Its name.
    pub title: String,
    /// Its file. `None` for a document that has never been saved.
    pub path: Option<String>,
    /// Whether it is the tab its window shows.
    pub current: bool,
    /// Whether it has changes that are not saved.
    pub edited: bool,
}

/// A command of the shell's: one of the menus'.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellCommand {
    /// `file.save`.
    pub id: String,
    /// `Save`.
    pub title: String,
    /// Its key, as the keys file writes one.
    pub key: Option<String>,
}

/// What came of running a menu command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ran {
    /// It was run.
    Ran,
    /// It is to be run once the server is free, as the Mac's menu runs a
    /// command on the main queue's next turn: the shell calls
    /// [`Server::menu_done`] with the run's number when it has been done,
    /// so what it did (a tab opened, a sheet up) is told of before the
    /// answer. One that ends drift is never answered.
    Started,
    /// There is no such command.
    NoSuchCommand,
    /// There is, but it has nothing to act on now.
    NotNow,
}

/// What the server asks of the shell beside it.
pub trait Shell {
    /// The windows, the one in front first.
    fn windows(&self) -> Vec<WindowInfo>;
    /// Opens the file or the folder at a path, as the launcher does; a
    /// file for a `waiter` (`drift --wait`) in a window of its own, as
    /// the Mac's `OpenRoute` routes one. Whether it could.
    fn open(&self, path: &Path, waiter: bool) -> bool;
    /// Adds the folder at a path to the window in front. Whether it is in
    /// that window now.
    fn add_folder(&self, path: &Path) -> bool;
    /// Says something in the status line of the window in front.
    fn say(&self, text: &str);
    /// The menus' commands.
    fn commands(&self) -> Vec<ShellCommand>;
    /// Runs one of them in the window in front, as run `run` (for
    /// [`Server::menu_done`], when it says [`Ran::Started`]).
    fn run(&self, command: &str, run: u64) -> Ran;
    /// Shows a feature's panel down the side of the window in front.
    fn show_panel(&self, panel: &str);
    /// The key the keys file gives a feature's command, as it writes one.
    fn key(&self, _command: &str) -> Option<String> {
        None
    }
    /// Runs an engine command.
    ///
    /// # Errors
    ///
    /// The engine's refusal.
    fn engine(&self, name: &str, args: Value) -> Result<Value, Failure>;
    /// The engine did something a program asked of it that may have
    /// changed what a window shows.
    fn engine_asked(&self, changed: Changed);
    /// What features have added changed: a feature came or went, a panel
    /// shows something else, a status item says something else.
    fn features_changed(&self);
}

/// Something to be done later: the shell calls [`Server::fire`] with it
/// once [`Timer::delay_ms`] has gone by.
#[derive(Clone, Debug, PartialEq)]
pub enum Timer {
    /// A run of a feature's command has been waited on long enough.
    RunPatience {
        /// The run.
        run: u64,
        /// Its command.
        command: String,
        /// How long, in seconds.
        seconds: f64,
    },
    /// The caret in a document may have come to rest.
    CaretStill {
        /// The document.
        doc: u64,
        /// Which move it was.
        moved: u64,
    },
}

impl Timer {
    /// How long from now it is due, in milliseconds.
    #[must_use]
    pub fn delay_ms(&self) -> u64 {
        match self {
            Self::RunPatience { seconds, .. } => (seconds * 1000.0).max(0.0) as u64,
            Self::CaretStill { .. } => CARET_QUIET_MS,
        }
    }
}

/// A run of a feature's command that someone is waiting on.
#[derive(Clone, Debug)]
struct Waiting {
    asker: Connection,
    request: Value,
    feature: Connection,
}

/// Where the caret is in a document.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Caret {
    path: Option<String>,
    line: u64,
    column: u64,
}

/// The server.
#[derive(Debug)]
pub struct Server {
    /// What programs have added.
    pub features: Features,
    outbox: Vec<(Connection, String)>,
    timers: Vec<Timer>,
    runs: u64,
    waiting: HashMap<u64, Waiting>,
    /// Runs of menu commands the shell is to do, with who asked and
    /// their request's id.
    menu_runs: HashMap<u64, (Connection, Value)>,
    subscriptions: HashMap<Connection, BTreeSet<String>>,
    /// The documents each feature has marked lines of.
    marked: BTreeMap<String, BTreeSet<u64>>,
    /// Each feature's settings, by its name.
    feature_settings: BTreeMap<String, Map<String, Value>>,
    caret_said: HashMap<u64, Caret>,
    caret_moving: HashMap<u64, (Caret, u64)>,
    caret_moves: u64,
    identities: HashMap<Connection, Identity>,
    tokens: HashMap<String, Identity>,
    /// Whether a connection must give a token before anything else it
    /// sends is done (`control.require_token`).
    pub requires_token: bool,
    /// How long `app.run` waits on a feature, in seconds, unless the call
    /// says.
    pub run_patience: f64,
    user_token: String,
    described: BTreeMap<String, Described>,
}

fn about(doc: u64, path: Option<&str>) -> Map<String, Value> {
    let mut about = Map::new();
    about.insert("doc".to_owned(), json!(doc));
    if let Some(path) = path {
        about.insert("path".to_owned(), json!(path));
    }
    about
}

impl Server {
    /// A server for an engine that describes its commands as `engines`
    /// does (`commands.describe`'s answer).
    #[must_use]
    pub fn new(engines: &Value) -> Self {
        let mut described = BTreeMap::new();
        for command in control::shell_commands() {
            described.insert(command.name.clone(), command);
        }
        for one in engines
            .get("commands")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            // The shell answers for its own, over the engine's.
            if let Some(command) = Described::read(one) {
                described.entry(command.name.clone()).or_insert(command);
            }
        }
        let user_token = control::new_token();
        let mut tokens = HashMap::new();
        tokens.insert(
            user_token.clone(),
            Identity {
                name: "you".to_owned(),
                permissions: None,
            },
        );
        Self {
            features: Features::default(),
            outbox: Vec::new(),
            timers: Vec::new(),
            runs: 0,
            waiting: HashMap::new(),
            menu_runs: HashMap::new(),
            subscriptions: HashMap::new(),
            marked: BTreeMap::new(),
            feature_settings: BTreeMap::new(),
            caret_said: HashMap::new(),
            caret_moving: HashMap::new(),
            caret_moves: 0,
            identities: HashMap::new(),
            tokens,
            requires_token: false,
            run_patience: RUN_PATIENCE,
            user_token,
            described,
        }
    }

    /// The user's own token, kept beside the socket for `drift ctl`: it is
    /// allowed everything.
    #[must_use]
    pub fn user_token(&self) -> &str {
        &self.user_token
    }

    /// From now on, a connection that gives `token` is `identity`.
    pub fn admit(&mut self, token: &str, identity: Identity) {
        self.tokens.insert(token.to_owned(), identity);
    }

    /// `token` is nobody's from now on. A connection that gave it already
    /// goes on as it was.
    pub fn forget(&mut self, token: &str) {
        if token != self.user_token {
            self.tokens.remove(token);
        }
    }

    /// The lines to send, each down its connection, since last asked.
    pub fn take_outbox(&mut self) -> Vec<(Connection, String)> {
        std::mem::take(&mut self.outbox)
    }

    /// The timers to set, since last asked.
    pub fn take_timers(&mut self) -> Vec<Timer> {
        std::mem::take(&mut self.timers)
    }

    /// Whether any feature has marked a line of any document.
    #[must_use]
    pub fn has_marks(&self) -> bool {
        !self.marked.is_empty()
    }

    fn send(&mut self, line: String, to: Connection) {
        self.outbox.push((to, line));
    }

    fn answer(&mut self, id: &Value, outcome: Result<Value, Failure>, to: Connection) {
        let line = match outcome {
            Ok(result) => control::answer(id, result),
            Err(why) => control::refusal(id, &why),
        };
        self.send(line, to);
    }

    /// Deals with a line that came down `connection`, and answers it.
    pub fn received(&mut self, line: &[u8], connection: Connection, shell: &dyn Shell) {
        let request = match control::request(line) {
            Ok(request) => request,
            Err((id, why)) => return self.send(control::refusal(&id, &why), connection),
        };
        if let Some(refusal) = self.refusal(&request.cmd, connection) {
            return self.send(control::refusal(&request.id, &refusal), connection);
        }
        // Answered when the command is done, which may be later.
        if request.cmd == "app.run" {
            return self.run_command(&request, connection, shell);
        }
        let outcome = self.run(&request, connection, shell);
        self.answer(&request.id, outcome, connection);
    }

    /// Why `connection` may not send `command`, if it may not.
    fn refusal(&self, command: &str, connection: Connection) -> Option<Failure> {
        if command == "connection.identify" {
            return None;
        }
        let Some(identity) = self.identities.get(&connection) else {
            return self.requires_token.then(|| {
                Failure::new(
                    "token_needed",
                    "drift is set to listen only to programs that give a token (control.require_token): \
                     send connection.identify with the token in DRIFT_TOKEN, or in ctl.token beside the socket",
                )
            });
        };
        let allowed = identity.permissions.as_ref()?;
        // One nobody has described is a command there is not.
        let Some(described) = self.described.get(command) else {
            return Some(Failure::new(
                "unknown_command",
                format!("there is no command named \"{command}\""),
            ));
        };
        let needed = described.access?;
        if allowed.contains(&needed) {
            return None;
        }
        let has = identity.allowed();
        let has = if has.is_empty() {
            "nothing".to_owned()
        } else {
            has.iter()
                .map(|each| each.word())
                .collect::<Vec<_>>()
                .join(", ")
        };
        Some(Failure::new(
            "not_allowed",
            format!(
                "the feature {} is not allowed {command}: it needs \"{}\", and the permissions in its feature.toml allow {has}",
                identity.name,
                needed.word()
            ),
        ))
    }

    fn identify(&mut self, args: &Value, connection: Connection) -> Result<Value, Failure> {
        let Some(token) = args.get("token").and_then(Value::as_str) else {
            return Err(Failure::wrong(
                "which program this is: \"token\", from DRIFT_TOKEN",
            ));
        };
        let Some(identity) = self.tokens.get(token).cloned() else {
            return Err(Failure::new(
                "bad_token",
                "that is no token drift gave: it gives a new one each time it starts a feature",
            ));
        };
        let permissions: Vec<&str> = identity.allowed().iter().map(|each| each.word()).collect();
        let answer = json!({ "name": identity.name, "permissions": permissions });
        self.identities.insert(connection, identity);
        Ok(answer)
    }

    fn describe(&self, args: &Value) -> Result<Value, Failure> {
        match args.get("command") {
            None => {
                let all: Vec<Value> = self
                    .described
                    .values()
                    .map(|each| each.whole.clone())
                    .collect();
                Ok(json!({ "commands": all }))
            }
            Some(Value::String(name)) => match self.described.get(name) {
                Some(one) => Ok(json!({ "commands": [one.whole] })),
                None => Err(Failure::new(
                    "unknown_command",
                    format!("there is no command named \"{name}\""),
                )),
            },
            Some(_) => Err(Failure::wrong("which command: \"command\", its name")),
        }
    }

    /// Has the windows take in what the command `name` may have changed.
    fn changed_by(&self, name: &str, args: &Value, shell: &dyn Shell) {
        let changes = self
            .described
            .get(name)
            .map_or(Changes::Everything, |described| described.changes);
        match changes {
            Changes::Nothing => {}
            Changes::Document => {
                if let Some(doc) = args.get("doc").and_then(Value::as_u64) {
                    shell.engine_asked(Changed::Document(doc));
                } else if let Some(view) = args.get("view").and_then(Value::as_u64) {
                    shell.engine_asked(Changed::View(view));
                } else {
                    shell.engine_asked(Changed::Everything);
                }
            }
            Changes::Everything => shell.engine_asked(Changed::Everything),
        }
    }

    /// `connection` has closed: what it added goes, what it asked to be
    /// told of is forgotten, and whoever waits on a run of its feature's
    /// commands is told it will not be done.
    pub fn closed(&mut self, connection: Connection, shell: &dyn Shell) {
        self.subscriptions.remove(&connection);
        self.identities.remove(&connection);
        self.menu_runs.retain(|_, (asker, _)| *asker != connection);
        let mut runs: Vec<u64> = self
            .waiting
            .iter()
            .filter(|(_, waiter)| waiter.asker == connection || waiter.feature == connection)
            .map(|(run, _)| *run)
            .collect();
        runs.sort_unstable();
        for run in runs {
            let Some(waiter) = self.waiting.remove(&run) else {
                continue;
            };
            if waiter.asker == connection {
                continue;
            }
            let why = Failure::new(
                "feature_gone",
                "the program whose command it was went before it said it was done",
            );
            self.answer(&waiter.request, Err(why), waiter.asker);
        }
        if self.features.closed(connection) {
            shell.features_changed();
        }
        self.unmark_the_gone(shell);
    }

    /// Stops: lets go of every program and what it added, at once.
    pub fn stop(&mut self, shell: &dyn Shell) {
        self.waiting.clear();
        self.menu_runs.clear();
        self.subscriptions.clear();
        self.identities.clear();
        self.outbox.clear();
        if self.features.close_all() {
            shell.features_changed();
        }
        self.unmark_the_gone(shell);
    }

    // MARK: Marks

    fn set_marks(
        &mut self,
        args: &Value,
        connection: Connection,
        shell: &dyn Shell,
    ) -> Result<Value, Failure> {
        let Some(feature) = args.get("feature").and_then(Value::as_str) else {
            return Err(Failure::wrong("whose marks: \"feature\""));
        };
        let Some(owner) = self.features.owner_of_feature(feature) else {
            return Err(Failure::new(
                "no_such_feature",
                format!("there is no feature called {feature}"),
            ));
        };
        if owner != connection {
            return Err(Failure::new(
                "not_yours",
                format!("the feature {feature} is another program's"),
            ));
        }
        let Some(doc) = args.get("doc").and_then(Value::as_u64) else {
            return Err(Failure::wrong("which document: \"doc\", its number"));
        };
        let marks = args.get("marks").cloned().unwrap_or_else(|| json!([]));
        let result = shell.engine(
            "marks.set",
            json!({ "doc": doc, "owner": feature, "marks": marks }),
        )?;
        if marks.as_array().is_some_and(|marks| !marks.is_empty()) {
            self.marked
                .entry(feature.to_owned())
                .or_default()
                .insert(doc);
        } else if let Some(docs) = self.marked.get_mut(feature) {
            docs.remove(&doc);
            if docs.is_empty() {
                self.marked.remove(feature);
            }
        }
        shell.engine_asked(Changed::Document(doc));
        Ok(result)
    }

    /// A window has read document `doc` again from its file: every feature
    /// that had marks there is told which of its own it has now.
    pub fn document_reloaded(&mut self, doc: u64, path: Option<&str>, shell: &dyn Shell) {
        let features: Vec<String> = self
            .marked
            .iter()
            .filter(|(_, docs)| docs.contains(&doc))
            .map(|(feature, _)| feature.clone())
            .collect();
        if features.is_empty() {
            return;
        }
        let Ok(listed) = shell.engine("marks.list", json!({ "doc": doc })) else {
            return;
        };
        for feature in features {
            let Some(owner) = self.features.owner_of_feature(&feature) else {
                continue;
            };
            let its: Vec<Value> = listed
                .get("marks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|mark| mark.get("owner").and_then(Value::as_str) == Some(&feature))
                .map(|mark| {
                    json!({
                        "line": mark.get("line").cloned().unwrap_or(json!(0)),
                        "note": mark.get("note").cloned().unwrap_or(json!("")),
                        "color": mark.get("color").cloned().unwrap_or(json!("blue")),
                    })
                })
                .collect();
            let mut told = about(doc, path);
            told.insert("feature".to_owned(), json!(feature));
            told.insert("marks".to_owned(), Value::Array(its));
            self.send(control::event("marks.changed", told), owner);
        }
    }

    /// Takes away the marks of every feature that has gone.
    fn unmark_the_gone(&mut self, shell: &dyn Shell) {
        let there = self.features.ids();
        let gone: Vec<String> = self
            .marked
            .keys()
            .filter(|feature| !there.contains(feature))
            .cloned()
            .collect();
        if gone.is_empty() {
            return;
        }
        for feature in gone {
            for doc in self.marked.remove(&feature).unwrap_or_default() {
                // A document that has closed has no marks to take.
                let _ = shell.engine(
                    "marks.set",
                    json!({ "doc": doc, "owner": feature, "marks": [] }),
                );
            }
        }
        shell.engine_asked(Changed::Everything);
    }

    // MARK: Settings

    /// Takes `settings` as each feature's, by its name, and tells every
    /// feature there is whose settings are not what they were.
    pub fn set_feature_settings(&mut self, settings: BTreeMap<String, Map<String, Value>>) {
        let before = std::mem::replace(&mut self.feature_settings, settings);
        let empty = Map::new();
        for feature in self.features.ids() {
            let now = self.feature_settings.get(&feature).unwrap_or(&empty);
            if before.get(&feature).unwrap_or(&empty) == now {
                continue;
            }
            let Some(owner) = self.features.owner_of_feature(&feature) else {
                continue;
            };
            let mut told = Map::new();
            told.insert("feature".to_owned(), json!(feature));
            told.insert("settings".to_owned(), Value::Object(now.clone()));
            let line = control::event("settings.changed", told);
            self.send(line, owner);
        }
    }

    // MARK: Running commands

    fn run_command(&mut self, request: &Request, connection: Connection, shell: &dyn Shell) {
        let id = &request.id;
        let Some(command) = request.args.get("command").and_then(Value::as_str) else {
            return self.answer(
                id,
                Err(Failure::wrong("which command: \"command\"")),
                connection,
            );
        };
        let waits = match request.args.get("wait") {
            None => true,
            Some(Value::Bool(wanted)) => *wanted,
            Some(_) => {
                return self.answer(
                    id,
                    Err(Failure::wrong("\"wait\" is true or false")),
                    connection,
                );
            }
        };
        let patience = match request.args.get("timeout") {
            None => self.run_patience,
            Some(seconds) if seconds.as_f64().is_some_and(|seconds| seconds > 0.0) => {
                seconds.as_f64().unwrap_or(RUN_PATIENCE)
            }
            Some(_) => {
                return self.answer(
                    id,
                    Err(Failure::wrong(
                        "\"timeout\" is a number of seconds, more than 0",
                    )),
                    connection,
                );
            }
        };
        // A feature's: done when the feature says so, or when it has been
        // waited on long enough.
        if let Some((run, feature)) = self.tell(command) {
            if waits {
                self.waiting.insert(
                    run,
                    Waiting {
                        asker: connection,
                        request: id.clone(),
                        feature,
                    },
                );
                self.timers.push(Timer::RunPatience {
                    run,
                    command: command.to_owned(),
                    seconds: patience,
                });
            } else {
                self.answer(id, Ok(json!({})), connection);
            }
            return;
        }
        // A menu's: done when it has been done.
        self.runs += 1;
        let run = self.runs;
        let outcome = match shell.run(command, run) {
            Ran::Ran => Ok(json!({})),
            Ran::Started => {
                self.menu_runs.insert(run, (connection, id.clone()));
                return;
            }
            Ran::NoSuchCommand => Err(Failure::new(
                "no_such_command",
                format!("there is no command called {command}"),
            )),
            Ran::NotNow => Err(Failure::new(
                "not_now",
                format!("{command} has nothing to act on now"),
            )),
        };
        self.answer(id, outcome, connection);
    }

    /// The shell has done run `run` of a menu command, which it said it
    /// had [`Ran::Started`]: whoever asked for it is answered.
    pub fn menu_done(&mut self, run: u64) {
        if let Some((asker, request)) = self.menu_runs.remove(&run) {
            self.answer(&request, Ok(json!({})), asker);
        }
    }

    /// Something the shell was asked to do later is due.
    pub fn fire(&mut self, timer: &Timer) {
        match timer {
            Timer::RunPatience {
                run,
                command,
                seconds,
            } => {
                let Some(waiter) = self.waiting.remove(run) else {
                    return;
                };
                let time = if seconds.fract() == 0.0 {
                    format!("{}", *seconds as u64)
                } else {
                    seconds.to_string()
                };
                let why = Failure::new(
                    "timed_out",
                    format!(
                        "{command} was not said to be done in {time} seconds: its feature has not sent command.done for run {run}. \
                         It may be running still; \"timeout\" waits longer, and \"wait\": false does not wait"
                    ),
                );
                self.answer(&waiter.request, Err(why), waiter.asker);
            }
            Timer::CaretStill { doc, moved } => self.caret_still(*doc, *moved),
        }
    }

    fn command_done(&mut self, args: &Value, connection: Connection) -> Result<Value, Failure> {
        let Some(run) = args.get("run").and_then(Value::as_u64) else {
            return Err(Failure::wrong(
                "which run of a command: \"run\", the number it was told",
            ));
        };
        // A run nobody waits on is done as well.
        let Some(waiter) = self.waiting.get(&run).cloned() else {
            return Ok(json!({}));
        };
        if waiter.feature != connection {
            return Err(Failure::new(
                "not_yours",
                format!("run {run} is of another program's command"),
            ));
        }
        self.waiting.remove(&run);
        let result = args.get("result").cloned().unwrap_or_else(|| json!({}));
        self.answer(&waiter.request, Ok(result), waiter.asker);
        Ok(json!({}))
    }

    fn subscribe(&mut self, args: &Value, connection: Connection) -> Result<Value, Failure> {
        let known = HAPPENINGS.join(", ");
        let Some(names) = args.get("events").and_then(Value::as_array) else {
            return Err(Failure::wrong(format!(
                "what to be told of: \"events\", a list of any of {known}"
            )));
        };
        let mut wanted = BTreeSet::new();
        for name in names {
            match name.as_str() {
                Some(name) if HAPPENINGS.contains(&name) => {
                    wanted.insert(name.to_owned());
                }
                other => {
                    return Err(Failure::wrong(format!(
                        "there is no event called {}: there are {known}",
                        other.unwrap_or("that")
                    )));
                }
            }
        }
        let answer = json!({ "events": wanted });
        if wanted.is_empty() {
            self.subscriptions.remove(&connection);
        } else {
            self.subscriptions.insert(connection, wanted);
        }
        Ok(answer)
    }

    fn happened(&mut self, event: &str, told: Map<String, Value>) {
        let line = control::event(event, told);
        let mut to: Vec<Connection> = self
            .subscriptions
            .iter()
            .filter(|(_, wanted)| wanted.contains(event))
            .map(|(connection, _)| *connection)
            .collect();
        to.sort_unstable();
        for connection in to {
            self.send(line.clone(), connection);
        }
    }

    fn hears(&self, event: &str) -> bool {
        self.subscriptions
            .values()
            .any(|wanted| wanted.contains(event))
    }

    /// A window has opened document `doc`, whose file is at `path`.
    pub fn document_opened(&mut self, doc: u64, path: Option<&str>) {
        self.happened("doc.opened", about(doc, path));
    }

    /// A window has saved document `doc` to its file, at `path`.
    pub fn document_saved(&mut self, doc: u64, path: Option<&str>) {
        self.happened("doc.saved", about(doc, path));
    }

    /// A window has closed document `doc`.
    pub fn document_closed(&mut self, doc: u64, path: Option<&str>) {
        self.caret_said.remove(&doc);
        self.caret_moving.remove(&doc);
        self.happened("doc.closed", about(doc, path));
    }

    /// The caret in document `doc` is at `line` and `column`, counted from
    /// 0. It is said once it has been still a moment, and only if that is
    /// somewhere else than it was last said to be.
    pub fn caret_moved(&mut self, doc: u64, path: Option<&str>, line: u64, column: u64) {
        if !self.hears("caret.moved") {
            return;
        }
        let caret = Caret {
            path: path.map(str::to_owned),
            line,
            column,
        };
        if self.caret_moving.get(&doc).map(|(moving, _)| moving) == Some(&caret) {
            return;
        }
        if !self.caret_moving.contains_key(&doc) && self.caret_said.get(&doc) == Some(&caret) {
            return;
        }
        self.caret_moves += 1;
        let moved = self.caret_moves;
        self.caret_moving.insert(doc, (caret, moved));
        self.timers.push(Timer::CaretStill { doc, moved });
    }

    fn caret_still(&mut self, doc: u64, moved: u64) {
        match self.caret_moving.get(&doc) {
            Some((_, last)) if *last == moved => {}
            _ => return,
        }
        let Some((caret, _)) = self.caret_moving.remove(&doc) else {
            return;
        };
        if self.caret_said.get(&doc) == Some(&caret) {
            return;
        }
        let mut told = about(doc, caret.path.as_deref());
        told.insert("line".to_owned(), json!(caret.line));
        told.insert("column".to_owned(), json!(caret.column));
        self.caret_said.insert(doc, caret);
        self.happened("caret.moved", told);
    }

    /// Runs a request: the shell's own commands and those that add to
    /// drift here, and every other by the engine.
    #[allow(clippy::too_many_lines)]
    fn run(
        &mut self,
        request: &Request,
        connection: Connection,
        shell: &dyn Shell,
    ) -> Result<Value, Failure> {
        let args = &request.args;
        match request.cmd.as_str() {
            "feature.register" => {
                let mut registered = self.features.register(args, connection)?;
                shell.features_changed();
                let id = args.get("id").and_then(Value::as_str).unwrap_or_default();
                registered["settings"] =
                    Value::Object(self.feature_settings.get(id).cloned().unwrap_or_default());
                Ok(registered)
            }
            "feature.unregister" => {
                let outcome = self.features.unregister(args, connection);
                if outcome.is_ok() {
                    shell.features_changed();
                }
                self.unmark_the_gone(shell);
                outcome
            }
            "status.set" => {
                let (answer, changed) = self.features.set_status(args, connection)?;
                if changed {
                    shell.features_changed();
                }
                Ok(answer)
            }
            "marks.set" => self.set_marks(args, connection, shell),
            "panel.set" => {
                let answer = self.features.set_panel(args, connection)?;
                shell.features_changed();
                Ok(answer)
            }
            "command.done" => self.command_done(args, connection),
            "events.subscribe" => self.subscribe(args, connection),
            "connection.identify" => self.identify(args, connection),
            "commands.describe" => self.describe(args),
            "panel.show" => {
                let Some(panel) = args.get("panel").and_then(Value::as_str) else {
                    return Err(Failure::wrong("which panel: \"panel\""));
                };
                if self.features.panel(panel).is_none() {
                    return Err(Failure::new(
                        "no_such_panel",
                        format!("there is no panel called {panel}"),
                    ));
                }
                shell.show_panel(panel);
                Ok(json!({}))
            }
            "app.windows" => {
                let windows: Vec<Value> = shell
                    .windows()
                    .into_iter()
                    .map(|window| {
                        let tabs: Vec<Value> = window
                            .tabs
                            .iter()
                            .map(|tab| {
                                let mut told = json!({
                                    "doc": tab.doc, "title": tab.title,
                                    "current": tab.current, "edited": tab.edited,
                                });
                                if let Some(path) = &tab.path {
                                    told["path"] = json!(path);
                                }
                                told
                            })
                            .collect();
                        let mut told = json!({ "front": window.front, "tabs": tabs });
                        if let Some(folder) = &window.folder {
                            told["folder"] = json!(folder);
                        }
                        if let Some(workspace) = window.workspace {
                            told["workspace"] = json!(workspace);
                        }
                        told
                    })
                    .collect();
                Ok(json!({ "windows": windows }))
            }
            "app.open" => {
                // From the root: drift cannot know where a program is.
                let Some(path) = args
                    .get("path")
                    .and_then(Value::as_str)
                    .filter(|path| Path::new(path).is_absolute())
                else {
                    return Err(Failure::wrong("what to open: \"path\", from the root"));
                };
                if !Path::new(path).exists() {
                    return Err(Failure::new(
                        "no_such_file",
                        format!("there is nothing at {path}"),
                    ));
                }
                // `drift --wait`'s, for a window of its own that it is
                // told of the closing of (Linux's; the Mac's drift-wait
                // asks by a URL).
                let waiter = args.get("waiter").and_then(Value::as_bool) == Some(true);
                if !shell.open(Path::new(path), waiter) {
                    return Err(Failure::new(
                        "not_opened",
                        format!("drift could not open {path}"),
                    ));
                }
                Ok(json!({}))
            }
            "app.add_folder" => {
                let Some(path) = args
                    .get("path")
                    .and_then(Value::as_str)
                    .filter(|path| Path::new(path).is_absolute())
                else {
                    return Err(Failure::wrong(
                        "what to add: \"path\", a folder from the root",
                    ));
                };
                let place = Path::new(path);
                if !place.exists() {
                    return Err(Failure::new(
                        "no_such_file",
                        format!("there is nothing at {path}"),
                    ));
                }
                if !place.is_dir() {
                    return Err(Failure::new(
                        "not_a_folder",
                        format!("{path} is a file, not a folder"),
                    ));
                }
                if !shell.add_folder(place) {
                    return Err(Failure::new(
                        "not_added",
                        format!("drift did not add {path} to the window in front"),
                    ));
                }
                Ok(json!({}))
            }
            "app.say" => {
                let Some(text) = args.get("text").and_then(Value::as_str) else {
                    return Err(Failure::wrong("what to say: \"text\""));
                };
                shell.say(text);
                Ok(json!({}))
            }
            "app.commands" => {
                let mut all: Vec<Value> = shell
                    .commands()
                    .into_iter()
                    .map(|command| {
                        let mut told = json!({ "id": command.id, "title": command.title });
                        if let Some(key) = command.key {
                            told["key"] = json!(key);
                        }
                        told
                    })
                    .collect();
                for command in self.features.commands() {
                    let mut told = json!({
                        "id": command.id, "title": command.title, "feature": command.feature,
                    });
                    if let Some(key) = shell.key(&command.id) {
                        told["key"] = json!(key);
                    }
                    all.push(told);
                }
                Ok(json!({ "commands": all }))
            }
            name => {
                let result = shell.engine(name, args.clone())?;
                // It may have changed what a window shows.
                self.changed_by(name, args, shell);
                Ok(result)
            }
        }
    }

    /// Runs a feature's command: tells the program that added it. Whether
    /// there is such a command.
    pub fn invoke(&mut self, command: &str) -> bool {
        self.tell(command).is_some()
    }

    fn tell(&mut self, command: &str) -> Option<(u64, Connection)> {
        let owner = self.features.owner_of_command(command)?;
        self.runs += 1;
        let mut told = Map::new();
        told.insert("command".to_owned(), json!(command));
        told.insert("run".to_owned(), json!(self.runs));
        let line = control::event("command", told);
        self.send(line, owner);
        Some((self.runs, owner))
    }

    /// Tells the program that added `panel` that `item` of it was chosen.
    /// Whether there is such a panel.
    pub fn choose(&mut self, item: &str, panel: &str) -> bool {
        let Some(owner) = self.features.owner_of_panel(panel) else {
            return false;
        };
        let mut told = Map::new();
        told.insert("panel".to_owned(), json!(panel));
        told.insert("item".to_owned(), json!(item));
        let line = control::event("panel.chosen", told);
        self.send(line, owner);
        true
    }

    /// Tells the program that added the form `panel` that it was
    /// submitted, holding `values`. Whether there is such a panel.
    pub fn submit(&mut self, values: BTreeMap<String, Value>, panel: &str) -> bool {
        let Some(owner) = self.features.owner_of_panel(panel) else {
            return false;
        };
        let mut told = Map::new();
        told.insert("panel".to_owned(), json!(panel));
        told.insert("values".to_owned(), json!(values));
        let line = control::event("panel.submitted", told);
        self.send(line, owner);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::Permission;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Fake {
        said: RefCell<Vec<String>>,
        asked: RefCell<Vec<Changed>>,
        engine: RefCell<Vec<(String, Value)>>,
        changed: RefCell<u32>,
        opened: RefCell<Vec<String>>,
        shown: RefCell<Vec<String>>,
    }

    impl Shell for Fake {
        fn windows(&self) -> Vec<WindowInfo> {
            vec![WindowInfo {
                front: true,
                folder: Some("/f".to_owned()),
                workspace: Some(2),
                tabs: vec![TabInfo {
                    doc: 5,
                    title: "a.rs".to_owned(),
                    path: Some("/f/a.rs".to_owned()),
                    current: true,
                    edited: false,
                }],
            }]
        }
        fn open(&self, path: &Path, waiter: bool) -> bool {
            let waits = if waiter { " (waiter)" } else { "" };
            self.opened
                .borrow_mut()
                .push(format!("{}{waits}", path.display()));
            true
        }
        fn add_folder(&self, _path: &Path) -> bool {
            true
        }
        fn say(&self, text: &str) {
            self.said.borrow_mut().push(text.to_owned());
        }
        fn commands(&self) -> Vec<ShellCommand> {
            vec![ShellCommand {
                id: "file.save".to_owned(),
                title: "Save".to_owned(),
                key: Some("cmd+s".to_owned()),
            }]
        }
        fn run(&self, command: &str, _run: u64) -> Ran {
            match command {
                "file.save" => Ran::Ran,
                "file.new" => Ran::Started,
                "file.close" => Ran::NotNow,
                _ => Ran::NoSuchCommand,
            }
        }
        fn show_panel(&self, panel: &str) {
            self.shown.borrow_mut().push(panel.to_owned());
        }
        fn engine(&self, name: &str, args: Value) -> Result<Value, Failure> {
            self.engine
                .borrow_mut()
                .push((name.to_owned(), args.clone()));
            match name {
                "doc.info" => Ok(json!({"lines": 1})),
                "edit.insert" | "marks.set" => Ok(json!({"marks": 1})),
                "marks.list" => Ok(json!({"marks": [
                    {"owner": "todo", "line": 3, "note": "n", "color": "red"},
                    {"owner": "other", "line": 1, "note": "", "color": "blue"}]})),
                _ => Err(Failure::new(
                    "unknown_command",
                    format!("there is no command named {name:?}"),
                )),
            }
        }
        fn engine_asked(&self, changed: Changed) {
            self.asked.borrow_mut().push(changed);
        }
        fn features_changed(&self) {
            *self.changed.borrow_mut() += 1;
        }
    }

    fn engines() -> Value {
        json!({"commands": [
            {"name": "doc.info", "access": "read", "changes": "nothing"},
            {"name": "edit.insert", "access": "edit", "changes": "document"},
            {"name": "marks.set", "access": "edit", "changes": "document"},
        ]})
    }

    fn ask(server: &mut Server, shell: &Fake, connection: Connection, line: Value) -> Vec<Value> {
        server.received(line.to_string().as_bytes(), connection, shell);
        server
            .take_outbox()
            .into_iter()
            .map(|(to, line)| {
                let mut read: Value = serde_json::from_str(&line).unwrap();
                read["to"] = json!(to);
                read
            })
            .collect()
    }

    fn register(server: &mut Server, shell: &Fake, connection: Connection) {
        let answer = ask(
            server,
            shell,
            connection,
            json!({"id": 1, "cmd": "feature.register", "args": {
                "id": "todo", "commands": [{"id": "todo.add", "title": "Add"}],
                "panels": [{"id": "todo.list", "title": "Todo", "kind": "list"}]}}),
        );
        assert_eq!(answer[0]["ok"], json!(true), "{answer:?}");
    }

    #[test]
    fn an_engine_command_is_run_and_the_windows_take_in_what_it_changed() {
        let (mut server, shell) = (Server::new(&engines()), Fake::default());
        let answer = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 3, "cmd": "doc.info", "args": {"doc": 5}}),
        );
        assert_eq!(answer[0]["result"], json!({"lines": 1}));
        assert_eq!(answer[0]["id"], json!(3));
        assert!(shell.asked.borrow().is_empty());
        ask(
            &mut server,
            &shell,
            1,
            json!({"id": 4, "cmd": "edit.insert", "args": {"doc": 5, "text": "x"}}),
        );
        assert_eq!(*shell.asked.borrow(), vec![Changed::Document(5)]);
        let refused = ask(&mut server, &shell, 1, json!({"id": 5, "cmd": "nope.nope"}));
        assert_eq!(refused[0]["error"]["code"], json!("unknown_command"));
        let bad = ask(&mut server, &shell, 1, json!("not an object"));
        assert_eq!(bad[0]["error"]["code"], json!("bad_request"));
    }

    #[test]
    fn the_shell_s_commands_are_answered_by_the_shell() {
        let (mut server, shell) = (Server::new(&engines()), Fake::default());
        let windows = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 1, "cmd": "app.windows"}),
        );
        assert_eq!(
            windows[0]["result"],
            json!({"windows": [{"front": true, "folder": "/f", "workspace": 2, "tabs": [
                {"doc": 5, "title": "a.rs", "path": "/f/a.rs", "current": true, "edited": false}]}]})
        );
        ask(
            &mut server,
            &shell,
            1,
            json!({"id": 2, "cmd": "app.say", "args": {"text": "hello"}}),
        );
        assert_eq!(*shell.said.borrow(), vec!["hello".to_owned()]);
        let relative = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 3, "cmd": "app.open", "args": {"path": "a.rs"}}),
        );
        assert_eq!(relative[0]["error"]["code"], json!("bad_arguments"));
        let missing = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 4, "cmd": "app.open", "args": {"path": "/no/such/file"}}),
        );
        assert_eq!(missing[0]["error"]["code"], json!("no_such_file"));
        ask(
            &mut server,
            &shell,
            1,
            json!({"id": 5, "cmd": "app.open", "args": {"path": "/"}}),
        );
        assert_eq!(*shell.opened.borrow(), vec!["/".to_owned()]);
        // `drift --wait`'s asks for a window of its own.
        ask(
            &mut server,
            &shell,
            1,
            json!({"id": 6, "cmd": "app.open", "args": {"path": "/", "waiter": true}}),
        );
        assert_eq!(shell.opened.borrow()[1], "/ (waiter)");
        let file = std::env::current_exe().unwrap();
        let not_folder = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 6, "cmd": "app.add_folder", "args": {"path": file}}),
        );
        assert_eq!(not_folder[0]["error"]["code"], json!("not_a_folder"));
        register(&mut server, &shell, 1);
        let commands = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 7, "cmd": "app.commands"}),
        );
        assert_eq!(
            commands[0]["result"]["commands"],
            json!([{"id": "file.save", "title": "Save", "key": "cmd+s"},
                   {"id": "todo.add", "title": "Add", "feature": "todo"}])
        );
    }

    #[test]
    fn a_feature_s_command_is_answered_when_the_feature_says_it_is_done() {
        let (mut server, shell) = (Server::new(&engines()), Fake::default());
        register(&mut server, &shell, 1);
        let told = ask(
            &mut server,
            &shell,
            2,
            json!({"id": 9, "cmd": "app.run", "args": {"command": "todo.add"}}),
        );
        assert_eq!(
            told,
            vec![json!({"event": "command", "command": "todo.add", "run": 1, "to": 1})]
        );
        assert_eq!(server.take_timers().len(), 1);
        let done = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 2, "cmd": "command.done", "args": {"run": 1, "result": {"n": 3}}}),
        );
        assert_eq!(
            done[0],
            json!({"id": 9, "ok": true, "result": {"n": 3}, "to": 2})
        );
        assert_eq!(done[1]["to"], json!(1));
        // Waited on too long.
        ask(
            &mut server,
            &shell,
            2,
            json!({"id": 10, "cmd": "app.run", "args": {"command": "todo.add", "timeout": 1.5}}),
        );
        let timer = server.take_timers().remove(0);
        assert_eq!(timer.delay_ms(), 1500);
        server.fire(&timer);
        let late = server.take_outbox();
        assert!(late[0].1.contains("timed_out"));
        assert!(late[0].1.contains("in 1.5 seconds"));
        // Not waited on at all.
        let at_once = ask(
            &mut server,
            &shell,
            2,
            json!({"id": 11, "cmd": "app.run", "args": {"command": "todo.add", "wait": false}}),
        );
        assert_eq!(at_once.len(), 2);
        assert_eq!(at_once[1]["ok"], json!(true));
    }

    #[test]
    fn whoever_waits_is_told_when_the_feature_goes() {
        let (mut server, shell) = (Server::new(&engines()), Fake::default());
        register(&mut server, &shell, 1);
        ask(
            &mut server,
            &shell,
            2,
            json!({"id": 9, "cmd": "app.run", "args": {"command": "todo.add"}}),
        );
        server.closed(1, &shell);
        let told = server.take_outbox();
        assert_eq!(told[0].0, 2);
        assert!(told[0].1.contains("feature_gone"));
        assert!(server.features.is_empty());
    }

    #[test]
    fn a_menu_command_runs_in_the_window_in_front() {
        let (mut server, shell) = (Server::new(&engines()), Fake::default());
        let ran = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 1, "cmd": "app.run", "args": {"command": "file.save"}}),
        );
        assert_eq!(ran[0]["ok"], json!(true));
        let not_now = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 2, "cmd": "app.run", "args": {"command": "file.close"}}),
        );
        assert_eq!(not_now[0]["error"]["code"], json!("not_now"));
        let none = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 3, "cmd": "app.run", "args": {"command": "x.y"}}),
        );
        assert_eq!(none[0]["error"]["code"], json!("no_such_command"));
    }

    #[test]
    fn a_menu_command_run_later_is_answered_when_it_is_done() {
        let (mut server, shell) = (Server::new(&engines()), Fake::default());
        let asked = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 4, "cmd": "app.run", "args": {"command": "file.new"}}),
        );
        assert!(asked.is_empty());
        server.menu_done(server.runs);
        let answered: Vec<Value> = server
            .take_outbox()
            .into_iter()
            .map(|(_, line)| serde_json::from_str(&line).unwrap())
            .collect();
        assert_eq!(answered[0]["id"], json!(4));
        assert_eq!(answered[0]["ok"], json!(true));
        // One whose asker has gone is not answered.
        ask(
            &mut server,
            &shell,
            1,
            json!({"id": 5, "cmd": "app.run", "args": {"command": "file.new"}}),
        );
        server.closed(1, &shell);
        server.menu_done(server.runs);
        assert!(server.take_outbox().is_empty());
    }

    #[test]
    fn a_feature_is_held_to_its_permissions() {
        let (mut server, shell) = (Server::new(&engines()), Fake::default());
        server.admit(
            "secret",
            Identity {
                name: "todo".to_owned(),
                permissions: Some(BTreeSet::from([Permission::Read])),
            },
        );
        let bad = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 1, "cmd": "connection.identify", "args": {"token": "wrong"}}),
        );
        assert_eq!(bad[0]["error"]["code"], json!("bad_token"));
        let who = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 2, "cmd": "connection.identify", "args": {"token": "secret"}}),
        );
        assert_eq!(
            who[0]["result"],
            json!({"name": "todo", "permissions": ["read"]})
        );
        let read = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 3, "cmd": "doc.info", "args": {"doc": 5}}),
        );
        assert_eq!(read[0]["ok"], json!(true));
        let edit = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 4, "cmd": "edit.insert", "args": {"doc": 5}}),
        );
        assert_eq!(edit[0]["error"]["code"], json!("not_allowed"));
        assert!(
            edit[0]["error"]["message"]
                .as_str()
                .unwrap()
                .contains("needs \"edit\"")
        );
        // Its own need nothing.
        register(&mut server, &shell, 1);
        // The user's token allows everything.
        let token = server.user_token().to_owned();
        ask(
            &mut server,
            &shell,
            2,
            json!({"id": 1, "cmd": "connection.identify", "args": {"token": token}}),
        );
        let edit = ask(
            &mut server,
            &shell,
            2,
            json!({"id": 2, "cmd": "edit.insert", "args": {"doc": 5}}),
        );
        assert_eq!(edit[0]["ok"], json!(true));
    }

    #[test]
    fn with_a_token_required_nothing_is_done_before_one_is_given() {
        let (mut server, shell) = (Server::new(&engines()), Fake::default());
        server.requires_token = true;
        let refused = ask(&mut server, &shell, 1, json!({"id": 1, "cmd": "doc.info"}));
        assert_eq!(refused[0]["error"]["code"], json!("token_needed"));
        assert!(shell.engine.borrow().is_empty());
    }

    #[test]
    fn events_go_to_who_asked_for_them_and_the_caret_once_it_rests() {
        let (mut server, shell) = (Server::new(&engines()), Fake::default());
        let wrong = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 1, "cmd": "events.subscribe", "args": {"events": ["doc.typed"]}}),
        );
        assert_eq!(wrong[0]["error"]["code"], json!("bad_arguments"));
        let ok = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 1, "cmd": "events.subscribe", "args": {"events": ["doc.saved", "caret.moved"]}}),
        );
        assert_eq!(
            ok[0]["result"],
            json!({"events": ["caret.moved", "doc.saved"]})
        );
        server.document_opened(5, Some("/a"));
        server.document_saved(5, Some("/a"));
        let told = server.take_outbox();
        assert_eq!(told.len(), 1);
        assert_eq!(
            serde_json::from_str::<Value>(&told[0].1).unwrap(),
            json!({"event": "doc.saved", "doc": 5, "path": "/a"})
        );
        server.caret_moved(5, Some("/a"), 1, 2);
        server.caret_moved(5, Some("/a"), 1, 3);
        let timers = server.take_timers();
        assert_eq!(timers.len(), 2);
        server.fire(&timers[0]);
        assert!(server.take_outbox().is_empty());
        server.fire(&timers[1]);
        let said = server.take_outbox();
        assert_eq!(
            serde_json::from_str::<Value>(&said[0].1).unwrap(),
            json!({"event": "caret.moved", "doc": 5, "path": "/a", "line": 1, "column": 3})
        );
        // Where it was last said: nothing to say.
        server.caret_moved(5, Some("/a"), 1, 3);
        assert!(server.take_timers().is_empty());
    }

    #[test]
    fn marks_are_the_engine_s_under_the_feature_s_name_and_go_with_it() {
        let (mut server, shell) = (Server::new(&engines()), Fake::default());
        let none = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 1, "cmd": "marks.set", "args": {"feature": "todo", "doc": 5, "marks": []}}),
        );
        assert_eq!(none[0]["error"]["code"], json!("no_such_feature"));
        register(&mut server, &shell, 1);
        let set = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 2, "cmd": "marks.set", "args": {"feature": "todo", "doc": 5, "marks": [{"line": 3}]}}),
        );
        assert_eq!(set[0]["result"], json!({"marks": 1}));
        assert_eq!(
            shell.engine.borrow()[0].1,
            json!({"doc": 5, "owner": "todo", "marks": [{"line": 3}]})
        );
        assert!(server.has_marks());
        server.document_reloaded(5, Some("/a"), &shell);
        let told: Value = serde_json::from_str(&server.take_outbox()[0].1).unwrap();
        assert_eq!(
            told,
            json!({"event": "marks.changed", "feature": "todo", "doc": 5, "path": "/a",
                   "marks": [{"line": 3, "note": "n", "color": "red"}]})
        );
        server.closed(1, &shell);
        assert!(!server.has_marks());
        assert_eq!(
            shell.engine.borrow().last().unwrap().1,
            json!({"doc": 5, "owner": "todo", "marks": []})
        );
    }

    #[test]
    fn panels_are_shown_chosen_and_submitted() {
        let (mut server, shell) = (Server::new(&engines()), Fake::default());
        register(&mut server, &shell, 1);
        ask(
            &mut server,
            &shell,
            1,
            json!({"id": 2, "cmd": "panel.show", "args": {"panel": "todo.list"}}),
        );
        assert_eq!(*shell.shown.borrow(), vec!["todo.list".to_owned()]);
        assert!(server.choose("3", "todo.list"));
        assert!(server.submit(BTreeMap::from([("t".to_owned(), json!("x"))]), "todo.list"));
        assert!(!server.choose("3", "other.list"));
        let told: Vec<Value> = server
            .take_outbox()
            .iter()
            .map(|(_, line)| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(
            told[0],
            json!({"event": "panel.chosen", "panel": "todo.list", "item": "3"})
        );
        assert_eq!(
            told[1],
            json!({"event": "panel.submitted", "panel": "todo.list", "values": {"t": "x"}})
        );
        assert!(*shell.changed.borrow() >= 1);
    }

    #[test]
    fn a_feature_is_told_its_settings_when_it_registers_and_when_they_change() {
        let (mut server, shell) = (Server::new(&engines()), Fake::default());
        let mut settings = Map::new();
        settings.insert("item".to_owned(), json!("Task"));
        server.set_feature_settings(BTreeMap::from([("todo".to_owned(), settings.clone())]));
        let answer = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 1, "cmd": "feature.register", "args": {"id": "todo"}}),
        );
        assert_eq!(answer[0]["result"]["settings"], json!({"item": "Task"}));
        server.set_feature_settings(BTreeMap::from([("todo".to_owned(), settings)]));
        assert!(server.take_outbox().is_empty());
        server.set_feature_settings(BTreeMap::new());
        let told: Value = serde_json::from_str(&server.take_outbox()[0].1).unwrap();
        assert_eq!(
            told,
            json!({"event": "settings.changed", "feature": "todo", "settings": {}})
        );
    }

    #[test]
    fn commands_describe_answers_for_the_engine_s_and_the_shell_s() {
        let (mut server, shell) = (Server::new(&engines()), Fake::default());
        let all = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 1, "cmd": "commands.describe"}),
        );
        let names: Vec<&str> = all[0]["result"]["commands"]
            .as_array()
            .unwrap()
            .iter()
            .map(|one| one["name"].as_str().unwrap())
            .collect();
        assert!(names.contains(&"app.windows") && names.contains(&"doc.info"));
        let one = ask(
            &mut server,
            &shell,
            1,
            json!({"id": 2, "cmd": "commands.describe", "args": {"command": "marks.set"}}),
        );
        // The shell's marks.set, not the engine's.
        assert_eq!(one[0]["result"]["commands"][0]["access"], json!("always"));
    }

    #[test]
    fn every_shell_command_is_a_case_of_the_server() {
        // A command the server has no case for goes to the engine, which
        // the fake refuses: so each shell command answers something else.
        let (mut server, shell) = (Server::new(&json!({})), Fake::default());
        for command in control::shell_commands() {
            let answer = ask(
                &mut server,
                &shell,
                9,
                json!({"id": 1, "cmd": command.name, "args": {}}),
            );
            assert_ne!(
                answer[0]["error"]["code"],
                json!("unknown_command"),
                "{}",
                command.name
            );
        }
    }
}
