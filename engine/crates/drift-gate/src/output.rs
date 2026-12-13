//! What a check says, in three forms: text (each break that blocks
//! with the way to it line by line, the sanctioned way or the places a
//! call may be made, and its fingerprint; the same whoever runs it),
//! `json` (a stable shape, docs/gate.md), and `sarif` (SARIF 2.1.0, for
//! code scanning). Confidence stays separate from enforcement policy.

use std::fmt::Write as _;

use serde_json::{Value, json};

use crate::breaks::{Break, Status, Step};
use crate::seal::State;

/// What is said at the end when something blocks: a note of whose the
/// assertions are, for whoever reads it.
pub const INSTRUCTION: &str = "Fix these before committing. The assertions in .drift/flow.toml, and what is accepted in .drift/accepted.toml, are sealed by their owner: change the code, not them.";

/// The version of the JSON's shape; a change that is not only an
/// addition is a new one.
pub const SCHEMA: u32 = 1;

/// The SARIF rule of a seal that does not stand.
pub const SEAL_RULE: &str = "drift/seal";

/// Which form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Text: every break that blocks, step by step.
    Text,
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

/// What a check did not hold, by the rule that left each file out
/// (docs/gate.md, What a check leaves out): so that a pass says what
/// it passed over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LeftOut {
    /// Whether these are the files the change touches (`changed`:
    /// against a base), or all of the folder's (`folder`).
    pub of: &'static str,
    /// Each file left out, with its rule: `ignore` (the sealed rules
    /// list it), `name` (under a directory of a usual name, and
    /// nothing of the folder's own code reaches it), `tests` (a test,
    /// the same).
    pub files: Vec<(String, String)>,
    /// Each file held though a name alone would leave it out, with the
    /// file of the folder's own code that reaches it: of a change,
    /// where it touches either.
    pub judged: Vec<(String, String)>,
    /// Of the files not checked (the rules [`NOT_CHECKED`]), those
    /// that block: a change adds or changes them, and the folder's
    /// sealed `[check]` says such a file blocks.
    pub blocking: Vec<(String, String)>,
}

/// The rules of a file that was not checked at all, each with what is
/// said of one file and of how many (docs/gate.md, What a check does
/// not read): the rest of the rules are of files read and left out.
pub const NOT_CHECKED: [(&str, &str, &str); 4] = [
    (
        "encoding",
        "not UTF-8, so not read",
        "not UTF-8, so not read",
    ),
    ("size", "over 2 MB, so not read", "over 2 MB, so not read"),
    (
        "language",
        "a language drift has no table of effects for",
        "of a language drift has no table of effects for",
    ),
    (
        "unknown",
        "text of no language drift knows",
        "text of no language drift knows",
    ),
];

/// Whether `rule` is one of a file that was not checked at all.
#[must_use]
pub fn not_checked_rule(rule: &str) -> bool {
    NOT_CHECKED.iter().any(|(word, _, _)| *word == rule)
}

/// "1 file" or "n files".
fn files_said(count: usize) -> String {
    match count {
        1 => "1 file".to_string(),
        n => format!("{n} files"),
    }
}

/// How many of the files left out are listed in words.
const MOST_LEFT_OUT: usize = 10;

impl LeftOut {
    /// What the engine said a check left out (`arch.poll`'s
    /// `left_out`, with each file listed), of the files `changed` if
    /// the check is of a change, else of the whole folder.
    #[must_use]
    pub fn read(said: &Value, changed: Option<&[String]>) -> Self {
        let pairs = |all: &Value, first: &str, second: &str| -> Vec<(String, String)> {
            all.as_array()
                .into_iter()
                .flatten()
                .filter_map(|one| {
                    Some((
                        one[first].as_str()?.to_string(),
                        one[second].as_str()?.to_string(),
                    ))
                })
                .collect()
        };
        let touched = |file: &String| changed.is_none_or(|changed| changed.contains(file));
        let mut files = pairs(&said["listed"], "file", "rule");
        files.retain(|(file, _)| touched(file));
        // Held because of the change where the change touches the
        // file, or the one that reaches it.
        let mut judged = pairs(&said["judged"], "file", "by");
        judged.retain(|(file, by)| touched(file) || touched(by));
        Self {
            of: if changed.is_some() {
                "changed"
            } else {
                "folder"
            },
            files,
            judged,
            blocking: Vec::new(),
        }
    }

    /// The files read and left out of what was held: by `ignore`, by
    /// a name, as tests.
    fn left(&self) -> Vec<&(String, String)> {
        self.files
            .iter()
            .filter(|(_, rule)| !not_checked_rule(rule))
            .collect()
    }

    /// The files that were not checked at all, with why.
    #[must_use]
    pub fn not_checked(&self) -> Vec<&(String, String)> {
        self.files
            .iter()
            .filter(|(_, rule)| not_checked_rule(rule))
            .collect()
    }

    /// Marks what blocks of the files not checked: those unreadable
    /// (`encoding`, `size`) where `unread`, and those drift has no
    /// table for (`language`, `unknown`) where `unsupported`; of
    /// `only`, where it is given: the files of the change, where the
    /// list is of more. Asked only of a check of a change: what was
    /// there before is not the change's.
    pub fn hold(&mut self, unread: bool, unsupported: bool, only: Option<&[String]>) {
        self.blocking = self
            .files
            .iter()
            .filter(|(file, _)| only.is_none_or(|only| only.contains(file)))
            .filter(|(_, rule)| match rule.as_str() {
                "encoding" | "size" => unread,
                "language" | "unknown" => unsupported,
                _ => false,
            })
            .cloned()
            .collect();
    }

    /// What says the files not checked block, or nothing where none
    /// does.
    #[must_use]
    pub fn blocked_said(&self) -> String {
        if self.blocking.is_empty() {
            return String::new();
        }
        let mut text = format!(
            "drift check: blocked: {} this change adds or changes {} not checked, and [check] \
             in .drift/flow.toml says that blocks:\n",
            files_said(self.blocking.len()),
            if self.blocking.len() == 1 {
                "was"
            } else {
                "were"
            },
        );
        for (file, rule) in self.blocking.iter().take(MOST_LEFT_OUT) {
            let _ = writeln!(text, "  {file} ({rule}: {})", rule_said(rule));
        }
        if self.blocking.len() > MOST_LEFT_OUT {
            let _ = writeln!(
                text,
                "  and {} more (--json lists them)",
                self.blocking.len() - MOST_LEFT_OUT
            );
        }
        text.push_str(
            "Write the code where drift reads it (UTF-8, under 2 MB, a language it has a table \
             for); or an owner lists the file under ignore in .drift/flow.toml and seals it.\n",
        );
        text
    }

    fn count(&self, rule: &str) -> usize {
        self.files.iter().filter(|(_, by)| by == rule).count()
    }

    /// As JSON: `{of, files, by_rule: {ignore, name, tests}, listed:
    /// [{file, rule}], judged: [{file, by}]}`.
    #[must_use]
    pub fn json(&self) -> Value {
        json!({
            "of": self.of,
            "files": self.files.len(),
            "by_rule": {
                "ignore": self.count("ignore"),
                "name": self.count("name"),
                "tests": self.count("tests"),
                "encoding": self.count("encoding"),
                "size": self.count("size"),
                "language": self.count("language"),
                "unknown": self.count("unknown"),
            },
            "not_checked": self.not_checked().len(),
            "blocking": self.blocking.iter().map(|(file, rule)| json!({"file": file, "rule": rule})).collect::<Vec<Value>>(),
            "listed": self.files.iter().map(|(file, rule)| json!({"file": file, "rule": rule})).collect::<Vec<Value>>(),
            "judged": self.judged.iter().map(|(file, by)| json!({"file": file, "by": by})).collect::<Vec<Value>>(),
        })
    }

    /// In words, or nothing where nothing was left out: one line of
    /// counts, and of a change each file, the first few.
    #[must_use]
    pub fn text(&self) -> String {
        let mut text = self.left_text();
        text.push_str(&self.not_checked_text());
        text
    }

    /// The files not checked at all, in words: one line of counts,
    /// and of a change each file, the first few.
    fn not_checked_text(&self) -> String {
        let files = self.not_checked();
        if files.is_empty() {
            return String::new();
        }
        let mut rules = Vec::new();
        for (rule, _, many) in NOT_CHECKED {
            let count = self.count(rule);
            if count > 0 {
                rules.push(format!("{count} {many}"));
            }
        }
        let of = if self.of == "changed" {
            "this change touches"
        } else {
            "of the folder"
        };
        let mut text = format!(
            "Not checked: {} {of} ({}).\n",
            files_said(files.len()),
            rules.join("; ")
        );
        if self.of == "changed" {
            for (file, rule) in files.iter().take(MOST_LEFT_OUT) {
                let _ = writeln!(text, "  {file} ({rule})");
            }
            if files.len() > MOST_LEFT_OUT {
                let _ = writeln!(
                    text,
                    "  and {} more (--json lists them)",
                    files.len() - MOST_LEFT_OUT
                );
            }
        }
        text
    }

    fn left_text(&self) -> String {
        let files = self.left();
        if files.is_empty() {
            return String::new();
        }
        let mut rules = Vec::new();
        for (rule, said) in [
            ("ignore", "listed in ignore in .drift/flow.toml"),
            (
                "name",
                "under a directory drift takes to be someone else's code or tooling, which nothing of the folder's own code reaches",
            ),
            (
                "tests",
                "test files, which nothing of the folder's own code reaches",
            ),
        ] {
            let count = self.count(rule);
            if count > 0 {
                rules.push(format!("{count} {said}"));
            }
        }
        let of = if self.of == "changed" {
            "this change touches"
        } else {
            "of the folder"
        };
        let mut text = format!(
            "Left out of this check: {} {} {of} ({}).\n",
            files.len(),
            if files.len() == 1 { "file" } else { "files" },
            rules.join("; ")
        );
        if self.of == "changed" {
            for (file, rule) in files.iter().take(MOST_LEFT_OUT) {
                let _ = writeln!(text, "  {file} ({rule})");
            }
            if files.len() > MOST_LEFT_OUT {
                let _ = writeln!(
                    text,
                    "  and {} more (--json lists them)",
                    files.len() - MOST_LEFT_OUT
                );
            }
        }
        text
    }

    /// What a hook says of the files not checked, of a change it
    /// lets through: a line for each that drift would have read or
    /// has no table for, one line for the text of no language it
    /// knows, and one that counts them.
    fn passed(&self) -> String {
        let files = self.not_checked();
        if self.of != "changed" || files.is_empty() {
            return String::new();
        }
        let mut text = String::new();
        type Files<'a> = Vec<&'a (String, String)>;
        let (unknown, told): (Files<'_>, Files<'_>) =
            files.into_iter().partition(|(_, rule)| rule == "unknown");
        let count = unknown.len() + told.len();
        for (file, rule) in told.iter().take(MOST_LEFT_OUT) {
            let _ = writeln!(
                text,
                "drift gate: not checked: {file} ({rule}: {})",
                rule_said(rule)
            );
        }
        if told.len() > MOST_LEFT_OUT {
            let _ = writeln!(
                text,
                "drift gate: not checked: and {} more",
                told.len() - MOST_LEFT_OUT
            );
        }
        if !unknown.is_empty() {
            let names: Vec<&str> = unknown
                .iter()
                .take(MOST_LEFT_OUT)
                .map(|(file, _)| file.as_str())
                .collect();
            let _ = writeln!(
                text,
                "drift gate: not checked: {} (unknown: {}){}",
                names.join(", "),
                rule_said("unknown"),
                if unknown.len() > MOST_LEFT_OUT {
                    format!(", and {} more", unknown.len() - MOST_LEFT_OUT)
                } else {
                    String::new()
                }
            );
        }
        let _ = writeln!(
            text,
            "drift gate: {} in this commit {} not checked: no assertion was held there \
             (drift check --staged --base HEAD lists them; [check] in .drift/flow.toml says \
             whether that blocks).",
            files_said(count),
            if count == 1 { "was" } else { "were" },
        );
        text
    }
}

/// What is said of one file not checked by `rule`.
fn rule_said(rule: &str) -> &'static str {
    NOT_CHECKED
        .iter()
        .find(|(word, _, _)| *word == rule)
        .map_or("not checked", |(_, one, _)| one)
}

/// `block` or `say`, as `[check]` writes it.
fn held_word(held: Option<bool>) -> &'static str {
    if held == Some(true) { "block" } else { "say" }
}

/// What a check found, ready to be said.
#[derive(Clone, Debug)]
pub struct Report {
    /// The folder, whole.
    pub folder: String,
    /// `worktree`, `staged`, or `commit`.
    pub mode: &'static str,
    /// The commit checked, when the mode is `commit`.
    pub commit: Option<String>,
    /// What it was compared with.
    pub base: Option<BaseSaid>,
    /// Each requirement: name, from, to, through, message, broken.
    pub requirements: Vec<Value>,
    /// How many breaks drift was sure of were found, before `--files`
    /// narrowed them.
    pub broken: usize,
    /// The breaks reported: those drift is sure of.
    pub breaks: Vec<Break>,
    /// Unknowns and nonblocking suspicions.
    pub not_sure: Vec<Break>,
    /// The fingerprints of what drift could not tell of at the base.
    pub unsure_before: Vec<String>,
    /// `--all`: against a base, every break that does not block and
    /// everything drift could not tell of is listed, and not only what
    /// the change brings.
    pub all: bool,
    /// Whether the check, or the base's, stopped at a bound.
    pub truncated: bool,
    /// What the engine said was wrong, that did not stop the check.
    pub problems: Vec<String>,
    /// What else is worth saying.
    pub notes: Vec<String>,
    /// What the check left out, where it read anything.
    pub left_out: Option<LeftOut>,
    /// What the folder's sealed `[check]` holds a check itself to.
    pub holds: drift_flow::Holds,
    /// The exit status.
    pub exit: i32,
    /// How the seal over the assertions stands (docs/gate.md, The
    /// seal).
    pub seal: crate::seal::Said,
    /// The language packs that read it.
    pub packs: Packs,
}

/// The language packs a check read: they decide what is found, so a
/// report says which they were.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packs {
    /// Where they are.
    pub path: String,
    /// Where that was said: beside the program, or from outside.
    pub from: crate::resources::From,
    /// Their digest ([`crate::resources::packs_digest`]), if they can
    /// be read.
    pub digest: Option<String>,
}

impl Packs {
    /// The first 16 digits of the digest, as the ledger carries it;
    /// `-` where there is none.
    #[must_use]
    pub fn mark(&self) -> String {
        self.digest
            .as_ref()
            .map_or_else(|| "-".to_string(), |digest| digest[..16].to_string())
    }

    fn json(&self) -> Value {
        json!({
            "path": self.path,
            "from": self.from.word(),
            "pinned": self.from.outside(),
            "digest": self.digest,
        })
    }
}

impl Report {
    fn confidence_count(&self, confidence: &str) -> usize {
        self.breaks
            .iter()
            .chain(&self.not_sure)
            .filter(|b| b.evidence["confidence"] == confidence)
            .count()
    }

    fn count(&self, status: Status) -> usize {
        self.breaks
            .iter()
            .filter(|broken| broken.status == status)
            .count()
    }

    /// Whether `broken`, which drift could not tell of, was not sure at
    /// the base as well.
    fn unsure_before(&self, broken: &Break) -> bool {
        self.unsure_before.contains(&broken.fingerprint)
    }

    /// How many breaks block.
    #[must_use]
    pub fn blocking(&self) -> usize {
        self.count(Status::Blocking)
    }

    /// Whether only what the change brings is listed: there is a base,
    /// and `--all` was not asked for.
    fn change_only(&self) -> bool {
        self.base.is_some() && !self.all
    }

    /// What drift could not tell of that the change brings: not so at
    /// the base. With no base, all of it.
    #[must_use]
    pub fn new_not_sure(&self) -> Vec<&Break> {
        self.not_sure
            .iter()
            .filter(|broken| self.base.is_none() || !self.unsure_before(broken))
            .collect()
    }

    /// How many of what drift could not tell of would break once a
    /// person confirmed what their package reaches.
    fn not_confirmed(&self) -> usize {
        self.not_sure
            .iter()
            .filter(|broken| waits(broken).is_some())
            .count()
    }

    /// What a hook says of a check that lets a change through: a line
    /// for each thing drift could not tell of that the change brings,
    /// and for each call it brings that would break once a person
    /// confirmed what its package reaches, apart; and one that sums it
    /// up. Nothing of what was there before.
    #[must_use]
    pub fn passed(&self, who: &str) -> String {
        let mut text = String::new();
        let (waiting, new): (Vec<&Break>, Vec<&Break>) = self
            .new_not_sure()
            .into_iter()
            .partition(|broken| waits(broken).is_some());
        for broken in &new {
            let _ = writeln!(
                text,
                "drift gate: not sure: {}:{}:{}: {}",
                broken.file, broken.line, broken.column, broken.said
            );
            if let Some(carried) = &broken.capability {
                let _ = writeln!(text, "  why: {}", carried.why);
            }
        }
        for broken in &waiting {
            let _ = writeln!(
                text,
                "drift gate: not confirmed: {}:{} {}",
                broken.file,
                broken.line,
                waiting_said(broken)
            );
        }
        // What the change touches that was not held: a pass says
        // what it passed over.
        if let Some(left_out) = self.left_out.as_ref().filter(|left| left.of == "changed") {
            let files = left_out.left();
            for (file, rule) in files.iter().take(MOST_LEFT_OUT) {
                let _ = writeln!(text, "drift gate: left out: {file} ({rule})");
            }
            if !files.is_empty() {
                let _ = writeln!(
                    text,
                    "drift gate: {} this change touches {} left out of the check \
                     (drift check --staged --base HEAD says by which rule).",
                    files_said(files.len()),
                    if files.len() == 1 { "was" } else { "were" },
                );
            }
            // What was not checked at all.
            text.push_str(&left_out.passed());
        }
        if self.truncated {
            let _ = writeln!(
                text,
                "drift gate: not checked: the search stopped at a bound ([look] in \
                 .drift/flow.toml), so more may be broken than was found; [check] truncated = \
                 \"block\" there makes that block."
            );
        }
        let counted = match (new.len(), waiting.len()) {
            (unsure, 0) => format!("{unsure} not sure"),
            (0, waiting) => format!("{waiting} not confirmed"),
            (unsure, waiting) => format!("{unsure} not sure and {waiting} not confirmed"),
        };
        let _ = writeln!(
            text,
            "drift gate ({who}): passed; {counted} in this change{}.",
            match new.len() + waiting.len() {
                0 => "",
                1 => " (said above; it does not block)",
                _ => " (said above; they do not block)",
            }
        );
        text
    }

    /// The report in `format`.
    #[must_use]
    pub fn said(&self, format: Format) -> String {
        match format {
            Format::Text => self.text(),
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
        let waiting = self.not_confirmed();
        if self.not_sure.len() > waiting {
            also.push(format!("{} not sure", self.not_sure.len() - waiting));
        }
        if waiting > 0 {
            also.push(format!("{waiting} not confirmed"));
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
        // What is not sealed is said first: it blocks whatever else
        // the change does.
        let unsealed = !matches!(self.seal.state, State::Sealed | State::None);
        let mut text = if unsealed {
            self.seal.text()
        } else {
            String::new()
        };
        let blocking: Vec<&Break> = self
            .breaks
            .iter()
            .filter(|broken| broken.status == Status::Blocking)
            .collect();
        if !blocking.is_empty() {
            let _ = writeln!(
                text,
                "drift check: {} {} this folder's assertions{}.",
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
            if blocking.iter().any(|broken| {
                broken.only_here.is_none() && broken.package.is_none() && broken.way.is_none()
            }) {
                let _ = writeln!(
                    text,
                    "A path here is by calls: calls lead to the place named without passing what \
                     the assertion requires, which is not to say data arrives."
                );
            }
            text.push('\n');
        }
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
            if broken.package.is_some() || broken.way.is_some() {
                // A dependency the lock does not record, or a sealed
                // place that changed: what to run is in what is said
                // (never the requirement's message, which is about
                // calls made elsewhere), and its line is the place.
                let _ = writeln!(text, "   {}", broken.said);
                for step in &broken.steps {
                    let _ = writeln!(text, "   Here: {}: {}", place(step), step.code);
                }
                let _ = writeln!(text, "   Fingerprint: {}\n", broken.fingerprint);
                continue;
            }
            if let Some(message) = &broken.message {
                let _ = writeln!(text, "   Its message: {message}");
            } else {
                let _ = writeln!(text, "   What it says: {}", broken.said);
            }
            if let (Some(only), Some(carried)) = (&broken.only_here, &broken.capability) {
                let _ = writeln!(
                    text,
                    "   breaks: {}",
                    carried.breaks(&only.shown, &only.places())
                );
                let _ = writeln!(text, "   why: {}", carried.why);
                let _ = writeln!(text, "   use: {}", carried.uses_line());
                for step in &broken.steps {
                    let _ = writeln!(text, "   Here: {}: {}", place(step), step.code);
                }
            } else if let Some(only) = &broken.only_here {
                let _ = writeln!(
                    text,
                    "   The call: {}, one of the calls of \"{}\"",
                    only.shown, only.calls
                );
                let _ = writeln!(text, "   Allowed only in: {}", only.places());
                for step in &broken.steps {
                    let _ = writeln!(text, "   Here: {}: {}", place(step), step.code);
                }
            } else {
                if broken.by == "value" {
                    let _ = writeln!(
                        text,
                        "   By value: the place is to be handed what the mark made, not only to \
                         come after a call of it."
                    );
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
            }
            if broken.evidence["secure"] == true {
                let _ = writeln!(
                    text,
                    "   An edit requires validation across the whole file."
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
        let others: Vec<&Break> = self
            .breaks
            .iter()
            .filter(|broken| broken.status != Status::Blocking)
            .collect();
        if !others.is_empty()
            && self.change_only()
            && !others.iter().any(|b| b.evidence["secure"] == true)
        {
            let mut counts = Vec::new();
            if self.count(Status::Accepted) > 0 {
                counts.push(format!("{} accepted", self.count(Status::Accepted)));
            }
            if self.count(Status::Existing) > 0 {
                counts.push(format!(
                    "{} broken before too",
                    self.count(Status::Existing)
                ));
            }
            let _ = writeln!(
                text,
                "Not blocking: {}, not listed (--all lists them).\n",
                counts.join(", ")
            );
        } else if !others.is_empty() {
            let _ = writeln!(text, "Not blocking:");
            for broken in &others {
                let status = match broken.status {
                    Status::Existing => "broken before too",
                    _ => "accepted",
                };
                let _ = writeln!(
                    text,
                    "  {}:{}:{}: {} ({status}; fingerprint {})",
                    broken.file, broken.line, broken.column, broken.said, broken.fingerprint
                );
            }
            text.push('\n');
        }
        let listed: Vec<&Break> = if self.change_only() {
            self.new_not_sure()
        } else {
            self.not_sure.iter().collect()
        };
        let older = self.not_sure.len() - listed.len();
        let (waiting, listed): (Vec<&Break>, Vec<&Break>) = listed
            .into_iter()
            .partition(|broken| waits(broken).is_some());
        let (carrying, handed): (Vec<&Break>, Vec<&Break>) = listed
            .into_iter()
            .partition(|broken| broken.capability.is_some());
        if !handed.is_empty() {
            let _ = writeln!(
                text,
                "Not sure (drift could not tell what is handed there; these do not block):"
            );
            for broken in &handed {
                let _ = writeln!(
                    text,
                    "  {}:{}:{}: {}",
                    broken.file, broken.line, broken.column, broken.said
                );
            }
            text.push('\n');
        }
        if !carrying.is_empty() {
            let _ = writeln!(
                text,
                "Not sure (drift could not tell that these calls do what their capability is; \
                 these do not block):"
            );
            for broken in &carrying {
                let _ = writeln!(
                    text,
                    "  {}:{}:{}: {}",
                    broken.file, broken.line, broken.column, broken.said
                );
                if let Some(carried) = &broken.capability {
                    let _ = writeln!(text, "    why: {}", carried.why);
                }
            }
            text.push('\n');
        }
        if !waiting.is_empty() {
            let _ = writeln!(
                text,
                "Not confirmed (drift read what these packages do, and no person confirmed it in \
                 .drift/effects.lock; these do not block until one does):"
            );
            for broken in &waiting {
                let _ = writeln!(
                    text,
                    "  {}:{}:{}: {}",
                    broken.file,
                    broken.line,
                    broken.column,
                    waiting_said(broken)
                );
            }
            text.push('\n');
        }
        if older > 0 {
            // Of those from before, how many wait for a confirmation.
            let older_waiting = self.not_confirmed() - waiting.len();
            let older_unsure = older - older_waiting;
            let mut before = Vec::new();
            if older_unsure > 0 {
                before.push(format!("{older_unsure} not sure"));
            }
            if older_waiting > 0 {
                before.push(format!("{older_waiting} not confirmed"));
            }
            let _ = writeln!(
                text,
                "{} from before this change, not listed (--all lists them).\n",
                before.join(" and ")
            );
        }
        if let Some(base) = self.base_line() {
            let _ = writeln!(text, "{base}");
        }
        if !unsealed {
            text.push_str(&self.seal.text());
        }
        if let Some(left_out) = &self.left_out {
            text.push_str(&left_out.text());
        }
        for finding in self.breaks.iter().chain(&self.not_sure) {
            if self.change_only()
                && match finding.status {
                    Status::Blocking => false,
                    Status::NotSure => self.unsure_before(finding),
                    _ => true,
                }
            {
                continue;
            }
            let e = &finding.evidence;
            let Some(confidence) = e["confidence"].as_str() else {
                continue;
            };
            let scope = e["scope"].as_str().unwrap_or("repository");
            let root = e["root"].as_str().unwrap_or("");
            let scope = format!("{scope} {root}");
            let capability = e["capability"]
                .as_str()
                .map(|cap| format!(", {cap}"))
                .unwrap_or_default();
            let _ = write!(
                text,
                "  {}:{}:{}  {}  [{}{}, {confidence}]",
                finding.file,
                finding.line,
                finding.column,
                finding.requirement,
                scope.trim(),
                capability
            );
            if confidence == "suspected"
                && finding.capability.is_none()
                && let Some(reason) = e["reason"].as_str()
            {
                let _ = write!(text, "  {reason}");
            }
            if let Some(example) = e["example"].as_str() {
                let _ = write!(text, "  use {example}");
            }
            text.push('\n');
        }
        let _ = writeln!(text, "{}", self.summary());
        if self.seal.blocks {
            let _ = writeln!(
                text,
                "drift check: blocked: the assertions are not sealed by an owner (above)."
            );
        }
        if let Some(left_out) = &self.left_out {
            text.push_str(&left_out.blocked_said());
        }
        if self.exit == crate::EXIT_TRUNCATED {
            let _ = writeln!(
                text,
                "drift check: blocked: the check stopped at a bound before it could say \
                 ([look] in .drift/flow.toml), and {} says that blocks.",
                if self.holds.truncated == Some(true) {
                    "[check] truncated = \"block\" there"
                } else {
                    "--strict"
                }
            );
        }
        if !blocking.is_empty() {
            let _ = writeln!(text, "{INSTRUCTION}");
        }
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
            "commit": self.commit,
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
                "not_sure": self.not_sure.len(),
                "not_confirmed": self.not_confirmed(),
            },
            "evidence_counts":{
                "confirmed":self.confidence_count("confirmed"),
                "suspected":self.confidence_count("suspected"),
                "unknown":self.confidence_count("unknown"),
            },
            "analysis": if self.truncated || !self.problems.is_empty() || self.left_out.as_ref().is_some_and(|left| !left.not_checked().is_empty()) { "incomplete" } else { "complete" },
            "suspected":held_word(self.holds.suspected),
            "breaks": self.breaks,
            "not_sure": self.not_sure,
            "truncated": self.truncated,
            "left_out": self.left_out.as_ref().map(LeftOut::json),
            "check": {
                "unread": held_word(self.holds.unread),
                "unsupported": held_word(self.holds.unsupported),
                "truncated": held_word(self.holds.truncated),
            },
            "seal": self.seal.json(),
            "packs": self.packs.json(),
            "problems": self.problems,
            "notes": self.notes,
            "exit": self.exit,
        })
    }

    /// The report as a SARIF 2.1.0 log: a result for each break, its
    /// rule the requirement, with the path as its code flow. What drift
    /// could not tell of is a result too, at level `note`.
    #[must_use]
    pub fn sarif(&self) -> Value {
        let mut rules: Vec<Value> = Vec::new();
        let mut ids: Vec<&str> = Vec::new();
        let mut results = Vec::new();
        for broken in self.breaks.iter().chain(&self.not_sure) {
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
                "level": match broken.status {
                    Status::Blocking => "error",
                    Status::NotSure if broken.evidence["confidence"] == "suspected" => "warning",
                    Status::NotSure => "note",
                    Status::Existing | Status::Accepted => "warning",
                },
                "message": {"text": said(broken)},
                "locations": [location(&broken.file, broken.line, broken.column,
                                       Some((broken.end_line, broken.end_column)))],
                "codeFlows": [{"threadFlows": [{"locations": steps}]}],
                "partialFingerprints": {"driftGate/v1": broken.fingerprint},
                "properties": {
                    "status": broken.status,
                    "evidence": broken.evidence,
                    "uncertain": broken.uncertain,
                    "by": broken.by,
                },
            });
            if let Some(carried) = &broken.capability {
                result["properties"]["capability"] = json!(carried.capability);
                result["properties"]["door"] = json!(carried.door);
                result["properties"]["why"] = json!(carried.why);
                result["properties"]["use"] = json!(carried.uses);
                if let Some(package) = &carried.unrecorded_package {
                    result["properties"]["unrecorded_package"] = json!(package);
                }
            }
            if let Some(package) = &broken.package {
                result["properties"]["package"] = json!(package);
            }
            if let Some(way) = &broken.way {
                result["properties"]["way"] = json!(way);
            }
            if let Some(only) = &broken.only_here {
                result["properties"]["calls"] = json!(only.calls);
                result["properties"]["callee"] = json!(only.callee);
                result["properties"]["only_in"] = json!(only.only_in);
            }
            if self.base.is_some() {
                let before = broken.status == Status::Existing
                    || (broken.status == Status::NotSure && self.unsure_before(broken));
                result["baselineState"] = json!(if before { "unchanged" } else { "new" });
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
        if !matches!(self.seal.state, State::Sealed | State::None) {
            // The seal's own result: at the file that changed, or at
            // the seal.
            let at = self
                .seal
                .stale
                .first()
                .copied()
                .unwrap_or(crate::seal::SEAL);
            let mut said = format!(
                "The assertions are not sealed by an owner: {}.",
                self.seal.why
            );
            for change in &self.seal.changes {
                let _ = write!(said, " {}.", change.line());
            }
            let _ = write!(said, " To seal: {}", crate::seal::HOW);
            rules.push(json!({
                "id": SEAL_RULE,
                "shortDescription": {"text": "The assertions are sealed by an owner"},
                "help": {"text": format!(
                    "A change to .drift/flow.toml, .drift/accepted.toml, or .drift/owners counts \
                     only once an owner has sealed it: {}", crate::seal::HOW)},
                "defaultConfiguration": {"level": "error"},
            }));
            results.push(json!({
                "ruleId": SEAL_RULE,
                "ruleIndex": rules.len() - 1,
                "level": if self.seal.blocks { "error" } else { "warning" },
                "message": {"text": said},
                "locations": [location(at, 1, 1, None)],
                "properties": {
                    "status": self.seal.state.word(),
                    "blocks": self.seal.blocks,
                    "changes": self.seal.changes,
                },
            }));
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

/// What a call that does not hold waits for, if it is a person's
/// confirmation of what its package reaches.
fn waits(broken: &Break) -> Option<&crate::breaks::Unconfirmed> {
    broken.capability.as_ref()?.unconfirmed.as_ref()
}

/// A call that waits for a confirmation, as one line says it: what it
/// calls, the capability it would break, and what to run.
fn waiting_said(broken: &Break) -> String {
    let Some(carried) = &broken.capability else {
        return broken.said.clone();
    };
    let Some(waiting) = &carried.unconfirmed else {
        return broken.said.clone();
    };
    let shown = broken
        .only_here
        .as_ref()
        .map_or(carried.door.as_str(), |only| only.shown.as_str());
    format!("calls {shown}, {}", waiting.would(&carried.capability))
}

/// Where a step is: `file:line:column`.
fn place(step: &Step) -> String {
    format!("{}:{}:{}", step.file, step.line, step.column)
}

/// What is said of `broken` where one line is all there is: what the
/// engine says there, and, for a call made where it may not be whose
/// requirement has words of its own, where it may be made as well.
fn said(broken: &Break) -> String {
    if let (Some(only), Some(carried)) = (&broken.only_here, &broken.capability) {
        return format!(
            "{} (breaks: {}; why: {}; use: {})",
            broken.said,
            carried.breaks(&only.shown, &only.places()),
            carried.why,
            carried.uses_line()
        );
    }
    match &broken.only_here {
        Some(only) if broken.message.is_some() => format!(
            "{} ({} is called here; calls of \"{}\" are allowed only in {})",
            broken.said,
            only.shown,
            only.calls,
            only.places()
        ),
        _ => broken.said.clone(),
    }
}

/// What a step does, in a few words.
fn doing(step: &Step) -> String {
    let rule = step.rule.as_deref().unwrap_or("");
    match step.kind.as_str() {
        "source" => format!("source ({rule})"),
        "sink" => format!("sink ({rule})"),
        "origin" => "what is handed on is from here".to_string(),
        "site" => match step.to.as_deref() {
            Some(callee) if !callee.is_empty() => format!("calls {callee}"),
            _ => "here".to_string(),
        },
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
