//! Asking git, which answers later (AGENTS.md: nothing waits on git).
//!
//! A `git.*` command answers with a request number, and its answer comes
//! as an event of `git.poll`. Events are handed over once, so the app
//! polls in one place, here, and hands each answer to whoever asked, and
//! each "this repository may have changed" to whoever listens for that
//! folder. Polling runs on the main loop while an answer is awaited.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use gtk::glib;
use serde_json::{Value, json};

use crate::engine::Shared;

type Answered = Box<dyn FnOnce(Result<Value, Value>)>;
/// Told a workspace may have changed; false once it no longer listens.
type Changed = Box<dyn Fn() -> bool>;

#[derive(Default)]
struct Waiting {
    answers: HashMap<u64, Answered>,
    listeners: Vec<(u64, Changed)>,
    polling: bool,
}

thread_local! {
    static WAITING: RefCell<Waiting> = RefCell::new(Waiting::default());
}

/// Runs the git command `name` with `args`, and calls `answered` with its
/// `result` (or its `error`) once git has answered.
pub fn ask(
    engine: &Shared,
    name: &str,
    args: Value,
    answered: impl FnOnce(Result<Value, Value>) + 'static,
) {
    let request = match engine.run(name, args) {
        Ok(started) => started.get("request").and_then(Value::as_u64),
        Err(failure) => {
            answered(Err(
                json!({ "code": failure.code, "message": failure.message }),
            ));
            return;
        }
    };
    let Some(request) = request else {
        answered(Err(json!({ "code": "no_request" })));
        return;
    };
    WAITING.with(|waiting| {
        waiting
            .borrow_mut()
            .answers
            .insert(request, Box::new(answered));
    });
    poll_soon(engine);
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
            waiting.polling = !waiting.answers.is_empty();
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
                    WAITING.with(|waiting| waiting.borrow_mut().answers.remove(&request))
                });
                if let Some(answered) = answered {
                    match event.get("error") {
                        Some(error) if !error.is_null() => answered(Err(error.clone())),
                        _ => answered(Ok(event.get("result").cloned().unwrap_or(Value::Null))),
                    }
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
