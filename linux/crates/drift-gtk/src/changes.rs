//! The changes panel (`git.changes`): what has changed in the folder's
//! repository, down the side in the tree's place. A field for a commit's
//! message, then what is in conflict, what is staged, and what is not,
//! each file with buttons to stage, unstage or discard it. In the list the
//! arrows move, Right shows the file's changes (as Show File Changes
//! does), Return opens the file, Space stages or unstages it, and Delete
//! discards its changes (asking first).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib};
use serde_json::{Value, json};

use crate::engine::Shared;
use crate::{git, gitui};
use drift_shell::git::{Changes, File};

/// Which section a file is listed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Conflicted,
    Staged,
    Unstaged,
}

/// What the panel asks of its window.
pub enum Asked {
    /// Show a file's changes (its path from the repository's top).
    Changes(String),
    /// Open a file, by its whole path.
    Open(PathBuf),
}

type Handler = Box<dyn Fn(Asked)>;

/// The panel. Cheap to clone.
#[derive(Clone)]
pub struct ChangesPanel {
    inner: Rc<Inner>,
}

struct Inner {
    engine: Shared,
    workspace: u64,
    widget: gtk::Box,
    head: gtk::Label,
    message: gtk::TextView,
    list: gtk::ListBox,
    empty: gtk::Label,
    changes: RefCell<Changes>,
    /// Each row's file, by the row's index; none for a section's heading.
    rows: RefCell<Vec<Option<(Section, File)>>>,
    handler: RefCell<Option<Handler>>,
}

impl ChangesPanel {
    /// A panel on the repository of the folder `workspace`, kept up with
    /// it.
    pub fn new(engine: &Shared, workspace: u64) -> Self {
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
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        buttons.append(&commit);
        buttons.append(&amend);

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
        widget.append(&message);
        widget.append(&buttons);
        widget.append(&scroller);

        let panel = Self {
            inner: Rc::new(Inner {
                engine: engine.clone(),
                workspace,
                widget,
                head,
                message,
                list,
                empty,
                changes: RefCell::new(Changes::default()),
                rows: RefCell::new(Vec::new()),
                handler: RefCell::new(None),
            }),
        };
        panel.connect_keys();
        // A click on a file shows its changes.
        let weak = Rc::downgrade(&panel.inner);
        panel.inner.list.connect_row_activated(move |_, row| {
            let Some(inner) = weak.upgrade() else { return };
            let path = usize::try_from(row.index())
                .ok()
                .and_then(|at| inner.rows.borrow().get(at).cloned().flatten())
                .map(|(_, file)| file.path);
            if let Some(path) = path {
                Self { inner }.ask(Asked::Changes(path));
            }
        });
        panel.refresh();
        let weak = Rc::downgrade(&panel.inner);
        git::listen(workspace, move || {
            let Some(inner) = weak.upgrade() else {
                return false;
            };
            Self { inner }.refresh();
            true
        });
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

    /// How the repository stood when last asked.
    pub fn changes(&self) -> Changes {
        self.inner.changes.borrow().clone()
    }

    /// Puts the keyboard in the list, on its first file.
    pub fn focus(&self) {
        let list = &self.inner.list;
        if list.selected_row().is_none() {
            let first = self
                .inner
                .rows
                .borrow()
                .iter()
                .position(Option::is_some)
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

    /// The file selected in the list, if one is and the list has the
    /// keyboard.
    pub fn selected(&self) -> Option<(Section, File)> {
        let row = self.inner.list.selected_row()?;
        let focused = self
            .inner
            .widget
            .root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| focus.is_ancestor(&self.inner.list) || focus == row);
        if !focused {
            return None;
        }
        self.inner
            .rows
            .borrow()
            .get(usize::try_from(row.index()).ok()?)
            .cloned()
            .flatten()
    }

    /// Asks git again how the repository stands, and lists it.
    pub fn refresh(&self) {
        let weak = Rc::downgrade(&self.inner);
        git::ask(
            &self.inner.engine,
            "git.status",
            json!({ "workspace": self.inner.workspace }),
            move |answer| {
                let Some(inner) = weak.upgrade() else { return };
                let changes = Changes::new(&answer.unwrap_or(Value::Null));
                Self { inner }.show(changes);
            },
        );
    }

    /// Commits what is staged with the message in the field, or with
    /// `amend` puts it into the last commit.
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
        if !amend && self.inner.changes.borrow().staged.is_empty() {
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
            json!({ "workspace": self.inner.workspace, "message": message, "amend": amend }),
            move |_| {
                if let Some(inner) = weak.upgrade() {
                    inner.message.buffer().set_text("");
                }
            },
        );
    }

    /// Stages, unstages or discards a file, as its section says.
    pub fn file_act(&self, section: Section, file: &File, discard: bool) {
        let (name, args) = match (section, discard) {
            (Section::Unstaged, true) => ("git.discard", json!({ "paths": [file.path] })),
            (Section::Staged, false) => ("git.unstage", json!({ "paths": [file.path] })),
            (_, false) => ("git.stage", json!({ "paths": [file.path] })),
            _ => return,
        };
        let mut args = args;
        args["workspace"] = json!(self.inner.workspace);
        gitui::act(&self.inner.widget, &self.inner.engine, name, args, |_| {});
    }

    fn ask(&self, asked: Asked) {
        if let Some(handler) = self.inner.handler.borrow().as_ref() {
            handler(asked);
        }
    }

    fn show(&self, changes: Changes) {
        let inner = &self.inner;
        // The file selected stays selected, if it is still listed.
        let kept = inner
            .list
            .selected_row()
            .and_then(|row| usize::try_from(row.index()).ok())
            .and_then(|index| inner.rows.borrow().get(index).cloned().flatten());
        inner.list.remove_all();
        let mut rows = Vec::new();
        inner.head.set_text(&if changes.repository {
            changes.head.summary()
        } else {
            "Not in a git repository".to_owned()
        });
        inner
            .empty
            .set_visible(changes.repository && changes.is_clean());
        let sections = [
            (Section::Conflicted, "Conflicts", &changes.conflicted, None),
            (
                Section::Staged,
                "Staged Changes",
                &changes.staged,
                Some(("list-remove-symbolic", "win.git.unstage-all", "Unstage All")),
            ),
            (
                Section::Unstaged,
                "Changes",
                &changes.unstaged,
                Some(("list-add-symbolic", "win.git.stage-all", "Stage All")),
            ),
        ];
        let mut select = None;
        for (section, title, files, all) in sections {
            if files.is_empty() {
                continue;
            }
            inner.list.append(&heading(title, files.len(), all));
            rows.push(None);
            for file in files {
                if kept
                    .as_ref()
                    .is_some_and(|(at, kept)| *at == section && kept.path == file.path)
                {
                    select = Some(rows.len());
                }
                inner.list.append(&self.file_row(section, file));
                rows.push(Some((section, file.clone())));
            }
        }
        inner.rows.replace(rows);
        if let Some(index) = select
            && let Some(row) = inner.list.row_at_index(index as i32)
        {
            inner.list.select_row(Some(&row));
        }
        inner.changes.replace(changes);
    }

    fn file_row(&self, section: Section, file: &File) -> gtk::ListBoxRow {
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
            button.connect_clicked(move |_| panel.file_act(section, &file, discard));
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
            let Some((section, file)) = panel.selected() else {
                return glib::Propagation::Proceed;
            };
            match key {
                gdk::Key::space => panel.file_act(section, &file, false),
                gdk::Key::Delete | gdk::Key::BackSpace => panel.file_act(section, &file, true),
                gdk::Key::Right => panel.ask(Asked::Changes(file.path.clone())),
                gdk::Key::Return | gdk::Key::KP_Enter => {
                    let root = panel.inner.changes.borrow().root.clone();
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

/// A section's heading: its title, how many files, and a button for all.
fn heading(title: &str, count: usize, all: Option<(&str, &str, &str)>) -> gtk::ListBoxRow {
    let label = gtk::Label::new(Some(&format!("{title}  {count}")));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.add_css_class("drift-git-section");
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    line.append(&label);
    if let Some((icon, action, tip)) = all {
        let button = gtk::Button::from_icon_name(icon);
        button.set_action_name(Some(action));
        button.set_tooltip_text(Some(tip));
        button.add_css_class("flat");
        button.add_css_class("drift-git-row-button");
        line.append(&button);
    }
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&line));
    row.set_selectable(false);
    row.set_activatable(false);
    row
}
