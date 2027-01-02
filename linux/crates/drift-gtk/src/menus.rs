//! The menus: a menu per area below the header bar, made from the command
//! table as the Mac's menu bar is (`drift_shell::menus::main_menu`), and
//! the editor's right-click menu (`drift_shell::menus::editor_menu`, the
//! Mac's `EditorMenu`). Every item is a command's action, so GTK shows
//! its key from the app's accelerators and greys it while it is off.

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use serde_json::json;

use crate::editor::EditorView;
use crate::keys;
use crate::window::Window;
use drift_shell::commands::Command;
use drift_shell::menus::{self, FeatureItem, Here, Menu};

/// Whether `window` (or its app) has the action of `command`.
fn has_action(window: &adw::ApplicationWindow, command: &str) -> bool {
    let detailed = keys::detailed_action(command);
    let Some((group, name)) = detailed.split_once('.') else {
        return false;
    };
    if group == "app" {
        window
            .application()
            .is_some_and(|app| app.lookup_action(name).is_some())
    } else {
        window.lookup_action(name).is_some()
    }
}

fn menu_of(menu: &Menu) -> gio::Menu {
    let model = gio::Menu::new();
    for group in &menu.groups {
        let section = gio::Menu::new();
        for Command { id, title, .. } in group {
            section.append(Some(title), Some(&keys::detailed_action(id)));
        }
        model.append_section(None, &section);
    }
    model
}

/// The window's menus, from the commands it has actions for: the areas
/// (File, Edit, ... Window), for the menu bar, and the app's own (drift:
/// Settings, About, Quit), for the menu at the header bar's end.
pub fn main_menus(window: &adw::ApplicationWindow) -> (gio::Menu, gio::Menu) {
    let catalog = keys::shared().map_or_else(drift_shell::commands::catalog, |keys| {
        keys.catalog().to_vec()
    });
    let areas = gio::Menu::new();
    let mut app = gio::Menu::new();
    let features = features_menu();
    for menu in menus::main_menu(&catalog, |id| has_action(window, id)) {
        if menu.title == "drift" {
            app = menu_of(&menu);
            continue;
        }
        // The Features menu goes before Window, while there is something
        // in it.
        if menu.title == "Window"
            && let Some(features) = &features
        {
            areas.append_submenu(Some("Features"), features);
        }
        areas.append_submenu(Some(&menu.title), &menu_of(&menu));
    }
    (areas, app)
}

/// The Features menu (`menus::features_menu`, the Mac's `FeaturesMenu`):
/// what features added, a command running through `app.feature-run` with
/// the key keys.toml gives its id, a panel shown through
/// `win.feature-panel`. None while features added nothing.
fn features_menu() -> Option<gio::Menu> {
    let features = crate::control::features();
    let commands: Vec<(String, String)> = features
        .commands()
        .into_iter()
        .map(|command| (command.id, command.title))
        .collect();
    let panels: Vec<(String, String)> = features
        .panels()
        .into_iter()
        .map(|panel| (panel.id, panel.title))
        .collect();
    let groups = menus::features_menu(&commands, &panels);
    if groups.is_empty() {
        return None;
    }
    let model = gio::Menu::new();
    for group in groups {
        let section = gio::Menu::new();
        for (title, item) in group {
            let (action, id) = match item {
                FeatureItem::Run(id) => (FEATURE_RUN, id),
                FeatureItem::Show(id) => ("win.feature-panel", id),
            };
            let entry = gio::MenuItem::new(Some(&title), None);
            entry.set_action_and_target_value(Some(action), Some(&id.to_variant()));
            section.append_item(&entry);
        }
        model.append_section(None, &section);
    }
    Some(model)
}

/// The app's action that runs a feature's command, by its id.
pub const FEATURE_RUN: &str = "app.feature-run";

/// What the Features menu holds now, to tell when it is to be made again.
pub fn features_signature() -> String {
    let features = crate::control::features();
    let mut said = String::new();
    for command in features.commands() {
        said.push_str(&format!("c{}\t{}\n", command.id, command.title));
    }
    for panel in features.panels() {
        said.push_str(&format!("p{}\t{}\n", panel.id, panel.title));
    }
    said
}

/// Gives `editor` its right-click menu.
pub fn attach(window: &Window, editor: &EditorView) {
    let click = gtk::GestureClick::new();
    click.set_button(gdk::BUTTON_SECONDARY);
    let this = window.downgrade();
    let weak = editor.downgrade();
    click.connect_pressed(move |gesture, presses, x, y| {
        let (Some(window), Some(editor)) = (this.upgrade(), weak.upgrade()) else {
            return;
        };
        if presses != 1 {
            return;
        }
        gesture.set_state(gtk::EventSequenceState::Claimed);
        show(&window, &editor, x, y);
    });
    editor.add_controller(click);
}

pub fn keyboard(window: &Window, editor: &EditorView) {
    let at = editor.caret_rect();
    present(
        window,
        editor,
        f64::from(at.x()),
        f64::from(at.y() + at.height()),
    );
}

/// The menu for a right click at `x`, `y` in `editor`. The caret goes to
/// where was clicked first, so what the menu does is done there, unless
/// that is in what is selected, which stays.
fn show(window: &Window, editor: &EditorView, x: f64, y: f64) {
    editor.grab_focus();
    let engine = editor.engine();
    let view = editor.view();
    if let Some((line, column)) = editor.place_at(x, y) {
        let inside = engine
            .run("cursor.list", json!({ "view": view }))
            .is_ok_and(|cursors| menus::in_selection(&cursors, line, u64::from(column)));
        if !inside {
            let _ = editor.command("cursor.set", json!({ "line": line, "column": column }));
        }
    }
    present(window, editor, x, y);
}

fn present(window: &Window, editor: &EditorView, x: f64, y: f64) {
    let here = here(editor);
    let mut groups = menus::editor_menu(here, |id| has_action(&window.window, id));
    if here.selection {
        let extras: Vec<_> = drift_shell::commands::context_ids("selection")
            .filter(|id| {
                has_action(&window.window, id) && (window.has_folder() || !id.starts_with("flow."))
            })
            .collect();
        if !extras.is_empty() {
            groups.insert(0, extras);
        }
    }
    if groups.is_empty() {
        return;
    }
    let catalog = drift_shell::commands::catalog();
    // Why Is This names what the line carries, where its own sites say.
    let why = crate::flow::why_title(window);
    let title = |id: &str| {
        if id == "flow.why_capability"
            && let Some(why) = &why
        {
            return why.clone();
        }
        catalog
            .iter()
            .find(|command| command.id == id)
            .map_or_else(|| id.to_owned(), |command| command.title.clone())
    };
    let model = gio::Menu::new();
    for group in groups {
        let section = gio::Menu::new();
        if group.contains(&"flow.mark_source") {
            model.append(
                Some(&title("flow.mark_source")),
                Some(&keys::detailed_action("flow.mark_source")),
            );
        }
        for &id in &group {
            if id == "flow.mark_source" {
                continue;
            }
            section.append(Some(&title(id)), Some(&keys::detailed_action(id)));
        }
        if group
            .first()
            .is_some_and(|id| id.starts_with("flow.") && *id != "flow.ask_selection")
        {
            model.append_submenu(Some("Flow"), &section);
        } else {
            model.append_section(None, &section);
        }
    }
    if window.front_path().is_some() {
        let file = gio::Menu::new();
        for id in drift_shell::commands::context_ids("document")
            .filter(|id| has_action(&window.window, id))
        {
            if !window.has_folder() && id != "tab.reveal" {
                continue;
            }
            let label = if id == "tab.reveal" {
                "Reveal in File Manager".to_string()
            } else {
                title(id)
            };
            file.append(Some(&label), Some(&keys::detailed_action(id)));
        }
        if file.n_items() > 0 {
            model.append_submenu(Some("File"), &file);
        }
    }
    let popover = gtk::PopoverMenu::from_model(Some(&model));
    popover.set_has_arrow(false);
    popover.set_position(gtk::PositionType::Bottom);
    popover.set_halign(gtk::Align::Start);
    popover.add_css_class("drift-editor-menu");
    popover.set_parent(editor);
    popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    popover.connect_closed(|popover| {
        // Let go of it once what was chosen has run.
        let popover = popover.clone();
        glib::idle_add_local_once(move || popover.unparent());
    });
    popover.popup();
}

/// What is at the caret of `editor`: a name, a selection, a change.
fn here(editor: &EditorView) -> Here {
    let engine = editor.engine();
    let view = editor.view();
    let name = engine
        .run("symbols.word", json!({ "view": view }))
        .ok()
        .and_then(|answer| {
            answer
                .get("word")
                .and_then(serde_json::Value::as_str)
                .map(|word| !word.is_empty())
        })
        .unwrap_or(false);
    let selection = editor.selected_parts().iter().any(|part| !part.is_empty());
    let (line, _) = editor.caret();
    let changed = engine
        .run("git.lines", json!({ "doc": editor.doc() }))
        .is_ok_and(|answer| menus::changed(line, &drift_shell::git::line_changes(&answer)));
    Here {
        name,
        selection,
        changed,
    }
}

/// A row action always receives the original widget. Detached rows are
/// ignored even when a background refresh populated the same index.
pub struct RowMenu {
    model: gio::Menu,
    group: gio::SimpleActionGroup,
    row: gtk::ListBoxRow,
}

impl RowMenu {
    pub fn add(&self, label: &str, run: impl Fn(&gtk::ListBoxRow) + 'static) {
        let name = format!("do{}", self.model.n_items());
        let action = gio::SimpleAction::new(&name, None);
        let weak = self.row.downgrade();
        action.connect_activate(move |_, _| {
            if let Some(row) = weak.upgrade().filter(|r| r.index() >= 0 && r.is_mapped()) {
                run(&row);
            }
        });
        self.group.add_action(&action);
        self.model.append(Some(label), Some(&format!("row.{name}")));
    }

    pub fn copy(&self, label: &str, text: String) {
        self.add(label, move |row| row.clipboard().set_text(&text));
    }

    pub fn open(&self, label: &str) {
        self.add(label, |row| {
            if let Some(list) = row.parent().and_downcast::<gtk::ListBox>() {
                if list.selection_mode() != gtk::SelectionMode::Multiple {
                    list.select_row(Some(row));
                }
                list.emit_by_name::<()>("row-activated", &[row]);
            }
        });
    }
}

pub fn row_actions(list: &gtk::ListBox, build: impl Fn(&RowMenu, &gtk::ListBoxRow) + 'static) {
    let show = std::rc::Rc::new(move |row: &gtk::ListBoxRow, x: i32, y: i32| {
        show_row(row, x, y, |menu| build(menu, row))
    });
    let click = gtk::GestureClick::new();
    click.set_button(3);
    let invoke = show.clone();
    click.connect_pressed(move |g, _, x, y| {
        if let Some(row) = g
            .widget()
            .and_downcast::<gtk::ListBox>()
            .and_then(|l| l.row_at_y(y as i32))
            && invoke(&row, x as i32, row.height() / 2)
        {
            g.set_state(gtk::EventSequenceState::Claimed);
        }
    });
    list.add_controller(click);
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |controller, key, _, state| {
        if (key == gdk::Key::Menu
            || key == gdk::Key::F10 && state.contains(gdk::ModifierType::SHIFT_MASK))
            && let Some(row) = controller
                .widget()
                .and_then(|w| w.focus_child())
                .and_downcast::<gtk::ListBoxRow>()
            && show(&row, 20, row.height() / 2)
        {
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    list.add_controller(keys);
}

fn show_row(row: &gtk::ListBoxRow, x: i32, y: i32, build: impl FnOnce(&RowMenu)) -> bool {
    let menu = RowMenu {
        model: gio::Menu::new(),
        group: gio::SimpleActionGroup::new(),
        row: row.clone(),
    };
    build(&menu);
    if menu.model.n_items() == 0 {
        return false;
    }
    let popup = gtk::PopoverMenu::from_model(Some(&menu.model));
    popup.insert_action_group("row", Some(&menu.group));
    popup.set_parent(row);
    popup.set_pointing_to(Some(&gdk::Rectangle::new(x, y, 1, 1)));
    popup.connect_closed(|popup| {
        let popup = popup.clone();
        glib::idle_add_local_once(move || {
            if popup.parent().is_some() {
                popup.unparent();
            }
        });
    });
    popup.popup();
    true
}

/// An individual row in a native preferences group.
pub fn on_row(row: &impl IsA<gtk::ListBoxRow>, build: impl Fn(&RowMenu) + 'static) {
    let row: &gtk::ListBoxRow = row.as_ref();
    let show = std::rc::Rc::new(move |widget: Option<gtk::Widget>, x: i32, y: i32| {
        widget
            .and_downcast::<gtk::ListBoxRow>()
            .is_some_and(|row| show_row(&row, x, y, &build))
    });
    let click = gtk::GestureClick::new();
    click.set_button(3);
    let invoke = show.clone();
    click.connect_pressed(move |g, _, x, y| {
        if invoke(g.widget(), x as i32, y as i32) {
            g.set_state(gtk::EventSequenceState::Claimed);
        }
    });
    row.add_controller(click);
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |controller, key, _, state| {
        if (key == gdk::Key::Menu
            || key == gdk::Key::F10 && state.contains(gdk::ModifierType::SHIFT_MASK))
            && show(controller.widget(), 12, 12)
        {
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    row.add_controller(keys);
}
