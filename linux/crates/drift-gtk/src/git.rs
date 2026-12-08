//! Asking git, which answers later (AGENTS.md: nothing waits on git).
//!
//! A `git.*` command answers with a request number, and its answer comes
//! as an event of `git.poll`. Events are handed over once, so the app
//! polls in one place, here, and hands each answer to whoever asked, and
//! each "this repository may have changed" to whoever listens for that
//! folder. Polling runs on the main loop while an answer is awaited.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Duration;

use gtk::glib;
use serde_json::{Value, json};

use crate::engine::Shared;

type Answered = Box<dyn FnOnce(Result<Value, Value>)>;
/// Told how far a fetch, a pull, or a push has got.
type Progressed = Box<dyn Fn(&Value)>;
/// Told a workspace may have changed; false once it no longer listens.
type Changed = Box<dyn Fn() -> bool>;
/// Told a document's lines were marked again; false once it no longer
/// listens.
type Lines = Box<dyn Fn(u64) -> bool>;

#[derive(Default)]
struct Waiting {
    answers: HashMap<u64, Answered>,
    progress: HashMap<u64, Progressed>,
    listeners: Vec<(u64, Changed)>,
    /// Told a document's lines were compared with the index again; false
    /// once it no longer listens.
    lines: Vec<Lines>,
    polling: bool,
    /// A document's text changed since the last poll: the next poll has
    /// it compared.
    expects_lines: bool,
    /// The engine said a comparison is still going on.
    comparing: bool,
}

thread_local! {
    static WAITING: RefCell<Waiting> = RefCell::new(Waiting::default());
    /// `git.enabled`: while false, git is asked nothing.
    static ENABLED: Cell<bool> = const { Cell::new(true) };
}

/// Whether drift asks git anything (`git.enabled`).
pub fn enabled() -> bool {
    ENABLED.with(Cell::get)
}

/// Turns asking git on or off. Off, every [`ask`] is answered at once
/// with `git_off`, and nothing is polled.
pub fn set_enabled(on: bool) {
    ENABLED.with(|enabled| enabled.set(on));
}

/// Runs the git command `name` with `args`, and calls `answered` with its
/// `result` (or its `error`) once git has answered. The request's number,
/// if git took it (to call a fetch, pull, or push off with `git.cancel`).
pub fn ask(
    engine: &Shared,
    name: &str,
    args: Value,
    answered: impl FnOnce(Result<Value, Value>) + 'static,
) -> Option<u64> {
    if !enabled() {
        answered(Err(json!({
            "code": "git_off",
            "message": drift_shell::git::TURNED_OFF,
        })));
        return None;
    }
    let request = match engine.run(name, args) {
        Ok(started) => started.get("request").and_then(Value::as_u64),
        Err(failure) => {
            answered(Err(
                json!({ "code": failure.code, "message": failure.message }),
            ));
            return None;
        }
    };
    let Some(request) = request else {
        answered(Err(json!({ "code": "no_request" })));
        return None;
    };
    WAITING.with(|waiting| {
        waiting
            .borrow_mut()
            .answers
            .insert(request, Box::new(answered));
    });
    poll_soon(engine);
    Some(request)
}

/// As [`ask`], and calls `progressed` with each event that says how far
/// it has got (a fetch, a pull, or a push) until it is answered.
pub fn ask_watching(
    engine: &Shared,
    name: &str,
    args: Value,
    progressed: impl Fn(&Value) + 'static,
    answered: impl FnOnce(Result<Value, Value>) + 'static,
) -> Option<u64> {
    let request = ask(engine, name, args, answered)?;
    WAITING.with(|waiting| {
        let mut waiting = waiting.borrow_mut();
        // Answered already (a refusal before it started): nothing to watch.
        if waiting.answers.contains_key(&request) {
            waiting.progress.insert(request, Box::new(progressed));
        }
    });
    Some(request)
}

/// Calls `changed` whenever the repository of `workspace` may have
/// changed, until it answers false.
pub fn listen(workspace: u64, changed: impl Fn() -> bool + 'static) {
    WAITING.with(|waiting| {
        waiting
            .borrow_mut()
            .listeners
            .push((workspace, Box::new(changed)));
    });
}

/// Calls `marked` with a document's number whenever its lines have been
/// compared with the index again (`git.track`), until it answers false.
pub fn listen_lines(marked: impl Fn(u64) -> bool + 'static) {
    WAITING.with(|waiting| waiting.borrow_mut().lines.push(Box::new(marked)));
}

/// Says that the text of a tracked document has changed: polling, which
/// has the engine compare it with the index, goes on until it is done.
pub fn text_changed(engine: &Shared) {
    if !enabled() {
        return;
    }
    WAITING.with(|waiting| waiting.borrow_mut().expects_lines = true);
    poll_soon(engine);
}

fn poll_soon(engine: &Shared) {
    let start = WAITING.with(|waiting| {
        let mut waiting = waiting.borrow_mut();
        !std::mem::replace(&mut waiting.polling, true)
    });
    if !start {
        return;
    }
    let engine = engine.clone();
    glib::timeout_add_local(Duration::from_millis(40), move || {
        poll(&engine);
        let more = WAITING.with(|waiting| {
            let mut waiting = waiting.borrow_mut();
            waiting.polling =
                !waiting.answers.is_empty() || waiting.comparing || waiting.expects_lines;
            waiting.polling
        });
        if more {
            glib::ControlFlow::Continue
        } else {
            glib::ControlFlow::Break
        }
    });
}

fn poll(engine: &Shared) {
    let Ok(polled) = engine.run("git.poll", json!({})) else {
        return;
    };
    let comparing = polled.get("busy").and_then(Value::as_bool) == Some(true);
    WAITING.with(|waiting| {
        let mut waiting = waiting.borrow_mut();
        waiting.expects_lines = false;
        waiting.comparing = comparing;
    });
    let events = polled
        .get("events")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for event in events {
        match event.get("type").and_then(Value::as_str) {
            Some("answer") => {
                let request = event.get("request").and_then(Value::as_u64);
                let answered = request.and_then(|request| {
                    WAITING.with(|waiting| {
                        let mut waiting = waiting.borrow_mut();
                        waiting.progress.remove(&request);
                        waiting.answers.remove(&request)
                    })
                });
                if let Some(answered) = answered {
                    match event.get("error") {
                        Some(error) if !error.is_null() => answered(Err(error.clone())),
                        _ => answered(Ok(event.get("result").cloned().unwrap_or(Value::Null))),
                    }
                }
            }
            Some("progress") => {
                let request = event.get("request").and_then(Value::as_u64);
                // Taken out while it runs, and put back: it may ask git.
                let progressed = request.and_then(|request| {
                    WAITING.with(|waiting| waiting.borrow_mut().progress.remove(&request))
                });
                if let (Some(request), Some(progressed)) = (request, progressed) {
                    progressed(&event);
                    WAITING.with(|waiting| {
                        let mut waiting = waiting.borrow_mut();
                        if waiting.answers.contains_key(&request) {
                            waiting.progress.insert(request, progressed);
                        }
                    });
                }
            }
            Some("lines") => {
                if let Some(doc) = event.get("doc").and_then(Value::as_u64) {
                    lines_marked(doc);
                }
            }
            Some("changed") => {
                if let Some(workspace) = event.get("workspace").and_then(Value::as_u64) {
                    changed(workspace);
                }
            }
            _ => {}
        }
    }
}

fn changed(workspace: u64) {
    // Taken out while they run: a listener may ask git again.
    let listeners = WAITING.with(|waiting| std::mem::take(&mut waiting.borrow_mut().listeners));
    let kept: Vec<_> = listeners
        .into_iter()
        .filter(|(each, changed)| *each != workspace || changed())
        .collect();
    WAITING.with(|waiting| {
        waiting.borrow_mut().listeners.splice(0..0, kept);
    });
}

fn lines_marked(doc: u64) {
    let listeners = WAITING.with(|waiting| std::mem::take(&mut waiting.borrow_mut().lines));
    let kept: Vec<_> = listeners.into_iter().filter(|marked| marked(doc)).collect();
    WAITING.with(|waiting| {
        waiting.borrow_mut().lines.splice(0..0, kept);
    });
}
