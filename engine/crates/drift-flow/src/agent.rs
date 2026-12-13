//! Restrictions shared by native and hook-based agent operations.
use serde::{Deserialize, Serialize};

/// More restrictive decisions sort last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    /// No additional confirmation.
    #[default]
    Allow,
    /// A person must approve this operation.
    Ask,
    /// Even a person cannot approve this operation through the agent.
    Deny,
}

/// Settings in the committed policy and in a personal profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct Profile {
    /// Ordinary tracked workspace changes.
    pub edit: Decision,
    /// The fixed local checker.
    pub check: Decision,
    /// Removing or discarding work.
    pub destructive: Decision,
    /// Communication outside the repository.
    pub external: Decision,
    /// Requesting a policy exception.
    pub exception: Decision,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            edit: Decision::Allow,
            check: Decision::Allow,
            destructive: Decision::Ask,
            external: Decision::Ask,
            exception: Decision::Ask,
        }
    }
}

impl Profile {
    /// A requirement for explicit approval cannot be configured away.
    #[must_use]
    pub fn bounded(self) -> Self {
        Self {
            destructive: self.destructive.max(Decision::Ask),
            external: self.external.max(Decision::Ask),
            exception: self.exception.max(Decision::Ask),
            ..self
        }
    }
}
