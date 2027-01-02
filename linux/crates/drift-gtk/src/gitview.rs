//! The page in the editing area where git's longer answers are shown:
//! a file's changes (Show File Changes), a commit (from the log or a
//! history), blame (Blame File), and the log of every branch (Show
//! History). One for each drift window, its content replaced by whatever
//! was shown last.
//!
//! A file's changes are shown a hunk at a time, staged and not: each hunk
//! has buttons to stage, unstage or discard it, and acts on the lines
//! chosen in it alone when some are (a click chooses one, Ctrl and Shift
//! choose more).

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use serde_json::{Value, json};

use crate::engine::Shared;
use crate::{git, gitui};
use drift_shell::diff_colors;
use drift_shell::git::{self as model, Diff, LineKind};
use drift_shell::theme::{Rgb, ThemeColors};

/// Saves the open file at a path, if it has unsaved text.
type SaveFirst = Box<dyn Fn(&std::path::Path)>;

/// Where the view sends the person: a file's line, from 0.
pub type Goto = Box<dyn Fn(PathBuf, u64)>;

/// Past this much text a side of a file's changes is not colored: the
/// colors are not worth the wait (the Mac's limit).
const MOST_COLORED: usize = 400_000;

/// How many commits the history reads at a time.
const PAGE: u64 = 200;

/// The review page. Cheap to clone.
#[derive(Clone)]
pub struct GitView {
    inner: Rc<Inner>,
}

struct Inner {
    page: adw::ToolbarView,
    stack: gtk::Stack,
    focus: glib::WeakRef<gtk::Widget>,
    title: adw::WindowTitle,
    body: adw::Bin,
    engine: Shared,
    /// Counts what has been shown, so that an answer for what was shown
    /// before does nothing.
    generation: Cell<u64>,
    goto: RefCell<Option<Goto>>,
    /// The blame shown, to read again when its text changes.
    blaming: RefCell<Option<Blaming>>,
    /// The line (from 0) chosen in blame: the caret's when it was asked
    /// for, then the one the arrows or a click chose.
    blame_line: Cell<u64>,
    /// Reading blame again, a moment after the text last changed.
    reblame: RefCell<Option<glib::SourceId>>,
    /// The keyboard's place in a file's changes, while they are shown.
    nav: RefCell<Option<Nav>>,
    /// Saves the open file at a path first, if it has unsaved text: git
    /// settles a conflict in the file on disk.
    save_first: RefCell<Option<SaveFirst>>,
}

/// One hunk (or one place in conflict) of a file's changes, for the
/// keyboard: its box, its lines, and its buttons.
struct NavHunk {
    frame: gtk::Box,
    lines: gtk::ListBox,
    /// Stage, Unstage, or Stage File.
    toggle: Option<gtk::Button>,
    discard: Option<gtk::Button>,
    /// Take Ours, Take Theirs, Take Both, for a place in conflict.
    take: Vec<(gtk::gdk::Key, gtk::Button)>,
    /// The line of the file (from 0) Return goes to, and each line's.
    first: u64,
    numbers: Vec<u64>,
}

/// Where the keyboard is in a file's changes: on a hunk, or inside one on
/// a line, with the lines chosen from `anchor` to `cursor`.
struct Nav {
    hunks: Vec<NavHunk>,
    at: usize,
    inside: Option<(usize, usize)>,
    scroller: gtk::ScrolledWindow,
    file: PathBuf,
}

/// The blame being shown: of what, and how to read its text again.
#[derive(Clone)]
struct Blaming {
    generation: u64,
    workspace: u64,
    root: PathBuf,
    path: String,
    doc: u64,
    lines: Rc<dyn Fn() -> Vec<String>>,
}

/// How long after the text last changed blame is read again.
const REBLAME: std::time::Duration = std::time::Duration::from_millis(500);

/// Which changes of a file a diff is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Staged,
    Unstaged,
    /// What a commit did: nothing to act on.
    Commit,
}

impl GitView {
    /// A review page for `stack`, not yet shown.
    pub fn new(stack: &gtk::Stack, engine: &Shared) -> Self {
        let title = adw::WindowTitle::new("", "");
        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&title));
        let body = adw::Bin::new();
        body.set_vexpand(true);
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.set_content(Some(&body));
        header.set_show_start_title_buttons(false);
        header.set_show_end_title_buttons(false);
        let back = gtk::Button::with_label("Back to Editor");
        back.set_tooltip_text(Some("Return to the editor (Esc)"));
        header.pack_start(&back);
        view.add_css_class("drift-git-view");
        view.set_focusable(true);
        stack.add_named(&view, Some("git"));
        let this = Self {
            inner: Rc::new(Inner {
                page: view,
                focus: glib::WeakRef::new(),
                stack: stack.clone(),
                title,
                body,
                engine: engine.clone(),
                generation: Cell::new(0),
                goto: RefCell::new(None),
                blaming: RefCell::new(None),
                blame_line: Cell::new(0),
                reblame: RefCell::new(None),
                nav: RefCell::new(None),
                save_first: RefCell::new(None),
            }),
        };
        // The keyboard moves through a file's changes; Escape puts the
        // window away, back to the editor.
        let weak = Rc::downgrade(&this.inner);
        back.connect_clicked(move |_| {
            if let Some(inner) = weak.upgrade() {
                Self { inner }.close();
            }
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(&this.inner);
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(inner) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let view = Self { inner };
            if view.key(key, state) {
                return glib::Propagation::Stop;
            }
            if key == gtk::gdk::Key::Escape {
                view.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        this.inner.page.add_controller(keys);
        this
    }

    /// Calls `save` with a file's path before a conflict in it is settled.
    pub fn connect_save_first(&self, save: impl Fn(&std::path::Path) + 'static) {
        self.inner.save_first.replace(Some(Box::new(save)));
    }

    /// Calls `goto` when the view sends the person to a file's line.
    pub fn connect_goto(&self, goto: impl Fn(PathBuf, u64) + 'static) {
        self.inner.goto.replace(Some(Box::new(goto)));
    }

    /// Puts it away and lets go of it.
    pub fn destroy(&self) {
        self.close();
        self.inner.stack.remove(&self.inner.page);
    }

    /// Starts showing something new: its title, and a number that says
    /// whether it is still what is shown.
    fn start(&self, title: &str, subtitle: &str) -> u64 {
        let generation = self.inner.generation.get() + 1;
        self.inner.generation.set(generation);
        self.inner.nav.replace(None);
        self.inner.title.set_title(title);
        self.inner.title.set_subtitle(subtitle);
        if !self.showing() {
            let focus = self.inner.stack.root().and_then(|root| root.focus());
            self.inner.focus.set(focus.as_ref());
        }
        let waiting = gtk::Spinner::new();
        waiting.start();
        waiting.set_halign(gtk::Align::Center);
        waiting.set_valign(gtk::Align::Center);
        self.inner.body.set_child(Some(&waiting));
        self.inner.stack.set_visible_child(&self.inner.page);
        self.inner.page.grab_focus();
        generation
    }

    fn current(&self, generation: u64) -> bool {
        self.inner.generation.get() == generation
    }

    fn show_body(&self, generation: u64, child: &impl IsA<gtk::Widget>) {
        if self.current(generation) {
            self.inner.body.set_child(Some(child));
        }
    }

    /// Keep the proposal tied to the exact page we opened. Switching to
    /// another review or pressing Escape detaches it from later chat events.
    pub fn proposal(&self, page: Option<u64>, part: &drift_shell::review::Part) -> Option<u64> {
        if page.is_some_and(|id| !self.current(id) || !self.showing()) {
            return None;
        }
        let generation = page.unwrap_or_else(|| self.start("Review AI Change", &part.title()));
        self.inner.title.set_subtitle(&part.title());
        let view = gtk::TextView::builder()
            .editable(false)
            .monospace(true)
            .left_margin(14)
            .right_margin(14)
            .top_margin(12)
            .build();
        let buf = view.buffer();
        let colors = crate::config::colors();
        let tag = |index: usize| {
            let bg = colors.background.mixed(colors.palette[index], 0.16);
            let mark = gtk::TextTag::builder()
                .paragraph_background(bg.written())
                .build();
            buf.tag_table().add(&mark);
            mark
        };
        let minus = tag(1);
        let plus = tag(2);
        let mut end = buf.end_iter();
        for line in part.diff.split_inclusive('\n') {
            if line.starts_with("- ") {
                buf.insert_with_tags(&mut end, line, &[&minus]);
            } else if line.starts_with("+ ") {
                buf.insert_with_tags(&mut end, line, &[&plus]);
            } else {
                buf.insert(&mut end, line);
            }
        }
        view.update_property(&[gtk::accessible::Property::Label(&part.title())]);
        self.show_body(generation, &scrolled(&view));
        Some(generation)
    }

    pub fn close_proposal(&self, page: u64) {
        if self.current(page) {
            self.close();
        }
    }

    /// Review a rule check without losing the console's selection or evidence.
    pub fn show_repair(&self, workspace: u64, fingerprint: &str) {
        let generation = self.start("Preview Fix", "No file has changed");
        let engine = self.inner.engine.clone();
        let mut answer = match engine.run(
            "arch.start",
            json!({"workspace":workspace,"preview":fingerprint}),
        ) {
            Ok(data) => data,
            Err(error) => {
                self.show_body(generation, &dim(&error.to_string()));
                return;
            }
        };
        let query = json!({"check":answer["check"]});
        let Ok(change) =
            serde_json::from_value::<drift_shell::arch::Repair>(answer["preview"].take())
        else {
            let _ = engine.run("arch.cancel", query);
            self.show_body(
                generation,
                &dim("Cannot read the proposed line. Recheck rules."),
            );
            return;
        };
        let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
        body.set_margin_start(18);
        body.set_margin_end(18);
        body.set_margin_top(18);
        let status = gtk::Label::new(Some("Checking proposed line…"));
        status.set_wrap(true);
        status.set_xalign(0.);
        body.append(&status);
        for (text, style) in [
            (format!("{}:{}", change.file, change.line + 1), "heading"),
            (format!("− {}", change.before), "error"),
            (format!("+ {}", change.after), "success"),
            (
                format!(
                    "Approved example · {}:{}",
                    change.approved,
                    change.definition + 1
                ),
                "heading",
            ),
            (change.example, "monospace"),
        ] {
            let line = gtk::Label::new(Some(&text));
            line.set_selectable(true);
            line.set_xalign(0.);
            line.set_wrap(true);
            line.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            line.add_css_class("monospace");
            line.add_css_class(style);
            body.append(&line);
        }
        let copy = gtk::Button::with_label("Copy Proposed Line");
        copy.set_halign(gtk::Align::Start);
        copy.connect_clicked(move |button| button.clipboard().set_text(&change.after));
        body.append(&copy);
        body.append(&dim("Review imports and arguments. No file has changed."));
        self.show_body(generation, &scrolled(&body));
        let weak = Rc::downgrade(&self.inner);
        glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
            if weak
                .upgrade()
                .is_none_or(|inner| inner.generation.get() != generation)
            {
                let _ = engine.run("arch.cancel", query.clone());
                return glib::ControlFlow::Break;
            }
            match engine.run("arch.poll", query.clone()) {
                Err(error) => status.set_text(&error.to_string()),
                Ok(data) if data["done"] == true => {
                    status.set_text(drift_shell::arch::verification(&data))
                }
                Ok(data) => {
                    status.set_text(&format!(
                        "Checking {} of {} files…",
                        data["read"], data["files"]
                    ));
                    return glib::ControlFlow::Continue;
                }
            }
            glib::ControlFlow::Break
        });
    }

    // MARK: A file's changes

    /// Shows what has changed of the file at `path` (from the top of the
    /// repository at `root`): what is staged, then what is not. It is
    /// read again whenever the repository may have changed.
    pub fn show_changes(&self, workspace: u64, root: PathBuf, path: String) {
        let generation = self.start("Changes", &path);
        self.read_changes(generation, workspace, root.clone(), path.clone());
        let weak = Rc::downgrade(&self.inner);
        git::listen(workspace, move || {
            let Some(inner) = weak.upgrade() else {
                return false;
            };
            let view = Self { inner };
            if !view.current(generation) {
                return false;
            }
            if view.showing() {
                view.read_changes(generation, workspace, root.clone(), path.clone());
            }
            true
        });
    }

    fn read_changes(&self, generation: u64, workspace: u64, root: PathBuf, path: String) {
        // A file in conflict is shown a place at a time; any other, its
        // diffs.
        let weak = Rc::downgrade(&self.inner);
        git::ask(
            &self.inner.engine,
            "git.conflicts",
            json!({ "workspace": workspace, "path": path }),
            move |answer| {
                let Some(inner) = weak.upgrade() else { return };
                let view = Self { inner };
                if !view.current(generation) {
                    return;
                }
                let regions = answer
                    .ok()
                    .map(|answer| model::conflicts(&answer))
                    .unwrap_or_default();
                if regions.is_empty() {
                    view.inner.title.set_title("Changes");
                    view.read_diffs(generation, workspace, root, path);
                } else {
                    view.inner.title.set_title("Conflicts");
                    view.show_conflicts(generation, workspace, &root, &path, &regions);
                }
            },
        );
    }

    fn read_diffs(&self, generation: u64, workspace: u64, root: PathBuf, path: String) {
        let both: Rc<RefCell<[Option<Diff>; 2]>> = Rc::new(RefCell::new([None, None]));
        for (at, staged) in [(0, true), (1, false)] {
            let weak = Rc::downgrade(&self.inner);
            let both = Rc::clone(&both);
            let (root, path) = (root.clone(), path.clone());
            git::ask(
                &self.inner.engine,
                "git.diff",
                json!({ "workspace": workspace, "path": path, "staged": staged }),
                move |answer| {
                    let Some(inner) = weak.upgrade() else { return };
                    let diff = answer.map(|diff| Diff::new(&diff)).unwrap_or_default();
                    both.borrow_mut()[at] = Some(diff);
                    let [Some(staged), Some(unstaged)] = both.borrow().clone() else {
                        return;
                    };
                    let view = Self { inner };
                    let mut colored = [staged, unstaged];
                    view.color(&mut colored, &path);
                    let [staged, unstaged] = colored;
                    let column = gtk::Box::new(gtk::Orientation::Vertical, 10);
                    column.add_css_class("drift-diff");
                    let mut any = false;
                    let mut hunks = Vec::new();
                    for (diff, side, title) in [
                        (&staged, Side::Staged, "Staged"),
                        (&unstaged, Side::Unstaged, "Not Staged"),
                    ] {
                        if diff.hunks.is_empty() && !diff.binary {
                            continue;
                        }
                        any = true;
                        column.append(&section_title(title));
                        hunks.extend(view.diff_into(&column, diff, side, workspace, &root, &path));
                    }
                    if !any {
                        column.append(&dim("Nothing has changed in this file."));
                    }
                    let scroller = scrolled(&column);
                    view.show_body(generation, &scroller);
                    view.navigate(generation, hunks, scroller, root.join(&path));
                },
            );
        }
    }

    /// Shows the places in conflict of the file at `path`: ours, what was
    /// there before if git wrote it, and theirs, with buttons (and the
    /// keys O, T, and B) to take ours, theirs, or both, in the file on
    /// disk.
    fn show_conflicts(
        &self,
        generation: u64,
        workspace: u64,
        root: &std::path::Path,
        path: &str,
        regions: &[model::Conflict],
    ) {
        let column = gtk::Box::new(gtk::Orientation::Vertical, 10);
        column.add_css_class("drift-diff");
        column.append(&section_title(&if regions.len() == 1 {
            "1 place in conflict".to_owned()
        } else {
            format!("{} places in conflict", regions.len())
        }));
        let mut hunks = Vec::new();
        for (index, region) in regions.iter().enumerate() {
            let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            header.add_css_class("drift-hunk-header");
            let label = gtk::Label::new(Some(&format!("Line {}", region.start_line + 1)));
            label.set_xalign(0.0);
            label.set_hexpand(true);
            header.append(&label);
            let lines = gtk::ListBox::new();
            lines.set_selection_mode(gtk::SelectionMode::None);
            lines.add_css_class("drift-hunk");
            let mut numbers = Vec::new();
            let mut side = |title: &str, text: &[String], class: &str| {
                let heading = gtk::Label::new(Some(title));
                heading.set_xalign(0.0);
                heading.add_css_class("drift-conflict-side");
                lines.append(&heading);
                numbers.push(region.start_line);
                for line in text {
                    let label = gtk::Label::new(Some(line.trim_end_matches(['\n', '\r'])));
                    label.set_xalign(0.0);
                    label.add_css_class("drift-code");
                    let row = gtk::ListBoxRow::new();
                    row.set_child(Some(&label));
                    row.add_css_class(class);
                    lines.append(&row);
                    numbers.push(region.start_line);
                }
            };
            side(
                &format!("Ours: {}", region.ours_label),
                &region.ours,
                "drift-diff-added",
            );
            if let Some(base) = &region.base {
                side(
                    &format!("Before: {}", region.base_label.as_deref().unwrap_or("")),
                    base,
                    "drift-diff-context",
                );
            }
            side(
                &format!("Theirs: {}", region.theirs_label),
                &region.theirs,
                "drift-diff-removed",
            );
            let mut take = Vec::new();
            for (title, side, key) in [
                ("Take Ours", "ours", gtk::gdk::Key::o),
                ("Take Theirs", "theirs", gtk::gdk::Key::t),
                ("Take Both", "both", gtk::gdk::Key::b),
            ] {
                let button = gtk::Button::with_label(title);
                button.add_css_class("flat");
                button.set_tooltip_text(key.to_upper().name().as_deref());
                let weak = Rc::downgrade(&self.inner);
                let (path, key_of) = (path.to_owned(), region.key.clone());
                let whole = root.join(&path);
                button.connect_clicked(move |_| {
                    let Some(inner) = weak.upgrade() else { return };
                    if let Some(save) = inner.save_first.borrow().as_ref() {
                        save(&whole);
                    }
                    gitui::act(
                        &inner.page,
                        &inner.engine,
                        "git.resolve_region",
                        json!({
                            "workspace": workspace, "path": path, "region": index,
                            "key": key_of, "take": side,
                        }),
                        |_| {},
                    );
                });
                header.append(&button);
                take.push((key, button));
            }
            let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
            frame.append(&header);
            frame.append(&lines);
            column.append(&frame);
            hunks.push(NavHunk {
                frame,
                lines,
                toggle: None,
                discard: None,
                take,
                first: region.start_line,
                numbers,
            });
        }
        let scroller = scrolled(&column);
        self.show_body(generation, &scroller);
        self.navigate(generation, hunks, scroller, root.join(path));
    }

    /// Puts the keyboard on the hunks just shown: on the one it was on
    /// before they were read again, or the first.
    fn navigate(
        &self,
        generation: u64,
        hunks: Vec<NavHunk>,
        scroller: gtk::ScrolledWindow,
        file: PathBuf,
    ) {
        if !self.current(generation) {
            return;
        }
        let at = self
            .inner
            .nav
            .borrow()
            .as_ref()
            .map_or(0, |nav| nav.at)
            .min(hunks.len().saturating_sub(1));
        self.inner.nav.replace(Some(Nav {
            hunks,
            at,
            inside: None,
            scroller,
            file,
        }));
        self.mark();
    }

    /// Draws where the keyboard is: the hunk it is on, and in it the lines
    /// chosen; and keeps that in sight.
    fn mark(&self) {
        let nav = self.inner.nav.borrow();
        let Some(nav) = nav.as_ref() else { return };
        for (index, hunk) in nav.hunks.iter().enumerate() {
            if index == nav.at {
                hunk.frame.add_css_class("drift-hunk-current");
            } else {
                hunk.frame.remove_css_class("drift-hunk-current");
            }
            if index == nav.at && nav.inside.is_none() {
                hunk.lines.unselect_all();
            }
        }
        let Some(hunk) = nav.hunks.get(nav.at) else {
            return;
        };
        let target: gtk::Widget = match nav.inside {
            Some((anchor, cursor)) => {
                hunk.lines.unselect_all();
                for line in anchor.min(cursor)..=anchor.max(cursor) {
                    if let Some(row) = hunk.lines.row_at_index(i32::try_from(line).unwrap_or(0)) {
                        hunk.lines.select_row(Some(&row));
                    }
                }
                hunk.lines
                    .row_at_index(i32::try_from(cursor).unwrap_or(0))
                    .map_or_else(|| hunk.frame.clone().upcast(), Cast::upcast)
            }
            None => hunk.frame.clone().upcast(),
        };
        reveal(&nav.scroller, &target);
    }

    /// Acts on a key pressed while a file's changes are shown. Whether it
    /// was taken.
    fn key(&self, key: gtk::gdk::Key, state: gtk::gdk::ModifierType) -> bool {
        use gtk::gdk::Key;
        let shift = state.contains(gtk::gdk::ModifierType::SHIFT_MASK);
        let mut acted: Option<gtk::Button> = None;
        let mut goto: Option<(PathBuf, u64)> = None;
        {
            let mut guard = self.inner.nav.borrow_mut();
            let Some(nav) = guard.as_mut() else {
                return false;
            };
            if nav.hunks.is_empty() {
                return false;
            }
            let count = nav.hunks[nav.at].lines.observe_children().n_items() as usize;
            match (key, nav.inside) {
                (Key::Down, None) => nav.at = (nav.at + 1).min(nav.hunks.len() - 1),
                (Key::Up, None) => nav.at = nav.at.saturating_sub(1),
                (Key::Right, None) if nav.hunks[nav.at].toggle.is_some() => {
                    // Into the hunk, at its first change.
                    let first = first_change(&nav.hunks[nav.at].lines);
                    nav.inside = Some((first, first));
                }
                (Key::Down, Some((anchor, cursor))) => {
                    let cursor = (cursor + 1).min(count.saturating_sub(1));
                    nav.inside = Some((if shift { anchor } else { cursor }, cursor));
                }
                (Key::Up, Some((anchor, cursor))) => {
                    let cursor = cursor.saturating_sub(1);
                    nav.inside = Some((if shift { anchor } else { cursor }, cursor));
                }
                (Key::Left | Key::Escape, Some(_)) => nav.inside = None,
                (Key::space, _) => acted = nav.hunks[nav.at].toggle.clone(),
                (Key::Delete | Key::BackSpace | Key::KP_Delete, _) => {
                    acted = nav.hunks[nav.at].discard.clone();
                }
                (Key::Return | Key::KP_Enter, inside) => {
                    let hunk = &nav.hunks[nav.at];
                    let line = inside
                        .and_then(|(_, cursor)| hunk.numbers.get(cursor).copied())
                        .unwrap_or(hunk.first);
                    goto = Some((nav.file.clone(), line));
                }
                (other, _) => {
                    let hunk = &nav.hunks[nav.at];
                    match hunk.take.iter().find(|(key, _)| *key == other.to_lower()) {
                        Some((_, button)) => acted = Some(button.clone()),
                        None => return false,
                    }
                }
            }
        }
        if let Some(button) = acted {
            button.emit_clicked();
            return true;
        }
        if let Some((file, line)) = goto {
            if let Some(go) = self.inner.goto.borrow().as_ref() {
                go(file, line);
            }
            return true;
        }
        self.mark();
        true
    }

    /// Colors the lines of `diffs`, of the file `path`, as the editor
    /// colors its language: each side of the changes as a text of its own.
    fn color(&self, diffs: &mut [Diff], path: &str) {
        let name = path.rsplit('/').next().unwrap_or(path);
        let engine = self.inner.engine.clone();
        diff_colors::color(diffs, |text| {
            if text.len() > MOST_COLORED {
                return Vec::new();
            }
            crate::flow::history::colored(&engine, text, name)
                .unwrap_or_default()
                .into_iter()
                .map(|line| {
                    line.into_iter()
                        .map(|(start, end, role)| (start, end, role.to_owned()))
                        .collect()
                })
                .collect()
        });
    }

    /// Adds the hunks of `diff` to `column`, with buttons as `side` says.
    fn diff_into(
        &self,
        column: &gtk::Box,
        diff: &Diff,
        side: Side,
        workspace: u64,
        root: &std::path::Path,
        path: &str,
    ) -> Vec<NavHunk> {
        let mut hunks = Vec::new();
        if diff.binary {
            column.append(&dim("A binary file: nothing to show."));
            return hunks;
        }
        for (index, hunk) in diff.hunks.iter().enumerate() {
            let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            header.add_css_class("drift-hunk-header");
            let label = gtk::Label::new(Some(&hunk.header));
            label.set_xalign(0.0);
            label.set_hexpand(true);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            header.append(&label);
            let lines = gtk::ListBox::new();
            lines.set_selection_mode(gtk::SelectionMode::Multiple);
            lines.set_activate_on_single_click(false);
            lines.add_css_class("drift-hunk");
            for line in &hunk.lines {
                lines.append(&line_row(line));
            }
            // A double click goes to the line in the file.
            let first_new = hunk.lines.iter().find_map(|line| line.new).unwrap_or(1);
            let numbers: Vec<u64> = hunk
                .lines
                .iter()
                .map(|line| line.new.or(line.old).unwrap_or(first_new))
                .collect();
            let first = hunk
                .lines
                .iter()
                .find(|line| line.kind != LineKind::Context)
                .and_then(|line| line.new.or(line.old))
                .unwrap_or(first_new)
                .saturating_sub(1);
            let zero_based: Vec<u64> = numbers.iter().map(|at| at.saturating_sub(1)).collect();
            let weak = Rc::downgrade(&self.inner);
            let whole = root.join(path);
            lines.connect_row_activated(move |_, row| {
                let Some(inner) = weak.upgrade() else { return };
                let line = usize::try_from(row.index())
                    .ok()
                    .and_then(|at| numbers.get(at))
                    .copied()
                    .unwrap_or(1);
                if let Some(goto) = inner.goto.borrow().as_ref() {
                    goto(whole.clone(), line.saturating_sub(1));
                }
            });

            let mut buttons: Vec<(&str, &'static str, &'static str, bool)> = Vec::new();
            match side {
                Side::Staged => {
                    buttons.push(("Unstage", "git.unstage_hunk", "git.unstage_lines", false))
                }
                Side::Unstaged if diff.untracked => {
                    buttons.push(("Stage File", "git.stage", "git.stage", false));
                }
                Side::Unstaged => {
                    buttons.push(("Discard", "git.discard_hunk", "git.discard_lines", true));
                    buttons.push(("Stage", "git.stage_hunk", "git.stage_lines", false));
                }
                Side::Commit => {}
            }
            let model_hunk = Rc::new(hunk.clone());
            let (mut toggle, mut discard) = (None, None);
            for (title, whole_hunk, some_lines, destructive) in buttons {
                let button = gtk::Button::with_label(title);
                button.add_css_class("flat");
                if destructive {
                    button.add_css_class("destructive-action");
                }
                button.set_tooltip_text(Some(
                    "The whole hunk, or only the lines chosen in it, if some are",
                ));
                let (engine, path, list, hunk) = (
                    self.inner.engine.clone(),
                    path.to_owned(),
                    lines.clone(),
                    Rc::clone(&model_hunk),
                );
                let parent = self.inner.page.clone();
                let review = diff.review.clone();
                button.connect_clicked(move |_| {
                    if whole_hunk == "git.stage" {
                        gitui::act(
                            &parent,
                            &engine,
                            "git.stage",
                            json!({ "workspace": workspace, "paths": [path], "review":review }),
                            |_| {},
                        );
                        return;
                    }
                    let chosen: Vec<usize> = list
                        .selected_rows()
                        .iter()
                        .filter_map(|row| usize::try_from(row.index()).ok())
                        .collect();
                    let changed = model::changed_lines(&hunk, &chosen);
                    let mut args = json!({ "workspace": workspace, "path": path, "hunk": index, "review":review });
                    let name = if changed.is_empty() {
                        whole_hunk
                    } else {
                        args["lines"] = json!(changed);
                        some_lines
                    };
                    gitui::act(&parent, &engine, name, args, |_| {});
                });
                header.append(&button);
                if destructive {
                    discard = Some(button);
                } else {
                    toggle = Some(button);
                }
            }
            let stage = toggle.as_ref().map(|b| b.downgrade());
            let remove = discard.as_ref().map(|b| b.downgrade());
            let path_to_copy = path.to_owned();
            crate::menus::row_actions(&lines, move |menu, row| {
                let selected = row.is_selected()
                    && row
                        .parent()
                        .and_downcast::<gtk::ListBox>()
                        .is_some_and(|list| {
                            list.selected_rows().iter().any(|r| {
                                model_hunk
                                    .lines
                                    .get(r.index() as usize)
                                    .is_some_and(|l| l.kind != LineKind::Context)
                            })
                        });
                let action = |button: &glib::WeakRef<gtk::Button>, title: &str| {
                    let button = button.clone();
                    menu.add(title, move |row| {
                        if !selected && let Some(list) = row.parent().and_downcast::<gtk::ListBox>()
                        {
                            list.unselect_all();
                        }
                        if let Some(button) = button.upgrade() {
                            button.emit_clicked();
                        }
                    });
                };
                if let Some(button) = &stage {
                    let verb = button.upgrade().and_then(|b| b.label()).unwrap_or_default();
                    let label = if verb == "Stage File" {
                        verb.to_string()
                    } else {
                        format!("{verb} {}", if selected { "Lines" } else { "Hunk" })
                    };
                    action(button, &label);
                }
                menu.open("Open Source");
                menu.copy("Copy Relative Path", path_to_copy.clone());
                if let Some(button) = &remove {
                    action(
                        button,
                        if selected {
                            "Discard Lines..."
                        } else {
                            "Discard Hunk..."
                        },
                    );
                }
            });
            let hunk_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
            hunk_box.append(&header);
            hunk_box.append(&lines);
            column.append(&hunk_box);
            hunks.push(NavHunk {
                frame: hunk_box,
                lines,
                toggle,
                discard,
                take: Vec::new(),
                first,
                numbers: zero_based,
            });
        }
        hunks
    }

    // MARK: A commit

    /// Shows the commit `commit`: its message, who made it and when, and
    /// the files it changed; a click on a file shows what it did to it.
    pub fn show_commit(&self, workspace: u64, root: PathBuf, commit: String) {
        let generation = self.start("Commit", model::short(&commit));
        let details = gtk::Box::new(gtk::Orientation::Vertical, 8);
        self.commit_into(&details, workspace, root, commit);
        self.show_body(generation, &scrolled(&details));
    }

    /// Fills `details` with the commit `commit`, once git answers.
    fn commit_into(&self, details: &gtk::Box, workspace: u64, root: PathBuf, commit: String) {
        while let Some(child) = details.first_child() {
            details.remove(&child);
        }
        details.add_css_class("drift-commit");
        let weak = Rc::downgrade(&self.inner);
        let into = details.clone();
        git::ask(
            &self.inner.engine,
            "git.show",
            json!({ "workspace": workspace, "commit": commit }),
            move |answer| {
                let Some(inner) = weak.upgrade() else { return };
                let view = Self { inner };
                let answer = match answer {
                    Ok(answer) => answer,
                    Err(error) => {
                        into.append(&dim(&model::refusal(&error)));
                        return;
                    }
                };
                let shown = model::shown(&answer);
                let meta = gtk::Label::new(Some(&format!(
                    "{}  {}  {}{}",
                    model::short(&shown.commit.id),
                    shown.commit.author,
                    model::day(shown.commit.time, gitui::now()),
                    if shown.commit.refs.is_empty() {
                        String::new()
                    } else {
                        format!("  ({})", shown.commit.refs.join(", "))
                    }
                )));
                meta.set_xalign(0.0);
                meta.set_selectable(true);
                meta.add_css_class("dim-label");
                into.append(&meta);
                let message = gtk::Label::new(Some(&shown.message));
                message.set_xalign(0.0);
                message.set_wrap(true);
                message.set_selectable(true);
                message.add_css_class("drift-commit-message");
                into.append(&message);
                let files = gtk::ListBox::new();
                files.add_css_class("drift-commit-files");
                for (path, letter) in &shown.files {
                    let line = gtk::Label::new(Some(&format!("{letter}  {path}")));
                    line.set_xalign(0.0);
                    files.append(&line);
                }
                into.append(&files);
                let diff_area = gtk::Box::new(gtk::Orientation::Vertical, 10);
                into.append(&diff_area);
                let paths: Vec<String> = shown.files.iter().map(|(path, _)| path.clone()).collect();
                let id = shown.commit.id.clone();
                let weak = Rc::downgrade(&view.inner);
                let file_paths = paths.clone();
                crate::menus::row_actions(&files, move |menu, row| {
                    if let Some(path) = file_paths.get(row.index() as usize) {
                        menu.open("Review Changes");
                        menu.copy("Copy Relative Path", path.clone());
                    }
                });
                files.connect_row_activated(move |_, row| {
                    let Some(inner) = weak.upgrade() else { return };
                    let Some(path) = usize::try_from(row.index())
                        .ok()
                        .and_then(|at| paths.get(at))
                        .cloned()
                    else {
                        return;
                    };
                    let view = Self { inner };
                    let area = diff_area.clone();
                    let root = root.clone();
                    let weak = Rc::downgrade(&view.inner);
                    git::ask(
                        &view.inner.engine,
                        "git.diff",
                        json!({ "workspace": workspace, "path": path, "commit": id }),
                        move |answer| {
                            let Some(inner) = weak.upgrade() else { return };
                            while let Some(child) = area.first_child() {
                                area.remove(&child);
                            }
                            area.append(&section_title(&path));
                            match answer {
                                Ok(diff) => {
                                    let view = Self { inner };
                                    let mut colored = [Diff::new(&diff)];
                                    view.color(&mut colored, &path);
                                    drop(view.diff_into(
                                        &area,
                                        &colored[0],
                                        Side::Commit,
                                        workspace,
                                        &root,
                                        &path,
                                    ));
                                }
                                Err(error) => area.append(&dim(&model::refusal(&error))),
                            }
                        },
                    );
                });
            },
        );
    }

    // MARK: Blame

    /// Shows the lines of the file at `path` (from the top of the
    /// repository at `root`), each beside the commit that last changed
    /// it, in runs. `doc` is the open document they are, saved or not,
    /// and `lines` reads its text, a line to an entry. It is read again a
    /// moment after the text changes ([`Self::edited`]). It opens on
    /// line `line` (from 0), the caret's, chosen and in sight.
    pub fn show_blame(
        &self,
        workspace: u64,
        root: PathBuf,
        path: String,
        doc: u64,
        line: u64,
        lines: Rc<dyn Fn() -> Vec<String>>,
    ) {
        let generation = self.start("Blame", &path);
        self.inner.blame_line.set(line);
        let blaming = Blaming {
            generation,
            workspace,
            root,
            path,
            doc,
            lines,
        };
        self.inner.blaming.replace(Some(blaming.clone()));
        self.read_blame(blaming);
    }

    /// Whether blame of `doc` is what is shown, in sight.
    pub fn shows_blame_of(&self, doc: u64) -> bool {
        self.showing()
            && self
                .inner
                .blaming
                .borrow()
                .as_ref()
                .is_some_and(|blaming| blaming.doc == doc && self.current(blaming.generation))
    }

    pub fn showing(&self) -> bool {
        self.inner.stack.visible_child_name().as_deref() == Some("git")
    }

    /// Ignore late replies and return to the same live editor.
    pub fn close(&self) {
        if !self.showing() {
            return;
        }
        self.inner.generation.set(self.inner.generation.get() + 1);
        self.inner.nav.replace(None);
        self.inner.blaming.replace(None);
        self.inner.stack.set_visible_child_name("editing");
        self.inner.body.set_child(gtk::Widget::NONE);
        if let Some(focus) = self.inner.focus.upgrade() {
            focus.grab_focus();
        }
    }

    /// The text of `doc` has changed: blame of it, if that is shown, is
    /// read again a moment after it last does.
    pub fn edited(&self, doc: u64) {
        let Some(blaming) = self.inner.blaming.borrow().clone() else {
            return;
        };
        if blaming.doc != doc || !self.current(blaming.generation) {
            return;
        }
        if let Some(waiting) = self.inner.reblame.take() {
            waiting.remove();
        }
        let weak = Rc::downgrade(&self.inner);
        let id = glib::timeout_add_local_once(REBLAME, move || {
            let Some(inner) = weak.upgrade() else { return };
            inner.reblame.replace(None);
            let view = Self { inner };
            if view.current(blaming.generation) && view.showing() {
                view.read_blame(blaming);
            }
        });
        self.inner.reblame.replace(Some(id));
    }

    fn read_blame(&self, blaming: Blaming) {
        let Blaming {
            generation,
            workspace,
            root,
            path,
            doc,
            lines,
        } = blaming;
        let lines = lines();
        let weak = Rc::downgrade(&self.inner);
        let whole = root.join(&path);
        git::ask(
            &self.inner.engine,
            "git.blame",
            json!({ "workspace": workspace, "path": path, "doc": doc }),
            move |answer| {
                let Some(inner) = weak.upgrade() else { return };
                let view = Self { inner };
                let answer = match answer {
                    Ok(answer) => answer,
                    Err(error) => {
                        view.show_body(generation, &dim(&model::refusal(&error)));
                        return;
                    }
                };
                let runs = model::blame_runs(&answer);
                let list = gtk::ListBox::new();
                list.add_css_class("drift-blame");
                list.set_selection_mode(gtk::SelectionMode::Browse);
                // Each row's line, none for a run's heading; and the run's
                // commit.
                let mut rows: Vec<(Option<u64>, String)> = Vec::new();
                let now = gitui::now();
                for run in &runs {
                    let heading = gtk::Label::new(Some(&run.heading(now)));
                    heading.set_xalign(0.0);
                    heading.set_ellipsize(gtk::pango::EllipsizeMode::End);
                    heading.add_css_class("drift-blame-run");
                    list.append(&heading);
                    rows.push((None, run.commit.clone()));
                    for line in run.first..run.first + run.count {
                        let text = lines
                            .get(usize::try_from(line).unwrap_or(usize::MAX))
                            .map_or("", String::as_str);
                        let label = gtk::Label::new(Some(&format!("{:>5}  {text}", line + 1)));
                        label.set_xalign(0.0);
                        label.add_css_class("drift-code");
                        list.append(&label);
                        rows.push((Some(line), run.commit.clone()));
                    }
                }
                // The line chosen (the caret's at first) is chosen again,
                // or the last if the text is shorter now.
                let chosen = view.inner.blame_line.get();
                let at = rows
                    .iter()
                    .position(|(line, _)| *line == Some(chosen))
                    .or_else(|| rows.iter().rposition(|(line, _)| line.is_some()));
                let lines_of: Vec<Option<u64>> = rows.iter().map(|(line, _)| *line).collect();
                // Return or a double click on a line goes to it; on a
                // run's heading, shows its commit.
                let weak = Rc::downgrade(&view.inner);
                let root_for = root.clone();
                list.connect_row_activated(move |_, row| {
                    let Some(inner) = weak.upgrade() else { return };
                    let Some((line, commit)) = usize::try_from(row.index())
                        .ok()
                        .and_then(|at| rows.get(at))
                        .cloned()
                    else {
                        return;
                    };
                    match line {
                        Some(line) => {
                            if let Some(goto) = inner.goto.borrow().as_ref() {
                                goto(whole.clone(), line);
                            }
                        }
                        None if commit.chars().any(|c| c != '0') => {
                            Self { inner }.show_commit(workspace, root_for.clone(), commit);
                        }
                        None => {}
                    }
                });
                // Read again, it stays where it was scrolled to.
                let was = view
                    .inner
                    .body
                    .child()
                    .and_downcast::<gtk::ScrolledWindow>()
                    .filter(|old| {
                        old.child()
                            .is_some_and(|child| child.has_css_class("drift-blame"))
                    })
                    .map(|old| old.vadjustment().value());
                let weak = Rc::downgrade(&view.inner);
                list.connect_row_selected(move |_, row| {
                    let Some(inner) = weak.upgrade() else { return };
                    if let Some(line) = row
                        .and_then(|row| usize::try_from(row.index()).ok())
                        .and_then(|at| lines_of.get(at).copied().flatten())
                    {
                        inner.blame_line.set(line);
                    }
                });
                let scroller = scrolled(&list);
                view.show_body(generation, &scroller);
                let row = at.and_then(|at| list.row_at_index(i32::try_from(at).ok()?));
                if let Some(row) = &row {
                    list.select_row(Some(row));
                    row.grab_focus();
                }
                match was {
                    Some(was) => {
                        glib::idle_add_local_once(move || scroller.vadjustment().set_value(was));
                    }
                    // Shown first: the line in sight, a third of the way
                    // down, once the list is laid out.
                    None => {
                        if let Some(row) = row {
                            glib::idle_add_local_once(move || {
                                let Some(bounds) = row.compute_bounds(
                                    &scroller.child().unwrap_or_else(|| row.clone().upcast()),
                                ) else {
                                    return;
                                };
                                let adjustment = scroller.vadjustment();
                                let page = adjustment.page_size();
                                adjustment.set_value(f64::from(bounds.y()) - page / 3.0);
                            });
                        }
                    }
                }
            },
        );
    }

    // MARK: History

    /// Shows the log, of every branch (or only the commits that changed
    /// `path`), newest first, with the commit chosen in it below. More is
    /// read as its end is scrolled near.
    pub fn show_history(&self, workspace: u64, root: PathBuf, path: Option<String>) {
        let generation = self.start(
            if path.is_some() {
                "File History"
            } else {
                "History"
            },
            path.as_deref().unwrap_or(""),
        );
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Browse);
        list.add_css_class("drift-log");
        let scroller = scrolled(&list);
        let details = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let paned = gtk::Paned::new(gtk::Orientation::Vertical);
        paned.set_start_child(Some(&scroller));
        paned.set_end_child(Some(&scrolled(&details)));
        paned.set_position(340);
        self.show_body(generation, &paned);

        let ids: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        // The graph beside each commit, of every branch only: a file's
        // history leaves out the commits between. All as wide as the
        // widest row read.
        let graph = path.is_none().then(|| Rc::new(Graph::default()));
        let reading = Rc::new(Cell::new(false));
        let ended = Rc::new(Cell::new(false));
        let waiting = Rc::new(RefCell::new(Value::Array(Vec::new())));
        let more: Rc<dyn Fn()> = {
            let weak = Rc::downgrade(&self.inner);
            let (list, ids, reading, ended, waiting, graph) = (
                list.clone(),
                Rc::clone(&ids),
                Rc::clone(&reading),
                Rc::clone(&ended),
                Rc::clone(&waiting),
                graph.clone(),
            );
            Rc::new(move || {
                let Some(inner) = weak.upgrade() else { return };
                if reading.get() || ended.get() {
                    return;
                }
                reading.set(true);
                let mut args = json!({
                    "workspace": workspace,
                    "count": PAGE,
                    "skip": ids.borrow().len(),
                    "all": path.is_none(),
                    "waiting": waiting.borrow().clone(),
                });
                if let Some(path) = &path {
                    args["path"] = json!(path);
                }
                let (list, ids, reading, ended, waiting, graph) = (
                    list.clone(),
                    Rc::clone(&ids),
                    Rc::clone(&reading),
                    Rc::clone(&ended),
                    Rc::clone(&waiting),
                    graph.clone(),
                );
                git::ask(&inner.engine, "git.log", args, move |answer| {
                    reading.set(false);
                    let Ok(answer) = answer else {
                        ended.set(true);
                        return;
                    };
                    let commits = model::commits(&answer);
                    if (commits.len() as u64) < PAGE {
                        ended.set(true);
                    }
                    waiting.replace(answer.get("waiting").cloned().unwrap_or(Value::Null));
                    let now = gitui::now();
                    let first_page = ids.borrow().is_empty();
                    let rows = model::graph(&answer);
                    for (at, commit) in commits.into_iter().enumerate() {
                        let line = commit_row(&commit, now);
                        if let Some(graph) = &graph {
                            let row = rows.get(at).cloned().unwrap_or_default();
                            line.prepend(&graph.area(row));
                        }
                        list.append(&line);
                        ids.borrow_mut().push(commit.id);
                    }
                    if first_page && let Some(first) = list.row_at_index(0) {
                        list.select_row(Some(&first));
                    }
                });
            })
        };
        more();
        let reading_more = Rc::clone(&more);
        scroller.connect_edge_reached(move |_, edge| {
            if edge == gtk::PositionType::Bottom {
                reading_more();
            }
        });
        // Return goes to the commit's files, where Return on one shows
        // what the commit did to it.
        let hashes = ids.clone();
        crate::menus::row_actions(&list, move |menu, row| {
            if let Some(hash) = hashes.borrow().get(row.index() as usize) {
                menu.open("Review Commit");
                menu.copy("Copy Commit Hash", hash.clone());
            }
        });
        let files_of = details.clone();
        list.connect_row_activated(move |_, _| {
            let mut child = files_of.first_child();
            while let Some(widget) = child {
                if let Some(files) = widget.downcast_ref::<gtk::ListBox>()
                    && files.has_css_class("drift-commit-files")
                {
                    if let Some(first) = files.row_at_index(0) {
                        files.select_row(Some(&first));
                        first.grab_focus();
                    }
                    return;
                }
                child = widget.next_sibling();
            }
        });
        let weak = Rc::downgrade(&self.inner);
        list.connect_row_selected(move |_, row| {
            let Some(inner) = weak.upgrade() else { return };
            let Some(id) = row
                .and_then(|row| usize::try_from(row.index()).ok())
                .and_then(|at| ids.borrow().get(at).cloned())
            else {
                return;
            };
            Self { inner }.commit_into(&details, workspace, root.clone(), id);
        });
    }
}

/// The graph of a log, a drawing beside each commit: a dot for the
/// commit, its lines of history coming down into it and going on from it.
#[derive(Default)]
struct Graph {
    /// The most columns a row read needs.
    columns: Cell<usize>,
    /// Each row's drawing, to widen when a wider row is read.
    areas: RefCell<Vec<gtk::DrawingArea>>,
}

/// How wide a column of the graph is.
const LANE: f64 = 14.0;

impl Graph {
    /// The drawing of `row`.
    fn area(&self, row: model::GraphRow) -> gtk::DrawingArea {
        let area = gtk::DrawingArea::new();
        area.set_vexpand(true);
        area.set_valign(gtk::Align::Fill);
        area.add_css_class("drift-graph");
        let colors = crate::config::colors();
        // The ANSI colors that are not black or white, round.
        let palette: Vec<Rgb> = [4, 2, 5, 3, 6, 1, 12, 10, 13, 11, 14, 9]
            .iter()
            .map(|&at| colors.palette[at])
            .collect();
        let color = move |column: usize| palette[column % palette.len()];
        let wide = row.width();
        area.set_draw_func(move |_, cairo, _, height| {
            let height = f64::from(height);
            let x = |column: usize| 6.0 + (column as f64 + 0.5) * LANE;
            let y = |level: model::Level| match level {
                model::Level::Top => 0.0,
                model::Level::Middle => height / 2.0,
                model::Level::Bottom => height,
            };
            cairo.set_line_width(1.5);
            let paint = |cairo: &gtk::cairo::Context, rgb: Rgb| {
                cairo.set_source_rgb(
                    f64::from(rgb.r) / 255.0,
                    f64::from(rgb.g) / 255.0,
                    f64::from(rgb.b) / 255.0,
                );
            };
            for stroke in row.strokes() {
                let (from_x, from_y) = (x(stroke.from.0), y(stroke.from.1));
                let (to_x, to_y) = (x(stroke.to.0), y(stroke.to.1));
                cairo.move_to(from_x, from_y);
                if (from_x - to_x).abs() < f64::EPSILON {
                    cairo.line_to(to_x, to_y);
                } else {
                    let half = (to_y - from_y) / 2.0;
                    cairo.curve_to(from_x, from_y + half, to_x, to_y - half, to_x, to_y);
                }
                paint(cairo, color(stroke.color_column()));
                let _ = cairo.stroke();
            }
            paint(cairo, color(row.column));
            cairo.arc(x(row.column), height / 2.0, 3.5, 0.0, std::f64::consts::TAU);
            let _ = cairo.fill();
        });
        if wide > self.columns.get() {
            self.columns.set(wide);
            for each in self.areas.borrow().iter() {
                each.set_content_width(Self::width(wide));
            }
        }
        area.set_content_width(Self::width(self.columns.get()));
        self.areas.borrow_mut().push(area.clone());
        area
    }

    fn width(columns: usize) -> i32 {
        i32::try_from(columns).unwrap_or(1) * LANE as i32 + 10
    }
}

fn commit_row(commit: &model::Commit, now: i64) -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let id = gtk::Label::new(Some(model::short(&commit.id)));
    id.add_css_class("drift-code");
    id.add_css_class("dim-label");
    line.append(&id);
    for name in &commit.refs {
        let badge = gtk::Label::new(Some(name.trim_start_matches("HEAD -> ")));
        badge.add_css_class("drift-ref");
        line.append(&badge);
    }
    let subject = gtk::Label::new(Some(&commit.subject));
    subject.set_xalign(0.0);
    subject.set_hexpand(true);
    subject.set_ellipsize(gtk::pango::EllipsizeMode::End);
    line.append(&subject);
    let who = gtk::Label::new(Some(&format!(
        "{}  {}",
        commit.author,
        model::day(commit.time, now)
    )));
    who.add_css_class("dim-label");
    line.append(&who);
    line
}

fn line_row(line: &model::DiffLine) -> gtk::ListBoxRow {
    let number = |at: Option<u64>| at.map_or_else(|| "     ".to_owned(), |at| format!("{at:>5}"));
    let sign = match line.kind {
        LineKind::Added => '+',
        LineKind::Removed => '-',
        LineKind::Context => ' ',
    };
    let mut markup = format!(
        "<span alpha=\"55%\">{} {}</span> {sign} ",
        number(line.old),
        number(line.new)
    );
    // Each line in its language's colors, what changed in it marked
    // behind in the side's color, as the Mac draws a line.
    let theme = crate::config::colors();
    let tint = match line.kind {
        LineKind::Added => theme.palette[2],
        LineKind::Removed => theme.palette[1],
        LineKind::Context => theme.foreground,
    };
    markup.push_str(&diff_colors::markup(
        &line.text,
        &line.colors,
        &line.within,
        &theme,
        tint,
    ));
    let label = gtk::Label::new(None);
    label.set_markup(&markup);
    label.set_xalign(0.0);
    label.add_css_class("drift-code");
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&label));
    row.add_css_class(match line.kind {
        LineKind::Added => "drift-diff-added",
        LineKind::Removed => "drift-diff-removed",
        LineKind::Context => "drift-diff-context",
    });
    row
}

/// The first of a hunk's lines that is a change, from 0.
fn first_change(lines: &gtk::ListBox) -> usize {
    let mut at = 0;
    while let Some(row) = lines.row_at_index(i32::try_from(at).unwrap_or(i32::MAX)) {
        if row.has_css_class("drift-diff-added") || row.has_css_class("drift-diff-removed") {
            return at;
        }
        at += 1;
    }
    0
}

/// Scrolls `scroller` so that `widget`, inside it, is in sight.
fn reveal(scroller: &gtk::ScrolledWindow, widget: &gtk::Widget) {
    let Some(child) = scroller.child() else {
        return;
    };
    let Some(bounds) = widget.compute_bounds(&child) else {
        return;
    };
    let adjustment = scroller.vadjustment();
    let (top, bottom) = (
        f64::from(bounds.y()),
        f64::from(bounds.y() + bounds.height()),
    );
    let (shown, page) = (adjustment.value(), adjustment.page_size());
    if top < shown {
        adjustment.set_value(top - 8.0);
    } else if bottom > shown + page {
        adjustment.set_value((bottom - page + 8.0).min(top - 8.0));
    }
}

fn section_title(title: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(title));
    label.set_xalign(0.0);
    label.add_css_class("drift-git-section");
    label
}

fn dim(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("dim-label");
    label.set_wrap(true);
    label.set_margin_top(18);
    label
}

fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_vexpand(true);
    scroller.set_child(Some(child));
    scroller
}

/// The git views' colors: added and removed lines on the theme's green and
/// red, faintly, as the Mac's.
pub fn style(theme: &ThemeColors) -> String {
    let hex = |color: Rgb| format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
    let added = hex(theme.palette[2]);
    let removed = hex(theme.palette[1]);
    let rule = hex(theme.foreground.mixed(theme.background, 0.85));
    let raised = hex(theme.background.mixed(theme.foreground, 0.06));
    format!(
        ".drift-code {{ font-family: monospace; font-size: 0.92em; }}
         .drift-diff, .drift-commit {{ margin: 12px; }}
         .drift-hunk {{ background: none; border: 1px solid {rule}; border-radius: 0 0 6px 6px; }}
         .drift-hunk row {{ padding: 0 6px; min-height: 0; }}
         .drift-hunk-header {{ background-color: {raised}; border: 1px solid {rule};
            border-bottom: none; border-radius: 6px 6px 0 0; padding: 2px 8px;
            font-family: monospace; font-size: 0.88em; }}
         row.drift-diff-added {{ background-color: alpha({added}, 0.16); }}
         row.drift-diff-removed {{ background-color: alpha({removed}, 0.16); }}
         .drift-hunk row:selected {{ background-color: alpha(@accent_bg_color, 0.35); }}
         .drift-hunk-current > .drift-hunk-header {{ border-color: @accent_color; }}
         .drift-hunk-current > .drift-hunk {{ border-color: @accent_color; }}
         .drift-conflict-side {{ font-size: 0.8em; font-weight: bold; opacity: 0.7; padding: 4px 6px 0; }}
         .drift-git-section {{ font-weight: bold; font-size: 0.85em; opacity: 0.75; margin-top: 6px; }}
         .drift-blame-run {{ font-size: 0.85em; font-weight: bold; padding: 6px 6px 2px; }}
         .drift-blame row {{ min-height: 0; padding: 1px 8px; }}
         .drift-log row {{ min-height: 24px; padding: 0 8px; }}
         .drift-ref {{ font-size: 0.8em; padding: 0 5px; border-radius: 4px;
            background-color: alpha(@accent_bg_color, 0.3); }}
         .drift-changes-panel {{ padding: 6px 6px 0; }}
         .drift-git-head {{ font-weight: bold; padding-left: 4px; }}
         .drift-git-message {{ padding: 6px; border-radius: 6px; border: 1px solid {rule};
            min-height: 52px; }}
         .drift-changes {{ background: none; }}
         .drift-changes row {{ padding: 2px 4px; border-radius: 5px; min-height: 0; }}
         row.drift-repository {{ margin-top: 6px; }}
         .drift-repository-title {{ font-weight: bold; opacity: 0.7; }}
         row.drift-repository-chosen .drift-repository-title {{ opacity: 1; }}
         .drift-git-letter {{ font-family: monospace; font-weight: bold; min-width: 1em; }}
         button.drift-git-row-button {{ min-width: 22px; min-height: 22px; padding: 0; }}
         label.drift-git-status {{ padding: 3px 14px; font-size: 0.85em; }}
         .drift-commit-files {{ background: none; }}"
    )
}
