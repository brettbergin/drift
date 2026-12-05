//! What has changed in a checkout, read from git's second porcelain
//! format (`git status --porcelain=v2 --branch -z`).

use serde::Serialize;

use crate::Error;

/// What has happened to a file, on one side: between the last commit
/// and the index, or between the index and the folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    /// Nothing.
    #[default]
    None,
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
    /// git has been told to leave it out.
    Ignored,
}

/// One file that is not as the last commit has it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Entry {
    /// Where it is, from the repository's top folder.
    pub path: String,
    /// What it was called, if it has been renamed or copied.
    pub from: Option<String>,
    /// What is staged: the index against the last commit.
    pub index: Change,
    /// What is not: the folder against the index.
    pub worktree: Change,
    /// Whether it is in conflict. Then the two sides are what each
    /// branch did to it.
    pub conflicted: bool,
    /// What has changed in it, if it is a submodule.
    pub submodule: Option<SubmoduleChanges>,
}

/// What has changed in a submodule, as the repository around it sees
/// it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SubmoduleChanges {
    /// A commit other than the one recorded is checked out in it.
    pub commit_changed: bool,
    /// Files git knows in it have changes.
    pub modified: bool,
    /// It has files git does not know.
    pub untracked: bool,
}

/// Where a checkout is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Head {
    /// The commit that is checked out. None before the first commit.
    pub commit: Option<String>,
    /// The branch that is checked out. None when a commit is checked
    /// out by itself.
    pub branch: Option<String>,
    /// The branch it follows, as `origin/main`.
    pub upstream: Option<String>,
    /// Commits here that the branch it follows does not have.
    pub ahead: u32,
    /// Commits the branch it follows has that are not here.
    pub behind: u32,
}

/// Where a checkout is and what has changed in it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Status {
    /// Where it is.
    pub head: Head,
    /// What has changed, a file to an entry.
    pub entries: Vec<Entry>,
}

fn unreadable(record: &str) -> Error {
    Error::Unreadable(format!("a line of status: {record:?}"))
}

/// What one of the two letters of a changed file's state stands for.
fn change(letter: u8) -> Option<Change> {
    Some(match letter {
        b'.' => Change::None,
        b'M' => Change::Modified,
        b'A' => Change::Added,
        b'D' => Change::Deleted,
        b'R' => Change::Renamed,
        b'C' => Change::Copied,
        b'T' => Change::TypeChanged,
        b'U' => Change::Unmerged,
        _ => return None,
    })
}

/// What the field `sub` says: `N...` for a file, `S<c><m><u>` for a
/// submodule, each letter or a `.`. Anything else is taken for a file.
fn submodule(sub: &str) -> Option<SubmoduleChanges> {
    match sub.as_bytes() {
        [b'S', commit, modified, untracked] => Some(SubmoduleChanges {
            commit_changed: *commit == b'C',
            modified: *modified == b'M',
            untracked: *untracked == b'U',
        }),
        _ => None,
    }
}

/// One changed file's record, read: the two sides `xy` says, what the
/// field `sub` says, and the path that is field `at` of `rest` (which
/// is the last, and may hold spaces).
struct Fields<'a> {
    index: Change,
    worktree: Change,
    submodule: Option<SubmoduleChanges>,
    path: &'a str,
}

fn changed(rest: &str, at: usize) -> Option<Fields<'_>> {
    let mut fields = rest.splitn(at + 1, ' ');
    let xy = fields.next()?.as_bytes();
    let sub = submodule(fields.next()?);
    let path = fields.nth(at - 2)?;
    if xy.len() != 2 || path.is_empty() {
        return None;
    }
    Some(Fields {
        index: change(xy[0])?,
        worktree: change(xy[1])?,
        submodule: sub,
        path,
    })
}

impl Status {
    /// Reads what `git status --porcelain=v2 --branch -z` printed.
    pub fn parse(output: &[u8]) -> Result<Self, Error> {
        let mut status = Self::default();
        let mut records = output
            .split(|byte| *byte == 0)
            .filter(|record| !record.is_empty());
        while let Some(record) = records.next() {
            let record = String::from_utf8_lossy(record);
            let Some((kind, rest)) = record.split_once(' ') else {
                return Err(unreadable(&record));
            };
            let entry = match kind {
                "#" => {
                    status.head.take_in(rest);
                    continue;
                }
                // 1 XY sub mH mI mW hH hI path
                "1" => {
                    let fields = changed(rest, 7).ok_or_else(|| unreadable(&record))?;
                    Entry {
                        path: fields.path.to_string(),
                        from: None,
                        index: fields.index,
                        worktree: fields.worktree,
                        conflicted: false,
                        submodule: fields.submodule,
                    }
                }
                // 2 XY sub mH mI mW hH hI Xscore path, then what it was
                // called as a record of its own.
                "2" => {
                    let fields = changed(rest, 8).ok_or_else(|| unreadable(&record))?;
                    let from = records.next().ok_or_else(|| unreadable(&record))?;
                    Entry {
                        path: fields.path.to_string(),
                        from: Some(String::from_utf8_lossy(from).into_owned()),
                        index: fields.index,
                        worktree: fields.worktree,
                        conflicted: false,
                        submodule: fields.submodule,
                    }
                }
                // u XY sub m1 m2 m3 mW h1 h2 h3 path
                "u" => {
                    let fields = changed(rest, 9).ok_or_else(|| unreadable(&record))?;
                    Entry {
                        path: fields.path.to_string(),
                        from: None,
                        index: fields.index,
                        worktree: fields.worktree,
                        conflicted: true,
                        submodule: fields.submodule,
                    }
                }
                "?" | "!" => {
                    let change = if kind == "?" {
                        Change::Untracked
                    } else {
                        Change::Ignored
                    };
                    Entry {
                        path: rest.to_string(),
                        from: None,
                        index: change,
                        worktree: change,
                        conflicted: false,
                        submodule: None,
                    }
                }
                _ => return Err(unreadable(&record)),
            };
            status.entries.push(entry);
        }
        Ok(status)
    }
}

impl Head {
    /// Takes in one of the lines about the branch: `branch.oid abc`,
    /// `branch.head main`, `branch.upstream origin/main`, `branch.ab +1
    /// -2`. A line of a kind not known is left.
    fn take_in(&mut self, line: &str) {
        let Some((key, value)) = line.split_once(' ') else {
            return;
        };
        match key {
            "branch.oid" => self.commit = (value != "(initial)").then(|| value.to_string()),
            "branch.head" => self.branch = (value != "(detached)").then(|| value.to_string()),
            "branch.upstream" => self.upstream = Some(value.to_string()),
            "branch.ab" => {
                for count in value.split(' ') {
                    if let Some(ahead) = count.strip_prefix('+') {
                        self.ahead = ahead.parse().unwrap_or(0);
                    } else if let Some(behind) = count.strip_prefix('-') {
                        self.behind = behind.parse().unwrap_or(0);
                    }
                }
            }
            _ => {}
        }
    }
}
