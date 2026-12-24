//! An open document: its text, its cursors, and what can be done to them.
//!
//! - [`Buffer`] holds a [`drift_rope::Rope`] and a set of [`Selections`],
//!   and has a method for every editing and movement command. Commands
//!   act on every selection at once.
//! - [`Transaction`] is a set of edits applied together, which is how one
//!   command edits at many cursors and how undo steps are stored.
//! - Undo is a tree: nothing typed is ever unreachable.
//!
//! Offsets are UTF-8 byte offsets into the text, as in `drift-rope`.
//! Cursors only ever rest between grapheme clusters.

mod boundary;
mod buffer;
mod edit;
pub mod file;
mod history;
mod selection;

pub use boundary::{floor_grapheme, next_grapheme, prev_grapheme};
pub use buffer::{Buffer, Deletion, IndentStyle, Motion};
pub use edit::{Bias, Changes, Edit, Point, TextChange, Transaction};
pub use selection::{Selection, Selections};

#[cfg(windows)]
pub mod win_file;
