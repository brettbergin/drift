//! Which key each command has: drift's defaults, with `keys.toml` on top
//! (docs/keys.md), as the Mac's `Keymap` and `KeyChord` read them.
//!
//! The file is the Mac's file. A chord is written the Mac's way
//! (`cmd+shift+d`) and read the Linux way: `cmd` is Ctrl, so a keys file
//! moves between the two unchanged. `ctrl` is Ctrl as well; a chord that
//! holds both is Ctrl+Super, so that `cmd+ctrl+left` is not `ctrl+left`.
//! `opt` is Alt.
//!
//! Some of the Mac's defaults land on one Linux key once `cmd` is Ctrl
//! (`find.next` is `cmd+g`, `go.line` is `ctrl+g`). Those commands have a
//! Linux default of their own in [`LINUX_DEFAULTS`]; a test holds the
//! defaults to one command a key.

use std::collections::HashMap;

use crate::commands::Command;

/// Modifiers held with a key, as written in a keys file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    /// `ctrl`.
    pub control: bool,
    /// `opt`.
    pub option: bool,
    /// `shift`.
    pub shift: bool,
    /// `cmd`.
    pub command: bool,
}

/// A key that is named instead of typed.
const NAMED: &[&str] = &[
    "left",
    "right",
    "up",
    "down",
    "return",
    "tab",
    "space",
    "escape",
    "delete",
    "forward_delete",
    "home",
    "end",
    "page_up",
    "page_down",
    "f1",
    "f2",
    "f3",
    "f4",
    "f5",
    "f6",
    "f7",
    "f8",
    "f9",
    "f10",
    "f11",
    "f12",
];

/// A key and the modifiers held with it: `cmd+shift+d`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    /// A character in lower case (`d`, `\`, `+`), or one of the named keys
    /// (`left`, `page_up`, `f5`).
    pub key: String,
    /// What is held with it.
    pub modifiers: Modifiers,
}

fn is_function_key(key: &str) -> bool {
    key.len() > 1
        && key.starts_with('f')
        && key[1..].chars().all(|character| character.is_ascii_digit())
}

fn modifier(name: &str) -> Option<fn(&mut Modifiers) -> &mut bool> {
    match name {
        "ctrl" | "control" => Some(|held| &mut held.control),
        "opt" | "option" | "alt" => Some(|held| &mut held.option),
        "shift" => Some(|held| &mut held.shift),
        "cmd" | "command" | "super" => Some(|held| &mut held.command),
        _ => None,
    }
}

impl Chord {
    /// Reads `cmd+shift+d`: the parts in any order and any case, with
    /// spaces around them. `None` if it is not a chord, or is one that
    /// would take a key you type with (no `cmd` or `ctrl`, and not a
    /// function key).
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut text = text.trim().to_lowercase();
        // The plus key itself, written as the last part.
        let plus = text.ends_with("++");
        if plus {
            text.truncate(text.len() - 2);
        }
        let mut parts: Vec<String> = if text.is_empty() {
            Vec::new()
        } else {
            text.split('+').map(|part| part.trim().to_owned()).collect()
        };
        if plus {
            parts.push("+".to_owned());
        }
        let last = parts.pop().filter(|last| !last.is_empty())?;
        let mut modifiers = Modifiers::default();
        for part in &parts {
            let held = modifier(part)?(&mut modifiers);
            if *held {
                return None;
            }
            *held = true;
        }
        let key = match last.as_str() {
            "enter" => "return".to_owned(),
            "esc" => "escape".to_owned(),
            "backspace" => "delete".to_owned(),
            "plus" => "+".to_owned(),
            other => other.to_owned(),
        };
        let named = NAMED.contains(&key.as_str());
        let one_character = key.chars().count() == 1
            && !key.chars().any(char::is_whitespace)
            && modifier(&key).is_none();
        if !named && !one_character {
            return None;
        }
        if !(is_function_key(&key) || modifiers.command || modifiers.control) {
            return None;
        }
        Some(Self { key, modifiers })
    }

    /// The chord as GTK names an accelerator on Linux:
    /// `<Control><Shift>p`. `cmd` and `ctrl` are both Control; with both
    /// held it is Control and Super.
    #[must_use]
    pub fn accelerator(&self) -> String {
        let held = self.modifiers;
        let mut text = String::new();
        if held.command || held.control {
            text.push_str("<Control>");
        }
        if held.command && held.control {
            text.push_str("<Super>");
        }
        if held.option {
            text.push_str("<Alt>");
        }
        if held.shift {
            text.push_str("<Shift>");
        }
        text.push_str(&key_name(&self.key));
        text
    }
}

impl std::fmt::Display for Chord {
    /// `ctrl+opt+shift+cmd+key`, which `parse` reads back.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let held = self.modifiers;
        for (on, name) in [
            (held.control, "ctrl"),
            (held.option, "opt"),
            (held.shift, "shift"),
            (held.command, "cmd"),
        ] {
            if on {
                write!(formatter, "{name}+")?;
            }
        }
        formatter.write_str(&self.key)
    }
}

/// GDK's name for a key (`gdk_keyval_from_name`).
fn key_name(key: &str) -> String {
    let named = match key {
        "left" => "Left",
        "right" => "Right",
        "up" => "Up",
        "down" => "Down",
        "return" => "Return",
        "tab" => "Tab",
        "space" => "space",
        "escape" => "Escape",
        // The Mac's delete key is the one Linux calls BackSpace.
        "delete" => "BackSpace",
        "forward_delete" => "Delete",
        "home" => "Home",
        "end" => "End",
        "page_up" => "Page_Up",
        "page_down" => "Page_Down",
        "\\" => "backslash",
        "/" => "slash",
        "," => "comma",
        "." => "period",
        ";" => "semicolon",
        "'" => "apostrophe",
        "`" => "grave",
        "=" => "equal",
        "-" => "minus",
        "+" => "plus",
        "[" => "bracketleft",
        "]" => "bracketright",
        _ if is_function_key(key) => return key.to_uppercase(),
        _ => return key.to_owned(),
    };
    named.to_owned()
}

/// Defaults that are the Mac's but would share a key on Linux, and what
/// they are here. `None` leaves a command with no key by default.
pub const LINUX_DEFAULTS: &[(&str, Option<&str>)] = &[
    // Hiding an app is the Mac's; Linux has no Hide.
    ("app.hide", None),
    ("app.hide_others", None),
    // Replace is Ctrl+H on Linux, which Hide leaves free.
    ("find.replace", Some("ctrl+h")),
    // ctrl+shift+cmd+l would be Ctrl+Super+Shift+L.
    ("view.soft_wrap", Some("ctrl+opt+shift+l")),
    // cmd+g is Find Next; Ctrl+G stays with it, and Go to Line has
    // Ctrl+I, as in GNOME's text editor.
    ("go.line", Some("ctrl+i")),
    // ctrl+shift+h (Show Callers) is cmd+shift+h (Pin Selection).
    ("go.callers", Some("ctrl+opt+h")),
    // ctrl+- (Back) is cmd+- (Decrease Font Size).
    ("go.back", Some("ctrl+opt+-")),
    // ctrl+shift+f (Format Document) is cmd+shift+f (Find in Files).
    ("code.format", Some("ctrl+opt+shift+f")),
    // cmd+opt+shift+f (Flow Console) is Format Document's here, above.
    ("flow.console", Some("ctrl+opt+shift+c")),
    // ctrl+shift+g (Show Changes) is cmd+shift+g (Find Previous).
    ("git.changes", Some("ctrl+opt+shift+g")),
    // Open Folder has no key on the Mac. Ctrl+Shift+O is Go to Symbol's
    // (cmd+shift+o) and Ctrl+Alt+O Go to Symbol in Folder's (cmd+opt+o).
    ("file.open_folder", Some("ctrl+opt+shift+o")),
    // cmd+ctrl+arrows would be Ctrl+Super+arrows, which desktops keep for
    // moving windows between workspaces.
    ("pane.divider_left", Some("ctrl+opt+shift+left")),
    ("pane.divider_right", Some("ctrl+opt+shift+right")),
    ("pane.divider_up", Some("ctrl+opt+shift+up")),
    ("pane.divider_down", Some("ctrl+opt+shift+down")),
];

/// The default key of `command` on Linux, as text.
#[must_use]
pub fn default_key(command: &Command) -> Option<&str> {
    LINUX_DEFAULTS
        .iter()
        .find(|(id, _)| *id == command.id)
        .map_or(command.key.as_deref(), |(_, key)| *key)
}

/// A mistake in a keys file, or in the defaults.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The line of the keys file, from 1; `None` when it is not about a
    /// line (a default that cannot be used).
    pub line: Option<usize>,
    /// What is wrong.
    pub message: String,
}

/// Which key each command has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keymap {
    bindings: HashMap<String, Chord>,
    /// In the order of their lines.
    pub diagnostics: Vec<Diagnostic>,
}

/// One `command = "key"` of a keys file.
struct Entry {
    line: usize,
    path: String,
    value: Option<String>,
}

/// The line, from 1, that byte `offset` of `text` is on.
fn line_of(text: &str, offset: usize) -> usize {
    text.as_bytes()[..offset.min(text.len())]
        .iter()
        .filter(|byte| **byte == b'\n')
        .count()
        + 1
}

/// Every key-and-value of a keys file, tables and dotted keys flattened
/// to `group.name`, in the order of their lines.
fn entries(text: &str, problems: &mut Vec<Diagnostic>) -> Vec<Entry> {
    use toml::de::{DeTable, DeValue};
    let (table, errors) = DeTable::parse_recoverable(text);
    for error in errors {
        problems.push(Diagnostic {
            line: error.span().map(|span| line_of(text, span.start)),
            message: error.message().trim().to_owned(),
        });
    }
    let mut found = Vec::new();
    let mut stack: Vec<(String, &DeTable<'_>)> = vec![(String::new(), table.get_ref())];
    while let Some((prefix, table)) = stack.pop() {
        for (key, value) in table {
            let path = if prefix.is_empty() {
                key.get_ref().to_string()
            } else {
                format!("{prefix}.{}", key.get_ref())
            };
            let line = line_of(text, key.span().start);
            match value.get_ref() {
                DeValue::Table(inner) => stack.push((path, inner)),
                DeValue::String(key) => found.push(Entry {
                    line,
                    path,
                    value: Some(key.to_string()),
                }),
                _ => found.push(Entry {
                    line,
                    path,
                    value: None,
                }),
            }
        }
    }
    found.sort_by_key(|entry| entry.line);
    found
}

/// Whether `command` could be a feature's: two names of small letters,
/// digits, `-` and `_`, each starting with a letter, joined by a dot,
/// the first not one of drift's `groups`.
fn is_features(command: &str, groups: &[&str]) -> bool {
    let parts: Vec<&str> = command.split('.').collect();
    parts.len() == 2
        && !groups.contains(&parts[0])
        && parts.iter().all(|part| {
            part.starts_with(|first: char| first.is_ascii_lowercase())
                && part.chars().all(|character| {
                    character.is_ascii_lowercase()
                        || character.is_ascii_digit()
                        || character == '-'
                        || character == '_'
                })
        })
}

impl Keymap {
    /// The keys of `commands`: their Linux defaults, with `file` (the
    /// text of `keys.toml`) on top. A key the file gives a command is
    /// taken from the command that had it; an empty key leaves a command
    /// with none; a mistake is reported with its line and changes nothing
    /// else.
    #[must_use]
    pub fn new(commands: &[Command], file: Option<&str>) -> Self {
        let mut map = Self::default();
        let mut defaults: Vec<(&str, Chord)> = Vec::new();
        for command in commands {
            let Some(text) = default_key(command) else {
                continue;
            };
            match Chord::parse(text) {
                Some(chord) => defaults.push((&command.id, chord)),
                None => map.diagnostics.push(Diagnostic {
                    line: None,
                    message: format!(
                        "the default key for {}, {text}, is not a key drift can use",
                        command.id
                    ),
                }),
            }
        }
        let known: Vec<&str> = commands.iter().map(|command| command.id.as_str()).collect();
        let mut groups: Vec<&str> = known
            .iter()
            .map(|id| id.split('.').next().unwrap_or(id))
            .collect();
        groups.dedup();

        // What the file asks for: a key, or none, for each command it names.
        let mut asked: Vec<(String, Option<Chord>)> = Vec::new();
        // Which command the file gave each Linux key to.
        let mut taken: HashMap<String, String> = HashMap::new();
        let mut problems = Vec::new();
        for entry in file
            .map(|text| entries(text, &mut problems))
            .unwrap_or_default()
        {
            let mut problem = |message: String| {
                problems.push(Diagnostic {
                    line: Some(entry.line),
                    message,
                });
            };
            if !known.contains(&entry.path.as_str()) && !is_features(&entry.path, &groups) {
                problem(format!("there is no command named {}", entry.path));
                continue;
            }
            let Some(text) = entry.value else {
                problem(format!(
                    "the key for {} goes in quotes, as in \"cmd+shift+d\"",
                    entry.path
                ));
                continue;
            };
            if text.is_empty() {
                asked.retain(|(path, _)| *path != entry.path);
                asked.push((entry.path, None));
                continue;
            }
            let Some(chord) = Chord::parse(&text) else {
                problem(format!(
                    "{text} is not a key drift can use for {}: it needs cmd or ctrl, and one key",
                    entry.path
                ));
                continue;
            };
            if let Some(other) = taken.get(&chord.accelerator())
                && *other != entry.path
            {
                problem(format!(
                    "{chord} is already given to {other} above; {} keeps the key it had",
                    entry.path
                ));
                continue;
            }
            taken.insert(chord.accelerator(), entry.path.clone());
            asked.retain(|(path, _)| *path != entry.path);
            asked.push((entry.path, Some(chord)));
        }
        problems.sort_by_key(|problem| problem.line.unwrap_or(0));
        map.diagnostics.extend(problems);

        for (command, chord) in defaults {
            if asked.iter().any(|(path, _)| path == command) {
                continue;
            }
            // Its default, unless the file gave that key away.
            if !taken.contains_key(&chord.accelerator()) {
                map.bindings.insert(command.to_owned(), chord);
            }
        }
        for (command, chord) in asked {
            if let Some(chord) = chord {
                map.bindings.insert(command, chord);
            }
        }
        map
    }

    /// The key of `command`, if it has one.
    #[must_use]
    pub fn key(&self, command: &str) -> Option<&Chord> {
        self.bindings.get(command)
    }

    /// Every command that has a key, and the key.
    pub fn bindings(&self) -> impl Iterator<Item = (&str, &Chord)> {
        self.bindings
            .iter()
            .map(|(command, chord)| (command.as_str(), chord))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands;

    fn command(id: &str, key: Option<&str>) -> Command {
        Command {
            id: id.to_owned(),
            title: id.to_owned(),
            key: key.map(str::to_owned),
        }
    }

    fn chord(text: &str) -> Chord {
        Chord::parse(text).expect("a chord")
    }

    #[test]
    fn chords_read_as_on_the_mac() {
        assert_eq!(chord("Shift + CMD + d").to_string(), "shift+cmd+d");
        assert_eq!(chord("cmd++").key, "+");
        assert_eq!(chord("cmd+plus").key, "+");
        assert_eq!(chord("ctrl+enter").key, "return");
        assert_eq!(chord("f5").to_string(), "f5");
        assert_eq!(chord("super+k"), chord("cmd+k"));
        assert_eq!(chord("alt+cmd+k"), chord("cmd+opt+k"));
    }

    #[test]
    fn a_chord_must_not_take_a_key_typed_with() {
        assert_eq!(Chord::parse("shift+d"), None);
        assert_eq!(Chord::parse("d"), None);
        assert_eq!(Chord::parse("opt+left"), None);
        assert_eq!(Chord::parse("cmd+cmd+d"), None);
        assert_eq!(Chord::parse("cmd+"), None);
        assert_eq!(Chord::parse("cmd+hello"), None);
        assert_eq!(Chord::parse("cmd+shift"), None);
        assert_eq!(Chord::parse(""), None);
    }

    #[test]
    fn cmd_is_control_on_linux() {
        assert_eq!(chord("cmd+shift+p").accelerator(), "<Control><Shift>p");
        assert_eq!(chord("ctrl+g").accelerator(), "<Control>g");
        assert_eq!(chord("cmd+ctrl+left").accelerator(), "<Control><Super>Left");
        assert_eq!(
            chord("cmd+opt+[").accelerator(),
            "<Control><Alt>bracketleft"
        );
        assert_eq!(
            chord("cmd+shift+\\").accelerator(),
            "<Control><Shift>backslash"
        );
        assert_eq!(chord("shift+f12").accelerator(), "<Shift>F12");
        assert_eq!(chord("cmd+delete").accelerator(), "<Control>BackSpace");
    }

    #[test]
    fn every_default_key_is_one_drift_can_use_and_one_command_s() {
        let catalog = commands::catalog();
        let keymap = Keymap::new(&catalog, None);
        assert_eq!(keymap.diagnostics, Vec::new());
        let mut seen: HashMap<String, &str> = HashMap::new();
        for command in &catalog {
            let Some(chord) = default_key(command).and_then(Chord::parse) else {
                continue;
            };
            if let Some(other) = seen.insert(chord.accelerator(), &command.id) {
                panic!(
                    "{} and {} both have {} on Linux",
                    other,
                    command.id,
                    chord.accelerator()
                );
            }
            assert_eq!(keymap.key(&command.id), Some(&chord), "{}", command.id);
        }
    }

    #[test]
    fn linux_defaults_name_commands_there_are() {
        let catalog = commands::catalog();
        for (id, _) in LINUX_DEFAULTS {
            assert!(catalog.iter().any(|command| command.id == *id), "{id}");
        }
    }

    #[test]
    fn the_file_gives_keys_by_dotted_key_and_table() {
        let commands = [
            command("pane.split_right", Some("cmd+d")),
            command("pane.zoom", Some("cmd+shift+return")),
            command("file.revert", None),
        ];
        let file = "file.revert = \"cmd+shift+r\"\n[pane]\nzoom = \"f6\"\n";
        let keymap = Keymap::new(&commands, Some(file));
        assert_eq!(keymap.diagnostics, Vec::new());
        assert_eq!(keymap.key("file.revert"), Some(&chord("cmd+shift+r")));
        assert_eq!(keymap.key("pane.zoom"), Some(&chord("f6")));
        assert_eq!(keymap.key("pane.split_right"), Some(&chord("cmd+d")));
    }

    #[test]
    fn a_key_given_is_taken_from_the_command_that_had_it() {
        let commands = [
            command("pane.split_right", Some("cmd+d")),
            command("selection.select_next_occurrence", Some("cmd+opt+e")),
        ];
        let file = "selection.select_next_occurrence = \"cmd+d\"\n";
        let keymap = Keymap::new(&commands, Some(file));
        assert_eq!(keymap.key("pane.split_right"), None);
        assert_eq!(
            keymap.key("selection.select_next_occurrence"),
            Some(&chord("cmd+d"))
        );
    }

    #[test]
    fn keys_that_are_one_on_linux_are_one_key() {
        // ctrl+d and cmd+d are both Ctrl+D here.
        let commands = [
            command("pane.split_right", Some("cmd+d")),
            command("file.revert", None),
        ];
        let keymap = Keymap::new(&commands, Some("file.revert = \"ctrl+d\"\n"));
        assert_eq!(keymap.key("pane.split_right"), None);
        assert_eq!(keymap.key("file.revert"), Some(&chord("ctrl+d")));
    }

    #[test]
    fn an_empty_key_leaves_a_command_with_none() {
        let commands = [command("selection.add_cursor_above", Some("ctrl+shift+up"))];
        let file = "[selection]\nadd_cursor_above = \"\"\n";
        let keymap = Keymap::new(&commands, Some(file));
        assert_eq!(keymap.key("selection.add_cursor_above"), None);
    }

    #[test]
    fn mistakes_are_reported_by_line_and_change_nothing_else() {
        let commands = [
            command("file.save", Some("cmd+s")),
            command("file.revert", None),
            command("pane.zoom", None),
        ];
        let file = "\
file.revert = \"cmd+shift+r\"
file.nothing = \"cmd+k\"
pane.zoom = 3
file.save = \"shift+s\"
pane.zoom = \"cmd+shift+r\"
";
        let keymap = Keymap::new(&commands, Some(file));
        let lines: Vec<Option<usize>> = keymap.diagnostics.iter().map(|d| d.line).collect();
        assert_eq!(lines, vec![Some(2), Some(3), Some(4), Some(5)]);
        assert_eq!(keymap.key("file.revert"), Some(&chord("cmd+shift+r")));
        assert_eq!(keymap.key("file.save"), Some(&chord("cmd+s")));
        assert_eq!(keymap.key("pane.zoom"), None);
    }

    #[test]
    fn a_file_that_is_not_toml_says_where() {
        let commands = [command("file.save", Some("cmd+s"))];
        let keymap = Keymap::new(&commands, Some("file.save = \"cmd+s\"\nthis is not toml\n"));
        assert_eq!(keymap.diagnostics.first().and_then(|d| d.line), Some(2));
        assert_eq!(keymap.key("file.save"), Some(&chord("cmd+s")));
    }

    #[test]
    fn a_feature_s_command_keeps_its_key() {
        let commands = [command("file.save", Some("cmd+s"))];
        let file = "todo.add = \"cmd+ctrl+t\"\nfile.todo = \"cmd+j\"\n";
        let keymap = Keymap::new(&commands, Some(file));
        assert_eq!(keymap.key("todo.add"), Some(&chord("cmd+ctrl+t")));
        assert_eq!(keymap.diagnostics.len(), 1);
        assert_eq!(keymap.diagnostics[0].line, Some(2));
    }
}
