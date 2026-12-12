//! What the gate has checked, written down: `drift/ledger` under git's
//! own folder (the one every worktree of the repository shares), a line
//! for each commit the gate let through. A line is only ever added:
//!
//! ```text
//! <commit> <base, or -> <judged by> <drift's version> <when> pass
//! ```
//!
//! `base` is the commit it was compared with (`-`: none, all of it was
//! new). `judged by` is what it was held to and what read it, with
//! dots between: a hash of the `.drift/flow.toml` and
//! `.drift/accepted.toml`; the first 16 digits of the digest of the
//! language packs ([`crate::resources::packs_digest`]); and `pinned`
//! where the owners whose seal counted were pinned from outside
//! (`--owners`, `DRIFT_OWNERS`). A drift before this one wrote the hash
//! alone, and reads a line of this one as it read its own. A line speaks for its commit
//! and for the commits that came with it since its base: a rebase or a
//! pull moves a branch over several commits at once, and the check of
//! where it lands is the check of them all. A commit on a branch that
//! no line speaks for got there round the gate.
//!
//! The ledger is a file in the working copy's `.git`: it says what this
//! gate saw, to whoever asks honestly. It is not proof: whoever can
//! commit can add a line. So a line judged with other packs than the
//! gate's, or under pinned owners, does not count for the gate
//! ([`Entry::counts`]); `drift gate status` and `pre-push` check what
//! is not pushed again whatever the lines say; and CI does not read it
//! (docs/gate.md).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::accepted::ACCEPTED;
use crate::breaks::fnv;
use crate::check::ASSERTIONS;
use crate::git::Repo;

/// One line: a commit the gate let through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The commit, by its hash.
    pub commit: String,
    /// The commit it was compared with; None when all of it was new.
    pub base: Option<String>,
    /// A hash of the assertions it was held to.
    pub assertions: String,
    /// The packs that read it, by the first 16 digits of their digest;
    /// None in a line of a drift that did not say.
    pub packs: Option<String>,
    /// Whether the owners whose seal counted were pinned from outside.
    pub pinned: bool,
    /// The drift that checked it.
    pub drift: String,
    /// When, RFC 3339 in UTC.
    pub at: String,
    /// What came of it: `pass`.
    pub result: String,
}

/// Where the ledger is, under git's own folder `git_dir`.
#[must_use]
pub fn path(git_dir: &Path) -> PathBuf {
    git_dir.join("drift/ledger")
}

/// Every line of the ledger that can be read; none if there is no
/// ledger yet.
#[must_use]
pub fn read(git_dir: &Path) -> Vec<Entry> {
    let Ok(text) = fs::read_to_string(path(git_dir)) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| {
            let words: Vec<&str> = line.split(' ').collect();
            let [commit, base, assertions, drift, at, result] = words.as_slice() else {
                return None;
            };
            let mut judged = assertions.split('.');
            let assertions = judged.next().unwrap_or_default();
            let packs = judged.next().map(str::to_string);
            let pinned = judged.any(|word| word == "pinned");
            Some(Entry {
                commit: (*commit).to_string(),
                base: (*base != "-").then(|| (*base).to_string()),
                assertions: assertions.to_string(),
                packs,
                pinned,
                drift: (*drift).to_string(),
                at: (*at).to_string(),
                result: (*result).to_string(),
            })
        })
        .collect()
}

/// What judged a commit: the packs that read it, and whether its
/// owners were pinned from outside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Judged {
    /// The packs, by [`crate::resources::packs_mark`].
    pub packs: String,
    /// Whether the owners whose seal counted were pinned from outside.
    pub pinned: bool,
}

impl Judged {
    /// As the gate judges: by the packs `packs` marks, under no pin.
    #[must_use]
    pub fn by_gate(packs: &str) -> Self {
        Self {
            packs: packs.to_string(),
            pinned: false,
        }
    }
}

impl Entry {
    /// Whether the line was written by this drift: then it says which
    /// packs judged the commit.
    fn ours(&self) -> bool {
        self.drift == drift_kernel::version() && self.packs.is_some()
    }

    /// Whether the line counts for a gate whose packs are `packs`
    /// ([`crate::resources::packs_mark`]): never under pinned owners;
    /// a line of this drift, only with the gate's packs; a line of
    /// another drift, as it stands (what that drift read is not known
    /// here, and what is not pushed is checked again).
    #[must_use]
    pub fn counts(&self, packs: &str) -> bool {
        !self.pinned && (!self.ours() || self.packs.as_deref() == Some(packs))
    }

    /// Whether the line says this drift, with the gate's packs and
    /// under no pin, let its commit through: what the hold takes as
    /// already checked.
    #[must_use]
    pub fn by_this_gate(&self, packs: &str) -> bool {
        self.result == "pass"
            && !self.pinned
            && self.ours()
            && self.packs.as_deref() == Some(packs)
    }
}

/// The lines of `entries` that count for a gate whose packs are
/// `packs` ([`Entry::counts`]).
#[must_use]
pub fn counting(entries: &[Entry], packs: &str) -> Vec<Entry> {
    entries
        .iter()
        .filter(|entry| entry.counts(packs))
        .cloned()
        .collect()
}

/// Whether the ledger holds `commit` as let through by this drift with
/// the packs `packs` marks, under no pin ([`Entry::by_this_gate`]). It
/// reads the file and asks git nothing: this is what a hook does
/// first.
#[must_use]
pub fn holds(git_dir: &Path, commit: &str, packs: &str) -> bool {
    read(git_dir)
        .iter()
        .any(|entry| entry.commit == commit && entry.by_this_gate(packs))
}

/// A hash of the assertions a check holds to: the two files' text.
#[must_use]
pub fn assertions_hash(flow: &str, accepted: &str) -> String {
    format!("{:016x}", fnv(&format!("{flow}\0{accepted}")))
}

/// The hash of the assertions `commit` carries.
#[must_use]
pub fn assertions_of(repo: &Repo, commit: &str) -> String {
    let text = |name: &str| {
        repo.git(&["cat-file", "blob", &format!("{commit}:{name}")])
            .unwrap_or_default()
    };
    assertions_hash(&text(ASSERTIONS), &text(ACCEPTED))
}

/// Enters `commit` as let through, compared with `base`, judged as
/// `judged` says. A commit already entered against the same base and
/// judged the same by this drift is not entered twice.
///
/// # Errors
///
/// When the ledger cannot be written.
pub fn enter(
    repo: &Repo,
    commit: &str,
    base: Option<&str>,
    judged: &Judged,
) -> Result<(), String> {
    let git_dir = repo.common_dir()?;
    if read(&git_dir).iter().any(|entry| {
        entry.commit == commit
            && entry.base.as_deref() == base
            && entry.ours()
            && entry.packs.as_deref() == Some(judged.packs.as_str())
            && entry.pinned == judged.pinned
    }) {
        return Ok(());
    }
    let line = format!(
        "{commit} {} {}.{}{} {} {} pass\n",
        base.unwrap_or("-"),
        assertions_of(repo, commit),
        judged.packs,
        if judged.pinned { ".pinned" } else { "" },
        drift_kernel::version(),
        now()
    );
    let path = path(&git_dir);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|why| format!("{}: {why}", folder.display()))?;
    }
    // One write at the end of the file: two gates at once each add a
    // whole line.
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut file| file.write_all(line.as_bytes()))
        .map_err(|why| format!("{}: {why}", path.display()))
}

/// Enters the commit `report` is of, if it is of a commit, of the whole
/// repository, and nothing new is broken: `drift check --commit`.
pub fn enter_checked(report: &crate::output::Report) {
    let (Some(commit), true) = (&report.commit, report.exit == crate::EXIT_CLEAN) else {
        return;
    };
    let folder = Path::new(&report.folder);
    let Some(repo) = Repo::discover(folder) else {
        return;
    };
    if fs::canonicalize(repo.root()).is_ok_and(|top| top == folder) {
        let base = report.base.as_ref().and_then(|base| base.commit.as_deref());
        let judged = Judged {
            packs: report.packs.mark(),
            pinned: report.seal.pinned,
        };
        if let Err(why) = enter(&repo, commit, base, &judged) {
            eprintln!("drift check: the ledger could not be written: {why}");
        }
    }
}

/// Every commit of the list `parents` is of that `from` comes after,
/// itself too.
fn before<'a>(parents: &HashMap<&'a str, &'a [String]>, from: &str) -> HashSet<&'a str> {
    let mut seen = HashSet::new();
    let mut next = vec![from];
    while let Some(commit) = next.pop() {
        let Some((known, its)) = parents.get_key_value(commit) else {
            continue;
        };
        if seen.insert(*known) {
            next.extend(its.iter().map(String::as_str));
        }
    }
    seen
}

/// The commits among `commits` (each with its parents, as `git rev-list
/// --parents` lists them) that no line of `entries` speaks for, in the
/// order given.
#[must_use]
pub fn unspoken(commits: &[(String, Vec<String>)], entries: &[Entry]) -> Vec<String> {
    let parents: HashMap<&str, &[String]> = commits
        .iter()
        .map(|(commit, parents)| (commit.as_str(), parents.as_slice()))
        .collect();
    let mut spoken: HashSet<&str> = HashSet::new();
    for entry in entries {
        let Some((commit, _)) = parents.get_key_value(entry.commit.as_str()) else {
            continue;
        };
        let not = entry
            .base
            .as_deref()
            .map(|base| before(&parents, base))
            .unwrap_or_default();
        spoken.extend(before(&parents, commit).difference(&not).copied());
        spoken.insert(commit);
    }
    commits
        .iter()
        .map(|(commit, _)| commit)
        .filter(|commit| !spoken.contains(commit.as_str()))
        .cloned()
        .collect()
}

/// The commits git lists for `range` (arguments of `git rev-list`),
/// newest first, each with its parents.
///
/// # Errors
///
/// When git cannot list them.
pub fn listed(repo: &Repo, range: &[String]) -> Result<Vec<(String, Vec<String>)>, String> {
    let mut input = range.join("\n");
    input.push('\n');
    let printed = repo.git_fed(
        &["rev-list", "--parents", "--topo-order", "--stdin"],
        &input,
    )?;
    Ok(printed
        .lines()
        .filter_map(|line| {
            let mut words = line.split(' ').map(str::to_string);
            let commit = words.next().filter(|commit| !commit.is_empty())?;
            Some((commit, words.collect()))
        })
        .collect())
}

/// Now, as RFC 3339 in UTC: `2026-12-09T10:00:00Z`.
#[must_use]
pub fn now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    rfc3339(seconds)
}

/// `seconds` since 1970 as RFC 3339 in UTC.
#[must_use]
pub fn rfc3339(seconds: u64) -> String {
    let days = seconds / 86_400;
    let rest = seconds % 86_400;
    // Days to a date in the calendar as it is now, counted from March so
    // that a leap day is the last of its year.
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(commit: &str, base: Option<&str>) -> Entry {
        Entry {
            commit: commit.into(),
            base: base.map(str::to_string),
            assertions: "0".into(),
            packs: None,
            pinned: false,
            drift: "0".into(),
            at: "0".into(),
            result: "pass".into(),
        }
    }

    fn commits(all: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
        all.iter()
            .map(|(commit, parents)| {
                (
                    (*commit).to_string(),
                    parents.iter().map(|parent| (*parent).to_string()).collect(),
                )
            })
            .collect()
    }

    #[test]
    fn dates_are_the_calendars() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339(1_796_810_645), "2026-12-09T10:04:05Z");
        assert_eq!(rfc3339(1_709_251_199), "2024-02-29T23:59:59Z");
    }

    #[test]
    fn a_line_speaks_for_its_commit_and_what_came_with_it_since_its_base() {
        // d - c - b - a, newest first; a is where the gate was put in.
        let all = commits(&[("d", &["c"]), ("c", &["b"]), ("b", &["a"])]);
        assert_eq!(unspoken(&all, &[]), ["d", "c", "b"]);
        // c was checked against a: b came with it. d was not.
        assert_eq!(unspoken(&all, &[entry("c", Some("a"))]), ["d"]);
        // d checked against c says nothing of c or b.
        assert_eq!(unspoken(&all, &[entry("d", Some("c"))]), ["c", "b"]);
        // Checked against itself, a commit is all the line speaks for.
        assert_eq!(unspoken(&all, &[entry("c", Some("c"))]), ["d", "b"]);
        // With nothing before it, all of it was new, and checked.
        assert!(unspoken(&all, &[entry("d", None)]).is_empty());
        // A line for a commit that is not listed speaks for none here.
        assert_eq!(unspoken(&all, &[entry("z", None)]), ["d", "c", "b"]);
    }

    #[test]
    fn a_line_counts_by_what_judged_it() {
        let git_dir =
            std::env::temp_dir().join(format!("drift-gate-ledger-{}", std::process::id()));
        let _ = fs::remove_dir_all(&git_dir);
        fs::create_dir_all(git_dir.join("drift")).unwrap();
        let version = drift_kernel::version();
        fs::write(
            path(&git_dir),
            format!(
                "a - 00ff 0.1.60 2026-12-09T10:00:00Z pass\n\
                 b a 00ff.aaaa {version} 2026-12-09T10:00:00Z pass\n\
                 c b 00ff.bbbb {version} 2026-12-09T10:00:00Z pass\n\
                 d c 00ff.aaaa.pinned {version} 2026-12-09T10:00:00Z pass\n\
                 e d 00ff.aaaa 0.0.1 2026-12-09T10:00:00Z pass\n\
                 not a line\n"
            ),
        )
        .unwrap();
        let entries = read(&git_dir);
        assert_eq!(entries.len(), 5);
        assert_eq!(entries[1].assertions, "00ff");
        assert_eq!(entries[1].packs.as_deref(), Some("aaaa"));
        assert!(entries[3].pinned && !entries[1].pinned);
        // For the list of what was checked: a line of another drift as
        // it stands; a line of this one only with the gate's packs;
        // none under a pin.
        let counted: Vec<String> = counting(&entries, "aaaa")
            .into_iter()
            .map(|entry| entry.commit)
            .collect();
        assert_eq!(counted, ["a", "b", "e"]);
        // For the hold: only what this drift judged with these packs.
        let held: Vec<bool> = ["a", "b", "c", "d", "e", "z"]
            .iter()
            .map(|commit| holds(&git_dir, commit, "aaaa"))
            .collect();
        assert_eq!(held, [false, true, false, false, false, false]);
        assert!(holds(&git_dir, "c", "bbbb"));
        let _ = fs::remove_dir_all(&git_dir);
    }

    #[test]
    fn a_merge_speaks_for_the_side_it_brought_in() {
        // m merges s (off a) into p; checked against p.
        let all = commits(&[("m", &["p", "s"]), ("s", &["a"]), ("p", &["a"])]);
        assert_eq!(unspoken(&all, &[entry("m", Some("p"))]), ["p"]);
    }
}
