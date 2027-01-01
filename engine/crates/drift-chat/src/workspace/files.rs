//! Build a closed set of before/after images. The model never supplies
//! checkpoint data, file permissions, or an absolute destination.
use super::{Result, STALE};
use drift_gate::{git::Repo, permissions, sha256};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

#[cfg(windows)]
use drift_kernel::win_file;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};

fn new_options() -> OpenOptions {
    let mut open = OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    open.mode(0o600);
    open
}

#[cfg(windows)]
fn regular(path: &Path, meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x400 == 0
        && !meta.permissions().readonly()
        && win_file::identity(path).is_ok_and(|(_, _, links)| links == 1)
}
#[cfg(unix)]
fn regular(_path: &Path, meta: &fs::Metadata) -> bool {
    meta.nlink() == 1 && meta.mode() & 0o7000 == 0
}

const BAD: &str = "This change needs a permitted path, a file Agent has read, and one exact edit per file. No files changed.";
const BUSY: &str =
    "The target changed, is linked, or already exists. Review your working files and try again.";
const IO: &str = "Cannot write the task or its checkpoint. Check permissions and disk space.";
const RECOVER: &str = "A file could not be restored. Review the working tree and use Undo Task to recover the remaining changes.";
pub type Sources = BTreeMap<String, String>;

pub fn safe(path: &str) -> bool {
    #[cfg(windows)]
    if !win_file::safe_relative(path) {
        return false;
    }
    path.len() <= 512
        && drift_chat::allowed_path(path)
        && !path.contains(['\u{fffd}', '\u{202e}'])
        && path.split('/').all(|part| {
            let p = part.to_ascii_lowercase();
            !p.starts_with('.')
                && !p.ends_with('.')
                && part == part.trim()
                && !p.starts_with('-')
                && !matches!(
                    p.as_str(),
                    "node_modules"
                        | "target"
                        | "vendor"
                        | "build"
                        | "dist"
                        | "id_rsa"
                        | "id_ed25519"
                        | "id_ecdsa"
                        | "id_dsa"
                        | "netrc"
                        | "keychain"
                        | "kubeconfig"
                )
                && ![
                    "secret",
                    "credential",
                    "password",
                    "private_key",
                    "private-key",
                    "access_token",
                    "auth.json",
                    "service-account",
                    "service_account",
                ]
                .iter()
                .any(|s| p.contains(s))
                && ![
                    ".pem",
                    ".key",
                    ".p12",
                    ".pfx",
                    ".jks",
                    ".kdbx",
                    ".der",
                    ".crt",
                    ".cer",
                    ".env",
                    ".keystore",
                    ".sqlite",
                    ".db",
                ]
                .iter()
                .any(|s| p.ends_with(s))
        })
}
pub fn inside(path: &str, scope: &str) -> bool {
    safe(path)
        && (scope.is_empty()
            || path == scope
            || path.strip_prefix(scope).is_some_and(|p| p.starts_with('/')))
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
pub enum Change {
    Create {
        path: String,
        text: String,
    },
    Edit {
        path: String,
        old: String,
        new: String,
    },
    Move {
        path: String,
        to: String,
    },
    Delete {
        path: String,
    },
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Image {
    pub text: String,
    mode: u32,
    #[serde(default)]
    attributes: BTreeMap<String, Vec<u8>>,
}
#[derive(Serialize, Deserialize, PartialEq)]
pub struct Pair {
    pub before: Option<Image>,
    pub after: Option<Image>,
}
#[derive(Serialize, Deserialize)]
pub struct Batch {
    pub revision: String,
    pub files: BTreeMap<String, Pair>,
    // Presentation only. Permissions and undo still use exact before/after images.
    #[serde(skip)]
    pub moves: BTreeMap<String, String>,
    dirs: BTreeSet<String>,
}

fn match_endings(original: &str, new: String) -> String {
    let rest = original.replace("\r\n", "");
    if original.contains("\r\n") && !rest.contains(['\n', '\r']) {
        new.replace("\r\n", "\n").replace('\n', "\r\n")
    } else if !original.contains('\r') && original.contains('\n') {
        new.replace("\r\n", "\n")
    } else {
        new
    }
}

fn same_text(left: &str, right: &str) -> bool {
    #[cfg(windows)]
    {
        win_file::checkout_text(left) == win_file::checkout_text(right)
    }
    #[cfg(unix)]
    {
        left == right
    }
}

fn disk(root: &Path, name: &str) -> Result<Option<Image>> {
    if !safe(name) {
        return Err(BAD);
    }
    let mut file = root.to_owned();
    for part in name.split('/') {
        file.push(part);
        match fs::symlink_metadata(&file) {
            #[cfg(windows)]
            Ok(m) if std::os::windows::fs::MetadataExt::file_attributes(&m) & 0x400 != 0 => {
                return Err(BUSY);
            }
            Ok(m) if file != root.join(name) && m.is_dir() => {
                for marker in [".git", ".drift"] {
                    if !matches!(file.join(marker).symlink_metadata(),Err(e) if e.kind()==ErrorKind::NotFound)
                    {
                        return Err(BUSY);
                    }
                }
            }
            Ok(m)
                if file == root.join(name)
                    && m.is_file()
                    && regular(&file, &m)
                    && m.len() <= 65536 =>
            {
                let text = fs::read_to_string(&file).map_err(|_| BUSY)?;
                return Ok(Some(Image {
                    text,
                    #[cfg(unix)]
                    mode: m.mode() & 0o777,
                    #[cfg(windows)]
                    mode: 0o600,
                    #[cfg(target_os = "macos")]
                    attributes: attributes::read(&file)?,
                    #[cfg(not(target_os = "macos"))]
                    attributes: BTreeMap::new(),
                }));
            }
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            _ => return Err(BUSY),
        }
    }
    Err(BUSY)
}

impl Batch {
    pub fn prepare(
        repo: &Repo,
        revision: &str,
        scope: &str,
        manage: bool,
        sources: &Sources,
        changes: Vec<Change>,
    ) -> Result<Self> {
        if !(1..=8).contains(&changes.len()) {
            return Err(BAD);
        }
        let root = repo.root();
        let mut batch = Self {
            revision: revision.to_owned(),
            files: BTreeMap::new(),
            moves: BTreeMap::new(),
            dirs: BTreeSet::new(),
        };
        let prior = |path: &str| -> Result<Image> {
            let text = sources.get(path).ok_or(BAD)?;
            let image = disk(root, path)?.ok_or(BUSY)?;
            if !same_text(&image.text, text) {
                return Err(BUSY);
            }
            Ok(image)
        };
        let mut add = |path: String, before: Option<Image>, after: Option<Image>| -> Result<()> {
            if !inside(&path, scope)
                || before == after
                || after
                    .as_ref()
                    .is_some_and(|s| s.text.len() > 65536 || s.text.contains('\0'))
            {
                return Err(BAD);
            }
            let lower = path.to_lowercase();
            if batch.files.keys().any(|k| {
                let other = k.to_lowercase();
                lower == other
                    || lower.starts_with(&format!("{other}/"))
                    || other.starts_with(&format!("{lower}/"))
            }) {
                return Err(BAD);
            }
            if before.is_none() {
                if disk(root, &path)?.is_some()
                    || !repo
                        .git_raw(&[
                            "--literal-pathspecs",
                            "ls-tree",
                            "-z",
                            revision,
                            "--",
                            &path,
                        ])
                        .map_err(|_| BUSY)?
                        .is_empty()
                    || drift_gate::agent::allow_creation(repo, &path).is_err()
                {
                    return Err(BUSY);
                }
                for parent in Path::new(&path)
                    .ancestors()
                    .skip(1)
                    .filter(|p| !p.as_os_str().is_empty())
                {
                    if !root.join(parent).exists() {
                        batch.dirs.insert(parent.to_string_lossy().into_owned());
                    }
                }
            }
            batch.files.insert(path, Pair { before, after });
            Ok(())
        };
        for op in changes {
            match op {
                Change::Create { path, text } => add(
                    path,
                    None,
                    Some(Image {
                        text,
                        mode: 0o600,
                        attributes: BTreeMap::new(),
                    }),
                )?,
                Change::Edit { path, old, new } => {
                    let original = prior(&path)?;
                    #[cfg(windows)]
                    let (old, new) = if win_file::checkout_text(&original.text) != original.text {
                        let crlf = |s: &str| win_file::checkout_text(s).replace('\n', "\r\n");
                        (crlf(&old), crlf(&new))
                    } else {
                        (old, new)
                    };
                    if old.is_empty()
                        || original.text.find(&old).is_none()
                        || original.text.find(&old) != original.text.rfind(&old)
                    {
                        return Err(BAD);
                    }
                    let new = match_endings(&original.text, new);
                    let next = Image {
                        text: original.text.replacen(&old, &new, 1),
                        mode: original.mode,
                        attributes: original.attributes.clone(),
                    };
                    add(path, Some(original), Some(next))?;
                }
                Change::Delete { path } if manage => {
                    let image = prior(&path)?;
                    add(path, Some(image), None)?;
                }
                Change::Move { path, to } if manage => {
                    let image = prior(&path)?;
                    batch.moves.insert(path.clone(), to.clone());
                    add(path, Some(image.clone()), None)?;
                    add(to, None, Some(image))?;
                }
                _ => {
                    return Err(
                        "To propose a move or deletion, choose Create, edit, move & delete under File changes.",
                    );
                }
            }
        }
        Ok(batch)
    }

    /// Only these IDs cross back from the editor. File names, images, modes
    /// and the pairing of a move always come from the validated proposal.
    pub(super) fn patches(&self) -> Vec<crate::review::Part> {
        let mut patches = Vec::new();
        for (path, pair) in &self.files {
            if self.moves.values().any(|to| to == path) {
                continue;
            }
            let to = self.moves.get(path);
            let kind = match (&pair.before, &pair.after) {
                _ if to.is_some() => "move",
                (None, _) => "create",
                (_, None) => "delete",
                _ => "edit",
            };
            let before = pair.before.as_ref().map_or("", |i| i.text.as_str());
            let after = pair.after.as_ref().map_or("", |i| i.text.as_str());
            if kind != "edit" {
                let old = if to.is_some() { "" } else { before };
                let mut part =
                    crate::review::Part::new(patches.len() + 1, path, old, 0..old.len(), after, 1);
                part.kind = kind;
                part.to = to.cloned();
                patches.push(part);
                continue;
            }
            let old: Vec<_> = before.split_inclusive('\n').collect();
            let new: Vec<_> = after.split_inclusive('\n').collect();
            let mut offsets = vec![0];
            for line in &old {
                offsets.push(offsets.last().unwrap() + line.len());
            }
            for (left, right) in crate::review::ranges(&old, &new) {
                patches.push(crate::review::Part::new(
                    patches.len() + 1,
                    path,
                    before,
                    offsets[left.start]..offsets[left.end],
                    &new[right].concat(),
                    left.start + 1,
                ));
            }
        }
        patches
    }

    pub(super) fn select(&mut self, patches: &[crate::review::Part], choice: &str) -> Result<()> {
        let mut accepted = BTreeSet::new();
        for token in choice.split_whitespace() {
            let id: usize = token.parse().map_err(|_| BAD)?;
            if !(1..=patches.len()).contains(&id) || !accepted.insert(id) {
                return Err(BAD);
            }
        }
        if accepted.is_empty() {
            return Err(super::STOP);
        }
        let mut keep = BTreeSet::new();
        // Apply accepted ranges back to front against the exact original.
        for part in patches.iter().rev().filter(|p| accepted.contains(&p.id)) {
            let first = keep.insert(part.path.as_str());
            if let Some(to) = &part.to {
                keep.insert(to.as_str());
            }
            if part.kind == "edit" {
                let pair = self.files.get_mut(&part.path).ok_or(BAD)?;
                let after = &mut pair.after.as_mut().ok_or(BAD)?.text;
                if first {
                    after.clone_from(&pair.before.as_ref().ok_or(BAD)?.text);
                }
                after.replace_range(part.range.clone(), &part.new);
            }
        }
        self.files.retain(|path, _| keep.contains(path.as_str()));
        self.moves.retain(|path, _| keep.contains(path.as_str()));
        self.dirs.retain(|dir| {
            self.files
                .keys()
                .any(|path| Path::new(path).starts_with(dir))
        });
        if self.files.values().any(|pair| {
            pair.before == pair.after || pair.after.as_ref().is_some_and(|i| i.text.len() > 65536)
        }) {
            return Err(BAD);
        }
        Ok(())
    }

    pub fn validate(&self, repo: &Repo) -> Result<()> {
        if repo.commit_of("HEAD").as_deref() != Ok(&self.revision) {
            return Err(STALE);
        }
        for (name, pair) in &self.files {
            if disk(repo.root(), name)? != pair.before {
                return Err(BUSY);
            }
        }
        Ok(())
    }

    pub fn verify(&self, repo: &Repo) -> Result<serde_json::Value> {
        self.validate(repo)?;
        let mut edits = Vec::new();
        let mut removed = Vec::new();
        for (path, pair) in &self.files {
            if let Some(im) = &pair.after {
                edits.push((path.as_str(), im.text.as_str()));
            } else {
                removed.push(path.as_str());
            }
        }
        drift_gate::agent::verify_workspace(repo,&self.revision,&edits,&removed).map_err(|_|"Drift could not check the entire proposal against this commit. Nothing was applied.")
    }

    pub fn stage(&self, tree: &Path) -> Result<()> {
        for (name, pair) in &self.files {
            let p = tree.join(name);
            if let Some(im) = &pair.after {
                fs::create_dir_all(p.parent().ok_or(IO)?).map_err(|_| IO)?;
                fs::write(&p, &im.text).map_err(|_| IO)?;
                #[cfg(unix)]
                fs::set_permissions(&p, fs::Permissions::from_mode(im.mode)).map_err(|_| IO)?;
            } else {
                fs::remove_file(p).map_err(|_| IO)?;
            }
        }
        Ok(())
    }
}

fn install(root: &Path, name: &str, old: &Option<Image>, next: &Option<Image>) -> Result<()> {
    if &disk(root, name)? != old {
        return Err(BUSY);
    }
    let p = root.join(name);
    let Some(im) = next else {
        return fs::remove_file(p).map_err(|_| IO);
    };
    let tmp = p.with_file_name(format!(".drift-write-{}", std::process::id()));
    let mut f = new_options().open(&tmp).map_err(|_| IO)?;
    let result = (|| {
        f.write_all(im.text.as_bytes()).map_err(|_| IO)?;
        #[cfg(target_os = "macos")]
        attributes::install(&f, &im.attributes)?;
        #[cfg(unix)]
        f.set_permissions(fs::Permissions::from_mode(im.mode))
            .map_err(|_| IO)?;
        f.sync_all().map_err(|_| IO)?;
        drop(f);
        if &disk(root, name)? != old {
            return Err(BUSY);
        }
        if old.is_some() {
            #[cfg(windows)]
            let result = win_file::replace(&p, &tmp);
            #[cfg(unix)]
            let result = fs::rename(&tmp, &p);
            result.map_err(|_| IO)
        } else {
            fs::hard_link(&tmp, &p).map_err(|_| BUSY)
        }
    })();
    let _ = fs::remove_file(tmp);
    result
}

fn prune(root: &Path, dirs: &BTreeSet<String>) {
    for dir in dirs.iter().rev() {
        if safe(dir)
            && let Ok(root) = drift_kernel::real_path(root)
            && drift_kernel::real_path(root.join(dir)).ok() == Some(root.join(dir))
        {
            let _ = fs::remove_dir(root.join(dir));
        }
    }
}

pub struct Journal {
    path: PathBuf,
    _lock: File,
}
impl Journal {
    pub fn open(repo: &Repo) -> Result<Self> {
        let dir = permissions::personal()?.with_file_name("task-undo");
        #[cfg(windows)]
        win_file::private::directory(&dir, true).map_err(|_| IO)?;
        #[cfg(unix)]
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .map_err(|_| IO)?;
        let meta = dir.symlink_metadata().map_err(|_| IO)?;
        #[cfg(unix)]
        if meta.mode() & 0o077 != 0 {
            return Err(IO);
        }
        if !meta.is_dir()
            || drift_kernel::real_path(&dir)
                .map_err(|_| IO)?
                .starts_with(drift_kernel::real_path(repo.root()).map_err(|_| IO)?)
        {
            return Err(IO);
        }
        let key = sha256::hex(repo.root().as_os_str().as_encoded_bytes());
        let path = dir.join(key);
        #[cfg(windows)]
        for file in [
            &path,
            &path.with_extension("lock"),
            &path.with_extension("pending"),
        ] {
            match file.symlink_metadata() {
                Ok(_) => win_file::private::file(file).map_err(|_| IO)?,
                Err(e) if e.kind() == ErrorKind::NotFound => (),
                _ => return Err(IO),
            }
        }
        #[cfg(windows)]
        if !path.with_extension("lock").try_exists().map_err(|_| IO)? {
            win_file::private::create_file(&path.with_extension("lock")).map_err(|_| IO)?;
        }
        let mut options = OpenOptions::new();
        #[cfg(unix)]
        options.mode(0o600);
        let lock = options
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("lock"))
            .map_err(|_| IO)?;
        lock.try_lock()
            .map_err(|_| "Another task is changing this project. Try again.")?;
        Ok(Self { path, _lock: lock })
    }

    pub fn interrupted(&self) -> Result<bool> {
        self.path
            .with_extension("pending")
            .try_exists()
            .map_err(|_| IO)
    }

    pub fn retire(&self) -> Result<PathBuf> {
        let pending = self.path.with_extension("pending");
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| IO)?
            .as_nanos();
        let saved = self.path.with_extension(format!("recovered-{stamp}"));
        fs::hard_link(&pending, &saved).map_err(|_| IO)?;
        fs::remove_file(pending).map_err(|_| IO)?;
        Ok(saved)
    }

    pub fn reverse(&self, repo: &Repo, revision: &str) -> Result<Batch> {
        let pending = self.path.with_extension("pending");
        let interrupted = pending.try_exists().map_err(|_| IO)?;
        let bytes = fs::read(if interrupted { &pending } else { &self.path })
            .map_err(|_| "No recent Agent task to undo in this project.")?;
        let mut batch: Batch = serde_json::from_slice(&bytes).map_err(|_| IO)?;
        if batch.revision != revision {
            return Err("The project commit changed. Restore files through Git instead.");
        }
        for (name, pair) in &mut batch.files {
            if !safe(name) || pair.before.as_ref().is_some_and(|im| im.mode > 0o777) {
                return Err(IO);
            }
            if let Some(old) = &pair.before
                && !repo
                    .committed_file(revision, name, 65536)
                    .and_then(|bytes| String::from_utf8(bytes).ok())
                    .is_some_and(|text| same_text(&old.text, &text))
            {
                return Err(STALE);
            }
            std::mem::swap(&mut pair.before, &mut pair.after);
        }
        if interrupted {
            batch
                .files
                .retain(|name, pair| disk(repo.root(), name).as_ref() != Ok(&pair.after));
        }
        batch.validate(repo)?;
        Ok(batch)
    }

    pub fn commit(&self, repo: &Repo, batch: &Batch, undo: bool) -> Result<()> {
        batch.validate(repo)?;
        let root = repo.root();
        let pending = self.path.with_extension("pending");
        let recovering = pending.try_exists().map_err(|_| IO)?;
        if recovering && !undo {
            return Err(RECOVER);
        }
        if !undo {
            let tmp = self
                .path
                .with_extension(format!("{}.tmp", std::process::id()));
            #[cfg(windows)]
            let mut file = win_file::private::create_file(&tmp).map_err(|_| IO)?;
            #[cfg(unix)]
            let mut file = new_options().open(&tmp).map_err(|_| IO)?;
            let bytes = serde_json::to_vec(batch).map_err(|_| IO)?;
            file.write_all(&bytes)
                .and_then(|()| file.sync_all())
                .map_err(|_| IO)?;
            drop(file);
            fs::rename(&tmp, &pending).map_err(|_| IO)?;
        } else if !recovering {
            fs::rename(&self.path, &pending).map_err(|_| IO)?;
        }
        let mut applied = Vec::new();
        let mut created = BTreeSet::new();
        let result = (|| {
            if !undo {
                for dir in &batch.dirs {
                    if disk(root, dir)?.is_some() {
                        return Err(BUSY);
                    }
                    fs::create_dir(root.join(dir)).map_err(|_| BUSY)?;
                    created.insert(dir.clone());
                }
            }
            for (name, pair) in &batch.files {
                install(root, name, &pair.before, &pair.after)?;
                applied.push((name, pair));
            }
            if !undo {
                fs::rename(&pending, &self.path).map_err(|_| IO)?;
            }
            Ok(())
        })();
        if let Err(err) = result {
            for (name, pair) in applied.into_iter().rev() {
                install(root, name, &pair.after, &pair.before).map_err(|_| RECOVER)?;
            }
            if !undo {
                prune(root, &created);
                let _ = fs::remove_file(&pending);
            } else if !recovering {
                let _ = fs::rename(&pending, &self.path);
            }
            return Err(err);
        }
        if undo {
            prune(root, &batch.dirs);
            fs::remove_file(&pending).map_err(|_| IO)?;
        }
        Ok(())
    }
}

// Keep Finder metadata in the private checkpoint, never in a model request.
// Fail closed when the source has unreadable or oversized attributes.
#[cfg(target_os = "macos")]
mod attributes {
    use super::{BTreeMap, File, Path, Result};
    use std::{
        ffi::{CStr, CString, c_char},
        os::fd::AsRawFd,
    };

    const ERROR: &str = "Could not preserve file attributes. The original file was kept.";
    const LIMIT: usize = 1024 * 1024;
    unsafe extern "C" {
        fn flistxattr(fd: i32, names: *mut u8, len: usize, options: i32) -> isize;
        fn fgetxattr(
            fd: i32,
            name: *const c_char,
            value: *mut u8,
            len: usize,
            position: u32,
            options: i32,
        ) -> isize;
        fn fsetxattr(
            fd: i32,
            name: *const c_char,
            value: *const u8,
            len: usize,
            position: u32,
            options: i32,
        ) -> i32;
    }
    pub(super) fn read(path: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
        let file = File::open(path).map_err(|_| ERROR)?;
        let fd = file.as_raw_fd();
        let mut names = vec![0u8; 65536];
        // SAFETY: live descriptor and a writable buffer of the advertised size.
        let n = usize::try_from(unsafe { flistxattr(fd, names.as_mut_ptr(), names.len(), 0) })
            .map_err(|_| ERROR)?;
        let mut attributes = BTreeMap::new();
        let mut remaining = LIMIT;
        for bytes in names[..n].split_inclusive(|b| *b == 0) {
            let name = CStr::from_bytes_with_nul(bytes).map_err(|_| ERROR)?;
            let key = name.to_str().map_err(|_| ERROR)?;
            // macOS manages provenance independently on every new inode.
            if key == "com.apple.provenance" {
                continue;
            }
            // SAFETY: the name is NUL terminated. A null buffer queries size.
            let size = usize::try_from(unsafe {
                fgetxattr(fd, name.as_ptr(), std::ptr::null_mut(), 0, 0, 0)
            })
            .map_err(|_| ERROR)?;
            remaining = remaining.checked_sub(size).ok_or(ERROR)?;
            let mut value = vec![0; size];
            // SAFETY: value has exactly size writable bytes.
            if usize::try_from(unsafe {
                fgetxattr(fd, name.as_ptr(), value.as_mut_ptr(), size, 0, 0)
            })
            .ok()
                != Some(size)
            {
                return Err(ERROR);
            }
            attributes.insert(key.to_owned(), value);
        }
        Ok(attributes)
    }

    pub(super) fn install(file: &File, attributes: &BTreeMap<String, Vec<u8>>) -> Result<()> {
        for (key, value) in attributes {
            let name = CString::new(key.as_bytes()).map_err(|_| ERROR)?;
            // SAFETY: the open sibling, C string and byte slice outlive the call.
            if unsafe {
                fsetxattr(
                    file.as_raw_fd(),
                    name.as_ptr(),
                    value.as_ptr(),
                    value.len(),
                    0,
                    0,
                )
            } != 0
            {
                return Err(ERROR);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;

    #[test]
    fn replacements_follow_consistent_endings_without_adding_a_final_newline() {
        for (before, new, expected) in [
            ("a\r\nb", "c\nd", "c\r\nd"),
            ("a\r\nb", "c\r\nd", "c\r\nd"),
            ("a\nb", "c\r\nd", "c\nd"),
            ("a\nb\r\nc", "c\nd", "c\nd"),
        ] {
            assert_eq!(match_endings(before, new.into()), expected);
        }
    }

    #[test]
    fn review_separates_distant_edits_and_preserves_the_original_payload() {
        let image = |text| {
            Some(Image {
                text,
                mode: 0o600,
                attributes: BTreeMap::new(),
            })
        };
        let repeated = "context\n".repeat(90);
        let after = format!("first\n{repeated}last");
        let batch = Batch {
            revision: "base".into(),
            moves: BTreeMap::new(),
            dirs: BTreeSet::new(),
            files: BTreeMap::from([(
                "test.txt".into(),
                Pair {
                    before: image(format!("old\n{repeated}end\n")),
                    after: image(after.clone()),
                },
            )]),
        };
        let (_, text) = super::super::render(&batch);
        assert_eq!(text.lines().filter(|s| s.starts_with("@@")).count(), 2);
        assert!(!text.contains("context"));
        assert_eq!(batch.files["test.txt"].after.as_ref().unwrap().text, after);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn metadata_survives_install_and_restore_and_failed_copy_leaves_original() {
        let temp = drift_gate::seal::Private::new().unwrap();
        let path = temp.file("note.txt", b"original").unwrap();
        let root = path.parent().unwrap();
        let attrs = BTreeMap::from([("com.example.driftTest".into(), vec![0, 255, 9])]);
        attributes::install(&fs::File::open(&path).unwrap(), &attrs).unwrap();
        let old = disk(root, "note.txt").unwrap();
        let mut changed = old.clone().unwrap();
        changed.text = "changed".into();
        let next = Some(changed.clone());
        install(root, "note.txt", &old, &next).unwrap();
        assert_eq!(attributes::read(&path).unwrap(), attrs);
        install(root, "note.txt", &next, &old).unwrap();
        changed.attributes.insert("invalid\0key".into(), vec![1]);
        assert!(install(root, "note.txt", &old, &Some(changed)).is_err());
        assert_eq!(attributes::read(&path).unwrap(), attrs);
        assert_eq!(fs::read_to_string(path).unwrap(), "original");
    }
}
