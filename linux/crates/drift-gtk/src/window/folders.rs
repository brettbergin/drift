//! Several folders in one window, as the Mac's
//! EditorWindowController+Folders.swift: Add Folder to Window, Remove
//! Folder from Window, Close Folder, the tree's top rows and their order.
//!
//! A window on one folder is as it always was. With two or more, the tree
//! has a top row for each (`Sidebar`), the file finder and Find in Files
//! look through them all, the changes panel has a section for each
//! repository, and what works on one folder (git's commands, Flow) works
//! on the folder in front: the one the file in front is in, or the first.
//!
//! What session restore reads and sets of a window is here too:
//! [`Window::folders`], [`Window::sidebar_width`] and
//! [`Window::expanded_folders`], each with its setter, and
//! [`Window::bring_back_folders`].

use std::path::{Path, PathBuf};

use adw::prelude::*;
use gtk::gio;

use super::Window;
use crate::changes::{Asked, ChangesPanel};
use crate::side::Page;
use drift_shell::session;
use drift_shell::window_folders::{self, Placement};

impl Window {
    // MARK: What session restore reads and sets

    /// The window's folders, by their whole paths, in the order of the
    /// tree's top rows. Empty for a window on no folder.
    pub fn folders(&self) -> Vec<PathBuf> {
        self.inner
            .sidebar
            .borrow()
            .as_ref()
            .map(|sidebar| {
                sidebar
                    .folders()
                    .into_iter()
                    .map(|(_, root, _)| root)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// How wide the tree is down the side, in pixels: the width it
    /// shows at, whether it is showing now or not. Each other page has a
    /// width of its own (`side_split`).
    pub fn sidebar_width(&self) -> i32 {
        self.inner.split.width_of(crate::side::Page::Files.name())
    }

    /// Sets how wide the tree is down the side, in pixels (no narrower
    /// than it can be laid out); it shows at that width from now on.
    pub fn set_sidebar_width(&self, width: i32) {
        self.inner
            .split
            .set_width_of(crate::side::Page::Files.name(), width);
    }

    /// What is open in the tree: for each of [`Window::folders`], in the
    /// same order, the paths from that folder (with `/` between names) of
    /// the folders open in its tree, the empty path standing for its top
    /// row being open (always so in a window of one folder). Empty for a
    /// window on no folder.
    pub fn expanded_folders(&self) -> Vec<Vec<String>> {
        self.inner
            .sidebar
            .borrow()
            .as_ref()
            .map(crate::sidebar::Sidebar::open_by_folder)
            .unwrap_or_default()
    }

    /// Opens the folders in the tree that `open` names, as
    /// [`Window::expanded_folders`] gives them, and closes the others.
    /// Paths that are no folder's are passed over.
    pub fn set_expanded_folders(&self, open: &[Vec<String>]) {
        if let Some(sidebar) = self.inner.sidebar.borrow().as_ref() {
            sidebar.set_open_by_folder(open);
        }
    }

    /// Puts the window on `folders` as a session kept them: the first
    /// opened as Open Folder opens one, the others added below it in
    /// order (quietly: one that cannot be opened is left out), then what
    /// was open in each one's tree opened again. `icons` is the folder of
    /// the tree's pictures.
    pub(crate) fn bring_back_folders(&self, folders: &[session::Folder], icons: &Path) {
        let Some((first, rest)) = folders.split_first() else {
            return;
        };
        self.open_folder(Path::new(&first.path), icons);
        let Some(sidebar) = self.inner.sidebar.borrow().clone() else {
            return;
        };
        let mut open = vec![first.open.clone()];
        for folder in rest {
            match sidebar.add(Path::new(&folder.path)) {
                Ok(_) => open.push(folder.open.clone()),
                Err(message) => crate::log::problem("a folder could not be opened", &message),
            }
        }
        if open.len() > 1 {
            self.folders_changed();
        }
        self.set_expanded_folders(&open);
    }

    // MARK: Add Folder to Window

    /// Asks for a folder and adds it to this window.
    pub(super) fn choose_folder_to_add(&self) {
        let dialog = gtk::FileDialog::new();
        dialog.set_title("Add Folder to Window");
        dialog.set_accept_label(Some("Add"));
        let this = self.clone();
        dialog.select_folder(
            Some(&self.window),
            None::<&gio::Cancellable>,
            move |chosen| {
                if let Some(path) = chosen.ok().and_then(|folder| folder.path()) {
                    this.add_folder(&path);
                }
            },
        );
    }

    /// Adds the folder at `path` below the others. A folder the window
    /// has, or one inside one it has, is shown and selected in the tree
    /// instead; one that holds a folder the window has is not added, and
    /// drift says why. A window on no folder goes onto it, as with Open
    /// Folder. Whether the folder is in the window now.
    pub fn add_folder(&self, path: &Path) -> bool {
        let Some(sidebar) = self.inner.sidebar.borrow().clone() else {
            self.open_folder(path, &crate::sidebar::icon_folder());
            return self.inner.sidebar.borrow().is_some();
        };
        // As the engine names a folder: with no links on the way.
        let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let name = real
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        match window_folders::placement(&real, &self.folders()) {
            Placement::Already(index) => {
                self.show_row(&sidebar.tree_path(index, ""));
                return true;
            }
            Placement::Inside(index, relative) => {
                self.show_row(&sidebar.tree_path(index, &relative));
                return true;
            }
            Placement::Holds(_) => {
                self.tell(
                    &format!("drift did not add the folder \"{name}\"."),
                    "It holds a folder this window has already. Remove that one from the window first, then add this one.",
                );
                return false;
            }
            Placement::New => {}
        }
        match sidebar.add(&real) {
            Ok(index) => {
                crate::recents::note(&real);
                self.folders_changed();
                self.show_row(&sidebar.tree_path(index, ""));
                true
            }
            Err(message) => {
                self.tell(
                    &format!("drift could not open the folder \"{name}\"."),
                    &message,
                );
                false
            }
        }
    }

    /// Shows the tree, with the row at `tree_path` selected in it.
    fn show_row(&self, tree_path: &str) {
        self.inner.split.set_show_sidebar(true);
        self.inner.side.show(Page::Files);
        if let Some(sidebar) = self.inner.sidebar.borrow().as_ref() {
            sidebar.reveal(tree_path);
        }
    }

    // MARK: Remove Folder from Window, Close Folder

    /// Remove Folder from Window: the folder whose top row is selected,
    /// the window's only one, or one chosen from a list of them. Its
    /// files' tabs stay open. The last is Close Folder.
    pub(super) fn remove_folder_chosen(&self) {
        let Some(sidebar) = self.inner.sidebar.borrow().clone() else {
            return;
        };
        let selected = sidebar.selected();
        if let [entry] = selected.as_slice()
            && sidebar.is_top_row(&entry.path)
            && let Some((index, _)) = window_folders::split(&entry.path)
        {
            self.remove_folder(index);
            return;
        }
        let roots = self.folders();
        if roots.len() < 2 {
            self.close_folder();
            return;
        }
        let labels: Vec<String> = window_folders::labels(&roots)
            .iter()
            .map(window_folders::Label::text)
            .collect();
        let alert = adw::AlertDialog::new(
            Some("Remove which folder from this window?"),
            Some("Its files' tabs stay open."),
        );
        let names: Vec<&str> = labels.iter().map(String::as_str).collect();
        let list = gtk::DropDown::from_strings(&names);
        alert.set_extra_child(Some(&list));
        alert.add_responses(&[("cancel", "Cancel"), ("remove", "Remove")]);
        alert.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
        alert.set_close_response("cancel");
        let this = self.clone();
        alert.connect_response(None, move |_, response| {
            if response == "remove" {
                this.remove_folder(list.selected() as usize);
            }
        });
        alert.present(Some(&self.window));
    }

    /// Takes the folder at place `index` out of this window. The last
    /// folder goes as Close Folder closes it.
    pub fn remove_folder(&self, index: usize) {
        let Some(sidebar) = self.inner.sidebar.borrow().clone() else {
            return;
        };
        let count = sidebar.folders().len();
        if index >= count {
            return;
        }
        if count == 1 {
            self.close_folder();
            return;
        }
        // A task running in it is asked about first, as on the Mac.
        let root = sidebar
            .folders()
            .get(index)
            .map(|(_, root, _)| root.clone());
        if root.is_some_and(|root| self.inner.task_panel.runs_in(&root)) {
            self.ask_to_stop_tasks(move |this| {
                if let Some(sidebar) = this.inner.sidebar.borrow().clone()
                    && index < sidebar.folders().len()
                {
                    sidebar.remove(index);
                }
                this.folders_changed();
            });
            return;
        }
        sidebar.remove(index);
        self.folders_changed();
    }

    /// Puts the folder at place `from` at place `to`, as dragging its top
    /// row does.
    pub fn move_folder(&self, from: usize, to: usize) {
        let Some(sidebar) = self.inner.sidebar.borrow().clone() else {
            return;
        };
        sidebar.move_folder(from, to);
        self.folders_changed();
    }

    /// Close Folder: the window lets go of its folders and stays open
    /// with its tabs, unsaved text and all; the tree and the panels in
    /// its place go, and the folders' search, git and flows with them.
    /// A task running is asked about first, and stopped if it is to go.
    pub fn close_folder(&self) {
        if self.inner.sidebar.borrow().is_some() && self.inner.task_panel.running().is_some() {
            self.ask_to_stop_tasks(Self::close_folder_now);
            return;
        }
        self.close_folder_now();
    }

    /// Asks whether the tasks running in this window are to stop for its
    /// folder to go (the Mac's `askToStopTasks`); if so they are stopped,
    /// then `then` runs.
    pub(super) fn ask_to_stop_tasks(&self, then: impl Fn(&Self) + 'static) {
        let alert = adw::AlertDialog::new(
            Some("Stop the tasks running in this window?"),
            Some("Closing the folder stops them."),
        );
        alert.add_response("cancel", "Cancel");
        alert.add_response("stop", "Stop Tasks");
        alert.set_response_appearance("stop", adw::ResponseAppearance::Destructive);
        alert.set_default_response(Some("cancel"));
        alert.set_close_response("cancel");
        let this = self.clone();
        alert.connect_response(None, move |_, response| {
            if response == "stop" {
                this.inner.task_panel.stop();
                then(&this);
            }
        });
        alert.present(Some(&self.window));
    }

    fn close_folder_now(&self) {
        let Some(sidebar) = self.inner.sidebar.take() else {
            return;
        };
        if let Some(search) = self.inner.search.take() {
            search.close();
        }
        self.inner.chat.discard();
        self.inner.changes.replace(None);
        self.inner.outline.replace(None);
        self.inner.flows.close(&self.engine());
        // A feature's panel is shown on a folder or not.
        for page in Page::ALL.into_iter().filter(|page| *page != Page::Feature) {
            self.inner.side.remove(page);
        }
        sidebar.close();
        self.inner.folder.replace(None);
        self.inner.split.set_show_sidebar(false);
        self.inner.sidebar_button.set_visible(false);
        self.update();
        crate::session::book();
    }

    // MARK: Keeping up

    /// The folders changed (one added, one taken out, a new order): the
    /// search covers them all, the changes panel lists the repositories
    /// of them all, and what works on one folder follows the folder in
    /// front. What Flow found goes only with the folder it looked through.
    pub(super) fn folders_changed(&self) {
        if self.inner.sidebar.borrow().is_none() {
            return;
        }
        if let Some(search) = self.inner.search.borrow().as_ref() {
            search.set_folders(self.search_folders());
        }
        let folders = self.git_folders();
        let flowed = self.inner.flows.folder();
        if flowed.is_some_and(|flowed| !folders.iter().any(|(each, _)| *each == flowed)) {
            self.inner.flows.close(&self.engine());
            self.inner.side.remove(Page::Flows);
        }
        if let Some(changes) = self.inner.changes.borrow().as_ref() {
            changes.set_folders(folders);
        }
        // Reordering changes the selected row even if the owner stays the same.
        self.note_folder_in_front();
        if let Some((id, _)) = self.workspace_opened()
            && let Some(index) = self
                .git_folders()
                .iter()
                .position(|(owner, _)| *owner == id)
            && let Some(changes) = self.inner.changes.borrow().as_ref()
        {
            changes.set_front(index);
        }
        self.update();
        crate::session::book();
    }

    /// The window's folders, each by the engine's number and its path, in
    /// order: what git is asked about.
    pub(crate) fn git_folders(&self) -> Vec<(u64, PathBuf)> {
        self.inner
            .sidebar
            .borrow()
            .as_ref()
            .map(|sidebar| {
                sidebar
                    .folders()
                    .into_iter()
                    .map(|(workspace, root, _)| (workspace, root))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Takes note of which folder is in front: the one the file in front
    /// is in, or the first (the Mac's `noteFolderInFront`). git's
    /// commands, the status line's branch and Flow work on it; the changes
    /// panel, while no repository is chosen in it, chooses its.
    pub(crate) fn note_folder_in_front(&self) {
        let folders = self.git_folders();
        if folders.is_empty() {
            return;
        }
        let roots: Vec<PathBuf> = folders.iter().map(|(_, root)| root.clone()).collect();
        let path = self.front_path();
        let Some(index) = window_folders::in_front(&roots, path.as_deref()) else {
            return;
        };
        let front = folders[index].clone();
        if self.inner.folder.borrow().as_ref() == Some(&front) {
            return;
        }
        self.inner.chat.discard();
        self.inner.folder.replace(Some(front));
        if let Some(changes) = self.inner.changes.borrow().as_ref() {
            changes.set_front(index);
        }
        // What that folder requires of its paths, as it is now.
        crate::flow::folder_in_front(self);
    }

    /// The window's folders for the header: each one's root and the name
    /// its top row in the tree has.
    pub(crate) fn header_folders(&self) -> Vec<(PathBuf, String)> {
        self.search_folders()
            .into_iter()
            .map(|(_, root, name)| (root, name))
            .collect()
    }

    /// The root of the folder in front, if the window is on one; unlike
    /// `workspace`, it opens none in the engine.
    pub(crate) fn header_front(&self) -> Option<PathBuf> {
        self.inner
            .folder
            .borrow()
            .as_ref()
            .map(|(_, root)| root.clone())
    }

    /// Where the checkout of the folder in front is, and the top folder
    /// of its repository: None outside one, or until git has said.
    pub(crate) fn header_head(&self) -> Option<(drift_shell::git::Head, PathBuf)> {
        if !crate::git::enabled() {
            return None;
        }
        let path = self.front_path();
        self.inner
            .sidebar
            .borrow()
            .as_ref()?
            .git_head(path.as_deref())
    }

    /// The header's folders: the tree comes into view at the folder
    /// chosen, the `index`th.
    pub(crate) fn reveal_folder(&self, index: usize) {
        let Some(sidebar) = self.inner.sidebar.borrow().clone() else {
            return;
        };
        self.inner.side.show(Page::Files);
        self.inner.split.set_show_sidebar(true);
        if sidebar.folders().len() > 1 {
            sidebar.reveal(&sidebar.tree_path(index, ""));
        }
    }

    /// Asks the gate how the working tree stands, for the header.
    pub(crate) fn check_gate(&self) {
        self.inner.header.check(self);
    }

    /// The folders Find in Files looks through, each named as the tree's
    /// top row names it.
    pub(super) fn search_folders(&self) -> Vec<(u64, PathBuf, String)> {
        let Some(sidebar) = self.inner.sidebar.borrow().clone() else {
            return Vec::new();
        };
        let folders = sidebar.folders();
        let roots: Vec<PathBuf> = folders.iter().map(|(_, root, _)| root.clone()).collect();
        let labels = window_folders::labels(&roots);
        folders
            .into_iter()
            .zip(labels)
            .map(|((workspace, root, _), label)| (workspace, root, label.text()))
            .collect()
    }

    /// The folders the file finder looks through: the window's, or the
    /// folder of its files when it is on none.
    pub(crate) fn finder_folders(&self) -> Vec<(u64, PathBuf, String)> {
        let folders = self.search_folders();
        if !folders.is_empty() {
            return folders;
        }
        self.workspace()
            .map(|(workspace, root)| {
                let name = root
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                vec![(workspace, root, name)]
            })
            .unwrap_or_default()
    }

    /// Puts the changes panel of the window's folders down the side.
    pub(super) fn set_changes_panel(&self) {
        let changes = ChangesPanel::new(&self.inner.engine, self.git_folders());
        let this = self.clone();
        changes.connect(move |asked| match asked {
            Asked::Changes(workspace, root, path) => {
                this.git_view().show_changes(workspace, root, path);
            }
            Asked::Open(path) => this.open_file(&path),
        });
        self.inner.side.set(Page::Changes, changes.widget());
        self.inner.changes.replace(Some(changes));
    }
}
