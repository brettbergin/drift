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
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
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
    /// What was put to the language servers (`[look] servers`).
    #[serde(default)]
    pub servers: Option<Servers>,
}

/// The calls a look put to the language servers, and how many answered.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Servers {
    /// Whether it is still asking: the look is not done till it is not.
    pub asking: bool,
    /// How many calls were asked about.
    pub asked: u64,
    /// How many the servers answered.
    pub answered: u64,
}

impl Progress {
    /// What the panel says over the list: how far a look has got, or what
    /// it found. "2 paths, in 40 files, 3 test files left out".
    pub fn said(&self) -> String {
        if !self.done {
            if let Some(servers) = self.servers.as_ref().filter(|servers| servers.asking) {
                return if servers.asked == 0 {
                    "Asking the language servers where calls go".to_owned()
                } else {
                    format!(
                        "Asking the language servers: {} of {} calls answered",
                        servers.answered, servers.asked
                    )
                };
            }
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

    /// What its row in a list is called, grouped `grouping`'s way: what
    /// the group's heading does not already say. Under a kind, where it
    /// starts and ends ("app.py:7 to db.py:2", or "app.py:7 to line 12" in
    /// one file); under a sink, its source's rule and then that; under the
    /// file it ends in, its kind, where it starts, and the line it ends on.
    pub fn row_title(&self, grouping: Grouping) -> String {
        match grouping {
            Grouping::None => self.title(),
            Grouping::Sink => format!("{}: {}", self.source.rule, self.row_title(Grouping::Kind)),
            Grouping::Kind => {
                let name = |file: &str| file.rsplit('/').next().unwrap_or(file).to_owned();
                let from = format!("{}:{}", name(&self.source.file), self.source.at.line + 1);
                if self.source.file == self.sink.file {
                    format!("{from} to line {}", self.sink.at.line + 1)
                } else {
                    format!(
                        "{from} to {}:{}",
                        name(&self.sink.file),
                        self.sink.at.line + 1
                    )
                }
            }
            Grouping::File => {
                let name = self
                    .source
                    .file
                    .rsplit('/')
                    .next()
                    .unwrap_or(&self.source.file);
                format!(
                    "{}: {name}:{} to line {}",
                    self.title(),
                    self.source.at.line + 1,
                    self.sink.at.line + 1
                )
            }
        }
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    New,
    Reviewed,
}

/// How a list puts its paths together under headings it can fold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Grouping {
    /// By kind: the rule at each end, as "Command line to Code
    /// evaluation".
    #[default]
    Kind,
    /// By the sink's rule alone: what must not be reached, as "SQL
    /// execution", whatever reaches it.
    Sink,
    /// By the file the path ends in: where the data must not reach.
    File,
    /// Not at all: one path after another, as they were found.
    None,
}

impl Grouping {
    /// Every way, in the order a menu lists them.
    pub const ALL: [Grouping; 4] = [
        Grouping::Kind,
        Grouping::Sink,
        Grouping::File,
        Grouping::None,
    ];

    /// The way `flow.group_by` names: `"kind"`, `"sink"`, `"file"`, `"none"`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|way| way.key_name() == name)
    }

    /// Its name in `flow.group_by` and the Group By action.
    #[must_use]
    pub fn key_name(self) -> &'static str {
        match self {
            Self::Kind => "kind",
            Self::Sink => "sink",
            Self::File => "file",
            Self::None => "none",
        }
    }

    /// What a menu calls it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Kind => "Kind",
            Self::Sink => "Sink",
            Self::File => "File",
            Self::None => "None",
        }
    }

    /// What a path is put under: its kind, or its sink's file.
    pub fn key(self, path: &Path) -> String {
        match self {
            Self::Kind => path.title(),
            Self::Sink => path.sink.rule.clone(),
            Self::File => path.sink.file.clone(),
            Self::None => String::new(),
        }
    }
}

/// A group of a list: the paths of one section that share a key, which
/// lie together from `start`, the most trusted first.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub section: Section,
    /// What they share: a kind, or a file.
    pub key: String,
    pub start: usize,
    pub count: usize,
    /// How far the most trusted of them is to be trusted.
    pub trust: f64,
}

impl Group {
    /// The paths in it.
    pub fn paths(&self) -> std::ops::Range<usize> {
        self.start..self.start + self.count
    }
}

/// Paths a list is to hold more of than this have their groups folded
/// when they are first seen, so a big look starts as its groups.
pub const FOLD_OVER: usize = 15;

/// A row of a flow list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Heading(Section),
    /// The heading of group `n`, which folds its paths away.
    Group(usize),
    Path(usize),
    Step {
        path: usize,
        step: usize,
    },
}

impl Row {
    fn selectable(self) -> bool {
        !matches!(self, Self::Heading(_))
    }
}

/// What flow found, as a list for a panel: each path a row, and under
/// each that is open, its steps. Any number of paths may be open; one row
/// is selected. Once anything has been said of a path, the new paths come
/// first under a heading, then the reviewed under theirs. Within each, the
/// paths are put together in groups, by kind or by file, if there is more
/// than one kind or file: each under a heading that says how many it has and
/// folds them away, the most trusted group first and the most trusted
/// path first in each.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlowList {
    paths: Vec<Path>,
    opened: BTreeSet<usize>,
    selection: usize,
    grouping: Grouping,
    groups: Vec<Group>,
    /// The groups folded away, and every group seen, by section and key:
    /// a group seen before keeps how it was through a new look.
    folded: BTreeSet<(Section, String)>,
    seen: BTreeSet<(Section, String)>,
}

fn section_of(path: &Path) -> Section {
    if path.review.is_some() {
        Section::Reviewed
    } else {
        Section::New
    }
}

/// `paths` in the order a list shows them, by `grouping`, and the groups
/// they make: none, if they would all have one key.
fn arrange(paths: Vec<Path>, grouping: Grouping) -> (Vec<Path>, Vec<Group>) {
    let (new, reviewed): (Vec<Path>, Vec<Path>) =
        paths.into_iter().partition(|path| path.review.is_none());
    if grouping == Grouping::None {
        return (new.into_iter().chain(reviewed).collect(), Vec::new());
    }
    let mut ordered = Vec::new();
    let mut groups = Vec::new();
    for (section, paths) in [(Section::New, new), (Section::Reviewed, reviewed)] {
        // Each key's paths, in the order the first of each was found.
        let mut buckets: Vec<(String, Vec<Path>)> = Vec::new();
        for path in paths {
            let key = grouping.key(&path);
            match buckets.iter_mut().find(|(known, _)| *known == key) {
                Some((_, bucket)) => bucket.push(path),
                None => buckets.push((key, vec![path])),
            }
        }
        for (_, bucket) in &mut buckets {
            bucket.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
        }
        // The most trusted group first; then the biggest; then as found.
        buckets.sort_by(|(_, a), (_, b)| {
            b[0].confidence
                .total_cmp(&a[0].confidence)
                .then(b.len().cmp(&a.len()))
        });
        for (key, bucket) in buckets {
            groups.push(Group {
                section,
                key,
                start: ordered.len(),
                count: bucket.len(),
                trust: bucket[0].confidence,
            });
            ordered.extend(bucket);
        }
    }
    // Groups are worth their headings only if the paths are of more
    // than one kind (or file).
    if groups.iter().all(|g| g.key == groups[0].key) {
        groups.clear();
    }
    (ordered, groups)
}

/// What the list was on: a path and maybe a step of it, or a group.
enum Was {
    Path(Box<Path>, Option<usize>),
    Group(Section, String),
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

    /// How the paths are put together.
    pub fn grouping(&self) -> Grouping {
        self.grouping
    }

    /// The groups the paths are in, in order: none if they are not
    /// grouped, or would make only one.
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// How the paths are put together as the rows show it: `None` if
    /// they make no groups.
    pub fn grouping_shown(&self) -> Grouping {
        if self.groups.is_empty() {
            Grouping::None
        } else {
            self.grouping
        }
    }

    /// Whether group `group` has its paths folded away.
    pub fn is_folded(&self, group: usize) -> bool {
        self.groups
            .get(group)
            .is_some_and(|g| self.folded.contains(&(g.section, g.key.clone())))
    }

    /// The group path `path` is in, if the paths are grouped.
    pub fn group_of(&self, path: usize) -> Option<usize> {
        self.groups.iter().position(|g| g.paths().contains(&path))
    }

    /// The rows, in order.
    pub fn rows(&self) -> Vec<Row> {
        let split = self.paths.iter().any(|path| path.review.is_some());
        let mut rows = Vec::new();
        let mut section = None;
        let mut push_path = |rows: &mut Vec<Row>, index: usize| {
            if split && section != Some(section_of(&self.paths[index])) {
                section = Some(section_of(&self.paths[index]));
                rows.push(Row::Heading(section_of(&self.paths[index])));
            }
            rows.push(Row::Path(index));
            if self.opened.contains(&index) {
                let count = self.paths[index].step_count();
                rows.extend((0..count).map(|step| Row::Step { path: index, step }));
            }
        };
        if self.groups.is_empty() {
            for index in 0..self.paths.len() {
                push_path(&mut rows, index);
            }
            return rows;
        }
        let mut section = None;
        for (number, group) in self.groups.iter().enumerate() {
            if split && section != Some(group.section) {
                section = Some(group.section);
                rows.push(Row::Heading(group.section));
            }
            rows.push(Row::Group(number));
            if !self.is_folded(number) {
                for index in group.paths() {
                    rows.push(Row::Path(index));
                    if self.opened.contains(&index) {
                        let count = self.paths[index].step_count();
                        rows.extend((0..count).map(|step| Row::Step { path: index, step }));
                    }
                }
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
            Row::Heading(_) | Row::Group(_) => None,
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
            Row::Heading(_) | Row::Group(_) => None,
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

    fn key(&self, group: usize) -> Option<(Section, String)> {
        self.groups.get(group).map(|g| (g.section, g.key.clone()))
    }

    /// Unfolds the group path `path` is in, so that its row is listed.
    fn reveal(&mut self, path: usize) {
        if let Some(key) = self.group_of(path).and_then(|g| self.key(g)) {
            self.folded.remove(&key);
        }
    }

    /// Takes in what was found. The selection stays on the path and step
    /// it was on, if that path is still there, and each path that was open
    /// and is still there stays open; otherwise the first path is open and
    /// selected. A group seen before is folded as it was; one not seen is
    /// folded if there are more than `FOLD_OVER` paths, and then nothing
    /// is opened for itself.
    pub fn update(&mut self, paths: Vec<Path>) {
        let was = match self.selected() {
            Some(Row::Path(path)) => Some(Was::Path(Box::new(self.paths[path].clone()), None)),
            Some(Row::Step { path, step }) => {
                Some(Was::Path(Box::new(self.paths[path].clone()), Some(step)))
            }
            Some(Row::Group(group)) => self.key(group).map(|(s, k)| Was::Group(s, k)),
            Some(Row::Heading(_)) | None => None,
        };
        let was_open: Vec<Path> = self
            .opened
            .iter()
            .filter_map(|&index| self.paths.get(index).cloned())
            .collect();
        let many = paths.len() > FOLD_OVER;
        (self.paths, self.groups) = arrange(paths, self.grouping);
        for group in &self.groups {
            let key = (group.section, group.key.clone());
            if self.seen.insert(key.clone()) && many {
                self.folded.insert(key);
            }
        }
        let index_of = |wanted: &Path, paths: &[Path]| paths.iter().position(|p| p.is_same(wanted));
        self.opened = was_open
            .iter()
            .filter_map(|path| index_of(path, &self.paths))
            .collect();
        self.selection = 0;
        match was {
            Some(Was::Path(path, step)) if let Some(still) = index_of(&path, &self.paths) => {
                self.reveal(still);
                match step {
                    Some(step) => self.go(Row::Step { path: still, step }),
                    None => self.go(Row::Path(still)),
                }
            }
            Some(Was::Group(section, key))
                if let Some(group) = self
                    .groups
                    .iter()
                    .position(|g| g.section == section && g.key == key) =>
            {
                self.go(Row::Group(group));
            }
            _ => {
                if !self.paths.is_empty() && !(self.is_folded(0) && !self.groups.is_empty()) {
                    self.opened.insert(0);
                    self.go(Row::Path(0));
                }
            }
        }
        self.settle();
    }

    /// Puts the paths together `grouping`'s way, keeping the selection
    /// and what is open.
    pub fn set_grouping(&mut self, grouping: Grouping) {
        if grouping == self.grouping {
            return;
        }
        self.grouping = grouping;
        let paths = self.paths.clone();
        self.update(paths);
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

    /// Goes to step `step` of path `path`, opening it and unfolding its
    /// group. Whether there is such a step.
    pub fn select_step(&mut self, path: usize, step: usize) -> bool {
        if self.paths.get(path).is_none_or(|p| step >= p.step_count()) {
            return false;
        }
        self.reveal(path);
        self.opened.insert(path);
        self.go(Row::Step { path, step });
        true
    }

    /// Opens the selected path, or closes it; folds the selected group,
    /// or unfolds it.
    pub fn toggle(&mut self) {
        match self.selected() {
            Some(Row::Path(path)) => self.toggle_path(path),
            Some(Row::Group(group)) => self.toggle_group(group),
            _ => {}
        }
    }

    /// Opens path `path`, or closes it, and selects its row.
    pub fn toggle_path(&mut self, path: usize) {
        if path >= self.paths.len() {
            return;
        }
        self.reveal(path);
        if !self.opened.remove(&path) {
            self.opened.insert(path);
        }
        self.go(Row::Path(path));
    }

    /// Folds group `group` away, or unfolds it, and selects its row.
    pub fn toggle_group(&mut self, group: usize) {
        let Some(key) = self.key(group) else { return };
        if !self.folded.remove(&key) {
            self.folded.insert(key);
        }
        self.go(Row::Group(group));
    }

    /// Opens or closes what the selection is on, as Right and Left ask:
    /// `open` true opens it. A group unfolds or folds. A step's row goes to
    /// its path's on close, and a closed path's row to its group's.
    pub fn set_open(&mut self, open: bool) {
        if let Some(Row::Group(group)) = self.selected() {
            if let Some(key) = self.key(group) {
                if open {
                    self.folded.remove(&key);
                } else {
                    self.folded.insert(key);
                }
            }
            return;
        }
        let Some(path) = self.current() else { return };
        if open {
            self.opened.insert(path);
        } else if !self.opened.remove(&path)
            && matches!(self.selected(), Some(Row::Path(_)))
            && let Some(group) = self.group_of(path)
        {
            self.go(Row::Group(group));
        } else {
            self.go(Row::Path(path));
        }
    }

    /// Unfolds every group and opens every path.
    pub fn open_all(&mut self) {
        let was = self.selected();
        self.folded.clear();
        self.opened = (0..self.paths.len()).collect();
        if let Some(was) = was {
            self.go(was);
        }
    }

    /// Closes every path and folds every group. The selection goes to the
    /// row of the group it was in, or of the path if there are no groups.
    pub fn close_all(&mut self) {
        let was = match self.selected() {
            Some(Row::Step { path, .. } | Row::Path(path)) => {
                Some(self.group_of(path).map_or(Row::Path(path), Row::Group))
            }
            row => row,
        };
        self.opened.clear();
        self.folded = self
            .groups
            .iter()
            .map(|g| (g.section, g.key.clone()))
            .collect();
        if let Some(was) = was {
            self.go(was);
        }
    }

    /// Unfolds every group, leaving each path as it is.
    pub fn unfold_all(&mut self) {
        let was = self.selected();
        self.folded.clear();
        if let Some(was) = was {
            self.go(was);
        }
    }

    /// Walks the path the selection is in by `delta` steps, opening it if
    /// it is closed: forward from a path's own row is its source, backward
    /// its sink. Whether there was a step to go to.
    pub fn walk(&mut self, delta: i64) -> bool {
        match self.selected() {
            None | Some(Row::Heading(_) | Row::Group(_)) => false,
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

// MARK: The list's own menu

/// What an item of the flow list's menu does.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuAction {
    /// Opens or closes a path.
    Toggle(usize),
    OpenAll,
    CloseAll,
    /// Goes to a step of a path.
    GoTo(usize, usize),
    ShowGraph,
    /// Says what a path is, or takes that back.
    Review(usize, Option<Verdict>),
    /// Looks about one function, as `flow.start`'s `ask`.
    Ask(serde_json::Value),
    /// Marks the name at a step as a source or a sink.
    Mark(usize, usize, &'static str),
    Copy(String),
    ExportReport,
    ExportSarif,
}

/// An item of the flow list's menu.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    pub title: String,
    pub action: MenuAction,
    pub enabled: bool,
}

fn item(title: impl Into<String>, action: MenuAction) -> Option<MenuItem> {
    Some(MenuItem {
        title: title.into(),
        action,
        enabled: true,
    })
}

fn item_if(title: impl Into<String>, action: MenuAction, enabled: bool) -> Option<MenuItem> {
    Some(MenuItem {
        title: title.into(),
        action,
        enabled,
    })
}

/// Asks about the function `end` is in, by its name if it has one.
fn ask_about(what: What, end: &End) -> serde_json::Value {
    let at = end.function_at.unwrap_or(end.at);
    let mut ask = serde_json::json!({
        "what": what.word(), "file": end.file, "line": at.line, "column": at.column,
    });
    if let Some(name) = end.function.as_deref().filter(|name| !name.is_empty()) {
        ask["name"] = name.into();
    }
    ask
}

/// Asks about the function `step` is in.
fn ask_at(what: What, step: &Step) -> serde_json::Value {
    serde_json::json!({
        "what": what.word(), "file": step.file, "line": step.at.line, "column": step.at.column,
    })
}

impl Path {
    /// The path as text, to copy: its title, what it is, and each step.
    pub fn text(&self) -> String {
        let mut lines = vec![self.title(), self.listed_summary()];
        for (index, step) in self.steps().iter().enumerate() {
            lines.push(format!(
                "{}. {}, {}, {}",
                index + 1,
                step.title,
                step.detail,
                step.place()
            ));
        }
        lines.join("\n")
    }
}

impl FlowList {
    /// The menu for row `row`: `None` between groups. Empty for a heading,
    /// or a row that is not there. A port of the Mac's `FlowMenu`.
    pub fn menu(&self, row: usize) -> Vec<Option<MenuItem>> {
        let (number, step_number) = match self.rows().get(row) {
            None | Some(Row::Heading(_) | Row::Group(_)) => return Vec::new(),
            Some(Row::Path(path)) => (*path, None),
            Some(Row::Step { path, step }) => (*path, Some(*step)),
        };
        let path = &self.paths[number];
        let steps = path.steps();
        let is_open = self.opened.contains(&number);
        let mut items = Vec::new();
        if let Some(step) = step_number {
            items.push(item("Go to Step", MenuAction::GoTo(number, step)));
        }
        let toggle = match (step_number, is_open) {
            (Some(_), _) => "Collapse Path",
            (None, true) => "Collapse",
            (None, false) => "Expand",
        };
        items.extend([
            item(toggle, MenuAction::Toggle(number)),
            item_if(
                "Expand All",
                MenuAction::OpenAll,
                self.opened.len() < self.paths.len(),
            ),
            item_if(
                "Collapse All",
                MenuAction::CloseAll,
                !self.opened.is_empty(),
            ),
            None,
            item("Go to Source", MenuAction::GoTo(number, 0)),
            item(
                "Go to Sink",
                MenuAction::GoTo(number, steps.len().saturating_sub(1)),
            ),
            item("Show Flow Graph", MenuAction::ShowGraph),
            None,
            item(
                "Mark Reviewed, Fine...",
                MenuAction::Review(number, Some(Verdict::Fine)),
            ),
            item(
                "Mark Needs Fixing...",
                MenuAction::Review(number, Some(Verdict::Fix)),
            ),
            item_if(
                "Clear Review",
                MenuAction::Review(number, None),
                path.review.is_some(),
            ),
            None,
        ]);
        if let Some(step) = step_number.and_then(|step| steps.get(step).map(|s| (step, s))) {
            let (index, step) = step;
            items.extend([
                item(
                    "What Reaches Here",
                    MenuAction::Ask(ask_at(What::Reaches, step)),
                ),
                item(
                    "Where Does This Go",
                    MenuAction::Ask(ask_at(What::Goes, step)),
                ),
                item(
                    "Mark the Name Here as a Source",
                    MenuAction::Mark(number, index, "source"),
                ),
                item(
                    "Mark the Name Here as a Sink",
                    MenuAction::Mark(number, index, "sink"),
                ),
            ]);
        } else {
            items.extend([
                item_if(
                    format!("What Reaches {}", named(path.sink.function.as_deref())),
                    MenuAction::Ask(ask_about(What::Reaches, &path.sink)),
                    path.sink.function.is_some(),
                ),
                item_if(
                    format!("Where {} Goes", named(path.source.function.as_deref())),
                    MenuAction::Ask(ask_about(What::Goes, &path.source)),
                    path.source.function.is_some(),
                ),
            ]);
        }
        items.extend([None, item("Copy Path", MenuAction::Copy(path.text()))]);
        if let Some(step) = step_number.and_then(|step| steps.get(step)) {
            items.push(item("Copy Location", MenuAction::Copy(step.place())));
        }
        items.extend([
            None,
            item("Write Out All as a Report", MenuAction::ExportReport),
            item("Write Out All as SARIF", MenuAction::ExportSarif),
        ]);
        items
    }
}

// MARK: Against a change

/// Those of `paths` a change touches: a step on a line it wrote, or a path
/// that was not there before it. None of paths that were not compared.
pub fn touched_by_change(paths: &[Path]) -> Vec<Path> {
    paths
        .iter()
        .filter(|path| path.changed.is_some_and(|c| c.touched || c.new))
        .cloned()
        .collect()
}

impl Progress {
    /// The paths that are listed: all of them, or, of a look that was
    /// compared and `only_changed`, those the change touches.
    pub fn listed(&self, only_changed: bool) -> Vec<Path> {
        if only_changed && self.since.is_some() {
            touched_by_change(&self.paths)
        } else {
            self.paths.clone()
        }
    }

    /// What the panel says of a look: `said`, or, of a compared look
    /// whose touched paths alone are listed, how many of them the change
    /// touches. "1 of 3 paths touched by what is not committed, in 4
    /// files".
    pub fn summary(&self, only_changed: bool) -> String {
        let said = self.said();
        let Some(since) = self.since.as_ref().filter(|_| only_changed) else {
            return said;
        };
        if !self.done || self.cancelled || self.asked.is_some() {
            return said;
        }
        // Since the last commit is what is not committed.
        let change = if since.name == "HEAD" {
            "what is not committed".to_owned()
        } else {
            format!("what changed since {}", since.name)
        };
        let touched = touched_by_change(&self.paths).len();
        let rest = said.find(", in ").map_or("", |at| &said[at..]);
        format!(
            "{touched} of {} touched by {change}{rest}",
            paths_said(self.paths.len())
        )
    }
}

/// When what flow found is looked for again by itself, after the folder
/// changed on disk: a moment after it was last changed, once however much
/// changed in between, never while a look is under way, and not put off
/// for ever by a folder that never stops changing. A port of the Mac's
/// `FlowRefresh`; times are milliseconds from any fixed moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refresh {
    /// How long the folder is to have been left alone.
    pub quiet: u64,
    /// The longest a change waits, however the folder goes on changing.
    pub longest: u64,
    first: Option<u64>,
    last: Option<u64>,
}

impl Default for Refresh {
    fn default() -> Self {
        Self::new(1_000, 10_000)
    }
}

impl Refresh {
    /// One that waits `quiet` after the last change, `longest` at most.
    pub fn new(quiet: u64, longest: u64) -> Self {
        Self {
            quiet,
            longest,
            first: None,
            last: None,
        }
    }

    /// Whether something changed that has not been looked for.
    pub fn is_waiting(&self) -> bool {
        self.first.is_some()
    }

    /// When a look is due. None if nothing is waiting.
    pub fn due(&self) -> Option<u64> {
        let (first, last) = (self.first?, self.last?);
        Some((last + self.quiet).min(first + self.longest))
    }

    /// Something under the folder changed, at `now`.
    pub fn changed(&mut self, now: u64) {
        self.first.get_or_insert(now);
        self.last = Some(now);
    }

    /// Whether to look now, `looking` being whether a look is under way:
    /// if so, what was waiting has been taken. A look under way may have
    /// read a file before it changed, so what waits stays waiting.
    pub fn take(&mut self, now: u64, looking: bool) -> bool {
        match self.due() {
            Some(due) if !looking && now >= due => {
                self.forget();
                true
            }
            _ => false,
        }
    }

    /// A look was started some other way: nothing is waiting.
    pub fn forget(&mut self) {
        self.first = None;
        self.last = None;
    }
}

// MARK: What is looked for

/// A rule that is looked for: what it is called, its kind, and the
/// framework it is of, if it is of one.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Rule {
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub framework: Option<String>,
}

/// What is looked for in one language.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Language {
    pub pack: String,
    #[serde(default)]
    pub family: String,
    #[serde(default)]
    pub sources: Vec<Rule>,
    #[serde(default)]
    pub sinks: Vec<Rule>,
    #[serde(default)]
    pub marks: Option<Vec<Rule>>,
}

/// A rule the folder switches off.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Disabled {
    pub name: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub framework: Option<String>,
    #[serde(rename = "as")]
    pub what: String,
}

/// What is looked for in a folder (`flow.catalog`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Catalog {
    #[serde(default)]
    pub languages: Vec<Language>,
    #[serde(default)]
    pub disabled: Option<Vec<Disabled>>,
    #[serde(default)]
    pub problems: Vec<String>,
}

/// A row of What Flow Looks For: a rule, what is said beside it, and
/// whether choosing it switches it off (else on).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogRow {
    pub name: String,
    pub detail: String,
    pub switch_off: bool,
}

/// What What Flow Looks For lists: the rules switched off first (what is
/// come back for; `written` are the names in the file's `disable`, of which
/// one the engine says nothing of is listed by itself), then every rule in
/// force, language by language, its sources and then its sinks.
pub fn catalog_rows(catalog: &Catalog, written: &[String]) -> Vec<CatalogRow> {
    let off = |name: &str, detail: String| CatalogRow {
        name: name.to_owned(),
        detail,
        switch_off: false,
    };
    let said = catalog.disabled.clone().unwrap_or_default();
    let mut rows: Vec<CatalogRow> = said
        .iter()
        .map(|rule| {
            let detail = [
                Some(rule.language.as_str()),
                Some(rule.what.as_str()),
                Some(rule.kind.as_str()),
                rule.framework.as_deref(),
                Some("switched off"),
            ]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("   ");
            off(&rule.name, detail)
        })
        .collect();
    rows.extend(
        written
            .iter()
            .filter(|name| !said.iter().any(|rule| &rule.name == *name))
            .map(|name| off(name, "switched off".to_owned())),
    );
    for language in &catalog.languages {
        for (rules, what) in [(&language.sources, "source"), (&language.sinks, "sink")] {
            rows.extend(rules.iter().map(|rule| {
                let detail = [
                    Some(language.pack.as_str()),
                    Some(what),
                    Some(rule.kind.as_str()),
                    rule.framework.as_deref(),
                ]
                .into_iter()
                .flatten()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join("   ");
                CatalogRow {
                    name: rule.name.clone(),
                    detail,
                    switch_off: true,
                }
            }));
        }
    }
    rows
}

/// What marking a name did (`flow.mark`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Marked {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub changed: bool,
    #[serde(default)]
    pub defined: Option<bool>,
}

impl Marked {
    /// What a window says of marking `name`, defined in `file`, as a
    /// `what`: whether the mark is of that one or of the name.
    pub fn said(&self, name: &str, file: &str, what: &str) -> String {
        let one = format!("the one in {file}");
        match (self.defined == Some(true), self.changed) {
            (true, true) => format!("Marked {name}, {one}, as a {what}"),
            (true, false) => format!("{name}, {one}, is marked as a {what} already"),
            (false, true) => format!(
                "Marked {name} as a {what} by name: the engine cannot tell {one} from others of its name"
            ),
            (false, false) => format!("{name} is marked as a {what} already, by name"),
        }
    }
}

// MARK: Which definition

/// A definition of a name in the folder (`symbols.definitions`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Definition {
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub path: String,
    pub line: u64,
    #[serde(default)]
    pub column: u64,
}

/// What to do about the definitions of a name asked for from a place.
#[derive(Clone, Debug, PartialEq)]
pub enum DefinitionChoice {
    /// Nothing in the folder defines it.
    None,
    /// The caret is on its only definition.
    Here,
    /// The one meant.
    Go(Definition),
    /// One of several, to be chosen.
    Choose(Vec<Definition>),
}

impl DefinitionChoice {
    /// What to do about `definitions`, asked from `line`/`column` (UTF-16)
    /// in the file at `path` (from the folder's root; None for a document
    /// that is not one of the folder's files). A port of the Mac's
    /// `DefinitionChoice.among`.
    pub fn among(definitions: Vec<Definition>, path: Option<&str>, at: (u64, u64)) -> Self {
        if definitions.is_empty() {
            return Self::None;
        }
        // Asked from a definition, it is not that one that is wanted.
        let others: Vec<Definition> = definitions
            .into_iter()
            .filter(|definition| {
                let Some(path) = path else { return true };
                if definition.path != path || definition.line != at.0 {
                    return true;
                }
                let end = definition.column + definition.name.encode_utf16().count() as u64;
                !(definition.column..=end).contains(&at.1)
            })
            .collect();
        match others.len() {
            0 => Self::Here,
            1 => Self::Go(others[0].clone()),
            _ => {
                let local: Vec<&Definition> = others
                    .iter()
                    .filter(|d| Some(d.path.as_str()) == path)
                    .collect();
                if local.len() == 1 {
                    Self::Go(local[0].clone())
                } else {
                    Self::Choose(others)
                }
            }
        }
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

    fn trusted(mut path: Path, confidence: f64) -> Path {
        path.confidence = confidence;
        path
    }

    #[test]
    fn paths_of_several_kinds_go_under_a_heading_each_the_most_trusted_first() {
        let mut list = FlowList::default();
        list.update(vec![
            trusted(path("a", &[], "SQL"), 0.4),
            trusted(path("b", &[], "Shell"), 0.9),
            trusted(path("c", &[], "SQL"), 0.7),
        ]);
        let groups = list.groups();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].key, "Flask request data to Shell");
        assert_eq!((groups[1].count, groups[1].trust), (2, 0.7));
        // In a group, the most trusted path first.
        assert_eq!(list.paths()[1].source.function.as_deref(), Some("c"));
        assert_eq!(
            list.rows(),
            vec![
                Row::Group(0),
                Row::Path(0),
                Row::Step { path: 0, step: 0 },
                Row::Step { path: 0, step: 1 },
                Row::Group(1),
                Row::Path(1),
                Row::Path(2),
            ]
        );
        assert_eq!(list.selected(), Some(Row::Path(0)));
        assert_eq!(
            list.paths()[1].row_title(Grouping::Kind),
            "app.py:7 to db.py:2"
        );
    }

    #[test]
    fn a_group_folds_and_the_keys_fold_it_and_go_to_it() {
        let mut list = FlowList::default();
        list.update(vec![path("a", &[], "SQL"), path("b", &[], "Shell")]);
        list.close_all();
        assert_eq!(list.rows(), vec![Row::Group(0), Row::Group(1)]);
        assert_eq!(list.selected(), Some(Row::Group(0)));
        assert_eq!(list.current(), None);
        assert!(!list.walk(1), "a group is not walked");
        list.set_open(true);
        assert_eq!(
            list.rows(),
            vec![Row::Group(0), Row::Path(0), Row::Group(1)]
        );
        list.move_by(1);
        // Left on a closed path goes to its group; again folds it.
        list.set_open(false);
        assert_eq!(list.selected(), Some(Row::Group(0)));
        list.set_open(false);
        assert!(list.is_folded(0));
        // Going to a step unfolds the group it is in.
        assert!(list.select_step(1, 1));
        assert!(!list.is_folded(1));
        assert_eq!(list.selected(), Some(Row::Step { path: 1, step: 1 }));
        list.toggle();
        assert_eq!(
            list.selected(),
            Some(Row::Step { path: 1, step: 1 }),
            "a step's row toggles nothing"
        );
        list.open_all();
        assert!(!list.is_folded(0) && list.is_open(0));
    }

    #[test]
    fn a_big_look_starts_folded_and_a_new_look_keeps_the_folds() {
        let mut list = FlowList::default();
        let many: Vec<Path> = (0..20)
            .map(|n| {
                path(
                    &format!("f{n}"),
                    &[],
                    if n % 2 == 0 { "SQL" } else { "Shell" },
                )
            })
            .collect();
        list.update(many.clone());
        assert_eq!(list.rows(), vec![Row::Group(0), Row::Group(1)]);
        assert_eq!(list.open(), None);
        list.toggle_group(1);
        list.update(many);
        assert!(list.is_folded(0) && !list.is_folded(1));
        assert_eq!(
            list.selected(),
            Some(Row::Group(1)),
            "the selection stays on its group"
        );
    }

    #[test]
    fn grouping_by_file_or_not_at_all_keeps_the_selection() {
        let mut list = FlowList::default();
        let mut elsewhere = path("b", &[], "SQL");
        elsewhere.sink.file = "other.py".into();
        list.update(vec![
            path("a", &[], "SQL"),
            path("c", &[], "Shell"),
            elsewhere,
        ]);
        assert_eq!(list.groups().len(), 2);
        list.select_step(1, 1);
        let picked = list.paths()[1].clone();
        list.set_grouping(Grouping::File);
        assert_eq!(
            list.groups()
                .iter()
                .map(|g| g.key.as_str())
                .collect::<Vec<_>>(),
            ["store/db.py", "other.py"]
        );
        let (path, step) = list.picked().unwrap();
        assert!(list.paths()[path].is_same(&picked));
        assert_eq!(step, Some(1));
        assert_eq!(
            list.paths()[0].row_title(Grouping::File),
            "Flask request data to SQL: app.py:7 to line 2"
        );
        assert_eq!(
            list.paths()[0].row_title(Grouping::Sink),
            "Flask request data: app.py:7 to db.py:2"
        );
        list.set_grouping(Grouping::None);
        assert!(list.groups().is_empty());
        assert!(!list.rows().iter().any(|row| matches!(row, Row::Group(_))));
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

    #[test]
    fn only_the_paths_a_change_touches_are_listed() {
        let mut progress: Progress = serde_json::from_value(json!({
            "done": true, "files": 4, "read": 4,
            "paths": [], "since": { "name": "HEAD", "commit": "abc" }
        }))
        .unwrap();
        let mut path = path("handle", &[("run", "a.py")], "SQL execution");
        let mut touched = path.clone();
        touched.changed = Some(Changed {
            touched: true,
            new: false,
        });
        let mut new = path.clone();
        new.changed = Some(Changed {
            touched: false,
            new: true,
        });
        path.changed = Some(Changed::default());
        progress.paths = vec![path, touched.clone(), new.clone()];
        assert_eq!(progress.listed(true), vec![touched, new]);
        assert_eq!(progress.listed(false).len(), 3);
        assert_eq!(
            progress.summary(true),
            "2 of 3 paths touched by what is not committed, in 4 files"
        );
        progress.since = Some(Since {
            name: "main".into(),
            commit: "abc".into(),
        });
        assert!(
            progress
                .summary(true)
                .contains("touched by what changed since main")
        );
        assert_eq!(progress.summary(false), progress.said());
        progress.since = None;
        assert_eq!(progress.listed(true).len(), 3, "not compared: all");
    }

    #[test]
    fn a_change_is_looked_for_once_the_folder_is_quiet() {
        let mut refresh = Refresh::new(1_000, 10_000);
        assert!(!refresh.take(100_000, false));
        refresh.changed(0);
        assert_eq!(refresh.due(), Some(1_000));
        assert!(!refresh.take(500, false));
        assert!(!refresh.take(1_000, true), "not while looking");
        assert!(refresh.is_waiting());
        assert!(refresh.take(1_000, false));
        assert!(!refresh.is_waiting());
        // A folder that never stops changing is looked at by the longest.
        for moment in (0..20_000).step_by(500) {
            refresh.changed(50_000 + moment);
        }
        assert_eq!(refresh.due(), Some(60_000));
    }

    #[test]
    fn what_flow_looks_for_lists_what_is_off_first() {
        let catalog: Catalog = serde_json::from_value(json!({
            "languages": [{ "pack": "python", "family": "python",
                "sources": [{ "name": "Flask request", "kind": "request", "framework": "flask" }],
                "sinks": [{ "name": "SQL execution", "kind": "sql" }] }],
            "disabled": [{ "name": "Template rendering", "language": "python", "kind": "template", "as": "sink" }],
            "problems": []
        }))
        .unwrap();
        let rows = catalog_rows(&catalog, &["Template rendering".into(), "Gone".into()]);
        let said: Vec<(&str, &str, bool)> = rows
            .iter()
            .map(|r| (r.name.as_str(), r.detail.as_str(), r.switch_off))
            .collect();
        assert_eq!(
            said,
            vec![
                (
                    "Template rendering",
                    "python   sink   template   switched off",
                    false
                ),
                ("Gone", "switched off", false),
                ("Flask request", "python   source   request   flask", true),
                ("SQL execution", "python   sink   sql", true),
            ]
        );
    }

    #[test]
    fn marking_a_definition_says_what_was_marked() {
        let marked = |defined, changed| Marked {
            path: String::new(),
            changed,
            defined,
        };
        assert_eq!(
            marked(Some(true), true).said("run", "db.py", "sink"),
            "Marked run, the one in db.py, as a sink"
        );
        assert_eq!(
            marked(None, true).said("run", "db.py", "sink"),
            "Marked run as a sink by name: the engine cannot tell the one in db.py from others of its name"
        );
        assert_eq!(
            marked(Some(true), false).said("run", "db.py", "source"),
            "run, the one in db.py, is marked as a source already"
        );
    }

    #[test]
    fn which_definition_is_meant() {
        let def = |path: &str, line| Definition {
            name: "run".into(),
            kind: "function".into(),
            path: path.into(),
            line,
            column: 4,
        };
        assert_eq!(
            DefinitionChoice::among(vec![], Some("a.py"), (0, 0)),
            DefinitionChoice::None
        );
        assert_eq!(
            DefinitionChoice::among(vec![def("a.py", 3)], Some("a.py"), (3, 5)),
            DefinitionChoice::Here
        );
        assert_eq!(
            DefinitionChoice::among(vec![def("a.py", 3)], Some("b.py"), (0, 0)),
            DefinitionChoice::Go(def("a.py", 3))
        );
        assert_eq!(
            DefinitionChoice::among(vec![def("a.py", 3), def("b.py", 1)], Some("b.py"), (9, 0)),
            DefinitionChoice::Go(def("b.py", 1))
        );
        assert_eq!(
            DefinitionChoice::among(vec![def("a.py", 3), def("c.py", 1)], Some("b.py"), (9, 0)),
            DefinitionChoice::Choose(vec![def("a.py", 3), def("c.py", 1)])
        );
    }

    #[test]
    fn the_lists_menu_offers_what_can_be_done_to_a_row() {
        let mut list = FlowList::default();
        list.update(vec![path("handle", &[("run", "a.py")], "SQL execution")]);
        let rows = list.rows();
        let path_row = rows
            .iter()
            .position(|row| matches!(row, Row::Path(_)))
            .unwrap();
        let titles = |items: Vec<Option<MenuItem>>| -> Vec<String> {
            items
                .into_iter()
                .map(|item| item.map_or("-".to_owned(), |item| item.title))
                .collect()
        };
        let on_path = titles(list.menu(path_row));
        assert_eq!(on_path[0], "Collapse", "the first path is open");
        assert!(
            on_path.contains(&"Where handle Goes".to_owned()),
            "{on_path:?}"
        );
        assert!(on_path.contains(&"Copy Path".to_owned()));
        assert!(!on_path.contains(&"Copy Location".to_owned()));
        let step_row = rows
            .iter()
            .position(|row| matches!(row, Row::Step { .. }))
            .unwrap();
        let on_step = list.menu(step_row);
        assert_eq!(on_step[0].as_ref().unwrap().title, "Go to Step");
        let said = titles(on_step);
        assert!(said.contains(&"Mark the Name Here as a Sink".to_owned()));
        assert!(said.contains(&"Copy Location".to_owned()));
        let clear = list
            .menu(path_row)
            .into_iter()
            .flatten()
            .find(|item| item.title == "Clear Review")
            .unwrap();
        assert!(!clear.enabled, "nothing was said of it");
        if let Some(heading) = rows.iter().position(|row| matches!(row, Row::Heading(_))) {
            assert!(list.menu(heading).is_empty());
        }
    }
}
