//! Where what Flow finds in files is kept beyond one run of drift: a
//! SQLite database, one for everything this person runs, so that the
//! app started again, `drift check`, a census, and a look at a commit
//! do not read through a file drift has read before
//! ([`drift_flow::Lasting`]).
//!
//! - `flow.store` says where it is: a `path`, the usual place if none
//!   is given (on macOS `~/Library/Caches/drift/flow.sqlite`, elsewhere
//!   `$XDG_CACHE_HOME/drift/flow.sqlite` or
//!   `~/.cache/drift/flow.sqlite`), or nowhere with `off`. Until it is
//!   said, nothing is kept beyond the run: the apps and `drift check`
//!   say it as they start. It answers where it is, how many files it
//!   holds, and how large it is.
//! - `flow.store_clear` empties it.
//!
//! Entries are known by the file's text and what read it, never by
//! where the file is, so they are never stale: one not asked for in
//! thirty days is let go of when the store is opened, and the oldest
//! are let go of past a gigabyte. Several drifts can use one store at
//! once (WAL, and a wait when another is writing). A store that cannot
//! be opened or written is no store: files are read through, as
//! without one.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{SystemTime, UNIX_EPOCH};

use drift_flow::Lasting;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::parse;
use crate::{CommandError, CommandSpec, Engine};

/// How long an entry not asked for is kept, in seconds.
const UNUSED_FOR: i64 = 30 * 24 * 60 * 60;
/// How seldom an entry's last use is written again, in seconds: once a
/// day is enough to know what has not been used in thirty.
const USED_AGAIN: i64 = 24 * 60 * 60;
/// The most connections a store is read on at once, and the fewest
/// entries worth one of them.
const MOST_READERS: usize = 8;
const FEWEST_A_READER: usize = 256;
/// The most the store may hold, in bytes, before the oldest are let go.
const MOST_BYTES: i64 = 1024 * 1024 * 1024;

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
        })
}

/// A store of what was found in files, in one SQLite file.
pub struct Store {
    path: PathBuf,
    db: Mutex<Connection>,
    /// What is to be written, handed to a thread of its own with its
    /// own connection, so that a look does not wait for it.
    writer: Mutex<Option<mpsc::Sender<Write>>>,
}

/// What the writer is handed.
enum Write {
    Keep(Vec<(String, Vec<u8>)>),
    /// Answered once what was handed before is written.
    Flush(mpsc::Sender<()>),
}

impl Drop for Store {
    fn drop(&mut self) {
        // The writer finishes what it was handed, then stops.
        self.writer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }
}

impl std::fmt::Debug for Store {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Store")
            .field("path", &self.path)
            .finish()
    }
}

impl Store {
    /// The store at `path`, made if there is none, with what has not
    /// been used in thirty days let go of.
    ///
    /// # Errors
    ///
    /// When it cannot be made or opened, or is not a store.
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|why| why.to_string())?;
        }
        let db = Connection::open(path).map_err(|why| why.to_string())?;
        let made = || -> rusqlite::Result<()> {
            db.busy_timeout(std::time::Duration::from_secs(5))?;
            // Before the first table, so that space let go of is given back.
            db.pragma_update(None, "auto_vacuum", "INCREMENTAL")?;
            db.pragma_update(None, "journal_mode", "WAL")?;
            db.pragma_update(None, "synchronous", "NORMAL")?;
            db.execute_batch(
                "CREATE TABLE IF NOT EXISTS facts (
                    key TEXT PRIMARY KEY,
                    facts BLOB NOT NULL,
                    used INTEGER NOT NULL
                ) WITHOUT ROWID;
                CREATE INDEX IF NOT EXISTS facts_used ON facts (used);",
            )?;
            db.execute(
                "DELETE FROM facts WHERE used < ?1",
                params![now() - UNUSED_FOR],
            )?;
            Ok(())
        };
        made().map_err(|why| why.to_string())?;
        let writer = Connection::open(path).ok().and_then(|mut writes| {
            writes
                .busy_timeout(std::time::Duration::from_secs(30))
                .ok()?;
            let (sender, handed) = mpsc::channel::<Write>();
            std::thread::Builder::new()
                .name("drift-flow-store".to_owned())
                .spawn(move || {
                    for write in handed {
                        match write {
                            Write::Keep(entries) => keep(&mut writes, &entries),
                            Write::Flush(done) => {
                                let _ = done.send(());
                            }
                        }
                    }
                })
                .ok()?;
            Some(sender)
        });
        Ok(Self {
            path: path.to_path_buf(),
            db: Mutex::new(db),
            writer: Mutex::new(writer),
        })
    }

    /// Waits for what was handed to be kept to be written.
    pub fn flush(&self) {
        let (done, wait) = mpsc::channel();
        let sent = self
            .writer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_some_and(|writer| writer.send(Write::Flush(done)).is_ok());
        if sent {
            let _ = wait.recv();
        }
    }

    /// What is kept under each of `keys`, and whether it was last marked
    /// used more than a day ago, read on a connection of its own.
    fn find_some(&self, keys: &[String]) -> Vec<(Option<Vec<u8>>, bool)> {
        let nothing = || vec![(None, false); keys.len()];
        let Ok(db) = Connection::open_with_flags(
            &self.path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ) else {
            return nothing();
        };
        let _ = db.busy_timeout(std::time::Duration::from_secs(5));
        let Ok(mut select) = db.prepare("SELECT facts, used FROM facts WHERE key = ?1") else {
            return nothing();
        };
        let since = now() - USED_AGAIN;
        keys.iter()
            .map(|key| {
                select
                    .query_row(params![key], |row| {
                        Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, i64>(1)?))
                    })
                    .optional()
                    .ok()
                    .flatten()
                    .map_or((None, false), |(facts, used)| (Some(facts), used < since))
            })
            .collect()
    }

    /// Where it is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How many files it holds, and how large it is in bytes.
    #[must_use]
    pub fn size(&self) -> (u64, u64) {
        self.flush();
        let db = self.db();
        let count: i64 = db
            .query_row("SELECT count(*) FROM facts", [], |row| row.get(0))
            .unwrap_or(0);
        (
            u64::try_from(count).unwrap_or(0),
            u64::try_from(bytes(&db)).unwrap_or(0),
        )
    }

    /// Lets go of everything it holds.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn clear(&self) -> Result<(), String> {
        self.flush();
        let db = self.db();
        db.execute("DELETE FROM facts", [])
            .and_then(|_| db.execute_batch("PRAGMA incremental_vacuum;"))
            .map_err(|why| why.to_string())
    }
}

/// How large the database is, in bytes, less the pages it has free.
fn bytes(db: &Connection) -> i64 {
    let pragma = |name: &str| -> i64 {
        db.query_row(&format!("PRAGMA {name}"), [], |row| row.get(0))
            .unwrap_or(0)
    };
    (pragma("page_count") - pragma("freelist_count")) * pragma("page_size")
}

impl Lasting for Store {
    fn find(&self, keys: &[String]) -> Vec<Option<Vec<u8>>> {
        if keys.is_empty() {
            return Vec::new();
        }
        // Several at once, each with a connection of its own: WAL lets
        // readers read together.
        let threads = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .clamp(1, MOST_READERS);
        let chunk = keys.len().div_ceil(threads).max(FEWEST_A_READER);
        let found: Vec<Vec<(Option<Vec<u8>>, bool)>> = std::thread::scope(|scope| {
            let readers: Vec<_> = keys
                .chunks(chunk)
                .map(|keys| scope.spawn(move || self.find_some(keys)))
                .collect();
            readers
                .into_iter()
                .zip(keys.chunks(chunk))
                .map(|(reader, keys)| {
                    reader
                        .join()
                        .unwrap_or_else(|_| vec![(None, false); keys.len()])
                })
                .collect()
        });
        let found: Vec<(Option<Vec<u8>>, bool)> = found.into_iter().flatten().collect();
        // What was found and not marked used for a day is marked now.
        let stale: Vec<&String> = keys
            .iter()
            .zip(&found)
            .filter(|(_, (_, stale))| *stale)
            .map(|(key, _)| key)
            .collect();
        if !stale.is_empty() {
            let mut db = self.db();
            if let Ok(transaction) = db.transaction() {
                if let Ok(mut update) =
                    transaction.prepare("UPDATE facts SET used = ?1 WHERE key = ?2")
                {
                    let now = now();
                    for key in stale {
                        let _ = update.execute(params![now, key]);
                    }
                }
                let _ = transaction.commit();
            }
        }
        found.into_iter().map(|(bytes, _)| bytes).collect()
    }

    fn keep(&self, entries: Vec<(String, Vec<u8>)>) {
        let writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        match writer.as_ref() {
            Some(writer) => {
                let _ = writer.send(Write::Keep(entries));
            }
            None => {
                drop(writer);
                keep(&mut self.db(), &entries);
            }
        }
    }
}

/// Writes each of `entries` under its key, in one transaction; and past
/// the most the store may hold, lets go of the quarter used longest ago.
fn keep(db: &mut Connection, entries: &[(String, Vec<u8>)]) {
    let Ok(transaction) = db.transaction() else {
        return;
    };
    let now = now();
    if let Ok(mut insert) =
        transaction.prepare("INSERT OR REPLACE INTO facts (key, facts, used) VALUES (?1, ?2, ?3)")
    {
        for (key, facts) in entries {
            let _ = insert.execute(params![key, facts, now]);
        }
    }
    let _ = transaction.commit();
    if bytes(db) > MOST_BYTES {
        let _ = db.execute_batch(
            "DELETE FROM facts WHERE key IN (
                SELECT key FROM facts ORDER BY used
                LIMIT (SELECT count(*) / 4 + 1 FROM facts)
            );
            PRAGMA incremental_vacuum;",
        );
    }
}

/// Where the store is kept unless another place is said: under the
/// user's caches.
#[must_use]
pub fn usual_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|home| !home.is_empty());
    let caches = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    } else if cfg!(target_os = "macos") {
        home.map(|home| PathBuf::from(home).join("Library/Caches"))
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .filter(|caches| !caches.is_empty())
            .map(PathBuf::from)
            .or_else(|| home.map(|home| PathBuf::from(home).join(".cache")))
    };
    caches.map(|caches| caches.join("drift").join("flow.sqlite"))
}

impl Engine {
    /// The store what is found in files is kept in beyond this run, if
    /// there is one.
    pub(crate) fn lasting(&self) -> Option<Arc<dyn Lasting>> {
        self.flow_store
            .clone()
            .map(|store| store as Arc<dyn Lasting>)
    }

    /// What was found in each file of the folder `workspace` the last
    /// time it was read, kept beyond this run in the store if there is
    /// one.
    pub(crate) fn kept_for(&mut self, workspace: u64) -> crate::flow::KeptFiles {
        let lasting = self.lasting();
        self.flow_kept
            .entry(workspace)
            .or_insert_with(|| Arc::new(Mutex::new(drift_flow::Kept::lasting(lasting))))
            .clone()
    }
}

#[derive(Deserialize)]
struct StoreArgs {
    /// Where the store is: the usual place if not said.
    path: Option<PathBuf>,
    /// Keep nothing beyond this run.
    #[serde(default)]
    off: bool,
}

fn described(store: Option<&Store>) -> Value {
    match store {
        None => json!({"path": null, "files": 0, "bytes": 0}),
        Some(store) => {
            let (files, bytes) = store.size();
            json!({"path": store.path(), "files": files, "bytes": bytes})
        }
    }
}

fn flow_store(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let StoreArgs { path, off } = parse(if args.is_null() { json!({}) } else { args })?;
    let store = if off {
        None
    } else {
        let path = path.or_else(usual_path).ok_or_else(|| {
            CommandError::new(
                "no_store",
                if cfg!(windows) {
                    "there is no place to keep a store: LOCALAPPDATA is not set"
                } else {
                    "there is no place to keep a store: HOME is not set"
                },
            )
        })?;
        let same = engine
            .flow_store
            .as_ref()
            .is_some_and(|store| store.path() == path);
        if same {
            engine.flow_store.clone()
        } else {
            Some(Arc::new(
                Store::open(&path).map_err(|why| CommandError::new("no_store", why))?,
            ))
        }
    };
    engine.flow_store = store;
    let lasting = engine.lasting();
    for kept in engine.flow_kept.values() {
        kept.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .set_lasting(lasting.clone());
    }
    for before in engine.flow_before.values() {
        before
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .set_lasting(lasting.clone());
    }
    Ok(described(engine.flow_store.as_deref()))
}

fn flow_store_clear(engine: &mut Engine, _args: Value) -> Result<Value, CommandError> {
    if let Some(store) = &engine.flow_store {
        store.clear().map_err(|why| CommandError::new("io", why))?;
    }
    Ok(described(engine.flow_store.as_deref()))
}

pub(crate) const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "flow.store",
        title: "Keep Flow's Findings",
        run: flow_store,
    },
    CommandSpec {
        name: "flow.store_clear",
        title: "Clear Flow's Kept Findings",
        run: flow_store_clear,
    },
];
