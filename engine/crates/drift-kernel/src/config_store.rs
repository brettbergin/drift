//! Where what a person has set is kept: one SQLite database for
//! everything drift used to read from files of its own (`config.toml`,
//! `keys.toml`, `theme.toml`, a theme a file), seeded with what drift
//! comes with.
//!
//! - An entry is of a `kind` (`setting`, `key`, `theme`,
//!   `syntax_color`, `italic`, `server`, `feature`), has a `name`, and
//!   a value, which is JSON. It is there twice at most: as drift comes
//!   (`seed`) and as the person has it (`user`). What counts is the
//!   person's, and without one, drift's.
//! - `config.open` says where the database is, makes it if there is
//!   none, and seeds it: what drift comes with
//!   (`seed/defaults.json`, built into the engine) replaces the `seed`
//!   entries whenever it differs from what is there, as after an
//!   update. A person's entries are never touched by a seed. Until it
//!   is said there is no store, and every other command here is
//!   refused as `no_config`.
//! - `config.seed` is for what a shell comes with and the engine does
//!   not know (its commands' keys).
//! - `config.get`, `config.list`, `config.set`, `config.reset` read
//!   and change it. Setting an entry to what drift comes with takes
//!   the person's away, so that it follows drift's from then on.
//! - `config.changed` says what kinds have changed since a revision,
//!   whoever changed them: another window, `drift ctl`, another drift.
//! - `config.import` takes in the files drift read before, once, and
//!   renames each it took in to `<name>.imported`.
//! - `config.export` and `config.load` write out and take in a
//!   person's entries, as JSON.
//!
//! A folder's own files (`.drift/flow.toml` and the others) are not
//! here: they belong to the repository and are held by the gate as git
//! has them (docs/gate.md).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::commands::parse;
use crate::{CommandError, CommandSpec, Engine};

/// What drift comes with, by kind and then by name.
const DEFAULTS: &str = include_str!("../seed/defaults.json");

/// The kinds the engine seeds itself: a shell cannot seed them.
const OURS: &[&str] = &["setting", "theme"];

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
        })
}

fn sql(why: &rusqlite::Error) -> CommandError {
    CommandError::new("io", why.to_string())
}

/// An entry as it is listed.
struct Entry {
    name: String,
    user: Option<Value>,
    seed: Option<Value>,
}

impl Entry {
    fn described(self) -> Value {
        let origin = if self.user.is_some() { "user" } else { "seed" };
        let value = self.user.or_else(|| self.seed.clone());
        json!({
            "name": self.name,
            "value": value,
            "origin": origin,
            "seed": self.seed,
        })
    }
}

/// Private storage for conversation history, separate from exported settings.
pub(crate) fn chat_database(path: &Path) -> rusqlite::Result<Connection> {
    Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE
            | rusqlite::OpenFlags::SQLITE_OPEN_CREATE
            | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
}

/// The database of what is set.
pub(crate) struct Store {
    path: PathBuf,
    db: Connection,
}

impl Store {
    /// The store at `path`, made if there is none, seeded with what
    /// drift comes with. Says also whether the seed changed anything.
    fn open(path: &Path) -> Result<(Self, bool), String> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|why| why.to_string())?;
        }
        let db = Connection::open(path).map_err(|why| why.to_string())?;
        let made = || -> rusqlite::Result<()> {
            // Two windows can try to enable WAL on the same new database.
            // SQLite can return BUSY on lock upgrade without invoking the
            // busy handler. Retry that pragma within the same wait budget.
            let wait = Duration::from_secs(5);
            db.busy_timeout(wait)?;
            let started = Instant::now();
            while let Err(error) = db.pragma_update(None, "journal_mode", "WAL") {
                if error.sqlite_error_code() != Some(rusqlite::ErrorCode::DatabaseBusy)
                    || started.elapsed() >= wait
                {
                    return Err(error);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            // What a person set is not to be lost to a crash.
            db.pragma_update(None, "synchronous", "FULL")?;
            db.execute_batch(
                "CREATE TABLE IF NOT EXISTS meta (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                ) WITHOUT ROWID;
                CREATE TABLE IF NOT EXISTS config (
                    kind TEXT NOT NULL,
                    name TEXT NOT NULL,
                    origin TEXT NOT NULL CHECK (origin IN ('seed', 'user')),
                    value TEXT NOT NULL,
                    changed INTEGER NOT NULL,
                    PRIMARY KEY (kind, name, origin)
                ) WITHOUT ROWID;
                CREATE TABLE IF NOT EXISTS changed (
                    kind TEXT PRIMARY KEY,
                    revision INTEGER NOT NULL
                ) WITHOUT ROWID;
                INSERT OR IGNORE INTO meta (key, value) VALUES ('schema', '1');
                INSERT OR IGNORE INTO meta (key, value) VALUES ('revision', '0');",
            )
        };
        made().map_err(|why| why.to_string())?;
        let mut store = Self {
            path: path.to_owned(),
            db,
        };
        let defaults: BTreeMap<String, Map<String, Value>> =
            serde_json::from_str(DEFAULTS).map_err(|why| why.to_string())?;
        let mut seeded = false;
        for (kind, entries) in &defaults {
            seeded |= store.seed(kind, entries).map_err(|why| why.message)?;
        }
        Ok((store, seeded))
    }

    /// One change, whole or not at all: `change` says which kinds it
    /// changed, and each is given the revision after the last.
    fn write<T>(
        &mut self,
        change: impl FnOnce(&Transaction<'_>, &mut Vec<String>) -> rusqlite::Result<T>,
    ) -> Result<T, CommandError> {
        let transaction = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|why| sql(&why))?;
        let mut kinds = Vec::new();
        let done = change(&transaction, &mut kinds).map_err(|why| sql(&why))?;
        if !kinds.is_empty() {
            let stamp = || -> rusqlite::Result<()> {
                transaction.execute(
                    "UPDATE meta SET value = CAST(value AS INTEGER) + 1 WHERE key = 'revision'",
                    [],
                )?;
                for kind in &kinds {
                    transaction.execute(
                        "INSERT OR REPLACE INTO changed (kind, revision)
                         VALUES (?1, (SELECT CAST(value AS INTEGER) FROM meta WHERE key = 'revision'))",
                        params![kind],
                    )?;
                }
                Ok(())
            };
            stamp().map_err(|why| sql(&why))?;
        }
        transaction.commit().map_err(|why| sql(&why))?;
        Ok(done)
    }

    /// Makes `entries` what drift comes with for `kind`, if they are
    /// not already. Says whether anything changed.
    fn seed(&mut self, kind: &str, entries: &Map<String, Value>) -> Result<bool, CommandError> {
        let text = Value::Object(entries.clone()).to_string();
        let key = format!("seed:{kind}");
        let current = |db: &Connection| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM meta WHERE key = ?1 AND value = ?2)",
                params![key, text],
                |row| row.get::<_, bool>(0),
            )
        };
        if current(&self.db).map_err(|why| sql(&why))? {
            return Ok(false);
        }
        let now = now();
        self.write(|transaction, kinds| {
            // A different window may have installed this seed while we
            // waited for the write lock. Do not advance the revision twice.
            if current(transaction)? {
                return Ok(false);
            }
            transaction.execute(
                "DELETE FROM config WHERE kind = ?1 AND origin = 'seed'",
                params![kind],
            )?;
            for (name, value) in entries {
                transaction.execute(
                    "INSERT INTO config (kind, name, origin, value, changed)
                     VALUES (?1, ?2, 'seed', ?3, ?4)",
                    params![kind, name, value.to_string(), now],
                )?;
                // What the person set to what drift now comes with
                // follows drift from here on.
                transaction.execute(
                    "DELETE FROM config
                     WHERE kind = ?1 AND name = ?2 AND origin = 'user' AND value = ?3",
                    params![kind, name, value.to_string()],
                )?;
            }
            transaction.execute(
                "INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)",
                params![key, text],
            )?;
            kinds.push(kind.to_owned());
            Ok(true)
        })
    }

    fn revision(&self) -> Result<i64, CommandError> {
        self.db
            .query_row(
                "SELECT CAST(value AS INTEGER) FROM meta WHERE key = 'revision'",
                [],
                |row| row.get(0),
            )
            .map_err(|why| sql(&why))
    }

    /// Every entry of `kind`, or the one called `name`, by name.
    fn entries(&self, kind: &str, name: Option<&str>) -> Result<Vec<Entry>, CommandError> {
        let read = || -> rusqlite::Result<Vec<(String, String, String)>> {
            let mut rows = self.db.prepare(
                "SELECT name, origin, value FROM config
                 WHERE kind = ?1 AND (?2 IS NULL OR name = ?2) ORDER BY name",
            )?;
            rows.query_map(params![kind, name], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect()
        };
        let mut entries: Vec<Entry> = Vec::new();
        for (name, origin, text) in read().map_err(|why| sql(&why))? {
            let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            if entries.last().is_none_or(|last| last.name != name) {
                entries.push(Entry {
                    name,
                    user: None,
                    seed: None,
                });
            }
            if let Some(last) = entries.last_mut() {
                if origin == "user" {
                    last.user = Some(value);
                } else {
                    last.seed = Some(value);
                }
            }
        }
        Ok(entries)
    }

    /// Makes each of `entries` the person's: (kind, name, value).
    /// Says how many were.
    fn set(&mut self, entries: &[(String, String, Value)]) -> Result<usize, CommandError> {
        let now = now();
        self.write(|transaction, kinds| {
            for (kind, name, value) in entries {
                set_one(transaction, kind, name, value, now)?;
                if !kinds.contains(kind) {
                    kinds.push(kind.clone());
                }
            }
            Ok(entries.len())
        })
    }

    /// Takes away the person's entries of `kind`, or the one called
    /// `name`. Says how many there were.
    fn reset(&mut self, kind: &str, name: Option<&str>) -> Result<usize, CommandError> {
        self.write(|transaction, kinds| {
            let removed = transaction.execute(
                "DELETE FROM config
                 WHERE kind = ?1 AND origin = 'user' AND (?2 IS NULL OR name = ?2)",
                params![kind, name],
            )?;
            if removed > 0 {
                kinds.push(kind.to_owned());
            }
            Ok(removed)
        })
    }

    /// The person's entries, by kind and then by name.
    fn exported(&self) -> Result<Map<String, Value>, CommandError> {
        let read = || -> rusqlite::Result<Vec<(String, String, String)>> {
            let mut rows = self.db.prepare(
                "SELECT kind, name, value FROM config WHERE origin = 'user' ORDER BY kind, name",
            )?;
            rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
                .collect()
        };
        let mut kinds = Map::new();
        for (kind, name, text) in read().map_err(|why| sql(&why))? {
            let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            if let Some(Value::Object(names)) = kinds
                .entry(kind)
                .or_insert_with(|| Value::Object(Map::new()))
                .into()
            {
                names.insert(name, value);
            }
        }
        Ok(kinds)
    }
}

/// Makes `value` the person's entry `name` of `kind`; or, when it is
/// what drift comes with, takes the person's away.
fn set_one(
    transaction: &Transaction<'_>,
    kind: &str,
    name: &str,
    value: &Value,
    now: i64,
) -> rusqlite::Result<()> {
    let text = value.to_string();
    let seed: Option<String> = transaction
        .query_row(
            "SELECT value FROM config WHERE kind = ?1 AND name = ?2 AND origin = 'seed'",
            params![kind, name],
            |row| row.get(0),
        )
        .optional()?;
    let same = seed
        .and_then(|seed| serde_json::from_str::<Value>(&seed).ok())
        .is_some_and(|seed| seed == *value);
    if same {
        transaction.execute(
            "DELETE FROM config WHERE kind = ?1 AND name = ?2 AND origin = 'user'",
            params![kind, name],
        )?;
    } else {
        transaction.execute(
            "INSERT OR REPLACE INTO config (kind, name, origin, value, changed)
             VALUES (?1, ?2, 'user', ?3, ?4)",
            params![kind, name, text, now],
        )?;
    }
    Ok(())
}

/// Where the database is unless another place is said: with the
/// person's data, which is kept, not their caches, which are not.
#[must_use]
pub fn usual_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|home| !home.is_empty());
    let data = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    } else if cfg!(target_os = "macos") {
        home.map(|home| PathBuf::from(home).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|data| !data.is_empty())
            .map(PathBuf::from)
            .or_else(|| home.map(|home| PathBuf::from(home).join(".local/share")))
    };
    data.map(|data| data.join("drift").join("drift.sqlite"))
}

/// The folder drift read its files from before there was a database.
fn usual_files() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    set("DRIFT_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| set("XDG_CONFIG_HOME").map(|folder| PathBuf::from(folder).join("drift")))
        .or_else(|| set("HOME").map(|home| PathBuf::from(home).join(".config/drift")))
}

fn word(what: &str, value: &str) -> Result<(), CommandError> {
    if value.is_empty() {
        return Err(CommandError::new(
            "bad_arguments",
            format!("{what} is empty"),
        ));
    }
    Ok(())
}

fn kind_word(kind: &str) -> Result<(), CommandError> {
    let fine = !kind.is_empty()
        && kind
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte == b'_');
    if fine {
        Ok(())
    } else {
        Err(CommandError::new(
            "bad_arguments",
            format!("kind {kind:?} is not lower-case letters and underscores"),
        ))
    }
}

impl Engine {
    /// What counts for each entry of `kind`, by name: the person's, or
    /// without one, what drift comes with.
    pub(crate) fn config_entries(
        &mut self,
        kind: &str,
    ) -> Result<Vec<(String, Value)>, CommandError> {
        Ok(self
            .config()?
            .entries(kind, None)?
            .into_iter()
            .filter_map(|entry| Some((entry.name, entry.user.or(entry.seed)?)))
            .collect())
    }

    fn config(&mut self) -> Result<&mut Store, CommandError> {
        self.config.as_mut().ok_or_else(|| {
            CommandError::new(
                "no_config",
                "no settings database is open: config.open says where it is",
            )
        })
    }
}

#[derive(Deserialize)]
struct OpenArgs {
    path: Option<PathBuf>,
    #[serde(default)]
    off: bool,
}

fn config_open(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let OpenArgs { path, off } = parse(args)?;
    if off {
        engine.config = None;
        return Ok(json!({"path": null, "revision": 0, "seeded": false}));
    }
    let path = path.or_else(usual_path).ok_or_else(|| {
        CommandError::new(
            "no_config",
            "there is no place for the settings database: HOME is not set",
        )
    })?;
    let mut seeded = false;
    if engine
        .config
        .as_ref()
        .is_none_or(|store| store.path != path)
    {
        let (store, changed) =
            Store::open(&path).map_err(|why| CommandError::new("no_config", why))?;
        seeded = changed;
        engine.config = Some(store);
    }
    let store = engine.config()?;
    Ok(json!({
        "path": store.path,
        "revision": store.revision()?,
        "seeded": seeded,
    }))
}

#[derive(Deserialize)]
struct SeedArgs {
    kind: String,
    entries: Map<String, Value>,
}

fn config_seed(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let SeedArgs { kind, entries } = parse(args)?;
    kind_word(&kind)?;
    if OURS.contains(&kind.as_str()) {
        return Err(CommandError::new(
            "bad_request",
            format!("the engine seeds {kind} itself"),
        ));
    }
    let store = engine.config()?;
    let changed = store.seed(&kind, &entries)?;
    Ok(json!({"changed": changed, "revision": store.revision()?}))
}

#[derive(Deserialize)]
struct GetArgs {
    kind: String,
    name: String,
}

fn config_get(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let GetArgs { kind, name } = parse(args)?;
    let found = engine.config()?.entries(&kind, Some(&name))?.pop();
    Ok(found.map_or_else(
        || json!({"name": name, "value": null, "origin": null, "seed": null}),
        Entry::described,
    ))
}

#[derive(Deserialize)]
struct ListArgs {
    kind: String,
}

fn config_list(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ListArgs { kind } = parse(args)?;
    let store = engine.config()?;
    let entries: Vec<Value> = store
        .entries(&kind, None)?
        .into_iter()
        .map(Entry::described)
        .collect();
    Ok(json!({"entries": entries, "revision": store.revision()?}))
}

#[derive(Deserialize)]
struct SetArgs {
    kind: String,
    name: String,
    value: Value,
}

fn config_set(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let SetArgs { kind, name, value } = parse(args)?;
    kind_word(&kind)?;
    word("name", &name)?;
    if value.is_null() {
        return Err(CommandError::new(
            "bad_arguments",
            "value is null: config.reset takes an entry away",
        ));
    }
    let store = engine.config()?;
    store.set(&[(kind, name, value)])?;
    Ok(json!({"revision": store.revision()?}))
}

#[derive(Deserialize)]
struct ResetArgs {
    kind: String,
    name: Option<String>,
}

fn config_reset(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ResetArgs { kind, name } = parse(args)?;
    let store = engine.config()?;
    let removed = store.reset(&kind, name.as_deref())?;
    Ok(json!({"removed": removed, "revision": store.revision()?}))
}

#[derive(Deserialize)]
struct ChangedArgs {
    #[serde(default)]
    since: i64,
}

fn config_changed(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ChangedArgs { since } = parse(args)?;
    let store = engine.config()?;
    let read = || -> rusqlite::Result<Vec<String>> {
        let mut rows = store
            .db
            .prepare("SELECT kind FROM changed WHERE revision > ?1 ORDER BY kind")?;
        rows.query_map(params![since], |row| row.get(0))?.collect()
    };
    let kinds = read().map_err(|why| sql(&why))?;
    Ok(json!({"revision": store.revision()?, "kinds": kinds}))
}

fn config_export(engine: &mut Engine, _args: Value) -> Result<Value, CommandError> {
    Ok(json!({"kinds": engine.config()?.exported()?}))
}

#[derive(Deserialize)]
struct LoadArgs {
    kinds: BTreeMap<String, Map<String, Value>>,
    #[serde(default)]
    replace: bool,
}

fn config_load(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let LoadArgs { kinds, replace } = parse(args)?;
    let mut entries = Vec::new();
    for (kind, names) in &kinds {
        kind_word(kind)?;
        for (name, value) in names {
            word("name", name)?;
            if !value.is_null() {
                entries.push((kind.clone(), name.clone(), value.clone()));
            }
        }
    }
    let store = engine.config()?;
    if replace {
        let now = now();
        store.write(|transaction, changed| {
            let mut had =
                transaction.prepare("SELECT DISTINCT kind FROM config WHERE origin = 'user'")?;
            let had: Vec<String> = had
                .query_map([], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            transaction.execute("DELETE FROM config WHERE origin = 'user'", [])?;
            changed.extend(had);
            for (kind, name, value) in &entries {
                set_one(transaction, kind, name, value, now)?;
                if !changed.contains(kind) {
                    changed.push(kind.clone());
                }
            }
            Ok(())
        })?;
    } else {
        store.set(&entries)?;
    }
    Ok(json!({"loaded": entries.len(), "revision": store.revision()?}))
}

/// What one file drift read before says, as entries; or what is wrong
/// with it.
type Read = Result<Vec<(String, String, Value)>, String>;
/// What reads one of those files.
type Reader = fn(&str) -> Read;

fn table(text: &str) -> Result<Map<String, Value>, String> {
    let table: toml::Table = toml::from_str(text).map_err(|why| why.to_string())?;
    match serde_json::to_value(table).map_err(|why| why.to_string())? {
        Value::Object(table) => Ok(table),
        _ => Ok(Map::new()),
    }
}

/// Each value of `table` that is not itself a table, under its dotted
/// name: `[editor] soft_wrap = true` is `editor.soft_wrap`.
fn leaves(prefix: &str, table: &Map<String, Value>, into: &mut Vec<(String, Value)>) {
    for (key, value) in table {
        let name = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        match value {
            Value::Object(inner) => leaves(&name, inner, into),
            other => into.push((name, other.clone())),
        }
    }
}

/// `config.toml`: a language server's table whole (`server`), a
/// feature's settings by `<feature>.<name>` (`feature`), and every
/// other value by its dotted name (`setting`).
fn read_config(text: &str) -> Read {
    let mut table = table(text)?;
    let mut entries = Vec::new();
    if let Some(Value::Object(servers)) = table.remove("servers") {
        for (name, server) in servers {
            entries.push(("server".to_owned(), name, server));
        }
    }
    if let Some(Value::Object(features)) = table.remove("features") {
        let mut found = Vec::new();
        for (feature, settings) in &features {
            if let Value::Object(settings) = settings {
                for (name, value) in settings {
                    found.push((format!("{feature}.{name}"), value.clone()));
                }
            }
        }
        entries.extend(
            found
                .into_iter()
                .map(|(name, value)| ("feature".to_owned(), name, value)),
        );
    }
    let mut found = Vec::new();
    leaves("", &table, &mut found);
    entries.extend(
        found
            .into_iter()
            .map(|(name, value)| ("setting".to_owned(), name, value)),
    );
    Ok(entries)
}

/// `keys.toml`: each command's key, by the command's name.
fn read_keys(text: &str) -> Read {
    let mut found = Vec::new();
    leaves("", &table(text)?, &mut found);
    Ok(found
        .into_iter()
        .map(|(name, value)| ("key".to_owned(), name, value))
        .collect())
}

/// `theme.toml`: a role's color (`[syntax]`) and whether it is slanted
/// (`[italic]`).
fn read_theme(text: &str) -> Read {
    let table = table(text)?;
    let mut entries = Vec::new();
    for (section, kind) in [("syntax", "syntax_color"), ("italic", "italic")] {
        if let Some(Value::Object(roles)) = table.get(section) {
            for (role, value) in roles {
                entries.push((kind.to_owned(), role.clone(), value.clone()));
            }
        }
    }
    Ok(entries)
}

/// The name a file that was taken in is kept under: `<name>.imported`,
/// or with a number after it when one taken in before is still there,
/// so that none is written over.
fn set_aside(path: &Path) -> PathBuf {
    let named = |ending: String| {
        let mut to = path.to_owned().into_os_string();
        to.push(ending);
        PathBuf::from(to)
    };
    let first = named(".imported".to_owned());
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|count| named(format!(".imported.{count}")))
        .find(|to| !to.exists())
        .unwrap_or(first)
}

#[derive(Deserialize)]
struct ImportArgs {
    folder: Option<PathBuf>,
    #[serde(default)]
    keep: bool,
}

fn config_import(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ImportArgs { folder, keep } = parse(args)?;
    // Before a file is read: without a store nothing is taken in.
    engine.config()?;
    let Some(folder) = folder.or_else(usual_files) else {
        return Ok(json!({"files": [], "entries": 0, "problems": []}));
    };
    let mut files: Vec<(PathBuf, Reader)> = vec![
        (folder.join("config.toml"), read_config),
        (folder.join("keys.toml"), read_keys),
        (folder.join("theme.toml"), read_theme),
    ];
    let mut themes: Vec<PathBuf> = std::fs::read_dir(folder.join("themes"))
        .map(|listed| {
            listed
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ends| ends == "toml"))
                .collect()
        })
        .unwrap_or_default();
    themes.sort();
    let mut taken = Vec::new();
    let mut problems = Vec::new();
    let mut entries = Vec::new();
    let mut read_in = |path: &Path, found: Read| match found {
        Ok(found) => {
            entries.extend(found);
            taken.push(path.to_owned());
        }
        Err(why) => problems.push(json!({"file": path, "message": why})),
    };
    for (path, read) in files.drain(..) {
        if let Ok(text) = std::fs::read_to_string(&path) {
            read_in(&path, read(&text));
        }
    }
    for path in themes {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let name = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let found =
            table(&text).map(|theme| vec![("theme".to_owned(), name, Value::Object(theme))]);
        read_in(&path, found);
    }
    let store = engine.config()?;
    let count = store.set(&entries)?;
    if !keep {
        for path in &taken {
            if let Err(why) = std::fs::rename(path, set_aside(path)) {
                problems.push(json!({"file": path, "message": why.to_string()}));
            }
        }
    }
    Ok(json!({
        "files": taken,
        "entries": count,
        "problems": problems,
        "revision": store.revision()?,
    }))
}

pub(crate) const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "config.changed",
        title: "What Settings Changed",
        run: config_changed,
    },
    CommandSpec {
        name: "config.export",
        title: "Export Settings",
        run: config_export,
    },
    CommandSpec {
        name: "config.get",
        title: "Read a Setting",
        run: config_get,
    },
    CommandSpec {
        name: "config.import",
        title: "Import Settings Files",
        run: config_import,
    },
    CommandSpec {
        name: "config.list",
        title: "List Settings",
        run: config_list,
    },
    CommandSpec {
        name: "config.load",
        title: "Load Exported Settings",
        run: config_load,
    },
    CommandSpec {
        name: "config.open",
        title: "Open the Settings Database",
        run: config_open,
    },
    CommandSpec {
        name: "config.reset",
        title: "Restore a Setting",
        run: config_reset,
    },
    CommandSpec {
        name: "config.seed",
        title: "Seed Settings",
        run: config_seed,
    },
    CommandSpec {
        name: "config.set",
        title: "Change a Setting",
        run: config_set,
    },
];
