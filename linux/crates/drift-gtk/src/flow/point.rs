//! Make This the Sanctioned Way... (`flow.point_capability`, in the
//! editor's menu): the function the caret is in is pointed at
//! (`flow.capability_point`); what it looks like and the functions shaped
//! like it are shown first, as suggestions; then it is made the sanctioned
//! way (`flow.capability_define`) of the capability its effects fit, or of
//! one of the folder's own named in words, or the capability it fits is
//! held to it in the console's Capabilities (docs/capabilities.md, C5;
//! docs/flow.md, "Fingerprints and look-alikes"). What is not drawing is
//! `drift_shell::lookalikes`.

use std::path::Path;

use adw::prelude::*;
use gtk::glib;
use serde_json::{Value, json};

use super::POLL;
use super::adopt::{self, tell};
use crate::window::Window;
use drift_shell::lookalikes::{self, Pointed};

/// The file the editor shows, from the folder's root.
fn file_here(window: &Window, root: &Path) -> Option<String> {
    let editor = window.editor()?;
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

/// Make This the Sanctioned Way...: points at the function the caret is
/// in, taking a census of the folder first if it has none.
pub(super) fn point_here(window: &Window) {
    let Some((workspace, root)) = super::folder(window) else {
        return;
    };
    let Some(editor) = window.editor() else {
        window.say("Open a project file and place the cursor inside a function.");
        return;
    };
    let Some(file) = file_here(window, &root) else {
        window.say("Choose a function in a file inside the open project.");
        return;
    };
    let (line, column) = editor.caret();
    let args = lookalikes::point_args(workspace, &file, line, u64::from(column));
    point(window, args);
}

/// Asks `flow.capability_point`; once the census it needs is done, shows
/// what it says.
fn point(window: &Window, args: Value) {
    let answer = window.engine().run("flow.capability_point", args.clone());
    let pointed: Pointed = match answer.map(serde_json::from_value) {
        Ok(Ok(pointed)) => pointed,
        Ok(Err(error)) => {
            crate::log::problem(
                "flow.capability_point answered what was not understood",
                &error.to_string(),
            );
            return;
        }
        Err(failure) if failure.code == "no_such_function" => {
            window.say("Place the cursor inside a function defined in this project.");
            return;
        }
        Err(failure) => {
            tell(window, "Couldn’t analyze this function", &failure.message);
            return;
        }
    };
    if pointed.done {
        window.say("");
        offer(window, &pointed);
        return;
    }
    // A census is under way: asked after until it is done, then the
    // same place is pointed at in it.
    window.say("Looking for similar functions in the project…");
    let census = pointed.capabilities;
    let mut again = args;
    if let Some(args) = again.as_object_mut() {
        args.remove("workspace");
        args.insert("capabilities".to_owned(), json!(census));
    }
    let this = window.clone();
    glib::timeout_add_local(POLL, move || {
        let polled = this.engine().run(
            "flow.capabilities_poll",
            json!({ "capabilities": census, "limit": 1 }),
        );
        match polled {
            Ok(polled) if polled.get("done").and_then(Value::as_bool) == Some(true) => {
                if polled.get("cancelled").and_then(Value::as_bool) == Some(true) {
                    this.say("The scan was stopped");
                } else {
                    point(&this, again.clone());
                }
                glib::ControlFlow::Break
            }
            Ok(_) => glib::ControlFlow::Continue,
            Err(failure) => {
                this.say(&format!("Project scan failed. {}", failure.message));
                glib::ControlFlow::Break
            }
        }
    });
}

/// A line of text in the dialog.
fn line(text: &str, dim: bool) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_xalign(0.0);
    if dim {
        label.add_css_class("dim-label");
        label.add_css_class("caption");
    }
    label
}

/// Shows what the function looks like and what is like it, then what it
/// can be made the sanctioned way of.
fn offer(window: &Window, pointed: &Pointed) {
    let Some((workspace, root)) = window.workspace() else {
        return;
    };
    let offer = pointed.offer();
    let alert = adw::AlertDialog::new(Some(&offer.heading), None);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
    column.set_size_request(640, -1);
    column.append(&line(&offer.looks, false));
    // What is like it, first: suggestions, a line each, going to it.
    let head = line(&offer.lookalikes_heading, false);
    head.add_css_class("heading");
    head.set_margin_top(6);
    column.append(&head);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    for alike in &offer.lookalikes {
        let go = gtk::Button::new();
        go.add_css_class("flat");
        let lines = gtk::Box::new(gtk::Orientation::Vertical, 1);
        lines.append(&line(alike.name(), false));
        lines.append(&line(&alike.detail(), true));
        lines.append(&line(&alike.evidence_said(), true));
        go.set_child(Some(&lines));
        go.set_tooltip_text(Some("Go to this function"));
        let (this, path, at) = (window.clone(), root.join(&alike.file), alike.at);
        let shown = alert.clone();
        go.connect_clicked(move |_| {
            shown.close();
            this.go_to(&path, at.line, at.column, true);
        });
        list.append(&go);
    }
    if !offer.lookalikes.is_empty() {
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroller.set_propagate_natural_height(true);
        scroller.set_max_content_height(220);
        scroller.set_child(Some(&list));
        column.append(&scroller);
    }
    for fit in &offer.fits {
        column.append(&line(fit, true));
    }
    // A capability of its own, named in words.
    let named = gtk::Entry::new();
    named.set_placeholder_text(Some("Capability name (for example, Round money)"));
    named.set_activates_default(true);
    let hint = line(
        "Name this capability to flag similar functions in the project. These suggestions won’t block commits.",
        true,
    );
    hint.set_margin_top(6);
    column.append(&hint);
    column.append(&named);
    alert.set_extra_child(Some(&column));
    let mut responses: Vec<(String, String)> = vec![("cancel".into(), "Cancel".into())];
    if let Some(fit) = &offer.fit {
        responses.push((
            "hold".into(),
            format!("Enforce as the Only Way of {}...", fit.called()),
        ));
        responses.push((
            "sanction".into(),
            format!("Add as a Standard Way of {}", fit.called()),
        ));
    }
    responses.push(("new".into(), "Create Capability".into()));
    let pairs: Vec<(&str, &str)> = responses
        .iter()
        .map(|(id, label)| (id.as_str(), label.as_str()))
        .collect();
    alert.add_responses(&pairs);
    alert.set_response_enabled("new", false);
    let dialog = alert.downgrade();
    named.connect_changed(move |entry| {
        if let Some(dialog) = dialog.upgrade() {
            dialog.set_response_enabled("new", lookalikes::name_of(&entry.text()).is_some());
        }
    });
    let default = if offer.fit.is_some() {
        "sanction"
    } else {
        "new"
    };
    alert.set_response_appearance(default, adw::ResponseAppearance::Suggested);
    alert.set_default_response(Some(default));
    alert.set_close_response("cancel");
    let this = window.clone();
    let pointed = pointed.clone();
    let fit = offer.fit.clone();
    let named_field = named.clone();
    alert.connect_response(None, move |_, response| match response {
        "hold" => {
            if let Some(fit) = &fit {
                hold(
                    &this,
                    pointed.capabilities,
                    &fit.name,
                    &pointed.function.place,
                );
            }
        }
        "sanction" => {
            if let Some(fit) = &fit {
                define(
                    &this,
                    &pointed.define_args(workspace, &fit.name, "", "", false),
                );
            }
        }
        "new" => {
            let words = named_field.text().to_string();
            let Some(name) = lookalikes::name_of(&words) else {
                this.say("Enter a capability name, such as Round money.");
                return;
            };
            let title = {
                let mut letters = words.trim().chars();
                letters
                    .next()
                    .map(|first| first.to_uppercase().chain(letters).collect::<String>())
                    .unwrap_or_default()
            };
            define(
                &this,
                &pointed.define_args(workspace, &name, &title, "", true),
            );
        }
        _ => {}
    });
    alert.present(Some(&window.window));
    if offer.fit.is_none() {
        glib::idle_add_local_once(move || {
            named.grab_focus();
        });
    }
}

/// Writes it with `flow.capability_define`, and says what was done.
fn define(window: &Window, args: &Value) {
    match window.engine().run("flow.capability_define", args.clone()) {
        Ok(answer) => {
            adopt::changed(window);
            window.say(&lookalikes::defined_said(&answer));
            if let Some(console) = window.console() {
                console.capabilities_changed();
            }
        }
        Err(failure) => tell(window, "Couldn’t save the capability", &failure.message),
    }
}

/// Holds the capability it fits to it: the console's Make This the One
/// Way, which shows what it would write and break first.
fn hold(window: &Window, census: u64, capability: &str, place: &str) {
    window.open_console();
    if let Some(console) = window.console() {
        console.show(drift_shell::flow_console::Section::Capabilities);
        console.hold_to(census, capability, place);
    }
}
