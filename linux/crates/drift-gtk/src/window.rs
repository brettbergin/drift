//! A drift window: a header bar, one editor, and a status line.
//!
//! L0 shows one document a window. Tabs, panes and the folder tree come in
//! later milestones (docs/linux.md).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};

use crate::editor::EditorView;
use crate::engine::Shared;
use crate::findbar::FindBar;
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
        let menu = gio::Menu::new();
        let file = gio::Menu::new();
        file.append(Some("New Window"), Some("app.file.new"));
        file.append(Some("Open..."), Some("app.file.open"));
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

        let body = adw::ToolbarView::new();
        body.add_top_bar(&header);
        body.set_content(Some(&scroller));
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
        let folder = info
            .get("path")
            .and_then(Value::as_str)
            .and_then(|path| Path::new(path).parent())
            .map(home_relative)
            .unwrap_or_default();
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
        self.folder.replace(None);
        self.update();
        editor.grab_focus();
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
