//! A function's history: each version of a stretch of a file's lines,
//! newest first, through every commit that changed it.
//!
//! git follows the lines (`log -L`): through the commits that changed
//! any of them, and through a file's new name. Where they were all
//! written at once, in a file that commit added to or made, they may
//! have been moved there from another file, or from elsewhere in the
//! same one: the files the commit took lines out of are looked through
//! as its parent had them, for the lines as they were written, and if
//! they are there the history goes on from there. That is a guess, and
//! the version says so (`moved_from`). It is the one guess: what git
//! printed is read as it is.

use std::fs;

use serde::Serialize;

use crate::diff::{FileDiff, LineKind};
use crate::lines::{ChangedKind, changed};
use crate::log::{Commit, PART};
use crate::repo::Repo;
use crate::run::Error;
use crate::status::Change;

/// The most versions read of one stretch, in all.
const MOST_VERSIONS: usize = 300;
/// The most moves followed from one file to another.
const MOST_MOVES: usize = 8;

/// One line of a version.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct VersionLine {
    /// Its text, without its line ending.
    pub text: String,
    /// Whether it came with this version: written, or written again.
    pub came: bool,
}

/// Where a function was before it was moved.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Moved {
    /// The file, from the repository's top folder.
    pub path: String,
    /// Its first line there, from 0.
    pub line: u32,
}

/// The stretch as one commit left it, or as it is now and in no
/// commit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Version {
    /// The commit. None for the text as it is now, which is in none.
    pub commit: Option<Commit>,
    /// The file it was in, from the repository's top folder.
    pub path: String,
    /// Its first line there, from 0.
    pub line: u32,
    /// Its lines.
    pub lines: Vec<VersionLine>,
    /// How many lines this version took out.
    pub gone: u32,
    /// Whether this is where it was first written: there was none of
    /// it before.
    pub born: bool,
    /// Where it was before, if this version is where it was moved to.
    pub moved_from: Option<Moved>,
}

fn refused<T>(why: &str) -> Result<T, Error> {
    Err(Error::Refused(why.to_string()))
}

/// `text` a line at a time, as git counts lines.
fn lines_of(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    if text.ends_with('\n') || text.is_empty() {
        lines.pop();
    }
    lines
        .into_iter()
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

/// Lines `first` to `last` of `new`, from 0 and both counted, as they
/// were in `old`; None if all of them are new. `changes` is what
/// differs from `old` to `new`.
fn uncarried(changes: &[crate::Changed], first: u64, last: u64) -> Option<(u64, u64)> {
    let map = |line: u64, end: bool| -> Option<u64> {
        let mut shift: i64 = 0;
        for change in changes {
            let new_end = change.line + change.count;
            if line < change.line {
                break;
            }
            if line < new_end {
                return match change.kind {
                    // Written since: the line before it, or after.
                    ChangedKind::Added if end => change.old_line.checked_sub(1),
                    ChangedKind::Added => Some(change.old_line),
                    _ if end => Some(change.old_line + change.old_count - 1),
                    _ => Some(change.old_line),
                };
            }
            shift = (change.old_line + change.old_count) as i64 - new_end as i64;
        }
        Some((line as i64 + shift).max(0) as u64)
    };
    let (start, end) = (map(first, false)?, map(last, true)?);
    (start <= end).then_some((start, end))
}

/// Where in `text` the lines of `wanted` are, as nearly as can be
/// told: a line the same as its first (spaces aside), with the most of
/// the rest the same after it, at least half. `name`, if given, must
/// be in that first line.
fn found_in(text: &str, wanted: &[String], name: Option<&str>) -> Option<(u32, usize)> {
    let first = wanted.first()?.trim();
    if first.len() < 3 || name.is_some_and(|name| !first.contains(name)) {
        return None;
    }
    let lines = lines_of(text);
    let mut best: Option<(u32, usize)> = None;
    for (at, line) in lines.iter().enumerate() {
        if line.trim() != first {
            continue;
        }
        let same = wanted
            .iter()
            .zip(&lines[at..])
            .filter(|(want, line)| want.trim() == line.trim())
            .count();
        if same * 2 >= wanted.len() && best.is_none_or(|(_, most)| same > most) {
            best = Some((at as u32, same));
        }
    }
    best
}

/// Reads what `log -L` printed when told [`LINE_LOG`]: a commit, and
/// what it did to the lines, at a time. A commit that did nothing to
/// them that can be shown (a merge, as git simplifies it) is left out.
fn versions_of(printed: &[u8]) -> Vec<Version> {
    let printed = String::from_utf8_lossy(printed);
    printed
        .split(RECORD)
        .filter_map(|record| {
            let mut parts = record.splitn(8, PART);
            let id = parts.next().filter(|id| !id.is_empty())?.to_string();
            let words = |text: &str, between: &str| -> Vec<String> {
                text.split(between)
                    .filter(|word| !word.is_empty())
                    .map(str::to_string)
                    .collect()
            };
            let commit = Commit {
                id,
                parents: words(parts.next()?, " "),
                author: parts.next()?.to_string(),
                email: parts.next()?.to_string(),
                time: parts.next()?.parse().unwrap_or(0),
                refs: words(parts.next()?, ", "),
                subject: parts.next()?.to_string(),
            };
            let patch = parts.next().unwrap_or_default();
            let file = FileDiff::parse(patch.trim_start_matches('\n').as_bytes())
                .into_iter()
                .find(|file| !file.hunks.is_empty())?;
            let first = file.hunks.first()?;
            let born = file.hunks.iter().all(|hunk| hunk.old_count == 0);
            let mut version = Version {
                commit: Some(commit),
                path: file.path.clone(),
                line: first.new_start.saturating_sub(1),
                born,
                ..Version::default()
            };
            for line in file.hunks.iter().flat_map(|hunk| &hunk.lines) {
                match line.kind {
                    LineKind::Removed => version.gone += 1,
                    kind => version.lines.push(VersionLine {
                        text: line.text.clone(),
                        came: kind == LineKind::Added,
                    }),
                }
            }
            Some(version)
        })
        .collect()
}

/// What separates one commit from the next in what `log -L` is told to
/// print: it is printed before each.
const RECORD: char = '\u{1e}';
/// What `log -L` is told to print for each commit, before what it did.
const LINE_LOG: &str = "--format=%x1e%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%D%x1f%s%x1f";

impl Repo {
    /// The versions of lines `first` to `last` (from 0, both counted)
    /// of the file at `path` (from the repository's top folder), newest
    /// first: as `text` has them now if it is given, else as the file
    /// on disk does, and then as each commit that changed them left
    /// them. `name` is what the lines define, if it is known: a move
    /// from another file is believed only if its first line has it.
    ///
    /// The lines are found in the last commit by comparing the text
    /// with it; if they are not as it has them, the text is the newest
    /// version, with no commit. Lines all written since have only that.
    pub fn history_of(
        &self,
        path: &str,
        first: u32,
        last: u32,
        text: Option<&str>,
        name: Option<&str>,
    ) -> Result<Vec<Version>, Error> {
        if first > last {
            return refused("a stretch of lines ends where it starts or after");
        }
        if path.is_empty() || path.starts_with('-') || path.contains('\n') {
            return refused(&format!("{path:?} is not the name of a file"));
        }
        let now = match text {
            Some(text) => text.to_string(),
            None => fs::read_to_string(self.root().join(path))
                .map_err(|error| Error::Unreadable(format!("{path}: {error}")))?,
        };
        let now_lines = lines_of(&now);
        let shown = |lines: &[&str]| -> Vec<String> {
            lines.iter().map(|line| (*line).to_string()).collect()
        };
        let stretch: Vec<String> = shown(
            now_lines
                .get(first as usize..=(last as usize).min(now_lines.len().saturating_sub(1)))
                .unwrap_or_default(),
        );
        let committed = self
            .blob(&format!("HEAD:{path}"))
            .ok()
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        let mut versions = Vec::new();
        let Some(committed) = committed else {
            // Not in the last commit: all of it is new.
            versions.push(Version {
                commit: None,
                path: path.to_string(),
                line: first,
                lines: stretch
                    .into_iter()
                    .map(|text| VersionLine { text, came: true })
                    .collect(),
                born: true,
                ..Version::default()
            });
            return Ok(versions);
        };
        let changes = changed(&committed, &now);
        let then = uncarried(&changes, u64::from(first), u64::from(last));
        let committed_lines = lines_of(&committed);
        let committed_stretch: Vec<&str> = then
            .and_then(|(start, end)| committed_lines.get(start as usize..=end as usize))
            .unwrap_or_default()
            .to_vec();
        let stretch_refs: Vec<&str> = stretch.iter().map(String::as_str).collect();
        if committed_stretch != stretch_refs {
            // What differs between the two, inside the stretch.
            let (before, after) = (
                committed_stretch.join("\n") + "\n",
                stretch_refs.join("\n") + "\n",
            );
            let inside = changed(&before, &after);
            let mut lines: Vec<VersionLine> = stretch
                .iter()
                .map(|text| VersionLine {
                    text: text.clone(),
                    came: then.is_none(),
                })
                .collect();
            let mut gone = 0;
            if then.is_some() {
                for change in &inside {
                    if change.kind != ChangedKind::Added {
                        gone += change.old_count as u32;
                    }
                    for line in change.line..change.line + change.count {
                        if let Some(line) = lines.get_mut(line as usize) {
                            line.came = true;
                        }
                    }
                }
            }
            versions.push(Version {
                commit: None,
                path: path.to_string(),
                line: first,
                lines,
                gone,
                born: then.is_none(),
                ..Version::default()
            });
        }
        let Some((start, end)) = then else {
            return Ok(versions);
        };
        let mut at = (
            "HEAD".to_string(),
            path.to_string(),
            start as u32,
            end as u32,
        );
        let mut moves = 0;
        loop {
            let (revision, file, start, end) = &at;
            let range = format!("-L{},{}:{file}", start + 1, end + 1);
            let most = format!(
                "--max-count={}",
                MOST_VERSIONS.saturating_sub(versions.len())
            );
            let printed = self.run(&[
                "-c",
                "core.quotePath=false",
                "-c",
                "diff.noprefix=false",
                "-c",
                "diff.mnemonicPrefix=false",
                "log",
                "--no-ext-diff",
                "--no-color",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                LINE_LOG,
                &most,
                &range,
                revision,
            ])?;
            let found = versions_of(&printed);
            let Some(oldest) = found.last().cloned() else {
                break;
            };
            versions.extend(found);
            if !oldest.born || moves >= MOST_MOVES || versions.len() >= MOST_VERSIONS {
                break;
            }
            let Some(moved) = self.moved_from(&oldest, name)? else {
                break;
            };
            moves += 1;
            let length = oldest.lines.len() as u32;
            let parent = oldest
                .commit
                .as_ref()
                .and_then(|commit| commit.parents.first().cloned())
                .unwrap_or_default();
            let last_line = moved.line + length.saturating_sub(1);
            if let Some(version) = versions.last_mut() {
                version.born = false;
                version.moved_from = Some(moved.clone());
            }
            // The lines it took up there, as far as the file goes.
            let there = self
                .blob(&format!("{parent}:{}", moved.path))
                .map(|bytes| lines_of(&String::from_utf8_lossy(&bytes)).len() as u32)
                .unwrap_or(0);
            at = (
                parent,
                moved.path,
                moved.line,
                last_line.min(there.saturating_sub(1)),
            );
        }
        Ok(versions)
    }

    /// Where the lines of `version`, which its commit wrote all at
    /// once, were before it: in a file the commit took lines out of, as
    /// its parent had it. None if they are in none of them.
    fn moved_from(&self, version: &Version, name: Option<&str>) -> Result<Option<Moved>, Error> {
        let Some(commit) = &version.commit else {
            return Ok(None);
        };
        let Some(parent) = commit.parents.first() else {
            return Ok(None);
        };
        let shown = self.show(&commit.id)?;
        let mut paths: Vec<String> = shown
            .files
            .into_iter()
            .filter(|file| file.change != Change::Added)
            .map(|file| file.from.unwrap_or(file.path))
            .collect();
        paths.sort();
        paths.dedup();
        let wanted: Vec<String> = version.lines.iter().map(|line| line.text.clone()).collect();
        let mut best: Option<(Moved, usize)> = None;
        for (path, bytes) in self.texts_at(parent, &paths)? {
            let text = String::from_utf8_lossy(&bytes);
            if let Some((line, same)) = found_in(&text, &wanted, name)
                && best.as_ref().is_none_or(|(_, most)| same > *most)
            {
                best = Some((Moved { path, line }, same));
            }
        }
        Ok(best.map(|(moved, _)| moved))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_go_back_to_where_they_were_before_what_was_written_above_them() {
        let old = "a\nb\nc\nd\n";
        let new = "x\ny\na\nb\nc changed\nd\n";
        let changes = changed(old, new);
        assert_eq!(uncarried(&changes, 2, 5), Some((0, 3)));
        assert_eq!(uncarried(&changes, 0, 1), None, "written since");
    }

    #[test]
    fn a_moved_function_is_found_by_its_first_line_and_most_of_the_rest() {
        let text = "import os\n\ndef handle(x):\n    y = x\n    return y\n";
        let wanted: Vec<String> = ["def handle(x):", "    y = x + 1", "    return y"]
            .iter()
            .map(|line| (*line).to_string())
            .collect();
        assert_eq!(found_in(text, &wanted, Some("handle")), Some((2, 2)));
        assert_eq!(found_in(text, &wanted, Some("other")), None);
        let little: Vec<String> = vec!["}".to_string()];
        assert_eq!(
            found_in("}\n", &little, None),
            None,
            "too little to know it by"
        );
    }
}
