//! What a window's status line says, in the Mac's words
//! (`EditorWindowController.statusLine`, `VersionLabel`, the loading
//! note of `EditorWindowController+Loading.swift`): the version at its
//! left, then what was said, then the document's line ("Ln 12, Col 4
//! 2 cursors   Spaces: 4   UTF-8   LF   Rust") and git's summary of the
//! checkout.

use serde_json::Value;

/// What goes between the parts of a line, as on the Mac
/// (`StatusLine.between`).
pub const BETWEEN: &str = "   ";

/// What the status line says of a file being read starts with this.
pub const LOADING: &str = "Loading ";

/// "v0.1.15" for version 0.1.15. None for one that is not three
/// numbers (with an optional `-pre` part), which is not shown.
#[must_use]
pub fn version_label(version: &str) -> Option<String> {
    let core = version.split(['-', '+']).next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    let numeric = parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
    numeric.then(|| format!("v{version}"))
}

/// The Mac's word for an encoding the engine names.
#[must_use]
pub fn encoding(word: &str) -> String {
    match word {
        "utf8" => "UTF-8",
        "utf8_bom" => "UTF-8 BOM",
        "utf16_le" => "UTF-16 LE",
        "utf16_be" => "UTF-16 BE",
        "latin1" => "Latin-1",
        other => other,
    }
    .to_owned()
}

/// The Mac's word for a line ending the engine names.
#[must_use]
pub fn line_ending(word: &str) -> String {
    match word {
        "lf" => "LF",
        "crlf" => "CRLF",
        "mixed" => "Mixed",
        other => other,
    }
    .to_owned()
}

/// "Ln 12, Col 4   2 cursors   Spaces: 4   UTF-8   LF   Rust", from
/// `doc.info`'s answer: where the caret is, how many cursors, how much
/// is selected (of one), the indent, the encoding, the line ending, the
/// language, and whether the file is binary or gone from disk.
#[must_use]
pub fn document(info: &Value) -> String {
    let number = |key: &str| info.get(key).and_then(Value::as_u64);
    let word = |key: &str| info.get(key).and_then(Value::as_str);
    let caret = info.get("caret");
    let at = |key: &str| {
        caret
            .and_then(|caret| caret.get(key))
            .and_then(Value::as_u64)
            .unwrap_or(0)
    };
    let mut parts = vec![format!("Ln {}, Col {}", at("line") + 1, at("column") + 1)];
    let cursors = number("cursors").unwrap_or(1);
    if cursors > 1 {
        parts.push(format!("{cursors} cursors"));
    }
    let selection = info.get("selection");
    let end = |key: &str| {
        selection
            .and_then(|selection| selection.get(key))
            .and_then(Value::as_u64)
            .unwrap_or(0)
    };
    if cursors == 1 && end("end") > end("start") {
        parts.push(format!("{} selected", end("end") - end("start")));
    }
    if info.get("indent_tabs").and_then(Value::as_bool) == Some(true) {
        parts.push("Tabs".to_owned());
    } else {
        parts.push(format!("Spaces: {}", number("indent_width").unwrap_or(4)));
    }
    parts.push(encoding(word("encoding").unwrap_or("utf8")));
    parts.push(line_ending(word("line_ending").unwrap_or("lf")));
    if let Some(language) = word("language_title") {
        parts.push(language.to_owned());
    }
    if info.get("binary").and_then(Value::as_bool) == Some(true) {
        parts.push("binary".to_owned());
    }
    if word("disk") == Some("missing") {
        parts.push("deleted on disk".to_owned());
    }
    parts.join(BETWEEN)
}

/// How far the reading of a large file has got, from `doc.info`'s or
/// `doc.loading`'s `loading` (`{read, total}`): 0 to 1. None when it is
/// not being read.
#[must_use]
pub fn loading_fraction(loading: &Value) -> Option<f64> {
    let read = loading.get("read").and_then(Value::as_u64)?;
    let total = loading.get("total").and_then(Value::as_u64);
    Some(match total {
        Some(total) if total > 0 => (read as f64 / total as f64).clamp(0.0, 1.0),
        _ => 0.0,
    })
}

/// "Loading big.log 42%", for a file `name` being read, `fraction` of
/// the way.
#[must_use]
pub fn loading_note(name: &str, fraction: f64) -> String {
    let percent = (fraction.clamp(0.0, 1.0) * 100.0) as u32;
    format!("{LOADING}{name} {percent}%")
}

/// How thick the bar along the top of a pane on a file being read is,
/// in points (`EditorView.loadBarHeight`).
pub const LOAD_BAR_HEIGHT: f64 = 2.0;

/// Where the bar that says how far a load has got is drawn in a view
/// `width` wide: along the top, from the left, as much of the width as
/// has been read (`EditorView.loadBarRect`), as x, y, width, height.
/// None when nothing is loading.
#[must_use]
pub fn load_bar(width: f64, fraction: Option<f64>) -> Option<[f64; 4]> {
    let fraction = fraction?.clamp(0.0, 1.0);
    Some([0.0, 0.0, width.max(0.0) * fraction, LOAD_BAR_HEIGHT])
}

/// "big.log could not be read: why", for a load that failed.
#[must_use]
pub fn load_failed(name: &str, why: &str) -> String {
    format!("{name} could not be read: {why}")
}

/// The right of the line: what is wrong in the file (if anything), the
/// document's line, git's summary (if the file is in a repository),
/// each joined by [`BETWEEN`].
#[must_use]
pub fn rest(problems: &str, document: &str, git: Option<&str>) -> String {
    [Some(problems), Some(document), git]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(BETWEEN)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn info() -> Value {
        json!({
            "caret": {"line": 11, "column": 3},
            "cursors": 1,
            "selection": {"start": 5, "end": 5},
            "indent_tabs": false,
            "indent_width": 4,
            "encoding": "utf8",
            "line_ending": "lf",
            "language_title": "Rust",
            "binary": false,
            "disk": "unchanged",
        })
    }

    #[test]
    fn the_version_is_a_v_and_three_numbers() {
        assert_eq!(version_label("0.1.15").as_deref(), Some("v0.1.15"));
        assert_eq!(
            version_label("1.2.3-beta.1").as_deref(),
            Some("v1.2.3-beta.1")
        );
        assert_eq!(version_label("1.2"), None);
        assert_eq!(version_label(""), None);
        assert_eq!(version_label("1.x.3"), None);
    }

    #[test]
    fn a_plain_document_says_where_the_caret_is_and_what_the_file_is() {
        assert_eq!(
            document(&info()),
            "Ln 12, Col 4   Spaces: 4   UTF-8   LF   Rust"
        );
    }

    #[test]
    fn a_selection_of_one_cursor_is_counted() {
        let mut info = info();
        info["selection"] = json!({"start": 5, "end": 17});
        assert!(document(&info).starts_with("Ln 12, Col 4   12 selected   Spaces: 4"));
        // Of several cursors, only how many.
        info["cursors"] = json!(3);
        assert!(document(&info).starts_with("Ln 12, Col 4   3 cursors   Spaces: 4"));
    }

    #[test]
    fn tabs_encodings_and_endings_are_the_macs_words() {
        let mut info = info();
        info["indent_tabs"] = json!(true);
        info["encoding"] = json!("utf16_le");
        info["line_ending"] = json!("mixed");
        assert_eq!(
            document(&info),
            "Ln 12, Col 4   Tabs   UTF-16 LE   Mixed   Rust"
        );
        for (word, said) in [
            ("utf8_bom", "UTF-8 BOM"),
            ("utf16_be", "UTF-16 BE"),
            ("latin1", "Latin-1"),
        ] {
            assert_eq!(encoding(word), said);
        }
        assert_eq!(line_ending("crlf"), "CRLF");
    }

    #[test]
    fn binary_and_gone_files_say_so_last() {
        let mut info = info();
        info["binary"] = json!(true);
        info["disk"] = json!("missing");
        info["language_title"] = Value::Null;
        assert_eq!(
            document(&info),
            "Ln 12, Col 4   Spaces: 4   UTF-8   LF   binary   deleted on disk"
        );
    }

    #[test]
    fn the_load_bar_runs_along_the_top_as_far_as_was_read() {
        assert_eq!(load_bar(400.0, None), None);
        assert_eq!(load_bar(400.0, Some(0.25)), Some([0.0, 0.0, 100.0, 2.0]));
        assert_eq!(load_bar(400.0, Some(1.5)), Some([0.0, 0.0, 400.0, 2.0]));
        assert_eq!(load_bar(400.0, Some(-1.0)), Some([0.0, 0.0, 0.0, 2.0]));
    }

    #[test]
    fn loading_says_the_name_and_how_far() {
        let loading = json!({"read": 21, "total": 50});
        let fraction = loading_fraction(&loading).unwrap();
        assert_eq!(loading_note("big.log", fraction), "Loading big.log 42%");
        assert_eq!(loading_fraction(&Value::Null), None);
        assert_eq!(
            loading_fraction(&json!({"read": 3, "total": null})),
            Some(0.0)
        );
        assert_eq!(
            load_failed("big.log", "disk full"),
            "big.log could not be read: disk full"
        );
    }

    #[test]
    fn the_rest_leaves_out_what_is_empty() {
        assert_eq!(rest("", "Ln 1, Col 1", None), "Ln 1, Col 1");
        assert_eq!(
            rest("1 error", "Ln 1, Col 1", Some("main, 2 changed")),
            "1 error   Ln 1, Col 1   main, 2 changed"
        );
    }
}
