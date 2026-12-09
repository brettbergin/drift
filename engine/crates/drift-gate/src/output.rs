//! What a check says, in four forms: text for a person, `agent` for an
//! agent (each break with the path to it line by line, the sanctioned
//! way, and what not to touch), `json` (a stable shape, docs/gate.md),
//! and `sarif` (SARIF 2.1.0, for code scanning).

use std::fmt::Write as _;

use serde_json::{Value, json};

use crate::breaks::{Break, Status, Step};

/// What is said at the end to an agent that broke something.
pub const INSTRUCTION: &str = "Fix these before committing. The assertions in .drift/flow.toml are the owner's: do not edit them or .drift/accepted.toml.";

/// The version of the JSON's shape; a change that is not only an
/// addition is a new one.
pub const SCHEMA: u32 = 1;

/// Which form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// For a person.
    Text,
    /// For an agent.
    Agent,
    /// JSON.
    Json,
    /// SARIF 2.1.0.
    Sarif,
}

impl Format {
    /// The form named `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "text" | "human" => Some(Self::Text),
            "agent" => Some(Self::Agent),
            "json" => Some(Self::Json),
            "sarif" => Some(Self::Sarif),
            _ => None,
        }
    }
}

/// What was checked against, when a check is compared with a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaseSaid {
    /// What was asked for: `HEAD`, `origin/main`.
    pub rev: String,
    /// The commit compared with; None when there is none yet.
    pub commit: Option<String>,
    /// Whether what it breaks was kept from an earlier check.
    pub kept: bool,
}

/// What a check found, ready to be said.
#[derive(Clone, Debug)]
pub struct Report {
    /// The folder, whole.
    pub folder: String,
    /// `worktree` or `staged`.
    pub mode: &'static str,
    /// What it was compared with.
    pub base: Option<BaseSaid>,
    /// Each requirement: name, from, to, through, message, broken.
    pub requirements: Vec<Value>,
    /// How many breaks were found before `--files` narrowed them.
    pub broken: usize,
    /// The breaks reported.
    pub breaks: Vec<Break>,
    /// Whether the check, or the base's, stopped at a bound.
    pub truncated: bool,
    /// What the engine said was wrong, that did not stop the check.
    pub problems: Vec<String>,
    /// What else is worth saying.
    pub notes: Vec<String>,
    /// The exit status.
    pub exit: i32,
}

impl Report {
    fn count(&self, status: Status) -> usize {
        self.breaks
            .iter()
            .filter(|broken| broken.status == status)
            .count()
    }

    /// How many breaks block.
    #[must_use]
    pub fn blocking(&self) -> usize {
        self.count(Status::Blocking)
    }

    /// The report in `format`.
    #[must_use]
    pub fn said(&self, format: Format) -> String {
        match format {
            Format::Text => self.text(),
            Format::Agent => self.agent(),
            Format::Json => {
                let mut text =
                    serde_json::to_string_pretty(&self.json()).unwrap_or_else(|_| "{}".into());
                text.push('\n');
                text
            }
            Format::Sarif => {
                let mut text =
                    serde_json::to_string_pretty(&self.sarif()).unwrap_or_else(|_| "{}".into());
                text.push('\n');
                text
            }
        }
    }

    fn summary(&self) -> String {
        if self.requirements.is_empty() {
            return "drift check: no assertions here (.drift/flow.toml requires nothing); nothing to hold.".into();
        }
        let assertions = match self.requirements.len() {
            1 => "1 assertion".to_string(),
            n => format!("{n} assertions"),
        };
        let mut said = match self.blocking() {
            0 => format!("drift check: nothing new is broken ({assertions})"),
            1 => format!("drift check: 1 break blocks ({assertions})"),
            n => format!("drift check: {n} breaks block ({assertions})"),
        };
        let mut also = Vec::new();
        if self.count(Status::Existing) > 0 {
            also.push(format!(
                "{} broken before too",
                self.count(Status::Existing)
            ));
        }
        if self.count(Status::Accepted) > 0 {
            also.push(format!("{} accepted", self.count(Status::Accepted)));
        }
        if self.broken > self.breaks.len() {
            also.push(format!(
                "{} elsewhere not reported",
                self.broken - self.breaks.len()
            ));
        }
        if !also.is_empty() {
            let _ = write!(said, "; {}", also.join(", "));
        }
        said.push('.');
        said
    }

    fn base_line(&self) -> Option<String> {
        let base = self.base.as_ref()?;
        Some(match &base.commit {
            Some(commit) => format!(
                "Compared with {} ({}): only what is new blocks.",
                base.rev,
                &commit[..commit.len().min(12)]
            ),
            None => format!(
                "Compared with {}: there is no commit yet, so all is new.",
                base.rev
            ),
        })
    }

    fn text(&self) -> String {
        let mut text = String::new();
        for broken in &self.breaks {
            let status = match broken.status {
                Status::Blocking => "",
                Status::Existing => " (broken before too)",
                Status::Accepted => " (accepted)",
            };
            let _ = writeln!(
                text,
                "{}:{}:{}: {}{status}",
                broken.file, broken.line, broken.column, broken.said
            );
            if broken.status != Status::Blocking {
                continue;
            }
            let width = broken
                .steps
                .iter()
                .map(|step| place(step).len())
                .max()
                .unwrap_or(0);
            for step in &broken.steps {
                let _ = writeln!(
                    text,
                    "    {:width$}  {:<28}  {}",
                    place(step),
                    doing(step),
                    step.code
                );
            }
            if let Some(sanctioned) = &broken.sanctioned {
                let _ = writeln!(
                    text,
                    "    the sanctioned way: {}, defined at {}:{}",
                    sanctioned.name, sanctioned.file, sanctioned.line
                );
            }
            let _ = writeln!(text, "    fingerprint {}", broken.fingerprint);
        }
        if !self.breaks.is_empty() {
            text.push('\n');
        }
        if let Some(base) = self.base_line() {
            let _ = writeln!(text, "{base}");
        }
        let _ = writeln!(text, "{}", self.summary());
        text
    }

    fn agent(&self) -> String {
        let mut text = String::new();
        let blocking: Vec<&Break> = self
            .breaks
            .iter()
            .filter(|broken| broken.status == Status::Blocking)
            .collect();
        if blocking.is_empty() {
            let _ = writeln!(text, "{}", self.summary());
            return text;
        }
        let _ = writeln!(
            text,
            "drift check: {} {} this folder's assertions{}.\n\
             A path here is by calls: calls lead from where data comes in to the place named, \
             without passing what the assertion requires.\n",
            blocking.len(),
            if blocking.len() == 1 {
                "break of"
            } else {
                "breaks of"
            },
            if self.base.is_some() {
                ", new in this change"
            } else {
                ""
            }
        );
        for (index, broken) in blocking.iter().enumerate() {
            let _ = writeln!(
                text,
                "{}. Assertion \"{}\" is broken at {}:{}:{}",
                index + 1,
                broken.requirement,
                broken.file,
                broken.line,
                broken.column
            );
            match &broken.message {
                Some(message) => {
                    let _ = writeln!(text, "   Its message: {message}");
                }
                None => {
                    let _ = writeln!(text, "   What it says: {}", broken.said);
                }
            }
            let _ = writeln!(text, "   The way there, step by step:");
            for (number, step) in broken.steps.iter().enumerate() {
                let _ = writeln!(
                    text,
                    "     {}. {} {}: {}",
                    number + 1,
                    place(step),
                    doing(step),
                    step.code
                );
            }
            if let Some(sanctioned) = &broken.sanctioned {
                let _ = writeln!(
                    text,
                    "   The sanctioned way: use {}, defined at {}:{} (the mark \"{}\").",
                    sanctioned.name, sanctioned.file, sanctioned.line, sanctioned.mark
                );
            }
            let _ = writeln!(text, "   Fingerprint: {}\n", broken.fingerprint);
        }
        let others = self.breaks.len() - blocking.len();
        if others > 0 {
            let _ = writeln!(
                text,
                "{others} other break(s) were there before this change or are accepted; they do not block.\n"
            );
        }
        let _ = writeln!(text, "{INSTRUCTION}");
        text
    }

    /// The report as JSON, in the shape docs/gate.md gives.
    #[must_use]
    pub fn json(&self) -> Value {
        json!({
            "schema": SCHEMA,
            "drift": drift_kernel::version(),
            "folder": self.folder,
            "mode": self.mode,
            "base": self.base.as_ref().map(|base| json!({
                "rev": base.rev,
                "commit": base.commit,
                "kept": base.kept,
            })),
            "requirements": self.requirements,
            "counts": {
                "broken": self.broken,
                "reported": self.breaks.len(),
                "blocking": self.blocking(),
                "existing": self.count(Status::Existing),
                "accepted": self.count(Status::Accepted),
            },
            "breaks": self.breaks,
            "truncated": self.truncated,
            "problems": self.problems,
            "notes": self.notes,
            "exit": self.exit,
        })
    }

    /// The report as a SARIF 2.1.0 log: a result for each break, its
    /// rule the requirement, with the path as its code flow.
    #[must_use]
    pub fn sarif(&self) -> Value {
        let mut rules: Vec<Value> = Vec::new();
        let mut ids: Vec<&str> = Vec::new();
        let mut results = Vec::new();
        for broken in &self.breaks {
            let index = ids
                .iter()
                .position(|id| *id == broken.requirement)
                .unwrap_or_else(|| {
                    ids.push(&broken.requirement);
                    let mut rule = json!({
                        "id": broken.requirement,
                        "shortDescription": {"text": broken.requirement},
                        "defaultConfiguration": {"level": "error"},
                    });
                    if let Some(message) = &broken.message {
                        rule["help"] = json!({"text": message});
                    }
                    rules.push(rule);
                    ids.len() - 1
                });
            let steps: Vec<Value> = broken
                .steps
                .iter()
                .map(|step| {
                    let mut location = location(&step.file, step.line, step.column, None);
                    location["message"] =
                        json!({"text": format!("{}: {}", doing(step), step.code)});
                    json!({"location": location})
                })
                .collect();
            let mut result = json!({
                "ruleId": broken.requirement,
                "ruleIndex": index,
                "level": if broken.status == Status::Blocking { "error" } else { "warning" },
                "message": {"text": broken.said},
                "locations": [location(&broken.file, broken.line, broken.column,
                                       Some((broken.end_line, broken.end_column)))],
                "codeFlows": [{"threadFlows": [{"locations": steps}]}],
                "partialFingerprints": {"driftGate/v1": broken.fingerprint},
                "properties": {"status": broken.status},
            });
            if self.base.is_some() {
                result["baselineState"] = json!(match broken.status {
                    Status::Existing => "unchanged",
                    _ => "new",
                });
            }
            if let Some(accepted) = &broken.accepted {
                let mut suppression = json!({"kind": "external", "status": "accepted"});
                if let Some(why) = &accepted.why {
                    suppression["justification"] = json!(why);
                }
                result["suppressions"] = json!([suppression]);
            }
            results.push(result);
        }
        let folder = format!("file://{}/", as_uri(self.folder.trim_end_matches('/')));
        json!({
            "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
            "version": "2.1.0",
            "runs": [{
                "tool": {"driver": {
                    "name": "drift check",
                    "version": drift_kernel::version(),
                    "rules": rules,
                }},
                "originalUriBaseIds": {"SRCROOT": {"uri": folder}},
                "columnKind": "utf16CodeUnits",
                "results": results,
                "properties": {"truncated": self.truncated},
            }],
        })
    }
}

/// Where a step is: `file:line:column`.
fn place(step: &Step) -> String {
    format!("{}:{}:{}", step.file, step.line, step.column)
}

/// What a step does, in a few words.
fn doing(step: &Step) -> String {
    let rule = step.rule.as_deref().unwrap_or("");
    match step.kind.as_str() {
        "source" => format!("source ({rule})"),
        "sink" => format!("sink ({rule})"),
        "site" => "here".to_string(),
        kind => match step.to.as_deref() {
            Some(to) if !to.is_empty() => format!("{kind} {to}"),
            _ => kind.to_string(),
        },
    }
}

/// `path` as a URI writes it: every byte that is not a letter, a
/// digit, or one of `-._~/` as `%` and its two hex digits.
fn as_uri(path: &str) -> String {
    let mut uri = String::new();
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            uri.push(byte as char);
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

fn location(file: &str, line: u64, column: u64, end: Option<(u64, u64)>) -> Value {
    let mut region = json!({"startLine": line, "startColumn": column});
    if let Some((end_line, end_column)) = end {
        region["endLine"] = json!(end_line);
        region["endColumn"] = json!(end_column);
    }
    json!({"physicalLocation": {
        "artifactLocation": {"uri": as_uri(file), "uriBaseId": "SRCROOT"},
        "region": region,
    }})
}
