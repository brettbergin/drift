//! Flow: the ways, by calls, from where a stranger's data comes into a
//! program to where it must not reach unchecked.
//!
//! - A [`Catalog`] is what a language pack's `flow.toml` says: what a
//!   function and a call are in the language, and which places are
//!   sources and which are sinks. A [`Project`] is a folder's own
//!   `.drift/flow.toml`, which adds rules and switches rules off.
//!   [`Catalogs`] is every pack's, each with what it inherits.
//! - A [`Reader`] is a catalog made ready for one language. It reads a
//!   parsed file into [`Facts`]: its functions, its calls, and the
//!   places that are sources and sinks. [`Readers`] reads a file of
//!   any language by that language's catalog.
//! - [`paths`] takes the files that were read and finds the ways from
//!   a source to a sink: a [`Path`] is a source, the hops from it, and
//!   a sink.
//! - [`markdown`] and [`sarif`] write the paths out.
//!
//! This is reachability, not proof. Nothing here follows a value: a
//! path says that calls lead from a function that reads a stranger's
//! data to one that does something dangerous with what it is handed,
//! and how each step of it was worked out.

mod catalog;
mod catalogs;
mod export;
mod facts;
mod graph;
mod imports;
mod readers;

pub use catalog::{Catalog, Modules, Project, Rule, names};
pub use catalogs::Catalogs;
pub use export::{markdown, sarif};
pub use facts::{Call, Export, Facts, Function, Import, Imported, Place, Reader, Site, shown};
pub use graph::{
    Bounds, End, File, Found, Hop, HopKind, Path, Resolved, Told, ToldCall, calling, paths,
    paths_told,
};
pub use readers::{Kept, Read, Readers};
