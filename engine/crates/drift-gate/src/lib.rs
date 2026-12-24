//! drift without a window: the gate a git hook, an agent's hooks, and
//! CI run (docs/gate.md, docs/assertions.md).
//!
//! - [`check`] is `drift check`: a folder's assertions held to the
//!   working tree, to what is staged, or to what is new since a commit,
//!   with what a person accepted ([`accepted`]) let through. It drives
//!   the engine the apps link by the commands they send it
//!   ([`drive`]), so what it finds is what the editor underlines.
//! - [`init`] is `drift gate init`: the census of how a folder does
//!   each thing today, and the assertion and accepted breaks that
//!   choosing a sanctioned way writes.
//! - [`git`] writes what is staged, or what a commit holds, out to a
//!   scratch folder to be checked as a folder is; [`cache`] keeps what a
//!   commit was found to break.
//! - [`gate`] is `drift gate`: the three git hooks that hold every
//!   commit ([`install`], [`hooks`]), the ledger of what they let
//!   through ([`ledger`]), and what went round them ([`status`]).
//! - [`seal`] is the seal: a person's signature over the assertions,
//!   what is accepted, and whose keys count ([`owners`]), verified by
//!   the owners the commit before listed; [`describe_change`] says in
//!   words what changed since it; [`sealing`] is `drift gate seal` and
//!   `drift gate accept`.
//! - [`capabilities`] is `drift capabilities`: how the folder does each
//!   capability today, what a line carries and why, the effects lock
//!   written from the packages, and choosing one way of a capability.
//! - [`output`] says it as text (the same for whoever runs it: the gate
//!   does not look at who that is), as JSON, and as SARIF.

pub mod accepted;
/// Scoped read-only evidence for local integrations.
pub mod agent;
mod agent_hook;
mod authority;
mod baseline;
pub mod breaks;
pub mod cache;
pub mod capabilities;
pub mod check;
pub mod describe_change;
pub mod drive;
mod first_run;
pub mod gate;
pub mod git;
mod guide;
pub mod hooks;
pub mod init;
pub mod install;
pub mod ledger;
mod mcp;
pub mod output;
pub mod owners;
pub mod permissions;
mod repair;
pub mod resources;
pub mod seal;
pub mod sealing;
pub mod sha256;
pub mod status;
pub mod watch;

/// Nothing new is broken.
pub const EXIT_CLEAN: i32 = 0;
/// Something new is broken, and not accepted.
pub const EXIT_BLOCKED: i32 = 1;
/// The assertions, the folder, or what was asked cannot be read.
pub const EXIT_BAD: i32 = 2;
/// With `--strict`: the check stopped at a bound before it could say.
pub const EXIT_TRUNCATED: i32 = 3;

/// What the gate does, by its first word: `check` (also what it does
/// given none), or `gate` and what follows ([`gate::main`]).
#[must_use]
pub fn main(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("agent") => agent::main(&args[1..]),
        Some("check") => check::main(&args[1..]),
        Some("gate") => gate::main(&args[1..]),
        Some("capabilities") => capabilities::main(&args[1..]),
        _ => check::main(args),
    }
}
