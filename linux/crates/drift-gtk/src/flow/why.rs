//! Why Is This <Capability>? (`flow.why_capability`, in the editor's
//! menu): what the line with the caret reaches at the edge of the
//! language's runtime, and the chain of calls that takes it there, shown
//! under the line in a popover whose lines go to where each call is
//! (docs/capabilities.md; docs/flow.md, "Effect summaries").
//!
//! The chain is `flow.why`'s, which reads a folder's summary of what each
//! function reaches (`flow.summary_start`): the first asking sums the
//! folder up, off the window's thread, and later ones use that summary
//! until a file is saved or the rules change. What is not drawing is
//! `drift_shell::capabilities`.

use std::path::Path;

use adw::prelude::*;
use gtk::glib;
use serde_json::{Value, json};

use super::POLL;
use crate::editor::EditorView;
use crate::window::Window;
use drift_shell::capabilities::{self, Defined, Shown, Why};

/// A window's summary for Why Is This, and the place waiting for it.
#[derive(Default)]
pub(super) struct WhyState {
    /// The summary, by the folder's number and its own, once started.
    summary: Option<(u64, u64)>,
    done: bool,
    polling: Option<glib::SourceId>,
    /// Where it was asked, waiting for the summary: the file from the
    /// folder's root, the line and the column.
    waiting: Option<(String, u64, u64)>,
}

impl WhyState {
    /// Forgets the summary: the folder changed. Whatever it is doing is
    /// called off.
    pub(super) fn forget(&mut self) -> Option<u64> {
        if let Some(source) = self.polling.take() {
            source.remove();
        }
        self.done = false;
        self.waiting = None;
        self.summary.take().map(|(_, summary)| summary)
    }
}

/// The capabilities the folder goes by, as `flow.config` says them.
fn defined(window: &Window, workspace: u64) -> Vec<Defined> {
    window
        .engine()
        .run("flow.config", json!({ "workspace": workspace }))
        .ok()
        .and_then(|config| config.get("capabilities").cloned())
        .and_then(|all| serde_json::from_value(all).ok())
        .unwrap_or_default()
}

/// The file the editor shows, from the folder's root.
fn file_of(window: &Window, editor: &EditorView, root: &Path) -> Option<String> {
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

/// What the editor's menu calls the command on the caret's line: the
/// capability the line's own sites carry, where they carry one.
pub(crate) fn menu_title(window: &Window) -> Option<String> {
    let editor = window.editor()?;
    let (workspace, _) = window.workspace()?;
    let (line, _) = editor.caret();
    let effects = editor
        .engine()
        .run("flow.effects", json!({ "doc": editor.doc() }))
        .ok()?;
    let sites = capabilities::sites_on(&effects, line);
    if sites.is_empty() {
        return None;
    }
    let defined = defined(window, workspace);
    Some(capabilities::why_title(&capabilities::carried_by(
        &sites, &defined,
    )))
}

/// Why Is This: says why the caret's line reaches what it does, once the
/// folder is summed up.
pub(super) fn why_here(window: &Window) {
    let Some((workspace, root)) = super::folder(window) else {
        return;
    };
    let Some(editor) = window.editor() else {
        window.say("Put the caret on a line of a file of the folder");
        return;
    };
    let Some(file) = file_of(window, &editor, &root) else {
        window.say("Why Is This is about a file of the folder: this one is not in it");
        return;
    };
    let (line, column) = editor.caret();
    let flows = window.flows();
    let ready = {
        let state = flows.state.borrow();
        state
            .why
            .summary
            .filter(|(of, _)| *of == workspace && state.why.done)
            .map(|(_, summary)| summary)
    };
    if let Some(summary) = ready {
        answer(window, summary, &file, line, u64::from(column));
        return;
    }
    flows.state.borrow_mut().why.waiting = Some((file, line, u64::from(column)));
    let started = flows
        .state
        .borrow()
        .why
        .summary
        .is_some_and(|(of, _)| of == workspace);
    if !started {
        match window
            .engine()
            .run("flow.summary_start", json!({ "workspace": workspace }))
        {
            Ok(answer) => {
                let summary = answer.get("summary").and_then(Value::as_u64);
                let mut state = flows.state.borrow_mut();
                state.why.summary = summary.map(|summary| (workspace, summary));
                state.why.done = false;
            }
            Err(failure) => {
                window.say(&format!(
                    "What the folder reaches could not be worked out: {failure}"
                ));
                return;
            }
        }
    }
    window.say("Working out what each function of the folder reaches, to say why...");
    if flows.state.borrow().why.polling.is_some() {
        return;
    }
    let this = window.clone();
    let source = glib::timeout_add_local(POLL, move || {
        if poll(&this) {
            glib::ControlFlow::Continue
        } else {
            this.flows().state.borrow_mut().why.polling = None;
            glib::ControlFlow::Break
        }
    });
    flows.state.borrow_mut().why.polling = Some(source);
}

/// Asks how the summary is getting on; once it is done, answers what
/// waited. Whether to ask again.
fn poll(window: &Window) -> bool {
    let flows = window.flows();
    let Some((_, summary)) = flows.state.borrow().why.summary else {
        return false;
    };
    let polled = window.engine().run(
        "flow.summary_poll",
        json!({ "summary": summary, "limit": 1 }),
    );
    let Ok(polled) = polled else {
        flows.state.borrow_mut().why.forget();
        window.say("What the folder reaches could not be worked out");
        return false;
    };
    if polled.get("done").and_then(Value::as_bool) != Some(true) {
        return true;
    }
    if polled.get("cancelled").and_then(Value::as_bool) == Some(true) {
        flows.state.borrow_mut().why.forget();
        return false;
    }
    let waiting = {
        let mut state = flows.state.borrow_mut();
        state.why.done = true;
        state.why.waiting.take()
    };
    if let Some((file, line, column)) = waiting {
        answer(window, summary, &file, line, column);
    }
    false
}

/// Asks `flow.why` of the place and shows what it says.
fn answer(window: &Window, summary: u64, file: &str, line: u64, column: u64) {
    let Some((workspace, root)) = window.workspace() else {
        return;
    };
    let why = window.engine().run(
        "flow.why",
        json!({ "summary": summary, "file": file, "line": line, "column": column }),
    );
    let why: Why = match why.map(serde_json::from_value) {
        Ok(Ok(why)) => why,
        Ok(Err(error)) => {
            crate::log::problem(
                "flow.why answered what was not understood",
                &error.to_string(),
            );
            return;
        }
        Err(failure) => {
            window.say(&format!("Why could not be said: {}", failure.message));
            return;
        }
    };
    let defined = defined(window, workspace);
    let (heading, shown) = capabilities::why_shown(&why, &defined, line);
    window.say("");
    show(window, &root, &heading, &shown);
}

/// The popover under the caret's line: what it reaches, and each chain,
/// a line a call.
fn show(window: &Window, root: &Path, heading: &str, shown: &[Shown]) {
    let Some(editor) = window.editor() else {
        return;
    };
    let column = gtk::Box::new(gtk::Orientation::Vertical, 4);
    column.set_margin_top(8);
    column.set_margin_bottom(8);
    column.set_margin_start(10);
    column.set_margin_end(10);
    column.set_width_request(620);
    let title = gtk::Label::new(Some(heading));
    title.set_xalign(0.0);
    title.add_css_class("heading");
    column.append(&title);
    let popover = gtk::Popover::new();
    for chain in shown {
        let head = gtk::Label::new(Some(&chain.heading));
        head.set_xalign(0.0);
        head.set_margin_top(6);
        head.add_css_class("dim-label");
        column.append(&head);
        for step in &chain.steps {
            let label = gtk::Label::new(Some(&step.text));
            label.set_xalign(0.0);
            label.set_wrap(true);
            label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            label.add_css_class("monospace");
            label.add_css_class("caption");
            // A line of the folder's own goes to where it is; a line
            // inside a package is to read.
            let place = step
                .file
                .as_ref()
                .map(|file| root.join(file))
                .filter(|path| path.is_file())
                .zip(step.line);
            match place {
                Some((path, line)) => {
                    let go = gtk::Button::new();
                    go.add_css_class("flat");
                    go.set_child(Some(&label));
                    go.set_tooltip_text(Some("Go to this line"));
                    let (this, popover) = (window.clone(), popover.clone());
                    go.connect_clicked(move |_| {
                        popover.popdown();
                        go_to(&this, &path, line);
                    });
                    column.append(&go);
                }
                None => {
                    label.set_margin_start(12);
                    column.append(&label);
                }
            }
        }
    }
    if !shown.is_empty() {
        let note = gtk::Label::new(Some(
            "By calls, as drift works them out: a link that is not sure says so, and nothing blocks on it.",
        ));
        note.set_xalign(0.0);
        note.set_wrap(true);
        note.set_margin_top(6);
        note.add_css_class("dim-label");
        note.add_css_class("caption");
        column.append(&note);
    }
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroller.set_propagate_natural_height(true);
    scroller.set_max_content_height(360);
    scroller.set_min_content_width(560);
    scroller.set_child(Some(&column));
    popover.set_child(Some(&scroller));
    popover.add_css_class("drift-why");
    popover.set_position(gtk::PositionType::Bottom);
    popover.set_parent(&editor);
    popover.set_pointing_to(Some(&editor.caret_rect()));
    popover.connect_closed(|popover| {
        let popover = popover.clone();
        glib::idle_add_local_once(move || popover.unparent());
    });
    popover.popup();
}

fn go_to(window: &Window, path: &Path, line: u64) {
    window.go_to(path, line, 0, true);
}
