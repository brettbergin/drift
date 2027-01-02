//! drift for Linux: the GTK 4 and libadwaita shell (docs/linux.md).
//!
//! `drift [FILE...]` opens the files as tabs of one window, or an empty
//! document without any; a folder named opens a window on that folder,
//! with its tree. `drift --add FOLDER` adds the folder to the window in
//! front (Add Folder to Window), in the drift already running if there
//! is one. `DRIFT_SCREENSHOT=out.png` writes the first
//! window to a picture once it has drawn, and quits: what the smoke run
//! and the pictures in pull requests use. `drift --benchmark FILE
//! --report REPORT` measures the editor (`bench`, `make linux-bench`).

mod bench;
mod bench_more;
mod changes;
mod chat;
mod config;
mod control;
mod crumbs;
mod editor;
mod engine;
mod feature_panel;
mod feature_runner;
mod findbar;
mod flow;
mod git;
mod gitcmds;
mod gitmarks;
mod gittags;
mod gitui;
mod gitview;
mod header;
mod keys;
mod log;
mod lsp;
mod menus;
mod navigate;
mod outline;
mod palette;
mod peek;
mod picker;
mod preview;
mod recents;
mod screenshot;
mod search_panel;
mod session;
mod settings_more;
mod settings_window;
mod side;
mod sidebar;
mod tasks;
mod tip;
mod updates;
mod window;
mod wrap;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};

use drift_shell::open_route::{self, Route};
use drift_shell::places;
use engine::Shared;
use window::Window;

/// The app's id: the desktop file, the Flatpak and D-Bus all go by it.
const APP_ID: &str = "io.github.brettbergin.drift";

/// The repository this was built from, for running from a checkout.
pub(crate) fn source_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

struct App {
    app: adw::Application,
    engine: Shared,
    /// The folder the file pictures are in (`icons/`).
    icons: PathBuf,
    /// The licenses of what drift is built from (THIRD_PARTY_NOTICES.txt).
    notices: PathBuf,
    windows: RefCell<Vec<Window>>,
}

impl App {
    fn open_window(self: &Rc<Self>, doc: &Value) -> Window {
        let window = Window::new(&self.app, &self.engine, &config::colors(), doc);
        let weak = Rc::downgrade(self);
        let gtk_window = window.window.clone();
        window.window.connect_destroy(move |_| {
            if let Some(app) = weak.upgrade() {
                app.windows
                    .borrow_mut()
                    .retain(|kept| kept.window != gtk_window);
            }
        });
        self.windows.borrow_mut().push(window.clone());
        window.window.present();
        window
    }

    fn new_document(self: &Rc<Self>) {
        match self.engine.run("doc.new", json!({})) {
            Ok(doc) => {
                self.open_window(&doc);
            }
            Err(failure) => log::problem("a new document could not be made", &failure.message),
        }
    }

    /// Opens the file at `path` where the Mac's `OpenRoute` says; for a
    /// `waiter` (`drift --wait`), in a window of its own that closes with
    /// its tab and is not kept in the session.
    fn open_path(self: &Rc<Self>, path: &Path, waiter: bool) -> bool {
        let doc = match self
            .engine
            .run("doc.open", json!({ "path": path.to_string_lossy() }))
        {
            Ok(doc) => doc,
            Err(failure) => {
                log::problem("a file could not be opened", &failure.message);
                let alert = adw::AlertDialog::new(
                    Some("The file could not be opened"),
                    Some(&failure.message),
                );
                alert.add_response("ok", "OK");
                alert.present(self.app.active_window().as_ref());
                return false;
            }
        };
        if !waiter {
            recents::note(path);
        }
        // A tab on the file already is shown, and its window brought forward.
        let windows = self.windows.borrow().clone();
        for window in &windows {
            if let Some(shown) = window.reveal(|shown| same_file(shown, path)) {
                let opened = doc.get("id").and_then(Value::as_u64);
                if opened.is_some_and(|opened| opened != shown) {
                    let _ = self.engine.run("doc.close", json!({ "doc": opened }));
                }
                window.window.present();
                return true;
            }
        }
        // A tab of the window whose folder holds it (the Mac's
        // `OpenRoute`), else of the window in front, in place of a blank
        // tab showing there; a window of its own if there is none.
        let homes: Vec<Vec<PathBuf>> = windows.iter().map(Window::folders).collect();
        let wanted = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let home = open_route::home(&wanted, &homes);
        let front = self.front().or_else(|| windows.last().cloned());
        let window = match open_route::route(waiter, false, home.is_some(), front.is_some()) {
            Route::FolderWindow => home.map(|at| windows[at].clone()),
            Route::FrontWindow => front,
            Route::WhereItIs | Route::OwnWindow => None,
        };
        match window {
            Some(window) => {
                window.show(&doc);
                window.window.present();
            }
            None => {
                let window = self.open_window(&doc);
                if waiter {
                    window.set_transient();
                }
            }
        }
        true
    }

    /// Brings back what was open when drift last ran, the first time it is
    /// asked; how many windows came back.
    fn restore(self: &Rc<Self>) -> usize {
        let app = Rc::clone(self);
        session::restore(&self.engine, &self.icons, &move |doc| app.open_window(doc))
    }

    /// The window in front, if it is one of drift's.
    fn front(&self) -> Option<Window> {
        let active = self.app.active_window()?;
        self.windows
            .borrow()
            .iter()
            .find(|window| window.window.upcast_ref::<gtk::Window>() == &active)
            .cloned()
    }

    /// Puts a window on the folder at `path`: the one already on it if
    /// there is one, else the window in front, else a new one.
    fn open_folder(self: &Rc<Self>, path: &Path) {
        let wanted = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let on_it = self
            .windows
            .borrow()
            .iter()
            .find(|window| window.folders().contains(&wanted))
            .cloned();
        if let Some(window) = on_it {
            window.window.present();
            return;
        }
        let window = match self.front() {
            Some(window) => window,
            None => match self.engine.run("doc.new", json!({})) {
                Ok(doc) => self.open_window(&doc),
                Err(failure) => {
                    log::problem("a new document could not be made", &failure.message);
                    return;
                }
            },
        };
        window.open_folder(path, &self.icons);
        window.window.present();
    }

    /// Puts a window on the folder at `path`: the one already on it if
    /// there is one, else a new one, leaving the window in front on its
    /// own folder.
    fn open_folder_apart(self: &Rc<Self>, path: &Path) {
        let wanted = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let on_it = self
            .windows
            .borrow()
            .iter()
            .find(|window| window.folders().contains(&wanted))
            .cloned();
        if let Some(window) = on_it {
            window.window.present();
            return;
        }
        match self.engine.run("doc.new", json!({})) {
            Ok(doc) => {
                let window = self.open_window(&doc);
                window.open_folder(path, &self.icons);
            }
            Err(failure) => log::problem("a new document could not be made", &failure.message),
        }
    }

    /// Adds the folder at `path` to the window in front (`drift --add`),
    /// as Add Folder to Window does; with no window, one on the folder.
    fn add_folder(self: &Rc<Self>, path: &Path) -> bool {
        let window = self
            .front()
            .or_else(|| self.windows.borrow().last().cloned());
        match window {
            Some(window) => {
                let added = window.add_folder(path);
                window.window.present();
                added
            }
            None => {
                self.open_folder(path);
                true
            }
        }
    }

    /// Listens on the control socket (docs/extending.md), if the settings
    /// say to, and starts the features drift starts.
    fn listen(self: &Rc<Self>) {
        let opening = Rc::downgrade(self);
        let adding = Rc::downgrade(self);
        control::start(
            &self.engine,
            &self.app,
            control::Hooks {
                open: Box::new(move |path, waiter| {
                    let Some(app) = opening.upgrade() else {
                        return false;
                    };
                    app.restore();
                    if path.is_dir() {
                        app.open_folder(path);
                        true
                    } else {
                        app.open_path(path, waiter)
                    }
                }),
                add_folder: Box::new(move |path| {
                    adding.upgrade().is_some_and(|app| app.add_folder(path))
                }),
            },
        );
    }

    /// Opens what the command line names: folders first, so that a file
    /// named with one opens in its window; then the folders to add.
    fn open_named(self: &Rc<Self>, paths: &[PathBuf], adding: &[PathBuf]) {
        for path in paths.iter().filter(|path| path.is_dir()) {
            self.open_folder(path);
        }
        for path in paths.iter().filter(|path| !path.is_dir()) {
            self.open_path(path, false);
        }
        for path in adding {
            self.add_folder(path);
        }
        if self.windows.borrow().is_empty() {
            self.new_document();
        }
    }

    /// drift > Third-Party Notices: the licenses of what drift is built
    /// from, in a window that only shows them.
    fn show_notices(self: &Rc<Self>) {
        let mut text = match std::fs::read_to_string(&self.notices) {
            Ok(text) => text,
            Err(error) => {
                log::problem("the notices could not be read", &error.to_string());
                let alert = adw::AlertDialog::new(
                    Some("The notices could not be read"),
                    Some(&format!(
                        "{} is not there, or cannot be read.",
                        self.notices.display()
                    )),
                );
                alert.add_response("ok", "OK");
                alert.present(self.app.active_window().as_ref());
                return;
            }
        };
        if let Ok(sdk) = std::fs::read_to_string(self.notices.with_file_name("COPILOT_NOTICES.txt"))
        {
            text.push('\n');
            text.push_str(&sdk);
        }
        let view = gtk::TextView::new();
        view.set_editable(false);
        view.set_cursor_visible(false);
        view.set_monospace(true);
        view.set_left_margin(12);
        view.set_right_margin(12);
        view.set_top_margin(12);
        view.set_bottom_margin(12);
        view.buffer().set_text(&text);
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_child(Some(&view));
        scroller.set_vexpand(true);
        let body = adw::ToolbarView::new();
        body.add_top_bar(&adw::HeaderBar::new());
        body.set_content(Some(&scroller));
        let window = adw::Window::new();
        window.set_title(Some("Third-Party Notices"));
        window.set_default_size(720, 640);
        window.set_content(Some(&body));
        window.set_application(Some(&self.app));
        window.present();
    }

    fn choose_folder(self: &Rc<Self>) {
        let dialog = gtk::FileDialog::new();
        dialog.set_title("Open Folder");
        let app = Rc::clone(self);
        let parent = self.app.active_window();
        dialog.select_folder(parent.as_ref(), None::<&gio::Cancellable>, move |chosen| {
            if let Some(path) = chosen.ok().and_then(|folder| folder.path()) {
                app.open_folder(&path);
            }
        });
    }

    fn choose_and_open(self: &Rc<Self>) {
        let dialog = gtk::FileDialog::new();
        dialog.set_title("Open");
        let app = Rc::clone(self);
        let parent = self.app.active_window();
        dialog.open_multiple(parent.as_ref(), None::<&gio::Cancellable>, move |chosen| {
            let Ok(files) = chosen else { return };
            for index in 0..files.n_items() {
                if let Some(path) = files
                    .item(index)
                    .and_downcast::<gio::File>()
                    .and_then(|file| file.path())
                {
                    app.open_path(&path, false);
                }
            }
        });
    }
}

fn add_actions(app: &Rc<App>) {
    let action = |name: &str, run: Box<dyn Fn()>| {
        let action = gio::SimpleAction::new(name, None);
        action.connect_activate(move |_, _| run());
        app.app.add_action(&action);
    };
    let this = Rc::clone(app);
    action("file.new", Box::new(move || this.new_document()));
    let this = Rc::clone(app);
    action("file.open", Box::new(move || this.choose_and_open()));
    let this = Rc::clone(app);
    action("file.open-folder", Box::new(move || this.choose_folder()));
    let this = Rc::clone(app);
    action(
        "app.quit",
        Box::new(move || {
            // The session is kept as it is now, whatever closes next.
            session::set_quitting(true);
            for window in this.windows.borrow().clone() {
                window.window.close();
            }
        }),
    );
    let this = Rc::clone(app);
    action(
        "app.settings",
        Box::new(move || {
            let active = this.app.active_window();
            let front = this
                .windows
                .borrow()
                .iter()
                .find(|window| active.as_ref() == Some(window.window.upcast_ref()))
                .cloned();
            settings_window::present(active.as_ref(), front);
        }),
    );
    let this = Rc::clone(app);
    action("app.notices", Box::new(move || this.show_notices()));
    // The files of documents were moved or renamed: every window's tabs
    // say where they are now.
    let this = Rc::clone(app);
    action(
        "documents-moved",
        Box::new(move || {
            for window in this.windows.borrow().clone() {
                window.refresh_names();
            }
        }),
    );
    let this = Rc::clone(app);
    action(
        "app.about",
        Box::new(move || {
            let about = adw::AboutDialog::builder()
                .application_name("drift")
                .application_icon(APP_ID)
                .version(drift_kernel::version())
                .website("https://github.com/brettbergin/drift")
                .developer_name("Brett Bergin")
                .build();
            about.present(this.app.active_window().as_ref());
        }),
    );
    // A file to open by its path: the file finder's choice.
    let open_path = gio::SimpleAction::new("open-path", Some(glib::VariantTy::STRING));
    let this = Rc::clone(app);
    open_path.connect_activate(move |_, path| {
        if let Some(path) = path.and_then(glib::Variant::get::<String>) {
            this.open_path(Path::new(&path), false);
        }
    });
    app.app.add_action(&open_path);
    // A folder to open by its path: a worktree chosen in Show Worktrees.
    let open_folder_path =
        gio::SimpleAction::new("open-folder-path", Some(glib::VariantTy::STRING));
    let this = Rc::clone(app);
    open_folder_path.connect_activate(move |_, path| {
        if let Some(path) = path.and_then(glib::Variant::get::<String>) {
            this.open_folder_apart(Path::new(&path));
        }
    });
    app.app.add_action(&open_folder_path);
    // A folder to put the window in front on: one chosen in Open Recent.
    let open_folder_here =
        gio::SimpleAction::new("open-folder-in-front", Some(glib::VariantTy::STRING));
    let this = Rc::clone(app);
    open_folder_here.connect_activate(move |_, path| {
        if let Some(path) = path.and_then(glib::Variant::get::<String>) {
            this.open_folder(Path::new(&path));
        }
    });
    app.app.add_action(&open_folder_here);
    // A feature's command, by its id: the Features menu's items.
    let feature_run = gio::SimpleAction::new("feature-run", Some(glib::VariantTy::STRING));
    feature_run.connect_activate(|_, id| {
        if let Some(id) = id.and_then(glib::Variant::get::<String>) {
            crate::control::invoke(&id);
        }
    });
    app.app.add_action(&feature_run);
    // Every command's key, from keys.toml and the defaults.
    keys::Keys::install(&app.app);
}

/// Whether two paths name one file.
fn same_file(a: &Path, b: &Path) -> bool {
    a == b
        || matches!(
            (std::fs::canonicalize(a), std::fs::canonicalize(b)),
            (Ok(a), Ok(b)) if a == b
        )
}

/// `drift ctl ...` and `drift --wait FILE...`, which talk to the drift
/// that is running over its socket, and `drift check ...` and `drift gate
/// ...`, which are the gate's. None starts GTK here: what to exit with, if
/// the command line is one of them.
fn command_line() -> Option<i32> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let env = |name: &str| std::env::var(name).ok();
    match arguments.first().map(String::as_str) {
        Some("--version") => {
            println!("drift {}", drift_kernel::version());
            return Some(0);
        }
        Some("--update-now") => return Some(update_now()),
        _ => {}
    }
    // `drift check` and `drift gate`: the drift-check beside this
    // program, in its place, with what was typed (docs/gate.md).
    match drift_shell::gate_cli::launch(
        &arguments,
        std::env::current_exe().ok().as_deref(),
        is_program,
        std::path::Path::new("/.flatpak-info").exists(),
    ) {
        Some(drift_shell::gate_cli::Launch::Run { program, arguments }) => {
            use std::os::unix::process::CommandExt;
            // Only comes back when it could not be started.
            let why = std::process::Command::new(&program).args(arguments).exec();
            eprintln!("drift: {} could not be started: {why}", program.display());
            return Some(69);
        }
        Some(drift_shell::gate_cli::Launch::Refused { complaint, status }) => {
            eprint!("{complaint}");
            return Some(status);
        }
        None => {}
    }
    let outcome = if arguments.first().map(String::as_str) == Some("ctl") {
        drift_shell::ctl::run(&arguments[1..], env)
    } else if arguments
        .iter()
        .any(|word| word == "--wait" || word == "-w")
    {
        let files: Vec<String> = arguments
            .iter()
            .filter(|word| *word != "--wait" && *word != "-w")
            .cloned()
            .collect();
        if let Some(option) = files.iter().find(|word| word.starts_with('-')) {
            eprintln!("drift: {option} and --wait do not go together");
            return Some(64);
        }
        let cwd = std::env::current_dir().unwrap_or_default();
        // A drift of its own when none is listening: it opens nothing
        // itself, and the files are asked of it once it listens.
        let start = || {
            std::process::Command::new(std::env::current_exe()?)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map(|_| ())
        };
        drift_shell::ctl::wait(&files, &cwd, env, &start)
    } else {
        return None;
    };
    print!("{}", outcome.output);
    eprint!("{}", outcome.complaint);
    Some(outcome.status)
}

/// Whether `path` is a file this user may run.
fn is_program(path: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .is_ok_and(|about| about.is_file() && about.permissions().mode() & 0o111 != 0)
}

/// `drift --update-now`: asks the feed and, for a tarball install,
/// updates it, with no window and no questions. For scripts
/// (`Scripts/linux-update-check.sh`). Exits 0 when it updated, 3 when
/// there is nothing newer, 4 when apt is what updates it, 25 when this build does not update itself, 1
/// when the update failed (and says why).
fn update_now() -> i32 {
    use drift_shell::updates::{self, Answer, Install, Kind};
    let Some(install) = std::env::current_exe()
        .ok()
        .and_then(|exe| Install::find(&exe))
    else {
        println!("update: this build was not set up to update itself");
        return 25;
    };
    match updates::check(&install, drift_kernel::version()) {
        Ok(Answer::UpToDate) => {
            println!("update: drift {} is up to date", drift_kernel::version());
            3
        }
        Ok(Answer::Available(manifest)) if install.kind == Kind::Apt => {
            println!(
                "update: drift {} is available; apt updates this drift: {}",
                manifest.version,
                updates::APT_COMMAND
            );
            4
        }
        Ok(Answer::Available(manifest)) => {
            match updates::update_tarball(&install.root, &manifest) {
                Ok(()) => {
                    println!("update: installed drift {}", manifest.version);
                    0
                }
                Err(why) => {
                    println!("update: {why}");
                    1
                }
            }
        }
        Err(why) => {
            println!("update: {why}");
            1
        }
    }
}

fn main() -> glib::ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match drift_shell::bench::Options::parse(&arguments) {
        Some(Ok(options)) => return bench::run(options),
        Some(Err(why)) => {
            eprintln!("drift: {why}");
            return glib::ExitCode::from(64);
        }
        None => {}
    }
    match drift_shell::bench::PreviewOptions::parse(&arguments) {
        Some(Ok(options)) => return bench_more::preview(options),
        Some(Err(why)) => {
            eprintln!("drift: {why}");
            return glib::ExitCode::from(64);
        }
        None => {}
    }
    match drift_shell::bench::FolderOptions::parse(&arguments) {
        Some(Ok(options)) => return bench_more::folders(&options),
        Some(Err(why)) => {
            eprintln!("drift: {why}");
            return glib::ExitCode::from(64);
        }
        None => {}
    }
    if let Some(status) = command_line() {
        return glib::ExitCode::from(u8::try_from(status).unwrap_or(1));
    }
    let app = adw::Application::new(
        Some(APP_ID),
        gio::ApplicationFlags::HANDLES_OPEN | gio::ApplicationFlags::HANDLES_COMMAND_LINE,
    );
    app.add_main_option(
        "add",
        glib::Char::from(b'a'),
        glib::OptionFlags::NONE,
        glib::OptionArg::FilenameArray,
        "Add a folder to the window in front",
        Some("FOLDER"),
    );
    let state: Rc<RefCell<Option<Rc<App>>>> = Rc::new(RefCell::new(None));

    let started = Rc::clone(&state);
    app.connect_startup(move |app| {
        let resources = places::find_resources(
            |name| std::env::var(name).ok(),
            std::env::current_exe().ok().as_deref(),
            &source_root(),
        );
        if let Some(data) = places::data_dir(|name| std::env::var(name).ok()) {
            lsp::set_supply(drift_shell::server_supply::ServerSupply::standard(
                &data,
                &resources.servers,
            ));
        }
        // Installed, the icon is in the icon theme; run from a checkout, it
        // is beside the desktop file.
        let checkout_icons = source_root().join("linux/data/icons");
        if checkout_icons.is_dir()
            && let Some(display) = gtk::gdk::Display::default()
        {
            gtk::IconTheme::for_display(&display).add_search_path(&checkout_icons);
        }
        gtk::Window::set_default_icon_name(APP_ID);
        sidebar::set_icon_folder(&resources.icons);
        let engine = Shared::new(&resources);
        config::start(Some(&engine));
        let shared = Rc::new(App {
            app: app.clone(),
            engine,
            icons: resources.icons.clone(),
            notices: resources.notices.clone(),
            windows: RefCell::new(Vec::new()),
        });
        add_actions(&shared);
        updates::start(app.upcast_ref());
        session::start(&shared.engine);
        shared.listen();
        let again = Rc::downgrade(&shared);
        control::set_restart(move || {
            if let Some(app) = again.upgrade() {
                app.listen();
            }
        });
        // A tab taken out to a window of its own: one like any other.
        let maker = Rc::downgrade(&shared);
        window::set_window_maker(move |folder| {
            let app = maker.upgrade()?;
            let doc = app
                .engine
                .run("doc.new", json!({}))
                .map_err(|failure| {
                    log::problem("a new document could not be made", &failure.message);
                })
                .ok()?;
            let window = app.open_window(&doc);
            if let Some(folder) = folder {
                window.open_folder(folder, &app.icons);
            }
            Some(window)
        });
        started.replace(Some(shared));
    });

    app.connect_shutdown(|_| control::stop());

    let activated = Rc::clone(&state);
    app.connect_activate(move |_| {
        if let Some(app) = activated.borrow().as_ref() {
            if app.restore() == 0 {
                app.new_document();
            }
            screenshot::maybe(app.app.clone());
        }
    });

    // `drift [FILE...] [--add FOLDER...]`, here or from another run of
    // drift, which hands its command line to this one.
    let commanded = Rc::clone(&state);
    app.connect_command_line(move |_, line| {
        let Some(app) = commanded.borrow().clone() else {
            return glib::ExitCode::FAILURE;
        };
        let cwd = line.cwd().unwrap_or_default();
        let adding: Vec<PathBuf> = line
            .options_dict()
            .lookup::<Vec<PathBuf>>("add")
            .ok()
            .flatten()
            .unwrap_or_default()
            .into_iter()
            .map(|path| cwd.join(path))
            .collect();
        let files: Vec<gio::File> = line
            .arguments()
            .iter()
            .skip(1)
            .map(|argument| line.create_file_for_arg(argument))
            .collect();
        let paths: Vec<PathBuf> = files.iter().filter_map(gio::File::path).collect();
        if paths.len() < files.len() {
            log::problem("only local files can be opened", "");
        }
        // What was open last time comes back first, the first time only.
        let restored = app.restore();
        if paths.is_empty() && adding.is_empty() {
            if restored == 0 {
                app.new_document();
            }
        } else {
            app.open_named(&paths, &adding);
        }
        screenshot::maybe(app.app.clone());
        glib::ExitCode::SUCCESS
    });

    let opened = Rc::clone(&state);
    app.connect_open(move |_, files, _| {
        if let Some(app) = opened.borrow().as_ref() {
            app.restore();
            let paths: Vec<PathBuf> = files.iter().filter_map(gio::File::path).collect();
            if paths.len() < files.len() {
                log::problem("only local files can be opened", "");
            }
            app.open_named(&paths, &[]);
            screenshot::maybe(app.app.clone());
        }
    });

    let status = app.run();
    // An update put a newer drift in place: it starts now that this one
    // has quit, and finds the session this one kept.
    if let Some(binary) = updates::restart_with() {
        updates::start_again(&binary);
    }
    status
}
