//! The seal: `.drift/seal`, a person's signature over the files that
//! say what the gate holds (docs/gate.md, The seal).
//!
//! `.drift/flow.toml` (the assertions), `.drift/accepted.toml` (the
//! breaks let through), and `.drift/owners` (whose keys count) decide
//! what blocks, so whoever can change them can open the gate. A change
//! to any of them counts only once an owner has sealed it: the seal
//! holds the SHA-256 of each and an SSH signature over those, made by
//! `ssh-keygen -Y sign` with a key the repository does not hold.
//!
//! Whose keys count is not what the checked tree says: it is what the
//! commit before listed ([`Ask::anchor`]), or a file outside the
//! repository that CI pins ([`Ask::pin`]). Only where nothing before
//! lists any owner is the tree's own list trusted, and that is said.
//!
//! Nothing here looks at who runs it. There is no key of drift's own
//! and no crypto of drift's own: signing and verifying are the
//! installed `ssh-keygen`'s.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use drift_git::Git;
use serde::Serialize;
use serde_json::{Value, json};

use crate::accepted::ACCEPTED;
use crate::describe_change::{Change, Effect, Texts, describe};
use crate::owners::{NAMESPACE, OWNERS};
use crate::sha256;

/// Where the seal is, in a folder.
pub const SEAL: &str = ".drift/seal";
/// Where a folder's assertions are.
pub const FLOW: &str = ".drift/flow.toml";
/// Where what a folder's packages do is recorded.
pub const LOCK: &str = drift_flow::LOCK;
/// The version of the seal's form this writes and reads.
pub const VERSION: u64 = 1;
/// The version of a seal that carries a pin ([`Pin`]). It is another
/// version so that a drift from before the pin says so of it ("it is
/// of version 2, and this drift reads version 1") and does not take it
/// for a seal with a bad signature. A seal with no pin is written as
/// [`VERSION`], word for word as before.
pub const VERSION_PINNED: u64 = 2;
/// The command that seals, as reports name it.
pub const HOW: &str = "drift gate seal";
/// How many commits that changed the seal are looked back through for
/// the last one an owner made.
const LOOK_BACK: &str = "40";

/// The files as some tree has them, line ends as LF whatever a checkout
/// made them ([`plain`]), so that a tree on disk can be compared with a
/// commit; None where it has none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Files {
    /// `.drift/flow.toml`.
    pub flow: Option<Vec<u8>>,
    /// `.drift/accepted.toml`.
    pub accepted: Option<Vec<u8>>,
    /// `.drift/owners`.
    pub owners: Option<Vec<u8>>,
    /// `.drift/seal`.
    pub seal: Option<Vec<u8>>,
    /// `.drift/effects.lock`: what the folder's packages do, which
    /// decides what a capability's requirement holds. Sealed where it
    /// is there.
    pub lock: Option<Vec<u8>>,
}

fn read(root: &Path, name: &str) -> Result<Option<Vec<u8>>, String> {
    match fs::read(root.join(name)) {
        Ok(bytes) => Ok(Some(plain(&bytes))),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(why) => Err(format!("{name}: {why}")),
    }
}

fn text(bytes: Option<&Vec<u8>>) -> Option<String> {
    bytes.map(|bytes| String::from_utf8_lossy(bytes).into_owned())
}

impl Files {
    /// The files as they are on disk under `root`.
    ///
    /// # Errors
    ///
    /// When one is there and cannot be read.
    pub fn in_folder(root: &Path) -> Result<Self, String> {
        Ok(Self {
            flow: read(root, FLOW)?,
            accepted: read(root, ACCEPTED)?,
            owners: read(root, OWNERS)?,
            seal: read(root, SEAL)?,
            lock: read(root, LOCK)?,
        })
    }

    /// The files as `commit` holds them, in the folder `sub` of the
    /// repository `history` is of.
    ///
    /// # Errors
    ///
    /// When git says a file is there and cannot show it.
    pub fn at_commit(history: &History, commit: &str, sub: &Path) -> Result<Self, String> {
        let of = |name: &str| history.plain_at(commit, &in_repo(sub, name));
        Ok(Self {
            flow: of(FLOW)?,
            accepted: of(ACCEPTED)?,
            owners: of(OWNERS)?,
            seal: of(SEAL)?,
            lock: of(LOCK)?,
        })
    }

    /// The three files a seal is over, as text.
    fn texts(&self) -> (Option<String>, Option<String>, Option<String>) {
        (
            text(self.flow.as_ref()),
            text(self.accepted.as_ref()),
            text(self.owners.as_ref()),
        )
    }
}

/// `name` in the folder `sub` of a repository, as git names paths.
fn in_repo(sub: &Path, name: &str) -> String {
    let sub = sub.to_string_lossy();
    let sub = sub.trim_matches('/');
    if sub.is_empty() || sub == "." {
        name.to_string()
    } else {
        format!("{sub}/{name}")
    }
}

/// `bytes` with each line's end as LF: git may write a checkout's lines
/// with CRLF (Git for Windows does unless told not to), which is no
/// change to the file.
pub(crate) fn plain(bytes: &[u8]) -> Vec<u8> {
    let mut plain = Vec::with_capacity(bytes.len());
    for (at, byte) in bytes.iter().enumerate() {
        if *byte != b'\r' || bytes.get(at + 1) != Some(&b'\n') {
            plain.push(*byte);
        }
    }
    plain
}

/// What a seal says of a file: `sha256:` and the SHA-256 of it, line
/// ends as LF whatever a checkout made them. A file that is not there
/// is said as the hash of nothing, the same as an empty one: neither
/// says anything.
#[must_use]
pub fn hash(bytes: Option<&[u8]>) -> String {
    format!("sha256:{}", sha256::hex(&plain(bytes.unwrap_or_default())))
}

/// The pin: the drift a seal was made with (docs/gate.md, The pin).
///
/// The effects tables in the language packs decide what blocks, they
/// ship with the program, and they change between releases: the same
/// commit and the same `.drift/` give the same answer only under the
/// same packs. So a seal says which packs its owner read the
/// assertions against, and a drift with others does not check
/// ([`Pin::refusal`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    /// The version of the drift that sealed, as `0.1.67`: what a person
    /// is told to install, and what CI's action gets. Not what is held.
    pub drift: String,
    /// The digest of its language packs
    /// ([`crate::resources::packs_digest`]), as `sha256:` and 64 hex
    /// digits: what is held.
    pub packs: String,
}

impl Pin {
    /// The pin of the drift `version` reading the packs of `digest`
    /// (64 hex digits).
    #[must_use]
    pub fn of(version: &str, digest: &str) -> Self {
        Self {
            drift: version.to_string(),
            packs: format!("sha256:{digest}"),
        }
    }

    /// This drift's pin: its version and the packs it would check
    /// with, as `drift check` finds them. None where the packs cannot
    /// be read.
    #[must_use]
    pub fn here() -> Option<Self> {
        let (resources, _) = crate::resources::of(&crate::resources::Asked::default());
        crate::resources::packs_digest(&resources.packs)
            .map(|digest| Self::of(drift_kernel::version(), &digest))
    }

    /// Whether a drift whose packs have `digest` (64 hex digits) may
    /// check what this pin was sealed with. Only the packs are held:
    /// they are the input that blocks. The version is not: two
    /// releases with the same packs read the same tables, and a
    /// release that changes nothing a check reads should not stop
    /// every folder until an owner seals again.
    #[must_use]
    pub fn holds(&self, digest: Option<&str>) -> bool {
        digest.is_some_and(|digest| self.packs.strip_prefix("sha256:") == Some(digest))
    }

    /// Why a drift of `version`, reading the packs at `packs` whose
    /// digest is `digest`, does not check a folder sealed with this
    /// pin, and what to do; None where it may ([`Pin::holds`]).
    #[must_use]
    pub fn refusal(&self, version: &str, digest: Option<&str>, packs: &str) -> Option<String> {
        if self.holds(digest) {
            return None;
        }
        let ours = digest.map_or_else(
            || "that cannot be read".to_string(),
            |digest| format!("sha256:{digest}"),
        );
        Some(format!(
            "the assertions here were sealed with drift {sealed} (language packs {theirs}), and              this is drift {version} with other language packs ({ours}, at {packs}). The packs'              effects tables decide what blocks, so the two can disagree about the same commit:              nothing was checked. Either install drift {sealed} and check with it              (https://github.com/brettbergin/drift/releases/tag/v{sealed}), or have an owner              read what this drift finds and seal again with it: {HOW} --pin",
            sealed = self.drift,
            theirs = self.packs,
        ))
    }
}

/// A seal, as `.drift/seal` holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seal {
    /// How many seals this folder has had, this one counted: one put
    /// back from before is known by its number being no higher than
    /// the one it follows.
    pub serial: u64,
    /// The hash of `.drift/flow.toml`.
    pub flow: String,
    /// The hash of `.drift/accepted.toml`.
    pub accepted: String,
    /// The hash of `.drift/owners`.
    pub owners: String,
    /// The hash of `.drift/effects.lock`, where there was one when it
    /// was sealed. A seal from before the lock was sealed has none, and
    /// says nothing of a lock: it stands while there is none.
    pub lock: Option<String>,
    /// The drift it was sealed with, where it says. A seal from before
    /// the pin, or one an owner made without, has none and holds no
    /// drift to anything.
    pub pin: Option<Pin>,
    /// Who sealed, as the owners' list named them.
    pub signer: String,
    /// When, RFC 3339, as the signer's clock had it.
    pub at: String,
    /// The signature, as `ssh-keygen -Y sign` writes it.
    pub signature: String,
}

/// Whether `word` can go on a line of what is signed.
fn one_line(word: &str) -> bool {
    !word.is_empty() && !word.chars().any(char::is_control)
}

impl Seal {
    /// A seal over `files` as they are, not yet signed.
    #[must_use]
    pub fn over(files: &Files, serial: u64, signer: &str, at: &str) -> Self {
        Self {
            serial,
            flow: hash(files.flow.as_deref()),
            accepted: hash(files.accepted.as_deref()),
            owners: hash(files.owners.as_deref()),
            lock: files.lock.as_deref().map(|lock| hash(Some(lock))),
            pin: None,
            signer: signer.to_string(),
            at: at.to_string(),
            signature: String::new(),
        }
    }

    /// This seal with `pin` as the drift it is made with (None: with
    /// none). Before it is signed: the pin is part of what is signed.
    #[must_use]
    pub fn pinned(mut self, pin: Option<Pin>) -> Self {
        self.pin = pin;
        self
    }

    /// The version of the form this seal is written in.
    #[must_use]
    pub fn version(&self) -> u64 {
        if self.pin.is_some() {
            VERSION_PINNED
        } else {
            VERSION
        }
    }

    /// What is signed: every word of the seal but the signature, a
    /// line each, in one order.
    #[must_use]
    pub fn message(&self) -> String {
        // The lock's line only where it is sealed: a seal made before
        // there was one signed what it signed.
        let lock = self
            .lock
            .as_ref()
            .map(|lock| format!("lock {lock}\n"))
            .unwrap_or_default();
        // The pin's lines only where there is one, and then under
        // another version: a seal without is signed as it always was.
        let pin = self
            .pin
            .as_ref()
            .map(|pin| format!("drift {}\npacks {}\n", pin.drift, pin.packs))
            .unwrap_or_default();
        format!(
            "drift-seal {}\nserial {}\nflow {}\naccepted {}\nowners {}\n{lock}{pin}signer {}\nat {}\n",
            self.version(),
            self.serial,
            self.flow,
            self.accepted,
            self.owners,
            self.signer,
            self.at
        )
    }

    /// Reads a `.drift/seal`.
    ///
    /// # Errors
    ///
    /// What is wrong with it.
    pub fn parse(text: &str) -> Result<Self, String> {
        let table: toml::Table = toml::from_str(text).map_err(|why| why.message().to_string())?;
        let version = table
            .get("version")
            .and_then(toml::Value::as_integer)
            .ok_or("it has no version")?;
        let version = u64::try_from(version).unwrap_or(0);
        if version != VERSION && version != VERSION_PINNED {
            return Err(format!(
                "it is of version {version}, and this drift reads versions {VERSION} and \
                 {VERSION_PINNED}"
            ));
        }
        let word = |name: &str| -> Result<String, String> {
            table
                .get(name)
                .and_then(toml::Value::as_str)
                .map(|word| word.trim().to_string())
                .filter(|word| one_line(word))
                .ok_or_else(|| format!("it has no {name} (a line of text)"))
        };
        let digest = |name: &str| -> Result<String, String> {
            let said = word(name)?;
            let right = said.strip_prefix("sha256:").is_some_and(|hex| {
                hex.len() == 64
                    && hex
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            });
            if right {
                Ok(said)
            } else {
                Err(format!("its {name} is not sha256: and 64 hex digits"))
            }
        };
        let serial = table
            .get("serial")
            .and_then(toml::Value::as_integer)
            .and_then(|serial| u64::try_from(serial).ok())
            .ok_or("it has no serial (a whole number)")?;
        let signature = table
            .get("signature")
            .and_then(toml::Value::as_str)
            .map(|signature| signature.trim().to_string())
            .filter(|signature| !signature.is_empty())
            .ok_or("it has no signature")?;
        Ok(Self {
            serial,
            flow: digest("flow")?,
            accepted: digest("accepted")?,
            owners: digest("owners")?,
            lock: if table.contains_key("lock") {
                Some(digest("lock")?)
            } else {
                None
            },
            // A seal of the pinned form says its pin; one of the form
            // before says none, whatever else is written in it.
            pin: if version == VERSION_PINNED {
                Some(Pin {
                    drift: word("drift")?,
                    packs: digest("packs")?,
                })
            } else {
                None
            },
            signer: word("signer")?,
            at: word("at")?,
            signature,
        })
    }

    /// The seal as `.drift/seal` is written.
    #[must_use]
    pub fn written(&self) -> String {
        let quoted = |word: &str| toml::Value::String(word.to_string()).to_string();
        format!(
            "# drift's seal over this folder's assertions: {HOW} writes it, and\n\
             # nothing else should. A change to {FLOW}, {ACCEPTED},\n\
             # or {OWNERS} counts only once an owner has sealed it (docs/gate.md).\n\
             version = {}\n\
             serial = {}\n\
             flow = \"{}\"\n\
             accepted = \"{}\"\n\
             owners = \"{}\"\n\
             {}{}signer = {}\n\
             at = {}\n\
             signature = \"\"\"\n{}\n\"\"\"\n",
            self.version(),
            self.serial,
            self.flow,
            self.accepted,
            self.owners,
            self.lock
                .as_ref()
                .map(|lock| format!("lock = \"{lock}\"\n"))
                .unwrap_or_default(),
            self.pin
                .as_ref()
                .map(|pin| format!(
                    "drift = {}\npacks = \"{}\"\n",
                    quoted(&pin.drift),
                    pin.packs
                ))
                .unwrap_or_default(),
            quoted(&self.signer),
            quoted(&self.at),
            self.signature.trim()
        )
    }

    /// Which of the files a seal is over are not as this seal has
    /// them.
    #[must_use]
    pub fn changed(&self, files: &Files) -> Vec<&'static str> {
        let mut changed = Vec::new();
        for (name, sealed, now) in [
            (FLOW, &self.flow, &files.flow),
            (ACCEPTED, &self.accepted, &files.accepted),
            (OWNERS, &self.owners, &files.owners),
        ] {
            if *sealed != hash(now.as_deref()) {
                changed.push(name);
            }
        }
        // The lock: as sealed, or, by a seal that says none, not there.
        let lock_stands = match (&self.lock, &files.lock) {
            (Some(sealed), now) => *sealed == hash(now.as_deref()),
            (None, now) => now.is_none(),
        };
        if !lock_stands {
            changed.push(LOCK);
        }
        changed
    }
}

/// A folder of the seal's own for what `ssh-keygen` is handed as
/// files, the owner's alone to read, gone when this is dropped.
pub struct Private(PathBuf);

static NEXT: AtomicUsize = AtomicUsize::new(0);

impl Private {
    /// The temporary directory, removed on drop.
    pub fn root(&self) -> &Path {
        &self.0
    }

    /// A new, empty one.
    ///
    /// # Errors
    ///
    /// When it cannot be made.
    pub fn new() -> Result<Self, String> {
        for _ in 0..16 {
            let path = std::env::temp_dir().join(format!(
                "drift-seal-{}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |since| since.subsec_nanos())
            ));
            #[cfg(unix)]
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt as _;
                builder.mode(0o700);
            }
            // Made new or not at all: one that is already there is
            // someone else's.
            #[cfg(unix)]
            let created = builder.create(&path);
            #[cfg(windows)]
            let created = drift_buffer::win_file::private::directory(&path, false);
            match created {
                Ok(()) => return Ok(Self(path)),
                Err(why) if why.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(why) => return Err(format!("a scratch folder could not be made: {why}")),
            }
        }
        Err("a scratch folder could not be made".into())
    }

    /// Writes `bytes` to a file called `name` in it.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn file(&self, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
        let path = self.0.join(name);
        fs::write(&path, bytes).map_err(|why| format!("a scratch file: {why}"))?;
        Ok(path)
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Runs the installed `ssh-keygen` with `args`, handing it `input`.
///
/// # Errors
///
/// When there is none to run.
pub fn ssh_keygen(args: &[&str], input: &[u8]) -> Result<Output, String> {
    ssh_keygen_with(args, input, &[])
}

/// The same, with `env` added to its environment.
///
/// # Errors
///
/// When there is none to run.
pub fn ssh_keygen_with(
    args: &[&str],
    input: &[u8],
    env: &[(&str, &str)],
) -> Result<Output, String> {
    let mut child = Command::new("ssh-keygen")
        .args(args)
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|why| {
            format!(
                "ssh-keygen could not be run ({why}): a seal is made and verified by OpenSSH's \
                 ssh-keygen (8.2 or later), which is to be installed and on the PATH"
            )
        })?;
    if let Some(mut stdin) = child.stdin.take() {
        // One that stops reading says why when it ends.
        let _ = stdin.write_all(input);
    }
    child
        .wait_with_output()
        .map_err(|why| format!("ssh-keygen could not be run: {why}"))
}

fn last_line(printed: &[u8]) -> String {
    String::from_utf8_lossy(printed)
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Whether `seal`'s signature is one a key in `owners` (the text of an
/// allowed-signers file) made over what the seal says: who made it, or
/// why it is not.
///
/// # Errors
///
/// When `ssh-keygen` cannot be run.
pub fn signed_by(owners: &[u8], seal: &Seal) -> Result<Result<String, String>, String> {
    verified(owners, &seal.signer, &seal.signature, &seal.message())
}

pub(crate) fn verified(
    owners: &[u8],
    signer: &str,
    signature: &str,
    message: &str,
) -> Result<Result<String, String>, String> {
    let scratch = Private::new()?;
    let allowed = scratch.file("owners", owners)?;
    let signature = scratch.file("seal.sig", format!("{signature}\n").as_bytes())?;
    let (allowed, signature) = (allowed.to_string_lossy(), signature.to_string_lossy());
    let found = ssh_keygen(
        &["-Y", "find-principals", "-f", &allowed, "-s", &signature],
        b"",
    )?;
    let principals: Vec<String> = String::from_utf8_lossy(&found.stdout)
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    if !found.status.success() || principals.is_empty() {
        return Ok(Err(
            "its signature is by no key the owners that count list".to_string()
        ));
    }
    let who = principals
        .iter()
        .find(|who| **who == signer)
        .unwrap_or(&principals[0]);
    let verified = ssh_keygen(
        &[
            "-Y", "verify", "-f", &allowed, "-I", who, "-n", NAMESPACE, "-s", &signature,
        ],
        message.as_bytes(),
    )?;
    if verified.status.success() {
        Ok(Ok(who.clone()))
    } else {
        Ok(Err(format!(
            "its signature does not verify over what it says ({})",
            last_line(&verified.stderr)
        )))
    }
}

/// A repository's history, asked through the installed git.
pub struct History {
    git: Git,
    top: PathBuf,
}

impl History {
    /// The repository `inside` is in, if it is in one and git is here.
    #[must_use]
    pub fn discover(inside: &Path) -> Option<Self> {
        let git = Git::find(&[])?;
        let repo = drift_git::Repo::discover(&git, inside).ok()?;
        Some(Self {
            top: repo.root().to_path_buf(),
            git,
        })
    }

    /// The top folder of the checkout.
    #[must_use]
    pub fn top(&self) -> &Path {
        &self.top
    }

    fn mixed(&self, ask: &Ask<'_>, base: &str) -> Result<bool, String> {
        let mut args = vec!["diff", "--name-only", "--no-renames", "-z"];
        let tip;
        match ask.tree {
            Tree::Commit(rev) => {
                tip = self.commit(rev).ok_or("cannot read candidate commit")?;
                args.extend([base, &tip]);
            }
            Tree::Folder(root) if root != ask.folder => args.extend(["--cached", base]),
            Tree::Folder(_) => args.push(base),
        }
        args.push("--");
        let changed = self
            .git
            .run(&self.top, &args)
            .map_err(|why| format!("cannot compare policy change: {why}"))?;
        let allowed = [FLOW, ACCEPTED, OWNERS, LOCK, SEAL].map(|name| in_repo(ask.sub, name));
        Ok(changed
            .split(|b| *b == 0)
            .filter(|name| !name.is_empty())
            .any(|name| !allowed.iter().any(|p| p.as_bytes() == name)))
    }

    fn said(&self, args: &[&str]) -> Option<String> {
        self.git
            .run(&self.top, args)
            .ok()
            .map(|printed| String::from_utf8_lossy(&printed).trim().to_string())
    }

    /// What git's settings say of `key` here, if anything.
    #[must_use]
    pub fn config(&self, key: &str) -> Option<String> {
        self.said(&["config", "--get", key])
            .filter(|said| !said.is_empty())
    }

    /// What git's settings say of `key`, read as a path (`~` is home).
    #[must_use]
    pub fn config_path(&self, key: &str) -> Option<String> {
        self.said(&["config", "--type=path", "--get", key])
            .filter(|said| !said.is_empty())
    }

    /// Who git would say wrote a commit made here now: the name, or
    /// failing that the address.
    #[must_use]
    pub fn author(&self) -> Option<String> {
        let said = self.said(&["var", "GIT_AUTHOR_IDENT"])?;
        let (name, rest) = said.split_once('<')?;
        let name = name.trim();
        if name.is_empty() {
            rest.split('>')
                .next()
                .map(str::trim)
                .filter(|address| !address.is_empty())
                .map(str::to_string)
        } else {
            Some(name.to_string())
        }
    }

    /// The commit `rev` names, if it names one.
    #[must_use]
    pub fn commit(&self, rev: &str) -> Option<String> {
        self.said(&[
            "rev-parse",
            "-q",
            "--verify",
            "--end-of-options",
            &format!("{rev}^{{commit}}"),
        ])
        .filter(|commit| !commit.is_empty())
    }

    /// Where `one` and `other` last had a commit in common.
    #[must_use]
    pub fn common(&self, one: &str, other: &str) -> Option<String> {
        self.said(&["merge-base", one, other])
            .filter(|commit| !commit.is_empty())
    }

    /// The file at `path` (from the top) as `commit` holds it; None if
    /// it holds none.
    ///
    /// # Errors
    ///
    /// When git says it is there and cannot show it.
    pub fn show(&self, commit: &str, path: &str) -> Result<Option<Vec<u8>>, String> {
        let listed = self
            .git
            .run(&self.top, &["ls-tree", "-z", commit, "--", path])
            .map_err(|why| format!("{commit}: {why}"))?;
        if listed.is_empty() {
            return Ok(None);
        }
        self.git
            .run(&self.top, &["show", &format!("{commit}:{path}")])
            .map(Some)
            .map_err(|why| format!("{path} at {commit}: {why}"))
    }

    /// [`History::show`], line ends as LF ([`plain`]).
    fn plain_at(&self, commit: &str, path: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.show(commit, path)?.as_deref().map(plain))
    }

    /// The commits that changed the file at `path`, the last first,
    /// from `from` back.
    fn changed(&self, from: &str, path: &str) -> Vec<String> {
        self.said(&["log", "--format=%H", "-n", LOOK_BACK, from, "--", path])
            .map(|said| said.lines().map(str::to_string).collect())
            .unwrap_or_default()
    }
}

/// How a seal stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// An owner sealed the files as they are.
    Sealed,
    /// The folder has owners and there is no seal, or none that can be
    /// read.
    Unsealed,
    /// A file changed since the seal, or the seal is one from before
    /// put back.
    Stale,
    /// The seal is over the files as they are, and no owner that
    /// counts made it.
    NotOwner,
    /// The folder has no owners: its assertions are not sealed.
    None,
}

impl State {
    /// The word JSON writes.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Sealed => "sealed",
            Self::Unsealed => "unsealed",
            Self::Stale => "stale",
            Self::NotOwner => "not_owner",
            Self::None => "none",
        }
    }
}

/// Whose keys count, and where that was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trust {
    /// A file outside the repository, pinned by `--owners` or
    /// `DRIFT_OWNERS`.
    Pinned(Vec<u8>),
    /// The `.drift/owners` of the commit before.
    Base(Vec<u8>),
    /// Nothing before lists owners: the tree's own are trusted, this
    /// once.
    FirstUse,
}

impl Trust {
    /// The owners that count for `files`.
    #[must_use]
    pub fn owners<'a>(&'a self, files: &'a Files) -> Option<&'a [u8]> {
        match self {
            Self::Pinned(owners) | Self::Base(owners) => Some(owners),
            Self::FirstUse => files.owners.as_deref(),
        }
    }

    /// Where the owners that count are from, in words.
    #[must_use]
    pub fn said(&self) -> &'static str {
        match self {
            Self::Pinned(_) => "the owners file pinned with --owners or DRIFT_OWNERS",
            Self::Base(_) => "the .drift/owners of the commit before",
            Self::FirstUse => "this tree's own .drift/owners",
        }
    }
}

/// How a seal was found to stand, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    /// How it stands.
    pub state: State,
    /// Who sealed: for a seal that verifies, as the owners that count
    /// name them; otherwise as the seal says, if it says.
    pub signer: Option<String>,
    /// When the seal says it was made.
    pub at: Option<String>,
    /// The seal's number.
    pub serial: Option<u64>,
    /// The files that are not as the seal has them.
    pub stale: Vec<&'static str>,
    /// Why it is not sealed, on a line; empty when it is.
    pub why: String,
    /// The drift the seal says it was made with, if it says. An
    /// owner's word only where the state is [`State::Sealed`].
    pub pin: Option<Pin>,
}

impl Verdict {
    fn of(state: State, why: impl Into<String>) -> Self {
        Self {
            state,
            signer: None,
            at: None,
            serial: None,
            stale: Vec::new(),
            why: why.into(),
            pin: None,
        }
    }
}

/// How the seal of `files` stands by the owners `trust` says count.
/// `before` is the seal the commit before had: one put back from
/// earlier than it is stale.
///
/// # Errors
///
/// When `ssh-keygen` cannot be run.
pub fn judge(files: &Files, trust: &Trust, before: Option<&[u8]>) -> Result<Verdict, String> {
    let Some(owners) = trust.owners(files) else {
        return Ok(Verdict::of(State::None, ""));
    };
    let Some(seal_bytes) = files.seal.as_deref() else {
        return Ok(Verdict::of(State::Unsealed, format!("there is no {SEAL}")));
    };
    let seal = match Seal::parse(&String::from_utf8_lossy(seal_bytes)) {
        Ok(seal) => seal,
        Err(why) => {
            return Ok(Verdict::of(
                State::Unsealed,
                format!("{SEAL} cannot be read: {why}"),
            ));
        }
    };
    let mut verdict = Verdict {
        state: State::Sealed,
        signer: Some(seal.signer.clone()),
        at: Some(seal.at.clone()),
        serial: Some(seal.serial),
        stale: seal.changed(files),
        why: String::new(),
        pin: seal.pin.clone(),
    };
    if !verdict.stale.is_empty() {
        verdict.state = State::Stale;
        verdict.why = format!(
            "{} changed since the seal (by {}, {})",
            verdict.stale.join(" and "),
            seal.signer,
            seal.at
        );
        return Ok(verdict);
    }
    match signed_by(owners, &seal)? {
        Ok(who) => verdict.signer = Some(who),
        Err(why) => {
            verdict.state = State::NotOwner;
            verdict.why = format!(
                "{SEAL} is over the files as they are, but {why}; the owners that count are {}",
                trust.said()
            );
            return Ok(verdict);
        }
    }
    // A seal an owner once made, put back with the files it was over,
    // verifies: its number says it is from before.
    if let Some(before) = before.filter(|before| *before != seal_bytes)
        && let Ok(before) = Seal::parse(&String::from_utf8_lossy(before))
        && seal.serial <= before.serial
    {
        verdict.state = State::Stale;
        verdict.why = format!(
            "{SEAL} is an earlier seal put back (number {}, after number {}): what was sealed \
             since is not in it",
            seal.serial, before.serial
        );
    }
    Ok(verdict)
}

/// Which tree's seal is asked about.
#[derive(Clone, Copy, Debug)]
pub enum Tree<'a> {
    /// A folder on disk: the working tree, or what is staged written
    /// out.
    Folder(&'a Path),
    /// A commit, read from git as it is.
    Commit(&'a str),
}

/// What is asked of [`held`].
#[derive(Clone, Copy, Debug)]
pub struct Ask<'a> {
    /// The folder being checked, in the working tree: where the
    /// repository is found from.
    pub folder: &'a Path,
    /// The folder from the top of its repository.
    pub sub: &'a Path,
    /// The tree whose seal is asked about.
    pub tree: Tree<'a>,
    /// The commit before: whose `.drift/owners` counts. None is
    /// `HEAD`; for a commit being checked give its first parent
    /// (`<commit>^`). One git does not know is no commit before.
    pub anchor: Option<&'a str>,
    /// What the checked tree is, or is to become, the tip of: None is
    /// `HEAD`; for a commit being checked, the commit.
    pub tip: Option<&'a str>,
    /// A file outside the repository listing the owners that count,
    /// which wins over the commit before (`--owners`). None: what
    /// `DRIFT_OWNERS` names, if it is set.
    pub pin: Option<&'a Path>,
    /// Whether what is not sealed blocks: so for what is staged and for
    /// a commit; for a working tree a person is editing, only when
    /// strict.
    pub hold: bool,
}

/// How a tree's seal stands, as a check says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    /// How it stands.
    pub state: State,
    /// Who sealed.
    pub signer: Option<String>,
    /// When.
    pub at: Option<String>,
    /// The seal's number.
    pub serial: Option<u64>,
    /// Why it is not sealed, on a line.
    pub why: String,
    /// The files that changed since the seal.
    pub stale: Vec<&'static str>,
    /// What changed since the last seal an owner made, in words; empty
    /// when sealed.
    pub changes: Vec<Change>,
    /// Who made the last seal that verifies, and when, if there is
    /// one in the history.
    pub last: Option<(String, String)>,
    /// Whether the owners were first set here: nothing before lists
    /// any, so the tree's own were trusted.
    pub first_use: bool,
    /// Whether the owners that count were pinned from outside.
    pub pinned: bool,
    /// Whether this blocks.
    pub blocks: bool,
    /// The drift an owner sealed with ([`Pin`]): there only where the
    /// seal stands and says one.
    pub pin: Option<Pin>,
}

impl Default for Said {
    fn default() -> Self {
        Self {
            state: State::None,
            signer: None,
            at: None,
            serial: None,
            why: String::new(),
            stale: Vec::new(),
            changes: Vec::new(),
            last: None,
            first_use: false,
            pinned: false,
            blocks: false,
            pin: None,
        }
    }
}

/// The owners file pinned from outside, if one is: `given`, or what
/// `DRIFT_OWNERS` names (for a check run by hand or in CI; the gate's
/// hooks do not read it).
///
/// # Errors
///
/// When one is named and cannot be read: a pin that is not there must
/// not fall back to trusting the tree.
pub fn pinned(given: Option<&Path>) -> Result<Option<Vec<u8>>, String> {
    let named = given.map(Path::to_path_buf).or_else(|| {
        // Not for the gate: a commit's environment does not say whose
        // seal counts (crate::resources::as_gate).
        crate::resources::environment("DRIFT_OWNERS")
            .filter(|named| !named.is_empty())
            .map(PathBuf::from)
    });
    match named {
        None => Ok(None),
        Some(path) => fs::read(&path)
            .map(Some)
            .map_err(|why| format!("the pinned owners file {}: {why}", path.display())),
    }
}

/// Where a tree's seal is judged from: whose keys count, the seal the
/// commit before had, and the commit to look back from.
pub struct Ground {
    /// Whose keys count.
    pub trust: Trust,
    /// The seal the commit before had, where the tree's must follow
    /// it.
    pub before: Option<Vec<u8>>,
    /// The commit before, if there is one.
    pub base: Option<String>,
}

/// The ground a tree is judged from: the pin if there is one, else the
/// owners of the commit `anchor` names, else first use.
///
/// # Errors
///
/// When the pin or the commit before cannot be read.
pub fn ground(
    history: Option<&History>,
    sub: &Path,
    anchor: Option<&str>,
    tip: Option<&str>,
    pin: Option<&Path>,
) -> Result<Ground, String> {
    let pin = pinned(pin)?;
    let base = history.and_then(|history| history.commit(anchor.unwrap_or("HEAD")));
    let mut owners = None;
    let mut before = None;
    if let (Some(history), Some(base)) = (history, &base) {
        let files = Files::at_commit(history, base, sub)?;
        owners = files.owners;
        // The seal to follow is the one where the tree left the
        // anchor's line: an anchor that has moved on since (a branch
        // merged into) has seals the tree never saw.
        let tip = history.commit(tip.unwrap_or("HEAD"));
        before = match tip.and_then(|tip| history.common(base, &tip)) {
            Some(common) if common != *base => history.plain_at(&common, &in_repo(sub, SEAL))?,
            Some(_) => files.seal,
            None => None,
        };
    }
    let trust = match (pin, owners) {
        (Some(pin), _) => Trust::Pinned(pin),
        (None, Some(owners)) => Trust::Base(owners),
        (None, None) => Trust::FirstUse,
    };
    Ok(Ground {
        trust,
        before,
        base,
    })
}

/// The last tree in the history, from the commit before back, whose
/// seal is over its own files and was made by an owner that counts
/// now: its files, who sealed it, and when.
///
/// # Errors
///
/// When `ssh-keygen` or git cannot be run.
pub fn last_sealed(
    history: Option<&History>,
    sub: &Path,
    ground: &Ground,
) -> Result<Option<(Files, String, String)>, String> {
    let (Some(history), Some(base)) = (history, &ground.base) else {
        return Ok(None);
    };
    // With no owners before, no seal before is one an owner that
    // counts made: a tree's word for its own owners is taken once, for
    // itself, and not for what came before it.
    if matches!(ground.trust, Trust::FirstUse) {
        return Ok(None);
    }
    for commit in history.changed(base, &in_repo(sub, SEAL)) {
        let files = Files::at_commit(history, &commit, sub)?;
        let Some(owners) = ground.trust.owners(&files) else {
            continue;
        };
        let Some(seal) = files
            .seal
            .as_ref()
            .and_then(|seal| Seal::parse(&String::from_utf8_lossy(seal)).ok())
        else {
            continue;
        };
        if !seal.changed(&files).is_empty() {
            continue;
        }
        if let Ok(who) = signed_by(owners, &seal)? {
            return Ok(Some((files, who, seal.at)));
        }
    }
    Ok(None)
}

/// What changed from the last sealed tree (`last`; None: nothing was
/// sealed, and everything is new) to `files`.
#[must_use]
pub fn changes_since(last: Option<&Files>, files: &Files) -> Vec<Change> {
    let none = Files::default();
    let last = last.unwrap_or(&none);
    let (flow, accepted, owners) = last.texts();
    let (flow_now, accepted_now, owners_now) = files.texts();
    let (lock, lock_now) = (text(last.lock.as_ref()), text(files.lock.as_ref()));
    describe(
        &Texts {
            flow: flow.as_deref(),
            accepted: accepted.as_deref(),
            owners: owners.as_deref(),
            lock: lock.as_deref(),
        },
        &Texts {
            flow: flow_now.as_deref(),
            accepted: accepted_now.as_deref(),
            owners: owners_now.as_deref(),
            lock: lock_now.as_deref(),
        },
    )
}

/// The commit whose `.drift/owners` count for `commit`, by its hash
/// or as a revision git reads.
///
/// For a commit made on the commit before it, that is its first
/// parent, and `since` is not needed (None, with `alone`). A branch
/// can move over several commits at once (a pull, a rebase, `git
/// update-ref`), and then only where it lands is asked about: taking
/// that commit's parent's word would let the first of two commits put
/// in a key of its maker's own and the second seal with it. So for a
/// commit that came since `since` (None: with nothing before it), the
/// owners that count are those `since` listed, moved on by each commit
/// on the way (by first parents) that changed `.drift/owners` and was
/// itself sealed by the owners that counted then.
#[must_use]
pub fn anchor_of(
    folder: &Path,
    sub: &Path,
    since: Option<&str>,
    alone: bool,
    commit: &str,
    pin: Option<&Path>,
) -> String {
    let parent = format!("{commit}^");
    // Pinned owners count whatever any commit lists.
    if alone || !matches!(pinned(pin), Ok(None)) {
        return parent;
    }
    let Some(history) = History::discover(folder) else {
        return parent;
    };
    let Some(tip) = history.commit(commit) else {
        return parent;
    };
    let start = since
        .and_then(|since| history.commit(since))
        .map(|since| history.common(&since, &tip).unwrap_or(since));
    if start.as_deref() == Some(tip.as_str()) {
        return parent;
    }
    let range = match &start {
        Some(start) => format!("{start}..{tip}"),
        None => tip.clone(),
    };
    // A revision that names no commit: nothing before lists owners.
    let mut anchor = start.unwrap_or_else(|| NO_COMMIT.to_string());
    let changed = history
        .said(&[
            "log",
            "--first-parent",
            "--reverse",
            "--format=%H",
            &range,
            "--",
            &in_repo(sub, OWNERS),
        ])
        .unwrap_or_default();
    for changing in changed.lines().filter(|changing| *changing != tip) {
        let sealed = held(&Ask {
            folder,
            sub,
            tree: Tree::Commit(changing),
            anchor: Some(&anchor),
            tip: Some(changing),
            pin: None,
            hold: true,
        });
        if sealed.is_ok_and(|said| said.state == State::Sealed) {
            anchor = changing.to_string();
        }
    }
    anchor
}

/// What is handed to git for "no commit before": the hash of nothing.
const NO_COMMIT: &str = "0000000000000000000000000000000000000000";

/// How the seal of the tree asked about stands: what `drift check`
/// says of it, and what a hook asks before it lets a commit by.
///
/// # Errors
///
/// When a file, the pin, or the history cannot be read, or the folder
/// has owners and `ssh-keygen` cannot be run: exit 2.
pub fn held(ask: &Ask<'_>) -> Result<Said, String> {
    let history = History::discover(ask.folder);
    let files = match ask.tree {
        Tree::Folder(root) => Files::in_folder(root)?,
        Tree::Commit(commit) => {
            let history = history
                .as_ref()
                .ok_or("a commit's seal needs its repository, and git")?;
            let commit = history
                .commit(commit)
                .ok_or_else(|| format!("{commit} is not a commit git knows here"))?;
            Files::at_commit(history, &commit, ask.sub)?
        }
    };
    let ground = ground(history.as_ref(), ask.sub, ask.anchor, ask.tip, ask.pin)?;
    let plan = crate::authority::plan(history.as_ref(), ask.sub, &ground, &files, None)?;
    let trust = plan.as_ref().map(|p| Trust::Base(p.allowed.clone()));
    let mut verdict = judge(
        &files,
        trust.as_ref().unwrap_or(&ground.trust),
        ground.before.as_deref(),
    )?;
    if let Some(plan) = plan
        && verdict.state == State::Sealed
        && !plan.unchanged
    {
        let primary = Seal::parse(&String::from_utf8_lossy(
            files.seal.as_deref().unwrap_or_default(),
        ))?;
        let counted =
            crate::authority::approvals(&files).and_then(|rows| plan.verify(&primary, &rows));
        let refusal = match counted {
            Err(why) => Some(why),
            Ok(count) if count < plan.required => Some(format!(
                "this policy requires {} distinct approvals, found {count}",
                plan.required
            )),
            _ if plan.separate
                && let (Some(history), Some(base)) = (&history, &ground.base)
                && history.mixed(ask, base)? =>
            {
                Some("policy and implementation changes require separate commits".to_string())
            }
            _ => None,
        };
        if let Some(why) = refusal {
            verdict.state = State::NotOwner;
            verdict.why = why;
        }
    }
    let mut said = Said {
        state: verdict.state,
        signer: verdict.signer,
        at: verdict.at,
        serial: verdict.serial,
        why: verdict.why,
        stale: verdict.stale,
        pinned: matches!(ground.trust, Trust::Pinned(_)),
        first_use: matches!(ground.trust, Trust::FirstUse) && verdict.state != State::None,
        // Only an owner's word pins: a seal that does not stand says
        // nothing of which drift checks.
        pin: verdict.pin.filter(|_| verdict.state == State::Sealed),
        ..Said::default()
    };
    if !matches!(said.state, State::Sealed | State::None) {
        let last = last_sealed(history.as_ref(), ask.sub, &ground)?;
        said.changes = changes_since(last.as_ref().map(|(files, _, _)| files), &files);
        said.last = last.map(|(_, who, at)| (who, at));
        said.blocks = ask.hold;
    }
    Ok(said)
}

impl Said {
    /// Whether the folder's assertions are sealed at all (it has
    /// owners, or owners are pinned for it).
    #[must_use]
    pub fn adopted(&self) -> bool {
        self.state != State::None
    }

    /// The line said of a folder whose assertions are not sealed.
    pub const NOT_ADOPTED: &'static str = "the assertions here are not sealed: whoever can change .drift/flow.toml or .drift/accepted.toml can open the gate. To start: drift gate seal --init";

    /// Why a folder whose assertions are not sealed at all is refused
    /// where a seal is required (`--require-seal`).
    pub const REQUIRED: &'static str = "the assertions here are not sealed, and this check requires a seal (--require-seal): whoever can change .drift/flow.toml or .drift/accepted.toml could open the gate. An owner starts one with: drift gate seal --init";

    /// What a text report says of the seal: a line when it stands, and
    /// when it does not, why, what changed in words, and how to seal.
    /// Nothing for a folder whose assertions are not sealed.
    #[must_use]
    pub fn text(&self) -> String {
        match self.state {
            State::None if self.blocks => format!("drift check: {}.\n\n", self.why),
            State::None => String::new(),
            State::Sealed => {
                let mut line = format!(
                    "The assertions are sealed by {} ({}).",
                    self.signer.as_deref().unwrap_or("an owner"),
                    self.at.as_deref().unwrap_or("no time said")
                );
                if self.first_use {
                    line.push_str(
                        " The owners were first set here: no commit before lists any, so this \
                         tree's own .drift/owners is trusted.",
                    );
                }
                if self.pinned {
                    line.push_str(" The owners that count are the pinned ones.");
                }
                line.push('\n');
                line
            }
            State::Unsealed | State::Stale | State::NotOwner => {
                let mut text = format!(
                    "drift check: {}the assertions are not sealed by an owner: {}.\n",
                    if self.blocks { "" } else { "warning: " },
                    self.why
                );
                if self.first_use {
                    text.push_str(
                        "The owners were first set here: no commit before lists any, so this \
                         tree's own .drift/owners is the one that counts.\n",
                    );
                }
                match &self.last {
                    Some((who, at)) => text.push_str(&format!(
                        "What changed since the last seal by an owner ({who}, {at}):\n"
                    )),
                    None => text.push_str(
                        "No seal by an owner is in the history before this, so all of it is new:\n",
                    ),
                }
                if self.changes.is_empty() {
                    text.push_str("  - nothing in the three files: only the seal itself\n");
                }
                for change in &self.changes {
                    text.push_str(&format!("  - {}\n", change.line()));
                }
                let weaker = self
                    .changes
                    .iter()
                    .filter(|change| change.effect == Effect::Weaker)
                    .count();
                if weaker > 0 {
                    text.push_str(&format!(
                        "{weaker} of these make the gate hold less (weaker).\n"
                    ));
                }
                text.push_str(&format!(
                    "A change to {FLOW}, {ACCEPTED}, or {OWNERS} counts only once an owner has \
                     sealed it. To seal it, an owner reads the change and runs: {HOW}\n"
                ));
                if !self.blocks {
                    text.push_str(
                        "This does not block a check of the working tree (it does with \
                         --strict); it blocks a commit.\n",
                    );
                }
                text.push('\n');
                text
            }
        }
    }

    /// The seal as JSON writes it (docs/gate.md).
    #[must_use]
    pub fn json(&self) -> Value {
        json!({
            "state": self.state.word(),
            "signer": self.signer,
            "at": self.at,
            "serial": self.serial,
            "blocks": self.blocks,
            "why": if self.why.is_empty() { Value::Null } else { json!(self.why) },
            "files": self.stale,
            "changes": self.changes,
            "since": self.last.as_ref().map(|(who, at)| json!({"signer": who, "at": at})),
            "first_use": self.first_use,
            "pinned": self.pinned,
            "pin": self.pin.as_ref().map(|pin| json!({"drift": pin.drift, "packs": pin.packs})),
            "how": if self.adopted() { HOW } else { "drift gate seal --init" },
        })
    }
}

pub use crate::accepted::{now, rfc3339};

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> Files {
        Files {
            flow: Some(b"[[require]]\nname = \"a\"\nfrom = \"x\"\nto = \"y\"\n".to_vec()),
            accepted: None,
            owners: Some(b"ada ssh-ed25519 AAAA\n".to_vec()),
            seal: None,
            lock: None,
        }
    }

    #[test]
    fn a_lock_where_there_is_one_is_sealed_and_signed_with_the_rest() {
        let mut with = files();
        with.lock = Some(b"version = 1\n".to_vec());
        let mut seal = Seal::over(&with, 4, "ada@example.com", "2026-12-09T10:00:00Z");
        seal.signature = "sig".into();
        let lock = hash(Some(b"version = 1\n"));
        assert_eq!(seal.lock.as_deref(), Some(lock.as_str()));
        let written = seal.written();
        assert!(
            written.contains(&format!(
                "owners = \"{}\"\nlock = \"{lock}\"\nsigner",
                seal.owners
            )),
            "{written}"
        );
        assert_eq!(Seal::parse(&written).unwrap(), seal);
        assert_eq!(
            seal.message(),
            format!(
                "drift-seal 1\nserial 4\nflow {}\naccepted {}\nowners {}\nlock {lock}\n\
                 signer ada@example.com\nat 2026-12-09T10:00:00Z\n",
                seal.flow, seal.accepted, seal.owners
            )
        );
        assert!(seal.changed(&with).is_empty());
        // A lock edited, or taken away, is not as sealed.
        let mut edited = with.clone();
        edited.lock = Some(b"version = 1\n# no effects\n".to_vec());
        assert_eq!(seal.changed(&edited), [LOCK]);
        assert_eq!(seal.changed(&files()), [LOCK]);
        let wrong = written.replacen("lock = \"sha256:", "lock = \"md5:", 1);
        assert!(Seal::parse(&wrong).unwrap_err().contains("lock"));
    }

    #[test]
    fn a_pin_is_written_signed_and_read_back_under_its_own_version() {
        let digest = "ab".repeat(32);
        let pin = Pin::of("0.1.67", &digest);
        assert_eq!(pin.packs, format!("sha256:{digest}"));
        let mut seal = Seal::over(&files(), 3, "ada@example.com", "2026-12-09T10:00:00Z")
            .pinned(Some(pin.clone()));
        seal.signature = "sig".into();
        let written = seal.written();
        assert!(written.contains("\nversion = 2\n"), "{written}");
        assert!(
            written.contains(&format!(
                "owners = \"{}\"\ndrift = \"0.1.67\"\npacks = \"sha256:{digest}\"\nsigner",
                seal.owners
            )),
            "{written}"
        );
        assert_eq!(Seal::parse(&written).unwrap(), seal);
        // The pin is in what is signed, under the version that says so.
        assert_eq!(
            seal.message(),
            format!(
                "drift-seal 2\nserial 3\nflow {}\naccepted {}\nowners {}\n\
                 drift 0.1.67\npacks sha256:{digest}\n\
                 signer ada@example.com\nat 2026-12-09T10:00:00Z\n",
                seal.flow, seal.accepted, seal.owners
            )
        );
        // After the lock, where there is one.
        let mut with = files();
        with.lock = Some(b"version = 1\n".to_vec());
        let locked = Seal::over(&with, 3, "ada", "2026-12-09T10:00:00Z").pinned(Some(pin));
        assert!(
            locked.message().contains(&format!(
                "\nlock {}\ndrift 0.1.67\n",
                hash(Some(b"version = 1\n"))
            )),
            "{}",
            locked.message()
        );
        // A seal of the pinned form that leaves the pin out, or says
        // one that is no digest, is not read.
        let cut = written.replacen("drift = \"0.1.67\"\n", "", 1);
        assert!(Seal::parse(&cut).unwrap_err().contains("drift"));
        let wrong = written.replacen("packs = \"sha256:", "packs = \"md5:", 1);
        assert!(Seal::parse(&wrong).unwrap_err().contains("packs"));
        // And a form this drift does not know says which it does.
        let later = written.replacen("version = 2", "version = 3", 1);
        assert_eq!(
            Seal::parse(&later).unwrap_err(),
            "it is of version 3, and this drift reads versions 1 and 2"
        );
    }

    #[test]
    fn a_seal_with_no_pin_is_written_and_signed_as_before_the_pin() {
        let mut seal = Seal::over(&files(), 2, "ada@example.com", "2026-12-09T10:00:00Z");
        seal.signature = "sig".into();
        assert_eq!(seal.pin, None);
        let written = seal.written();
        assert!(written.contains("\nversion = 1\n"), "{written}");
        assert!(!written.contains("drift = "), "{written}");
        assert!(!written.contains("packs = "), "{written}");
        assert!(seal.message().starts_with("drift-seal 1\nserial 2\n"));
        // What a seal of the form before says of a drift is not a pin:
        // nobody signed it.
        let with = written.replacen(
            "signer = ",
            &format!(
                "drift = \"0.1.67\"\npacks = \"sha256:{}\"\nsigner = ",
                "ab".repeat(32)
            ),
            1,
        );
        let read = Seal::parse(&with).unwrap();
        assert_eq!(read.pin, None);
        assert_eq!(read.message(), seal.message());
    }

    #[test]
    fn only_other_packs_refuse_and_the_refusal_says_both_drifts_and_what_to_do() {
        let (sealed, other) = ("ab".repeat(32), "cd".repeat(32));
        let pin = Pin::of("0.1.67", &sealed);
        // The same packs: checked, whatever the version of the drift.
        assert_eq!(pin.refusal("0.1.67", Some(&sealed), "/packs"), None);
        assert_eq!(pin.refusal("0.1.99", Some(&sealed), "/packs"), None);
        // Other packs: not checked, the same version or not.
        for version in ["0.1.67", "0.1.99"] {
            let why = pin.refusal(version, Some(&other), "/opt/packs").unwrap();
            for word in [
                "sealed with drift 0.1.67".to_string(),
                format!("sha256:{sealed}"),
                format!("this is drift {version}"),
                format!("sha256:{other}"),
                "/opt/packs".to_string(),
                "nothing was checked".to_string(),
                "install drift 0.1.67".to_string(),
                "releases/tag/v0.1.67".to_string(),
                "drift gate seal --pin".to_string(),
            ] {
                assert!(why.contains(&word), "no {word:?} in {why}");
            }
        }
        // Packs that cannot be read are not the ones sealed with.
        assert!(pin.refusal("0.1.67", None, "/gone").is_some());
    }

    #[test]
    fn a_seal_from_before_locks_were_sealed_stands_while_there_is_no_lock() {
        // As a drift before the lock was sealed wrote it: no lock line.
        let mut old = Seal::over(&files(), 2, "ada@example.com", "2026-12-09T10:00:00Z");
        old.signature = "sig".into();
        let written = old.written();
        assert!(!written.contains("lock"), "{written}");
        let read = Seal::parse(&written).unwrap();
        assert_eq!(read.lock, None);
        assert_eq!(
            read.message(),
            format!(
                "drift-seal 1\nserial 2\nflow {}\naccepted {}\nowners {}\n\
                 signer ada@example.com\nat 2026-12-09T10:00:00Z\n",
                read.flow, read.accepted, read.owners
            )
        );
        assert!(read.changed(&files()).is_empty());
        // A lock it never saw is a change to seal.
        let mut with = files();
        with.lock = Some(b"version = 1\n".to_vec());
        assert_eq!(read.changed(&with), [LOCK]);
    }

    #[test]
    fn a_file_not_there_is_the_hash_of_nothing_and_line_ends_do_not_count() {
        assert_eq!(
            hash(None),
            "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(hash(None), hash(Some(b"")));
        assert_eq!(hash(Some(b"a\r\nb\r\n")), hash(Some(b"a\nb\n")));
        assert_ne!(hash(Some(b"a\rb")), hash(Some(b"ab")));
        assert_ne!(hash(Some(b"a\n")), hash(Some(b"a")));
    }

    #[test]
    fn a_seal_is_written_and_read_back_the_same() {
        let mut seal = Seal::over(&files(), 3, "ada@example.com", "2026-12-09T10:00:00Z");
        seal.signature =
            "-----BEGIN SSH SIGNATURE-----\nU1NIU0lH\nAAAA\n-----END SSH SIGNATURE-----".into();
        let written = seal.written();
        assert_eq!(Seal::parse(&written).unwrap(), seal);
        assert!(written.contains("version = 1\nserial = 3\n"), "{written}");
        assert!(seal.changed(&files()).is_empty());
        let mut other = files();
        other.accepted = Some(b"[[accepted]]\nfingerprint = \"abc\"\n".to_vec());
        other.owners = None;
        assert_eq!(seal.changed(&other), [ACCEPTED, OWNERS]);
    }

    #[test]
    fn what_is_signed_is_every_word_but_the_signature() {
        let seal = Seal::over(&files(), 7, "ada@example.com", "2026-12-09T10:00:00Z");
        let message = seal.message();
        assert_eq!(
            message,
            format!(
                "drift-seal 1\nserial 7\nflow {}\naccepted {}\nowners {}\n\
                 signer ada@example.com\nat 2026-12-09T10:00:00Z\n",
                seal.flow, seal.accepted, seal.owners
            )
        );
    }

    #[test]
    fn a_seal_that_cannot_be_read_says_why() {
        let mut seal = Seal::over(&files(), 1, "ada", "2026-12-09T10:00:00Z");
        seal.signature = "sig".into();
        let written = seal.written();
        for (from, to, why) in [
            // Version 2 is the pinned form now: the first this drift
            // does not read is 3.
            ("version = 1", "version = 3", "version 3"),
            ("serial = 1", "serial = \"x\"", "serial"),
            ("flow = \"sha256:", "flow = \"md5:", "flow"),
            ("signer = \"ada\"", "signer = \"a\\nb\"", "signer"),
            ("sig\n", "\n", "signature"),
        ] {
            let wrong = written.replacen(from, to, 1);
            assert_ne!(wrong, written, "{from}");
            let said = Seal::parse(&wrong).unwrap_err();
            assert!(said.contains(why), "{from}: {said}");
        }
        assert!(Seal::parse("not toml [").is_err());
    }

    #[test]
    fn a_folder_with_no_owners_is_not_sealed_and_one_with_no_seal_is_unsealed() {
        let mut bare = files();
        bare.owners = None;
        assert_eq!(
            judge(&bare, &Trust::FirstUse, None).unwrap().state,
            State::None
        );
        let unsealed = judge(&files(), &Trust::FirstUse, None).unwrap();
        assert_eq!(unsealed.state, State::Unsealed);
        assert!(unsealed.why.contains("no .drift/seal"));
        // Owners at the commit before hold a tree that dropped its own.
        let held = judge(
            &bare,
            &Trust::Base(b"ada ssh-ed25519 AAAA\n".to_vec()),
            None,
        )
        .unwrap();
        assert_eq!(held.state, State::Unsealed);
        let mut garbled = files();
        garbled.seal = Some(b"version = 1\n".to_vec());
        let said = judge(&garbled, &Trust::FirstUse, None).unwrap();
        assert_eq!(said.state, State::Unsealed);
        assert!(said.why.contains("cannot be read"), "{}", said.why);
    }

    #[test]
    fn a_checkout_that_ends_lines_with_crlf_has_the_same_files() {
        // Git for Windows writes a checkout's lines with CRLF unless told
        // not to, and a seal is over the text, not over that.
        let scratch = Private::new().unwrap();
        let written = |name: &str, end: &str| {
            let root = scratch.root().join(name);
            fs::create_dir_all(root.join(".drift")).unwrap();
            for file in [FLOW, ACCEPTED, OWNERS, SEAL, LOCK] {
                fs::write(root.join(file), format!("# {file}{end}a = 1{end}")).unwrap();
            }
            Files::in_folder(&root).unwrap()
        };
        let (lf, crlf) = (written("lf", "\n"), written("crlf", "\r\n"));
        assert_eq!(crlf, lf);
        // A CR that ends no line is a change like any other.
        assert_ne!(written("cr", "\r"), lf);
    }

    #[test]
    fn a_time_is_written_as_rfc_3339() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339(1_796_810_400), "2026-12-09T10:00:00Z");
        assert_eq!(rfc3339(4_107_542_399), "2100-02-28T23:59:59Z");
        assert_eq!(rfc3339(4_107_542_400), "2100-03-01T00:00:00Z");
    }
}
