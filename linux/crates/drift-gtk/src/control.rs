//! The control socket (docs/extending.md): a Unix socket in the user's own
//! folder that programs outside drift send JSON lines down, served with
//! GIO on the main context, as the Mac's `ControlSocket` serves it from a
//! thread of its own. What each line does is `drift_shell::control_server`;
//! this listens, reads, writes, keeps the timers it asks for, and is the
//! `Shell` it asks of the windows and the engine.
//!
//! The windows tell it what happens in them (`opened`, `saved`, `closed`,
//! `caret`, `reloaded`), and draw what features added (`features`). A
//! notice that comes while the server is busy (a command it is running
//! opened a tab) waits for it to be done.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};

use crate::engine::Shared;
use crate::window::Window;
use drift_shell::commands;
use drift_shell::control::{self, Changed, Failure, Lines};
use drift_shell::control_server::{Ran, Server, Shell, ShellCommand, TabInfo, WindowInfo};
use drift_shell::features::{Connection, Features};

/// Opens a path; for `drift --wait` (the second argument) in a window of
/// its own. Whether it could.
pub type Open = Box<dyn Fn(&Path, bool) -> bool>;

/// What the app does for the socket that is not a window's.
pub struct Hooks {
    /// Opens a file as a tab of the window in front (in a window of its
    /// own for `drift --wait`, the second argument), or a folder in a
    /// window on it. Whether it could.
    pub open: Open,
    /// Adds a folder to the window in front. Whether it could.
    pub add_folder: Box<dyn Fn(&Path) -> bool>,
}

/// What a command the server ran asked of the windows, done once the
/// server is free again.
enum Effect {
    Changed(Changed),
    Say(String),
    ShowPanel(String),
}

/// Something to do with the server once it is free.
type Act = Box<dyn FnOnce(&mut Server, &dyn Shell)>;

struct GtkShell {
    engine: Shared,
    app: adw::Application,
    hooks: Hooks,
    effects: RefCell<Vec<Effect>>,
    features_changed: Cell<bool>,
}

struct Control {
    server: RefCell<Server>,
    shell: GtkShell,
    path: PathBuf,
    service: gio::SocketService,
    connections: RefCell<HashMap<Connection, gio::SocketConnection>>,
    next: Cell<Connection>,
    /// What came while the server was busy.
    queue: RefCell<Vec<Act>>,
    queued: Cell<bool>,
}

thread_local! {
    static CONTROL: RefCell<Option<Rc<Control>>> = const { RefCell::new(None) };
}

fn current() -> Option<Rc<Control>> {
    CONTROL.with(|control| control.borrow().clone())
}

/// Where drift listens, as `drift ctl` finds it.
pub fn socket_path() -> Option<PathBuf> {
    control::socket_path(|name| std::env::var(name).ok())
}

/// Starts listening, if `control.socket` says to and nobody else is, and
/// starts the features in the features folder.
pub fn start(engine: &Shared, app: &adw::Application, hooks: Hooks) {
    if current().is_some() || !crate::config::loaded().settings.control_socket {
        return;
    }
    let Some(path) = socket_path() else {
        crate::log::problem("there is no folder to listen in", "");
        return;
    };
    let service = match listen(&path) {
        Ok(service) => service,
        Err(why) => {
            crate::log::problem("drift is not listening for programs", &why);
            return;
        }
    };
    let engines = engine
        .run("commands.describe", json!({}))
        .unwrap_or_else(|_| json!({}));
    let mut server = Server::new(&engines);
    server.requires_token = crate::config::loaded().settings.control_requires_token;
    if let Err(error) = control::keep_token(server.user_token(), &path) {
        crate::log::problem(
            "could not keep a token beside the socket: drift ctl has none to give",
            &error.to_string(),
        );
    }
    let control = Rc::new(Control {
        server: RefCell::new(server),
        shell: GtkShell {
            engine: engine.clone(),
            app: app.clone(),
            hooks,
            effects: RefCell::new(Vec::new()),
            features_changed: Cell::new(false),
        },
        path,
        service: service.clone(),
        connections: RefCell::new(HashMap::new()),
        next: Cell::new(1),
        queue: RefCell::new(Vec::new()),
        queued: Cell::new(false),
    });
    let weak = Rc::downgrade(&control);
    service.connect_incoming(move |_, connection, _| {
        if let Some(control) = weak.upgrade() {
            control.take(connection);
        }
        true
    });
    service.start();
    CONTROL.with(|kept| kept.replace(Some(control)));
    crate::feature_runner::start();
    settings_changed();
}

/// Stops listening, lets go of every program and what it added, and stops
/// the features drift started.
pub fn stop() {
    crate::feature_runner::stop();
    let Some(control) = CONTROL.with(|kept| kept.borrow_mut().take()) else {
        return;
    };
    control.service.stop();
    control.service.close();
    for (_, connection) in control.connections.borrow_mut().drain() {
        let _ = connection.close(gio::Cancellable::NONE);
    }
    if let Ok(mut server) = control.server.try_borrow_mut() {
        server.stop(&control.shell);
        let token_path = control::token_path(&control.path);
        if std::fs::read_to_string(&token_path)
            .ok()
            .as_deref()
            .map(str::trim)
            == Some(server.user_token())
        {
            let _ = std::fs::remove_file(token_path);
        }
    }
    let _ = std::fs::remove_file(&control.path);
    control.settle();
}

/// The settings changed: whether to listen at all, whether a token is
/// needed, and each feature's settings.
pub fn settings_changed() {
    let settings = crate::config::loaded().settings;
    if !settings.control_socket {
        stop();
        return;
    }
    if current().is_none() {
        // Turned on again: listening needs the app, which `start` was
        // given; the app starts it again through `restart`.
        RESTART.with(|restart| {
            if let Some(restart) = restart.borrow().as_ref() {
                restart();
            }
        });
        return;
    }
    let features = crate::feature_runner::feature_settings();
    with(move |server, _| {
        server.requires_token = settings.control_requires_token;
        server.set_feature_settings(features);
    });
}

thread_local! {
    static RESTART: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
}

/// How `settings_changed` starts listening again once it is turned on.
pub fn set_restart(restart: impl Fn() + 'static) {
    RESTART.with(|kept| kept.replace(Some(Box::new(restart))));
}

/// Binds the socket at `path`, the user's alone: a file left there by a
/// drift that has gone is taken over, one a running drift holds is not.
fn listen(path: &Path) -> Result<gio::SocketService, String> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    if std::os::unix::net::UnixStream::connect(path).is_ok() {
        return Err(format!("another drift is listening at {}", path.display()));
    }
    let _ = std::fs::remove_file(path);
    if let Some(folder) = path.parent() {
        let _ = std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder);
    }
    let service = gio::SocketService::new();
    let address = gio::UnixSocketAddress::new(path);
    service
        .add_address(
            &address,
            gio::SocketType::Stream,
            gio::SocketProtocol::Default,
            None::<&glib::Object>,
        )
        .map_err(|error| format!("could not listen at {}: {error}", path.display()))?;
    // The user's alone. A connection from anybody else in the moment
    // before is closed unread all the same (`take`).
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    Ok(service)
}

/// Runs `act` on the server now, or once it is free if it is busy, and
/// then sends what it said and does what it asked.
fn with(act: impl FnOnce(&mut Server, &dyn Shell) + 'static) {
    let Some(control) = current() else { return };
    let Ok(mut server) = control.server.try_borrow_mut() else {
        control.queue.borrow_mut().push(Box::new(act));
        if !control.queued.replace(true) {
            glib::idle_add_local_once(move || {
                if let Some(control) = current() {
                    control.queued.set(false);
                    control.settle();
                }
            });
        }
        return;
    };
    act(&mut server, &control.shell);
    drop(server);
    control.settle();
}

impl Control {
    /// A program connected.
    fn take(self: &Rc<Self>, connection: &gio::SocketConnection) {
        let socket = connection.socket();
        // Only the user who runs drift.
        let theirs = socket
            .credentials()
            .ok()
            .and_then(|credentials| credentials.unix_user().ok());
        let ours = gio::Credentials::new().unix_user().ok();
        if theirs.is_none() || theirs != ours {
            let _ = connection.close(gio::Cancellable::NONE);
            return;
        }
        let id = self.next.get();
        self.next.set(id + 1);
        self.connections.borrow_mut().insert(id, connection.clone());
        let input = connection.input_stream();
        let held = connection.clone();
        glib::MainContext::default().spawn_local(async move {
            let mut lines = Lines::default();
            loop {
                let Ok(bytes) = input
                    .read_bytes_future(64 * 1024, glib::Priority::DEFAULT)
                    .await
                else {
                    break;
                };
                if bytes.is_empty() {
                    break;
                }
                let Some(whole) = lines.take(&bytes) else {
                    break;
                };
                for line in whole {
                    with(move |server, shell| server.received(&line, id, shell));
                }
            }
            let _ = held.close(gio::Cancellable::NONE);
            if let Some(control) = current() {
                control.connections.borrow_mut().remove(&id);
            }
            with(move |server, shell| server.closed(id, shell));
        });
    }

    /// Sends what the server said, sets the timers it asked for, does what
    /// it asked of the windows, and runs what waited for it to be free.
    fn settle(self: &Rc<Self>) {
        loop {
            let (outbox, timers) = match self.server.try_borrow_mut() {
                Ok(mut server) => (server.take_outbox(), server.take_timers()),
                Err(_) => return,
            };
            for (to, line) in outbox {
                self.send(to, &line);
            }
            for timer in timers {
                let delay = std::time::Duration::from_millis(timer.delay_ms());
                glib::timeout_add_local_once(delay, move || {
                    with(move |server, _| server.fire(&timer));
                });
            }
            let effects = std::mem::take(&mut *self.shell.effects.borrow_mut());
            for effect in effects {
                self.shell.apply(effect);
            }
            if self.shell.features_changed.replace(false) {
                for window in crate::window::all() {
                    window.features_changed();
                }
            }
            let queued = std::mem::take(&mut *self.queue.borrow_mut());
            if queued.is_empty() {
                return;
            }
            let Ok(mut server) = self.server.try_borrow_mut() else {
                self.queue.borrow_mut().splice(0..0, queued);
                return;
            };
            for act in queued {
                act(&mut server, &self.shell);
            }
        }
    }

    /// Writes `line` down `to`. A program that takes none of it for longer
    /// than is waited is let go.
    fn send(&self, to: Connection, line: &str) {
        let Some(connection) = self.connections.borrow().get(&to).cloned() else {
            return;
        };
        let mut bytes = line.as_bytes().to_vec();
        bytes.push(b'\n');
        // A write that gets nowhere for this long fails, and the program
        // is let go: what is sent is sent from the windows' thread. Only
        // the write waits so: a program may say nothing for as long as it
        // likes (a socket's timeout is its reads' too).
        let socket = connection.socket();
        socket.set_timeout(2);
        let wrote = connection
            .output_stream()
            .write_all(&bytes, gio::Cancellable::NONE);
        socket.set_timeout(0);
        if wrote.is_err() {
            // Its reader finds out it has gone, and lets go of it.
            let _ = connection.socket().shutdown(true, true);
        }
    }
}

impl GtkShell {
    fn apply(&self, effect: Effect) {
        match effect {
            Effect::Changed(changed) => {
                for window in crate::window::all() {
                    window.engine_changed(changed);
                }
            }
            Effect::Say(text) => {
                if let Some(window) = front() {
                    window.say_until_moved(&text);
                }
            }
            Effect::ShowPanel(panel) => {
                if let Some(window) = front() {
                    window.show_feature_panel(&panel, false);
                }
            }
        }
    }
}

/// The window in front, or the last one made.
fn front() -> Option<Window> {
    let windows = crate::window::all();
    let active = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
        .find(gtk::prelude::GtkWindowExt::is_active);
    active
        .and_then(|active| {
            windows
                .iter()
                .find(|window| window.window.upcast_ref::<gtk::Window>() == &active)
                .cloned()
        })
        .or_else(|| windows.last().cloned())
}

impl Shell for GtkShell {
    fn windows(&self) -> Vec<WindowInfo> {
        let in_front = front();
        let mut windows: Vec<WindowInfo> = Vec::new();
        for window in crate::window::all() {
            let is_front = in_front
                .as_ref()
                .is_some_and(|front| front.window == window.window);
            let (workspace, folder) = window
                .workspace_opened()
                .filter(|_| window.folder().is_some())
                .map_or((None, None), |(id, root)| {
                    (Some(id), Some(root.to_string_lossy().into_owned()))
                });
            let info = WindowInfo {
                front: is_front,
                folder,
                workspace,
                tabs: window.tab_infos(),
            };
            if is_front {
                windows.insert(0, info);
            } else {
                windows.push(info);
            }
        }
        windows
    }

    fn open(&self, path: &Path, waiter: bool) -> bool {
        (self.hooks.open)(path, waiter)
    }

    fn add_folder(&self, path: &Path) -> bool {
        (self.hooks.add_folder)(path)
    }

    fn say(&self, text: &str) {
        self.effects.borrow_mut().push(Effect::Say(text.to_owned()));
    }

    fn commands(&self) -> Vec<ShellCommand> {
        let catalog = crate::keys::shared()
            .map(|keys| keys.catalog().to_vec())
            .unwrap_or_else(commands::catalog);
        // Its key as keys.toml set it, written as the file writes keys;
        // its default before the keys are read.
        let keys = crate::keys::shared();
        catalog
            .into_iter()
            .map(|command| ShellCommand {
                key: match &keys {
                    Some(keys) => keys.key_text(&command.id),
                    None => drift_shell::keys::default_key(&command).map(str::to_owned),
                },
                id: command.id,
                title: command.title,
            })
            .collect()
    }

    fn key(&self, command: &str) -> Option<String> {
        crate::keys::shared().and_then(|keys| keys.key_text(command))
    }

    fn run(&self, command: &str, run: u64) -> Ran {
        let known = commands::catalog().iter().any(|each| each.id == command);
        let detailed = crate::keys::detailed_action(command);
        let Some((group, name)) = detailed.split_once('.') else {
            return Ran::NoSuchCommand;
        };
        let action = if group == "app" {
            self.app.lookup_action(name)
        } else {
            front().and_then(|window| window.window.lookup_action(name))
        };
        match action {
            Some(action) if action.is_enabled() => {
                // On the main loop's next turn, once the server is free, as
                // the Mac's menu runs it: what it does (a tab opened, a
                // dialog up) is told of before it is answered. One that
                // ends drift is not answered; its connection closes.
                glib::idle_add_local_once(move || {
                    action.activate(None);
                    if !crate::session::quitting() {
                        with(move |server, _| server.menu_done(run));
                    }
                });
                Ran::Started
            }
            Some(_) => Ran::NotNow,
            None if known => Ran::NotNow,
            None => Ran::NoSuchCommand,
        }
    }

    fn show_panel(&self, panel: &str) {
        self.effects
            .borrow_mut()
            .push(Effect::ShowPanel(panel.to_owned()));
    }

    fn engine(&self, name: &str, args: Value) -> Result<Value, Failure> {
        self.engine
            .run(name, args)
            .map_err(|failure| Failure::new(failure.code, failure.message))
    }

    fn engine_asked(&self, changed: Changed) {
        self.effects.borrow_mut().push(Effect::Changed(changed));
    }

    fn features_changed(&self) {
        self.features_changed.set(true);
    }
}

// MARK: What the windows tell it

/// A window opened document `doc` in a tab.
pub fn opened(doc: u64, path: Option<String>) {
    with(move |server, _| server.document_opened(doc, path.as_deref()));
}

/// A window saved document `doc` to its file.
pub fn saved(doc: u64, path: Option<String>) {
    with(move |server, _| server.document_saved(doc, path.as_deref()));
}

/// A window closed document `doc`'s tab.
pub fn closed(doc: u64, path: Option<String>) {
    with(move |server, _| server.document_closed(doc, path.as_deref()));
}

/// The caret of the view with the keyboard is at `line` and `column`.
pub fn caret(doc: u64, path: Option<String>, line: u64, column: u64) {
    if current().is_none() {
        return;
    }
    with(move |server, _| server.caret_moved(doc, path.as_deref(), line, column));
}

/// A window read document `doc` again from its file.
pub fn reloaded(doc: u64, path: Option<String>) {
    with(move |server, shell| server.document_reloaded(doc, path.as_deref(), shell));
}

/// Runs a feature's command: its program is told.
pub fn invoke(command: &str) {
    let command = command.to_owned();
    with(move |server, _| {
        server.invoke(&command);
    });
}

/// A row of a feature's panel was chosen.
pub fn choose(panel: &str, item: &str) {
    let (panel, item) = (panel.to_owned(), item.to_owned());
    with(move |server, _| {
        server.choose(&item, &panel);
    });
}

/// A feature's form was submitted.
pub fn submit(panel: &str, values: BTreeMap<String, Value>) {
    let panel = panel.to_owned();
    with(move |server, _| {
        server.submit(values, &panel);
    });
}

/// What features have added, as it is now. Nothing while the server is
/// busy, which it is only for a moment.
pub fn features() -> Features {
    current()
        .and_then(|control| {
            control
                .server
                .try_borrow()
                .ok()
                .map(|server| server.features.clone())
        })
        .unwrap_or_default()
}

/// From now on a connection that gives `token` is the feature `name`,
/// allowed `permissions` (everything for `None`).
pub fn admit(
    token: &str,
    name: &str,
    permissions: Option<std::collections::BTreeSet<control::Permission>>,
) {
    let (token, name) = (token.to_owned(), name.to_owned());
    with(move |server, _| {
        server.admit(&token, control::Identity { name, permissions });
    });
}

/// `token` is nobody's from now on.
pub fn forget(token: &str) {
    let token = token.to_owned();
    with(move |server, _| server.forget(&token));
}

/// The windows' tabs, as `app.windows` tells of them.
pub fn tab_info(
    doc: u64,
    title: String,
    path: Option<String>,
    current: bool,
    edited: bool,
) -> TabInfo {
    TabInfo {
        doc,
        title,
        path,
        current,
        edited,
    }
}
