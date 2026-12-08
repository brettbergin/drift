//! What every git view and command shares: running a git command that
//! changes something (putting the engine's question first when it asks
//! one, and saying git's reason when it refuses), asking for a name, and
//! a picker over a list.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use serde_json::Value;

use crate::engine::Shared;
use crate::git;
use crate::picker::{self, Found, Item, Source};
use drift_shell::fuzzy;
use drift_shell::git as model;

/// Says `heading` and `body` over `parent`, with an OK.
pub fn alert(parent: &impl IsA<gtk::Widget>, heading: &str, body: &str) {
    let alert = adw::AlertDialog::new(Some(heading), Some(body));
    alert.add_response("ok", "OK");
    alert.present(Some(parent));
}

/// Runs the git command `name`, which changes something. If the engine
/// answers with a question (what would be lost), it is put to the person
/// first, and the command runs again, confirmed, only on yes. A refusal is
/// said over `parent`. `done` gets the answer once it is done.
pub fn act(
    parent: &impl IsA<gtk::Widget>,
    engine: &Shared,
    name: &'static str,
    args: Value,
    done: impl Fn(Value) + 'static,
) {
    act_rc(
        parent.as_ref().clone(),
        engine.clone(),
        name,
        args,
        Rc::new(done),
    );
}

fn act_rc(
    parent: gtk::Widget,
    engine: Shared,
    name: &'static str,
    args: Value,
    done: Rc<dyn Fn(Value)>,
) {
    let again = (parent.clone(), engine.clone(), args.clone());
    git::ask(&engine, name, args, move |answer| {
        let (parent, engine, args) = again;
        match answer {
            Ok(answer) => match model::confirm(&answer) {
                Some((message, detail)) => {
                    let question = adw::AlertDialog::new(Some(&message), Some(&detail));
                    question.add_response("cancel", "Cancel");
                    question.add_response("go", "Go Ahead");
                    question.set_response_appearance("go", adw::ResponseAppearance::Destructive);
                    question.set_default_response(Some("cancel"));
                    question.set_close_response("cancel");
                    let parent_for = parent.clone();
                    question.connect_response(None, move |_, response| {
                        if response == "go" {
                            let mut args = args.clone();
                            args["confirmed"] = Value::Bool(true);
                            act_rc(
                                parent_for.clone(),
                                engine.clone(),
                                name,
                                args,
                                Rc::clone(&done),
                            );
                        }
                    });
                    question.present(Some(&parent));
                }
                None => done(answer),
            },
            Err(error) => {
                if error.get("code").and_then(Value::as_str) != Some("cancelled") {
                    alert(&parent, "git refused", &model::refusal(&error));
                }
            }
        }
    });
}

/// What [`prompt`] asks.
pub struct Prompt<'a> {
    pub heading: &'a str,
    pub body: &'a str,
    /// What the field holds at first.
    pub text: &'a str,
    /// The button that takes it.
    pub go: &'a str,
    /// Whether nothing typed is an answer too.
    pub empty: bool,
}

/// Asks for a line of text over `parent`; `then` gets it.
pub fn prompt(parent: &impl IsA<gtk::Widget>, asked: &Prompt, then: impl Fn(String) + 'static) {
    let dialog = adw::AlertDialog::new(Some(asked.heading), Some(asked.body));
    let entry = gtk::Entry::new();
    entry.set_text(asked.text);
    entry.set_activates_default(true);
    dialog.set_extra_child(Some(&entry));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("go", asked.go);
    dialog.set_response_appearance("go", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("go"));
    dialog.set_close_response("cancel");
    let empty = asked.empty;
    if !empty {
        dialog.set_response_enabled("go", !asked.text.trim().is_empty());
        let weak = dialog.downgrade();
        entry.connect_changed(move |entry| {
            if let Some(dialog) = weak.upgrade() {
                dialog.set_response_enabled("go", !entry.text().trim().is_empty());
            }
        });
    }
    let field = entry.clone();
    dialog.connect_response(None, move |_, response| {
        let text = field.text().trim().to_owned();
        if response == "go" && (empty || !text.is_empty()) {
            then(text);
        }
    });
    dialog.present(Some(parent));
    entry.grab_focus();
}

/// A picker over `items` that narrows as you type (by title, then by
/// detail); `choose` gets the index in `items` of the one taken.
pub fn pick(
    parent: &impl IsA<gtk::Widget>,
    placeholder: &'static str,
    items: Vec<Item>,
    choose: impl Fn(usize) + 'static,
) {
    let shown = Rc::new(RefCell::new(Vec::<usize>::new()));
    let listed = Rc::clone(&shown);
    let search = move |query: &str| {
        let mut ranked: Vec<(i64, usize, Item)> = items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                let mut item = item.clone();
                if query.is_empty() {
                    return Some((0, index, item));
                }
                if let Some(found) = fuzzy::matches(query, &item.title) {
                    item.title_marks = found.positions;
                    return Some((found.score, index, item));
                }
                let found = fuzzy::matches(query, &item.detail)?;
                item.detail_marks = found.positions;
                Some((found.score - 1_000, index, item))
            })
            .collect();
        if !query.is_empty() {
            ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        }
        listed.replace(ranked.iter().map(|(_, index, _)| *index).collect());
        Found {
            items: ranked.into_iter().map(|(_, _, item)| item).collect(),
            pending: false,
        }
    };
    picker::present(
        parent,
        Source {
            placeholder,
            search: Box::new(search),
            choose: Box::new(move |row| {
                if let Some(index) = shown.borrow().get(row) {
                    choose(*index);
                }
            }),
        },
    );
}

/// A row of a picker: a title and, dimmer beside it, a detail.
pub fn item(title: impl Into<String>, detail: impl Into<String>) -> Item {
    Item {
        title: title.into(),
        detail: detail.into(),
        ..Item::default()
    }
}

/// Seconds since 1970, now.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| i64::try_from(since.as_secs()).unwrap_or(0))
}
