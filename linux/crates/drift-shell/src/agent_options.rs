//! Workspace Agent choices for the sidebar and the helper's request.
//! The visible labels are never sent as permissions, targets or approvals.

/// Permission token, label and effective scope of each choice.
pub const ACCESS: [(&str, &str, &str); 3] = [
    (
        "read",
        "Read only",
        "Request committed files and explain a plan. No file changes.",
    ),
    (
        "edit",
        "Create & edit",
        "Also propose new files, their folders and exact text replacements.",
    ),
    (
        "manage",
        "Create, edit, move & delete",
        "Also propose moving, renaming or deleting files within scope.",
    ),
];

/// Command token, label and intended purpose.
pub const TARGETS: [(&str, &str, &str); 4] = [
    ("", "No command", ""),
    ("build", "make build", "build the project"),
    ("test", "make test", "run tests"),
    ("lint", "make lint", "check code style and quality"),
];

/// Effective settings and their summary, derived together.
pub struct Selection {
    /// File changes row value.
    pub files: &'static str,
    /// Checks row value.
    pub checks: String,
    /// The decisions that need approval.
    pub approval: &'static str,
    /// Explanation next to the command picker.
    pub command_help: String,
    access: &'static str,
    target: &'static str,
    repair: bool,
}

impl Selection {
    /// Workspace request fields, excluding any inactive choices.
    pub fn settings(&self) -> (&'static str, &'static str, bool) {
        (self.access, self.target, self.repair)
    }
}

/// A picker can briefly have no selection while attaching its model.
/// In that case grant no extra permissions and run no command.
pub fn selection(access_index: usize, target_index: usize, repair: bool) -> Selection {
    let &(access, files, _) = ACCESS.get(access_index).unwrap_or(&ACCESS[0]);
    if access == "read" {
        return Selection {
            files,
            checks: "No changes to check".to_owned(),
            approval: "You review each request before sharing.",
            command_help: String::new(),
            access,
            target: "",
            repair: false,
        };
    }
    let &(target, name, purpose) = TARGETS.get(target_index).unwrap_or(&TARGETS[0]);
    let (checks, approval, command_help) = if target.is_empty() {
        (
            "Drift rules".to_owned(),
            "You approve each send and disk write.",
            "Only Drift checks the proposal. No project command runs.".to_owned(),
        )
    } else {
        (
            format!("Drift + {name}"),
            "You approve each send, command and disk write.",
            format!(
                "Ask to {purpose}. The root Makefile defines what runs. Run executes project code with your permissions in a temporary copy."
            ),
        )
    };
    let failure = if repair {
        "Offer revisions"
    } else {
        "Stop on failure"
    };
    Selection {
        files,
        checks: format!("{checks} · {failure}"),
        approval,
        command_help,
        access,
        target,
        repair,
    }
}

/// Compact Activity line for text-review clients. Keep free-form project
/// data, prompts and command output out of progress messages.
pub fn activity_label(event: &serde_json::Value) -> &'static str {
    let step = event["kind"].as_str().unwrap_or_default();
    let state = event["state"].as_str().unwrap_or_default();
    match (step, state) {
        ("project", _) => "Activity · Scanning project",
        ("read", "running") => "Activity · Reading file",
        ("search", _) => "Activity · Searching project",
        ("model", "streaming") => "Activity · Receiving reply",
        ("model", _) => "Activity · Waiting for model",
        ("rules", "running") => "Activity · Checking Drift rules",
        ("command", "preparing") => "Activity · Preparing command",
        ("command", "running") => "Activity · Running command",
        ("rules" | "command", "passed") => "Activity · Check passed",
        ("rules" | "command", "failed") => "Activity · Check failed",
        _ => "Activity · Preparing request",
    }
}

/// Describe the helper's current approval without changing its action token.
pub fn decision_title(action: &str, v: &serde_json::Value) -> &'static str {
    match action {
        "apply" => "Apply to Disk",
        "restore" => "Restore",
        "retire" => "Keep Recovery Copy",
        "run" => match v["target"].as_str() {
            Some("build") => "Run make build",
            Some("test") => "Run make test",
            Some("lint") => "Run make lint",
            _ => "Run",
        },
        "send" if v["repair_attempt"].as_u64().unwrap_or_default() > 0 => "Send for revision",
        "check" => "Check",
        _ => "Send",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn read_only_suppresses_commands_and_revisions() {
        let read = selection(0, 2, true);
        assert_eq!(read.settings(), ("read", "", false));
        assert_eq!(read.checks, "No changes to check");
        let edit = selection(1, 0, true);
        assert_eq!(edit.settings(), ("edit", "", true));
        assert_eq!(edit.checks, "Drift rules · Offer revisions");
        assert_eq!(selection(1, usize::MAX, true).settings(), edit.settings());
    }

    #[test]
    fn only_known_targets_appear_in_approvals() {
        for (i, name) in ["build", "test", "lint"].iter().enumerate() {
            let edit = selection(2, i + 1, false);
            assert_eq!(edit.settings(), ("manage", *name, false));
            assert_eq!(
                edit.checks,
                format!("Drift + make {name} · Stop on failure")
            );
            let title = decision_title("run", &json!({"target":name}));
            assert_eq!(title, format!("Run make {name}"));
        }
        assert_eq!(decision_title("run", &json!({"target":"other"})), "Run");
        assert_eq!(decision_title("send", &json!({})), "Send");
        assert_eq!(
            decision_title("send", &json!({"repair_attempt":1})),
            "Send for revision"
        );
    }
}
