//! Folding: the commands that put lines away under the line before
//! them and bring them back, a view at a time.
//!
//! What can be folded is the document's to say ([`Document::fold_around`]):
//! indentation, and what its language's pack names. What is folded is
//! the buffer's to keep, by view, through every edit. A cursor that ends
//! up inside a fold opens it; that is in [`Document::change`], which
//! every command answers with.

use serde::Deserialize;
use serde_json::Value;

use crate::commands::{Target, parse};
use crate::document::Document;
use crate::{CommandError, CommandSpec, Engine};

#[derive(Deserialize)]
struct FoldArgs {
    #[serde(flatten)]
    target: Target,
    /// The line to fold or unfold at, from 0. Left out, it is the line
    /// of each of the view's cursors.
    line: Option<u64>,
}

#[derive(Deserialize)]
struct LineArgs {
    #[serde(flatten)]
    target: Target,
    line: u64,
}

/// The lines a command is about: the one named, or the line each cursor
/// of view number `view` is on.
fn lines_meant(document: &Document, view: usize, line: Option<u64>) -> Vec<usize> {
    match line {
        Some(line) => vec![usize::try_from(line).unwrap_or(usize::MAX)],
        None => {
            let text = document.buffer.text();
            let mut lines: Vec<usize> = document
                .selections(view)
                .items()
                .iter()
                .map(|item| text.byte_to_line(item.head))
                .collect();
            lines.dedup();
            lines
        }
    }
}

/// Folds what a line starts, or the innermost thing it is in; or, if
/// that is folded already, the innermost thing around it that is not,
/// so that folding again and again folds further and further out. A
/// cursor in what is put away goes to the end of the line it is folded
/// under.
fn fold_at(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FoldArgs { target, line } = parse(args)?;
    let (document, view) = engine.target(&target)?;
    document.buffer.set_current_view(view);
    for line in lines_meant(document, view, line) {
        let mut fold = document.fold_around(line);
        while let Some(folded) = fold.filter(|fold| is_folded_under(document, view, fold.line)) {
            fold = document.fold_outside(folded.line);
        }
        if let Some(fold) = fold {
            document.buffer.fold(fold.line, fold.last);
        }
    }
    document.buffer.cursors_out_of_hidden();
    Ok(document.change(view, false))
}

/// Whether view number `view` has something folded under `line`.
fn is_folded_under(document: &Document, view: usize, line: usize) -> bool {
    document
        .buffer
        .folds_of(view)
        .iter()
        .any(|&(start, _)| start == line)
}

/// Shows what is folded under a line; or, for a line that is itself
/// folded away, shows it.
fn fold_open(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FoldArgs { target, line } = parse(args)?;
    let (document, view) = engine.target(&target)?;
    document.buffer.set_current_view(view);
    for line in lines_meant(document, view, line) {
        if !document.buffer.unfold(line) {
            document.buffer.unfold_around(line);
        }
    }
    Ok(document.change(view, false))
}

/// What a click in a line's margin does: unfolds what is folded under
/// the line, or else folds what the line starts. Nothing for a line that
/// starts nothing, whatever it is in.
fn fold_toggle(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let LineArgs { target, line } = parse(args)?;
    let (document, view) = engine.target(&target)?;
    document.buffer.set_current_view(view);
    let line = usize::try_from(line).unwrap_or(usize::MAX);
    if !document.buffer.unfold(line)
        && let Some(fold) = document.fold_around(line).filter(|fold| fold.line == line)
    {
        document.buffer.fold(fold.line, fold.last);
        document.buffer.cursors_out_of_hidden();
    }
    Ok(document.change(view, false))
}

/// Folds everything that can be, at every depth: opening one fold then
/// shows the folds inside it.
fn fold_all(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FoldArgs { target, .. } = parse(args)?;
    let (document, view) = engine.target(&target)?;
    document.buffer.set_current_view(view);
    for fold in document.every_fold() {
        document.buffer.fold(fold.line, fold.last);
    }
    document.buffer.cursors_out_of_hidden();
    Ok(document.change(view, false))
}

/// Shows every line.
fn fold_none(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FoldArgs { target, .. } = parse(args)?;
    let (document, view) = engine.target(&target)?;
    document.buffer.set_current_view(view);
    document.buffer.unfold_all();
    Ok(document.change(view, false))
}

/// The commands for folding.
pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "fold.all",
        title: "Fold All",
        run: fold_all,
    },
    CommandSpec {
        name: "fold.at",
        title: "Fold",
        run: fold_at,
    },
    CommandSpec {
        name: "fold.none",
        title: "Unfold All",
        run: fold_none,
    },
    CommandSpec {
        name: "fold.open",
        title: "Unfold",
        run: fold_open,
    },
    CommandSpec {
        name: "fold.toggle",
        title: "Fold or Unfold",
        run: fold_toggle,
    },
];
