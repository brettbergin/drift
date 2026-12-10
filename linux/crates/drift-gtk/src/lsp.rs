//! Language servers (L8): what the engine's `lsp.*` commands answer,
//! shown over the editor.
//!
//! A document is shown to its language's server as its editor is made
//! (`lsp.open`); the engine starts the server, keeps it told of every
//! change, and answers each question later, as an event of `lsp.poll`.
//! Events are handed over once, so the app polls in one place, here,
//! while any server lives, and hands each answer to whoever asked
//! (AGENTS.md: nothing waits on a language server). Squiggles are drawn
//! by the editor from the engine's marks; what is here is the rest:
//! hover, the completion list, signature help, going to a definition,
//! references, rename, quick fixes, format, and the problems.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use serde_json::{Value, json};

use crate::editor::EditorView;
use crate::engine::Shared;
use crate::picker::{self, Found, Item, Source};
use crate::tip::TipView;
use crate::window::Window;
use drift_shell::commands;
use drift_shell::fuzzy;
use drift_shell::lsp::{
    self as said, CodeAction, CompletionItem, Completions, Diagnostic, Hover, Location,
    SignatureHelp, TipPiece, Triggers, Typed,
};
use drift_shell::server_supply::{self, Provide, ServerSupply};

/// How often the engine is asked what has happened, while a server lives.
const POLL_MS: u64 = 50;
/// How long the pointer rests on a name before it is asked about.
const HOVER_MS: u64 = 600;
/// How long a name is before typing it lists completions.
const MIN_WORD: usize = 2;
/// The most completions listed.
const LISTED: usize = 100;
/// The most lines a hover or a signature shows.
const NOTE_LINES: usize = 24;

type Answered = Box<dyn FnOnce(Result<Value, String>)>;

/// What is kept of the servers, on the GTK main thread.
#[derive(Default)]
struct Servers {
    engine: Option<Shared>,
    answers: HashMap<u64, Answered>,
    polling: bool,
    /// The documents shown to a server, and which.
    serving: HashMap<u64, u64>,
    /// The servers started and not seen to stop, with their triggers.
    live: HashMap<u64, Triggers>,
    /// The servers found missing and said so, by name.
    missing: HashSet<String>,
    /// Each editor's popovers, by its view.
    editors: HashMap<u64, Rc<Ui>>,
    /// The servers drift gets itself, and where.
    supply: Option<ServerSupply>,
    /// What is being got, by package.
    getting: HashSet<Provide>,
}

thread_local! {
    static SERVERS: RefCell<Servers> = RefCell::new(Servers::default());
}

fn with<R>(f: impl FnOnce(&mut Servers) -> R) -> R {
    SERVERS.with(|servers| f(&mut servers.borrow_mut()))
}

// MARK: Servers

/// Tells the engine where your settings for servers are
/// (`[servers.<name>]` in config.toml): at the start, and whenever the
/// settings folder changes.
pub fn configure(engine: &Shared) {
    with(|servers| servers.engine.get_or_insert_with(|| engine.clone()).clone());
    let Some(dir) = drift_shell::places::config_dir(|name| std::env::var(name).ok()) else {
        return;
    };
    let file = dir.join("config.toml");
    // Where servers are looked for: the search path, then what drift got
    // itself, so that one you installed is used first.
    // Your settings for servers: in the settings database when the
    // settings are kept there, and otherwise in config.toml.
    let mut args = if crate::config::kept() {
        json!({ "database": true })
    } else {
        json!({ "settings": file.to_string_lossy() })
    };
    if let Some(bin) = with(|servers| servers.supply.as_ref().map(ServerSupply::bin)) {
        let mut path: Vec<String> =
            std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                .map(|folder| folder.to_string_lossy().into_owned())
                .collect();
        path.push(bin.to_string_lossy().into_owned());
        args["path"] = json!(path);
    }
    if let Err(failure) = engine.run("lsp.configure", args) {
        crate::log::problem("language servers could not be configured", &failure.message);
    }
}

/// The settings were read again: the engine reads them too, and a
/// server whose settings changed may have been started again, so every
/// document is shown again.
pub fn settings_changed() {
    let Some(engine) = with(|servers| servers.engine.clone()) else {
        return;
    };
    configure(&engine);
    if !wanted() {
        // Every server is let go, as the Mac's `useLanguageServers` does.
        if let Err(failure) = engine.run("lsp.stop", json!({})) {
            crate::log::problem("language servers could not be stopped", &failure.message);
        }
        with(|servers| {
            servers.serving.clear();
            servers.live.clear();
        });
        redraw(None);
        return;
    }
    reopen_all();
}

/// Whether documents are shown to servers: `languages.servers`.
fn wanted() -> bool {
    crate::config::loaded().settings.language_servers
}

/// Shows the document of `editor` to its server, if it has one.
fn open(editor: &EditorView) {
    if !wanted() {
        return;
    }
    let engine = editor.engine();
    let doc = editor.doc();
    let answer = match engine.run("lsp.open", json!({ "view": editor.view() })) {
        Ok(answer) => answer,
        Err(failure) => {
            // A document still loading is shown once it is changed or
            // asked about.
            if failure.code != "loading" {
                crate::log::problem(
                    "a document could not be shown to its server",
                    &failure.message,
                );
            }
            return;
        }
    };
    if let Some(server) = answer.get("server").filter(|server| server.is_object()) {
        let id = server.get("id").and_then(Value::as_u64).unwrap_or(0);
        let state = server.get("state").and_then(Value::as_str).unwrap_or("");
        if state != "failed" && state != "stopped" {
            let triggers = server
                .get("triggers")
                .and_then(said::read::<Triggers>)
                .unwrap_or_default();
            with(|servers| {
                servers.serving.insert(doc, id);
                servers.live.entry(id).or_insert(triggers);
            });
            poll_soon(&engine);
        }
    } else if let Some(missing) = answer.get("missing").filter(|missing| missing.is_object()) {
        let name = missing
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        if with(|servers| servers.missing.insert(name.clone())) {
            let install = missing.get("install").and_then(Value::as_str).unwrap_or("");
            crate::log::note(&format!(
                "language server {name} is not installed; to get it: {install}"
            ));
            let said = if get_server(missing) {
                format!(
                    "Getting {name}, which drift does once. Its files are served when it is ready."
                )
            } else if install.is_empty() {
                format!("{name} is not installed")
            } else {
                format!("{name} is not installed. To get it: {install}")
            };
            if let Some(window) = window_of(editor) {
                window.say_briefly(&said);
            }
        }
    }
}

/// Where the servers drift gets itself go, and its lockfile: told once,
/// at the start, before any document is shown to a server.
pub fn set_supply(supply: ServerSupply) {
    with(|servers| servers.supply = Some(supply));
}

/// Where the programs of the servers drift got itself are.
pub fn supply_bin() -> Option<std::path::PathBuf> {
    with(|servers| servers.supply.as_ref().map(ServerSupply::bin))
}

/// Gets `missing`'s server, if drift ships with it and may get it
/// (`languages.get_servers`), away from the main thread; once it is got,
/// every document is shown again. True if it is being got. The Mac's
/// `AppDelegate.getServer`.
fn get_server(missing: &Value) -> bool {
    if !crate::config::loaded().settings.gets_servers {
        return false;
    }
    let (Some(provide), Some(supply)) = (
        missing.get("provide").and_then(Provide::read),
        with(|servers| servers.supply.clone()),
    ) else {
        return false;
    };
    let name = missing["name"].as_str().unwrap_or("").to_owned();
    let program = missing["program"].as_str().unwrap_or("").to_owned();
    let install = missing["install"].as_str().map(str::to_owned);
    if !with(|servers| servers.getting.insert(provide.clone())) {
        return true;
    }
    crate::log::note(&format!("getting {name} by {}", provide.by));
    let path: Vec<std::path::PathBuf> =
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect();
    let asked = provide.clone();
    let got = gio::spawn_blocking(move || supply.get_now(&asked, &program, &path));
    glib::spawn_future_local(async move {
        with(|servers| servers.getting.remove(&provide));
        let said = match got.await {
            Ok(Ok(_)) => {
                crate::log::note(&format!("got {name}"));
                with(|servers| servers.missing.remove(&name));
                reopen_all();
                format!("{name} is ready.")
            }
            Ok(Err(failure)) => {
                let said = server_supply::notice(&name, install.as_deref(), &failure);
                crate::log::problem(&format!("could not get {name}"), &said);
                said
            }
            Err(_) => format!("drift could not get {name}"),
        };
        if let Some(window) = front_window() {
            window.say_briefly(&said);
        }
    });
    true
}

/// The drift window that holds `editor`.
fn window_of(editor: &EditorView) -> Option<Window> {
    let root = editor.root()?;
    crate::window::all().into_iter().find(|window| {
        window.window.upcast_ref::<gtk::Widget>() == root.upcast_ref::<gtk::Widget>()
    })
}

/// The drift window in front.
fn front_window() -> Option<Window> {
    let windows = crate::window::all();
    windows
        .iter()
        .find(|window| window.window.is_active())
        .or(windows.first())
        .cloned()
}

/// Shows every open document to its server again: after a restart, or a
/// change of settings.
fn reopen_all() {
    let editors: Vec<EditorView> = with(|servers| {
        servers.serving.clear();
        servers.live.clear();
        servers
            .editors
            .values()
            .filter_map(|ui| ui.editor.upgrade())
            .collect()
    });
    let mut seen = HashSet::new();
    for editor in editors {
        if seen.insert(editor.doc()) {
            open(&editor);
        }
    }
}

/// An editor of each of `docs`, one a document.
fn editors_of(docs: &[u64]) -> Vec<EditorView> {
    let mut seen = HashSet::new();
    with(|servers| {
        servers
            .editors
            .values()
            .filter_map(|ui| ui.editor.upgrade())
            .filter(|editor| docs.contains(&editor.doc()) && seen.insert(editor.doc()))
            .collect()
    })
}

/// The files of `docs` were renamed or moved (`doc.moved`): the engine has
/// told the server each was shown to that it closed where it was and
/// opened where it is, as a save under another name does on the Mac. Which
/// server serves each is asked again, and one that had none (a file
/// renamed from `notes.txt` to `notes.py`) is shown to its language's.
pub fn moved(docs: &[u64]) {
    if !wanted() || docs.is_empty() {
        return;
    }
    let editors = editors_of(docs);
    with(|servers| {
        for doc in docs {
            servers.serving.remove(doc);
        }
    });
    for editor in editors {
        open(&editor);
    }
}

/// The document of `editor` was put in another language (Set Language):
/// the server it was shown to lets go of it (`lsp.close`, which clears
/// what that server found wrong with it), and its new language's server
/// is shown it. The old server keeps running for what else it has.
pub fn language_changed(editor: &EditorView) {
    if !wanted() {
        return;
    }
    let doc = editor.doc();
    let engine = editor.engine();
    with(|servers| servers.serving.remove(&doc));
    match engine.run("lsp.close", json!({ "doc": doc })) {
        // Its marks go with the `diagnostics` event this leaves.
        Ok(_) => poll_soon(&engine),
        Err(failure) => crate::log::problem(
            "a document could not be closed with its server",
            &failure.message,
        ),
    }
    open(editor);
}

/// Whether there is anything to start again: a document that has been
/// shown to a server. The Mac's `canRestart`, which Restart Language
/// Servers is on by: off while `languages.servers` is false.
pub fn can_restart() -> bool {
    with(|servers| !servers.serving.is_empty())
}

/// The triggers of the server of `doc`, if one serves it.
fn triggers(doc: u64) -> Option<Triggers> {
    with(|servers| {
        let server = servers.serving.get(&doc)?;
        servers.live.get(server).cloned()
    })
}

/// Runs the `lsp.*` question `name` with `args`, and calls `answered`
/// with its `result` (or what went wrong) once the server has answered.
/// The request's number, if it was asked (`call_off` takes it).
pub(crate) fn ask(
    engine: &Shared,
    name: &str,
    args: Value,
    answered: impl FnOnce(Result<Value, String>) + 'static,
) -> Option<u64> {
    let request = match engine.run(name, args) {
        Ok(started) => started.get("request").and_then(Value::as_u64),
        Err(failure) => {
            answered(Err(failure.message));
            return None;
        }
    };
    let Some(request) = request else {
        answered(Err("the server was not asked".to_owned()));
        return None;
    };
    with(|servers| servers.answers.insert(request, Box::new(answered)));
    poll_soon(engine);
    Some(request)
}

/// Calls a request off: its answer, if one comes, is for nobody.
pub(crate) fn call_off(engine: &Shared, request: u64) {
    with(|servers| servers.answers.remove(&request));
    let _ = engine.run("lsp.cancel", json!({ "request": request }));
}

/// Whether a language server has been shown `doc` and is running.
pub(crate) fn serves(doc: u64) -> bool {
    with(|servers| {
        servers
            .serving
            .get(&doc)
            .is_some_and(|server| servers.live.contains_key(server))
    })
}

fn poll_soon(engine: &Shared) {
    let start = with(|servers| !std::mem::replace(&mut servers.polling, true));
    if !start {
        return;
    }
    let engine = engine.clone();
    glib::timeout_add_local(Duration::from_millis(POLL_MS), move || {
        pump(&engine);
        let more = with(|servers| {
            let more = !servers.live.is_empty() || !servers.answers.is_empty();
            servers.polling = more;
            more
        });
        if more {
            glib::ControlFlow::Continue
        } else {
            glib::ControlFlow::Break
        }
    });
}

/// Takes in what has happened: each answer to whoever asked, the rest
/// drawn or said. What was typed reaches the servers here too.
fn pump(engine: &Shared) {
    let Ok(polled) = engine.run("lsp.poll", json!({})) else {
        return;
    };
    let events = polled
        .get("events")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for event in events {
        match event.get("type").and_then(Value::as_str).unwrap_or("") {
            "answer" => {
                let request = event.get("request").and_then(Value::as_u64).unwrap_or(0);
                let Some(answered) = with(|servers| servers.answers.remove(&request)) else {
                    continue;
                };
                match event.get("error").and_then(Value::as_str) {
                    Some(error) => answered(Err(error.to_owned())),
                    None => answered(Ok(event.get("result").cloned().unwrap_or(Value::Null))),
                }
            }
            "diagnostics" | "tokens" => {
                let doc = event.get("doc").and_then(Value::as_u64);
                redraw(doc);
            }
            "edited" => {
                redraw(None);
                crate::window::documents_changed(&changed_docs(&event));
            }
            "server" => server_changed(engine, &event),
            "message" => {
                let level = event.get("level").and_then(Value::as_str).unwrap_or("");
                if level == "error" || level == "warning" {
                    let text = event.get("text").and_then(Value::as_str).unwrap_or("");
                    crate::log::problem("a language server said something went wrong", text);
                }
            }
            "edit_asked" => {
                if let Some(edit) = event.get("edit").cloned() {
                    let message = event.get("message").and_then(Value::as_str).unwrap_or("");
                    let detail = event.get("detail").and_then(Value::as_str).unwrap_or("");
                    if let Some(parent) = active_window() {
                        confirm(&parent, message, detail, "Make the Change", move || {
                            apply_now(&edit, true);
                        });
                    }
                }
            }
            _ => {}
        }
    }
}

/// A server started, stopped or failed.
fn server_changed(engine: &Shared, event: &Value) {
    let id = event.get("id").and_then(Value::as_u64).unwrap_or(0);
    let state = event.get("state").and_then(Value::as_str).unwrap_or("");
    let name = event.get("name").and_then(Value::as_str).unwrap_or("");
    match state {
        "failed" | "stopped" => {
            if state == "failed" {
                let why = event.get("message").and_then(Value::as_str).unwrap_or("");
                crate::log::problem(&format!("language server {name} failed"), why);
            }
            with(|servers| {
                servers.live.remove(&id);
                servers.serving.retain(|_, server| *server != id);
            });
        }
        "running" => {
            // What it said it can do came with it: its triggers.
            let status = engine.run("lsp.status", json!({})).unwrap_or(Value::Null);
            let triggers = status
                .get("servers")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .find(|server| server.get("id").and_then(Value::as_u64) == Some(id))
                .and_then(|server| server.get("triggers"))
                .and_then(said::read::<Triggers>)
                .unwrap_or_default();
            with(|servers| servers.live.insert(id, triggers));
        }
        _ => {}
    }
}

/// Draws the editors of `doc` again, or every editor, and has their
/// windows say the counts again.
/// The open documents an edit across files changed (its `changed`).
fn changed_docs(applied: &Value) -> Vec<u64> {
    applied
        .get("changed")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .collect()
}

fn redraw(doc: Option<u64>) {
    let editors: Vec<EditorView> = with(|servers| {
        servers
            .editors
            .values()
            .filter_map(|ui| ui.editor.upgrade())
            .collect()
    });
    for editor in editors {
        if doc.is_none_or(|doc| doc == editor.doc()) {
            editor.queue_draw();
            editor.notify_changed();
        }
    }
}

/// How much is wrong with `doc`, for the status line: `2 errors, 1
/// warning`, or nothing.
pub fn summary(engine: &Shared, doc: u64) -> String {
    if !with(|servers| servers.serving.contains_key(&doc)) {
        return String::new();
    }
    let found = engine
        .run("lsp.diagnostics", json!({ "doc": doc }))
        .map(|answer| said::diagnostics(&answer))
        .unwrap_or_default();
    let errors = found.iter().filter(|d| d.rank() == 0).count();
    let warnings = found.iter().filter(|d| d.rank() == 1).count();
    let count = |n: usize, one: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {one}s")),
    };
    [count(errors, "error"), count(warnings, "warning")]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
}

// MARK: Over the editor

thread_local! {
    static STYLED: Cell<bool> = const { Cell::new(false) };
}

/// The popovers' look, once: flat, with a line round them and no shadow,
/// which a display without a compositor would draw black.
fn style(editor: &EditorView) {
    if STYLED.with(|styled| styled.replace(true)) {
        return;
    }
    let css = gtk::CssProvider::new();
    css.load_from_string(
        "popover.drift-lsp > contents { box-shadow: none; \
         border: 1px solid alpha(currentColor, 0.18); padding: 6px 8px; } \
         popover.drift-lsp-complete > contents { padding: 4px; } \
         popover.drift-lsp-complete row { padding: 1px 2px; min-height: 0; }",
    );
    gtk::style_context_add_provider_for_display(
        &editor.display(),
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

/// An editor's popovers: what a server says, the completion list, and
/// the signature of the call being typed.
pub(crate) struct Ui {
    editor: glib::WeakRef<EditorView>,
    note: gtk::Popover,
    note_label: TipView,
    signature: gtk::Popover,
    signature_label: TipView,
    complete: gtk::Popover,
    list: gtk::ListBox,
    list_scroller: gtk::ScrolledWindow,
    about: TipView,
    listing: RefCell<Option<Listing>>,
    hover_timer: RefCell<Option<glib::SourceId>>,
    /// Where the pointer was when the note was put up by it.
    pointed: Cell<Option<(f64, f64)>>,
    /// Counts questions, so an answer to one asked over is dropped.
    asked_note: Cell<u64>,
    asked_list: Cell<u64>,
    asked_signature: Cell<u64>,
}

/// A completion list, as it stands.
struct Listing {
    items: Vec<CompletionItem>,
    /// What is listed: indices into `items`, best first.
    shown: Vec<usize>,
    /// The line, and where the name being completed starts on it.
    line: u64,
    start: u64,
    /// The server held some back: typing more asks again.
    incomplete: bool,
}

fn popover(editor: &EditorView, position: gtk::PositionType, class: &str) -> gtk::Popover {
    let popover = gtk::Popover::new();
    popover.set_autohide(false);
    popover.set_has_arrow(false);
    popover.set_can_focus(false);
    popover.set_focusable(false);
    popover.set_position(position);
    // From the place it points at, rightward: the text it is about.
    popover.set_halign(gtk::Align::Start);
    popover.add_css_class("drift-lsp");
    popover.add_css_class(class);
    popover.set_parent(editor);
    popover
}

/// What a server wrote, in markup, as a panel by the caret draws it
/// (`said::tip_pieces`): fenced blocks colored by the pack their fence
/// names, in the theme in use.
fn tip(text: &str, markdown: bool, lines: usize) -> Vec<TipPiece> {
    let colors = crate::config::colors();
    let engine = with(|servers| servers.engine.clone());
    let fence = |language: Option<&str>, code: &str| {
        let Some(engine) = &engine else {
            return Vec::new();
        };
        crate::preview::fence_colors(engine, language, code)
            .iter()
            .map(|&(start, end, role)| said::Paint {
                start,
                end,
                color: colors.role_color(role).written(),
                slanted: colors.role_is_italic(role),
            })
            .collect()
    };
    let font = crate::editor::metrics::look().font_family;
    let link = colors.role_color("link").written();
    said::tip_pieces(
        text,
        markdown,
        lines,
        &said::TipLook {
            code_font: &font,
            link: &link,
            fence: &fence,
        },
    )
}

/// Hooks language servers onto a new editor: shows its document to its
/// server, and puts up what servers say as the pointer rests, keys are
/// typed, and the caret moves.
pub fn attach(editor: &EditorView) {
    crate::navigate::attach(editor);
    crate::peek::attach(editor);
    style(editor);
    let engine = editor.engine();
    if with(|servers| servers.engine.is_none()) {
        configure(&engine);
    }
    if !with(|servers| servers.serving.contains_key(&editor.doc())) {
        open(editor);
    }

    let note = popover(editor, gtk::PositionType::Top, "drift-lsp-note");
    let note_label = TipView::new(80, &[]);
    note.set_child(Some(note_label.widget()));
    let signature = popover(editor, gtk::PositionType::Top, "drift-lsp-signature");
    let signature_label = TipView::new(80, &[]);
    signature.set_child(Some(signature_label.widget()));
    let complete = popover(editor, gtk::PositionType::Bottom, "drift-lsp-complete");
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Browse);
    list.set_can_focus(false);
    list.set_focusable(false);
    let list_scroller = gtk::ScrolledWindow::new();
    list_scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    list_scroller.set_propagate_natural_height(true);
    list_scroller.set_propagate_natural_width(true);
    list_scroller.set_max_content_height(240);
    list_scroller.set_min_content_width(320);
    list_scroller.set_child(Some(&list));
    let about = TipView::new(60, &["dim-label", "drift-lsp-prose"]);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 4);
    column.append(&list_scroller);
    column.append(about.widget());
    complete.set_child(Some(&column));

    let ui = Rc::new(Ui {
        editor: editor.downgrade(),
        note,
        note_label,
        signature,
        signature_label,
        complete,
        list,
        list_scroller,
        about,
        listing: RefCell::new(None),
        hover_timer: RefCell::new(None),
        pointed: Cell::new(None),
        asked_note: Cell::new(0),
        asked_list: Cell::new(0),
        asked_signature: Cell::new(0),
    });
    let view = editor.view();
    with(|servers| servers.editors.insert(view, Rc::clone(&ui)));
    editor.connect_destroy(move |_| {
        with(|servers| servers.editors.remove(&view));
    });

    // A click on a row takes it.
    let this = Rc::clone(&ui);
    ui.list.connect_row_activated(move |_, row| {
        this.list.select_row(Some(row));
        accept(&this);
    });
    let this = Rc::clone(&ui);
    ui.list.connect_row_selected(move |_, _| this.show_about());

    attach_keys(editor, &ui);
    attach_pointer(editor, &ui);

    let this = Rc::clone(&ui);
    editor.connect_typed(move |editor, text| this.typed(editor, text));
    let this = Rc::clone(&ui);
    editor.connect_changed(move |editor| this.changed(editor));
}

/// While a list or a note is up, the keys that act on it are its.
fn attach_keys(editor: &EditorView, ui: &Rc<Ui>) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let this = Rc::clone(ui);
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        let plain = !modifiers.intersects(
            gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SUPER_MASK,
        );
        if this.complete.is_visible() && plain {
            let step = match key {
                gdk::Key::Down | gdk::Key::KP_Down => Some(1),
                gdk::Key::Up | gdk::Key::KP_Up => Some(-1),
                gdk::Key::Page_Down | gdk::Key::KP_Page_Down => Some(8),
                gdk::Key::Page_Up | gdk::Key::KP_Page_Up => Some(-8),
                _ => None,
            };
            if let Some(step) = step {
                this.step(step);
                return glib::Propagation::Stop;
            }
            if matches!(
                key,
                gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter | gdk::Key::Tab
            ) && !modifiers.contains(gdk::ModifierType::SHIFT_MASK)
            {
                accept(&this);
                return glib::Propagation::Stop;
            }
        }
        if key == gdk::Key::Escape {
            let up =
                this.complete.is_visible() || this.note.is_visible() || this.signature.is_visible();
            this.close_all();
            if up {
                return glib::Propagation::Stop;
            }
        } else {
            // Typing puts a note away; the signature stays.
            this.note.popdown();
        }
        glib::Propagation::Proceed
    });
    editor.add_controller(keys);
}

/// What the pointer rests on is asked about.
fn attach_pointer(editor: &EditorView, ui: &Rc<Ui>) {
    let motion = gtk::EventControllerMotion::new();
    let this = Rc::clone(ui);
    motion.connect_motion(move |_, x, y| {
        if let Some(source) = this.hover_timer.take() {
            source.remove();
        }
        if let Some((px, py)) = this.pointed.get()
            && ((px - x).abs() > 24.0 || (py - y).abs() > 12.0)
        {
            this.pointed.set(None);
            this.note.popdown();
        }
        let rest = Rc::clone(&this);
        let source = glib::timeout_add_local_once(Duration::from_millis(HOVER_MS), move || {
            rest.hover_timer.take();
            rest.rested(x, y);
        });
        this.hover_timer.replace(Some(source));
    });
    let this = Rc::clone(ui);
    motion.connect_leave(move |_| {
        if let Some(source) = this.hover_timer.take() {
            source.remove();
        }
        if this.pointed.take().is_some() {
            this.note.popdown();
        }
    });
    editor.add_controller(motion);
    let click = gtk::GestureClick::new();
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let this = Rc::clone(ui);
    click.connect_pressed(move |_, _, _, _| {
        this.close_all();
    });
    editor.add_controller(click);
}

impl Ui {
    /// Puts the completion list away, and any answer on its way.
    fn drop_list(&self) {
        self.asked_list.set(self.asked_list.get() + 1);
        self.complete.popdown();
        self.listing.replace(None);
    }

    pub(crate) fn close_all(&self) {
        self.complete.popdown();
        self.note.popdown();
        self.signature.popdown();
        self.listing.replace(None);
        self.pointed.set(None);
        // Answers on their way are for nothing now.
        self.asked_note.set(self.asked_note.get() + 1);
        self.asked_list.set(self.asked_list.get() + 1);
    }

    /// Puts `markup` up by `rect`.
    fn say(&self, rect: &gdk::Rectangle, markup: &str) {
        self.say_pieces(rect, &[TipPiece::Text(markup.to_owned())]);
    }

    /// Puts `pieces` up by `rect`.
    fn say_pieces(&self, rect: &gdk::Rectangle, pieces: &[TipPiece]) {
        self.note_label.set(pieces);
        self.note.set_pointing_to(Some(rect));
        self.note.popup();
    }

    /// Puts `markup` up by the caret.
    pub(crate) fn say_at_caret(&self, editor: &EditorView, markup: &str) {
        self.pointed.set(None);
        self.say(&editor.caret_rect(), markup);
    }

    /// The pointer rested at `x`, `y`: what is there is asked about.
    fn rested(self: &Rc<Self>, x: f64, y: f64) {
        let Some(editor) = self.editor.upgrade() else {
            return;
        };
        if self.complete.is_visible() || !editor.is_mapped() {
            return;
        }
        let Some((line, column)) = editor.place_at(x, y) else {
            return;
        };
        // Past the end of the line is nothing.
        let ends = editor
            .line_text(line)
            .map(|text| text.encode_utf16().count() as u64);
        if ends.is_some_and(|ends| u64::from(column) >= ends) {
            return;
        }
        let rect = gdk::Rectangle::new(x as i32, y as i32 - 8, 1, 16);
        self.hover(&editor, line, u64::from(column), rect, Some((x, y)));
    }

    /// Says what is wrong at a place and what its server says of the
    /// name there. `pointer` is where the pointer was, when it asked.
    fn hover(
        self: &Rc<Self>,
        editor: &EditorView,
        line: u64,
        column: u64,
        rect: gdk::Rectangle,
        pointer: Option<(f64, f64)>,
    ) {
        let engine = editor.engine();
        let wrong: Vec<Diagnostic> = engine
            .run("lsp.diagnostics", json!({ "view": editor.view() }))
            .map(|answer| said::diagnostics(&answer))
            .unwrap_or_default()
            .into_iter()
            .filter(|found| {
                let span = found.span;
                (span.line, span.column) <= (line, column)
                    && (line, column) <= (span.end_line, span.end_column)
            })
            .collect();
        let path = (!wrong.is_empty())
            .then(|| path_of(&engine, editor.doc()))
            .flatten();
        let problems: Vec<String> = wrong
            .iter()
            .map(|found| problem_markup(found, path.as_deref()))
            .collect();
        let asked = self.asked_note.get() + 1;
        self.asked_note.set(asked);
        let served = with(|servers| servers.serving.contains_key(&editor.doc()));
        let this = Rc::clone(self);
        let show = move |hover: Option<Hover>| {
            if this.asked_note.get() != asked {
                return;
            }
            let mut parts: Vec<Vec<TipPiece>> = problems
                .iter()
                .map(|problem| vec![TipPiece::Text(problem.clone())])
                .collect();
            if let Some(hover) = hover.filter(|hover| !hover.text.trim().is_empty()) {
                parts.push(tip(&hover.text, hover.markdown, NOTE_LINES));
            }
            if parts.is_empty() {
                if pointer.is_none() {
                    this.say(&rect, "Nothing is known of this here");
                }
                return;
            }
            this.pointed.set(pointer);
            this.say_pieces(&rect, &said::joined_pieces(parts, 1));
        };
        if !served {
            show(None);
            return;
        }
        ask(
            &engine,
            "lsp.hover",
            json!({ "view": editor.view(), "line": line, "column": column }),
            move |answer| show(answer.ok().as_ref().and_then(said::read::<Hover>)),
        );
    }

    /// A key typed `text`: a name being typed, or a key the server
    /// named, asks for completions or the call's signature.
    fn typed(self: &Rc<Self>, editor: &EditorView, text: &str) {
        let doc = editor.doc();
        let Some(triggers) = triggers(doc) else {
            return;
        };
        let (line, column) = editor.caret();
        let column = u64::from(column);
        let line_text = editor.line_text(line).unwrap_or_default();
        let start = said::word_start(&line_text, column);
        let word_len = said::slice_units(&line_text, start, column).chars().count();
        match said::typed(text, word_len, MIN_WORD, &triggers) {
            Some(Typed::Complete(by_key)) => {
                let listing = self.listing.borrow();
                let ask_again = match listing.as_ref() {
                    Some(listing) => {
                        by_key
                            || listing.incomplete
                            || listing.line != line
                            || listing.start != start
                    }
                    None => true,
                };
                drop(listing);
                if ask_again {
                    self.complete(editor, by_key.then_some(text));
                }
            }
            Some(Typed::Signature) => {
                self.drop_list();
                self.signature(editor);
            }
            Some(Typed::CloseSignature) => {
                self.drop_list();
                self.signature.popdown();
            }
            None => {
                if !text.chars().all(said::is_word) {
                    self.drop_list();
                }
            }
        }
    }

    /// The caret moved, or the text changed: the list narrows, or goes
    /// if the caret left the name; the signature goes if it left the line.
    fn changed(self: &Rc<Self>, editor: &EditorView) {
        let (line, _) = editor.caret();
        if self.complete.is_visible() {
            self.refilter(editor);
        }
        if self.signature.is_visible() && self.signature_line() != Some(line) {
            self.signature.popdown();
        }
    }

    fn signature_line(&self) -> Option<u64> {
        // The line the signature was put up for is kept in its name.
        self.signature
            .widget_name()
            .strip_prefix("line-")?
            .parse()
            .ok()
    }

    /// Asks for what could be typed at the caret.
    fn complete(self: &Rc<Self>, editor: &EditorView, trigger: Option<&str>) {
        let asked = self.asked_list.get() + 1;
        self.asked_list.set(asked);
        let mut args = json!({ "view": editor.view() });
        if let Some(trigger) = trigger {
            args["trigger"] = json!(trigger);
        }
        let (asked_line, asked_column) = editor.caret();
        let asked_start = said::word_start(
            &editor.line_text(asked_line).unwrap_or_default(),
            u64::from(asked_column),
        );
        let this = Rc::clone(self);
        let weak = editor.downgrade();
        ask(&editor.engine(), "lsp.completion", args, move |answer| {
            if this.asked_list.get() != asked {
                return;
            }
            let Some(editor) = weak.upgrade() else {
                return;
            };
            // The caret left the name it was asked for.
            let (line, column) = editor.caret();
            let now = said::word_start(
                &editor.line_text(line).unwrap_or_default(),
                u64::from(column),
            );
            if line != asked_line || now != asked_start {
                return;
            }
            let completions = match answer {
                Ok(result) => said::read::<Completions>(&result).unwrap_or_default(),
                Err(_) => Completions::default(),
            };
            if completions.items.is_empty() {
                this.complete.popdown();
                this.listing.replace(None);
                return;
            }
            let (line, column) = editor.caret();
            let text = editor.line_text(line).unwrap_or_default();
            this.listing.replace(Some(Listing {
                items: completions.items,
                shown: Vec::new(),
                line,
                start: said::word_start(&text, u64::from(column)),
                incomplete: completions.incomplete,
            }));
            this.refilter(&editor);
        });
    }

    /// Lists what fits what has been typed of the name.
    fn refilter(&self, editor: &EditorView) {
        let (line, column) = editor.caret();
        let column = u64::from(column);
        let text = editor.line_text(line).unwrap_or_default();
        let mut listing = self.listing.borrow_mut();
        let Some(listing) = listing.as_mut() else {
            self.complete.popdown();
            return;
        };
        let typed = said::slice_units(&text, listing.start, column);
        if listing.line != line || column < listing.start || !typed.chars().all(said::is_word) {
            self.complete.popdown();
            return;
        }
        let mut shown = said::rank(&listing.items, &typed);
        shown.truncate(LISTED);
        // Only the name itself, typed out whole, is nothing to offer.
        if shown.is_empty()
            || (shown.len() == 1 && !typed.is_empty() && listing.items[shown[0]].insert == typed)
        {
            self.complete.popdown();
            return;
        }
        while let Some(row) = self.list.first_child() {
            self.list.remove(&row);
        }
        for index in &shown {
            self.list.append(&completion_row(&listing.items[*index]));
        }
        listing.shown = shown;
        let first = self.list.row_at_index(0);
        self.list.select_row(first.as_ref());
        let mut rect = editor.caret_rect();
        rect.set_height(rect.height() + 2);
        self.complete.set_pointing_to(Some(&rect));
        self.note.popdown();
        self.complete.popup();
        self.show_about_of(listing);
    }

    fn show_about(&self) {
        // While the list is being filled, it says so itself at the end.
        if let Ok(listing) = self.listing.try_borrow()
            && let Some(listing) = listing.as_ref()
        {
            self.show_about_of(listing);
        }
    }

    /// What the selected completion is for, under the list.
    fn show_about_of(&self, listing: &Listing) {
        let item = self
            .list
            .selected_row()
            .and_then(|row| listing.shown.get(usize::try_from(row.index()).ok()?))
            .map(|index| &listing.items[*index]);
        let about = item.and_then(|item| {
            let mut parts = Vec::new();
            if let Some(detail) = item.detail.as_ref().filter(|d| !d.is_empty()) {
                parts.push(vec![TipPiece::Text(format!(
                    "<tt>{}</tt>",
                    said::escape(detail)
                ))]);
            }
            if let Some(documentation) = item.documentation.as_ref().filter(|d| !d.is_empty()) {
                parts.push(tip(documentation, item.markdown, 8));
            }
            (!parts.is_empty()).then(|| said::joined_pieces(parts, 0))
        });
        match about {
            Some(pieces) => {
                self.about.set(&pieces);
                self.about.widget().set_visible(true);
            }
            None => self.about.widget().set_visible(false),
        }
    }

    fn step(&self, by: i32) {
        let count = self
            .listing
            .borrow()
            .as_ref()
            .map_or(0, |listing| listing.shown.len());
        if count == 0 {
            return;
        }
        let count = i32::try_from(count).unwrap_or(i32::MAX);
        let at = self.list.selected_row().map_or(0, |row| row.index());
        let to = if by.abs() == 1 {
            (at + by).rem_euclid(count)
        } else {
            (at + by).clamp(0, count - 1)
        };
        if let Some(row) = self.list.row_at_index(to) {
            self.list.select_row(Some(&row));
            // Keep it in sight.
            let adjustment = self.list_scroller.vadjustment();
            let height = f64::from(row.height().max(1));
            let top = f64::from(to) * height;
            if top < adjustment.value() {
                adjustment.set_value(top);
            } else if top + height > adjustment.value() + adjustment.page_size() {
                adjustment.set_value(top + height - adjustment.page_size());
            }
        }
    }

    /// Asks what the call at the caret takes.
    fn signature(self: &Rc<Self>, editor: &EditorView) {
        let asked = self.asked_signature.get() + 1;
        self.asked_signature.set(asked);
        let this = Rc::clone(self);
        let weak = editor.downgrade();
        ask(
            &editor.engine(),
            "lsp.signature_help",
            json!({ "view": editor.view() }),
            move |answer| {
                if this.asked_signature.get() != asked {
                    return;
                }
                let Some(editor) = weak.upgrade() else {
                    return;
                };
                let help = answer.ok().as_ref().and_then(said::read::<SignatureHelp>);
                let Some(help) = help else {
                    this.signature.popdown();
                    return;
                };
                let Some(signature) = help
                    .signatures
                    .get(usize::try_from(help.active).unwrap_or(0))
                    .or_else(|| help.signatures.first())
                else {
                    this.signature.popdown();
                    return;
                };
                let (before, parameter, after) =
                    said::signature_parts(signature, help.active_parameter);
                let mut markup = format!(
                    "<tt>{}<b><u>{}</u></b>{}</tt>",
                    said::escape(&before),
                    said::escape(&parameter),
                    said::escape(&after)
                );
                if help.signatures.len() > 1 {
                    markup.push_str(&format!(
                        "  <small>({} of {})</small>",
                        help.active + 1,
                        help.signatures.len()
                    ));
                }
                let mut parts = vec![vec![TipPiece::Text(markup)]];
                if let Some(documentation) = signature.documentation.as_ref() {
                    parts.push(tip(documentation, true, 6));
                }
                let (line, _) = editor.caret();
                this.signature.set_widget_name(&format!("line-{line}"));
                this.signature_label.set(&said::joined_pieces(parts, 1));
                this.signature.set_pointing_to(Some(&editor.caret_rect()));
                this.signature.popup();
            },
        );
    }
}

fn completion_row(item: &CompletionItem) -> gtk::Widget {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let label = gtk::Label::new(Some(&item.label));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label.set_width_chars(16);
    label.set_max_width_chars(48);
    label.add_css_class("monospace");
    row.append(&label);
    if let Some(kind) = item.kind.as_ref() {
        let kind = gtk::Label::new(Some(kind));
        kind.add_css_class("dim-label");
        kind.add_css_class("caption");
        row.append(&kind);
    }
    row.set_margin_start(6);
    row.set_margin_end(6);
    row.upcast()
}

/// Puts the selected completion in, over the name typed so far, with any
/// changes elsewhere that come with it (an import).
fn accept(ui: &Rc<Ui>) {
    let Some(editor) = ui.editor.upgrade() else {
        return;
    };
    let item = {
        let listing = ui.listing.borrow();
        let Some(listing) = listing.as_ref() else {
            return;
        };
        let at = ui.list.selected_row().map_or(0, |row| row.index());
        let Some(index) = usize::try_from(at)
            .ok()
            .and_then(|at| listing.shown.get(at))
        else {
            return;
        };
        (listing.items[*index].clone(), listing.start)
    };
    let (item, start) = item;
    ui.complete.popdown();
    ui.listing.replace(None);
    let (line, column) = editor.caret();
    let column = u64::from(column);
    // The stretch the server said to replace, grown over what has been
    // typed since; or the name typed so far.
    let (from, to) = match item.replace {
        Some(span) if span.line == line && span.end_line == line => {
            (span.column.min(column), span.end_column.max(column))
        }
        _ => (start, column),
    };
    let _ = editor.command("cursor.set", json!({ "line": line, "column": from }));
    let _ = editor.command(
        "cursor.set",
        json!({ "line": line, "column": to, "extend": true }),
    );
    let _ = editor.command("edit.insert", json!({ "text": item.insert }));
    if !item.extra.is_empty()
        && let Some(path) = path_of(&editor.engine(), editor.doc())
    {
        apply_now(
            &json!({ "files": [{ "path": path, "edits": item.extra }] }),
            false,
        );
    }
    // A function taken: what it takes.
    if item.insert.ends_with('(') {
        ui.signature(&editor);
    }
}

// MARK: Commands

/// The file `doc` is, if it has one.
pub(crate) fn path_of(engine: &Shared, doc: u64) -> Option<String> {
    engine
        .run("doc.info", json!({ "doc": doc }))
        .ok()?
        .get("path")?
        .as_str()
        .map(str::to_owned)
}

fn active_window() -> Option<gtk::Window> {
    gio::Application::default()
        .and_downcast::<gtk::Application>()?
        .active_window()
}

/// Asks `message` over `parent`, and runs `yes` if the answer is yes.
fn confirm(
    parent: &impl IsA<gtk::Widget>,
    message: &str,
    detail: &str,
    yes_label: &str,
    yes: impl Fn() + 'static,
) {
    let dialog = adw::AlertDialog::new(Some(message), (!detail.is_empty()).then_some(detail));
    dialog.add_responses(&[("cancel", "Cancel"), ("yes", yes_label)]);
    dialog.set_response_appearance("yes", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("yes"));
    dialog.set_close_response("cancel");
    dialog.connect_response(None, move |_, response| {
        if response == "yes" {
            yes();
        }
    });
    dialog.present(Some(parent));
}

/// Makes an edit across files (`lsp.apply`), asking first what the
/// engine says to ask.
fn apply_now(edit: &Value, confirmed: bool) {
    let Some(engine) = with(|servers| servers.engine.clone()) else {
        return;
    };
    match engine.run("lsp.apply", json!({ "edit": edit, "confirmed": confirmed })) {
        Ok(applied) => {
            crate::window::documents_changed(&changed_docs(&applied));
            if let Some(asked) = applied.get("asked").filter(|asked| asked.is_object()) {
                let message = asked.get("message").and_then(Value::as_str).unwrap_or("");
                let detail = asked.get("detail").and_then(Value::as_str).unwrap_or("");
                let edit = edit.clone();
                if let Some(parent) = active_window() {
                    confirm(&parent, message, detail, "Make the Change", move || {
                        apply_now(&edit, true);
                    });
                }
                return;
            }
            let failed = applied
                .get("failed")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            if failed > 0 {
                crate::log::problem(
                    &format!("{failed} files could not be changed"),
                    &applied["failed"].to_string(),
                );
            }
        }
        Err(failure) => crate::log::problem("an edit could not be made", &failure.message),
    }
    redraw(None);
}

/// The editor of the pane with the keyboard, and its popovers.
pub(crate) fn focused(window: &Window) -> Option<(EditorView, Rc<Ui>)> {
    let editor = window.editor()?;
    let ui = with(|servers| servers.editors.get(&editor.view()).cloned())?;
    Some((editor, ui))
}

/// Puts the caret at `line` and `column` of the file at `path`, opening
/// it as a tab of `window` if it is not the one being looked at.
pub(crate) fn go_to(window: &Window, path: &str, line: u64, column: u64) {
    // A jump: Back returns from it.
    window.go_to(Path::new(path), line, column, true);
}

/// A list over `window` that narrows as you type; `choose` takes the
/// index of the row chosen in `rows`.
pub(crate) fn pick(
    window: &Window,
    placeholder: &'static str,
    rows: Vec<Item>,
    choose: impl Fn(usize) + 'static,
) {
    picker::present(&window.window, ranked(placeholder, rows, choose));
}

/// A picker's source over `rows`, narrowed and ranked as you type;
/// `choose` takes the index of the row chosen in `rows`.
pub(crate) fn ranked(
    placeholder: &'static str,
    rows: Vec<Item>,
    choose: impl Fn(usize) + 'static,
) -> Source {
    let rows = Rc::new(rows);
    let shown = Rc::new(RefCell::new(Vec::<usize>::new()));
    let all = Rc::clone(&rows);
    let listed = Rc::clone(&shown);
    let search = move |query: &str| {
        let mut ranked: Vec<(i64, usize, Item)> = all
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                if query.is_empty() {
                    return Some((0, index, row.clone()));
                }
                let title = fuzzy::matches(query, &row.title);
                let detail = fuzzy::matches(query, &row.detail);
                let mut item = row.clone();
                let score = match (title, detail) {
                    (Some(title), _) => {
                        item.title_marks = title.positions;
                        title.score
                    }
                    (None, Some(detail)) => {
                        item.detail_marks = detail.positions;
                        detail.score - 1
                    }
                    (None, None) => return None,
                };
                Some((score, index, item))
            })
            .collect();
        ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        listed.replace(ranked.iter().map(|(_, index, _)| *index).collect());
        Found {
            items: ranked.into_iter().map(|(_, _, item)| item).collect(),
            pending: false,
        }
    };
    Source {
        placeholder,
        search: Box::new(search),
        choose: Box::new(move |row| {
            if let Some(index) = shown.borrow().get(row) {
                choose(*index);
            }
        }),
    }
}

pub(crate) fn location_rows(window: &Window, places: &[Location]) -> Vec<Item> {
    let folder = window.folder();
    places
        .iter()
        .map(|place| Item {
            title: place
                .text
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .unwrap_or(&place.path)
                .to_owned(),
            detail: format!(
                "{}:{}",
                said::shown_path(&place.path, folder.as_deref()),
                place.span.line + 1
            ),
            ..Item::default()
        })
        .collect()
}

/// Goes to the one place, or lists them.
fn go_to_any(window: &Window, ui: &Rc<Ui>, places: Vec<Location>, none: &str) {
    match places.as_slice() {
        [] => {
            if let Some(editor) = ui.editor.upgrade() {
                ui.say_at_caret(&editor, none);
            }
        }
        [place] => go_to(window, &place.path, place.span.line, place.span.column),
        _ => {
            let rows = location_rows(window, &places);
            let this = window.clone();
            pick(window, "Go to one of these", rows, move |index| {
                let place = &places[index];
                go_to(&this, &place.path, place.span.line, place.span.column);
            });
        }
    }
}

/// Asks the server of the focused editor `name` at the caret, and puts
/// what went wrong up by the caret.
pub(crate) fn ask_here(
    window: &Window,
    name: &str,
    mut args: Value,
    then: impl FnOnce(&Window, &EditorView, &Rc<Ui>, Value) + 'static,
) {
    let Some((editor, ui)) = focused(window) else {
        return;
    };
    ui.close_all();
    args["view"] = json!(editor.view());
    let window = window.clone();
    let weak = editor.downgrade();
    ask(&editor.engine(), name, args, move |answer| {
        let Some(editor) = weak.upgrade() else {
            return;
        };
        match answer {
            Ok(result) => then(&window, &editor, &ui, result),
            Err(message) => ui.say_at_caret(&editor, &said::escape(&message)),
        }
    });
}

fn definition(window: &Window, name: &'static str, none: &'static str) {
    ask_here(window, name, json!({}), move |window, _, ui, result| {
        go_to_any(window, ui, said::locations(&result), none);
    });
}

/// The name at the caret, for the rename field.
fn name_at_caret(editor: &EditorView) -> String {
    let (line, column) = editor.caret();
    let text = editor.line_text(line).unwrap_or_default();
    let column = u64::from(column);
    let start = said::word_start(&text, column);
    let total = text.encode_utf16().count() as u64;
    let mut end = column;
    let rest = said::slice_units(&text, column, total);
    for c in rest.chars() {
        if !said::is_word(c) {
            break;
        }
        end += c.len_utf16() as u64;
    }
    said::slice_units(&text, start, end)
}

fn rename(window: &Window) {
    // With the keyboard in the tree, F2 renames the row selected there
    // (docs/keys.md, In the tree).
    if window.tree_has_keyboard() {
        let _ = WidgetExt::activate_action(&window.window, "win.tree.rename", None);
        return;
    }
    let Some((editor, ui)) = focused(window) else {
        return;
    };
    ui.close_all();
    let entry = gtk::Entry::new();
    entry.set_text(&name_at_caret(&editor));
    entry.set_activates_default(true);
    let dialog = adw::AlertDialog::new(
        Some("Rename Symbol"),
        Some("Every place the language server says it is used changes."),
    );
    dialog.set_extra_child(Some(&entry));
    dialog.add_responses(&[("cancel", "Cancel"), ("rename", "Rename")]);
    dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("rename"));
    dialog.set_close_response("cancel");
    let this = window.clone();
    let field = entry.clone();
    dialog.connect_response(None, move |_, response| {
        let name = field.text().to_string();
        if response != "rename" || name.trim().is_empty() {
            return;
        }
        ask_here(
            &this,
            "lsp.rename",
            json!({ "name": name }),
            |window, editor, ui, result| {
                let Some(edit) = result.get("edit").filter(|edit| edit.is_object()).cloned() else {
                    ui.say_at_caret(editor, "The server has nothing to rename here");
                    return;
                };
                apply_edit(window, edit);
            },
        );
    });
    let weak = dialog.downgrade();
    entry.connect_activate(move |_| {
        if let Some(dialog) = weak.upgrade() {
            dialog.emit_by_name::<()>("response", &[&"rename"]);
            dialog.close();
        }
    });
    dialog.present(Some(&window.window));
    entry.grab_focus();
    entry.select_region(0, -1);
}

/// Makes an edit across files, asking first when it writes to files that
/// are not open (their changes go straight to disk).
fn apply_edit(window: &Window, edit: Value) {
    let engine = window.engine();
    let open: HashSet<String> = with(|servers| {
        servers
            .editors
            .values()
            .filter_map(|ui| ui.editor.upgrade())
            .map(|editor| editor.doc())
            .collect::<HashSet<u64>>()
    })
    .into_iter()
    .filter_map(|doc| path_of(&engine, doc))
    .collect();
    let closed: HashSet<&str> = edit["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|file| file.get("path").and_then(Value::as_str))
        .filter(|path| !open.contains(*path))
        .collect();
    if closed.is_empty() {
        apply_now(&edit, false);
        return;
    }
    let count = closed.len();
    let message = if count == 1 {
        "Change a file that is not open?".to_owned()
    } else {
        format!("Change {count} files that are not open?")
    };
    confirm(
        &window.window,
        &message,
        "Their changes are written to disk, and cannot be undone from drift.",
        "Change",
        move || apply_now(&edit, false),
    );
}

fn quick_fix(window: &Window) {
    ask_here(
        window,
        "lsp.code_actions",
        json!({}),
        |window, editor, ui, result| {
            let actions = said::code_actions(&result);
            if actions.is_empty() {
                ui.say_at_caret(editor, "Nothing to do here");
                return;
            }
            let rows = actions
                .iter()
                .map(|action| Item {
                    title: action.title.clone(),
                    detail: action.kind.clone().unwrap_or_default(),
                    key: if action.preferred {
                        "preferred".to_owned()
                    } else {
                        String::new()
                    },
                    ..Item::default()
                })
                .collect();
            let this = window.clone();
            pick(window, "Quick fix", rows, move |index| {
                run_action(&this, &actions[index]);
            });
        },
    );
}

fn run_action(window: &Window, action: &CodeAction) {
    if let Some(edit) = action.edit.clone() {
        apply_edit(window, edit);
    }
    if let Some(command) = action.command.as_ref() {
        let engine = window.engine();
        ask(
            &engine,
            "lsp.execute",
            json!({
                "server": action.server,
                "command": command.get("command").cloned().unwrap_or(Value::Null),
                "arguments": command.get("arguments").cloned().unwrap_or(Value::Null),
            }),
            |answer| {
                if let Err(message) = answer {
                    crate::log::problem("a server's command did not run", &message);
                }
            },
        );
    }
}

fn format(window: &Window) {
    ask_here(window, "lsp.format", json!({}), |_, editor, ui, result| {
        let applied = result
            .get("applied")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let edits = result.get("edits").and_then(Value::as_u64).unwrap_or(0);
        if !applied && edits > 0 {
            ui.say_at_caret(
                editor,
                "Not formatted: the text changed while the server worked",
            );
        }
        redraw(Some(editor.doc()));
        if applied {
            crate::window::documents_changed(&[editor.doc()]);
        }
        editor.scroll_to_caret();
    });
}

fn next_problem(window: &Window, forward: bool) {
    let Some((editor, ui)) = focused(window) else {
        return;
    };
    ui.close_all();
    let found = editor
        .engine()
        .run("lsp.diagnostics", json!({ "view": editor.view() }))
        .map(|answer| said::diagnostics(&answer))
        .unwrap_or_default();
    let (line, column) = editor.caret();
    let Some(problem) = said::next_problem(&found, (line, u64::from(column)), forward).cloned()
    else {
        ui.say_at_caret(&editor, "No problems in this file");
        return;
    };
    let _ = editor.command(
        "cursor.set",
        json!({ "line": problem.span.line, "column": problem.span.column }),
    );
    // Once the caret is drawn where it went.
    let weak = editor.downgrade();
    glib::idle_add_local_once(move || {
        if let Some(editor) = weak.upgrade() {
            let path = path_of(&editor.engine(), editor.doc());
            ui.say_at_caret(&editor, &problem_markup(&problem, path.as_deref()));
        }
    });
}

/// A problem as a note says it: how bad, what is said, and, for a call
/// that carries a capability where it may not be, the `breaks:`, `why:`
/// and `use:` lines under it, as `drift check` says them.
fn problem_markup(found: &Diagnostic, path: Option<&str>) -> String {
    let mut markup = format!(
        "<b>{}</b>  {}",
        said::escape(&found.severity),
        said::escape(&found.said())
    );
    let carried = path
        .filter(|_| found.source.as_deref() == Some("drift"))
        .map(|path| {
            crate::flow::capability_lines(Path::new(path), found.span.line, found.span.column)
        })
        .unwrap_or_default();
    for line in carried {
        markup.push_str(&format!("\n<tt>{}</tt>", said::escape(&line)));
    }
    markup
}

fn problem_list(window: &Window) {
    let engine = window.engine();
    let files = engine
        .run("lsp.problems", json!({}))
        .map(|answer| said::problems(&answer))
        .unwrap_or_default();
    let folder = window.folder();
    let mut places = Vec::new();
    let mut rows = Vec::new();
    for file in &files {
        for found in &file.diagnostics {
            rows.push(Item {
                title: found.said(),
                detail: format!(
                    "{}:{}",
                    said::shown_path(&file.path, folder.as_deref()),
                    found.span.line + 1
                ),
                key: found.severity.clone(),
                ..Item::default()
            });
            places.push((file.path.clone(), found.span.line, found.span.column));
        }
    }
    if rows.is_empty() {
        if let Some((editor, ui)) = focused(window) {
            ui.say_at_caret(&editor, "No problems found");
        }
        return;
    }
    let this = window.clone();
    pick(window, "Problems", rows, move |index| {
        let (path, line, column) = &places[index];
        go_to(&this, path, *line, *column);
    });
}

/// Lets every server go and starts them again, each with what it had
/// been shown: for one that has died, or gone wrong.
fn restart(window: &Window) {
    let Some(engine) = with(|servers| servers.engine.clone()) else {
        return;
    };
    if let Err(failure) = engine.run("lsp.restart", json!({})) {
        crate::log::problem("language servers could not be restarted", &failure.message);
        window.say_briefly(&format!(
            "drift could not restart the language servers: {}",
            failure.message
        ));
        return;
    }
    reopen_all();
    window.say_briefly("Language servers restarted");
}

/// The servers started and the ones missing, as the Mac's Show Language
/// Servers lists them (`said::server_lines`): choosing a server starts it
/// again; choosing a missing one says how to get it.
fn servers_list(window: &Window) {
    let engine = window.engine();
    let status = engine.run("lsp.status", json!({})).unwrap_or(Value::Null);
    let home = glib::home_dir().to_string_lossy().into_owned();
    let lines = said::server_lines(&status, &home);
    if lines.is_empty() {
        window.say_briefly("No language server has been started, and none is missing");
        return;
    }
    let rows = lines
        .iter()
        .map(|line| Item {
            title: line.title.clone(),
            detail: line.detail.clone(),
            ..Item::default()
        })
        .collect();
    let this = window.clone();
    pick(window, "Restart a language server", rows, move |index| {
        let line = &lines[index];
        match &line.choice {
            said::ServerChoice::Restart(id) => {
                let engine = this.engine();
                match engine.run("lsp.restart", json!({ "server": id })) {
                    Ok(_) => {
                        reopen_all();
                        this.say_briefly(&format!("{} started again", line.title));
                    }
                    Err(failure) => {
                        crate::log::problem(
                            "a language server could not be restarted",
                            &failure.message,
                        );
                        this.say_briefly(&format!(
                            "drift could not restart {}: {}",
                            line.title, failure.message
                        ));
                    }
                }
            }
            said::ServerChoice::Install(notice) => this.say_briefly(notice),
        }
    });
}

/// The window's language server commands, each an action named after it.
pub fn add_actions(window: &Window) {
    let add = |command: &str, run: Box<dyn Fn(&Window)>| {
        let action = gio::SimpleAction::new(&commands::action_name(command), None);
        let this = window.clone();
        action.connect_activate(move |_, _| run(&this));
        window.window.add_action(&action);
    };
    add(
        "code.hover",
        Box::new(|window| {
            if let Some((editor, ui)) = focused(window) {
                ui.close_all();
                let (line, column) = editor.caret();
                ui.hover(&editor, line, u64::from(column), editor.caret_rect(), None);
            }
        }),
    );
    add(
        "code.complete",
        Box::new(|window| {
            if let Some((editor, ui)) = focused(window) {
                ui.complete(&editor, None);
            }
        }),
    );
    add(
        "go.implementation",
        Box::new(|window| definition(window, "lsp.implementation", "No implementation found")),
    );
    add(
        "go.type_definition",
        Box::new(|window| definition(window, "lsp.type_definition", "No type definition found")),
    );
    add("code.rename", Box::new(rename));
    add("code.quick_fix", Box::new(quick_fix));
    add("code.format", Box::new(format));
    add("code.restart_servers", Box::new(restart));
    add(
        "problem.next",
        Box::new(|window| next_problem(window, true)),
    );
    add(
        "problem.previous",
        Box::new(|window| next_problem(window, false)),
    );
    add("problem.list", Box::new(problem_list));
    add("project.servers", Box::new(servers_list));
}
