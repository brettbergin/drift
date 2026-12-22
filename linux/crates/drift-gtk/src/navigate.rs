//! Getting around by name (the Mac's EditorWindowController+Navigate and
//! +ServerNavigate): Back and Forward through the places jumps were made
//! from, Go to Line, Go to Symbol, Go to Symbol in Folder, Go to Matching
//! Bracket, Go to Definition with the folder's index when no server
//! answers, Ctrl+click to a definition, Find References in the search
//! panel, and Show Callers and Callees.
//!
//! A server is asked and not waited for. While it is being asked the
//! window goes on as it was; the answer, when it comes, is acted on only
//! if the caret is still where it was asked from. For Go to Definition
//! the folder's own index of names has an answer at once, so a server
//! that has nothing to say, says no, or takes longer than a person would
//! wait is passed over for it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gdk, glib};
use serde_json::{Value, json};

use crate::editor::EditorView;
use crate::lsp;
use crate::picker::{self, Found, Item, Source};
use crate::window::Window;
use drift_shell::commands;
use drift_shell::history::Symbol;
use drift_shell::lsp::{self as said, Location};
use drift_shell::navigate::{
    self as nav, Call, CallDirection, DefinitionChoice, FolderSymbol, JumpList, JumpPlace,
};

/// How long Go to Definition gives a server before it goes by the
/// folder's index instead.
const PATIENCE_MS: u64 = 600;
/// How often a window waiting for the folder's names asks whether they
/// have been gathered.
const READING_MS: u64 = 100;
/// The most symbols Go to Symbol in Folder lists.
const SYMBOLS_SHOWN: usize = 50;

/// What a window keeps for getting around.
#[derive(Default)]
struct Nav {
    jumps: JumpList,
    /// The document each of the jump list's marks is in.
    marks: HashMap<u64, u64>,
    /// Counts what servers are asked for, so that an answer to a
    /// question since asked again, or given up on, is for nobody.
    token: u64,
    /// Set while Back or Forward shows a place, which is no jump.
    replaying: bool,
}

thread_local! {
    static NAVS: RefCell<HashMap<usize, Nav>> = RefCell::new(HashMap::new());
}

fn key(window: &Window) -> usize {
    window.window.as_ptr() as usize
}

fn with<R>(window: &Window, f: impl FnOnce(&mut Nav) -> R) -> R {
    let key = key(window);
    NAVS.with(|navs| f(navs.borrow_mut().entry(key).or_default()))
}

// MARK: The jump list

/// The window's jump list as it stands, its places where their text is
/// now: for the session to keep.
pub(crate) fn jumps(window: &Window) -> JumpList {
    follow_edits(window);
    with(window, |nav| nav.jumps.clone())
}

/// Gives the window the jump list `jumps`, kept from before.
pub(crate) fn set_jumps(window: &Window, jumps: &JumpList) {
    let jumps = JumpList::restored(jumps.places().to_vec(), jumps.at(), nav::JUMP_LIMIT);
    let old: Vec<(u64, u64)> = with(window, |nav| {
        nav.jumps = jumps;
        nav.marks.drain().collect()
    });
    drop_marks(window, old);
    follow_edits(window);
}

/// Where the caret of the pane with the keyboard is, as somewhere to
/// come back to.
fn current_place(window: &Window) -> Option<JumpPlace> {
    let editor = window.editor()?;
    let doc = editor.doc();
    let (line, column) = editor.caret();
    Some(JumpPlace {
        path: lsp::path_of(&window.engine(), doc),
        doc,
        line,
        column: u64::from(column),
        mark: None,
    })
}

fn drop_marks(window: &Window, marks: Vec<(u64, u64)>) {
    let engine = window.engine();
    let mut by_doc: HashMap<u64, Vec<u64>> = HashMap::new();
    for (mark, doc) in marks {
        by_doc.entry(doc).or_default().push(mark);
    }
    for (doc, marks) in by_doc {
        let _ = engine.run("mark.drop", json!({ "doc": doc, "marks": marks }));
    }
}

/// Brings the jump list up to date with the text: each place in a
/// document the window has open is moved to where its text is now, and
/// marked, if it was not, so that it stays on that text from here on. A
/// place whose document is not open keeps where it last was.
fn follow_edits(window: &Window) {
    let engine = window.engine();
    let open = window.documents();
    let holding = |place: &JumpPlace| -> Option<u64> {
        match &place.path {
            Some(path) => open
                .iter()
                .find(|(_, file)| file.as_deref() == Some(Path::new(path)))
                .map(|(doc, _)| *doc),
            None => open
                .iter()
                .find(|(doc, _)| *doc == place.doc)
                .map(|(doc, _)| *doc),
        }
    };
    let mut places = with(window, |nav| nav.jumps.clone());
    let mut marks = HashMap::new();
    let mut gone = Vec::new();
    let old = with(window, |nav| std::mem::take(&mut nav.marks));
    places.update(|place| {
        let Some(doc) = holding(place) else {
            if let Some(mark) = place.mark.take() {
                gone.extend(old.get(&mark).map(|doc| (mark, *doc)));
            }
            return;
        };
        let now = place.mark.filter(|_| place.doc == doc).and_then(|mark| {
            let answer = engine
                .run("mark.places", json!({ "doc": doc, "marks": [mark] }))
                .ok()?;
            let found = answer.get("places")?.as_array()?.first()?.clone();
            Some((
                mark,
                found.get("line")?.as_u64()?,
                found.get("column")?.as_u64()?,
            ))
        });
        match now {
            Some((mark, line, column)) => {
                place.line = line;
                place.column = column;
                marks.insert(mark, doc);
            }
            None => {
                // Not marked yet, or its mark went with the text it was
                // in (a file read again): marked where it last was.
                if let Some(mark) = place.mark.take() {
                    gone.extend(old.get(&mark).map(|doc| (mark, *doc)));
                }
                place.mark = engine
                    .run(
                        "mark.set",
                        json!({ "doc": doc, "line": place.line, "column": place.column }),
                    )
                    .ok()
                    .and_then(|answer| answer.get("mark").and_then(Value::as_u64));
                if let Some(mark) = place.mark {
                    marks.insert(mark, doc);
                }
            }
        }
        place.doc = doc;
    });
    with(window, |nav| {
        nav.jumps = places;
        nav.marks = marks;
    });
    drop_marks(window, gone);
}

/// A jump is about to be made from where the caret is: Back returns
/// here. Whoever jumps calls this first (Go to Definition, a symbol, a
/// line, a search result, a step of a flow).
pub(crate) fn record(window: &Window) {
    if with(window, |nav| nav.replaying) {
        return;
    }
    let Some(here) = current_place(window) else {
        return;
    };
    follow_edits(window);
    let gone = with(window, |nav| {
        let marks = nav.jumps.record(here);
        marks
            .into_iter()
            .filter_map(|mark| nav.marks.remove(&mark).map(|doc| (mark, doc)))
            .collect::<Vec<_>>()
    });
    drop_marks(window, gone);
    follow_edits(window);
}

/// Shows `place`: its file, opened again if its tab was closed, with the
/// caret where it was. False if it can no longer be gone to.
fn show(window: &Window, place: &JumpPlace) -> bool {
    with(window, |nav| nav.replaying = true);
    let shown = match &place.path {
        Some(path) => {
            let path = Path::new(path);
            path.is_file() && {
                window.go_to(path, place.line, place.column, true);
                window
                    .editor()
                    .and_then(|editor| lsp::path_of(&window.engine(), editor.doc()))
                    .is_some_and(|now| Path::new(&now) == path)
            }
        }
        None => {
            window.reveal_doc(place.doc)
                && window.editor().is_some_and(|editor| {
                    let _ = editor.command(
                        "cursor.set",
                        json!({ "line": place.line, "column": place.column }),
                    );
                    editor.scroll_to_caret();
                    editor.grab_focus();
                    true
                })
        }
    };
    with(window, |nav| nav.replaying = false);
    shown
}

fn back(window: &Window) {
    follow_edits(window);
    let Some(here) = current_place(window) else {
        return;
    };
    while let Some(place) = with(window, |nav| nav.jumps.back(here.clone())) {
        if show(window, &place) {
            break;
        }
    }
    follow_edits(window);
}

fn forward(window: &Window) {
    follow_edits(window);
    while let Some(place) = with(window, |nav| nav.jumps.forward()) {
        if show(window, &place) {
            break;
        }
    }
    follow_edits(window);
}

// MARK: Lines and symbols

/// Goes to the start of `line` (from 0) in the pane with the keyboard,
/// remembering where from.
fn jump_to_line(window: &Window, line: u64) {
    let Some(editor) = window.editor() else {
        return;
    };
    record(window);
    let _ = editor.command("cursor.set", json!({ "line": line, "column": 0 }));
    editor.scroll_to_caret();
    editor.place_caret_line();
    editor.grab_focus();
}

/// What a list typed into with `:` and a number does.
#[derive(Clone, Copy)]
enum Typed {
    Rows,
    Line(Option<u64>),
}

/// `source`, where `:` and a number typed goes to that line, as every
/// list on the Mac does.
fn with_lines(window: &Window, source: Source) -> Source {
    let typed = Rc::new(Cell::new(Typed::Rows));
    let now = Rc::clone(&typed);
    let Source {
        placeholder,
        search,
        choose,
    } = source;
    let this = window.clone();
    Source {
        placeholder,
        search: Box::new(move |query| match nav::line_typed(query) {
            Some(line) => {
                now.set(Typed::Line(line.ok()));
                let title = match line {
                    Ok(line) => format!("Go to line {}", line + 1),
                    Err(what) => what.to_owned(),
                };
                Found {
                    items: vec![Item {
                        title,
                        ..Item::default()
                    }],
                    pending: false,
                }
            }
            None => {
                now.set(Typed::Rows);
                search(query)
            }
        }),
        choose: Box::new(move |row| match typed.get() {
            Typed::Rows => choose(row),
            Typed::Line(Some(line)) => jump_to_line(&this, line),
            Typed::Line(None) => {}
        }),
    }
}

fn go_to_line(window: &Window) {
    if window.editor().is_none() {
        return;
    }
    // Everything typed here is a line, with or without the `:` every
    // other list takes.
    let line = Rc::new(Cell::new(None));
    let typed = Rc::clone(&line);
    let this = window.clone();
    let source = Source {
        placeholder: "Go to line",
        search: Box::new(move |query| {
            let query = if query.starts_with(':') {
                query.to_owned()
            } else {
                format!(":{query}")
            };
            let found = nav::line_typed(&query).unwrap_or(Err("Type a line number"));
            typed.set(found.ok());
            Found {
                items: vec![Item {
                    title: match found {
                        Ok(line) => format!("Go to line {}", line + 1),
                        Err(what) => what.to_owned(),
                    },
                    ..Item::default()
                }],
                pending: false,
            }
        }),
        choose: Box::new(move |_| {
            if let Some(line) = line.get() {
                jump_to_line(&this, line);
            }
        }),
    };
    picker::present(&window.window, source);
}

/// What the document in front defines, in the order of its text.
fn outline(editor: &EditorView) -> Vec<Symbol> {
    editor
        .command("syntax.outline", json!({}))
        .ok()
        .and_then(|answer| answer.get("symbols").cloned())
        .and_then(|symbols| serde_json::from_value(symbols).ok())
        .unwrap_or_default()
}

fn go_to_symbol(window: &Window) {
    let Some(editor) = window.editor() else {
        return;
    };
    let symbols = outline(&editor);
    if symbols.is_empty() {
        window.say_briefly("Nothing in this file has a name drift knows");
        return;
    }
    let rows = symbols
        .iter()
        .map(|symbol| Item {
            title: symbol.name.clone(),
            detail: format!("{}   Ln {}", symbol.kind, symbol.start.line + 1),
            ..Item::default()
        })
        .collect();
    let this = window.clone();
    let source = lsp::ranked("Go to a symbol", rows, move |index| {
        let symbol = &symbols[index];
        jump_to(&this, symbol.start.line, symbol.start.column);
    });
    picker::present(&window.window, with_lines(window, source));
}

/// Goes to `line` and `column` of the document in front, remembering
/// where from.
pub(crate) fn jump_to(window: &Window, line: u64, column: u64) {
    let Some(editor) = window.editor() else {
        return;
    };
    record(window);
    let _ = editor.command("cursor.set", json!({ "line": line, "column": column }));
    editor.scroll_to_caret();
    editor.place_caret_line();
    editor.grab_focus();
}

/// Goes to `symbol` of the folder at `root`, remembering where from. A
/// symbol with no path is in the document in front.
fn go_to_folder_symbol(window: &Window, root: Option<&Path>, symbol: &FolderSymbol) {
    match root.filter(|_| !symbol.path.is_empty()) {
        Some(root) => window.go_to(&root.join(&symbol.path), symbol.line, symbol.column, true),
        None => jump_to(window, symbol.line, symbol.column),
    }
}

/// The characters of `name` at `positions`, which count UTF-16 units.
fn characters_at(name: &str, positions: &[u64]) -> Vec<usize> {
    let mut found = Vec::new();
    let mut unit = 0u64;
    for (index, character) in name.chars().enumerate() {
        if positions.contains(&unit) {
            found.push(index);
        }
        unit += character.len_utf16() as u64;
    }
    found
}

fn go_to_symbol_in_folder(window: &Window) {
    let folders = window.finder_folders();
    if folders.is_empty() {
        window.say_briefly("Open a folder to find what it defines");
        return;
    };
    let ids: Vec<_> = folders.iter().map(|(id, _, _)| *id).collect();
    let labels: HashMap<_, _> = folders
        .iter()
        .map(|(id, _, label)| (*id, label.clone()))
        .collect();
    let engine = window.engine();
    let shown = Rc::new(RefCell::new(Vec::<FolderSymbol>::new()));
    let listed = Rc::clone(&shown);
    let search = move |query: &str| {
        let answer = engine
            .run(
                "symbols.find",
                json!({ "workspaces": ids, "query": query, "limit": SYMBOLS_SHOWN }),
            )
            .unwrap_or(Value::Null);
        let (symbols, indexing) = nav::folder_symbols(&answer, "symbols");
        let items = symbols
            .iter()
            .map(|symbol| Item {
                title: symbol.name.clone(),
                title_marks: characters_at(&symbol.name, &symbol.positions),
                detail: if labels.len() > 1 {
                    let folder = symbol
                        .workspace
                        .and_then(|id| labels.get(&id))
                        .map_or("", String::as_str);
                    format!("{folder} / {}", nav::symbol_detail(symbol))
                } else {
                    nav::symbol_detail(symbol)
                },
                ..Item::default()
            })
            .collect();
        listed.replace(symbols);
        Found {
            items,
            pending: indexing,
        }
    };
    let this = window.clone();
    let choose = move |row: usize| {
        if let Some(symbol) = shown.borrow().get(row)
            && let Some((_, root, _)) = folders.iter().find(|(id, _, _)| {
                symbol.workspace == Some(*id) || (symbol.workspace.is_none() && folders.len() == 1)
            })
        {
            go_to_folder_symbol(&this, Some(root), symbol);
        }
    };
    let source = Source {
        placeholder: "Go to a symbol in the folder",
        search: Box::new(search),
        choose: Box::new(choose),
    };
    picker::present(&window.window, with_lines(window, source));
}

fn matching_bracket(window: &Window) {
    if let Some(editor) = window.editor() {
        let _ = editor.command("cursor.matching_bracket", json!({}));
        editor.scroll_to_caret();
    }
}

// MARK: Asking a server

/// What to do if a server has nothing to say, done once.
type Fallback = Rc<RefCell<Option<Box<dyn FnOnce()>>>>;

/// Asks the server of `editor`'s document `name` at its caret, and calls
/// `then` with the places it gives if there are any and the caret has
/// not moved; `otherwise` is called if it has none, refuses, or (given
/// `patience`) takes too long. False, with nothing asked, if no server
/// serves the document.
fn ask_server(
    window: &Window,
    editor: &EditorView,
    name: &str,
    args: Value,
    patience: Option<u64>,
    then: impl FnOnce(Value) + 'static,
    otherwise: impl FnOnce() + 'static,
) -> bool {
    if !lsp::serves(editor.doc()) {
        return false;
    }
    let Some(here) = current_place(window) else {
        return false;
    };
    let token = with(window, |nav| {
        nav.token += 1;
        nav.token
    });
    let otherwise: Fallback = Rc::new(RefCell::new(Some(Box::new(otherwise))));
    let fallback = Rc::clone(&otherwise);
    let this = window.clone();
    let mut args = args;
    args["view"] = json!(editor.view());
    let engine = editor.engine();
    let request = lsp::ask(&engine, name, args, move |answer| {
        if with(&this, |nav| nav.token) != token {
            return;
        }
        with(&this, |nav| nav.token += 1);
        // Asked from somewhere the caret no longer is: nobody is waiting
        // for this.
        let still = current_place(&this).is_some_and(|now| {
            now.doc == here.doc && (now.line, now.column) == (here.line, here.column)
        });
        if !still {
            return;
        }
        let empty = |result: &Value| {
            result.is_null()
                || ["locations", "items", "calls"].iter().any(|key| {
                    result
                        .get(*key)
                        .and_then(Value::as_array)
                        .is_some_and(Vec::is_empty)
                })
        };
        match answer {
            Ok(result) if !empty(&result) => then(result),
            _ => {
                if let Some(otherwise) = fallback.borrow_mut().take() {
                    otherwise();
                }
            }
        }
    });
    if let (Some(request), Some(patience)) = (request, patience) {
        let this = window.clone();
        glib::timeout_add_local_once(Duration::from_millis(patience), move || {
            if with(&this, |nav| nav.token) != token {
                return;
            }
            with(&this, |nav| nav.token += 1);
            lsp::call_off(&this.engine(), request);
            if let Some(otherwise) = otherwise.borrow_mut().take() {
                otherwise();
            }
        });
    }
    true
}

/// The name at the caret of `editor`, if there is one.
fn word_at_caret(editor: &EditorView) -> Option<String> {
    editor
        .command("symbols.word", json!({}))
        .ok()?
        .get("word")?
        .as_str()
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
}

/// The name at the caret and what the folder's index says of its
/// definitions.
struct Asked {
    name: String,
    choice: DefinitionChoice,
    /// The folder's root, which the definitions' paths are from.
    root: Option<PathBuf>,
    /// Whether the folder is still being read.
    indexing: bool,
}

/// What the folder's index says of the name at the caret, or `None`
/// where there is no name. A document that is not one of the folder's
/// files answers for what it defines itself, ahead of the folder.
fn definition_choice(window: &Window, editor: &EditorView) -> Option<Asked> {
    let name = word_at_caret(editor)?;
    let path = lsp::path_of(&window.engine(), editor.doc());
    let folder = window.workspace();
    let in_folder = folder.as_ref().and_then(|(_, root)| {
        path.as_deref()
            .and_then(|path| Path::new(path).strip_prefix(root).ok())
            .map(|file| file.to_string_lossy().into_owned())
    });
    let mut definitions = Vec::new();
    if in_folder.is_none() {
        definitions.extend(
            outline(editor)
                .into_iter()
                .filter(|symbol| symbol.name == name)
                .map(|symbol| FolderSymbol {
                    workspace: None,
                    name: symbol.name,
                    kind: symbol.kind,
                    path: String::new(),
                    line: symbol.start.line,
                    column: symbol.start.column,
                    positions: Vec::new(),
                }),
        );
    }
    let mut indexing = false;
    if let Some((workspace, _)) = &folder {
        let mut args = json!({ "workspace": workspace, "name": name });
        if let Some(near) = &in_folder {
            args["near"] = json!(near);
        }
        if let Ok(answer) = window.engine().run("symbols.definitions", args) {
            let (found, reading) = nav::folder_symbols(&answer, "definitions");
            definitions.extend(found);
            indexing = reading;
        }
    }
    let (line, column) = editor.caret();
    let choice = DefinitionChoice::among(
        definitions,
        Some(in_folder.as_deref().unwrap_or("")),
        line,
        u64::from(column),
    );
    Some(Asked {
        name,
        choice,
        root: folder.map(|(_, root)| root),
        indexing,
    })
}

/// If the folder's names are still being gathered, says so, and has
/// `again` called once they have been, unless the caret has moved by
/// then. False, with nothing done, if the folder has been read.
fn after_folder_is_read(window: &Window, asked: &Asked, again: impl Fn(&Window) + 'static) -> bool {
    if !asked.indexing {
        return false;
    }
    let Some(here) = current_place(window) else {
        return false;
    };
    window.say("Reading the folder...");
    let token = with(window, |nav| {
        nav.token += 1;
        nav.token
    });
    let this = window.clone();
    glib::timeout_add_local(Duration::from_millis(READING_MS), move || {
        let moved = current_place(&this).is_none_or(|now| now != here);
        if moved || with(&this, |nav| nav.token) != token {
            return glib::ControlFlow::Break;
        }
        let reading = this
            .workspace()
            .and_then(|(workspace, _)| {
                this.engine()
                    .run("symbols.status", json!({ "workspace": workspace }))
                    .ok()
            })
            .and_then(|status| status.get("indexing").and_then(Value::as_bool))
            .unwrap_or(false);
        if reading {
            return glib::ControlFlow::Continue;
        }
        this.say("");
        again(&this);
        glib::ControlFlow::Break
    });
    true
}

/// The rows of a list of `symbols`, to choose one.
fn symbol_rows(symbols: &[FolderSymbol]) -> Vec<Item> {
    symbols
        .iter()
        .map(|symbol| Item {
            title: symbol.name.clone(),
            detail: nav::symbol_detail(symbol),
            ..Item::default()
        })
        .collect()
}

/// Goes to where the folder's index of names says a name is defined.
/// One definition is gone to; so is the one in the file being read;
/// several that are no likelier than each other are a list.
fn definition_by_index(window: &Window, asked: Asked) {
    match asked.choice {
        DefinitionChoice::None => {
            let again = |window: &Window| {
                if let Some(editor) = window.editor()
                    && let Some(asked) = definition_choice(window, &editor)
                {
                    definition_by_index(window, asked);
                }
            };
            if !after_folder_is_read(window, &asked, again) {
                window.say_briefly(&format!("No definition of {}", asked.name));
            }
        }
        DefinitionChoice::Here => {
            window.say_briefly(&format!("{} is defined here", asked.name));
        }
        DefinitionChoice::Go(symbol) => {
            go_to_folder_symbol(window, asked.root.as_deref(), &symbol);
        }
        DefinitionChoice::Choose(symbols) => {
            let rows = symbol_rows(&symbols);
            let this = window.clone();
            let root = asked.root;
            lsp::pick(window, "Definitions", rows, move |index| {
                go_to_folder_symbol(&this, root.as_deref(), &symbols[index]);
            });
        }
    }
}

/// Goes to the one of `places`, or lists them.
fn go_to_places(window: &Window, places: Vec<Location>) {
    match places.as_slice() {
        [] => {}
        [place] => lsp::go_to(window, &place.path, place.span.line, place.span.column),
        _ => {
            let rows = lsp::location_rows(window, &places);
            let this = window.clone();
            lsp::pick(window, "Definitions", rows, move |index| {
                let place = &places[index];
                lsp::go_to(&this, &place.path, place.span.line, place.span.column);
            });
        }
    }
}

/// Go to Definition: where the language server says, if there is one
/// and it says in time; and otherwise where the folder's index says.
pub(crate) fn definition(window: &Window) {
    let Some(editor) = window.editor() else {
        return;
    };
    let Some(asked) = definition_choice(window, &editor) else {
        window.say_briefly("No name at the caret");
        return;
    };
    let asked = Rc::new(RefCell::new(Some(asked)));
    let fallback = Rc::clone(&asked);
    let this = window.clone();
    let by_index = move || {
        if let Some(asked) = fallback.borrow_mut().take() {
            definition_by_index(&this, asked);
        }
    };
    let that = window.clone();
    let asking = ask_server(
        window,
        &editor,
        "lsp.definition",
        json!({}),
        Some(PATIENCE_MS),
        move |result| go_to_places(&that, said::locations(&result)),
        by_index.clone(),
    );
    if !asking {
        by_index();
    }
}

// MARK: References

/// Find References: where the language server says the name at the
/// caret is used, in the search panel; and with no server every place in
/// the folder the name is written, whole and as it is.
fn references(window: &Window) {
    let Some(editor) = window.editor() else {
        return;
    };
    let Some(name) = word_at_caret(&editor) else {
        window.say_briefly("No name at the caret");
        return;
    };
    let Some(panel) = window.show_search_panel() else {
        // No folder, so no panel: the server's places in a list.
        let this = window.clone();
        let asking = ask_server(
            window,
            &editor,
            "lsp.references",
            json!({ "include_declaration": true }),
            None,
            move |result| {
                let places = said::locations(&result);
                let rows = lsp::location_rows(&this, &places);
                let that = this.clone();
                lsp::pick(&this, "References", rows, move |index| {
                    let place = &places[index];
                    lsp::go_to(&that, &place.path, place.span.line, place.span.column);
                });
            },
            {
                let this = window.clone();
                move || this.say_briefly("No references found")
            },
        );
        if !asking {
            window.say_briefly("Open a folder to find where a name is used");
        }
        return;
    };
    let server = "the language server";
    let shown = panel.clone();
    let fallback = panel.clone();
    let word = name.clone();
    let asking = ask_server(
        window,
        &editor,
        "lsp.references",
        json!({ "include_declaration": true }),
        None,
        move |result| shown.show_places(server, &said::locations(&result)),
        move || fallback.search_word(&word),
    );
    if asking {
        panel.show_asking(&name, server);
    } else {
        panel.search_word(&name);
    }
}

// MARK: Who calls what

fn show_calls(window: &Window, direction: CallDirection) {
    let Some(editor) = window.editor() else {
        return;
    };
    if !lsp::serves(editor.doc()) {
        window.say_briefly("No language server is serving this file");
        return;
    }
    let this = window.clone();
    let asking = ask_server(
        window,
        &editor,
        "lsp.call_hierarchy",
        json!({}),
        None,
        move |result| {
            let Some(item) = nav::call_items(&result).into_iter().next() else {
                this.say_briefly("No function at the caret, as far as its server knows");
                return;
            };
            let window = this.clone();
            let name = item.name.clone();
            lsp::ask(
                &this.engine(),
                direction.command(),
                json!({ "server": item.server, "item": item.raw }),
                move |answer| match answer {
                    Err(message) => window.say_briefly(&message),
                    Ok(result) => list_calls(&window, &name, nav::calls(&result), direction),
                },
            );
        },
        {
            let this = window.clone();
            move || this.say_briefly("No function at the caret, as far as its server knows")
        },
    );
    if !asking {
        window.say_briefly("No language server is serving this file");
    }
}

fn list_calls(window: &Window, name: &str, calls: Vec<Call>, direction: CallDirection) {
    if calls.is_empty() {
        window.say_briefly(&match direction {
            CallDirection::Incoming => format!("Nothing calls {name}"),
            CallDirection::Outgoing => format!("{name} calls nothing"),
        });
        return;
    }
    let folder = window.folder();
    let rows = calls
        .iter()
        .map(|call| Item {
            title: call.item.name.clone(),
            detail: call.detail(
                direction,
                &said::shown_path(&call.item.path, folder.as_deref()),
            ),
            ..Item::default()
        })
        .collect();
    let this = window.clone();
    let placeholder = match direction {
        CallDirection::Incoming => "Callers",
        CallDirection::Outgoing => "Called by this function",
    };
    lsp::pick(window, placeholder, rows, move |index| {
        let call = &calls[index];
        let (line, column) = call.goes_to(direction);
        lsp::go_to(&this, &call.item.path, line, column);
    });
}

// MARK: Ctrl+click

/// The name under the pointer while Ctrl is held is drawn as a link,
/// and a click on it with Ctrl goes to its definition.
pub(crate) fn attach(editor: &EditorView) {
    let pointer: Rc<Cell<Option<(f64, f64)>>> = Rc::new(Cell::new(None));
    let link = |editor: &EditorView, at: Option<(f64, f64)>, held: bool| {
        let place = at
            .filter(|_| held)
            .and_then(|(x, y)| editor.place_at(x, y))
            .and_then(|(line, column)| {
                let answer = editor
                    .command("symbols.word", json!({ "line": line, "column": column }))
                    .ok()?;
                answer.get("word")?.as_str()?;
                let start = answer.get("start")?;
                let end = answer.get("end")?;
                let line = start.get("line")?.as_u64()?;
                (end.get("line")?.as_u64()? == line).then_some(())?;
                Some((
                    line,
                    start.get("column")?.as_u64()?,
                    end.get("column")?.as_u64()?,
                ))
            });
        editor.set_link(place);
        if place.is_some() {
            editor.set_cursor_from_name(Some("pointer"));
        } else if held {
            editor.set_cursor_from_name(Some("text"));
        }
    };

    let motion = gtk::EventControllerMotion::new();
    let weak = editor.downgrade();
    let at = Rc::clone(&pointer);
    motion.connect_motion(move |controller, x, y| {
        at.set(Some((x, y)));
        if let Some(editor) = weak.upgrade() {
            let held = controller
                .current_event_state()
                .contains(gdk::ModifierType::CONTROL_MASK);
            if held || editor.imp_link().is_some() {
                link(&editor, Some((x, y)), held);
            }
        }
    });
    let weak = editor.downgrade();
    let at = Rc::clone(&pointer);
    motion.connect_leave(move |_| {
        at.set(None);
        if let Some(editor) = weak.upgrade() {
            editor.set_link(None);
        }
    });
    editor.add_controller(motion);

    let keys = gtk::EventControllerKey::new();
    let weak = editor.downgrade();
    let at = Rc::clone(&pointer);
    keys.connect_modifiers(move |_, state| {
        if let Some(editor) = weak.upgrade() {
            let held = state.contains(gdk::ModifierType::CONTROL_MASK);
            link(&editor, at.get(), held);
        }
        glib::Propagation::Proceed
    });
    editor.add_controller(keys);

    let click = gtk::GestureClick::new();
    click.set_button(gdk::BUTTON_PRIMARY);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = editor.downgrade();
    click.connect_pressed(move |gesture, presses, x, y| {
        let Some(editor) = weak.upgrade() else {
            return;
        };
        let held = gesture
            .current_event_state()
            .contains(gdk::ModifierType::CONTROL_MASK);
        if !held || presses != 1 {
            return;
        }
        let Some((line, column)) = editor.place_at(x, y) else {
            return;
        };
        gesture.set_state(gtk::EventSequenceState::Claimed);
        editor.grab_focus();
        let _ = editor.command("cursor.set", json!({ "line": line, "column": column }));
        editor.set_link(None);
        let action = crate::keys::detailed_action("go.definition");
        let _ = editor.activate_action(&action, None);
    });
    editor.add_controller(click);
}

// MARK: Commands

/// The window's commands for getting around, each an action named after
/// it.
pub fn add_actions(window: &Window) {
    let add = |command: &str, run: Box<dyn Fn(&Window)>| {
        let action = gtk::gio::SimpleAction::new(&commands::action_name(command), None);
        let this = window.clone();
        action.connect_activate(move |_, _| run(&this));
        window.window.add_action(&action);
    };
    add("go.back", Box::new(back));
    add("go.forward", Box::new(forward));
    add("go.line", Box::new(go_to_line));
    add("go.symbol", Box::new(go_to_symbol));
    add("go.symbol_in_folder", Box::new(go_to_symbol_in_folder));
    add("go.matching_bracket", Box::new(matching_bracket));
    add("go.definition", Box::new(definition));
    add("go.peek_definition", Box::new(crate::peek::peek_definition));
    add("go.references", Box::new(references));
    add(
        "go.callers",
        Box::new(|window| show_calls(window, CallDirection::Incoming)),
    );
    add(
        "go.callees",
        Box::new(|window| show_calls(window, CallDirection::Outgoing)),
    );
    let key = key(window);
    window.window.connect_destroy(move |_| {
        NAVS.with(|navs| navs.borrow_mut().remove(&key));
    });
}

/// For Peek Definition, which finds a definition as Go to Definition
/// does: the name at the caret, and `found` called with where it is
/// defined (its whole path, or `None` in the document in front; line;
/// column) and how many definitions there are.
pub(crate) fn find_definition(
    window: &Window,
    found: impl Fn(&Window, String, Option<String>, u64, u64, usize) + 'static,
) {
    let Some(editor) = window.editor() else {
        return;
    };
    let Some(asked) = definition_choice(window, &editor) else {
        window.say_briefly("No name at the caret");
        return;
    };
    let found: Found6 = Rc::new(found);
    let name = asked.name.clone();
    let asked = Rc::new(RefCell::new(Some(asked)));
    let fallback = Rc::clone(&asked);
    let this = window.clone();
    let by_index = {
        let found = Rc::clone(&found);
        move || {
            if let Some(asked) = fallback.borrow_mut().take() {
                peek_by_index(&this, asked, Rc::clone(&found));
            }
        }
    };
    let that = window.clone();
    let asking = ask_server(
        window,
        &editor,
        "lsp.definition",
        json!({}),
        Some(PATIENCE_MS),
        move |result| {
            let places = said::locations(&result);
            if let Some(first) = places.first() {
                found(
                    &that,
                    name,
                    Some(first.path.clone()),
                    first.span.line,
                    first.span.column,
                    places.len(),
                );
            }
        },
        by_index.clone(),
    );
    if !asking {
        by_index();
    }
}

type Found6 = Rc<dyn Fn(&Window, String, Option<String>, u64, u64, usize)>;

fn peek_by_index(window: &Window, asked: Asked, found: Found6) {
    let whole = |symbol: &FolderSymbol| {
        asked
            .root
            .as_ref()
            .filter(|_| !symbol.path.is_empty())
            .map(|root| root.join(&symbol.path).to_string_lossy().into_owned())
    };
    match &asked.choice {
        DefinitionChoice::None => {
            let again = move |window: &Window| {
                if let Some(editor) = window.editor()
                    && let Some(asked) = definition_choice(window, &editor)
                {
                    peek_by_index(window, asked, Rc::clone(&found));
                }
            };
            if !after_folder_is_read(window, &asked, again) {
                window.say_briefly(&format!("No definition of {}", asked.name));
            }
        }
        DefinitionChoice::Here => {
            window.say_briefly(&format!("{} is defined here", asked.name));
        }
        DefinitionChoice::Go(symbol) => {
            found(
                window,
                asked.name.clone(),
                whole(symbol),
                symbol.line,
                symbol.column,
                1,
            );
        }
        DefinitionChoice::Choose(symbols) => {
            if let Some(first) = symbols.first() {
                found(
                    window,
                    asked.name.clone(),
                    whole(first),
                    first.line,
                    first.column,
                    symbols.len(),
                );
            }
        }
    }
}
