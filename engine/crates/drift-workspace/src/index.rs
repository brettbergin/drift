//! A folder's tree and its list of files.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use ignore::gitignore::{Gitignore, GitignoreBuilder, gitconfig_excludes_path};
use ignore::{Match, WalkBuilder};

use crate::find::{Ranked, rank};
use crate::profile::{Detector, Profile, profile};
use crate::search::{self, Query, Replaced, Restored, Search, Written};

/// The most files a workspace lists. A folder with more (someone
/// opened their home folder) is listed as far as this.
pub const MAX_FILES: usize = 1_000_000;

/// What an entry of a folder is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A folder, or a link to one.
    Folder,
    /// Anything else.
    File,
}

/// One entry of a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Its name in its folder.
    pub name: String,
    /// Where it is from the workspace's root, with `/` between folders.
    pub path: String,
    /// A folder or a file. A link is what it points at.
    pub kind: Kind,
    /// Whether git would leave it out.
    pub ignored: bool,
}

/// The list of files, and where gathering it has got to.
struct Listing {
    files: Arc<Vec<String>>,
    /// Which gathering `files` is to come from: one that finishes after
    /// another was started is not wanted any more.
    round: u64,
    gathering: bool,
    truncated: bool,
}

struct Shared {
    listing: Mutex<Listing>,
    gathered: Condvar,
    /// Set when the workspace is closed, so a gathering under way stops.
    closed: AtomicBool,
}

impl Shared {
    fn listing(&self) -> MutexGuard<'_, Listing> {
        // A gathering that panicked left the list as it was.
        self.listing.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// An open folder.
pub struct Workspace {
    root: PathBuf,
    /// Whether every file is listed, also those an ignore file names
    /// ([`Workspace::open_whole`]).
    whole: bool,
    shared: Arc<Shared>,
}

/// The path of `whole` from `root`, with `/` between its parts.
#[must_use]
pub fn from_root(root: &Path, whole: &Path) -> Option<String> {
    let rest = whole.strip_prefix(root).ok()?;
    let parts: Vec<String> = rest
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    Some(parts.join("/"))
}

/// Names in the order a person reads them: without regard to case, and
/// by their bytes where that does not decide.
fn by_name(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then(a.cmp(b))
}

/// Every file under `root` that git would not leave out, or with
/// `whole` every file there is, and whether there were more than are
/// listed.
fn gather(root: &Path, whole: bool, closed: &AtomicBool) -> (Vec<String>, bool) {
    let mut walk = WalkBuilder::new(root);
    walk.hidden(false)
        .parents(!whole)
        .ignore(!whole)
        .git_ignore(!whole)
        .git_global(!whole)
        .git_exclude(!whole)
        .require_git(false)
        .follow_links(false)
        .filter_entry(|entry| entry.file_name() != ".git");
    let mut files = Vec::new();
    let mut truncated = false;
    for entry in walk.build().flatten() {
        if closed.load(Ordering::Relaxed) {
            break;
        }
        let Some(kind) = entry.file_type() else {
            continue;
        };
        // A link to a file is a file. A link to a folder is not
        // followed: what it leads to is listed under its own name, and
        // one that leads back to what holds it would never end.
        let is_file = kind.is_file()
            || (kind.is_symlink() && fs::metadata(entry.path()).is_ok_and(|found| found.is_file()));
        if !is_file {
            continue;
        }
        if files.len() >= MAX_FILES {
            truncated = true;
            break;
        }
        if let Some(path) = from_root(root, entry.path()) {
            files.push(path);
        }
    }
    files.sort_by_cached_key(|path| (path.to_lowercase(), path.clone()));
    (files, truncated)
}

impl Workspace {
    /// Opens the folder at `root` and starts gathering its files.
    ///
    /// # Errors
    ///
    /// If `root` is not a folder that can be read.
    pub fn open(root: &Path) -> io::Result<Self> {
        Self::open_as(root, false)
    }

    /// Opens the folder at `root` as [`Workspace::open`] does, and
    /// lists every file in it, also those an ignore file names
    /// (`.gitignore`, `.ignore`, git's own excludes): for a tree
    /// written out of git, where each file is one git holds, and git
    /// ignores nothing it holds (`git add -f`).
    ///
    /// # Errors
    ///
    /// If `root` is not a folder that can be read.
    pub fn open_whole(root: &Path) -> io::Result<Self> {
        Self::open_as(root, true)
    }

    fn open_as(root: &Path, whole: bool) -> io::Result<Self> {
        let root = drift_buffer::file::real_path(root)?;
        if !fs::metadata(&root)?.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                "this is not a folder",
            ));
        }
        let workspace = Self {
            root,
            whole,
            shared: Arc::new(Shared {
                listing: Mutex::new(Listing {
                    files: Arc::new(Vec::new()),
                    round: 0,
                    gathering: false,
                    truncated: false,
                }),
                gathered: Condvar::new(),
                closed: AtomicBool::new(false),
            }),
        };
        workspace.refresh();
        Ok(workspace)
    }

    /// The folder, by its real path.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The folder's own name.
    #[must_use]
    pub fn name(&self) -> String {
        self.root.file_name().map_or_else(
            || self.root.to_string_lossy().into_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    /// The folder at `folder`, a path from the root, if that is a path
    /// that stays under the root: no `..`, and not from the top of the
    /// disk.
    fn resolve(&self, folder: &str) -> io::Result<PathBuf> {
        let mut whole = self.root.clone();
        for part in Path::new(folder).components() {
            match part {
                Component::Normal(name) => whole.push(name),
                Component::CurDir => {}
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "a path in a workspace is from its root and stays under it",
                    ));
                }
            }
        }
        Ok(whole)
    }

    /// The rules that say what git leaves out of `folder`, the nearest
    /// first: the ignore files of `folder` itself, then of each folder
    /// above it as far up as the repository goes (or the root, when
    /// there is no repository), then the repository's own exclude file
    /// and the user's.
    fn rules(&self, folder: &Path) -> Vec<Gitignore> {
        // As far up as there is a `.git`, if there is one above the root.
        let top = self
            .root
            .ancestors()
            .find(|above| above.join(".git").exists())
            .unwrap_or(&self.root)
            .to_path_buf();
        let mut rules = Vec::new();
        for at in folder.ancestors() {
            let mut builder = GitignoreBuilder::new(at);
            // Later rules win, and an `.ignore` outranks a `.gitignore`.
            let _ = builder.add(at.join(".gitignore"));
            let _ = builder.add(at.join(".ignore"));
            if let Ok(built) = builder.build()
                && !built.is_empty()
            {
                rules.push(built);
            }
            if at == top {
                break;
            }
        }
        let mut builder = GitignoreBuilder::new(&top);
        if let Some(user) = gitconfig_excludes_path() {
            let _ = builder.add(user);
        }
        let _ = builder.add(top.join(".git/info/exclude"));
        if let Ok(built) = builder.build()
            && !built.is_empty()
        {
            rules.push(built);
        }
        rules
    }

    /// The entries of the folder at `folder`, a path from the root (the
    /// root itself is the empty path): folders first, then files, each
    /// by name without regard to case. `.git` is left out; what git
    /// ignores is there and says so.
    ///
    /// # Errors
    ///
    /// If `folder` is not a folder under the root that can be read.
    pub fn children(&self, folder: &str) -> io::Result<Vec<Entry>> {
        let whole = self.resolve(folder)?;
        let rules = self.rules(&whole);
        let ignored = |path: &Path, is_folder: bool| {
            for rule in &rules {
                match rule.matched_path_or_any_parents(path, is_folder) {
                    Match::Ignore(_) => return true,
                    Match::Whitelist(_) => return false,
                    Match::None => {}
                }
            }
            false
        };
        let mut entries = Vec::new();
        for entry in fs::read_dir(&whole)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == ".git" {
                continue;
            }
            let path = entry.path();
            // Through a link, to what it points at; a link to nothing
            // is a file.
            let is_folder = fs::metadata(&path).is_ok_and(|found| found.is_dir());
            entries.push(Entry {
                path: from_root(&self.root, &path).unwrap_or_else(|| name.clone()),
                kind: if is_folder { Kind::Folder } else { Kind::File },
                ignored: ignored(&path, is_folder),
                name,
            });
        }
        entries.sort_by(|a, b| {
            (a.kind == Kind::File)
                .cmp(&(b.kind == Kind::File))
                .then_with(|| by_name(&a.name, &b.name))
        });
        Ok(entries)
    }

    /// Every file under the root that git would not leave out, by path
    /// from the root, as far as they have been gathered.
    #[must_use]
    pub fn files(&self) -> Arc<Vec<String>> {
        self.shared.listing().files.clone()
    }

    /// Whether the files are still being gathered.
    #[must_use]
    pub fn is_indexing(&self) -> bool {
        self.shared.listing().gathering
    }

    /// Whether there are more files than are listed ([`MAX_FILES`]).
    #[must_use]
    pub fn is_truncated(&self) -> bool {
        self.shared.listing().truncated
    }

    /// Does not return until the files have been gathered.
    pub fn wait_indexed(&self) {
        let mut listing = self.shared.listing();
        while listing.gathering {
            listing = self
                .shared
                .gathered
                .wait(listing)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Gathers the files again: something under the root has changed.
    /// The list as it was stays until the new one is ready.
    pub fn refresh(&self) {
        let round = {
            let mut listing = self.shared.listing();
            listing.round += 1;
            listing.gathering = true;
            listing.round
        };
        let (root, whole, shared) = (self.root.clone(), self.whole, self.shared.clone());
        let work = move || {
            let (files, truncated) = gather(&root, whole, &shared.closed);
            let mut listing = shared.listing();
            // Unless another look was asked for meanwhile, whose
            // answer is the one wanted.
            if listing.round == round {
                listing.files = Arc::new(files);
                listing.truncated = truncated;
                listing.gathering = false;
                shared.gathered.notify_all();
            }
        };
        let spawned = thread::Builder::new()
            .name("drift-files".to_string())
            .spawn(work.clone());
        if spawned.is_err() {
            // No thread to be had: here, then.
            work();
        }
    }

    /// What kind of project the folder is, and the projects in the
    /// folders under it, as far as the files gathered so far say.
    #[must_use]
    pub fn profile(&self) -> Profile {
        self.profile_with(&[])
    }

    /// [`Workspace::profile`], with the kinds of project `detectors`
    /// declare as well as those read in code.
    #[must_use]
    pub fn profile_with(&self, detectors: &[Detector]) -> Profile {
        let (files, indexing) = {
            let listing = self.shared.listing();
            (listing.files.clone(), listing.gathering)
        };
        profile(&self.root, &files, indexing, detectors)
    }

    /// Starts a search of the folder's files, as far as they have been
    /// gathered, for what `query` says. It runs on threads of its own;
    /// ask the [`Search`] what it has found.
    ///
    /// # Errors
    ///
    /// If the pattern or a glob cannot be read, with the reason.
    pub fn search(&self, query: Query) -> Result<Search, String> {
        search::start(&self.root, self.files(), query)
    }

    /// Replaces every match of `query` with its replacement, in the
    /// files themselves: in `only` those files, if any are named, and
    /// never in a file named in `leave` (one with unsaved changes in
    /// the editor).
    ///
    /// # Errors
    ///
    /// If the query has no replacement, or cannot be read.
    pub fn replace(
        &self,
        query: Query,
        only: Option<&[String]>,
        leave: &HashSet<String>,
    ) -> Result<Replaced, String> {
        search::replace(&self.root, &self.files(), query, only, leave, None)
    }

    /// Undoes a replace: puts back each file it wrote as it was, if it
    /// is still what the replace wrote, and never one named in `leave`.
    #[must_use]
    pub fn restore(&self, written: &[Written], leave: &HashSet<String>) -> Restored {
        search::restore(&self.root, written, leave)
    }

    /// The `limit` files that `query` fits best (see [`crate::rank`]).
    #[must_use]
    pub fn find(&self, query: &str, limit: usize) -> Ranked {
        let (files, indexing) = {
            let listing = self.shared.listing();
            (listing.files.clone(), listing.gathering)
        };
        let mut ranked = rank(&files, query, limit);
        ranked.indexing = indexing;
        ranked
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Relaxed);
    }
}
