//! Rendering hints only. The complete original response must still pass
//! the ordinary parser and policy checks before it can become a change.
use crate::{diagnostics::Locations, emit};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// Summary-only clients receive metadata. A host can opt into a separate,
/// local display field with the snapshot or output already held by this task.
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(crate) enum Activity {
    Summary(bool),
    Inspect {
        details: bool,
        #[serde(default)]
        actions: bool,
    },
}

impl Default for Activity {
    fn default() -> Self {
        Self::Summary(false)
    }
}

impl Activity {
    pub fn actions(self) -> bool {
        matches!(
            self,
            Self::Inspect {
                details: true,
                actions: true
            }
        )
    }

    fn result(self, event: Value, text: &str, locations: Locations) {
        if self.actions() {
            emit(
                &json!({"activity":event, "activity_detail":text, "activity_locations":locations.into_values()}),
            );
        } else {
            self.detail(event, text);
        }
    }

    pub fn send(self, event: Value) {
        if !matches!(self, Self::Summary(false)) {
            emit(&json!({"activity":event}));
        }
    }

    fn detail(self, event: Value, text: &str) {
        if matches!(self, Self::Inspect { details: true, .. }) {
            emit(&json!({"activity":event,"activity_detail":text}));
        } else {
            self.send(event);
        }
    }

    pub fn context(self, files: &[drift_chat::Context]) {
        for file in files {
            self.snapshot("context", &file.path, &file.text);
        }
    }

    pub fn reading(self, path: &str) {
        self.send(json!({"kind":"read","state":"running","path":path}));
    }

    pub fn snapshot(self, kind: &str, path: &str, text: &str) {
        self.detail(json!({"kind":kind,"state":"done","path":path}), text);
    }

    pub fn selection(self, path: &str, first: usize, last: usize, text: &str) {
        if matches!(self, Self::Inspect { details: true, .. }) {
            self.detail(
                json!({"kind":"selection","path":path,"state":"done","first":first,"last":last}),
                text,
            );
        }
    }

    pub fn rules<'a>(self, files: impl Iterator<Item = &'a String>, target: &str) {
        self.send(json!({"kind":"rules","state":"running","files":files.collect::<Vec<_>>(),"target":target}));
    }

    /// Use the same locations and approved alternatives for both kinds
    /// of review. Workspace tasks also use this log in their confirmation.
    pub fn checked<'a>(
        self,
        result: &Value,
        summary: &str,
        source: impl Fn(&str) -> Option<&'a str>,
    ) -> String {
        let mut locations = Locations::default();
        let mut log = summary.to_owned();
        for finding in result["findings"].as_array().into_iter().flatten() {
            let path = finding["path"].as_str().unwrap_or("?");
            log.push('\n');
            let label = format!("{}:{}", path, finding["line"]);
            if self.actions()
                && let Some(line) = finding["line"].as_u64()
                && let Some(text) = source(path)
            {
                locations.add(&log, &label, path, line as usize, text);
            }
            let _ = write!(
                log,
                "{label}  ·  {}",
                finding["rule"].as_str().unwrap_or("Project rule")
            );
            for place in finding["alternatives"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
            {
                let _ = write!(log, "\n  Use {place}");
            }
        }
        self.result(
            json!({"kind":"rules","state":if result["passed"] == true {"passed"} else {"failed"}}),
            &log,
            locations,
        );
        log
    }

    pub fn command(self, target: &str, state: &str) {
        self.send(json!({"kind":"command","state":state,"target":target}));
    }

    pub fn output(self, target: &str, state: &str, output: &str, locations: Locations) {
        self.result(
            json!({"kind":"command","state":state,"target":target}),
            output,
            locations,
        );
    }
}

pub fn frame(path: &str, original: &str, old: &str, new: &str, kind: &str) -> Option<Value> {
    let at = if old.is_empty() {
        0
    } else {
        original.find(old)?
    };
    let first = original[..at].bytes().filter(|&c| c == b'\n').count() + 1;
    let start = original[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = at + old.len();
    let end = if old.ends_with('\n') && (new.ends_with('\n') || (new.is_empty() && start == at)) {
        end
    } else {
        original[end..]
            .find('\n')
            .map_or(original.len(), |i| end + i)
    };
    let before = original[..start].lines().rev().take(12).collect::<Vec<_>>();
    let tail = if original[..end].ends_with('\n') && old.ends_with('\n') {
        &original[end..]
    } else {
        original[end..]
            .strip_prefix('\n')
            .unwrap_or(&original[end..])
    };
    let mut rows = Vec::new();
    for (i, line) in before.iter().rev().enumerate() {
        rows.push(json!([first - before.len() + i, " ", line]));
    }
    for (i, line) in original[start..end].lines().take(500).enumerate() {
        rows.push(json!([first + i, "-", line]));
    }
    let inserted = format!(
        "{}{}{}",
        &original[start..at],
        new,
        &original[at + old.len()..end]
    );
    let count = inserted.lines().count();
    for (i, line) in inserted.lines().enumerate().skip(count.saturating_sub(500)) {
        rows.push(json!([first + i, "+", line]));
    }
    let focus = rows.len().saturating_sub(1);
    for (i, line) in tail.lines().take(10).enumerate() {
        rows.push(json!([first + count + i, " ", line]));
    }
    Some(json!({"path":path,"kind":kind,"rows":rows,"focus":focus,"line":first}))
}

fn read_frame(path: &str, text: &str, kind: &str) -> Value {
    let rows: Vec<_> = text
        .lines()
        .take(60)
        .enumerate()
        .map(|(i, s)| json!([i + 1, " ", s]))
        .collect();
    json!({"path":path,"kind":kind,"rows":rows,"focus":0})
}
pub fn reading(path: &str, text: &str) {
    emit(&json!({"live":read_frame(path,text,"Reading")}));
}

#[derive(Default)]
pub struct Stream {
    last: Option<Instant>,
    shown: Option<Value>,
    finished: usize,
}
impl Stream {
    pub fn update(&mut self, raw: &str, sources: &BTreeMap<String, String>, complete: bool) {
        if raw.len() > 256 * 1024
            || (!complete
                && self
                    .last
                    .is_some_and(|t| t.elapsed() < Duration::from_millis(80)))
        {
            return;
        }
        self.last = Some(Instant::now());
        let Some(value) = partial(raw) else {
            return;
        };
        let Some(changes) = value.as_array().or_else(|| value["changes"].as_array()) else {
            return;
        };
        if changes.len() > 64 {
            return;
        }
        // A provider may batch multiple complete operations in one event.
        // Emit each changed region once and follow only the unfinished one.
        for (index, op) in changes.iter().enumerate().skip(self.finished) {
            if let Some(mut v) = region(op, sources) {
                // A partial array has no reliable total. Use the ordinal and
                // original source location, never a percentage or save claim.
                let operation = op["op"].as_str().unwrap_or("edit");
                v["operation"] = json!(operation);
                if operation == "move" {
                    v["to"] = op["to"].clone();
                }
                v["note"] = json!(note(operation));
                let line = v["line"]
                    .as_u64()
                    .map(|n| format!(" · L{n}"))
                    .unwrap_or_default();
                v["kind"] = json!(format!(
                    "{} · {}{line}",
                    index + 1,
                    v["kind"].as_str().unwrap_or_default()
                ));
                if self.shown.as_ref() != Some(&v) {
                    emit(&json!({"live":v}));
                    self.shown = Some(v);
                }
                if index + 1 < changes.len() {
                    self.finished = index + 1;
                }
            }
        }
    }
}

fn partial(raw: &str) -> Option<Value> {
    let raw = raw.trim_start();
    let raw = raw
        .strip_prefix("\x60\x60\x60json")
        .unwrap_or(raw)
        .trim_start();
    let raw = raw.trim_end().strip_suffix("\x60\x60\x60").unwrap_or(raw);
    let suffix = if raw.starts_with('[') { "]" } else { "]}" };
    ["", suffix, &format!("}}{suffix}"), &format!("\"}}{suffix}")]
        .iter()
        .find_map(|ending| serde_json::from_str(&format!("{raw}{ending}")).ok())
}

/// What a proposed operation has not done yet, in a line for the shells
/// to show with it: the lines stand over a tab that is something else.
fn note(op: &str) -> &'static str {
    match op {
        "create" => {
            "Preview of a new file, not saved yet. Your open tabs are unchanged. The project tree updates after Apply to Disk."
        }
        "move" => "Preview of a move, not moved yet. The project tree updates after Apply to Disk.",
        "delete" => {
            "Preview of a removal, not removed yet. The project tree updates after Apply to Disk."
        }
        _ => "Preview of a proposed change, not applied yet.",
    }
}

fn region(op: &Value, sources: &BTreeMap<String, String>) -> Option<Value> {
    let name = op["path"].as_str()?;
    if !crate::workspace::files::safe(name) {
        return None;
    }
    let source = sources.get(name).map(String::as_str);
    match op["op"].as_str().unwrap_or("edit") {
        "create" => frame(name, "", "", op["text"].as_str()?, "Creating"),
        "edit" => frame(
            name,
            source?,
            op["old"].as_str()?,
            op["new"].as_str()?,
            "Editing",
        ),
        "delete" => frame(name, source?, source?, "", "Removing"),
        "move" => {
            let to = op["to"].as_str()?;
            if !crate::workspace::files::safe(to) {
                return None;
            }
            Some(read_frame(name, source?, &format!("Moving to {to}")))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follows_incomplete_replacements_without_inventing_source() {
        let sources = BTreeMap::from([("f.py".to_owned(), "one\nname = 'é'\nend\n".to_owned())]);
        let part = r#"{"plan":"Edit","changes":[{"op":"edit","path":"f.py","old":"é","new":"🦀 "#;
        let value = partial(part).unwrap();
        let preview = region(&value["changes"][0], &sources).unwrap();
        assert_eq!(preview["focus"], 2);
        assert_eq!(
            preview["rows"],
            json!([
                [1, " ", "one"],
                [2, "-", "name = 'é'"],
                [2, "+", "name = '🦀 '"],
                [3, " ", "end"]
            ])
        );
        assert!(partial(&format!("{part}\\")).is_none());
        assert!(region(&json!({"path":"unknown","old":"x","new":"Y"}), &sources).is_none());
        let v = partial(r#"[{"path":"f.py","old":"one\n","new":"a\nb\n"}"#).unwrap();
        let preview = region(&v[0], &sources).unwrap();
        assert_eq!(preview["rows"][3], json!([3, " ", "name = 'é'"]));
        assert_eq!(
            frame("file", "a\n\nb", "a\n", "c\n", "Editing").unwrap()["rows"][2],
            json!([2, " ", ""])
        );
    }
}
