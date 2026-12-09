//! What a person has set, kept in drift's settings database
//! (`config.open` in docs/commands.md) and not in files of its own.
//!
//! The rest of the shell reads settings as the text of `config.toml`,
//! `theme.toml` and `keys.toml`. With a database there are no such
//! files: [`text`] writes out what the database holds as that text, and
//! [`change`] makes one change of a draft to the database. Only what
//! the person set is here; what drift comes with is `Settings::default`
//! and the commands' own keys, which the engine's seed is held to.
//!
//! A folder's own files (`.drift/servers.toml`, `.drift/flow.toml`) are
//! the repository's and stay files.

use serde_json::{Map, Value as Json};

use crate::settings::SettingsFile;
use crate::toml::Value;
use crate::toml_edit;

/// The settings database, as the shell needs it. The app's is the
/// engine's `config.*` commands.
pub trait Kept {
    /// What the person set of `kind`, by name: `(name, value)`.
    fn entries(&self, kind: &str) -> Vec<(String, Json)>;

    /// Makes `value` the person's entry `name` of `kind`.
    ///
    /// # Errors
    /// When the database cannot be written.
    fn set(&self, kind: &str, name: &str, value: &Json) -> Result<(), String>;

    /// Takes the person's entry `name` of `kind` away.
    ///
    /// # Errors
    /// When the database cannot be written.
    fn reset(&self, kind: &str, name: &str) -> Result<(), String>;
}

/// `json` as a value a settings file can hold: not a table, and not
/// nothing.
#[must_use]
pub fn value_of(json: &Json) -> Option<Value> {
    match json {
        Json::String(text) => Some(Value::String(text.clone())),
        Json::Bool(flag) => Some(Value::Boolean(*flag)),
        Json::Number(number) => number
            .as_i64()
            .map(Value::Integer)
            .or_else(|| number.as_f64().map(Value::Float)),
        Json::Array(values) => values
            .iter()
            .map(value_of)
            .collect::<Option<Vec<_>>>()
            .map(Value::Array),
        Json::Null | Json::Object(_) => None,
    }
}

/// `value` as the database keeps it.
#[must_use]
pub fn json_of(value: &Value) -> Json {
    match value {
        Value::String(text) => Json::String(text.clone()),
        Value::Integer(number) => Json::from(*number),
        Value::Float(number) => {
            serde_json::Number::from_f64(*number).map_or(Json::Null, Json::Number)
        }
        Value::Boolean(flag) => Json::Bool(*flag),
        Value::Array(values) => Json::Array(values.iter().map(json_of).collect()),
    }
}

/// Each value under `json` that is not a table, by its dotted path.
fn leaves(prefix: &str, json: &Json, into: &mut Vec<(String, Value)>) {
    match json {
        Json::Object(table) => {
            for (key, inner) in table {
                leaves(&format!("{prefix}.{key}"), inner, into);
            }
        }
        other => {
            if let Some(value) = value_of(other) {
                into.push((prefix.to_owned(), value));
            }
        }
    }
}

/// The kinds `file` is kept as, each with what its names are under in
/// the file: a role's color is `syntax.<role>` in `theme.toml`.
fn kinds(file: &SettingsFile) -> &'static [(&'static str, &'static str)] {
    match file {
        SettingsFile::Config => &[
            ("setting", ""),
            ("servers", "servers."),
            ("feature", "features."),
        ],
        SettingsFile::Theme => &[("syntax_color", "syntax."), ("italic", "italic.")],
        SettingsFile::Keys => &[("key", "")],
        SettingsFile::ProjectServers(_) | SettingsFile::ProjectFlow(_) => &[],
    }
}

/// Whether `file` is kept in the database and not as a file.
#[must_use]
pub fn holds(file: &SettingsFile) -> bool {
    !kinds(file).is_empty()
}

/// What the database holds of `file`, written as the file would be.
#[must_use]
pub fn text(kept: &dyn Kept, file: &SettingsFile) -> String {
    let mut values: Vec<(String, Value)> = Vec::new();
    for (kind, under) in kinds(file) {
        // A server is one entry, a table: `command` and `settings`.
        let kind = if *kind == "servers" { "server" } else { kind };
        for (name, json) in kept.entries(kind) {
            leaves(&format!("{under}{name}"), &json, &mut values);
        }
    }
    values.iter().fold(String::new(), |text, (path, value)| {
        toml_edit::set(path, Some(value), &text)
    })
}

/// A theme of the person's, as its file would say it.
#[must_use]
pub fn theme_text(colors: &Json) -> String {
    let mut values = Vec::new();
    if let Json::Object(table) = colors {
        for (key, inner) in table {
            leaves(key, inner, &mut values);
        }
    }
    values.iter().fold(String::new(), |text, (path, value)| {
        toml_edit::set(path, Some(value), &text)
    })
}

/// Sets what is at `path` inside the table `json` to `value`, or takes
/// it out, and with it each table that is left empty.
fn set_inside(json: &mut Json, path: &[&str], value: Option<&Value>) {
    let Some((first, rest)) = path.split_first() else {
        return;
    };
    if !json.is_object() {
        *json = Json::Object(Map::new());
    }
    let Json::Object(table) = json else { return };
    if rest.is_empty() {
        match value {
            Some(value) => {
                table.insert((*first).to_owned(), json_of(value));
            }
            None => {
                table.remove(*first);
            }
        }
        return;
    }
    if value.is_none() && !table.contains_key(*first) {
        return;
    }
    let inner = table
        .entry((*first).to_owned())
        .or_insert_with(|| Json::Object(Map::new()));
    set_inside(inner, rest, value);
    if inner.as_object().is_some_and(Map::is_empty) {
        table.remove(*first);
    }
}

/// Makes one change to the database: `path` of `file` is to be `value`,
/// or with `None` is no longer the person's.
///
/// # Errors
/// When the database cannot be written.
pub fn change(
    kept: &dyn Kept,
    file: &SettingsFile,
    path: &str,
    value: Option<&Value>,
) -> Result<(), String> {
    let one = |kind: &str, name: &str| match value {
        Some(value) => kept.set(kind, name, &json_of(value)),
        None => kept.reset(kind, name),
    };
    match file {
        SettingsFile::Keys => one("key", path),
        SettingsFile::Theme => match path.split_once('.') {
            Some(("syntax", role)) => one("syntax_color", role),
            Some(("italic", role)) => one("italic", role),
            _ => Ok(()),
        },
        SettingsFile::Config => {
            if let Some(feature) = path.strip_prefix("features.") {
                return one("feature", feature);
            }
            let Some(server) = path.strip_prefix("servers.") else {
                return one("setting", path);
            };
            // One value inside a server's table: the table is kept whole.
            let parts: Vec<&str> = server.split('.').collect();
            let Some((name, inside)) = parts.split_first() else {
                return Ok(());
            };
            let mut table = kept
                .entries("server")
                .into_iter()
                .find(|(known, _)| known == name)
                .map_or_else(|| Json::Object(Map::new()), |(_, table)| table);
            set_inside(&mut table, inside, value);
            if table.as_object().is_some_and(Map::is_empty) {
                kept.reset("server", name)
            } else {
                kept.set("server", name, &table)
            }
        }
        SettingsFile::ProjectServers(_) | SettingsFile::ProjectFlow(_) => Ok(()),
    }
}

/// A database for tests and for nothing else: in memory.
#[derive(Debug, Default)]
pub struct InMemory {
    entries: std::cell::RefCell<std::collections::BTreeMap<(String, String), Json>>,
}

impl Kept for InMemory {
    fn entries(&self, kind: &str) -> Vec<(String, Json)> {
        self.entries
            .borrow()
            .iter()
            .filter(|((of, _), _)| of == kind)
            .map(|((_, name), value)| (name.clone(), value.clone()))
            .collect()
    }

    fn set(&self, kind: &str, name: &str, value: &Json) -> Result<(), String> {
        self.entries
            .borrow_mut()
            .insert((kind.to_owned(), name.to_owned()), value.clone());
        Ok(())
    }

    fn reset(&self, kind: &str, name: &str) -> Result<(), String> {
        self.entries
            .borrow_mut()
            .remove(&(kind.to_owned(), name.to_owned()));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::toml::Document;

    fn get(kept: &InMemory, kind: &str, name: &str) -> Option<Json> {
        kept.entries(kind)
            .into_iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value)
    }

    #[test]
    fn what_is_kept_reads_as_the_file_it_took_the_place_of() {
        let kept = InMemory::default();
        kept.set("setting", "editor.soft_wrap", &json!(true))
            .unwrap();
        kept.set(
            "setting",
            "appearance.font_family",
            &json!(["Iosevka", "Menlo"]),
        )
        .unwrap();
        kept.set("setting", "appearance.font_size", &json!(15.5))
            .unwrap();
        kept.set(
            "server",
            "pyright",
            &json!({"command": ["pyright-langserver", "--stdio"], "settings": {"python": {"analysis": {"typeCheckingMode": "strict"}}}}),
        )
        .unwrap();
        kept.set("feature", "todo.item", &json!("Task")).unwrap();
        let file = Document::parse(&text(&kept, &SettingsFile::Config));
        assert!(file.diagnostics.is_empty(), "{:?}", file.diagnostics);
        assert_eq!(file.get("editor.soft_wrap"), Some(&Value::Boolean(true)));
        assert_eq!(
            file.get("appearance.font_family"),
            Some(&Value::Array(vec![
                Value::String("Iosevka".to_owned()),
                Value::String("Menlo".to_owned())
            ]))
        );
        assert_eq!(file.get("appearance.font_size"), Some(&Value::Float(15.5)));
        assert_eq!(
            file.get("servers.pyright.settings.python.analysis.typeCheckingMode"),
            Some(&Value::String("strict".to_owned()))
        );
        assert_eq!(
            file.get("servers.pyright.command"),
            Some(&Value::Array(vec![
                Value::String("pyright-langserver".to_owned()),
                Value::String("--stdio".to_owned())
            ]))
        );
        assert_eq!(
            file.get("features.todo.item"),
            Some(&Value::String("Task".to_owned()))
        );

        kept.set("syntax_color", "keyword", &json!("#ff79c6"))
            .unwrap();
        kept.set("syntax_color", "comment", &json!(8)).unwrap();
        kept.set("italic", "parameter", &json!(false)).unwrap();
        let theme = Document::parse(&text(&kept, &SettingsFile::Theme));
        assert_eq!(
            theme.get("syntax.keyword"),
            Some(&Value::String("#ff79c6".to_owned()))
        );
        assert_eq!(theme.get("syntax.comment"), Some(&Value::Integer(8)));
        assert_eq!(theme.get("italic.parameter"), Some(&Value::Boolean(false)));

        kept.set("key", "pane.zoom", &json!("f6")).unwrap();
        kept.set("key", "selection.add_cursor_above", &json!(""))
            .unwrap();
        let keys = Document::parse(&text(&kept, &SettingsFile::Keys));
        assert_eq!(keys.get("pane.zoom"), Some(&Value::String("f6".to_owned())));
        assert_eq!(
            keys.get("selection.add_cursor_above"),
            Some(&Value::String(String::new()))
        );
    }

    #[test]
    fn nothing_kept_is_an_empty_file() {
        let kept = InMemory::default();
        for file in [
            SettingsFile::Config,
            SettingsFile::Theme,
            SettingsFile::Keys,
        ] {
            assert_eq!(text(&kept, &file), "");
            assert!(holds(&file));
        }
        assert!(!holds(&SettingsFile::ProjectFlow("/f".into())));
    }

    #[test]
    fn a_change_goes_to_the_entry_of_its_kind() {
        let kept = InMemory::default();
        let on = Value::Boolean(true);
        change(&kept, &SettingsFile::Config, "editor.soft_wrap", Some(&on)).unwrap();
        assert_eq!(get(&kept, "setting", "editor.soft_wrap"), Some(json!(true)));
        change(&kept, &SettingsFile::Config, "editor.soft_wrap", None).unwrap();
        assert_eq!(get(&kept, "setting", "editor.soft_wrap"), None);

        change(
            &kept,
            &SettingsFile::Config,
            "features.todo.item",
            Some(&Value::String("Task".to_owned())),
        )
        .unwrap();
        assert_eq!(get(&kept, "feature", "todo.item"), Some(json!("Task")));

        change(
            &kept,
            &SettingsFile::Theme,
            "syntax.keyword",
            Some(&Value::Integer(5)),
        )
        .unwrap();
        change(&kept, &SettingsFile::Theme, "italic.comment", Some(&on)).unwrap();
        assert_eq!(get(&kept, "syntax_color", "keyword"), Some(json!(5)));
        assert_eq!(get(&kept, "italic", "comment"), Some(json!(true)));

        change(
            &kept,
            &SettingsFile::Keys,
            "pane.zoom",
            Some(&Value::String("f6".to_owned())),
        )
        .unwrap();
        assert_eq!(get(&kept, "key", "pane.zoom"), Some(json!("f6")));
    }

    #[test]
    fn a_value_inside_a_servers_table_changes_that_value_alone() {
        let kept = InMemory::default();
        let strict = Value::String("strict".to_owned());
        let path = "servers.pyright.settings.python.analysis.typeCheckingMode";
        change(&kept, &SettingsFile::Config, path, Some(&strict)).unwrap();
        change(
            &kept,
            &SettingsFile::Config,
            "servers.pyright.command",
            Some(&Value::Array(vec![Value::String("pyright".to_owned())])),
        )
        .unwrap();
        assert_eq!(
            get(&kept, "server", "pyright"),
            Some(
                json!({"command": ["pyright"], "settings": {"python": {"analysis": {"typeCheckingMode": "strict"}}}})
            )
        );
        // Taken out, the tables it leaves empty go with it.
        change(&kept, &SettingsFile::Config, path, None).unwrap();
        assert_eq!(
            get(&kept, "server", "pyright"),
            Some(json!({"command": ["pyright"]}))
        );
        change(
            &kept,
            &SettingsFile::Config,
            "servers.pyright.command",
            None,
        )
        .unwrap();
        assert_eq!(get(&kept, "server", "pyright"), None);
    }
}
