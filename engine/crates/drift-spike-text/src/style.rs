//! A stand-in for syntax highlighting: enough colored runs per line to make
//! the render loop do the work it will do for real. It knows no language.
//! tree-sitter replaces it in M3.

/// What a run of text is, which the shell maps to a color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum StyleKind {
    /// A word from a short fixed list.
    Keyword = 1,
    /// A double-quoted or single-quoted string, quotes included.
    String = 2,
    /// A run of ASCII digits not attached to a word.
    Number = 3,
    /// From `#` or `//` to the end of the line.
    Comment = 4,
}

/// A styled stretch of one line. Offsets are in UTF-16 code units, which is
/// what CoreText attributes count in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct StyleRun {
    /// Offset of the run from the start of the line.
    pub start: u32,
    /// Length of the run.
    pub len: u32,
    /// What the run is.
    pub kind: StyleKind,
}

/// Appends the styled runs of `line` to `out`, in order, never overlapping.
pub fn style_runs(line: &[u8], out: &mut Vec<StyleRun>) {
    let mut at = 0; // bytes into the line
    let mut units = 0u32; // UTF-16 units into the line
    while at < line.len() {
        let byte = line[at];
        let rest = &line[at..];
        let (len, kind) = if byte == b'#' || rest.starts_with(b"//") {
            (rest.len(), Some(StyleKind::Comment))
        } else if byte == b'"' || byte == b'\'' {
            (string_len(rest), Some(StyleKind::String))
        } else if byte.is_ascii_digit() {
            let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
            let word = word_len(rest);
            // "2z" is a word that happens to start with a digit.
            if word > digits {
                (word, None)
            } else {
                (digits, Some(StyleKind::Number))
            }
        } else if is_word(byte) {
            let word = word_len(rest);
            let keyword = KEYWORDS.contains(&&rest[..word]);
            (word, keyword.then_some(StyleKind::Keyword))
        } else {
            (1, None)
        };
        let len_units = utf16_len(&rest[..len]);
        if let Some(kind) = kind {
            out.push(StyleRun {
                start: units,
                len: len_units,
                kind,
            });
        }
        at += len;
        units += len_units;
    }
}

const KEYWORDS: &[&[u8]] = &[
    b"fn", b"let", b"mut", b"pub", b"use", b"struct", b"enum", b"impl", b"return", b"if", b"else",
    b"for", b"while", b"match", b"def", b"class", b"import", b"from", b"func", b"var", b"const",
    b"static", b"async", b"await", b"try", b"catch", b"throw", b"true", b"false", b"None", b"nil",
    b"null", b"self",
];

/// Letters, digits, underscore, and every non-ASCII byte, so a word in any
/// script stays one token.
fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

fn word_len(text: &[u8]) -> usize {
    text.iter().take_while(|&&b| is_word(b)).count()
}

/// Length of the string literal that starts `text`, through its closing
/// quote, or to the end of the line if it is never closed.
fn string_len(text: &[u8]) -> usize {
    let quote = text[0];
    let mut at = 1;
    while at < text.len() {
        match text[at] {
            b'\\' => at += 2,
            byte if byte == quote => return at + 1,
            _ => at += 1,
        }
    }
    text.len()
}

/// How many UTF-16 units `bytes` becomes once decoded, with invalid
/// sequences replaced the way Swift and Rust both replace them. Tokens
/// start and end on ASCII or at a line edge, so a character is never split.
fn utf16_len(bytes: &[u8]) -> u32 {
    if bytes.is_ascii() {
        return bytes.len() as u32;
    }
    String::from_utf8_lossy(bytes).encode_utf16().count() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs(line: &str) -> Vec<(u32, u32, StyleKind)> {
        let mut out = Vec::new();
        style_runs(line.as_bytes(), &mut out);
        out.into_iter()
            .map(|run| (run.start, run.len, run.kind))
            .collect()
    }

    /// The text each run covers, counted in UTF-16 units as the shell will.
    fn covered(line: &str) -> Vec<(String, StyleKind)> {
        let units: Vec<u16> = line.encode_utf16().collect();
        runs(line)
            .into_iter()
            .map(|(start, len, kind)| {
                let slice = &units[start as usize..(start + len) as usize];
                (
                    String::from_utf16(slice).expect("runs fall on character edges"),
                    kind,
                )
            })
            .collect()
    }

    #[test]
    fn plain_text_has_no_runs() {
        assert_eq!(runs(""), []);
        assert_eq!(runs("hello world"), []);
    }

    #[test]
    fn keywords_are_whole_words() {
        assert_eq!(covered("return x"), [("return".into(), StyleKind::Keyword)]);
        assert_eq!(covered("fn main"), [("fn".into(), StyleKind::Keyword)]);
        assert_eq!(covered("returned define"), []);
    }

    #[test]
    fn numbers_stand_alone() {
        assert_eq!(covered("x = 42"), [("42".into(), StyleKind::Number)]);
        assert_eq!(covered("x1 = y2z"), []);
        assert_eq!(
            covered("0 12 345"),
            [
                ("0".into(), StyleKind::Number),
                ("12".into(), StyleKind::Number),
                ("345".into(), StyleKind::Number),
            ]
        );
    }

    #[test]
    fn strings_include_their_quotes() {
        assert_eq!(
            covered(r#"x = "hi there""#),
            [(r#""hi there""#.into(), StyleKind::String)]
        );
        assert_eq!(covered("x = 'a'"), [("'a'".into(), StyleKind::String)]);
    }

    #[test]
    fn an_unclosed_string_runs_to_the_end_of_the_line() {
        assert_eq!(
            covered(r#"x = "open"#),
            [(r#""open"#.into(), StyleKind::String)]
        );
    }

    #[test]
    fn a_backslash_escapes_the_quote_inside_a_string() {
        assert_eq!(
            covered(r#""a\"b" 7"#),
            [
                (r#""a\"b""#.into(), StyleKind::String),
                ("7".into(), StyleKind::Number),
            ]
        );
    }

    #[test]
    fn comments_run_to_the_end_of_the_line() {
        assert_eq!(
            covered("x = 1 # note 2"),
            [
                ("1".into(), StyleKind::Number),
                ("# note 2".into(), StyleKind::Comment),
            ]
        );
        assert_eq!(
            covered("let a; // return 5"),
            [
                ("let".into(), StyleKind::Keyword),
                ("// return 5".into(), StyleKind::Comment),
            ]
        );
    }

    #[test]
    fn comment_markers_inside_strings_do_not_start_comments() {
        assert_eq!(
            covered(r##""# not" 3"##),
            [
                (r##""# not""##.into(), StyleKind::String),
                ("3".into(), StyleKind::Number),
            ]
        );
    }

    #[test]
    fn offsets_count_utf16_units_not_bytes() {
        // U+00E9 is 2 bytes and 1 unit; U+1F600 is 4 bytes and 2 units.
        assert_eq!(runs("\u{e9} 42"), [(2, 2, StyleKind::Number)]);
        assert_eq!(runs("\u{1F600} 42"), [(3, 2, StyleKind::Number)]);
        assert_eq!(
            covered("\u{1F600}\u{e9} return \"\u{e9}\" 7"),
            [
                ("return".into(), StyleKind::Keyword),
                ("\"\u{e9}\"".into(), StyleKind::String),
                ("7".into(), StyleKind::Number),
            ]
        );
    }

    #[test]
    fn bytes_that_are_not_utf8_do_not_panic() {
        let mut out = Vec::new();
        style_runs(b"\xff\xfe 42 \x80", &mut out);
        // Each invalid byte decodes to one replacement character.
        assert_eq!(
            out,
            [StyleRun {
                start: 3,
                len: 2,
                kind: StyleKind::Number
            }]
        );
    }
}
