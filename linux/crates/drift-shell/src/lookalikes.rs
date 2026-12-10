//! Look-alikes and pointing (docs/capabilities.md, C5; docs/flow.md,
//! "Fingerprints and look-alikes"), as the Linux console and the editor's
//! menu show them: under a capability, the functions shaped like its
//! sanctioned way, as suggestions with Confirm and Dismiss; and Make This
//! the Sanctioned Way... on a function, which says what the function
//! looks like, what is like it, and what it can be made the sanctioned
//! way of. This is the part that is not drawing.
//!
//! A look-alike is a suggestion and nothing more: it is never a way,
//! never counted, and never blocks. What is read here is the engine's
//! (`flow.capabilities_poll`'s `lookalikes`, `lookalikes_more` and
//! `fingerprint`; `flow.capability_point`; `flow.capability_define`;
//! the `confirm` and `dismiss` edits of `flow.config_edit`:
//! docs/commands.md).

#![allow(
    missing_docs,
    reason = "the fields are the engine's answers, described in docs/commands.md"
)]

use serde::Deserialize;
use serde_json::{Value, json};

use crate::capabilities::Capability;
use crate::flow::Place;

/// The dot between the parts of a line.
const DOT: &str = "  \u{b7}  ";

/// What is said under every list of look-alikes: they are not ways.
pub const SUGGESTIONS_ONLY: &str = "Suggestions, not ways: never counted, never blocking. Confirm one to make it a way pointed at, or Dismiss it for good.";

fn count(n: u64, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// A function shaped like another, as the engine says one.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Lookalike {
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub function: String,
    /// As `functions` and `dismissed` write it: `file::function`.
    #[serde(default)]
    pub place: String,
    #[serde(default)]
    pub at: Place,
    /// How alike, from 0 to 1.
    #[serde(default)]
    pub score: f64,
    /// How alike the bodies alone are.
    #[serde(default)]
    pub body: f64,
    /// What they share, in words.
    #[serde(default)]
    pub evidence: Vec<String>,
    /// The function it is like, where several were asked about.
    #[serde(default)]
    pub like: String,
}

impl Lookalike {
    /// Its function, or its place where the engine named none.
    #[must_use]
    pub fn name(&self) -> &str {
        if self.function.is_empty() {
            &self.place
        } else {
            &self.function
        }
    }

    /// How alike, in words: "82% alike".
    #[must_use]
    pub fn score_said(&self) -> String {
        format!("{}% alike", (self.score * 100.0).round() as u64)
    }

    /// Where it is: "app/billing/totals.py:4".
    #[must_use]
    pub fn where_(&self) -> String {
        format!("{}:{}", self.file, self.at.line + 1)
    }

    /// The line under its name: where, how alike, and what it is like.
    #[must_use]
    pub fn detail(&self) -> String {
        let mut parts = vec![self.where_(), self.score_said()];
        if !self.like.is_empty() {
            parts.push(format!("like {}", self.like));
        }
        parts.join(DOT)
    }

    /// What they share, in a line: "the same normalised body; both
    /// return a value".
    #[must_use]
    pub fn evidence_said(&self) -> String {
        self.evidence.join("; ")
    }
}

/// Reads look-alikes as the engine answered them; one that cannot be
/// read is left out.
#[must_use]
pub fn read(values: &[Value]) -> Vec<Lookalike> {
    values
        .iter()
        .filter_map(|value| serde_json::from_value(value.clone()).ok())
        .collect()
}

/// Whether the function pointed at changed shape since it was.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct ShapeChange {
    #[serde(default)]
    pub stored: String,
    #[serde(default)]
    pub now: Option<String>,
    #[serde(default)]
    pub changed: bool,
}

/// What is shown of a capability's look-alikes, apart from its ways.
#[derive(Clone, Debug, PartialEq)]
pub struct LooksLike {
    /// "Looks like the sanctioned way: 2 functions".
    pub heading: String,
    /// What they are, and are not.
    pub note: String,
    pub lookalikes: Vec<Lookalike>,
}

/// What a capability's look-alikes are shown as: none where it has
/// none.
#[must_use]
pub fn looks_like(capability: &Capability) -> Option<LooksLike> {
    let lookalikes = read(&capability.lookalikes);
    if lookalikes.is_empty() {
        return None;
    }
    let mut heading = format!(
        "Looks like the sanctioned way: {}",
        count(lookalikes.len() as u64, "function", "functions")
    );
    if capability.lookalikes_more > 0 {
        heading.push_str(&format!(" and {} more", capability.lookalikes_more));
    }
    Some(LooksLike {
        heading,
        note: SUGGESTIONS_ONLY.to_owned(),
        lookalikes,
    })
}

/// What is said where the function a capability was pointed at changed
/// shape since.
#[must_use]
pub fn shape_said(capability: &Capability) -> Option<String> {
    let change = capability
        .fingerprint
        .as_ref()
        .filter(|change| change.changed)?;
    Some(match &change.now {
        Some(now) => format!(
            "The function pointed at changed shape since it was ({} is now {now}): its look-alikes are by what it is now",
            change.stored
        ),
        None => format!(
            "The function pointed at ({}) is not found any more",
            change.stored
        ),
    })
}

/// The edit Confirm makes: `place` among `capability`'s functions.
#[must_use]
pub fn confirm_edit(capability: &str, place: &str) -> Value {
    json!({ "op": "confirm", "capability": capability, "place": place })
}

/// The edit Dismiss makes: `place` among `capability`'s dismissed, not
/// suggested again.
#[must_use]
pub fn dismiss_edit(capability: &str, place: &str) -> Value {
    json!({ "op": "dismiss", "capability": capability, "place": place })
}

/// What is said once one is confirmed or dismissed.
#[must_use]
pub fn decided_said(confirmed: bool, lookalike: &str, capability: &str) -> String {
    if confirmed {
        format!("{lookalike} is a way of {capability} now, pointed at. Taking the census again")
    } else {
        format!("{lookalike} is not suggested for {capability} again. Taking the census again")
    }
}

// MARK: Make This the Sanctioned Way...

/// What `flow.capability_point` is asked, of the caret in `file`.
#[must_use]
pub fn point_args(workspace: u64, file: &str, line: u64, column: u64) -> Value {
    json!({ "workspace": workspace, "file": file, "line": line, "column": column })
}

/// The function pointed at.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Function {
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub function: String,
    #[serde(default)]
    pub place: String,
    #[serde(default)]
    pub at: Place,
}

/// A function's shape, as its fingerprint says it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Shape {
    #[serde(default)]
    pub parameters: Vec<String>,
    #[serde(default)]
    pub returns: bool,
    #[serde(default, rename = "async")]
    pub is_async: bool,
}

/// A function's fingerprint, as far as it is shown.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Print {
    #[serde(default)]
    pub effects_sure: Vec<String>,
    #[serde(default)]
    pub effects_unsure: Vec<String>,
    #[serde(default)]
    pub shape: Shape,
    #[serde(default)]
    pub tokens: u64,
    #[serde(default)]
    pub id: String,
}

/// A way of a capability a function fits, as pointing says it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct FitWay {
    #[serde(default)]
    pub place: String,
    #[serde(default)]
    pub sanctioned: bool,
}

/// A capability a function's effects fit.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Fit {
    pub name: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub quiet: bool,
    #[serde(default)]
    pub sure: bool,
    #[serde(default)]
    pub ways_total: u64,
    #[serde(default)]
    pub ways: Vec<FitWay>,
}

impl Fit {
    /// What a person calls it.
    #[must_use]
    pub fn called(&self) -> &str {
        if self.title.is_empty() {
            &self.name
        } else {
            &self.title
        }
    }
}

/// What `flow.capability_point` says.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Pointed {
    #[serde(default)]
    pub capabilities: u64,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub started: bool,
    #[serde(default)]
    pub function: Function,
    #[serde(default)]
    pub fingerprint: Print,
    #[serde(default)]
    pub trivial: bool,
    #[serde(default)]
    pub fits: Vec<Fit>,
    #[serde(default)]
    pub named_by: Vec<String>,
    #[serde(default)]
    pub lookalikes: Vec<Value>,
    #[serde(default)]
    pub more: u64,
}

/// What Make This the Sanctioned Way... offers for a function.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    /// "Make round_money the Sanctioned Way".
    pub heading: String,
    /// What the function looks like.
    pub looks: String,
    /// What is like it, first: "Looks like it: 2 functions".
    pub lookalikes_heading: String,
    pub lookalikes: Vec<Lookalike>,
    /// What it fits, and whether a capability names it already.
    pub fits: Vec<String>,
    /// The capability it would be sanctioned in, where its effects fit
    /// one that is not quiet: the engine's own choice.
    pub fit: Option<Fit>,
    /// What a capability of its own would be called, to start from.
    pub name: String,
}

/// The words a function's name is made of, in lower case:
/// `roundMoney` and `round_money` are "round money".
fn words_of(name: &str) -> Vec<String> {
    let last = name.rsplit(['.', ':']).next().unwrap_or(name);
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut previous_lower = false;
    for character in last.chars() {
        if !character.is_alphanumeric() {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            previous_lower = false;
            continue;
        }
        if character.is_uppercase() && previous_lower && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        previous_lower = character.is_lowercase() || character.is_ascii_digit();
        word.extend(character.to_lowercase());
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// A capability's name from words: lower-case words with hyphens
/// between, as the engine takes it. None where nothing is left.
#[must_use]
pub fn name_of(words: &str) -> Option<String> {
    let name = words_of(words).join("-");
    (!name.is_empty()).then_some(name)
}

impl Pointed {
    /// The capability it would be sanctioned in, as
    /// `flow.capability_define` chooses: the first it fits that is not
    /// quiet.
    #[must_use]
    pub fn fit(&self) -> Option<&Fit> {
        self.fits.iter().find(|fit| !fit.quiet)
    }

    /// What is offered for it.
    #[must_use]
    pub fn offer(&self) -> Offer {
        let name = &self.function.function;
        let print = &self.fingerprint;
        let shape = &print.shape;
        let mut looks = vec![format!("{}({})", name, shape.parameters.join(", "))];
        if shape.is_async {
            looks.push("async".to_owned());
        }
        looks.push(
            if shape.returns {
                "hands a value back"
            } else {
                "hands nothing back"
            }
            .to_owned(),
        );
        let effects: Vec<String> = print
            .effects_sure
            .iter()
            .cloned()
            .chain(
                print
                    .effects_unsure
                    .iter()
                    .map(|effect| format!("{effect} (not sure)")),
            )
            .collect();
        looks.push(if effects.is_empty() {
            "reaches no effect".to_owned()
        } else {
            format!("reaches {}", effects.join(", "))
        });
        let lookalikes = read(&self.lookalikes);
        let lookalikes_heading = if self.trivial {
            "Too small to compare: a function this short has no look-alikes".to_owned()
        } else if lookalikes.is_empty() {
            "Nothing in the folder looks like it".to_owned()
        } else {
            let mut said = format!(
                "Looks like it: {}",
                count(lookalikes.len() as u64, "function", "functions")
            );
            if self.more > 0 {
                said.push_str(&format!(" and {} more", self.more));
            }
            said.push_str(". Suggestions only: never counted, never blocking");
            said
        };
        let mut fits: Vec<String> = self
            .fits
            .iter()
            .map(|fit| {
                format!(
                    "Its effects fit {} ({}{}){}",
                    fit.called(),
                    count(fit.ways_total, "way", "ways"),
                    if fit.sure { "" } else { ", not sure" },
                    if fit.quiet {
                        ": everywhere by nature, not offered"
                    } else {
                        ""
                    }
                )
            })
            .collect();
        if !self.named_by.is_empty() {
            fits.push(format!("Already named by {}", self.named_by.join(", ")));
        }
        Offer {
            heading: format!("Make {name} the Sanctioned Way"),
            looks: looks.join(DOT),
            lookalikes_heading,
            lookalikes,
            fits,
            fit: self.fit().cloned(),
            name: name_of(name).unwrap_or_default(),
        }
    }

    /// What `flow.capability_define` is asked to make it the sanctioned
    /// way: of the capability it fits (`new` false, `name` that
    /// capability's), or of a capability of the folder's own called
    /// `name`, with `title` and `does` where said.
    #[must_use]
    pub fn define_args(
        &self,
        workspace: u64,
        name: &str,
        title: &str,
        does: &str,
        new: bool,
    ) -> Value {
        let mut args = json!({
            "workspace": workspace,
            "capabilities": self.capabilities,
            "name": name,
            "file": self.function.file,
            "function": self.function.function,
            "new": new,
        });
        if !title.trim().is_empty() {
            args["title"] = json!(title.trim());
        }
        if !does.trim().is_empty() {
            args["does"] = json!(does.trim());
        }
        args
    }
}

/// What is said once `flow.capability_define` answered.
#[must_use]
pub fn defined_said(answer: &Value) -> String {
    let text = |key: &str| answer.get(key).and_then(Value::as_str).unwrap_or_default();
    let (place, capability) = (text("place"), text("capability"));
    let mut said = match text("did") {
        "sanctioned" => format!("{place} is the sanctioned way of {capability}"),
        "defined" => format!(
            "{place} is the sanctioned way of {capability}, a capability of the folder's own, by its fingerprint {}",
            text("fingerprint")
        ),
        "pointed" => format!("{place} is pointed at in {capability}, which the folder had"),
        _ => format!("{place} is the sanctioned way of {capability}"),
    };
    if answer.get("written").and_then(Value::as_bool) == Some(false) {
        said.push_str(". It was so already");
    }
    said.push_str(". Nothing is held yet: Make This the One Way in Capabilities holds it");
    if answer.get("waits_for_seal").and_then(Value::as_bool) == Some(true) {
        said.push_str(". It waits for a seal");
    }
    said
}

#[cfg(test)]
mod tests;
