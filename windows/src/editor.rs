//! The main thread owns the kernel. No Win32 calls here, so document and
//! workspace behavior can be exercised on every build host.
use drift_kernel::{Engine, Viewport};
use drift_shell::{fuzzy, theme, tree};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
#[path = "jobs.rs"]
mod jobs;
#[cfg(windows)]
#[path = "supply.rs"]
mod supply;

pub type Answer<T = ()> = Result<T, String>;

/// Direct2D and pointer input share this logical-to-physical conversion.
/// The editor's default 14 units and UI labels both scale exactly once.
pub fn ui_scale(size: f32, dpi: f32) -> f32 {
    size / 14. * (dpi / 96.)
}

pub fn status_start(width: f32) -> f32 {
    (width - 316.).max(width * 0.44).max(151.)
}

/// The renderer records these same edges for clicks and dragging.
pub fn tab_width(width: f32, count: usize) -> f32 {
    ((width - 32.) / count.max(1) as f32)
        .floor()
        .clamp(90., 176.)
}

pub fn panel_width(width: f32, results: bool) -> f32 {
    if width < 370. {
        return 0.;
    }
    let preferred = if results {
        (width * 0.32).clamp(275., 460.)
    } else {
        (width * 0.223).clamp(205., 325.)
    };
    preferred.min(width - 210.)
}

pub fn ranked<'a>(query: &str, names: impl IntoIterator<Item = &'a str>) -> Vec<usize> {
    let mut scored: Vec<_> = names
        .into_iter()
        .enumerate()
        .filter_map(|(i, n)| fuzzy::matches(query, n).map(|m| (-m.score, i)))
        .collect();
    scored.sort_unstable();
    scored.into_iter().map(|(_, i)| i).collect()
}

#[derive(Clone, Copy)]
pub struct Pane {
    pub view: u64,
    pub top: u64,
    pub left: u32,
}

#[derive(Default)]
pub struct Tab {
    pub annotations: std::collections::BTreeMap<u64, drift_shell::features::Mark>,
    pub annotation_revision: Option<u64>,
    pub within: bool,
    pub document: u64,
    pub revision: u64,
    pub preview: bool,
    pub preview_scroll: f32,
    pub view: u64,
    pub name: String,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    #[cfg(windows)]
    pub pinned: bool,
    pub language: String,
    pub encoding: String,
    pub newline: String,
    pub top: u64,
    pub left: u32,
    pub line: u64,
    pub column: u64,
    pub lines: u64,
    pub loading: bool,
    pub binary: bool,
}
impl Tab {
    fn snapshot(&self) -> Pane {
        Pane {
            view: self.view,
            top: self.top,
            left: self.left,
        }
    }
    pub(crate) fn update(&mut self, v: &Value) {
        self.revision = v["revision"].as_u64().unwrap_or(self.revision);
        if let Some(id) = v["id"].as_u64() {
            self.document = id;
        }
        if let Some(name) = v["name"].as_str() {
            self.name = name.into();
            self.path = v["path"].as_str().map(PathBuf::from);
            self.language = v["language_title"].as_str().unwrap_or("Plain text").into();
            self.encoding = v["encoding"].as_str().unwrap_or("").to_uppercase();
            self.newline = v["line_ending"].as_str().unwrap_or("").to_uppercase();
            self.loading = !v["loading"].is_null();
            self.binary = v["binary"] == true;
        }
        self.dirty = v["dirty"] == true;
        self.lines = v["lines"].as_u64().unwrap_or(1);
        self.line = v["caret"]["line"].as_u64().unwrap_or(0);
        self.column = v["caret"]["column"].as_u64().unwrap_or(0);
    }
}

pub struct Node {
    pub folder: usize,
    pub depth: usize,
    pub expanded: bool,
    pub entry: tree::Entry,
}
pub use workflows::Decision;
use workflows::{Effect, Workflows};
pub struct Row {
    pub effect: Option<Effect>,
    pub label: String,
    pub detail: String,
    pub target: Option<(PathBuf, u64, u64)>,
    /// A reviewed patch coordinate, in the engine's zero-based units.
    pub patch: Option<(usize, Option<usize>)>,
    pub staged: Option<bool>,
    pub finding: Option<(String, Vec<drift_shell::arch::Use>)>,
    pub repair: Option<String>,
    pub proposed: Option<String>,
}
impl Row {
    pub(crate) fn new(label: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            detail: detail.into(),
            target: None,
            effect: None,
            patch: None,
            staged: None,
            finding: None,
            repair: None,
            proposed: None,
        }
    }
    pub fn inspect_git(&self) -> Option<(&'static str, &Value)> {
        if let Some(Effect::Inspect(cmd, args)) = &self.effect {
            Some((cmd, args))
        } else {
            None
        }
    }
    pub(crate) fn finding(mut self, b: &drift_shell::arch::Broken) -> Self {
        if b.blocks()
            && b.capability
                .as_ref()
                .is_some_and(|c| c.uses.iter().any(|s| s.location().is_some()))
        {
            self.repair = b.fingerprint();
        }
        self.finding = Some((
            format!("{}  {}", b.requirement, b.said),
            b.capability
                .as_ref()
                .map(|c| c.uses.clone())
                .unwrap_or_default(),
        ));
        self
    }
    pub(crate) fn reviewed(mut self, patch: Option<(usize, Option<usize>)>) -> Self {
        self.patch = patch;
        self
    }
    pub(crate) fn change(mut self, staged: Option<bool>) -> Self {
        self.staged = staged;
        self
    }
    pub(crate) fn at(mut self, path: impl Into<PathBuf>, line: u64, column: u64) -> Self {
        self.target = Some((path.into(), line, column));
        self
    }
}

pub struct Job {
    pub name: &'static str,
    id: u64,
}
#[path = "options.rs"]
mod options;
pub struct Editor {
    grid: grid::Grid,
    saved_events: Option<Vec<(u64, String)>>,
    pub feature_choice: Option<(String, String)>,
    pub recovered: Vec<PathBuf>,
    pub recents: Option<drift_shell::recent::RecentStore>,
    pub options: options::Options,
    #[cfg(windows)]
    pub(crate) supply: Option<supply::Pending>,
    #[cfg(windows)]
    consoles: Vec<analysis::Console>,
    #[cfg(windows)]
    console: usize,
    pub work: Workflows,
    pub engine: Engine,
    pub tabs: Vec<Tab>,
    pub current: usize,
    pub root: PathBuf,
    pub folders: Vec<(u64, PathBuf)>,
    pub workspace: Option<u64>,
    pub tree: Vec<Node>,
    pub marked: std::collections::BTreeSet<PathBuf>,
    pub anchor: Option<usize>,
    pub rows: Vec<Row>,
    pub heading: String,
    pub notice: String,
    pub feature_status: String,
    pub job: Option<Job>,
    pub theme: theme::ThemeColors,
    pub size: f32,
    pub height: u64,
    pub width: u64,
    pub config: bool,
    pub lsp: bool,
    pub find: String,
    pub regex: bool,
    pub case_sensitive: bool,
    pub sidebar: bool,
    pub assistant_width: i32,
    pub show_results: bool,
    pub language_servers: bool,
}
impl Editor {
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            supply: None,
            #[cfg(windows)]
            consoles: Vec::new(),
            #[cfg(windows)]
            console: 0,
            grid: Default::default(),
            work: Workflows::default(),
            options: options::Options {
                git: true,
                opacity: 1.,
                inactive: 0.7,
                ..Default::default()
            },
            engine: Engine::new(),
            tabs: vec![],
            current: 0,
            root: PathBuf::new(),
            folders: vec![],
            recents: None,
            saved_events: None,
            feature_choice: None,
            recovered: vec![],
            workspace: None,
            tree: vec![],
            marked: Default::default(),
            anchor: None,
            rows: vec![],
            heading: String::new(),
            notice: String::new(),
            feature_status: String::new(),
            job: None,
            theme: theme::named("Drift Dark").unwrap(),
            size: 15.,
            height: 30,
            width: 90,
            config: false,
            lsp: false,
            find: String::new(),
            regex: false,
            case_sensitive: false,
            sidebar: true,
            assistant_width: 500,
            show_results: false,
            language_servers: false,
        }
    }
    pub fn run(&mut self, name: &str, args: Value) -> Answer<Value> {
        self.engine.run(name, args).map_err(|e| e.message)
    }
    pub fn resources(&mut self, base: &Path) -> Answer {
        let loaded = self.run(
            "syntax.configure",
            json!({"packs":base.join("packs"),"grammars":base.join("grammars")}),
        )?;
        if loaded["packs"].as_array().is_none_or(Vec::is_empty) {
            return Err("No language packs found beside drift.exe".into());
        }
        Ok(())
    }
    pub fn configure(&mut self) -> Answer {
        self.run("config.open", json!({}))?;
        self.config = true;
        self.recents = crate::session::path().map(|p| drift_shell::recent::RecentStore {
            file: p.with_file_name("recents.json"),
        });
        self.read_settings()
    }
    pub fn read_settings(&mut self) -> Answer {
        self.load_preferences()?;
        self.options.keys.clear();
        let saved = self.run("config.list", json!({"kind":"windows_key"}))?;
        for row in items(&saved["entries"]) {
            self.options
                .keys
                .insert(word(&row["name"]).into(), word(&row["value"]).into());
        }
        Ok(())
    }
    pub fn setting(&mut self, key: &str, value: Value) -> Answer {
        if self.config {
            self.run(
                "config.set",
                json!({"kind":"setting","name":key,"value":value}),
            )?;
        }
        Ok(())
    }
    pub fn tab(&self) -> &Tab {
        &self.tabs[self.current]
    }
    pub fn active(&mut self) -> &mut Tab {
        &mut self.tabs[self.current]
    }
    pub fn viewport(&self, count: u32) -> Viewport {
        self.engine
            .viewport(self.tab().view, self.tab().top, count)
            .unwrap_or_default()
    }
    pub fn activate(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.grid_select(index);
            if let Some(path) = &self.tabs[index].path
                && let Some(folder) = self
                    .folders
                    .iter()
                    .position(|(_, root)| path.starts_with(root))
            {
                self.focus_folder(folder);
            }
            self.notice.clear();
        }
    }
    fn add(&mut self, info: Value) -> Answer {
        let view = info["view"].as_u64().ok_or("Document has no view")?;
        if let Some(index) = self
            .tabs
            .iter()
            .position(|t| t.view == view || Some(t.document) == info["id"].as_u64())
        {
            self.activate(index);
            return Ok(());
        }
        let mut tab = Tab {
            view,
            ..Default::default()
        };
        tab.update(&info);
        if tab.path.is_some()
            && self.tabs.len() == 1
            && self.pane_ids().len() == 1
            && self.tab().path.is_none()
            && !self.tab().dirty
        {
            self.run("doc.close", json!({"view":self.tab().view}))?;
            self.tabs.clear();
            self.grid = Default::default();
        }
        self.tabs.push(tab);
        self.activate(self.tabs.len() - 1);
        Ok(())
    }
    pub fn blank(&mut self) -> Answer {
        let v = self.run("doc.new", json!({}))?;
        self.add(v)
    }
    pub fn open(&mut self, path: &Path) -> Answer {
        if path.is_dir() {
            return self.folder(path);
        }
        let info = self.run("doc.open", json!({"path":path}))?;
        self.add(info)?;
        if let Some(path) = &self.tab().path {
            self.note_recent(path);
        }
        if self.tab().binary {
            self.notice = "Binary file · read only".into()
        }
        Ok(())
    }
    pub fn close(&mut self) -> Answer {
        self.close_tab()
    }
    pub fn save(&mut self, path: Option<&Path>) -> Answer {
        if self.tab().binary {
            return Err("Binary file · read only".into());
        }
        let info = self.run("doc.save", json!({"view":self.tab().view,"path":path}))?;
        self.active().update(&info);
        let tab = &self.tabs[self.current];
        if let Some(p) = &tab.path
            && let Some(queue) = self.saved_events.as_mut()
        {
            queue.push((tab.document, p.to_string_lossy().into_owned()));
        }
        self.flow_saved();
        self.notice = format!("Saved {}", self.tab().name);
        Ok(())
    }
    pub fn action(&mut self, name: &str, mut args: Value) -> Answer<Value> {
        if self.tab().binary && (name.starts_with("edit.") || name == "find.replace") {
            return Err("Binary file · read only".into());
        }
        args["view"] = json!(self.tab().view);
        let value = self.run(name, args)?;
        if value["caret"].is_object() {
            self.active().update(&value);
            self.reveal();
        }
        self.notice.clear();
        Ok(value)
    }
    pub fn reveal(&mut self) {
        let (w, h) = (self.width.max(4), self.height.max(1));
        if self.options.wrap {
            let tab = self.tab();
            let mut top = tab.top.min(tab.line).max((tab.line + 1).saturating_sub(h));
            let mut occupied = tab.column / w + 1;
            if top < tab.line
                && let Some(v) = self.engine.viewport(tab.view, top, h as u32)
            {
                for row in v.lines.iter().rev().filter(|row| row.number < tab.line) {
                    occupied += row.length.div_ceil(w).max(1);
                    if occupied > h {
                        top = row.number + 1;
                        break;
                    }
                }
            }
            self.options.wrap_start = if top == tab.line {
                (tab.column / w + 1).saturating_sub(h) * w
            } else {
                0
            };
            let t = self.active();
            t.top = top;
            t.left = 0;
            return;
        }
        let t = self.active();
        if t.line < t.top {
            t.top = t.line;
        }
        if t.line >= t.top + h {
            t.top = t.line + 1 - h;
        }
        if t.column < u64::from(t.left) {
            t.left = t.column.saturating_sub(4) as u32
        }
        if t.column >= u64::from(t.left) + w {
            t.left = (t.column + 2 - w) as u32
        }
    }
    pub fn insert(&mut self, s: &str) -> Answer {
        self.action("edit.insert", json!({"text":s}))?;
        Ok(())
    }
    pub fn selected(&mut self) -> Answer<String> {
        let text = self.action("doc.selected_text", json!({}))?;
        Ok(items(&text)
            .iter()
            .filter_map(Value::as_str)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n"))
    }
    pub fn goto(&mut self, line: u64, column: u64) -> Answer {
        self.action("cursor.set", json!({"line":line,"column":column}))?;
        Ok(())
    }
    pub fn find_next(&mut self, backward: bool) -> Answer {
        if self.find.is_empty() {
            return Err("Use Ctrl+F to find text".into());
        }
        let v = self.action(
            "find.next",
            json!({"pattern":self.find,"regex":self.regex,
            "case_sensitive":self.case_sensitive,"backward":backward,"within":self.tab().within,"whole_word":self.work.whole}),
        )?;
        if v["found"] == false {
            self.notice = "No match".into()
        } else {
            self.notice = format!(
                "Match {} of {}{}",
                v["index"],
                v["count"],
                if self.tab().within {
                    " in selection"
                } else {
                    ""
                }
            );
        }
        Ok(())
    }
    fn children(&mut self, folder: usize, path: &str, depth: usize) -> Answer<Vec<Node>> {
        let data = self.run(
            "workspace.children",
            json!({"workspace":self.folders[folder].0,"folder":path}),
        )?;
        Ok(tree::entries(&data)
            .into_iter()
            .map(|entry| Node {
                folder,
                entry,
                depth,
                expanded: false,
            })
            .collect())
    }
    pub fn expand(&mut self, i: usize) -> Answer {
        let Some(node) = self.tree.get(i) else {
            return Ok(());
        };
        let folder = node.folder;
        let depth = node.depth;
        let path = node.entry.path.clone();
        if node.entry.kind == tree::Kind::File {
            return self.open(&self.folders[folder].1.join(&path));
        }
        if node.expanded {
            let n = self.tree[i + 1..]
                .iter()
                .take_while(|c| c.depth > depth)
                .count();
            self.tree.drain(i + 1..i + 1 + n);
        } else {
            let children = self.children(folder, &path, depth + 1)?;
            self.tree.splice(i + 1..i + 1, children);
        }
        self.tree[i].expanded = !self.tree[i].expanded;
        Ok(())
    }
    pub fn refresh(&mut self) -> Answer {
        for id in self.workspace_ids() {
            self.run("workspace.refresh", json!({"workspace":id}))?;
        }
        self.rebuild_tree()?;
        self.show_results = false;
        Ok(())
    }
    pub fn visit(&mut self, i: usize) -> Answer {
        if let Some(Effect::Feature(panel, item)) = self.rows.get(i).and_then(|r| r.effect.as_ref())
        {
            self.feature_choice = Some((panel.clone(), item.clone()));
            return Ok(());
        }
        if let Some(Effect::Flow(path, step)) = self.rows.get(i).and_then(|r| r.effect.as_ref()) {
            return self.flow_step(*path, *step);
        }
        if let Some((cmd, args)) = self.rows.get(i).and_then(Row::inspect_git) {
            let args = args.clone();
            self.remember_review(i);
            if let Err(error) = self.git(cmd, args) {
                self.back_review();
                return Err(error);
            }
            return Ok(());
        }
        if let Some(effect) = self.rows.get_mut(i).and_then(|r| r.effect.take()) {
            return self.effect(effect);
        }
        if let Some((path, line, col)) = self.rows.get(i).and_then(|r| r.target.clone()) {
            self.jump(&path, line, col)?;
        }
        Ok(())
    }
}
fn items(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn word(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn num(v: &Value) -> u64 {
    v.as_u64().unwrap_or_default()
}

impl Editor {
    /// Two independent engine views share one document and undo history.
    pub fn preview(&mut self) -> Answer {
        self.active().preview = !self.tab().preview;
        self.active().preview_scroll = 0.;
        Ok(())
    }
    pub fn markdown(&mut self) -> Answer<drift_shell::markdown::Styled> {
        if self.tab().loading {
            return Err("Waiting for the file to load".into());
        }
        // Keep synchronous layout bounded even when a very large file is opened.
        let text = self.run(
            "doc.text",
            json!({"view":self.tab().view, "start":0, "end":1_048_577}),
        )?;
        let text = text.as_str().ok_or("Could not read text")?;
        if text.encode_utf16().count() > 1_048_576 {
            return Err("This document is too large for live preview".into());
        }
        Ok(drift_shell::markdown::styled(text))
    }
}
impl Editor {
    pub fn change_language(&mut self, language: Option<&str>) -> Answer {
        if self.lsp {
            self.action("lsp.close", json!({}))?;
        }
        self.action("doc.set_language", json!({"language":language}))?;
        Ok(())
    }
}
#[path = "analysis.rs"]
mod analysis;
#[path = "workflows.rs"]
mod workflows;

#[path = "folders.rs"]
mod folders;

impl Editor {
    pub fn scope_find(&mut self) -> Answer {
        let keep = !self.tab().within;
        let v = self.action("find.within", json!({"keep":keep}))?;
        if keep && v["stretches"] == 0 {
            return Err("Select text to search first.".into());
        }
        self.active().within = keep;
        self.notice = if keep {
            "Find in selection"
        } else {
            "Find in entire document"
        }
        .into();
        Ok(())
    }
    pub fn replace_in_doc(&mut self, pattern: &str, replacement: &str, all: bool) -> Answer {
        let result=self.action("find.replace",json!({"pattern":pattern,"replacement":replacement,"all":all,
            "within":self.tab().within,"whole_word":self.work.whole,"regex":self.regex,"case_sensitive":self.case_sensitive}))?;
        self.find = pattern.to_owned();
        self.notice = format!("Replaced {} matches", result["replaced"]);
        Ok(())
    }
}

#[cfg(windows)]
pub use analysis::{FlowChoices, Marked};

impl Editor {
    pub fn reorder(&mut self, target: usize) -> Answer {
        if target >= self.tabs.len() {
            return Err("No tab at this position.".into());
        }
        if self.current != target {
            self.reorder_group(target);
            let tab = self.tabs.remove(self.current);
            self.tabs.insert(target, tab);
            self.current = target;
        }
        Ok(())
    }
}

#[path = "control.rs"]
mod control;
pub use control::LocalControl;
#[cfg(windows)]
pub use control::{EditField, FeatureSetting};
#[path = "console.rs"]
mod console;
#[cfg(windows)]
pub use console::OptionRow;
pub use console::RulesConsole;

#[path = "grid.rs"]
mod grid;
#[cfg(windows)]
pub use grid::{Frame, Handle};

#[cfg(windows)]
pub use options::catalog;
