//! Permissions at a trusted execution boundary. Integrations classify
//! the actual operation. A proposed command cannot classify itself.
use drift_flow::{Project, agent::Profile, policy};
use serde::Serialize;
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{gate, git::Repo, seal, sha256};
pub use drift_flow::agent::Decision;

/// Closed list of operations the host can recognize.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Action {
    /// A workspace edit.
    Edit,
    /// A fixed local Drift check.
    Check,
    /// Data loss.
    Destructive,
    /// External access.
    External,
    /// Ask a person for an exception. Does not accept it.
    Exception,
    /// Includes arbitrary command strings.
    Unknown,
}

impl Action {
    fn decision(self, profile: Profile) -> Decision {
        let p = profile.bounded();
        match self {
            Self::Edit => p.edit,
            Self::Check => p.check,
            Self::Destructive => p.destructive,
            Self::External => p.external,
            Self::Exception => p.exception,
            Self::Unknown => Decision::Deny,
        }
    }
}

/// Inputs captured by the trusted integration, never decoded from an approval.
#[derive(Clone, Copy)]
pub struct Operation<'a> {
    /// What the host will perform.
    pub action: Action,
    /// One canonical repository-relative target.
    pub path: &'a str,
    /// Expected full HEAD commit ID.
    pub revision: &'a str,
    /// Exact proposed payload including any arguments and prior content.
    pub proposed: &'a [u8],
}

/// A decision for an exact operation at one point in time.
pub struct Review {
    decision: Decision,
    binding: String,
}

/// A single-use in-process approval. Never deserialized from a tool.
pub struct Approval(String);

impl Review {
    /// The more restrictive decision between the team and personal profiles.
    #[must_use]
    pub fn decision(&self) -> Decision {
        self.decision
    }

    /// Only the trusted host calls this after the person confirms.
    /// Cancellation drops the review without producing an approval.
    #[must_use]
    pub fn confirm(self) -> Option<Approval> {
        (self.decision == Decision::Ask).then_some(Approval(self.binding))
    }
}

/// The personal profile used by local integrations.
///
/// # Errors
/// Cannot identify an absolute configuration directory.
pub fn personal() -> Result<PathBuf, &'static str> {
    #[cfg(windows)]
    let home = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or("permission profile unavailable")?;
    #[cfg(unix)]
    let home = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .filter(|p| p.is_absolute())
        .ok_or("permission profile unavailable")?;
    Ok(home.join("drift/agent.toml"))
}

fn user(file: &Path) -> Result<Profile, &'static str> {
    const BAD: &str = "permission profile unreadable";
    match fs::symlink_metadata(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Profile::default()),
        Ok(metadata) if metadata.is_file() && metadata.len() <= 65536 => {
            toml::from_str(&fs::read_to_string(file).map_err(|_| BAD)?).map_err(|_| BAD)
        }
        _ => Err(BAD),
    }
}

fn team(repo: &Repo, revision: &str) -> Result<Profile, &'static str> {
    const BAD: &str = "permission policy unavailable";
    if repo.commit_of("HEAD").as_deref() != Ok(revision) {
        return Err("permission revision changed");
    }
    let history = seal::History::discover(repo.root()).ok_or(BAD)?;
    let files = seal::Files::at_commit(&history, revision, Path::new("")).map_err(|_| BAD)?;
    let parent = repo.first_parent(revision);
    if gate::seal_check(repo, revision, parent.as_deref()).is_some() {
        return Err("permission policy untrusted");
    }
    let text = std::str::from_utf8(files.flow.as_deref().unwrap_or_default()).map_err(|_| BAD)?;
    Ok(Project::parse(text).map_err(|_| BAD)?.agent)
}

/// Read both profiles for the selected repository and operation.
///
/// # Errors
/// Invalid scope, policy, profile or a revision other than HEAD.
pub fn review(root: &Path, profile: &Path, op: &Operation<'_>) -> Result<Review, &'static str> {
    if !policy::valid_path(op.path)
        || op.path.chars().any(char::is_control)
        || op
            .path
            .split('/')
            .any(|p| p.eq_ignore_ascii_case(".git") || p.eq_ignore_ascii_case(".drift"))
    {
        return Err("permission scope invalid");
    }
    let repo = Repo::discover(root).ok_or("permission repository unavailable")?;
    let root = repo.root();
    let mut target = root.to_path_buf();
    for part in op.path.split('/') {
        target.push(part);
        match target.symlink_metadata() {
            Ok(info) if !info.is_symlink() => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            _ => return Err("permission scope invalid"),
        }
    }
    let team = team(&repo, op.revision)?;
    let user = user(profile)?;
    let decision = op.action.decision(team).max(op.action.decision(user));
    let scope = root.to_str().ok_or("permission repository unavailable")?;
    let binding = json!([
        scope,
        op.action,
        op.path,
        op.revision,
        sha256::hex(op.proposed),
        team,
        user
    ]);
    Ok(Review {
        decision,
        binding: sha256::hex(binding.to_string().as_bytes()),
    })
}

/// Reload the profiles and revision immediately before the host acts.
/// A prior approval must still match, even if the operation now needs less access.
///
/// # Errors
/// As for review, or when the action was denied or not approved.
pub fn execute<T>(
    root: &Path,
    profile: &Path,
    op: &Operation<'_>,
    approval: Option<Approval>,
    run: impl FnOnce() -> T,
) -> Result<T, &'static str> {
    let current = review(root, profile, op)?;
    match (current.decision, approval) {
        (Decision::Allow, None) => (),
        (Decision::Ask, Some(Approval(token))) if token == current.binding => (),
        _ => return Err("permission denied or approval missing"),
    }
    Ok(run())
}
