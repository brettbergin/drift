//! Adopting assertions on a folder that exists (docs/assertions.md,
//! "Adopting it on a codebase that exists"; docs/flow.md, "The census"):
//! the census of how the folder does each thing today, what choosing a
//! way would write and break shown before it is written, the breaks that
//! are there already accepted as debt, and Make This the Sanctioned Way.
//!
//! Nothing here is written without the person saying so: a proposal is
//! shown with the TOML it writes and each break it accepts, and only its
//! button writes. What is not drawing is `drift_shell::assertions`.

use std::path::Path;

use adw::prelude::*;
use gtk::glib;
use serde_json::{Value, json};

use super::{POLL, folder};
use crate::window::Window;
use drift_shell::assertions::{self, Census, Function, Proposal};
use drift_shell::flow_console::Section;
use drift_shell::outline::{self, Spot};

/// What runs once a census is done: handed the census's number.
type Then = Box<dyn FnOnce(&Window, u64)>;

/// A window's census: the one under way or last taken, and what waits
/// for it.
#[derive(Default)]
pub(super) struct Adopt {
    census: Option<u64>,
    found: Option<Census>,
    polling: Option<glib::SourceId>,
    then: Vec<Then>,
}

impl Adopt {
    /// Lets go of the census: the window is going.
    pub(super) fn close(&mut self) -> Option<u64> {
        if let Some(source) = self.polling.take() {
            source.remove();
        }
        self.then.clear();
        self.found = None;
        self.census.take()
    }
}

/// The census under way or last taken: how far it has read, or what it
/// found.
pub(crate) fn census(window: &Window) -> Option<Census> {
    window.flows().state.borrow().adopt.found.clone()
}

/// How many families of the census that is done have no standard
/// chosen yet; None while none is done. Nothing of the census is
/// copied to say it.
pub(crate) fn census_to_choose(
    window: &Window,
    requirements: &[drift_shell::flow_console::Requirement],
) -> Option<usize> {
    window
        .flows()
        .state
        .borrow()
        .adopt
        .found
        .as_ref()
        .filter(|census| census.done && !census.cancelled)
        .map(|census| assertions::to_choose(&census.families, requirements))
}

/// The number of the census under way or last taken: which one it is.
pub(crate) fn census_number(window: &Window) -> Option<u64> {
    window.flows().state.borrow().adopt.census
}

/// Draws the console's census again, and no other part of it: how far
/// it has read changes ten times a second.
fn census_follows(window: &Window) {
    if let Some(console) = window.console() {
        console.draw_part("census");
    }
}

/// The number of the census that is done, for `flow.census_propose`.
fn done(window: &Window) -> Option<u64> {
    let flows = window.flows();
    let state = flows.state.borrow();
    state
        .adopt
        .found
        .as_ref()
        .filter(|found| found.done && !found.cancelled)
        .and(state.adopt.census)
}

/// Takes a census of the folder, in place of the one it had, and runs
/// `then` once it is done.
pub(crate) fn take_census(window: &Window, then: Option<Then>) {
    let Some((workspace, _)) = folder(window) else {
        window.say("A scan is of a folder: open one, or a file in one");
        return;
    };
    let flows = window.flows();
    match window
        .engine()
        .run("flow.census_start", json!({ "workspace": workspace }))
    {
        Ok(started) => {
            let mut state = flows.state.borrow_mut();
            state.adopt.census = started.get("census").and_then(Value::as_u64);
            state.adopt.found = Some(Census::default());
            // What waited on the census this one replaces waits on this.
            state.adopt.then.extend(then);
        }
        Err(failure) => {
            window.say(&format!("The scan could not be run: {failure}"));
            return;
        }
    }
    super::console_follows(window);
    if flows.state.borrow().adopt.polling.is_some() {
        return;
    }
    let this = window.clone();
    let source = glib::timeout_add_local(POLL, move || {
        if poll(&this) {
            glib::ControlFlow::Continue
        } else {
            this.flows().state.borrow_mut().adopt.polling = None;
            glib::ControlFlow::Break
        }
    });
    flows.state.borrow_mut().adopt.polling = Some(source);
}

/// Asks how the census is getting on. Whether to ask again.
fn poll(window: &Window) -> bool {
    let flows = window.flows();
    let Some(census) = flows.state.borrow().adopt.census else {
        return false;
    };
    let found: Census = match window
        .engine()
        .run("flow.census_poll", json!({ "census": census }))
        .map(serde_json::from_value)
    {
        Ok(Ok(found)) => found,
        _ => {
            let mut state = flows.state.borrow_mut();
            state.adopt.census = None;
            state.adopt.found = None;
            state.adopt.then.clear();
            drop(state);
            super::console_follows(window);
            return false;
        }
    };
    let over = found.done || found.cancelled;
    // What is said of it, which is what is drawn: how far it has read,
    // and what it is doing (`phase`).
    let said = found.said();
    let changed = {
        let mut state = flows.state.borrow_mut();
        let changed = state
            .adopt
            .found
            .as_ref()
            .is_none_or(|had| had.said() != said || over);
        state.adopt.found = Some(found.clone());
        changed
    };
    if !over {
        if changed {
            census_follows(window);
        }
        return true;
    }
    for problem in &found.problems {
        crate::log::problem("a scan has a problem", problem);
    }
    let then: Vec<Then> = std::mem::take(&mut flows.state.borrow_mut().adopt.then);
    super::console_follows(window);
    if found.done && !found.cancelled {
        window.say(&found.said());
        for then in then {
            then(window, census);
        }
    }
    false
}

/// What choosing `places` for the family `kind` would write and break,
/// by the census that is done. Nothing is written.
pub(crate) fn propose(window: &Window, kind: &str, places: &[String]) -> Result<Proposal, String> {
    let census = done(window).ok_or("The scan is not done yet")?;
    let answer = window
        .engine()
        .run(
            "flow.census_propose",
            json!({ "census": census, "kind": kind, "places": places }),
        )
        .map_err(|failure| failure.message)?;
    serde_json::from_value(answer).map_err(|error| {
        crate::log::problem(
            "flow.census_propose answered what was not understood",
            &error.to_string(),
        );
        "What it would write could not be read".to_owned()
    })
}

/// Proposes `places` as the one way for `kind` and shows what that would
/// write and break, for the person to confirm.
pub(crate) fn propose_and_confirm(window: &Window, kind: &str, places: &[String]) {
    match propose(window, kind, places) {
        Ok(proposal) => confirm(window, proposal),
        Err(why) => tell(window, "It cannot be made the standard way", &why),
    }
}

/// Says something that needs reading, over the window.
pub(crate) fn tell(window: &Window, heading: &str, body: &str) {
    let alert = adw::AlertDialog::new(Some(heading), None);
    let label = gtk::Label::new(Some(body));
    label.set_wrap(true);
    label.set_selectable(true);
    // Taking the focus would select all of it as the dialog opens.
    label.set_can_focus(false);
    label.set_xalign(0.0);
    alert.set_extra_child(Some(&label));
    alert.add_responses(&[("ok", "OK")]);
    alert.set_default_response(Some("ok"));
    alert.set_close_response("ok");
    alert.present(Some(&window.window));
}

/// Text as it is written in a file, to read and to copy.
pub(crate) fn written(text: &str) -> gtk::Widget {
    let label = gtk::Label::new(Some(text.trim_end()));
    label.add_css_class("monospace");
    label.set_selectable(true);
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_margin_top(8);
    label.set_margin_bottom(8);
    label.set_margin_start(10);
    label.set_margin_end(10);
    let frame = gtk::Frame::new(None);
    frame.add_css_class("drift-written");
    frame.set_child(Some(&label));
    frame.upcast()
}

/// How tall one break is taken to be in the list a proposal is
/// confirmed with (its two lines and the space under them), and how
/// many are shown before the list scrolls.
const BREAK_HEIGHT: i32 = 44;
const BREAKS_SHOWN: i32 = 5;

/// The tallest what would be written is shown before it scrolls: the
/// breaks under it are then on the screen too.
const WRITTEN_MOST: i32 = 190;

/// Shows what `proposal` would write and the breaks it would accept as
/// debt; its button writes them.
pub(crate) fn confirm(window: &Window, proposal: Proposal) {
    let confirm = proposal.confirm();
    let alert = adw::AlertDialog::new(Some(&confirm.heading), None);
    // The width is asked of what is in it: libadwaita 1.5 crashes
    // measuring an alert whose content width is set.
    let column = gtk::Box::new(gtk::Orientation::Vertical, 8);
    column.set_size_request(680, -1);
    let line = |text: &str| {
        let label = gtk::Label::new(Some(text));
        label.set_wrap(true);
        label.set_xalign(0.0);
        label
    };
    column.append(&line(&confirm.body));
    if !confirm.written.trim().is_empty() {
        column.append(&line("This is written to .drift/flow.toml:"));
        // Long text scrolls, so the breaks under it stay in sight.
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroller.set_propagate_natural_height(true);
        scroller.set_max_content_height(WRITTEN_MOST);
        scroller.set_child(Some(&written(&confirm.written)));
        column.append(&scroller);
    }
    column.append(&line(&confirm.debt));
    if !proposal.breaks.is_empty() {
        // Each on two lines: what is called and in which function,
        // then where, which is cut in its middle if it is too long
        // (its start says the folder, its end the file and the line)
        // and said whole when the pointer is on it. The list is as
        // tall as five of them and scrolls past that.
        let list = gtk::Box::new(gtk::Orientation::Vertical, 8);
        list.set_margin_top(8);
        list.set_margin_bottom(8);
        list.set_margin_start(10);
        list.set_margin_end(10);
        for broken in &proposal.breaks {
            let what = gtk::Label::new(Some(&broken.what()));
            what.add_css_class("monospace");
            what.set_xalign(0.0);
            what.set_ellipsize(gtk::pango::EllipsizeMode::End);
            let place = gtk::Label::new(Some(&broken.place()));
            place.add_css_class("monospace");
            place.add_css_class("caption");
            place.add_css_class("dim-label");
            place.set_xalign(0.0);
            place.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            let one = gtk::Box::new(gtk::Orientation::Vertical, 1);
            one.set_tooltip_text(Some(&broken.line()));
            one.append(&what);
            one.append(&place);
            list.append(&one);
        }
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroller.set_propagate_natural_height(true);
        let shown = i32::try_from(proposal.breaks.len()).unwrap_or(i32::MAX);
        scroller.set_min_content_height(BREAK_HEIGHT * shown.min(BREAKS_SHOWN));
        scroller.set_max_content_height(BREAK_HEIGHT * BREAKS_SHOWN);
        scroller.set_child(Some(&list));
        let frame = gtk::Frame::new(None);
        frame.add_css_class("drift-written");
        frame.set_child(Some(&scroller));
        column.append(&frame);
    }
    alert.set_extra_child(Some(&column));
    alert.add_responses(&[("cancel", "Cancel"), ("write", &confirm.button)]);
    alert.set_response_appearance("write", adw::ResponseAppearance::Suggested);
    alert.set_response_enabled("write", confirm.can_write);
    alert.set_default_response(Some(if confirm.can_write { "write" } else { "cancel" }));
    alert.set_close_response("cancel");
    let this = window.clone();
    alert.connect_response(None, move |_, response| {
        if response == "write" {
            write(&this, &proposal);
        }
    });
    alert.present(Some(&window.window));
}

/// Who accepts a break here: git's `user.name`, or the login name.
pub(crate) fn who(root: &Path) -> String {
    let named =
        drift_gate::seal::History::discover(root).and_then(|history| history.config("user.name"));
    let login = glib::user_name();
    assertions::who(named.as_deref(), login.to_str())
}

/// Writes a proposal the person confirmed: its edits to the folder's
/// rules, then each break it found accepted, as there before the
/// assertion.
fn write(window: &Window, proposal: &Proposal) {
    let Some((workspace, root)) = folder(window) else {
        return;
    };
    if let Err(failure) = window.engine().run(
        "flow.config_edit",
        json!({ "workspace": workspace, "edits": proposal.edits }),
    ) {
        tell(window, "Not written", &failure.message);
        return;
    }
    let name = proposal.name();
    let breaks = proposal.accepts();
    let mut said = format!("{name} is written");
    if !breaks.is_empty() {
        match window.engine().run(
            "flow.accept",
            assertions::accept_args(workspace, breaks, assertions::WHY_BEFORE, &who(&root)),
        ) {
            Ok(answer) => said = format!("{said}. {}", assertions::accepted_said(&answer)),
            Err(failure) => {
                tell(
                    window,
                    "The rule is written, and its violations were not allowed",
                    &failure.message,
                );
            }
        }
    }
    window.say(&said);
    // The new assertion is where it is seen: the console's Assertions.
    if let Some(console) = window.console() {
        console.choose_pane(assertions::Pane::Assertions);
    }
    changed(window);
}

/// What follows a change to the assertions or to what is accepted: the
/// rules are checked again, and the console reads them again.
pub(crate) fn changed(window: &Window) {
    super::config_changed(window);
    if let Some(console) = window.console() {
        console.refresh();
    }
}

/// Accepts `breaks` (as `flow.accept` takes them) once the person has
/// said why.
pub(crate) fn accept_asking(window: &Window, breaks: Vec<Value>, what: &str) {
    let this = window.clone();
    super::ask_text(
        window,
        "Allow This Violation",
        &format!(
            "{what}\n\nAn allowed exception never blocks a commit. It is written to .drift/accepted.toml with your name and the reason, for whoever reads it next. Why is it allowed?"
        ),
        "search is public",
        "Allow",
        move |why| {
            let why = why.trim().to_owned();
            if why.is_empty() {
                this.say("Not allowed: a violation is allowed with a reason");
                return;
            }
            let Some((workspace, root)) = folder(&this) else {
                return;
            };
            match this.engine().run(
                "flow.accept",
                assertions::accept_args(workspace, breaks.clone(), &why, &who(&root)),
            ) {
                Ok(answer) => {
                    this.say(&assertions::accepted_said(&answer));
                    changed(&this);
                }
                Err(failure) => tell(&this, "Not allowed", &failure.message),
            }
        },
    );
}

// MARK: Make This the Sanctioned Way

/// The function the caret is on or in, and its file from the folder's
/// root.
pub(super) fn function_here(window: &Window, root: &Path) -> Option<(String, Function)> {
    let editor = window.editor()?;
    let file = window
        .documents()
        .into_iter()
        .find(|(doc, _)| *doc == editor.doc())
        .and_then(|(_, path)| path)
        .and_then(|path| {
            path.strip_prefix(root)
                .ok()
                .map(|file| file.to_string_lossy().into_owned())
        })?;
    let answer = editor
        .engine()
        .run(
            "syntax.outline",
            json!({ "doc": editor.doc(), "view": editor.view() }),
        )
        .ok()?;
    let (symbols, _) = outline::read(&answer);
    let (line, column) = editor.caret();
    let function = assertions::function_at(
        &symbols,
        Spot {
            line,
            column: u64::from(column),
        },
    )?;
    Some((file, function))
}

/// Make This the Sanctioned Way...: the function the caret is on or in
/// is to be the one way to do something. What, is asked once a census
/// has said which families it calls.
pub(super) fn sanction(window: &Window) {
    let Some((_, root)) = folder(window) else {
        window.say("The standard way is a folder's: open one, or a file in one");
        return;
    };
    let Some((file, function)) = function_here(window, &root) else {
        window.say("Put the caret on or in a function's definition, in a file of the folder");
        return;
    };
    window.say(&format!(
        "Looking at what {} calls, to ask what it is the standard way to do",
        function.name
    ));
    take_census(
        window,
        Some(Box::new(move |window, _| {
            ask_what(window, &file, &function)
        })),
    );
}

/// Asks what `function` is the one way to do: a family it calls, or
/// words of the person's own.
fn ask_what(window: &Window, file: &str, function: &Function) {
    let offered = census(window)
        .map(|census| assertions::sanctions(&census, file, function))
        .unwrap_or_default();
    let alert = adw::AlertDialog::new(
        Some(&format!("Make {} the Standard Way", function.name)),
        Some(if offered.is_empty() {
            "What is it the standard way to do? It calls nothing the packs know as a family, so say it in your own words. The function is marked, and you say what must go through it."
        } else {
            "What is it the standard way to do? Choose what it calls, and calls of that anywhere else will violate the rule; or say it in your own words."
        }),
    );
    let column = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let own = "Something else, in my own words";
    let mut titles: Vec<&str> = offered.iter().map(|one| one.title.as_str()).collect();
    titles.push(own);
    let chooser = gtk::DropDown::from_strings(&titles);
    chooser.set_selected(0);
    if !offered.is_empty() {
        column.append(&chooser);
    }
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("check the login"));
    entry.set_activates_default(true);
    let own_only = offered.is_empty();
    entry.set_visible(own_only);
    column.append(&entry);
    let field = entry.clone();
    let families = offered.len() as u32;
    chooser.connect_selected_notify(move |chooser| {
        field.set_visible(chooser.selected() >= families);
        if chooser.selected() >= families {
            field.grab_focus();
        }
    });
    alert.set_extra_child(Some(&column));
    alert.add_responses(&[("cancel", "Cancel"), ("ok", "Continue")]);
    alert.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    alert.set_default_response(Some("ok"));
    alert.set_close_response("cancel");
    let this = window.clone();
    let (file, function) = (file.to_owned(), function.clone());
    let typed = entry.clone();
    alert.connect_response(None, move |_, response| {
        if response != "ok" {
            return;
        }
        match offered.get(chooser.selected() as usize) {
            Some(family) => {
                propose_and_confirm(&this, &family.kind, std::slice::from_ref(&family.place));
            }
            None => mark_in_words(&this, &file, &function, &typed.text()),
        }
    });
    alert.present(Some(&window.window));
    if own_only {
        glib::idle_add_local_once(move || {
            entry.grab_focus();
        });
    }
}

/// Marks `function` as the one way to do what `words` say, and opens the
/// console's form for the assertion, filled in as far as is known. The
/// assertion itself is the person's to finish: none is guessed.
fn mark_in_words(window: &Window, file: &str, function: &Function, words: &str) {
    let Some(own) = assertions::own_words(file, function, words) else {
        window.say("Not marked: say in a word or two what it is the standard way to do");
        return;
    };
    let Some((workspace, _)) = folder(window) else {
        return;
    };
    if let Err(failure) = window.engine().run(
        "flow.config_edit",
        json!({ "workspace": workspace, "edits": [own.edit] }),
    ) {
        tell(window, "Not marked", &failure.message);
        return;
    }
    window.say(&format!(
        "{} is marked as {}. Say what must go through it, and Add",
        function.name, own.kind
    ));
    super::config_changed(window);
    window.open_console();
    if let Some(console) = window.console() {
        console.start_assertion(own.draft);
        console.show(Section::Requirements);
    }
}
