//! Files that change under a window, as the Mac's
//! EditorWindowController+Loading.swift and its "Changes made by
//! something else": a large file read behind its tab, with a "Loading
//! N%" note until it is all there; open files that changed on disk, read
//! again when the window comes to the front (or asked about, if they
//! have unsaved changes), and after git wrote files (a pull, a checkout,
//! a stash popped); the search's results marked out of date; and a
//! worktree's window closing once its folder is gone.

use std::time::Duration;

use adw::prelude::*;
use gtk::glib;
use serde_json::{Value, json};

use super::{Doc, Window};
use drift_shell::markdown;
use drift_shell::status_line::{self, BETWEEN, LOADING};

/// How often a file being read is asked after, as on the Mac.
const LOAD_POLL: Duration = Duration::from_millis(50);

impl Window {
    /// The window's documents, each once, with no previews.
    fn own_docs(&self) -> Vec<Doc> {
        let mut docs: Vec<Doc> = self
            .inner
            .tabs
            .borrow()
            .order()
            .iter()
            .copied()
            .filter(|doc| !markdown::is_preview_number(*doc))
            .collect();
        docs.sort_unstable();
        docs.dedup();
        docs
    }

    /// Brings every view of `docs` up to date: their files were read
    /// again by the engine (Revert, a change on disk, a large file read
    /// whole), so what was known of their lines goes, and each view
    /// takes in where its carets and folds are now. Each feature with
    /// marks in one is told which it has now (`marks.changed`).
    pub(crate) fn documents_reloaded(&self, docs: &[Doc]) {
        self.take_in_reloaded(docs);
        for doc in docs {
            crate::control::reloaded(
                *doc,
                self.path_of(*doc)
                    .map(|path| path.to_string_lossy().into_owned()),
            );
        }
    }

    /// What `documents_reloaded` does to the window's own views of `docs`.
    fn take_in_reloaded(&self, docs: &[Doc]) {
        let editors: Vec<_> = self
            .inner
            .shown
            .borrow()
            .iter()
            .filter(|((_, shown), _)| docs.contains(shown))
            .map(|(_, shown)| shown.editor.clone())
            .collect();
        for editor in editors {
            editor.text_replaced();
        }
        for doc in docs {
            self.inner.asked_disk.borrow_mut().remove(doc);
        }
        self.update();
    }

    // MARK: Large files

    /// Looks for tabs whose files are still being read, says how far
    /// each has got, and starts asking after them. Called whenever a tab
    /// may have been added; it does nothing when none is loading.
    pub(super) fn watch_loading(&self) {
        let loading: Vec<Doc> = self
            .own_docs()
            .into_iter()
            .filter(|doc| {
                self.info(*doc)
                    .is_some_and(|info| info.get("loading").is_some_and(|l| !l.is_null()))
            })
            .collect();
        if loading.is_empty() {
            return;
        }
        self.inner.loading.borrow_mut().extend(loading);
        self.show_loading();
        if self.inner.load_polling.replace(true) {
            return;
        }
        let weak = self.downgrade();
        glib::timeout_add_local(LOAD_POLL, move || {
            let Some(this) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if this.poll_loading() {
                glib::ControlFlow::Continue
            } else {
                this.inner.load_polling.set(false);
                glib::ControlFlow::Break
            }
        });
    }

    /// Asks the engine how each file still being read is getting on. One
    /// that has been read is taken in whole: its views keep their carets
    /// and can be typed in. Whether any is still being read.
    pub(crate) fn poll_loading(&self) -> bool {
        let docs: Vec<Doc> = self.inner.loading.borrow().iter().copied().collect();
        let mut arrived = Vec::new();
        let mut failed = Vec::new();
        for doc in docs {
            let Ok(load) = self.engine().run("doc.loading", json!({ "doc": doc })) else {
                // Closed: nothing to wait for.
                self.inner.loading.borrow_mut().remove(&doc);
                continue;
            };
            // Read, or taken in already by another window on the same
            // document: either way the text is other than it was.
            if load.get("loading").and_then(Value::as_bool) != Some(true) {
                self.inner.loading.borrow_mut().remove(&doc);
                arrived.push(doc);
            }
            if let Some(why) = load.get("failed").and_then(Value::as_str) {
                let name = load
                    .pointer("/info/name")
                    .and_then(Value::as_str)
                    .unwrap_or("The file");
                failed.push(status_line::load_failed(name, why));
            }
        }
        self.show_loading();
        if !arrived.is_empty() {
            self.documents_reloaded(&arrived);
        }
        if let Some(failed) = failed.first() {
            self.say(failed);
        }
        !self.inner.loading.borrow().is_empty()
    }

    /// Draws how far each file being read has got as a thin bar along
    /// the top of every pane on it, and says it in the status line;
    /// clears both once none is.
    fn show_loading(&self) {
        let docs: Vec<Doc> = self.inner.loading.borrow().iter().copied().collect();
        let mut fractions = std::collections::HashMap::new();
        let notes: Vec<String> = docs
            .into_iter()
            .filter_map(|doc| {
                let info = self.info(doc)?;
                let fraction = status_line::loading_fraction(info.get("loading")?)?;
                fractions.insert(doc, fraction);
                let name = info.get("name").and_then(Value::as_str).unwrap_or("file");
                Some(status_line::loading_note(name, fraction))
            })
            .collect();
        for ((_, doc), shown) in self.inner.shown.borrow().iter() {
            shown.editor.set_load_progress(fractions.get(doc).copied());
        }
        if !notes.is_empty() {
            self.say(&notes.join(BETWEEN));
        } else if self.said().starts_with(LOADING) {
            self.say("");
        }
    }

    // MARK: Changes made by something else

    /// One of the window's repositories changed by something outside
    /// drift: git is asked again how it stands, for the tree, the changes
    /// panel, and each file's marks. The Mac's watcher's `refreshGit`.
    pub(super) fn repository_changed(&self) {
        if let Some(sidebar) = self.inner.sidebar.borrow().clone() {
            sidebar.refresh_git();
        }
        if let Some(changes) = self.changes_panel() {
            changes.refresh();
        }
        crate::gitmarks::track_all(self);
    }

    /// The window came to the front: what was done to its files and its
    /// repository while it was away (in a terminal, as like as not) is
    /// taken in.
    pub(super) fn became_active(&self) {
        if self.closes_if_worktree_is_gone() {
            return;
        }
        if let Some(sidebar) = self.inner.sidebar.borrow().clone() {
            sidebar.refresh_git();
        }
        if let Some(changes) = self.changes_panel() {
            changes.refresh();
        }
        if let Some(search) = self.inner.search.borrow().clone() {
            search.check_stale();
        }
        // Nothing of ours to lose: just show what is on disk now.
        self.reload_changed_files();
        // The file in front, changed under unsaved changes, is asked
        // about once.
        let Some(tab) = self.inner.tabs.borrow().current() else {
            return;
        };
        let doc = self.document_of(tab);
        let Some(info) = self.info(doc) else {
            return;
        };
        if info.get("disk").and_then(Value::as_str) != Some("changed")
            || info.get("dirty").and_then(Value::as_bool) != Some(true)
            || !self.inner.asked_disk.borrow_mut().insert(doc)
        {
            return;
        }
        let name = info.get("name").and_then(Value::as_str).unwrap_or("file");
        let alert = adw::AlertDialog::new(
            Some(&format!("\"{name}\" changed on disk.")),
            Some("You also have unsaved changes here. Reloading discards them."),
        );
        alert.add_responses(&[("keep", "Keep My Changes"), ("reload", "Reload")]);
        alert.set_response_appearance("reload", adw::ResponseAppearance::Destructive);
        alert.set_default_response(Some("keep"));
        alert.set_close_response("keep");
        let this = self.clone();
        alert.connect_response(None, move |_, response| {
            if response == "reload" {
                this.revert_now(doc);
            }
        });
        alert.present(Some(&self.window));
    }

    /// Reads again every open file that has changed on disk and has
    /// nothing unsaved in it: on coming to the front, and after git
    /// wrote files (a discard, a branch switched to, a pull).
    pub(crate) fn reload_changed_files(&self) {
        let mut reloaded = Vec::new();
        for doc in self.own_docs() {
            let Some(info) = self.info(doc) else {
                continue;
            };
            let changed = info.get("disk").and_then(Value::as_str) == Some("changed");
            let dirty = info.get("dirty").and_then(Value::as_bool) == Some(true);
            if changed
                && !dirty
                && self
                    .engine()
                    .run("doc.reload", json!({ "doc": doc }))
                    .is_ok()
            {
                reloaded.push(doc);
            }
        }
        if !reloaded.is_empty() {
            self.documents_reloaded(&reloaded);
        }
    }

    /// Closes the window if the worktree its folder is in has been
    /// removed: there is one window to a worktree, and this one's is
    /// gone. Not if anything open in it has unsaved text, which would be
    /// lost: it stays, and says so, until that has been saved somewhere
    /// else. Whether its worktree is gone.
    fn closes_if_worktree_is_gone(&self) -> bool {
        if self.git_folders().len() != 1 {
            return false;
        }
        let Some(root) = self.folder() else {
            return false;
        };
        if self.inner.worktree.borrow().as_ref() != Some(&root) || root.exists() {
            return false;
        }
        let unsaved = self.own_docs().into_iter().any(|doc| self.dirty(doc));
        if unsaved {
            self.say("This worktree's folder is gone: save what is open somewhere else");
        } else {
            self.window.close();
        }
        true
    }
}

/// Something other than typing changed the text of `docs` (a Replace in
/// Files or its undo, a language server's edit across files, a format):
/// every window's views of them take it in, as the Mac's
/// `documentsWereReloaded`, and each feature with marks in one is told
/// once which it has now (`marks.changed`).
pub(crate) fn documents_changed(docs: &[Doc]) {
    if docs.is_empty() {
        return;
    }
    let mut paths = std::collections::BTreeMap::new();
    for window in super::all() {
        let own: Vec<Doc> = window
            .own_docs()
            .into_iter()
            .filter(|doc| docs.contains(doc))
            .collect();
        if own.is_empty() {
            continue;
        }
        window.take_in_reloaded(&own);
        for doc in own {
            paths.entry(doc).or_insert_with(|| window.path_of(doc));
        }
    }
    for (doc, path) in paths {
        crate::control::reloaded(doc, path.map(|path| path.to_string_lossy().into_owned()));
    }
}
