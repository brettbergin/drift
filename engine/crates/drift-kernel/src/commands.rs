//! The built-in commands: documents, editing, and cursors.
//!
//! Each command is a name, a title for the palette, and a function from
//! JSON arguments to a JSON result. Arguments are parsed into a small
//! struct per command, so a wrong or missing argument is reported by name
//! instead of being guessed at.

use std::fs;
use std::path::PathBuf;

use drift_buffer::file;
use drift_buffer::{Buffer, Deletion, Motion, Selection, Selections};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::document::{Document, FileState};
use crate::{CommandError, CommandSpec, Engine};

fn parse<T: DeserializeOwned>(args: Value) -> Result<T, CommandError> {
    // A command that takes no arguments may be sent none at all.
    let args = if args.is_null() { json!({}) } else { args };
    serde_json::from_value(args)
        .map_err(|error| CommandError::new("bad_arguments", error.to_string()))
}

fn io_error(error: &std::io::Error) -> CommandError {
    CommandError::new("io", error.to_string())
}

#[derive(Deserialize)]
struct NoArgs {}

#[derive(Deserialize)]
struct DocArgs {
    doc: u64,
}

#[derive(Deserialize)]
struct PathArgs {
    path: String,
}

#[derive(Deserialize)]
struct SaveArgs {
    doc: u64,
    path: Option<String>,
}

#[derive(Deserialize)]
struct TextArgs {
    doc: u64,
    text: String,
}

#[derive(Deserialize)]
struct RangeArgs {
    doc: u64,
    start: u64,
    end: u64,
}

#[derive(Deserialize)]
struct ReplaceArgs {
    doc: u64,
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
    doc: u64,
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
    doc: u64,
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
    doc: u64,
    line: u64,
    column: u64,
    #[serde(default)]
    extend: bool,
}

#[derive(Deserialize)]
struct DirectionArgs {
    doc: u64,
    direction: i64,
}

/// Runs `action` on a document's buffer and answers with what changed.
fn edit(
    engine: &mut Engine,
    doc: u64,
    action: impl FnOnce(&mut Buffer),
) -> Result<Value, CommandError> {
    let document = engine.document_mut(doc)?;
    let before = document.buffer.revision();
    action(&mut document.buffer);
    Ok(document.change(document.buffer.revision() != before))
}

/// Runs `action` on a document and answers with what changed.
fn with_document(
    engine: &mut Engine,
    doc: u64,
    action: impl FnOnce(&mut Document),
) -> Result<Value, CommandError> {
    let document = engine.document_mut(doc)?;
    let before = document.buffer.revision();
    action(document);
    Ok(document.change(document.buffer.revision() != before))
}

// MARK: Documents

fn doc_new(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    parse::<NoArgs>(args)?;
    let id = engine.next_id();
    let document = Document::untitled(id);
    let info = document.info();
    engine.documents.insert(id, document);
    Ok(info)
}

fn doc_open(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let PathArgs { path } = parse(args)?;
    let path = fs::canonicalize(&path).map_err(|error| io_error(&error))?;
    if let Some(open) = engine
        .documents
        .values()
        .find(|document| document.path() == Some(path.as_path()))
    {
        return Ok(open.info());
    }
    let loaded = file::load(&path).map_err(|error| io_error(&error))?;
    let id = engine.next_id();
    let document = Document {
        id,
        buffer: Buffer::from_rope(loaded.text),
        file: Some(FileState {
            path,
            stamp: loaded.stamp,
        }),
        format: loaded.format,
        is_binary: loaded.is_binary,
    };
    let info = document.info();
    engine.documents.insert(id, document);
    Ok(info)
}

fn doc_close(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { doc } = parse(args)?;
    engine.document_mut(doc)?;
    engine.documents.remove(&doc);
    Ok(Value::Null)
}

fn doc_info(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { doc } = parse(args)?;
    Ok(engine.document_mut(doc)?.info())
}

fn doc_save(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let SaveArgs { doc, path } = parse(args)?;
    let document = engine.document_mut(doc)?;
    let target = match (path, document.path()) {
        (Some(path), _) => PathBuf::from(path),
        (None, Some(path)) => path.to_path_buf(),
        (None, None) => {
            return Err(CommandError::new(
                "no_path",
                "this document has never been saved; give a path",
            ));
        }
    };
    let saved = file::save(&target, document.buffer.text(), document.format)
        .map_err(|error| io_error(&error))?;
    // Canonical now that the file exists, so opening it again finds this
    // document.
    let path = fs::canonicalize(&target).unwrap_or(target);
    document.file = Some(FileState {
        path,
        stamp: saved.stamp,
    });
    document.format = saved.format;
    document.buffer.mark_saved();
    Ok(document.info())
}

fn doc_reload(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { doc } = parse(args)?;
    let document = engine.document_mut(doc)?;
    let Some(path) = document.path().map(PathBuf::from) else {
        return Err(CommandError::new("no_path", "this document is not a file"));
    };
    let loaded = file::load(&path).map_err(|error| io_error(&error))?;
    // Keep the caret near where it was.
    let caret = document.buffer.selections().primary().head;
    document.buffer = Buffer::from_rope(loaded.text);
    document.buffer.set_selections(Selections::caret(caret));
    document.file = Some(FileState {
        path,
        stamp: loaded.stamp,
    });
    document.format = loaded.format;
    document.is_binary = loaded.is_binary;
    Ok(document.info())
}

fn doc_text(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let RangeArgs { doc, start, end } = parse(args)?;
    let document = engine.document_mut(doc)?;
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
    let DocArgs { doc } = parse(args)?;
    Ok(json!(engine.document_mut(doc)?.buffer.selected_text()))
}

// MARK: Editing

fn edit_insert(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let TextArgs { doc, text } = parse(args)?;
    edit(engine, doc, |buffer| buffer.insert(&text))
}

fn edit_paste(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let TextArgs { doc, text } = parse(args)?;
    edit(engine, doc, |buffer| buffer.paste(&text))
}

fn edit_newline(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { doc } = parse(args)?;
    edit(engine, doc, Buffer::newline)
}

fn edit_delete(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DeleteArgs { doc, what } = parse(args)?;
    let deletion = match what {
        DeletionArg::Backward => Deletion::Backward,
        DeletionArg::Forward => Deletion::Forward,
        DeletionArg::WordBackward => Deletion::WordBackward,
        DeletionArg::WordForward => Deletion::WordForward,
        DeletionArg::ToLineStart => Deletion::ToLineStart,
        DeletionArg::ToLineEnd => Deletion::ToLineEnd,
    };
    edit(engine, doc, |buffer| buffer.delete(deletion))
}

fn edit_indent(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { doc } = parse(args)?;
    edit(engine, doc, Buffer::indent)
}

fn edit_outdent(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { doc } = parse(args)?;
    edit(engine, doc, Buffer::outdent)
}

fn edit_undo(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { doc } = parse(args)?;
    edit(engine, doc, |buffer| {
        buffer.undo();
    })
}

fn edit_redo(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { doc } = parse(args)?;
    edit(engine, doc, |buffer| {
        buffer.redo();
    })
}

fn edit_replace(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ReplaceArgs {
        doc,
        start,
        end,
        text,
    } = parse(args)?;
    with_document(engine, doc, |document| {
        let (start, end) = (
            document.offset_at_utf16(start),
            document.offset_at_utf16(end),
        );
        document.buffer.replace(start..end.max(start), &text);
    })
}

fn edit_begin_group(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { doc } = parse(args)?;
    edit(engine, doc, Buffer::begin_undo_group)
}

fn edit_end_group(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { doc } = parse(args)?;
    edit(engine, doc, Buffer::end_undo_group)
}

// MARK: Cursors

fn cursor_move(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let MoveArgs {
        doc,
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
    edit(engine, doc, |buffer| buffer.move_cursors(motion, extend))
}

fn cursor_set(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let PositionArgs {
        doc,
        line,
        column,
        extend,
    } = parse(args)?;
    with_document(engine, doc, |document| {
        let offset = document.offset_at(line, column);
        document.buffer.set_cursor(offset, extend);
    })
}

fn cursor_set_range(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let RangeArgs { doc, start, end } = parse(args)?;
    with_document(engine, doc, |document| {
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
        doc, line, column, ..
    } = parse(args)?;
    with_document(engine, doc, |document| {
        let offset = document.offset_at(line, column);
        document.buffer.add_cursor(offset);
    })
}

fn cursor_add_vertically(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DirectionArgs { doc, direction } = parse(args)?;
    edit(engine, doc, |buffer| {
        buffer.add_cursor_vertically(direction.signum() as isize)
    })
}

fn cursor_select_all(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { doc } = parse(args)?;
    edit(engine, doc, Buffer::select_all)
}

fn cursor_select_word(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let PositionArgs {
        doc, line, column, ..
    } = parse(args)?;
    with_document(engine, doc, |document| {
        let offset = document.offset_at(line, column);
        document.buffer.select_word_at(offset);
    })
}

fn cursor_select_line(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let PositionArgs {
        doc, line, column, ..
    } = parse(args)?;
    with_document(engine, doc, |document| {
        let offset = document.offset_at(line, column);
        document.buffer.select_line_at(offset);
    })
}

fn cursor_keep_primary(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { doc } = parse(args)?;
    edit(engine, doc, Buffer::keep_primary_selection)
}

fn cursor_select_next_occurrence(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DocArgs { doc } = parse(args)?;
    edit(engine, doc, Buffer::select_next_occurrence)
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
pub const BUILT_IN: &[CommandSpec] = &[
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
        name: "edit.undo",
        title: "Undo",
        run: edit_undo,
    },
];
