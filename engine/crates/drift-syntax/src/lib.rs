//! Syntax for any language: language packs, tree-sitter parsing, and the
//! colors of the text that is on screen.

pub mod generic;
mod grammar;
mod pack;
mod role;
mod syntax;

pub use generic::Fold;
pub use pack::{Comment, Detect, Grammar, Indent, Pack, Packs, Queries};
pub use role::Role;
pub use syntax::{Language, Languages, Span, Symbol, Syntax, parse_apart};
pub use tree_sitter::Tree;
