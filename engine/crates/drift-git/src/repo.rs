//! One repository, as seen from one of its worktrees: what can be asked
//! of it and done to it. Every method is a git command or a few; none
//! keeps anything between calls, since git's own files are the state.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::conflict::{self, Conflicts, MARKER_SIZE, Take};
use crate::diff::{Direction, FileDiff};
use crate::log::{self, Commit};
use crate::run::{Error, Git, Watch};
use crate::status::{Change, Status, SubmoduleChanges};

/// Which changes of a file are meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// What is not staged: the file in the folder against the index.
    Worktree,
    /// What is staged: the index against the last commit.
    Index,
}

/// A branch, here or on a remote.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Branch {
    /// Its name: `main`, or for one on a remote `origin/main`.
    pub name: String,
    /// Whether it is a remote's.
    pub remote: bool,
    /// For a remote's, the remote's own name: `origin`, or
    /// `team/origin`. What follows it and a `/` in `name` is the
    /// branch's name there.
    pub remote_name: Option<String>,
    /// Whether it is the one checked out here.
    pub current: bool,
    /// The commit it is at.
    pub commit: String,
    /// The branch it follows, as `origin/main`.
    pub upstream: Option<String>,
    /// Commits it has that the branch it follows does not.
    pub ahead: u32,
    /// Commits the branch it follows has that it does not.
    pub behind: u32,
    /// When its last commit was made, in seconds since 1970.
    pub time: i64,
    /// The first line of its last commit's message.
    pub subject: String,
}

/// A tag: a name kept on one commit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Tag {
    /// Its name: `v1.0`.
    pub name: String,
    /// The commit it is on. For an annotated tag, the commit its tag
    /// object points at, not the object.
    pub commit: String,
    /// Whether it is an object of its own, with a message and who made
    /// it, rather than a name and nothing more.
    pub annotated: bool,
    /// For an annotated tag, the first line of its message.
    pub message: Option<String>,
    /// When it was made, for an annotated tag; for one that is not,
    /// when its commit was. In seconds since 1970.
    pub time: i64,
}

/// Changes put away.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Stash {
    /// Which it is, the newest 0.
    pub index: usize,
    /// git's name for it: `stash@{0}`.
    pub name: String,
    /// What was said of it, with the branch it was made on in front:
    /// `On main: half an idea`.
    pub message: String,
    /// The commit that holds it.
    pub commit: String,
    /// When it was put away, in seconds since 1970.
    pub time: i64,
    /// The files it holds, by path from the repository's top: those
    /// git knows that it changed, and those it did not know, if it
    /// took them. In order of path.
    pub files: Vec<String>,
}

/// One of a repository's worktrees.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Worktree {
    /// Its folder.
    pub path: String,
    /// The commit checked out in it.
    pub head: Option<String>,
    /// The branch checked out in it, if one is.
    pub branch: Option<String>,
    /// Whether a commit is checked out by itself.
    pub detached: bool,
    /// Whether it is the repository itself with no checkout.
    pub bare: bool,
    /// Why it is locked, if it is: empty if no reason was given.
    pub locked: Option<String>,
    /// Why git would prune it, if it would: its folder is gone.
    pub prunable: Option<String>,
    /// Whether it is the one this repository was found from.
    pub current: bool,
    /// How many of its files are not as its last commit has them.
    pub changes: u32,
    /// The branch its branch follows.
    pub upstream: Option<String>,
    /// Commits it has that the branch it follows does not.
    pub ahead: u32,
    /// Commits the branch it follows has that it does not.
    pub behind: u32,
    /// The first line of its last commit's message.
    pub subject: String,
    /// When its last commit was made, in seconds since 1970.
    pub time: i64,
}

/// How a submodule stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SubmoduleState {
    /// It is recorded and not checked out: its folder is empty.
    #[default]
    NotInitialized,
    /// The commit recorded is checked out, and nothing in it has
    /// changed.
    UpToDate,
    /// Another commit is checked out in it.
    Moved,
    /// It has changes of its own, or files git does not know.
    Changed,
}

/// A repository checked out inside this one, at a commit this one
/// records.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Submodule {
    /// Its name in `.gitmodules`, which is often its path.
    pub name: String,
    /// Where it is, from the repository's top folder.
    pub path: String,
    /// Where it is cloned from, as `.gitmodules` says: it may be
    /// relative to this repository's remote.
    pub url: Option<String>,
    /// The commit this repository's index records for it.
    pub recorded: String,
    /// The commit checked out in it, if it is checked out.
    pub checked_out: Option<String>,
    /// How it stands.
    pub state: SubmoduleState,
}

/// What a new worktree is to have checked out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NewWorktree {
    /// A new branch, started from `base`, or from where this checkout
    /// is.
    Branch {
        /// The new branch's name.
        name: String,
        /// The commit or branch to start it from.
        base: Option<String>,
    },
    /// A branch there already is.
    Existing(String),
    /// A commit, by itself.
    Detached(String),
}

/// Who last changed one line of a file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct BlameLine {
    /// The line, from 0.
    pub line: u64,
    /// The commit that last changed it.
    pub commit: String,
    /// Whether it is in a commit at all: not, for text that has not
    /// been committed.
    pub committed: bool,
    /// Who wrote that commit.
    pub author: String,
    /// When, in seconds since 1970.
    pub time: i64,
    /// The first line of that commit's message.
    pub summary: String,
}

/// A file one commit changed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ChangedFile {
    /// Where it is after the commit, from the repository's top folder.
    pub path: String,
    /// What it was called before, if the commit renamed or copied it.
    pub from: Option<String>,
    /// What the commit did to it.
    pub change: Change,
}

/// One commit, shown: itself, its whole message, and the files it
/// changed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Shown {
    /// The commit, as the log lists it.
    pub commit: Commit,
    /// Its message, every line of it, with no line ending after the
    /// last.
    pub message: String,
    /// The files it changed, against its first parent, in order of
    /// path.
    pub files: Vec<ChangedFile>,
}

/// One place the checkout has been.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ReflogEntry {
    /// The commit it was at.
    pub commit: String,
    /// git's name for the entry: `HEAD@{0}`.
    pub name: String,
    /// What moved it there: `commit: fix the thing`.
    pub what: String,
    /// When, in seconds since 1970.
    pub time: i64,
}

/// How a push is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Push {
    /// To where the branch follows, if that only adds commits.
    Plain,
    /// To a branch of the same name on the remote, which this one then
    /// follows.
    SetUpstream,
    /// Overwriting what is there, but only if it is still what this
    /// repository last saw there (`--force-with-lease`). There is no
    /// way to overwrite without that check.
    ForceWithLease,
}

/// Which side of a conflict to take whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolve {
    /// What was here.
    Ours,
    /// What was being brought in.
    Theirs,
}

/// A repository, as seen from one of its worktrees.
#[derive(Clone, Debug)]
pub struct Repo {
    git: Git,
    root: PathBuf,
}

type Done<T = ()> = Result<T, Error>;

/// The lines of a file that changed: of its new side, from 0.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinesChanged {
    /// The file, from the repository's top folder.
    pub path: String,
    /// Whether all of it is changed: a new file.
    pub whole: bool,
    /// Each stretch that changed: its first line, from 0, and how many
    /// lines it is. Where lines were only taken out, the line before
    /// and the line after.
    pub ranges: Vec<(u32, u32)>,
}

impl LinesChanged {
    /// Whether any of lines `first` to `last`, from 0 and both counted,
    /// changed.
    #[must_use]
    pub fn touches(&self, first: u32, last: u32) -> bool {
        self.whole
            || self
                .ranges
                .iter()
                .any(|(start, count)| *start <= last && first < start.saturating_add(*count))
    }
}

fn text(printed: &[u8]) -> String {
    String::from_utf8_lossy(printed).into_owned()
}

fn refused<T>(why: &str) -> Done<T> {
    Err(Error::Refused(why.to_string()))
}

/// Refuses a tag name git would read as an option, before git is
/// asked.
fn tag_name(name: &str) -> Done {
    if name.is_empty() || name.starts_with('-') {
        return refused(&format!("{name:?} is not the name of a tag"));
    }
    Ok(())
}

/// What git is told so that a diff is written the one way drift reads,
/// whatever a person's settings say: `how` is `diff` or `diff-tree`.
fn diff_args(how: &str) -> Vec<&str> {
    vec![
        "-c",
        "diff.noprefix=false",
        "-c",
        "diff.mnemonicPrefix=false",
        how,
        "--no-ext-diff",
        "--no-color",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "-U3",
    ]
}

/// Reads what `diff-tree -z --name-status` printed: a letter for what
/// happened (with a score after it for a rename or a copy), then the
/// path, or the old path and the new.
fn changed_files(printed: &[u8]) -> Vec<ChangedFile> {
    let mut words = printed
        .split(|byte| *byte == 0)
        .filter(|word| !word.is_empty())
        .map(text);
    let mut files = Vec::new();
    while let Some(status) = words.next() {
        let change = match status.chars().next() {
            Some('A') => Change::Added,
            Some('D') => Change::Deleted,
            Some('R') => Change::Renamed,
            Some('C') => Change::Copied,
            Some('T') => Change::TypeChanged,
            Some('U') => Change::Unmerged,
            _ => Change::Modified,
        };
        let Some(first) = words.next() else {
            break;
        };
        let (path, from) = if matches!(change, Change::Renamed | Change::Copied) {
            match words.next() {
                Some(second) => (second, Some(first)),
                None => break,
            }
        } else {
            (first, None)
        };
        files.push(ChangedFile { path, from, change });
    }
    files
}

/// A whole path git printed, as this system writes one: git for Windows
/// says `C:/work`, which as text is not the `C:\work` a person gives.
fn native(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

impl Repo {
    /// The repository `inside` is in.
    pub fn discover(git: &Git, inside: &Path) -> Done<Self> {
        match git.run(inside, &["rev-parse", "--show-toplevel"]) {
            Ok(printed) => Ok(Self {
                git: git.clone(),
                root: PathBuf::from(native(text(&printed).trim_end_matches('\n'))),
            }),
            // Not in one, or in one with no checkout: either way there
            // is nothing here to show.
            Err(Error::Failed(_)) => Err(Error::NotARepository(inside.to_path_buf())),
            Err(other) => Err(other),
        }
    }

    /// The top folder of this worktree.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Where `folder`, a whole path with its links followed, is in the
    /// repository, as git's paths begin: `services/web/`, or nothing
    /// for the top or a folder that is not in it.
    #[must_use]
    pub fn prefix_of(&self, folder: &Path) -> String {
        // Git for Windows names the top another way (`C:/work`) than
        // the system names a folder it has resolved (`\\?\C:\work`).
        // Both are resolved by the same means, so that they compare.
        let whole = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.into());
        let folder = whole(folder);
        let Ok(inside) = folder.strip_prefix(whole(&self.root)) else {
            return String::new();
        };
        inside.components().fold(String::new(), |prefix, part| {
            prefix + &part.as_os_str().to_string_lossy() + "/"
        })
    }

    pub(crate) fn run(&self, args: &[&str]) -> Done<Vec<u8>> {
        self.git.run(&self.root, args)
    }

    fn feed(&self, args: &[&str], input: &[u8]) -> Done<Vec<u8>> {
        self.git.feed(&self.root, args, input)
    }

    /// Runs git with `args` and then `paths`, as paths and nothing
    /// else.
    fn run_on(&self, args: &[&str], paths: &[&str]) -> Done<Vec<u8>> {
        // The separator ends options, but git still expands pathspecs.
        let mut all = vec!["--literal-pathspecs"];
        all.extend_from_slice(args);
        all.push("--");
        all.extend_from_slice(paths);
        self.run(&all)
    }

    /// Whether there is a commit yet.
    fn has_commits(&self) -> bool {
        self.run(&["rev-parse", "-q", "--verify", "HEAD"]).is_ok()
    }

    // What has changed.

    /// Where the checkout is and what has changed in it.
    pub fn status(&self) -> Done<Status> {
        Self::status_in(&self.git, &self.root)
    }

    fn status_in(git: &Git, folder: &Path) -> Done<Status> {
        let printed = git.run(
            folder,
            &[
                "status",
                "--porcelain=v2",
                "--branch",
                "-z",
                "--untracked-files=all",
            ],
        )?;
        Status::parse(&printed)
    }

    /// The changes to the file at `path` on one side. A file with none
    /// has no hunks.
    pub fn diff(&self, path: &str, side: Side) -> Done<FileDiff> {
        let mut args = diff_args("diff");
        if side == Side::Index {
            args.push("--cached");
        }
        let printed = self.run_on(&args, &[path])?;
        if let Some(mut found) = FileDiff::parse(&printed).into_iter().next() {
            // A file staged as renamed is new to git when it is asked
            // of that path alone: asked of both, it is the rename, and
            // only the lines that changed on the way.
            if side == Side::Index
                && found.header.contains("\nnew file mode ")
                && let Some(from) = self.staged_from(path)?
            {
                args.push("-M");
                let printed = self.run_on(&args, &[path, &from])?;
                if let Some(renamed) = FileDiff::parse(&printed)
                    .into_iter()
                    .find(|diff| diff.path == path)
                {
                    found = renamed;
                }
            }
            found.mark_within();
            return Ok(found);
        }
        // git shows nothing of a file it does not know: all of it is
        // new.
        if side == Side::Worktree {
            let unknown = self.run_on(&["ls-files", "--others", "--exclude-standard"], &[path])?;
            if !unknown.is_empty() {
                let held = std::fs::read(self.root.join(path)).map_err(Error::Io)?;
                return Ok(FileDiff::of_new_file(path, &held));
            }
        }
        Ok(FileDiff {
            path: path.to_string(),
            ..FileDiff::default()
        })
    }

    /// The commit `named` names, as itself and its first parent if it
    /// has one. A name git would read as an option is refused.
    fn commit_named(&self, named: &str) -> Done<(Commit, Option<String>)> {
        if named.is_empty() || named.starts_with('-') {
            return refused(&format!("{named} is not the name of a commit"));
        }
        let spec = format!("{named}^{{commit}}");
        let found = match self.run(&["rev-parse", "--verify", "--quiet", &spec]) {
            Ok(printed) => text(&printed).trim().to_string(),
            Err(Error::Failed(_)) => return refused(&format!("there is no commit {named}")),
            Err(other) => return Err(other),
        };
        let commit = log::parse(&self.run(&["log", "-1", log::FORMAT, &found])?)
            .into_iter()
            .next()
            .ok_or_else(|| Error::Unreadable(format!("the commit {found}")))?;
        let parent = commit.parents.first().cloned();
        Ok((commit, parent))
    }

    /// The commit `named` names.
    pub fn commit_info(&self, named: &str) -> Done<Commit> {
        Ok(self.commit_named(named)?.0)
    }

    /// The commits from the one checked out back along each first
    /// parent, newest first: at most `count`. None if there is no
    /// commit yet.
    pub fn first_parents(&self, count: usize) -> Done<Vec<String>> {
        if !self.has_commits() {
            return Ok(Vec::new());
        }
        let count = format!("--max-count={count}");
        let printed = self.run(&["rev-list", "--first-parent", &count, "HEAD"])?;
        Ok(text(&printed)
            .lines()
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect())
    }

    /// What is compared to show what `commit` did: its first parent
    /// and it, or for a first commit, nothing and it.
    fn against(commit: &Commit, parent: Option<&String>) -> Vec<String> {
        match parent {
            Some(parent) => vec![parent.clone(), commit.id.clone()],
            None => vec!["--root".to_string(), commit.id.clone()],
        }
    }

    /// A commit: its whole message, and the files it changed against
    /// its first parent.
    pub fn show(&self, commit: &str) -> Done<Shown> {
        let (commit, parent) = self.commit_named(commit)?;
        let message = text(&self.run(&["show", "-s", "--format=%B", &commit.id])?)
            .trim_end_matches('\n')
            .to_string();
        let mut args = vec![
            "diff-tree",
            "-r",
            "-z",
            "-M",
            "--name-status",
            "--no-commit-id",
        ];
        let between = Self::against(&commit, parent.as_ref());
        args.extend(between.iter().map(String::as_str));
        let printed = self.run(&args)?;
        let mut files = changed_files(&printed);
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(Shown {
            commit,
            message,
            files,
        })
    }

    /// What `commit` did to the file at `path` (against its first
    /// parent), which was at `from` before if the commit renamed it.
    /// A file it did not change has no hunks.
    pub fn commit_diff(&self, commit: &str, path: &str, from: Option<&str>) -> Done<FileDiff> {
        let (commit, parent) = self.commit_named(commit)?;
        // `diff` compares a commit only with a commit; `diff-tree`
        // compares the first with nothing too.
        let mut args = diff_args("diff-tree");
        args.extend(["-p", "-r", "-M", "--no-commit-id"]);
        let between = Self::against(&commit, parent.as_ref());
        args.extend(between.iter().map(String::as_str));
        let mut paths = vec![path];
        paths.extend(from);
        let printed = self.run_on(&args, &paths)?;
        let mut found = FileDiff::parse(&printed)
            .into_iter()
            .find(|diff| diff.path == path)
            .unwrap_or_else(|| FileDiff {
                path: path.to_string(),
                ..FileDiff::default()
            });
        found.mark_within();
        Ok(found)
    }

    /// What git holds of a file: `:path` is what the index has,
    /// `HEAD:path` what the last commit has.
    pub fn blob(&self, spec: &str) -> Done<Vec<u8>> {
        self.run(&["cat-file", "blob", spec])
    }

    // What has changed since a commit, and what a commit holds.

    /// The commit the checkout is compared with when it is compared
    /// with `name`: where the two last had a commit in common, so that
    /// what `name` has done since is not counted as the checkout's.
    /// `HEAD` is the last commit itself.
    pub fn base_of(&self, name: &str) -> Done<String> {
        if name.starts_with('-') || name.trim().is_empty() {
            return Err(Error::Failed(crate::Failure {
                command: String::new(),
                status: None,
                message: format!("{name:?} is not the name of a commit"),
            }));
        }
        let printed = if name == "HEAD" {
            self.run(&["rev-parse", "--verify", "-q", "HEAD^{commit}"])?
        } else {
            self.run(&["merge-base", name, "HEAD"])?
        };
        Ok(text(&printed).trim().to_string())
    }

    /// The lines of the working tree that are not as `commit` has
    /// them, file by file: committed since, staged, or neither. A file
    /// git has never been told of is changed as a whole, as is one
    /// added since; one that is ignored or gone is not listed.
    pub fn changed_since(&self, commit: &str) -> Done<Vec<LinesChanged>> {
        let mut args = vec!["-c", "core.quotePath=false"];
        args.extend(diff_args("diff"));
        args.extend(["-U0", "--no-renames", commit, "--"]);
        let mut changed: Vec<LinesChanged> = FileDiff::parse(&self.run(&args)?)
            .into_iter()
            .filter_map(|file| {
                // No lines on the new side: the file is gone.
                if file
                    .hunks
                    .iter()
                    .all(|hunk| hunk.new_start == 0 && hunk.new_count == 0)
                {
                    return None;
                }
                // All of the new side and none of the old: it is new.
                let whole = file.hunks.len() == 1
                    && file.hunks[0].old_start == 0
                    && file.hunks[0].old_count == 0;
                let ranges = if whole {
                    Vec::new()
                } else {
                    file.hunks
                        .iter()
                        .map(|hunk| match hunk.new_count {
                            // Lines taken out: what is on either
                            // side of where they were.
                            0 => (hunk.new_start.saturating_sub(1), 2),
                            count => (hunk.new_start.saturating_sub(1), count),
                        })
                        .collect()
                };
                Some(LinesChanged {
                    path: file.path,
                    whole,
                    ranges,
                })
            })
            .collect();
        let untracked = self.run(&["ls-files", "--others", "--exclude-standard", "-z"])?;
        changed.extend(
            untracked
                .split(|byte| *byte == 0)
                .filter(|path| !path.is_empty())
                .map(|path| LinesChanged {
                    path: text(path),
                    whole: true,
                    ranges: Vec::new(),
                }),
        );
        Ok(changed)
    }

    /// Every file `commit` holds, by its path from the repository's
    /// top folder.
    pub fn files_at(&self, commit: &str) -> Done<Vec<String>> {
        let printed = self.run(&["ls-tree", "-r", "-z", "--name-only", commit])?;
        Ok(printed
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
            .map(text)
            .collect())
    }

    /// What `commit` holds of each of `paths`, in the order asked for:
    /// one git is run for them all. A path the commit has no file at
    /// is left out, as is one with a line feed in its name.
    pub fn texts_at(&self, commit: &str, paths: &[String]) -> Done<Vec<(String, Vec<u8>)>> {
        let asked: Vec<&String> = paths.iter().filter(|path| !path.contains('\n')).collect();
        let mut input = Vec::new();
        for path in &asked {
            input.extend_from_slice(format!("{commit}:{path}\n").as_bytes());
        }
        let printed = self.feed(&["cat-file", "--batch"], &input)?;
        let mut texts = Vec::new();
        let mut rest = printed.as_slice();
        for path in asked {
            // `<id> <kind> <size>`, or `<what was asked> missing`.
            let Some(end) = rest.iter().position(|byte| *byte == b'\n') else {
                break;
            };
            let header = text(&rest[..end]);
            rest = &rest[end + 1..];
            let mut words = header.rsplitn(3, ' ');
            let (size, kind) = (words.next(), words.next());
            let Some(size) = size.and_then(|size| size.parse::<usize>().ok()) else {
                continue;
            };
            if rest.len() < size {
                break;
            }
            if kind == Some("blob") {
                texts.push((path.clone(), rest[..size].to_vec()));
            }
            // The object, and the line feed after it.
            rest = &rest[(size + 1).min(rest.len())..];
        }
        Ok(texts)
    }

    // Staging.

    /// Stages `paths` as they are: changed, new, or gone.
    pub fn stage(&self, paths: &[&str]) -> Done {
        self.run_on(&["add", "-A"], paths).map(drop)
    }

    /// Takes `paths` back out of what is staged, leaving the files as
    /// they are.
    ///
    /// A file staged as renamed is unstaged by its new name whole: its
    /// old name, whose removal is the other side of the rename, is
    /// unstaged with it.
    pub fn unstage(&self, paths: &[&str]) -> Done {
        if self.has_commits() {
            let renamed = self.staged_renames()?;
            let mut all = paths.to_vec();
            for file in &renamed {
                if let Some(from) = &file.from
                    && paths.contains(&file.path.as_str())
                    && !all.contains(&from.as_str())
                {
                    all.push(from);
                }
            }
            self.run_on(&["restore", "--staged"], &all).map(drop)
        } else {
            // Before the first commit there is nothing to restore
            // from: unstaged is not in the index at all.
            self.run_on(&["rm", "--cached", "-r", "-q"], paths)
                .map(drop)
        }
    }

    /// The files staged as renamed or copied, each with where it came
    /// from.
    fn staged_renames(&self) -> Done<Vec<ChangedFile>> {
        let printed = self.run(&["diff", "--cached", "-M", "-z", "--name-status"])?;
        Ok(changed_files(&printed)
            .into_iter()
            .filter(|file| file.from.is_some())
            .collect())
    }

    /// Where the file staged at `path` was renamed or copied from, if
    /// it was.
    fn staged_from(&self, path: &str) -> Done<Option<String>> {
        Ok(self
            .staged_renames()?
            .into_iter()
            .find(|file| file.path == path)
            .and_then(|file| file.from))
    }

    /// Stages everything.
    pub fn stage_all(&self) -> Done {
        self.run(&["add", "-A"]).map(drop)
    }

    /// Unstages everything.
    pub fn unstage_all(&self) -> Done {
        if self.has_commits() {
            self.run(&["reset", "-q"]).map(drop)
        } else {
            self.run(&["rm", "--cached", "-r", "-q", "."]).map(drop)
        }
    }

    /// Puts `patch` on the index, or with `back` takes it off.
    fn apply_to_index(&self, patch: &[u8], back: bool) -> Done {
        let mut args = vec!["apply", "--cached", "--whitespace=nowarn"];
        if back {
            args.push("-R");
        }
        args.push("-");
        self.feed(&args, patch).map(drop)
    }

    /// A local freshness check for a displayed diff. Includes the original
    /// bytes even when display text was decoded lossily.
    pub fn review_key(&self, diff: &FileDiff, side: Side) -> String {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut key = DefaultHasher::new();
        self.root().hash(&mut key);
        (side == Side::Index).hash(&mut key);
        diff.path.hash(&mut key);
        diff.header.hash(&mut key);
        diff.untracked.hash(&mut key);
        diff.binary.hash(&mut key);
        diff.binary_review.hash(&mut key);
        if side == Side::Worktree
            && let Ok(m) = self.root().join(&diff.path).symlink_metadata()
        {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt as _;
                (m.dev(), m.ino(), m.mode(), m.ctime(), m.ctime_nsec()).hash(&mut key);
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt as _;
                (
                    m.creation_time(),
                    m.last_write_time(),
                    m.file_attributes(),
                    m.file_size(),
                )
                    .hash(&mut key);
            }
        }
        for hunk in &diff.hunks {
            hunk.old_start.hash(&mut key);
            hunk.new_start.hash(&mut key);
            for line in &hunk.lines {
                line.raw.hash(&mut key);
                line.text.hash(&mut key);
                std::mem::discriminant(&line.kind).hash(&mut key);
                line.no_newline.hash(&mut key);
            }
        }
        format!("{:016x}", key.finish())
    }

    /// Only use a patch from the exact diff that passed the review check.
    pub fn reviewed_diff(&self, path: &str, side: Side, review: Option<&str>) -> Done<FileDiff> {
        let diff = self.diff(path, side)?;
        if review.is_some_and(|key| key != self.review_key(&diff, side)) {
            return refused("The file changed since review. Reopen the diff and try again.");
        }
        Ok(diff)
    }

    /// Stages one hunk of what is not staged of `path`: the hunks are
    /// those `diff(path, Side::Worktree)` gives, counted from 0.
    pub fn stage_hunk(&self, path: &str, hunk: usize) -> Done {
        self.reviewed_stage_hunk(path, hunk, None)
    }

    /// Like stage_hunk, refusing a stale review before applying its patch.
    pub fn reviewed_stage_hunk(&self, path: &str, hunk: usize, review: Option<&str>) -> Done {
        let diff = self.reviewed_diff(path, Side::Worktree, review)?;
        if diff.untracked && hunk == 0 {
            return self.stage(&[path]);
        }
        match diff.patch(hunk) {
            Some(patch) => self.apply_to_index(&patch, false),
            None => refused("there is no such change to stage"),
        }
    }

    /// Unstages one hunk of what is staged of `path`: the hunks are
    /// those `diff(path, Side::Index)` gives.
    pub fn unstage_hunk(&self, path: &str, hunk: usize) -> Done {
        self.reviewed_unstage_hunk(path, hunk, None)
    }

    /// Like unstage_hunk, refusing a stale review before applying its patch.
    pub fn reviewed_unstage_hunk(&self, path: &str, hunk: usize, review: Option<&str>) -> Done {
        match self.reviewed_diff(path, Side::Index, review)?.patch(hunk) {
            Some(patch) => self.apply_to_index(&patch, true),
            None => refused("there is no such change to unstage"),
        }
    }

    /// Stages some lines of a hunk of what is not staged of `path`:
    /// `lines` count every line of the hunk from 0, and each must be
    /// one that was added or removed.
    pub fn stage_lines(&self, path: &str, hunk: usize, lines: &[usize]) -> Done {
        self.reviewed_stage_lines(path, hunk, lines, None)
    }

    /// Like stage_lines, refusing a stale review before applying its patch.
    pub fn reviewed_stage_lines(
        &self,
        path: &str,
        hunk: usize,
        lines: &[usize],
        review: Option<&str>,
    ) -> Done {
        let diff = self.reviewed_diff(path, Side::Worktree, review)?;
        if diff.untracked {
            return refused("a file git does not know yet can only be staged whole");
        }
        match diff.patch_of_lines(hunk, lines, Direction::Forward) {
            Some(patch) => self.apply_to_index(&patch, false),
            None => refused("those are not changed lines that can be staged"),
        }
    }

    /// Unstages some lines of a hunk of what is staged of `path`.
    pub fn unstage_lines(&self, path: &str, hunk: usize, lines: &[usize]) -> Done {
        self.reviewed_unstage_lines(path, hunk, lines, None)
    }

    /// Like unstage_lines, refusing a stale review before applying its patch.
    pub fn reviewed_unstage_lines(
        &self,
        path: &str,
        hunk: usize,
        lines: &[usize],
        review: Option<&str>,
    ) -> Done {
        match self
            .reviewed_diff(path, Side::Index, review)?
            .patch_of_lines(hunk, lines, Direction::Reverse)
        {
            Some(patch) => self.apply_to_index(&patch, true),
            None => refused("those are not changed lines that can be unstaged"),
        }
    }

    /// Capture the exact staged versions that a whole-file discard would restore.
    pub fn discard_index_key(&self, paths: &[&str]) -> Done<String> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut state = DefaultHasher::new();
        self.run_on(&["ls-files", "--stage", "-z"], paths)?
            .hash(&mut state);
        Ok(format!("{:016x}", state.finish()))
    }

    /// Throws away what is not staged of `paths`: a file git knows goes
    /// back to what the index holds, and one it does not is removed.
    /// What is thrown away is gone for good.
    pub fn discard(&self, paths: &[&str]) -> Done {
        let status = self.status()?;
        let unknown: Vec<&str> = paths
            .iter()
            .copied()
            .filter(|path| {
                status
                    .entries
                    .iter()
                    .any(|entry| entry.path == *path && entry.worktree == Change::Untracked)
            })
            .collect();
        let known: Vec<&str> = paths
            .iter()
            .copied()
            .filter(|path| !unknown.contains(path))
            .collect();
        if !known.is_empty() {
            self.run_on(&["restore", "--worktree"], &known)?;
        }
        if !unknown.is_empty() {
            self.run_on(&["clean", "-f", "-q"], &unknown)?;
        }
        Ok(())
    }

    /// Throws away some lines of a hunk of what is not staged of
    /// `path`: `lines` count every line of the hunk from 0, and each
    /// must be one that was added or removed. Gone for good.
    pub fn discard_lines(&self, path: &str, hunk: usize, lines: &[usize]) -> Done {
        self.reviewed_discard_lines(path, hunk, lines, None)
    }

    /// Like discard_lines, refusing a stale review before applying its patch.
    pub fn reviewed_discard_lines(
        &self,
        path: &str,
        hunk: usize,
        lines: &[usize],
        review: Option<&str>,
    ) -> Done {
        // The file has all of the hunk's changes: the lines chosen are
        // taken back off it, and the rest stay.
        match self
            .reviewed_diff(path, Side::Worktree, review)?
            .patch_of_lines(hunk, lines, Direction::Reverse)
        {
            Some(patch) => self
                .feed(&["apply", "-R", "--whitespace=nowarn", "-"], &patch)
                .map(drop),
            None => refused("those are not changed lines that can be discarded"),
        }
    }

    /// Throws away one hunk of what is not staged of `path`. Gone for
    /// good.
    pub fn discard_hunk(&self, path: &str, hunk: usize) -> Done {
        self.reviewed_discard_hunk(path, hunk, None)
    }

    /// Like discard_hunk, refusing a stale review before applying its patch.
    pub fn reviewed_discard_hunk(&self, path: &str, hunk: usize, review: Option<&str>) -> Done {
        match self
            .reviewed_diff(path, Side::Worktree, review)?
            .patch(hunk)
        {
            Some(patch) => self
                .feed(&["apply", "-R", "--whitespace=nowarn", "-"], &patch)
                .map(drop),
            None => refused("there is no such change to discard"),
        }
    }

    // Commits.

    /// Commits what is staged with `message`, or with `amend` puts it
    /// and the message in place of the last commit; amending with no
    /// message keeps the one the commit had. The commit made.
    pub fn commit(&self, message: &str, amend: bool) -> Done<Commit> {
        match (message.trim().is_empty(), amend) {
            (true, false) => return refused("a commit needs a message"),
            (true, true) => {
                self.run(&["commit", "-q", "--amend", "--no-edit"])?;
            }
            (false, _) => {
                let mut args = vec!["commit", "-q", "-F", "-"];
                if amend {
                    args.push("--amend");
                }
                self.feed(&args, message.as_bytes())?;
            }
        }
        self.log(1, 0, false, None)?
            .into_iter()
            .next()
            .ok_or_else(|| Error::Unreadable("the commit that was just made".to_string()))
    }

    /// The log: `count` commits after the first `skip`, newest first,
    /// every commit before its parents. Of every branch with `all`,
    /// and only the commits that changed `path` if one is given.
    pub fn log(
        &self,
        count: usize,
        skip: usize,
        all: bool,
        path: Option<&str>,
    ) -> Done<Vec<Commit>> {
        if !all && !self.has_commits() {
            return Ok(Vec::new());
        }
        let (count, skip) = (format!("--max-count={count}"), format!("--skip={skip}"));
        let mut args = vec!["log", "--topo-order", log::FORMAT, &count, &skip];
        if all {
            args.push("--all");
        }
        let printed = match path {
            Some(path) => {
                args.push("--follow");
                self.run_on(&args, &[path])?
            }
            None => self.run(&args)?,
        };
        Ok(log::parse(&printed))
    }

    /// Who last changed each line of the file at `path`: as it is in
    /// the folder, or as `contents` has it (what is in an editor).
    pub fn blame(&self, path: &str, contents: Option<&[u8]>) -> Done<Vec<BlameLine>> {
        let printed = match contents {
            Some(contents) => self.feed(
                &["blame", "--porcelain", "--contents", "-", "--", path],
                contents,
            )?,
            None => self.run(&["blame", "--porcelain", "--", path])?,
        };
        Ok(blame_lines(&printed))
    }

    /// The last `count` places the checkout has been, newest first.
    pub fn reflog(&self, count: usize) -> Done<Vec<ReflogEntry>> {
        if !self.has_commits() {
            return Ok(Vec::new());
        }
        let count = format!("--max-count={count}");
        let printed = self.run(&["reflog", "--format=%H%x1f%gd%x1f%gs%x1f%ct%x1e", &count])?;
        Ok(text(&printed)
            .split(log::END)
            .filter_map(|record| {
                let mut parts = record.trim_start_matches('\n').split(log::PART);
                Some(ReflogEntry {
                    commit: parts.next().filter(|id| !id.is_empty())?.to_string(),
                    name: parts.next()?.to_string(),
                    what: parts.next()?.to_string(),
                    time: parts.next()?.parse().unwrap_or(0),
                })
            })
            .collect())
    }

    // Branches.

    /// Every branch, here and on remotes, in order of name, those here
    /// first.
    pub fn branches(&self) -> Done<Vec<Branch>> {
        let printed = self.run(&[
            "for-each-ref",
            "--format=%(refname)%1f%(objectname)%1f%(upstream:short)%1f%(upstream:track,nobracket)%1f%(HEAD)%1f%(committerdate:unix)%1f%(contents:subject)",
            "refs/heads",
            "refs/remotes",
        ])?;
        let remotes = text(&self.run(&["remote"])?);
        let remotes: Vec<&str> = remotes.lines().collect();
        Ok(text(&printed)
            .lines()
            .filter_map(|line| {
                let mut parts = line.split(log::PART);
                let named = parts.next()?;
                let (name, remote) = match named.strip_prefix("refs/heads/") {
                    Some(name) => (name, false),
                    None => (named.strip_prefix("refs/remotes/")?, true),
                };
                // A remote's own pointer at its main branch is not one.
                if remote && name.ends_with("/HEAD") {
                    return None;
                }
                let commit = parts.next()?.to_string();
                let upstream = parts
                    .next()
                    .filter(|upstream| !upstream.is_empty())
                    .map(str::to_string);
                let (ahead, behind) = track(parts.next()?);
                let remote_name = remote.then(|| remote_of(name, &remotes));
                Some(Branch {
                    name: name.to_string(),
                    remote,
                    remote_name,
                    current: parts.next()? == "*",
                    commit,
                    upstream,
                    ahead,
                    behind,
                    time: parts.next()?.parse().unwrap_or(0),
                    subject: parts.next().unwrap_or("").to_string(),
                })
            })
            .collect())
    }

    /// Makes the branch `name` at `base`, or where the checkout is,
    /// and with `switch` checks it out.
    pub fn create_branch(&self, name: &str, base: Option<&str>, switch: bool) -> Done {
        let mut args = if switch {
            vec!["switch", "-q", "-c", name]
        } else {
            vec!["branch", name]
        };
        args.extend(base);
        self.run(&args).map(drop)
    }

    /// Checks out the branch `name`. git refuses if that would lose
    /// changes.
    pub fn switch(&self, name: &str) -> Done {
        self.run(&["switch", "-q", name]).map(drop)
    }

    /// Checks out the commit `name` is on (a tag, a commit, a branch)
    /// with no branch checked out. git refuses if that would lose
    /// changes.
    pub fn switch_detached(&self, name: &str) -> Done {
        if name.is_empty() || name.starts_with('-') {
            return refused(&format!("{name} is not the name of a commit"));
        }
        self.run(&["switch", "-q", "--detach", name]).map(drop)
    }

    /// Deletes the branch `name`. Without `force` git refuses if it has
    /// commits that are nowhere else; with it, they are lost.
    pub fn delete_branch(&self, name: &str, force: bool) -> Done {
        self.run(&["branch", if force { "-D" } else { "-d" }, name])
            .map(drop)
    }

    /// Gives the branch `from` the name `to`.
    pub fn rename_branch(&self, from: &str, to: &str) -> Done {
        self.run(&["branch", "-m", from, to]).map(drop)
    }

    /// How many commits the branch `name` has that nothing else points
    /// at: what deleting it would lose.
    pub fn unmerged_commits(&self, name: &str) -> Done<u32> {
        let branch = format!("refs/heads/{name}");
        let but = format!("--exclude={branch}");
        let printed = self.run(&[
            "rev-list", "--count", &branch, "--not", &but, "--all", "HEAD",
        ])?;
        text(&printed)
            .trim()
            .parse()
            .map_err(|_| Error::Unreadable("a count of commits".to_string()))
    }

    // Tags.

    /// Every tag, in order of name.
    pub fn tags(&self) -> Done<Vec<Tag>> {
        let printed = self.run(&[
            "for-each-ref",
            "--format=%(refname)%1f%(objecttype)%1f%(objectname)%1f%(*objectname)%1f%(taggerdate:unix)%1f%(committerdate:unix)%1f%(*committerdate:unix)%1f%(contents:subject)",
            "refs/tags",
        ])?;
        Ok(text(&printed)
            .lines()
            .filter_map(|line| {
                let mut parts = line.split(log::PART);
                let name = parts.next()?.strip_prefix("refs/tags/")?.to_string();
                let annotated = parts.next()? == "tag";
                let (object, peeled) = (parts.next()?, parts.next()?);
                let (tagged, committed, peeled_committed) =
                    (parts.next()?, parts.next()?, parts.next()?);
                let subject = parts.next().unwrap_or("");
                let when = |time: &str| time.parse().unwrap_or(0);
                Some(if annotated {
                    Tag {
                        name,
                        commit: peeled.to_string(),
                        annotated,
                        message: Some(subject.to_string()),
                        time: when(if tagged.is_empty() {
                            peeled_committed
                        } else {
                            tagged
                        }),
                    }
                } else {
                    Tag {
                        name,
                        commit: object.to_string(),
                        annotated,
                        message: None,
                        time: when(committed),
                    }
                })
            })
            .collect())
    }

    /// Makes the tag `name` on `target`, or where the checkout is:
    /// annotated, saying `message`, if there is one, and otherwise a
    /// name and nothing more. git refuses a name that is taken.
    pub fn create_tag(&self, name: &str, target: Option<&str>, message: Option<&str>) -> Done {
        tag_name(name)?;
        if let Some(target) = target
            && (target.is_empty() || target.starts_with('-'))
        {
            return refused(&format!("{target} is not the name of a commit"));
        }
        let mut args = vec!["tag"];
        if let Some(message) = message {
            args.extend(["-a", "-m", message]);
        }
        args.push(name);
        args.extend(target);
        self.run(&args).map(drop)
    }

    /// Deletes the tag `name`, here only. An annotated tag's object,
    /// and its message, are gone for good; the commit it was on is not.
    pub fn delete_tag(&self, name: &str) -> Done {
        tag_name(name)?;
        self.run(&["tag", "-d", name]).map(drop)
    }

    /// Pushes the tag `name` to the remote the checked-out branch
    /// follows, or if it follows none, to `origin`, or to the only
    /// remote there is.
    pub fn push_tag(&self, name: &str) -> Done {
        self.push_tag_with(name, &Watch::new())
    }

    /// Pushes a tag, as [`push_tag`](Self::push_tag) does, telling
    /// `watch` how far it has got; called off, it stops.
    pub fn push_tag_with(&self, name: &str, watch: &Watch) -> Done {
        tag_name(name)?;
        let remotes = text(&self.run(&["remote"])?);
        let followed = match self.status()?.head.branch {
            Some(branch) => self
                .run(&["config", "--get", &format!("branch.{branch}.remote")])
                .map(|printed| text(&printed).trim().to_string())
                .ok(),
            None => None,
        };
        let Some(remote) = followed
            .as_deref()
            .and_then(|followed| remotes.lines().find(|remote| *remote == followed))
            .or_else(|| remotes.lines().find(|remote| *remote == "origin"))
            .or_else(|| remotes.lines().next())
        else {
            return refused("this repository has no remote to push to");
        };
        self.run_remote(&["push", "-q", remote, &format!("refs/tags/{name}")], watch)
    }

    // Stashes.

    /// What has been put away, newest first, each with the files it
    /// holds.
    pub fn stashes(&self) -> Done<Vec<Stash>> {
        let printed = self.run(&[
            "stash",
            "list",
            "--format=%gd%x1f%H%x1f%P%x1f%ct%x1f%gs%x1e",
        ])?;
        let listed: Vec<_> = text(&printed)
            .split(log::END)
            .filter_map(|record| {
                let mut parts = record.trim_start_matches('\n').split(log::PART);
                let name = parts.next().filter(|name| !name.is_empty())?.to_string();
                Some((
                    name,
                    parts.next()?.to_string(),
                    parts.next()?.split(' ').count(),
                    parts.next()?.parse().unwrap_or(0),
                    parts.next()?.to_string(),
                ))
            })
            .collect();
        listed
            .into_iter()
            .enumerate()
            .map(|(index, (name, commit, parents, time, message))| {
                let files = self.stash_files(&commit, parents)?;
                Ok(Stash {
                    index,
                    name,
                    message,
                    commit,
                    time,
                    files,
                })
            })
            .collect()
    }

    /// The files the stash `commit` holds. Its first parent is where
    /// the checkout was, and it is what the files git knew were made;
    /// a third parent, if it has one, holds the files git did not
    /// know.
    fn stash_files(&self, commit: &str, parents: usize) -> Done<Vec<String>> {
        let paths = |printed: Vec<u8>| -> Vec<String> {
            printed
                .split(|byte| *byte == 0)
                .filter(|path| !path.is_empty())
                .map(text)
                .collect()
        };
        let before = format!("{commit}^1");
        let mut files = paths(self.run(&[
            "diff-tree",
            "-r",
            "-z",
            "--name-only",
            "--no-commit-id",
            &before,
            commit,
        ])?);
        if parents >= 3 {
            let unknown = format!("{commit}^3");
            files.extend(paths(self.run(&[
                "ls-tree",
                "-r",
                "-z",
                "--name-only",
                "--full-tree",
                &unknown,
            ])?));
        }
        files.sort();
        files.dedup();
        Ok(files)
    }

    /// The newest stash's commit, if there is a stash.
    fn newest_stash(&self) -> Option<Vec<u8>> {
        self.run(&["rev-parse", "-q", "--verify", "refs/stash"])
            .ok()
    }

    /// Puts away what has changed, saying `message` of it; and with
    /// `untracked`, the files git does not know too. Whether there was
    /// anything to put away.
    pub fn stash(&self, message: Option<&str>, untracked: bool) -> Done<bool> {
        self.stash_some(message, untracked, &[])
    }

    /// As `stash`, but puts away only what has changed in `paths`
    /// (all of it if there are none), leaving the rest as it is:
    /// `git stash push -- paths`. Whether there was anything in them
    /// to put away.
    pub fn stash_some(
        &self,
        message: Option<&str>,
        untracked: bool,
        paths: &[String],
    ) -> Done<bool> {
        let before = self.newest_stash();
        let mut args = vec!["stash", "push", "-q"];
        if untracked {
            args.push("-u");
        }
        if let Some(message) = message {
            args.extend(["-m", message]);
        }
        if paths.is_empty() {
            self.run(&args)?;
        } else {
            let names: Vec<_> = paths.iter().map(String::as_str).collect();
            self.run_on(&args, &names)?;
        }
        Ok(self.newest_stash() != before)
    }

    fn stash_do(&self, what: &str, index: usize) -> Done {
        self.run(&["stash", what, "-q", &format!("stash@{{{index}}}")])
            .map(drop)
    }

    /// Brings stash `index` back, and keeps it.
    pub fn stash_apply(&self, index: usize) -> Done {
        self.stash_do("apply", index)
    }

    /// Brings stash `index` back, and lets it go.
    pub fn stash_pop(&self, index: usize) -> Done {
        self.stash_do("pop", index)
    }

    /// Lets stash `index` go without bringing it back. Gone for good.
    pub fn stash_drop(&self, index: usize) -> Done {
        self.stash_do("drop", index)
    }

    // Remotes.

    /// Fetches what the remote has.
    pub fn fetch(&self) -> Done {
        self.fetch_with(&Watch::new())
    }

    /// Fetches, as [`fetch`](Self::fetch) does, telling `watch` how
    /// far it has got; called off, it stops. See [`Watch`].
    pub fn fetch_with(&self, watch: &Watch) -> Done {
        self.run_remote(&["fetch", "-q"], watch)
    }

    /// Fetches, and brings what was fetched into the branch, as a
    /// person's settings say to.
    pub fn pull(&self) -> Done {
        self.pull_with(&Watch::new())
    }

    /// Pulls, as [`pull`](Self::pull) does, telling `watch` how far it
    /// has got; called off, it stops, and what was half brought in is
    /// as git leaves it when stopped.
    pub fn pull_with(&self, watch: &Watch) -> Done {
        self.run_remote(&["pull", "-q"], watch)
    }

    /// Pushes the branch that is checked out. See [`Push`].
    pub fn push(&self, how: Push) -> Done {
        self.push_with(how, &Watch::new())
    }

    /// Pushes, as [`push`](Self::push) does, telling `watch` how far it
    /// has got; called off, it stops.
    pub fn push_with(&self, how: Push, watch: &Watch) -> Done {
        match how {
            Push::Plain => self.run_remote(&["push", "-q"], watch),
            Push::ForceWithLease => self.run_remote(&["push", "-q", "--force-with-lease"], watch),
            Push::SetUpstream => {
                let Some(branch) = self.status()?.head.branch else {
                    return refused("no branch is checked out to push");
                };
                let remotes = text(&self.run(&["remote"])?);
                let Some(remote) = remotes
                    .lines()
                    .find(|remote| *remote == "origin")
                    .or_else(|| remotes.lines().next())
                else {
                    return refused("this repository has no remote to push to");
                };
                self.run_remote(&["push", "-q", "-u", remote, &branch], watch)
            }
        }
    }

    /// Runs one of the commands that talk to a remote, watched: asked
    /// to say how far it has got if anything hears.
    fn run_remote(&self, args: &[&str], watch: &Watch) -> Done {
        let mut args = args.to_vec();
        if watch.hears() {
            args.insert(2, "--progress");
        }
        self.git.run_watched(&self.root, &args, watch).map(drop)
    }

    // Worktrees.

    /// Every worktree of the repository, with what each is on and how
    /// it stands.
    pub fn worktrees(&self) -> Done<Vec<Worktree>> {
        let printed = self.run(&["worktree", "list", "--porcelain", "-z"])?;
        let mut worktrees = Vec::new();
        let mut current: Option<Worktree> = None;
        for field in printed.split(|byte| *byte == 0) {
            let field = String::from_utf8_lossy(field);
            let (key, value) = field.split_once(' ').unwrap_or((field.as_ref(), ""));
            // An empty field ends a worktree.
            if key.is_empty() {
                worktrees.extend(current.take());
                continue;
            }
            if key == "worktree" {
                worktrees.extend(current.take());
                current = Some(Worktree {
                    path: native(value),
                    ..Worktree::default()
                });
                continue;
            }
            let Some(worktree) = current.as_mut() else {
                continue;
            };
            match key {
                "HEAD" => worktree.head = Some(value.to_string()),
                "branch" => {
                    worktree.branch = Some(
                        value
                            .strip_prefix("refs/heads/")
                            .unwrap_or(value)
                            .to_string(),
                    )
                }
                "detached" => worktree.detached = true,
                "bare" => worktree.bare = true,
                "locked" => worktree.locked = Some(value.to_string()),
                "prunable" => worktree.prunable = Some(value.to_string()),
                _ => {}
            }
        }
        worktrees.extend(current);
        for worktree in &mut worktrees {
            let folder = Path::new(&worktree.path);
            worktree.current = folder == self.root;
            if worktree.bare || !folder.is_dir() {
                continue;
            }
            // How it stands is its own to say: each is asked.
            if let Ok(status) = Self::status_in(&self.git, folder) {
                worktree.changes = u32::try_from(status.entries.len()).unwrap_or(u32::MAX);
                worktree.upstream = status.head.upstream;
                worktree.ahead = status.head.ahead;
                worktree.behind = status.head.behind;
            }
            if let Ok(last) = self.git.run(folder, &["log", "-1", "--format=%ct%x1f%s"])
                && let Some((time, subject)) =
                    text(&last).trim_end_matches('\n').split_once(log::PART)
            {
                worktree.time = time.parse().unwrap_or(0);
                worktree.subject = subject.to_string();
            }
        }
        Ok(worktrees)
    }

    /// Makes a worktree at `path`.
    pub fn add_worktree(&self, path: &Path, new: &NewWorktree) -> Done {
        let path = path.to_string_lossy();
        let mut args = vec!["worktree", "add", "-q"];
        match new {
            NewWorktree::Branch { name, base } => {
                args.extend(["-b", name.as_str(), path.as_ref()]);
                args.extend(base.as_deref());
            }
            NewWorktree::Existing(branch) => args.extend([path.as_ref(), branch.as_str()]),
            NewWorktree::Detached(commit) => {
                args.extend(["--detach", path.as_ref(), commit.as_str()])
            }
        }
        self.run(&args).map(drop)
    }

    /// Removes the worktree at `path`: its folder, not its branch.
    /// Without `force` git refuses if it holds changes or files git
    /// does not know; with it, they are lost.
    pub fn remove_worktree(&self, path: &Path, force: bool) -> Done {
        let path = path.to_string_lossy();
        let mut args = vec!["worktree", "remove"];
        if force {
            args.push("--force");
        }
        args.push(path.as_ref());
        self.run(&args).map(drop)
    }

    /// Removes the worktree at `path` even though it is locked, and
    /// whatever changes it holds: `git worktree remove -f -f`. Its
    /// branch is kept.
    pub fn remove_locked_worktree(&self, path: &Path) -> Done {
        let path = path.to_string_lossy();
        self.run(&["worktree", "remove", "-f", "-f", path.as_ref()])
            .map(drop)
    }

    /// Forgets the worktrees whose folders are gone.
    pub fn prune_worktrees(&self) -> Done {
        self.run(&["worktree", "prune"]).map(drop)
    }

    /// Locks the worktree at `path`, so that it is not pruned or
    /// removed, saying why if a reason is given.
    pub fn lock_worktree(&self, path: &Path, reason: Option<&str>) -> Done {
        let path = path.to_string_lossy();
        let mut args = vec!["worktree", "lock"];
        if let Some(reason) = reason {
            args.extend(["--reason", reason]);
        }
        args.push(path.as_ref());
        self.run(&args).map(drop)
    }

    /// Unlocks the worktree at `path`.
    pub fn unlock_worktree(&self, path: &Path) -> Done {
        self.run(&["worktree", "unlock", path.to_string_lossy().as_ref()])
            .map(drop)
    }

    // Submodules.

    /// Every submodule this repository's index records, in order of
    /// path, with where each is and how it stands.
    pub fn submodules(&self) -> Done<Vec<Submodule>> {
        // What the index records: a submodule is an entry of mode
        // 160000. In a conflict there are several of one path; the
        // first is kept, which is the merged one if there is one.
        let staged = self.run(&["ls-files", "-s", "-z"])?;
        let mut submodules: Vec<Submodule> = Vec::new();
        for record in staged.split(|byte| *byte == 0).filter(|r| !r.is_empty()) {
            let record = text(record);
            // <mode> <object> <stage>\t<path>
            let Some((about, path)) = record.split_once('\t') else {
                return Err(Error::Unreadable(format!("a line of ls-files: {record:?}")));
            };
            let mut about = about.split(' ');
            if about.next() != Some("160000") {
                continue;
            }
            let Some(object) = about.next() else {
                return Err(Error::Unreadable(format!("a line of ls-files: {record:?}")));
            };
            if submodules.last().is_some_and(|last| last.path == path) {
                continue;
            }
            submodules.push(Submodule {
                name: path.to_string(),
                path: path.to_string(),
                recorded: object.to_string(),
                ..Submodule::default()
            });
        }
        if submodules.is_empty() {
            return Ok(submodules);
        }

        // Each one's name and URL, from `.gitmodules`, by its path.
        let mut names: HashMap<String, String> = HashMap::new();
        let mut urls: HashMap<String, String> = HashMap::new();
        if self.root.join(".gitmodules").is_file() {
            let listed = self.run(&[
                "config",
                "-f",
                ".gitmodules",
                "-z",
                "--get-regexp",
                r"^submodule\..*\.(path|url)$",
            ]);
            // git exits 1 when nothing matches.
            let listed = match listed {
                Ok(listed) => listed,
                Err(Error::Failed(failure)) if failure.status == Some(1) => Vec::new(),
                Err(other) => return Err(other),
            };
            for pair in listed.split(|byte| *byte == 0).filter(|p| !p.is_empty()) {
                let pair = text(pair);
                let (key, value) = pair.split_once('\n').unwrap_or((pair.as_str(), ""));
                let Some(key) = key.strip_prefix("submodule.") else {
                    continue;
                };
                if let Some(name) = key.strip_suffix(".path") {
                    names.insert(value.to_string(), name.to_string());
                } else if let Some(name) = key.strip_suffix(".url") {
                    urls.insert(name.to_string(), value.to_string());
                }
            }
        }

        // What has changed in each, as git sees it whatever a
        // person's settings say it is to show.
        let printed = self.run(&[
            "status",
            "--porcelain=v2",
            "-z",
            "--untracked-files=no",
            "--ignore-submodules=none",
        ])?;
        let changes: HashMap<String, SubmoduleChanges> = Status::parse(&printed)?
            .entries
            .into_iter()
            .filter_map(|entry| Some((entry.path, entry.submodule?)))
            .collect();

        for submodule in &mut submodules {
            if let Some(name) = names.get(&submodule.path) {
                submodule.name.clone_from(name);
            }
            submodule.url = urls.get(&submodule.name).cloned();
            // Not checked out, its folder has no repository of its
            // own, and git there would answer for this one.
            let folder = self.root.join(&submodule.path);
            if folder.join(".git").exists() {
                submodule.checked_out = self
                    .git
                    .run(&folder, &["rev-parse", "-q", "--verify", "HEAD"])
                    .ok()
                    .map(|head| text(&head).trim_end().to_string());
            }
            let changed = changes.get(&submodule.path).copied().unwrap_or_default();
            submodule.state = match &submodule.checked_out {
                None => SubmoduleState::NotInitialized,
                Some(_) if changed.modified || changed.untracked => SubmoduleState::Changed,
                Some(head) if *head != submodule.recorded => SubmoduleState::Moved,
                Some(_) => SubmoduleState::UpToDate,
            };
        }
        submodules.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(submodules)
    }

    /// Checks out in each submodule at `paths` (every one, if there
    /// are none) the commit recorded for it, as a person's settings
    /// say to (`git submodule update`). With `init`, those not yet
    /// checked out are cloned first; without, they are left. This may
    /// go to the network.
    ///
    /// A submodule moved to another commit is left at the recorded one,
    /// and commits made there on no branch are then on no branch at
    /// all. git refuses to check out over changes in files it knows.
    pub fn update_submodules(&self, init: bool, paths: &[&str]) -> Done {
        self.update_submodules_with(init, paths, &Watch::new())
    }

    /// Updates submodules, as
    /// [`update_submodules`](Self::update_submodules) does, telling
    /// `watch` how far it has got; called off, it stops, and a
    /// submodule half cloned is as git leaves it when stopped.
    pub fn update_submodules_with(&self, init: bool, paths: &[&str], watch: &Watch) -> Done {
        let mut args = vec!["submodule", "update", "-q"];
        if init {
            args.push("--init");
        }
        args.push("--");
        args.extend_from_slice(paths);
        self.run_remote(&args, watch)
    }

    // Conflicts.

    /// Settles the conflict in `path` by taking one side whole, and
    /// stages it.
    pub fn resolve(&self, path: &str, with: Resolve) -> Done {
        let side = match with {
            Resolve::Ours => "--ours",
            Resolve::Theirs => "--theirs",
        };
        self.run_on(&["checkout", side], &[path])?;
        self.run_on(&["add"], &[path]).map(drop)
    }

    /// How long the conflict markers git writes into `path` are: its
    /// `conflict-marker-size` attribute, or seven.
    fn marker_size(&self, path: &str) -> Done<usize> {
        // With -z: the path, the attribute, and its value, each ended
        // with a nul.
        let printed = self.run_on(&["check-attr", "-z", "conflict-marker-size"], &[path])?;
        Ok(printed
            .split(|byte| *byte == 0)
            .nth(2)
            .and_then(|value| std::str::from_utf8(value).ok()?.parse().ok())
            .filter(|size| *size > 0)
            .unwrap_or(MARKER_SIZE))
    }

    fn working_file(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    /// The conflicts git marked in the file at `path`, as the file is
    /// now. A file with none, or whose markers are not as git writes
    /// them, has none.
    pub fn conflicts(&self, path: &str) -> Done<Conflicts> {
        let size = self.marker_size(path)?;
        let text = std::fs::read(self.working_file(path))
            .map_err(|error| Error::Refused(format!("{path} cannot be read: {error}")))?;
        Ok(conflict::parse(&text, size))
    }

    /// Settles conflict `index` of `path` (from 0, as [`Repo::conflicts`]
    /// lists them now) with the lines `take` says, and leaves every
    /// other byte of the file as it is. When that was the last
    /// conflict in a file git has as unmerged, the file is staged, as
    /// [`Repo::resolve`] does. So the conflicts that are left are
    /// numbered again: ask for them again after each.
    ///
    /// With `key`, the block numbered `index` must still have the key
    /// [`Repo::conflicts`] gave it ([`crate::Region::key`]); if the file
    /// has changed since, so that it does not, nothing is done and the
    /// answer is [`Error::Refused`].
    ///
    /// What is not taken is gone from the file, and is in no commit if
    /// it was typed since the merge stopped.
    pub fn resolve_region(&self, path: &str, index: usize, key: Option<&str>, take: Take) -> Done {
        let size = self.marker_size(path)?;
        let file = self.working_file(path);
        let text = std::fs::read(&file)
            .map_err(|error| Error::Refused(format!("{path} cannot be read: {error}")))?;
        let regions = conflict::parse(&text, size).regions;
        let count = regions.len();
        if index >= count {
            return refused(&format!(
                "{path} has {count} conflicts now, and none numbered {index}"
            ));
        }
        if key.is_some_and(|key| regions[index].key != key) {
            return refused(&format!(
                "{path} has changed since its conflicts were read: read them again"
            ));
        }
        let Some(settled) = conflict::settle(&text, size, index, take) else {
            return refused(&format!(
                "Conflict {index} of {path} does not show the lines both sides started from"
            ));
        };
        std::fs::write(&file, &settled)
            .map_err(|error| Error::Refused(format!("{path} cannot be written: {error}")))?;
        let unmerged = !self.run_on(&["ls-files", "-u"], &[path])?.is_empty();
        if unmerged && conflict::parse(&settled, size).regions.is_empty() {
            self.run_on(&["add"], &[path])?;
        }
        Ok(())
    }
}

/// Which of `remotes` the remote's branch `name` (`origin/main`) is
/// on: the longest whose name and a `/` start it, since a remote's own
/// name can have a `/` in it. One that is no longer set up, whose
/// branches git has kept, is taken to end at the first `/`.
fn remote_of(name: &str, remotes: &[&str]) -> String {
    remotes
        .iter()
        .filter(|remote| {
            name.strip_prefix(**remote)
                .is_some_and(|rest| rest.starts_with('/'))
        })
        .max_by_key(|remote| remote.len())
        .map(|remote| remote.to_string())
        .unwrap_or_else(|| name.split('/').next().unwrap_or(name).to_string())
}

/// How far ahead and behind `said` says a branch is: `ahead 2, behind
/// 1`, either alone, or nothing.
fn track(said: &str) -> (u32, u32) {
    let count = |word: &str| {
        said.split(", ")
            .find_map(|part| part.strip_prefix(word))
            .and_then(|count| count.trim().parse().ok())
            .unwrap_or(0)
    };
    (count("ahead"), count("behind"))
}

/// Reads what `git blame --porcelain` printed.
///
/// Each line of the file is a line that names its commit and its
/// number, then (the first time a commit is met) lines about the
/// commit, then the line itself after a tab.
pub(crate) fn blame_lines(printed: &[u8]) -> Vec<BlameLine> {
    #[derive(Default, Clone)]
    struct About {
        author: String,
        time: i64,
        summary: String,
    }
    let mut about: HashMap<String, About> = HashMap::new();
    let mut lines = Vec::new();
    // The commit and the line the lines being read are about.
    let mut now: Option<(String, u64)> = None;
    for line in printed.split(|byte| *byte == b'\n') {
        if line.first() == Some(&b'\t') {
            if let Some((commit, number)) = now.take() {
                let known = about.get(&commit).cloned().unwrap_or_default();
                lines.push(BlameLine {
                    line: number.saturating_sub(1),
                    committed: commit.bytes().any(|digit| digit != b'0'),
                    commit,
                    author: known.author,
                    time: known.time,
                    summary: known.summary,
                });
            }
            continue;
        }
        let line = String::from_utf8_lossy(line);
        let (key, value) = line.split_once(' ').unwrap_or((line.as_ref(), ""));
        match (&now, key) {
            (Some((commit, _)), "author") => {
                about.entry(commit.clone()).or_default().author = value.to_string()
            }
            (Some((commit, _)), "author-time") => {
                about.entry(commit.clone()).or_default().time = value.parse().unwrap_or(0);
            }
            (Some((commit, _)), "summary") => {
                about.entry(commit.clone()).or_default().summary = value.to_string()
            }
            // "<commit> <line it was> <line it is> [<how many>]".
            (None, commit)
                if commit.len() >= 40 && commit.bytes().all(|digit| digit.is_ascii_hexdigit()) =>
            {
                if let Some(number) = value
                    .split(' ')
                    .nth(1)
                    .and_then(|number| number.parse().ok())
                {
                    now = Some((commit.to_string(), number));
                }
            }
            _ => {}
        }
    }
    lines
}
