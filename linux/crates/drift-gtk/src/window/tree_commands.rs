//! What the tree does to the folder's files (`tree.*` in docs/keys.md):
//! a new file, a new folder, a new name, a copy, the Trash, and showing
//! them in the file manager; and the window's own small commands (Revert
//! to Saved, Open Recent, Minimize, Zoom). The tree says what is
//! selected (`Sidebar`), `drift_shell::tree_files` checks what is asked
//! and does it on disk, and this is what the window does around that, as
//! the Mac's EditorWindowController+TreeFiles.swift: asks before
//! anything goes to the Trash or is written over, keeps the documents
//! that were open on what moved, and shows the tree as it is now.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};

use super::{Doc, Window};
use drift_shell::commands;
use drift_shell::tree::Kind;
use drift_shell::tree_files::{self, Change, Problem, TreeFiles};

/// The commands that need the window to be on a folder.
pub(super) const ON_FOLDER: &[&str] = &[
    "tree.new-file",
    "tree.new-folder",
    "tree.rename",
    "tree.duplicate",
    "tree.trash",
    "tree.reveal",
    "file.remove-folder",
    "file.close-folder",
];

impl Window {
    /// The tree's commands and the window's small ones, each an action
    /// named after its command.
    pub(super) fn add_tree_actions(&self) {
        let add = |command: &str, run: fn(&Self)| {
            let action = gio::SimpleAction::new(&commands::action_name(command), None);
            let this = self.clone();
            action.connect_activate(move |_, _| run(&this));
            self.window.add_action(&action);
        };
        add("tree.new_file", |this| this.tree_new(Kind::File));
        add("tree.new_folder", |this| this.tree_new(Kind::Folder));
        add("tree.rename", Self::tree_rename);
        add("tree.duplicate", Self::tree_duplicate);
        add("tree.trash", Self::tree_trash);
        add("tree.reveal", Self::tree_reveal);
        add("file.revert", Self::revert);
        add("file.open_recent", crate::recents::picker);
        add("file.settings", |this| {
            let _ = WidgetExt::activate_action(&this.window, "app.app.settings", None);
        });
        add("window.minimize", |this| this.window.minimize());
        add("window.zoom", |this| {
            if this.window.is_maximized() {
                this.window.unmaximize();
            } else {
                this.window.maximize();
            }
        });
    }

    /// Turns the commands that need a folder on or off.
    pub(super) fn enable_folder_actions(&self) {
        let on_folder = self.inner.sidebar.borrow().is_some();
        for name in ON_FOLDER {
            if let Some(action) = self
                .window
                .lookup_action(name)
                .and_downcast::<gio::SimpleAction>()
            {
                action.set_enabled(on_folder);
            }
        }
    }

    // MARK: Where

    /// The files of the window's folder at place `folder`.
    fn tree_files(&self, folder: usize) -> Option<TreeFiles> {
        let sidebar = self.inner.sidebar.borrow().clone()?;
        let (_, root, _) = sidebar.folders().get(folder)?.clone();
        Some(TreeFiles::new(&root, Box::new(trash)))
    }

    /// Which folder the row at `tree_path` is of and its path there; the
    /// top, below the rows of a tree of several, is the first folder's.
    fn tree_spot(&self, tree_path: &str) -> Option<(usize, String)> {
        let sidebar = self.inner.sidebar.borrow().clone()?;
        if tree_path.is_empty() && sidebar.spot("").is_none() {
            return Some((0, String::new()));
        }
        sidebar.spot(tree_path)
    }

    /// Says that something could not be done, and why.
    pub(super) fn tell(&self, heading: &str, body: &str) {
        let alert = adw::AlertDialog::new(Some(heading), Some(body));
        alert.add_response("ok", "OK");
        alert.present(Some(&self.window));
    }

    /// Brings the tree into view.
    fn show_tree(&self) {
        self.inner.split.set_show_sidebar(true);
        self.inner.side.show(crate::side::Page::Files);
    }

    // MARK: New

    /// New File in Folder, New Folder: an empty one beside what is
    /// selected in the tree (in the folder itself with nothing selected),
    /// its name then asked for. A file named opens.
    fn tree_new(&self, kind: Kind) {
        let Some(sidebar) = self.inner.sidebar.borrow().clone() else {
            return;
        };
        let Some((folder, relative)) = self.tree_spot(&sidebar.folder_for_new()) else {
            return;
        };
        let Some(files) = self.tree_files(folder) else {
            return;
        };
        let (made, what) = match kind {
            Kind::File => (files.new_file(&relative, None), "make a file"),
            Kind::Folder => (files.new_folder(&relative, None), "make a folder"),
        };
        match made {
            Ok(path) => {
                self.show_tree();
                sidebar.reload();
                let in_tree = sidebar.tree_path(folder, &path);
                sidebar.reveal(&in_tree);
                self.ask_name(&in_tree, kind, true);
            }
            Err(problem) => self.tell(&format!("drift could not {what}."), &problem.message()),
        }
    }

    // MARK: Rename

    /// Rename File...: asks for another name for what is selected in the
    /// tree.
    fn tree_rename(&self) {
        let Some(sidebar) = self.inner.sidebar.borrow().clone() else {
            return;
        };
        let selected = sidebar.selected();
        let [entry] = selected.as_slice() else {
            self.window.error_bell();
            return;
        };
        if sidebar.is_top_row(&entry.path) {
            self.window.error_bell();
            return;
        }
        self.show_tree();
        self.ask_name(&entry.path, entry.kind, false);
    }

    /// Asks for the name of the row at `tree_path`: a new one's (`new`)
    /// or another for it. The stem is selected, to type over.
    fn ask_name(&self, tree_path: &str, kind: Kind, new: bool) {
        let name = tree_files::name_of(tree_path).to_owned();
        let heading = match (new, kind) {
            (true, Kind::File) => "Name the new file".to_owned(),
            (true, Kind::Folder) => "Name the new folder".to_owned(),
            (false, _) => format!("Rename \"{name}\""),
        };
        let alert = adw::AlertDialog::new(Some(&heading), None);
        let field = gtk::Entry::new();
        field.set_text(&name);
        field.set_activates_default(true);
        alert.set_extra_child(Some(&field));
        alert.add_responses(&[("cancel", "Cancel"), ("rename", "Rename")]);
        alert.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
        alert.set_default_response(Some("rename"));
        alert.set_close_response("cancel");
        let stem = match name.rfind('.') {
            Some(dot) if dot > 0 && kind == Kind::File => name[..dot].chars().count(),
            _ => name.chars().count(),
        };
        // Once the field has the keyboard, which selects all of it.
        let focus = gtk::EventControllerFocus::new();
        let selecting = field.clone();
        focus.connect_enter(move |_| {
            let field = selecting.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(30), move || {
                field.select_region(0, i32::try_from(stem).unwrap_or(-1));
            });
        });
        field.add_controller(focus);
        let this = self.clone();
        let tree_path = tree_path.to_owned();
        let named = field.clone();
        alert.connect_response(None, move |_, response| {
            if response == "rename" {
                this.rename(&tree_path, &named.text(), kind, new);
            }
        });
        alert.present(Some(&self.window));
        glib::idle_add_local_once(move || {
            field.grab_focus();
        });
    }

    /// Gives the row at `tree_path` the name `name`. A file only just
    /// made (`new`) then opens, whether or not the name was changed.
    fn rename(&self, tree_path: &str, name: &str, kind: Kind, new: bool) {
        let Some((folder, relative)) = self.tree_spot(tree_path) else {
            return;
        };
        let Some(files) = self.tree_files(folder) else {
            return;
        };
        let old = tree_files::name_of(&relative).to_owned();
        let what = format!("drift could not rename \"{old}\".");
        let destination = files.whole(&tree_files::path_in(tree_files::folder_of(&relative), name));
        let again = relative.clone();
        let finish = {
            let this = self.clone();
            let name = name.to_owned();
            let files_root = files.root().to_path_buf();
            move |change: Option<Change>| {
                if let Some(change) = &change {
                    this.files_moved(folder, change);
                }
                let path = change
                    .as_ref()
                    .map_or(relative.clone(), |change| change.to.clone());
                if new && kind == Kind::File && (change.is_some() || name == old) {
                    this.open_file(&files_root.join(path));
                }
            }
        };
        match files.rename(&again, name, false) {
            Ok(change) => finish(change),
            Err(Problem::Exists(_)) => {
                let in_the_way = self.tabs_under(&destination);
                if let Some(unsaved) = in_the_way.iter().find(|doc| self.dirty(**doc)) {
                    let title = self.title_of(*unsaved);
                    self.tell(
                        &what,
                        &format!(
                            "\"{title}\" is open there with unsaved changes. Save it or close it first."
                        ),
                    );
                    return;
                }
                let this = self.clone();
                let name = name.to_owned();
                let again = again.clone();
                self.ask_to_replace(&name.clone(), move || {
                    // What is replaced is no longer what its tabs show.
                    this.close_without_asking(&in_the_way);
                    match files.rename(&again, &name, true) {
                        Ok(change) => finish(change),
                        Err(problem) => this.tell(&what, &problem.message()),
                    }
                });
            }
            Err(problem) => self.tell(&what, &problem.message()),
        }
    }

    /// Asks whether something of this name, already there, is to be
    /// replaced, and runs `replace` on a yes.
    fn ask_to_replace(&self, name: &str, replace: impl Fn() + 'static) {
        let alert = adw::AlertDialog::new(
            Some(&format!(
                "There is already something named \"{name}\" there. Replace it?"
            )),
            Some("What is there now goes to the Trash, from where it can be put back."),
        );
        alert.add_responses(&[("cancel", "Cancel"), ("replace", "Replace")]);
        alert.set_response_appearance("replace", adw::ResponseAppearance::Destructive);
        alert.set_close_response("cancel");
        alert.connect_response(None, move |_, response| {
            if response == "replace" {
                replace();
            }
        });
        alert.present(Some(&self.window));
    }

    /// What was at `change.from` in the folder at place `folder` is at
    /// `change.to`: the documents open on it follow, with what was typed
    /// in them, in this window and the others, and the tree shows it
    /// where it is.
    fn files_moved(&self, folder: usize, change: &Change) {
        let Some(files) = self.tree_files(folder) else {
            return;
        };
        let (from, to) = (files.whole(&change.from), files.whole(&change.to));
        let followed = self
            .engine()
            .run(
                "doc.moved",
                json!({ "from": from.to_string_lossy(), "to": to.to_string_lossy() }),
            )
            .ok()
            .and_then(|answer| answer.get("documents").and_then(Value::as_array).cloned())
            .unwrap_or_default();
        if let Some(sidebar) = self.inner.sidebar.borrow().clone() {
            sidebar.reload();
            sidebar.reveal(&sidebar.tree_path(folder, &change.to));
        }
        self.update();
        if !followed.is_empty() {
            // Other windows' tabs on them say where they are now.
            let _ = WidgetExt::activate_action(&self.window, "app.documents-moved", None);
        }
    }

    // MARK: Duplicate

    /// Duplicate: copies each of what is selected beside itself, as
    /// `name copy`, and selects the copies. A copy is of the file as it
    /// is on disk, and is not opened.
    fn tree_duplicate(&self) {
        let Some(sidebar) = self.inner.sidebar.borrow().clone() else {
            return;
        };
        let paths: Vec<String> = sidebar
            .selected()
            .into_iter()
            .map(|entry| entry.path)
            .collect();
        let mut copies = Vec::new();
        for path in tree_files::outermost(&paths) {
            let Some((folder, relative)) = sidebar.spot(&path) else {
                continue;
            };
            if relative.is_empty() {
                continue;
            }
            let Some(files) = self.tree_files(folder) else {
                continue;
            };
            match files.duplicate(&relative) {
                Ok(copy) => copies.push(sidebar.tree_path(folder, &copy)),
                Err(problem) => self.tell(
                    &format!(
                        "drift could not duplicate \"{}\".",
                        tree_files::name_of(&relative)
                    ),
                    &problem.message(),
                ),
            }
        }
        if copies.is_empty() {
            return;
        }
        sidebar.reload();
        sidebar.select(&copies);
    }

    // MARK: The Trash

    /// Move to Trash: asks once, and on a yes moves everything selected
    /// to the Trash. Documents open on it close, but those with changes
    /// that are not saved, which stay open with their text.
    fn tree_trash(&self) {
        let Some(sidebar) = self.inner.sidebar.borrow().clone() else {
            return;
        };
        let selected = sidebar.selected();
        let paths: Vec<String> = selected.iter().map(|entry| entry.path.clone()).collect();
        let outer = tree_files::outermost(&paths);
        let going: Vec<_> = selected
            .into_iter()
            .filter(|entry| outer.contains(&entry.path))
            .collect();
        let Some(first) = going.first() else {
            self.window.error_bell();
            return;
        };
        let mut open: Vec<Doc> = Vec::new();
        for entry in &going {
            if let Some(whole) = sidebar.whole(&entry.path) {
                for doc in self.tabs_under(&whole) {
                    if !open.contains(&doc) {
                        open.push(doc);
                    }
                }
            }
        }
        let unsaved = open.iter().filter(|doc| self.dirty(**doc)).count();
        let (heading, body) = tree_files::trash_question(
            &first.name,
            going.iter().any(|entry| entry.kind == Kind::Folder),
            unsaved,
            going.len(),
        );
        let alert = adw::AlertDialog::new(Some(&heading), Some(&body));
        alert.add_responses(&[("cancel", "Cancel"), ("trash", "Move to Trash")]);
        alert.set_response_appearance("trash", adw::ResponseAppearance::Destructive);
        alert.set_close_response("cancel");
        let this = self.clone();
        alert.connect_response(None, move |_, response| {
            if response != "trash" {
                return;
            }
            let mut gone: Vec<Doc> = Vec::new();
            for entry in &going {
                let Some((folder, relative)) = sidebar.spot(&entry.path) else {
                    continue;
                };
                if relative.is_empty() {
                    // A folder of the window's own is taken out of the
                    // window, not thrown away from here.
                    this.tell(
                        &format!("drift did not move \"{}\" to the Trash.", entry.name),
                        "It is a folder of this window. Remove Folder from Window takes it out of the window.",
                    );
                    continue;
                }
                let Some(files) = this.tree_files(folder) else {
                    continue;
                };
                let on_it = this.tabs_under(&files.whole(&relative));
                match files.move_to_trash(&relative) {
                    Ok(()) => gone.extend(on_it),
                    Err(problem) => this.tell(
                        &format!("drift could not move \"{}\" to the Trash.", entry.name),
                        &problem.message(),
                    ),
                }
            }
            let clean: Vec<Doc> = gone.into_iter().filter(|doc| !this.dirty(*doc)).collect();
            this.close_without_asking(&clean);
            sidebar.reload();
        });
        alert.present(Some(&self.window));
    }

    /// The documents of this window open on `whole` or on something in
    /// it.
    fn tabs_under(&self, whole: &Path) -> Vec<Doc> {
        self.documents()
            .into_iter()
            .filter(|(_, path)| path.as_deref().is_some_and(|path| path.starts_with(whole)))
            .map(|(doc, _)| doc)
            .collect()
    }

    /// What a tab of `doc` is called.
    fn title_of(&self, doc: Doc) -> String {
        self.info(doc)
            .and_then(|info| info.get("name").and_then(Value::as_str).map(str::to_owned))
            .unwrap_or_else(|| "Untitled".to_owned())
    }

    /// Closes the tabs of `docs`, none of which has anything unsaved,
    /// leaving the window open: on an empty document if they were all it
    /// had.
    fn close_without_asking(&self, docs: &[Doc]) {
        if docs.is_empty() {
            return;
        }
        let all = self
            .documents()
            .iter()
            .all(|(doc, _)| docs.contains(doc) || super::markdown::is_preview_number(*doc));
        if all {
            self.new_tab();
        }
        for doc in docs {
            let holders = self.inner.tabs.borrow().holders(*doc);
            for pane in holders {
                self.close_tab_now(pane, *doc);
            }
        }
    }

    // MARK: Reveal

    /// Reveal in Finder: shows what is selected in the tree in the file
    /// manager, or with nothing selected the folders themselves.
    fn tree_reveal(&self) {
        let Some(sidebar) = self.inner.sidebar.borrow().clone() else {
            return;
        };
        let mut paths: Vec<PathBuf> = sidebar
            .selected()
            .iter()
            .filter_map(|entry| sidebar.whole(&entry.path))
            .collect();
        if paths.is_empty() {
            paths = sidebar
                .folders()
                .into_iter()
                .map(|(_, root, _)| root)
                .take(1)
                .collect();
        }
        reveal_in_file_manager(&paths);
    }

    // MARK: Revert

    /// Revert to Saved: reads the file again in place of the text,
    /// asking first when that loses changes.
    fn revert(&self) {
        let Some(tab) = self.inner.tabs.borrow().current() else {
            return;
        };
        let doc = self.document_of(tab);
        if self.path_of(doc).is_none() {
            self.window.error_bell();
            return;
        }
        if !self.dirty(doc) {
            self.revert_now(doc);
            return;
        }
        let alert = adw::AlertDialog::new(
            Some(&format!(
                "Revert \"{}\" to the saved version?",
                self.title_of(doc)
            )),
            Some("The changes you have not saved are lost."),
        );
        alert.add_responses(&[("cancel", "Cancel"), ("revert", "Revert")]);
        alert.set_response_appearance("revert", adw::ResponseAppearance::Destructive);
        alert.set_close_response("cancel");
        let this = self.clone();
        alert.connect_response(None, move |_, response| {
            if response == "revert" {
                this.revert_now(doc);
            }
        });
        alert.present(Some(&self.window));
    }

    fn revert_now(&self, doc: Doc) {
        if let Err(failure) = self.engine().run("doc.reload", json!({ "doc": doc })) {
            self.tell(
                &format!("drift could not reload \"{}\".", self.title_of(doc)),
                &failure.message,
            );
            return;
        }
        // Every view of it takes in where its carets are now.
        let editors: Vec<_> = self
            .inner
            .shown
            .borrow()
            .iter()
            .filter(|((_, shown), _)| *shown == doc)
            .map(|(_, shown)| shown.editor.clone())
            .collect();
        for editor in editors {
            let _ = editor.command("view.state", json!({}));
        }
        self.update();
        crate::control::reloaded(
            doc,
            self.path_of(doc)
                .map(|path| path.to_string_lossy().into_owned()),
        );
    }
}

/// Moves what is at `path` to the Trash, through GIO.
fn trash(path: &Path) -> Result<(), String> {
    gio::File::for_path(path)
        .trash(None::<&gio::Cancellable>)
        .map_err(|error| error.to_string())
}

/// Shows `paths` in the file manager (`org.freedesktop.FileManager1`'s
/// ShowItems); where none answers, opens the folder the first is in.
pub fn reveal_in_file_manager(paths: &[PathBuf]) {
    let Some(first) = paths.first() else { return };
    let uris: Vec<String> = paths
        .iter()
        .map(|path| gio::File::for_path(path).uri().to_string())
        .collect();
    let folder = first.parent().unwrap_or(first).to_path_buf();
    let fall_back = Rc::new(move || {
        let uri = gio::File::for_path(&folder).uri();
        if let Err(error) =
            gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>)
        {
            crate::log::problem("the file manager could not be opened", &error.to_string());
        }
    });
    gio::bus_get(
        gio::BusType::Session,
        None::<&gio::Cancellable>,
        move |bus| {
            let Ok(bus) = bus else {
                fall_back();
                return;
            };
            let again = Rc::clone(&fall_back);
            bus.call(
                Some("org.freedesktop.FileManager1"),
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1",
                "ShowItems",
                Some(&(uris, "").to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                3000,
                None::<&gio::Cancellable>,
                move |answer| {
                    if answer.is_err() {
                        again();
                    }
                },
            );
        },
    );
}
