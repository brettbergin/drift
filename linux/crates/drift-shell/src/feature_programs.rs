//! The features drift starts by itself (docs/extending.md, "Features drift
//! starts"): a features folder holds a folder for each, and each has a
//! `feature.toml` that says how to run it. A port of the Mac's
//! `FeatureFolder`, `FeatureSettings` and `FeatureRunner.Backoff`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::control::Permission;
use crate::toml::{Document, Value as Toml};

/// What names the folder outright, for tests and for trying one out.
pub const OVERRIDE_VARIABLE: &str = "DRIFT_FEATURES_DIR";

/// A feature drift starts: what it is called, where it is, and how it is
/// run.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    /// Its folder's name.
    pub name: String,
    /// Its folder.
    pub folder: PathBuf,
    /// The program and its arguments, run from `folder`.
    pub run: Vec<String>,
    /// What it calls itself when it connects: `id` in its feature.toml,
    /// or its folder's name. Its settings are under it.
    pub id: String,
    /// The settings it declares, each with what it is unless the settings
    /// file says otherwise.
    pub settings: BTreeMap<String, Toml>,
    /// What it may ask of drift. `None` if the file says nothing of it,
    /// which allows it everything.
    pub permissions: Option<BTreeSet<Permission>>,
}

/// A feature that cannot be started, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// Its folder's name.
    pub name: String,
    /// Why.
    pub message: String,
}

/// `$DRIFT_FEATURES_DIR`, else `features` in drift's settings folder
/// (`~/.config/drift/features`), beside the keys file.
#[must_use]
pub fn folder(env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if let Some(named) = env(OVERRIDE_VARIABLE).filter(|named| !named.is_empty()) {
        return Some(PathBuf::from(named));
    }
    crate::places::config_dir(env).map(|config| config.join("features"))
}

/// The features in `directory`, in order of name, and what is wrong with
/// those that cannot be run. A folder with no feature.toml is not a
/// feature, and is passed over; so is the folder that is not there.
#[must_use]
pub fn programs(directory: &Path) -> (Vec<Program>, Vec<Problem>) {
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    let mut programs = Vec::new();
    let mut problems = Vec::new();
    for name in names {
        let folder = directory.join(&name);
        let Ok(text) = std::fs::read_to_string(folder.join("feature.toml")) else {
            continue;
        };
        let file = Document::parse(&text);
        if let Some(wrong) = file.diagnostics.first() {
            problems.push(Problem {
                name,
                message: format!(
                    "feature.toml:{}: {}, so it has no run",
                    wrong.line, wrong.message
                ),
            });
            continue;
        }
        let run: Vec<String> = match file.get("run") {
            Some(Toml::Array(words)) => {
                let read: Vec<String> = words
                    .iter()
                    .filter_map(|word| match word {
                        Toml::String(text) => Some(text.clone()),
                        _ => None,
                    })
                    .collect();
                if read.len() == words.len() {
                    read
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        };
        if run.first().is_none_or(String::is_empty) {
            problems.push(Problem {
                name,
                message: "feature.toml does not say how to run it: run = [\"program\", \"argument\", ...]"
                    .to_owned(),
            });
            continue;
        }
        let id = match file.get("id") {
            Some(Toml::String(said)) if !said.is_empty() => said.clone(),
            _ => name.clone(),
        };
        let settings = file
            .entries
            .iter()
            .filter_map(|entry| {
                entry
                    .path
                    .strip_prefix("settings.")
                    .map(|key| (key.to_owned(), entry.value.clone()))
            })
            .collect();
        // What it is allowed (docs/extending.md, Permissions).
        let permissions = match file.get("permissions") {
            None => None,
            Some(said) => match Permission::read(said) {
                Ok(read) => Some(read),
                Err(wrong) => {
                    problems.push(Problem {
                        name,
                        message: format!("feature.toml: {}", wrong.message),
                    });
                    continue;
                }
            },
        };
        programs.push(Program {
            name,
            folder,
            run,
            id,
            settings,
            permissions,
        });
    }
    (programs, problems)
}

/// Something in the settings file that is not a feature's setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingProblem {
    /// The line it is on, counted from 1.
    pub line: usize,
    /// What is wrong.
    pub message: String,
}

/// What kind of thing a value is, in words.
fn kind(value: &Toml) -> &'static str {
    match value {
        Toml::String(_) => "words in quotes",
        Toml::Integer(_) | Toml::Float(_) => "a number",
        Toml::Boolean(_) => "true or false",
        Toml::Array(_) => "a list",
    }
}

/// A value as a feature is told it.
fn told(value: &Toml) -> Value {
    match value {
        Toml::String(text) => json!(text),
        Toml::Integer(number) => json!(number),
        Toml::Float(number) => json!(number),
        Toml::Boolean(flag) => json!(flag),
        Toml::Array(values) => Value::Array(values.iter().map(told).collect()),
    }
}

/// Each feature's settings, by its id: what a feature of `programs`
/// declares, with what `file` gives under `[features.<id>]` in the place
/// of each, if it is the kind of thing the declared one is; what is not,
/// and what it does not declare, is a problem and is left out. A feature
/// that is not of `programs` (one a person runs by hand) has what the
/// file gives it, as it is.
#[must_use]
pub fn settings(
    programs: &[Program],
    file: Option<&Document>,
) -> (BTreeMap<String, Map<String, Value>>, Vec<SettingProblem>) {
    let mut settings: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    let mut declared: BTreeMap<&str, &BTreeMap<String, Toml>> = BTreeMap::new();
    for program in programs
        .iter()
        .filter(|program| !program.settings.is_empty())
    {
        declared.insert(&program.id, &program.settings);
        settings.insert(
            program.id.clone(),
            program
                .settings
                .iter()
                .map(|(key, value)| (key.clone(), told(value)))
                .collect(),
        );
    }
    let mut problems = Vec::new();
    for entry in file.map(|file| file.entries.as_slice()).unwrap_or_default() {
        let Some(rest) = entry.path.strip_prefix("features.") else {
            continue;
        };
        let Some((feature, key)) = rest.split_once('.') else {
            continue;
        };
        let Some(declares) = declared.get(feature) else {
            settings
                .entry(feature.to_owned())
                .or_default()
                .insert(key.to_owned(), told(&entry.value));
            continue;
        };
        let Some(standard) = declares.get(key) else {
            problems.push(SettingProblem {
                line: entry.line,
                message: format!("the feature {feature} has no setting named {key}"),
            });
            continue;
        };
        if kind(standard) != kind(&entry.value) {
            problems.push(SettingProblem {
                line: entry.line,
                message: format!(
                    "features.{feature}.{key} is {}, as its feature.toml has it",
                    kind(standard)
                ),
            });
            continue;
        }
        if let Some(its) = settings.get_mut(feature) {
            its.insert(key.to_owned(), told(&entry.value));
        }
    }
    (settings, problems)
}

/// How long to wait before starting a feature again, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Backoff {
    /// After it first stops at once.
    pub first: f64,
    /// The most it is waited for.
    pub longest: f64,
    /// How long a feature has to run to be said to have started: one that
    /// stops later is started again at once (after `first`, reset).
    pub steady: f64,
}

impl Default for Backoff {
    fn default() -> Self {
        Self {
            first: 1.0,
            longest: 60.0,
            steady: 10.0,
        }
    }
}

impl Backoff {
    /// A feature that waited `wait` before it was last started has stopped
    /// after running `ran` seconds: how long to wait before starting it
    /// again, the wait after that, and whether it stopped at once (which
    /// is said, the first time).
    #[must_use]
    pub fn after(&self, wait: f64, ran: f64) -> (f64, f64, bool) {
        if ran >= self.steady {
            // It had started: whatever stopped it, it is started again.
            (self.first, (self.first * 2.0).min(self.longest), false)
        } else {
            (wait, (wait * 2.0).min(self.longest), true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("drift-features-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn feature(folder: &Path, name: &str, toml: &str) {
        std::fs::create_dir_all(folder.join(name)).unwrap();
        std::fs::write(folder.join(name).join("feature.toml"), toml).unwrap();
    }

    #[test]
    fn the_folder_is_the_one_named_or_beside_the_keys_file() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(each, _)| *each == name)
                    .map(|(_, v)| (*v).to_owned())
            }
        };
        assert_eq!(
            folder(env(&[("DRIFT_FEATURES_DIR", "/f")])),
            Some(PathBuf::from("/f"))
        );
        assert_eq!(
            folder(env(&[("DRIFT_CONFIG_DIR", "/c")])),
            Some(PathBuf::from("/c/features"))
        );
        assert_eq!(
            folder(env(&[("HOME", "/home/me")])),
            Some(PathBuf::from("/home/me/.config/drift/features"))
        );
    }

    #[test]
    fn each_folder_with_a_feature_toml_is_a_feature() {
        let dir = scratch("read");
        feature(
            &dir,
            "todo",
            "id = \"tasks\"\nrun = [\"python3\", \"todo.py\"]\npermissions = [\"read\"]\n[settings]\nitem = \"Item\"\n",
        );
        feature(&dir, "open", "run = [\"sh\", \"x.sh\"]\n");
        feature(&dir, "norun", "id = \"x\"\n");
        feature(&dir, "badperm", "run = [\"x\"]\npermissions = [\"fly\"]\n");
        std::fs::create_dir_all(dir.join("plain")).unwrap();
        let (programs, problems) = programs(&dir);
        assert_eq!(programs.len(), 2);
        assert_eq!(programs[0].name, "open");
        assert_eq!(programs[0].id, "open");
        assert_eq!(programs[0].permissions, None);
        assert_eq!(programs[1].id, "tasks");
        assert_eq!(
            programs[1].run,
            vec!["python3".to_owned(), "todo.py".to_owned()]
        );
        assert_eq!(
            programs[1].permissions,
            Some(BTreeSet::from([Permission::Read]))
        );
        assert_eq!(
            programs[1].settings["item"],
            Toml::String("Item".to_owned())
        );
        let names: Vec<&str> = problems
            .iter()
            .map(|problem| problem.name.as_str())
            .collect();
        assert_eq!(names, vec!["badperm", "norun"]);
        assert!(problems[0].message.contains("no permission called fly"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(super::programs(&dir).0.is_empty());
    }

    #[test]
    fn settings_are_the_declared_ones_with_the_file_s_in_their_place() {
        let dir = scratch("settings");
        feature(
            &dir,
            "todo",
            "run = [\"x\"]\n[settings]\nitem = \"Item\"\nmark_saved = true\n",
        );
        let (programs, _) = programs(&dir);
        let file = Document::parse(
            "[features.todo]\nitem = \"Task\"\nmark_saved = \"yes\"\ncolor = 1\n[features.byhand]\nx = 2\n",
        );
        let (settings, problems) = settings(&programs, Some(&file));
        assert_eq!(
            Value::Object(settings["todo"].clone()),
            json!({"item": "Task", "mark_saved": true})
        );
        assert_eq!(Value::Object(settings["byhand"].clone()), json!({"x": 2}));
        assert_eq!(problems.len(), 2);
        assert!(problems[0].message.contains("is true or false"));
        assert!(problems[1].message.contains("no setting named color"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_feature_that_stops_at_once_waits_longer_each_time() {
        let backoff = Backoff::default();
        assert_eq!(backoff.after(1.0, 0.5), (1.0, 2.0, true));
        assert_eq!(backoff.after(32.0, 0.5), (32.0, 60.0, true));
        assert_eq!(backoff.after(60.0, 0.5), (60.0, 60.0, true));
        assert_eq!(backoff.after(60.0, 11.0), (1.0, 2.0, false));
    }
}
