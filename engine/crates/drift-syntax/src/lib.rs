//! Syntax for any language: language packs, tree-sitter parsing, and the
//! colors of the text that is on screen.

pub mod generic;
mod grammar;
mod pack;
mod role;
mod syntax;
pub mod types;

pub use generic::Fold;
pub use pack::{
    Comment, Detect, Grammar, Indent, Lsp, Pack, Packs, ProjectKind, ProjectTask, Provide, Queries,
    START_BYTES, Server, Tests, TypeDeclaration, Types, read_start,
};
pub use role::Role;
pub use syntax::{Found, Language, Languages, Pattern, Span, Symbol, Syntax, parse_apart};
pub use tree_sitter::Tree;
