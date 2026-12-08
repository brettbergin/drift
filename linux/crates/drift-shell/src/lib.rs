//! What drift's Linux shell knows that is not drawing (docs/linux.md).
//! No GTK in here: everything is tested with plain `cargo test`, and a
//! shell for another platform could share it.

pub mod arch;
pub mod arch_edit;
pub mod breadcrumbs;
pub mod columns;
pub mod commands;
pub mod control;
pub mod control_server;
pub mod ctl;
pub mod diff_colors;
pub mod feature_list;
pub mod feature_programs;
pub mod features;
pub mod flow;
pub mod flow_graph;
pub mod flow_rules;
pub mod folds;
pub mod fuzzy;
pub mod git;
pub mod history;
pub mod icons;
pub mod keys;
pub mod languages;
pub mod lsp;
pub mod markdown;
pub mod menus;
pub mod navigate;
pub mod outline;
pub mod panes;
pub mod pins;
pub mod places;
pub mod recent;
pub mod search;
pub mod session;
pub mod settings;
pub mod tabs;
pub mod tasks;
pub mod theme;
pub mod toml;
pub mod toml_edit;
pub mod tree;
pub mod tree_files;
pub mod window_folders;
pub mod wrap;
