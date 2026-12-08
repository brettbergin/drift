//! drift for Linux: the GTK 4 and libadwaita shell (docs/linux.md).
//!
//! `drift [FILE...]` opens the files as tabs of one window, or an empty
//! document without any. `DRIFT_SCREENSHOT=out.png` writes the first
//! window to a picture once it has drawn, and quits: what the smoke run
//! and the pictures in pull requests use.

mod config;
mod editor;
mod engine;
mod findbar;
mod keys;
mod log;
mod palette;
mod picker;
mod screenshot;
mod settings_window;
mod window;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};

use drift_shell::places;
use engine::Shared;
use window::Window;

/// The app's id: the desktop file, the Flatpak and D-Bus all go by it.
const APP_ID: &str = "io.github.brettbergin.drift";

/// The repository this was built from, for running from a checkout.
fn source_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

struct App {
    app: adw::Application,
    engine: Shared,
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

    fn open_path(self: &Rc<Self>, path: &Path) {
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
                return;
            }
        };
        // A tab on the file already is shown, and its window brought forward.
        let windows = self.windows.borrow().clone();
        for window in &windows {
            if let Some(shown) = window.reveal(|shown| same_file(shown, path)) {
                let opened = doc.get("id").and_then(Value::as_u64);
                if opened.is_some_and(|opened| opened != shown) {
                    let _ = self.engine.run("doc.close", json!({ "doc": opened }));
                }
                window.window.present();
                return;
            }
        }
        // A tab of the window in front, in place of a blank tab showing
        // there; a window of its own if there is none.
        let front = self.app.active_window();
        let window = windows
            .iter()
            .find(|window| front.as_ref() == Some(window.window.upcast_ref()))
            .or_else(|| windows.last())
            .cloned();
        match window {
            Some(window) => {
                window.show(&doc);
                window.window.present();
            }
            None => {
                self.open_window(&doc);
            }
        }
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
                    app.open_path(&path);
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
    action(
        "app.quit",
        Box::new(move || {
            for window in this.windows.borrow().clone() {
                window.window.close();
            }
        }),
    );
    let this = Rc::clone(app);
    action(
        "app.settings",
        Box::new(move || settings_window::present(this.app.active_window().as_ref())),
    );
    let this = Rc::clone(app);
    action(
        "app.about",
        Box::new(move || {
            let about = adw::AboutDialog::builder()
                .application_name("drift")
                .application_icon("text-editor-symbolic")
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
            this.open_path(Path::new(&path));
        }
    });
    app.app.add_action(&open_path);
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

fn main() -> glib::ExitCode {
    let app = adw::Application::new(Some(APP_ID), gio::ApplicationFlags::HANDLES_OPEN);
    let state: Rc<RefCell<Option<Rc<App>>>> = Rc::new(RefCell::new(None));

    let started = Rc::clone(&state);
    app.connect_startup(move |app| {
        let resources = places::find_resources(
            |name| std::env::var(name).ok(),
            std::env::current_exe().ok().as_deref(),
            &source_root(),
        );
        config::start();
        let shared = Rc::new(App {
            app: app.clone(),
            engine: Shared::new(&resources),
            windows: RefCell::new(Vec::new()),
        });
        add_actions(&shared);
        started.replace(Some(shared));
    });

    let activated = Rc::clone(&state);
    app.connect_activate(move |_| {
        if let Some(app) = activated.borrow().as_ref() {
            app.new_document();
            screenshot::maybe(app.app.clone());
        }
    });

    let opened = Rc::clone(&state);
    app.connect_open(move |_, files, _| {
        if let Some(app) = opened.borrow().as_ref() {
            for file in files {
                match file.path() {
                    Some(path) => app.open_path(&path),
                    None => log::problem("only local files can be opened", ""),
                }
            }
            if app.windows.borrow().is_empty() {
                app.new_document();
            }
            screenshot::maybe(app.app.clone());
        }
    });

    app.run()
}
