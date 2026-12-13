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
    let here = here(editor);
    let groups = menus::editor_menu(here, |id| has_action(&window.window, id));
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
        for id in group {
            section.append(Some(&title(id)), Some(&keys::detailed_action(id)));
        }
        model.append_section(None, &section);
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
