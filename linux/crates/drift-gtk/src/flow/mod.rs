//! Flow in a window (docs/flow.md): looking through the window's folder
//! for the ways, by calls, from where a stranger's data comes in to where
//! it must not reach unchecked; listing them down the side in the tree's
//! place; walking a path with its lines tinted in every file it passes
//! through; drawing them as a graph; asking about one function; saying
//! what a path is; when a path came in; a function's history; and the
//! folder's architecture rules, checked as the text is typed.
//!
//! It is reachability, not proof: calls are followed, values are not, and
//! nothing here words a path as a finding that data arrives. What is not
//! drawing is `drift_shell::flow`, `flow_graph`, `arch`, and `history`.

mod adopt;
pub(crate) mod console;
mod graph;
pub(crate) mod history;
mod panel;
mod point;
mod rules;
mod why;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};

use crate::engine::Shared;
use crate::picker;
use crate::window::Window;
use drift_shell::flow::{FlowList, Grouping, MenuAction, Progress, Verdict, What};
use drift_shell::theme::{Accent, Rgb, ThemeColors};
use drift_shell::{arch, commands};

/// Whose marks flow's are, to the engine (`marks.set`): a name no feature
/// can have, as the Mac's.
pub const OWNER: &str = "drift.flow";

/// How often a look, a check, or a look back is asked how it is getting on.
const POLL: Duration = Duration::from_millis(100);
/// How long after a save the folder is looked through again.
const LOOK_AGAIN: Duration = Duration::from_secs(1);

/// A window's flows: its look, its list, its graph, and its rules.
#[derive(Default)]
pub struct Flows {
    state: RefCell<State>,
}

#[derive(Default)]
struct State {
    /// The folder looked through, by the engine's number, and its path.
    workspace: Option<(u64, PathBuf)>,
    /// The look, while it is the window's.
    look: Option<u64>,
    polling: Option<glib::SourceId>,
    /// What the last look that is done found, and said.
    progress: Option<Progress>,
    list: FlowList,
    /// Whether the list is to have the keyboard once the look is done.
    focus_when_done: Option<()>,
    /// The one function looks are about, as `flow.start`'s `ask`.
    ask: Option<Value>,
    panel: Option<Rc<panel::Panel>>,
    graph: Option<Rc<graph::GraphWindow>>,
    /// The documents flow has marked, to take the marks back from.
    marked: Vec<u64>,
    /// A look again, booked after a save.
    again: Option<glib::SourceId>,
    /// The look back for where a path came in.
    origin: Option<u64>,
    origin_polling: Option<glib::SourceId>,
    /// The architecture rules: the check under way, the last one done,
    /// the folder's file, and when a change began to wait.
    check: Option<u64>,
    check_polling: Option<glib::SourceId>,
    checked: Option<arch::Progress>,
    /// The folder the rules are checked in: the one in front when the
    /// last check began.
    checked_root: Option<PathBuf>,
    /// Whether the last check is to be listed once done.
    list_check: bool,
    check_booked: Option<glib::SourceId>,
    /// How far the check under way has read, once it has said.
    checking: Option<arch::Progress>,
    /// What the last check started read of `.drift`: a change it
    /// already read is not checked again.
    rechecks: drift_shell::assertions::Rechecks,
    waiting_since: Option<Instant>,
    /// Each document's text revision when last seen, so a caret's move is
    /// not taken for typing.
    revisions: std::collections::HashMap<u64, u64>,
    /// What looks are compared with (`flow.start`'s `since`), and whether
    /// only the paths that change touches are listed.
    since: Option<String>,
    only_changed: bool,
    /// The folder's watch: its folders, the workspace git is listened to
    /// for, and a look made again when a change is due.
    monitors: Vec<gio::FileMonitor>,
    listening: Option<u64>,
    refresh: drift_shell::flow::Refresh,
    refresh_timer: Option<glib::SourceId>,
    /// What each item of the list's menu last shown does.
    menu: Vec<MenuAction>,
    /// The folder's census, for adopting assertions.
    adopt: adopt::Adopt,
    /// The summary Why Is This asks `flow.why` of.
    why: why::WhyState,
}

impl Flows {
    /// The folder flow looked through, by the engine's number, if it has.
    pub fn folder(&self) -> Option<u64> {
        self.state
            .borrow()
            .workspace
            .as_ref()
            .map(|(workspace, _)| *workspace)
    }

    /// Lets go of the window's looks: called as the window goes.
    pub fn close(&self, engine: &Shared) {
        rules::unwatch(self);
        let mut state = self.state.borrow_mut();
        for source in [
            state.polling.take(),
            state.again.take(),
            state.origin_polling.take(),
            state.check_polling.take(),
            state.check_booked.take(),
        ]
        .into_iter()
        .flatten()
        {
            source.remove();
        }
        if let Some(look) = state.look.take() {
            let _ = engine.run("flow.cancel", json!({ "flow": look }));
        }
        if let Some(origin) = state.origin.take() {
            let _ = engine.run("flow.origin_cancel", json!({ "origin": origin }));
        }
        if let Some(check) = state.check.take() {
            let _ = engine.run("arch.cancel", json!({ "check": check }));
        }
        if let Some(census) = state.adopt.close() {
            let _ = engine.run("flow.census_cancel", json!({ "census": census }));
        }
        if let Some(summary) = state.why.forget() {
            let _ = engine.run("flow.summary_cancel", json!({ "summary": summary }));
        }
        if let Some(graph) = state.graph.take() {
            graph.window.close();
        }
        state.workspace = None;
    }
}

// MARK: Commands

/// Adds flow's commands to `window`, each the action named after it.
pub fn install(window: &Window) {
    let add = |command: &str, run: fn(&Window)| {
        let action = gio::SimpleAction::new(&commands::action_name(command), None);
        let this = window.clone();
        action.connect_activate(move |_, _| run(&this));
        window.window.add_action(&action);
    };
    add("flow.find", |window| find(window, None));
    add("flow.show", show);
    add("flow.stop", stop);
    add("flow.all", rules::show_all);
    add("flow.changed", rules::touched_by_change);
    add("flow.changed_since", rules::changed_since_branch);
    add("flow.mark_definition_source", |window| {
        rules::mark_definition(window, "source")
    });
    add("flow.mark_definition_sink", |window| {
        rules::mark_definition(window, "sink")
    });
    add("flow.remove_mark", rules::remove_mark);
    // What Flow Looks For is the console's Sources & Sinks.
    add("flow.catalog", |window| {
        window.open_console();
        if let Some(console) = window.console() {
            console.show(drift_shell::flow_console::Section::Rules);
        }
    });
    add("flow.rules", crate::chat::show_rules);
    add("flow.chat", crate::chat::show);
    add("flow.ask_selection", |w| crate::chat::from_editor(w, false));
    add("flow.edit_file", |w| crate::chat::from_editor(w, true));
    add("flow.console", Window::open_console);
    add("flow.reaches_here", |window| {
        ask_here(window, What::Reaches)
    });
    add("flow.goes_from_here", |window| ask_here(window, What::Goes));
    add("flow.next_step", |window| walk(window, 1));
    add("flow.previous_step", |window| walk(window, -1));
    add("flow.graph", show_graph);
    add("flow.origin", origin);
    add("flow.review_fine", |window| {
        review_asking(window, Verdict::Fine)
    });
    add("flow.review_fix", |window| {
        review_asking(window, Verdict::Fix)
    });
    add("flow.review_clear", |window| {
        review(window, None, String::new())
    });
    add("flow.mark_source", |window| mark(window, "source"));
    add("flow.mark_sink", |window| mark(window, "sink"));
    add("flow.mark_check", mark_check);
    add("flow.check_rules", |window| check(window, true));
    add("flow.sanction", adopt::sanction);
    add("flow.point_capability", point::point_here);
    add("flow.why_capability", why::why_here);
    // Capabilities is a section of the console's.
    add("flow.capabilities", |window| {
        window.open_console();
        if let Some(console) = window.console() {
            console.show(drift_shell::flow_console::Section::Capabilities);
        }
    });
    // Gate Status is the top of the console's Assertions.
    add("flow.gate_status", |window| {
        window.open_console();
        if let Some(console) = window.console() {
            console.show(drift_shell::flow_console::Section::Requirements);
        }
    });
    add("flow.export_report", |window| export(window, "markdown"));
    add("flow.export_sarif", |window| export(window, "sarif"));
    add("git.function_history", history::show);
    // What the list's own menu offers besides the commands.
    for (name, run) in [
        (
            "flow-open-all",
            (|window: &Window| list_do(window, FlowList::open_all)) as fn(&Window),
        ),
        ("flow-close-all", |window| {
            list_do(window, FlowList::close_all)
        }),
        ("flow-go-source", |window| go_end(window, true)),
        ("flow-go-sink", |window| go_end(window, false)),
        ("flow-copy-path", copy_path),
        ("flow-hide", hide),
    ] {
        let action = gio::SimpleAction::new(name, None);
        let this = window.clone();
        action.connect_activate(move |_, _| run(&this));
        window.window.add_action(&action);
    }
    // An item of the list's own menu, by its place in the menu shown.
    let action = gio::SimpleAction::new("flow-menu", Some(glib::VariantTy::UINT32));
    let this = window.clone();
    action.connect_activate(move |_, index| {
        if let Some(index) = index.and_then(glib::Variant::get::<u32>) {
            do_menu_action(&this, index as usize);
        }
    });
    window.window.add_action(&action);
    // How the list puts its paths together: by kind, by file, or not.
    // It starts as Settings > Flow says.
    let first = crate::config::loaded().settings.group_by;
    window.flows().state.borrow_mut().list.set_grouping(first);
    let action = gio::SimpleAction::new_stateful(
        "flow-group",
        Some(glib::VariantTy::STRING),
        &first.key_name().to_variant(),
    );
    let this = window.clone();
    action.connect_activate(move |action, wanted| {
        let Some(wanted) = wanted.and_then(glib::Variant::get::<String>) else {
            return;
        };
        let grouping = Grouping::named(&wanted).unwrap_or(Grouping::Kind);
        action.set_state(&wanted.to_variant());
        list_do(&this, |list| list.set_grouping(grouping));
    });
    window.window.add_action(&action);
    enable(window);
    // The marks are the list's: they go when the side shows something
    // else or is put away, and come back with it.
    let this = window.clone();
    window.connect_side_changed(move || {
        let this = this.clone();
        glib::idle_add_local_once(move || mark_lines(&this));
    });
}

/// Turns on the commands that have something to act on, and off the rest,
/// so that the palette offers only what can be done.
pub(crate) fn enable(window: &Window) {
    let flows = window.flows();
    let git = crate::git::enabled();
    let (looked, looking, on_path, reviewed) = {
        let state = flows.state.borrow();
        let current = state.list.current().and_then(|i| state.list.paths().get(i));
        (
            state.progress.is_some(),
            state.look.is_some() && state.polling.is_some(),
            current.is_some_and(|path| path.fingerprint.is_some()),
            current.is_some_and(|path| path.review.is_some()),
        )
    };
    let set = |command: &str, on: bool| {
        if let Some(action) = window
            .window
            .lookup_action(&commands::action_name(command))
            .and_downcast::<gio::SimpleAction>()
        {
            action.set_enabled(on);
        }
    };
    set("flow.stop", looking);
    set("flow.graph", looked);
    set("flow.all", looked);
    set("flow.next_step", on_path);
    set("flow.previous_step", on_path);
    set("flow.origin", on_path && git);
    set("flow.changed", git);
    set("flow.changed_since", git);
    set("flow.review_fine", on_path);
    set("flow.review_fix", on_path);
    set("flow.review_clear", reviewed);
    set("flow.export_report", looked);
    set("flow.export_sarif", looked);
}

// MARK: Looking

/// The window's folder, opened in the engine: the one flow looks through.
fn folder(window: &Window) -> Option<(u64, PathBuf)> {
    let folder = window.workspace();
    if folder.is_none() {
        window.say("Open a project folder to run Flow analysis.");
    }
    folder
}

/// Looks through the folder, by the rules or, given `ask`, about one
/// function; and puts the list down the side.
fn find(window: &Window, ask: Option<Value>) {
    let Some((workspace, root)) = folder(window) else {
        return;
    };
    let flows = window.flows();
    if let Some(look) = flows.state.borrow_mut().look.take() {
        let _ = window.engine().run("flow.cancel", json!({ "flow": look }));
    }
    let mut args = json!({ "workspace": workspace });
    if let Some(ask) = &ask {
        args["ask"] = ask.clone();
    } else if let Some(since) = flows.state.borrow().since.clone() {
        args["since"] = json!(since);
    }
    let started = match window.engine().run("flow.start", args) {
        Ok(started) => started,
        Err(failure) => {
            window.say(&format!("Flows could not be looked for: {failure}"));
            return;
        }
    };
    {
        let mut state = flows.state.borrow_mut();
        state.workspace = Some((workspace, root.clone()));
        state.look = started.get("flow").and_then(Value::as_u64);
        state.ask = ask;
        state.focus_when_done = Some(());
        state.refresh.forget();
    }
    let panel = panel(window);
    panel.set_folder(&root);
    panel.set_status("Looking through the folder");
    window.set_side(Some(panel.widget()));
    poll_soon(window);
    enable(window);
}

/// Whether a look is made again by itself when the folder changes
/// (`flow.auto_look`).
pub(super) fn auto_look() -> bool {
    crate::config::loaded().settings.auto_look
}

/// Looks again as the last look did: by the rules, or about the same
/// function by its name.
fn look_again(window: &Window) {
    let ask = {
        let flows = window.flows();
        let state = flows.state.borrow();
        state
            .progress
            .as_ref()
            .and_then(|progress| progress.asked.as_ref())
            .map(|asked| asked.again())
            .or_else(|| state.ask.clone())
    };
    find(window, ask);
    window.flows().state.borrow_mut().focus_when_done = None;
}

fn poll_soon(window: &Window) {
    let flows = window.flows();
    if flows.state.borrow().polling.is_some() {
        return;
    }
    let this = window.clone();
    let source = glib::timeout_add_local(POLL, move || {
        if poll(&this) {
            glib::ControlFlow::Continue
        } else {
            this.flows().state.borrow_mut().polling = None;
            enable(&this);
            glib::ControlFlow::Break
        }
    });
    flows.state.borrow_mut().polling = Some(source);
}

/// Asks how the look is getting on. Whether to ask again.
fn poll(window: &Window) -> bool {
    let flows = window.flows();
    let Some(look) = flows.state.borrow().look else {
        return false;
    };
    let progress: Progress = match window
        .engine()
        .run("flow.poll", json!({ "flow": look }))
        .map(serde_json::from_value)
    {
        Ok(Ok(progress)) => progress,
        Ok(Err(error)) => {
            crate::log::problem(
                "a look for flows answered what was not understood",
                &error.to_string(),
            );
            return false;
        }
        Err(failure) => {
            window.say(&format!("Flows could not be looked for: {failure}"));
            return false;
        }
    };
    let panel = panel(window);
    let only_changed = flows.state.borrow().only_changed;
    panel.set_status(&progress.summary(only_changed));
    if !progress.done {
        return true;
    }
    if !progress.problems.is_empty() {
        crate::log::problem("flow's rules have problems", &progress.problems.join("; "));
    }
    {
        let mut state = flows.state.borrow_mut();
        state.list.update(progress.listed(only_changed));
        state.progress = Some(progress);
    }
    refresh(window, true);
    console_follows(window);
    if let Some(said) = rules::said_of_change(window) {
        window.say(&said);
    }
    // The folder is watched as it now is, and what changed while it was
    // looked through is looked for now.
    rules::watch(window);
    let this = window.clone();
    glib::idle_add_local_once(move || rules::schedule(&this));
    // A look asked for by hand gives the list the keyboard; one made
    // again by itself leaves it where it is.
    if flows.state.borrow_mut().focus_when_done.take().is_some() {
        panel.focus();
    }
    false
}

/// Draws the list again (`rebuild`: its rows; else only which is
/// selected), the marks in the editors, and the graph.
fn refresh(window: &Window, rebuild: bool) {
    let flows = window.flows();
    let panel = panel(window);
    {
        let state = flows.state.borrow();
        if rebuild {
            panel.rebuild(&state.list);
        } else {
            panel.select(state.list.selection());
        }
    }
    mark_lines(window);
    let graph = flows.state.borrow().graph.clone();
    if let Some(graph) = graph {
        let state = flows.state.borrow();
        if rebuild {
            graph.set_paths(state.list.paths());
        }
        graph.pick(state.list.picked());
    }
    enable(window);
}

/// Shows the list again, or looks if nothing has been looked for.
fn show(window: &Window) {
    if window.flows().state.borrow().progress.is_none() {
        find(window, None);
        return;
    }
    let panel = panel(window);
    window.set_side(Some(panel.widget()));
    refresh(window, true);
    panel.focus();
}

/// Puts the list away, and the marks with it.
fn hide(window: &Window) {
    window.set_side(None);
    mark_lines(window);
    if let Some(editor) = window.editor() {
        editor.grab_focus();
    }
}

/// Calls off the look that is under way.
fn stop(window: &Window) {
    let flows = window.flows();
    let look = flows.state.borrow_mut().look.take();
    if let Some(look) = look {
        let _ = window.engine().run("flow.cancel", json!({ "flow": look }));
        panel(window).set_status("Stopped looking");
    }
    if let Some(source) = flows.state.borrow_mut().polling.take() {
        source.remove();
    }
    enable(window);
}

/// What Reaches Here, Where Does This Go: a look about the function the
/// caret is in.
fn ask_here(window: &Window, what: What) {
    let Some(editor) = window.editor() else {
        return;
    };
    let Some((_, root)) = folder(window) else {
        return;
    };
    let path = window
        .documents()
        .into_iter()
        .find(|(doc, _)| *doc == editor.doc())
        .and_then(|(_, path)| path);
    let Some(file) = path
        .as_deref()
        .and_then(|path| path.strip_prefix(&root).ok())
        .map(|file| file.to_string_lossy().into_owned())
    else {
        window.say("The file in front is in no folder flow looks through");
        return;
    };
    let (line, column) = editor.caret();
    {
        let flows = window.flows();
        let mut state = flows.state.borrow_mut();
        state.since = None;
        state.only_changed = false;
    }
    find(
        window,
        Some(json!({ "what": what.word(), "file": file, "line": line, "column": column })),
    );
}

// MARK: The list

/// The window's flow panel, made the first time it is asked for.
fn panel(window: &Window) -> Rc<panel::Panel> {
    let flows = window.flows();
    if let Some(panel) = flows.state.borrow().panel.clone() {
        return panel;
    }
    let this = window.clone();
    let panel = Rc::new(panel::Panel::new(panel::Handlers {
        selected: Box::new({
            let this = this.clone();
            move |index| selected(&this, index)
        }),
        activated: Box::new({
            let this = this.clone();
            move |index| activated(&this, index)
        }),
        open: Box::new({
            let this = this.clone();
            move |open| {
                list_do(&this, |list| list.set_open(open));
            }
        }),
        toggle: Box::new({
            let this = this.clone();
            move |index| {
                list_do(&this, |list| {
                    list.select(index);
                    list.toggle();
                });
            }
        }),
        leave: Box::new({
            let this = this.clone();
            move || {
                if let Some(editor) = this.editor() {
                    editor.grab_focus();
                }
            }
        }),
        menu: Box::new(move |row| menu_for(&this, row)),
    }));
    if let Some(checked) = flows.state.borrow().checked.as_ref() {
        panel.set_rules(checked);
    }
    flows.state.borrow_mut().panel = Some(Rc::clone(&panel));
    panel
}

/// The menu for row `row` of the list, built from what the list offers
/// there (`FlowList::menu`); each item's action is kept, by its place, for
/// `do_menu_action`.
fn menu_for(window: &Window, row: usize) -> Option<gio::Menu> {
    let flows = window.flows();
    let items = flows.state.borrow().list.menu(row);
    if items.is_empty() {
        return None;
    }
    let looked = flows
        .state
        .borrow()
        .progress
        .as_ref()
        .is_some_and(|progress| !progress.paths.is_empty());
    let menu = gio::Menu::new();
    let mut section = gio::Menu::new();
    let mut actions = Vec::new();
    for item in items {
        let Some(item) = item else {
            if section.n_items() > 0 {
                menu.append_section(None, &section);
                section = gio::Menu::new();
            }
            continue;
        };
        let needs_look = matches!(
            item.action,
            MenuAction::ShowGraph | MenuAction::ExportReport | MenuAction::ExportSarif
        );
        let entry = gio::MenuItem::new(Some(&item.title), None);
        if item.enabled && (looked || !needs_look) {
            entry.set_action_and_target_value(
                Some("win.flow-menu"),
                Some(&(actions.len() as u32).to_variant()),
            );
        } else {
            // No action: shown, and not to be chosen.
            entry.set_action_and_target_value(Some("win.flow-menu-off"), None);
        }
        actions.push(item.action);
        section.append_item(&entry);
    }
    if section.n_items() > 0 {
        menu.append_section(None, &section);
    }
    flows.state.borrow_mut().menu = actions;
    Some(menu)
}

/// Does what item `index` of the menu last shown says.
fn do_menu_action(window: &Window, index: usize) {
    let flows = window.flows();
    let Some(action) = flows.state.borrow().menu.get(index).cloned() else {
        return;
    };
    match action {
        MenuAction::Toggle(path) => list_do(window, |list| list.toggle_path(path)),
        MenuAction::OpenAll => list_do(window, FlowList::open_all),
        MenuAction::CloseAll => list_do(window, FlowList::close_all),
        MenuAction::GoTo(path, step) => {
            flows.state.borrow_mut().list.select_step(path, step);
            refresh(window, true);
            show_step(window, true);
        }
        MenuAction::ShowGraph => show_graph(window),
        MenuAction::Review(path, verdict) => {
            // The path's own row, so that what is said is of it.
            let row = flows
                .state
                .borrow()
                .list
                .rows()
                .iter()
                .position(|row| *row == drift_shell::flow::Row::Path(path));
            let Some(row) = row else { return };
            flows.state.borrow_mut().list.select(row);
            refresh(window, false);
            match verdict {
                Some(verdict) => review_asking(window, verdict),
                None => review(window, None, String::new()),
            }
        }
        MenuAction::Ask(ask) => {
            {
                let mut state = flows.state.borrow_mut();
                state.since = None;
                state.only_changed = false;
            }
            find(window, Some(ask));
        }
        MenuAction::Mark(path, step, what) => {
            flows.state.borrow_mut().list.select_step(path, step);
            refresh(window, true);
            show_step(window, true);
            // The editor is at the step once its tab is up.
            let this = window.clone();
            glib::idle_add_local_once(move || mark(&this, what));
        }
        MenuAction::Copy(text) => {
            window.window.clipboard().set_text(&text);
            window.say("Copied");
        }
        MenuAction::ExportReport => export(window, "markdown"),
        MenuAction::ExportSarif => export(window, "sarif"),
    }
}

/// Changes the list, then draws what changed.
fn list_do(window: &Window, change: impl FnOnce(&mut FlowList)) {
    let flows = window.flows();
    let before = flows.state.borrow().list.rows();
    change(&mut flows.state.borrow_mut().list);
    let after = flows.state.borrow().list.rows();
    refresh(window, before != after);
}

/// The list's selection moved to row `index`: a step is shown in the
/// editor, the keyboard staying in the list.
fn selected(window: &Window, index: usize) {
    let flows = window.flows();
    if flows.state.borrow().list.selection() == index {
        return;
    }
    flows.state.borrow_mut().list.select(index);
    refresh(window, false);
    show_step(window, false);
}

/// Return or a click on row `index`: a path opens or closes, a step is
/// gone to.
fn activated(window: &Window, index: usize) {
    let flows = window.flows();
    flows.state.borrow_mut().list.select(index);
    let on_step = flows.state.borrow().list.selected_step().is_some();
    if on_step {
        refresh(window, false);
        show_step(window, true);
    } else {
        list_do(window, FlowList::toggle);
    }
}

/// Shows the step the list is on in the editor; gives it the keyboard if
/// `focus`.
fn show_step(window: &Window, focus: bool) {
    let (step, root) = {
        let flows = window.flows();
        let state = flows.state.borrow();
        (
            state.list.selected_step(),
            state.workspace.as_ref().map(|(_, root)| root.clone()),
        )
    };
    let (Some(step), Some(root)) = (step, root) else {
        return;
    };
    window.go_to(&root.join(&step.file), step.at.line, step.at.column, focus);
    window.say(&format!("{}   {}", step.title, step.place()));
    mark_lines(window);
    if !focus {
        panel(window).focus();
    }
}

/// Next Step, Previous Step: walks the path the list is on.
fn walk(window: &Window, delta: i64) {
    let flows = window.flows();
    let before = flows.state.borrow().list.rows();
    let walked = flows.state.borrow_mut().list.walk(delta);
    if !walked {
        window.say(if delta > 0 {
            "This is the path's sink"
        } else {
            "This is the path's source"
        });
        return;
    }
    let after = flows.state.borrow().list.rows();
    refresh(window, before != after);
    show_step(window, false);
    if let Some(editor) = window.editor() {
        editor.grab_focus();
    }
}

/// Goes to the source, or the sink, of the path the list is on.
fn go_end(window: &Window, source: bool) {
    let flows = window.flows();
    let Some(path) = flows.state.borrow().list.current() else {
        return;
    };
    let last = flows.state.borrow().list.paths()[path].step_count() - 1;
    flows
        .state
        .borrow_mut()
        .list
        .select_step(path, if source { 0 } else { last });
    refresh(window, true);
    show_step(window, true);
}

/// Copies the path the list is on, as text.
fn copy_path(window: &Window) {
    let flows = window.flows();
    let state = flows.state.borrow();
    let Some(path) = state.list.current().and_then(|i| state.list.paths().get(i)) else {
        return;
    };
    let mut text = format!("{}\n", path.title());
    for step in path.steps() {
        text.push_str(&format!(
            "  {}   {}\n      {}\n",
            step.title,
            step.place(),
            step.text.trim()
        ));
    }
    window.window.clipboard().set_text(&text);
    window.say("Copied the path");
}

/// Marks the lines of the open path in each of the window's documents it
/// passes through, while the list is shown; takes them back elsewhere.
fn mark_lines(window: &Window) {
    let flows = window.flows();
    let shown = window.side_is_flows();
    let root = flows
        .state
        .borrow()
        .workspace
        .as_ref()
        .map(|(_, root)| root.clone());
    let mut marked = Vec::new();
    let was = std::mem::take(&mut flows.state.borrow_mut().marked);
    for (doc, path) in window.documents() {
        let lines = match (&root, &path, shown) {
            (Some(root), Some(path), true) => path
                .strip_prefix(root)
                .map(|file| {
                    flows
                        .state
                        .borrow()
                        .list
                        .marked_lines(&file.to_string_lossy())
                })
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        if lines.is_empty() && !was.contains(&doc) {
            continue;
        }
        let marks: Vec<Value> = lines
            .iter()
            .map(|(line, kind, now)| {
                json!({
                    "line": line,
                    "note": if *now { format!("{} now", kind.word()) } else { kind.word().to_owned() },
                })
            })
            .collect();
        if !marks.is_empty() {
            marked.push(doc);
        }
        // A line past the end (the file changed since the look) is not
        // marked, and the others still are.
        let all = window.engine().run(
            "marks.set",
            json!({ "doc": doc, "owner": OWNER, "marks": marks }),
        );
        if all.is_err() {
            let count = window
                .engine()
                .run("doc.info", json!({ "doc": doc }))
                .ok()
                .and_then(|info| info.get("lines").and_then(Value::as_u64))
                .unwrap_or(0);
            let kept: Vec<&Value> = marks
                .iter()
                .filter(|mark| mark["line"].as_u64().is_some_and(|line| line < count))
                .collect();
            let _ = window.engine().run(
                "marks.set",
                json!({ "doc": doc, "owner": OWNER, "marks": kept }),
            );
        }
    }
    flows.state.borrow_mut().marked = marked;
    window.redraw();
}

// MARK: What the window tells flow

/// A document was opened in the window: its lines are marked, and the
/// folder's rules checked once a folder is known.
pub fn opened(window: &Window) {
    mark_lines(window);
    let unchecked = window.flows().state.borrow().checked.is_none();
    if unchecked {
        book_check(window, Duration::from_millis(300));
    }
}

/// Something in an editor changed: if the text did, the rules are checked
/// a moment after the typing stops.
pub fn edited(window: &Window) {
    let Some(editor) = window.editor() else {
        return;
    };
    let doc = editor.doc();
    let revision = window
        .engine()
        .run("doc.info", json!({ "doc": doc }))
        .ok()
        .and_then(|info| info.get("revision").and_then(Value::as_u64));
    let Some(revision) = revision else {
        return;
    };
    let flows = window.flows();
    let before = flows.state.borrow_mut().revisions.insert(doc, revision);
    if before.is_none() || before == Some(revision) {
        return;
    }
    let now = Instant::now();
    let since = *flows.state.borrow_mut().waiting_since.get_or_insert(now);
    let longest = Duration::from_millis(arch::LONGEST_MS);
    let quiet = Duration::from_millis(arch::QUIET_MS);
    let wait = quiet.min(longest.saturating_sub(now - since));
    book_check(window, wait);
}

/// Another folder of the window came in front (a file of it was shown):
/// its rules are checked now, as the Mac's `noteFolderInFront` does.
pub fn folder_in_front(window: &Window) {
    book_check(window, Duration::ZERO);
}

/// A file was saved: the rules are checked now, and a look made is made
/// again a moment later, as the folder now is.
pub fn saved(window: &Window) {
    forget_summary(window);
    book_check(window, Duration::ZERO);
    let flows = window.flows();
    if flows.state.borrow().progress.is_none() || !auto_look() {
        return;
    }
    if let Some(source) = flows.state.borrow_mut().again.take() {
        source.remove();
    }
    let this = window.clone();
    let source = glib::timeout_add_local_once(LOOK_AGAIN, move || {
        this.flows().state.borrow_mut().again = None;
        look_again(&this);
    });
    flows.state.borrow_mut().again = Some(source);
}

// MARK: Saying what a path is

/// Asks for a note, then says the path the list is on is `verdict`.
fn review_asking(window: &Window, verdict: Verdict) {
    let heading = match verdict {
        Verdict::Fine => "Mark Path Reviewed, Fine",
        Verdict::Fix => "Mark Path Needs Fixing",
    };
    let this = window.clone();
    ask_text(
        window,
        heading,
        "A note, if one is wanted: kept with the path in .drift/flow-reviews.toml.",
        "Why",
        "Mark",
        move |note| review(&this, Some(verdict), note),
    );
}

/// Says what the path the list is on is, or takes that back; and asks the
/// look again, which puts what is said on its paths.
fn review(window: &Window, verdict: Option<Verdict>, note: String) {
    let flows = window.flows();
    let (path, workspace) = {
        let state = flows.state.borrow();
        let path = state
            .list
            .current()
            .and_then(|i| state.list.paths().get(i))
            .cloned();
        (path, state.workspace.as_ref().map(|(id, _)| *id))
    };
    let (Some(path), Some(workspace)) = (path, workspace) else {
        window.say("No path is chosen in the flow list");
        return;
    };
    let mut args = json!({
        "workspace": workspace,
        "fingerprint": path.fingerprint.clone().unwrap_or_default(),
        "title": path.title(),
        "note": note,
    });
    if let Some(verdict) = verdict {
        args["verdict"] = json!(verdict.word());
    }
    match window.engine().run("flow.review", args) {
        Ok(_) => {
            window.say(&match verdict {
                Some(verdict) => format!("Marked {} as {}", path.title(), verdict.said()),
                None => format!("Took back what was said of {}", path.title()),
            });
            poll(window);
        }
        Err(failure) => window.say(&format!("The path could not be marked: {failure}")),
    }
}

// MARK: The folder's own rules

/// The name at the caret of the editor in front.
fn name_at_caret(window: &Window) -> Option<String> {
    let editor = window.editor()?;
    let answer = editor.command("symbols.word", json!({})).ok()?;
    answer
        .get("word")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// Mark as a Source, Mark as a Sink: calls of the name at the caret.
fn mark(window: &Window, what: &str) {
    let Some(name) = name_at_caret(window) else {
        window.say("There is no name at the caret to mark");
        return;
    };
    let Some((workspace, _)) = folder(window) else {
        return;
    };
    match window.engine().run(
        "flow.mark",
        json!({ "workspace": workspace, "name": name, "as": what }),
    ) {
        Ok(_) => {
            window.say(&format!("Calls of {name} are a {what} now"));
            if window.flows().state.borrow().progress.is_some() {
                look_again(window);
            }
        }
        Err(failure) => window.say(&format!("{name} could not be marked: {failure}")),
    }
}

/// Mark as a Check...: calls of the name at the caret are for something,
/// typed in a word, for a requirement's `through` to name.
fn mark_check(window: &Window) {
    let Some(name) = name_at_caret(window) else {
        window.say("There is no name at the caret to mark");
        return;
    };
    let this = window.clone();
    ask_text(
        window,
        &format!("Mark {name} as a Check"),
        "What calls of it are for, in a word: auth, sanitize. A rule's through names it.",
        "auth",
        "Mark",
        move |kind| {
            let kind = kind.trim().to_owned();
            if kind.is_empty() {
                return;
            }
            let Some((workspace, _)) = folder(&this) else {
                return;
            };
            match this.engine().run(
                "flow.mark",
                json!({ "workspace": workspace, "name": name, "as": "mark", "kind": kind }),
            ) {
                Ok(_) => {
                    this.say(&format!("Calls of {name} are marked as {kind}"));
                    book_check(&this, Duration::ZERO);
                }
                Err(failure) => this.say(&format!("{name} could not be marked: {failure}")),
            }
        },
    );
}

/// Writes out what was found as a new document.
fn export(window: &Window, format: &str) {
    let Some(look) = window.flows().state.borrow().look else {
        window.say("Nothing has been looked for yet");
        return;
    };
    let text = match window
        .engine()
        .run("flow.export", json!({ "flow": look, "format": format }))
    {
        Ok(answer) => answer
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        Err(failure) => {
            window.say(&format!(
                "What was found could not be written out: {failure}"
            ));
            return;
        }
    };
    let Ok(doc) = window.engine().run("doc.new", json!({})) else {
        return;
    };
    window.show(&doc);
    if let Some(editor) = window.editor() {
        let _ = editor.command("edit.insert", json!({ "text": text }));
        let _ = editor.command("cursor.move", json!({ "motion": "document_start" }));
    }
}

// MARK: When a path came in

/// When Did This Path Come In?: looks back along the first parents for
/// the commit that brought the path the list is on into the folder.
fn origin(window: &Window) {
    let flows = window.flows();
    let (look, fingerprint) = {
        let state = flows.state.borrow();
        let fingerprint = state
            .list
            .current()
            .and_then(|i| state.list.paths().get(i))
            .and_then(|path| path.fingerprint.clone());
        (state.look, fingerprint)
    };
    let (Some(look), Some(fingerprint)) = (look, fingerprint) else {
        window.say("No path is chosen in the flow list");
        return;
    };
    if let Some(old) = flows.state.borrow_mut().origin.take() {
        let _ = window
            .engine()
            .run("flow.origin_cancel", json!({ "origin": old }));
    }
    let started = window.engine().run(
        "flow.origin",
        json!({ "flow": look, "fingerprint": fingerprint }),
    );
    let Some(id) = started
        .as_ref()
        .ok()
        .and_then(|started| started.get("origin").and_then(Value::as_u64))
    else {
        let message = started.err().map(|f| f.message).unwrap_or_default();
        window.say(&format!(
            "Where the path came in could not be looked for: {message}"
        ));
        return;
    };
    flows.state.borrow_mut().origin = Some(id);
    window.say("Looking back through the commits");
    if flows.state.borrow().origin_polling.is_some() {
        return;
    }
    let this = window.clone();
    let source = glib::timeout_add_local(POLL, move || {
        let flows = this.flows();
        let Some(id) = flows.state.borrow().origin else {
            flows.state.borrow_mut().origin_polling = None;
            return glib::ControlFlow::Break;
        };
        let polled = this
            .engine()
            .run("flow.origin_poll", json!({ "origin": id }))
            .ok()
            .and_then(|answer| serde_json::from_value::<drift_shell::flow::Origin>(answer).ok());
        let Some(origin) = polled else {
            flows.state.borrow_mut().origin_polling = None;
            flows.state.borrow_mut().origin = None;
            return glib::ControlFlow::Break;
        };
        this.say(&origin.said(day));
        if origin.done {
            flows.state.borrow_mut().origin_polling = None;
            flows.state.borrow_mut().origin = None;
            panel(&this).set_origin(&origin.said(day));
            // And the commit, as Show History shows one.
            let folder = flows.state.borrow().workspace.clone();
            if let (Some(commit), Some((workspace, root))) = (&origin.commit, folder)
                && !origin.cancelled
            {
                this.git_view()
                    .show_commit(workspace, root, commit.id.clone());
                this.say(&origin.said(day));
            }
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
    flows.state.borrow_mut().origin_polling = Some(source);
}

/// A time as a day where the person is: `2026-12-08`.
pub(crate) fn day(time: i64) -> String {
    glib::DateTime::from_unix_local(time)
        .and_then(|date| date.format("%Y-%m-%d"))
        .map(|day| day.to_string())
        .unwrap_or_default()
}

// MARK: Architecture rules

/// The last check of the window's rules that is done, if one is: for the
/// Settings window's Architecture Rules page.
/// What the window's last look that is done found, if it has looked.
pub(crate) fn last_progress(window: &Window) -> Option<Progress> {
    window.flows().state.borrow().progress.clone()
}

/// What a change to the folder's rules from the Flow Console leads to: a
/// look again if one has been made, and the rules checked again.
pub(crate) fn config_changed(window: &Window) {
    forget_summary(window);
    rules::rules_changed(window);
}

/// Forgets the summary Why Is This reads: what the folder reaches may
/// have changed.
fn forget_summary(window: &Window) {
    let summary = window.flows().state.borrow_mut().why.forget();
    if let Some(summary) = summary {
        let _ = window
            .engine()
            .run("flow.summary_cancel", json!({ "summary": summary }));
    }
}

/// What the editor's menu calls Why Is This on the caret's line.
pub(crate) fn why_title(window: &Window) -> Option<String> {
    why::menu_title(window)
}

thread_local! {
    /// The breaks of a capability the last check of each folder found,
    /// by the folder's root: what a problem's note says under it.
    static CARRYING: std::cell::RefCell<Vec<(PathBuf, arch::Progress)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Keeps the breaks of a capability `progress` found in `root`.
fn keep_carrying(root: &Path, progress: &arch::Progress) {
    let kept = arch::Progress {
        broken: progress
            .broken
            .iter()
            .filter(|broken| broken.capability.is_some())
            .cloned()
            .collect(),
        ..arch::Progress::default()
    };
    CARRYING.with(|all| {
        let mut all = all.borrow_mut();
        all.retain(|(had, _)| had != root);
        all.push((root.to_path_buf(), kept));
    });
}

/// What is said under a problem at `line` and `column` of the file at
/// `path` that is a call carrying a capability where it may not be: the
/// `breaks:`, `why:` and `use:` lines (docs/capabilities.md,
/// "Enforcement"). Nothing for any other problem.
pub(crate) fn capability_lines(path: &Path, line: u64, column: u64) -> Vec<String> {
    CARRYING.with(|all| {
        all.borrow()
            .iter()
            .filter_map(|(root, progress)| {
                let file = path.strip_prefix(root).ok()?.to_string_lossy().into_owned();
                let at = drift_shell::flow::Place {
                    line,
                    column,
                    ..drift_shell::flow::Place::default()
                };
                let lines = arch::capability_lines(progress, &file, at);
                (!lines.is_empty()).then_some(lines)
            })
            .next()
            .unwrap_or_default()
    })
}

/// Checks the folder's architecture rules now, unless a check is under way
/// or booked: the Flow Console opened on a folder not yet checked.
pub(crate) fn check_soon(window: &Window) {
    let flows = window.flows();
    let idle = {
        let state = flows.state.borrow();
        state.check.is_none() && state.check_booked.is_none() && state.checked.is_none()
    };
    if idle {
        book_check(window, Duration::ZERO);
    }
}

/// Draws the Flow Console again, if the window has it: a look or a check
/// is done.
fn console_follows(window: &Window) {
    if let Some(console) = window.console() {
        console.draw();
    }
}

/// Draws one part of the Flow Console again, if the window has it.
fn console_part(window: &Window, key: &'static str) {
    if let Some(console) = window.console() {
        console.draw_part(key);
    }
}

/// Whether the folder's assertions are being checked now: None if not,
/// else how far the check has read, once it has said.
pub(crate) fn checking(window: &Window) -> Option<Option<arch::Progress>> {
    let flows = window.flows();
    let state = flows.state.borrow();
    state.check.map(|_| state.checking.clone())
}

/// What a check reads of the folder's `.drift`, as it is now.
pub(super) fn check_inputs(root: &Path) -> drift_shell::assertions::Inputs {
    let read =
        |name: &str| std::fs::read_to_string(root.join(".drift").join(name)).unwrap_or_default();
    drift_shell::assertions::Inputs::of(&read("flow.toml"), &read("accepted.toml"))
}

pub(crate) fn checked(window: &Window) -> Option<arch::Progress> {
    window.flows().state.borrow().checked.clone()
}

/// The folder's own rules, as written.
fn rules_text(root: &Path) -> String {
    std::fs::read_to_string(root.join(".drift").join("flow.toml")).unwrap_or_default()
}

/// Books a check of the folder's rules in `wait`, in place of one booked.
fn book_check(window: &Window, wait: Duration) {
    let flows = window.flows();
    if let Some(source) = flows.state.borrow_mut().check_booked.take() {
        source.remove();
    }
    let this = window.clone();
    let source = glib::timeout_add_local_once(wait, move || {
        this.flows().state.borrow_mut().check_booked = None;
        check(&this, false);
    });
    flows.state.borrow_mut().check_booked = Some(source);
}

/// Checks what the folder requires of its paths, if it requires anything;
/// and, if `listing`, lists what breaks a rule once the check is done.
fn check(window: &Window, listing: bool) {
    // A check made by itself does not open a folder: the window's file
    // finder opens it when it is first asked, and lists it then.
    let folder = if listing {
        window.workspace()
    } else {
        window.workspace_opened()
    };
    let Some((workspace, root)) = folder else {
        if listing {
            window.say("Rules are a folder's: open one, or a file in one");
        }
        return;
    };
    let flows = window.flows();
    flows.state.borrow_mut().waiting_since = None;
    // Another folder came in front: what was found in the last one is
    // not this one's, and what this one breaks is said as new.
    let other_folder = {
        let mut state = flows.state.borrow_mut();
        let other = state.checked_root.as_ref() != Some(&root);
        if other {
            state.checked_root = Some(root.clone());
            state.rechecks.forget();
        }
        other
    };
    if other_folder {
        let had = flows.state.borrow_mut().checked.take();
        if let Some(panel) = flows.state.borrow().panel.clone() {
            panel.set_rules(&arch::Progress::default());
        }
        if had.is_some_and(|had| !had.broken.is_empty()) {
            window.redraw();
        }
    }
    if !arch::requires(&rules_text(&root)) {
        if listing {
            window.say("This folder requires nothing yet: see [[require]] in docs/flow.md");
        }
        let had = flows.state.borrow_mut().checked.take();
        if had.is_some_and(|had| !had.broken.is_empty()) {
            window.redraw();
        }
        return;
    }
    if flows.state.borrow().workspace.is_none() {
        flows.state.borrow_mut().workspace = Some((workspace, root.clone()));
    }
    match window
        .engine()
        .run("arch.start", json!({ "workspace": workspace }))
    {
        Ok(started) => {
            {
                let mut state = flows.state.borrow_mut();
                state.check = started.get("check").and_then(Value::as_u64);
                state.checking = None;
                state.list_check |= listing;
                state.rechecks.started(&check_inputs(&root));
            }
            // The console says a check is under way.
            console_part(window, "checking");
        }
        Err(failure) => {
            flows.state.borrow_mut().rechecks.forget();
            window.say(&format!("The rules could not be checked: {failure}"));
            return;
        }
    }
    if flows.state.borrow().check_polling.is_some() {
        return;
    }
    let this = window.clone();
    let source = glib::timeout_add_local(POLL, move || {
        if poll_check(&this) {
            glib::ControlFlow::Continue
        } else {
            this.flows().state.borrow_mut().check_polling = None;
            glib::ControlFlow::Break
        }
    });
    flows.state.borrow_mut().check_polling = Some(source);
}

/// Asks how the check is getting on. Whether to ask again.
fn poll_check(window: &Window) -> bool {
    let flows = window.flows();
    let Some(check) = flows.state.borrow().check else {
        return false;
    };
    let progress: arch::Progress = match window
        .engine()
        .run("arch.poll", json!({ "check": check }))
        .map(serde_json::from_value)
    {
        Ok(Ok(progress)) => progress,
        _ => {
            {
                let mut state = flows.state.borrow_mut();
                state.check = None;
                state.checking = None;
                state.rechecks.forget();
            }
            console_part(window, "checking");
            return false;
        }
    };
    if !progress.done {
        // How far it has read, for the console to say.
        let moved = {
            let mut state = flows.state.borrow_mut();
            let moved = state
                .checking
                .as_ref()
                .is_none_or(|had| had.read != progress.read || had.files != progress.files);
            if moved {
                state.checking = Some(arch::Progress {
                    files: progress.files,
                    read: progress.read,
                    ..arch::Progress::default()
                });
            }
            moved
        };
        if moved {
            console_part(window, "checking");
        }
        return true;
    }
    {
        let mut state = flows.state.borrow_mut();
        state.check = None;
        state.checking = None;
    }
    if progress.cancelled {
        flows.state.borrow_mut().rechecks.forget();
        console_part(window, "checking");
        return false;
    }
    for problem in &progress.problems {
        crate::log::problem("a rule has a problem", problem);
    }
    let before = flows.state.borrow_mut().checked.take();
    if let Some(news) = arch::news(&progress, before.as_ref()) {
        window.say(&news);
    }
    let listing = std::mem::take(&mut flows.state.borrow_mut().list_check);
    if let Some(panel) = flows.state.borrow().panel.clone() {
        panel.set_rules(&progress);
    }
    if listing {
        list_broken(window, &progress);
    }
    let root = flows.state.borrow().checked_root.clone();
    if let Some(root) = root {
        keep_carrying(&root, &progress);
    }
    flows.state.borrow_mut().checked = Some(progress);
    console_follows(window);
    // The engine has marked what breaks a rule in what is open.
    window.redraw();
    false
}

/// Lists what breaks a rule; choosing one goes to its sink.
fn list_broken(window: &Window, progress: &arch::Progress) {
    let rows = arch::rows(progress);
    if rows.is_empty() {
        window.say(&arch::standing(progress));
        return;
    }
    let Some(root) = window
        .flows()
        .state
        .borrow()
        .workspace
        .as_ref()
        .map(|(_, root)| root.clone())
    else {
        return;
    };
    let items: Vec<picker::Item> = rows
        .iter()
        .map(|row| picker::Item {
            title: row.title.clone(),
            detail: row.detail.clone(),
            ..picker::Item::default()
        })
        .collect();
    let shown: Rc<RefCell<Vec<usize>>> = Rc::new(RefCell::new(Vec::new()));
    let found = Rc::clone(&shown);
    let this = window.clone();
    let standing = arch::standing(progress);
    window.say(&standing);
    picker::present(
        &window.window,
        picker::Source {
            placeholder: "What violates a rule",
            search: Box::new(move |typed| {
                let typed = typed.to_lowercase();
                let fits: Vec<usize> = (0..items.len())
                    .filter(|&i| {
                        typed.is_empty()
                            || items[i].title.to_lowercase().contains(&typed)
                            || items[i].detail.to_lowercase().contains(&typed)
                    })
                    .collect();
                let found_items = fits.iter().map(|&i| items[i].clone()).collect();
                found.replace(fits);
                picker::Found {
                    items: found_items,
                    pending: false,
                }
            }),
            choose: Box::new(move |index| {
                let Some(&row) = shown.borrow().get(index) else {
                    return;
                };
                let row = &rows[row];
                this.go_to(&root.join(&row.file), row.at.line, row.at.column, true);
            }),
        },
    );
}

// MARK: Shared pieces

/// Asks for a line of text in a dialog over the window, and hands what was
/// typed to `then` if `confirm` was pressed.
fn ask_text(
    window: &Window,
    heading: &str,
    body: &str,
    placeholder: &str,
    confirm: &str,
    then: impl Fn(String) + 'static,
) {
    let alert = adw::AlertDialog::new(Some(heading), Some(body));
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some(placeholder));
    entry.set_activates_default(true);
    alert.set_extra_child(Some(&entry));
    let field = entry.clone();
    alert.add_responses(&[("cancel", "Cancel"), ("ok", confirm)]);
    alert.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    alert.set_default_response(Some("ok"));
    alert.set_close_response("cancel");
    alert.connect_response(None, move |_, response| {
        if response == "ok" {
            then(entry.text().to_string());
        }
    });
    alert.present(Some(&window.window));
    glib::idle_add_local_once(move || {
        field.grab_focus();
    });
}

/// Show Flow Graph: what was found, drawn, in a window beside this one.
fn show_graph(window: &Window) {
    let flows = window.flows();
    if flows.state.borrow().progress.is_none() {
        window.say("Nothing has been looked for yet: Find Flows first");
        return;
    }
    let existing = flows.state.borrow().graph.clone();
    let graph = match existing {
        Some(graph) => graph,
        None => {
            let this = window.clone();
            let graph = Rc::new(graph::GraphWindow::new(
                &window.window,
                graph::Handlers {
                    node: Box::new({
                        let this = this.clone();
                        move |file, line, column| {
                            let root = this
                                .flows()
                                .state
                                .borrow()
                                .workspace
                                .as_ref()
                                .map(|(_, root)| root.clone());
                            if let Some(root) = root {
                                this.go_to(&root.join(file), line, column, false);
                            }
                        }
                    }),
                    hop: Box::new({
                        let this = this.clone();
                        move |path, hop| {
                            let flows = this.flows();
                            let before = flows.state.borrow().list.rows();
                            flows.state.borrow_mut().list.select_step(path, hop + 1);
                            let after = flows.state.borrow().list.rows();
                            refresh(&this, before != after);
                            show_step(&this, false);
                        }
                    }),
                    walk: Box::new({
                        let this = this.clone();
                        move |delta| {
                            let flows = this.flows();
                            let before = flows.state.borrow().list.rows();
                            if flows.state.borrow_mut().list.walk(delta) {
                                let after = flows.state.borrow().list.rows();
                                refresh(&this, before != after);
                                show_step(&this, false);
                            }
                        }
                    }),
                    closed: Box::new(move || {
                        this.flows().state.borrow_mut().graph = None;
                    }),
                },
            ));
            flows.state.borrow_mut().graph = Some(Rc::clone(&graph));
            graph
        }
    };
    {
        let state = flows.state.borrow();
        graph.set_paths(state.list.paths());
        graph.pick(state.list.picked());
    }
    graph.window.present();
}

/// `color` written for CSS and Pango markup.
pub(crate) fn hex(color: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
}

/// The flow panel's look.
pub fn style(theme: &ThemeColors) -> String {
    let background = hex(theme.background.mixed(theme.foreground, 0.04));
    let rule = hex(theme.foreground.mixed(theme.background, 0.85));
    let selected = hex(theme.background.mixed(theme.foreground, 0.14));
    let subtext = hex(theme.color(Accent::Subtext.source()));
    format!(
        ".drift-flow {{ background-color: {background}; border-right: 1px solid {rule}; }}
         .drift-flow list {{ background: none; }}
         .drift-flow-head {{ padding: 6px 6px 2px 12px; }}
         .drift-flow-title {{ font-weight: bold; font-size: 0.8em; letter-spacing: 1px; color: {subtext}; }}
         .drift-flow-folder {{ font-size: 0.8em; color: {subtext}; }}
         .drift-flow-status {{ font-size: 0.82em; color: {subtext}; padding: 2px 12px 6px 12px; }}
         .drift-flow-rules {{ font-size: 0.82em; padding: 4px 12px 6px 12px; border-top: 1px solid {rule}; }}
         .drift-flow list row {{ padding: 3px 6px; border-radius: 5px; margin: 0 5px; }}
         .drift-flow list row:hover {{ background-color: alpha({selected}, 0.5); }}
         .drift-flow list row:selected {{ background-color: {selected}; }}
         .drift-flow-heading {{ font-size: 0.75em; font-weight: bold; letter-spacing: 1px;
            color: {subtext}; padding-top: 8px; }}
         .drift-flow-path {{ font-weight: 600; }}
         .drift-flow-group {{ font-weight: bold; }}
         .drift-flow list row.drift-flow-group-row {{ margin-top: 4px; }}
         .drift-flow-count {{ font-size: 0.78em; color: {subtext}; padding: 0 6px;
            border-radius: 8px; background-color: alpha({subtext}, 0.16); }}
         .drift-flow-small {{ font-size: 0.82em; color: {subtext}; }}
         .drift-flow-code {{ font-family: monospace; font-size: 0.82em; color: {subtext}; }}
         .drift-flow-arrow {{ color: {subtext}; min-width: 12px; }}
         .drift-history-text {{ font-family: monospace; }}
         .drift-caps-group {{ color: {subtext}; font-weight: bold; font-size: 0.86em; }}
         .drift-caps-site {{ min-height: 0; padding: 1px 6px; }}
         .drift-caps-why {{ font-family: monospace; font-size: 0.86em; }}"
    )
}
