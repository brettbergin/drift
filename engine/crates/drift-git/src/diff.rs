//! A file's changes as git shows them (`git diff`): read into hunks and
//! lines, and written back as a patch of one hunk or of some of its
//! lines, which is what staging less than a whole file is made of.

use serde::Serialize;

use crate::lines::within;

/// What a line of a hunk is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LineKind {
    /// The same on both sides.
    Context,
    /// Only on the new side.
    Added,
    /// Only on the old side.
    Removed,
}

/// One line of a hunk.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Line {
    /// Which side it is on.
    pub kind: LineKind,
    /// Its text, to show: without its line ending.
    pub text: String,
    /// Whether it is the last line of its file and has no line ending.
    pub no_newline: bool,
    /// The stretches of `text` that changed within the line, in bytes,
    /// in order: on a removed line what is gone, on an added line what
    /// came. Empty for a line that is not one of a pair (see
    /// [`FileDiff::mark_within`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub within: Vec<(usize, usize)>,
    /// Its text as git gave it, byte for byte, without the final line
    /// feed: what a patch is written from.
    #[serde(skip)]
    pub raw: Vec<u8>,
}

/// A stretch of a file that changed, with the lines around it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Hunk {
    /// The first line of the old side it covers, from 1.
    pub old_start: u32,
    /// How many lines of the old side it covers.
    pub old_count: u32,
    /// The first line of the new side it covers, from 1.
    pub new_start: u32,
    /// How many lines of the new side it covers.
    pub new_count: u32,
    /// What git says it is inside of: a function's first line.
    pub section: String,
    /// Its lines, in order.
    pub lines: Vec<Line>,
}

/// Which way a patch of some lines is meant to be put on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Onto what has none of the hunk's changes yet, to give it those
    /// lines' changes: staging.
    Forward,
    /// Backwards, off what has all of the hunk's changes, to take
    /// those lines' changes back: unstaging.
    Reverse,
}

/// The changes to one file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct FileDiff {
    /// The file, from the repository's top folder.
    pub path: String,
    /// What it was called, if it was renamed, or what it is a copy of.
    pub from: Option<String>,
    /// Everything git says of the file before its first hunk, as it
    /// said it: what a patch of the file starts with.
    pub header: String,
    /// Its hunks, in order.
    pub hunks: Vec<Hunk>,
    /// Whether it is not text, and so has no hunks to show.
    pub binary: bool,
    /// Whether git does not know the file yet. Its one hunk is then all
    /// of it, and it can only be staged whole.
    pub untracked: bool,
    /// Binary files have no rendered lines. Bind reviews to the bytes read.
    #[serde(skip)]
    pub binary_review: u64,
}

/// `patch` a line at a time, each with its line feed if it has one.
fn lines_of(patch: &[u8]) -> impl Iterator<Item = &[u8]> {
    patch.split_inclusive(|byte| *byte == b'\n')
}

fn text_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `line` without its line feed.
fn chomp(line: &[u8]) -> &[u8] {
    line.strip_suffix(b"\n").unwrap_or(line)
}

/// A count, or a start and a count, as a hunk's first line writes them:
/// `3` is line 3 and one line, `3,0` is none.
fn range(written: &str) -> Option<(u32, u32)> {
    match written.split_once(',') {
        Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
        None => Some((written.parse().ok()?, 1)),
    }
}

/// Reads a hunk's first line: `@@ -1,4 +1,5 @@ what it is in`.
fn hunk_start(line: &str) -> Option<Hunk> {
    let rest = line.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(" +")?;
    let (new, section) = rest.split_once(" @@")?;
    let (old_start, old_count) = range(old)?;
    let (new_start, new_count) = range(new)?;
    Some(Hunk {
        old_start,
        old_count,
        new_start,
        new_count,
        section: section.trim().to_string(),
        lines: Vec::new(),
    })
}

/// Reads a name git wrote in C-style quotes, as it does (even with
/// `core.quotepath=false`) for a name holding a `"`, a `\`, or a
/// control character: `"a\tb"`. Returns the name and what follows the
/// closing quote; None if `said` does not start with a quote or the
/// quote is never closed.
fn unquoted(said: &[u8]) -> Option<(Vec<u8>, &[u8])> {
    let mut rest = said.strip_prefix(b"\"")?;
    let mut name = Vec::new();
    loop {
        match *rest.first()? {
            b'"' => return Some((name, &rest[1..])),
            b'\\' => {
                let escaped = *rest.get(1)?;
                rest = &rest[2..];
                name.push(match escaped {
                    b'a' => 0x07,
                    b'b' => 0x08,
                    b't' => b'\t',
                    b'n' => b'\n',
                    b'v' => 0x0b,
                    b'f' => 0x0c,
                    b'r' => b'\r',
                    b'0'..=b'3' => {
                        let digits = rest.get(..2)?;
                        if !digits.iter().all(|digit| (b'0'..=b'7').contains(digit)) {
                            return None;
                        }
                        rest = &rest[2..];
                        ((escaped - b'0') << 6) | ((digits[0] - b'0') << 3) | (digits[1] - b'0')
                    }
                    other => other,
                });
            }
            byte => {
                name.push(byte);
                rest = &rest[1..];
            }
        }
    }
}

/// A name as it follows `rename from ` and the like: quoted or not.
fn name_said(said: &str) -> String {
    match unquoted(said.as_bytes()) {
        Some((name, b"")) => text_of(&name),
        _ => said.to_string(),
    }
}

/// A name after `+++ `: `b/x`, or `"b/x"` quoted. None for anything
/// else, such as `/dev/null`.
fn new_side(said: &str) -> Option<String> {
    if let Some((name, rest)) = unquoted(said.as_bytes()) {
        return (rest.is_empty())
            .then(|| name.strip_prefix(b"b/").map(text_of))
            .flatten();
    }
    said.strip_prefix("b/").map(str::to_string)
}

/// The file a `diff --git a/x b/x` line names, where both sides have
/// the same name: the line says it twice. Either side may be quoted.
fn named_twice(line: &str) -> Option<String> {
    if let Some(quoted) = line.strip_prefix("diff --git \"") {
        let (old, rest) =
            unquoted(format!("\"{quoted}").as_bytes()).map(|(name, rest)| (name, rest.to_vec()))?;
        let old = old.strip_prefix(b"a/")?.to_vec();
        let rest = rest.strip_prefix(b" ")?;
        let new = match unquoted(rest) {
            Some((name, b"")) => name,
            Some(_) => return None,
            None => rest.to_vec(),
        };
        let new = new.strip_prefix(b"b/")?;
        return (old == new).then(|| text_of(&old));
    }
    let rest = line.strip_prefix("diff --git a/")?;
    // "x b/x": twice the name, and " b/" between.
    let length = rest.len().checked_sub(3)? / 2;
    let (first, second) = (rest.get(..length)?, rest.get(length + 3..)?);
    (first == second && rest.get(length..length + 3)? == " b/").then(|| first.to_string())
}

impl Hunk {
    /// Its first line, for a patch.
    fn start(&self, old_count: u32, new_count: u32) -> String {
        let section = if self.section.is_empty() {
            String::new()
        } else {
            format!(" {}", self.section)
        };
        format!(
            "@@ -{},{old_count} +{},{new_count} @@{section}\n",
            self.old_start, self.new_start
        )
    }
}

/// Writes `line` to `patch` as a line of `kind`, saying after it that
/// it has no line ending if `unended`.
fn write_line(patch: &mut Vec<u8>, kind: LineKind, line: &Line, unended: bool) {
    patch.push(match kind {
        LineKind::Context => b' ',
        LineKind::Added => b'+',
        LineKind::Removed => b'-',
    });
    patch.extend_from_slice(&line.raw);
    patch.push(b'\n');
    if unended {
        patch.extend_from_slice(b"\\ No newline at end of file\n");
    }
}

/// How alike two lines are, as two numbers: the bytes of both that are
/// in words they share, and the bytes of both. Nothing of nothing for
/// two empty lines.
fn likeness(old: &str, new: &str) -> (u64, u64) {
    let (gone, come) = within(old, new);
    let covered = |marked: &[std::ops::Range<usize>]| -> usize {
        marked.iter().map(std::ops::Range::len).sum()
    };
    let all = old.len() + new.len();
    let shared = all - covered(&gone) - covered(&come);
    (shared as u64, all as u64)
}

/// The most pairs of lines that are each compared with each other to
/// find which are alike: a run with more is paired in order.
const MOST_COMPARED: usize = 1024;

/// Which of the lines `gone` stands in place of which of `came`: each
/// pair is the two most alike of those not yet paired, and of pairs as
/// alike as each other, the one whose lines are nearest in their order,
/// then the earliest. Lines with no word in common are not paired. A
/// run too long to compare each with each is paired in order.
fn pairs(lines: &[Line], gone: &[usize], came: &[usize]) -> Vec<(usize, usize)> {
    if gone.len().saturating_mul(came.len()) > MOST_COMPARED {
        return gone.iter().copied().zip(came.iter().copied()).collect();
    }
    // Each pair with something in common: how alike, and where.
    let mut scored: Vec<((u64, u64), usize, usize)> = Vec::new();
    for (from, old) in gone.iter().enumerate() {
        for (to, new) in came.iter().enumerate() {
            let alike = likeness(&lines[*old].text, &lines[*new].text);
            if alike.0 > 0 {
                scored.push((alike, from, to));
            }
        }
    }
    scored.sort_by(|a, b| {
        // a's share against b's, each a fraction: compared crosswise.
        (b.0.0 * a.0.1)
            .cmp(&(a.0.0 * b.0.1))
            .then(a.1.abs_diff(a.2).cmp(&b.1.abs_diff(b.2)))
            .then(a.1.cmp(&b.1))
    });
    let (mut old_taken, mut new_taken) = (vec![false; gone.len()], vec![false; came.len()]);
    let mut found = Vec::new();
    for (_, from, to) in scored {
        if !old_taken[from] && !new_taken[to] {
            old_taken[from] = true;
            new_taken[to] = true;
            found.push((gone[from], came[to]));
        }
    }
    found
}

impl FileDiff {
    /// Reads what `git diff` printed: the files it covers, in order.
    #[must_use]
    pub fn parse(patch: &[u8]) -> Vec<Self> {
        let mut files: Vec<Self> = Vec::new();
        // How many lines of each side the hunk being read still has to
        // come.
        let mut left = (0_u32, 0_u32);
        for line in lines_of(patch) {
            if line.starts_with(b"diff --git ") {
                let said = text_of(chomp(line));
                files.push(Self {
                    path: named_twice(&said).unwrap_or_default(),
                    header: text_of(line),
                    ..Self::default()
                });
                left = (0, 0);
                continue;
            }
            let Some(file) = files.last_mut() else {
                continue;
            };
            if left != (0, 0)
                && let Some(hunk) = file.hunks.last_mut()
            {
                let (kind, text) = match line.first() {
                    Some(b'+') => (LineKind::Added, &line[1..]),
                    Some(b'-') => (LineKind::Removed, &line[1..]),
                    Some(b' ') => (LineKind::Context, &line[1..]),
                    // A line with nothing on it, where something has
                    // taken the space off an empty line's front.
                    Some(b'\n') | None => (LineKind::Context, line),
                    Some(b'\\') => {
                        if let Some(last) = hunk.lines.last_mut() {
                            last.no_newline = true;
                        }
                        continue;
                    }
                    Some(_) => continue,
                };
                if kind != LineKind::Added {
                    left.0 = left.0.saturating_sub(1);
                }
                if kind != LineKind::Removed {
                    left.1 = left.1.saturating_sub(1);
                }
                let raw = chomp(text);
                hunk.lines.push(Line {
                    kind,
                    text: text_of(raw.strip_suffix(b"\r").unwrap_or(raw)),
                    no_newline: false,
                    within: Vec::new(),
                    raw: raw.to_vec(),
                });
                continue;
            }
            let said = text_of(chomp(line));
            if let Some(hunk) = hunk_start(&said) {
                left = (hunk.old_count, hunk.new_count);
                file.hunks.push(hunk);
            } else if line.starts_with(b"\\") {
                // The last line of the hunk before had no line ending.
                if let Some(last) = file.hunks.last_mut().and_then(|hunk| hunk.lines.last_mut()) {
                    last.no_newline = true;
                }
            } else if file.hunks.is_empty() {
                file.header.push_str(&text_of(line));
                // A copy is told as a rename is, where git is set to
                // find copies (`diff.renames=copies`).
                if let Some(from) = said
                    .strip_prefix("rename from ")
                    .or_else(|| said.strip_prefix("copy from "))
                {
                    file.from = Some(name_said(from));
                } else if let Some(to) = said
                    .strip_prefix("rename to ")
                    .or_else(|| said.strip_prefix("copy to "))
                {
                    file.path = name_said(to);
                } else if said.starts_with("Binary files ") || said == "GIT binary patch" {
                    file.binary = true;
                } else if let Some(new) = said.strip_prefix("+++ ").and_then(new_side)
                    && file.path.is_empty()
                {
                    file.path = new;
                }
            }
        }
        files
    }

    /// What a patch of some of the file's lines starts with. For a file
    /// that was renamed or copied that is not its own header, which
    /// would rename it again (or, put on backwards, back): a hunk
    /// changes lines of the file where it is now, and nothing else.
    fn in_place_header(&self) -> String {
        if self.from.is_none() {
            return self.header.clone();
        }
        let Some(new) = self.header.split_inclusive('\n').find_map(|line| {
            line.strip_prefix("+++ ")
                .map(|name| name.trim_end_matches(['\n', '\r']))
        }) else {
            return self.header.clone();
        };
        let old = match new.strip_prefix("\"b/") {
            Some(rest) => format!("\"a/{rest}"),
            None => format!("a/{}", new.strip_prefix("b/").unwrap_or(new)),
        };
        let mut header = String::new();
        for line in self.header.split_inclusive('\n') {
            if line.starts_with("diff --git ") {
                header.push_str(&format!("diff --git {old} {new}\n"));
            } else if line.starts_with("--- ") {
                header.push_str(&format!("--- {old}\n"));
            } else if [
                "similarity index ",
                "dissimilarity index ",
                "rename from ",
                "rename to ",
                "copy from ",
                "copy to ",
            ]
            .iter()
            .any(|said| line.starts_with(said))
            {
                continue;
            } else {
                header.push_str(line);
            }
        }
        header
    }

    /// A patch that makes hunk `hunk`'s changes and no others. None if
    /// there is no such hunk.
    #[must_use]
    pub fn patch(&self, hunk: usize) -> Option<Vec<u8>> {
        let hunk = self.hunks.get(hunk)?;
        let mut patch = self.in_place_header().into_bytes();
        patch.extend_from_slice(hunk.start(hunk.old_count, hunk.new_count).as_bytes());
        for line in &hunk.lines {
            write_line(&mut patch, line.kind, line, line.no_newline);
        }
        Some(patch)
    }

    /// A patch that makes the changes that are lines `lines` of hunk
    /// `hunk` (counting every line of the hunk, from 0) and leaves its
    /// other changes as they are, whichever way `direction` says that
    /// is. None if there is no such hunk, no lines are named, or one
    /// named is not there or is not a change.
    #[must_use]
    pub fn patch_of_lines(
        &self,
        hunk: usize,
        lines: &[usize],
        direction: Direction,
    ) -> Option<Vec<u8>> {
        let hunk = self.hunks.get(hunk)?;
        let chosen = |index: usize| lines.contains(&index);
        let all_changes = lines.iter().all(|index| {
            hunk.lines
                .get(*index)
                .is_some_and(|line| line.kind != LineKind::Context)
        });
        if lines.is_empty() || !all_changes {
            return None;
        }
        // A change that is not wanted is, to what the patch is put on,
        // either a line that is there (and so one that stays as it is)
        // or a line that is not (and so no line at all). Going
        // forward, what is there is the old side; going back, the new.
        let (stays, absent) = match direction {
            Direction::Forward => (LineKind::Removed, LineKind::Added),
            Direction::Reverse => (LineKind::Added, LineKind::Removed),
        };
        let mut written: Vec<(LineKind, &Line)> = Vec::new();
        for (index, line) in hunk.lines.iter().enumerate() {
            let kind = if line.kind == LineKind::Context || chosen(index) {
                line.kind
            } else if line.kind == stays {
                LineKind::Context
            } else {
                debug_assert_eq!(line.kind, absent);
                continue;
            };
            written.push((kind, line));
        }
        // A line with no line ending ends its file, so on each side of
        // the patch only the last line can be one. Leaving changes out
        // may have put lines after such a line on one side: it has an
        // ending there, and so is written as a change of its own, gone
        // as it is on one side and come as it is on the other.
        // With every change chosen the patch is the hunk's own, and
        // every line is written as git wrote it.
        let whole = written.len() == hunk.lines.len()
            && written
                .iter()
                .zip(&hunk.lines)
                .all(|(written, line)| written.0 == line.kind);
        let last = |not: LineKind| written.iter().rposition(|(kind, _)| *kind != not);
        let (last_old, last_new) = (last(LineKind::Added), last(LineKind::Removed));
        let mut body = Vec::new();
        let (mut old_count, mut new_count) = (0, 0);
        for (index, (kind, line)) in written.iter().enumerate() {
            let ends_old = line.no_newline && (whole || last_old == Some(index));
            let ends_new = line.no_newline && (whole || last_new == Some(index));
            if *kind != LineKind::Added {
                old_count += 1;
            }
            if *kind != LineKind::Removed {
                new_count += 1;
            }
            match kind {
                LineKind::Context if ends_old != ends_new => {
                    write_line(&mut body, LineKind::Removed, line, ends_old);
                    write_line(&mut body, LineKind::Added, line, ends_new);
                }
                LineKind::Context => write_line(&mut body, *kind, line, ends_old),
                LineKind::Removed => write_line(&mut body, *kind, line, ends_old),
                LineKind::Added => write_line(&mut body, *kind, line, ends_new),
            }
        }
        let mut patch = self.in_place_header().into_bytes();
        patch.extend_from_slice(hunk.start(old_count, new_count).as_bytes());
        patch.extend_from_slice(&body);
        Some(patch)
    }

    /// Marks what changed within each line that stands in place of
    /// another (`Line::within`).
    ///
    /// In each run of changed lines, a line that is gone is paired
    /// with the line that came that is most like it ([`pairs`]), and
    /// the words of each pair that differ are marked on both. Lines
    /// left over have no partner: they are new, or gone, whole. Lines
    /// with nothing in common are not paired, since the whole line is
    /// the change.
    pub fn mark_within(&mut self) {
        for hunk in &mut self.hunks {
            let lines = &mut hunk.lines;
            let mut at = 0;
            while at < lines.len() {
                if lines[at].kind == LineKind::Context {
                    at += 1;
                    continue;
                }
                let start = at;
                while at < lines.len() && lines[at].kind != LineKind::Context {
                    at += 1;
                }
                let of = |kind: LineKind| -> Vec<usize> {
                    (start..at)
                        .filter(|index| lines[*index].kind == kind)
                        .collect()
                };
                let (gone, came) = (of(LineKind::Removed), of(LineKind::Added));
                for (old, new) in pairs(lines, &gone, &came) {
                    let (marked_old, marked_new) = within(&lines[old].text, &lines[new].text);
                    let covered = |marked: &[std::ops::Range<usize>]| -> usize {
                        marked.iter().map(std::ops::Range::len).sum()
                    };
                    if covered(&marked_old) == lines[old].text.len()
                        && covered(&marked_new) == lines[new].text.len()
                    {
                        continue;
                    }
                    let places = |marked: Vec<std::ops::Range<usize>>| -> Vec<(usize, usize)> {
                        marked
                            .into_iter()
                            .map(|range| (range.start, range.end))
                            .collect()
                    };
                    lines[old].within = places(marked_old);
                    lines[new].within = places(marked_new);
                }
            }
        }
    }

    /// A file git does not know yet, as changes: every line of `text`
    /// is new.
    #[must_use]
    pub fn of_new_file(path: &str, text: &[u8]) -> Self {
        let mut diff = Self {
            path: path.to_string(),
            header: format!(
                "diff --git a/{path} b/{path}\nnew file mode 100644\n--- /dev/null\n+++ b/{path}\n"
            ),
            untracked: true,
            ..Self::default()
        };
        // Not text: nothing to show a line at a time.
        if text.iter().take(8000).any(|byte| *byte == 0) {
            use std::hash::{DefaultHasher, Hasher};
            let mut state = DefaultHasher::new();
            state.write(text);
            diff.binary_review = state.finish();
            diff.binary = true;
            return diff;
        }
        let lines: Vec<Line> = lines_of(text)
            .map(|line| {
                let raw = chomp(line);
                Line {
                    kind: LineKind::Added,
                    text: text_of(raw.strip_suffix(b"\r").unwrap_or(raw)),
                    no_newline: !line.ends_with(b"\n"),
                    within: Vec::new(),
                    raw: raw.to_vec(),
                }
            })
            .collect();
        if !lines.is_empty() {
            diff.hunks.push(Hunk {
                old_start: 0,
                old_count: 0,
                new_start: 1,
                new_count: u32::try_from(lines.len()).unwrap_or(u32::MAX),
                section: String::new(),
                lines,
            });
        }
        diff
    }
}
