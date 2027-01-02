//! File and hunk choices for validated buffer edits.
use serde_json::Value;

#[derive(Default)]
/// A proposal received from the local validator.
pub struct Preview {
    /// Changes in validator order. The IDs sent back are one-based.
    pub parts: Vec<Part>,
}

/// One replacement and its decision.
pub struct Part {
    /// Repository-relative file name.
    pub path: String,
    /// One-based source line.
    pub line: u64,
    /// An exact text preview of the replaced fragments.
    pub diff: String,
    /// Undecided until an explicit choice is made.
    pub accepted: Option<bool>,
}

impl Preview {
    /// Validate contiguous hunk identifiers before presenting any controls.
    pub fn read(value: &Value) -> Self {
        let Some(raw) = value["patches"].as_array() else {
            return Self::default();
        };
        let mut parts = Vec::new();
        for (i, p) in raw.iter().enumerate() {
            let (Some(path), Some(line), Some(old), Some(new)) = (
                p["path"].as_str(),
                p["line"].as_u64(),
                p["old"].as_str(),
                p["new"].as_str(),
            ) else {
                return Self::default();
            };
            if p["id"].as_u64() != Some(i as u64 + 1) || path.is_empty() || line == 0 {
                return Self::default();
            }
            let mut diff = String::new();
            for (prefix, block) in [
                ("  ", p["leading"].as_str().unwrap_or("")),
                ("- ", old),
                ("+ ", new),
                ("  ", p["trailing"].as_str().unwrap_or("")),
            ] {
                for text in block.split_inclusive('\n') {
                    diff.push_str(prefix);
                    diff.push_str(text);
                    if !text.ends_with('\n') {
                        diff.push_str(" [no newline]\n");
                    }
                }
            }
            parts.push(Part {
                path: path.into(),
                line,
                diff,
                accepted: None,
            });
        }
        Self { parts }
    }

    /// Only accepted hunk numbers, suitable for the local check.
    pub fn choice(&self) -> String {
        self.parts
            .iter()
            .enumerate()
            .filter(|(_, p)| p.accepted == Some(true))
            .map(|(i, _)| (i + 1).to_string())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Change one decision or every decision for its file.
    pub fn decide(&mut self, index: usize, file: bool, accept: bool) {
        let Some(part) = self.parts.get(index) else {
            return;
        };
        let path = part.path.clone();
        for (i, p) in self.parts.iter_mut().enumerate() {
            if i == index || file && p.path == path {
                p.accepted = Some(accept);
            }
        }
    }
}

impl Part {
    /// Accessible label with decision, path and line.
    pub fn title(&self) -> String {
        let state = match self.accepted {
            None => "Pending",
            Some(true) => "Accepted",
            Some(false) => "Rejected",
        };
        format!("{state}   {}   line {}", self.path, self.line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_explicit_choices_in_the_current_review_are_sent() {
        let patch = |id, path| json!({"id":id,"path":path,"line":1,"old":"before","new":"after"});
        let mut review =
            Preview::read(&json!({"patches":[patch(1,"a"),patch(2,"b"),patch(3,"a")]}));
        assert_eq!(review.choice(), "");
        assert!(review.parts[0].diff.contains("- before"));
        assert!(review.parts[0].diff.contains("+ after"));
        review.decide(2, true, true);
        assert_eq!(review.choice(), "1 3");
        review.decide(0, false, false);
        assert_eq!(review.choice(), "3");
        assert!(
            Preview::read(&json!({"patches":[patch(1,"a"),patch(1,"b")]}))
                .parts
                .is_empty()
        );
    }
}
