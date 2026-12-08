//! drift for Linux: the GTK 4 and libadwaita shell (docs/linux.md).
//!
//! `drift [FILE...]` opens each file in a window of its own, or an empty
//! document without one. `DRIFT_SCREENSHOT=out.png` writes the first
//! window to a picture once it has drawn, and quits: what the smoke run
//! and the pictures in pull requests use.

mod config;
mod editor;
mod engine;
mod findbar;
mod log;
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
        // A blank window takes the file; otherwise it gets a window of its own.
        let blank = self
            .windows
            .borrow()
            .iter()
            .find(|window| window.is_blank())
            .cloned();
        match blank {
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
    action("new", Box::new(move || this.new_document()));
    let this = Rc::clone(app);
    action("open", Box::new(move || this.choose_and_open()));
    let this = Rc::clone(app);
    action(
        "quit",
        Box::new(move || {
            for window in this.windows.borrow().clone() {
                window.window.close();
            }
        }),
    );
    let this = Rc::clone(app);
    action(
        "settings",
        Box::new(move || settings_window::present(this.app.active_window().as_ref())),
    );
    let this = Rc::clone(app);
    action(
        "about",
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
    app.app.set_accels_for_action("app.new", &["<Control>n"]);
    app.app.set_accels_for_action("app.open", &["<Control>o"]);
    app.app.set_accels_for_action("app.quit", &["<Control>q"]);
    app.app
        .set_accels_for_action("app.settings", &["<Control>comma"]);
    app.app.set_accels_for_action("win.save", &["<Control>s"]);
    app.app
        .set_accels_for_action("win.save-as", &["<Control><Shift>s"]);
    app.app.set_accels_for_action("win.close", &["<Control>w"]);
    app.app.set_accels_for_action("win.find", &["<Control>f"]);
    app.app
        .set_accels_for_action("win.soft-wrap", &["<Alt>z", "<Control><Shift><Alt>l"]);
    app.app
        .set_accels_for_action("win.find-replace", &["<Control>h", "<Control><Alt>f"]);
    app.app
        .set_accels_for_action("win.find-next", &["<Control>g", "F3"]);
    app.app
        .set_accels_for_action("win.find-previous", &["<Control><Shift>g", "<Shift>F3"]);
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
        // Installed, the icon is in the icon theme; run from a checkout, it
        // is beside the desktop file.
        let checkout_icons = source_root().join("linux/data/icons");
        if checkout_icons.is_dir()
            && let Some(display) = gtk::gdk::Display::default()
        {
            gtk::IconTheme::for_display(&display).add_search_path(&checkout_icons);
        }
        gtk::Window::set_default_icon_name(APP_ID);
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
