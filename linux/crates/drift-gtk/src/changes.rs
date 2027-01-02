//! The changes panel (`git.status`): what has changed in the folder's
//! repository, down the side in the tree's place; in a window of several
//! folders, a section for each repository they are in, as on the Mac
//! (`drift_shell::git_folders`), commits going to the one chosen. A field
//! for a commit's message, then what is in conflict, what is staged, and what is not,
//! each file with buttons to stage, unstage or discard it. In the list the
//! arrows move, Right shows the file's changes (as Show File Changes
//! does), Return opens the file, Space stages or unstages it, and Delete
//! discards its changes (asking first).

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib};
use serde_json::{Value, json};

use crate::engine::Shared;
use crate::{git, gitui};
use drift_shell::git::{Changes, File};
pub use drift_shell::git_folders::Section;
use drift_shell::git_folders::{self, ChangesList, Line};

/// What the panel asks of its window.
pub enum Asked {
    /// Show a file's changes: the folder git is asked through, the
    /// repository's top, and the file's path from there.
    Changes(u64, PathBuf, String),
    /// Open a file, by its whole path.
    Open(PathBuf),
}

/// The file selected in the list, and where git acts on it.
#[derive(Clone)]
pub struct Selected {
    /// The folder git is asked through: one of the window's in the file's
    /// repository.
    pub workspace: u64,
    /// The repository's top.
    pub root: String,
    pub section: Section,
    pub file: File,
}

type Handler = Box<dyn Fn(Asked)>;

/// The panel. Cheap to clone.
#[derive(Clone)]
pub struct ChangesPanel {
    inner: Rc<Inner>,
}

struct Inner {
    engine: Shared,
    widget: gtk::Box,
    head: gtk::Label,
    message: gtk::TextView,
    list: gtk::ListBox,
    empty: gtk::Label,
    /// The window's folders, by the engine's number and path, in order.
    folders: RefCell<Vec<(u64, PathBuf)>>,
    /// How each folder stands, as git last said; none before it has.
    statuses: RefCell<Vec<Option<Changes>>>,
    /// The place of the folder in front.
    front: std::cell::Cell<usize>,
    /// The repositories listed, and the one chosen.
    model: RefCell<ChangesList>,
    /// What each row of the list is.
    lines: RefCell<Vec<Line>>,
    /// The folders git is listened to for.
    listening: RefCell<HashSet<u64>>,
    handler: RefCell<Option<Handler>>,
}

impl ChangesPanel {
    /// A panel on the repositories of the window's `folders` (each by the
    /// engine's number and its path), kept up with them: with one, that
    /// folder's repository; with several, a section for each repository
    /// they are in.
    pub fn new(engine: &Shared, folders: Vec<(u64, PathBuf)>) -> Self {
        let head = gtk::Label::new(None);
        head.set_xalign(0.0);
        head.set_hexpand(true);
        head.set_ellipsize(gtk::pango::EllipsizeMode::End);
        head.add_css_class("drift-git-head");
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        top.append(&head);
        for (icon, action, tip) in [
            ("view-refresh-symbolic", "win.git.fetch", "Fetch"),
            ("go-down-symbolic", "win.git.pull", "Pull"),
            ("go-up-symbolic", "win.git.push", "Push"),
        ] {
            let button = gtk::Button::from_icon_name(icon);
            button.set_action_name(Some(action));
            button.set_tooltip_text(Some(tip));
            button.add_css_class("flat");
            top.append(&button);
        }
        top.add_css_class("drift-git-top");

        let message = gtk::TextView::new();
        message.set_wrap_mode(gtk::WrapMode::WordChar);
        message.set_accepts_tab(false);
        message.add_css_class("drift-git-message");
        message.set_tooltip_text(Some(
            "The commit's message. Return commits; Alt+Return starts another line.",
        ));
        let commit = gtk::Button::with_label("Commit");
        commit.set_action_name(Some("win.git.commit"));
        commit.add_css_class("suggested-action");
        commit.set_hexpand(true);
        let amend = gtk::Button::with_label("Amend");
        amend.set_action_name(Some("win.git.amend"));
        amend.set_tooltip_text(Some("Put what is staged into the last commit"));
        let buttons = crate::wrap::row(6);
        crate::wrap::add(&buttons, &commit);
        crate::wrap::add(&buttons, &amend);

        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Single);
        list.set_activate_on_single_click(true);
        list.add_css_class("drift-changes");
        let empty = gtk::Label::new(Some("Nothing has changed."));
        empty.add_css_class("dim-label");
        empty.set_margin_top(18);
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroller.set_vexpand(true);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.append(&list);
        column.append(&empty);
        scroller.set_child(Some(&column));

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 6);
        widget.add_css_class("drift-changes-panel");
        widget.append(&top);
        // Keep stage and commit actions reachable with a long draft.
        let draft = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .min_content_height(52)
            .max_content_height(132)
            .propagate_natural_height(true)
            .child(&message)
            .build();
        widget.append(&draft);
        widget.append(&buttons);
        widget.append(&scroller);

        let panel = Self {
            inner: Rc::new(Inner {
                engine: engine.clone(),
                widget,
                head,
                message,
                list,
                empty,
                folders: RefCell::new(Vec::new()),
                statuses: RefCell::new(Vec::new()),
                front: std::cell::Cell::new(0),
                model: RefCell::new(ChangesList::default()),
                lines: RefCell::new(Vec::new()),
                listening: RefCell::new(HashSet::new()),
                handler: RefCell::new(None),
            }),
        };
        panel.connect_keys();
        // A click on a file shows its changes; on a repository's heading,
        // chooses it: commits go there.
        let weak = Rc::downgrade(&panel.inner);
        panel.inner.list.connect_row_activated(move |_, row| {
            let Some(inner) = weak.upgrade() else { return };
            let line = usize::try_from(row.index())
                .ok()
                .and_then(|at| inner.lines.borrow().get(at).cloned());
            let panel = Self { inner };
            match line {
                Some(Line::Repository(index)) => {
                    // A file of another repository is no longer selected.
                    let other = panel
                        .inner
                        .list
                        .selected_row()
                        .and_then(|row| usize::try_from(row.index()).ok())
                        .and_then(|at| panel.inner.lines.borrow().get(at).map(Line::repository))
                        .is_some_and(|repository| repository != index);
                    if other {
                        panel.inner.list.unselect_all();
                    }
                    panel.inner.model.borrow_mut().choose(index);
                    panel.show();
                }
                Some(Line::File { .. }) => {
                    if let Some(selected) = panel.selected_row(row) {
                        panel.ask(Asked::Changes(
                            selected.workspace,
                            PathBuf::from(selected.root),
                            selected.file.path,
                        ));
                    }
                }
                _ => {}
            }
        });
        // Choosing a file chooses its repository.
        let weak = Rc::downgrade(&panel.inner);
        panel.inner.list.connect_row_selected(move |_, row| {
            let Some(inner) = weak.upgrade() else { return };
            let Some(repository) = row
                .and_then(|row| usize::try_from(row.index()).ok())
                .and_then(|at| inner.lines.borrow().get(at).map(Line::repository))
            else {
                return;
            };
            let changed = {
                let mut model = inner.model.borrow_mut();
                let changed = model.several && model.chosen != Some(repository);
                model.choose(repository);
                changed
            };
            if changed {
                Self { inner }.say_head();
            }
        });
        panel.set_folders(folders);
        panel
    }

    /// What the window shows.
    pub fn widget(&self) -> &gtk::Box {
        &self.inner.widget
    }

    /// Calls `handler` with what the panel asks of its window.
    pub fn connect(&self, handler: impl Fn(Asked) + 'static) {
        self.inner.handler.replace(Some(Box::new(handler)));
    }

    /// Takes in the window's folders as they are now (one added, one
    /// taken out, a new order), and asks git how each stands.
    pub fn set_folders(&self, folders: Vec<(u64, PathBuf)>) {
        let was = self.inner.folders.replace(folders.clone());
        // What was heard of a folder still there is kept until git says
        // again.
        let statuses: Vec<Option<Changes>> = {
            let old = self.inner.statuses.borrow();
            folders
                .iter()
                .map(|(workspace, _)| {
                    was.iter()
                        .position(|(each, _)| each == workspace)
                        .and_then(|at| old.get(at).cloned().flatten())
                })
                .collect()
        };
        self.inner.statuses.replace(statuses);
        if self.inner.front.get() >= folders.len() {
            self.inner.front.set(0);
        }
        for (workspace, _) in &folders {
            if self.inner.listening.borrow_mut().insert(*workspace) {
                self.listen(*workspace);
            }
        }
        self.show();
        self.refresh();
    }

    /// The folder at place `index` is in front now: while no repository is
    /// chosen, its is.
    pub fn set_front(&self, index: usize) {
        if self.inner.front.replace(index) != index {
            self.show();
        }
    }

    /// Listens to git for the folder `workspace`, while it is one of the
    /// window's.
    fn listen(&self, workspace: u64) {
        let weak = Rc::downgrade(&self.inner);
        git::listen(workspace, move || {
            let Some(inner) = weak.upgrade() else {
                return false;
            };
            let place = inner
                .folders
                .borrow()
                .iter()
                .position(|(each, _)| *each == workspace);
            match place {
                Some(place) => {
                    Self { inner }.ask_status(place, workspace);
                    true
                }
                None => {
                    inner.listening.borrow_mut().remove(&workspace);
                    false
                }
            }
        });
    }

    /// How the repository chosen stood when last asked: in a window of
    /// one folder, that folder's.
    pub fn changes(&self) -> Changes {
        self.inner
            .model
            .borrow()
            .chosen()
            .map(|repository| repository.changes.clone())
            .unwrap_or_default()
    }

    /// Where a commit goes: the folder git is asked through, in the
    /// repository chosen.
    fn chosen_workspace(&self) -> Option<u64> {
        let model = self.inner.model.borrow();
        let folder = *model.chosen()?.folders.first()?;
        self.inner
            .folders
            .borrow()
            .get(folder)
            .map(|(workspace, _)| *workspace)
    }

    /// The folder git is asked through for the repository at place
    /// `repository`.
    fn workspace_of(&self, repository: usize) -> Option<u64> {
        let model = self.inner.model.borrow();
        let folder = *model.repositories.get(repository)?.folders.first()?;
        self.inner
            .folders
            .borrow()
            .get(folder)
            .map(|(workspace, _)| *workspace)
    }

    /// Puts the keyboard in the list, on its first file.
    pub fn focus(&self) {
        let list = &self.inner.list;
        if list.selected_row().is_none() {
            let first = self
                .inner
                .lines
                .borrow()
                .iter()
                .position(|line| matches!(line, Line::File { .. }))
                .and_then(|index| list.row_at_index(index as i32));
            list.select_row(first.as_ref());
        }
        match list.selected_row() {
            Some(row) => {
                row.grab_focus();
            }
            None => {
                self.inner.message.grab_focus();
            }
        }
    }

    /// Selects the file `delta` files on from the one selected (from
    /// none, the first or the last), stopping at the ends, with the
    /// keyboard on it.
    fn move_selection(&self, delta: i32) {
        let list = &self.inner.list;
        let files: Vec<usize> = self
            .inner
            .lines
            .borrow()
            .iter()
            .enumerate()
            .filter(|(_, line)| matches!(line, Line::File { .. }))
            .map(|(at, _)| at)
            .collect();
        if files.is_empty() {
            return;
        }
        let now = list
            .selected_row()
            .and_then(|row| usize::try_from(row.index()).ok())
            .and_then(|at| files.iter().position(|each| *each == at));
        let to = match now {
            Some(now) if delta < 0 => now.saturating_sub(1),
            Some(now) => (now + 1).min(files.len() - 1),
            None if delta < 0 => files.len() - 1,
            None => 0,
        };
        if let Some(row) = list.row_at_index(files[to] as i32) {
            list.select_row(Some(&row));
            row.grab_focus();
        }
    }

    /// The file selected in the list, if one is and the list has the
    /// keyboard.
    pub fn selected(&self) -> Option<Selected> {
        let row = self.inner.list.selected_row()?;
        let focused = self
            .inner
            .widget
            .root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| focus == row || focus.is_ancestor(&row));
        if !focused {
            return None;
        }
        self.selected_row(&row)
    }

    /// The file `row` is, and where git acts on it.
    fn selected_row(&self, row: &gtk::ListBoxRow) -> Option<Selected> {
        let line = self
            .inner
            .lines
            .borrow()
            .get(usize::try_from(row.index()).ok()?)
            .cloned()?;
        let Line::File {
            repository,
            section,
            file,
        } = line
        else {
            return None;
        };
        let root = self
            .inner
            .model
            .borrow()
            .repositories
            .get(repository)?
            .root()
            .to_owned();
        Some(Selected {
            workspace: self.workspace_of(repository)?,
            root,
            section,
            file,
        })
    }

    /// Asks git again how each folder's repository stands, and lists them.
    pub fn refresh(&self) {
        let folders = self.inner.folders.borrow().clone();
        for (place, (workspace, _)) in folders.into_iter().enumerate() {
            self.ask_status(place, workspace);
        }
    }

    /// Asks git how the folder `workspace`, at place `place`, stands.
    fn ask_status(&self, place: usize, workspace: u64) {
        let weak = Rc::downgrade(&self.inner);
        git::ask(
            &self.inner.engine,
            "git.status",
            json!({ "workspace": workspace }),
            move |answer| {
                let Some(inner) = weak.upgrade() else { return };
                // Not if the folder went, or moved, while git was asked.
                if inner.folders.borrow().get(place).map(|(each, _)| *each) != Some(workspace) {
                    return;
                }
                // With git turned off nothing is known of the folder: once
                // on, the list waits for git again (`show`).
                let changes =
                    (git::enabled()).then(|| Changes::new(&answer.unwrap_or(Value::Null)));
                if let Some(status) = inner.statuses.borrow_mut().get_mut(place) {
                    *status = changes;
                }
                Self { inner }.show();
            },
        );
    }

    /// Commits what is staged with the message in the field, or with
    /// `amend` puts it into the last commit: in the repository chosen.
    pub fn commit(&self, amend: bool) {
        let buffer = self.inner.message.buffer();
        let message = buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), false)
            .to_string();
        if !amend && message.trim().is_empty() {
            self.inner.message.grab_focus();
            gitui::alert(
                &self.inner.widget,
                "A commit needs a message",
                "Write one in the field over the list of changes.",
            );
            return;
        }
        let Some(workspace) = self.chosen_workspace() else {
            gitui::alert(
                &self.inner.widget,
                "Not in a git repository",
                "No folder of this window is in a git repository.",
            );
            return;
        };
        if !amend && self.changes().staged.is_empty() {
            gitui::alert(
                &self.inner.widget,
                "Nothing is staged",
                "Stage the changes to commit first: Space in the list, or the + beside a file.",
            );
            return;
        }
        let weak = Rc::downgrade(&self.inner);
        gitui::act(
            &self.inner.widget,
            &self.inner.engine,
            "git.commit",
            json!({ "workspace": workspace, "message": message, "amend": amend }),
            move |_| {
                if let Some(inner) = weak.upgrade() {
                    inner.message.buffer().set_text("");
                }
            },
        );
    }

    /// Stages, unstages or discards a file, as its section says, in its
    /// repository.
    pub fn file_act(&self, selected: &Selected, discard: bool) {
        let path = &selected.file.path;
        let name = match (selected.section, discard) {
            (Section::Unstaged, true) => "git.discard",
            (Section::Staged, false) => "git.unstage",
            (_, false) => "git.stage",
            _ => return,
        };
        let args = json!({ "workspace": selected.workspace, "paths": [path] });
        gitui::act(&self.inner.widget, &self.inner.engine, name, args, |_| {});
    }

    /// Stages (or with `unstage`, unstages) everything of the repository
    /// at place `repository`.
    fn all_act(&self, repository: usize, unstage: bool) {
        let Some(workspace) = self.workspace_of(repository) else {
            return;
        };
        let name = if unstage {
            "git.unstage_all"
        } else {
            "git.stage_all"
        };
        gitui::act(
            &self.inner.widget,
            &self.inner.engine,
            name,
            json!({ "workspace": workspace }),
            |_| {},
        );
    }

    fn ask(&self, asked: Asked) {
        if let Some(handler) = self.inner.handler.borrow().as_ref() {
            handler(asked);
        }
    }

    /// The line over the list: where the checkout is, or in a window of
    /// several, where commits go.
    fn say_head(&self) {
        let model = self.inner.model.borrow();
        // With git.enabled false git was asked nothing: the panel says so.
        self.inner.head.set_text(&if git::enabled() {
            model.head()
        } else {
            drift_shell::git::TURNED_OFF.to_owned()
        });
        // The heading of the repository chosen is drawn whole, the others
        // fainter.
        for (index, line) in self.inner.lines.borrow().iter().enumerate() {
            if let Line::Repository(repository) = line
                && let Some(row) = self.inner.list.row_at_index(index as i32)
            {
                if model.chosen == Some(*repository) {
                    row.add_css_class("drift-repository-chosen");
                } else {
                    row.remove_css_class("drift-repository-chosen");
                }
            }
        }
    }

    /// Lists what is known of each folder's repository now.
    fn show(&self) {
        let inner = &self.inner;
        // The file selected stays selected, if it is still listed.
        let kept = inner
            .list
            .selected_row()
            .and_then(|row| self.selected_row(&row));
        {
            let statuses = inner.statuses.borrow();
            let mut model = inner.model.borrow_mut();
            // In a window of several, the list waits until git has said
            // how every folder stands, so that the repository chosen at
            // first is the folder in front's, not the one that answered
            // first (as after git is turned on again).
            let waiting = git::enabled() && statuses.iter().any(Option::is_none);
            if statuses.len() <= 1 {
                model.update_one(statuses.first().cloned().flatten().unwrap_or_default());
            } else if !waiting {
                let found = git_folders::repositories(&statuses);
                let front = statuses
                    .get(inner.front.get())
                    .cloned()
                    .flatten()
                    .filter(|status| status.repository)
                    .map(|status| status.root);
                model.update(found, front.as_deref());
            }
        }
        inner.list.remove_all();
        let model = inner.model.borrow().clone();
        let lines = model.lines();
        let some_repository = model
            .repositories
            .iter()
            .any(|repository| repository.changes.repository);
        inner.empty.set_visible(some_repository && model.is_clean());
        for line in &lines {
            let row = match line {
                Line::Repository(index) => {
                    let repository = &model.repositories[*index];
                    repository_heading(&repository.title, &repository.summary())
                }
                Line::Heading {
                    repository,
                    section,
                    count,
                } => self.heading(*repository, *section, *count),
                Line::File {
                    repository,
                    section,
                    file,
                } => self.file_row(*repository, *section, file),
            };
            inner.list.append(&row);
        }
        let select = kept.and_then(|kept| {
            ChangesList::line_of(&lines, &model, &kept.root, kept.section, &kept.file.path)
        });
        inner.lines.replace(lines);
        if let Some(index) = select
            && let Some(row) = inner.list.row_at_index(index as i32)
        {
            inner.list.select_row(Some(&row));
        }
        self.say_head();
    }

    /// A section's heading in the repository at place `repository`: its
    /// title, how many files, and a button for all of them.
    fn heading(&self, repository: usize, section: Section, count: usize) -> gtk::ListBoxRow {
        let label = gtk::Label::new(Some(&format!("{}  {count}", section.title())));
        label.set_xalign(0.0);
        label.set_hexpand(true);
        label.add_css_class("drift-git-section");
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        line.append(&label);
        let all = match section {
            Section::Staged => Some(("list-remove-symbolic", "Unstage All", true)),
            Section::Unstaged => Some(("list-add-symbolic", "Stage All", false)),
            Section::Conflicted => None,
        };
        if let Some((icon, tip, unstage)) = all {
            let button = gtk::Button::from_icon_name(icon);
            button.set_tooltip_text(Some(tip));
            button.add_css_class("flat");
            button.add_css_class("drift-git-row-button");
            let panel = self.clone();
            button.connect_clicked(move |_| panel.all_act(repository, unstage));
            line.append(&button);
        }
        let row = gtk::ListBoxRow::new();
        row.set_child(Some(&line));
        row.set_selectable(false);
        row.set_activatable(false);
        row
    }

    fn file_row(&self, repository: usize, section: Section, file: &File) -> gtk::ListBoxRow {
        let letter = gtk::Label::new(Some(&file.kind.letter().to_string()));
        letter.add_css_class("drift-git-letter");
        letter.add_css_class(&format!("drift-mark-{}", file.kind.color()));
        let name = gtk::Label::new(Some(file.name()));
        name.set_xalign(0.0);
        name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        let folder = gtk::Label::new(Some(file.folder()));
        folder.set_xalign(0.0);
        folder.set_hexpand(true);
        folder.set_ellipsize(gtk::pango::EllipsizeMode::Start);
        folder.add_css_class("dim-label");
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        line.append(&letter);
        line.append(&name);
        line.append(&folder);
        let mut buttons: Vec<(&str, &str, bool)> = Vec::new();
        match section {
            Section::Staged => buttons.push(("list-remove-symbolic", "Unstage", false)),
            Section::Unstaged => {
                buttons.push(("edit-undo-symbolic", "Discard Changes...", true));
                buttons.push(("list-add-symbolic", "Stage", false));
            }
            Section::Conflicted => buttons.push(("list-add-symbolic", "Mark Settled", false)),
        }
        for (icon, tip, discard) in buttons {
            let button = gtk::Button::from_icon_name(icon);
            button.set_tooltip_text(Some(tip));
            button.add_css_class("flat");
            button.add_css_class("drift-git-row-button");
            let panel = self.clone();
            let file = file.clone();
            button.connect_clicked(move |_| {
                let Some(workspace) = panel.workspace_of(repository) else {
                    return;
                };
                let root = panel
                    .inner
                    .model
                    .borrow()
                    .repositories
                    .get(repository)
                    .map(|each| each.root().to_owned())
                    .unwrap_or_default();
                panel.file_act(
                    &Selected {
                        workspace,
                        root,
                        section,
                        file: file.clone(),
                    },
                    discard,
                );
            });
            line.append(&button);
        }
        let row = gtk::ListBoxRow::new();
        row.set_child(Some(&line));
        row.set_tooltip_text(Some(&match &file.from {
            Some(from) => format!("{} (was {from})", file.path),
            None => file.path.clone(),
        }));
        row
    }

    fn connect_keys(&self) {
        let weak = Rc::downgrade(&self.inner);
        crate::menus::row_actions(&self.inner.list, move |menu, row| {
            let Some(inner) = weak.upgrade() else { return };
            let panel = Self { inner };
            let Some(selected) = panel.selected_row(row) else {
                return;
            };
            let review = panel.clone();
            menu.add("Review Changes", move |row| {
                if let Some(s) = review.selected_row(row) {
                    review.ask(Asked::Changes(
                        s.workspace,
                        PathBuf::from(s.root),
                        s.file.path,
                    ));
                }
            });
            if selected.file.kind.letter() != 'D' {
                let open = panel.clone();
                menu.add("Open File", move |row| {
                    if let Some(s) = open.selected_row(row) {
                        open.ask(Asked::Open(Path::new(&s.root).join(&s.file.path)));
                    }
                });
            }
            menu.copy("Copy Relative Path", selected.file.path);
            let stage = panel.clone();
            let verb = match selected.section {
                Section::Staged => "Unstage File",
                Section::Unstaged => "Stage File",
                Section::Conflicted => "Mark Settled",
            };
            menu.add(verb, move |row| {
                if let Some(s) = stage.selected_row(row) {
                    stage.file_act(&s, false);
                }
            });
            if selected.section == Section::Unstaged {
                menu.add("Discard Changes...", move |row| {
                    if let Some(s) = panel.selected_row(row) {
                        panel.file_act(&s, true);
                    }
                });
            }
        });
        let keys = gtk::EventControllerKey::new();
        // Before the list's own keys, which would take Return and Space.
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(&self.inner);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let Some(inner) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let panel = Self { inner };
            if modifiers.intersects(
                gdk::ModifierType::CONTROL_MASK
                    | gdk::ModifierType::ALT_MASK
                    | gdk::ModifierType::SUPER_MASK,
            ) {
                return glib::Propagation::Proceed;
            }
            // The arrows go from file to file, over the headings.
            if matches!(key, gdk::Key::Up | gdk::Key::Down) {
                panel.move_selection(if key == gdk::Key::Up { -1 } else { 1 });
                return glib::Propagation::Stop;
            }
            let Some(selected) = panel.selected() else {
                return glib::Propagation::Proceed;
            };
            match key {
                gdk::Key::space => panel.file_act(&selected, false),
                gdk::Key::Delete | gdk::Key::BackSpace => panel.file_act(&selected, true),
                gdk::Key::Right => panel.ask(Asked::Changes(
                    selected.workspace,
                    PathBuf::from(&selected.root),
                    selected.file.path.clone(),
                )),
                gdk::Key::Return | gdk::Key::KP_Enter => {
                    let Selected {
                        root,
                        section,
                        file,
                        ..
                    } = selected;
                    if section != Section::Staged || file.kind.letter() != 'D' {
                        panel.ask(Asked::Open(Path::new(&root).join(&file.path)));
                    }
                }
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        self.inner.list.add_controller(keys);

        // Return in the message commits; Alt+Return starts another line.
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(&self.inner);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            if !matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) {
                return glib::Propagation::Proceed;
            }
            let Some(inner) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if modifiers.intersects(gdk::ModifierType::ALT_MASK | gdk::ModifierType::SHIFT_MASK) {
                inner.message.buffer().insert_at_cursor("\n");
            } else if !modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
                Self { inner }.commit(false);
            } else {
                return glib::Propagation::Proceed;
            }
            glib::Propagation::Stop
        });
        self.inner.message.add_controller(keys);
    }
}

/// A repository's heading in a window of several folders: its name, and
/// where its checkout is. A click chooses it: commits go there.
fn repository_heading(title: &str, summary: &str) -> gtk::ListBoxRow {
    let name = gtk::Label::new(Some(title));
    name.set_xalign(0.0);
    name.add_css_class("drift-repository-title");
    let said = gtk::Label::new(Some(summary));
    said.set_xalign(0.0);
    said.set_hexpand(true);
    said.set_ellipsize(gtk::pango::EllipsizeMode::End);
    said.add_css_class("dim-label");
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.append(&name);
    line.append(&said);
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&line));
    row.set_selectable(false);
    row.set_tooltip_text(Some(
        "Commits go to the repository chosen: click to choose this one",
    ));
    row.add_css_class("drift-repository");
    row
}
