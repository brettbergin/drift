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

use std::path::Path;

use crate::check::{self, ASSERTIONS, Options, Unreadable};
use crate::git::Repo;
use crate::output::Format;
use crate::{EXIT_BAD, EXIT_BLOCKED, EXIT_CLEAN, cache, hooks, install, ledger, seal, status};

/// What `drift gate --help` says.
pub const USAGE: &str = "\
drift gate: hold every commit of a repository to its assertions.

Usage: drift gate install [PATH] [--if-missing block|allow] [--program FILE]
                          [--packs DIR] [--grammars DIR]
       drift gate uninstall [PATH]
       drift gate status [PATH] [--json] [--check] [--no-recheck]
       drift gate check-unchecked [PATH]
       drift gate init [PATH] [--choose KIND=PLACE]... [--dry-run]
       drift gate seal [PATH] [--init] [--key FILE] [--yes] ...
       drift gate accept FINGERPRINT... --why REASON

  install            set the gate's three git hooks (pre-commit,
                     reference-transaction, pre-push), beside any there
  uninstall          take them out, and put back what was there
  status             whether the hooks are in place and drift's, whether
                     git is pointed at other hooks, which language packs
                     the hooks read, and which commits of this branch
                     were never checked; what is not pushed is checked
                     again, whatever the ledger says; exit 0 when all is
                     in place and nothing is unchecked or broken, else 1
  status --check     check those commits now, and enter what passes
  check-unchecked    the same as status --check
  init               show how the folder does each thing today, and
                     write the assertion for the way chosen (init --help)
  seal               sign the assertions, what is accepted, and whose
                     keys count, as their owner (seal --help)
  accept             accept a break, with a reason (accept --help)

The hooks run the program behind `drift gate`, drift-check, as
`drift-check gate hook NAME`; that is not for a person to type.
docs/gate.md says what each hook holds.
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

/// Holds `commit` to the seal alone: None when its assertions are
/// sealed by an owner that counted at `base` (or the folder seals
/// nothing), else why it is refused. No engine is started for this,
/// and the ledger is not asked: what the ledger says a check once
/// passed does not say whose keys count where a branch is now.
#[must_use]
pub fn seal_check(repo: &Repo, commit: &str, base: Option<&str>) -> Option<Held> {
    let anchor = seal::anchor_of(repo.root(), Path::new(""), base, false, commit, None);
    match seal::held(&seal::Ask {
        folder: repo.root(),
        sub: Path::new(""),
        tree: seal::Tree::Commit(commit),
        anchor: Some(&anchor),
        tip: Some(commit),
        pin: None,
        hold: true,
    }) {
        Err(why) => Some(Held {
            exit: EXIT_BAD,
            said: format!("drift check: {why}\n"),
        }),
        Ok(said) if said.blocks => Some(Held {
            exit: EXIT_BLOCKED,
            said: format!(
                "{}drift check: blocked: the assertions are not sealed by an owner (above).\n",
                said.text()
            ),
        }),
        Ok(_) => None,
    }
}

/// How the gate checks a commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// As the hold does: what `pre-commit` kept as passed a moment ago
    /// is taken, and what a base was found to break is read where it
    /// is kept.
    Kept,
    /// Reading nothing that is kept under `.git`, nor the store of what
    /// was found in files: every file is read through. What `pre-push`
    /// and `drift gate status` do, since what is kept there can be
    /// written by whoever can commit.
    Fresh,
    /// As [`How::Fresh`], and what passes is not entered in the ledger:
    /// how `drift gate status` looks again at what the ledger says
    /// passed, without adding to what it is looking at.
    Witness,
}

/// The packs this process's checks read, by their mark
/// ([`crate::resources::packs_mark`]).
#[must_use]
pub fn packs_mark() -> String {
    crate::resources::packs_mark(
        &crate::resources::of(&crate::resources::Asked::default())
            .0
            .packs,
    )
}

/// Holds `commit` to the gate: is it let through, compared with `base`
/// (None: nothing before it, all it breaks is new)? What passes is
/// entered in the ledger, with what judged it.
///
/// This is the one place the gate decides about a commit. The hooks
/// (`reference-transaction`, `pre-push`), `gate status`, and nothing
/// else call it.
///
/// The seal is asked about first: a commit whose `.drift/flow.toml`,
/// `.drift/accepted.toml`, or `.drift/owners` is not sealed by an owner
/// that counted before it ([`crate::seal::anchor_of`]) is refused
/// here, before the check and whatever else the commit changes, and
/// with the seal's own report. So a commit that takes the assertions
/// out altogether is refused too, where they were sealed.
#[must_use]
pub fn gate_check(repo: &Repo, commit: &str, base: Option<&str>, how: How) -> Held {
    let packs = packs_mark();
    let entered = || {
        if how == How::Witness {
            return;
        }
        if let Err(why) = ledger::enter(repo, commit, base, &ledger::Judged::by_gate(&packs)) {
            eprintln!("drift gate: the ledger could not be written: {why}");
        }
    };
    if let Some(refused) = seal_check(repo, commit, base) {
        return refused;
    }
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
    // The same tree, compared with the same commit, held to the same
    // assertions and read by the same packs, passed a moment ago as
    // what was staged (`pre-commit`): the engine is not started again
    // for it.
    if how == How::Kept
        && let (Ok(tree), Ok(git_dir)) = (repo.tree_of(commit), repo.common_dir())
        && cache::passed(&cache::passed_entry(
            &git_dir,
            &tree,
            base,
            &cache::assertions_of(repo, commit, ""),
            "",
            &packs,
        ))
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
        fresh: how != How::Kept,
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
