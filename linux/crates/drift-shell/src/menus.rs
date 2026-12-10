//! drift's menus: the main menu, a menu per area as the Mac's menu bar
//! has them (`MainMenu.swift`), and the editor's right-click menu (the
//! Mac's `EditorMenu`). The main menu is made from the command table
//! (`commands::catalog`, docs/keys.md), so a command added there shows
//! in its area's menu by itself, once the shell has its action.

use serde_json::Value;

use crate::commands::{self, Command};
use crate::git::{LineChange, LineChangeKind};

/// Commands with no meaning on Linux: hiding is the desktop's, and there
/// is no Quick Edit window to make a full one of.
pub const NOT_ON_LINUX: &[&str] = &["app.hide", "app.hide_others", "file.open_in_full_window"];

/// The menus, in the Mac's order, each with the parts of command names
/// that go in it. `app.*` is the app's own menu, first.
const AREAS: &[(&str, &[&str])] = &[
    ("drift", &["app"]),
    ("File", &["file", "tree"]),
    ("Edit", &["edit", "find", "pin"]),
    ("Selection", &["selection"]),
    ("View", &["pane", "view"]),
    ("Go", &["go", "code", "problem"]),
    ("Project", &["task", "project"]),
    ("Git", &["git"]),
    ("Flow", &["flow"]),
    ("Window", &["window", "tab"]),
];

/// The commands that start a group of their own in their menu, where
/// the Mac's has a separator before them. A change of area within a
/// menu (`find.*` after `edit.*`) starts one too.
const GROUP_STARTS: &[&str] = &[
    "app.settings",
    "app.hide",
    "app.quit",
    "file.save",
    "file.close",
    "file.settings",
    "file.close_folder",
    "edit.cut",
    "edit.toggle_comment",
    "selection.expand",
    "pane.focus_left",
    "pane.divider_left",
    "view.increase_font_size",
    "view.fold",
    "git.stage",
    "git.next_change",
    "git.commit",
    "git.switch_branch",
    "git.stash",
    "git.fetch",
    "git.log",
    "git.take_ours",
    "git.worktrees",
    "git.tags",
    "git.submodules",
    "flow.changed",
    "flow.next_step",
    "flow.review_fine",
    "flow.mark_source",
    "flow.check_rules",
    "flow.export_report",
];

/// One menu: its title and its commands, a group at a time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    /// What the menu is called: `File`.
    pub title: String,
    /// Its commands, a group between separators at a time.
    pub groups: Vec<Vec<Command>>,
}

/// The title of the menu `command` goes in.
fn area(command: &str) -> String {
    let part = command.split('.').next().unwrap_or(command);
    AREAS
        .iter()
        .find(|(_, parts)| parts.contains(&part))
        .map_or_else(
            || commands::group_title(command),
            |(title, _)| (*title).to_owned(),
        )
}

/// The main menu: every command of `catalog` that `offered` says the
/// shell has, less those with no meaning on Linux, in its area's menu,
/// in the table's order. The areas come in the Mac's order; one the Mac
/// does not have comes after them, and a menu left with nothing is not
/// there.
#[must_use]
pub fn main_menu(catalog: &[Command], offered: impl Fn(&str) -> bool) -> Vec<Menu> {
    let mut menus: Vec<Menu> = AREAS
        .iter()
        .map(|(title, _)| Menu {
            title: (*title).to_owned(),
            groups: Vec::new(),
        })
        .collect();
    let mut last_part: Vec<Option<String>> = vec![None; menus.len()];
    for command in catalog {
        if NOT_ON_LINUX.contains(&command.id.as_str()) || !offered(&command.id) {
            continue;
        }
        let title = area(&command.id);
        let index = if let Some(index) = menus.iter().position(|menu| menu.title == title) {
            index
        } else {
            menus.push(Menu {
                title,
                groups: Vec::new(),
            });
            last_part.push(None);
            menus.len() - 1
        };
        let part = command.id.split('.').next().map(str::to_owned);
        let menu = &mut menus[index];
        let starts = menu.groups.is_empty()
            || GROUP_STARTS.contains(&command.id.as_str())
            || last_part[index] != part;
        if starts {
            menu.groups.push(Vec::new());
        }
        if let Some(group) = menu.groups.last_mut() {
            group.push(command.clone());
        }
        last_part[index] = part;
    }
    menus.retain(|menu| !menu.groups.is_empty());
    menus
}

/// What an item of the Features menu does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeatureItem {
    /// Runs a feature's command, by its id.
    Run(String),
    /// Shows a feature's panel down the side, by its id.
    Show(String),
}

/// The Features menu, as the Mac's `FeaturesMenu`: each command a feature
/// added (by its id and title), then each panel's Show <title>, in groups
/// of (title, item). Empty, and so no menu, while features added nothing.
#[must_use]
pub fn features_menu(
    commands: &[(String, String)],
    panels: &[(String, String)],
) -> Vec<Vec<(String, FeatureItem)>> {
    let mut groups = Vec::new();
    if !commands.is_empty() {
        groups.push(
            commands
                .iter()
                .map(|(id, title)| (title.clone(), FeatureItem::Run(id.clone())))
                .collect(),
        );
    }
    if !panels.is_empty() {
        groups.push(
            panels
                .iter()
                .map(|(id, title)| (format!("Show {title}"), FeatureItem::Show(id.clone())))
                .collect(),
        );
    }
    groups
}

/// What is at the place right-clicked, once the caret is there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Here {
    /// Whether there is a name at the caret, to go to or mark.
    pub name: bool,
    /// Whether any text is selected, to cut or copy.
    pub selection: bool,
    /// Whether the caret's line is in a change git sees, to stage or
    /// discard.
    pub changed: bool,
}

/// What a command of the editor's menu needs at the place clicked.
#[derive(Clone, Copy)]
enum Needs {
    Nothing,
    Name,
    Selection,
    Change,
}

/// The editor menu's commands, group by group, as the Mac's: going from
/// a name, changing code, the clipboard, flow, and git on the line.
const EDITOR_GROUPS: &[&[(&str, Needs)]] = &[
    &[
        ("go.definition", Needs::Name),
        ("go.peek_definition", Needs::Name),
        ("go.references", Needs::Name),
        ("go.implementation", Needs::Name),
        ("go.callers", Needs::Name),
    ],
    &[
        ("code.rename", Needs::Name),
        ("code.quick_fix", Needs::Nothing),
        ("code.format", Needs::Nothing),
    ],
    &[
        ("edit.cut", Needs::Selection),
        ("edit.copy", Needs::Selection),
        ("edit.paste", Needs::Nothing),
    ],
    &[
        ("flow.goes_from_here", Needs::Nothing),
        ("flow.reaches_here", Needs::Nothing),
        ("flow.origin", Needs::Nothing),
        ("flow.mark_source", Needs::Name),
        ("flow.mark_sink", Needs::Name),
        ("flow.mark_check", Needs::Name),
        ("flow.sanction", Needs::Nothing),
        ("flow.point_capability", Needs::Nothing),
        ("flow.why_capability", Needs::Nothing),
    ],
    &[
        ("git.blame_line", Needs::Nothing),
        ("git.function_history", Needs::Nothing),
        ("git.stage_change", Needs::Change),
        ("git.discard_change", Needs::Change),
    ],
];

/// The editor's menu at `here`, group by group: only what applies there
/// and what `offered` says the shell has, so a group with nothing left
/// is not there at all.
#[must_use]
pub fn editor_menu(here: Here, offered: impl Fn(&str) -> bool) -> Vec<Vec<&'static str>> {
    let has = |needs: Needs| match needs {
        Needs::Nothing => true,
        Needs::Name => here.name,
        Needs::Selection => here.selection,
        Needs::Change => here.changed,
    };
    EDITOR_GROUPS
        .iter()
        .map(|group| {
            group
                .iter()
                .filter(|(id, needs)| has(*needs) && offered(id))
                .map(|(id, _)| *id)
                .collect::<Vec<_>>()
        })
        .filter(|group| !group.is_empty())
        .collect()
}

/// Whether `line` is in one of `changes`: one of its lines, or, for
/// lines that are gone, the line they were above.
#[must_use]
pub fn changed(line: u64, changes: &[LineChange]) -> bool {
    changes.iter().any(|change| {
        if change.kind == LineChangeKind::Removed {
            change.line == line
        } else {
            (change.line..change.line + change.count).contains(&line)
        }
    })
}

/// Whether the place `line`, `column` is inside what a cursor of
/// `cursor.list`'s answer selects: a right click there leaves the
/// selection as it is.
#[must_use]
pub fn in_selection(cursors: &Value, line: u64, column: u64) -> bool {
    let place = |value: &Value| -> Option<(u64, u64)> {
        Some((value.get("line")?.as_u64()?, value.get("column")?.as_u64()?))
    };
    let at = (line, column);
    cursors
        .get("cursors")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|cursor| Some((place(cursor.get("anchor")?)?, place(cursor.get("head")?)?)))
        .any(|(anchor, head)| {
            let (start, end) = if anchor <= head {
                (anchor, head)
            } else {
                (head, anchor)
            };
            start != end && start <= at && at <= end
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ids(menu: &Menu) -> Vec<Vec<&str>> {
        menu.groups
            .iter()
            .map(|group| group.iter().map(|command| command.id.as_str()).collect())
            .collect()
    }

    fn menu<'a>(menus: &'a [Menu], title: &str) -> &'a Menu {
        menus
            .iter()
            .find(|menu| menu.title == title)
            .unwrap_or_else(|| panic!("no {title} menu"))
    }

    #[test]
    fn the_menus_are_the_mac_s_in_its_order() {
        let menus = main_menu(&commands::catalog(), |_| true);
        let titles: Vec<&str> = menus.iter().map(|menu| menu.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "drift",
                "File",
                "Edit",
                "Selection",
                "View",
                "Go",
                "Project",
                "Git",
                "Flow",
                "Window"
            ]
        );
    }

    #[test]
    fn groups_are_where_the_mac_has_separators() {
        let menus = main_menu(&commands::catalog(), |_| true);
        assert_eq!(
            ids(menu(&menus, "drift")),
            vec![
                vec!["app.about", "app.notices", "app.check_for_updates"],
                vec!["app.settings"],
                vec!["app.quit"],
            ]
        );
        assert_eq!(
            ids(menu(&menus, "Selection")),
            vec![
                vec![
                    "selection.select_next_occurrence",
                    "selection.add_cursor_above",
                    "selection.add_cursor_below"
                ],
                vec!["selection.expand", "selection.shrink"],
            ]
        );
        let edit = ids(menu(&menus, "Edit"));
        assert_eq!(edit[0], vec!["edit.undo", "edit.redo"]);
        assert_eq!(edit[2], vec!["edit.toggle_comment"]);
        assert_eq!(edit[3][0], "find.show");
        assert_eq!(edit[4], vec!["pin.add", "pin.clear"]);
        let file = ids(menu(&menus, "File"));
        assert_eq!(file[1][0], "tree.new_file");
        assert_eq!(file[2], vec!["file.save", "file.save_as", "file.revert"]);
        assert_eq!(
            file[3],
            vec!["file.close", "file.close_tab", "file.remove_folder"]
        );
        assert_eq!(file[4], vec!["file.settings"]);
    }

    #[test]
    fn what_has_no_meaning_on_linux_is_left_out() {
        let menus = main_menu(&commands::catalog(), |_| true);
        let all: Vec<&str> = menus
            .iter()
            .flat_map(|menu| menu.groups.iter().flatten())
            .map(|command| command.id.as_str())
            .collect();
        for id in NOT_ON_LINUX {
            assert!(!all.contains(id), "{id}");
        }
        assert!(all.contains(&"view.language"));
        // Every other command is in a menu, once.
        assert_eq!(all.len(), commands::catalog().len() - NOT_ON_LINUX.len());
    }

    #[test]
    fn only_what_the_shell_has_shows_and_empty_menus_go() {
        let menus = main_menu(&commands::catalog(), |id| {
            id.starts_with("file.") || id == "flow.find"
        });
        let titles: Vec<&str> = menus.iter().map(|menu| menu.title.as_str()).collect();
        assert_eq!(titles, ["File", "Flow"]);
        assert_eq!(ids(menu(&menus, "Flow")), vec![vec!["flow.find"]]);
        // The file commands after the tree's still start a group.
        let file = ids(menu(&menus, "File"));
        assert_eq!(file[0][0], "file.new");
        assert_eq!(file[1][0], "file.save");
    }

    #[test]
    fn a_new_area_gets_a_menu_of_its_own_after_the_rest() {
        let mut catalog = commands::catalog();
        catalog.push(Command {
            id: "terminal.new".to_owned(),
            title: "New Terminal".to_owned(),
            key: None,
        });
        catalog.push(Command {
            id: "git.something_new".to_owned(),
            title: "Something New".to_owned(),
            key: None,
        });
        let menus = main_menu(&catalog, |_| true);
        let last = menus.last().expect("menus");
        assert_eq!(last.title, "Terminal");
        assert_eq!(ids(last), vec![vec!["terminal.new"]]);
        let git = ids(menu(&menus, "Git"));
        assert_eq!(
            git.last().and_then(|group| group.last()),
            Some(&"git.something_new")
        );
    }

    #[test]
    fn the_editor_menu_offers_what_applies_where_clicked() {
        let everything = Here {
            name: true,
            selection: true,
            changed: true,
        };
        let all = editor_menu(everything, |_| true);
        assert_eq!(all.len(), 5);
        assert_eq!(all[0][0], "go.definition");
        assert_eq!(all[2], vec!["edit.cut", "edit.copy", "edit.paste"]);

        let nothing = editor_menu(Here::default(), |_| true);
        let ids: Vec<&str> = nothing.iter().flatten().copied().collect();
        assert!(!ids.contains(&"go.definition"));
        assert!(!ids.contains(&"code.rename"));
        assert!(!ids.contains(&"edit.copy"));
        assert!(!ids.contains(&"git.stage_change"));
        assert!(ids.contains(&"edit.paste"));
        assert!(ids.contains(&"code.format"));
        // Why Is This asks of the line, whatever is on it.
        let flow = nothing
            .iter()
            .find(|group| group.contains(&"flow.sanction"))
            .unwrap();
        assert_eq!(flow.last(), Some(&"flow.why_capability"));
        // Make This the Sanctioned Way by pointing, on any line.
        assert!(flow.contains(&"flow.point_capability"));
        // The going group is gone whole.
        assert_eq!(nothing[0], vec!["code.quick_fix", "code.format"]);
    }

    #[test]
    fn the_editor_menu_leaves_out_what_the_shell_does_not_have() {
        let menu = editor_menu(
            Here {
                name: true,
                ..Here::default()
            },
            |id| id.starts_with("edit."),
        );
        assert_eq!(menu, vec![vec!["edit.paste"]]);
    }

    #[test]
    fn a_line_is_changed_inside_a_run_or_where_lines_went() {
        let changes = [
            LineChange {
                kind: LineChangeKind::Modified,
                line: 3,
                count: 2,
            },
            LineChange {
                kind: LineChangeKind::Removed,
                line: 10,
                count: 0,
            },
        ];
        assert!(!changed(2, &changes));
        assert!(changed(3, &changes));
        assert!(changed(4, &changes));
        assert!(!changed(5, &changes));
        assert!(changed(10, &changes));
        assert!(!changed(11, &changes));
    }

    #[test]
    fn a_click_in_a_selection_keeps_it() {
        let cursors = json!({ "primary": 0, "cursors": [
            { "anchor": { "line": 2, "column": 8 }, "head": { "line": 1, "column": 4 } },
            { "anchor": { "line": 5, "column": 1 }, "head": { "line": 5, "column": 1 } },
        ]});
        assert!(in_selection(&cursors, 1, 4));
        assert!(in_selection(&cursors, 1, 40));
        assert!(in_selection(&cursors, 2, 8));
        assert!(!in_selection(&cursors, 2, 9));
        assert!(!in_selection(&cursors, 1, 3));
        // A caret selects nothing.
        assert!(!in_selection(&cursors, 5, 1));
        assert!(!in_selection(&json!({}), 0, 0));
    }

    #[test]
    fn the_features_menu_has_commands_then_panels() {
        let commands = vec![("todo.add".to_owned(), "Add a To-Do".to_owned())];
        let panels = vec![("todo.list".to_owned(), "To-Dos".to_owned())];
        assert_eq!(
            features_menu(&commands, &panels),
            vec![
                vec![(
                    "Add a To-Do".to_owned(),
                    FeatureItem::Run("todo.add".to_owned())
                )],
                vec![(
                    "Show To-Dos".to_owned(),
                    FeatureItem::Show("todo.list".to_owned())
                )],
            ]
        );
        assert!(features_menu(&[], &[]).is_empty());
        assert_eq!(features_menu(&[], &panels).len(), 1);
    }
}
