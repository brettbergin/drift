//! What the gate asks of git: where the repository is, the commit a
//! check is compared with, and a tree written out to a scratch folder
//! (what is staged, or what a commit holds) to be checked as a folder
//! is. It is the installed git, run as drift runs it (`drift-git`).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use drift_git::{Error, Git};

/// A repository the gate checks in.
pub struct Repo {
    git: Git,
    repo: drift_git::Repo,
}

/// Why a bounded read from a commit failed.
#[derive(Debug, PartialEq, Eq)]
pub enum CommittedFileError {
    /// Git successfully listed the exact path and found no entry.
    Missing,
    /// Invalid, non-regular, too large, or could not be read.
    Unavailable,
}

/// A folder of the gate's own, gone when this is dropped.
pub struct Scratch(PathBuf);

static NEXT: AtomicUsize = AtomicUsize::new(0);

impl Scratch {
    /// A new, empty one in the system's temporary folder.
    ///
    /// # Errors
    ///
    /// When it cannot be made.
    pub fn new() -> Result<Self, String> {
        let path = std::env::temp_dir().join(format!(
            "drift-check-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("tree"))
            .map_err(|why| format!("a scratch folder could not be made: {why}"))?;
        Ok(Self(path))
    }

    /// Where the tree is written.
    #[must_use]
    pub fn tree(&self) -> PathBuf {
        self.0.join("tree")
    }

    /// Where an index of the gate's own goes.
    fn index(&self) -> PathBuf {
        self.0.join("index")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(printed: &[u8]) -> String {
    String::from_utf8_lossy(printed).trim().to_string()
}

/// Where `folder` is in the repository whose top is `top`, both whole
/// and with their links followed: written with `/` on every system, as
/// git writes its paths, so that it can be asked of git and compared
/// with what git says. Empty for the top; None for one not in it.
pub(crate) fn within(top: &Path, folder: &Path) -> Option<PathBuf> {
    let mut inside = std::ffi::OsString::new();
    for part in folder.strip_prefix(top).ok()?.components() {
        if !inside.is_empty() {
            inside.push("/");
        }
        inside.push(part);
    }
    Some(inside.into())
}

/// `folder` as git is given it in `--prefix`: whole, ending in `/`.
fn prefix(folder: &Path) -> String {
    let mut prefix = folder.to_string_lossy().into_owned();
    if !prefix.ends_with('/') {
        prefix.push('/');
    }
    prefix
}

impl Repo {
    /// The repository `inside` is in, if it is in one and git is here.
    #[must_use]
    pub fn discover(inside: &Path) -> Option<Self> {
        let git = Git::find(&[])?;
        let repo = drift_git::Repo::discover(&git, inside).ok()?;
        Some(Self { git, repo })
    }

    /// The top folder of the checkout.
    #[must_use]
    pub fn root(&self) -> &Path {
        self.repo.root()
    }

    // No implicit fetches or replacement objects when reading a named tree.
    pub(crate) fn local_reader(&self) -> Git {
        self.git
            .clone()
            .with_env("GIT_NO_LAZY_FETCH", "1")
            .with_env("GIT_NO_REPLACE_OBJECTS", "1")
    }

    /// Read a single regular file from a local commit without a checkout,
    /// lazy fetch, filters, pathspec expansion or replacement objects.
    /// Missing, non-regular and oversized entries return None.
    #[must_use]
    pub fn committed_file(&self, revision: &str, path: &str, limit: usize) -> Option<Vec<u8>> {
        self.read_committed_file(revision, path, limit).ok()
    }

    /// Like `committed_file`, distinguishing an absent path from an unreadable entry.
    pub fn read_committed_file(
        &self,
        revision: &str,
        path: &str,
        limit: usize,
    ) -> Result<Vec<u8>, CommittedFileError> {
        use CommittedFileError::{Missing, Unavailable};
        if !matches!(revision.len(), 40 | 64)
            || !revision.bytes().all(|b| b.is_ascii_hexdigit())
            || !drift_flow::policy::valid_path(path)
        {
            return Err(Unavailable);
        }
        let git = self.local_reader();
        let listing = git
            .run(
                self.root(),
                &[
                    "--literal-pathspecs",
                    "ls-tree",
                    "-lz",
                    revision,
                    "--",
                    path,
                ],
            )
            .map_err(|_| Unavailable)?;
        if listing.is_empty() {
            return Err(Missing);
        }
        let (meta, exact) = std::str::from_utf8(&listing)
            .map_err(|_| Unavailable)?
            .strip_suffix('\0')
            .and_then(|line| line.split_once('\t'))
            .ok_or(Unavailable)?;
        let mut fields = meta.split_ascii_whitespace();
        if exact != path
            || !matches!(fields.next(), Some("100644" | "100755"))
            || fields.next() != Some("blob")
        {
            return Err(Unavailable);
        }
        let oid = fields.next().ok_or(Unavailable)?;
        let size = fields
            .next()
            .ok_or(Unavailable)?
            .parse::<usize>()
            .map_err(|_| Unavailable)?;
        if size > limit {
            return Err(Unavailable);
        }
        let bytes = git
            .run(self.root(), &["cat-file", "blob", oid])
            .map_err(|_| Unavailable)?;
        (bytes.len() == size).then_some(bytes).ok_or(Unavailable)
    }

    fn run(&self, args: &[&str]) -> Result<String, Error> {
        self.git
            .run(self.root(), args)
            .map(|printed| text(&printed))
    }

    /// The commit a check is compared with when compared with `rev`:
    /// the last commit itself for `HEAD`, and for anything else where
    /// it and `HEAD` last had a commit in common. None for `HEAD` in a
    /// repository with no commit yet: there is nothing before.
    ///
    /// # Errors
    ///
    /// When git does not know `rev`.
    pub fn base_of(&self, rev: &str) -> Result<Option<String>, String> {
        if rev == "HEAD" && self.run(&["rev-parse", "-q", "--verify", "HEAD"]).is_err() {
            return Ok(None);
        }
        self.repo
            .base_of(rev)
            .map(Some)
            .map_err(|why| format!("{rev} is not a commit git knows here: {why}"))
    }

    /// Runs git here with `args` and gives what it printed, trimmed:
    /// for the gate's hooks, ledger, and status, which ask git more
    /// than a check does.
    ///
    /// # Errors
    ///
    /// What git said, when it would not.
    pub fn git(&self, args: &[&str]) -> Result<String, String> {
        self.run(args).map_err(|why| why.to_string())
    }

    /// What git prints for `args`, as it is, not trimmed.
    ///
    /// # Errors
    ///
    /// What git said, when it would not.
    pub fn git_raw(&self, args: &[&str]) -> Result<String, String> {
        self.git
            .run(self.root(), args)
            .map(|printed| String::from_utf8_lossy(&printed).into_owned())
            .map_err(|why| why.to_string())
    }

    /// The same, handing git `input` to read.
    ///
    /// # Errors
    ///
    /// What git said, when it would not.
    pub fn git_fed(&self, args: &[&str], input: &str) -> Result<String, String> {
        self.git
            .feed(self.root(), args, input.as_bytes())
            .map(|printed| text(&printed))
            .map_err(|why| why.to_string())
    }

    /// The commit `rev` names, by its hash.
    ///
    /// # Errors
    ///
    /// When git knows no such commit.
    pub fn commit_of(&self, rev: &str) -> Result<String, String> {
        if rev.starts_with('-') || rev.trim().is_empty() {
            return Err(format!("{rev:?} is not the name of a commit"));
        }
        self.run(&["rev-parse", "-q", "--verify", &format!("{rev}^{{commit}}")])
            .map_err(|_| format!("{rev} is not a commit git knows here"))
    }

    /// The commit before `commit`, its first parent; None for the first
    /// commit of all.
    #[must_use]
    pub fn first_parent(&self, commit: &str) -> Option<String> {
        self.commit_of(&format!("{commit}^1")).ok()
    }

    /// Where `one` and `other` last had a commit in common, if they
    /// ever did.
    #[must_use]
    pub fn merge_base(&self, one: &str, other: &str) -> Option<String> {
        self.run(&["merge-base", one, other])
            .ok()
            .filter(|commit| !commit.is_empty())
    }

    /// The tree `commit` holds, by its hash.
    ///
    /// # Errors
    ///
    /// When git cannot say.
    pub fn tree_of(&self, commit: &str) -> Result<String, String> {
        self.run(&["rev-parse", &format!("{commit}^{{tree}}")])
            .map_err(|why| why.to_string())
    }

    /// The folder git keeps its own things in, shared by every worktree
    /// of the repository.
    ///
    /// # Errors
    ///
    /// When git cannot say.
    pub fn common_dir(&self) -> Result<PathBuf, String> {
        let said = self
            .run(&["rev-parse", "--git-common-dir"])
            .map_err(|why| why.to_string())?;
        Ok(self.root().join(said))
    }

    /// Writes what is staged out to `scratch`'s tree, exactly as it
    /// would be committed: a file not added is not there.
    ///
    /// # Errors
    ///
    /// When git cannot.
    pub fn write_staged(&self, scratch: &Scratch) -> Result<(), String> {
        let to = prefix(&scratch.tree());
        self.git
            .run(
                self.root(),
                &["checkout-index", "-a", "-f", &format!("--prefix={to}")],
            )
            .map(|_| ())
            .map_err(|why| format!("what is staged could not be written out: {why}"))
    }

    /// The tree a commit of what is staged would hold, by its hash. It
    /// is made from a copy of the index in `scratch`: the repository's
    /// own, which git may hold locked while a hook runs, is not
    /// written to.
    ///
    /// # Errors
    ///
    /// When git cannot (the index holds a merge not yet settled).
    pub fn staged_tree(&self, scratch: &Scratch) -> Result<String, String> {
        let index = match std::env::var_os("GIT_INDEX_FILE").filter(|named| !named.is_empty()) {
            Some(named) => self.root().join(named),
            None => self.root().join(
                self.run(&["rev-parse", "--git-path", "index"])
                    .map_err(|why| why.to_string())?,
            ),
        };
        let copy = scratch.index();
        std::fs::copy(&index, &copy).map_err(|why| format!("the index: {why}"))?;
        let git = self
            .git
            .clone()
            .with_env("GIT_INDEX_FILE", &copy.to_string_lossy());
        let tree = git
            .run(self.root(), &["write-tree"])
            .map(|printed| text(&printed))
            .map_err(|why| why.to_string());
        let _ = std::fs::remove_file(&copy);
        tree
    }

    /// Writes out to `scratch`'s tree only `paths` of what `tree` (a
    /// tree or a commit) holds, by an index of the gate's own. A path
    /// the tree does not hold is passed over.
    ///
    /// # Errors
    ///
    /// When git cannot.
    pub fn write_paths(
        &self,
        tree: &str,
        scratch: &Scratch,
        paths: &[String],
    ) -> Result<(), String> {
        let index = scratch.index();
        let git = self
            .git
            .clone()
            .with_env("GIT_INDEX_FILE", &index.to_string_lossy());
        let to = prefix(&scratch.tree());
        std::fs::create_dir_all(scratch.tree()).map_err(|why| why.to_string())?;
        git.run(self.root(), &["read-tree", tree])
            .and_then(|_| git.run(self.root(), &["ls-files", "-z"]))
            .and_then(|held| {
                let held = String::from_utf8_lossy(&held).into_owned();
                let held: std::collections::HashSet<&str> = held.split('\0').collect();
                let mut fed = String::new();
                for path in paths.iter().filter(|path| held.contains(path.as_str())) {
                    fed.push_str(path);
                    fed.push('\0');
                }
                git.feed(
                    self.root(),
                    &[
                        "checkout-index",
                        "-q",
                        "-f",
                        "-z",
                        "--stdin",
                        &format!("--prefix={to}"),
                    ],
                    fed.as_bytes(),
                )
            })
            .map(|_| ())
            .map_err(|why| format!("{tree} could not be written out: {why}"))
    }

    /// The paths, from the top of the repository, of the files that
    /// are not the same in the trees `before` and `after`: changed,
    /// added, or taken out. A file renamed is both its names.
    ///
    /// # Errors
    ///
    /// When git cannot.
    pub fn changed(&self, before: &str, after: &str) -> Result<Vec<String>, String> {
        self.git_raw(&[
            "diff-tree",
            "-r",
            "--no-renames",
            "--name-only",
            "-z",
            before,
            after,
        ])
        .map(|printed| {
            printed
                .split('\0')
                .filter(|path| !path.is_empty())
                .map(str::to_string)
                .collect()
        })
        .map_err(|why| why.to_string())
    }

    /// The paths in `tree` of the manifests that list what a folder
    /// depends on (`drift_flow::is_manifest`): what a check of new
    /// packages reads, though they did not change.
    ///
    /// # Errors
    ///
    /// When git cannot.
    pub fn manifests(&self, tree: &str) -> Result<Vec<String>, String> {
        self.git_raw(&["ls-tree", "-r", "--name-only", "-z", tree])
            .map(|printed| {
                printed
                    .split('\0')
                    .filter(|path| !path.is_empty() && drift_flow::is_manifest(path))
                    .map(str::to_string)
                    .collect()
            })
            .map_err(|why| why.to_string())
    }

    /// Writes what `commit` holds out to `scratch`'s tree, by an index
    /// of the gate's own: the repository's is not touched.
    ///
    /// # Errors
    ///
    /// When git cannot.
    pub fn write_commit(&self, commit: &str, scratch: &Scratch) -> Result<(), String> {
        let index = scratch.index();
        let git = self
            .git
            .clone()
            .with_env("GIT_INDEX_FILE", &index.to_string_lossy());
        let to = prefix(&scratch.tree());
        git.run(self.root(), &["read-tree", commit])
            .and_then(|_| {
                git.run(
                    self.root(),
                    &["checkout-index", "-a", "-f", &format!("--prefix={to}")],
                )
            })
            .map(|_| ())
            .map_err(|why| format!("{commit} could not be written out: {why}"))
    }
}
