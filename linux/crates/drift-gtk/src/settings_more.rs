//! The Settings window's pages that are more than a setting a row: Keys
//! (every command's key, changed by pressing the new one, written to
//! keys.toml), Project (a folder's own `.drift/servers.toml` and
//! `flow.toml`), the server list on Languages and the lists of named
//! values on Languages and Extensions. The Mac's `SettingsKeysView`,
//! `SettingsEntriesView`, `serverGrid` and `projectViews`. What each shows
//! and writes is `drift_shell::settings_pages`; this draws it.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib};
use serde_json::json;

use crate::settings_window::Ui;
use crate::window::Window;
use drift_shell::commands;
use drift_shell::keys::Chord;
use drift_shell::server_supply;
use drift_shell::settings::SettingsFile;
use drift_shell::settings_pages::{self as pages, EntryRow, KeyRow, ServerRow};
use drift_shell::toml::Value;

/// Gives a command a key, or none.
type Assign = Rc<dyn Fn(&str, Option<Chord>)>;
/// Which file a list is of, as the window stands.
type FileOf = Box<dyn Fn(&Ui) -> Option<SettingsFile>>;
/// What a list last showed: of which file, and its rows.
type ShownEntries = Rc<RefCell<Option<(Option<SettingsFile>, Vec<EntryRow>)>>>;
/// What the server list last showed, and whether drift got servers.
type ShownServers = Rc<RefCell<Option<(Vec<ServerRow>, bool)>>>;

impl Ui {
    /// The drift window in front is `front`: the Project page shows its
    /// folders (the first, unless the one shown is still one of them).
    pub(crate) fn set_front(&self, front: Option<Window>) {
        let folders = front.as_ref().map(Window::folders).unwrap_or_default();
        let keep = self
            .project
            .borrow()
            .as_ref()
            .is_some_and(|shown| folders.contains(shown));
        if !keep {
            self.project.replace(folders.first().cloned());
        }
        self.front.replace(front);
        self.refresh();
    }

    fn front_folders(&self) -> Vec<PathBuf> {
        self.front
            .borrow()
            .as_ref()
            .map(Window::folders)
            .unwrap_or_default()
    }
}

fn note(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_wrap(true);
    label.set_xalign(0.0);
    label.add_css_class("dim-label");
    label
}

fn clear(list: &gtk::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

// MARK: Keys

/// The Keys page: every command with the key it has. Click a command's
/// key and press the new one: it is the command's from then on, and
/// whichever command had it is said to have lost it.
pub(crate) fn keys_page(ui: &Rc<Ui>) -> gtk::Widget {
    const HINT: &str = "Click a command's key, then press the new one. Escape leaves it as it is.";
    let catalog = Rc::new(commands::catalog());
    let titles: Rc<Vec<(String, String)>> = Rc::new(
        catalog
            .iter()
            .map(|command| (command.id.clone(), command.title.clone()))
            .collect(),
    );
    let title_of = {
        let titles = Rc::clone(&titles);
        move |command: &str| {
            titles
                .iter()
                .find(|(id, _)| id == command)
                .map_or_else(|| command.to_owned(), |(_, title)| title.clone())
        }
    };

    let column = gtk::Box::new(gtk::Orientation::Vertical, 8);
    column.set_margin_top(12);
    column.set_margin_bottom(12);
    column.set_margin_start(12);
    column.set_margin_end(12);
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Find a command or a key"));
    column.append(&search);
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::Single);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_vexpand(true);
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_child(Some(&list));
    column.append(&scroller);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let record = gtk::Button::with_label("Record Key");
    let none = gtk::Button::with_label("No Key");
    let reset = gtk::Button::with_label("Reset");
    let message = gtk::Label::new(Some(HINT));
    message.add_css_class("dim-label");
    message.set_ellipsize(gtk::pango::EllipsizeMode::End);
    message.set_xalign(0.0);
    message.set_hexpand(true);
    buttons.append(&record);
    buttons.append(&none);
    buttons.append(&reset);
    buttons.append(&message);
    column.append(&buttons);
    column.append(&note(
        "Kept in keys.toml in the settings folder, with Ctrl written as cmd so that the file reads the same on a Mac. A key held by another command is taken from it.",
    ));

    // The command waiting for a key, if one is; the rows shown.
    let recording: Rc<RefCell<Option<String>>> = Rc::default();
    let shown: Rc<RefCell<Vec<KeyRow>>> = Rc::default();
    let selected: Rc<RefCell<Option<String>>> = Rc::default();
    let label = |chord: &Chord| {
        gtk::accelerator_parse(chord.accelerator())
            .map(|(key, held)| gtk::accelerator_get_label(key, held).to_string())
            .unwrap_or_else(|| chord.to_string())
    };

    let keys_text = {
        let ui = Rc::downgrade(ui);
        move || {
            ui.upgrade().map_or_else(String::new, |ui| {
                ui.draft
                    .borrow()
                    .text_of(&SettingsFile::Keys, &ui.store.read(&SettingsFile::Keys))
            })
        }
    };

    // Shows the rows again, as the draft and the search leave them.
    let redraw: Rc<dyn Fn()> = {
        let (list, search, catalog, recording, shown, selected) = (
            list.clone(),
            search.clone(),
            Rc::clone(&catalog),
            Rc::clone(&recording),
            Rc::clone(&shown),
            Rc::clone(&selected),
        );
        let (record, none, reset) = (record.clone(), none.clone(), reset.clone());
        let keys_text = keys_text.clone();
        Rc::new(move || {
            let all = pages::key_rows(&catalog, &keys_text());
            let rows = pages::filter_keys(&all, &search.text(), label);
            let waiting = recording.borrow().clone();
            if *shown.borrow() != rows || waiting.is_some() || list.first_child().is_none() {
                clear(&list);
                for row in &rows {
                    list.append(&key_row(
                        row,
                        waiting.as_deref() == Some(row.command.as_str()),
                        &label,
                    ));
                }
                shown.replace(rows.clone());
            }
            let chosen = selected.borrow().clone();
            let at = chosen
                .as_ref()
                .and_then(|chosen| rows.iter().position(|row| row.command == *chosen));
            if let Some(at) = at {
                list.select_row(list.row_at_index(at as i32).as_ref());
            }
            let row = at.map(|at| &rows[at]);
            record.set_sensitive(row.is_some());
            record.set_label(if waiting.is_some() {
                "Press a Key..."
            } else {
                "Record Key"
            });
            none.set_sensitive(row.is_some_and(|row| row.key.is_some()));
            reset.set_sensitive(row.is_some_and(|row| row.changed));
        })
    };
    {
        let redraw = Rc::clone(&redraw);
        ui.on_refresh(move |_| redraw());
    }
    {
        let (redraw, recording, message) =
            (Rc::clone(&redraw), Rc::clone(&recording), message.clone());
        search.connect_search_changed(move |_| {
            recording.replace(None);
            message.set_text(HINT);
            redraw();
        });
    }
    {
        let (selected, shown, redraw) =
            (Rc::clone(&selected), Rc::clone(&shown), Rc::clone(&redraw));
        let ready = Rc::new(Cell::new(true));
        list.connect_row_selected(move |_, row| {
            let command = row
                .and_then(|row| usize::try_from(row.index()).ok())
                .and_then(|at| shown.borrow().get(at).map(|row| row.command.clone()));
            if command.is_none() || *selected.borrow() == command || !ready.get() {
                return;
            }
            selected.replace(command);
            ready.set(false);
            redraw();
            ready.set(true);
        });
    }

    // Waits for the key of the selected command.
    let start: Rc<dyn Fn()> = {
        let (recording, selected, message, redraw) = (
            Rc::clone(&recording),
            Rc::clone(&selected),
            message.clone(),
            Rc::clone(&redraw),
        );
        let title_of = title_of.clone();
        Rc::new(move || {
            let Some(command) = selected.borrow().clone() else {
                return;
            };
            if recording.borrow().as_deref() == Some(command.as_str()) {
                recording.replace(None);
                message.set_text(HINT);
            } else {
                message.set_text(&format!(
                    "Press the key for {}. Escape leaves it as it is.",
                    title_of(&command)
                ));
                recording.replace(Some(command));
            }
            redraw();
        })
    };
    {
        let start = Rc::clone(&start);
        record.connect_clicked(move |_| start());
    }
    {
        // A click on a row's key records one for it.
        let (selected, shown, start) = (Rc::clone(&selected), Rc::clone(&shown), Rc::clone(&start));
        list.connect_row_activated(move |_, row| {
            if let Some(command) = usize::try_from(row.index())
                .ok()
                .and_then(|at| shown.borrow().get(at).map(|row| row.command.clone()))
            {
                selected.replace(Some(command));
                start();
            }
        });
    }

    // Gives `command` the key `chord`, or none.
    let assign: Assign = {
        let (ui, catalog, recording, message) = (
            Rc::downgrade(ui),
            Rc::clone(&catalog),
            Rc::clone(&recording),
            message.clone(),
        );
        let title_of = title_of.clone();
        let keys_text = keys_text.clone();
        Rc::new(move |command: &str, chord: Option<Chord>| {
            let Some(ui) = ui.upgrade() else { return };
            let file = keys_text();
            let loser = chord
                .as_ref()
                .and_then(|chord| pages::holder(chord, command, &catalog, &file));
            recording.replace(None);
            match (&chord, loser) {
                (Some(chord), Some(loser)) => message.set_text(&format!(
                    "{} was {}'s, which now has no key.",
                    label(chord),
                    title_of(&loser)
                )),
                _ => message.set_text(HINT),
            }
            for (path, value) in pages::key_changes(chord.as_ref(), command, &file) {
                ui.draft.borrow_mut().set(SettingsFile::Keys, &path, value);
            }
            ui.refresh();
        })
    };
    {
        let (assign, selected) = (Rc::clone(&assign), Rc::clone(&selected));
        none.connect_clicked(move |_| {
            if let Some(command) = selected.borrow().clone() {
                assign(&command, None);
            }
        });
    }
    {
        let (ui, selected, recording, message) = (
            Rc::downgrade(ui),
            Rc::clone(&selected),
            Rc::clone(&recording),
            message.clone(),
        );
        reset.connect_clicked(move |_| {
            let (Some(ui), Some(command)) = (ui.upgrade(), selected.borrow().clone()) else {
                return;
            };
            recording.replace(None);
            message.set_text(HINT);
            ui.set(SettingsFile::Keys, &command, None);
        });
    }

    // The key pressed while a command waits for one. Taken before the
    // app's own keys, which would otherwise run their commands.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let (recording, message, redraw, assign) = (
            Rc::clone(&recording),
            message.clone(),
            Rc::clone(&redraw),
            Rc::clone(&assign),
        );
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(command) = recording.borrow().clone() else {
                return glib::Propagation::Proceed;
            };
            let control = state.contains(gdk::ModifierType::CONTROL_MASK);
            let alt = state.contains(gdk::ModifierType::ALT_MASK);
            let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
            let super_ = state.contains(gdk::ModifierType::SUPER_MASK);
            if key == gdk::Key::Escape && !(control || alt || shift || super_) {
                recording.replace(None);
                message.set_text(HINT);
                redraw();
                return glib::Propagation::Stop;
            }
            let name = key
                .to_lower()
                .name()
                .map(|name| name.to_string())
                .unwrap_or_default();
            if name.contains("Control")
                || name.contains("Shift")
                || name.contains("Alt")
                || name.contains("Super")
                || name.contains("Meta")
                || name.contains("ISO_Level")
            {
                return glib::Propagation::Stop;
            }
            match pages::chord_of_press(&name, control, alt, shift, super_) {
                Some(chord) => assign(&command, Some(chord)),
                None => {
                    message.set_text("A key for a command needs Ctrl held, or is a function key.")
                }
            }
            glib::Propagation::Stop
        });
    }
    ui.window.add_controller(keys);
    column.upcast()
}

fn key_row(row: &KeyRow, waiting: bool, label: &dyn Fn(&Chord) -> String) -> gtk::ListBoxRow {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    line.set_margin_top(6);
    line.set_margin_bottom(6);
    line.set_margin_start(10);
    line.set_margin_end(10);
    let title = gtk::Label::new(Some(&row.title));
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let name = gtk::Label::new(Some(&row.command));
    name.add_css_class("dim-label");
    name.add_css_class("monospace");
    name.set_width_chars(26);
    name.set_xalign(0.0);
    let key = gtk::Label::new(Some(&if waiting {
        "Press a Key...".to_owned()
    } else {
        row.key.as_ref().map_or_else(String::new, label)
    }));
    key.set_width_chars(16);
    key.set_xalign(1.0);
    if row.changed {
        key.add_css_class("accent");
    }
    line.append(&title);
    line.append(&name);
    line.append(&key);
    let item = gtk::ListBoxRow::new();
    item.set_child(Some(&line));
    item.set_widget_name(&row.command);
    item
}

// MARK: Lists of named values

/// A list of named values of one file, under one table.
pub(crate) struct List {
    title: &'static str,
    description: &'static str,
    prefix: &'static str,
    name_hint: &'static str,
    value_hint: &'static str,
    /// Which file, as the window stands; `None` for none (no folder).
    file: FileOf,
    /// What is listed at its own value until the file gives another.
    declared: Box<dyn Fn() -> Vec<(String, Value)>>,
}

impl List {
    /// Languages: what each server is told, in config.toml.
    pub(crate) fn servers() -> Self {
        Self {
            title: "Servers' settings",
            description: "A server is named as its language's pack names it (Project > Show Language Servers lists the ones running). name.command is how it is started, as a list: [\"clangd\", \"--background-index\"]. Anything under name.settings is the server's own to read. A value is written as a config file writes one: words in quotes, a number, true or false, or a list.",
            prefix: "servers.",
            name_hint: "pyright.settings.python.analysis.typeCheckingMode",
            value_hint: "\"strict\"",
            file: Box::new(|_| Some(SettingsFile::Config)),
            declared: Box::new(Vec::new),
        }
    }

    /// Extensions: each feature's settings, at what it declares.
    pub(crate) fn features() -> Self {
        Self {
            title: "Features' settings",
            description: "A feature's settings are named by its id and the setting: todo.item. What a feature declares is listed at its own value until you give it another; a value must be the kind of thing the feature's own is.",
            prefix: "features.",
            name_hint: "todo.item",
            value_hint: "\"Task\"",
            file: Box::new(|_| Some(SettingsFile::Config)),
            declared: Box::new(|| {
                let Some(folder) =
                    drift_shell::feature_programs::folder(|name| std::env::var(name).ok())
                else {
                    return Vec::new();
                };
                let (mut programs, _) = drift_shell::feature_programs::programs(&folder);
                programs.sort_by(|one, other| one.id.cmp(&other.id));
                programs
                    .iter()
                    .flat_map(|program| {
                        program
                            .settings
                            .iter()
                            .map(|(key, value)| (format!("{}.{key}", program.id), value.clone()))
                    })
                    .collect()
            }),
        }
    }

    /// Project: what a folder's servers are told, in its own servers.toml.
    fn project_servers() -> Self {
        Self {
            title: "Language servers in this folder",
            description: "Kept in the folder's .drift/servers.toml, and laid over your own settings for the servers of this folder, a setting at a time. A folder cannot say how a server is started: a command here is ignored.",
            prefix: "servers.",
            name_hint: "pyright.settings.python.venvPath",
            value_hint: "\".venv\"",
            file: Box::new(|ui| {
                ui.project
                    .borrow()
                    .clone()
                    .map(SettingsFile::ProjectServers)
            }),
            declared: Box::new(Vec::new),
        }
    }
}

/// A list of named values: each row its name and its value, which can be
/// written over (Return) or taken out; and a row to add one.
pub(crate) fn entries_group(ui: &Rc<Ui>, list: List) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    group.set_title(list.title);
    group.set_description(Some(list.description));
    let rows = gtk::ListBox::new();
    rows.add_css_class("boxed-list");
    rows.set_selection_mode(gtk::SelectionMode::None);
    group.add(&rows);

    let adding = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    adding.set_margin_top(8);
    let name = gtk::Entry::new();
    name.set_placeholder_text(Some(list.name_hint));
    name.set_hexpand(true);
    let value = gtk::Entry::new();
    value.set_placeholder_text(Some(list.value_hint));
    value.set_hexpand(true);
    let add = gtk::Button::with_label("Add");
    adding.append(&name);
    adding.append(&value);
    adding.append(&add);
    group.add(&adding);
    let message = gtk::Label::new(None);
    message.add_css_class("dim-label");
    message.set_xalign(0.0);
    message.set_wrap(true);
    message.set_visible(false);
    group.add(&message);

    let list = Rc::new(list);
    let shown: ShownEntries = Rc::default();
    {
        let (list, rows, shown) = (Rc::clone(&list), rows.clone(), Rc::clone(&shown));
        let adding = adding.clone();
        let this = Rc::downgrade(ui);
        ui.on_refresh(move |ui| {
            let file = (list.file)(ui);
            adding.set_sensitive(file.is_some());
            let entries = file.as_ref().map_or_else(Vec::new, |file| {
                pages::entry_rows(&ui.document(file), list.prefix, &(list.declared)())
            });
            let now = (file.clone(), entries.clone());
            if shown.borrow().as_ref() == Some(&now) {
                return;
            }
            shown.replace(Some(now));
            clear(&rows);
            if entries.is_empty() {
                let row = adw::ActionRow::new();
                row.set_title("None");
                rows.append(&row);
            }
            let Some(file) = file else { return };
            for entry in entries {
                let row = adw::EntryRow::new();
                row.set_title(&entry.name);
                row.set_text(&entry.value.written());
                row.set_show_apply_button(true);
                if !entry.written {
                    row.add_css_class("dim-label");
                }
                let path = format!("{}{}", list.prefix, entry.name);
                {
                    let (this, file, path) = (this.clone(), file.clone(), path.clone());
                    row.connect_apply(move |row| {
                        if let Some(ui) = this.upgrade() {
                            ui.set(file.clone(), &path, Some(pages::entry_value(&row.text())));
                        }
                    });
                }
                let remove = gtk::Button::from_icon_name("user-trash-symbolic");
                remove.set_tooltip_text(Some(if entry.written {
                    "Remove"
                } else {
                    "Back to the feature's own value"
                }));
                remove.set_valign(gtk::Align::Center);
                remove.add_css_class("flat");
                remove.set_sensitive(entry.written);
                {
                    let (this, file) = (this.clone(), file.clone());
                    remove.connect_clicked(move |_| {
                        if let Some(ui) = this.upgrade() {
                            ui.set(file.clone(), &path, None);
                        }
                    });
                }
                row.add_suffix(&remove);
                rows.append(&row);
            }
        });
    }
    let try_add: Rc<dyn Fn()> = {
        let (list, this) = (Rc::clone(&list), Rc::downgrade(ui));
        let (name, value, message) = (name.clone(), value.clone(), message.clone());
        Rc::new(move || {
            let Some(ui) = this.upgrade() else { return };
            let Some(file) = (list.file)(&ui) else { return };
            let given = name.text().trim().to_owned();
            if !pages::entry_name_ok(&given) {
                message.set_text(&pages::entry_name_help(list.name_hint));
                message.set_visible(true);
                return;
            }
            message.set_visible(false);
            name.set_text("");
            let typed = value.text().to_string();
            value.set_text("");
            ui.set(
                file,
                &format!("{}{given}", list.prefix),
                Some(pages::entry_value(&typed)),
            );
        })
    };
    {
        let try_add = Rc::clone(&try_add);
        add.connect_clicked(move |_| try_add());
    }
    value.connect_activate(move |_| try_add());
    group
}

// MARK: Servers

/// Languages: a row for each server the packs name, its command, which
/// can be typed over, and how it stands.
pub(crate) fn servers_group(ui: &Rc<Ui>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    group.set_title("Servers by language");
    group.set_description(Some(
        "The servers each language's pack names, the first tried first. drift starts the first it finds in the project or on the search path. When none is found and drift ships with the first, drift gets it, once, into ~/.local/share/drift/servers. A command typed here is how drift starts that server instead; emptied, the pack's own is used.",
    ));
    let rows = gtk::ListBox::new();
    rows.add_css_class("boxed-list");
    rows.set_selection_mode(gtk::SelectionMode::None);
    group.add(&rows);
    let shown: ShownServers = Rc::default();
    let fields: Rc<RefCell<Vec<(String, gtk::Entry)>>> = Rc::default();
    let this = Rc::downgrade(ui);
    ui.on_refresh(move |ui| {
        let servers = ui
            .front
            .borrow()
            .as_ref()
            .and_then(|front| front.engine().run("lsp.servers", json!({})).ok())
            .map(|answer| pages::server_rows(&answer))
            .unwrap_or_default();
        let gets = !matches!(ui.value("languages.get_servers"), Value::Boolean(false));
        let now = (servers.clone(), gets);
        if shown.borrow().as_ref() != Some(&now) {
            shown.replace(Some(now));
            clear(&rows);
            fields.borrow_mut().clear();
            if servers.is_empty() {
                let row = adw::ActionRow::new();
                row.set_title("drift could not list the servers: no window is open.");
                rows.append(&row);
            }
            let bin = crate::lsp::supply_bin().unwrap_or_default();
            let mut language = String::new();
            for server in &servers {
                let row = adw::ActionRow::new();
                row.set_title(&server.name);
                let standing = server_supply::standing(
                    server.found.as_deref().map(Path::new),
                    &bin,
                    server.provided,
                    gets,
                    server.yours,
                    &server.title,
                    server.install.as_deref(),
                );
                row.set_subtitle(&glib::markup_escape_text(&standing));
                row.set_subtitle_selectable(true);
                let title = gtk::Label::new(Some(if server.language == language {
                    ""
                } else {
                    &server.title
                }));
                language.clone_from(&server.language);
                title.set_width_chars(9);
                title.set_xalign(0.0);
                title.add_css_class("heading");
                row.add_prefix(&title);
                let field = gtk::Entry::new();
                field.set_width_chars(22);
                field.set_valign(gtk::Align::Center);
                field.add_css_class("monospace");
                let setting = format!("servers.{}.command", server.name);
                let take = {
                    let (this, setting) = (this.clone(), setting.clone());
                    move |field: &gtk::Entry| {
                        if let Some(ui) = this.upgrade() {
                            let value = pages::command_setting(&field.text());
                            let now = ui.document(&SettingsFile::Config).get(&setting).cloned();
                            if value != now {
                                ui.set(SettingsFile::Config, &setting, value);
                            }
                        }
                    }
                };
                {
                    let take = take.clone();
                    field.connect_activate(move |field| take(field));
                }
                let focus = gtk::EventControllerFocus::new();
                {
                    let field = field.clone();
                    focus.connect_leave(move |_| take(&field));
                }
                field.add_controller(focus);
                row.add_suffix(&field);
                rows.append(&row);
                fields.borrow_mut().push((server.name.clone(), field));
            }
        }
        // The command each field shows: yours as the draft has it, else
        // the pack's, which is its placeholder too.
        let document = ui.document(&SettingsFile::Config);
        for (name, field) in fields.borrow().iter() {
            let Some(server) = servers.iter().find(|server| server.name == *name) else {
                continue;
            };
            field.set_placeholder_text(Some(&pages::written_command(&server.command)));
            if field.has_focus() {
                continue;
            }
            let text = match document.get(&format!("servers.{name}.command")) {
                Some(Value::Array(words)) => words
                    .iter()
                    .filter_map(|word| match word {
                        Value::String(word) => Some(word.clone()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join(" "),
                _ => pages::written_command(&server.command),
            };
            if field.text() != text {
                field.set_text(&text);
            }
        }
    });
    group
}

// MARK: Project

/// Project: the settings of a folder of the window in front, kept in the
/// folder's `.drift`.
pub(crate) fn project_page(ui: &Rc<Ui>) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let none = adw::PreferencesGroup::new();
    none.add(&note(
        "No folder is open in the window in front. Open a folder, and its own settings are here.",
    ));
    page.add(&none);

    let chooser_group = adw::PreferencesGroup::new();
    let chooser = adw::ComboRow::new();
    chooser.set_title("Folder");
    chooser_group.add(&chooser);
    page.add(&chooser_group);
    let folders: Rc<RefCell<Vec<PathBuf>>> = Rc::default();
    {
        let (this, folders) = (Rc::downgrade(ui), Rc::clone(&folders));
        chooser.connect_selected_notify(move |row| {
            let Some(ui) = this.upgrade() else { return };
            let chosen = folders.borrow().get(row.selected() as usize).cloned();
            if chosen.is_some() && *ui.project.borrow() != chosen {
                ui.project.replace(chosen);
                ui.refresh();
            }
        });
    }

    let servers = entries_group(ui, List::project_servers());
    page.add(&servers);

    let flow = adw::PreferencesGroup::new();
    flow.set_title("Flow in this folder");
    flow.set_description(Some(
        "Kept in the folder's .drift/flow.toml, with the folder's own sources and sinks, which the Flow menu marks and takes back. Rules are named as the flow list names them, with commas between.",
    ));
    let tests = adw::SwitchRow::new();
    tests.set_title("Look through test files too");
    flow.add(&tests);
    let off = adw::EntryRow::new();
    off.set_title("Rules switched off");
    off.set_show_apply_button(true);
    flow.add(&off);
    let opens = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    opens.set_margin_top(8);
    for (title, file) in [
        ("Open flow.toml", "flow.toml"),
        ("Open flow-reviews.toml", "flow-reviews.toml"),
        ("Open servers.toml", "servers.toml"),
    ] {
        let button = gtk::Button::with_label(title);
        let this = Rc::downgrade(ui);
        button.connect_clicked(move |_| {
            let Some(ui) = this.upgrade() else { return };
            let (Some(folder), Some(front)) =
                (ui.project.borrow().clone(), ui.front.borrow().clone())
            else {
                return;
            };
            open_settings_file(&front, &folder.join(".drift").join(file));
        });
        opens.append(&button);
    }
    flow.add(&opens);
    page.add(&flow);

    let console = adw::PreferencesGroup::new();
    console.set_title("What Flow looks for in this folder");
    console.set_description(Some(
        "Its sources, sinks and marks, what it requires of its paths, and how far a look goes are kept in the same flow.toml, and set in its Flow Console.",
    ));
    let show = gtk::Button::with_label("Open Flow Console");
    show.set_halign(gtk::Align::Start);
    {
        let this = Rc::downgrade(ui);
        show.connect_clicked(move |_| {
            if let Some(ui) = this.upgrade()
                && let Some(front) = ui.front.borrow().clone()
            {
                front.open_console();
                front.window.present();
            }
        });
    }
    console.add(&show);
    page.add(&console);

    {
        let this = Rc::downgrade(ui);
        tests.connect_active_notify(move |row| {
            let Some(ui) = this.upgrade() else { return };
            let Some(folder) = ui.project.borrow().clone() else {
                return;
            };
            ui.set(
                SettingsFile::ProjectFlow(folder),
                "tests",
                row.is_active().then_some(Value::Boolean(true)),
            );
        });
    }
    {
        let this = Rc::downgrade(ui);
        off.connect_apply(move |row| {
            let Some(ui) = this.upgrade() else { return };
            let Some(folder) = ui.project.borrow().clone() else {
                return;
            };
            ui.set(
                SettingsFile::ProjectFlow(folder),
                "disable",
                pages::disable_setting(&row.text()),
            );
        });
    }
    ui.on_refresh(move |ui| {
        let list = ui.front_folders();
        let project = ui.project.borrow().clone();
        none.set_visible(project.is_none());
        for shown in [&chooser_group, &servers, &flow, &console] {
            shown.set_visible(project.is_some());
        }
        if *folders.borrow() != list {
            let names: Vec<String> = list.iter().map(|folder| home_relative(folder)).collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            folders.replace(list.clone());
            chooser.set_model(Some(&gtk::StringList::new(&names)));
        }
        let Some(folder) = project else { return };
        if let Some(at) = list.iter().position(|each| *each == folder) {
            chooser.set_selected(at as u32);
        }
        let document = ui.document(&SettingsFile::ProjectFlow(folder));
        tests.set_active(matches!(document.get("tests"), Some(Value::Boolean(true))));
        let disabled = pages::disabled_rules(&document);
        if !off.has_focus() && off.text() != disabled {
            off.set_text(&disabled);
        }
    });
    page
}

/// A folder as the chooser says it: from home with `~`.
fn home_relative(folder: &Path) -> String {
    match std::env::var("HOME").ok().and_then(|home| {
        folder
            .strip_prefix(&home)
            .ok()
            .map(|rest| format!("~/{}", rest.display()))
    }) {
        Some(short) => short,
        None => folder.display().to_string(),
    }
}

/// Opens one of the files the Settings window writes, in `front`: made
/// empty first if it is not there, so that there is something to open.
fn open_settings_file(front: &Window, file: &Path) {
    if !file.exists() {
        let made = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(file, ""));
        if let Err(error) = made {
            crate::log::problem("a settings file could not be made", &error.to_string());
            return;
        }
    }
    front.open_file(file);
    front.window.present();
}
