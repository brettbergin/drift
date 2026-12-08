//! More of flow in a window: looks compared with a change (Flows Touched by
//! My Change, Flows Changed Since a Branch, Show All Flows); the folder's
//! own rules changed from here (Mark This Definition, Remove a Mark, What
//! Flow Looks For); and a look made again when the folder changes on disk.
//! Ports of the Mac's `EditorWindowController+FlowChanged`,
//! `+FlowRules`, and the folder watch of `+Flow`.
//!
//! The edits to `.drift/flow.toml` change the text and nothing else of it
//! (`drift_shell::flow_rules`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};

use super::{book_check, enable, find, folder, look_again, name_at_caret, panel, refresh};
use crate::git;
use crate::gitui::{self, item};
use crate::window::Window;
use drift_shell::flow::{Catalog, Definition, DefinitionChoice, Marked, catalog_rows};
use drift_shell::{arch, flow_rules};

/// The most folders watched for changes: a folder with more is looked
/// through again on a save, as before.
const WATCHED: usize = 4_000;

// MARK: Against a change

/// Looks through the folder compared with the commit `name` names, and
/// lists only the flows that change touches.
fn find_changed(window: &Window, name: String) {
    if folder(window).is_none() {
        return;
    }
    {
        let flows = window.flows();
        let mut state = flows.state.borrow_mut();
        state.since = Some(name);
        state.only_changed = true;
        state.ask = None;
    }
    find(window, None);
}

/// Flows Touched by My Change: only the flows what is not committed
/// touches.
pub(super) fn touched_by_change(window: &Window) {
    find_changed(window, "HEAD".to_owned());
}

/// Flows Changed Since a Branch...: lists the branches; choosing one lists
/// only the flows touched by what has changed since the checkout left it.
pub(super) fn changed_since_branch(window: &Window) {
    let Some((workspace, _)) = folder(window) else {
        return;
    };
    let this = window.clone();
    git::ask(
        &window.engine(),
        "git.branches",
        json!({ "workspace": workspace }),
        move |answer| {
            let answer = match answer {
                Ok(answer) => answer,
                Err(refusal) => {
                    let message = refusal
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("git did not answer");
                    this.say(&format!("The branches could not be listed: {message}"));
                    return;
                }
            };
            let others: Vec<_> = drift_shell::git::branches(&answer)
                .into_iter()
                .filter(|branch| !branch.current)
                .collect();
            if others.is_empty() {
                this.say("There is no other branch");
                return;
            }
            let now = gitui::now();
            let items = others
                .iter()
                .map(|branch| item(&branch.name, branch.detail(now)))
                .collect();
            let chooser = this.clone();
            gitui::pick(
                &this.window,
                "Flows changed since the branch",
                items,
                move |at| find_changed(&chooser, others[at].name.clone()),
            );
        },
    );
}

/// Show All Flows: every flow again, of what was found already, and looks
/// after this are not compared. After one function was asked about, the
/// folder is looked through again.
pub(super) fn show_all(window: &Window) {
    let flows = window.flows();
    let (asked, compared) = {
        let state = flows.state.borrow();
        let asked = state.ask.is_some()
            || state
                .progress
                .as_ref()
                .is_some_and(|progress| progress.asked.is_some());
        (asked, state.since.is_some() || state.only_changed)
    };
    {
        let mut state = flows.state.borrow_mut();
        state.since = None;
        state.only_changed = false;
        state.ask = None;
    }
    if asked {
        find(window, None);
        return;
    }
    if !compared {
        super::show(window);
        return;
    }
    let paths = {
        let state = flows.state.borrow();
        state
            .progress
            .as_ref()
            .map(|progress| progress.paths.clone())
    };
    let Some(paths) = paths else {
        return;
    };
    let said = {
        let mut state = flows.state.borrow_mut();
        state.list.update(paths);
        state
            .progress
            .as_ref()
            .map(|progress| progress.summary(false))
            .unwrap_or_default()
    };
    panel(window).set_status(&said);
    window.set_side(Some(panel(window).widget()));
    refresh(window, true);
}

/// What a finished look says in the status line, of a look compared with
/// a change: how many paths the change touches.
pub(super) fn said_of_change(window: &Window) -> Option<String> {
    let flows = window.flows();
    let state = flows.state.borrow();
    let progress = state.progress.as_ref()?;
    if !state.only_changed || progress.since.is_none() || progress.asked.is_some() {
        return None;
    }
    Some(progress.summary(true))
}

// MARK: The folder's own rules

/// The folder's own rules, as written.
fn rules_text(root: &Path) -> String {
    std::fs::read_to_string(root.join(flow_rules::FILE)).unwrap_or_default()
}

/// Writes the folder's own rules, making `.drift` if it is not there: to a
/// file beside it first, then put in its place, so the engine never reads
/// half of it.
fn write_rules(root: &Path, text: &str) -> std::io::Result<()> {
    let file = root.join(flow_rules::FILE);
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let beside = file.with_extension("toml.drift-new");
    std::fs::write(&beside, text)?;
    std::fs::rename(&beside, &file)
}

/// What a change to the rules leads to: a look again, if one has been
/// made, and the architecture rules checked again.
pub(super) fn rules_changed(window: &Window) {
    if window.flows().state.borrow().progress.is_some() && super::auto_look() {
        look_again(window);
    }
    book_check(window, Duration::ZERO);
}

/// Remove a Mark...: lists the names marked in the folder's own rules, the
/// name at the caret first; choosing one takes its rule out.
pub(super) fn remove_mark(window: &Window) {
    let Some((_, root)) = folder(window) else {
        return;
    };
    let here = name_at_caret(window);
    let mut marks = flow_rules::marks(&rules_text(&root));
    if marks.is_empty() {
        window.say("Nothing is marked in this folder");
        return;
    }
    marks.sort_by_key(|mark| Some(mark.name()) != here.as_deref());
    let items = marks
        .iter()
        .map(|mark| item(mark.name(), mark.detail()))
        .collect();
    let this = window.clone();
    gitui::pick(&window.window, "Remove the mark of", items, move |at| {
        let mark = &marks[at];
        let what = mark.what.word();
        let Some(without) = flow_rules::removing(mark, &rules_text(&root)) else {
            this.say(&format!("{} is not marked as a {what}", mark.name()));
            return;
        };
        match write_rules(&root, &without) {
            Ok(()) => {
                rules_changed(&this);
                this.say(&format!("{} is no longer marked as a {what}", mark.name()));
            }
            Err(error) => this.say(&format!(
                "The mark of {} could not be taken back: {error}",
                mark.name()
            )),
        }
    });
}

/// What Flow Looks For...: the sources and sinks in force in this folder,
/// and over them the rules switched off. Choosing one switches it off, or
/// on, and the list comes back as it now is.
pub(super) fn catalog(window: &Window) {
    let Some((workspace, root)) = folder(window) else {
        return;
    };
    let catalog: Catalog = match window
        .engine()
        .run("flow.catalog", json!({ "workspace": workspace }))
        .map(serde_json::from_value)
    {
        Ok(Ok(catalog)) => catalog,
        Ok(Err(error)) => {
            crate::log::problem(
                "flow.catalog answered what was not understood",
                &error.to_string(),
            );
            return;
        }
        Err(failure) => {
            window.say(&format!("What flow looks for could not be read: {failure}"));
            return;
        }
    };
    let rows = catalog_rows(&catalog, &flow_rules::disabled(&rules_text(&root)));
    if rows.is_empty() {
        window.say("No language here has a catalog");
        return;
    }
    let items = rows
        .iter()
        .map(|row| item(&row.name, &row.detail))
        .collect();
    let this = window.clone();
    gitui::pick(
        &window.window,
        "What flow looks for: Return switches a rule off, or on",
        items,
        move |at| {
            let row = &rows[at];
            switch_rule(&this, &root, &row.name, row.switch_off);
        },
    );
}

/// Switches the rule called `name` off, or on, in the folder's own rules;
/// looks again if a look has been made; and lists the rules again.
fn switch_rule(window: &Window, root: &Path, name: &str, off: bool) {
    let how = if off { "off" } else { "on" };
    let before = rules_text(root);
    let after = match flow_rules::setting(name, off, &before) {
        Ok(after) => after,
        Err(error) => {
            window.say(&format!("{name} could not be switched {how}: {error}"));
            return;
        }
    };
    if after != before {
        if let Err(error) = write_rules(root, &after) {
            window.say(&format!("{name} could not be switched {how}: {error}"));
            return;
        }
        rules_changed(window);
    }
    window.say(&format!("{name} is switched {how}"));
    // In an idle: the list that was chosen from is still going.
    let this = window.clone();
    glib::idle_add_local_once(move || catalog(&this));
}

/// The file in front, from the folder's root, if it is one of its files.
fn file_in_folder(window: &Window, root: &Path) -> Option<String> {
    let editor = window.editor()?;
    window
        .documents()
        .into_iter()
        .find(|(doc, _)| *doc == editor.doc())
        .and_then(|(_, path)| path)
        .and_then(|path| {
            path.strip_prefix(root)
                .ok()
                .map(|file| file.to_string_lossy().into_owned())
        })
}

/// Mark This Definition as a Source, as a Sink: marks the one thing the
/// name at the caret is, where the folder's index of names says it is
/// defined: the one the caret is on, the only one, or one chosen.
pub(super) fn mark_definition(window: &Window, what: &'static str) {
    let Some((workspace, root)) = folder(window) else {
        return;
    };
    let (Some(name), Some(editor)) = (name_at_caret(window), window.editor()) else {
        window.say("No name at the caret");
        return;
    };
    let file = file_in_folder(window, &root);
    let mut args = json!({ "workspace": workspace, "name": name });
    if let Some(file) = &file {
        args["near"] = json!(file);
    }
    let definitions: Vec<Definition> = window
        .engine()
        .run("symbols.definitions", args)
        .ok()
        .and_then(|answer| answer.get("definitions").cloned())
        .and_then(|found| serde_json::from_value(found).ok())
        .unwrap_or_default();
    let (line, column) = editor.caret();
    match DefinitionChoice::among(definitions, file.as_deref(), (line, u64::from(column))) {
        DefinitionChoice::None => window.say(&format!("No definition of {name} in this folder")),
        DefinitionChoice::Here => {
            let Some(file) = file else {
                window.say(&format!("{name} is not defined in a file of this folder"));
                return;
            };
            mark_one(window, workspace, &name, &file, line, what);
        }
        DefinitionChoice::Go(one) => mark_one(window, workspace, &name, &one.path, one.line, what),
        DefinitionChoice::Choose(several) => {
            let several: Vec<Definition> = several
                .into_iter()
                .filter(|one| !one.path.is_empty())
                .collect();
            let items = several
                .iter()
                .map(|one| {
                    item(
                        &one.name,
                        format!("{}   {}:{}", one.kind, one.path, one.line + 1),
                    )
                })
                .collect();
            let this = window.clone();
            let placeholder: &'static str = if what == "source" {
                "Which is a source"
            } else {
                "Which is a sink"
            };
            gitui::pick(&window.window, placeholder, items, move |at| {
                let one = &several[at];
                mark_one(&this, workspace, &name, &one.path, one.line, what);
            });
        }
    }
}

/// Asks for a mark of `name` as defined at `file`, `line`, and says
/// whether the mark is of that one or of the name.
fn mark_one(window: &Window, workspace: u64, name: &str, file: &str, line: u64, what: &str) {
    let answer = window.engine().run(
        "flow.mark",
        json!({
            "workspace": workspace,
            "name": name,
            "as": what,
            "defined": { "file": file, "line": line },
        }),
    );
    match answer.map(serde_json::from_value::<Marked>) {
        Ok(Ok(marked)) => {
            if marked.changed {
                rules_changed(window);
            }
            window.say(&marked.said(name, file, what));
        }
        Ok(Err(_)) => window.say(&format!("Marked {name} as a {what}")),
        Err(failure) => window.say(&format!("{name} could not be marked: {failure}")),
    }
}

// MARK: Looking again when the folder changes

/// Milliseconds on the clock that only goes forward.
fn now_ms() -> u64 {
    u64::try_from(glib::monotonic_time() / 1000).unwrap_or_default()
}

/// Watches the folders of the folder's files for changes on disk, once a
/// look is done: what flow found may no longer be what there is to find.
/// Watched again after each look, since folders come and go.
pub(super) fn watch(window: &Window) {
    let flows = window.flows();
    let Some((workspace, root)) = flows.state.borrow().workspace.clone() else {
        return;
    };
    let listening = flows.state.borrow().listening;
    if listening != Some(workspace) {
        // What git does (a checkout, a pull, a stash) changes files too.
        flows.state.borrow_mut().listening = Some(workspace);
        let weak = window.downgrade();
        git::listen(workspace, move || {
            let Some(window) = weak.upgrade() else {
                return false;
            };
            if window.flows().state.borrow().listening != Some(workspace) {
                return false;
            }
            changed(&window, None);
            true
        });
    }
    let files = window
        .engine()
        .run(
            "workspace.find",
            json!({ "workspace": workspace, "query": "", "limit": 200_000 }),
        )
        .ok()
        .and_then(|answer| answer.get("matches").cloned());
    let mut folders: std::collections::BTreeSet<PathBuf> =
        [root.clone(), root.join(".drift")].into_iter().collect();
    for file in files
        .as_ref()
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let path = file.get("path").and_then(Value::as_str);
        if let Some(parent) = path.and_then(|path| Path::new(path).parent()) {
            let mut at = parent;
            // Each folder up to the root, so one made under them is seen.
            while !at.as_os_str().is_empty() && folders.insert(root.join(at)) {
                at = at.parent().unwrap_or(Path::new(""));
            }
        }
        if folders.len() > WATCHED {
            break;
        }
    }
    let mut monitors = Vec::new();
    for folder in folders.into_iter().take(WATCHED) {
        let Ok(monitor) = gio::File::for_path(&folder)
            .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        else {
            continue;
        };
        let weak = window.downgrade();
        monitor.connect_changed(move |_, file, _, _| {
            if let Some(window) = weak.upgrade() {
                changed(&window, file.path());
            }
        });
        monitors.push(monitor);
    }
    let old = std::mem::replace(&mut flows.state.borrow_mut().monitors, monitors);
    for monitor in old {
        monitor.cancel();
    }
}

/// Lets go of the watch: the window is going.
pub(super) fn unwatch(window_flows: &super::Flows) {
    let mut state = window_flows.state.borrow_mut();
    for monitor in state.monitors.drain(..) {
        monitor.cancel();
    }
    state.listening = None;
    if let Some(source) = state.refresh_timer.take() {
        source.remove();
    }
}

/// Something under the folder changed (at `path`, if it is known): a look
/// is made again a moment after the folder is left alone, and the rules
/// are checked again.
fn changed(window: &Window, path: Option<PathBuf>) {
    let flows = window.flows();
    let root = flows
        .state
        .borrow()
        .workspace
        .as_ref()
        .map(|(_, root)| root.clone());
    let Some(root) = root else {
        return;
    };
    if let Some(path) = &path {
        let inside = path.strip_prefix(&root).unwrap_or(path);
        // git's own files, and the file this writes beside the rules.
        if inside.starts_with(".git") || path.extension().is_some_and(|ext| ext == "drift-new") {
            return;
        }
    }
    if arch::requires(&rules_text(&root)) {
        book_check(window, Duration::from_millis(arch::QUIET_MS));
    }
    if flows.state.borrow().progress.is_none() {
        return;
    }
    flows.state.borrow_mut().refresh.changed(now_ms());
    schedule(window);
}

/// Sees that a look is made when the change that waits is due. While a
/// look is under way nothing is set: the end of that look sets it.
pub(super) fn schedule(window: &Window) {
    let flows = window.flows();
    if let Some(source) = flows.state.borrow_mut().refresh_timer.take() {
        source.remove();
    }
    let (due, looking) = {
        let state = flows.state.borrow();
        (state.refresh.due(), state.polling.is_some())
    };
    let Some(due) = due else {
        return;
    };
    if looking {
        return;
    }
    let wait = due.saturating_sub(now_ms()) + 10;
    let this = window.clone();
    let source = glib::timeout_add_local_once(Duration::from_millis(wait), move || {
        let flows = this.flows();
        flows.state.borrow_mut().refresh_timer = None;
        let looking = flows.state.borrow().polling.is_some();
        let take = flows.state.borrow_mut().refresh.take(now_ms(), looking);
        if !take {
            schedule(&this);
        } else if super::auto_look() {
            // The folder's list of files first: a new file is looked in.
            if let Some((workspace, _)) = flows.state.borrow().workspace.clone() {
                let _ = this
                    .engine()
                    .run("workspace.refresh", json!({ "workspace": workspace }));
            }
            look_again(&this);
        }
    });
    flows.state.borrow_mut().refresh_timer = Some(source);
    enable(window);
}
