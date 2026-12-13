//! Updates on Linux (docs/linux.md, L10): how drift was installed, where
//! it asks for a newer release, and what it does about one.
//!
//! A release build says how it was installed in `share/drift/install.json`
//! beside its packs, which the release workflow writes
//! (.github/workflows/linux-release.yml):
//!
//! ```json
//! {"kind": "apt", "feed": "https://brettbergin.github.io/drift/linux.json"}
//! ```
//!
//! and carries the public half of the release key there too
//! (`share/drift/release-key.gpg`). A build without them, which is every
//! build from a checkout, never updates itself.
//!
//! The feed is a manifest (`linux.json`) and its detached OpenPGP
//! signature (`linux.json.sig`), made by the same key that signs the apt
//! repository, and checked with `gpgv` against the key the install
//! carries. It names the newest version and, for each architecture, its
//! tarball and the tarball's SHA-256.
//!
//! - Installed by apt, drift never touches its own files: apt owns them.
//!   It says a newer version is out, and updates through apt (`pkexec`,
//!   so the system asks for the password), or tells you the command.
//! - Installed from the tarball, drift updates itself in place: it
//!   downloads the tarball, checks its hash against the signed manifest,
//!   unpacks it beside the install, checks that the new drift starts and
//!   is the version promised, and only then swaps the two folders.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;
use sha2::{Digest, Sha256};

/// The file that says how a release build was installed.
pub const INSTALL_FILE: &str = "install.json";
/// The public half of the release key, a binary OpenPGP keyring.
pub const KEY_FILE: &str = "release-key.gpg";
/// The tarball's folder: what it unpacks to, and what an install is.
pub const TARBALL_FOLDER: &str = "drift";
/// What a manifest larger than this is not.
const MANIFEST_LIMIT: u64 = 1 << 20;
/// What a tarball larger than this is not.
const ARCHIVE_LIMIT: u64 = 512 << 20;

/// How drift was installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// From the apt repository: apt updates it.
    Apt,
    /// From a release tarball: it updates itself.
    Tarball,
}

/// What a release build knows about updating itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Install {
    /// apt, or the tarball.
    pub kind: Kind,
    /// The manifest's address.
    pub feed: String,
    /// The release key's public half.
    pub keyring: PathBuf,
    /// The folder the install is: `bin/drift` and `share/drift` are in it.
    pub root: PathBuf,
}

#[derive(Deserialize)]
struct InstallFile {
    kind: Kind,
    feed: String,
}

impl Install {
    /// How the drift at `executable` (`ROOT/bin/drift`) was installed, if
    /// it is a release build that says so.
    #[must_use]
    pub fn find(executable: &Path) -> Option<Self> {
        let root = executable.parent()?.parent()?.to_path_buf();
        let share = root.join("share/drift");
        let text = std::fs::read_to_string(share.join(INSTALL_FILE)).ok()?;
        let file: InstallFile = serde_json::from_str(&text).ok()?;
        let keyring = share.join(KEY_FILE);
        if !keyring.is_file() || Address::parse(&file.feed).is_err() {
            return None;
        }
        Some(Self {
            kind: file.kind,
            feed: file.feed,
            keyring,
            root,
        })
    }

    /// Where the manifest's signature is: beside it.
    #[must_use]
    pub fn signature_feed(&self) -> String {
        format!("{}.sig", self.feed)
    }
}

/// An address drift fetches from: `https://`, or a `file://` path (for
/// the update tests, and only when the feed itself is a file).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Address {
    /// `https://...`, as it was written.
    Https(String),
    /// The path of a `file://` address.
    File(PathBuf),
}

impl Address {
    /// What `text` names.
    ///
    /// # Errors
    /// Anything that is not `https://host/...` or `file:///...`.
    pub fn parse(text: &str) -> Result<Self, String> {
        if let Some(rest) = text.strip_prefix("https://") {
            if rest.split('/').next().is_some_and(|host| !host.is_empty()) {
                return Ok(Self::Https(text.to_owned()));
            }
        } else if let Some(path) = text.strip_prefix("file://")
            && path.starts_with('/')
        {
            return Ok(Self::File(PathBuf::from(path)));
        }
        Err(format!("{text} is not an https address"))
    }
}

/// One architecture's tarball.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Archive {
    /// Where it is.
    pub url: String,
    /// Lowercase hex.
    pub sha256: String,
}

/// What the feed says (`linux.json`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    /// The newest version.
    pub version: String,
    /// What is new in it, for a person.
    #[serde(default)]
    pub notes: String,
    /// By `uname -m`: `x86_64`, `aarch64`.
    #[serde(default)]
    pub tarballs: BTreeMap<String, Archive>,
}

impl Manifest {
    /// Reads a manifest.
    ///
    /// # Errors
    /// Not JSON of a manifest, or a version that is not one.
    pub fn parse(text: &str) -> Result<Self, String> {
        let manifest: Self = serde_json::from_str(text)
            .map_err(|error| format!("the manifest is not valid: {error}"))?;
        if Version::parse(&manifest.version).is_none() {
            return Err(format!("{} is not a version", manifest.version));
        }
        Ok(manifest)
    }

    /// This machine's tarball.
    #[must_use]
    pub fn archive(&self, arch: &str) -> Option<&Archive> {
        self.tarballs.get(arch)
    }
}

/// `MAJOR.MINOR.PATCH`, compared as numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u64, u64, u64);

impl Version {
    /// Three ASCII decimal numbers, no leading zeroes, one optional v.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
        let mut next = || {
            let part = parts.next()?;
            if part.is_empty()
                || (part.len() > 1 && part.starts_with('0'))
                || !part.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            part.parse::<u64>().ok()
        };
        let version = Self(next()?, next()?, next()?);
        parts.next().is_none().then_some(version)
    }
}

/// Whether `offered` is newer than `installed`.
#[must_use]
pub fn is_newer(offered: &str, installed: &str) -> bool {
    match (Version::parse(offered), Version::parse(installed)) {
        (Some(offered), Some(installed)) => offered > installed,
        _ => false,
    }
}

/// What asking the feed came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Nothing newer.
    UpToDate,
    /// A newer version, and what its manifest says.
    Available(Manifest),
}

/// Asks the feed, and checks what it says against the release key.
///
/// # Errors
/// The feed could not be reached, or its signature is not the key's.
pub fn check(install: &Install, installed: &str) -> Result<Answer, String> {
    let manifest = fetch(&install.feed, MANIFEST_LIMIT)?;
    let signature = fetch(&install.signature_feed(), MANIFEST_LIMIT)?;
    verify(&install.keyring, &manifest, &signature)?;
    let manifest = Manifest::parse(&String::from_utf8_lossy(&manifest))?;
    Ok(if is_newer(&manifest.version, installed) {
        Answer::Available(manifest)
    } else {
        Answer::UpToDate
    })
}

/// Fetches `address`, at most `limit` bytes.
///
/// # Errors
/// It could not be reached, or it was larger.
pub fn fetch(address: &str, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    match Address::parse(address)? {
        Address::File(path) => {
            std::fs::File::open(&path)
                .map_err(|error| format!("{} could not be read: {error}", path.display()))?
                .take(limit + 1)
                .read_to_end(&mut bytes)
                .map_err(|error| error.to_string())?;
        }
        Address::Https(url) => {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .timeout_global(Some(std::time::Duration::from_secs(300)))
                .build()
                .into();
            let response = agent
                .get(&url)
                .header(
                    "User-Agent",
                    concat!("drift-linux/", env!("CARGO_PKG_VERSION")),
                )
                .call()
                .map_err(|error| match error {
                    ureq::Error::StatusCode(status) => {
                        format!("the update server answered {status}")
                    }
                    other => format!("the update server could not be reached: {other}"),
                })?;
            response
                .into_body()
                .into_reader()
                .take(limit + 1)
                .read_to_end(&mut bytes)
                .map_err(|error| format!("the download stopped: {error}"))?;
        }
    }
    if bytes.len() as u64 > limit {
        return Err(format!("{address} is larger than an update is"));
    }
    Ok(bytes)
}

/// Checks that `signature` is the release key's, of `data`, with gpgv.
///
/// # Errors
/// It is not, or gpgv is not installed.
pub fn verify(keyring: &Path, data: &[u8], signature: &[u8]) -> Result<(), String> {
    let folder = scratch("verify")?;
    let result = (|| {
        let data_file = folder.join("data");
        let signature_file = folder.join("data.sig");
        std::fs::write(&data_file, data).map_err(|error| error.to_string())?;
        std::fs::write(&signature_file, signature).map_err(|error| error.to_string())?;
        let output = Command::new("gpgv")
            .arg("--keyring")
            .arg(std::path::absolute(keyring).map_err(|error| error.to_string())?)
            .arg(&signature_file)
            .arg(&data_file)
            .output()
            .map_err(|error| {
                format!("gpgv, which checks the update's signature, could not be run ({error}); install gpgv")
            })?;
        if output.status.success() {
            Ok(())
        } else {
            Err("the update was refused: its signature is not the release key's".to_owned())
        }
    })();
    let _ = std::fs::remove_dir_all(&folder);
    result
}

/// A fresh folder of drift's own under the system's temporary folder.
fn scratch(what: &str) -> Result<PathBuf, String> {
    let folder = std::env::temp_dir().join(format!(
        "drift-update-{what}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos())
    ));
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    Ok(folder)
}

/// Lowercase hex of the SHA-256 of `bytes`.
#[must_use]
pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// This machine's architecture as the manifest names it (`uname -m`).
#[must_use]
pub fn arch() -> &'static str {
    std::env::consts::ARCH
}

/// Whether the install's folder can be swapped for another: the folder
/// above it is writable.
#[must_use]
pub fn can_replace(root: &Path) -> bool {
    root.parent().is_some_and(|parent| {
        let probe = parent.join(format!(".drift-write-check-{}", std::process::id()));
        let writable = std::fs::create_dir(&probe).is_ok();
        let _ = std::fs::remove_dir(&probe);
        writable
    })
}

/// Downloads `manifest`'s tarball for this machine and puts it in place
/// of the install at `root`, which stays as it was if anything fails.
///
/// # Errors
/// Why the install is unchanged.
pub fn update_tarball(root: &Path, manifest: &Manifest) -> Result<(), String> {
    let archive = manifest.archive(arch()).ok_or_else(|| {
        format!(
            "drift {} has no tarball for this machine ({})",
            manifest.version,
            arch()
        )
    })?;
    let bytes = fetch(&archive.url, ARCHIVE_LIMIT)?;
    if sha256(&bytes) != archive.sha256.to_ascii_lowercase() {
        return Err(
            "the update was refused: the download is not the file that was signed".to_owned(),
        );
    }
    replace(root, &bytes, &manifest.version)
}

/// Puts the tarball `bytes` (of drift `version`) in place of the install
/// at `root`: unpacked beside it, checked to start and to be `version`,
/// then swapped in.
///
/// # Errors
/// Why the install is unchanged.
pub fn replace(root: &Path, bytes: &[u8], version: &str) -> Result<(), String> {
    let parent = root
        .parent()
        .ok_or_else(|| format!("{} has no folder above it", root.display()))?;
    if !can_replace(root) {
        return Err(format!(
            "drift cannot write to {}, where it is installed; download the new version from the releases page instead",
            parent.display()
        ));
    }
    let name = root.file_name().map_or_else(
        || "drift".into(),
        |name| name.to_string_lossy().into_owned(),
    );
    let staging = parent.join(format!(".{name}-update"));
    let previous = parent.join(format!(".{name}-previous"));
    let _ = std::fs::remove_dir_all(&staging);
    let _ = std::fs::remove_dir_all(&previous);
    std::fs::create_dir_all(&staging)
        .map_err(|error| format!("the update could not be unpacked: {error}"))?;
    let outcome = (|| {
        let tarball = staging.join("drift.tar.gz");
        std::fs::write(&tarball, bytes)
            .map_err(|error| format!("the update could not be saved: {error}"))?;
        let status = Command::new("tar")
            .arg("-xzf")
            .arg(&tarball)
            .arg("-C")
            .arg(&staging)
            .arg("--no-same-owner")
            .status()
            .map_err(|error| format!("tar could not be run: {error}"))?;
        let unpacked = staging.join(TARBALL_FOLDER);
        if !status.success() || !unpacked.join("bin/drift").is_file() {
            return Err("the update was refused: the download is not a drift tarball".to_owned());
        }
        let started = Command::new(unpacked.join("bin/drift"))
            .arg("--version")
            .output()
            .map_err(|error| format!("the new version could not start: {error}"))?;
        let said = String::from_utf8_lossy(&started.stdout);
        if !started.status.success() {
            return Err("the new version could not start on this system".to_owned());
        }
        if said.trim() != format!("drift {version}") {
            return Err(format!(
                "the update was refused: it says it is {}, not drift {version}",
                said.trim()
            ));
        }
        std::fs::rename(root, &previous)
            .map_err(|error| format!("the install could not be moved aside: {error}"))?;
        if let Err(error) = std::fs::rename(&unpacked, root) {
            let _ = std::fs::rename(&previous, root);
            return Err(format!(
                "the new version could not be put in place: {error}"
            ));
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&staging);
    let _ = std::fs::remove_dir_all(&previous);
    outcome
}

/// The command that updates an apt install, for a person to type.
pub const APT_COMMAND: &str = "sudo apt update && sudo apt install --only-upgrade drift";

/// What drift runs to update an apt install: the system asks for the
/// password (polkit), then apt reads the lists and upgrades drift alone.
#[must_use]
pub fn apt_update_argv() -> Vec<String> {
    [
        "pkexec",
        "/bin/sh",
        "-c",
        "apt-get update -q && apt-get install -y -q --only-upgrade drift",
    ]
    .map(str::to_owned)
    .to_vec()
}

/// What an update offer says, for the dialog.
#[must_use]
pub fn describe(kind: Kind, manifest: &Manifest, installed: &str) -> (String, String, String) {
    let title = format!("drift {} is available", manifest.version);
    let mut detail = format!("You have {installed}.");
    if kind == Kind::Apt {
        detail.push_str(" drift was installed with apt, which updates it.");
    }
    // The notes go in a box of their own that scrolls, so that long
    // notes never push the dialog's buttons off the screen.
    (title, detail, manifest.notes.trim().to_string())
}

/// When drift last asked the feed by itself, kept so that starting it
/// often does not ask each time: the seconds since 1970.
#[must_use]
pub fn due(last: Option<u64>, now: u64, interval_minutes: i64) -> bool {
    let interval = u64::try_from(interval_minutes.max(1)).unwrap_or(60) * 60;
    last.is_none_or(|last| now < last || now - last >= interval)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_comparison_and_parser_reject_invalid_versions() {
        for bad in [
            "vv1.2.3",
            "1.+2.3",
            "+1.2.3",
            "01.02.03",
            "1.0.00",
            " 2.0.0",
            "2.0.0\n",
            "2..0",
            "1.2.3.4",
            "18446744073709551616.0.0",
        ] {
            assert!(Version::parse(bad).is_none(), "{bad:?}");
            let feed = serde_json::json!({"version":bad,"tarballs":{},"notes":""});
            assert!(Manifest::parse(&feed.to_string()).is_err());
            assert!(!is_newer(bad, "0.1.1"));
            assert!(!is_newer("4.0.0", bad));
        }
        for valid in ["1.2.3", "v1.2.3", "v0.0.0"] {
            assert!(Version::parse(valid).is_some());
        }
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(is_newer("v1.0.0", "0.99.99"));
        assert!(!is_newer("0.1.9", "0.1.10"));
        assert!(!is_newer("0.1.9", "0.1.9"));
        assert!(!is_newer("0.1", "0.0.1"));
        assert!(!is_newer("0.1.9-rc1", "0.0.1"));
    }

    #[test]
    fn only_https_and_files_are_fetched() {
        assert!(Address::parse("https://example.org/linux.json").is_ok());
        assert_eq!(
            Address::parse("file:///tmp/feed/linux.json"),
            Ok(Address::File(PathBuf::from("/tmp/feed/linux.json")))
        );
        assert!(Address::parse("http://example.org/linux.json").is_err());
        assert!(Address::parse("https:///linux.json").is_err());
        assert!(Address::parse("file://relative").is_err());
    }

    #[test]
    fn a_manifest_names_a_tarball_by_architecture() {
        let manifest = Manifest::parse(
            r#"{"version": "0.2.0", "notes": "Better.",
                "tarballs": {"x86_64": {"url": "https://x/a.tar.gz", "sha256": "ab"}}}"#,
        )
        .expect("a manifest");
        assert_eq!(
            manifest.archive("x86_64").map(|a| a.url.as_str()),
            Some("https://x/a.tar.gz")
        );
        assert!(manifest.archive("aarch64").is_none());
        assert!(Manifest::parse(r#"{"version": "soon"}"#).is_err());
    }

    #[test]
    fn a_build_without_its_install_file_does_not_update() {
        let root = scratch("find").expect("a folder");
        std::fs::create_dir_all(root.join("bin")).expect("bin");
        std::fs::create_dir_all(root.join("share/drift")).expect("share");
        let exe = root.join("bin/drift");
        assert_eq!(Install::find(&exe), None);
        std::fs::write(
            root.join("share/drift").join(INSTALL_FILE),
            r#"{"kind": "tarball", "feed": "https://example.org/linux.json"}"#,
        )
        .expect("install file");
        assert_eq!(Install::find(&exe), None, "no key, no updates");
        std::fs::write(root.join("share/drift").join(KEY_FILE), b"key").expect("key");
        let found = Install::find(&exe).expect("an install");
        assert_eq!(found.kind, Kind::Tarball);
        assert_eq!(found.root, root);
        assert_eq!(found.signature_feed(), "https://example.org/linux.json.sig");
        std::fs::remove_dir_all(&root).expect("clean");
    }

    #[test]
    fn hashes_are_lowercase_hex() {
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn a_check_is_due_after_the_interval() {
        assert!(due(None, 1000, 60));
        assert!(!due(Some(1000), 1000 + 59 * 60, 60));
        assert!(due(Some(1000), 1000 + 60 * 60, 60));
        assert!(due(Some(5000), 1000, 60), "a clock set back asks again");
    }

    #[test]
    fn apt_installs_say_so() {
        let manifest =
            Manifest::parse(r#"{"version": "0.2.0", "notes": "Faster."}"#).expect("manifest");
        let (title, detail, notes) = describe(Kind::Apt, &manifest, "0.1.0");
        assert_eq!(title, "drift 0.2.0 is available");
        assert!(detail.contains("apt"));
        assert_eq!(notes, "Faster.");
    }
}
