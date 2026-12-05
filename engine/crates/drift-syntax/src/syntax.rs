//! Parsing a document and coloring the part of it that is on screen.
//!
//! A [`Language`] is a pack with its grammar loaded and its queries
//! compiled. A [`Syntax`] is one document's tree in that language, kept
//! in step with the text by being told of each edit. Coloring runs the
//! pack's queries over the bytes asked about and nothing else.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::ops::{ControlFlow, Range};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use drift_buffer::TextChange;
use drift_rope::{Chunks, Rope};
use tree_sitter::{
    CaptureQuantifier, InputEdit, Node, ParseOptions, Parser, Point, Query, QueryCursor,
    QueryErrorKind, StreamingIterator, TextProvider, Tree,
};

use crate::generic::Fold;
use crate::{Pack, Packs, Role};
use crate::{generic, grammar};

/// A stretch of text that is all one thing. Offsets are bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// Where it starts.
    pub start: usize,
    /// Where it ends.
    pub end: usize,
    /// What it is. Never [`Role::Plain`]: plain text is left out.
    pub role: Role,
}

/// Something a file defines, as its pack's tags query finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    /// What it is called: one line, without the space around it.
    pub name: String,
    /// What it is, in the pack's word for it: `function`, `class`,
    /// `heading`.
    pub kind: String,
    /// The byte its name starts at.
    pub at: usize,
    /// How many of the things listed before it it is inside.
    pub depth: usize,
    /// The byte all of it starts at: its first word, which may come
    /// before its name (`pub fn`, `class`).
    pub start: usize,
    /// The byte after the last of it.
    pub end: usize,
}

/// How deep languages inside languages are followed: Markdown holding
/// HTML holding CSS is three.
const MAX_INJECTION_DEPTH: usize = 3;

/// The query that finds one language inside another, and what its
/// captures and settings mean.
struct Injections {
    query: Query,
    /// The capture that is the text in the other language.
    content: u32,
    /// The capture whose text names the language, when the query has one.
    language: Option<u32>,
    /// For each pattern, the language it names outright.
    fixed: Vec<Option<String>>,
    /// For each pattern, whether the content's children are part of it.
    include_children: Vec<bool>,
}

/// The query that names what a file defines, and what its captures
/// mean. Only its patterns that define something are left switched on:
/// the ones that find uses (`@reference.call`) match far more of a file
/// and an outline has no need of them.
struct Tags {
    query: Query,
    /// The capture that is the thing's name.
    name: u32,
    /// For each capture, the kind of thing it marks as defined: the
    /// rest of `@definition.function`. A number on the end is a level:
    /// `@definition.heading.2` is a heading that is inside whatever of
    /// level 1 came last before it, wherever the tree puts it.
    kinds: Vec<Option<(String, Option<usize>)>>,
}

impl Tags {
    /// None for a query that defines nothing.
    fn new(mut query: Query) -> Option<Self> {
        let name = query.capture_index_for_name("name")?;
        let kinds: Vec<Option<(String, Option<usize>)>> = query
            .capture_names()
            .iter()
            .map(|capture| {
                let kind = capture.strip_prefix("definition.")?;
                Some(match kind.rsplit_once('.') {
                    Some((kind, level)) if level.parse::<usize>().is_ok() => {
                        (kind.to_string(), level.parse().ok())
                    }
                    _ => (kind.to_string(), None),
                })
            })
            .collect();
        let mut defines = false;
        for pattern in 0..query.pattern_count() {
            let found = query
                .capture_quantifiers(pattern)
                .iter()
                .zip(&kinds)
                .any(|(quantifier, kind)| kind.is_some() && *quantifier != CaptureQuantifier::Zero);
            if found {
                defines = true;
            } else {
                query.disable_pattern(pattern);
            }
        }
        defines.then_some(Self { query, name, kinds })
    }
}

/// The query that says where names are declared and used, and what its
/// captures are: `@local.scope` is a stretch a name declared in it does
/// not leave, `@local.definition` (or one of its kinds, such as
/// `@local.definition.function`) declares a name, and
/// `@local.reference` uses one. A use of a name declared in a scope it
/// is in, before it, is colored as the name was where it was declared.
struct Locals {
    query: Query,
    scope: Option<u32>,
    /// For each capture, whether it declares a name.
    definitions: Vec<bool>,
    reference: Option<u32>,
}

impl Locals {
    /// None for a query that declares nothing or uses nothing.
    fn new(query: Query) -> Option<Self> {
        let scope = query.capture_index_for_name("local.scope");
        let reference = query.capture_index_for_name("local.reference");
        let definitions: Vec<bool> = query
            .capture_names()
            .iter()
            .map(|name| *name == "local.definition" || name.starts_with("local.definition."))
            .collect();
        (reference.is_some() && definitions.contains(&true)).then_some(Self {
            query,
            scope,
            definitions,
            reference,
        })
    }
}

/// How far back from what is to be colored names are looked for, in
/// bytes. Colors are found for what is on screen, and a use there can
/// name a parameter declared above it; this is how far above. A use
/// whose declaration is further up than this is colored by its
/// spelling alone.
const LOCALS_LOOKBACK_BYTES: usize = 16 * 1024;

/// A query read for one language's trees ([`Language::pattern`]), to
/// be run over a parsed file ([`Syntax::find`]).
pub struct Pattern {
    query: Query,
}

impl Pattern {
    /// The number of the capture called `name` (without its `@`), by
    /// which what it captured is asked for. None if the query has no
    /// such capture.
    #[must_use]
    pub fn capture(&self, name: &str) -> Option<usize> {
        self.query
            .capture_index_for_name(name)
            .map(|capture| capture as usize)
    }
}

/// One thing a [`Pattern`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// Which of the query's patterns found it, counting from 0.
    pub pattern: usize,
    /// What each capture took, as bytes of the text: the capture's
    /// number, and the first thing it captured.
    captures: Vec<(usize, Range<usize>)>,
}

impl Found {
    /// The bytes capture `capture` took. None if this match has
    /// nothing for it.
    #[must_use]
    pub fn get(&self, capture: usize) -> Option<Range<usize>> {
        self.captures
            .iter()
            .find(|(which, _)| *which == capture)
            .map(|(_, range)| range.clone())
    }

    /// The bytes everything it captured lies in.
    fn extent(&self) -> Range<usize> {
        let start = self.captures.iter().map(|(_, range)| range.start).min();
        let end = self.captures.iter().map(|(_, range)| range.end).max();
        start.unwrap_or(0)..end.unwrap_or(0)
    }
}

/// The longest name the outline gives a thing, in bytes. A heading can
/// be a paragraph long.
const MAX_NAME_BYTES: usize = 200;

/// A pack with its grammar loaded and its queries compiled.
pub struct Language {
    name: String,
    grammar: tree_sitter::Language,
    highlights: Query,
    /// What each capture of `highlights` paints. None paints nothing; a
    /// capture that clears what is under it (`@none`, `@embedded`) paints
    /// plain.
    paints: Vec<Option<Role>>,
    injections: Option<Injections>,
    tags: Option<Tags>,
    /// The query that names what folds where indentation does not say,
    /// and which of its captures is `@fold`.
    folds: Option<(Query, u32)>,
    locals: Option<Locals>,
    /// For each pattern of `highlights`, whether it is for a name that
    /// is not local, `(#is-not? local)`: a builtin's name, which a
    /// parameter can have too.
    not_local: Vec<bool>,
}

impl Language {
    /// The pack's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The grammar, for a parser.
    #[must_use]
    pub fn grammar(&self) -> &tree_sitter::Language {
        &self.grammar
    }

    /// Reads `source` as a query over this language's trees: one that
    /// is not among the pack's usual four, such as those a flow catalog
    /// names sources and sinks with.
    ///
    /// # Errors
    ///
    /// What is wrong with it and on which line, if it cannot be read.
    pub fn pattern(&self, source: &str) -> Result<Pattern, String> {
        Query::new(&self.grammar, source)
            .map(|query| Pattern { query })
            .map_err(|wrong| {
                let what = match wrong.kind {
                    QueryErrorKind::NodeType => format!(
                        "the {} language has nothing called {}",
                        self.name, wrong.message
                    ),
                    QueryErrorKind::Field => format!(
                        "nothing in the {} language has a part called {}",
                        self.name, wrong.message
                    ),
                    QueryErrorKind::Capture => format!("nothing is captured as @{}", wrong.message),
                    QueryErrorKind::Structure => "what it asks for can never be found".to_string(),
                    QueryErrorKind::Syntax => "it cannot be read from here on".to_string(),
                    _ => wrong.message.clone(),
                };
                format!(
                    "line {}, column {}: {what}",
                    wrong.row + 1,
                    wrong.column + 1
                )
            })
    }

    /// One of the pack's queries: the text of every file it lists for
    /// it, in order. A name is a file of the pack's own, and `pack/name`
    /// one of another pack's. The file a pack has by default (the one
    /// named `usual`) may be missing; any other that is listed and is
    /// not there is a mistake in the pack.
    fn query_text(
        packs: &Packs,
        pack: &Pack,
        files: &[String],
        usual: &str,
    ) -> Result<String, String> {
        let mut text = String::new();
        for file in files {
            let path = match file.split_once('/') {
                Some((other, name)) => match packs.pack(other) {
                    Some(other) => other.root.join("queries").join(name),
                    None => {
                        return Err(format!(
                            "queries: there is no pack named {other} for {file}"
                        ));
                    }
                },
                None => pack.root.join("queries").join(file),
            };
            match fs::read_to_string(&path) {
                Ok(part) => {
                    text.push_str(&part);
                    text.push('\n');
                }
                Err(_) if file == usual => {}
                Err(_) => return Err(format!("queries: there is no {file}")),
            }
        }
        Ok(text)
    }

    /// Loads `pack`: its grammar from the library `drift-grammars` built,
    /// and its queries. Ok(None) for a pack that has no grammar.
    fn load(packs: &Packs, pack: &Pack) -> Result<Option<Self>, String> {
        let Some(source) = &pack.grammar else {
            return Ok(None);
        };
        let library = packs.grammar_file(pack);
        if !library.exists() {
            return Err(format!(
                "its grammar is not built ({}); run make grammars",
                library.display()
            ));
        }
        let grammar =
            grammar::load(&library, &source.symbol).map_err(|why| format!("its grammar: {why}"))?;
        let compile = |files: &[String], usual: &str| -> Result<Option<Query>, String> {
            let text = Self::query_text(packs, pack, files, usual)?;
            if text.trim().is_empty() {
                return Ok(None);
            }
            Query::new(&grammar, &text)
                .map(Some)
                .map_err(|error| format!("queries ({}): {error}", files.join(", ")))
        };

        let highlights = match compile(&pack.queries.highlights, "highlights.scm")? {
            Some(query) => query,
            // A pack with a grammar and no colors still parses.
            None => Query::new(&grammar, "").map_err(|error| error.to_string())?,
        };
        let paints = highlights
            .capture_names()
            .iter()
            .map(|name| match *name {
                "none" | "embedded" => Some(Role::Plain),
                name => Some(Role::for_capture(name)).filter(|role| *role != Role::Plain),
            })
            .collect();

        let injections = compile(&pack.queries.injections, "injections.scm")?.and_then(|query| {
            let content = query.capture_index_for_name("injection.content")?;
            let language = query.capture_index_for_name("injection.language");
            let mut fixed = Vec::new();
            let mut include_children = Vec::new();
            for pattern in 0..query.pattern_count() {
                let settings = query.property_settings(pattern);
                fixed.push(
                    settings
                        .iter()
                        .find(|setting| &*setting.key == "injection.language")
                        .and_then(|setting| setting.value.as_deref().map(str::to_string)),
                );
                include_children.push(
                    settings
                        .iter()
                        .any(|setting| &*setting.key == "injection.include-children"),
                );
            }
            Some(Injections {
                query,
                content,
                language,
                fixed,
                include_children,
            })
        });

        let tags = compile(&pack.queries.tags, "tags.scm")?.and_then(Tags::new);
        let folds = compile(&pack.queries.folds, "folds.scm")?.and_then(|query| {
            let fold = query.capture_index_for_name("fold")?;
            Some((query, fold))
        });
        let locals = compile(&pack.queries.locals, "locals.scm")?.and_then(Locals::new);
        let not_local = (0..highlights.pattern_count())
            .map(|pattern| {
                highlights
                    .property_predicates(pattern)
                    .iter()
                    .any(|(property, is)| !is && &*property.key == "local")
            })
            .collect();
        Ok(Some(Self {
            name: pack.name.clone(),
            grammar,
            highlights,
            paints,
            injections,
            tags,
            folds,
            locals,
            not_local,
        }))
    }

    /// A parser for this language.
    fn parser(&self) -> Parser {
        let mut parser = Parser::new();
        // The version was checked when the grammar was loaded.
        let _ = parser.set_language(&self.grammar);
        parser
    }
}

/// The languages that have been asked for, loaded once each.
pub struct Languages {
    packs: Packs,
    loaded: HashMap<String, Option<Arc<Language>>>,
    problems: Vec<String>,
}

impl Languages {
    /// Nothing is loaded until a file needs it.
    #[must_use]
    pub fn new(packs: Packs) -> Self {
        Self {
            packs,
            loaded: HashMap::new(),
            problems: Vec::new(),
        }
    }

    /// The packs these languages come from.
    #[must_use]
    pub fn packs(&self) -> &Packs {
        &self.packs
    }

    /// The language of the pack called `name`, loading it the first
    /// time. None if there is no such pack, it has no grammar, or it
    /// cannot be loaded; the last is a problem, noted once.
    pub fn get(&mut self, name: &str) -> Option<Arc<Language>> {
        if let Some(known) = self.loaded.get(name) {
            return known.clone();
        }
        let pack = self.packs.pack(name)?.clone();
        let loaded = match Language::load(&self.packs, &pack) {
            Ok(language) => language.map(Arc::new),
            Err(why) => {
                self.problems.push(format!("{name}: {why}"));
                None
            }
        };
        self.loaded.insert(name.to_string(), loaded.clone());
        loaded
    }

    /// The language something inside a file calls `name`: a pack's name,
    /// or what a modeline would call it, or an extension of its files.
    /// A code block marked `py` is Python.
    pub fn named(&mut self, name: &str) -> Option<Arc<Language>> {
        let name = name.trim().to_lowercase();
        let pack = self.packs.pack(&name).or_else(|| {
            self.packs.all().iter().find(|pack| {
                pack.detect.modes.contains(&name) || pack.detect.extensions.contains(&name)
            })
        })?;
        let name = pack.name.clone();
        self.get(&name)
    }

    /// What went wrong loading languages since this was last asked.
    pub fn take_problems(&mut self) -> Vec<String> {
        std::mem::take(&mut self.problems)
    }
}

/// The bytes of a node, for a query's predicates, read from the rope.
struct RopeText<'a>(&'a Rope);

/// The pieces of a stretch of a rope, as bytes.
struct Pieces<'a>(Chunks<'a>);

impl<'a> Iterator for Pieces<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<&'a [u8]> {
        self.0.next().map(str::as_bytes)
    }
}

impl<'a> TextProvider<&'a [u8]> for RopeText<'a> {
    type I = Pieces<'a>;

    fn text(&mut self, node: Node) -> Self::I {
        Pieces(self.0.chunks(node.byte_range()))
    }
}

/// What each byte of a stretch of text is painted as.
struct Paint {
    range: Range<usize>,
    roles: Vec<Role>,
}

impl Paint {
    fn new(range: Range<usize>) -> Self {
        let roles = vec![Role::Plain; range.len()];
        Self { range, roles }
    }

    /// Paints the part of `over` that is in range.
    fn fill(&mut self, over: Range<usize>, role: Role) {
        let start = over.start.max(self.range.start);
        let end = over.end.min(self.range.end);
        if start < end {
            self.roles[start - self.range.start..end - self.range.start].fill(role);
        }
    }

    /// Runs of one role, plain left out.
    fn spans(&self) -> Vec<Span> {
        let mut spans: Vec<Span> = Vec::new();
        for (index, role) in self.roles.iter().enumerate() {
            if *role == Role::Plain {
                continue;
            }
            let at = self.range.start + index;
            match spans.last_mut() {
                Some(last) if last.end == at && last.role == *role => last.end = at + 1,
                _ => spans.push(Span {
                    start: at,
                    end: at + 1,
                    role: *role,
                }),
            }
        }
        spans
    }
}

/// One document's syntax tree.
pub struct Syntax {
    language: Arc<Language>,
    parser: Parser,
    tree: Option<Tree>,
    /// Whether `tree` is the tree of the text as it is now.
    current: bool,
    /// Trees of the languages found inside this one, by language and
    /// where the text is. Emptied whenever the text changes.
    inner: RefCell<HashMap<(String, usize, usize), Option<Tree>>>,
}

impl Syntax {
    /// A document in `language`, not yet parsed.
    #[must_use]
    pub fn new(language: Arc<Language>) -> Self {
        let parser = language.parser();
        Self {
            language,
            parser,
            tree: None,
            current: false,
            inner: RefCell::new(HashMap::new()),
        }
    }

    /// The document's language.
    #[must_use]
    pub fn language(&self) -> &Arc<Language> {
        &self.language
    }

    /// The tree as last parsed, moved along by any edits since.
    #[must_use]
    pub fn tree(&self) -> Option<&Tree> {
        self.tree.as_ref()
    }

    /// Everything `pattern` finds in the tree, in the order of the
    /// text, a thing before what is inside it. Nothing before the
    /// first parse.
    #[must_use]
    pub fn find(&self, pattern: &Pattern, text: &Rope) -> Vec<Found> {
        let Some(tree) = &self.tree else {
            return Vec::new();
        };
        let mut found = Vec::new();
        let mut cursor = QueryCursor::new();
        let mut matches = cursor.matches(&pattern.query, tree.root_node(), RopeText(text));
        while let Some(matched) = matches.next() {
            let mut captures: Vec<(usize, Range<usize>)> = Vec::new();
            for capture in matched.captures() {
                let which = capture.index as usize;
                // A capture that takes several things is known by the
                // first of them.
                if !captures.iter().any(|(had, _)| *had == which) {
                    captures.push((which, capture.node.byte_range()));
                }
            }
            found.push(Found {
                pattern: matched.pattern_index,
                captures,
            });
        }
        found.sort_by_key(|found| {
            let extent = found.extent();
            (extent.start, std::cmp::Reverse(extent.end), found.pattern)
        });
        found
    }

    /// The bytes of the smallest thing in the tree that holds all of
    /// `range` and more. None before the first parse, and when `range`
    /// is already everything.
    #[must_use]
    pub fn enclosing(&self, range: Range<usize>) -> Option<Range<usize>> {
        let tree = self.tree.as_ref()?;
        let mut node = tree
            .root_node()
            .descendant_for_byte_range(range.start, range.end)?;
        loop {
            let found = node.byte_range();
            if found.start <= range.start && range.end <= found.end && found.len() > range.len() {
                return Some(found);
            }
            node = node.parent()?;
        }
    }

    /// What the pack's folds query names (`@fold`) that touches one of
    /// `lines`, as folds: each from the line the thing starts on to the
    /// last line of it with anything on it. In the order of the lines,
    /// the larger of two that start together. Empty before the first
    /// parse and for a pack with no folds query.
    fn named_folds(&self, text: &Rope, lines: Range<usize>) -> Vec<Fold> {
        let (Some(tree), Some((query, fold))) = (&self.tree, &self.language.folds) else {
            return Vec::new();
        };
        let total = text.len_lines();
        if lines.start >= total || lines.start >= lines.end {
            return Vec::new();
        }
        let last_line = (lines.end - 1).min(total - 1);
        let blank = |line: usize| {
            text.chunks(text.line_range(line))
                .all(|chunk| chunk.bytes().all(|byte| byte.is_ascii_whitespace()))
        };
        let mut found: Vec<Fold> = Vec::new();
        let mut cursor = QueryCursor::new();
        cursor.set_byte_range(text.line_to_byte(lines.start)..text.line_range(last_line).end);
        let mut matches = cursor.matches(query, tree.root_node(), RopeText(text));
        while let Some(matched) = matches.next() {
            for capture in matched.captures() {
                if capture.index != *fold {
                    continue;
                }
                let (start, end) = (capture.node.start_position(), capture.node.end_position());
                // A thing that ends at the very start of a line does
                // not have that line in it.
                let mut last = if end.column == 0 {
                    end.row.saturating_sub(1)
                } else {
                    end.row
                };
                last = last.min(total - 1);
                while last > start.row && blank(last) {
                    last -= 1;
                }
                if last > start.row {
                    found.push(Fold {
                        line: start.row,
                        last,
                    });
                }
            }
        }
        // The larger first among those that start together, and then
        // only that one.
        found.sort_by(|a, b| a.line.cmp(&b.line).then(b.last.cmp(&a.last)));
        found.dedup_by_key(|fold| fold.line);
        found
    }

    /// Every fold that starts on one of `lines` of `text`, in the order
    /// of the lines: what the pack names (`queries/folds.scm`), and by
    /// indentation everything else. Where both would fold a line, the
    /// pack's is the fold. Before the first parse it is indentation
    /// alone; after an edit and before the next parse, the pack's part
    /// comes from the old tree, moved along with the edits.
    #[must_use]
    pub fn folds(&self, text: &Rope, lines: Range<usize>, tab_width: usize) -> Vec<Fold> {
        let mut found = generic::folds(text, lines.clone(), tab_width);
        for named in self.named_folds(text, lines.clone()) {
            if !lines.contains(&named.line) {
                continue;
            }
            match found.iter_mut().find(|fold| fold.line == named.line) {
                Some(fold) => *fold = named,
                None => found.push(named),
            }
        }
        found.sort_by_key(|fold| fold.line);
        found
    }

    /// The lines of `lines` that a fold starts on, in order, without
    /// finding where the ones that fold by indentation end.
    #[must_use]
    pub fn fold_starts(&self, text: &Rope, lines: Range<usize>, tab_width: usize) -> Vec<usize> {
        let mut starts = generic::fold_starts(text, lines.clone(), tab_width);
        starts.extend(
            self.named_folds(text, lines.clone())
                .iter()
                .map(|fold| fold.line)
                .filter(|line| lines.contains(line)),
        );
        starts.sort_unstable();
        starts.dedup();
        starts
    }

    /// Whether a fold starts on `line`.
    #[must_use]
    pub fn can_fold(&self, text: &Rope, line: usize, tab_width: usize) -> bool {
        generic::can_fold(text, line, tab_width)
            || self
                .named_folds(text, line..line.saturating_add(1))
                .iter()
                .any(|fold| fold.line == line)
    }

    /// The fold that starts on `line`, or else the innermost one that
    /// `line` is one of the lines of. None for a line that is in
    /// nothing.
    #[must_use]
    pub fn fold_around(&self, text: &Rope, line: usize, tab_width: usize) -> Option<Fold> {
        // Everything the pack names that touches the line: what starts
        // on it, and what it is inside.
        let named = self.named_folds(text, line..line.saturating_add(1));
        if let Some(own) = named.iter().find(|fold| fold.line == line) {
            return Some(*own);
        }
        if let Some(own) = generic::folds(text, line..line.saturating_add(1), tab_width).first() {
            return Some(*own);
        }
        Self::innermost_outside(&named, text, line, tab_width)
    }

    /// The innermost fold that `line` is one of the lines of, leaving
    /// out one that starts on it: what is around what `line` starts.
    /// None for a line that is in nothing.
    #[must_use]
    pub fn fold_outside(&self, text: &Rope, line: usize, tab_width: usize) -> Option<Fold> {
        let named = self.named_folds(text, line..line.saturating_add(1));
        Self::innermost_outside(&named, text, line, tab_width)
    }

    /// Of what the pack names that touches `line` (`named`) and of what
    /// folds by indentation, the innermost fold that starts above `line`
    /// and goes on to it.
    fn innermost_outside(
        named: &[Fold],
        text: &Rope,
        line: usize,
        tab_width: usize,
    ) -> Option<Fold> {
        let by_indent = generic::fold_outside(text, line, tab_width);
        let around = named
            .iter()
            .filter(|fold| fold.line < line && fold.last >= line)
            .max_by_key(|fold| fold.line)
            .copied();
        // The innermost: the one that starts last. The pack's, of two
        // that start together.
        match (around, by_indent) {
            (Some(named), Some(indented)) if indented.line > named.line => Some(indented),
            (Some(named), _) => Some(named),
            (None, indented) => indented,
        }
    }

    /// What `text` defines, in the order of the text: the outline.
    /// Empty before the first parse and for a language whose pack has
    /// no tags query. After an edit and before the next parse it comes
    /// from the old tree, moved along with the edits.
    #[must_use]
    pub fn outline(&self, text: &Rope) -> Vec<Symbol> {
        let (Some(tree), Some(tags)) = (&self.tree, &self.language.tags) else {
            return Vec::new();
        };
        // Each thing found: where its name is, which pattern found it,
        // all of it, and what the pattern calls it.
        type Kind<'a> = &'a (String, Option<usize>);
        let mut found: Vec<(Range<usize>, usize, Range<usize>, Kind)> = Vec::new();
        let mut cursor = QueryCursor::new();
        let mut matches = cursor.matches(&tags.query, tree.root_node(), RopeText(text));
        while let Some(matched) = matches.next() {
            let mut name = None;
            let mut whole = None;
            for capture in matched.captures() {
                if capture.index == tags.name {
                    name.get_or_insert(capture.node.byte_range());
                } else if let Some(kind) = &tags.kinds[capture.index as usize] {
                    whole.get_or_insert((capture.node.byte_range(), kind));
                }
            }
            if let (Some(name), Some((whole, kind))) = (name, whole) {
                found.push((name, matched.pattern_index, whole, kind));
            }
        }
        // In the order of the text. What two patterns both find is what
        // the first of them says it is: a pack lists the particular
        // (a method) before the general (any function).
        found.sort_by(|a, b| a.0.start.cmp(&b.0.start).then(a.1.cmp(&b.1)));
        found.dedup_by(|later, first| later.0.start == first.0.start);

        let mut symbols: Vec<Symbol> = Vec::new();
        // The things the one being looked at is inside, outermost first:
        // by where they are in the tree, and, for things with levels, by
        // level.
        let mut around: Vec<Range<usize>> = Vec::new();
        // And, for things with levels, each one's level and where it is
        // in the list: a heading's section goes on until the next
        // heading as high as it or higher, which is when it is let go.
        let mut levels: Vec<(usize, usize)> = Vec::new();
        for (name, _, whole, (kind, level)) in found {
            let end = name.end.min(text.len_bytes());
            let shown = text.slice_to_string(name.start.min(end)..end);
            let line = shown.lines().next().unwrap_or("");
            let trimmed = line.trim_start();
            let at = name.start + (line.len() - trimmed.len());
            let mut trimmed = trimmed.trim_end();
            if trimmed.len() > MAX_NAME_BYTES {
                let mut cut = MAX_NAME_BYTES;
                while !trimmed.is_char_boundary(cut) {
                    cut -= 1;
                }
                trimmed = &trimmed[..cut];
            }
            if trimmed.is_empty() {
                continue;
            }
            let depth = match level {
                Some(level) => {
                    while let Some(&(outer, index)) = levels.last()
                        && outer >= *level
                    {
                        symbols[index].end = whole.start;
                        levels.pop();
                    }
                    levels.push((*level, symbols.len()));
                    levels.len() - 1
                }
                None => {
                    while around.last().is_some_and(|outer| {
                        !(outer.start <= whole.start && whole.end <= outer.end) || *outer == whole
                    }) {
                        around.pop();
                    }
                    around.push(whole.clone());
                    around.len() - 1
                }
            };
            symbols.push(Symbol {
                name: trimmed.to_string(),
                kind: kind.clone(),
                at,
                depth,
                start: whole.start,
                end: whole.end,
            });
        }
        // The sections still open go on to the end of the text.
        for (_, index) in levels {
            symbols[index].end = text.len_bytes();
        }
        symbols
    }

    /// The pair the bracket at byte `at` of `text` is one of: where the
    /// opening one is and where the closing one is. None if there is no
    /// bracket there, or it has no partner.
    ///
    /// A bracket that is a token of the language has for its partner
    /// the token beside it in the same node, so one in a string is
    /// never the partner of one in code. A bracket inside a string, a
    /// comment, or prose pairs by counting, within that piece of text.
    #[must_use]
    pub fn bracket_pair(&self, text: &Rope, at: usize) -> Option<(usize, usize)> {
        let tree = self.tree.as_ref()?;
        let (open, close, opens) = generic::bracket(text.char_at(at)?)?;
        let leaf = tree.root_node().descendant_for_byte_range(at, at + 1)?;
        // A token that is a bracket, or that ends in one: a template's
        // `${` opens what `}` closes.
        let token = |node: &Node| node.child_count() == 0 && !node.is_named() && !node.is_missing();
        let opening = |node: &Node| token(node) && node.kind().ends_with(open);
        let closing = |node: &Node| token(node) && node.kind().starts_with(close);
        let is_one = if opens {
            opening(&leaf) && leaf.end_byte() == at + 1
        } else {
            closing(&leaf) && leaf.start_byte() == at
        };
        if !is_one {
            // Text the language does not look inside.
            return generic::count_pair(text, at, leaf.byte_range());
        }
        let mut depth = 0_usize;
        let mut node = leaf;
        loop {
            node = if opens {
                node.next_sibling()?
            } else {
                node.prev_sibling()?
            };
            let (same, other) = if opens {
                (opening(&node), closing(&node))
            } else {
                (closing(&node), opening(&node))
            };
            if other && depth == 0 {
                return Some(if opens {
                    (at, node.start_byte())
                } else {
                    (node.end_byte() - 1, at)
                });
            } else if other {
                depth -= 1;
            } else if same {
                depth += 1;
            }
        }
    }

    /// Whether the tree is the tree of the text as it is now. False
    /// before the first parse and after an edit.
    #[must_use]
    pub fn is_current(&self) -> bool {
        self.current
    }

    /// Tells the tree what changed in the text, so that the next parse
    /// reuses everything the changes did not touch, and so that colors
    /// asked for before then are at least in the right place.
    pub fn edit(&mut self, changes: &[TextChange]) {
        if changes.is_empty() {
            return;
        }
        if let Some(tree) = &mut self.tree {
            for change in changes {
                tree.edit(&input_edit(change));
            }
        }
        self.current = false;
        self.inner.borrow_mut().clear();
    }

    /// Forgets the tree: the text changed in ways that were not kept
    /// track of. Hands back the tree it had, for a caller that would
    /// rather free a large one somewhere else.
    pub fn reset(&mut self) -> Option<Tree> {
        self.current = false;
        self.inner.borrow_mut().clear();
        self.tree.take()
    }

    /// Parses `text`, reusing what it can of the last tree. True when
    /// the tree is current afterwards.
    pub fn parse(&mut self, text: &Rope) -> bool {
        self.parse_until(text, None)
    }

    /// Parses `text` for at most `budget`. False if it ran out of time,
    /// in which case nothing has changed and the parse is still owed.
    pub fn parse_within(&mut self, text: &Rope, budget: Duration) -> bool {
        self.parse_until(text, Some(Instant::now() + budget))
    }

    fn parse_until(&mut self, text: &Rope, deadline: Option<Instant>) -> bool {
        if self.current {
            return true;
        }
        match parse(&mut self.parser, text, self.tree.as_ref(), deadline) {
            Some(tree) => {
                self.adopt(tree);
                true
            }
            None => {
                // Half a parse is of no use once the text moves on.
                self.parser.reset();
                false
            }
        }
    }

    /// Takes `tree` as the tree of the text as it is now. For a tree
    /// parsed elsewhere (see [`parse_apart`]).
    pub fn adopt(&mut self, tree: Tree) {
        self.tree = Some(tree);
        self.current = true;
        self.inner.borrow_mut().clear();
    }

    /// Takes `tree`, parsed elsewhere from a copy of the text, when the
    /// text has since changed by `since`. The tree is moved along with
    /// those changes and is current only if there were none. Hands back
    /// the tree it replaced, for a caller that would rather free a
    /// large one somewhere else.
    pub fn adopt_after(&mut self, mut tree: Tree, since: &[TextChange]) -> Option<Tree> {
        for change in since {
            tree.edit(&input_edit(change));
        }
        self.current = since.is_empty();
        self.inner.borrow_mut().clear();
        self.tree.replace(tree)
    }

    /// What each piece of `range` of `text` is. Empty before the first
    /// parse. After an edit and before the next parse the answer comes
    /// from the old tree, moved along with the edits: right nearly
    /// everywhere, and right everywhere once the parse is done.
    #[must_use]
    pub fn highlight(
        &self,
        text: &Rope,
        range: Range<usize>,
        languages: &mut Languages,
    ) -> Vec<Span> {
        let end = range.end.min(text.len_bytes());
        let Some(tree) = &self.tree else {
            return Vec::new();
        };
        if range.start >= end {
            return Vec::new();
        }
        let mut paint = Paint::new(range.start..end);
        self.paint(
            &self.language,
            tree,
            text,
            range.start..end,
            languages,
            0,
            &mut paint,
        );
        paint.spans()
    }

    /// Paints `range` from `tree`, a tree of `language`, and then from
    /// the languages inside it.
    #[allow(clippy::too_many_arguments)]
    fn paint(
        &self,
        language: &Language,
        tree: &Tree,
        text: &Rope,
        range: Range<usize>,
        languages: &mut Languages,
        depth: usize,
        paint: &mut Paint,
    ) {
        // The names in the range that were declared in a scope they are
        // in, and what each is colored as where it was declared.
        let local = language
            .locals
            .as_ref()
            .map(|locals| local_names(language, locals, tree, text, range.clone()))
            .unwrap_or_default();
        // Every capture that touches the range. A capture inside another
        // paints over it, and of two on the same node the one whose
        // pattern comes later in the query wins: outer first, then by
        // pattern.
        let mut found: Vec<(usize, usize, usize, Role)> = Vec::new();
        let mut cursor = QueryCursor::new();
        cursor.set_byte_range(range.clone());
        let mut captures = cursor.captures(&language.highlights, tree.root_node(), RopeText(text));
        while let Some((matched, index)) = captures.next() {
            let capture = matched.captures()[*index];
            if language.not_local[matched.pattern_index]
                && local
                    .binary_search_by_key(&capture.node.start_byte(), |name| name.0.start)
                    .is_ok_and(|at| local[at].0 == capture.node.byte_range())
            {
                continue;
            }
            if let Some(role) = language.paints[capture.index as usize] {
                found.push((
                    capture.node.start_byte(),
                    capture.node.end_byte(),
                    matched.pattern_index,
                    role,
                ));
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
        for (start, end, _, role) in found {
            paint.fill(start..end, role);
        }
        for (name, role) in local {
            if let Some(role) = role {
                paint.fill(name, role);
            }
        }

        let Some(injections) = &language.injections else {
            return;
        };
        if depth >= MAX_INJECTION_DEPTH {
            return;
        }
        // The stretches of another language that touch the range.
        let mut inside: Vec<(String, Vec<tree_sitter::Range>)> = Vec::new();
        let mut cursor = QueryCursor::new();
        cursor.set_byte_range(range.clone());
        let mut matches = cursor.matches(&injections.query, tree.root_node(), RopeText(text));
        while let Some(matched) = matches.next() {
            let named = injections.language.and_then(|capture| {
                matched
                    .captures()
                    .iter()
                    .find(|found| found.index == capture)
                    .map(|found| text.slice_to_string(found.node.byte_range()))
            });
            let Some(name) = injections.fixed[matched.pattern_index].clone().or(named) else {
                continue;
            };
            for capture in matched
                .captures()
                .iter()
                .filter(|found| found.index == injections.content)
            {
                let ranges = content_ranges(
                    capture.node,
                    injections.include_children[matched.pattern_index],
                );
                if !ranges.is_empty() {
                    inside.push((name.clone(), ranges));
                }
            }
        }
        for (name, ranges) in inside {
            let Some(inner) = languages.named(&name) else {
                continue;
            };
            let (start, end) = (ranges[0].start_byte, ranges[ranges.len() - 1].end_byte);
            let key = (inner.name.clone(), start, end);
            let cached = self.inner.borrow().get(&key).cloned();
            let tree = cached.unwrap_or_else(|| {
                let mut parser = inner.parser();
                let tree = parser
                    .set_included_ranges(&ranges)
                    .ok()
                    .and_then(|()| parse(&mut parser, text, None, None));
                self.inner.borrow_mut().insert(key, tree.clone());
                tree
            });
            let Some(tree) = tree else {
                continue;
            };
            // The inner language paints over what the outer one made of
            // this text, and where it paints nothing the outer color
            // stays: a heading is still a heading around its emphasis.
            // A pack that wants the text under an injection clean says
            // so with `@none` (Markdown does, for a code block).
            let within = start.max(range.start)..end.min(range.end);
            if within.start < within.end {
                self.paint(&inner, &tree, text, within, languages, depth + 1, paint);
            }
        }
    }
}

/// A name declared in a scope: what it is, and what it is colored as
/// there, worked out when it is first used.
struct Declared<'tree> {
    name: String,
    node: Node<'tree>,
    role: Option<Option<Role>>,
}

/// The names in `range` that a pack's locals query (`locals`) finds
/// declared, or used where a scope around them declared them before:
/// for each, where it is and what it is colored as where it was
/// declared, if anything. In the order of the text, each once.
///
/// What is declared outside every scope is not looked at: the file's
/// own names are whatever their spelling makes them.
fn local_names(
    language: &Language,
    locals: &Locals,
    tree: &Tree,
    text: &Rope,
    range: Range<usize>,
) -> Vec<(Range<usize>, Option<Role>)> {
    let root = tree.root_node();
    // From the start of the outermost thing the range starts in, so
    // that what was declared above the range is seen; but not from
    // further back than the lookback.
    let mut from = root
        .first_child_for_byte(range.start)
        .map_or(range.start, |top| top.start_byte().min(range.start));
    from = from.max(range.start.saturating_sub(LOCALS_LOOKBACK_BYTES));
    // What is captured, each node once with the first that took it:
    // a scope before what starts with it, and of the rest, a
    // declaration before a use.
    let mut captured: Vec<(Node, u32)> = Vec::new();
    let mut cursor = QueryCursor::new();
    cursor.set_byte_range(from..range.end);
    let mut captures = cursor.captures(&locals.query, root, RopeText(text));
    while let Some((matched, index)) = captures.next() {
        let capture = matched.captures()[*index];
        captured.push((capture.node, capture.index));
    }
    let rank = |index: u32| {
        if Some(index) == locals.scope {
            0
        } else if locals.definitions[index as usize] {
            1
        } else {
            2
        }
    };
    captured.sort_by(|a, b| {
        a.0.start_byte()
            .cmp(&b.0.start_byte())
            .then(b.0.end_byte().cmp(&a.0.end_byte()))
            .then(rank(a.1).cmp(&rank(b.1)))
    });
    captured
        .dedup_by(|later, first| later.0 == first.0 && rank(later.1) != 0 && rank(first.1) != 0);

    let mut found: Vec<(Range<usize>, Option<Role>)> = Vec::new();
    // The scopes the node being looked at is in, innermost last: where
    // each ends, and what is declared in it so far.
    let mut scopes: Vec<(usize, Vec<Declared>)> = Vec::new();
    for (node, index) in captured {
        let at = node.byte_range();
        while scopes.last().is_some_and(|(end, _)| at.start >= *end) {
            scopes.pop();
        }
        match rank(index) {
            0 => scopes.push((at.end, Vec::new())),
            1 => {
                let Some((_, declared)) = scopes.last_mut() else {
                    continue;
                };
                let mut name = Declared {
                    name: text.slice_to_string(at.clone()),
                    node,
                    role: None,
                };
                if at.start >= range.start {
                    let role = declared_role(language, tree, text, node);
                    name.role = Some(role);
                    found.push((at, role));
                }
                declared.push(name);
            }
            _ if Some(index) == locals.reference && at.start >= range.start => {
                let name = text.slice_to_string(at.clone());
                let declared = scopes.iter_mut().rev().find_map(|(_, declared)| {
                    declared
                        .iter_mut()
                        .rev()
                        .find(|declared| declared.name == name)
                });
                if let Some(declared) = declared {
                    let role = *declared
                        .role
                        .get_or_insert_with(|| declared_role(language, tree, text, declared.node));
                    found.push((at, role));
                }
            }
            _ => {}
        }
    }
    found
}

/// What the highlights query colors `node` as, all of it: of the
/// patterns that take that very node, the one that comes last, leaving
/// out those for names that are not local. None if none colors it.
fn declared_role(language: &Language, tree: &Tree, text: &Rope, node: Node) -> Option<Role> {
    let mut cursor = QueryCursor::new();
    cursor.set_byte_range(node.byte_range());
    let mut best: Option<(usize, Role)> = None;
    let mut captures = cursor.captures(&language.highlights, tree.root_node(), RopeText(text));
    while let Some((matched, index)) = captures.next() {
        let capture = matched.captures()[*index];
        if capture.node != node || language.not_local[matched.pattern_index] {
            continue;
        }
        if let Some(role) = language.paints[capture.index as usize]
            && best.is_none_or(|(pattern, _)| matched.pattern_index >= pattern)
        {
            best = Some((matched.pattern_index, role));
        }
    }
    best.map(|(_, role)| role)
        .filter(|role| *role != Role::Plain)
}

/// The parts of `node` that are text in another language: all of it, or
/// all of it but its named children, which belong to the language
/// around it. Tokens the outer grammar happens to cut the text at (the
/// brackets and quotes Markdown finds in a code block) are not named,
/// and stay in.
fn content_ranges(node: Node, include_children: bool) -> Vec<tree_sitter::Range> {
    if include_children || node.named_child_count() == 0 {
        return vec![node.range()];
    }
    let mut ranges = Vec::new();
    let mut at = (node.start_byte(), node.start_position());
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if child.start_byte() > at.0 {
            ranges.push(tree_sitter::Range {
                start_byte: at.0,
                end_byte: child.start_byte(),
                start_point: at.1,
                end_point: child.start_position(),
            });
        }
        at = (child.end_byte(), child.end_position());
    }
    if node.end_byte() > at.0 {
        ranges.push(tree_sitter::Range {
            start_byte: at.0,
            end_byte: node.end_byte(),
            start_point: at.1,
            end_point: node.end_position(),
        });
    }
    ranges
}

/// A change to the text, as tree-sitter is told of one.
fn input_edit(change: &TextChange) -> InputEdit {
    let point = |point: drift_buffer::Point| Point::new(point.row, point.column);
    InputEdit {
        start_byte: change.start,
        old_end_byte: change.old_end,
        new_end_byte: change.new_end,
        start_position: point(change.start_point),
        old_end_position: point(change.old_end_point),
        new_end_position: point(change.new_end_point),
    }
}

/// Parses `text` with `parser`, from `old` if there is one, stopping at
/// `deadline`. None if it was stopped.
fn parse(
    parser: &mut Parser,
    text: &Rope,
    old: Option<&Tree>,
    deadline: Option<Instant>,
) -> Option<Tree> {
    parse_while(parser, text, old, || {
        deadline.is_none_or(|deadline| Instant::now() < deadline)
    })
}

/// Parses `text` for as long as `go_on` says to. None if it was stopped.
fn parse_while(
    parser: &mut Parser,
    text: &Rope,
    old: Option<&Tree>,
    go_on: impl Fn() -> bool,
) -> Option<Tree> {
    let length = text.len_bytes();
    let mut read = |offset: usize, _: Point| text.chunks(offset..length).next().unwrap_or("");
    let mut progress = |_: &tree_sitter::ParseState| {
        if go_on() {
            ControlFlow::Continue(())
        } else {
            ControlFlow::Break(())
        }
    };
    let options = ParseOptions::new().progress_callback(&mut progress);
    parser.parse_with_options(&mut read, old, Some(options))
}

/// Parses all of `text` as `language`, from `old` if there is one, on
/// whatever thread calls it. This is how a large file is parsed without
/// holding up typing: a worker gets a copy of the rope (a pointer) and
/// the last tree, and its result is handed to [`Syntax::adopt`].
///
/// Setting `stop` gives the parse up: None comes back.
#[must_use]
pub fn parse_apart(
    language: &Language,
    text: &Rope,
    old: Option<&Tree>,
    stop: &AtomicBool,
) -> Option<Tree> {
    parse_while(&mut language.parser(), text, old, || {
        !stop.load(Ordering::Relaxed)
    })
}
