//! Search in files, as the Mac's search panel has it (`find.in_files` in
//! docs/keys.md), without the drawing: what to ask the engine
//! (`search.start`, `search.replace`), what its `search.poll` answers
//! hold, the rows a panel lists, what is left out of Replace All, a
//! row's excerpt of its line, the words around a replace, and the
//! history the search field's arrows step through.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

/// What to look for, and in which files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// What to look for.
    pub pattern: String,
    /// Whether `pattern` is a regular expression.
    pub regex: bool,
    /// Whether capitals matter.
    pub case_sensitive: bool,
    /// Whether only whole words match.
    pub whole_word: bool,
    /// Patterns of paths to keep to, as the field holds them: separated
    /// by commas.
    pub include: String,
    /// Patterns of paths to leave out, the same way.
    pub exclude: String,
}

impl Query {
    /// The arguments every search command shares, for the folder
    /// `workspace`.
    fn args(&self, workspace: u64) -> Map<String, Value> {
        let mut args = Map::new();
        args.insert("workspace".into(), json!(workspace));
        args.insert("pattern".into(), json!(self.pattern));
        args.insert("regex".into(), json!(self.regex));
        args.insert("case_sensitive".into(), json!(self.case_sensitive));
        args.insert("whole_word".into(), json!(self.whole_word));
        args.insert("include".into(), json!(patterns(&self.include)));
        args.insert("exclude".into(), json!(patterns(&self.exclude)));
        args
    }

    /// `search.start`'s arguments; with a `replacement`, each line is
    /// shown as it would be.
    #[must_use]
    pub fn start(&self, workspace: u64, replacement: Option<&str>) -> Value {
        let mut args = self.args(workspace);
        if let Some(replacement) = replacement {
            args.insert("replacement".into(), json!(replacement));
        }
        Value::Object(args)
    }

    /// `search.start`'s arguments for a search of several folders at
    /// once, in their order (a window of several folders).
    #[must_use]
    pub fn start_across(&self, workspaces: &[u64], replacement: Option<&str>) -> Value {
        let mut args = self.args(0);
        args.remove("workspace");
        args.insert("workspaces".into(), json!(workspaces));
        if let Some(replacement) = replacement {
            args.insert("replacement".into(), json!(replacement));
        }
        Value::Object(args)
    }

    /// `search.replace`'s arguments: every match in the folder becomes
    /// `replacement`, but for what `left_out` holds.
    #[must_use]
    pub fn replace(&self, workspace: u64, replacement: &str, left_out: &LeftOut) -> Value {
        let mut args = self.args(workspace);
        args.insert("replacement".into(), json!(replacement));
        args.insert("leave_out".into(), left_out.args());
        Value::Object(args)
    }
}

/// The patterns in a field of them: separated by commas, each trimmed,
/// none empty.
#[must_use]
pub fn patterns(field: &str) -> Vec<String> {
    field
        .split(',')
        .map(str::trim)
        .filter(|pattern| !pattern.is_empty())
        .map(str::to_owned)
        .collect()
}

/// One match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// Its line, from 0.
    pub line: u64,
    /// Where on the line it starts, in UTF-16 units.
    pub column: u64,
    /// How long it is, in UTF-16 units.
    pub length: u64,
    /// The line, or of a very long line the part around the match.
    pub text: String,
    /// Where the match starts in `text`, in UTF-16 units.
    pub text_column: u64,
    /// What it would become, when a replacement was asked for.
    pub replaced: Option<String>,
    /// Where a match that runs on past its line ends: line and column.
    pub end: Option<(u64, u64)>,
}

impl Hit {
    fn read(value: &Value) -> Option<Self> {
        let number = |key: &str| value.get(key).and_then(Value::as_u64);
        let end = number("end_line").zip(number("end_column"));
        Some(Self {
            line: number("line")?,
            column: number("column")?,
            length: number("length").unwrap_or(0),
            text: value
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            text_column: number("text_column").unwrap_or(0),
            replaced: value
                .get("replaced")
                .and_then(Value::as_str)
                .map(str::to_owned),
            end,
        })
    }

    /// Where it ends: its line and column.
    #[must_use]
    pub fn end(&self) -> (u64, u64) {
        self.end.unwrap_or((self.line, self.column + self.length))
    }

    /// The line as a row shows it: without its indent or its ending,
    /// tabs as spaces, and, when the match is more than `lead` letters
    /// along, from `lead` letters before it with "..." in front. Split
    /// in three: before the match, the match, after it.
    #[must_use]
    pub fn excerpt(&self, lead: usize) -> (String, String, String) {
        let at = byte_at(&self.text, self.text_column);
        let end = byte_at(&self.text, self.text_column + self.length).max(at);
        let before = self.text[..at].trim_start();
        let after = self.text[end..].trim_end();
        let before = if before.chars().count() > lead {
            let skip = before.chars().count() - lead;
            let cut: String = before.chars().skip(skip).collect();
            format!("...{cut}")
        } else {
            before.to_owned()
        };
        let tabs = |text: &str| text.replace('\t', " ");
        (tabs(&before), tabs(&self.text[at..end]), tabs(after))
    }
}

/// The byte in `text` that `units` UTF-16 units from its start fall
/// on; its end, past it.
#[must_use]
pub fn byte_at(text: &str, units: u64) -> usize {
    let mut counted = 0u64;
    for (byte, letter) in text.char_indices() {
        if counted >= units {
            return byte;
        }
        counted += letter.len_utf16() as u64;
    }
    text.len()
}

/// The matches in one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileHits {
    /// Its path from the folder's root.
    pub path: String,
    /// Its matches, in the order of its lines.
    pub hits: Vec<Hit>,
}

/// How far a search has got.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Whether the search is over.
    pub done: bool,
    /// Whether it was called off.
    pub cancelled: bool,
    /// Whether it stopped at its limit with more to find.
    pub truncated: bool,
    /// How many files it has looked through.
    pub searched_files: u64,
    /// How many of them have matches.
    pub matched_files: u64,
    /// How many matches in all.
    pub matches: u64,
}

/// A row of the list: a file, or one of its matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Row {
    /// The file at this place in `Results::files`.
    File(usize),
    /// That file's match at this place.
    Hit(usize, usize),
}

/// What a search has found so far.
#[derive(Clone, Debug, Default)]
pub struct Results {
    /// The files with matches, in the folder's order. Of a search across
    /// folders, each path is its folder's place, a slash, and its path
    /// from the folder (`window_folders::tree_path`).
    pub files: Vec<FileHits>,
    /// How far it has got.
    pub progress: Progress,
    /// Of a search across folders, how many files each folder has given.
    pub each: Option<Vec<usize>>,
    /// The files listed that have changed since they were searched, by
    /// their paths here (`mark_stale`).
    pub stale: std::collections::BTreeSet<String>,
    /// Whether a file the search found nothing in has changed since.
    pub changed_elsewhere: bool,
}

/// The words for a list that may no longer be right, as on the Mac
/// (`SearchResults.staleNotice`).
pub const STALE_NOTICE: &str = "Results may be out of date";

impl Results {
    /// Results of a search across `folders` folders at once.
    #[must_use]
    pub fn across(folders: usize) -> Self {
        Self {
            each: Some(vec![0; folders]),
            ..Self::default()
        }
    }

    /// `search.poll`'s `after`: how many files the panel has, of each
    /// folder in a search across folders.
    #[must_use]
    pub fn after_args(&self) -> Value {
        match &self.each {
            Some(each) => json!(each),
            None => json!(self.files.len()),
        }
    }

    /// Takes in a `search.poll` answer asked from `self.after_args()`.
    /// How many files it brought.
    pub fn take(&mut self, answer: &Value) -> usize {
        if let (Some(each), Some(folders)) = (
            self.each.clone(),
            answer.get("folders").and_then(Value::as_array),
        ) {
            let mut each = each;
            let mut brought = 0;
            for (place, folder) in folders.iter().enumerate() {
                let new = files_of(folder);
                if let Some(count) = each.get_mut(place) {
                    *count += new.len();
                }
                brought += new.len();
                self.files.extend(new.into_iter().map(|mut file| {
                    file.path = format!("{place}/{}", file.path);
                    file
                }));
            }
            self.each = Some(each);
            self.progress = progress_of(answer);
            return brought;
        }
        self.progress = progress_of(answer);
        let new = files_of(answer);
        let count = new.len();
        self.files.extend(new);
        count
    }

    /// Takes in `search.stale`'s answer: which files listed have
    /// changed since the search looked, and whether any it found nothing
    /// in has. Of a search across folders, each folder's paths are put
    /// under its place, as the list has them. Whether anything is other
    /// than it was, so the list is drawn again.
    pub fn mark_stale(&mut self, answer: &Value) -> bool {
        let paths = |value: &Value, key: &str| -> Vec<String> {
            value
                .get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        };
        let mut stale = std::collections::BTreeSet::new();
        let mut elsewhere = false;
        if let Some(folders) = answer.get("folders").and_then(Value::as_array) {
            for (place, folder) in folders.iter().enumerate() {
                stale.extend(
                    paths(folder, "files")
                        .into_iter()
                        .map(|path| format!("{place}/{path}")),
                );
                elsewhere |= !paths(folder, "unmatched_changed").is_empty();
            }
        } else {
            stale.extend(paths(answer, "files"));
            elsewhere = !paths(answer, "unmatched_changed").is_empty();
        }
        if stale == self.stale && elsewhere == self.changed_elsewhere {
            return false;
        }
        self.stale = stale;
        self.changed_elsewhere = elsewhere;
        true
    }

    /// Whether the list may no longer be right: a file listed has
    /// changed since it was searched, or one that had no match has.
    #[must_use]
    pub fn is_stale(&self) -> bool {
        !self.stale.is_empty() || self.changed_elsewhere
    }

    /// Whether the file of `row` has changed since it was searched.
    #[must_use]
    pub fn is_stale_row(&self, row: Row) -> bool {
        let (Row::File(file) | Row::Hit(file, _)) = row;
        self.files
            .get(file)
            .is_some_and(|file| self.stale.contains(&file.path))
    }

    /// How many files the panel has: where to poll from next.
    #[must_use]
    pub fn after(&self) -> usize {
        self.files.len()
    }

    /// How many matches are listed.
    #[must_use]
    pub fn listed(&self) -> usize {
        self.files.iter().map(|file| file.hits.len()).sum()
    }

    /// Every row, each file followed by its matches.
    #[must_use]
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::with_capacity(self.files.len() + self.listed());
        for (file, hits) in self.files.iter().enumerate() {
            rows.push(Row::File(file));
            rows.extend((0..hits.hits.len()).map(|hit| Row::Hit(file, hit)));
        }
        rows
    }

    /// The match a row is, or a file's first.
    #[must_use]
    pub fn hit(&self, row: Row) -> Option<(&FileHits, &Hit)> {
        let (file, hit) = match row {
            Row::File(file) => (file, 0),
            Row::Hit(file, hit) => (file, hit),
        };
        let file = self.files.get(file)?;
        Some((file, file.hits.get(hit)?))
    }

    /// The line under the search field.
    #[must_use]
    pub fn summary(&self) -> String {
        let progress = self.progress;
        let results = plural(progress.matches, "result");
        let files = plural(progress.matched_files, "file");
        if !progress.done {
            return if progress.matches == 0 {
                "Searching...".to_owned()
            } else {
                format!("Searching... {results} in {files}")
            };
        }
        if progress.matches == 0 {
            return "No results".to_owned();
        }
        let more = if progress.truncated {
            " (stopped: there are more)"
        } else {
            ""
        };
        format!("{results} in {files}{more}")
    }
}

/// What a language server said of where a name is used, as a finished
/// `search.poll` answer, for the search panel to list: the places by
/// file in the order given, each with its whole line (`read` reads a
/// file; one it cannot read shows the server's text). Paths are from
/// the one folder of `roots`; with several, from the folder they are in
/// as `window_folders::tree_path` names it; whole for files outside them.
pub fn places_answer(
    places: &[crate::lsp::Location],
    roots: &[std::path::PathBuf],
    read: impl Fn(&str) -> Option<String>,
) -> Value {
    let mut files: Vec<(String, Vec<Value>)> = Vec::new();
    let mut texts: std::collections::HashMap<&str, Option<Vec<String>>> =
        std::collections::HashMap::new();
    let mut matches = 0u64;
    for place in places {
        let lines = texts.entry(place.path.as_str()).or_insert_with(|| {
            read(&place.path).map(|text| text.lines().map(str::to_owned).collect())
        });
        let span = place.span;
        let line = lines
            .as_ref()
            .and_then(|lines| lines.get(usize::try_from(span.line).unwrap_or(usize::MAX)))
            .cloned();
        let (text, text_column) = match line {
            Some(line) => (line, span.column),
            None => (place.text.clone().unwrap_or_default(), 0),
        };
        let length = if span.end_line == span.line {
            span.end_column.saturating_sub(span.column)
        } else {
            (text.encode_utf16().count() as u64).saturating_sub(text_column)
        };
        let hit = serde_json::json!({
            "line": span.line,
            "column": span.column,
            "length": length,
            "text": text,
            "text_column": text_column,
        });
        let shown = shown_place(&place.path, roots);
        match files.iter_mut().find(|(path, _)| *path == shown) {
            Some((_, hits)) => hits.push(hit),
            None => files.push((shown, vec![hit])),
        }
        matches += 1;
    }
    let count = files.len() as u64;
    let files: Vec<Value> = files
        .into_iter()
        .map(|(path, hits)| serde_json::json!({ "path": path, "hits": hits }))
        .collect();
    serde_json::json!({
        "done": true,
        "searched_files": count,
        "matched_files": count,
        "matches": matches,
        "files": files,
    })
}

/// A file a server named, as the results name it: from its folder of
/// `roots` (with the folder's place before it when there are several),
/// or whole.
fn shown_place(path: &str, roots: &[std::path::PathBuf]) -> String {
    let whole = std::path::Path::new(path);
    for (place, root) in roots.iter().enumerate() {
        if let Ok(relative) = whole.strip_prefix(root) {
            let relative = relative.to_string_lossy();
            return if roots.len() > 1 {
                crate::window_folders::tree_path(place, &relative)
            } else {
                relative.into_owned()
            };
        }
    }
    path.to_owned()
}

/// How far a search has got, from a `search.poll` answer.
fn progress_of(answer: &Value) -> Progress {
    let number = |key: &str| answer.get(key).and_then(Value::as_u64).unwrap_or(0);
    let flag = |key: &str| answer.get(key).and_then(Value::as_bool).unwrap_or(false);
    Progress {
        done: flag("done"),
        cancelled: flag("cancelled"),
        truncated: flag("truncated"),
        searched_files: number("searched_files"),
        matched_files: number("matched_files"),
        matches: number("matches"),
    }
}

/// The files with matches in one folder's part of a `search.poll`
/// answer.
fn files_of(answer: &Value) -> Vec<FileHits> {
    answer
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|file| {
            Some(FileHits {
                path: file.get("path")?.as_str()?.to_owned(),
                hits: file
                    .get("hits")?
                    .as_array()?
                    .iter()
                    .filter_map(Hit::read)
                    .collect(),
            })
        })
        .collect()
}

fn plural(count: u64, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

/// What Replace All leaves as it is: whole files, and matches by where
/// they start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LeftOut {
    files: HashSet<String>,
    hits: HashMap<String, HashSet<(u64, u64)>>,
}

impl LeftOut {
    /// Leaves the row out, or takes it back in. A file's row takes its
    /// matches with it.
    pub fn toggle(&mut self, results: &Results, row: Row) {
        let Some((file, hit)) = results.hit(row) else {
            return;
        };
        match row {
            Row::File(_) => {
                if !self.files.remove(&file.path) {
                    self.files.insert(file.path.clone());
                    self.hits.remove(&file.path);
                }
            }
            Row::Hit(..) => {
                if self.files.contains(&file.path) {
                    // One match back in, out of a file left out: the
                    // file's other matches stay out.
                    self.files.remove(&file.path);
                    let rest = file
                        .hits
                        .iter()
                        .filter(|other| *other != hit)
                        .map(|other| (other.line, other.column))
                        .collect();
                    if file.hits.len() > 1 {
                        self.hits.insert(file.path.clone(), rest);
                    }
                    return;
                }
                let place = (hit.line, hit.column);
                let set = self.hits.entry(file.path.clone()).or_default();
                if !set.remove(&place) {
                    set.insert(place);
                }
                if set.is_empty() {
                    self.hits.remove(&file.path);
                } else if file.hits.iter().all(|h| set.contains(&(h.line, h.column))) {
                    self.hits.remove(&file.path);
                    self.files.insert(file.path.clone());
                }
            }
        }
    }

    /// Whether the row is left out.
    #[must_use]
    pub fn is_left_out(&self, results: &Results, row: Row) -> bool {
        let Some((file, hit)) = results.hit(row) else {
            return false;
        };
        if self.files.contains(&file.path) {
            return true;
        }
        match row {
            Row::File(_) => false,
            Row::Hit(..) => self
                .hits
                .get(&file.path)
                .is_some_and(|set| set.contains(&(hit.line, hit.column))),
        }
    }

    /// How many of the listed matches are left out.
    #[must_use]
    pub fn count(&self, results: &Results) -> usize {
        results
            .files
            .iter()
            .map(|file| {
                if self.files.contains(&file.path) {
                    file.hits.len()
                } else {
                    self.hits.get(&file.path).map_or(0, |set| {
                        file.hits
                            .iter()
                            .filter(|hit| set.contains(&(hit.line, hit.column)))
                            .count()
                    })
                }
            })
            .sum()
    }

    /// What is left out of the folder at place `folder` in a search
    /// across folders, by paths from that folder.
    #[must_use]
    pub fn of_folder(&self, folder: usize) -> Self {
        let prefix = format!("{folder}/");
        let strip = |path: &String| path.strip_prefix(&prefix).map(str::to_owned);
        Self {
            files: self.files.iter().filter_map(strip).collect(),
            hits: self
                .hits
                .iter()
                .filter_map(|(path, set)| Some((strip(path)?, set.clone())))
                .collect(),
        }
    }

    /// `search.replace`'s `leave_out`.
    #[must_use]
    pub fn args(&self) -> Value {
        let mut files: Vec<&String> = self.files.iter().collect();
        files.sort();
        let mut out: Vec<Value> = files
            .into_iter()
            .map(|path| json!({"path": path}))
            .collect();
        let mut paths: Vec<&String> = self.hits.keys().collect();
        paths.sort();
        for path in paths {
            let mut places: Vec<&(u64, u64)> = self.hits[path].iter().collect();
            places.sort();
            let hits: Vec<Value> = places
                .into_iter()
                .map(|(line, column)| json!({"line": line, "column": column}))
                .collect();
            out.push(json!({"path": path, "hits": hits}));
        }
        Value::Array(out)
    }
}

/// What Replace All asks before it writes: a heading and the words
/// under it.
#[must_use]
pub fn replace_question(
    pattern: &str,
    replacement: &str,
    results: &Results,
    left_out: &LeftOut,
) -> (String, String) {
    let left = left_out.count(results);
    let becomes = if replacement.is_empty() {
        "is removed".to_owned()
    } else {
        format!("becomes \"{replacement}\"")
    };
    let but_for = if left == 0 {
        String::new()
    } else {
        format!(", but for the {left} left out")
    };
    let mut detail = format!(
        "Every \"{pattern}\" {becomes}{but_for}. The files are written at once; \
         Undo puts them back while they are as the replace left them."
    );
    if results.progress.truncated || !results.progress.done {
        detail.push_str(&format!(
            " There are more than the {} listed, and all of them are replaced{}.",
            plural(results.listed() as u64, "result"),
            if left == 0 { "" } else { " but those left out" }
        ));
        return ("Replace every result in the folder?".to_owned(), detail);
    }
    let replaced = results.listed() - left;
    let files = results
        .files
        .iter()
        .filter(|file| {
            !file.hits.is_empty()
                && !left_out.files.contains(&file.path)
                && left_out
                    .hits
                    .get(&file.path)
                    .is_none_or(|set| set.len() < file.hits.len())
        })
        .count();
    (
        format!(
            "Replace {} in {}?",
            plural(replaced as u64, "result"),
            plural(files as u64, "file")
        ),
        detail,
    )
}

fn strings(answer: &Value, key: &str) -> Vec<String> {
    answer
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| {
            item.as_str()
                .or_else(|| item.get("path").and_then(Value::as_str))
                .map(str::to_owned)
        })
        .collect()
}

fn count_of(answer: &Value, key: &str) -> u64 {
    match answer.get(key) {
        Some(Value::Array(items)) => items.len() as u64,
        Some(other) => other.as_u64().unwrap_or(0),
        None => 0,
    }
}

/// The answers of a replace (or an undo) in each of several folders, as
/// one: counts added, lists put together.
#[must_use]
pub fn merged(answers: &[Value]) -> Value {
    let mut merged = Map::new();
    for answer in answers {
        let Some(fields) = answer.as_object() else {
            continue;
        };
        for (key, value) in fields {
            match (merged.get_mut(key), value) {
                (Some(Value::Array(all)), Value::Array(more)) => all.extend(more.iter().cloned()),
                (Some(Value::Number(all)), Value::Number(more)) => {
                    let sum = all.as_u64().unwrap_or(0) + more.as_u64().unwrap_or(0);
                    *all = sum.into();
                }
                (Some(_), _) => {}
                (None, value) => {
                    merged.insert(key.clone(), value.clone());
                }
            }
        }
    }
    Value::Object(merged)
}

/// What a replace did, in a line, and what it passed over, if anything.
#[must_use]
pub fn replace_outcome(answer: &Value) -> (String, Option<String>) {
    let files = count_of(answer, "files");
    let replacements = count_of(answer, "replacements");
    let skipped = strings(answer, "skipped");
    let failed = strings(answer, "failed");
    let left = skipped.len() + failed.len();
    let left_over = if left == 0 {
        String::new()
    } else {
        format!(
            "; {left} file{} left",
            if left == 1 { " was" } else { "s were" }
        )
    };
    let line = if replacements == 0 {
        if left == 0 {
            "Nothing to replace".to_owned()
        } else {
            format!("Nothing replaced{left_over}")
        }
    } else {
        format!(
            "Replaced {replacements} in {}{left_over}",
            plural(files, "file")
        )
    };
    (line, passed_over(&[], &skipped, &failed))
}

/// What an undo did, in a line, and what it passed over, if anything.
#[must_use]
pub fn undo_outcome(answer: &Value) -> (String, Option<String>) {
    let files = count_of(answer, "files");
    let changed = strings(answer, "changed");
    let skipped = strings(answer, "skipped");
    let failed = strings(answer, "failed");
    let left = changed.len() + skipped.len() + failed.len();
    let left_over = if left == 0 {
        String::new()
    } else {
        format!(
            "; {left} file{} left",
            if left == 1 { " was" } else { "s were" }
        )
    };
    let line = if files == 0 {
        if left == 0 {
            "Nothing to put back".to_owned()
        } else {
            format!("Nothing put back{left_over}")
        }
    } else {
        format!("Put back {}{left_over}", plural(files, "file"))
    };
    (line, passed_over(&changed, &skipped, &failed))
}

fn passed_over(changed: &[String], skipped: &[String], failed: &[String]) -> Option<String> {
    let mut parts = Vec::new();
    if !changed.is_empty() {
        parts.push(format!(
            "Changed since the replace, or gone, and left alone:\n{}",
            changed.join("\n")
        ));
    }
    if !skipped.is_empty() {
        parts.push(format!(
            "Open with unsaved changes, and left alone:\n{}",
            skipped.join("\n")
        ));
    }
    if !failed.is_empty() {
        parts.push(format!("Could not be written:\n{}", failed.join("\n")));
    }
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

/// What has been looked for before: the up arrow in the search field
/// steps back through it and the down arrow comes forward, back to what
/// was being typed. A port of the Mac's `SearchHistory`.
#[derive(Clone, Debug, Default)]
pub struct History {
    /// Oldest first, each once.
    entries: Vec<String>,
    /// Which entry stepping is on, and what was in the field before.
    stepping: Option<(usize, String)>,
}

impl History {
    /// The most kept; past it, the oldest go.
    pub const MOST: usize = 50;

    /// A history of `entries`, oldest first, as a session kept it: each
    /// once, the newest [`Self::MOST`], nothing empty.
    #[must_use]
    pub fn of(entries: &[String]) -> Self {
        let mut history = Self::default();
        for entry in entries {
            history.add(entry);
        }
        history
    }

    /// What was looked for, oldest first.
    #[must_use]
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// Takes in that `text` was looked for: it is the newest.
    pub fn add(&mut self, text: &str) {
        self.stepping = None;
        if text.is_empty() {
            return;
        }
        self.entries.retain(|entry| entry != text);
        self.entries.push(text.to_owned());
        if self.entries.len() > Self::MOST {
            let extra = self.entries.len() - Self::MOST;
            self.entries.drain(..extra);
        }
    }

    /// For the up arrow in a field holding `shown`: the one before.
    pub fn older(&mut self, shown: &str) -> Option<String> {
        if let Some((at, _)) = &self.stepping
            && self.entries[*at] != shown
        {
            self.stepping = None;
        }
        match self.stepping.take() {
            None => {
                let at = self.entries.iter().rposition(|entry| entry != shown)?;
                self.stepping = Some((at, shown.to_owned()));
                Some(self.entries[at].clone())
            }
            Some((at, typed)) => {
                if at == 0 {
                    self.stepping = Some((at, typed));
                    return None;
                }
                self.stepping = Some((at - 1, typed));
                Some(self.entries[at - 1].clone())
            }
        }
    }

    /// For the down arrow: the one after, and after the newest what was
    /// being typed. None when nobody is stepping.
    pub fn newer(&mut self, shown: &str) -> Option<String> {
        let (at, typed) = self.stepping.take()?;
        if self.entries[at] != shown {
            return None;
        }
        if at + 1 >= self.entries.len() {
            return Some(typed);
        }
        self.stepping = Some((at + 1, typed));
        Some(self.entries[at + 1].clone())
    }
}

/// What a find looks for, taken from what is selected (`selected`, one
/// text a cursor): one selection, on one line, with something in it, as
/// the Mac's `DocumentFind.seed`. As a regular expression it is still
/// that text and no more. `None` for anything else.
#[must_use]
pub fn seed(selected: &[String], regex: bool) -> Option<String> {
    let [text] = selected else {
        return None;
    };
    if text.is_empty() || text.contains(['\n', '\r']) {
        return None;
    }
    if !regex {
        return Some(text.clone());
    }
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if "\\.+*?()|[]{}^$#&-~".contains(character) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    Some(escaped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_files_are_marked_by_their_paths_here() {
        let mut results = Results::default();
        results.take(&json!({"files": [
            {"path": "a.rs", "hits": [{"line": 0, "column": 0, "length": 1, "text": "a"}]},
            {"path": "b.rs", "hits": [{"line": 0, "column": 0, "length": 1, "text": "b"}]},
        ], "done": true}));
        assert!(!results.is_stale());
        assert!(results.mark_stale(&json!({"files": ["b.rs"], "unmatched_changed": []})));
        assert!(results.is_stale());
        assert!(!results.is_stale_row(Row::File(0)));
        assert!(results.is_stale_row(Row::Hit(1, 0)));
        // Asked again with nothing new: nothing to draw.
        assert!(!results.mark_stale(&json!({"files": ["b.rs"], "unmatched_changed": []})));
        // A file with no match changed: the list may be missing one.
        assert!(results.mark_stale(&json!({"files": [], "unmatched_changed": ["c.rs"]})));
        assert!(results.is_stale());
        assert!(results.stale.is_empty());

        let mut across = Results::across(2);
        assert!(across.mark_stale(&json!({"folders": [
            {"workspace": 1, "files": [], "unmatched_changed": []},
            {"workspace": 2, "files": ["x.rs"], "unmatched_changed": []},
        ]})));
        assert!(across.stale.contains("1/x.rs"));
        assert!(!across.changed_elsewhere);
    }

    #[test]
    fn a_servers_places_are_listed_as_a_search_would_be() {
        let place = |path: &str, line, column, end_column| crate::lsp::Location {
            path: path.to_owned(),
            span: crate::lsp::Span {
                line,
                column,
                end_line: line,
                end_column,
            },
            text: Some("run()".to_owned()),
        };
        let places = [
            place("/r/src/a.rs", 1, 4, 7),
            place("/r/src/a.rs", 0, 0, 3),
            place("/lib/b.rs", 0, 2, 5),
        ];
        let answer = places_answer(&places, &["/r".into()], |path| {
            (path == "/r/src/a.rs").then(|| "run\n    run()\n".to_owned())
        });
        let mut results = Results::default();
        assert_eq!(results.take(&answer), 2);
        assert_eq!(results.files[0].path, "src/a.rs");
        assert_eq!(results.files[1].path, "/lib/b.rs");
        let hit = &results.files[0].hits[0];
        assert_eq!(
            (hit.text.as_str(), hit.text_column, hit.length),
            ("    run()", 4, 3)
        );
        // A file that cannot be read shows what the server said.
        assert_eq!(results.files[1].hits[0].text, "run()");
        assert_eq!(results.summary(), "3 results in 2 files");
    }

    #[test]
    fn places_of_several_folders_are_named_by_their_folder() {
        let place = |path: &str| crate::lsp::Location {
            path: path.to_owned(),
            span: crate::lsp::Span {
                line: 0,
                column: 0,
                end_line: 0,
                end_column: 3,
            },
            text: None,
        };
        let places = [place("/b/x.rs"), place("/a/y.rs"), place("/c/z.rs")];
        let answer = places_answer(&places, &["/a".into(), "/b".into()], |_| None);
        let mut results = Results::default();
        results.take(&answer);
        let paths: Vec<&str> = results
            .files
            .iter()
            .map(|file| file.path.as_str())
            .collect();
        assert_eq!(paths, ["1/x.rs", "0/y.rs", "/c/z.rs"]);
    }

    fn answer() -> Value {
        json!({
            "files": [
                {"path": "a.rs", "hits": [
                    {"line": 0, "column": 4, "length": 3, "text": "let foo = 1;", "text_column": 4},
                    {"line": 2, "column": 0, "length": 3, "text": "foo()", "text_column": 0},
                ]},
                {"path": "b/c.rs", "hits": [
                    {"line": 9, "column": 2, "length": 3, "text": "  foo", "text_column": 2,
                     "end_line": 10, "end_column": 1},
                ]},
            ],
            "done": true, "cancelled": false, "truncated": false,
            "searched_files": 7, "matched_files": 2, "matches": 3,
        })
    }

    fn results() -> Results {
        let mut results = Results::default();
        assert_eq!(results.take(&answer()), 2);
        results
    }

    #[test]
    fn a_query_asks_with_its_options_and_patterns() {
        let query = Query {
            pattern: "foo".into(),
            regex: true,
            include: "src/**, *.rs,,".into(),
            exclude: " target ".into(),
            ..Query::default()
        };
        assert_eq!(
            query.start(3, None),
            json!({"workspace": 3, "pattern": "foo", "regex": true, "case_sensitive": false,
                   "whole_word": false, "include": ["src/**", "*.rs"], "exclude": ["target"]})
        );
        assert_eq!(query.start(3, Some("bar"))["replacement"], "bar");
        let replace = query.replace(3, "bar", &LeftOut::default());
        assert_eq!(replace["replacement"], "bar");
        assert_eq!(replace["leave_out"], json!([]));
    }

    #[test]
    fn a_search_across_folders_keeps_each_folder_s_files_apart() {
        let query = Query {
            pattern: "foo".into(),
            ..Query::default()
        };
        let args = query.start_across(&[3, 5], None);
        assert_eq!(args["workspaces"], json!([3, 5]));
        assert!(args.get("workspace").is_none());
        let mut results = Results::across(2);
        assert_eq!(results.after_args(), json!([0, 0]));
        let mut second = answer();
        second["files"] = json!([second["files"][1].clone()]);
        let both = json!({
            "folders": [answer(), second],
            "done": true, "cancelled": false, "truncated": false,
            "searched_files": 9, "matched_files": 3, "matches": 4,
        });
        assert_eq!(results.take(&both), 3);
        assert_eq!(results.after_args(), json!([2, 1]));
        assert_eq!(results.files[2].path, "1/b/c.rs");
        assert_eq!(results.progress.matches, 4);
        // What is left out is said to each folder by its own paths.
        let mut left_out = LeftOut::default();
        left_out.toggle(&results, Row::File(2));
        assert_eq!(left_out.of_folder(1).args(), json!([{"path": "b/c.rs"}]));
        assert_eq!(left_out.of_folder(0).args(), json!([]));
    }

    #[test]
    fn answers_of_several_folders_add_up() {
        let merged = merged(&[
            json!({"files": 2, "replacements": 5, "skipped": ["a"], "undo": 7}),
            json!({"files": 1, "replacements": 1, "skipped": ["b"], "undo": 9}),
        ]);
        assert_eq!(merged["files"], 3);
        assert_eq!(merged["replacements"], 6);
        assert_eq!(merged["skipped"], json!(["a", "b"]));
    }

    #[test]
    fn a_poll_is_taken_in_after_what_came_before() {
        let mut results = results();
        assert_eq!(results.after(), 2);
        assert_eq!(results.listed(), 3);
        assert_eq!(
            results.rows(),
            vec![
                Row::File(0),
                Row::Hit(0, 0),
                Row::Hit(0, 1),
                Row::File(1),
                Row::Hit(1, 0)
            ]
        );
        assert_eq!(results.summary(), "3 results in 2 files");
        assert_eq!(results.hit(Row::Hit(1, 0)).unwrap().1.end(), (10, 1));
        assert_eq!(results.hit(Row::Hit(0, 0)).unwrap().1.end(), (0, 7));
        assert_eq!(results.hit(Row::File(0)).unwrap().1.line, 0);
        results.take(&json!({"files": [], "done": false, "matches": 0}));
        assert_eq!(results.after(), 2);
        assert_eq!(results.summary(), "Searching...");
    }

    #[test]
    fn the_summary_says_how_far_it_got() {
        let mut results = Results::default();
        results.take(&json!({"done": true, "matches": 0}));
        assert_eq!(results.summary(), "No results");
        results.take(&json!({"done": false, "matches": 1, "matched_files": 1}));
        assert_eq!(results.summary(), "Searching... 1 result in 1 file");
        results.take(&json!({"done": true, "truncated": true, "matches": 5, "matched_files": 2}));
        assert_eq!(
            results.summary(),
            "5 results in 2 files (stopped: there are more)"
        );
    }

    #[test]
    fn an_excerpt_drops_the_indent_and_cuts_a_long_lead() {
        let hit = |text: &str, at: u64, length: u64| Hit {
            line: 0,
            column: at,
            length,
            text: text.into(),
            text_column: at,
            replaced: None,
            end: None,
        };
        assert_eq!(
            hit("\t  let foo = 1;\n", 7, 3).excerpt(24),
            ("let ".into(), "foo".into(), " = 1;".into())
        );
        assert_eq!(
            hit("abcdefghij foo", 11, 3).excerpt(4),
            ("...hij ".into(), "foo".into(), String::new())
        );
        // UTF-16 columns past a letter of two units.
        assert_eq!(
            hit("\u{1F600}x foo", 4, 3).excerpt(24),
            ("\u{1F600}x ".into(), "foo".into(), String::new())
        );
        assert_eq!(byte_at("\u{e9}a", 1), 2);
        assert_eq!(byte_at("ab", 9), 2);
    }

    #[test]
    fn individual_exclusions_toggle_the_file_and_confirmation() {
        let results = results();
        let mut out = LeftOut::default();
        out.toggle(&results, Row::Hit(0, 0));
        assert!(!out.is_left_out(&results, Row::File(0)));
        out.toggle(&results, Row::Hit(0, 1));
        assert!(out.is_left_out(&results, Row::File(0)));
        assert_eq!(out.count(&results), 2);
        assert_eq!(out.args(), json!([{"path":"a.rs"}]));
        assert_eq!(
            replace_question("foo", "bar", &results, &out).0,
            "Replace 1 result in 1 file?"
        );
        out.toggle(&results, Row::File(0));
        assert_eq!(out.args(), json!([]));
        assert_eq!(out.count(&results), 0);
        assert_eq!(
            replace_question("foo", "bar", &results, &out).0,
            "Replace 3 results in 2 files?"
        );
    }

    #[test]
    fn rows_are_left_out_and_taken_back() {
        let results = results();
        let mut out = LeftOut::default();
        out.toggle(&results, Row::Hit(0, 1));
        assert!(out.is_left_out(&results, Row::Hit(0, 1)));
        assert!(!out.is_left_out(&results, Row::Hit(0, 0)));
        assert!(!out.is_left_out(&results, Row::File(0)));
        assert_eq!(out.count(&results), 1);
        assert_eq!(
            out.args(),
            json!([{"path": "a.rs", "hits": [{"line": 2, "column": 0}]}])
        );
        out.toggle(&results, Row::File(1));
        assert!(out.is_left_out(&results, Row::Hit(1, 0)));
        assert_eq!(out.count(&results), 2);
        assert_eq!(
            out.args(),
            json!([{"path": "b/c.rs"}, {"path": "a.rs", "hits": [{"line": 2, "column": 0}]}])
        );
        // One match of a file left out comes back; the rest stay out.
        out.toggle(&results, Row::File(0));
        out.toggle(&results, Row::Hit(0, 0));
        assert!(!out.is_left_out(&results, Row::Hit(0, 0)));
        assert!(out.is_left_out(&results, Row::Hit(0, 1)));
        out.toggle(&results, Row::Hit(0, 1));
        out.toggle(&results, Row::File(1));
        assert_eq!(out, LeftOut::default());
    }

    #[test]
    fn replace_all_asks_in_words_and_says_what_it_did() {
        let results = results();
        let mut out = LeftOut::default();
        let (heading, detail) = replace_question("foo", "bar", &results, &out);
        assert_eq!(heading, "Replace 3 results in 2 files?");
        assert!(
            detail.starts_with("Every \"foo\" becomes \"bar\"."),
            "{detail}"
        );
        out.toggle(&results, Row::File(1));
        let (heading, detail) = replace_question("foo", "", &results, &out);
        assert_eq!(heading, "Replace 2 results in 1 file?");
        assert!(
            detail.contains("is removed, but for the 1 left out"),
            "{detail}"
        );

        assert_eq!(
            replace_outcome(&json!({"files": 2, "replacements": 3, "skipped": [], "failed": []})),
            ("Replaced 3 in 2 files".to_owned(), None)
        );
        let (line, more) =
            replace_outcome(&json!({"files": 0, "replacements": 0, "skipped": ["a.rs"]}));
        assert_eq!(line, "Nothing replaced; 1 file was left");
        assert_eq!(
            more.as_deref(),
            Some("Open with unsaved changes, and left alone:\na.rs")
        );
        assert_eq!(
            undo_outcome(&json!({"files": 2, "changed": [], "skipped": [], "failed": []})).0,
            "Put back 2 files"
        );
    }

    #[test]
    fn the_history_steps_back_and_comes_forward() {
        let mut history = History::default();
        history.add("one");
        history.add("two");
        history.add("");
        assert_eq!(history.entries(), ["one", "two"]);
        assert_eq!(history.older("typ").as_deref(), Some("two"));
        assert_eq!(history.older("two").as_deref(), Some("one"));
        assert_eq!(history.older("one"), None);
        assert_eq!(history.newer("one").as_deref(), Some("two"));
        assert_eq!(history.newer("two").as_deref(), Some("typ"));
        assert_eq!(history.newer("typ"), None);
        // What is in the field already is not a step back.
        assert_eq!(history.older("two").as_deref(), Some("one"));
        history.add("one");
        assert_eq!(history.entries(), ["two", "one"]);
        for n in 0..60 {
            history.add(&n.to_string());
        }
        assert_eq!(history.entries().len(), History::MOST);
    }

    #[test]
    fn a_find_is_seeded_from_one_selection_on_one_line() {
        let one = |text: &str| vec![text.to_owned()];
        assert_eq!(seed(&one("needle"), false).as_deref(), Some("needle"));
        assert_eq!(seed(&one("a.b(c)"), true).as_deref(), Some(r"a\.b\(c\)"));
        assert_eq!(seed(&one(""), false), None);
        assert_eq!(seed(&one("two\nlines"), false), None);
        assert_eq!(seed(&[], false), None);
        assert_eq!(seed(&["a".to_owned(), "b".to_owned()], false), None);
    }
}
