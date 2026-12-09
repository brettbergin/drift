//! `drift gate`: the gate where it holds (docs/gate.md, The gate).
//!
//! - [`crate::install`] sets and takes out the three git hooks.
//! - [`crate::hooks`] is what each hook does when git runs it.
//! - [`crate::ledger`] is where what was let through is written down.
//! - [`crate::status`] says whether the gate is in place and what went
//!   round it.
//!
//! Every hook's check of a commit goes through [`gate_check`], and so
//! does every check that enters a commit in the ledger: what a commit
//! must pass to be let through is said there, once.

use crate::check::{self, ASSERTIONS, Options, Unreadable};
use crate::git::Repo;
use crate::output::Format;
use crate::{EXIT_BAD, EXIT_CLEAN, hooks, install, ledger, status};

/// What `drift gate --help` says.
pub const USAGE: &str = "\
drift gate: hold every commit of a repository to its assertions.

Usage: drift-check gate install [PATH] [--if-missing block|allow] [--program FILE]
       drift-check gate uninstall [PATH]
       drift-check gate status [PATH] [--json] [--check]
       drift-check gate check-unchecked [PATH]
       drift-check gate init [PATH] [--choose KIND=PLACE]... [--dry-run]
       drift-check gate seal [PATH] [--init] [--key FILE] [--yes] ...
       drift-check gate accept FINGERPRINT... --why REASON

  install            set the gate's three git hooks (pre-commit,
                     reference-transaction, pre-push), beside any there
  uninstall          take them out, and put back what was there
  status             whether the hooks are in place and drift's, whether
                     git is pointed at other hooks, and which commits of
                     this branch were never checked; exit 0 when all is
                     in place and nothing is unchecked, else 1
  status --check     check those commits now, and enter what passes
  check-unchecked    the same as status --check
  init               show how the folder does each thing today, and
                     write the assertion for the way chosen (init --help)
  seal               sign the assertions, what is accepted, and whose
                     keys count, as their owner (seal --help)
  accept             accept a break, with a reason (accept --help)

git runs `drift-check gate hook NAME` from the hooks; it is not for a
person to type. docs/gate.md says what each hook holds.
";

/// What the gate made of a commit.
#[derive(Clone, Debug)]
pub struct Held {
    /// The exit status of its check: 0 lets it through; 1 (something
    /// new is broken) and 2 (its assertions cannot be read) do not.
    pub exit: i32,
    /// What to tell whoever made it, when it is not let through: the
    /// whole report, as `drift check` prints it.
    pub said: String,
}

impl Held {
    /// Whether the commit is let through.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.exit == EXIT_CLEAN
    }
}

/// Holds `commit` to the gate: is it let through, compared with `base`
/// (None: nothing before it, all it breaks is new)? What passes is
/// entered in the ledger.
///
/// This is the one place the gate decides about a commit. The hooks
/// (`reference-transaction`, `pre-push`), `gate status --check`, and
/// nothing else call it.
///
/// EXTENSION POINT (the seal, milestone A4b): a commit whose
/// `.drift/flow.toml` or `.drift/accepted.toml` is not sealed by an
/// owner is refused here, before the check and whatever else the
/// commit changes: verify `.drift/seal` of `commit` against the owners
/// `base` lists, and return a `Held` with a non-zero `exit` and the
/// reason in `said`.
#[must_use]
pub fn gate_check(repo: &Repo, commit: &str, base: Option<&str>) -> Held {
    let entered = || {
        if let Err(why) = ledger::enter(repo, commit, base) {
            eprintln!("drift gate: the ledger could not be written: {why}");
        }
    };
    // A commit that asserts nothing has nothing to break: no tree is
    // written out and no engine started.
    if repo
        .git(&["cat-file", "-e", &format!("{commit}:{ASSERTIONS}")])
        .is_err()
    {
        entered();
        return Held {
            exit: EXIT_CLEAN,
            said: String::new(),
        };
    }
    let options = Options {
        path: Some(repo.root().to_path_buf()),
        commit: Some(commit.to_string()),
        base: base.map(str::to_string),
        no_base: base.is_none(),
        ..Options::default()
    };
    match check::run(&options) {
        Err(Unreadable(why)) => Held {
            exit: EXIT_BAD,
            said: format!("drift check: {why}\n"),
        },
        Ok((report, _)) => {
            if report.exit == EXIT_CLEAN {
                entered();
            }
            let mut said = String::new();
            for problem in &report.problems {
                said.push_str(&format!("drift check: warning: {problem}\n"));
            }
            said.push_str(&report.said(Format::Text));
            Held {
                exit: report.exit,
                said,
            }
        }
    }
}

/// `drift gate` with `args`, the word `gate` left out.
#[must_use]
pub fn main(args: &[String]) -> i32 {
    let rest = args.get(1..).unwrap_or_default();
    match args.first().map(String::as_str) {
        Some("install") => install::install(rest),
        Some("uninstall") => install::uninstall(rest),
        Some("status") => status::main(rest, false),
        Some("check-unchecked") => status::main(rest, true),
        Some("hook") => hooks::main(rest),
        Some("seal" | "accept") => crate::sealing::main(args),
        Some("init") => crate::init::main(rest),
        Some("-h" | "--help" | "help") => {
            print!("{USAGE}");
            EXIT_CLEAN
        }
        Some(other) => {
            eprintln!("drift gate: {other} is not something the gate does\n\n{USAGE}");
            EXIT_BAD
        }
        None => {
            eprintln!("{USAGE}");
            EXIT_BAD
        }
    }
}
