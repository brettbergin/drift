//! Set Language (`view.language`): the list a document's language is
//! chosen from, as the Mac's `languageItems`: Automatic first, then
//! every language there is a pack for, by title, the document's own
//! marked as current.

use serde_json::Value;

/// One row of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// What the row says: `Rust`, or `Automatic`.
    pub title: String,
    /// Beside it, dimmer.
    pub detail: String,
    /// The pack's name to put the document in; `None` for Automatic,
    /// which goes by the file's name and first lines.
    pub language: Option<String>,
}

/// The rows, from `syntax.languages`' answer, with `current` the
/// document's language (`doc.info`'s `language`) if it has one.
#[must_use]
pub fn choices(answer: &Value, current: Option<&str>) -> Vec<Choice> {
    let mut languages: Vec<(String, String)> = answer
        .get("languages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|language| {
            let name = language.get("name")?.as_str()?.to_owned();
            let title = language
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or(&name)
                .to_owned();
            Some((name, title))
        })
        .collect();
    languages.sort_by(|a, b| {
        a.1.to_lowercase()
            .cmp(&b.1.to_lowercase())
            .then_with(|| a.0.cmp(&b.0))
    });
    let mut rows = vec![Choice {
        title: "Automatic".to_owned(),
        detail: "by the file's name and first lines".to_owned(),
        language: None,
    }];
    rows.extend(languages.into_iter().map(|(name, title)| Choice {
        detail: if Some(name.as_str()) == current {
            "current".to_owned()
        } else {
            String::new()
        },
        title,
        language: Some(name),
    }));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn automatic_comes_first_then_the_packs_by_title() {
        let answer = json!({ "languages": [
            { "name": "rust", "title": "Rust" },
            { "name": "c", "title": "C" },
            { "name": "markdown", "title": "markdown" },
        ]});
        let rows = choices(&answer, Some("rust"));
        let titles: Vec<&str> = rows.iter().map(|row| row.title.as_str()).collect();
        assert_eq!(titles, ["Automatic", "C", "markdown", "Rust"]);
        assert_eq!(rows[0].language, None);
        assert_eq!(rows[3].language.as_deref(), Some("rust"));
        assert_eq!(rows[3].detail, "current");
        assert_eq!(rows[1].detail, "");
    }

    #[test]
    fn with_no_packs_there_is_still_automatic() {
        let rows = choices(&json!({}), None);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "Automatic");
    }
}
