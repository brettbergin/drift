//! What drift's Linux shell knows that is not drawing (docs/linux.md).
//! No GTK in here: everything is tested with plain `cargo test`, and a
//! shell for another platform could share it.

pub mod arch;
pub mod assertions;
pub mod bench;
pub mod bench_fixtures;
pub mod breadcrumbs;
pub mod capabilities;
pub mod chrome;
pub mod columns;
pub mod commands;
pub mod control;
pub mod control_server;
#[cfg(unix)]
pub mod ctl;
pub mod diff_colors;
pub mod feature_list;
pub mod feature_programs;
pub mod features;
pub mod flow;
pub mod flow_console;
pub mod flow_graph;
pub mod flow_rules;
pub mod folds;
pub mod fuzzy;
pub mod gate_cli;
pub mod gate_recheck;
pub mod git;
pub mod git_folders;
pub mod header;
pub mod history;
pub mod icons;
pub mod kept;
pub mod keys;
pub mod languages;
pub mod lookalikes;
pub mod lsp;
pub mod markdown;
pub mod menus;
pub mod navigate;
pub mod open_route;
pub mod outline;
pub mod panes;
pub mod pins;
pub mod places;
pub mod recent;
pub mod search;
pub mod server_supply;
pub mod session;
pub mod settings;
pub mod settings_pages;
pub mod side_views;
pub mod status_line;
pub mod tab_titles;
pub mod tabs;
pub mod tasks;
pub mod theme;
pub mod toml;
pub mod toml_edit;
pub mod tree;
#[cfg(unix)]
pub mod tree_files;
pub mod unclaimed;
pub mod updates;
pub mod window_folders;
pub mod wrap;
