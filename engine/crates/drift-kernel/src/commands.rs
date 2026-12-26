//! The built-in commands: documents, editing, and cursors.
//!
//! Each command is a name, a title for the palette, and a function from
//! JSON arguments to a JSON result. Arguments are parsed into a small
//! struct per command, so a wrong or missing argument is reported by name
//! instead of being guessed at.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use drift_buffer::file;
use drift_buffer::{Buffer, Deletion, Motion, Selection, Selections};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use drift_syntax::{Languages, Packs};

use crate::document::{Document, FileState, Load};
use crate::{CommandError, CommandSpec, Engine};

/// A file of this many bytes or more is opened behind its window:
/// `doc.open` answers with its first lines and the rest is read on a
/// thread of its own (see `doc.loading`). Anything smaller is read
/// before `doc.open` answers, which takes less than a frame or two.
pub const LOAD_BEHIND_BYTES: u64 = 32 * 1024 * 1024;

/// How much of a file that is opened behind its window is read for its
/// first lines: more than any window shows at once.
const FIRST_LINES_BYTES: usize = 256 * 1024;

pub(crate) fn parse<T: DeserializeOwned>(args: Value) -> Result<T, CommandError> {
    // A command that takes no arguments may be sent none at all.
    let args = if args.is_null() { json!({}) } else { args };
    serde_json::from_value(args)
        .map_err(|error| CommandError::new("bad_arguments", error.to_string()))
}

pub(crate) fn io_error(error: &std::io::Error) -> CommandError {
    CommandError::new("io", error.to_string())
}

/// Which document a command is for, and through which of its views.
///
/// `view` names a view. `doc` alone means that document's first view,
/// which is all a caller that never splits needs. Given both, the view
/// must be one of the document's.
#[derive(Deserialize)]
pub(crate) struct Target {
    pub(crate) doc: Option<u64>,
    pub(crate) view: Option<u64>,
}

#[derive(Deserialize)]
struct NoArgs {}

#[derive(Deserialize)]
struct DocArgs {
    #[serde(flatten)]
    target: Target,
}

#[derive(Deserialize)]
struct SaveArgs {
    #[serde(flatten)]
    target: Target,
    path: Option<String>,
}

#[derive(Deserialize)]
struct TextArgs {
    #[serde(flatten)]
    target: Target,
    text: String,
}

#[derive(Deserialize)]
struct RangeArgs {
    #[serde(flatten)]
    target: Target,
    start: u64,
    end: u64,
}

#[derive(Deserialize)]
struct ReplaceArgs {
    #[serde(flatten)]
    target: Target,
    start: u64,
    end: u64,
    text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum DeletionArg {
    Backward,
    Forward,
    WordBackward,
    WordForward,
    ToLineStart,
    ToLineEnd,
}

#[derive(Deserialize)]
struct DeleteArgs {
    #[serde(flatten)]
    target: Target,
    what: DeletionArg,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum MotionArg {
    Left,
    Right,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    Up,
    Down,
    PageUp,
    PageDown,
    DocumentStart,
    DocumentEnd,
}

#[derive(Deserialize)]
struct MoveArgs {
    #[serde(flatten)]
    target: Target,
    motion: MotionArg,
    #[serde(default)]
    extend: bool,
    /// For `page_up` and `page_down`: how many lines a page is.
    #[serde(default = "default_page")]
    lines: usize,
}

fn default_page() -> usize {
    20
}

#[derive(Deserialize)]
struct PositionArgs {
    #[serde(flatten)]
    target: Target,
    line: u64,
    column: u64,
    #[serde(default)]
    extend: bool,
}

#[derive(Deserialize)]
struct PlaceArg {
    line: u64,
    column: u64,
}

/// A cursor as `cursor.list` writes one.
#[derive(Deserialize)]
struct CursorArg {
    anchor: PlaceArg,
    head: PlaceArg,
}

#[derive(Deserialize)]
struct CursorsArgs {
    #[serde(flatten)]
    target: Target,
    cursors: Vec<CursorArg>,
    /// Which of `cursors` the view follows.
    #[serde(default)]
    primary: usize,
}

#[derive(Deserialize)]
struct DirectionArgs {
    #[serde(flatten)]
    target: Target,
    direction: i64,
}

/// Runs `action` on the cursors of the view `target` names and answers
/// with what changed.
fn edit(
    engine: &mut Engine,
    target: &Target,
    action: impl FnOnce(&mut Buffer),
) -> Result<Value, CommandError> {
    with_document(engine, target, |document| action(&mut document.buffer))
}

/// Runs `action` on a document, with its buffer set to act on the view
/// `target` names, and answers with what changed.
fn with_document(
    engine: &mut Engine,
    target: &Target,
    action: impl FnOnce(&mut Document),
) -> Result<Value, CommandError> {
    let (document, view) = engine.target(target)?;
    document.buffer.set_current_view(view);
    let before = document.buffer.revision();
    action(document);
    Ok(document.change(view, document.buffer.revision() != before))
}

// MARK: Documents

#[derive(Deserialize)]
struct NewArgs {
    /// Text for the document to start with.
    text: Option<String>,
    /// The name of a file the text is to be taken as the text of, for
    /// its language: a path or just a name. The document still has no
    /// file.
    like: Option<String>,
}

/// A new document with no file. Given `text`, it starts with that text,
/// which counts as unsaved and is not a change that undo takes back:
/// how a document that never had a file comes back from a session.
/// Given `like`, it is in the language a file of that name would be:
/// how a preview shows a file whose text it was handed, without the
/// engine reading anything.
fn doc_new(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let NewArgs { text, like } = parse(args)?;
    let (id, view) = (engine.next_id(), engine.next_id());
    let mut document = Document::untitled(id, view);
    document.like = like.map(PathBuf::from);
    if let Some(text) = text.filter(|text| !text.is_empty()) {
        document.buffer = Buffer::from_text(&text);
        document.buffer.mark_unsaved();
    }
    document.detect_language(engine.languages.get_mut());
    let info = document.info(0);
    engine.insert(document);
    Ok(info)
}

#[derive(Deserialize)]
struct OpenArgs {
    path: String,
    /// The size in bytes from which the file is opened behind its
    /// window, in place of [`LOAD_BEHIND_BYTES`].
    behind_from: Option<u64>,
}

/// Opens a file, or answers with the document that already has it
/// open.
///
/// A file of [`LOAD_BEHIND_BYTES`] or more (or of `behind_from`, when
/// that is given) is opened behind its window: the document starts
/// with the file's first lines, cannot be changed or saved, and says
/// so in its `loading`, while the rest is read on a thread of its own.
/// `doc.loading` says how far that has got and takes the whole text in
/// once it is there. Size is the only thing that decides: a caller
/// does not say which way it wants.
pub(crate) fn doc_open(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let OpenArgs { path, behind_from } = parse(args)?;
    let path = drift_buffer::file::real_path(&path).map_err(|error| io_error(&error))?;
    if let Some(open) = engine
        .documents
        .values()
        .find(|document| document.path() == Some(path.as_path()))
    {
        return Ok(open.info(0));
    }
    let size = fs::metadata(&path).map_or(0, |metadata| metadata.len());
    let behind = size >= behind_from.unwrap_or(LOAD_BEHIND_BYTES) && size > 0;
    let (text, format, is_binary, stamp, load) = if behind {
        // The first lines before the thread is started, so that a file
        // that cannot be read at all fails here, as a small one does.
        // What the file is written in is not known until it is all
        // read: until then it is said to be what most files are.
        let first = file::peek(&path, FIRST_LINES_BYTES).map_err(|error| io_error(&error))?;
        let stamp = file::stamp(&path).map_err(|error| io_error(&error))?;
        let format = file::FileFormat {
            encoding: file::Encoding::Utf8,
            line_ending: file::LineEnding::Lf,
        };
        (
            drift_rope::Rope::from(first.as_str()),
            format,
            first.contains('\0'),
            stamp,
            Some(Load::Running(file::Loading::start(&path))),
        )
    } else {
        let loaded = file::load(&path).map_err(|error| io_error(&error))?;
        (
            loaded.text,
            loaded.format,
            loaded.is_binary,
            loaded.stamp,
            None,
        )
    };
    let (id, view) = (engine.next_id(), engine.next_id());
    let mut buffer = Buffer::from_rope(text);
    buffer.set_read_only(load.is_some());
    let mut document = Document {
        id,
        buffer,
        views: vec![view],
        file: Some(FileState { path, stamp }),
        like: None,
        format,
        is_binary,
        load,
        language: None,
        language_chosen: false,
        grown: None,
        syntax: RefCell::new(None),
        brackets: RefCell::new(HashMap::new()),
        generation: 0,
        problems: Vec::new(),
        token_roles: Vec::new(),
        arch: Vec::new(),
        tracked: None,
        marks: Vec::new(),
        places: Vec::new(),
        marks_revision: 0,
        marks_lines: Vec::new(),
        marks_seen_at: None,
    };
    document.detect_language(engine.languages.get_mut());
    let info = document.info(0);
    engine.insert(document);
    Ok(info)
}

fn doc_close(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    let id = engine.target(&target)?.0.id;
    engine.remove(id);
    Ok(Value::Null)
}

fn doc_info(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    let (document, view) = engine.target(&target)?;
    Ok(document.info(view))
}

fn doc_save(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let SaveArgs { target, path } = parse(args)?;
    let (document, _) = engine.target(&target)?;
    // What it holds is only the file's first lines: written out, they
    // would take the place of the whole file.
    still_loading(document, "saved")?;
    // An explicit destination comes from Save As, whose panel confirms
    // overwrites. Never let an ordinary Save silently make that choice.
    if path.is_none()
        && let Some(open) = &document.file
        && file::before_save(&open.path, &open.stamp) == file::DiskState::Changed
    {
        return Err(CommandError::new(
            "disk_changed",
            "The file changed on disk. Reload it or use Save As to choose what to overwrite.",
        ));
    }
    let id = document.id;
    // A file is held by one document at most: saved as a file another
    // open document has, this one would take it from under that one,
    // whose unsaved work would then belong to no file, and opening the
    // file again could find either. Asked by its real path before
    // anything is written, so that another name for the file is the
    // file, and a file gone from disk is still the one its document
    // will write.
    if let Some(path) = path.as_deref() {
        let real = real_path(Path::new(path));
        if engine
            .documents
            .values()
            .any(|other| other.id != id && other.path() == Some(real.as_path()))
        {
            let name = real.file_name().map_or_else(
                || real.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            );
            return Err(CommandError::new(
                "open_elsewhere",
                format!(
                    "{name} is open as another document: save or close that one first, or save this one under another name"
                ),
            ));
        }
    }
    let (document, view) = engine.target(&target)?;
    let before = document.path().map(Path::to_path_buf);
    let file = match (path, document.path()) {
        (Some(path), _) => PathBuf::from(path),
        (None, Some(path)) => path.to_path_buf(),
        (None, None) => {
            return Err(CommandError::new(
                "no_path",
                "this document has never been saved; give a path",
            ));
        }
    };
    let saved = file::save(&file, document.buffer.text(), document.format)
        .map_err(|error| io_error(&error))?;
    // Canonical now that the file exists, so opening it again finds this
    // document.
    let path = drift_buffer::file::real_path(&file).unwrap_or(file);
    document.file = Some(FileState {
        path,
        stamp: saved.stamp,
    });
    document.format = saved.format;
    document.buffer.mark_saved();
    // Its name may have changed, and with it what it is.
    let info = engine.with_languages(id, |document, languages| {
        document.detect_language(languages);
        document.info(view)
    })?;
    // Whoever was shown it is told it was saved, or that it is now
    // another file.
    engine.lsp_saved(id, before.as_deref());
    Ok(info)
}

/// The real path of a file, as documents know their files by: the file
/// itself canonical when it is there, else its folder canonical and its
/// name after it, else the path as it is.
fn real_path(path: &Path) -> PathBuf {
    drift_buffer::file::real_path(path).unwrap_or_else(|_| {
        match (
            path.parent()
                .and_then(|folder| drift_buffer::file::real_path(folder).ok()),
            path.file_name(),
        ) {
            (Some(folder), Some(name)) => folder.join(name),
            _ => path.to_path_buf(),
        }
    })
}

#[derive(Deserialize)]
struct MovedArgs {
    from: String,
    to: String,
}

/// A file or a folder was moved, from `from` to `to`, by whoever says
/// so: every document that was open on it, or on something in it, is
/// now open on where that went. Nothing is read or written; what was
/// typed and not saved is still there, and still not saved. Answers
/// with the documents that followed.
fn doc_moved(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let MovedArgs { from, to } = parse(args)?;
    // Documents are known by their files' real paths. What moved is no
    // longer at `from` to be asked, so its folder is.
    let (from, to) = (real_path(Path::new(&from)), real_path(Path::new(&to)));
    let mut followed: Vec<(u64, PathBuf)> = Vec::new();
    for document in engine.documents.values_mut() {
        let Some(file) = document.file.as_mut() else {
            continue;
        };
        // The file itself, or one in the folder: `strip_prefix` goes
        // by whole names, so `src` is not the start of `srcs`.
        let Ok(rest) = file.path.strip_prefix(&from) else {
            continue;
        };
        let before = file.path.clone();
        file.path = if rest.as_os_str().is_empty() {
            to.clone()
        } else {
            to.join(rest)
        };
        // What git's index had of the old path says nothing of this
        // one until the shell asks again.
        document.tracked = None;
        followed.push((document.id, before));
    }
    followed.sort_unstable_by_key(|(id, _)| *id);
    for (id, before) in &followed {
        // Its name may have changed, and with it what it is.
        engine.with_languages(*id, |document, languages| {
            document.detect_language(languages);
        })?;
        // Another name is another document, to a server.
        engine.lsp_saved(*id, Some(before));
    }
    let documents: Vec<u64> = followed.into_iter().map(|(id, _)| id).collect();
    Ok(json!({"documents": documents}))
}

fn doc_reload(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    let (document, view) = engine.target(&target)?;
    reload(document)?;
    Ok(document.info(view))
}

/// Reads a document's file again, in place of the text it has.
pub(crate) fn reload(document: &mut Document) -> Result<(), CommandError> {
    let Some(path) = document.path().map(PathBuf::from) else {
        return Err(CommandError::new("no_path", "this document is not a file"));
    };
    if matches!(document.load, Some(Load::Running(_))) {
        return still_loading(document, "read again");
    }
    let loaded = file::load(&path).map_err(|error| io_error(&error))?;
    take_in(document, loaded, path);
    Ok(())
}

/// Refuses, as `loading`, to do to a document what cannot be done
/// while it holds only its file's first lines.
pub(crate) fn still_loading(document: &Document, done: &str) -> Result<(), CommandError> {
    match &document.load {
        None => Ok(()),
        Some(Load::Running(_)) => Err(CommandError::new(
            "loading",
            format!("the file is still being read and cannot be {done} until it has been"),
        )),
        Some(Load::Failed(why)) => Err(CommandError::new(
            "loading",
            format!("only the start of the file was read ({why}) and it cannot be {done}"),
        )),
    }
}

/// Puts what was read of the file at `path` in place of the text a
/// document has.
fn take_in(document: &mut Document, loaded: file::Loaded, path: PathBuf) {
    document.load = None;
    let marks = document.marks_before_reload();
    let folds = document.folds_before_reload();
    // Every view keeps its caret near where it was.
    let carets: Vec<usize> = (0..document.buffer.view_count())
        .map(|view| document.selections(view).primary().head)
        .collect();
    let mut buffer = Buffer::from_rope(loaded.text);
    for (view, &caret) in carets.iter().enumerate() {
        if view > 0 {
            buffer.add_view(0);
        }
        buffer.set_current_view(view);
        buffer.set_selections(Selections::caret(caret));
    }
    document.buffer = buffer;
    // This is other text, not the old text edited: a language server
    // is shown it whole, and what one found wrong with the old text
    // says nothing of this.
    document.generation += 1;
    document.problems.clear();
    document.token_roles.clear();
    // Marks are someone's, not the file's: each stays on its text if
    // that is still there.
    document.marks_after_reload(marks);
    if let Some(syntax) = document.syntax.get_mut() {
        syntax.restart(&mut document.buffer);
    }
    // What was folded stays folded, where the line it was folded
    // under is still there.
    document.folds_after_reload(folds);
    document.file = Some(FileState {
        path,
        stamp: loaded.stamp,
    });
    document.format = loaded.format;
    document.is_binary = loaded.is_binary;
}

/// How the reading of a document's file is getting on, for a file that
/// was opened behind its window (see `doc.open`), and the one place
/// the whole text is taken in: so the text changes under the shell
/// only when the shell has asked, and is told.
///
/// Answers `loading` (whether it is still being read), `read` and
/// `total` in bytes, `done` (true the once, when this call took the
/// whole text in: every view's cursors are where they were, the text
/// is no longer read-only, and what was known of the old text's lines
/// is out of date), `failed` (why the file could not be read, after
/// which the document keeps its first lines, read-only, until
/// `doc.reload`), and `info`, the document as `doc.info` gives it. A
/// document that was never loading answers that it is not.
fn doc_loading(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    let (document, view) = engine.target(&target)?;
    let (mut read, mut total, mut done) = (None, None, false);
    if let Some(Load::Running(mut load)) = document
        .load
        .take_if(|load| matches!(load, Load::Running(_)))
    {
        (read, total) = (Some(load.read()), load.total());
        match load.try_finish() {
            None => document.load = Some(Load::Running(load)),
            Some(Ok(loaded)) => {
                // Read after it ended: everything it counted.
                read = Some(load.read());
                if let Some(path) = document.path().map(PathBuf::from) {
                    take_in(document, loaded, path);
                    done = true;
                }
            }
            Some(Err(error)) => document.load = Some(Load::Failed(error.to_string())),
        }
    }
    let failed = match &document.load {
        Some(Load::Failed(why)) => json!(why),
        _ => Value::Null,
    };
    Ok(json!({
        "loading": matches!(document.load, Some(Load::Running(_))),
        "read": read,
        "total": total,
        "done": done,
        "failed": failed,
        "info": document.info(view),
    }))
}

fn doc_line_range(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    #[derive(Deserialize)]
    struct Query {
        #[serde(flatten)]
        target: Target,
        index: Option<u64>,
        line: Option<usize>,
    }
    let query: Query = parse(args)?;
    let (document, _) = engine.target(&query.target)?;
    let text = document.buffer.text();
    let line = query.index.map_or_else(
        || query.line.unwrap_or(0).min(text.len_lines() - 1),
        |offset| text.byte_to_line(document.offset_at_utf16(offset)),
    );
    let start = text.line_range(line).start;
    let end = if line + 1 < text.len_lines() {
        text.line_range(line + 1).start
    } else {
        text.len_bytes()
    };
    Ok(json!({"line": line, "start": text.byte_to_utf16(start), "end": text.byte_to_utf16(end)}))
}

fn doc_text(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let RangeArgs { target, start, end } = parse(args)?;
    let (document, _) = engine.target(&target)?;
    let (start, end) = (
        document.offset_at_utf16(start),
        document.offset_at_utf16(end),
    );
    Ok(Value::String(
        document
            .buffer
            .text()
            .slice_to_string(start..end.max(start)),
    ))
}

fn doc_selected_text(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    let (document, view) = engine.target(&target)?;
    let text = document.buffer.text();
    let selected: Vec<String> = document
        .selections(view)
        .items()
        .iter()
        .map(|item| text.slice_to_string(item.range()))
        .collect();
    Ok(json!(selected))
}

// MARK: Views

#[derive(Deserialize)]
struct ViewArgs {
    view: u64,
}

/// Another view of a document, with its cursors where those of the view
/// it was opened from are: what a split shows at first.
fn view_open(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    let id = engine.next_id();
    let (document, from) = engine.target(&target)?;
    let Some(view) = document.buffer.add_view(from) else {
        return Err(CommandError::new(
            "no_such_view",
            "the view to open from is gone",
        ));
    };
    document.views.push(id);
    let (doc, opened) = (document.id, document.change(view, false));
    engine.views.insert(id, doc);
    Ok(opened)
}

/// Closes one view of a document that has others. The document's last
/// view goes when the document is closed.
fn view_close(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ViewArgs { view } = parse(args)?;
    let target = Target {
        doc: None,
        view: Some(view),
    };
    let (document, index) = engine.target(&target)?;
    if !document.buffer.remove_view(index) {
        return Err(CommandError::new(
            "last_view",
            "this is the document's only view; close the document instead",
        ));
    }
    document.views.remove(index);
    engine.views.remove(&view);
    Ok(Value::Null)
}

fn view_state(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    let (document, view) = engine.target(&target)?;
    Ok(document.change(view, false))
}

// MARK: Editing

fn edit_insert(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let TextArgs { target, text } = parse(args)?;
    edit(engine, &target, |buffer| buffer.insert(&text))
}

fn edit_paste(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let TextArgs { target, text } = parse(args)?;
    edit(engine, &target, |buffer| buffer.paste(&text))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum DirectionArg {
    Backward,
    Forward,
}

#[derive(Deserialize)]
struct DeleteToArgs {
    #[serde(flatten)]
    target: Target,
    /// Where each cursor's deletion stops, in the order of `cursor.list`.
    to: Vec<PlaceArg>,
    /// Which way a caret already at its place deletes a character.
    direction: DirectionArg,
}

/// Deletes from each caret to the place named for it. The shell names
/// the places it alone can measure: the start or end of a row of a
/// wrapped line. Otherwise it is `edit.delete`: a cursor with a
/// selection deletes that, a caret already at its place deletes one
/// character in `direction`, and it is one step to undo.
fn edit_delete_to(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DeleteToArgs {
        target,
        to,
        direction,
    } = parse(args)?;
    let (document, view) = engine.target(&target)?;
    let cursors = document.selections(view).len();
    if to.len() != cursors {
        return Err(CommandError::new(
            "bad_arguments",
            format!(
                "to: {} places for {cursors} cursors; each cursor needs one",
                to.len()
            ),
        ));
    }
    with_document(engine, &target, |document| {
        let places: Vec<usize> = to
            .iter()
            .map(|place| document.offset_at(place.line, place.column))
            .collect();
        document
            .buffer
            .delete_to(&places, matches!(direction, DirectionArg::Backward));
    })
}

/// Return: a new line under the one it left, a level further in after
/// a bracket or whatever the document's language says opens a block,
/// unless that is in a comment or a string.
fn edit_newline(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    with_language(engine, &target, |document, languages| {
        let after = document
            .language
            .as_ref()
            .and_then(|(name, _)| languages.packs().pack(name))
            .map(|pack| pack.indent.after.clone())
            .unwrap_or_default();
        // The text as it is before the new line goes in: a copy of the
        // rope is a pointer.
        let text = document.buffer.text().clone();
        let languages = RefCell::new(languages);
        let syntax = document.syntax.get_mut().as_ref();
        document.buffer.newline_in(&after, |offset| match syntax {
            Some(syntax) => syntax.is_code(&text, offset, &mut languages.borrow_mut()),
            None => crate::document::is_code_in_any_text(&text, offset),
        });
    })
}

/// Runs `action` on the document a command is for, with the languages
/// at hand, and answers with what changed.
fn with_language(
    engine: &mut Engine,
    target: &Target,
    action: impl FnOnce(&mut Document, &mut Languages),
) -> Result<Value, CommandError> {
    let (document, view) = engine.target(target)?;
    let id = document.id;
    engine.with_languages(id, |document, languages| {
        document.buffer.set_current_view(view);
        let before = document.buffer.revision();
        action(document, languages);
        document.change(view, document.buffer.revision() != before)
    })
}

/// What an Expand or Shrink Selection left: `changed` says whether the
/// selections are other than they were, since the text never is.
fn reselect(
    engine: &mut Engine,
    args: Value,
    action: impl FnOnce(&mut Document, usize),
) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    let (document, view) = engine.target(&target)?;
    document.buffer.set_current_view(view);
    let before = document.selections(view).clone();
    action(document, view);
    let changed = *document.selections(view) != before;
    Ok(document.change(view, changed))
}

fn selection_expand(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    reselect(engine, args, Document::expand_selection)
}

fn selection_shrink(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    reselect(engine, args, Document::shrink_selection)
}

/// Comments out the lines the cursors are on, or brings them back, in
/// the way the document's language writes a comment. Text in no
/// language has no comment to toggle.
fn edit_toggle_comment(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    with_language(engine, &target, |document, languages| {
        let comment = document
            .language
            .as_ref()
            .and_then(|(name, _)| languages.packs().pack(name))
            .map(|pack| pack.comment.clone())
            .unwrap_or_default();
        document.buffer.toggle_comment(
            comment.line.as_deref(),
            comment
                .block
                .as_ref()
                .map(|(open, close)| (open.as_str(), close.as_str())),
        );
    })
}

fn edit_delete(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DeleteArgs { target, what } = parse(args)?;
    let deletion = match what {
        DeletionArg::Backward => Deletion::Backward,
        DeletionArg::Forward => Deletion::Forward,
        DeletionArg::WordBackward => Deletion::WordBackward,
        DeletionArg::WordForward => Deletion::WordForward,
        DeletionArg::ToLineStart => Deletion::ToLineStart,
        DeletionArg::ToLineEnd => Deletion::ToLineEnd,
    };
    edit(engine, &target, |buffer| buffer.delete(deletion))
}

fn edit_indent(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    edit(engine, &target, Buffer::indent)
}

fn edit_outdent(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    edit(engine, &target, Buffer::outdent)
}

fn edit_undo(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    edit(engine, &target, |buffer| {
        buffer.undo();
    })
}

fn edit_redo(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    edit(engine, &target, |buffer| {
        buffer.redo();
    })
}

fn edit_replace(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ReplaceArgs {
        target,
        start,
        end,
        text,
    } = parse(args)?;
    with_document(engine, &target, |document| {
        let (start, end) = (
            document.offset_at_utf16(start),
            document.offset_at_utf16(end),
        );
        document.buffer.replace(start..end.max(start), &text);
    })
}

#[derive(Deserialize)]
struct Capture {
    #[serde(default)]
    disk: bool,
    #[serde(default)]
    restoring: bool,
    paths: Vec<PathBuf>,
}

#[derive(Deserialize)]
struct Reviewed {
    snapshot: Vec<BufferVersion>,
    edits: Vec<Replacement>,
}

#[derive(Deserialize)]
struct BufferVersion {
    path: PathBuf,
    binding: Value,
}

#[derive(Deserialize)]
struct Replacement {
    path: PathBuf,
    before: String,
    after: String,
}

fn stale() -> CommandError {
    CommandError::new(
        "stale_edit",
        "Open clean, distinct UTF-8 files and review again.",
    )
}

fn identify(engine: &Engine, path: &Path) -> Result<(u64, Value), CommandError> {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt as _;
    let meta = fs::symlink_metadata(path).map_err(|_| stale())?;
    if !meta.is_file()
        || meta.len() > 65536
        || drift_buffer::file::real_path(path).map_err(|_| stale())? != path
    {
        return Err(CommandError::new(
            "stale_edit",
            "A file is linked, too large or its path is not canonical.",
        ));
    }
    #[cfg(windows)]
    if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0
        || drift_buffer::win_file::identity(path)
            .map_err(|_| stale())?
            .2
            != 1
    {
        return Err(stale());
    }
    #[cfg(unix)]
    if meta.nlink() != 1 {
        return Err(CommandError::new(
            "stale_edit",
            "Hard links cannot be edited.",
        ));
    }
    let mut matches = engine
        .documents
        .iter()
        .filter(|(_, d)| d.path() == Some(path));
    let (&id, doc) = matches.next().ok_or_else(|| {
        CommandError::new("stale_edit", "Open each file before requesting changes.")
    })?;
    let info = doc.info(0);
    if matches.next().is_some()
        || info["disk"] != "unchanged"
        || info["dirty"] != false
        || info["binary"] != false
        || info["encoding"] != "utf8"
        || !info["load_failed"].is_null()
        || !info["loading"].is_null()
    {
        return Err(CommandError::new(
            "stale_edit",
            "Save or set aside pending edits and open clean UTF-8 files.",
        ));
    }
    Ok((id, json!([id, info["revision"]])))
}

fn edit_snapshot(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let Capture {
        paths,
        disk,
        restoring,
    } = parse(args)?;
    if disk {
        if !(1..=16).contains(&paths.len()) || paths.iter().any(|p| !p.is_absolute()) {
            return Err(stale());
        }
        for doc in engine.documents.values() {
            if let Some(path) = doc.path()
                && paths.iter().any(|p| {
                    p == path
                        || drift_buffer::file::real_path(p)
                            .ok()
                            .is_some_and(|c| Some(c) == drift_buffer::file::real_path(path).ok())
                })
            {
                // Undo can recreate a path removed by Agent. The helper
                // validates the exact absent image against the checkpoint.
                if restoring
                    && doc.info(0)["dirty"] == false
                    && path
                        .symlink_metadata()
                        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                {
                    continue;
                }
                identify(engine, path)?;
            }
        }
        return Ok(json!([]));
    }
    if !(1..=8).contains(&paths.len()) {
        return Err(CommandError::new(
            "stale_edit",
            "Select one to eight open files.",
        ));
    }
    let mut snapshot = HashMap::new();
    for path in paths {
        let (_, binding) = identify(engine, &path)?;
        if snapshot.insert(path, binding).is_some() {
            return Err(CommandError::new(
                "stale_edit",
                "Duplicate paths are not allowed.",
            ));
        }
    }
    Ok(json!(
        snapshot
            .into_iter()
            .map(|(path, binding)| json!({"path":path,"binding":binding}))
            .collect::<Vec<_>>()
    ))
}

// Preflight the entire batch while holding exclusive access to the engine.
// The commit phase has no disk writes, fallible dispatch or callbacks.
fn edit_reviewed(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let Reviewed { snapshot, edits } = parse(args)?;
    if !(1..=8).contains(&edits.len()) {
        return Err(CommandError::new("stale_edit", "No edits to apply."));
    }
    let mut ready = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for item in edits {
        let (id, binding) = identify(engine, &item.path)?;
        let disk = fs::read_to_string(&item.path).map_err(|_| stale())?;
        #[cfg(windows)]
        let disk = drift_buffer::win_file::checkout_text(&disk);
        if !seen.insert(id)
            || !snapshot
                .iter()
                .any(|entry| entry.path == item.path && entry.binding == binding)
            || item.before.len() > 65536
            || item.after.len() > 65536
            || item.after.contains(['\0', '\r'])
            || item.before == item.after
            || disk != item.before
            || engine.documents[&id].buffer.text().to_string() != item.before
        {
            return Err(CommandError::new(
                "stale_edit",
                "Contents or revisions changed. Preview again.",
            ));
        }
        ready.push((id, item));
    }
    let mut changed = Vec::new();
    for (id, item) in ready {
        let doc = engine.documents.get_mut(&id).expect("preflighted document");
        doc.buffer.set_current_view(0);
        doc.buffer.replace(0..item.before.len(), &item.after);
        doc.change(0, true);
        changed.push(item.path);
    }
    Ok(json!(changed))
}

fn edit_begin_group(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    edit(engine, &target, Buffer::begin_undo_group)
}

fn edit_end_group(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    edit(engine, &target, Buffer::end_undo_group)
}

// MARK: Cursors

fn cursor_move(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let MoveArgs {
        target,
        motion,
        extend,
        lines,
    } = parse(args)?;
    let motion = match motion {
        MotionArg::Left => Motion::Left,
        MotionArg::Right => Motion::Right,
        MotionArg::WordLeft => Motion::WordLeft,
        MotionArg::WordRight => Motion::WordRight,
        MotionArg::LineStart => Motion::LineStart,
        MotionArg::LineEnd => Motion::LineEnd,
        MotionArg::Up => Motion::Up,
        MotionArg::Down => Motion::Down,
        MotionArg::PageUp => Motion::PageUp(lines),
        MotionArg::PageDown => Motion::PageDown(lines),
        MotionArg::DocumentStart => Motion::DocumentStart,
        MotionArg::DocumentEnd => Motion::DocumentEnd,
    };
    edit(engine, &target, |buffer| {
        buffer.move_cursors(motion, extend)
    })
}

fn cursor_set(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let PositionArgs {
        target,
        line,
        column,
        extend,
    } = parse(args)?;
    with_document(engine, &target, |document| {
        let offset = document.offset_at(line, column);
        document.buffer.set_cursor(offset, extend);
    })
}

fn cursor_set_range(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let RangeArgs { target, start, end } = parse(args)?;
    with_document(engine, &target, |document| {
        let (start, end) = (
            document.offset_at_utf16(start),
            document.offset_at_utf16(end),
        );
        document
            .buffer
            .set_selections(Selections::single(Selection::new(start, end)));
    })
}

fn cursor_add(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let PositionArgs {
        target,
        line,
        column,
        ..
    } = parse(args)?;
    with_document(engine, &target, |document| {
        let offset = document.offset_at(line, column);
        document.buffer.add_cursor(offset);
    })
}

fn cursor_add_vertically(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DirectionArgs { target, direction } = parse(args)?;
    edit(engine, &target, |buffer| {
        buffer.add_cursor_vertically(direction.signum() as isize)
    })
}

fn cursor_select_all(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    edit(engine, &target, Buffer::select_all)
}

fn cursor_select_word(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let PositionArgs {
        target,
        line,
        column,
        ..
    } = parse(args)?;
    with_document(engine, &target, |document| {
        let offset = document.offset_at(line, column);
        document.buffer.select_word_at(offset);
    })
}

fn cursor_select_line(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let PositionArgs {
        target,
        line,
        column,
        ..
    } = parse(args)?;
    with_document(engine, &target, |document| {
        let offset = document.offset_at(line, column);
        document.buffer.select_line_at(offset);
    })
}

/// Every cursor of a view, in the order of the text: where each is
/// anchored, where its caret is, and which one the view follows.
///
/// With `cursor.set_all` this is how the shell moves cursors by what
/// only it can measure, such as a row of a wrapped line.
fn cursor_list(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    let (document, view) = engine.target(&target)?;
    let selections = document.selections(view);
    let cursors: Vec<Value> = selections
        .items()
        .iter()
        .map(|item| {
            json!({
                "anchor": document.position(item.anchor),
                "head": document.position(item.head),
            })
        })
        .collect();
    Ok(json!({"primary": selections.primary_index(), "cursors": cursors}))
}

/// Puts every cursor of a view where the caller says, in place of the
/// cursors it had. They may come in any order; ones that overlap become
/// one, as everywhere else.
fn cursor_set_all(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let CursorsArgs {
        target,
        cursors,
        primary,
    } = parse(args)?;
    if cursors.is_empty() {
        return Err(CommandError::new(
            "bad_arguments",
            "cursors: a view has at least one",
        ));
    }
    if primary >= cursors.len() {
        return Err(CommandError::new(
            "bad_arguments",
            format!(
                "primary: {primary} is not one of the {} cursors",
                cursors.len()
            ),
        ));
    }
    with_document(engine, &target, |document| {
        let items = cursors
            .iter()
            .map(|cursor| {
                Selection::new(
                    document.offset_at(cursor.anchor.line, cursor.anchor.column),
                    document.offset_at(cursor.head.line, cursor.head.column),
                )
            })
            .collect();
        document
            .buffer
            .set_selections(Selections::new(items, primary));
    })
}

/// Go to Matching Bracket: each cursor that is by a bracket goes to
/// just before that bracket's partner, and lets go of what it had
/// selected. The bracket after a caret is the one, or else the one
/// before it. A cursor by no bracket, or by one with no partner, stays.
fn cursor_matching_bracket(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    with_document(engine, &target, |document| {
        let moved = document.buffer.selections().clone().map(|item| {
            match document.brackets_by(item.head) {
                Some((_, partner)) => Selection::new(partner, partner),
                None => item,
            }
        });
        document.buffer.set_selections(moved);
    })
}

fn cursor_keep_primary(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    edit(engine, &target, Buffer::keep_primary_selection)
}

fn cursor_select_next_occurrence(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    edit(engine, &target, Buffer::select_next_occurrence)
}

// MARK: The registry

fn commands_list(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    parse::<NoArgs>(args)?;
    Ok(Value::Array(
        engine
            .commands()
            .map(|command| json!({"name": command.name, "title": command.title}))
            .collect(),
    ))
}

/// Every built-in command. A feature adds its own the same way.
#[derive(Deserialize)]
struct ConfigureArgs {
    packs: String,
    grammars: String,
}

#[derive(Deserialize)]
struct LanguageArgs {
    #[serde(flatten)]
    target: Target,
    language: Option<String>,
}

/// Tells the engine where the language packs and their built grammars
/// are. Documents already open get their languages.
fn syntax_configure(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ConfigureArgs { packs, grammars } = parse(args)?;
    let (packs, problems) = Packs::load(Path::new(&packs), Path::new(&grammars));
    let names: Vec<String> = packs
        .names()
        .iter()
        .map(|name| (*name).to_string())
        .collect();
    *engine.languages.get_mut() = Languages::new(packs);
    let languages = engine.languages.get_mut();
    for document in engine.documents.values_mut() {
        if document.language_chosen {
            let chosen = document.language.take().map(|(name, _)| name);
            document.set_language(chosen.as_deref(), languages);
        } else {
            document.set_language(None, languages);
            document.detect_language(languages);
        }
    }
    Ok(json!({"packs": names, "problems": problems}))
}

fn syntax_roles(_engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let NoArgs {} = parse(args)?;
    Ok(json!({"roles": crate::roles()}))
}

fn syntax_languages(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let NoArgs {} = parse(args)?;
    let languages = engine.languages.get_mut();
    let listed: Vec<Value> = languages
        .packs()
        .offered()
        .iter()
        .map(|pack| json!({"name": pack.name, "title": pack.title, "names": pack.names()}))
        .collect();
    Ok(json!({"languages": listed}))
}

/// What went wrong loading languages since this was last asked, for
/// the shell to report.
fn syntax_problems(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let NoArgs {} = parse(args)?;
    Ok(json!({"problems": engine.languages.get_mut().take_problems()}))
}

/// Does not answer until the document's tree is the tree of its text.
/// For tests and measurements; a window just asks for its viewport
/// again while the viewport says more is coming.
fn syntax_wait(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    let (document, _) = engine.target(&target)?;
    let pending = match document.syntax.get_mut() {
        Some(syntax) => {
            syntax.follow(&mut document.buffer);
            syntax.catch_up(document.buffer.text(), true);
            syntax.pending()
        }
        None => false,
    };
    Ok(json!({"pending": pending}))
}

/// What a document defines, in the order of its text: each thing's
/// name, its kind in its language pack's word for it, where its name
/// starts, where all of it starts and ends, and how many of the things
/// before it it is inside. Nothing for a document in no language, or in
/// one whose pack names nothing. And whether a parse is still owed, so
/// that what it defines may change without the text changing: asked
/// again once it is done, the outline is of the text as it is.
fn syntax_outline(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { target } = parse(args)?;
    let (document, _) = engine.target(&target)?;
    let (symbols, pending) = match document.syntax.get_mut() {
        Some(syntax) => {
            syntax.follow(&mut document.buffer);
            (syntax.outline(document.buffer.text()), syntax.pending())
        }
        None => (Vec::new(), false),
    };
    let symbols: Vec<Value> = symbols
        .iter()
        .map(|symbol| {
            let mut listed = document.position(symbol.at);
            listed["name"] = json!(symbol.name);
            listed["kind"] = json!(symbol.kind);
            listed["depth"] = json!(symbol.depth);
            listed["start"] = document.position(symbol.start);
            listed["end"] = document.position(symbol.end);
            listed
        })
        .collect();
    Ok(json!({"symbols": symbols, "pending": pending}))
}

/// Puts a document in a language whatever its file is called, or with
/// no language named, back to what its file says.
fn doc_set_language(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let LanguageArgs { target, language } = parse(args)?;
    let (document, view) = engine.target(&target)?;
    let id = document.id;
    if let Some(name) = &language
        && engine.languages.get_mut().packs().pack(name).is_none()
    {
        return Err(CommandError::new(
            "no_such_language",
            format!("there is no language pack named {name:?}"),
        ));
    }
    engine.with_languages(id, |document, languages| {
        document.language_chosen = language.is_some();
        match &language {
            Some(name) => document.set_language(Some(name), languages),
            None => {
                document.set_language(None, languages);
                document.detect_language(languages);
            }
        }
        document.info(view)
    })
}

pub const BUILT_IN: &[CommandSpec] = &[
    CommandSpec {
        name: "syntax.configure",
        title: "Find Language Packs",
        run: syntax_configure,
    },
    CommandSpec {
        name: "syntax.roles",
        title: "Syntax Roles",
        run: syntax_roles,
    },
    CommandSpec {
        name: "syntax.languages",
        title: "Languages",
        run: syntax_languages,
    },
    CommandSpec {
        name: "syntax.problems",
        title: "Language Pack Problems",
        run: syntax_problems,
    },
    CommandSpec {
        name: "syntax.outline",
        title: "Outline",
        run: syntax_outline,
    },
    CommandSpec {
        name: "syntax.wait",
        title: "Finish Parsing",
        run: syntax_wait,
    },
    CommandSpec {
        name: "selection.expand",
        title: "Expand Selection",
        run: selection_expand,
    },
    CommandSpec {
        name: "selection.shrink",
        title: "Shrink Selection",
        run: selection_shrink,
    },
    CommandSpec {
        name: "edit.toggle_comment",
        title: "Toggle Comment",
        run: edit_toggle_comment,
    },
    CommandSpec {
        name: "doc.set_language",
        title: "Set Language",
        run: doc_set_language,
    },
    CommandSpec {
        name: "commands.list",
        title: "List Commands",
        run: commands_list,
    },
    CommandSpec {
        name: "cursor.add",
        title: "Add Cursor",
        run: cursor_add,
    },
    CommandSpec {
        name: "cursor.add_vertically",
        title: "Add Cursor Above or Below",
        run: cursor_add_vertically,
    },
    CommandSpec {
        name: "cursor.keep_primary",
        title: "Keep Only the Main Cursor",
        run: cursor_keep_primary,
    },
    CommandSpec {
        name: "cursor.list",
        title: "List Cursors",
        run: cursor_list,
    },
    CommandSpec {
        name: "cursor.matching_bracket",
        title: "Go to Matching Bracket",
        run: cursor_matching_bracket,
    },
    CommandSpec {
        name: "cursor.move",
        title: "Move Cursor",
        run: cursor_move,
    },
    CommandSpec {
        name: "cursor.select_all",
        title: "Select All",
        run: cursor_select_all,
    },
    CommandSpec {
        name: "cursor.select_line",
        title: "Select Line",
        run: cursor_select_line,
    },
    CommandSpec {
        name: "cursor.select_next_occurrence",
        title: "Select Next Occurrence",
        run: cursor_select_next_occurrence,
    },
    CommandSpec {
        name: "cursor.select_word",
        title: "Select Word",
        run: cursor_select_word,
    },
    CommandSpec {
        name: "cursor.set",
        title: "Set Cursor",
        run: cursor_set,
    },
    CommandSpec {
        name: "cursor.set_all",
        title: "Set Every Cursor",
        run: cursor_set_all,
    },
    CommandSpec {
        name: "cursor.set_range",
        title: "Set Selection",
        run: cursor_set_range,
    },
    CommandSpec {
        name: "doc.close",
        title: "Close Document",
        run: doc_close,
    },
    CommandSpec {
        name: "doc.info",
        title: "Document Information",
        run: doc_info,
    },
    CommandSpec {
        name: "doc.line_range",
        title: "Document Line Range",
        run: doc_line_range,
    },
    CommandSpec {
        name: "doc.loading",
        title: "Loading Progress",
        run: doc_loading,
    },
    CommandSpec {
        name: "doc.moved",
        title: "File Was Moved",
        run: doc_moved,
    },
    CommandSpec {
        name: "doc.new",
        title: "New Document",
        run: doc_new,
    },
    CommandSpec {
        name: "doc.open",
        title: "Open File",
        run: doc_open,
    },
    CommandSpec {
        name: "doc.reload",
        title: "Reload from Disk",
        run: doc_reload,
    },
    CommandSpec {
        name: "doc.save",
        title: "Save",
        run: doc_save,
    },
    CommandSpec {
        name: "doc.selected_text",
        title: "Selected Text",
        run: doc_selected_text,
    },
    CommandSpec {
        name: "doc.text",
        title: "Text in Range",
        run: doc_text,
    },
    CommandSpec {
        name: "edit.begin_group",
        title: "Begin Undo Group",
        run: edit_begin_group,
    },
    CommandSpec {
        name: "edit.delete",
        title: "Delete",
        run: edit_delete,
    },
    CommandSpec {
        name: "edit.delete_to",
        title: "Delete to a Place",
        run: edit_delete_to,
    },
    CommandSpec {
        name: "edit.end_group",
        title: "End Undo Group",
        run: edit_end_group,
    },
    CommandSpec {
        name: "edit.indent",
        title: "Indent",
        run: edit_indent,
    },
    CommandSpec {
        name: "edit.insert",
        title: "Insert Text",
        run: edit_insert,
    },
    CommandSpec {
        name: "edit.newline",
        title: "New Line",
        run: edit_newline,
    },
    CommandSpec {
        name: "edit.outdent",
        title: "Outdent",
        run: edit_outdent,
    },
    CommandSpec {
        name: "edit.paste",
        title: "Paste",
        run: edit_paste,
    },
    CommandSpec {
        name: "edit.redo",
        title: "Redo",
        run: edit_redo,
    },
    CommandSpec {
        name: "edit.replace",
        title: "Replace Range",
        run: edit_replace,
    },
    CommandSpec {
        name: "edit.reviewed",
        title: "Apply Reviewed Changes",
        run: edit_reviewed,
    },
    CommandSpec {
        name: "edit.snapshot",
        title: "Identify Open Documents",
        run: edit_snapshot,
    },
    CommandSpec {
        name: "edit.undo",
        title: "Undo",
        run: edit_undo,
    },
    CommandSpec {
        name: "view.close",
        title: "Close View",
        run: view_close,
    },
    CommandSpec {
        name: "view.open",
        title: "Open Another View",
        run: view_open,
    },
    CommandSpec {
        name: "view.state",
        title: "View State",
        run: view_state,
    },
];
