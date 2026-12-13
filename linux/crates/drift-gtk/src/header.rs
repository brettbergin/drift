//! The header bar's part of the window's header, as on the Mac: the
//! title is a button that opens the command palette, and at the end
//! are the gate's light, the folders and the branch. What each says is
//! `drift_shell::header`'s. The gate is asked through the `drift-check`
//! installed beside drift, off the main loop, one check at a time:
//! wanted again while one is out, it is asked again when that one comes
//! back. It is asked when git says how the checkout stands, and when a
//! file is saved.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use drift_shell::commands;
use drift_shell::header::{self, Gate, Reason};
use gtk::{gio, glib};

use crate::window::Window;

/// The header's widgets and what the gate last said. Cheap to clone.
#[derive(Clone)]
pub struct Header {
    inner: Rc<Inner>,
}

struct Inner {
    /// The light, and the words beside it.
    gate: gtk::MenuButton,
    gate_label: gtk::Label,
    /// What the light's popover lists.
    reasons: gtk::Box,
    /// The folder in front, and how many more.
    folders: gtk::MenuButton,
    folders_label: gtk::Label,
    folders_list: gtk::Box,
    /// The branch, and how far it is from what it follows.
    branch: gtk::Button,
    branch_label: gtk::Label,
    /// How the gate last said the working tree stands, and of which
    /// repository; whether a check is out, and wanted again.
    checked: RefCell<Gate>,
    folder: RefCell<Option<PathBuf>>,
    running: Cell<bool>,
    wanted: Cell<bool>,
}

fn row(icon: &str, label: &gtk::Label) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.append(&gtk::Image::from_icon_name(icon));
    row.append(label);
    row
}

fn popover_box() -> (gtk::Popover, gtk::Box) {
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    list.set_margin_top(6);
    list.set_margin_bottom(6);
    list.set_margin_start(6);
    list.set_margin_end(6);
    let popover = gtk::Popover::new();
    popover.set_child(Some(&list));
    popover.add_css_class("drift-header-popover");
    (popover, list)
}

fn flat(label: &str) -> gtk::Button {
    let button = gtk::Button::with_label(label);
    button.add_css_class("flat");
    if let Some(text) = button.child().and_downcast::<gtk::Label>() {
        text.set_xalign(0.0);
        text.set_ellipsize(gtk::pango::EllipsizeMode::End);
        text.set_max_width_chars(80);
    }
    button
}

fn heading(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_max_width_chars(60);
    label.add_css_class("dim-label");
    label.set_margin_start(6);
    label.set_margin_end(6);
    label.set_margin_bottom(4);
    label
}

impl Header {
    /// The header's widgets, put in `bar`, with `title` inside the
    /// palette's button.
    pub fn new(bar: &adw::HeaderBar, title: &adw::WindowTitle) -> Self {
        // The title moves into the palette's button.
        bar.set_title_widget(None::<&gtk::Widget>);
        let field = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        field.append(&gtk::Image::from_icon_name("system-search-symbolic"));
        field.append(title);
        let palette = gtk::Button::new();
        palette.set_child(Some(&field));
        palette.add_css_class("flat");
        palette.add_css_class("drift-palette-field");
        palette.set_tooltip_text(Some(
            "Command Palette (Ctrl+Shift+P): find a command, a file, or a symbol",
        ));
        palette.set_action_name(Some(&format!(
            "win.{}",
            commands::action_name("go.command_palette")
        )));
        palette.set_widget_name("header.palette");
        bar.set_title_widget(Some(&palette));

        let branch_label = gtk::Label::new(None);
        let branch = gtk::Button::new();
        branch.set_child(Some(&row("media-playlist-shuffle-symbolic", &branch_label)));
        branch.add_css_class("flat");
        branch.set_widget_name("header.branch");
        branch.set_visible(false);
        branch.set_action_name(Some(&format!(
            "win.{}",
            commands::action_name("git.switch_branch")
        )));

        let folders_label = gtk::Label::new(None);
        let (folders_popover, folders_list) = popover_box();
        let folders = gtk::MenuButton::new();
        folders.set_child(Some(&row("folder-symbolic", &folders_label)));
        folders.set_popover(Some(&folders_popover));
        folders.add_css_class("flat");
        folders.set_widget_name("header.folders");
        folders.set_visible(false);

        let gate_dot = gtk::Label::new(Some("\u{25CF}"));
        gate_dot.add_css_class("drift-gate-dot");
        let gate_label = gtk::Label::new(None);
        for label in [&branch_label, &folders_label, &gate_label] {
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        }
        let gate_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        gate_row.append(&gate_dot);
        gate_row.append(&gate_label);
        let (gate_popover, reasons) = popover_box();
        let gate = gtk::MenuButton::new();
        gate.set_child(Some(&gate_row));
        gate.set_popover(Some(&gate_popover));
        gate.add_css_class("flat");
        gate.add_css_class("drift-gate");
        gate.set_widget_name("header.gate");
        gate.set_visible(false);

        // At the end, nearest the middle last: the branch, the folders,
        // then the light, as the Mac has them from its left edge.
        bar.pack_end(&branch);
        bar.pack_end(&folders);
        bar.pack_end(&gate);

        Self {
            inner: Rc::new(Inner {
                gate,
                gate_label,
                reasons,
                folders,
                folders_label,
                folders_list,
                branch,
                branch_label,
                checked: RefCell::new(Gate::Unknown),
                folder: RefCell::new(None),
                running: Cell::new(false),
                wanted: Cell::new(false),
            }),
        }
    }

    /// Shows the folders and the branch as `window` has them now.
    pub fn refresh(&self, window: &Window) {
        let inner = &self.inner;
        let folders = window.header_folders();
        let front = window.header_front();
        let front_name = front.as_ref().and_then(|root| {
            folders
                .iter()
                .find(|(each, _)| each == root)
                .map(|(_, name)| name.clone())
        });
        let names: Vec<String> = folders.iter().map(|(_, name)| name.clone()).collect();
        match header::folders(&names, front_name.as_deref()) {
            Some(said) => {
                inner.folders_label.set_text(&said);
                let tip: Vec<String> = folders
                    .iter()
                    .map(|(root, _)| root.display().to_string())
                    .collect();
                inner.folders.set_tooltip_text(Some(&tip.join("\n")));
                inner.folders.set_visible(true);
            }
            None => inner.folders.set_visible(false),
        }
        self.fill_folders(window, &folders, front.as_ref());
        match window.header_head() {
            Some((head, _)) => {
                inner.branch_label.set_text(&header::branch(&head));
                inner.branch.set_tooltip_text(Some(&match &head.upstream {
                    Some(upstream) => format!("Follows {upstream}. Click to switch branch"),
                    None => "Switch Branch".to_owned(),
                }));
                inner.branch.set_visible(true);
            }
            None => inner.branch.set_visible(false),
        }
        self.show_light(window);
    }

    fn fill_folders(
        &self,
        window: &Window,
        folders: &[(PathBuf, String)],
        front: Option<&PathBuf>,
    ) {
        let list = &self.inner.folders_list;
        while let Some(child) = list.first_child() {
            list.remove(&child);
        }
        for (index, (root, name)) in folders.iter().enumerate() {
            let mark = if Some(root) == front {
                "\u{2713} "
            } else {
                "    "
            };
            let button = flat(&format!("{mark}{name}"));
            button.set_tooltip_text(Some(&root.display().to_string()));
            let weak = window.downgrade();
            let popover = self.inner.folders.popover();
            button.connect_clicked(move |_| {
                if let Some(popover) = &popover {
                    popover.popdown();
                }
                if let Some(window) = weak.upgrade() {
                    window.reveal_folder(index);
                }
            });
            list.append(&button);
        }
        list.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        for (title, action) in [
            (
                "Open Folder...",
                format!("app.{}", commands::action_name("file.open_folder")),
            ),
            (
                "Add Folder to Window...",
                format!("win.{}", commands::action_name("file.add_folder")),
            ),
        ] {
            let button = flat(title);
            button.set_action_name(Some(&action));
            list.append(&button);
        }
    }

    fn show_light(&self, window: &Window) {
        let inner = &self.inner;
        let gate = inner.checked.borrow().clone();
        let shown = !(gate == Gate::Unknown && inner.folder.borrow().is_none());
        let light = gate.light();
        inner.gate.set_visible(shown && !light.label.is_empty());
        inner.gate_label.set_text(&light.label);
        inner.gate.set_tooltip_text(Some(&light.tip));
        for tone in [
            header::Tone::Good,
            header::Tone::Bad,
            header::Tone::Warn,
            header::Tone::Quiet,
        ] {
            inner.gate.remove_css_class(tone.class());
        }
        inner.gate.add_css_class(light.tone.class());
        // The popover: what it means, what a commit would be refused
        // for, each opening where it is, and the way to the gate.
        let list = &inner.reasons;
        while let Some(child) = list.first_child() {
            list.remove(&child);
        }
        list.append(&heading(&light.tip));
        let popover = inner.gate.popover();
        let root = inner.folder.borrow().clone();
        for reason in gate.reasons() {
            let title = match reason.place() {
                Some(place) => format!("{place}   {}", reason.said),
                None => reason.said.clone(),
            };
            let button = flat(&title);
            button.set_sensitive(reason.file.is_some());
            let weak = window.downgrade();
            let (reason, root, popover) = (reason.clone(), root.clone(), popover.clone());
            button.connect_clicked(move |_| {
                if let Some(popover) = &popover {
                    popover.popdown();
                }
                if let (Some(window), Some(root)) = (weak.upgrade(), &root) {
                    go_to_reason(&window, root, &reason);
                }
            });
            list.append(&button);
        }
        list.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let again = flat("Check Again");
        let weak = window.downgrade();
        let this = self.clone();
        let popover_again = popover.clone();
        again.connect_clicked(move |_| {
            if let Some(popover) = &popover_again {
                popover.popdown();
            }
            if let Some(window) = weak.upgrade() {
                this.check(&window);
            }
        });
        again.set_sensitive(root.is_some());
        list.append(&again);
        let status = flat("Commit Check Status");
        status.set_action_name(Some(&format!(
            "win.{}",
            commands::action_name("flow.gate_status")
        )));
        list.append(&status);
    }

    /// Asks the gate how the working tree of the repository in front
    /// stands; one check at a time.
    pub fn check(&self, window: &Window) {
        let inner = &self.inner;
        let program = gate_program();
        let folder = window.header_head().map(|(_, root)| root);
        let (Some(folder), Some(program)) = (folder, program) else {
            inner.folder.replace(None);
            inner.checked.replace(Gate::Unknown);
            self.show_light(window);
            return;
        };
        if inner.folder.borrow().as_ref() != Some(&folder) {
            inner.folder.replace(Some(folder.clone()));
            inner.checked.replace(Gate::Checking);
            self.show_light(window);
        }
        if inner.running.get() {
            inner.wanted.set(true);
            return;
        }
        inner.running.set(true);
        let asked = folder.clone();
        let running = gio::spawn_blocking(move || run(&program, &asked));
        let this = self.clone();
        let weak = window.downgrade();
        glib::spawn_future_local(async move {
            let gate = running
                .await
                .unwrap_or_else(|_| Gate::CannotCheck("the check stopped".to_owned()));
            this.inner.running.set(false);
            let Some(window) = weak.upgrade() else {
                return;
            };
            let moved = this.inner.folder.borrow().as_ref() != Some(&folder);
            // Another folder came in front while it was out.
            if !moved {
                this.inner.checked.replace(gate);
            }
            this.show_light(&window);
            if this.inner.wanted.replace(false) || moved {
                this.check(&window);
            }
        });
    }
}

/// Runs the gate's check of `folder`.
fn run(program: &PathBuf, folder: &PathBuf) -> Gate {
    let folder_said = folder.to_string_lossy();
    match std::process::Command::new(program)
        .args(header::check_arguments(&folder_said))
        .current_dir(folder)
        .stdin(std::process::Stdio::null())
        .output()
    {
        Ok(output) => header::gate(
            output.status.code().unwrap_or(-1),
            &String::from_utf8_lossy(&output.stdout),
            &String::from_utf8_lossy(&output.stderr),
        ),
        Err(failure) => Gate::CannotCheck(format!("drift-check could not be run: {failure}")),
    }
}

/// The `drift-check` beside this drift (or the one a test names in
/// `DRIFT_GATE_PROGRAM`).
fn gate_program() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("DRIFT_GATE_PROGRAM") {
        return Some(PathBuf::from(named));
    }
    let executable = std::env::current_exe().ok()?;
    drift_shell::gate_cli::candidates(&executable)
        .into_iter()
        .find(|place| place.is_file())
}

/// Opens where `reason` is, `root` being the folder the gate checked.
fn go_to_reason(window: &Window, root: &std::path::Path, reason: &Reason) {
    let Some(file) = &reason.file else {
        return;
    };
    let line = reason.line.unwrap_or(1).saturating_sub(1);
    let column = reason.column.unwrap_or(1).saturating_sub(1);
    window.go_to(&root.join(file), line, column, true);
}
