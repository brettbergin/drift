//! drift's git layer.
//!
//! It runs the git a person already has and reads what git says: the
//! formats git makes for programs (`status --porcelain=v2`, `worktree
//! list --porcelain`, `blame --porcelain`, a log told what to print),
//! never the words it writes for people, but for one exception: the
//! lines in which it says how far a fetch, a pull, or a push has got
//! ([`Progress::read`]), heard through a [`Watch`], which can also call
//! one off. So hooks, signing, credentials, and settings do here
//! exactly what they do in a terminal, and nothing here has to agree
//! with git about what a repository is.
//!
//! - [`Git`] is the program. [`Repo`] is one repository as seen from
//!   one of its worktrees: what has changed, staging by file, hunk, or
//!   line, commits, branches, stashes, remotes, worktrees.
//! - [`FileDiff`] is a file's changes as git shows them, and writes the
//!   patch for one hunk or for some of its lines.
//! - [`Conflicts`] are the blocks git marked in a file it could not
//!   merge, each of which can be settled with one side, both, or the
//!   base ([`Take`]).
//! - [`changed`] and [`within`] are drift's own comparison of two
//!   texts, for what is in an editor and in no file yet.
//! - [`graph`] lays a log out as columns.
//! - [`Repo::history_of`] is a function's history: each version of a
//!   stretch of lines, through renames and moves ([`Version`]).
//!
//! Nothing here asks before it destroys. What cannot be undone says so
//! in its documentation, and whoever calls it asks first.

mod conflict;
mod diff;
mod function_history;
mod lines;
mod log;
mod repo;
mod run;
mod status;

#[cfg(test)]
mod random_tests;

#[cfg(test)]
mod property_tests;

pub use conflict::{Conflicts, MARKER_SIZE, Region, Take};
pub use diff::{Direction, FileDiff, Hunk, Line, LineKind};
pub use function_history::{Moved, Version, VersionLine};
pub use lines::{Changed, ChangedKind, changed, within};
pub use log::{Commit, GraphRow, graph, graph_from};
pub use repo::{
    BlameLine, Branch, ChangedFile, LinesChanged, NewWorktree, Push, ReflogEntry, Repo, Resolve,
    Shown, Side, Stash, Submodule, SubmoduleState, Tag, Worktree,
};
pub use run::{Error, Failure, Git, Progress, Watch};
pub use status::{Change, Entry, Head, Status, SubmoduleChanges};
