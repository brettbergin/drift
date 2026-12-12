//! `drift gate status`: is the gate in place, and what went round it.
//!
//! It says whether each of the three hooks is there and is drift's (the
//! script this version writes, for the program it names), whether that
//! program is there, whether `core.hooksPath` points git away from the
//! hooks the gate was installed in, and which commits of the branch
//! checked out, made since the gate was installed, the ledger does not
//! speak for. `--check` (or `gate check-unchecked`) checks those now,
//! each against the commit before it, and enters what passes. It also
//! counts the packages `.drift/effects.lock` records as drift read them
//! whose effects that carry a capability no person confirmed: their
//! calls are said, and do not block, until one does
//! (docs/capabilities.md, "Confirmed").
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

Usage: drift gate status [PATH] [--json] [--check]
       drift gate check-unchecked [PATH] [--json]

  --json     the same for programs
  --check    check the commits never checked now, each against the one
             before it, and enter in the ledger what passes

Exit status: 0 the three hooks are drift's, their program is there, git
runs them, and no commit of this branch made since the gate was
installed is unchecked; 1 otherwise; 2 there is no checkout here.
";

/// One hook, as it is found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hook {
    /// Which hook: `pre-commit`.
    pub name: &'static str,
    /// `drift` (the script this version writes), `stale` (drift's, of
    /// another version or changed by hand), `other` (not drift's),
    /// `not_executable`, or `missing`.
    pub state: &'static str,
    /// The program it runs, if it is drift's.
    pub program: Option<String>,
    /// Whether that program is there to run.
    pub program_present: bool,
    /// What it does with its program gone: `block` or `allow`.
    pub if_missing: Option<&'static str>,
    /// Whether a hook that was there before runs first.
    pub chained: bool,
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unchecked {
    /// The commit, by its whole hash.
    pub commit: String,
    /// Its message's first line.
    pub subject: String,
    /// What checking it now came to, when asked to: the exit status.
    pub checked: Option<i32>,
    /// What that check said, when it did not pass: the report, as
    /// `drift check` prints it.
    pub said: Option<String>,
}

/// All that status says: a window shows it as `drift gate status`
/// prints it ([`of`], [`Status::json`]).
#[derive(Clone, Debug)]
pub struct Status {
    /// The top of the checkout.
    pub root: PathBuf,
    /// Where git looks for hooks.
    pub hooks_dir: PathBuf,
    /// `core.hooksPath`, if it is set.
    pub hooks_path: Option<String>,
    /// Whether git runs hooks from another folder than the gate was
    /// installed in.
    pub away: bool,
    /// When and where the gate was installed, if it is.
    pub installed: Option<Installed>,
    /// The three hooks, as found.
    pub hooks: Vec<Hook>,
    /// The branch checked out.
    pub branch: Option<String>,
    /// The commits of it made since the gate was installed that the
    /// ledger does not speak for, oldest first.
    pub unchecked: Vec<Unchecked>,
    /// How many entries the ledger has.
    pub entries: usize,
    /// The packages the lock records as drift read them whose effects
    /// that carry a capability that is not quiet no person confirmed,
    /// each with those effects; None where the packs that say which
    /// capabilities are quiet cannot be found.
    pub unconfirmed: Option<Vec<(String, Vec<String>)>>,
    /// What the folder's manifests list that its lock does not record
    /// (docs/flow.md, New packages), each as `file:line name`.
    pub unrecorded: Vec<String>,
    /// Whether such a dependency blocks a commit: the folder says
    /// `[packages] unrecorded = "block"`.
    pub unrecorded_blocks: bool,
}

/// What the folder at `root`'s manifests list that its lock does not
/// record, each as `file:line name`, and whether the folder holds new
/// packages.
fn new_packages(root: &Path) -> (Vec<String>, bool) {
    let project = fs::read_to_string(root.join(crate::check::ASSERTIONS))
        .ok()
        .and_then(|text| drift_flow::Project::parse(&text).ok());
    let left = drift_flow::Left::of(project.as_ref());
    let lock = fs::read_to_string(root.join(drift_flow::LOCK))
        .ok()
        .map(|text| drift_flow::Lock::parse(&text).0);
    let listed = drift_flow::dependencies_on_disk(root, &left);
    let said = drift_flow::unrecorded_dependencies(&listed, lock.as_ref())
        .iter()
        .map(|one| format!("{}:{} {}", one.file, one.at.line + 1, one.name))
        .collect();
    (
        said,
        project.is_some_and(|project| project.unrecorded_blocks()),
    )
}

/// The packages the folder at `root`'s lock records as drift read them
/// that wait for a person's confirmation, by the capabilities the packs
/// ship with the folder's own over them. None where the packs are not
/// found; none at all where there is no lock.
fn waiting(root: &Path) -> Option<Vec<(String, Vec<String>)>> {
    let Ok(text) = fs::read_to_string(root.join(drift_flow::LOCK)) else {
        return Some(Vec::new());
    };
    let (lock, _) = drift_flow::Lock::parse(&text);
    let resources = crate::resources::find(
        &crate::resources::Asked::default(),
        |name| std::env::var(name).ok(),
        std::env::current_exe().ok().as_deref(),
    );
    let shipped = fs::read_to_string(resources.packs.join(drift_flow::CAPABILITIES_FILE)).ok()?;
    let (capabilities, _) = drift_flow::Capabilities::parse(&shipped);
    let capabilities = match fs::read_to_string(root.join(crate::check::ASSERTIONS))
        .ok()
        .and_then(|text| drift_flow::Project::parse(&text).ok())
    {
        Some(project) => capabilities.over(&project).0,
        None => capabilities,
    };
    Some(drift_flow::unconfirmed_in_lock(&lock, &capabilities))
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
            said: None,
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
    let (unrecorded, unrecorded_blocks) = new_packages(repo.root());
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
        unconfirmed: waiting(repo.root()),
        unrecorded,
        unrecorded_blocks,
    })
}

/// How the gate stands in the checkout `folder` is in: what `drift gate
/// status` says, for a window to show.
///
/// # Errors
///
/// When `folder` is in no checkout, or git cannot be asked.
pub fn of(folder: &Path) -> Result<Status, String> {
    look(&install::repo_at(Some(folder))?)
}

/// The same, with each commit never checked checked now against the
/// one before it, and what passes entered in the ledger: `drift gate
/// status --check`. Each commit says what its check came to
/// (`checked`, and `said` when it did not pass). It runs the engine,
/// and takes as long as a check does.
///
/// # Errors
///
/// As [`of`].
pub fn check_unchecked(folder: &Path) -> Result<Status, String> {
    let repo = install::repo_at(Some(folder))?;
    let mut status = look(&repo)?;
    check_now(&repo, &mut status)?;
    Ok(status)
}

fn check_now(repo: &Repo, status: &mut Status) -> Result<(), String> {
    for commit in &mut status.unchecked {
        let base = repo.first_parent(&commit.commit);
        let held = gate_check(repo, &commit.commit, base.as_deref());
        commit.checked = Some(held.exit);
        if !held.passed() {
            commit.said = Some(held.said);
        }
    }
    status.entries = ledger::read(&repo.common_dir()?).len();
    Ok(())
}

impl Status {
    /// How many commits are still not checked, or did not pass.
    #[must_use]
    pub fn left(&self) -> usize {
        self.unchecked
            .iter()
            .filter(|commit| commit.checked != Some(EXIT_CLEAN))
            .count()
    }

    /// Whether git runs the three hooks, and they are drift's.
    #[must_use]
    pub fn in_place(&self) -> bool {
        self.installed.is_some()
            && !self.away
            && self
                .hooks
                .iter()
                .all(|hook| hook.state == "drift" && hook.program_present)
    }

    /// Whether all is in place and nothing is unchecked.
    #[must_use]
    pub fn ok(&self) -> bool {
        self.in_place() && self.left() == 0
    }

    /// It as `drift gate status --json` writes it.
    #[must_use]
    pub fn json(&self) -> Value {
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
                .map(|commit| {
                    let mut said = json!({
                        "commit": commit.commit,
                        "subject": commit.subject,
                        "checked": commit.checked,
                    });
                    // What its check said, only where one did not pass.
                    if let Some(report) = &commit.said {
                        said["said"] = json!(report);
                    }
                    said
                }).collect::<Vec<_>>(),
            "checked_now": self.unchecked.iter()
                .filter(|commit| commit.checked == Some(EXIT_CLEAN))
                .map(|commit| commit.commit.clone())
                .collect::<Vec<_>>(),
            "ledger": self.entries,
            "unconfirmed_packages": self.unconfirmed.as_ref().map(Vec::len),
            "unrecorded_dependencies": self.unrecorded.len(),
            "new_packages": if self.unrecorded_blocks { "block" } else { "allow" },
            "exit": if self.ok() { EXIT_CLEAN } else { EXIT_BLOCKED },
        })
    }

    /// It as `drift gate status` prints it.
    #[must_use]
    pub fn text(&self) -> String {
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
        if let Some(waiting) = self
            .unconfirmed
            .as_ref()
            .filter(|waiting| !waiting.is_empty())
        {
            let _ = writeln!(
                text,
                "{} the lock records as drift read {} {} what a capability is, and nobody \
                 confirmed it: {} calls do not block until a person does (drift capabilities \
                 review).",
                match waiting.len() {
                    1 => "1 package".to_string(),
                    n => format!("{n} packages"),
                },
                if waiting.len() == 1 { "it" } else { "them" },
                if waiting.len() == 1 {
                    "reaches"
                } else {
                    "reach"
                },
                if waiting.len() == 1 { "its" } else { "their" },
            );
        }
        if self.unrecorded_blocks || !self.unrecorded.is_empty() {
            let _ = writeln!(
                text,
                "{}{}",
                match (self.unrecorded.len(), self.unrecorded_blocks) {
                    (0, _) => "New packages block, and every dependency the manifests list is \
                               recorded in .drift/effects.lock."
                        .to_string(),
                    (count, blocks) => format!(
                        "{} the manifests list {} not recorded in .drift/effects.lock{}: {}.",
                        match count {
                            1 => "1 dependency".to_string(),
                            n => format!("{n} dependencies"),
                        },
                        if count == 1 { "is" } else { "are" },
                        if blocks {
                            " (new packages block: a commit that adds one is refused)"
                        } else {
                            " (new packages do not block here: drift gate init holds them)"
                        },
                        self.unrecorded.join(", ")
                    ),
                },
                if self.unrecorded.is_empty() {
                    ""
                } else {
                    " Record them: drift capabilities sync, or drift capabilities record NAME \
                     --none"
                }
            );
        }
        text
    }
}

/// What `drift gate status --json` writes where there is no checkout
/// to have a gate: `repository` is null, and `problem` says why.
#[must_use]
pub fn no_repository(why: &str) -> Value {
    json!({
        "schema": SCHEMA,
        "drift": drift_kernel::version(),
        "repository": null,
        "problem": why,
        "ok": false,
        "in_place": false,
        "installed": null,
        "hooks": [],
        "unchecked": [],
        "exit": EXIT_BAD,
    })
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
    let repo = match install::repo_at(path.as_deref()) {
        Ok(repo) => repo,
        Err(why) => {
            eprintln!("drift gate: {why}");
            if as_json {
                // For a program: there is no checkout here, which is
                // not the gate failing.
                let mut text =
                    serde_json::to_string_pretty(&no_repository(&why)).unwrap_or_default();
                text.push('\n');
                print!("{text}");
            }
            return EXIT_BAD;
        }
    };
    let found = look(&repo).and_then(|mut status| {
        if check {
            check_now(&repo, &mut status)?;
            for commit in &status.unchecked {
                if let Some(said) = &commit.said {
                    eprintln!("drift gate: commit {}:", &commit.commit[..12]);
                    eprint!("{said}");
                }
            }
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
