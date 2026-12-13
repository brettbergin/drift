//! The strip over Assertions asks the gate to check again what is not
//! pushed (`drift_gate::status::rechecked`), which takes as long as two
//! checks of the whole folder do: when to start one, and what to do
//! with its answer when it comes. Nothing here runs anything, and
//! nothing here is GTK: the console starts the thread this says to
//! start, and hands back what the thread found.
//!
//! One is out at a time. Asked again while one is out, nothing more is
//! started: that one's answer is dropped when it comes, since what it
//! read may have changed, and one more is started then, for what is in
//! front then. An answer for another folder, another branch, or another
//! commit than is in front when it comes is dropped the same way.
//! Until an answer is kept the strip says what the ledger says, and
//! that it is the ledger's word alone.

use std::path::PathBuf;

use serde_json::Value;

use crate::assertions::{Gate, GateStrip, Tone};

/// Where the checkout was when a check was asked for, as far as the
/// window knew without asking git.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct At {
    /// The branch checked out. None when a commit is checked out alone.
    pub branch: Option<String>,
    /// The commit checked out. None before the first commit.
    pub commit: Option<String>,
}

/// What a check is asked of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// The folder whose gate is asked.
    pub folder: PathBuf,
    /// Where its checkout was; None when the window did not know.
    pub at: Option<At>,
}

impl Asked {
    /// Whether an answer for this still speaks for `now`: the same
    /// folder, and the same branch and commit where both are known.
    #[must_use]
    pub fn still(&self, now: &Asked) -> bool {
        self.folder == now.folder
            && match (&self.at, &now.at) {
                (Some(then), Some(now)) => then == now,
                // Not knowing where it is says nothing of a change.
                _ => true,
            }
    }
}

/// What a check came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// How the gate stands, with what is not pushed checked again.
    pub gate: Gate,
    /// What checking again came to, as a sentence; None where there
    /// was nothing not pushed to check.
    pub said: Option<String>,
    /// Whether what was checked again does not pass.
    pub refused: bool,
}

impl Answer {
    /// An answer that is not the gate's status: no repository, or the
    /// check stopped.
    #[must_use]
    pub fn plain(gate: Gate) -> Self {
        Self {
            gate,
            said: None,
            refused: false,
        }
    }

    /// The answer in what `drift_gate::status::rechecked` found, its
    /// status as `drift gate status --json` writes it.
    #[must_use]
    pub fn of(found: Result<Value, String>) -> Self {
        let status = match found {
            Ok(status) => status,
            Err(why) => return Self::plain(Gate::Failed(why)),
        };
        let again = &status["rechecked"];
        let exit = again["exit"].as_i64();
        let said = exit.map(|exit| said(again, exit));
        let refused = exit.is_some_and(|exit| exit != 0);
        match serde_json::from_value(status) {
            Ok(status) => Self {
                gate: Gate::Status(status),
                said,
                refused,
            },
            Err(error) => Self::plain(Gate::Failed(error.to_string())),
        }
    }
}

/// What checking again came to, in the words of `drift gate status`.
fn said(again: &Value, exit: i64) -> String {
    let short = |commit: &str| commit.chars().take(12).collect::<String>();
    let commit = short(again["commit"].as_str().unwrap_or_default());
    let since = again["base"]
        .as_str()
        .map_or_else(|| "the first commit".to_owned(), short);
    let covers = match again["commits"].as_u64() {
        Some(1) => "1 commit not pushed".to_owned(),
        Some(many) => format!("{many} commits not pushed"),
        None => "what is not pushed".to_owned(),
    };
    if exit == 0 {
        return format!(
            "Checked again now, reading nothing kept: {commit} ({covers}) violates nothing new since {since}."
        );
    }
    let ledger = if again["ledger_said_checked"].as_bool() == Some(true) {
        " And the ledger says it was checked: the ledger here is not to be trusted (docs/gate.md)."
    } else {
        ""
    };
    format!(
        "Checked again now, reading nothing kept: {commit} ({covers}) does NOT pass, compared with {since}.{ledger}"
    )
}

/// What asking came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asking {
    /// The check to start on a thread of its own now, if any.
    pub start: Option<Asked>,
    /// Whether an answer that was shown is shown no more.
    pub forgot: bool,
}

/// What an answer's coming came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrived {
    /// Whether the answer was kept, and the strip says something new.
    pub kept: bool,
    /// The check to start on a thread of its own now, if any.
    pub start: Option<Asked>,
}

/// The checks asked for: the one that is out, whether another is
/// wanted, and the last answer kept.
#[derive(Clone, Debug, Default)]
pub struct Rechecks {
    out: Option<Asked>,
    wanted: bool,
    answer: Option<Answer>,
}

impl Rechecks {
    /// Asks for a check of `asked`. The answer kept, if any, is
    /// forgotten: whatever led to asking may have changed it.
    pub fn ask(&mut self, asked: Asked) -> Asking {
        let forgot = self.answer.take().is_some();
        if self.out.is_some() {
            // The one out answers for nothing now; one more is started
            // when it is back, however many asked meanwhile.
            self.wanted = true;
            return Asking {
                start: None,
                forgot,
            };
        }
        self.out = Some(asked.clone());
        Asking {
            start: Some(asked),
            forgot,
        }
    }

    /// The check that was out came back with `answer`; `now` is what
    /// is in front, None when no folder is.
    pub fn arrived(&mut self, answer: Answer, now: Option<Asked>) -> Arrived {
        let was = self.out.take();
        let wanted = std::mem::take(&mut self.wanted);
        let Some(now) = now else {
            return Arrived {
                kept: false,
                start: None,
            };
        };
        if !wanted && was.is_some_and(|was| was.still(&now)) {
            self.answer = Some(answer);
            return Arrived {
                kept: true,
                start: None,
            };
        }
        // Asked again since, or of what is no longer in front: dropped,
        // and what is in front now is asked.
        self.out = Some(now.clone());
        Arrived {
            kept: false,
            start: Some(now),
        }
    }

    /// Whether a check is out.
    #[must_use]
    pub fn out(&self) -> bool {
        self.out.is_some()
    }

    /// The last answer kept, while nothing has been asked since.
    #[must_use]
    pub fn answer(&self) -> Option<&Answer> {
        self.answer.as_ref()
    }
}

/// What the strip says while what is not pushed has not been checked
/// again.
pub const WAITING: &str =
    "Checking again what is not pushed: until that answers, this is the ledger's word alone.";

/// The gate's half of the strip, and whether it still waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strip {
    /// What the strip says.
    pub gate: GateStrip,
    /// Whether what is not pushed is still to be checked again: no
    /// mark of holding or not is due yet.
    pub waiting: bool,
}

/// The strip: the answer kept in `rechecks` when there is one, and
/// until then what the ledger says (`quick`, from
/// `drift_gate::status::of`), said to be no more than that.
#[must_use]
pub fn strip(quick: &Gate, rechecks: &Rechecks) -> Strip {
    if let Some(answer) = rechecks.answer() {
        let mut gate = answer.gate.strip();
        gate.ok = gate.ok && !answer.refused;
        gate.lines.extend(answer.said.clone());
        if answer.refused {
            // It wants doing: said whether or not the details are.
            gate.tone = Tone::Attention;
            gate.notices.extend(answer.said.clone());
        }
        return Strip {
            gate,
            waiting: false,
        };
    }
    let mut gate = quick.strip();
    // Only a gate that is installed has anything checked again.
    let waiting = matches!(quick, Gate::Status(status) if status.installed.is_some());
    if waiting {
        gate.ok = false;
        gate.lines.push(WAITING.to_owned());
        // Neither mark is due yet: that it waits is what is said with
        // the title, and the ledger's word is with the details.
        gate.tone = Tone::Unknown;
        gate.summary = Some(WAITING.to_owned());
    }
    Strip { gate, waiting }
}

#[cfg(test)]
mod tests;
