//! Window-local progress and recovery.
/// Recent local status messages. Failure slots are independent so a run
/// of indexing updates cannot displace a failure. Never persist these.
#[derive(Default)]
pub struct History {
    failures: Vec<String>,
    notices: Vec<String>,
}

impl History {
    /// Keep a bounded history without duplicating successive updates.
    pub fn record(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let text: String = text.chars().take(2048).collect();
        let lower = text.to_lowercase();
        let list = if [
            "failed",
            "failure",
            "error",
            "could not",
            "denied",
            "no safe edit",
            "blocked",
            "refused",
            "violation",
        ]
        .iter()
        .any(|k| lower.contains(k))
        {
            &mut self.failures
        } else {
            &mut self.notices
        };
        if list.first() == Some(&text) {
            return;
        }
        list.retain(|old| old != &text);
        list.insert(0, text);
        list.truncate(12);
    }
    /// Failures first, then recent messages.
    pub fn entries(&self) -> impl Iterator<Item = &str> {
        self.failures
            .iter()
            .chain(&self.notices)
            .map(String::as_str)
    }
    /// Whether the status line needs an attention indicator.
    pub fn failed(&self) -> bool {
        !self.failures.is_empty()
    }
    /// Forget the current window's history.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn important_messages_survive_new_progress_until_dismissed() {
        let mut items = History::default();
        items.record("Check failed on lib.py");
        for n in 0..60 {
            items.record(&format!("Read {n}"));
        }
        items.record("Read 59");
        assert!(items.entries().any(|s| s == "Check failed on lib.py"));
        assert!(items.entries().count() <= 24);
        items.clear();
        assert!(items.entries().next().is_none());
    }
}
