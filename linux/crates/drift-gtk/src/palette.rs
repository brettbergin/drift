//! The command palette (`go.command_palette`) and the file finder
//! (`go.file`), each a picker over a window.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use serde_json::{Value, json};

use crate::keys::{self, Keys};
use crate::picker::{self, Found, Item, Source};
use crate::window::Window;
use drift_shell::commands::{self, Command};
use drift_shell::fuzzy;
use drift_shell::languages;

/// The most files the finder lists.
const FILES_SHOWN: usize = 60;

/// The action a command is in `window`, if it can run there now.
fn runnable(window: &Window, command: &str) -> Option<(gtk::gio::Action, Option<&'static str>)> {
    let detailed = keys::detailed_action(command);
    let (group, name) = detailed.split_once('.')?;
    let action = if group == "app" {
        window.window.application()?.lookup_action(name)
    } else {
        window.window.lookup_action(name)
    }?;
    let needs_folder = command.starts_with("git.") || command.starts_with("flow.");
    let ok = action.is_enabled()
        && (!needs_folder || window.has_folder())
        && match command {
            "flow.ask_selection" | "find.use_selection" => window
                .editor()
                .is_some_and(|ed| ed.selected_parts().iter().any(|part| !part.is_empty())),
            "flow.edit_file" | "tab.reveal" | "tab.copy_path" | "tab.copy_relative"
            | "git.blame_line" | "git.file_history" => window.front_path().is_some(),
            _ => true,
        };
    let hint = commands::desktop()["hints"][command].as_str();
    if ok || action.is_enabled() && hint.is_none() {
        Some((action, None))
    } else {
        hint.map(|text| (action, Some(text)))
    }
}

/// Every command that `window` can run, to pick one and run it.
pub fn command_palette(window: &Window, keys: &Rc<Keys>) {
    type Run = Rc<dyn Fn()>;
    let mut offered: Vec<(Command, String, Run, bool)> = keys
        .catalog()
        .iter()
        .filter(|command| command.id != "go.command_palette")
        .filter_map(|command| {
            runnable(window, &command.id).map(|(action, hint)| {
                let host = window.clone();
                let run: Run = Rc::new(move || {
                    if let Some(reason) = hint {
                        host.say(reason)
                    } else if action.is_enabled() {
                        action.activate(None)
                    }
                });
                let mut group = hint
                    .map(str::to_owned)
                    .unwrap_or_else(|| commands::group_title(&command.id));
                if hint.is_none()
                    && commands::context_ids("document")
                        .chain(commands::context_ids("selection"))
                        .any(|id| id == command.id)
                    && let Some(file) = window.front_path()
                    && let Some(name) = file.file_name()
                {
                    group.push_str(" · ");
                    group.push_str(&name.to_string_lossy());
                }
                if command.id == "git.commit"
                    && hint.is_none()
                    && window
                        .changes_panel()
                        .is_some_and(|p| p.changes().staged.is_empty())
                {
                    group = "Nothing staged · Open Changes".into();
                }
                (command.clone(), group, run, hint.is_some())
            })
        })
        .collect();
    // What features added (docs/extending.md): their commands, and a
    // command to show each panel, as the Mac's Features menu has them.
    let features = crate::control::features();
    for command in features.commands() {
        let id = command.id.clone();
        let run: Run = Rc::new(move || crate::control::invoke(&id));
        offered.push((
            Command {
                id: command.id,
                title: command.title,
                key: None,
            },
            "Features".to_owned(),
            run,
            false,
        ));
    }
    for panel in features.panels() {
        let id = panel.id.clone();
        let shown = window.clone();
        let run: Run = Rc::new(move || shown.show_feature_panel(&id, true));
        offered.push((
            Command {
                id: panel.id,
                title: format!("Show {}", panel.title),
                key: None,
            },
            "Features".to_owned(),
            run,
            false,
        ));
    }
    let offered = Rc::new(offered);
    let shown = Rc::new(std::cell::RefCell::new(Vec::<usize>::new()));

    let keys = Rc::clone(keys);
    let all = Rc::clone(&offered);
    let listed = Rc::clone(&shown);
    let search = move |query: &str| {
        let mut ranked: Vec<(i64, usize, Item)> = all
            .iter()
            .enumerate()
            .filter_map(|(index, (command, group, _, hint))| {
                if *hint && query.is_empty() {
                    return None;
                }
                let title = fuzzy::matches(query, &command.title);
                // A command's name finds it too: `save_as`.
                let by_name = fuzzy::matches(query, &command.id);
                let score = match (&title, &by_name) {
                    (Some(title), Some(name)) => title.score.max(name.score - 1),
                    (Some(title), None) => title.score,
                    (None, Some(name)) => name.score - 1,
                    (None, None) if commands::alias_matches(&command.id, query) => 0,
                    (None, None) => return None,
                };
                let item = Item {
                    title: command.title.clone(),
                    title_marks: title.map(|found| found.positions).unwrap_or_default(),
                    detail: group.clone(),
                    detail_marks: Vec::new(),
                    key: keys.label(&command.id),
                };
                Some((score, index, item))
            })
            .collect();
        if !query.is_empty() {
            // Best first; of equals, the table's order.
            ranked.sort_by(|a, b| {
                all[a.1]
                    .3
                    .cmp(&all[b.1].3)
                    .then(b.0.cmp(&a.0))
                    .then(a.1.cmp(&b.1))
            });
        }
        listed.replace(ranked.iter().map(|(_, index, _)| *index).collect());
        Found {
            items: ranked.into_iter().map(|(_, _, item)| item).collect(),
            pending: false,
        }
    };
    let choose = move |row: usize| {
        let run = shown
            .borrow()
            .get(row)
            .and_then(|index| offered.get(*index))
            .map(|(_, _, run, _)| Rc::clone(run));
        if let Some(run) = run {
            run();
        }
    };
    picker::present(
        &window.window,
        Source {
            placeholder: "Run a command",
            search: Box::new(search),
            choose: Box::new(choose),
        },
    );
}

/// The characters of `path` at `positions`, which count UTF-16 units.
fn characters_at(path: &str, positions: &[u64]) -> Vec<usize> {
    let mut found = Vec::new();
    let mut unit = 0u64;
    for (index, character) in path.chars().enumerate() {
        if positions.contains(&unit) {
            found.push(index);
        }
        unit += character.len_utf16() as u64;
    }
    found
}

/// `path`'s rows in the finder: its name, then its folder, each with the
/// characters that fit marked.
fn file_item(path: &str, positions: &[u64]) -> Item {
    let marks = characters_at(path, positions);
    let (folder, name) = match path.rfind('/') {
        Some(slash) => (&path[..slash], &path[slash + 1..]),
        None => ("", path),
    };
    let split = folder.chars().count() + usize::from(!folder.is_empty());
    Item {
        title: name.to_owned(),
        title_marks: marks
            .iter()
            .filter(|mark| **mark >= split)
            .map(|mark| mark - split)
            .collect(),
        detail: folder.to_owned(),
        detail_marks: marks.into_iter().filter(|mark| *mark < split).collect(),
        key: String::new(),
    }
}

/// The files of the window's folder, narrowed by what is typed, to open
/// one. A window of several folders looks through them all, ranked
/// together, each file's folder after its own folders.
pub fn file_finder(window: &Window) {
    let folders = window.finder_folders();
    if folders.is_empty() {
        return;
    }
    let engine = window.engine();
    let shown = Rc::new(std::cell::RefCell::new(Vec::<PathBuf>::new()));
    let listed = Rc::clone(&shown);
    let search = move |query: &str| {
        let args = if let [(workspace, _, _)] = folders.as_slice() {
            json!({ "workspace": workspace, "query": query, "limit": FILES_SHOWN })
        } else {
            let workspaces: Vec<u64> = folders.iter().map(|(id, _, _)| *id).collect();
            json!({ "workspaces": workspaces, "query": query, "limit": FILES_SHOWN })
        };
        let answer = engine.run("workspace.find", args).unwrap_or(Value::Null);
        let matches = answer
            .get("matches")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut paths = Vec::new();
        let items = matches
            .iter()
            .filter_map(|found| {
                let path = found.get("path")?.as_str()?;
                let folder = match found.get("workspace").and_then(Value::as_u64) {
                    Some(id) => folders.iter().find(|(each, _, _)| *each == id)?,
                    None => folders.first()?,
                };
                let positions: Vec<u64> = found
                    .get("positions")
                    .and_then(Value::as_array)
                    .map(|all| all.iter().filter_map(Value::as_u64).collect())
                    .unwrap_or_default();
                paths.push(folder.1.join(Path::new(path)));
                let mut item = file_item(path, &positions);
                if folders.len() > 1 {
                    item.detail = if item.detail.is_empty() {
                        folder.2.clone()
                    } else {
                        format!("{}  -  {}", item.detail, folder.2)
                    };
                }
                Some(item)
            })
            .collect();
        listed.replace(paths);
        Found {
            items,
            pending: answer
                .get("indexing")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        }
    };
    let gtk_window = window.window.clone();
    let choose = move |row: usize| {
        if let Some(whole) = shown.borrow().get(row) {
            let _ = WidgetExt::activate_action(
                &gtk_window,
                "app.open-path",
                Some(&whole.to_string_lossy().to_variant()),
            );
        }
    };
    picker::present(
        &window.window,
        Source {
            placeholder: "Go to a file",
            search: Box::new(search),
            choose: Box::new(choose),
        },
    );
}

/// Set Language (`view.language`): a list of the languages there are
/// packs for, Automatic first, to put the document in front in one.
pub fn set_language(window: &Window) {
    let Some(editor) = window.editor() else {
        return;
    };
    let engine = window.engine();
    let current = engine
        .run("doc.info", json!({ "view": editor.view() }))
        .ok()
        .and_then(|info| {
            info.get("language")
                .and_then(Value::as_str)
                .map(str::to_owned)
        });
    let answer = engine
        .run("syntax.languages", json!({}))
        .unwrap_or(Value::Null);
    let all = Rc::new(languages::choices(&answer, current.as_deref()));
    let shown = Rc::new(std::cell::RefCell::new(Vec::<usize>::new()));
    let rows = Rc::clone(&all);
    let listed = Rc::clone(&shown);
    let search = move |query: &str| {
        let mut ranked: Vec<(i64, usize, Item)> = rows
            .iter()
            .enumerate()
            .filter_map(|(index, choice)| {
                let found = fuzzy::matches(query, &choice.title)?;
                let item = Item {
                    title: choice.title.clone(),
                    title_marks: found.positions,
                    detail: choice.detail.clone(),
                    ..Item::default()
                };
                Some((found.score, index, item))
            })
            .collect();
        if !query.is_empty() {
            ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        }
        listed.replace(ranked.iter().map(|(_, index, _)| *index).collect());
        Found {
            items: ranked.into_iter().map(|(_, _, item)| item).collect(),
            pending: false,
        }
    };
    let this = window.clone();
    let choose = move |row: usize| {
        let Some(choice) = shown.borrow().get(row).and_then(|index| all.get(*index)) else {
            return;
        };
        let args = match &choice.language {
            Some(name) => json!({ "language": name }),
            None => json!({}),
        };
        let language = |editor: &crate::editor::EditorView| {
            editor
                .engine()
                .run("doc.info", json!({ "doc": editor.doc() }))
                .ok()
                .and_then(|info| info.get("language").cloned())
        };
        let before = language(&editor);
        if editor.command("doc.set_language", args).is_ok() {
            // Every pane of the document draws it in its new colors.
            this.redraw();
            // And its new language's server is shown it.
            if language(&editor) != before {
                crate::lsp::language_changed(&editor);
            }
        } else {
            this.say_briefly("The language could not be changed.");
        }
    };
    picker::present(
        &window.window,
        Source {
            placeholder: "Set the language",
            search: Box::new(search),
            choose: Box::new(choose),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_its_name_then_its_folder() {
        let item = file_item("src/main.rs", &[0, 4, 5]);
        assert_eq!(item.title, "main.rs");
        assert_eq!(item.title_marks, vec![0, 1]);
        assert_eq!(item.detail, "src");
        assert_eq!(item.detail_marks, vec![0]);
        let item = file_item("README.md", &[0]);
        assert_eq!(
            (item.title.as_str(), item.detail.as_str()),
            ("README.md", "")
        );
        assert_eq!(item.title_marks, vec![0]);
    }

    #[test]
    fn positions_count_utf16_units() {
        // The emoji is two units, one character.
        assert_eq!(characters_at("\u{1f600}ab", &[2, 3]), vec![1, 2]);
    }
}
