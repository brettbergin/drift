//! drift's commands: each menu item's name, title and default key, read
//! from the table in docs/keys.md, which the Mac's menu is held to by a
//! test (`MainMenuTests`). So the Linux shell knows every command the Mac
//! has, by the same names, with no list of its own to keep in step.
//!
//! A command the Linux shell can run is a `gio` action named after it
//! ([`action_name`]); the palette offers those, and `keys.toml` gives them
//! their keys.

/// A command of drift's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    /// `file.save_as`.
    pub id: String,
    /// What a menu or the palette calls it: `Save As...`.
    pub title: String,
    /// Its default key on the Mac, as written there (`cmd+shift+s`).
    pub key: Option<String>,
}

const KEYS_DOC: &str = include_str!("../../../../docs/keys.md");

/// Every command, in the order of the table.
#[must_use]
pub fn catalog() -> Vec<Command> {
    parse(KEYS_DOC)
}

/// The commands in the first table after "## Commands and their default
/// keys" of `doc`.
fn parse(doc: &str) -> Vec<Command> {
    doc.lines()
        .skip_while(|line| !line.starts_with("## Commands and their default keys"))
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'))
        .filter_map(row)
        .collect()
}

/// `` | `file.save` | Save: ... | `cmd+s` | ``, read.
fn row(line: &str) -> Option<Command> {
    let cells: Vec<&str> = line.trim().trim_matches('|').split(" | ").collect();
    let [id, does, key] = cells.as_slice() else {
        return None;
    };
    let id = id.trim().strip_prefix('`')?.strip_suffix('`')?;
    let title = does.split(": ").next().unwrap_or(does).trim();
    let key = key.trim().trim_matches('`');
    Some(Command {
        id: id.to_owned(),
        title: title.to_owned(),
        key: (!key.is_empty()).then(|| key.to_owned()),
    })
}

/// The `gio` action a command is: `file.save_as` is `file.save-as`
/// (action names take no `_`), in the window's group (`win.`) or the
/// app's (`app.`).
#[must_use]
pub fn action_name(command: &str) -> String {
    command.replace('_', "-")
}

/// What the palette says a command is part of: `File` for `file.save`.
#[must_use]
pub fn group_title(command: &str) -> String {
    let group = command.split('.').next().unwrap_or(command);
    match group {
        "app" => "drift".to_owned(),
        "go" => "Go".to_owned(),
        other => {
            let mut characters = other.chars();
            characters
                .next()
                .map(|first| first.to_uppercase().chain(characters).collect())
                .unwrap_or_default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(id: &str) -> Command {
        catalog()
            .into_iter()
            .find(|command| command.id == id)
            .unwrap_or_else(|| panic!("no {id}"))
    }

    #[test]
    fn ask_has_a_keyboard_command() {
        let ask = find("flow.chat");
        assert_eq!(ask.title, "Ask Drift...");
        assert!(ask.key.is_some());
        let rules = find("flow.rules");
        assert_eq!(rules.title, "Project Rules...");
        assert!(rules.key.is_some());
    }

    #[test]
    fn the_catalog_is_the_table_in_keys_md() {
        let all = catalog();
        assert!(all.len() > 150, "{}", all.len());
        assert_eq!(all[0].id, "app.about");
        assert_eq!(
            find("go.command_palette"),
            Command {
                id: "go.command_palette".to_owned(),
                title: "Command Palette...".to_owned(),
                key: Some("cmd+shift+p".to_owned()),
            }
        );
        assert_eq!(find("go.file").title, "Go to File...");
        assert_eq!(find("file.revert").key, None);
        assert_eq!(
            find("go.matching_bracket").key.as_deref(),
            Some("cmd+shift+\\")
        );
    }

    #[test]
    fn every_command_has_a_name_and_a_title() {
        for command in catalog() {
            assert!(command.id.contains('.'), "{}", command.id);
            assert!(!command.title.is_empty(), "{}", command.id);
            assert!(!command.title.contains('`'), "{}", command.id);
        }
    }

    #[test]
    fn names_are_once_each() {
        let mut ids: Vec<String> = catalog().into_iter().map(|command| command.id).collect();
        let count = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), count);
    }

    #[test]
    fn actions_have_no_underscores() {
        assert_eq!(action_name("file.save_as"), "file.save-as");
        assert_eq!(group_title("file.save_as"), "File");
        assert_eq!(group_title("app.quit"), "drift");
    }
}

#[test]
fn desktop_commands_are_searchable() {
    let commands = catalog();
    for id in [
        "flow.ask_selection",
        "flow.edit_file",
        "tab.pin",
        "tab.list",
        "tab.copy_path",
        "tab.copy_relative",
        "tab.reveal",
        "tab.close_saved",
        "tab.close_others",
        "tree.copy_path",
        "tree.copy_relative",
        "tree.open_side",
        "go.context_menu",
    ] {
        assert!(commands.iter().any(|c| c.id == id), "{id}");
    }
}

/// The same ordered actions and palette vocabulary bundled with AppKit.
pub fn desktop() -> &'static serde_json::Value {
    static ACTIONS: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    ACTIONS.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../Resources/desktop-actions.json"))
            .expect("bundled desktop actions")
    })
}

/// Ordered command IDs for a target, with blank group separators.
pub fn context_ids(target: &str) -> impl Iterator<Item = &'static str> {
    desktop()[target]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
}

/// Whether this query is a prefix of a command synonym.
pub fn alias_matches(id: &str, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    !query.is_empty()
        && desktop()["aliases"][id]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .any(|word| word.starts_with(&query))
}

#[test]
fn every_context_item_is_a_known_command() {
    let all = catalog();
    for target in ["selection", "document", "tab", "tree"] {
        let ids: Vec<_> = context_ids(target).collect();
        assert!(!ids.is_empty());
        for id in ids {
            assert!(id.is_empty() || all.iter().any(|c| c.id == id), "{id}");
        }
    }
    assert!(alias_matches("git.history", "Log"));
    assert!(!alias_matches("git.history", ""));
}
