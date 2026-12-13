//! The header across the top of a window: how the gate stands for the
//! working tree (a light), the folders and the branch, and the title
//! that opens the palette. What it says is worked out here; the window
//! draws it. The gate is asked through `drift-check`, as the Flow
//! Console asks it: `drift check FOLDER --base HEAD --format json`, the
//! same check a commit hook makes, of the working tree. Only its JSON is
//! read (docs/gate.md, JSON), never its text. The Mac says the same
//! (`Sources/DriftCore/WindowHeader.swift`), held by the same tests.

use serde_json::Value;

use crate::git::Head;

/// One thing a commit would be refused for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reason {
    /// The gate's own line for it.
    pub said: String,
    /// From the folder checked; None where it is no file's.
    pub file: Option<String>,
    /// From 1, as the gate counts.
    pub line: Option<u64>,
    /// From 1, in UTF-16 units, as the gate counts.
    pub column: Option<u64>,
}

impl Reason {
    /// `app/x.py:5`, the file alone, or nothing.
    #[must_use]
    pub fn place(&self) -> Option<String> {
        let file = self.file.as_ref()?;
        Some(match self.line {
            Some(line) => format!("{file}:{line}"),
            None => file.clone(),
        })
    }
}

/// How the gate stands for the working tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gate {
    /// Not asked: no folder in a repository, or no gate to ask.
    Unknown,
    /// Being asked.
    Checking,
    /// The folder asserts nothing.
    NothingAsserted,
    /// Nothing new is broken.
    Passes,
    /// A commit of it would be refused, for these.
    Refused(Vec<Reason>),
    /// The check could not be made, and why.
    CannotCheck(String),
}

/// The light's color, by what it means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// It passes.
    Good,
    /// A commit would be refused.
    Bad,
    /// It could not be checked.
    Warn,
    /// Nothing to say yet, or nothing held.
    Quiet,
}

impl Tone {
    /// The CSS class the window draws it with.
    #[must_use]
    pub fn class(self) -> &'static str {
        match self {
            Self::Good => "drift-gate-good",
            Self::Bad => "drift-gate-bad",
            Self::Warn => "drift-gate-warn",
            Self::Quiet => "drift-gate-quiet",
        }
    }
}

/// What the light shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Light {
    /// Its color, by what it means.
    pub tone: Tone,
    /// The few words beside it.
    pub label: String,
    /// What it means, said in full.
    pub tip: String,
}

fn light(tone: Tone, label: &str, tip: &str) -> Light {
    Light {
        tone,
        label: label.to_owned(),
        tip: tip.to_owned(),
    }
}

impl Gate {
    /// What the light shows for it.
    #[must_use]
    pub fn light(&self) -> Light {
        match self {
            Self::Unknown => light(
                Tone::Quiet,
                "",
                "The commit check needs a folder in a git repository",
            ),
            Self::Checking => light(
                Tone::Quiet,
                "checking",
                "The commit check is checking the working tree",
            ),
            Self::NothingAsserted => light(
                Tone::Quiet,
                "no rules",
                "This folder has no rules, so the commit check has nothing to check (.drift/flow.toml)",
            ),
            Self::Passes => light(
                Tone::Good,
                "passes",
                "Every rule holds: a commit of the working tree would pass the commit check",
            ),
            Self::Refused(reasons) => {
                let tip = if reasons.len() == 1 {
                    "A commit of the working tree would be refused, for 1 thing: click to see it"
                        .to_owned()
                } else {
                    format!(
                        "A commit of the working tree would be refused, for {} things: click to see them",
                        reasons.len()
                    )
                };
                Light {
                    tone: Tone::Bad,
                    label: format!("{} refused", reasons.len()),
                    tip,
                }
            }
            Self::CannotCheck(why) => Light {
                tone: Tone::Warn,
                label: "can't check".to_owned(),
                tip: format!("The commit check could not check this folder: {why}"),
            },
        }
    }

    /// What a commit would be refused for: none unless it would be.
    #[must_use]
    pub fn reasons(&self) -> &[Reason] {
        match self {
            Self::Refused(reasons) => reasons,
            _ => &[],
        }
    }
}

/// What the gate's program is handed to check `folder`.
#[must_use]
pub fn check_arguments(folder: &str) -> Vec<String> {
    ["check", folder, "--base", "HEAD", "--format", "json"]
        .map(str::to_owned)
        .to_vec()
}

/// What it said went wrong: standard error, else what it printed, else
/// its exit; its first line.
fn why(exit: i32, out: &str, err: &str) -> String {
    let said = [err.trim(), out.trim()]
        .into_iter()
        .find(|said| !said.is_empty())
        .map_or_else(|| format!("drift-check stopped with {exit}"), str::to_owned);
    said.lines().next().unwrap_or_default().to_owned()
}

/// How the gate stands, from what its check printed and exited with.
#[must_use]
pub fn gate(exit: i32, out: &str, err: &str) -> Gate {
    let report: Option<Value> = serde_json::from_str(out).ok();
    let Some(report) = report.filter(|report| {
        // 3: the check stopped at a bound, where the folder's sealed
        // rules say that refuses a commit.
        (exit == 0 || exit == 1 || exit == 3)
            && report.get("requirements").is_some_and(Value::is_array)
            && report.get("breaks").is_some_and(Value::is_array)
    }) else {
        return Gate::CannotCheck(why(exit, out, err));
    };
    let text = |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
    let mut reasons: Vec<Reason> = report["breaks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|each| each.get("status").and_then(Value::as_str) == Some("blocking"))
        .map(|each| Reason {
            said: text(each, "said").unwrap_or_default(),
            file: text(each, "file"),
            line: each.get("line").and_then(Value::as_u64),
            column: each.get("column").and_then(Value::as_u64),
        })
        .collect();
    // Assertions that are not sealed refuse a commit (docs/gate.md, The
    // seal), though not a check of the working tree.
    if let Some(seal) = report.get("seal").filter(|seal| seal.is_object()) {
        let state = text(seal, "state").unwrap_or_default();
        if state != "sealed" && state != "none" {
            let mut said = "Not signed off".to_owned();
            if let Some(why) = text(seal, "why").filter(|why| !why.is_empty()) {
                said.push_str(&format!(": {why}"));
            }
            if let Some(how) = text(seal, "how").filter(|how| !how.is_empty()) {
                said.push_str(&format!(" ({how})"));
            }
            let file = seal
                .get("files")
                .and_then(Value::as_array)
                .and_then(|files| files.first())
                .and_then(Value::as_str)
                .unwrap_or(".drift/seal")
                .to_owned();
            reasons.push(Reason {
                said,
                file: Some(file),
                line: None,
                column: None,
            });
        }
    }
    // A file the change adds or changes that was not checked, where
    // the folder's sealed rules say that blocks (docs/gate.md, What a
    // check does not read).
    for each in report["left_out"]["blocking"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let rule = text(each, "rule").unwrap_or_default();
        reasons.push(Reason {
            said: format!(
                "Not checked ({rule}): [check] in .drift/flow.toml says a file drift did not read blocks"
            ),
            file: text(each, "file"),
            line: None,
            column: None,
        });
    }
    if exit == 3 {
        reasons.push(Reason {
            said: "The check stopped at a bound before it could say ([look] in .drift/flow.toml), and [check] truncated there says that blocks".to_owned(),
            file: Some(".drift/flow.toml".to_owned()),
            line: None,
            column: None,
        });
    }
    if !reasons.is_empty() {
        return Gate::Refused(reasons);
    }
    if report["requirements"]
        .as_array()
        .is_none_or(|requirements| requirements.is_empty())
    {
        return Gate::NothingAsserted;
    }
    Gate::Passes
}

/// The branch checked out, and how far it is from the one it follows:
/// `main ↑2 ↓1`.
#[must_use]
pub fn branch(head: &Head) -> String {
    let Some(branch) = &head.branch else {
        let commit = head.commit.as_deref().unwrap_or("");
        return format!("at {}", &commit[..commit.len().min(7)]);
    };
    if head.commit.is_none() {
        return format!("{branch}, no commits");
    }
    let mut said = branch.clone();
    if head.ahead > 0 {
        said.push_str(&format!(" \u{2191}{}", head.ahead));
    }
    if head.behind > 0 {
        said.push_str(&format!(" \u{2193}{}", head.behind));
    }
    said
}

/// The folder in front, and how many more the window is on: None for a
/// window on none.
#[must_use]
pub fn folders(names: &[String], front: Option<&str>) -> Option<String> {
    let first = names.first()?;
    let shown = front.unwrap_or(first);
    Some(if names.len() > 1 {
        format!("{shown} +{}", names.len() - 1)
    } else {
        shown.to_owned()
    })
}

#[cfg(test)]
mod tests;
