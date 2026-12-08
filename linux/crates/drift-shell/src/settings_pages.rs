//! What the Settings window's Keys, Languages, Extensions and Project
//! pages show and write, with no GTK: the Mac's `KeyAssignment`
//! (SettingsDraft.swift), `SettingsEntriesView` and `SettingsKeysView`
//! (SettingsLists.swift), and the server grid of `SettingsPanes`.

use serde_json::Value as Json;

use crate::commands::Command;
use crate::keys::{Chord, Keymap, Modifiers};
use crate::toml::{Document, Value};

// MARK: Keys

/// A command as the list of keys shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyRow {
    /// Its name in keys.toml: `file.save`.
    pub command: String,
    /// Its title: `Save`.
    pub title: String,
    /// The key it has now, if any.
    pub key: Option<Chord>,
    /// Whether the keys file says something of it.
    pub changed: bool,
}

/// Every command of `catalog` in order, with the key `file` (the text of
/// keys.toml) leaves it with.
#[must_use]
pub fn key_rows(catalog: &[Command], file: &str) -> Vec<KeyRow> {
    let keymap = Keymap::new(catalog, Some(file));
    let document = Document::parse(file);
    catalog
        .iter()
        .map(|command| KeyRow {
            command: command.id.clone(),
            title: command.title.clone(),
            key: keymap.key(&command.id).cloned(),
            changed: document
                .entries
                .iter()
                .any(|entry| entry.path == command.id),
        })
        .collect()
}

/// The rows that have `query` in their title, their name or their key
/// (as the file writes it, or as GTK labels it: `label`).
#[must_use]
pub fn filter_keys(rows: &[KeyRow], query: &str, label: impl Fn(&Chord) -> String) -> Vec<KeyRow> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return rows.to_vec();
    }
    rows.iter()
        .filter(|row| {
            row.title.to_lowercase().contains(&query)
                || row.command.contains(&query)
                || row.key.as_ref().is_some_and(|key| {
                    key.to_string().contains(&query) || label(key).to_lowercase().contains(&query)
                })
        })
        .cloned()
        .collect()
}

/// The command that has `chord` now and is not `command`, if one does:
/// the one that would lose it.
#[must_use]
pub fn holder(chord: &Chord, besides: &str, catalog: &[Command], file: &str) -> Option<String> {
    let keymap = Keymap::new(catalog, Some(file));
    let mut holders: Vec<&str> = keymap
        .bindings()
        .filter(|(command, key)| *command != besides && key.accelerator() == chord.accelerator())
        .map(|(command, _)| command)
        .collect();
    holders.sort_unstable();
    holders.first().map(|command| (*command).to_owned())
}

/// What to write in the keys file so that `command` has `chord` (`None`
/// is no key at all): its own line, and for a command the file had given
/// that key, a line that leaves it with none, since the file may give a
/// key once.
#[must_use]
pub fn key_changes(
    chord: Option<&Chord>,
    command: &str,
    file: &str,
) -> Vec<(String, Option<Value>)> {
    let mut changes = Vec::new();
    if let Some(chord) = chord {
        for entry in Document::parse(file).entries {
            if entry.path == command {
                continue;
            }
            if let Value::String(text) = &entry.value
                && Chord::parse(text)
                    .is_some_and(|given| given.accelerator() == chord.accelerator())
            {
                changes.push((entry.path.clone(), Some(Value::String(String::new()))));
            }
        }
    }
    changes.push((
        command.to_owned(),
        Some(Value::String(
            chord.map_or_else(String::new, ToString::to_string),
        )),
    ));
    changes
}

/// The chord a key pressed is, from GDK's name for the key
/// (`gdk_keyval_name` of it without Shift's effect: `a`, `Left`,
/// `BackSpace`, `comma`, `F5`) and what was held. Control is written as
/// `cmd`, which is Ctrl on Linux, so that the file reads the same on a
/// Mac; Control with Super is `cmd+ctrl`. `None` for a key a command
/// cannot have: one typed with, without Ctrl, or a modifier alone.
#[must_use]
pub fn chord_of_press(
    key: &str,
    control: bool,
    alt: bool,
    shift: bool,
    super_: bool,
) -> Option<Chord> {
    let named = match key {
        "Left" => "left",
        "Right" => "right",
        "Up" => "up",
        "Down" => "down",
        "Return" | "KP_Enter" => "return",
        "Tab" | "ISO_Left_Tab" => "tab",
        "space" => "space",
        "Escape" => "escape",
        "BackSpace" => "delete",
        "Delete" => "forward_delete",
        "Home" => "home",
        "End" => "end",
        "Page_Up" => "page_up",
        "Page_Down" => "page_down",
        "backslash" => "\\",
        "slash" => "/",
        "comma" => ",",
        "period" => ".",
        "semicolon" => ";",
        "apostrophe" => "'",
        "grave" => "`",
        "equal" => "=",
        "minus" => "-",
        "plus" => "+",
        "bracketleft" => "[",
        "bracketright" => "]",
        other => {
            let lower = other.to_lowercase();
            if lower.chars().count() == 1 || lower.starts_with('f') {
                return Chord::parse(&written(&lower, control, alt, shift, super_));
            }
            return None;
        }
    };
    Chord::parse(&written(named, control, alt, shift, super_))
}

fn written(key: &str, control: bool, alt: bool, shift: bool, super_: bool) -> String {
    let held = Modifiers {
        control: control && super_,
        option: alt,
        shift,
        command: control,
    };
    let mut text = String::new();
    for (on, name) in [
        (held.control, "ctrl"),
        (held.option, "opt"),
        (held.shift, "shift"),
        (held.command, "cmd"),
    ] {
        if on {
            text.push_str(name);
            text.push('+');
        }
    }
    text.push_str(key);
    text
}

// MARK: Lists of named values

/// A named value of one file under one table: a server's setting, a
/// feature's.
#[derive(Clone, Debug, PartialEq)]
pub struct EntryRow {
    /// The name after the table: `pyright.settings.python.venvPath`.
    pub name: String,
    /// Its value.
    pub value: Value,
    /// Whether the file says it; one that does not is declared, at its
    /// own value.
    pub written: bool,
}

/// What a list shows of `document` under `prefix` (`servers.`): what is
/// declared, at the file's value for it if it gives one, then whatever
/// else the file says.
#[must_use]
pub fn entry_rows(
    document: &Document,
    prefix: &str,
    declared: &[(String, Value)],
) -> Vec<EntryRow> {
    let entries: Vec<_> = document
        .entries
        .iter()
        .filter(|entry| entry.path.starts_with(prefix))
        .collect();
    let mut rows: Vec<EntryRow> = declared
        .iter()
        .map(|(name, value)| {
            let said = entries
                .iter()
                .find(|entry| entry.path == format!("{prefix}{name}"));
            EntryRow {
                name: name.clone(),
                value: said.map_or_else(|| value.clone(), |said| said.value.clone()),
                written: said.is_some(),
            }
        })
        .collect();
    for entry in entries {
        if !rows
            .iter()
            .any(|row| format!("{prefix}{}", row.name) == entry.path)
        {
            rows.push(EntryRow {
                name: entry.path[prefix.len()..].to_owned(),
                value: entry.value.clone(),
                written: true,
            });
        }
    }
    rows
}

/// What `text` is as a value: as a file writes one if it is, and
/// otherwise the words themselves.
#[must_use]
pub fn entry_value(text: &str) -> Value {
    let text = text.trim();
    Value::read(text).unwrap_or_else(|| Value::String(text.to_owned()))
}

/// Whether `name` can be given in a list: the server's or the feature's
/// name, a dot, and the setting's, with no space.
#[must_use]
pub fn entry_name_ok(name: &str) -> bool {
    let name = name.trim();
    let parts: Vec<&str> = name.split('.').collect();
    parts.len() >= 2
        && !parts.iter().any(|part| part.is_empty())
        && !name.contains(char::is_whitespace)
}

/// What a list says when a name cannot be given.
#[must_use]
pub fn entry_name_help(hint: &str) -> String {
    format!("A name is the server's or the feature's, a dot, and the setting's: {hint}")
}

// MARK: Servers

/// A server a pack names, as the engine's `lsp.servers` gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerRow {
    /// Its pack: `python`.
    pub language: String,
    /// Its pack's title: `Python`.
    pub title: String,
    /// Its name: `pyright`.
    pub name: String,
    /// How it is started: as your settings say, if they say.
    pub command: Vec<String>,
    /// Whether your settings say how.
    pub yours: bool,
    /// How a person gets it.
    pub install: Option<String>,
    /// Whether drift can get it itself.
    pub provided: bool,
    /// Where its program is on the search path, if it is there.
    pub found: Option<String>,
}

/// The servers of `lsp.servers`' answer, in its order (by pack).
#[must_use]
pub fn server_rows(answer: &Json) -> Vec<ServerRow> {
    let text = |value: &Json| value.as_str().map(str::to_owned);
    answer
        .get("servers")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .filter_map(|server| {
            Some(ServerRow {
                language: text(server.get("language")?)?,
                title: server
                    .get("title")
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                name: text(server.get("name")?)?,
                command: server
                    .get("command")
                    .and_then(Json::as_array)
                    .map(|words| words.iter().filter_map(text).collect())
                    .unwrap_or_default(),
                yours: server.get("yours").and_then(Json::as_bool) == Some(true),
                install: server.get("install").and_then(text),
                provided: server.get("provide").is_some_and(Json::is_object),
                found: server.get("found").and_then(text),
            })
        })
        .collect()
}

/// A command as the Settings window shows it: its words, with a space
/// between each.
#[must_use]
pub fn written_command(command: &[String]) -> String {
    command.join(" ")
}

/// A command as it is typed: its words, by the spaces between.
#[must_use]
pub fn command_words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

/// What to write for `server`'s command when `typed` is in its field:
/// the words as a list, or nothing (the pack's own) for an empty one.
#[must_use]
pub fn command_setting(typed: &str) -> Option<Value> {
    let words = command_words(typed);
    (!words.is_empty()).then(|| Value::Array(words.into_iter().map(Value::String).collect()))
}

// MARK: Project

/// The rules a folder's flow.toml switches off (`disable`), as the field
/// shows them: names with commas between.
#[must_use]
pub fn disabled_rules(flow: &Document) -> String {
    match flow.get("disable") {
        Some(Value::Array(names)) => names
            .iter()
            .filter_map(|name| match name {
                Value::String(name) => Some(name.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

/// What to write for `disable` when `typed` is in its field: the names
/// between commas, or nothing.
#[must_use]
pub fn disable_setting(typed: &str) -> Option<Value> {
    let names: Vec<Value> = typed
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| Value::String(name.to_owned()))
        .collect();
    (!names.is_empty()).then_some(Value::Array(names))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands;
    use serde_json::json;

    #[test]
    fn the_keys_are_listed_with_what_the_file_says() {
        let catalog = commands::catalog();
        let rows = key_rows(&catalog, "\"file.save\" = \"cmd+shift+k\"\n");
        assert_eq!(rows.len(), catalog.len());
        let save = rows
            .iter()
            .find(|row| row.command == "file.save")
            .expect("save");
        assert_eq!(save.title, "Save");
        assert_eq!(save.key, Chord::parse("cmd+shift+k"));
        assert!(save.changed);
        let open = rows
            .iter()
            .find(|row| row.command == "file.open")
            .expect("open");
        assert_eq!(open.key, Chord::parse("cmd+o"));
        assert!(!open.changed);

        let found = filter_keys(&rows, "SAVE", |_| String::new());
        assert!(
            found.iter().all(
                |row| row.title.to_lowercase().contains("save") || row.command.contains("save")
            )
        );
        assert!(found.iter().any(|row| row.command == "file.save"));
        let by_key = filter_keys(&rows, "Primary+O", |key| {
            if key.to_string() == "cmd+o" {
                "Primary+O".to_owned()
            } else {
                String::new()
            }
        });
        assert_eq!(by_key.len(), 1);
        assert_eq!(by_key[0].command, "file.open");
    }

    #[test]
    fn a_key_given_is_taken_from_the_command_that_had_it() {
        let catalog = commands::catalog();
        let chord = Chord::parse("cmd+o").expect("a chord");
        assert_eq!(
            holder(&chord, "file.save", &catalog, "").as_deref(),
            Some("file.open")
        );
        assert_eq!(holder(&chord, "file.open", &catalog, ""), None);
        // The file gave it to file.save already: giving it to find.find
        // leaves file.save with none.
        let file = "\"file.save\" = \"cmd+o\"\n";
        let changes = key_changes(Some(&chord), "find.find", file);
        assert_eq!(
            changes,
            vec![
                ("file.save".to_owned(), Some(Value::String(String::new()))),
                (
                    "find.find".to_owned(),
                    Some(Value::String("cmd+o".to_owned()))
                ),
            ]
        );
        assert_eq!(
            key_changes(None, "file.save", file),
            vec![("file.save".to_owned(), Some(Value::String(String::new())))]
        );
    }

    #[test]
    fn a_key_pressed_is_written_the_mac_s_way() {
        assert_eq!(
            chord_of_press("k", true, false, true, false).map(|c| c.to_string()),
            Some("shift+cmd+k".to_owned())
        );
        assert_eq!(
            chord_of_press("Left", true, true, false, true).map(|c| c.to_string()),
            Some("ctrl+opt+cmd+left".to_owned())
        );
        assert_eq!(
            chord_of_press("comma", true, false, false, false).map(|c| c.to_string()),
            Some("cmd+,".to_owned())
        );
        assert_eq!(
            chord_of_press("F5", false, false, false, false).map(|c| c.to_string()),
            Some("f5".to_owned())
        );
        assert_eq!(
            chord_of_press("BackSpace", true, false, false, false).map(|c| c.to_string()),
            Some("cmd+delete".to_owned())
        );
        assert_eq!(
            chord_of_press("a", false, false, false, false),
            None,
            "typed with"
        );
        assert_eq!(chord_of_press("Control_L", true, false, false, false), None);
        // What is written reads back as the same key.
        let chord = chord_of_press("plus", true, false, false, false).expect("plus");
        assert_eq!(Chord::parse(&chord.to_string()), Some(chord));
    }

    #[test]
    fn lists_show_what_is_declared_then_what_the_file_says() {
        let document = Document::parse(
            "[features.todo]\nitem = \"Chore\"\n[features.clock]\nformat = \"24h\"\n",
        );
        let declared = vec![
            ("todo.item".to_owned(), Value::String("Task".to_owned())),
            ("todo.limit".to_owned(), Value::Integer(10)),
        ];
        let rows = entry_rows(&document, "features.", &declared);
        assert_eq!(
            rows,
            vec![
                EntryRow {
                    name: "todo.item".to_owned(),
                    value: Value::String("Chore".to_owned()),
                    written: true
                },
                EntryRow {
                    name: "todo.limit".to_owned(),
                    value: Value::Integer(10),
                    written: false
                },
                EntryRow {
                    name: "clock.format".to_owned(),
                    value: Value::String("24h".to_owned()),
                    written: true
                },
            ]
        );
        assert_eq!(entry_value(" 12 "), Value::Integer(12));
        assert_eq!(
            entry_value("\"strict\""),
            Value::String("strict".to_owned())
        );
        assert_eq!(entry_value("strict"), Value::String("strict".to_owned()));
        assert_eq!(
            entry_value("[\"a\", \"b\"]"),
            Value::Array(vec![
                Value::String("a".to_owned()),
                Value::String("b".to_owned())
            ])
        );
        assert!(entry_name_ok("pyright.settings.python.venvPath"));
        assert!(!entry_name_ok("pyright"));
        assert!(!entry_name_ok("pyright..x"));
        assert!(!entry_name_ok("py right.x"));
    }

    #[test]
    fn the_servers_are_read_from_the_engine() {
        let answer = json!({"servers": [
            {"language": "python", "title": "Python", "name": "pyright",
             "command": ["pyright-langserver", "--stdio"], "yours": false,
             "install": "npm install -g pyright",
             "provide": {"by": "npm", "package": "pyright"},
             "found": null},
            {"language": "c", "title": "C", "name": "clangd", "command": ["clangd"],
             "yours": true, "install": null, "provide": null, "found": "/usr/bin/clangd"}
        ]});
        let rows = server_rows(&answer);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "pyright");
        assert!(rows[0].provided);
        assert_eq!(rows[0].install.as_deref(), Some("npm install -g pyright"));
        assert_eq!(
            written_command(&rows[0].command),
            "pyright-langserver --stdio"
        );
        assert!(rows[1].yours);
        assert_eq!(rows[1].found.as_deref(), Some("/usr/bin/clangd"));
        assert!(!rows[1].provided);
        assert_eq!(
            command_setting("  clangd   --background-index "),
            Some(Value::Array(vec![
                Value::String("clangd".to_owned()),
                Value::String("--background-index".to_owned())
            ]))
        );
        assert_eq!(command_setting("  "), None);
    }

    #[test]
    fn a_folder_s_rules_switched_off_are_names_with_commas() {
        let flow = Document::parse("disable = [\"Shell commands\", \"Template rendering\"]\n");
        assert_eq!(disabled_rules(&flow), "Shell commands, Template rendering");
        assert_eq!(disabled_rules(&Document::parse("")), "");
        assert_eq!(
            disable_setting("Shell commands ,, Template rendering"),
            Some(Value::Array(vec![
                Value::String("Shell commands".to_owned()),
                Value::String("Template rendering".to_owned())
            ]))
        );
        assert_eq!(disable_setting(" , "), None);
    }
}
