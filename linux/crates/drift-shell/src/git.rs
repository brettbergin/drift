//! What git's answers say, read for the Linux shell's git views: the
//! changes panel (`git.status`), a file's changes (`git.diff`), blame
//! (`git.blame`), the log (`git.log`, `git.show`), the branch, stash and
//! worktree pickers, and the status line's word on a fetch, pull, or push
//! (`git.poll`'s progress events). The engine's JSON is read here, with no
//! GTK, so it is tested with plain `cargo test`.

use serde_json::Value;

/// What the changes panel says while `git.enabled` is false, as the Mac's
/// does.
pub const TURNED_OFF: &str = "git is turned off in the settings";

/// Whether `command` needs git, and so is off while `git.enabled` is
/// false: every Git command but Show Changes (whose panel says git is
/// off), and Flow's that compare with a commit or ask when a path came
/// in. The Mac's `validateMenuItem`, where each needs `gitStatus`, which
/// is nil with git off.
#[must_use]
pub fn needs_git(command: &str) -> bool {
    (command.starts_with("git.") && command != "git.changes")
        || matches!(
            command,
            "flow.changed" | "flow.changed_since" | "flow.origin"
        )
}

/// Where the checkout is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Head {
    /// The commit checked out, whole. None before the first commit.
    pub commit: Option<String>,
    /// The branch checked out. None when a commit is checked out alone.
    pub branch: Option<String>,
    /// The branch it follows, as `origin/main`.
    pub upstream: Option<String>,
    /// Commits here that the branch it follows has not.
    pub ahead: u64,
    /// Commits there that are not here.
    pub behind: u64,
}

impl Head {
    /// What the status line says of it: `main`, `main ↑2 ↓1`,
    /// `detached at 1a2b3c4`, `no commits yet`.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut said = match (&self.branch, &self.commit) {
            (Some(branch), _) => branch.clone(),
            (None, Some(commit)) => format!("detached at {}", short(commit)),
            (None, None) => "no commits yet".to_owned(),
        };
        if self.ahead > 0 {
            said.push_str(&format!(" \u{2191}{}", self.ahead));
        }
        if self.behind > 0 {
            said.push_str(&format!(" \u{2193}{}", self.behind));
        }
        said
    }
}

/// What happened to a file, on one side, in a word and a letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Its text changed.
    Modified,
    /// It is new.
    Added,
    /// It is gone.
    Deleted,
    /// It has a new name.
    Renamed,
    /// It is a copy of another.
    Copied,
    /// It became another kind of thing: a file, a link.
    TypeChanged,
    /// Two branches changed it and git could not put them together.
    Unmerged,
    /// git does not know it.
    Untracked,
}

impl Kind {
    fn from_word(word: &str) -> Option<Self> {
        Some(match word {
            "modified" => Self::Modified,
            "added" => Self::Added,
            "deleted" => Self::Deleted,
            "renamed" => Self::Renamed,
            "copied" => Self::Copied,
            "type_changed" => Self::TypeChanged,
            "unmerged" => Self::Unmerged,
            "untracked" => Self::Untracked,
            _ => return None,
        })
    }

    /// The letter beside the file, as `git status --short` has it.
    #[must_use]
    pub fn letter(self) -> char {
        match self {
            Self::Modified => 'M',
            Self::Added => 'A',
            Self::Deleted => 'D',
            Self::Renamed => 'R',
            Self::Copied => 'C',
            Self::TypeChanged => 'T',
            Self::Unmerged => 'U',
            Self::Untracked => '?',
        }
    }

    /// The tree's mark color it is drawn in: `added`, `modified`, or
    /// `deleted`.
    #[must_use]
    pub fn color(self) -> &'static str {
        match self {
            Self::Added | Self::Untracked | Self::Copied => "added",
            Self::Deleted | Self::Unmerged => "deleted",
            Self::Modified | Self::Renamed | Self::TypeChanged => "modified",
        }
    }
}

/// One file in a section of the changes panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    /// From the repository's top folder.
    pub path: String,
    /// What it was called, if renamed or copied.
    pub from: Option<String>,
    /// What happened to it on this side.
    pub kind: Kind,
}

impl File {
    /// Its name, the last part of its path.
    #[must_use]
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    /// The folder it is in, from the top; empty at the top.
    #[must_use]
    pub fn folder(&self) -> &str {
        self.path.rfind('/').map_or("", |slash| &self.path[..slash])
    }
}

/// How the repository stands, in the changes panel's sections.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Whether the folder is in a repository at all.
    pub repository: bool,
    /// The repository's top folder.
    pub root: String,
    /// Where the checkout is.
    pub head: Head,
    /// In conflict, which neither stage nor commit until settled.
    pub conflicted: Vec<File>,
    /// What is staged: the index against the last commit.
    pub staged: Vec<File>,
    /// What is not: the folder against the index, new files too.
    pub unstaged: Vec<File>,
}

impl Changes {
    /// `git.status`'s answer, read.
    #[must_use]
    pub fn new(status: &Value) -> Self {
        let text =
            |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
        let number = |value: &Value, key: &str| value.get(key).and_then(Value::as_u64).unwrap_or(0);
        let head = status.get("head").unwrap_or(&Value::Null);
        let mut changes = Self {
            repository: status
                .get("repository")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            root: text(status, "root").unwrap_or_default(),
            head: Head {
                commit: text(head, "commit"),
                branch: text(head, "branch"),
                upstream: text(head, "upstream"),
                ahead: number(head, "ahead"),
                behind: number(head, "behind"),
            },
            ..Self::default()
        };
        for entry in status
            .get("entries")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(path) = text(entry, "path") else {
                continue;
            };
            let from = text(entry, "from");
            let side = |key: &str| {
                entry
                    .get(key)
                    .and_then(Value::as_str)
                    .and_then(Kind::from_word)
            };
            let file = |kind| File {
                path: path.clone(),
                from: from.clone(),
                kind,
            };
            if entry
                .get("conflicted")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                changes.conflicted.push(file(Kind::Unmerged));
                continue;
            }
            // git has both sides of a file it does not know as untracked:
            // it is not staged.
            if let Some(kind) = side("index").filter(|kind| *kind != Kind::Untracked) {
                changes.staged.push(file(kind));
            }
            if let Some(kind) = side("worktree") {
                changes.unstaged.push(file(kind));
            }
        }
        for list in [
            &mut changes.conflicted,
            &mut changes.staged,
            &mut changes.unstaged,
        ] {
            list.sort_by(|a, b| a.path.cmp(&b.path));
        }
        changes
    }

    /// Where the checkout is, in a few words for the status line, as
    /// the Mac says it (`Git.Status.summary`): the branch, how far it
    /// is from the one it follows, and how much has changed, as `main,
    /// 2 ahead, 1 conflict, 3 changed`. None outside a repository.
    #[must_use]
    pub fn status_summary(&self) -> Option<String> {
        if !self.repository {
            return None;
        }
        let mut parts = vec![match (&self.head.branch, &self.head.commit) {
            (Some(branch), _) => branch.clone(),
            (None, commit) => format!("at {}", short(commit.as_deref().unwrap_or(""))),
        }];
        if self.head.commit.is_none() {
            parts.push("no commits yet".to_owned());
        }
        if self.head.ahead > 0 {
            parts.push(format!("{} ahead", self.head.ahead));
        }
        if self.head.behind > 0 {
            parts.push(format!("{} behind", self.head.behind));
        }
        match self.conflicted.len() {
            0 => {}
            1 => parts.push("1 conflict".to_owned()),
            n => parts.push(format!("{n} conflicts")),
        }
        // A file with some changes staged and some not is one changed.
        let mut changed: Vec<&str> = self
            .conflicted
            .iter()
            .chain(&self.staged)
            .chain(&self.unstaged)
            .map(|file| file.path.as_str())
            .collect();
        changed.sort_unstable();
        changed.dedup();
        if !changed.is_empty() {
            parts.push(format!("{} changed", changed.len()));
        }
        Some(parts.join(", "))
    }

    /// Whether nothing has changed.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.conflicted.is_empty() && self.staged.is_empty() && self.unstaged.is_empty()
    }
}

/// What a line of a hunk is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    /// The same on both sides.
    Context,
    /// Only on the new side.
    Added,
    /// Only on the old side.
    Removed,
}

/// One line of a hunk, with its numbers on each side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    /// Which side it is on.
    pub kind: LineKind,
    /// Its text, without its line ending.
    pub text: String,
    /// Its number on the old side, from 1; none for an added line.
    pub old: Option<u64>,
    /// On the new side; none for a removed line.
    pub new: Option<u64>,
    /// What changed within it, in characters (not bytes): drawn stronger.
    pub within: Vec<(usize, usize)>,
    /// What each stretch of it is in its file's language, in characters,
    /// with the role's name: none until the diff is colored
    /// (`diff_colors::color`).
    pub colors: Vec<(usize, usize, String)>,
}

/// A stretch that changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    /// `@@ -1,3 +1,4 @@ fn main`, as git heads it.
    pub header: String,
    /// Its lines, in order.
    pub lines: Vec<DiffLine>,
    /// Its first line on the new side, from 1 (0 for a hunk of a file
    /// with no lines now).
    pub new_start: u64,
}

/// A file's changes, one side of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diff {
    /// Identity of this reviewed side of the file.
    pub review: Option<String>,
    /// The file, from the repository's top folder.
    pub path: String,
    /// Its hunks, in order.
    pub hunks: Vec<Hunk>,
    /// Not text: nothing to show.
    pub binary: bool,
    /// git does not know it yet: it can only be staged whole.
    pub untracked: bool,
}

impl Diff {
    /// `git.diff`'s answer, read.
    #[must_use]
    pub fn new(diff: &Value) -> Self {
        let number = |value: &Value, key: &str| value.get(key).and_then(Value::as_u64).unwrap_or(0);
        let hunks = diff
            .get("hunks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|hunk| {
                let (old_start, old_count) = (number(hunk, "old_start"), number(hunk, "old_count"));
                let (new_start, new_count) = (number(hunk, "new_start"), number(hunk, "new_count"));
                let section = hunk.get("section").and_then(Value::as_str).unwrap_or("");
                let mut header = format!("@@ -{old_start},{old_count} +{new_start},{new_count} @@");
                if !section.is_empty() {
                    header.push(' ');
                    header.push_str(section);
                }
                let (mut old, mut new) = (old_start, new_start);
                let lines = hunk
                    .get("lines")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|line| {
                        let kind = match line.get("kind").and_then(Value::as_str) {
                            Some("added") => LineKind::Added,
                            Some("removed") => LineKind::Removed,
                            _ => LineKind::Context,
                        };
                        let text = line
                            .get("text")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                        let (old_number, new_number) = match kind {
                            LineKind::Context => {
                                old += 1;
                                new += 1;
                                (Some(old - 1), Some(new - 1))
                            }
                            LineKind::Removed => {
                                old += 1;
                                (Some(old - 1), None)
                            }
                            LineKind::Added => {
                                new += 1;
                                (None, Some(new - 1))
                            }
                        };
                        let within = line
                            .get("within")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .filter_map(|pair| {
                                let start = pair.get(0)?.as_u64()? as usize;
                                let end = pair.get(1)?.as_u64()? as usize;
                                Some((chars_before(&text, start), chars_before(&text, end)))
                            })
                            .collect();
                        DiffLine {
                            kind,
                            text,
                            old: old_number,
                            new: new_number,
                            within,
                            colors: Vec::new(),
                        }
                    })
                    .collect();
                Hunk {
                    header,
                    lines,
                    new_start,
                }
            })
            .collect();
        Self {
            path: diff
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            hunks,
            binary: diff.get("binary").and_then(Value::as_bool).unwrap_or(false),
            review: diff
                .get("review")
                .and_then(Value::as_str)
                .map(str::to_owned),
            untracked: diff
                .get("untracked")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        }
    }
}

impl Diff {
    /// The change that line `line` of the file as it is now (from 0) is
    /// in: one of its new or changed lines, or, for lines that are gone,
    /// the line they were above. Its hunk, and which of the hunk's lines
    /// it is (counting every line of the hunk from 0). None if the line is
    /// in no change.
    #[must_use]
    pub fn change_at(&self, line: u64) -> Option<(usize, Vec<usize>)> {
        // A run being read: its lines, where it starts in the file, and
        // how many lines of the file it is.
        struct Run {
            lines: Vec<usize>,
            start: u64,
            count: u64,
        }
        let holds = |run: &Run| {
            if run.count > 0 {
                (run.start..run.start + run.count).contains(&line)
            } else {
                line == run.start
            }
        };
        for (number, hunk) in self.hunks.iter().enumerate() {
            let mut next = hunk.new_start.max(1) - 1;
            let mut run: Option<Run> = None;
            for (index, each) in hunk.lines.iter().enumerate() {
                if each.kind == LineKind::Context {
                    if let Some(ended) = run.take()
                        && holds(&ended)
                    {
                        return Some((number, ended.lines));
                    }
                    next += 1;
                    continue;
                }
                let open = run.get_or_insert(Run {
                    lines: Vec::new(),
                    start: next,
                    count: 0,
                });
                open.lines.push(index);
                if each.kind == LineKind::Added {
                    open.count += 1;
                    next += 1;
                }
            }
            if let Some(ended) = run
                && holds(&ended)
            {
                return Some((number, ended.lines));
            }
        }
        None
    }
}

/// What a run of a document's changed lines is (`git.lines`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineChangeKind {
    /// New lines, where there were none.
    Added,
    /// Lines in place of other lines.
    Modified,
    /// Lines that are gone: the run is the line they were above.
    Removed,
}

/// A run of a document's lines that is not as the index has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineChange {
    /// What it is.
    pub kind: LineChangeKind,
    /// Its first line, from 0; for lines that are gone, the line they
    /// were above.
    pub line: u64,
    /// How many lines it is: none for lines that are gone.
    pub count: u64,
}

/// `git.lines`' answer: the runs of changed lines, in order.
#[must_use]
pub fn line_changes(answer: &Value) -> Vec<LineChange> {
    let mut changes: Vec<LineChange> = answer
        .get("changes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|change| {
            let kind = match change.get("kind")?.as_str()? {
                "added" => LineChangeKind::Added,
                "modified" => LineChangeKind::Modified,
                "removed" => LineChangeKind::Removed,
                _ => return None,
            };
            Some(LineChange {
                kind,
                line: change.get("line")?.as_u64()?,
                count: change.get("count").and_then(Value::as_u64).unwrap_or(0),
            })
        })
        .collect();
    changes.sort_by_key(|change| change.line);
    changes
}

/// The line of the next change after `caret` (round to the first after
/// the last), or of the one before it when `back`. None if there is none.
#[must_use]
pub fn next_change(changes: &[LineChange], caret: u64, back: bool) -> Option<u64> {
    if back {
        changes
            .iter()
            .rev()
            .find(|change| change.line < caret)
            .or(changes.last())
            .map(|change| change.line)
    } else {
        changes
            .iter()
            .find(|change| change.line > caret)
            .or(changes.first())
            .map(|change| change.line)
    }
}

/// How many characters of `text` come before its byte `at`.
fn chars_before(text: &str, at: usize) -> usize {
    text.char_indices()
        .take_while(|(index, _)| *index < at)
        .count()
}

/// Of the lines of `hunk` chosen, those a patch of some lines is made of:
/// the added and removed ones, in order, once each. Empty if none of
/// those is chosen, which means nothing to act on.
#[must_use]
pub fn changed_lines(hunk: &Hunk, chosen: &[usize]) -> Vec<usize> {
    let mut lines: Vec<usize> = chosen
        .iter()
        .copied()
        .filter(|index| {
            hunk.lines
                .get(*index)
                .is_some_and(|line| line.kind != LineKind::Context)
        })
        .collect();
    lines.sort_unstable();
    lines.dedup();
    lines
}

/// The first seven characters of a commit's hash.
#[must_use]
pub fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

/// A run of lines one commit last changed, next to each other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlameRun {
    /// The commit that last changed the lines, whole.
    pub commit: String,
    /// Whether the lines are in any commit yet.
    pub committed: bool,
    /// Who made that commit.
    pub author: String,
    /// When, in seconds since 1970.
    pub time: i64,
    /// The first line of its message.
    pub summary: String,
    /// Its first line, from 0.
    pub first: u64,
    /// How many lines.
    pub count: u64,
}

/// `git.blame`'s answer, as runs of lines.
#[must_use]
pub fn blame_runs(blame: &Value) -> Vec<BlameRun> {
    let mut runs: Vec<BlameRun> = Vec::new();
    for line in blame
        .get("lines")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let text = |key: &str| {
            line.get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        let number = line.get("line").and_then(Value::as_u64).unwrap_or(0);
        let commit = text("commit");
        if let Some(last) = runs.last_mut()
            && last.commit == commit
            && last.first + last.count == number
        {
            last.count += 1;
            continue;
        }
        runs.push(BlameRun {
            commit,
            committed: line
                .get("committed")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            author: text("author"),
            time: line.get("time").and_then(Value::as_i64).unwrap_or(0),
            summary: text("summary"),
            first: number,
            count: 1,
        });
    }
    runs
}

impl BlameRun {
    /// Its heading: `1a2b3c4  Ada  2026-12-01  the summary`, or `Not
    /// committed yet` for text in no commit.
    #[must_use]
    pub fn heading(&self, now: i64) -> String {
        if !self.committed {
            return "Not committed yet".to_owned();
        }
        format!(
            "{}  {}  {}  {}",
            short(&self.commit),
            self.author,
            day(self.time, now),
            self.summary
        )
    }
}

/// A commit as the log lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commit {
    /// Its hash, whole.
    pub id: String,
    /// Who wrote it.
    pub author: String,
    /// When, in seconds since 1970.
    pub time: i64,
    /// The names at it: `HEAD -> main`, `origin/main`, `tag: v1`.
    pub refs: Vec<String>,
    /// The first line of its message.
    pub subject: String,
}

impl Commit {
    fn new(value: &Value) -> Self {
        let text = |key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        Self {
            id: text("id"),
            author: text("author"),
            time: value.get("time").and_then(Value::as_i64).unwrap_or(0),
            refs: value
                .get("refs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            subject: text("subject"),
        }
    }
}

/// Where a stroke of the graph starts or ends, down a row: its top, the
/// commit's dot, or its bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// The row's top.
    Top,
    /// The commit's dot.
    Middle,
    /// The row's bottom.
    Bottom,
}

/// A line of the graph inside one row, from a column at one level to a
/// column at another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    /// Where it starts.
    pub from: (usize, Level),
    /// Where it ends.
    pub to: (usize, Level),
}

impl Stroke {
    /// The column whose color it is: the one it goes down in.
    #[must_use]
    pub fn color_column(&self) -> usize {
        if self.from.1 == Level::Middle {
            self.to.0
        } else {
            self.from.0
        }
    }
}

/// Where one commit sits in a drawing of the log (`git.log`'s `graph`):
/// its column, the columns whose lines come down into it, those that pass
/// it by, and those its lines go on down in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GraphRow {
    /// The commit's column.
    pub column: usize,
    /// Lines that come down into the commit.
    pub joins: Vec<usize>,
    /// Lines that pass it by.
    pub through: Vec<usize>,
    /// Lines that go on down from it.
    pub forks: Vec<usize>,
}

impl GraphRow {
    /// The row's strokes: each line passing straight down, each coming
    /// into the commit from the top, and each going on from it to the
    /// bottom.
    #[must_use]
    pub fn strokes(&self) -> Vec<Stroke> {
        let through = self.through.iter().map(|&at| Stroke {
            from: (at, Level::Top),
            to: (at, Level::Bottom),
        });
        let joins = self.joins.iter().map(|&at| Stroke {
            from: (at, Level::Top),
            to: (self.column, Level::Middle),
        });
        let forks = self.forks.iter().map(|&at| Stroke {
            from: (self.column, Level::Middle),
            to: (at, Level::Bottom),
        });
        through.chain(joins).chain(forks).collect()
    }

    /// How many columns the row needs.
    #[must_use]
    pub fn width(&self) -> usize {
        std::iter::once(self.column)
            .chain(self.joins.iter().copied())
            .chain(self.through.iter().copied())
            .chain(self.forks.iter().copied())
            .max()
            .map_or(1, |most| most + 1)
    }
}

/// A place a merge left in conflict (`git.conflicts`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Conflict {
    /// What names this place and no other, for `git.resolve_region`.
    pub key: String,
    /// The line its `<<<<<<<` is on, from 0.
    pub start_line: u64,
    /// What our side is called.
    pub ours_label: String,
    /// What the lines both started from are called, if git wrote them.
    pub base_label: Option<String>,
    /// What their side is called.
    pub theirs_label: String,
    /// Our lines.
    pub ours: Vec<String>,
    /// The lines both started from, if git wrote them.
    pub base: Option<Vec<String>>,
    /// Their lines.
    pub theirs: Vec<String>,
}

/// `git.conflicts`' answer, in the file's order.
#[must_use]
pub fn conflicts(answer: &Value) -> Vec<Conflict> {
    let text = |region: &Value, key: &str| {
        region
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let lines = |value: Option<&Value>| -> Option<Vec<String>> {
        Some(
            value?
                .as_array()?
                .iter()
                .filter_map(|line| line.as_str().map(str::to_owned))
                .collect(),
        )
    };
    answer
        .get("regions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|region| Conflict {
            key: text(region, "key"),
            start_line: region
                .get("start_line")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            ours_label: text(region, "ours_label"),
            base_label: region
                .get("base_label")
                .and_then(Value::as_str)
                .map(str::to_owned),
            theirs_label: text(region, "theirs_label"),
            ours: lines(region.get("ours")).unwrap_or_default(),
            base: lines(region.get("base")),
            theirs: lines(region.get("theirs")).unwrap_or_default(),
        })
        .collect()
}

/// A tag (`git.tags`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tag {
    /// Its name: `v1.0`.
    pub name: String,
    /// The commit it is on.
    pub commit: String,
    /// What an annotated tag says, its first line.
    pub message: Option<String>,
    /// When it was made (or its commit was, for one not annotated), in
    /// seconds since 1970.
    pub time: i64,
}

impl Tag {
    /// The tag in a line for a list: its commit, the day it was made, and
    /// what it says, if it says anything.
    #[must_use]
    pub fn summary(&self, now: i64) -> String {
        let mut parts = vec![short(&self.commit).to_owned(), day(self.time, now)];
        if let Some(says) = self.message.as_deref().filter(|says| !says.is_empty()) {
            parts.push(says.to_owned());
        }
        parts.join("   ")
    }
}

/// `git.tags`' answer, the newest first; those made at one moment by name,
/// the higher number first (`v1.10` before `v1.9`).
#[must_use]
pub fn tags(answer: &Value) -> Vec<Tag> {
    let text = |tag: &Value, key: &str| {
        tag.get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let mut all: Vec<Tag> = answer
        .get("tags")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|tag| Tag {
            name: text(tag, "name"),
            commit: text(tag, "commit"),
            message: tag
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_owned),
            time: tag.get("time").and_then(Value::as_i64).unwrap_or(0),
        })
        .collect();
    all.sort_by(|one, other| {
        other
            .time
            .cmp(&one.time)
            .then_with(|| numeric_order(&other.name, &one.name))
    });
    all
}

/// Orders `one` and `other` as a person counts: runs of digits by their
/// value, so `v1.9` comes before `v1.10`.
fn numeric_order(one: &str, other: &str) -> std::cmp::Ordering {
    let pieces = |text: &str| -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for character in text.chars() {
            let digit = character.is_ascii_digit();
            match out.last_mut() {
                Some((was, piece)) if *was == digit => piece.push(character),
                _ => out.push((digit, character.to_string())),
            }
        }
        out
    };
    let (a, b) = (pieces(one), pieces(other));
    for (x, y) in a.iter().zip(&b) {
        let order = if x.0 && y.0 {
            let (x, y) = (x.1.trim_start_matches('0'), y.1.trim_start_matches('0'));
            x.len().cmp(&y.len()).then_with(|| x.cmp(y))
        } else {
            x.1.cmp(&y.1)
        };
        if order != std::cmp::Ordering::Equal {
            return order;
        }
    }
    a.len().cmp(&b.len())
}

/// How a submodule stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SubmoduleState {
    /// Recorded and not checked out.
    #[default]
    NotInitialized,
    /// The commit recorded is checked out, and nothing in it changed.
    UpToDate,
    /// Another commit is checked out in it.
    Moved,
    /// It has changes of its own.
    Changed,
}

/// A repository checked out inside this one (`git.submodules`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Submodule {
    /// Where it is, from the repository's top folder.
    pub path: String,
    /// The commit this repository records for it.
    pub recorded: String,
    /// The commit checked out in it, if it is.
    pub checked_out: Option<String>,
    /// How it stands.
    pub state: SubmoduleState,
}

impl Submodule {
    /// How it stands, in a few words for a list.
    #[must_use]
    pub fn summary(&self) -> String {
        let was = short(&self.recorded);
        let now = short(self.checked_out.as_deref().unwrap_or(&self.recorded));
        match self.state {
            SubmoduleState::NotInitialized => format!("not checked out yet: {was} is recorded"),
            SubmoduleState::UpToDate => format!("up to date, at {now}"),
            SubmoduleState::Moved => format!("moved: {now} is checked out, {was} is recorded"),
            SubmoduleState::Changed => format!("has changes of its own, at {now}"),
        }
    }
}

/// `git.submodules`' answer, by path.
#[must_use]
pub fn submodules(answer: &Value) -> Vec<Submodule> {
    let mut all: Vec<Submodule> = answer
        .get("submodules")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|each| Submodule {
            path: each
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            recorded: each
                .get("recorded")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            checked_out: each
                .get("checked_out")
                .and_then(Value::as_str)
                .map(str::to_owned),
            state: match each.get("state").and_then(Value::as_str) {
                Some("up_to_date") => SubmoduleState::UpToDate,
                Some("moved") => SubmoduleState::Moved,
                Some("changed") => SubmoduleState::Changed,
                _ => SubmoduleState::NotInitialized,
            },
        })
        .collect();
    all.sort_by(|one, other| one.path.cmp(&other.path));
    all
}

/// The files a stash of some files can be picked from: every file that has
/// changed, staged or not, once each by path, and whether git knows it.
#[must_use]
pub fn stashable(changes: &Changes) -> Vec<(String, bool)> {
    let mut files: Vec<(String, bool)> = Vec::new();
    for file in changes
        .conflicted
        .iter()
        .chain(&changes.staged)
        .chain(&changes.unstaged)
    {
        let new = file.kind == Kind::Untracked;
        match files.iter_mut().find(|(path, _)| *path == file.path) {
            Some(known) => known.1 |= new,
            None => files.push((file.path.clone(), new)),
        }
    }
    files.sort();
    files
}

/// `git.log`'s graph, a row to a commit.
#[must_use]
pub fn graph(log: &Value) -> Vec<GraphRow> {
    let columns = |row: &Value, key: &str| -> Vec<usize> {
        row.get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|at| usize::try_from(at.as_u64()?).ok())
            .collect()
    };
    log.get("graph")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|row| GraphRow {
            column: row
                .get("column")
                .and_then(Value::as_u64)
                .and_then(|at| usize::try_from(at).ok())
                .unwrap_or(0),
            joins: columns(row, "joins"),
            through: columns(row, "through"),
            forks: columns(row, "forks"),
        })
        .collect()
}

/// `git.log`'s commits.
#[must_use]
pub fn commits(log: &Value) -> Vec<Commit> {
    log.get("commits")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(Commit::new)
        .collect()
}

/// A commit shown: itself, its whole message, the files it changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// The commit, as the log lists it.
    pub commit: Commit,
    /// Its whole message.
    pub message: String,
    /// Each file's path and its letter.
    pub files: Vec<(String, char)>,
}

/// `git.show`'s answer, read.
#[must_use]
pub fn shown(show: &Value) -> Shown {
    Shown {
        commit: Commit::new(show.get("commit").unwrap_or(&Value::Null)),
        message: show
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        files: show
            .get("files")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|file| {
                let path = file.get("path")?.as_str()?.to_owned();
                let letter = file
                    .get("change")
                    .and_then(Value::as_str)
                    .and_then(Kind::from_word)
                    .map_or('M', Kind::letter);
                Some((path, letter))
            })
            .collect(),
    }
}

/// A branch, here or on a remote.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Branch {
    /// `main`, or `origin/main` for a remote's.
    pub name: String,
    /// Whether it is a remote's.
    pub remote: bool,
    /// For a remote's, the remote: `origin`.
    pub remote_name: Option<String>,
    /// Whether it is the one checked out.
    pub current: bool,
    /// The branch it follows, as `origin/main`.
    pub upstream: Option<String>,
    /// Commits it has that the branch it follows has not.
    pub ahead: u64,
    /// Commits the branch it follows has that it has not.
    pub behind: u64,
    /// When its last commit was made, in seconds since 1970.
    pub time: i64,
    /// The first line of its last commit's message.
    pub subject: String,
}

impl Branch {
    /// The name to check it out by: a remote's is checked out as a
    /// branch here of its name there, which git then makes to follow it.
    #[must_use]
    pub fn checkout_name(&self) -> &str {
        match &self.remote_name {
            Some(remote) if self.remote => self
                .name
                .strip_prefix(remote.as_str())
                .and_then(|rest| rest.strip_prefix('/'))
                .unwrap_or(&self.name),
            _ => &self.name,
        }
    }

    /// What the picker says beside it.
    #[must_use]
    pub fn detail(&self, now: i64) -> String {
        let mut said = Vec::new();
        if self.current {
            said.push("checked out".to_owned());
        }
        if self.ahead > 0 || self.behind > 0 {
            said.push(format!("\u{2191}{} \u{2193}{}", self.ahead, self.behind));
        }
        if self.time > 0 {
            said.push(day(self.time, now));
        }
        if !self.subject.is_empty() {
            said.push(self.subject.clone());
        }
        said.join("  ")
    }
}

/// `git.branches`'s answer: those here first, then the remotes', each by
/// name; a remote's `HEAD` left out.
#[must_use]
pub fn branches(answer: &Value) -> Vec<Branch> {
    let mut all: Vec<Branch> = answer
        .get("branches")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|branch| {
            let text = |key: &str| branch.get(key).and_then(Value::as_str).map(str::to_owned);
            let number = |key: &str| branch.get(key).and_then(Value::as_u64).unwrap_or(0);
            Branch {
                name: text("name").unwrap_or_default(),
                remote: branch
                    .get("remote")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                remote_name: text("remote_name"),
                current: branch
                    .get("current")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                upstream: text("upstream"),
                ahead: number("ahead"),
                behind: number("behind"),
                time: branch.get("time").and_then(Value::as_i64).unwrap_or(0),
                subject: text("subject").unwrap_or_default(),
            }
        })
        .filter(|branch| !branch.name.is_empty() && !branch.name.ends_with("/HEAD"))
        .collect();
    all.sort_by(|a, b| a.remote.cmp(&b.remote).then(a.name.cmp(&b.name)));
    all
}

/// Changes put away.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stash {
    /// Which it is, the newest 0.
    pub index: u64,
    /// What was said of it, with its branch in front: `On main: wip`.
    pub message: String,
    /// When it was put away, in seconds since 1970.
    pub time: i64,
    /// The files it holds, by path from the repository's top.
    pub files: Vec<String>,
}

impl Stash {
    /// What the picker says beside it: how many files, and which.
    #[must_use]
    pub fn detail(&self) -> String {
        let count = match self.files.len() {
            1 => "1 file".to_owned(),
            count => format!("{count} files"),
        };
        if self.files.is_empty() {
            return count;
        }
        format!("{count}: {}", self.files.join(", "))
    }
}

/// `git.stashes`'s answer.
#[must_use]
pub fn stashes(answer: &Value) -> Vec<Stash> {
    answer
        .get("stashes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|stash| Stash {
            index: stash.get("index").and_then(Value::as_u64).unwrap_or(0),
            message: stash
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            time: stash.get("time").and_then(Value::as_i64).unwrap_or(0),
            files: stash
                .get("files")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
        })
        .collect()
}

/// One of a repository's worktrees.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Worktree {
    /// Its folder.
    pub path: String,
    /// The branch checked out in it, if one is.
    pub branch: Option<String>,
    /// The commit checked out in it.
    pub head: Option<String>,
    /// Whether it is the one this window's folder is in.
    pub current: bool,
    /// Whether it is the repository itself with no checkout.
    pub bare: bool,
    /// Why it is locked, if it is (empty for no reason given).
    pub locked: Option<String>,
    /// Whether its folder is gone, so git would forget it.
    pub prunable: bool,
    /// How many of its files are not as its last commit has them.
    pub changes: u64,
    /// Commits it has that the branch it follows has not.
    pub ahead: u64,
    /// Commits the branch it follows has that it has not.
    pub behind: u64,
    /// The first line of its last commit's message.
    pub subject: String,
}

impl Worktree {
    /// What it is called in a list: its branch, or the commit alone.
    #[must_use]
    pub fn title(&self) -> String {
        match (&self.branch, &self.head) {
            (Some(branch), _) => branch.clone(),
            (None, Some(head)) => format!("detached at {}", short(head)),
            (None, None) if self.bare => "bare".to_owned(),
            (None, None) => "nothing checked out".to_owned(),
        }
    }

    /// What the picker says beside it.
    #[must_use]
    pub fn detail(&self) -> String {
        let mut said = vec![self.path.clone()];
        if self.changes > 0 {
            said.push(match self.changes {
                1 => "1 change".to_owned(),
                count => format!("{count} changes"),
            });
        }
        if self.ahead > 0 || self.behind > 0 {
            said.push(format!("\u{2191}{} \u{2193}{}", self.ahead, self.behind));
        }
        match self.locked.as_deref() {
            Some("") => said.push("locked".to_owned()),
            Some(reason) => said.push(format!("locked: {reason}")),
            None => {}
        }
        if self.prunable {
            said.push("folder gone".to_owned());
        }
        said.join("  ")
    }
}

/// `git.worktrees`'s answer, the repository's own folder first.
#[must_use]
pub fn worktrees(answer: &Value) -> Vec<Worktree> {
    answer
        .get("worktrees")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|tree| {
            let text = |key: &str| tree.get(key).and_then(Value::as_str).map(str::to_owned);
            let flag = |key: &str| tree.get(key).and_then(Value::as_bool).unwrap_or(false);
            let number = |key: &str| tree.get(key).and_then(Value::as_u64).unwrap_or(0);
            Worktree {
                path: text("path").unwrap_or_default(),
                branch: text("branch"),
                head: text("head"),
                current: flag("current"),
                bare: flag("bare"),
                locked: text("locked"),
                prunable: text("prunable").is_some(),
                changes: number("changes"),
                ahead: number("ahead"),
                behind: number("behind"),
                subject: text("subject").unwrap_or_default(),
            }
        })
        .collect()
}

/// Where a new worktree for `branch` goes: a folder beside the
/// repository's top folder `root`, named for both (`drift-fix-it` beside
/// `drift` for `fix/it`).
#[must_use]
pub fn worktree_folder(root: &str, branch: &str) -> String {
    let root = root.trim_end_matches('/');
    let name: String = branch
        .chars()
        .map(|character| {
            if character.is_alphanumeric() || character == '-' || character == '.' {
                character
            } else {
                '-'
            }
        })
        .collect();
    format!("{root}-{}", name.trim_matches('-'))
}

/// What the status line says while a fetch, pull, or push runs, from its
/// latest progress event (or none yet): `Fetching... Receiving objects
/// 45%`.
#[must_use]
pub fn progress(doing: &str, event: Option<&Value>) -> String {
    let Some(event) = event else {
        return format!("{doing}...");
    };
    let phase = event.get("phase").and_then(Value::as_str).unwrap_or("");
    if phase.is_empty() {
        return format!("{doing}...");
    }
    match (
        event.get("percent").and_then(Value::as_u64),
        event.get("done").and_then(Value::as_u64),
    ) {
        (Some(percent), _) => format!("{doing}... {phase} {percent}%"),
        (None, Some(done)) if done > 0 => format!("{doing}... {phase} {done}"),
        _ => format!("{doing}... {phase}"),
    }
}

/// When something was, said shortly against `now` (both in seconds since
/// 1970): `just now`, `5 minutes ago`, `3 hours ago`, `yesterday`, `4
/// days ago`, or the day itself, `2026-11-02`, past a week.
#[must_use]
pub fn day(time: i64, now: i64) -> String {
    let ago = now - time;
    let plural = |count: i64, one: &str| {
        if count == 1 {
            format!("1 {one} ago")
        } else {
            format!("{count} {one}s ago")
        }
    };
    match ago {
        i64::MIN..60 => "just now".to_owned(),
        60..3_600 => plural(ago / 60, "minute"),
        3_600..86_400 => plural(ago / 3_600, "hour"),
        86_400..172_800 => "yesterday".to_owned(),
        172_800..604_800 => plural(ago / 86_400, "day"),
        _ => {
            let (year, month, day) = civil(time.div_euclid(86_400));
            format!("{year:04}-{month:02}-{day:02}")
        }
    }
}

/// The day `days` after 1970-01-01, as year, month and day (Howard
/// Hinnant's `civil_from_days`).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The question a command answered with instead of acting, if it did:
/// `{confirm: {message, detail}}`.
#[must_use]
pub fn confirm(answer: &Value) -> Option<(String, String)> {
    let confirm = answer.get("confirm")?;
    let text = |key: &str| {
        confirm
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    Some((text("message"), text("detail")))
}

/// What a refusal says, for a person: its message, or its code.
#[must_use]
pub fn refusal(error: &Value) -> String {
    error
        .get("message")
        .and_then(Value::as_str)
        .filter(|message| !message.is_empty())
        .or_else(|| error.get("code").and_then(Value::as_str))
        .unwrap_or("git refused")
        .to_owned()
}

/// The folders of the repository checked out at `root` that say how it
/// stands when git is run outside drift (a commit or a reset in a
/// terminal): its own folder (`.git`, or the one a worktree's `.git` file
/// names) and, for a worktree, the repository's shared one
/// (`commondir`). The Mac's `Git.repositoryFolders`, without its
/// `outside`: a GIO watch is of one folder and not of what is under it,
/// so a folder's own watch does not see into its `.git`, and a worktree's
/// folder inside the shared one is watched too.
#[must_use]
pub fn repository_folders(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let dot_git = root.join(".git");
    let own = if dot_git.is_dir() {
        dot_git
    } else {
        let Some(named) = std::fs::read_to_string(&dot_git).ok().and_then(|said| {
            said.lines()
                .next()
                .and_then(|line| line.strip_prefix("gitdir: "))
                .map(str::to_owned)
        }) else {
            return Vec::new();
        };
        resolved(named.trim(), root)
    };
    let mut found = vec![own.clone()];
    if let Ok(shared) = std::fs::read_to_string(own.join("commondir")) {
        found.push(resolved(shared.trim(), &own));
    }
    found.dedup();
    found
}

/// The most folders of a repository watched: a repository with thousands
/// of branches in folders is watched in its first ones.
pub const WATCHED_MOST: usize = 256;

/// What is watched of a repository's `folders` (`repository_folders`):
/// each (its `HEAD`, index and `packed-refs`), and the folders under its
/// `refs/heads` and `refs/remotes`, where a branch moves when a commit is
/// made or a fetch brings one; at most `WATCHED_MOST`.
#[must_use]
pub fn watched_git_folders(folders: &[std::path::PathBuf]) -> Vec<std::path::PathBuf> {
    let mut watched: Vec<std::path::PathBuf> = Vec::new();
    for folder in folders {
        watched.push(folder.clone());
        let mut under: Vec<std::path::PathBuf> = ["heads", "remotes"]
            .iter()
            .map(|refs| folder.join("refs").join(refs))
            .filter(|path| path.is_dir())
            .collect();
        if !under.is_empty() {
            watched.push(folder.join("refs"));
        }
        while let Some(next) = under.pop() {
            if watched.len() >= WATCHED_MOST {
                return watched;
            }
            if let Ok(entries) = std::fs::read_dir(&next) {
                let mut inside: Vec<std::path::PathBuf> = entries
                    .flatten()
                    .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                    .map(|entry| entry.path())
                    .collect();
                inside.sort();
                under.extend(inside.into_iter().rev());
            }
            watched.push(next);
        }
    }
    watched.truncate(WATCHED_MOST);
    watched
}

/// `path` as a whole path: as it is if it is one, else from `base`, with
/// its `.` and `..` worked out by its names.
fn resolved(path: &str, base: &std::path::Path) -> std::path::PathBuf {
    use std::path::Component;
    let whole = base.join(path);
    let mut out = std::path::PathBuf::new();
    for part in whole.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    fn scratch(name: &str) -> std::path::PathBuf {
        let folder =
            std::env::temp_dir().join(format!("drift-gitdirs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("a scratch folder");
        folder
    }

    #[test]
    fn a_repository_is_watched_where_git_writes_how_it_stands() {
        let top = scratch("repo");
        let git = top.join("repo/.git");
        for folder in [
            "refs/heads/feature",
            "refs/remotes/origin",
            "refs/tags",
            "objects/ab",
        ] {
            std::fs::create_dir_all(git.join(folder)).expect("a folder");
        }
        let root = top.join("repo");
        assert_eq!(repository_folders(&root), vec![git.clone()]);
        assert_eq!(
            watched_git_folders(&repository_folders(&root)),
            vec![
                git.clone(),
                git.join("refs"),
                git.join("refs/remotes"),
                git.join("refs/remotes/origin"),
                git.join("refs/heads"),
                git.join("refs/heads/feature"),
            ]
        );
        // A worktree: the folder its .git file names, and the shared one.
        let own = git.join("worktrees/wt");
        std::fs::create_dir_all(&own).expect("a folder");
        std::fs::write(own.join("commondir"), "../..\n").expect("written");
        let tree = top.join("wt");
        std::fs::create_dir_all(&tree).expect("a folder");
        std::fs::write(tree.join(".git"), format!("gitdir: {}\n", own.display())).expect("written");
        assert_eq!(repository_folders(&tree), vec![own.clone(), git.clone()]);
        std::fs::write(tree.join(".git"), "gitdir: ../repo/.git/worktrees/wt\n").expect("written");
        assert_eq!(repository_folders(&tree), vec![own.clone(), git.clone()]);
        // A folder in no repository has none.
        assert!(repository_folders(&top).is_empty());
        let _ = std::fs::remove_dir_all(&top);
    }

    use super::*;

    #[test]
    fn with_git_off_only_its_commands_are_off() {
        let catalog = crate::commands::catalog();
        let off: Vec<&str> = catalog
            .iter()
            .map(|command| command.id.as_str())
            .filter(|id| needs_git(id))
            .collect();
        assert!(off.contains(&"git.commit"));
        assert!(off.contains(&"git.blame_line"));
        assert!(off.contains(&"flow.changed"));
        assert!(off.contains(&"flow.changed_since"));
        assert!(off.contains(&"flow.origin"));
        assert!(!off.contains(&"git.changes"), "its panel says git is off");
        assert!(!off.contains(&"flow.find"));
        assert!(!off.contains(&"file.save"));
        assert!(
            off.iter()
                .all(|id| id.starts_with("git.") || id.starts_with("flow.")),
            "{off:?}"
        );
    }
    use serde_json::json;

    #[test]
    fn the_status_line_summary_is_the_macs() {
        let changes = Changes::new(&json!({
            "repository": true,
            "root": "/r",
            "head": {"commit": "1a2b3c4d5e", "branch": "main", "ahead": 2, "behind": 1},
            "entries": [
                {"path": "a.rs", "index": "modified", "worktree": "modified"},
                {"path": "b.rs", "worktree": "untracked", "index": "untracked"},
                {"path": "c.rs", "conflicted": true},
            ],
        }));
        assert_eq!(
            changes.status_summary().as_deref(),
            Some("main, 2 ahead, 1 behind, 1 conflict, 3 changed")
        );
        let detached = Changes::new(&json!({
            "repository": true,
            "head": {"commit": "1a2b3c4d5e"},
        }));
        assert_eq!(detached.status_summary().as_deref(), Some("at 1a2b3c4"));
        let fresh = Changes::new(&json!({"repository": true, "head": {"branch": "main"}}));
        assert_eq!(
            fresh.status_summary().as_deref(),
            Some("main, no commits yet")
        );
        assert_eq!(
            Changes::new(&json!({"repository": false})).status_summary(),
            None
        );
    }

    #[test]
    fn status_falls_into_sections() {
        let status = json!({
            "repository": true,
            "root": "/r",
            "head": {"commit": "abcdef0123", "branch": "main", "upstream": "origin/main", "ahead": 2, "behind": 1},
            "entries": [
                {"path": "src/b.rs", "from": null, "index": "modified", "worktree": "modified", "conflicted": false},
                {"path": "new.txt", "from": null, "index": "untracked", "worktree": "untracked", "conflicted": false},
                {"path": "a.rs", "from": "old.rs", "index": "renamed", "worktree": "none", "conflicted": false},
                {"path": "c.rs", "from": null, "index": "modified", "worktree": "modified", "conflicted": true},
            ]
        });
        let changes = Changes::new(&status);
        assert!(changes.repository);
        assert_eq!(changes.head.summary(), "main \u{2191}2 \u{2193}1");
        let paths = |files: &[File]| files.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
        assert_eq!(paths(&changes.staged), ["a.rs", "src/b.rs"]);
        assert_eq!(paths(&changes.unstaged), ["new.txt", "src/b.rs"]);
        assert_eq!(paths(&changes.conflicted), ["c.rs"]);
        assert_eq!(changes.staged[0].kind.letter(), 'R');
        assert_eq!(changes.staged[0].from.as_deref(), Some("old.rs"));
        assert_eq!(changes.unstaged[0].kind, Kind::Untracked);
        assert_eq!(changes.unstaged[1].name(), "b.rs");
        assert_eq!(changes.unstaged[1].folder(), "src");
        assert!(!changes.is_clean());
    }

    #[test]
    fn no_repository_is_clean_and_says_so() {
        let changes = Changes::new(&json!({"repository": false}));
        assert!(!changes.repository);
        assert!(changes.is_clean());
        assert_eq!(changes.head.summary(), "no commits yet");
        let detached = Head {
            commit: Some("0123456789".into()),
            ..Head::default()
        };
        assert_eq!(detached.summary(), "detached at 0123456");
    }

    fn diff() -> Value {
        json!({
            "path": "a.rs",
            "hunks": [{
                "old_start": 3, "old_count": 3, "new_start": 3, "new_count": 3,
                "section": "fn main()",
                "lines": [
                    {"kind": "context", "text": "one", "no_newline": false},
                    {"kind": "removed", "text": "t\u{e9}wo", "no_newline": false, "within": [[3, 4]]},
                    {"kind": "added", "text": "too", "no_newline": false},
                    {"kind": "context", "text": "three", "no_newline": false},
                ]
            }],
            "binary": false,
            "untracked": false
        })
    }

    #[test]
    fn a_diff_numbers_its_lines() {
        let diff = Diff::new(&diff());
        let hunk = &diff.hunks[0];
        assert_eq!(hunk.header, "@@ -3,3 +3,3 @@ fn main()");
        let numbers: Vec<_> = hunk.lines.iter().map(|l| (l.old, l.new)).collect();
        assert_eq!(
            numbers,
            [
                (Some(3), Some(3)),
                (Some(4), None),
                (None, Some(4)),
                (Some(5), Some(5))
            ]
        );
        // Bytes 3..4 of "téwo" are the "w": characters 2..3.
        assert_eq!(hunk.lines[1].within, [(2, 3)]);
    }

    #[test]
    fn the_change_at_a_line_is_its_run() {
        let diff = Diff::new(&diff());
        // Line 4 (from 1) is "too", line 3 from 0: the run of lines 1
        // and 2 of the hunk.
        assert_eq!(diff.change_at(3), Some((0, vec![1, 2])));
        assert_eq!(diff.change_at(2), None);
        assert_eq!(diff.change_at(4), None);
        // Lines gone: the run is the line they were above.
        let gone = Diff::new(&json!({"hunks": [{
            "old_start": 1, "old_count": 2, "new_start": 1, "new_count": 1,
            "lines": [
                {"kind": "context", "text": "a"},
                {"kind": "removed", "text": "b"},
            ]
        }]}));
        assert_eq!(gone.change_at(1), Some((0, vec![1])));
        assert_eq!(gone.change_at(0), None);
    }

    #[test]
    fn a_graph_row_is_strokes() {
        let rows = graph(&json!({"graph": [
            {"column": 1, "joins": [1, 2], "through": [0], "forks": [1, 3]}
        ]}));
        let row = &rows[0];
        assert_eq!(row.width(), 4);
        let strokes = row.strokes();
        assert_eq!(strokes.len(), 5);
        assert_eq!(strokes[0].from, (0, Level::Top));
        assert_eq!(strokes[0].to, (0, Level::Bottom));
        assert_eq!(strokes[2].to, (1, Level::Middle));
        assert_eq!(strokes[2].color_column(), 2);
        assert_eq!(strokes[4].color_column(), 3);
        assert_eq!(GraphRow::default().width(), 1);
    }

    #[test]
    fn tags_are_newest_first_then_by_number() {
        let all = tags(&json!({"tags": [
            {"name": "v1.9", "commit": "aaaaaaaaa", "annotated": false, "message": null, "time": 10},
            {"name": "v1.10", "commit": "bbbbbbbbb", "annotated": false, "message": null, "time": 10},
            {"name": "v2", "commit": "ccccccccc", "annotated": true, "message": "Two", "time": 20},
        ]}));
        let names: Vec<_> = all.iter().map(|tag| tag.name.as_str()).collect();
        assert_eq!(names, ["v2", "v1.10", "v1.9"]);
        assert!(all[0].summary(20).starts_with("ccccccc   "));
        assert!(all[0].summary(20).ends_with("   Two"));
    }

    #[test]
    fn submodules_say_how_they_stand() {
        let all = submodules(&json!({"submodules": [
            {"name": "b", "path": "b", "url": null, "recorded": "1111111111", "checked_out": "2222222222", "state": "moved"},
            {"name": "a", "path": "a", "url": null, "recorded": "1111111111", "checked_out": null, "state": "not_initialized"},
        ]}));
        assert_eq!(all[0].path, "a");
        assert_eq!(all[0].summary(), "not checked out yet: 1111111 is recorded");
        assert_eq!(
            all[1].summary(),
            "moved: 2222222 is checked out, 1111111 is recorded"
        );
    }

    #[test]
    fn conflicts_are_read() {
        let all = conflicts(&json!({"regions": [{
            "key": "k1", "start_line": 4, "end_line": 8,
            "ours_label": "HEAD", "base_label": null, "theirs_label": "feature",
            "ours": ["a\n"], "base": null, "theirs": ["b\n", "c\n"],
        }]}));
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].key, "k1");
        assert_eq!(all[0].start_line, 4);
        assert_eq!(all[0].theirs, ["b\n", "c\n"]);
        assert_eq!(all[0].base, None);
        assert!(conflicts(&json!({})).is_empty());
    }

    #[test]
    fn stashable_files_are_listed_once() {
        let changes = Changes::new(&json!({
            "repository": true, "root": "/r", "head": {},
            "entries": [
                {"path": "b.rs", "index": "modified", "worktree": "modified", "conflicted": false},
                {"path": "a.txt", "index": "untracked", "worktree": "untracked", "conflicted": false},
            ]
        }));
        assert_eq!(
            stashable(&changes),
            [("a.txt".to_owned(), true), ("b.rs".to_owned(), false)]
        );
    }

    #[test]
    fn changes_go_round() {
        let changes = line_changes(&json!({"tracked": true, "current": true, "changes": [
            {"kind": "modified", "line": 9, "count": 2},
            {"kind": "added", "line": 2, "count": 1},
            {"kind": "removed", "line": 20, "count": 0},
        ]}));
        assert_eq!(changes[0].kind, LineChangeKind::Added);
        assert_eq!(next_change(&changes, 2, false), Some(9));
        assert_eq!(next_change(&changes, 20, false), Some(2));
        assert_eq!(next_change(&changes, 9, true), Some(2));
        assert_eq!(next_change(&changes, 1, true), Some(20));
        assert_eq!(next_change(&[], 1, true), None);
    }

    #[test]
    fn only_changed_lines_are_acted_on() {
        let diff = Diff::new(&diff());
        let hunk = &diff.hunks[0];
        assert_eq!(changed_lines(hunk, &[3, 2, 0, 2, 1]), [1, 2]);
        assert!(changed_lines(hunk, &[0, 3, 9]).is_empty());
    }

    #[test]
    fn blame_is_runs_of_one_commit() {
        let line = |n: u64, commit: &str| json!({"line": n, "commit": commit, "committed": commit != "0000000000", "author": "Ada", "time": 0, "summary": "s"});
        let blame = json!({"lines": [
            line(0, "aaaaaaaaaa"), line(1, "aaaaaaaaaa"), line(2, "bbbbbbbbbb"),
            line(3, "aaaaaaaaaa"), line(4, "0000000000"),
        ]});
        let runs = blame_runs(&blame);
        let shape: Vec<_> = runs
            .iter()
            .map(|r| (short(&r.commit), r.first, r.count))
            .collect();
        assert_eq!(
            shape,
            [
                ("aaaaaaa", 0, 2),
                ("bbbbbbb", 2, 1),
                ("aaaaaaa", 3, 1),
                ("0000000", 4, 1)
            ]
        );
        assert_eq!(runs[3].heading(0), "Not committed yet");
        assert_eq!(runs[0].heading(30), "aaaaaaa  Ada  just now  s");
    }

    #[test]
    fn days_are_said_shortly() {
        let now = 1_765_000_000;
        assert_eq!(day(now - 5, now), "just now");
        assert_eq!(day(now - 60, now), "1 minute ago");
        assert_eq!(day(now - 7_200, now), "2 hours ago");
        assert_eq!(day(now - 90_000, now), "yesterday");
        assert_eq!(day(now - 3 * 86_400, now), "3 days ago");
        assert_eq!(day(0, now), "1970-01-01");
        assert_eq!(day(1_764_633_600, now + 86_400 * 30), "2025-12-02");
        assert_eq!(day(951_782_400, now), "2000-02-29");
    }

    #[test]
    fn branches_here_come_first_and_remotes_check_out_by_their_name() {
        let answer = json!({"branches": [
            {"name": "origin/fix/it", "remote": true, "remote_name": "origin", "current": false, "commit": "c", "ahead": 0, "behind": 0, "time": 0, "subject": ""},
            {"name": "origin/HEAD", "remote": true, "remote_name": "origin", "current": false, "commit": "c", "ahead": 0, "behind": 0, "time": 0, "subject": ""},
            {"name": "main", "remote": false, "current": true, "commit": "c", "upstream": "origin/main", "ahead": 1, "behind": 0, "time": 0, "subject": "first"},
        ]});
        let all = branches(&answer);
        let names: Vec<_> = all.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["main", "origin/fix/it"]);
        assert_eq!(all[1].checkout_name(), "fix/it");
        assert_eq!(all[0].checkout_name(), "main");
        assert_eq!(all[0].detail(0), "checked out  \u{2191}1 \u{2193}0  first");
    }

    #[test]
    fn stashes_and_worktrees_say_what_they_hold() {
        let all = stashes(&json!({"stashes": [
            {"index": 0, "name": "stash@{0}", "message": "On main: wip", "commit": "c", "time": 0, "files": ["a", "b"]}
        ]}));
        assert_eq!(all[0].detail(), "2 files: a, b");
        let trees = worktrees(&json!({"worktrees": [
            {"path": "/r", "head": "0123456789", "branch": null, "detached": true, "bare": false,
             "locked": "", "prunable": null, "current": true, "changes": 3, "ahead": 0, "behind": 2, "subject": "s", "time": 0}
        ]}));
        assert_eq!(trees[0].title(), "detached at 0123456");
        assert_eq!(
            trees[0].detail(),
            "/r  3 changes  \u{2191}0 \u{2193}2  locked"
        );
        assert_eq!(
            worktree_folder("/code/drift/", "fix/it"),
            "/code/drift-fix-it"
        );
    }

    #[test]
    fn progress_says_how_far() {
        assert_eq!(progress("Fetching", None), "Fetching...");
        let event = json!({"phase": "Receiving objects", "done": 45, "total": 100, "percent": 45});
        assert_eq!(
            progress("Fetching", Some(&event)),
            "Fetching... Receiving objects 45%"
        );
        let counted =
            json!({"phase": "Counting objects", "done": 12, "total": null, "percent": null});
        assert_eq!(
            progress("Pulling", Some(&counted)),
            "Pulling... Counting objects 12"
        );
    }

    #[test]
    fn questions_and_refusals_are_read() {
        let asked = json!({"confirm": {"message": "Discard?", "detail": "It cannot be undone."}});
        assert_eq!(
            confirm(&asked),
            Some(("Discard?".to_owned(), "It cannot be undone.".to_owned()))
        );
        assert_eq!(confirm(&json!({})), None);
        assert_eq!(refusal(&json!({"code": "cancelled"})), "cancelled");
        assert_eq!(
            refusal(&json!({"code": "git", "message": "no upstream"})),
            "no upstream"
        );
    }

    #[test]
    fn a_shown_commit_lists_its_files() {
        let show = json!({
            "commit": {"id": "abc", "parents": [], "author": "Ada", "email": "", "time": 0, "refs": ["HEAD -> main"], "subject": "s"},
            "message": "s\n\nbody",
            "files": [{"path": "a", "from": null, "change": "added"}]
        });
        let shown = shown(&show);
        assert_eq!(shown.commit.refs, ["HEAD -> main"]);
        assert_eq!(shown.files, [("a".to_owned(), 'A')]);
        assert_eq!(commits(&json!({"commits": [show["commit"]]}))[0].id, "abc");
    }
}
