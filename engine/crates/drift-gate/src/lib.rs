//! drift without a window: the gate a git hook, an agent's hooks, and
//! CI run (docs/gate.md, docs/assertions.md).
//!
//! - [`check`] is `drift check`: a folder's assertions held to the
//!   working tree, to what is staged, or to what is new since a commit,
//!   with what a person accepted ([`accepted`]) let through. It drives
//!   the engine the apps link by the commands they send it
//!   ([`drive`]), so what it finds is what the editor underlines.
//! - [`git`] writes what is staged, or what a commit holds, out to a
//!   scratch folder to be checked as a folder is; [`cache`] keeps what a
//!   commit was found to break.
//! - [`output`] says it for a person, for an agent, as JSON, and as
//!   SARIF.

pub mod accepted;
pub mod breaks;
pub mod cache;
pub mod check;
pub mod drive;
pub mod git;
pub mod output;
pub mod resources;

/// Nothing new is broken.
pub const EXIT_CLEAN: i32 = 0;
/// Something new is broken, and not accepted.
pub const EXIT_BLOCKED: i32 = 1;
/// The assertions, the folder, or what was asked cannot be read.
pub const EXIT_BAD: i32 = 2;
/// With `--strict`: the check stopped at a bound before it could say.
pub const EXIT_TRUNCATED: i32 = 3;

/// The environment variables an agent is known by: set (to anything
/// but `0` or nothing), the one running is taken to be an agent. Claude
/// Code sets `CLAUDECODE`; Codex runs its commands with
/// `CODEX_SANDBOX` or `CODEX_SANDBOX_NETWORK_DISABLED`; Cursor's agent
/// sets `CURSOR_AGENT`; Gemini CLI sets `GEMINI_CLI`; any other can be
/// told to set `DRIFT_AGENT=1`. `DRIFT_AGENT=0` says it is not one,
/// whatever else is set. docs/assertions.md lists them as well.
pub const AGENT_ENV: &[&str] = &[
    "DRIFT_AGENT",
    "CLAUDECODE",
    "CODEX_SANDBOX",
    "CODEX_SANDBOX_NETWORK_DISABLED",
    "CURSOR_AGENT",
    "GEMINI_CLI",
];

/// Whether an agent is running this, by its environment; `env` reads
/// a variable.
#[must_use]
pub fn is_agent(env: impl Fn(&str) -> Option<String>) -> bool {
    let set = |name: &str| env(name).filter(|value| !value.is_empty() && value != "0");
    if env("DRIFT_AGENT").as_deref() == Some("0") {
        return false;
    }
    AGENT_ENV.iter().any(|name| set(name).is_some())
}

/// What the gate does, by its first word: `check` (also what it does
/// given none). `drift gate ...` is to come here too.
#[must_use]
pub fn main(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("check") => check::main(&args[1..]),
        _ => check::main(args),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_is_known_by_its_environment() {
        let with = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| (*value).to_string())
            }
        };
        assert!(!is_agent(with(&[])));
        assert!(is_agent(with(&[("CLAUDECODE", "1")])));
        assert!(is_agent(with(&[("CODEX_SANDBOX", "seatbelt")])));
        assert!(!is_agent(with(&[("CLAUDECODE", "0")])));
        assert!(!is_agent(with(&[
            ("CLAUDECODE", "1"),
            ("DRIFT_AGENT", "0")
        ])));
    }
}
