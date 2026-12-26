//! An open folder: its files, what git ignores of them, and finding one
//! by typing some of its path.
//!
//! - A [`Workspace`] is a folder. Its tree is read a folder at a time,
//!   when a folder is opened ([`Workspace::children`]), so a large
//!   checkout costs nothing until it is looked at.
//! - Its list of files, for finding one by name, is every file git
//!   would not leave out. It is gathered on a thread of its own and is
//!   there to be asked while it is still being gathered.
//! - [`rank`] is the matcher: ours, and the same one whatever the list.

mod find;
mod index;
mod profile;
mod search;

pub use find::{Found, Ranked, rank};
pub use index::{Entry, Kind, Workspace, from_root};
pub use profile::{
    Detector, DetectorTask, Profile, Project, Task, project_root, project_root_with,
};
pub use search::{
    FileHits, Hit, Progress, Query, Replaced, Restored, Search, TextPattern, Written,
};
