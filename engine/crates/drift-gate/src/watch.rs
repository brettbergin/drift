//! The working tree, checked as an agent works: `drift-check agent watch`
//! and the MCP tool `drift_live` (docs/agent.md, Live check).
//!
//! It sees every write, whatever tool or agent made it (an editor, a
//! shell's `cat > x.py`, `sed -i`, a script), because it reads the files
//! on disk and not the events of one agent. It reports and never blocks
//! or undoes: a write is on disk before anything can look at it. What
//! holds is still the commit check, the push check, and CI.
//!
//! What it says is the working tree, tracked and new files together,
//! against the last commit (HEAD), as `drift check --base HEAD` says it.

use std::fs;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::breaks::Status;
use crate::check::{self, Options};
use crate::git::Repo;

/// Where the watcher writes what it last found, under git's own folder.
pub const LIVE: &str = "drift/live.json";

/// The working tree checked now against HEAD, as one JSON answer:
/// `decision` is `clean`, `broken` (a new break of a rule), or
/// `unknown` (the check could not say, or did not read everything).
#[must_use]
pub fn live(repo: &Repo) -> Value {
    let head = repo.commit_of("HEAD").ok();
    let options = Options {
        path: Some(repo.root().to_path_buf()),
        base: head.clone(),
        ..Options::default()
    };
    let at = now();
    let Some(head) = head else {
        return json!({"schema":1,"decision":"unknown","reason":"no commit to compare with","at":at});
    };
    let report = match check::run(&options) {
        Ok((report, _)) => report,
        Err(why) => {
            return json!({"schema":1,"decision":"unknown","revision":head,"reason":why.0,"at":at});
        }
    };
    let findings: Vec<Value> = report
        .breaks
        .iter()
        .filter(|broken| broken.status == Status::Blocking)
        .take(100)
        .map(|broken| {
            json!({"rule":broken.requirement,"path":broken.file,"line":broken.line,
                "said":broken.said,"confidence":broken.evidence["confidence"]})
        })
        .collect();
    let not_checked = report
        .left_out
        .as_ref()
        .map(|left| left.not_checked().len())
        .unwrap_or_default();
    let decision = if report.exit == crate::EXIT_BLOCKED {
        "broken"
    } else if report.exit != crate::EXIT_CLEAN || report.truncated || !report.problems.is_empty() {
        "unknown"
    } else {
        "clean"
    };
    let reason = match decision {
        "broken" if findings.is_empty() => {
            "the rules or what is accepted changed without an owner's seal, or a package is not recorded: run drift check"
        }
        "broken" => {
            "a change in the working tree breaks a rule: use the sanctioned way the rule names"
        }
        "unknown" => "the check could not say for all of the working tree: run drift check",
        _ => "nothing new is broken",
    };
    json!({"schema":1,"decision":decision,"reason":reason,"revision":head,"at":at,
        "findings":findings,"not_sure":report.not_sure.len(),"not_checked":not_checked})
}

/// What the working tree is now, as a value that changes when any file
/// in it does: HEAD, then each changed or new file with its size and
/// time. Ignored files are not in it.
fn state(repo: &Repo) -> Option<String> {
    let head = repo.commit_of("HEAD").unwrap_or_default();
    let listed = repo
        .git(&["status", "--porcelain=v1", "-z", "--untracked-files=all"])
        .ok()?;
    let mut said = head;
    for entry in listed.split('\0').filter(|entry| entry.len() > 3) {
        let path = &entry[3..];
        said.push('\n');
        said.push_str(entry);
        if let Ok(info) = fs::metadata(repo.root().join(path)) {
            let modified = info
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|time| time.as_nanos())
                .unwrap_or_default();
            said.push_str(&format!(" {} {modified}", info.len()));
        }
    }
    Some(said)
}

fn now() -> String {
    crate::ledger::now()
}

/// Writes `answer` where `drift-check agent watch` keeps it, beside and
/// moved over, so that a reader never sees half of it.
fn keep(repo: &Repo, answer: &Value) {
    let Ok(git_dir) = repo.common_dir() else {
        return;
    };
    let path = git_dir.join(LIVE);
    if let Some(folder) = path.parent() {
        let _ = fs::create_dir_all(folder);
    }
    let beside = path.with_extension(format!("json.{}", std::process::id()));
    if fs::write(&beside, format!("{answer}\n")).is_ok() {
        let _ = fs::rename(&beside, &path);
    }
}

const USAGE: &str = "\
drift-check agent watch: check the working tree against HEAD each time a
file in it changes, whatever wrote it, and say so. It reports and never
blocks or undoes a write; the commit check, the push check and CI hold.

Usage: drift-check agent watch [--interval SECONDS] [--once]

Each answer is one line of JSON on standard output, written only when it
changes, and kept in .git/drift/live.json for any agent to read:
  {\"decision\": \"clean\" | \"broken\" | \"unknown\", \"findings\": [...], ...}

  --interval S   how often the files are looked at (default 2)
  --once         check once, print, keep, and stop (exit 1 when broken)
";

/// `drift-check agent watch ...`.
#[must_use]
pub fn main(args: &[String]) -> i32 {
    let mut interval = Duration::from_secs(2);
    let mut once = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--once" => once = true,
            "--interval" => match args.next().and_then(|value| value.parse::<f64>().ok()) {
                Some(seconds) if seconds > 0.0 && seconds <= 3600.0 => {
                    interval = Duration::from_secs_f64(seconds);
                }
                _ => {
                    eprintln!("drift-check agent watch: --interval takes seconds, above 0");
                    return crate::EXIT_BAD;
                }
            },
            "-h" | "--help" => {
                print!("{USAGE}");
                return crate::EXIT_CLEAN;
            }
            other => {
                eprintln!("drift-check agent watch: {other} is not an option\n\n{USAGE}");
                return crate::EXIT_BAD;
            }
        }
    }
    let Some(repo) = Repo::discover(Path::new(".")) else {
        eprintln!("drift-check agent watch: not in a git repository");
        return crate::EXIT_BAD;
    };
    let mut seen: Option<String> = None;
    let mut said: Option<Value> = None;
    loop {
        let now = state(&repo);
        if once || now.is_none() || now != seen {
            let answer = live(&repo);
            // Only what was found, not when, decides whether it is said
            // again.
            let mut found = answer.clone();
            found["at"] = Value::Null;
            if said.as_ref() != Some(&found) {
                println!("{answer}");
                keep(&repo, &answer);
                said = Some(found);
            }
            seen = now;
            if once {
                return match answer["decision"].as_str() {
                    Some("clean") => crate::EXIT_CLEAN,
                    Some("broken") => crate::EXIT_BLOCKED,
                    _ => crate::EXIT_BAD,
                };
            }
        }
        std::thread::sleep(interval);
    }
}
