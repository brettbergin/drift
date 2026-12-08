//! A drift window: a header bar, one editor, a status line, and, once the
//! window is on a folder, the folder's tree down its left.
//!
//! One document a window still: tabs and panes come in L3 (docs/linux.md).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};

use crate::editor::EditorView;
use crate::engine::Shared;
use crate::findbar::FindBar;
use crate::sidebar::Sidebar;
use crate::{keys, palette};
use drift_shell::commands;
use drift_shell::theme::ThemeColors;

/// A window and what it shows.
#[derive(Clone)]
pub struct Window {
    pub window: adw::ApplicationWindow,
    editor: Rc<RefCell<EditorView>>,
    scroller: gtk::ScrolledWindow,
    title: adw::WindowTitle,
    status: gtk::Label,
    split: adw::OverlaySplitView,
    sidebar: Rc<RefCell<Option<Sidebar>>>,
    sidebar_button: gtk::ToggleButton,
    engine: Shared,
    /// The folder the file finder looks through, opened in the engine:
    /// its number and its path. Until windows have folders of their own
    /// (L2), it is the repository the file is in, or the file's folder.
    folder: Rc<RefCell<Option<(u64, PathBuf)>>>,
    find: FindBar,
    /// Who this window is to the engine's marks: its find is its own.
    scope: u64,
}

thread_local! {
    static LAST_SCOPE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

impl Window {
    /// A window on a document already open in the engine (`doc.open` or
    /// `doc.new`'s answer).
    pub fn new(app: &adw::Application, engine: &Shared, theme: &ThemeColors, doc: &Value) -> Self {
        let id = doc.get("id").and_then(Value::as_u64).unwrap_or(0);
        let view = doc.get("view").and_then(Value::as_u64).unwrap_or(id);
        let editor = EditorView::new(engine.clone(), id, view, theme.clone());
        let scope = LAST_SCOPE.with(|last| {
            last.set(last.get() + 1);
            last.get()
        });
        editor.set_scope(scope);
        let shown = Rc::new(RefCell::new(editor.clone()));
        let reach = Rc::clone(&shown);
        let find = FindBar::new(Rc::new(move || reach.borrow().clone()), scope);

        let title = adw::WindowTitle::new("drift", "");
        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&title));
        let open = gtk::Button::from_icon_name("document-open-symbolic");
        open.set_tooltip_text(Some("Open a File (Ctrl+O)"));
        open.set_action_name(Some("app.file.open"));
        header.pack_start(&open);
        let sidebar_button = gtk::ToggleButton::new();
        sidebar_button.set_icon_name("sidebar-show-symbolic");
        sidebar_button.set_tooltip_text(Some("Sidebar (Ctrl+B)"));
        sidebar_button.set_visible(false);
        header.pack_start(&sidebar_button);
        let menu = gio::Menu::new();
        let file = gio::Menu::new();
        file.append(Some("New Window"), Some("app.file.new"));
        file.append(Some("Open..."), Some("app.file.open"));
        file.append(Some("Open Folder..."), Some("app.file.open-folder"));
        file.append(Some("Save"), Some("win.file.save"));
        file.append(Some("Save As..."), Some("win.file.save-as"));
        menu.append_section(None, &file);
        let go = gio::Menu::new();
        go.append(Some("Command Palette..."), Some("win.go.command-palette"));
        go.append(Some("Go to File..."), Some("win.go.file"));
        menu.append_section(None, &go);
        let view_section = gio::Menu::new();
        view_section.append(Some("Find..."), Some("win.find.show"));
        view_section.append(Some("Find and Replace..."), Some("win.find.replace"));
        view_section.append(Some("Soft Wrap"), Some("win.view.soft-wrap"));
        menu.append_section(None, &view_section);
        let app_section = gio::Menu::new();
        app_section.append(Some("Settings..."), Some("app.app.settings"));
        app_section.append(Some("About drift"), Some("app.app.about"));
        app_section.append(Some("Quit"), Some("app.app.quit"));
        menu.append_section(None, &app_section);
        let menu_button = gtk::MenuButton::new();
        menu_button.set_icon_name("open-menu-symbolic");
        menu_button.set_menu_model(Some(&menu));
        menu_button.set_tooltip_text(Some("Main Menu"));
        header.pack_end(&menu_button);

        let scroller = gtk::ScrolledWindow::new();
        scroller.set_hexpand(true);
        scroller.set_vexpand(true);
        scroller.set_child(Some(&editor));

        let status = gtk::Label::new(None);
        status.set_xalign(1.0);
        status.add_css_class("drift-status");

        // The tree goes beside the editor once the window is on a folder.
        let split = adw::OverlaySplitView::new();
        split.set_content(Some(&scroller));
        split.set_show_sidebar(false);
        split.set_min_sidebar_width(180.0);
        split.set_max_sidebar_width(420.0);
        split.set_sidebar_width_fraction(0.22);
        split
            .bind_property("show-sidebar", &sidebar_button, "active")
            .bidirectional()
            .sync_create()
            .build();

        let body = adw::ToolbarView::new();
        body.add_top_bar(&header);
        body.set_content(Some(&split));
        body.add_bottom_bar(&find.revealer);
        body.add_bottom_bar(&status);

        let window = adw::ApplicationWindow::new(app);
        window.set_default_size(1100, 760);
        window.set_content(Some(&body));
        window.add_css_class("drift-window");

        let this = Self {
            window,
            editor: shown,
            scroller,
            title,
            status,
            split,
            sidebar: Rc::new(RefCell::new(None)),
            sidebar_button,
            engine: engine.clone(),
            folder: Rc::new(RefCell::new(None)),
            find,
            scope,
        };
        this.add_actions();
        this.watch(&editor);
        this.update();
        editor.grab_focus();
        this
    }

    fn editor(&self) -> EditorView {
        self.editor.borrow().clone()
    }

    fn watch(&self, editor: &EditorView) {
        let this = self.clone();
        editor.connect_changed(move |_| this.update());
    }

    /// The document's name, its folder, whether it is saved, and where the caret is.
    fn update(&self) {
        let editor = self.editor();
        let Ok(info) = self.engine.run("doc.info", json!({ "doc": editor.doc() })) else {
            return;
        };
        let name = info
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Untitled");
        let dirty = info.get("dirty").and_then(Value::as_bool).unwrap_or(false);
        let parent = info
            .get("path")
            .and_then(Value::as_str)
            .and_then(|path| Path::new(path).parent());
        // Inside the window's folder, the file's place in it; else its
        // folder from home.
        let folder = match (parent, self.sidebar.borrow().as_ref()) {
            (Some(parent), Some(sidebar)) => match parent.strip_prefix(sidebar.root()) {
                Ok(rest) if rest.as_os_str().is_empty() => sidebar.name().to_owned(),
                Ok(rest) => format!("{}/{}", sidebar.name(), rest.display()),
                Err(_) => home_relative(parent),
            },
            (Some(parent), None) => home_relative(parent),
            (None, Some(sidebar)) => sidebar.name().to_owned(),
            (None, None) => String::new(),
        };
        self.title.set_title(&if dirty {
            format!("{name} \u{2022}")
        } else {
            name.to_owned()
        });
        self.title.set_subtitle(&folder);
        self.window.set_title(Some(&format!("{name} - drift")));
        let has_folder = info.get("path").is_some_and(Value::is_string);
        if let Some(action) = self
            .window
            .lookup_action("go.file")
            .and_downcast::<gio::SimpleAction>()
        {
            action.set_enabled(has_folder);
        }
        let (line, column) = editor.caret();
        let language = info
            .get("language_title")
            .and_then(Value::as_str)
            .unwrap_or("Plain Text");
        let ending = info
            .get("line_ending")
            .and_then(Value::as_str)
            .unwrap_or("lf")
            .to_uppercase();
        let encoding = info
            .get("encoding")
            .and_then(Value::as_str)
            .unwrap_or("utf-8")
            .to_uppercase();
        let cursors = info.get("cursors").and_then(Value::as_u64).unwrap_or(1);
        let cursors = if cursors > 1 {
            format!("{cursors} cursors    ")
        } else {
            String::new()
        };
        self.status.set_text(&format!(
            "{cursors}Ln {}, Col {}    {language}    {encoding}    {ending}",
            line + 1,
            column + 1
        ));
    }

    /// The window's commands, each an action named after it
    /// (`commands::action_name`), which the palette offers and
    /// `keys.toml` gives keys.
    fn add_actions(&self) {
        let add = |command: &str, run: Box<dyn Fn(&Self)>| {
            let action = gio::SimpleAction::new(&commands::action_name(command), None);
            let this = self.clone();
            action.connect_activate(move |_, _| run(&this));
            self.window.add_action(&action);
        };
        add("file.save", Box::new(|this| this.save(false)));
        add("file.save_as", Box::new(|this| this.save(true)));
        add("file.close", Box::new(|this| this.window.close()));
        add("file.close_window", Box::new(|this| this.window.close()));
        // What a text field does with the keyboard in it (the find bar's,
        // a picker's), since a window's keys come before its widgets'.
        for (command, field) in [
            ("edit.undo", "text.undo"),
            ("edit.redo", "text.redo"),
            ("edit.select_all", "selection.select-all"),
            ("edit.cut", "clipboard.cut"),
            ("edit.copy", "clipboard.copy"),
            ("edit.paste", "clipboard.paste"),
        ] {
            add(
                command,
                Box::new(move |this| {
                    if let Some(focus) = this.field() {
                        let _ = focus.activate_action(field, None);
                        return;
                    }
                    let editor = this.editor();
                    match command {
                        "edit.cut" => editor.cut(),
                        "edit.copy" => {
                            editor.copy();
                        }
                        "edit.paste" => editor.paste(),
                        "edit.select_all" => {
                            let _ = editor.command("cursor.select_all", json!({}));
                        }
                        _ => {
                            let _ = editor.command(command, json!({}));
                        }
                    }
                }),
            );
        }
        // What the editor does, run in it.
        for (command, engine) in [
            ("edit.toggle_comment", "edit.toggle_comment"),
            (
                "selection.select_next_occurrence",
                "cursor.select_next_occurrence",
            ),
        ] {
            add(
                command,
                Box::new(move |this| {
                    let _ = this.editor().command(engine, json!({}));
                }),
            );
        }
        for (command, engine) in [
            ("view.fold", "fold.at"),
            ("view.unfold", "fold.open"),
            ("view.fold_all", "fold.all"),
            ("view.unfold_all", "fold.none"),
        ] {
            add(
                command,
                Box::new(move |this| {
                    let _ = this.editor().command(engine, json!({}));
                }),
            );
        }
        for (command, points) in [
            ("view.increase_font_size", Some(1.0)),
            ("view.decrease_font_size", Some(-1.0)),
            ("view.reset_font_size", None),
        ] {
            add(
                command,
                Box::new(move |_| {
                    crate::editor::font_size(points);
                }),
            );
        }
        for (command, direction) in [
            ("selection.add_cursor_above", -1),
            ("selection.add_cursor_below", 1),
        ] {
            add(
                command,
                Box::new(move |this| {
                    let _ = this
                        .editor()
                        .command("cursor.add_vertically", json!({ "direction": direction }));
                }),
            );
        }
        add(
            "go.command_palette",
            Box::new(|this| {
                if let Some(keys) = keys::shared() {
                    palette::command_palette(this, &keys);
                }
            }),
        );
        add("go.file", Box::new(palette::file_finder));
        add(
            "view.sidebar",
            Box::new(|this| {
                if this.sidebar.borrow().is_some() {
                    this.split.set_show_sidebar(!this.split.shows_sidebar());
                }
            }),
        );
        let this = self.clone();
        self.window.connect_destroy(move |_| {
            if let Some(sidebar) = this.sidebar.take() {
                sidebar.close();
            }
        });

        let find = |name: &str, run: Box<dyn Fn(&FindBar)>| {
            let action = gio::SimpleAction::new(&commands::action_name(name), None);
            let bar = self.find.clone();
            action.connect_activate(move |_, _| run(&bar));
            self.window.add_action(&action);
        };
        find("find.show", Box::new(|bar| bar.show(false)));
        find("find.replace", Box::new(|bar| bar.show(true)));
        find("find.next", Box::new(|bar| bar.look(false, false)));
        find("find.previous", Box::new(|bar| bar.look(true, false)));

        // A window starts as editor.soft_wrap says (docs/config.md); the
        // action then switches this window alone.
        let wraps = crate::config::loaded().settings.soft_wrap;
        let wrap = gio::SimpleAction::new_stateful("view.soft-wrap", None, &wraps.to_variant());
        if wraps {
            self.editor().set_wrap(true);
        }
        let this = self.clone();
        wrap.connect_activate(move |action, _| {
            let on = !action
                .state()
                .and_then(|state| state.get::<bool>())
                .unwrap_or(false);
            action.set_state(&on.to_variant());
            this.editor().set_wrap(on);
        });
        self.window.add_action(&wrap);

        let this = self.clone();
        self.window
            .connect_close_request(move |_| this.close_request());
    }

    /// The text field that has the keyboard, if one has it.
    fn field(&self) -> Option<gtk::Widget> {
        GtkWindowExt::focus(&self.window).filter(|focus| focus.is::<gtk::Text>())
    }

    /// The engine.
    pub fn engine(&self) -> Shared {
        self.engine.clone()
    }

    /// The file shown, if it has one.
    pub fn path(&self) -> Option<PathBuf> {
        self.engine
            .run("doc.info", json!({ "doc": self.editor().doc() }))
            .ok()
            .and_then(|info| info.get("path").and_then(Value::as_str).map(PathBuf::from))
    }

    /// The folder the file finder looks through, opened in the engine if
    /// it is not yet: its number and its path. `None` for a document that
    /// is in no folder.
    pub fn workspace(&self) -> Option<(u64, PathBuf)> {
        if let Some(open) = self.folder.borrow().clone() {
            return Some(open);
        }
        let folder = drift_shell::places::project_folder(&self.path()?)?;
        let opened = self
            .engine
            .run(
                "workspace.open",
                json!({ "path": folder.to_string_lossy() }),
            )
            .map_err(|failure| {
                crate::log::problem("a folder could not be opened", &failure.message);
            })
            .ok()?;
        let id = opened.get("id").and_then(Value::as_u64)?;
        let root = opened
            .get("root")
            .and_then(Value::as_str)
            .map_or(folder, PathBuf::from);
        self.folder.replace(Some((id, root.clone())));
        Some((id, root))
    }

    /// Whether the document has changes that are not saved.
    fn dirty(&self) -> bool {
        self.engine
            .run("doc.info", json!({ "doc": self.editor().doc() }))
            .ok()
            .and_then(|info| info.get("dirty").and_then(Value::as_bool))
            .unwrap_or(false)
    }

    /// Whether this window shows only an empty, untouched new document,
    /// which a file opened next can take the place of.
    pub fn is_blank(&self) -> bool {
        self.engine
            .run("doc.info", json!({ "doc": self.editor().doc() }))
            .ok()
            .is_some_and(|info| {
                info.get("path").is_none_or(Value::is_null)
                    && !info.get("dirty").and_then(Value::as_bool).unwrap_or(false)
            })
    }

    /// Shows the document `doc` in place of what the window had.
    pub fn show(&self, doc: &Value) {
        let old = self.editor().doc();
        let id = doc.get("id").and_then(Value::as_u64).unwrap_or(0);
        let view = doc.get("view").and_then(Value::as_u64).unwrap_or(id);
        let editor = EditorView::new(self.engine.clone(), id, view, crate::config::colors());
        editor.set_scope(self.scope);
        editor.set_wrap(self.editor().wraps());
        self.scroller.set_child(Some(&editor));
        self.editor.replace(editor.clone());
        self.watch(&editor);
        let _ = self.engine.run("doc.close", json!({ "doc": old }));
        // A window on a folder keeps it; else the finder's folder is the
        // new file's.
        if self.sidebar.borrow().is_none() {
            self.folder.replace(None);
        }
        self.update();
        editor.grab_focus();
    }

    /// Puts the window on the folder at `path`, in place of the one it was
    /// on, with the folder's tree down its left. `icons` is the folder the
    /// file pictures are in.
    pub fn open_folder(&self, path: &Path, icons: &Path) {
        let sidebar = match Sidebar::open(&self.engine, &crate::config::colors(), icons, path) {
            Ok(sidebar) => sidebar,
            Err(message) => {
                crate::log::problem("a folder could not be opened", &message);
                let alert =
                    adw::AlertDialog::new(Some("The folder could not be opened"), Some(&message));
                alert.add_response("ok", "OK");
                alert.present(Some(&self.window));
                return;
            }
        };
        if let Some(old) = self.sidebar.replace(Some(sidebar.clone())) {
            old.close();
        }
        self.folder
            .replace(Some((sidebar.workspace(), sidebar.root().to_path_buf())));
        let this = self.clone();
        sidebar.connect_open(move |path| this.open_file(path));
        self.split.set_sidebar(Some(sidebar.widget()));
        // Under Xvfb, libadwaita 1.5 warns of a width that is not one while
        // the sidebar slides in (its animation's progress is not a number
        // for some frames); where it lands is right.
        self.split.set_show_sidebar(true);
        self.sidebar_button.set_visible(true);
        self.update();
    }

    /// The folder the window is on, if it is on one.
    pub fn folder(&self) -> Option<PathBuf> {
        self.sidebar
            .borrow()
            .as_ref()
            .map(|sidebar| sidebar.root().to_path_buf())
    }

    /// Shows the file at `path`, as a click in the tree asks. The window
    /// shows one document, so one with unsaved changes is kept, and the
    /// file opens in a window of its own (tabs come in L3).
    fn open_file(&self, path: &Path) {
        let current = self
            .engine
            .run("doc.info", json!({ "doc": self.editor().doc() }))
            .ok()
            .and_then(|info| info.get("path").and_then(Value::as_str).map(PathBuf::from));
        if current.as_deref() == Some(path) {
            self.editor().grab_focus();
            return;
        }
        if self.dirty() {
            if let Some(app) = self.window.application() {
                app.open(&[gio::File::for_path(path)], "");
            }
            return;
        }
        match self
            .engine
            .run("doc.open", json!({ "path": path.to_string_lossy() }))
        {
            Ok(doc) => self.show(&doc),
            Err(failure) => {
                crate::log::problem("a file could not be opened", &failure.message);
                let alert = adw::AlertDialog::new(
                    Some("The file could not be opened"),
                    Some(&failure.message),
                );
                alert.add_response("ok", "OK");
                alert.present(Some(&self.window));
            }
        }
    }

    fn save(&self, choose: bool) {
        let editor = self.editor();
        let has_path = self
            .engine
            .run("doc.info", json!({ "doc": editor.doc() }))
            .ok()
            .and_then(|info| info.get("path").and_then(Value::as_str).map(str::to_owned))
            .is_some();
        if has_path && !choose {
            self.save_to(None);
            return;
        }
        let dialog = gtk::FileDialog::new();
        dialog.set_title("Save As");
        let this = self.clone();
        dialog.save(
            Some(&self.window),
            None::<&gio::Cancellable>,
            move |chosen| {
                if let Some(path) = chosen.ok().and_then(|file| file.path()) {
                    this.save_to(Some(&path));
                }
            },
        );
    }

    fn save_to(&self, path: Option<&Path>) -> bool {
        let editor = self.editor();
        let mut args = json!({ "doc": editor.doc() });
        if let Some(path) = path {
            args["path"] = json!(path.to_string_lossy());
        }
        match self.engine.run("doc.save", args) {
            Ok(_) => {
                self.update();
                true
            }
            Err(failure) => {
                let alert = adw::AlertDialog::new(
                    Some("The file could not be saved"),
                    Some(&failure.message),
                );
                alert.add_response("ok", "OK");
                alert.present(Some(&self.window));
                false
            }
        }
    }

    fn close_request(&self) -> glib::Propagation {
        if !self.dirty() {
            let _ = self
                .engine
                .run("doc.close", json!({ "doc": self.editor().doc() }));
            return glib::Propagation::Proceed;
        }
        let alert = adw::AlertDialog::new(
            Some("Save changes before closing?"),
            Some("What you have not saved is lost if you close without saving."),
        );
        alert.add_responses(&[
            ("cancel", "Cancel"),
            ("discard", "Close Without Saving"),
            ("save", "Save"),
        ]);
        alert.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
        alert.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        alert.set_default_response(Some("save"));
        alert.set_close_response("cancel");
        let this = self.clone();
        alert.connect_response(None, move |_, response| match response {
            "discard" => {
                let _ = this
                    .engine
                    .run("doc.close", json!({ "doc": this.editor().doc() }));
                this.window.destroy();
            }
            "save" => {
                this.save(false);
                if !this.dirty() {
                    let _ = this
                        .engine
                        .run("doc.close", json!({ "doc": this.editor().doc() }));
                    this.window.destroy();
                }
            }
            _ => {}
        });
        alert.present(Some(&self.window));
        glib::Propagation::Stop
    }
}

/// `folder` with the home folder written `~`.
fn home_relative(folder: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME")
        && let Ok(rest) = folder.strip_prefix(&home)
    {
        return if rest.as_os_str().is_empty() {
            "~".to_owned()
        } else {
            format!("~/{}", rest.display())
        };
    }
    folder.display().to_string()
}
