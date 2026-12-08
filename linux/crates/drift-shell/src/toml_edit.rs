//! Changes one value of a TOML file as text, and leaves the rest of the
//! file as it is written: its comments, its order, its blank lines. The
//! Linux twin of the Mac's `TOMLEdit.swift`: how the Settings window
//! writes drift's files, so that a file kept by hand stays the file its
//! owner wrote.

use crate::toml::{Document, Value};

/// `text` with the value at `path` (a table's name and a key, joined with
/// dots, as `Document` names an entry) set to `value`, or taken out when
/// `value` is `None`.
///
/// A value that is there is written over where it is, and whatever follows
/// it on its line (a comment) stays. One that is not is put at the end of
/// the table it belongs to: the table with the longest name that starts the
/// path, or a new table, at the end of the file, named for all of the path
/// but its last part. Taking out a table's last value takes the table's
/// line out too.
#[must_use]
pub fn set(path: &str, value: Option<&Value>, text: &str) -> String {
    let mut lines = split(text);
    let file = Document::parse(text);
    if let Some(entry) = file.entries.iter().find(|entry| entry.path == path) {
        let first = entry.line - 1;
        let Some(extent) = (first < lines.len())
            .then(|| value_extent(&lines, first))
            .flatten()
        else {
            return text.to_owned();
        };
        if let Some(value) = value {
            let head = &lines[first][..extent.value_start];
            let tail = &lines[extent.last_line][extent.value_end..];
            let joined = format!("{head}{}{tail}", value.written());
            lines.splice(first..=extent.last_line, [joined]);
        } else {
            lines.drain(first..=extent.last_line);
            remove_empty_table(&mut lines, first);
        }
        return lines.join("\n");
    }
    let Some(value) = value else {
        return text.to_owned();
    };
    let parts: Vec<String> = path.split('.').map(str::to_owned).collect();
    if parts.iter().any(String::is_empty) {
        return text.to_owned();
    }
    let line_for = |key: &[String]| {
        format!(
            "{} = {}",
            key.iter()
                .map(|part| written_key(part))
                .collect::<Vec<_>>()
                .join("."),
            value.written()
        )
    };

    // The table that is there and names the most of the path.
    let headers = headers(&lines);
    let home = headers
        .iter()
        .filter(|(_, name)| {
            !name.is_empty() && name.len() < parts.len() && parts[..name.len()] == name[..]
        })
        .max_by_key(|(_, name)| name.len());
    if let Some((home_line, name)) = home {
        let end = headers
            .iter()
            .find(|(line, _)| line > home_line)
            .map_or(lines.len(), |(line, _)| *line);
        let mut at = end;
        while at > home_line + 1 && is_blank(&lines[at - 1]) {
            at -= 1;
        }
        lines.insert(at, line_for(&parts[name.len()..]));
        return lines.join("\n");
    }
    if parts.len() == 1 {
        // A key that is in no table goes above the first table.
        let end = headers.first().map_or(lines.len(), |(line, _)| *line);
        let mut at = end;
        while at > 0 && is_blank(&lines[at - 1]) {
            at -= 1;
        }
        lines.insert(at, line_for(&parts));
        if at == end && (end + 1 < lines.len() || !headers.is_empty()) {
            lines.insert(at + 1, String::new());
        }
        let mut joined = lines.join("\n");
        if !joined.ends_with('\n') {
            joined.push('\n');
        }
        return joined;
    }
    // A table of its own, at the end.
    while lines.last().is_some_and(|last| is_blank(last)) {
        lines.pop();
    }
    if !lines.is_empty() {
        lines.push(String::new());
    }
    let table = &parts[..parts.len() - 1];
    lines.push(format!(
        "[{}]",
        table
            .iter()
            .map(|part| written_key(part))
            .collect::<Vec<_>>()
            .join(".")
    ));
    lines.push(line_for(&parts[parts.len() - 1..]));
    lines.push(String::new());
    lines.join("\n")
}

fn split(text: &str) -> Vec<String> {
    text.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).to_owned())
        .collect()
}

fn is_blank(line: &str) -> bool {
    line.chars().all(|c| matches!(c, ' ' | '\t' | '\r'))
}

fn trimmed(line: &str) -> &str {
    line.trim_start_matches([' ', '\t'])
}

/// A key as a file writes it: bare if it can be, else in quotes.
fn written_key(key: &str) -> String {
    let bare = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if bare {
        key.to_owned()
    } else {
        Value::String(key.to_owned()).written()
    }
}

/// Every line that starts a table or an array of tables, with the table's
/// name in parts; an array of tables has none, so nothing is put in it.
fn headers(lines: &[String]) -> Vec<(usize, Vec<String>)> {
    let mut found = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let line = trimmed(&lines[index]);
        if line.starts_with("[[") {
            found.push((index, Vec::new()));
        } else if let Some(rest) = line.strip_prefix('[') {
            found.push((index, key_parts(rest).unwrap_or_default()));
        } else if let Some(extent) = value_extent(lines, index) {
            // A value may go on over lines that start with a bracket.
            index = extent.last_line;
        }
        index += 1;
    }
    found
}

/// `first.second."third part"` up to a `]` or `=`, in parts.
fn key_parts(text: &str) -> Option<Vec<String>> {
    let mut parts = Vec::new();
    let mut rest = text;
    loop {
        rest = trimmed(rest);
        let first = rest.chars().next()?;
        if first == '"' || first == '\'' {
            let mut chars = rest[1..].char_indices();
            let mut part = String::new();
            let mut closed = None;
            while let Some((at, c)) = chars.next() {
                if c == first {
                    closed = Some(at + 2);
                    break;
                }
                if c == '\\' && first == '"' {
                    if let Some((_, next)) = chars.next() {
                        part.push(next);
                    }
                } else {
                    part.push(c);
                }
            }
            parts.push(part);
            rest = &rest[closed?..];
        } else {
            let length = rest.find([' ', '\t', '.', ']', '=']).unwrap_or(rest.len());
            if length == 0 {
                return None;
            }
            parts.push(rest[..length].to_owned());
            rest = &rest[length..];
        }
        rest = trimmed(rest);
        match rest.strip_prefix('.') {
            Some(after) => rest = after,
            None => return Some(parts),
        }
    }
}

/// Where the value of the key on line `first` is, in bytes.
struct Extent {
    value_start: usize,
    last_line: usize,
    value_end: usize,
}

/// Where the value of the key on line `first` is: where it starts on that
/// line, and the line and place it ends at. `None` if the line is not a key
/// and a value.
fn value_extent(lines: &[String], first: usize) -> Option<Extent> {
    let line = &lines[first];
    // The `=`, which a key in quotes may hold one of.
    let mut quote: Option<char> = None;
    let mut equals = None;
    let mut chars = line.char_indices();
    while let Some((at, c)) = chars.next() {
        if let Some(open) = quote {
            if c == '\\' && open == '"' {
                chars.next();
            } else if c == open {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
        } else if c == '#' {
            return None;
        } else if c == '=' {
            equals = Some(at);
            break;
        }
    }
    let equals = equals?;
    let after = &line[equals + 1..];
    let start = equals + 1 + (after.len() - trimmed(after).len());
    if start >= line.len() {
        return None;
    }

    // To the end of the value: of a string, of a word, or of an array,
    // which may go on over lines.
    let mut current = first;
    let mut from = start;
    let mut depth = 0i32;
    quote = None;
    loop {
        let text = &lines[current];
        let mut chars = text[from..].char_indices().map(|(at, c)| (at + from, c));
        while let Some((at, c)) = chars.next() {
            if let Some(open) = quote {
                if c == '\\' && open == '"' {
                    chars.next();
                } else if c == open {
                    quote = None;
                    if depth == 0 {
                        return Some(Extent {
                            value_start: start,
                            last_line: current,
                            value_end: at + 1,
                        });
                    }
                }
            } else if c == '"' || c == '\'' {
                quote = Some(c);
            } else if c == '[' {
                depth += 1;
            } else if c == ']' {
                depth -= 1;
                if depth <= 0 {
                    return Some(Extent {
                        value_start: start,
                        last_line: current,
                        value_end: at + 1,
                    });
                }
            } else if c == '#' {
                if depth == 0 {
                    return Some(Extent {
                        value_start: start,
                        last_line: current,
                        value_end: at,
                    });
                }
                break;
            } else if depth == 0 && (c == ' ' || c == '\t') {
                return Some(Extent {
                    value_start: start,
                    last_line: current,
                    value_end: at,
                });
            }
        }
        // A string does not go on over a line; an array does.
        if depth <= 0 || quote.is_some() || current + 1 >= lines.len() {
            return Some(Extent {
                value_start: start,
                last_line: current,
                value_end: text.len(),
            });
        }
        current += 1;
        from = 0;
    }
}

/// Takes out the table whose last value was on line `index`, if that left
/// it with nothing: its line, and the blank lines under it.
fn remove_empty_table(lines: &mut Vec<String>, index: usize) {
    let mut below = index;
    while below < lines.len() && is_blank(&lines[below]) {
        below += 1;
    }
    let ends_table = below == lines.len() || trimmed(&lines[below]).starts_with('[');
    let Some(above) = (0..index).rev().find(|&at| !is_blank(&lines[at])) else {
        return;
    };
    if !ends_table {
        return;
    }
    let header = trimmed(&lines[above]);
    if header.starts_with('[') && !header.starts_with("[[") {
        lines.drain(above..below);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string(text: &str) -> Value {
        Value::String(text.to_owned())
    }

    #[test]
    fn a_value_is_written_over_in_place_keeping_its_comment() {
        let text = "# mine\n[appearance]\nfont_size = 14 # big\ncursor = \"bar\"\n";
        let out = set("appearance.font_size", Some(&Value::Integer(16)), text);
        assert_eq!(
            out,
            "# mine\n[appearance]\nfont_size = 16 # big\ncursor = \"bar\"\n"
        );
    }

    #[test]
    fn a_new_value_goes_at_the_end_of_its_table() {
        let text = "[editor]\nsoft_wrap = true\n\n[git]\nenabled = true\n";
        let out = set("editor.x", Some(&Value::Boolean(false)), text);
        assert_eq!(
            out,
            "[editor]\nsoft_wrap = true\nx = false\n\n[git]\nenabled = true\n"
        );
    }

    #[test]
    fn a_value_with_no_table_gets_one_at_the_end() {
        let out = set("appearance.theme_dark", Some(&string("Nord")), "");
        assert_eq!(out, "[appearance]\ntheme_dark = \"Nord\"\n");
        let again = set("editor.soft_wrap", Some(&Value::Boolean(true)), &out);
        assert_eq!(
            again,
            "[appearance]\ntheme_dark = \"Nord\"\n\n[editor]\nsoft_wrap = true\n"
        );
        assert_eq!(
            Document::parse(&again).get("appearance.theme_dark"),
            Some(&string("Nord"))
        );
    }

    #[test]
    fn taking_out_the_last_value_takes_out_the_table() {
        let text = "[appearance]\ntheme_dark = \"Nord\"\n\n[editor]\nsoft_wrap = true\n";
        let out = set("appearance.theme_dark", None, text);
        assert_eq!(out, "[editor]\nsoft_wrap = true\n");
        assert_eq!(set("nothing.here", None, text), text);
    }

    #[test]
    fn arrays_over_lines_are_replaced_whole() {
        let text = "[appearance]\nfont_family = [\n  \"A\", # first\n  \"B\",\n]\nfont_size = 12\n";
        let out = set(
            "appearance.font_family",
            Some(&Value::Array(vec![string("C")])),
            text,
        );
        assert_eq!(out, "[appearance]\nfont_family = [\"C\"]\nfont_size = 12\n");
    }

    #[test]
    fn keys_that_need_quotes_get_them() {
        let out = set("servers.a b.command", Some(&string("x")), "");
        assert_eq!(out, "[servers.\"a b\"]\ncommand = \"x\"\n");
        assert_eq!(
            Document::parse(&out).get("servers.a b.command"),
            Some(&string("x"))
        );
    }
}
