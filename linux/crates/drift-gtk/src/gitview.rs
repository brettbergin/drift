//! The window beside a drift window where git's longer answers are shown:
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
use drift_shell::git::{self as model, Diff, LineKind};
use drift_shell::theme::{Rgb, ThemeColors};

/// Where the view sends the person: a file's line, from 0.
pub type Goto = Box<dyn Fn(PathBuf, u64)>;

/// How many commits the history reads at a time.
const PAGE: u64 = 200;

/// The side window. Cheap to clone.
#[derive(Clone)]
pub struct GitView {
    inner: Rc<Inner>,
}

struct Inner {
    window: adw::Window,
    title: adw::WindowTitle,
    body: adw::Bin,
    engine: Shared,
    /// Counts what has been shown, so that an answer for what was shown
    /// before does nothing.
    generation: Cell<u64>,
    goto: RefCell<Option<Goto>>,
    /// The blame shown, to read again when its text changes.
    blaming: RefCell<Option<Blaming>>,
    /// Reading blame again, a moment after the text last changed.
    reblame: RefCell<Option<glib::SourceId>>,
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
    /// A side window for `parent`, not yet shown.
    pub fn new(parent: &impl IsA<gtk::Window>, engine: &Shared) -> Self {
        let title = adw::WindowTitle::new("", "");
        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&title));
        let body = adw::Bin::new();
        body.set_vexpand(true);
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.set_content(Some(&body));
        let window = adw::Window::new();
        window.set_transient_for(Some(parent));
        window.set_default_size(760, 680);
        window.set_hide_on_close(true);
        window.set_content(Some(&view));
        window.add_css_class("drift-window");
        window.add_css_class("drift-git-view");
        // Escape puts it away, back to the editor.
        let keys = gtk::EventControllerKey::new();
        let weak = window.downgrade();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk::gdk::Key::Escape
                && let Some(window) = weak.upgrade()
            {
                window.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(keys);
        Self {
            inner: Rc::new(Inner {
                window,
                title,
                body,
                engine: engine.clone(),
                generation: Cell::new(0),
                goto: RefCell::new(None),
                blaming: RefCell::new(None),
                reblame: RefCell::new(None),
            }),
        }
    }

    /// Calls `goto` when the view sends the person to a file's line.
    pub fn connect_goto(&self, goto: impl Fn(PathBuf, u64) + 'static) {
        self.inner.goto.replace(Some(Box::new(goto)));
    }

    /// Puts it away and lets go of it.
    pub fn destroy(&self) {
        self.inner.window.destroy();
    }

    /// Starts showing something new: its title, and a number that says
    /// whether it is still what is shown.
    fn start(&self, title: &str, subtitle: &str) -> u64 {
        let generation = self.inner.generation.get() + 1;
        self.inner.generation.set(generation);
        self.inner.title.set_title(title);
        self.inner.title.set_subtitle(subtitle);
        self.inner
            .window
            .set_title(Some(&format!("{title} - drift")));
        let waiting = gtk::Spinner::new();
        waiting.start();
        waiting.set_halign(gtk::Align::Center);
        waiting.set_valign(gtk::Align::Center);
        self.inner.body.set_child(Some(&waiting));
        self.inner.window.present();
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
            if view.inner.window.is_visible() {
                view.read_changes(generation, workspace, root.clone(), path.clone());
            }
            true
        });
    }

    fn read_changes(&self, generation: u64, workspace: u64, root: PathBuf, path: String) {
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
                    let column = gtk::Box::new(gtk::Orientation::Vertical, 10);
                    column.add_css_class("drift-diff");
                    let mut any = false;
                    for (diff, side, title) in [
                        (&staged, Side::Staged, "Staged"),
                        (&unstaged, Side::Unstaged, "Not Staged"),
                    ] {
                        if diff.hunks.is_empty() && !diff.binary {
                            continue;
                        }
                        any = true;
                        column.append(&section_title(title));
                        view.diff_into(&column, diff, side, workspace, &root, &path);
                    }
                    if !any {
                        column.append(&dim("Nothing has changed in this file."));
                    }
                    view.show_body(generation, &scrolled(&column));
                },
            );
        }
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
    ) {
        if diff.binary {
            column.append(&dim("A binary file: nothing to show."));
            return;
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
                let parent = self.inner.window.clone();
                button.connect_clicked(move |_| {
                    if whole_hunk == "git.stage" {
                        gitui::act(
                            &parent,
                            &engine,
                            "git.stage",
                            json!({ "workspace": workspace, "paths": [path] }),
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
                    let mut args = json!({ "workspace": workspace, "path": path, "hunk": index });
                    let name = if changed.is_empty() {
                        whole_hunk
                    } else {
                        args["lines"] = json!(changed);
                        some_lines
                    };
                    gitui::act(&parent, &engine, name, args, |_| {});
                });
                header.append(&button);
            }
            let hunk_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
            hunk_box.append(&header);
            hunk_box.append(&lines);
            column.append(&hunk_box);
        }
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
                                Ok(diff) => Self { inner }.diff_into(
                                    &area,
                                    &Diff::new(&diff),
                                    Side::Commit,
                                    workspace,
                                    &root,
                                    &path,
                                ),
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
    /// moment after the text changes ([`Self::edited`]).
    pub fn show_blame(
        &self,
        workspace: u64,
        root: PathBuf,
        path: String,
        doc: u64,
        lines: Rc<dyn Fn() -> Vec<String>>,
    ) {
        let generation = self.start("Blame", &path);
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
            if view.current(blaming.generation) && view.inner.window.is_visible() {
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
                let scroller = scrolled(&list);
                view.show_body(generation, &scroller);
                if let Some(was) = was {
                    glib::idle_add_local_once(move || scroller.vadjustment().set_value(was));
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
    let mut strong = false;
    for (at, character) in line.text.chars().enumerate() {
        let inside = line
            .within
            .iter()
            .any(|(start, end)| at >= *start && at < *end);
        if inside != strong {
            markup.push_str(if inside { "<b>" } else { "</b>" });
            strong = inside;
        }
        markup.push_str(&glib::markup_escape_text(
            character.encode_utf8(&mut [0; 4]),
        ));
    }
    if strong {
        markup.push_str("</b>");
    }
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
         .drift-git-letter {{ font-family: monospace; font-weight: bold; min-width: 1em; }}
         button.drift-git-row-button {{ min-width: 22px; min-height: 22px; padding: 0; }}
         label.drift-git-status {{ padding: 3px 14px; font-size: 0.85em; }}
         .drift-commit-files {{ background: none; }}"
    )
}
