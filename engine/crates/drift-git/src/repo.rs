//! One repository, as seen from one of its worktrees: what can be asked
//! of it and done to it. Every method is a git command or a few; none
//! keeps anything between calls, since git's own files are the state.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::diff::{Direction, FileDiff};
use crate::log::{self, Commit};
use crate::run::{Error, Git};
use crate::status::{Change, Status};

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

fn text(printed: &[u8]) -> String {
    String::from_utf8_lossy(printed).into_owned()
}

fn refused<T>(why: &str) -> Done<T> {
    Err(Error::Refused(why.to_string()))
}

/// What git is told so that a diff is written the one way drift reads,
/// whatever a person's settings say.
const DIFF: &[&str] = &[
    "-c",
    "diff.noprefix=false",
    "-c",
    "diff.mnemonicPrefix=false",
    "diff",
    "--no-ext-diff",
    "--no-color",
    "--src-prefix=a/",
    "--dst-prefix=b/",
    "-U3",
];

impl Repo {
    /// The repository `inside` is in.
    pub fn discover(git: &Git, inside: &Path) -> Done<Self> {
        match git.run(inside, &["rev-parse", "--show-toplevel"]) {
            Ok(printed) => Ok(Self {
                git: git.clone(),
                root: PathBuf::from(text(&printed).trim_end_matches('\n')),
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

    fn run(&self, args: &[&str]) -> Done<Vec<u8>> {
        self.git.run(&self.root, args)
    }

    fn feed(&self, args: &[&str], input: &[u8]) -> Done<Vec<u8>> {
        self.git.feed(&self.root, args, input)
    }

    /// Runs git with `args` and then `paths`, as paths and nothing
    /// else.
    fn run_on(&self, args: &[&str], paths: &[&str]) -> Done<Vec<u8>> {
        let mut all = args.to_vec();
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
        let mut args = DIFF.to_vec();
        if side == Side::Index {
            args.push("--cached");
        }
        let printed = self.run_on(&args, &[path])?;
        if let Some(found) = FileDiff::parse(&printed).into_iter().next() {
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

    /// What git holds of a file: `:path` is what the index has,
    /// `HEAD:path` what the last commit has.
    pub fn blob(&self, spec: &str) -> Done<Vec<u8>> {
        self.run(&["cat-file", "blob", spec])
    }

    // Staging.

    /// Stages `paths` as they are: changed, new, or gone.
    pub fn stage(&self, paths: &[&str]) -> Done {
        self.run_on(&["add", "-A"], paths).map(drop)
    }

    /// Takes `paths` back out of what is staged, leaving the files as
    /// they are.
    pub fn unstage(&self, paths: &[&str]) -> Done {
        if self.has_commits() {
            self.run_on(&["restore", "--staged"], paths).map(drop)
        } else {
            // Before the first commit there is nothing to restore
            // from: unstaged is not in the index at all.
            self.run_on(&["rm", "--cached", "-r", "-q"], paths)
                .map(drop)
        }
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

    /// Stages one hunk of what is not staged of `path`: the hunks are
    /// those `diff(path, Side::Worktree)` gives, counted from 0.
    pub fn stage_hunk(&self, path: &str, hunk: usize) -> Done {
        let diff = self.diff(path, Side::Worktree)?;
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
        match self.diff(path, Side::Index)?.patch(hunk) {
            Some(patch) => self.apply_to_index(&patch, true),
            None => refused("there is no such change to unstage"),
        }
    }

    /// Stages some lines of a hunk of what is not staged of `path`:
    /// `lines` count every line of the hunk from 0, and each must be
    /// one that was added or removed.
    pub fn stage_lines(&self, path: &str, hunk: usize, lines: &[usize]) -> Done {
        let diff = self.diff(path, Side::Worktree)?;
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
        match self
            .diff(path, Side::Index)?
            .patch_of_lines(hunk, lines, Direction::Reverse)
        {
            Some(patch) => self.apply_to_index(&patch, true),
            None => refused("those are not changed lines that can be unstaged"),
        }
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
        // The file has all of the hunk's changes: the lines chosen are
        // taken back off it, and the rest stay.
        match self
            .diff(path, Side::Worktree)?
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
        match self.diff(path, Side::Worktree)?.patch(hunk) {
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

    // Stashes.

    /// What has been put away, newest first.
    pub fn stashes(&self) -> Done<Vec<Stash>> {
        let printed = self.run(&["stash", "list", "--format=%gd%x1f%H%x1f%ct%x1f%gs%x1e"])?;
        Ok(text(&printed)
            .split(log::END)
            .filter_map(|record| {
                let mut parts = record.trim_start_matches('\n').split(log::PART);
                let name = parts.next().filter(|name| !name.is_empty())?.to_string();
                Some((
                    name,
                    parts.next()?.to_string(),
                    parts.next()?.parse().unwrap_or(0),
                    parts.next()?.to_string(),
                ))
            })
            .enumerate()
            .map(|(index, (name, commit, time, message))| Stash {
                index,
                name,
                message,
                commit,
                time,
            })
            .collect())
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
        let before = self.newest_stash();
        let mut args = vec!["stash", "push", "-q"];
        if untracked {
            args.push("-u");
        }
        if let Some(message) = message {
            args.extend(["-m", message]);
        }
        self.run(&args)?;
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
        self.run(&["fetch", "-q"]).map(drop)
    }

    /// Fetches, and brings what was fetched into the branch, as a
    /// person's settings say to.
    pub fn pull(&self) -> Done {
        self.run(&["pull", "-q"]).map(drop)
    }

    /// Pushes the branch that is checked out. See [`Push`].
    pub fn push(&self, how: Push) -> Done {
        match how {
            Push::Plain => self.run(&["push", "-q"]).map(drop),
            Push::ForceWithLease => self.run(&["push", "-q", "--force-with-lease"]).map(drop),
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
                self.run(&["push", "-q", "-u", remote, &branch]).map(drop)
            }
        }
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
                    path: value.to_string(),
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
