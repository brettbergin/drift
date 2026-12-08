//! drift for Linux: the GTK 4 and libadwaita shell (docs/linux.md).
//!
//! `drift [FILE...]` opens each file in a window of its own, or an empty
//! document without one. `DRIFT_SCREENSHOT=out.png` writes the first
//! window to a picture once it has drawn, and quits: what the smoke run
//! and the pictures in pull requests use.

mod editor;
mod engine;
mod findbar;
mod keys;
mod log;
mod palette;
mod picker;
mod screenshot;
mod window;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use serde_json::{Value, json};

use drift_shell::places;
use drift_shell::theme::{self, Accent, ThemeColors};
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
    theme: ThemeColors,
    windows: RefCell<Vec<Window>>,
}

impl App {
    fn open_window(self: &Rc<Self>, doc: &Value) -> Window {
        let window = Window::new(&self.app, &self.engine, &self.theme, doc);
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
        // A window showing the file already is brought forward.
        let showing = self
            .windows
            .borrow()
            .iter()
            .find(|window| window.path().is_some_and(|shown| same_file(&shown, path)))
            .cloned();
        if let Some(window) = showing {
            window.window.present();
            return;
        }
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

/// Paints the chrome in the theme's colors, as the Mac's windows are.
fn style(theme: &ThemeColors) {
    let hex = |color: theme::Rgb| format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
    let background = hex(theme.background);
    let foreground = hex(theme.foreground);
    let subtext = hex(theme.color(Accent::Subtext.source()));
    let rule = hex(theme.foreground.mixed(theme.background, 0.85));
    let focus = hex(theme.color(Accent::Focus.source()));
    let css = format!(
        "window.drift-window, window.drift-window headerbar, window.drift-window .bottom-bar {{
            background-color: {background}; color: {foreground}; box-shadow: none; }}
         window.drift-window headerbar {{ border-bottom: 1px solid {rule}; }}
         window.drift-window .bottom-bar {{ border-top: 1px solid {rule}; }}
         window.drift-window headerbar .subtitle {{ color: {subtext}; }}
         label.drift-status {{ color: {subtext}; padding: 3px 14px; font-size: 0.85em; }}
         drifteditor:focus-visible {{ outline: none; }}
         .drift-picker {{ background-color: {background}; color: {foreground}; }}
         .drift-picker-entry {{ margin: 10px; }}
         .drift-picker-list {{ background: none; }}
         .drift-picker-row {{ padding: 5px 14px; }}
         .drift-picker-key {{ font-size: 0.9em; }}
         @define-color accent_bg_color {focus};
         @define-color accent_color {focus};"
    );
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&css);
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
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
        let theme = theme::named(theme::STANDARD).expect("drift's own theme is built in");
        if theme.background.r < 0x80 {
            adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        }
        style(&theme);
        let shared = Rc::new(App {
            app: app.clone(),
            engine: Shared::new(&resources),
            theme,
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
