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
