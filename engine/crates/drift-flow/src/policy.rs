//! Local, versioned capability rules. Roots and places are always
//! repository-relative. Resolving a rule never needs the target to exist.

use crate::Requirement;
use serde::{Deserialize, Serialize};

/// Who may grant exceptions to a versioned capability rule.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Children must retain the parent restriction.
    Mandatory,
    /// Owners may let children name different implementations.
    Overridable,
    /// Delegates may amend this rule's allowed implementations.
    Delegable,
}

fn one() -> usize {
    1
}

/// Review constraints carried by the signed policy. The trusted base
/// determines which keys can authorize a proposed revision.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Authority {
    /// Default inheritance is mandatory when no authority is specified.
    pub mode: Mode,
    /// Number of distinct signing principals and keys.
    #[serde(default = "one")]
    pub approvals: usize,
    /// Require policy changes to be submitted separately.
    #[serde(default)]
    pub separate: bool,
    /// Exact named Ed25519 public keys, scoped to this rule.
    #[serde(default)]
    pub delegates: Vec<String>,
}

impl Authority {
    pub(crate) fn validate(&self, scope: Option<&Scope>) -> Result<(), String> {
        let Some(scope) = scope else {
            return Err("authority requires a versioned capability rule".into());
        };
        if !(1..=32).contains(&self.approvals) {
            return Err("authority approvals must be between 1 and 32".into());
        }
        if (self.mode == Mode::Delegable) == self.delegates.is_empty()
            || (self.mode == Mode::Delegable && scope.root.is_empty())
        {
            return Err("only delegable module or directory rules name delegates".into());
        }
        let mut names = std::collections::BTreeSet::new();
        let mut keys = std::collections::BTreeSet::new();
        for entry in &self.delegates {
            let words = entry.split_ascii_whitespace().collect::<Vec<_>>();
            let [who, "ssh-ed25519", key] = words.as_slice() else {
                return Err("a delegate needs an identity and an Ed25519 public key".into());
            };
            if entry.chars().any(char::is_control)
                || !who
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"@._+-".contains(&b))
                || !key.starts_with("AAAAC3NzaC1lZDI1NTE5AAAAI")
                || key.len() != 68
                || !key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"+/".contains(&b))
                || !names.insert(*who)
                || !keys.insert(*key)
            {
                return Err("invalid or duplicate delegate".into());
            }
        }
        Ok(())
    }
}

/// Order of authority for a policy carried by the repository.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    /// An organization standard checked into this repository.
    Organization,
    /// The whole repository.
    Repository,
    /// A module and everything under its root.
    Module,
    /// A directory and its descendants.
    Directory,
}

/// An explicit scope on a versioned capability requirement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Scope {
    /// What sets this standard.
    pub layer: Layer,
    /// Empty for the organization and repository.
    pub root: String,
}

/// A canonical relative slash-separated path, valid for a future file.
#[must_use]
pub fn valid_path(path: &str) -> bool {
    !path.contains(['\\', ':', '\0'])
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

impl std::fmt::Display for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.layer {
            Layer::Organization => f.write_str("organization"),
            Layer::Repository => f.write_str("repository"),
            Layer::Module => write!(f, "module {}", self.root),
            Layer::Directory => write!(f, "directory {}", self.root),
        }
    }
}

impl Scope {
    pub(crate) fn read(
        version: Option<u32>,
        layer: Option<Layer>,
        root: Option<String>,
        capability: bool,
    ) -> Result<Option<Self>, String> {
        if version.is_none() || !capability {
            if layer.is_some() || root.is_some() {
                return Err("scope and root need a capability and policy_version = 1".into());
            }
            return Ok(None);
        }
        let layer = layer.unwrap_or(Layer::Repository);
        match (layer, root) {
            (Layer::Organization | Layer::Repository, None) => Ok(Some(Self {
                layer,
                root: String::new(),
            })),
            (Layer::Module | Layer::Directory, Some(root))
                if valid_path(&root)
                    && !root.contains(['*', '?', '[', ']'])
                    && root.trim() == root =>
            {
                Ok(Some(Self { layer, root }))
            }
            _ => Err(
                "only module and directory scopes require a literal repository-relative root"
                    .into(),
            ),
        }
    }

    pub(crate) fn contains(&self, path: &str) -> bool {
        self.root.is_empty()
            || path
                .strip_prefix(&self.root)
                .is_some_and(|rest| rest.starts_with('/'))
    }

    /// Whether a rule at this scope governs a narrower scope.
    #[must_use]
    pub fn governs(&self, other: &Self) -> bool {
        self.order() < other.order() && (self.root == other.root || self.contains(&other.root))
    }

    fn order(&self) -> (Layer, usize) {
        (self.layer, self.root.len())
    }
}

pub(crate) fn validate(rules: &[Requirement]) -> Result<(), String> {
    for child in rules {
        let Some(scope) = &child.scope else { continue };
        for parent in rules {
            if parent.name == child.name || parent.capability != child.capability {
                continue;
            }
            let Some(above) = &parent.scope else { continue };
            if above == scope {
                return Err(format!(
                    "ambiguous policy: {} and {} share a capability and scope",
                    parent.name, child.name
                ));
            }
            if above.root != scope.root && !above.contains(&scope.root) {
                continue;
            }
            if above.order() > scope.order() {
                if above.root != scope.root {
                    return Err(format!(
                        "a module cannot start inside directory policy {}",
                        parent.name
                    ));
                }
                continue;
            }
            // Arbitrary glob inclusion cannot be decided by comparing
            // matches on today's files. Admit only demonstrable subsets.
            let included = |place: &String| {
                parent.only_in.contains(place)
                    || place.split_once("::").is_some_and(|(file, _)| {
                        parent.only_in.iter().any(|allowed| allowed == file)
                    })
            };
            let override_allowed = parent
                .authority
                .as_ref()
                .is_some_and(|a| a.mode == Mode::Overridable);
            if (!override_allowed && !child.only_in.iter().all(included))
                || !parent.frozen.iter().all(|item| child.frozen.contains(item))
                || (parent.no_unrecorded && !child.no_unrecorded)
                || !parent
                    .sealed
                    .iter()
                    .all(|entry| child.sealed.contains(entry))
            {
                return Err(format!(
                    "{} would weaken {} without authorization",
                    child.name, parent.name
                ));
            }
        }
    }
    Ok(())
}

/// Explicit rules for a path in inheritance order. For an unversioned
/// file, all matching rules continue to apply independently.
#[must_use]
pub fn chain<'a>(rules: &'a [Requirement], capability: &str, path: &str) -> Vec<&'a Requirement> {
    let mut matches: Vec<_> = rules
        .iter()
        .filter(|rule| {
            rule.capability.as_deref() == Some(capability)
                && rule.scope.as_ref().is_none_or(|scope| scope.contains(path))
        })
        .collect();
    matches.sort_by_key(|rule| rule.scope.as_ref().map(Scope::order));
    matches
}

/// Whether this particular requirement is effective at a path.
#[must_use]
pub fn applies(rule: &Requirement, rules: &[Requirement], path: &str) -> bool {
    let Some(scope) = &rule.scope else {
        return true;
    };
    scope.contains(path)
        && !rules.iter().any(|other| {
            other.capability == rule.capability
                && other.scope.as_ref().is_some_and(|candidate| {
                    candidate.order() > scope.order() && candidate.contains(path)
                })
        })
}
