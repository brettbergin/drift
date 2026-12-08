//! What drift's Linux shell knows that is not drawing (docs/linux.md).
//! No GTK in here: everything is tested with plain `cargo test`, and a
//! shell for another platform could share it.

pub mod columns;
pub mod folds;
pub mod icons;
pub mod places;
pub mod settings;
pub mod theme;
pub mod toml;
pub mod toml_edit;
pub mod tree;
pub mod wrap;
