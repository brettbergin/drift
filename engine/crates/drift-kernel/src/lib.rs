//! The drift engine kernel: what the shell talks to and what every feature
//! builds on.
//!
//! - An [`Engine`] owns the open documents. Each is seen through one or
//!   more views, one for each pane showing it, and each view has cursors
//!   of its own. A command says which view it acts through, or names only
//!   the document and gets its first view.
//! - Everything the shell asks of it is a **named command** with JSON
//!   arguments and a JSON result ([`Engine::run`]). Menus, keys, the
//!   palette, and tests all go through the same names, and a feature adds
//!   to the engine by registering more of them ([`Engine::register`]).
//! - Drawing is the one thing too frequent for that: [`Engine::viewport`]
//!   hands back the visible lines with their carets and selections as
//!   plain data.
//!
//! Positions cross this boundary as a line and a UTF-16 column, or as a
//! UTF-16 offset into the whole text, because that is what AppKit counts
//! in. Inside, everything is bytes.

mod arch;
mod chat_log;
pub use chat_log::ChatLog;
mod commands;
mod config_store;
mod describe;
mod document;
mod estimate;
mod file_reference;
mod flow;
mod flow_accept;
mod flow_capabilities;
mod flow_census;
mod flow_config;
mod flow_effects;
mod flow_lookalikes;
mod flow_origin;
mod flow_packages;
mod flow_servers;
mod flow_store;
mod flow_summary;
mod fold;
mod git;
mod jump_marks;
mod lsp;
mod marks;
mod search;
mod symbols;
mod syntax;
mod viewport;
mod workspace;
#[cfg(windows)]
pub use drift_buffer::win_file;
// Every shell resolves a path as the engine does, or the two differ.
pub use drift_buffer::file::real_path;
pub use file_reference::{RepositoryPath, WorkspacePaths};

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde_json::{Value, json};

pub use commands::LOAD_BEHIND_BYTES;

/// Start the installed assistant for a native shell. No feature or
/// engine command can choose a helper program or request a provider.
/// The caller owns its pipes and is responsible for waiting for exit.
///
/// # Errors
/// Fails if the installed sibling helper or its pipes cannot be opened.
pub fn start_assistant(folder: &std::path::Path) -> std::io::Result<std::process::Child> {
    drift_lsp::client::EditorService::Assistant(folder).spawn()
}

#[cfg(windows)]
pub use drift_lsp::client::{project_task, start_feature};

use commands::Target;
pub use describe::commands_document;
use document::Document;
use drift_syntax::{Languages, Packs, Role};
use drift_workspace::{Search, Workspace, Written};
pub use estimate::{MAX_ESTIMATE_BYTES, RowEstimate};
use search::Highlight;
pub use syntax::PARSE_NOW_BYTES;
pub use viewport::{
    CHANGE_ADDED, CHANGE_MODIFIED, CHANGE_NONE, CHANGE_REMOVED, FOLD_CAN, FOLD_FOLDED, FOLD_NONE,
    LineCaret, LineMark, LineSpan, LineStyle, MARK_BRACKET, MARK_ERROR, MARK_FOUND, MARK_HINT,
    MARK_INFO, MARK_KEPT, MARK_WARNING, MAX_LINE_BYTES, ViewLine, Viewport,
};

/// The engine's version as `MAJOR.MINOR.PATCH`.
///
/// It is the Cargo workspace version, which `Scripts/bundle.sh` also stamps
/// into the app bundle.
#[must_use]
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// The version of the C ABI between the engine and the Swift shell.
///
/// Bump it on any change to `Sources/CDrift/drift.h` that an older shell
/// could not call safely. The shell refuses to start on a mismatch.
///
/// 2: the engine object, `drift_send`, and `drift_viewport`.
/// 3: a line says how long it is and whether it is long, a long line
/// comes without its text, and `drift_line_slice` hands it over in
/// slices. (`drift_row_estimate` was added under 2, which adding does
/// not change.)
/// 4: a line comes with what each stretch of it is, for coloring, and a
/// viewport says whether more colors are on their way.
/// 5: a line comes with its marks: the bracket by the caret and its
/// partner.
/// 6: a line says which line of the document it is and whether a fold
/// starts on it; a viewport leaves out the lines its view has folded,
/// so its lines are no longer always one after another.
/// 7: a line's marks can be what a language server found wrong, in
/// four kinds of their own; and marks can now lie over one another. A
/// shell that took every kind past the first two for a pin would draw
/// them as pins.
/// 8: a line says how it stands against what git's index holds of its
/// file, in a byte that was padding. A shell built to read it would
/// read, from an older engine's lines, whatever had been left there.
pub const ABI_VERSION: u32 = 8;

/// The name of each role a stretch of text can have, by number: what
/// [`LineStyle::role`] counts in. The shell holds the same list.
#[must_use]
pub fn roles() -> Vec<&'static str> {
    Role::ALL.iter().map(|role| role.name()).collect()
}

/// Why a command did not run.
#[derive(Debug)]
pub struct CommandError {
    /// A stable word the shell can switch on: `unknown_command`,
    /// `bad_arguments`, `no_such_document`, `no_such_view`, `last_view`,
    /// `no_path`, `io`, `bad_request`, `loading`, `open_elsewhere`.
    pub code: &'static str,
    /// For a person.
    pub message: String,
}

impl CommandError {
    /// An error with a code and a message.
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// A command: its name, what the palette calls it, and what it does.
#[derive(Clone, Copy)]
pub struct CommandSpec {
    /// Dotted and lower case: `edit.insert`.
    pub name: &'static str,
    /// What a person reads.
    pub title: &'static str,
    /// Runs it with JSON arguments.
    pub run: fn(&mut Engine, Value) -> Result<Value, CommandError>,
}

/// The engine: open documents and the commands that act on them.
///
/// Not thread-safe. The shell calls it from one thread.
pub struct Engine {
    documents: HashMap<u64, Document>,
    /// The document each open view belongs to.
    views: HashMap<u64, u64>,
    last_id: u64,
    commands: BTreeMap<&'static str, CommandSpec>,
    /// The language packs, and the languages loaded from them so far.
    /// None until the shell says where they are (`syntax.configure`).
    /// In a cell because a viewport, which only reads, is what first
    /// needs a language inside another one.
    languages: RefCell<Languages>,
    /// The open folders.
    workspaces: BTreeMap<u64, Workspace>,
    workspace_leases: BTreeMap<u64, usize>,
    /// The searches that are running or have run and not been let go
    /// of, each with the folder it is a search of.
    searches: BTreeMap<u64, (u64, Search)>,
    /// The searches across several folders: each by its id, with each
    /// folder's own search in `searches`, in the folders' order.
    search_groups: BTreeMap<u64, Vec<(u64, u64)>>,
    /// The replaces across files that can still be undone, oldest
    /// first: each by its id, with its folder and the files it wrote.
    replaces: Vec<(u64, u64, Vec<Written>)>,
    /// The pins: what is picked out in every document's text, for
    /// everyone, by slot (1 to 8).
    highlights: BTreeMap<u8, Highlight>,
    /// What is being looked for (slot 0), by who is looking: each
    /// window draws only its own.
    looked_for: BTreeMap<u64, Highlight>,
    /// What each open folder's files define, by the folder's id. Made
    /// the first time it is asked for.
    symbols: BTreeMap<u64, symbols::SymbolIndex>,
    /// The language servers that have been started, and what has been
    /// asked of them.
    lsp: lsp::Lsp,
    /// What git has been asked to do, and what has come of it.
    git: git::GitWork,
    /// The looks for flows that are under way or over and not let go
    /// of, each with the folder it is a look through.
    flows: BTreeMap<u64, (u64, flow::Look)>,
    /// The number of the last mark set (`mark.set`).
    last_mark: u64,
    /// What the last look through each folder found in each of its
    /// files, by the folder's id: a file that has not changed is not
    /// read through again.
    flow_kept: BTreeMap<u64, flow::KeptFiles>,
    /// What a look found in a folder as a commit has it, for the look
    /// after it that is compared with the same commit.
    flow_before: BTreeMap<u64, flow::BeforeKept>,
    /// The checks of folders' requirements that are under way or over
    /// and not let go of.
    checks: BTreeMap<u64, arch::Check>,
    /// What broke each folder's requirements when they were last
    /// checked, by the folder's id.
    arch_found: BTreeMap<u64, arch::Broken>,
    /// The looks for where a path came in, each with the folder it is
    /// of: one a folder.
    flow_origins: BTreeMap<u64, (u64, flow_origin::Origin)>,
    /// The censuses of how folders do each thing that are under way or
    /// over and not let go of: one a folder.
    censuses: BTreeMap<u64, flow_census::Census>,
    /// The effect summaries of folders that are under way or over and
    /// not let go of: one a folder.
    summaries: BTreeMap<u64, flow_summary::Summed>,
    /// The reads of folders' packages that are under way or over and
    /// not let go of: one a folder.
    packages: BTreeMap<u64, flow_packages::Packaged>,
    /// The censuses over folders' capabilities that are under way or
    /// over and not yet forgotten, by their numbers.
    capability_censuses: BTreeMap<u64, flow_capabilities::Counted>,
    /// Where what Flow finds in files is kept beyond this run, if it
    /// is (`flow.store`).
    flow_store: Option<Arc<flow_store::Store>>,
    /// The database of what the person has set, once a shell has said
    /// where it is (`config.open`).
    config: Option<config_store::Store>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// An engine with the built-in commands and no documents.
    #[must_use]
    pub fn new() -> Self {
        let mut engine = Self {
            documents: HashMap::new(),
            views: HashMap::new(),
            last_id: 0,
            commands: BTreeMap::new(),
            languages: RefCell::new(Languages::new(Packs::default())),
            workspaces: BTreeMap::new(),
            workspace_leases: BTreeMap::new(),
            searches: BTreeMap::new(),
            search_groups: BTreeMap::new(),
            replaces: Vec::new(),
            highlights: BTreeMap::new(),
            looked_for: BTreeMap::new(),
            symbols: BTreeMap::new(),
            lsp: lsp::Lsp::default(),
            git: git::GitWork::default(),
            flows: BTreeMap::new(),
            last_mark: 0,
            flow_kept: BTreeMap::new(),
            flow_before: BTreeMap::new(),
            checks: BTreeMap::new(),
            arch_found: BTreeMap::new(),
            flow_origins: BTreeMap::new(),
            censuses: BTreeMap::new(),
            summaries: BTreeMap::new(),
            packages: BTreeMap::new(),
            capability_censuses: BTreeMap::new(),
            flow_store: None,
            config: None,
        };
        for command in commands::BUILT_IN
            .iter()
            .chain(workspace::COMMANDS)
            .chain(search::COMMANDS)
            .chain(flow::COMMANDS)
            .chain(flow_config::COMMANDS)
            .chain(flow_effects::COMMANDS)
            .chain(flow_accept::COMMANDS)
            .chain(flow_capabilities::COMMANDS)
            .chain(flow_lookalikes::COMMANDS)
            .chain(flow_census::COMMANDS)
            .chain(flow_summary::COMMANDS)
            .chain(flow_packages::COMMANDS)
            .chain(flow_store::COMMANDS)
            .chain(config_store::COMMANDS)
            .chain(arch::COMMANDS)
            .chain(flow_origin::COMMANDS)
            .chain(fold::COMMANDS)
            .chain(git::COMMANDS)
            .chain(symbols::COMMANDS)
            .chain(lsp::COMMANDS)
            .chain(jump_marks::COMMANDS)
            .chain(marks::COMMANDS)
            .chain(describe::COMMANDS)
        {
            engine.register(*command);
        }
        engine
    }

    /// Adds a command, replacing any with the same name.
    pub fn register(&mut self, command: CommandSpec) {
        self.commands.insert(command.name, command);
    }

    /// Every command, in order of name.
    pub fn commands(&self) -> impl Iterator<Item = &CommandSpec> {
        self.commands.values()
    }

    /// Runs the command called `name`.
    pub fn run(&mut self, name: &str, args: Value) -> Result<Value, CommandError> {
        let Some(command) = self.commands.get(name).copied() else {
            return Err(CommandError::new(
                "unknown_command",
                format!("there is no command named {name:?}"),
            ));
        };
        let outcome = (command.run)(self, args);
        self.settle();
        outcome
    }

    /// Runs `with` on the document `id` and the languages together.
    pub(crate) fn with_languages<R>(
        &mut self,
        id: u64,
        with: impl FnOnce(&mut Document, &mut Languages) -> R,
    ) -> Result<R, CommandError> {
        let languages = self.languages.get_mut();
        match self.documents.get_mut(&id) {
            Some(document) => Ok(with(document, languages)),
            None => Err(CommandError::new(
                "no_such_document",
                format!("there is no open document {id}"),
            )),
        }
    }

    /// After a command: every document's syntax takes in what the
    /// command changed.
    fn settle(&mut self) {
        for document in self.documents.values_mut() {
            if let Some(syntax) = document.syntax.get_mut() {
                syntax.follow(&mut document.buffer);
            }
        }
    }

    /// Runs a request of the form `{"cmd": name, "args": {...}}` and
    /// answers `{"ok": true, "result": ...}` or
    /// `{"ok": false, "error": {"code": ..., "message": ...}}`. Never
    /// fails: a request that cannot be read is answered with an error.
    pub fn run_json(&mut self, request: &str) -> String {
        let outcome = match serde_json::from_str::<Value>(request) {
            Ok(Value::Object(mut fields)) => match fields.remove("cmd") {
                Some(Value::String(name)) => {
                    self.run(&name, fields.remove("args").unwrap_or(Value::Null))
                }
                _ => Err(CommandError::new(
                    "bad_request",
                    "a request needs a \"cmd\" naming the command",
                )),
            },
            Ok(_) => Err(CommandError::new(
                "bad_request",
                "a request is a JSON object",
            )),
            Err(error) => Err(CommandError::new("bad_request", error.to_string())),
        };
        match outcome {
            Ok(result) => json!({"ok": true, "result": result}),
            Err(error) => {
                json!({"ok": false, "error": {"code": error.code, "message": error.message}})
            }
        }
        .to_string()
    }

    /// `count` lines from `first_line` of what the view `view` shows,
    /// with that view's carets and selections, ready to draw: without
    /// the lines the view has folded, so from the first line in view at
    /// or after `first_line`. A document's id may be given instead and
    /// means its first view. None if there is no such view or document.
    #[must_use]
    pub fn viewport(&self, view: u64, first_line: u64, count: u32) -> Option<Viewport> {
        let mut viewport = Viewport::default();
        self.fill_viewport(view, first_line, count, &mut viewport)
            .then_some(viewport)
    }

    /// As [`Engine::viewport`], for whoever is looking as `scope`: what
    /// that scope looks for is marked in it, and no other scope's.
    #[must_use]
    pub fn viewport_for(
        &self,
        scope: u64,
        view: u64,
        first_line: u64,
        count: u32,
    ) -> Option<Viewport> {
        let mut viewport = Viewport::default();
        self.fill_viewport_for(scope, view, first_line, count, &mut viewport)
            .then_some(viewport)
    }

    /// An estimate of how many rows the document `view` shows takes when
    /// its lines are wrapped at `columns` characters, summed over blocks
    /// of `block` lines: what a scroll bar goes by, since the shell only
    /// measures the lines it draws. Lines the view has folded take no
    /// rows. A document's id may be given instead
    /// of a view's. None if there is no such view or document, no columns
    /// or block to count in, or the text is too large to count quickly.
    #[must_use]
    pub fn row_estimate(&self, view: u64, columns: u32, block: u32) -> Option<RowEstimate> {
        let mut estimate = RowEstimate::default();
        self.fill_row_estimate(view, columns, block, &mut estimate)
            .then_some(estimate)
    }

    /// As [`Engine::row_estimate`], into an estimate whose storage is
    /// reused.
    pub fn fill_row_estimate(
        &self,
        view: u64,
        columns: u32,
        block: u32,
        estimate: &mut RowEstimate,
    ) -> bool {
        match self.locate(view) {
            Some((document, view)) => estimate.fill(
                document.buffer.text(),
                columns,
                block,
                &document.buffer.hidden_lines_of(view),
            ),
            None => false,
        }
    }

    /// One slice of one line of what `view` shows: `column_count`
    /// columns of `line` from `start_column`, with the carets and
    /// selections in it. How the shell draws a line too long to be handed
    /// over whole (see [`Viewport::fill_slice`]); any line can be asked
    /// for this way. None if there is no such view, document, or line.
    #[must_use]
    pub fn line_slice(
        &self,
        view: u64,
        line: u64,
        start_column: u64,
        column_count: u32,
    ) -> Option<Viewport> {
        let mut slice = Viewport::default();
        self.fill_line_slice(view, line, start_column, column_count, &mut slice)
            .then_some(slice)
    }

    /// As [`Engine::line_slice`], into a viewport whose storage is reused.
    pub fn fill_line_slice(
        &self,
        view: u64,
        line: u64,
        start_column: u64,
        column_count: u32,
        slice: &mut Viewport,
    ) -> bool {
        match self.locate(view) {
            Some((document, view)) => {
                slice.fill_slice(&document.buffer, view, line, start_column, column_count)
            }
            None => false,
        }
    }

    /// As [`Engine::viewport`], into a viewport whose storage is reused.
    /// False if there is no such view or document.
    pub fn fill_viewport(
        &self,
        view: u64,
        first_line: u64,
        count: u32,
        viewport: &mut Viewport,
    ) -> bool {
        self.fill_viewport_for(0, view, first_line, count, viewport)
    }

    /// As [`Engine::viewport_for`], into a viewport whose storage is
    /// reused.
    pub fn fill_viewport_for(
        &self,
        scope: u64,
        view: u64,
        first_line: u64,
        count: u32,
        viewport: &mut Viewport,
    ) -> bool {
        match self.locate(view) {
            Some((document, view)) => {
                viewport.fill(&document.buffer, view, first_line, count);
                document.paint(viewport, &mut self.languages.borrow_mut());
                let highlights: Vec<(u8, &Highlight)> = self
                    .looked_for
                    .get(&scope)
                    .map(|looked_for| (0, looked_for))
                    .into_iter()
                    .chain(self.highlights.iter().map(|(slot, pin)| (*slot, pin)))
                    .collect();
                document.mark(viewport, view, &highlights);
                document.mark_folds(viewport, view);
                document.mark_changes(viewport);
                true
            }
            None => false,
        }
    }

    /// The document that `id` shows and the number of the view to show
    /// it through. A view's id is that view; a document's id is the
    /// document's first view.
    fn locate(&self, id: u64) -> Option<(&Document, usize)> {
        if let Some(document) = self.documents.get(&id) {
            return Some((document, 0));
        }
        let document = self.documents.get(self.views.get(&id)?)?;
        Some((document, document.view_index(id)?))
    }

    /// The document a command is for and the number of the view it acts
    /// through.
    fn target(&mut self, target: &Target) -> Result<(&mut Document, usize), CommandError> {
        let no_such_view =
            |view: u64| CommandError::new("no_such_view", format!("there is no open view {view}"));
        let (doc, view) = match (target.doc, target.view) {
            (Some(doc), view) => (doc, view),
            (None, Some(view)) => match self.views.get(&view) {
                Some(&doc) => (doc, Some(view)),
                None => return Err(no_such_view(view)),
            },
            (None, None) => {
                return Err(CommandError::new(
                    "bad_arguments",
                    "name a document with \"doc\" or a view with \"view\"",
                ));
            }
        };
        let document = self.document_mut(doc)?;
        let index = match view {
            None => 0,
            Some(view) => document
                .view_index(view)
                .ok_or_else(|| no_such_view(view))?,
        };
        Ok((document, index))
    }

    /// Takes in a new document and its views.
    fn insert(&mut self, document: Document) {
        for &view in &document.views {
            self.views.insert(view, document.id);
        }
        let id = document.id;
        self.documents.insert(id, document);
        // What breaks a folder's requirements is marked in a file
        // opened after the check, too.
        self.mark_arch_in(id, None);
    }

    /// Forgets a document and its views.
    pub(crate) fn remove(&mut self, id: u64) {
        // Whoever was shown it is told it is gone.
        self.lsp_closing(id);
        if let Some(document) = self.documents.remove(&id) {
            for view in document.views {
                self.views.remove(&view);
            }
        }
    }

    /// Calls off the load of the document `id`, if it is loading, as
    /// though the reading had failed. For tests of what a load that
    /// fails leaves behind.
    #[doc(hidden)]
    pub fn cancel_load_for_test(&mut self, id: u64) {
        if let Some(document::Load::Running(load)) = self
            .documents
            .get(&id)
            .and_then(|document| document.load.as_ref())
        {
            load.cancel();
        }
    }

    fn next_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    fn document_mut(&mut self, id: u64) -> Result<&mut Document, CommandError> {
        self.documents.get_mut(&id).ok_or_else(|| {
            CommandError::new(
                "no_such_document",
                format!("there is no open document {id}"),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_the_workspace_version() {
        assert_eq!(version(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn version_is_three_numeric_parts() {
        let parts: Vec<&str> = version().split('.').collect();
        assert_eq!(
            parts.len(),
            3,
            "expected MAJOR.MINOR.PATCH, got {:?}",
            version()
        );
        for part in parts {
            assert!(
                !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()),
                "non-numeric part {part:?} in {:?}",
                version()
            );
        }
    }
}
