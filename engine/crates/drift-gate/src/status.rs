//! `drift gate status`: is the gate in place, and what went round it.
//!
//! It says whether each of the three hooks is there and is drift's (the
//! script this version writes, for the program it names), whether that
//! program is there, whether `core.hooksPath` points git away from the
//! hooks the gate was installed in, and which commits of the branch
//! checked out, made since the gate was installed, the ledger does not
//! speak for. `--check` (or `gate check-unchecked`) checks those now,
//! each against the commit before it, and enters what passes.
//!
//! Exit status: 0 when all is in place and nothing is unchecked, 1
//! otherwise, 2 when there is no checkout to ask about.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::gate::gate_check;
use crate::git::Repo;
use crate::install::{self, HOOKS, Installed};
use crate::ledger;
use crate::{EXIT_BAD, EXIT_BLOCKED, EXIT_CLEAN};

/// The version of the JSON's shape.
pub const SCHEMA: u32 = 1;

/// What `drift gate status --help` says.
pub const USAGE: &str = "\
drift gate status: is the gate in place, and what went round it.

Usage: drift-check gate status [PATH] [--json] [--check]
       drift-check gate check-unchecked [PATH] [--json]

  --json     the same for programs
  --check    check the commits never checked now, each against the one
             before it, and enter in the ledger what passes

Exit status: 0 the three hooks are drift's, their program is there, git
runs them, and no commit of this branch made since the gate was
installed is unchecked; 1 otherwise; 2 there is no checkout here.
";

/// One hook, as it is found.
struct Hook {
    name: &'static str,
    /// `drift` (the script this version writes), `stale` (drift's, of
    /// another version or changed by hand), `other` (not drift's),
    /// `not_executable`, or `missing`.
    state: &'static str,
    program: Option<String>,
    program_present: bool,
    if_missing: Option<&'static str>,
    chained: bool,
}

/// Whether `program`, as a hook names it, can be run.
fn runs(program: &str) -> bool {
    let Ok(about) = fs::metadata(program) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        about.is_file() && about.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        about.is_file()
    }
}

fn hook(dir: &Path, name: &'static str) -> Hook {
    let path = dir.join(name);
    let chained = dir.join(format!("{name}{}", install::CHAINED)).exists();
    let mut found = Hook {
        name,
        state: "missing",
        program: None,
        program_present: false,
        if_missing: None,
        chained,
    };
    let Ok(text) = fs::read_to_string(&path) else {
        if path.exists() {
            found.state = "other";
        }
        return found;
    };
    if !install::is_ours(&text) {
        found.state = "other";
        return found;
    }
    found.program = install::program_in(&text);
    found.program_present = found.program.as_deref().is_some_and(runs);
    let missing = install::missing_in(&text);
    found.if_missing = missing.map(install::Missing::word);
    let as_written = found
        .program
        .as_deref()
        .zip(missing)
        .is_some_and(|(program, missing)| install::script(name, program, missing) == text);
    found.state = if !runs(&path.to_string_lossy()) {
        "not_executable"
    } else if as_written {
        "drift"
    } else {
        "stale"
    };
    found
}

/// A commit the ledger does not speak for.
struct Unchecked {
    commit: String,
    subject: String,
    /// What checking it now came to, when asked to: the exit status.
    checked: Option<i32>,
}

/// All that status says.
struct Status {
    root: PathBuf,
    hooks_dir: PathBuf,
    /// `core.hooksPath`, if it is set.
    hooks_path: Option<String>,
    /// Whether git runs hooks from another folder than the gate was
    /// installed in.
    away: bool,
    installed: Option<Installed>,
    hooks: Vec<Hook>,
    branch: Option<String>,
    unchecked: Vec<Unchecked>,
    entries: usize,
}

fn same(one: &Path, other: &Path) -> bool {
    let whole = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    whole(one) == whole(other)
}

/// The commits of the branch checked out, made since the gate was
/// installed, that the ledger does not speak for: oldest first.
fn unchecked(repo: &Repo, git_dir: &Path, installed: &Installed) -> Vec<Unchecked> {
    let Ok(head) = repo.commit_of("HEAD") else {
        return Vec::new();
    };
    let mut range = vec![head];
    range.extend(
        installed
            .heads
            .iter()
            .filter(|commit| repo.commit_of(commit).is_ok())
            .map(|commit| format!("^{commit}")),
    );
    let Ok(commits) = ledger::listed(repo, &range) else {
        return Vec::new();
    };
    let mut unchecked: Vec<Unchecked> = ledger::unspoken(&commits, &ledger::read(git_dir))
        .into_iter()
        .map(|commit| Unchecked {
            subject: repo
                .git(&["log", "-1", "--format=%s", &commit])
                .unwrap_or_default(),
            commit,
            checked: None,
        })
        .collect();
    unchecked.reverse();
    unchecked
}

fn look(repo: &Repo) -> Result<Status, String> {
    let git_dir = repo.common_dir()?;
    let hooks_dir = install::hooks_dir(repo)?;
    let installed = install::installed(&git_dir);
    let hooks_path = repo
        .git(&["config", "--get", "core.hooksPath"])
        .ok()
        .filter(|set| !set.is_empty());
    let away = installed
        .as_ref()
        .is_some_and(|installed| !same(Path::new(&installed.hooks), &hooks_dir));
    Ok(Status {
        root: repo.root().to_path_buf(),
        hooks: HOOKS.iter().map(|name| hook(&hooks_dir, name)).collect(),
        hooks_dir,
        hooks_path,
        away,
        unchecked: installed
            .as_ref()
            .map(|installed| unchecked(repo, &git_dir, installed))
            .unwrap_or_default(),
        installed,
        branch: repo.git(&["symbolic-ref", "-q", "--short", "HEAD"]).ok(),
        entries: ledger::read(&git_dir).len(),
    })
}

impl Status {
    fn left(&self) -> usize {
        self.unchecked
            .iter()
            .filter(|commit| commit.checked != Some(EXIT_CLEAN))
            .count()
    }

    /// Whether git runs the three hooks, and they are drift's.
    fn in_place(&self) -> bool {
        self.installed.is_some()
            && !self.away
            && self
                .hooks
                .iter()
                .all(|hook| hook.state == "drift" && hook.program_present)
    }

    fn ok(&self) -> bool {
        self.in_place() && self.left() == 0
    }

    fn json(&self) -> Value {
        json!({
            "schema": SCHEMA,
            "drift": drift_kernel::version(),
            "repository": self.root.to_string_lossy(),
            "ok": self.ok(),
            "in_place": self.in_place(),
            "installed": self.installed.as_ref().map(|installed| json!({
                "at": installed.at,
                "drift": installed.drift,
                "commit": installed.commit,
                "hooks": installed.hooks,
            })),
            "hooks_dir": self.hooks_dir.to_string_lossy(),
            "hooks_path": {"set": self.hooks_path, "away": self.away},
            "hooks": self.hooks.iter().map(|hook| json!({
                "name": hook.name,
                "state": hook.state,
                "program": hook.program,
                "program_present": hook.program_present,
                "if_missing": hook.if_missing,
                "chained": hook.chained,
            })).collect::<Vec<_>>(),
            "branch": self.branch,
            "unchecked": self.unchecked.iter()
                .filter(|commit| commit.checked != Some(EXIT_CLEAN))
                .map(|commit| json!({
                    "commit": commit.commit,
                    "subject": commit.subject,
                    "checked": commit.checked,
                })).collect::<Vec<_>>(),
            "checked_now": self.unchecked.iter()
                .filter(|commit| commit.checked == Some(EXIT_CLEAN))
                .map(|commit| commit.commit.clone())
                .collect::<Vec<_>>(),
            "ledger": self.entries,
            "exit": if self.ok() { EXIT_CLEAN } else { EXIT_BLOCKED },
        })
    }

    fn text(&self) -> String {
        let mut text = String::new();
        let Some(installed) = &self.installed else {
            let _ = writeln!(
                text,
                "drift gate: not installed in {}. Nothing holds a commit here.",
                self.root.display()
            );
            let _ = writeln!(text, "Install it: drift gate install");
            return text;
        };
        let _ = writeln!(
            text,
            "drift gate: {} in {}.",
            if !self.in_place() {
                "NOT in place"
            } else if self.left() > 0 {
                "in place, and gone round"
            } else {
                "in place"
            },
            self.root.display()
        );
        let _ = writeln!(
            text,
            "Installed {} (drift {}); hooks in {}.",
            installed.at,
            installed.drift,
            self.hooks_dir.display()
        );
        let mut mend = false;
        for hook in &self.hooks {
            let state = match hook.state {
                "drift" => "drift's".to_string(),
                "stale" => "drift's, but not as this drift writes it".to_string(),
                "other" => "there, and NOT drift's".to_string(),
                "not_executable" => "drift's, but git cannot run it (not executable)".to_string(),
                _ => "MISSING".to_string(),
            };
            let program = match (&hook.program, hook.program_present) {
                (Some(program), true) => format!("; runs {program}"),
                (Some(program), false) => format!(
                    "; its program {program} is GONE ({})",
                    if hook.if_missing == Some("allow") {
                        "commits are let through unchecked"
                    } else {
                        "it refuses every commit unless drift-check is on the search path"
                    }
                ),
                (None, _) => String::new(),
            };
            let chained = if hook.chained {
                "; the hook that was there before runs first"
            } else {
                ""
            };
            let _ = writeln!(text, "  {}: {state}{program}{chained}", hook.name);
            mend |= hook.state != "drift" || !hook.program_present;
        }
        if self.away {
            let _ = writeln!(
                text,
                "core.hooksPath{} points git at {}, not at {} where the gate was installed: git does not run the gate's hooks.",
                self.hooks_path
                    .as_ref()
                    .map(|set| format!(" ({set})"))
                    .unwrap_or_default(),
                self.hooks_dir.display(),
                installed.hooks
            );
            mend = true;
        }
        if mend {
            let _ = writeln!(text, "Put it back in place: drift gate install");
        }
        let on = self
            .branch
            .as_ref()
            .map_or_else(|| "what is checked out".to_string(), |name| name.clone());
        let now: Vec<&Unchecked> = self
            .unchecked
            .iter()
            .filter(|commit| commit.checked == Some(EXIT_CLEAN))
            .collect();
        if !now.is_empty() {
            let _ = writeln!(
                text,
                "Checked now and entered in the ledger ({}):",
                now.len()
            );
            for commit in now {
                let _ = writeln!(text, "  {} {}", &commit.commit[..12], commit.subject);
            }
        }
        let left: Vec<&Unchecked> = self
            .unchecked
            .iter()
            .filter(|commit| commit.checked != Some(EXIT_CLEAN))
            .collect();
        if left.is_empty() {
            let _ = writeln!(
                text,
                "Every commit of {on} made since the gate was installed was checked ({} in the ledger).",
                self.entries
            );
        } else {
            let _ = writeln!(
                text,
                "{} of {on} never checked by the gate: made round it, or brought in from elsewhere:",
                match left.len() {
                    1 => "1 commit".to_string(),
                    n => format!("{n} commits"),
                }
            );
            for commit in &left {
                let came = match commit.checked {
                    Some(EXIT_BLOCKED) => " (checked now: it breaks an assertion)",
                    Some(_) => " (checked now: its assertions could not be read)",
                    None => "",
                };
                let _ = writeln!(text, "  {} {}{came}", &commit.commit[..12], commit.subject);
            }
            if left.iter().any(|commit| commit.checked.is_none()) {
                let _ = writeln!(text, "Check them now: drift gate status --check");
            }
        }
        text
    }
}

/// `drift gate status` with `args`; `check` when what was never checked
/// is to be checked now (`gate check-unchecked`).
#[must_use]
pub fn main(args: &[String], check: bool) -> i32 {
    let mut check = check;
    let mut as_json = false;
    let mut path: Option<PathBuf> = None;
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return EXIT_CLEAN;
            }
            "--json" => as_json = true,
            "--check" => check = true,
            other if other.starts_with('-') || path.is_some() => {
                eprintln!("drift gate status: {other} is not an option here\n\n{USAGE}");
                return EXIT_BAD;
            }
            folder => path = Some(folder.into()),
        }
    }
    let found = install::repo_at(path.as_deref()).and_then(|repo| {
        let mut status = look(&repo)?;
        if check {
            for commit in &mut status.unchecked {
                let base = repo.first_parent(&commit.commit);
                let held = gate_check(&repo, &commit.commit, base.as_deref());
                if !held.passed() {
                    eprintln!("drift gate: commit {}:", &commit.commit[..12]);
                    eprint!("{}", held.said);
                }
                commit.checked = Some(held.exit);
            }
            status.entries = ledger::read(&repo.common_dir()?).len();
        }
        Ok(status)
    });
    match found {
        Err(why) => {
            eprintln!("drift gate: {why}");
            EXIT_BAD
        }
        Ok(status) => {
            if as_json {
                let mut text =
                    serde_json::to_string_pretty(&status.json()).unwrap_or_else(|_| "{}".into());
                text.push('\n');
                print!("{text}");
            } else {
                print!("{}", status.text());
            }
            if status.ok() {
                EXIT_CLEAN
            } else {
                EXIT_BLOCKED
            }
        }
    }
}
