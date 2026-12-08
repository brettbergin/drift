//! Flow: the ways, by calls, from where a stranger's data comes into a
//! folder's code to where it must not reach unchecked (docs/flow.md). The
//! engine finds them (`flow.*`); this is what it found, as the shell holds
//! it, says it, and lists it. A port of the Mac's `Flow` and `FlowList`
//! (Sources/DriftCore/Flow.swift).
//!
//! It is reachability, not proof: a path says calls lead from a source to
//! a sink, and how each step of it was worked out. Nothing here words one
//! as a finding that data arrives.

#![allow(
    missing_docs,
    reason = "the fields are the engine's answers, described in docs/flow.md and docs/commands.md"
)]

use std::collections::BTreeSet;

use serde::Deserialize;

/// Where something is in a file. Lines count from 0, and columns are
/// UTF-16 units.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Place {
    pub line: u64,
    pub column: u64,
    #[serde(default)]
    pub end_line: u64,
    #[serde(default)]
    pub end_column: u64,
}

/// One end of a path: its source, or its sink.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct End {
    /// The rule that makes the place what it is.
    pub rule: String,
    pub kind: String,
    pub file: String,
    /// The function it is in: empty for one with no name, `None` for what
    /// is in no function.
    #[serde(default)]
    pub function: Option<String>,
    #[serde(default)]
    pub function_at: Option<Place>,
    pub at: Place,
    /// Its line, to show.
    #[serde(default)]
    pub text: String,
}

/// What a hop is.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum HopKind {
    /// What the caller has, the function called is handed.
    Calls,
    /// What the function called has, it hands back to the caller.
    Returns,
    /// What a function has, one written inside it can see.
    Encloses,
}

/// How a hop was worked out.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Resolved {
    /// `name`, `import`, `server`, or `written`.
    pub how: String,
    #[serde(default)]
    pub candidates: Option<u64>,
    #[serde(default)]
    pub same_file: Option<bool>,
}

/// One step between two functions.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Hop {
    pub kind: HopKind,
    pub file: String,
    pub at: Place,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
    pub to_file: String,
    pub to_at: Place,
    #[serde(default)]
    pub resolved: Resolved,
    #[serde(default)]
    pub confidence: f64,
}

/// What was said of a path.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Fine,
    Fix,
}

impl Verdict {
    /// As a sentence says it.
    pub fn said(self) -> &'static str {
        match self {
            Self::Fine => "fine",
            Self::Fix => "needs fixing",
        }
    }

    /// As `flow.review` takes it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Fine => "fine",
            Self::Fix => "fix",
        }
    }
}

/// A verdict on a path, and why.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Review {
    pub verdict: Verdict,
    #[serde(default)]
    pub note: String,
}

/// How a path stands against a change to the folder.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Changed {
    pub touched: bool,
    pub new: bool,
}

/// A way from a source to a sink.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Path {
    pub source: End,
    #[serde(default)]
    pub hops: Vec<Hop>,
    pub sink: End,
    #[serde(default)]
    pub confidence: f64,
    #[serde(default)]
    pub fingerprint: Option<String>,
    #[serde(default)]
    pub review: Option<Review>,
    #[serde(default)]
    pub changed: Option<Changed>,
}

/// What a look was asked about one function: what reaches it, or where
/// what it has goes.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Reaches,
    Goes,
}

impl What {
    /// As `flow.start`'s `ask` takes it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Reaches => "reaches",
            Self::Goes => "goes",
        }
    }
}

/// The one function a look was asked about.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Asked {
    pub what: What,
    pub file: String,
    #[serde(default)]
    pub function: String,
    pub at: Place,
}

impl Asked {
    /// What was asked, and how many paths answer it: "What reaches
    /// run_query: 2 paths".
    pub fn said(&self, paths: usize) -> String {
        let name = if self.function.is_empty() {
            "this function"
        } else {
            &self.function
        };
        let count = paths_said(paths);
        match self.what {
            What::Reaches => format!("What reaches {name}: {count}"),
            What::Goes => format!("Where {name} goes: {count}"),
        }
    }

    /// The same asked again, as `flow.start`'s `ask`: of the function of
    /// its name nearest where it was, so lines written above it do not
    /// lose it.
    pub fn again(&self) -> serde_json::Value {
        let mut ask = serde_json::json!({
            "what": self.what.word(),
            "file": self.file,
            "line": self.at.line,
            "column": self.at.column,
        });
        if !self.function.is_empty() {
            ask["name"] = self.function.clone().into();
        }
        ask
    }
}

/// What a look compared with.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Since {
    pub name: String,
    pub commit: String,
}

/// How a look is getting on, and, once it is done, what it found.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Progress {
    pub done: bool,
    #[serde(default)]
    pub cancelled: bool,
    #[serde(default)]
    pub files: u64,
    #[serde(default)]
    pub read: u64,
    #[serde(default)]
    pub paths: Vec<Path>,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub problems: Vec<String>,
    #[serde(default)]
    pub tests_left_out: Option<u64>,
    #[serde(default)]
    pub since: Option<Since>,
    #[serde(default)]
    pub asked: Option<Asked>,
}

impl Progress {
    /// What the panel says over the list: how far a look has got, or what
    /// it found. "2 paths, in 40 files, 3 test files left out".
    pub fn said(&self) -> String {
        if !self.done {
            return if self.files == 0 {
                "Looking through the folder".to_owned()
            } else {
                format!("Looking: read {} of {} files", self.read, self.files)
            };
        }
        if self.cancelled {
            return "Stopped looking".to_owned();
        }
        let count = self.paths.len();
        let mut said = match &self.asked {
            Some(asked) => asked.said(count),
            None => capitalized(&paths_said(count)),
        };
        said.push_str(&format!(
            ", in {} {}",
            self.files,
            if self.files == 1 { "file" } else { "files" }
        ));
        match self.tests_left_out {
            Some(0) | None => {}
            Some(1) => said.push_str(", 1 test file left out"),
            Some(many) => said.push_str(&format!(", {many} test files left out")),
        }
        if self.truncated {
            said.push_str(", stopped at a bound");
        }
        said
    }
}

fn paths_said(count: usize) -> String {
    match count {
        0 => "no paths".to_owned(),
        1 => "1 path".to_owned(),
        _ => format!("{count} paths"),
    }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// A function as a sentence names it.
pub fn named(function: Option<&str>) -> String {
    match function {
        None => "the top of the file".to_owned(),
        Some("") => "a function with no name".to_owned(),
        Some(name) => name.to_owned(),
    }
}

fn placed(end: &End) -> String {
    match &end.function {
        None => "at the top of the file".to_owned(),
        Some(function) => format!("in {}", named(Some(function))),
    }
}

impl Hop {
    /// What the hop does, and to what: "Calls run".
    pub fn title(&self) -> String {
        let does = match self.kind {
            HopKind::Calls => "Calls",
            HopKind::Returns => "Hands back to",
            HopKind::Encloses => "Encloses",
        };
        format!("{does} {}", named(self.to.as_deref()))
    }

    /// How it was worked out, in a few words.
    pub fn worked_out(&self) -> String {
        let many = self.resolved.candidates.unwrap_or(1);
        match self.resolved.how.as_str() {
            "import" if many == 1 => {
                "by import: the function of that name in the file it is imported from".to_owned()
            }
            "import" => format!(
                "by import: one of {many} functions of that name in the file it is imported from"
            ),
            "server" if many == 1 => {
                "by the language server: the function it says is called".to_owned()
            }
            "server" => {
                format!("by the language server: one of {many} functions it says may be called")
            }
            "name" => match (many, self.resolved.same_file == Some(true)) {
                (1, true) => "by name: the function of that name in this file".to_owned(),
                (1, false) => "by name: the only function of that name".to_owned(),
                (many, true) => {
                    format!("by name: one of {many} functions of that name in this file")
                }
                (many, false) => format!("by name: one of {many} functions of that name"),
            },
            _ => "written inside it".to_owned(),
        }
    }
}

/// What a step of a path is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StepKind {
    Source,
    Hop,
    Sink,
}

impl StepKind {
    /// Its name, as a mark's note says it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Hop => "hop",
            Self::Sink => "sink",
        }
    }

    /// The kind a mark's note names.
    pub fn from_word(word: &str) -> Option<Self> {
        match word {
            "source" => Some(Self::Source),
            "hop" => Some(Self::Hop),
            "sink" => Some(Self::Sink),
            _ => None,
        }
    }
}

/// A step of a path, as a list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub kind: StepKind,
    pub title: String,
    pub detail: String,
    pub file: String,
    pub at: Place,
    pub text: String,
}

impl Step {
    /// Where it is, as a person writes it: `app.py:7`.
    pub fn place(&self) -> String {
        format!("{}:{}", self.file, self.at.line + 1)
    }
}

impl Path {
    /// What the path is called: where it starts, and where it ends.
    pub fn title(&self) -> String {
        format!("{} to {}", self.source.rule, self.sink.rule)
    }

    /// How long it is and how far to trust it: "2 hops, trust 0.36".
    pub fn summary(&self) -> String {
        let long = match self.hops.len() {
            0 => "in one function".to_owned(),
            1 => "1 hop".to_owned(),
            many => format!("{many} hops"),
        };
        let hundredths = (self.confidence * 100.0).round() as i64;
        if hundredths == 0 {
            return format!("{long}, trust under 0.01");
        }
        format!("{long}, trust {}.{:02}", hundredths / 100, hundredths % 100)
    }

    /// What was said of it: "fine: checked first". `None` if nothing was.
    pub fn review_said(&self) -> Option<String> {
        let review = self.review.as_ref()?;
        let note = review.note.trim();
        Some(if note.is_empty() {
            review.verdict.said().to_owned()
        } else {
            format!("{}: {note}", review.verdict.said())
        })
    }

    /// How it stands against the change the look was compared with.
    pub fn changed_said(&self) -> Option<String> {
        let changed = self.changed?;
        let said: Vec<&str> = [
            changed.new.then_some("new"),
            changed.touched.then_some("on changed lines"),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!said.is_empty()).then(|| said.join(", "))
    }

    /// What a list says under its title.
    pub fn listed_summary(&self) -> String {
        [
            Some(self.summary()),
            self.changed_said(),
            self.review_said(),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
    }

    /// Whether it is the same path as `other`, whatever was said of either.
    pub fn is_same(&self, other: &Path) -> bool {
        self.source == other.source
            && self.hops == other.hops
            && self.sink == other.sink
            && self.fingerprint == other.fingerprint
    }

    /// Its source, each hop, and its sink.
    pub fn steps(&self) -> Vec<Step> {
        let mut steps = vec![Step {
            kind: StepKind::Source,
            title: format!("Source: {}", self.source.rule),
            detail: placed(&self.source),
            file: self.source.file.clone(),
            at: self.source.at,
            text: self.source.text.clone(),
        }];
        steps.extend(self.hops.iter().map(|hop| Step {
            kind: StepKind::Hop,
            title: hop.title(),
            detail: hop.worked_out(),
            file: hop.file.clone(),
            at: hop.at,
            text: hop.text.clone(),
        }));
        steps.push(Step {
            kind: StepKind::Sink,
            title: format!("Sink: {}", self.sink.rule),
            detail: placed(&self.sink),
            file: self.sink.file.clone(),
            at: self.sink.at,
            text: self.sink.text.clone(),
        });
        steps
    }

    /// How many steps it has: its hops, and its two ends.
    pub fn step_count(&self) -> usize {
        self.hops.len() + 2
    }
}

/// The two parts of a list in which something has been said of a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    New,
    Reviewed,
}

/// A row of a flow list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Heading(Section),
    Path(usize),
    Step { path: usize, step: usize },
}

impl Row {
    fn selectable(self) -> bool {
        !matches!(self, Self::Heading(_))
    }
}

/// What flow found, as a list for a panel: each path a row, and under
/// each that is open, its steps. Any number of paths may be open; one row
/// is selected. Once anything has been said of a path, the new paths come
/// first under a heading, then the reviewed under theirs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlowList {
    paths: Vec<Path>,
    opened: BTreeSet<usize>,
    selection: usize,
}

impl FlowList {
    /// The paths: the new ones first, then the reviewed.
    pub fn paths(&self) -> &[Path] {
        &self.paths
    }

    /// Whether path `path` has its steps listed under it.
    pub fn is_open(&self, path: usize) -> bool {
        self.opened.contains(&path)
    }

    /// The rows, in order.
    pub fn rows(&self) -> Vec<Row> {
        let split = self.paths.iter().any(|path| path.review.is_some());
        let mut rows = Vec::new();
        for (index, path) in self.paths.iter().enumerate() {
            if split {
                let reviewed = path.review.is_some();
                let first = index == 0 || self.paths[index - 1].review.is_some() != reviewed;
                if first {
                    rows.push(Row::Heading(if reviewed {
                        Section::Reviewed
                    } else {
                        Section::New
                    }));
                }
            }
            rows.push(Row::Path(index));
            if self.opened.contains(&index) {
                rows.extend((0..path.step_count()).map(|step| Row::Step { path: index, step }));
            }
        }
        rows
    }

    /// How many paths are new, and how many reviewed.
    pub fn counts(&self) -> (usize, usize) {
        let reviewed = self.paths.iter().filter(|p| p.review.is_some()).count();
        (self.paths.len() - reviewed, reviewed)
    }

    /// The index of the selected row.
    pub fn selection(&self) -> usize {
        self.selection
    }

    /// The selected row.
    pub fn selected(&self) -> Option<Row> {
        self.rows().get(self.selection).copied()
    }

    /// The path the selection is in.
    pub fn current(&self) -> Option<usize> {
        match self.selected()? {
            Row::Path(path) | Row::Step { path, .. } => Some(path),
            Row::Heading(_) => None,
        }
    }

    /// The path the selection is in, if it is open: the one whose steps
    /// are marked in the editor.
    pub fn open(&self) -> Option<usize> {
        self.current().filter(|path| self.opened.contains(path))
    }

    /// The step the selected row is, if it is one.
    pub fn selected_step(&self) -> Option<Step> {
        match self.selected()? {
            Row::Step { path, step } => self.paths.get(path)?.steps().get(step).cloned(),
            _ => None,
        }
    }

    /// The step of the open path the selection is on: `(path, step)`.
    pub fn picked(&self) -> Option<(usize, Option<usize>)> {
        match self.selected()? {
            Row::Path(path) => Some((path, None)),
            Row::Step { path, step } => Some((path, Some(step))),
            Row::Heading(_) => None,
        }
    }

    fn go(&mut self, row: Row) {
        if let Some(index) = self.rows().iter().position(|each| *each == row) {
            self.selection = index;
        }
    }

    fn settle(&mut self) {
        let rows = self.rows();
        if rows
            .get(self.selection)
            .is_some_and(|row| !row.selectable())
            && let Some(index) = (self.selection + 1..rows.len())
                .find(|&i| rows[i].selectable())
                .or_else(|| (0..self.selection).rev().find(|&i| rows[i].selectable()))
        {
            self.selection = index;
        }
    }

    /// Takes in what was found. The selection stays on the path and step
    /// it was on, if that path is still there, and each path that was open
    /// and is still there stays open; otherwise the first path is open and
    /// selected.
    pub fn update(&mut self, paths: Vec<Path>) {
        let was = self
            .picked()
            .map(|(path, step)| (self.paths[path].clone(), step));
        let was_open: Vec<Path> = self
            .opened
            .iter()
            .filter_map(|&index| self.paths.get(index).cloned())
            .collect();
        let (new, reviewed): (Vec<Path>, Vec<Path>) =
            paths.into_iter().partition(|path| path.review.is_none());
        self.paths = new.into_iter().chain(reviewed).collect();
        let index_of = |wanted: &Path, paths: &[Path]| paths.iter().position(|p| p.is_same(wanted));
        let still_open: BTreeSet<usize> = was_open
            .iter()
            .filter_map(|path| index_of(path, &self.paths))
            .collect();
        self.selection = 0;
        match was.and_then(|(path, step)| Some((index_of(&path, &self.paths)?, step))) {
            Some((still, step)) => {
                self.opened = still_open;
                match step {
                    Some(step) => self.go(Row::Step { path: still, step }),
                    None => self.go(Row::Path(still)),
                }
            }
            None => {
                self.opened = still_open;
                if !self.paths.is_empty() {
                    self.opened.insert(0);
                }
            }
        }
        self.settle();
    }

    /// Moves the selection by `delta` rows, passing over headings,
    /// stopping at the ends.
    pub fn move_by(&mut self, delta: i64) {
        let rows = self.rows();
        let mut at = self.selection as i64;
        let step = delta.signum();
        for _ in 0..delta.unsigned_abs() {
            let mut next = at + step;
            while next >= 0 && (next as usize) < rows.len() && !rows[next as usize].selectable() {
                next += step;
            }
            if next < 0 || next as usize >= rows.len() {
                break;
            }
            at = next;
        }
        self.selection = at.max(0) as usize;
    }

    /// Selects row `index`, if it can be selected.
    pub fn select(&mut self, index: usize) {
        if self.rows().get(index).is_some_and(|row| row.selectable()) {
            self.selection = index;
        }
    }

    /// Goes to step `step` of path `path`, opening it. Whether there is
    /// such a step.
    pub fn select_step(&mut self, path: usize, step: usize) -> bool {
        if self.paths.get(path).is_none_or(|p| step >= p.step_count()) {
            return false;
        }
        self.opened.insert(path);
        self.go(Row::Step { path, step });
        true
    }

    /// Opens the selected path, or closes it.
    pub fn toggle(&mut self) {
        if let Some(Row::Path(path)) = self.selected() {
            self.toggle_path(path);
        }
    }

    /// Opens path `path`, or closes it, and selects its row.
    pub fn toggle_path(&mut self, path: usize) {
        if path >= self.paths.len() {
            return;
        }
        if !self.opened.remove(&path) {
            self.opened.insert(path);
        }
        self.go(Row::Path(path));
    }

    /// Opens or closes the path the selection is in, as Left and Right
    /// ask: `open` true opens it. A step's row goes to its path's on close.
    pub fn set_open(&mut self, open: bool) {
        let Some(path) = self.current() else { return };
        if open {
            self.opened.insert(path);
        } else {
            self.opened.remove(&path);
            self.go(Row::Path(path));
        }
    }

    /// Opens every path.
    pub fn open_all(&mut self) {
        let was = self.selected();
        self.opened = (0..self.paths.len()).collect();
        if let Some(was) = was {
            self.go(was);
        }
    }

    /// Closes every path.
    pub fn close_all(&mut self) {
        let was = match self.selected() {
            Some(Row::Step { path, .. }) => Some(Row::Path(path)),
            row => row,
        };
        self.opened.clear();
        if let Some(was) = was {
            self.go(was);
        }
    }

    /// Walks the path the selection is in by `delta` steps, opening it if
    /// it is closed: forward from a path's own row is its source, backward
    /// its sink. Whether there was a step to go to.
    pub fn walk(&mut self, delta: i64) -> bool {
        match self.selected() {
            None | Some(Row::Heading(_)) => false,
            Some(Row::Path(path)) => {
                if delta == 0 {
                    return false;
                }
                let last = self.paths[path].step_count() - 1;
                self.opened.insert(path);
                self.go(Row::Step {
                    path,
                    step: if delta > 0 { 0 } else { last },
                });
                true
            }
            Some(Row::Step { path, step }) => {
                let wanted = step as i64 + delta;
                if delta == 0 || wanted < 0 || wanted as usize >= self.paths[path].step_count() {
                    return false;
                }
                self.go(Row::Step {
                    path,
                    step: wanted as usize,
                });
                true
            }
        }
    }

    /// The lines of the open path's steps in `file`, in the order of the
    /// steps: a line two steps are on is listed once, as the first, and is
    /// the selected one if the list is on either. `(line, kind, selected)`.
    pub fn marked_lines(&self, file: &str) -> Vec<(u64, StepKind, bool)> {
        let Some(open) = self.open() else {
            return Vec::new();
        };
        let chosen = match self.selected() {
            Some(Row::Step { path, step }) if path == open => Some(step),
            _ => None,
        };
        let mut lines: Vec<(u64, StepKind, bool)> = Vec::new();
        for (index, step) in self.paths[open].steps().iter().enumerate() {
            if step.file != file {
                continue;
            }
            let selected = chosen == Some(index);
            if let Some(known) = lines.iter_mut().find(|line| line.0 == step.at.line) {
                known.2 |= selected;
            } else {
                lines.push((step.at.line, step.kind, selected));
            }
        }
        lines
    }

    /// The files the open path touches, in the order it comes to them.
    pub fn marked_files(&self) -> Vec<String> {
        let mut files: Vec<String> = Vec::new();
        if let Some(open) = self.open() {
            for step in self.paths[open].steps() {
                if !files.contains(&step.file) {
                    files.push(step.file);
                }
            }
        }
        files
    }
}

/// How a look for where a path came in is getting on, and what it found
/// (`flow.origin_poll`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Origin {
    pub done: bool,
    #[serde(default)]
    pub cancelled: bool,
    #[serde(default)]
    pub searched: u64,
    #[serde(default)]
    pub checked: u64,
    #[serde(default)]
    pub commit: Option<Commit>,
    #[serde(default)]
    pub before: Option<String>,
    #[serde(default)]
    pub uncommitted: bool,
    #[serde(default)]
    pub first: bool,
    #[serde(default)]
    pub problems: Vec<String>,
}

/// A commit, as `git.log` gives one.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Commit {
    pub id: String,
    #[serde(default)]
    pub author: String,
    /// Seconds since 1970.
    #[serde(default)]
    pub time: i64,
    #[serde(default)]
    pub subject: String,
}

impl Commit {
    /// Its short name.
    pub fn short(&self) -> &str {
        self.id.get(..7).unwrap_or(&self.id)
    }
}

impl Origin {
    /// What a window says of it, in one line; `day` writes a commit's time
    /// as a day where the person is.
    pub fn said(&self, day: impl Fn(i64) -> String) -> String {
        if !self.done {
            return if self.searched == 0 {
                "Looking back through the commits".to_owned()
            } else {
                format!(
                    "Looking back through {} commits: read the folder at {}",
                    self.searched, self.checked
                )
            };
        }
        if self.cancelled {
            return "Stopped looking for where the path came in".to_owned();
        }
        if self.uncommitted {
            return "This path came in with changes not yet committed".to_owned();
        }
        let Some(commit) = &self.commit else {
            return self
                .problems
                .first()
                .cloned()
                .unwrap_or_else(|| "Where the path came in could not be found".to_owned());
        };
        let what = if self.first {
            "with the first commit"
        } else {
            "with"
        };
        format!(
            "This path came in {what} {} by {} on {}: {}",
            commit.short(),
            commit.author,
            day(commit.time),
            commit.subject
        )
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    pub(crate) fn path(source_fn: &str, hops: &[(&str, &str)], sink_rule: &str) -> Path {
        let mut from = source_fn.to_owned();
        let hops: Vec<serde_json::Value> = hops
            .iter()
            .enumerate()
            .map(|(index, (to, file))| {
                let hop = json!({
                    "kind": "calls", "file": "app.py",
                    "at": {"line": 10 + index, "column": 4},
                    "text": format!("{to}(q)"), "from": from, "to": to, "to_file": file,
                    "to_at": {"line": index, "column": 4},
                    "resolved": {"how": "name", "candidates": 1, "same_file": false},
                    "confidence": 0.6
                });
                from = (*to).to_owned();
                hop
            })
            .collect();
        serde_json::from_value(json!({
            "source": {"rule": "Flask request data", "kind": "request", "file": "app.py",
                "function": source_fn, "function_at": {"line": 5, "column": 4},
                "at": {"line": 6, "column": 8}, "text": "q = request.args.get('q')"},
            "hops": hops,
            "sink": {"rule": sink_rule, "kind": "sql", "file": "store/db.py",
                "function": from, "function_at": {"line": 0, "column": 4},
                "at": {"line": 1, "column": 4}, "text": "cursor.execute(q)"},
            "confidence": 0.6,
            "fingerprint": format!("{source_fn}-{sink_rule}"),
            "review": null
        }))
        .unwrap()
    }

    #[test]
    fn a_path_is_read_as_the_engine_gives_it_and_said_by_calls() {
        let path = path("search", &[("run_query", "store/db.py")], "SQL execution");
        assert_eq!(path.title(), "Flask request data to SQL execution");
        assert_eq!(path.summary(), "1 hop, trust 0.60");
        let steps = path.steps();
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[0].title, "Source: Flask request data");
        assert_eq!(steps[0].detail, "in search");
        assert_eq!(steps[1].title, "Calls run_query");
        assert_eq!(steps[1].detail, "by name: the only function of that name");
        assert_eq!(steps[2].place(), "store/db.py:2");
    }

    #[test]
    fn a_review_and_a_change_are_said_after_the_summary() {
        let mut path = path("search", &[], "SQL execution");
        path.review = Some(Review {
            verdict: Verdict::Fine,
            note: " checked first ".into(),
        });
        path.changed = Some(Changed {
            touched: true,
            new: true,
        });
        assert_eq!(
            path.listed_summary(),
            "in one function, trust 0.60, new, on changed lines, fine: checked first"
        );
    }

    #[test]
    fn the_first_path_is_open_and_reviewed_ones_go_under_their_heading() {
        let mut list = FlowList::default();
        let mut reviewed = path("a", &[], "SQL");
        reviewed.review = Some(Review {
            verdict: Verdict::Fix,
            note: String::new(),
        });
        list.update(vec![reviewed, path("b", &[("c", "x.py")], "SQL")]);
        assert_eq!(list.paths()[0].source.function.as_deref(), Some("b"));
        assert_eq!(
            list.rows(),
            vec![
                Row::Heading(Section::New),
                Row::Path(0),
                Row::Step { path: 0, step: 0 },
                Row::Step { path: 0, step: 1 },
                Row::Step { path: 0, step: 2 },
                Row::Heading(Section::Reviewed),
                Row::Path(1),
            ]
        );
        assert_eq!(list.selected(), Some(Row::Path(0)));
        assert_eq!(list.counts(), (1, 1));
    }

    #[test]
    fn walking_opens_a_path_and_stops_at_its_ends() {
        let mut list = FlowList::default();
        list.update(vec![path("a", &[("b", "x.py")], "SQL")]);
        list.close_all();
        assert!(list.walk(1));
        assert_eq!(list.selected(), Some(Row::Step { path: 0, step: 0 }));
        assert!(list.walk(1));
        assert!(list.walk(1));
        assert!(!list.walk(1));
        assert_eq!(list.selected_step().unwrap().kind, StepKind::Sink);
        assert!(list.walk(-2));
        assert_eq!(list.selected_step().unwrap().kind, StepKind::Source);
    }

    #[test]
    fn an_update_keeps_the_step_the_list_was_on() {
        let mut list = FlowList::default();
        let first = path("a", &[("b", "x.py")], "SQL");
        let second = path("z", &[], "Shell");
        list.update(vec![first.clone(), second.clone()]);
        list.select_step(1, 1);
        list.update(vec![second, first]);
        assert_eq!(list.selected(), Some(Row::Step { path: 0, step: 1 }));
        assert!(list.is_open(1), "the path open before stays open");
    }

    #[test]
    fn moving_passes_over_headings() {
        let mut list = FlowList::default();
        let mut reviewed = path("a", &[], "SQL");
        reviewed.review = Some(Review {
            verdict: Verdict::Fine,
            note: String::new(),
        });
        list.update(vec![path("b", &[], "SQL"), reviewed]);
        list.close_all();
        assert_eq!(list.selection(), 1);
        list.move_by(1);
        assert_eq!(list.selected(), Some(Row::Path(1)));
        list.move_by(-5);
        assert_eq!(list.selected(), Some(Row::Path(0)));
    }

    #[test]
    fn the_open_path_marks_its_lines_once_each() {
        let mut list = FlowList::default();
        list.update(vec![path("a", &[("b", "x.py")], "SQL")]);
        list.select_step(0, 1);
        assert_eq!(
            list.marked_lines("app.py"),
            vec![(6, StepKind::Source, false), (10, StepKind::Hop, true)]
        );
        assert_eq!(list.marked_files(), vec!["app.py", "store/db.py"]);
        list.close_all();
        assert!(list.marked_lines("app.py").is_empty());
    }

    #[test]
    fn a_look_says_how_it_is_getting_on_and_what_it_found() {
        let mut progress = Progress {
            files: 40,
            read: 12,
            ..Progress::default()
        };
        assert_eq!(progress.said(), "Looking: read 12 of 40 files");
        progress.done = true;
        progress.paths = vec![path("a", &[], "SQL"), path("b", &[], "SQL")];
        progress.tests_left_out = Some(3);
        assert_eq!(
            progress.said(),
            "2 paths, in 40 files, 3 test files left out"
        );
        progress.asked = Some(Asked {
            what: What::Goes,
            file: "app.py".into(),
            function: "search".into(),
            at: Place::default(),
        });
        assert_eq!(
            progress.said(),
            "Where search goes: 2 paths, in 40 files, 3 test files left out"
        );
    }

    #[test]
    fn where_a_path_came_in_is_said_with_its_commit() {
        let origin = Origin {
            done: true,
            commit: Some(Commit {
                id: "0123456789abcdef".into(),
                author: "Ada".into(),
                time: 0,
                subject: "Add search".into(),
            }),
            ..Origin::default()
        };
        assert_eq!(
            origin.said(|_| "1970-01-01".into()),
            "This path came in with 0123456 by Ada on 1970-01-01: Add search"
        );
        let looking = Origin {
            searched: 100,
            checked: 3,
            ..Origin::default()
        };
        assert_eq!(
            looking.said(|_| String::new()),
            "Looking back through 100 commits: read the folder at 3"
        );
    }
}
