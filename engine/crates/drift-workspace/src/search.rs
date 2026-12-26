//! Searching a folder's files for text.
//!
//! A search takes the list of the folder's files as it stands and looks
//! through it on several threads, a handful of files at a time. Each
//! thread takes the next handful; what the handfuls find is handed out
//! in the order of the list, not the order they finish in, so results
//! arrive steadily and never jump about. Whoever started the search
//! asks it now and then for what is new, and can call it off.
//!
//! A file is read whole and searched as bytes: plain text by `memchr`'s
//! substring search, anything else by `regex`. Line numbers are worked
//! out only for the lines that match. A match runs from one line into
//! the next only when what is looked for says where a line ends: a line
//! break in the text, or `\n` in a regular expression.
//!
//! What is searched is the file as the editor shows it
//! ([`searchable`]): a byte order mark is not part of its first line, and where every line
//! ends `\r\n`, a line ends once, with `\n`. So a pattern finds in a
//! folder what it finds in a document, and a replace writes the file
//! back with the mark and the line endings it had.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::hash::{DefaultHasher, Hasher};
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use drift_buffer::file::{self, Encoding, FileFormat};
use ignore::overrides::{Override, OverrideBuilder};
use memchr::memmem;
use regex::bytes::{Regex, RegexBuilder};

/// The most matches a search finds unless it is told otherwise.
pub const USUAL_LIMIT: usize = 20_000;
/// A file larger than this is not searched.
const MOST_BYTES: u64 = 64 * 1024 * 1024;
/// A file with a zero byte this near its start is not text.
const LOOKED_AT_FOR_TEXT: usize = 8 * 1024;
/// How many files a thread takes at a time.
const HANDFUL: usize = 16;
/// The most of a line that is kept to show.
const MOST_SHOWN: usize = 300;
/// Of a longer line, how much is shown before its match.
const SHOWN_BEFORE: usize = 60;

/// What to look for, and where.
#[derive(Clone, Debug, Default)]
pub struct Query {
    /// The text, or the regular expression.
    pub pattern: String,
    /// Whether `pattern` is a regular expression.
    pub regex: bool,
    /// Whether a capital is different from its small letter.
    pub case_sensitive: bool,
    /// Whether a match must not be part of a longer word.
    pub whole_word: bool,
    /// Only files these globs fit are searched; all files, if there are
    /// none. A glob with no slash in it fits a name in any folder.
    pub include: Vec<String>,
    /// Files these globs fit are not searched.
    pub exclude: Vec<String>,
    /// What each match would become, to show beside it. In a regular
    /// expression's replacement `$1` is its first group; plain text is
    /// put in as it is.
    pub replacement: Option<String>,
    /// Text that has not been saved, by its file's path from the root:
    /// it is searched in place of what is on disk.
    pub unsaved: HashMap<String, String>,
    /// The most matches to find. 0 is the usual limit.
    pub limit: usize,
    /// In a replace, what is left as it is, by its file's path from
    /// the root: the whole file, for None, or the matches that start
    /// at these places, each a line counted from 0 and where on it in
    /// UTF-16 units, as a [`Hit`] says where it is.
    pub left_out: HashMap<String, Option<Vec<(usize, usize)>>>,
}

/// The inputs that determine which matches are in a preview.
#[derive(PartialEq, Eq)]
struct Criteria {
    pattern: String,
    regex: bool,
    case_sensitive: bool,
    whole_word: bool,
    include: Vec<String>,
    exclude: Vec<String>,
}

impl Query {
    fn criteria(&self) -> Criteria {
        Criteria {
            pattern: self.pattern.clone(),
            regex: self.regex,
            case_sensitive: self.case_sensitive,
            whole_word: self.whole_word,
            include: self.include.clone(),
            exclude: self.exclude.clone(),
        }
    }
}

/// One match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// Its line, counted from 0.
    pub line: usize,
    /// Where on the line it starts, in UTF-16 units.
    pub column: usize,
    /// How long it is, in UTF-16 units.
    pub length: usize,
    /// The line, to show; of a very long line, the part around the
    /// match.
    pub text: String,
    /// Where the match starts in `text`, in UTF-16 units.
    pub text_column: usize,
    /// What the match would become, if a replacement was asked for.
    pub replaced: Option<String>,
    /// Where a match that runs on past its line ends: the line, from 0,
    /// and where on it, in UTF-16 units. None for a match on one line,
    /// which ends `length` after `column`.
    pub end: Option<(usize, usize)>,
}

/// The matches in one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileHits {
    /// The file, by its path from the root.
    pub path: String,
    /// Its matches, in the order of its lines.
    pub hits: Vec<Hit>,
}

/// How far a search has got.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    /// The files with matches found since the place asked from, in the
    /// order of the folder's files.
    pub files: Vec<FileHits>,
    /// Whether the search is over.
    pub done: bool,
    /// Whether it was called off.
    pub cancelled: bool,
    /// Whether it stopped at its limit with more to find.
    pub truncated: bool,
    /// How many files have been looked through.
    pub searched_files: usize,
    /// How many of them had a match.
    pub matched_files: usize,
    /// How many matches there are.
    pub matches: usize,
}

/// A short stand-in for some bytes, to tell later whether they are
/// still the same. It holds only while the engine runs.
fn digest(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write(bytes);
    hasher.finish()
}

/// A stamp of the file at `path`, from `root`: if it is in `unsaved`
/// (text not saved, by path from the root), a digest of that text;
/// otherwise its identity, length and when it was last changed on disk, or that
/// it is gone. Never 0, which stands for a file not searched.
fn stamp(root: &Path, path: &str, unsaved: &HashMap<String, String>) -> u64 {
    let mut hasher = DefaultHasher::new();
    let target;
    let key = if unsaved.is_empty() {
        Cow::Borrowed(path)
    } else {
        target = target_of(&root.join(path));
        buffer_path(root, path, &target, unsaved)
    };
    match unsaved.get(key.as_ref()) {
        Some(text) => {
            hasher.write_u8(1);
            hasher.write(text.as_bytes());
        }
        None => match fs::metadata(root.join(path)) {
            Ok(meta) => {
                hasher.write_u8(2);
                #[cfg(unix)]
                let (device, inode) = (meta.dev(), meta.ino());
                #[cfg(windows)]
                let (device, inode, _) =
                    drift_buffer::win_file::identity(&root.join(path)).unwrap_or_default();
                hasher.write_u64(device);
                hasher.write_u64(inode);
                hasher.write_u64(meta.len());
                if let Ok(when) = meta.modified()
                    && let Ok(since) = when.duration_since(std::time::UNIX_EPOCH)
                {
                    hasher.write_u128(since.as_nanos());
                }
            }
            Err(_) => hasher.write_u8(3),
        },
    }
    hasher.finish().max(1)
}

/// How the pattern is looked for. One is made per search, so the size
/// of the larger variant costs nothing; on x86-64 memchr's `Finder`
/// carries its vector searchers inline and is 288 bytes, which clippy
/// flags there and not on Apple silicon or arm64 Linux.
#[allow(clippy::large_enum_variant)]
enum Matcher {
    /// Plain text, case and all.
    Text(memmem::Finder<'static>),
    /// Anything else.
    Pattern(Regex),
}

/// Something to look for in text, made ready: plain text or a regular
/// expression, with or without regard to case, as a whole word or not.
///
/// A search uses one for a folder's files; the editor uses one for the
/// lines on screen, to pick out what a search found.
pub struct TextPattern {
    matcher: Matcher,
    whole_word: bool,
    /// Whether a match may run on past the end of its line.
    crosses_lines: bool,
}

/// A query made ready to run.
pub(crate) struct Plan {
    pattern: TextPattern,
    /// What each match becomes, and whether `$1` in it means a group.
    replacement: Option<(Vec<u8>, bool)>,
    /// Which files to search, when not all of them.
    only: Option<Override>,
    unsaved: HashMap<String, String>,
    limit: usize,
    /// What a replace leaves as it is ([`Query::left_out`]).
    left_out: HashMap<PathBuf, Option<Vec<(usize, usize)>>>,
}

/// Inspect just the scalar containing this byte. Use the same Unicode
/// word class as regex, including combining marks and connector punctuation.
fn is_word(text: &[u8], at: usize) -> bool {
    let byte = text[at];
    if byte.is_ascii() {
        return byte.is_ascii_alphanumeric() || byte == b'_';
    }
    static WORD: std::sync::LazyLock<Regex> =
        std::sync::LazyLock::new(|| Regex::new(r"^\w").expect("constant word class"));
    let mut start = at;
    while start > at.saturating_sub(3) && text[start] & 0xc0 == 0x80 {
        start -= 1;
    }
    WORD.is_match(&text[start..text.len().min(start + 4)])
}

/// Whether `pattern` says where a line ends: it has a line break in it,
/// or, as a regular expression, `\n`. Only then may a match of it run
/// from one line into the next; `\s` and the like could take a line's
/// end too, but are taken to mean the space on one line.
fn says_line_end(pattern: &str, regex: bool) -> bool {
    if pattern.contains('\n') {
        return true;
    }
    if !regex {
        return false;
    }
    let mut characters = pattern.chars();
    while let Some(character) = characters.next() {
        // What follows a backslash is the one character it escapes, so
        // `\\n` is a backslash and an `n`.
        if character == '\\' && characters.next() == Some('n') {
            return true;
        }
    }
    false
}

/// A line's end as a file may have it: Windows's `\r\n` or `\n`.
const ANY_LINE_END: &str = r"(?:\r?\n)";

/// What goes before a class that lists a line end, so that a Windows
/// line end is taken whole and not a half at a time; a `)` closes it.
const WHOLE_LINE_END_OR: &str = r"(?:\r\n|";

/// `pattern`, a regular expression, with each line end it says (`\n`,
/// or a line break in it) taking a `\r` before it too, so that it
/// matches in text with Windows line endings. A class that lists `\n`
/// takes `\r\n` as one as well; a class that leaves `\n` out leaves
/// `\r` out with it. Either way no half of a line end is matched by
/// itself.
fn either_line_end(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len() + 16);
    // The classes this place is in, the outermost first: whether each
    // leaves out what it lists. Of the outermost, where it starts in
    // `out` and whether a line end is listed in it.
    let mut classes: Vec<bool> = Vec::new();
    let (mut class_at, mut lists_line_end) = (0, false);
    let mut characters = pattern.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\\' => match characters.next() {
                Some('n') => {}
                Some(escaped) => {
                    out.push('\\');
                    out.push(escaped);
                    continue;
                }
                None => {
                    out.push('\\');
                    continue;
                }
            },
            '\n' => {}
            '[' => {
                if classes.is_empty() {
                    (class_at, lists_line_end) = (out.len(), false);
                }
                out.push('[');
                classes.push(characters.next_if_eq(&'^').is_some());
                if classes.last() == Some(&true) {
                    out.push('^');
                }
                // A `]` that comes first is listed, and closes nothing.
                if characters.next_if_eq(&']').is_some() {
                    out.push(']');
                }
                continue;
            }
            ']' => {
                out.push(']');
                if classes.pop() == Some(false) && classes.is_empty() && lists_line_end {
                    out.insert_str(class_at, WHOLE_LINE_END_OR);
                    out.push(')');
                }
                continue;
            }
            _ => {
                out.push(character);
                continue;
            }
        }
        // A line end.
        if classes.is_empty() {
            out.push_str(ANY_LINE_END);
        } else if classes.contains(&true) {
            out.push_str(r"\r\n");
        } else {
            out.push_str(r"\n");
            lists_line_end = true;
        }
    }
    out
}

/// How many UTF-16 units `bytes` is as text; what is not UTF-8 counts
/// as the mark that stands in for it.
fn units(bytes: &[u8]) -> usize {
    String::from_utf8_lossy(bytes).encode_utf16().count()
}

impl TextPattern {
    /// `pattern`, as plain text or (with `regex`) a regular expression.
    ///
    /// # Errors
    ///
    /// If there is nothing to look for, or the regular expression
    /// cannot be read; with the reason.
    pub fn new(
        pattern: &str,
        regex: bool,
        case_sensitive: bool,
        whole_word: bool,
    ) -> Result<Self, String> {
        if pattern.is_empty() {
            return Err("there is nothing to look for".to_string());
        }
        let crosses_lines = says_line_end(pattern, regex);
        let matcher = if !regex && case_sensitive && !crosses_lines {
            Matcher::Text(memmem::Finder::new(pattern.as_bytes()).into_owned())
        } else {
            let pattern = match (regex, crosses_lines) {
                (true, false) => pattern.to_string(),
                (true, true) => either_line_end(pattern),
                (false, false) => regex::escape(pattern),
                (false, true) => pattern
                    .split('\n')
                    .map(regex::escape)
                    .collect::<Vec<_>>()
                    .join(ANY_LINE_END),
            };
            let built = RegexBuilder::new(&pattern)
                .case_insensitive(!case_sensitive)
                // `^` and `$` are the ends of a line, not of a file.
                .multi_line(true)
                .build()
                .map_err(|error| error.to_string())?;
            Matcher::Pattern(built)
        };
        Ok(Self {
            matcher,
            whole_word,
            crosses_lines,
        })
    }

    /// Whether a match may run on past the end of its line: the
    /// pattern says where a line ends.
    #[must_use]
    pub fn crosses_lines(&self) -> bool {
        self.crosses_lines
    }

    /// Every match in `text`, each as where it starts and ends, in
    /// bytes.
    #[must_use]
    pub fn matches(&self, text: &[u8]) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        let mut from = 0;
        while let Some((start, end)) = self.next(text, from) {
            found.push((start, end));
            from = end;
        }
        found
    }

    /// Where the next match at or after `from` is in `text`: its start
    /// and its end. A match has something in it, is a whole word if
    /// that was asked for, and is on one line unless the pattern says
    /// where a line ends.
    #[must_use]
    pub fn next(&self, text: &[u8], mut from: usize) -> Option<(usize, usize)> {
        while from <= text.len() {
            let (start, end) = match &self.matcher {
                Matcher::Text(finder) => {
                    let start = from + finder.find(&text[from..])?;
                    (start, start + finder.needle().len())
                }
                Matcher::Pattern(pattern) => {
                    let found = pattern.find_at(text, from)?;
                    let (start, end) = (found.start(), found.end());
                    if !self.crosses_lines && text[start..end].contains(&b'\n') {
                        // It ran on into the next line. What of it is on
                        // the line it started on, if anything is.
                        let line_end = start
                            + memchr::memchr(b'\n', &text[start..]).unwrap_or(text.len() - start);
                        match pattern.find_at(&text[..line_end], start) {
                            Some(found) => (found.start(), found.end()),
                            None => {
                                from = line_end + 1;
                                continue;
                            }
                        }
                    } else {
                        (start, end)
                    }
                }
            };
            if start == end {
                // Nothing matched is nothing found.
                from = end + 1;
                continue;
            }
            if self.whole_word {
                let joined_before = start > 0 && is_word(text, start - 1) && is_word(text, start);
                let joined_after = end < text.len() && is_word(text, end) && is_word(text, end - 1);
                if joined_before || joined_after {
                    from = start + 1;
                    continue;
                }
            }
            return Some((start, end));
        }
        None
    }

    /// What the match at `start` of `text` is replaced by:
    /// `replacement`, with `$1` and the like filled in from the match's
    /// groups if `expands` and this is a regular expression.
    #[must_use]
    pub fn replacement(
        &self,
        text: &[u8],
        start: usize,
        replacement: &str,
        expands: bool,
    ) -> String {
        let mut becomes = Vec::new();
        self.replace(
            text,
            start,
            line_end(text, start),
            replacement.as_bytes(),
            expands,
            &mut becomes,
        );
        String::from_utf8_lossy(&becomes).into_owned()
    }

    /// Adds to `becomes` what the match at `start` of `text` is
    /// replaced by: `replacement`, with `$1` and the like filled in
    /// from the match's groups if `expands` and this is a regular
    /// expression. `line_end` is where the match's line ends, past
    /// which it is not looked at unless it may run on.
    fn replace(
        &self,
        text: &[u8],
        start: usize,
        line_end: usize,
        replacement: &[u8],
        expands: bool,
        becomes: &mut Vec<u8>,
    ) {
        match &self.matcher {
            Matcher::Pattern(pattern) if expands => {
                let looked_at = if self.crosses_lines {
                    text.len()
                } else {
                    line_end
                };
                if let Some(groups) = pattern.captures_at(&text[..looked_at], start) {
                    groups.expand(replacement, becomes);
                }
            }
            _ => becomes.extend_from_slice(replacement),
        }
    }
}

/// Where the line that byte `at` of `text` is on ends.
fn line_end(text: &[u8], at: usize) -> usize {
    at + memchr::memchr(b'\n', &text[at..]).unwrap_or(text.len() - at)
}

/// Position at successive, nondecreasing match starts. Each prefix is
/// decoded once and each line ending located once, even for a dense line.
#[derive(Default)]
struct LineCursor {
    line: usize,
    start: usize,
    end: Option<usize>,
    byte: usize,
    column: usize,
}

impl LineCursor {
    fn advance(&mut self, text: &[u8], at: usize) -> (usize, usize, usize, usize) {
        for newline in memchr::memchr_iter(b'\n', &text[self.byte..at]) {
            self.line += 1;
            self.start = self.byte + newline + 1;
            self.column = 0;
            self.end = None;
        }
        self.column += units(&text[self.byte.max(self.start)..at]);
        self.byte = at;
        let end = *self.end.get_or_insert_with(|| line_end(text, at));
        (self.line, self.start, self.column, end)
    }
}

/// `text` with `to` wherever it has `from`.
fn with_line_ends(text: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut copied_to = 0;
    for at in memmem::find_iter(text, from) {
        out.extend_from_slice(&text[copied_to..at]);
        out.extend_from_slice(to);
        copied_to = at + from.len();
    }
    out.extend_from_slice(&text[copied_to..]);
    out
}

impl Plan {
    /// Makes `query` ready to search files under `root`, or says why it
    /// cannot be.
    pub(crate) fn new(root: &Path, query: Query) -> Result<Self, String> {
        let pattern = TextPattern::new(
            &query.pattern,
            query.regex,
            query.case_sensitive,
            query.whole_word,
        )?;
        let only = if query.include.is_empty() && query.exclude.is_empty() {
            None
        } else {
            let mut globs = OverrideBuilder::new(root);
            for glob in &query.include {
                globs.add(glob).map_err(|error| error.to_string())?;
            }
            for glob in &query.exclude {
                globs
                    .add(&format!("!{glob}"))
                    .map_err(|error| error.to_string())?;
            }
            Some(globs.build().map_err(|error| error.to_string())?)
        };
        // Exclusions belong to the destination. Merge the positions
        // from all spellings. A whole-file exclusion always wins.
        let mut left_out: HashMap<PathBuf, Option<Vec<(usize, usize)>>> = HashMap::new();
        for (path, places) in query.left_out {
            let entry = left_out
                .entry(target_of(&root.join(path)))
                .or_insert_with(|| Some(Vec::new()));
            match (entry.as_mut(), places) {
                (Some(all), Some(more)) => all.extend(more),
                (_, None) => *entry = None,
                (None, Some(_)) => {}
            }
        }
        for places in left_out.values_mut().flatten() {
            places.sort_unstable();
            places.dedup();
        }
        Ok(Self {
            pattern,
            replacement: query
                .replacement
                .map(|replacement| (replacement.into_bytes(), query.regex)),
            only,
            unsaved: query.unsaved,
            left_out,
            limit: if query.limit == 0 {
                USUAL_LIMIT
            } else {
                query.limit
            },
        })
    }

    /// Whether the file at `path`, from the root, is one to search.
    fn wants(&self, root: &Path, path: &str) -> bool {
        match &self.only {
            Some(only) => !only.matched(root.join(path), false).is_ignore(),
            None => true,
        }
    }

    /// What replaces a match in `text`, a file as it is seen, if a
    /// replacement was asked for, and whether `$1` in it means a group.
    /// A Windows line end in it is a line end of the file's kind where
    /// the file has one kind: `\n` here, written as the file has it.
    /// Only a file with both kinds takes it as it was typed.
    fn replacement_in(&self, text: &[u8]) -> Option<(Cow<'_, [u8]>, bool)> {
        let (replacement, expands) = self.replacement.as_ref()?;
        let returns = memmem::find(replacement, b"\r\n").is_some();
        let replacement = if returns && memmem::find(text, b"\r\n").is_none() {
            Cow::Owned(with_line_ends(replacement, b"\r\n", b"\n"))
        } else {
            Cow::Borrowed(replacement.as_slice())
        };
        Some((replacement, *expands))
    }

    /// `text`, a file as it is seen, with every match replaced, and how
    /// many there were; but
    /// not the matches that start at one of the places in `left_out`,
    /// which stay as they are. None if nothing was replaced.
    fn rewritten(&self, text: &[u8], left_out: &[(usize, usize)]) -> Option<(Vec<u8>, usize)> {
        let (replacement, expands) = self.replacement_in(text)?;
        let mut becomes = Vec::with_capacity(text.len());
        let (mut copied_to, mut count) = (0, 0);
        let mut cursor = LineCursor::default();
        while let Some((start, end)) = self.pattern.next(text, copied_to) {
            becomes.extend_from_slice(&text[copied_to..start]);
            copied_to = end;
            let (line, _, column, end_of_line) = cursor.advance(text, start);
            if left_out.binary_search(&(line, column)).is_ok() {
                becomes.extend_from_slice(&text[start..end]);
                continue;
            }
            let offset = becomes.len();
            self.pattern.replace(
                text,
                start,
                end_of_line,
                &replacement,
                expands,
                &mut becomes,
            );
            if becomes[offset..] != text[start..end] {
                count += 1;
            }
        }
        becomes.extend_from_slice(&text[copied_to..]);
        (count > 0 && becomes != text).then_some((becomes, count))
    }

    /// The bytes of the file at `path`, from `root`, if it is one to
    /// search: text, of a size a source file is, that can be read.
    fn read<'a>(&'a self, file: &Path, path: &str) -> Option<Cow<'a, [u8]>> {
        let text: Cow<[u8]> = match self.unsaved.get(path) {
            Some(unsaved) => Cow::Borrowed(unsaved.as_bytes()),
            None => {
                if fs::metadata(file).ok()?.len() > MOST_BYTES {
                    return None;
                }
                Cow::Owned(fs::read(file).ok()?)
            }
        };
        Some(text)
    }

    /// Every match in `text`, a file as it is seen, up to `most` of
    /// them.
    fn hits(&self, text: &[u8], most: usize) -> Vec<Hit> {
        let mut found = Vec::new();
        let replacement = self.replacement_in(text);
        let mut cursor = LineCursor::default();
        let mut from = 0;
        while found.len() < most {
            let Some((start, end)) = self.pattern.next(text, from) else {
                break;
            };
            from = end;
            let (line, line_start, column, whole_line_end) = cursor.advance(text, start);
            let mut line_end = whole_line_end;
            if line_end > line_start && text[line_end - 1] == b'\r' {
                line_end -= 1;
            }
            // A match that runs on past its line says where it ends.
            let ends_after = memchr::memrchr(b'\n', &text[start..end]).map(|last| {
                let lines = memchr::memchr_iter(b'\n', &text[start..end]).count();
                (line + lines, units(&text[start + last + 1..end]))
            });
            let end = end.min(line_end.max(start));
            let length = units(&text[start..end]);
            // A long line is shown from a little before its match.
            let (shown_from, shown_to) = if line_end - line_start <= MOST_SHOWN {
                (line_start, line_end)
            } else {
                let mut shown_from = start.saturating_sub(SHOWN_BEFORE).max(line_start);
                while shown_from < start && text[shown_from] & 0xC0 == 0x80 {
                    shown_from += 1;
                }
                let mut shown_to = (shown_from + MOST_SHOWN).max(end).min(line_end);
                while shown_to < line_end && text[shown_to] & 0xC0 == 0x80 {
                    shown_to += 1;
                }
                (shown_from, shown_to)
            };
            found.push(Hit {
                line,
                column,
                length,
                text: String::from_utf8_lossy(&text[shown_from..shown_to]).into_owned(),
                text_column: units(&text[shown_from..start]),
                replaced: replacement.as_ref().map(|(replacement, expands)| {
                    let mut becomes = Vec::new();
                    self.pattern.replace(
                        text,
                        start,
                        whole_line_end,
                        replacement,
                        *expands,
                        &mut becomes,
                    );
                    String::from_utf8_lossy(&becomes).into_owned()
                }),
                end: ends_after,
            });
        }
        found
    }

    /// A stamp of the file at `path`, from `root`, as it is to be
    /// searched: a digest of its text if it is in `unsaved`, else its
    /// length and when it was last changed on disk.
    fn stamp(&self, root: &Path, path: &str) -> u64 {
        stamp(root, path, &self.unsaved)
    }

    /// The matches in the file at `path`, from `root`. None if it has
    /// none, is not text, or cannot be read.
    /// With them, a digest of the text they were found in.
    fn search(&self, root: &Path, path: &str, most: usize) -> Option<(FileHits, Snapshot)> {
        let target = target_of(&root.join(path));
        let text = self.read(&target, &buffer_path(root, path, &target, &self.unsaved))?;
        let hits = self.hits(&searchable(&text)?.0, most);
        (!hits.is_empty()).then(|| {
            let file = FileHits {
                path: path.to_string(),
                hits,
            };
            (
                file,
                Snapshot {
                    digest: digest(&text),
                    target,
                },
            )
        })
    }
}

/// Whether every line of `bytes` ends `\r\n`, and there is one: the
/// editor then shows each as one line end, `\n`. Most files end their
/// first line with `\n` alone, and are not looked at further.
fn ends_lines_as_windows(bytes: &[u8]) -> bool {
    let returned = |at: usize| at > 0 && bytes[at - 1] == b'\r';
    memchr::memchr(b'\n', bytes).is_some_and(returned)
        && memchr::memchr_iter(b'\n', bytes).all(returned)
}

/// Search and replace the same decoded text: the file as the editor
/// shows it, without a byte order mark and, where every line ends
/// `\r\n`, with `\n` for each. Keep the original bytes for the digest
/// and undo, and borrow ordinary UTF-8 without copying.
fn searchable(bytes: &[u8]) -> Option<(Cow<'_, [u8]>, Option<FileFormat>)> {
    let utf16 = bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff");
    if !utf16 {
        let start = &bytes[..bytes.len().min(LOOKED_AT_FOR_TEXT)];
        if memchr::memchr(0, start).is_some() {
            return None;
        }
        if !bytes.starts_with(b"\xef\xbb\xbf")
            && !ends_lines_as_windows(bytes)
            && std::str::from_utf8(bytes).is_ok()
        {
            return Some((Cow::Borrowed(bytes), None));
        }
    }
    let decoded = file::decode(bytes);
    // A malformed UTF-16 file falls back to Latin-1 in the editor.
    // Never match the raw bytes of such a file in a batch operation.
    if decoded.is_binary || (utf16 && decoded.format.encoding == Encoding::Latin1) {
        return None;
    }
    Some((Cow::Owned(decoded.text.into_bytes()), Some(decoded.format)))
}

fn encoded(bytes: Vec<u8>, format: Option<FileFormat>) -> Option<Vec<u8>> {
    let Some(format) = format else {
        return Some(bytes);
    };
    let text = String::from_utf8(bytes).ok()?;
    file::encode(&text.as_str().into(), format)
}

/// Clean results retain their display path. The editor keys unsaved
/// documents by their resolved names, including when only a link matches.
fn buffer_path<'a>(
    root: &Path,
    path: &'a str,
    target: &Path,
    unsaved: &HashMap<String, String>,
) -> Cow<'a, str> {
    if unsaved.is_empty() || unsaved.contains_key(path) {
        return Cow::Borrowed(path);
    }
    crate::index::from_root(root, target).map_or(Cow::Borrowed(path), Cow::Owned)
}

#[derive(Clone)]
pub(crate) struct Snapshot {
    target: PathBuf,
    digest: u64,
}

/// What the threads of a search share.
struct Shared {
    criteria: Criteria,
    root: PathBuf,
    files: Arc<Vec<String>>,
    plan: Plan,
    /// The next handful of files nobody has taken.
    next: AtomicUsize,
    stop: AtomicBool,
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    /// What each finished handful found, until the handfuls before it
    /// have been handed out.
    waiting: BTreeMap<usize, Vec<(FileHits, Snapshot)>>,
    /// The next handful to hand out.
    due: usize,
    /// Everything handed out so far, in the order of the files.
    found: Vec<FileHits>,
    /// Resolved destinations and bytes represented by the displayed rows.
    snapshots: Vec<Snapshot>,
    seen: HashSet<PathBuf>,
    /// A stamp of each file of the search, in the order of its files,
    /// as it was searched; 0 for one not searched. Made when the first
    /// handful is in.
    stamps: Vec<u64>,
    matches: usize,
    searched: usize,
    truncated: bool,
    cancelled: bool,
    /// The threads still at work.
    working: usize,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What one thread does: handfuls of files, until there are none.
    fn work(&self) {
        while !self.stop.load(Ordering::Relaxed) {
            let handful = self.next.fetch_add(1, Ordering::Relaxed);
            let first = handful * HANDFUL;
            if first >= self.files.len() {
                break;
            }
            let last = (first + HANDFUL).min(self.files.len());
            let mut found = Vec::new();
            let mut searched = 0;
            let mut stamps = Vec::new();
            for (at, path) in (first..last).zip(&self.files[first..last]) {
                if self.stop.load(Ordering::Relaxed) {
                    break;
                }
                if !self.plan.wants(&self.root, path) {
                    continue;
                }
                searched += 1;
                // Stamped before it is read: a change while it is read
                // shows as a change.
                stamps.push((at, self.plan.stamp(&self.root, path)));
                found.extend(
                    self.plan
                        .search(&self.root, path, self.plan.limit.saturating_add(1)),
                );
            }
            let mut state = self.state();
            state.searched += searched;
            if state.stamps.is_empty() {
                state.stamps = vec![0; self.files.len()];
            }
            for (at, stamp) in stamps {
                state.stamps[at] = stamp;
            }
            state.waiting.insert(handful, found);
            // Hand out every handful that is next in line.
            while !state.truncated {
                let due = state.due;
                let Some(files) = state.waiting.remove(&due) else {
                    break;
                };
                state.due += 1;
                for (mut file, snapshot) in files {
                    // Commit in listing order so thread order cannot choose
                    // which name the user sees or count the same hit twice.
                    if !state.seen.insert(snapshot.target.clone()) {
                        continue;
                    }
                    let room = self.plan.limit - state.matches;
                    if file.hits.len() > room {
                        file.hits.truncate(room);
                        state.truncated = true;
                    }
                    state.matches += file.hits.len();
                    if !file.hits.is_empty() {
                        state.found.push(file);
                        state.snapshots.push(snapshot);
                    }
                    // Filling the last place does not imply a missed hit.
                    // Stop only on an additional, distinct result.
                    if state.truncated {
                        self.stop.store(true, Ordering::Relaxed);
                        break;
                    }
                }
            }
            self.changed.notify_all();
        }
        let mut state = self.state();
        state.working -= 1;
        self.changed.notify_all();
    }
}

/// A search that is running, or has run.
pub struct Search {
    shared: Arc<Shared>,
}

impl Search {
    /// Apply only a complete preview. Bind each file to the bytes that
    /// supplied its matches, so exclusions cannot migrate to new text.
    pub fn replace_preview(
        &self,
        query: Query,
        only: Option<&[String]>,
        leave: &HashSet<String>,
    ) -> Result<Replaced, String> {
        let (paths, snapshots) = {
            let state = self.shared.state();
            if self.shared.criteria != query.criteria()
                || state.working != 0
                || state.cancelled
                || state.truncated
            {
                return Err("the search is incomplete or has changed; search again".into());
            }
            let paths: Vec<_> = state.found.iter().map(|file| file.path.clone()).collect();
            (paths, state.snapshots.clone())
        };
        replace(
            &self.shared.root,
            &paths,
            query,
            only,
            leave,
            Some(&snapshots),
        )
    }

    /// What has been found: the files with matches after the first
    /// `after` of them, and how far the search has got.
    #[must_use]
    pub fn poll(&self, after: usize) -> Progress {
        let state = self.shared.state();
        Progress {
            files: state.found.get(after..).unwrap_or(&[]).to_vec(),
            done: state.working == 0,
            cancelled: state.cancelled,
            truncated: state.truncated,
            searched_files: state.searched,
            matched_files: state.found.len(),
            matches: state.matches,
        }
    }

    /// The files it found matches in whose text is not what was
    /// searched any more: changed on disk, gone, or, for those in
    /// `unsaved` (text not saved, by path from the root, as for a
    /// [`Query`]), changed in the editor. In the order they were found.
    /// A file it found nothing in is left to
    /// [`unmatched_changed`](Self::unmatched_changed).
    #[must_use]
    pub fn stale(&self, unsaved: &HashMap<String, String>) -> Vec<String> {
        let (paths, snapshots): (Vec<String>, Vec<Snapshot>) = {
            let state = self.shared.state();
            let paths = state.found.iter().map(|file| file.path.clone()).collect();
            (paths, state.snapshots.clone())
        };
        paths
            .into_iter()
            .zip(snapshots)
            .filter(|(path, was)| {
                let target = target_of(&self.shared.root.join(path));
                if target != was.target {
                    return true;
                }
                let key = buffer_path(&self.shared.root, path, &target, unsaved);
                let now = match unsaved.get(key.as_ref()) {
                    Some(text) => Some(digest(text.as_bytes())),
                    None => fs::read(&target).ok().map(|bytes| digest(&bytes)),
                };
                now != Some(was.digest)
            })
            .map(|(path, _)| path)
            .collect()
    }

    /// The files it searched and found nothing in that are not as they
    /// were when it searched them: changed on disk (in identity, length or in
    /// when they were last written), gone, or, for those in `unsaved`
    /// (text not saved, by path from the root, as for a [`Query`]),
    /// changed in the editor. One of them may match now; the pattern is
    /// not looked for again. In the order of the files. A file that went
    /// from not saved to saved is named, though its text may be the same.
    #[must_use]
    pub fn unmatched_changed(&self, unsaved: &HashMap<String, String>) -> Vec<String> {
        let (matched, stamps): (HashSet<String>, Vec<u64>) = {
            let state = self.shared.state();
            let matched = state.found.iter().map(|file| file.path.clone()).collect();
            (matched, state.stamps.clone())
        };
        self.shared
            .files
            .iter()
            .zip(stamps)
            .filter(|(path, was)| {
                *was != 0
                    && !matched.contains(path.as_str())
                    && stamp(&self.shared.root, path, unsaved) != *was
            })
            .map(|(path, _)| path.clone())
            .collect()
    }

    /// Calls the search off.
    pub fn cancel(&self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.state().cancelled = true;
    }

    /// Does not return until the search is over.
    pub fn wait(&self) {
        let mut state = self.shared.state();
        while state.working > 0 {
            state = self
                .shared
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        // Nobody is asking any more.
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

/// What a replace did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Replaced {
    /// The files that were changed, by their paths from the root.
    pub files: Vec<String>,
    /// How many matches were replaced.
    pub replacements: usize,
    /// The files that have matches and were left alone because the
    /// caller said to.
    pub skipped: Vec<String>,
    /// The files that have matches and could not be written, each with
    /// why.
    pub failed: Vec<(String, String)>,
    /// What it takes to undo it: each file changed, as it was before.
    pub undo: Vec<Written>,
}

/// A file a replace wrote, kept so that the replace can be undone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// The file, by its path from the root.
    pub path: String,
    /// What was in it before.
    pub before: Vec<u8>,
    /// A digest of what was written, to tell whether it has been
    /// changed since.
    after: u64,
    // Resolve once at replace time. The display name may be a symlink.
    target: PathBuf,
}

impl Written {
    /// The resolved destination at write time, even when the result
    /// was listed under a link that has since moved.
    #[must_use]
    pub fn target(&self) -> &Path {
        &self.target
    }
}

/// What undoing a replace did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Restored {
    /// The files put back as they were, by their paths from the root.
    pub files: Vec<String>,
    /// The files left alone because the caller said to.
    pub skipped: Vec<String>,
    /// The files left alone because they are not what the replace
    /// wrote any more: changed since, or gone.
    pub changed: Vec<String>,
    /// The files that could not be written, each with why.
    pub failed: Vec<(String, String)>,
}

/// Puts back the files in `written`, paths from `root`, as they were
/// before a replace, if each is still what the replace wrote. A file in
/// `leave` is not touched.
pub(crate) fn restore(root: &Path, written: &[Written], leave: &HashSet<String>) -> Restored {
    let mut done = Restored::default();
    let dirty: HashSet<_> = leave.iter().map(|p| target_of(&root.join(p))).collect();
    for file in written {
        if !file.target.starts_with(root)
            || leave.contains(&file.path)
            || dirty.contains(&file.target)
        {
            done.skipped.push(file.path.clone());
            continue;
        }
        let whole = root.join(&file.path);
        if drift_buffer::file::real_path(&whole).as_ref().ok() != Some(&file.target)
            || fs::read(&file.target).ok().map(|bytes| digest(&bytes)) != Some(file.after)
        {
            done.changed.push(file.path.clone());
            continue;
        }
        match drift_buffer::file::replace_existing(&file.target, &file.before) {
            Ok(()) => done.files.push(file.path.clone()),
            Err(error) => done.failed.push((file.path.clone(), error.to_string())),
        }
    }
    done
}

/// The file `path` names: through any symbolic links, as `save` in
/// drift-buffer writes it.
fn target_of(path: &Path) -> PathBuf {
    drift_buffer::file::real_path(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Replaces every match of `query` in `files`, paths from `root`, with
/// its replacement, in the files themselves. With `only`, in those
/// files and no others. A file in `leave` that has matches is not
/// changed, and is named in what comes back.
pub(crate) fn replace(
    root: &Path,
    files: &[String],
    query: Query,
    only: Option<&[String]>,
    leave: &HashSet<String>,
    preview: Option<&[Snapshot]>,
) -> Result<Replaced, String> {
    if query.replacement.is_none() {
        return Err("there is nothing to replace it with".to_string());
    }
    let plan = Plan::new(root, query)?;
    let mut done = Replaced::default();
    // A file is listed once by its own name and once by each link to it:
    // it is rewritten once, and left alone under every name if under one.
    let left: HashSet<PathBuf> = leave
        .iter()
        .map(|path| target_of(&root.join(path)))
        .collect();
    let mut seen = HashSet::new();
    for (index, path) in files.iter().enumerate() {
        if only.is_some_and(|only| !only.contains(path)) || !plan.wants(root, path) {
            continue;
        }
        let conflict = || {
            (
                path.clone(),
                "file changed since the preview; search again".to_string(),
            )
        };
        let Ok(target) = drift_buffer::file::real_path(root.join(path)) else {
            if preview.is_some() {
                done.failed.push(conflict());
            }
            continue;
        };
        // Only the workspace that owns a destination may bulk-edit it.
        if !target.starts_with(root) {
            done.skipped.push(path.clone());
            continue;
        }
        if preview.is_some_and(|snapshots| snapshots[index].target != target) {
            done.failed.push(conflict());
            continue;
        }
        // Left out whole, or only where some of its matches are.
        let left_out = match plan.left_out.get(&target) {
            Some(None) => continue,
            Some(Some(places)) => places.as_slice(),
            None => &[],
        };
        if !seen.insert(target.clone()) {
            continue;
        }
        if preview.is_some() && (leave.contains(path) || left.contains(&target)) {
            done.skipped.push(path.clone());
            continue;
        }
        let Some(before) = plan.read(&target, path) else {
            if preview.is_some() {
                done.failed.push(conflict());
            }
            continue;
        };
        if preview.is_some_and(|snapshots| digest(&before) != snapshots[index].digest) {
            done.failed.push(conflict());
            continue;
        }
        let Some((text, format)) = searchable(&before) else {
            continue;
        };
        let Some((becomes, count)) = plan.rewritten(&text, left_out) else {
            continue;
        };
        if leave.contains(path) || left.contains(&target) {
            done.skipped.push(path.clone());
            continue;
        }
        let Some(becomes) = encoded(becomes, format) else {
            done.failed.push((
                path.clone(),
                "replacement cannot be represented in the file's encoding".into(),
            ));
            continue;
        };
        if preview.is_some()
            && (target_of(&root.join(path)) != target
                || fs::read(&target).as_deref().ok() != Some(before.as_ref()))
        {
            done.failed.push(conflict());
            continue;
        }
        match file::replace_existing(&target, &becomes) {
            Ok(()) => {
                done.files.push(path.clone());
                done.replacements += count;
                done.undo.push(Written {
                    path: path.clone(),
                    before: before.into_owned(),
                    after: digest(&becomes),
                    target,
                });
            }
            Err(error) => done.failed.push((path.clone(), error.to_string())),
        }
    }
    Ok(done)
}

/// Starts a search of `files`, paths from `root`.
pub(crate) fn start(root: &Path, files: Arc<Vec<String>>, query: Query) -> Result<Search, String> {
    let criteria = query.criteria();
    let plan = Plan::new(root, query)?;
    let threads = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(12)
        .min(files.len().div_ceil(HANDFUL).max(1));
    let shared = Arc::new(Shared {
        criteria,
        root: root.to_path_buf(),
        files,
        plan,
        next: AtomicUsize::new(0),
        stop: AtomicBool::new(false),
        state: Mutex::new(State {
            working: threads,
            ..State::default()
        }),
        changed: Condvar::new(),
    });
    for _ in 0..threads {
        let working = shared.clone();
        let spawned = thread::Builder::new()
            .name("drift-search".to_string())
            .spawn(move || working.work());
        if spawned.is_err() {
            // No thread to be had: this one, then.
            shared.work();
        }
    }
    Ok(Search { shared })
}
