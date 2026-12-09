//! The breaks a person has accepted: `.drift/accepted.toml`, kept with
//! the code. Each is known by its fingerprint, with who accepted it,
//! when, and why; an accepted break never blocks.
//!
//! ```toml
//! [[accepted]]
//! fingerprint = "3f0c2a9b81d4e677"
//! requirement = "Logins are checked"   # for a person reading it
//! by = "Ada"
//! at = 2026-12-09T10:00:00Z            # or a string
//! why = "search is public"
//! where = "app/db.py:12"               # for a person reading it
//! ```
//!
//! It is read forgivingly: only `fingerprint` is needed, and a word
//! this does not know is let be. A file that is not TOML, or an entry
//! with no fingerprint, cannot be read.

use std::collections::BTreeMap;

use serde::Serialize;

/// Where the file is, in a folder.
pub const ACCEPTED: &str = ".drift/accepted.toml";

/// One accepted break.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Accepted {
    /// The break's fingerprint.
    pub fingerprint: String,
    /// The requirement it breaks, as the file says.
    pub requirement: Option<String>,
    /// Who accepted it.
    pub by: Option<String>,
    /// When, as the file says it (RFC 3339).
    pub at: Option<String>,
    /// Why.
    pub why: Option<String>,
    /// Where it was, for a person reading the file.
    #[serde(rename = "where")]
    pub place: Option<String>,
}

/// Every accepted break, by fingerprint.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AcceptedFile {
    by: BTreeMap<String, Accepted>,
}

fn said(value: Option<&toml::Value>) -> Option<String> {
    match value? {
        toml::Value::String(text) => Some(text.clone()),
        toml::Value::Datetime(when) => Some(when.to_string()),
        other => Some(other.to_string()),
    }
}

impl AcceptedFile {
    /// Reads what the file says.
    ///
    /// # Errors
    ///
    /// When it is not TOML, `accepted` is not a list of tables, or an
    /// entry has no fingerprint as text.
    pub fn parse(text: &str) -> Result<Self, String> {
        let table: toml::Table = toml::from_str(text).map_err(|why| why.message().to_string())?;
        let mut by = BTreeMap::new();
        let Some(entries) = table.get("accepted") else {
            return Ok(Self { by });
        };
        let entries = entries
            .as_array()
            .ok_or("`accepted` is to be a list of [[accepted]] tables")?;
        for (index, entry) in entries.iter().enumerate() {
            let entry = entry
                .as_table()
                .ok_or_else(|| format!("accepted entry {} is not a table", index + 1))?;
            let fingerprint = entry
                .get("fingerprint")
                .and_then(toml::Value::as_str)
                .map(str::trim)
                .filter(|fingerprint| !fingerprint.is_empty())
                .ok_or_else(|| {
                    format!(
                        "accepted entry {} has no fingerprint (as text, in quotes)",
                        index + 1
                    )
                })?
                .to_string();
            by.insert(
                fingerprint.clone(),
                Accepted {
                    fingerprint,
                    requirement: said(entry.get("requirement")),
                    by: said(entry.get("by")),
                    at: said(entry.get("at")),
                    why: said(entry.get("why")),
                    place: said(entry.get("where")),
                },
            );
        }
        Ok(Self { by })
    }

    /// What was accepted of the break of `fingerprint`, if it was.
    #[must_use]
    pub fn get(&self, fingerprint: &str) -> Option<&Accepted> {
        self.by.get(fingerprint)
    }

    /// Every accepted break, in the order of their fingerprints.
    pub fn all(&self) -> impl Iterator<Item = &Accepted> {
        self.by.values()
    }

    /// How many are accepted.
    #[must_use]
    pub fn len(&self) -> usize {
        self.by.len()
    }

    /// Whether none are.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_needs_only_its_fingerprint_and_words_not_known_are_let_be() {
        let file = AcceptedFile::parse(
            "[[accepted]]\nfingerprint = \"abc\"\nat = 2026-12-09\nticket = 7\n\n\
             [[accepted]]\nfingerprint = \"def\"\nby = \"Ada\"\nwhy = \"later\"\nwhere = \"a.py:3\"\n",
        )
        .unwrap();
        assert_eq!(file.len(), 2);
        assert_eq!(file.get("abc").unwrap().at.as_deref(), Some("2026-12-09"));
        assert_eq!(file.get("def").unwrap().place.as_deref(), Some("a.py:3"));
        assert!(AcceptedFile::parse("").unwrap().is_empty());
    }

    #[test]
    fn what_cannot_be_read_says_why() {
        assert!(AcceptedFile::parse("[[accepted]\n").is_err());
        assert!(AcceptedFile::parse("accepted = 3\n").is_err());
        assert!(
            AcceptedFile::parse("[[accepted]]\nfingerprint = 3\n")
                .unwrap_err()
                .contains("fingerprint")
        );
        assert!(AcceptedFile::parse("[[accepted]]\nby = \"Ada\"\n").is_err());
    }
}
