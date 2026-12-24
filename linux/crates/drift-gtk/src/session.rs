//! The session: what was open is kept as it changes, and brought back when
//! drift starts (`drift_shell::session`, the Mac's SessionKeeper). A
//! document that was never saved is kept in a draft beside the session
//! file, written when its text changes and at most twice a second, so
//! quitting does not ask about it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gtk::glib;
use serde_json::{Value, json};

use crate::engine::Shared;
use crate::window::{self, Doc, Window};
use drift_shell::pins;
use drift_shell::session::{self, Session, Tab};

/// How long after a change the session is written.
const SETTLE: Duration = Duration::from_millis(500);

#[derive(Default)]
struct Keeper {
    /// The session file; `None` where there is nowhere to keep one.
    file: Option<PathBuf>,
    engine: Option<Shared>,
    /// A write is booked.
    booked: bool,
    /// Quitting: the windows closing now are kept as they were.
    quitting: bool,
    /// Each document never saved: its draft, and the revision written.
    drafts: HashMap<Doc, (String, Option<u64>)>,
}

thread_local! {
    static KEEPER: RefCell<Keeper> = RefCell::new(Keeper::default());
    static STARTED: Cell<bool> = const { Cell::new(false) };
}

/// Where the session goes, and the engine whose documents it keeps.
pub fn start(engine: &Shared) {
    KEEPER.with(|keeper| {
        let mut keeper = keeper.borrow_mut();
        keeper.file = session::file(|name| std::env::var(name).ok());
        keeper.engine = Some(engine.clone());
    });
}

/// Books the session to be written once things settle.
pub fn book() {
    let book = KEEPER.with(|keeper| {
        let mut keeper = keeper.borrow_mut();
        let book = !keeper.booked && !keeper.quitting && keeper.file.is_some();
        keeper.booked |= book;
        book
    });
    if book {
        glib::timeout_add_local_once(SETTLE, || {
            KEEPER.with(|keeper| keeper.borrow_mut().booked = false);
            if !quitting() {
                save();
            }
        });
    }
}

/// Whether drift is quitting.
pub fn quitting() -> bool {
    KEEPER.with(|keeper| keeper.borrow().quitting)
}

/// Writes the session now and holds it there while the windows close: on
/// Quit, or on closing the last window. `false` takes that back (a close
/// that was called off).
pub fn set_quitting(quitting: bool) {
    if quitting && !self::quitting() {
        save();
    }
    KEEPER.with(|keeper| keeper.borrow_mut().quitting = quitting);
}

/// Whether `doc`, a document never saved, is kept in a draft: quitting
/// does not ask about it.
pub fn is_kept(doc: Doc) -> bool {
    KEEPER.with(|keeper| keeper.borrow().drafts.contains_key(&doc))
}

/// Writes the session and the drafts it names, and lets go of drafts it
/// no longer names.
pub fn save() {
    let Some((file, engine)) = KEEPER.with(|keeper| {
        let keeper = keeper.borrow();
        Some((keeper.file.clone()?, keeper.engine.clone()?))
    }) else {
        return;
    };
    let drafts_folder = session::drafts_folder(&file);
    let windows = window::all();
    let mut kept = Session::default();
    let mut named = HashMap::new();
    let mut failed = false;
    // A window opened for `drift --wait` is not one to come back to.
    for window in windows.iter().filter(|window| !window.is_transient()) {
        let mut draft_of = |doc: Doc| match draft(&engine, &drafts_folder, doc, &mut named) {
            Ok(name) => name,
            Err(()) => {
                failed = true;
                None
            }
        };
        let state = window.session_state(&mut draft_of);
        if !state.tabs.is_empty() || state.folder.is_some() {
            kept.windows.push(state);
        }
        for entry in window.search_history() {
            kept.history.retain(|had| *had != entry);
            kept.history.push(entry);
        }
    }
    kept.pins = engine
        .run("highlight.list", json!({}))
        .map(|listed| pins::read(&listed))
        .unwrap_or_default();
    // The close handler may bypass a prompt only for committed drafts.
    let old = KEEPER.with(|k| std::mem::take(&mut k.borrow_mut().drafts));
    if failed {
        crate::log::problem(
            "Could not save drafts",
            "Save untitled documents before quitting.",
        );
        return;
    }
    if let Err(problem) = write_atomically(&file, &kept.write()) {
        crate::log::problem("the session could not be kept", &problem.to_string());
        return;
    }
    let names = kept.drafts();
    KEEPER.with(|k| k.borrow_mut().drafts = named);
    // Never sweep orphaned recovery files after an earlier failed save.
    for (name, _) in old.into_values() {
        if session::is_draft_name(&name) && !names.contains(&name) {
            let _ = std::fs::remove_file(drafts_folder.join(name));
        }
    }
}

/// The draft of `doc`, a document never saved, written if its text
/// changed since: `None` for an empty one, which is not kept.
fn draft(
    engine: &Shared,
    folder: &Path,
    doc: Doc,
    named: &mut HashMap<Doc, (String, Option<u64>)>,
) -> Result<Option<String>, ()> {
    let info = engine
        .run("doc.info", json!({ "doc": doc }))
        .map_err(|_| ())?;
    let revision = info.get("revision").and_then(Value::as_u64);
    let had = KEEPER.with(|keeper| keeper.borrow().drafts.get(&doc).cloned());
    if let Some((name, written)) = &had
        && *written == revision
        && folder.join(name).is_file()
    {
        named.insert(doc, (name.clone(), revision));
        return Ok(Some(name.clone()));
    }
    let length = info.get("length").and_then(Value::as_u64).unwrap_or(0);
    let text = engine
        .run("doc.text", json!({ "doc": doc, "start": 0, "end": length }))
        .map_err(|_| ())?
        .as_str()
        .map(str::to_owned)
        .ok_or(())?;
    if text.is_empty() && had.is_none() {
        return Ok(None);
    }
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos())
        ^ (u128::from(std::process::id()) << 64)
        ^ u128::from(doc);
    let name = session::new_draft_name(seed);
    write_atomically(&folder.join(&name), &text).map_err(|_| ())?;
    named.insert(doc, (name.clone(), revision));
    Ok(Some(name))
}

fn write_atomically(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let partial = file.with_extension("partial");
    std::fs::write(&partial, text)?;
    std::fs::rename(&partial, file)
}

/// Brings back the session drift last kept, once, when it starts:
/// `open_window` makes a window on a document. How many windows came back.
pub fn restore(engine: &Shared, icons: &Path, open_window: &dyn Fn(&Value) -> Window) -> usize {
    if STARTED.with(|started| started.replace(true)) {
        return 0;
    }
    let Some(file) = KEEPER.with(|keeper| keeper.borrow().file.clone()) else {
        return 0;
    };
    let Some(saved) = std::fs::read_to_string(&file)
        .ok()
        .and_then(|text| Session::read(&text))
    else {
        return 0;
    };
    let drafts_folder = session::drafts_folder(&file);
    let saved = saved.restorable(Path::is_file, Path::is_dir, |name| {
        drafts_folder.join(name).is_file()
    });
    for pin in &saved.pins {
        let _ = engine.run("highlight.set", pin.query.args(pin.slot));
    }
    let mut restored = 0;
    for window in &saved.windows {
        let docs: Vec<Option<Value>> = window
            .tabs
            .iter()
            .map(|tab| match tab {
                Tab::Path(path) => engine.run("doc.open", json!({ "path": path })).ok(),
                Tab::Draft(name) => {
                    let text = std::fs::read_to_string(drafts_folder.join(name)).ok()?;
                    let doc = engine.run("doc.new", json!({ "text": text })).ok()?;
                    let (id, revision) = (
                        doc.get("id").and_then(Value::as_u64)?,
                        doc.get("revision").and_then(Value::as_u64),
                    );
                    KEEPER.with(|keeper| {
                        keeper
                            .borrow_mut()
                            .drafts
                            .insert(id, (name.clone(), revision));
                    });
                    Some(doc)
                }
            })
            .collect();
        let first = match docs.iter().flatten().next() {
            Some(first) => first.clone(),
            None => match engine.run("doc.new", json!({})) {
                Ok(blank) => blank,
                Err(_) => continue,
            },
        };
        let made = open_window(&first);
        made.bring_back(window, &docs, icons, &saved.history);
        restored += 1;
    }
    if restored > 0 {
        window::pins_changed();
    }
    restored
}
