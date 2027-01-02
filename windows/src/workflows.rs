//! User decisions that span two commands (jump/back, search/replace,
//! Git review, and language server proposals) are bound to the window.
use super::*;
use drift_shell::{lsp, search};
type Location = (PathBuf, u64, u64);
#[derive(Default)]
pub struct Workflows {
    pub activity: drift_shell::activity::History,
    pub side_focus: Option<usize>,
    pub empty_index_visible: bool,
    pub(super) review_stack: Vec<(String, Vec<Row>, usize)>,
    pub look_again: Option<(u64, std::time::Instant)>,
    pub ways: Option<(u64, String, u64, drift_shell::assertions::Census)>,
    pub findings: Option<(u64, String, drift_shell::arch::Progress)>,
    pub scan: Option<(u64, String)>,
    pub status: Option<std::sync::mpsc::Receiver<Vec<Row>>>,
    pub flow: Option<(u64, drift_shell::flow::Progress)>,
    pub graph: Option<drift_shell::flow_graph::FlowGraph>,
    pub pan: (f64, f64),
    pub path: usize,
    pub asked_at: Value,
    pub pointed: Option<drift_shell::lookalikes::Pointed>,
    pub change_back: bool,
    pub changes: Option<drift_shell::git::Diff>,
    pub problem: Option<usize>,
    pub step: Option<usize>,
    back: Vec<Location>,
    forward: Vec<Location>,
    pub include: String,
    pub exclude: String,
    pub whole: bool,
    pub waiting: Option<(String, Option<String>)>,
    pub replacement: Option<Replacement>,
    undo: Vec<u64>,
    pub diff: Option<(String, String, bool)>,
    pub git_args: Value,
    pub confirm: Option<Decision>,
    pub asked: Option<Binding>,
    pub marks: Vec<Location>,
}
pub enum Decision {
    Git(&'static str, Value, String),
    Server(Value, String, bool),
}
pub struct Replacement {
    pub id: u64,
    query: search::Query,
    pub text: String,
    results: Option<search::Results>,
    excluded: search::LeftOut,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Binding(u64, u64, u64, u64);
pub enum Effect {
    Feature(String, String),
    Flow(usize, usize),
    Completion(Binding, Box<lsp::CompletionItem>),
    Propose(Binding, Value),
    Inspect(&'static str, Value),
    Call(&'static str, Value),
}
impl Row {
    pub fn with(mut self, effect: Effect) -> Self {
        self.effect = Some(effect);
        self
    }
}

impl Editor {
    /// Keep the original, read-only list during History -> commit -> patch.
    /// A new query or workspace throws the trail away.
    pub fn remember_review(&mut self, index: usize) {
        if self.work.review_stack.len() >= 2 {
            self.work.review_stack.remove(0);
        }
        self.work
            .review_stack
            .push((self.heading.clone(), std::mem::take(&mut self.rows), index));
    }
    pub fn can_back_review(&self) -> bool {
        self.show_results && self.sidebar && !self.work.review_stack.is_empty()
    }
    pub fn back_review(&mut self) -> bool {
        if !self.can_back_review() {
            return false;
        }
        self.cancel();
        let Some((title, rows, index)) = self.work.review_stack.pop() else {
            return false;
        };
        self.work.diff = None;
        self.work.changes = None;
        self.panel(title, rows);
        self.work.side_focus = Some(index);
        true
    }

    pub fn move_sidebar(&mut self, top: &mut usize, capacity: usize, delta: isize) {
        let count = if self.show_results {
            self.rows.len()
        } else {
            self.tree.len()
        };
        if count == 0 {
            self.work.side_focus = None;
            *top = 0;
            return;
        }
        let index = self
            .work
            .side_focus
            .unwrap_or(*top)
            .saturating_add_signed(delta)
            .min(count - 1);
        self.work.side_focus = Some(index);
        *top = (*top).clamp((index + 1).saturating_sub(capacity.max(1)), index);
    }

    fn place(&self) -> Option<Location> {
        let tab = self.tabs.get(self.current)?;
        Some((tab.path.clone()?, tab.line, tab.column))
    }
    pub fn jump(&mut self, path: &Path, line: u64, column: u64) -> Answer {
        let previous = self.place();
        if !path.as_os_str().is_empty() {
            self.open(path)?;
        }
        self.goto(line, column)?;
        if let Some(location) = previous
            && self.place().as_ref() != Some(&location)
        {
            self.work.back.push(location);
            if self.work.back.len() > 256 {
                self.work.back.remove(0);
            }
            self.work.forward.clear();
        }
        Ok(())
    }
    pub fn navigate(&mut self, forward: bool) -> Answer {
        let previous = self.place();
        let (path, line, column) = if forward {
            self.work.forward.pop()
        } else {
            self.work.back.pop()
        }
        .ok_or("No more locations")?;
        self.open(&path)?;
        self.goto(line, column)?;
        if let Some(at) = previous {
            if forward {
                self.work.back.push(at);
            } else {
                self.work.forward.push(at);
            }
        }
        Ok(())
    }
    pub fn bookmark(&mut self, list: bool) -> Answer {
        if list {
            self.panel(
                "Bookmarks",
                self.work
                    .marks
                    .iter()
                    .map(|(path, line, col)| {
                        Row::new(
                            format!(
                                "{}  ·  {}",
                                path.file_name().unwrap_or_default().to_string_lossy(),
                                line + 1
                            ),
                            path.display().to_string(),
                        )
                        .at(path, *line, *col)
                    })
                    .collect(),
            );
        } else {
            let at = self.place().ok_or("Save this file before bookmarking.")?;
            if let Some(i) = self
                .work
                .marks
                .iter()
                .position(|m| m.0 == at.0 && m.1 == at.1)
            {
                self.work.marks.remove(i);
                self.notice = "Bookmark removed".into();
            } else {
                self.work.marks.push(at);
                self.notice = "Bookmark added".into();
            }
        }
        Ok(())
    }
    pub fn sync_tabs(&mut self) -> Answer {
        for i in 0..self.tabs.len() {
            let info = self.run("doc.info", json!({"view":self.tabs[i].view}))?;
            self.tabs[i].update(&info);
        }
        self.reveal();
        Ok(())
    }
    pub fn query(&self, pattern: &str) -> search::Query {
        search::Query {
            pattern: pattern.into(),
            case_sensitive: self.case_sensitive,
            regex: self.regex,
            whole_word: self.work.whole,
            include: self.work.include.clone(),
            exclude: self.work.exclude.clone(),
        }
    }
    pub fn wait_for_index(&mut self, pattern: &str, replacement: Option<&str>) -> Answer<bool> {
        self.workspace.ok_or("Open a folder first")?;
        let mut waiting = None;
        for id in self.workspace_ids() {
            if self.run("workspace.status", json!({"workspace":id}))?["indexing"] == true {
                waiting = Some(id);
                break;
            }
        }
        let Some(workspace) = waiting else {
            return Ok(false);
        };
        self.cancel();
        self.work.waiting = Some((pattern.to_owned(), replacement.map(str::to_owned)));
        self.job = Some(Job {
            name: "index",
            id: workspace,
        });
        self.panel("Indexing project…", vec![]);
        Ok(true)
    }
    pub fn preview_replace(&mut self, pattern: &str, replacement: &str) -> Answer {
        if self.wait_for_index(pattern, Some(replacement))? {
            return Ok(());
        }
        let query = self.query(pattern);
        let args = self.search_args(&query, Some(replacement))?;
        self.cancel();
        let reply = self.run("search.start", args)?;
        let id = reply["search"].as_u64().ok_or("Could not start search.")?;
        self.work.replacement = Some(Replacement {
            id,
            query,
            text: replacement.into(),
            results: None,
            excluded: search::LeftOut::default(),
        });
        self.job = Some(Job { name: "search", id });
        self.panel("Review replacements…", vec![]);
        Ok(())
    }
    pub fn search_results(&mut self, id: u64, results: search::Results) {
        let review = self.work.replacement.as_mut().filter(|r| r.id == id);
        let mut rows = vec![];
        for file in &results.files {
            let (target, detail) = if self.folders.len() > 1 {
                let Some((i, name)) = drift_shell::window_folders::split(&file.path) else {
                    continue;
                };
                let Some((_, root)) = self.folders.get(i) else {
                    continue;
                };
                (
                    root.join(&name),
                    format!(
                        "{}/{}",
                        root.file_name().unwrap_or_default().to_string_lossy(),
                        name
                    ),
                )
            } else {
                (self.root.join(&file.path), file.path.clone())
            };
            for hit in &file.hits {
                let label = if let Some(new) = &hit.replaced {
                    format!("{}  →  {}", hit.text.trim(), new.trim())
                } else {
                    hit.text.trim().into()
                };
                rows.push(Row::new(label, format!("{}:{}", detail, hit.line + 1)).at(
                    target.clone(),
                    hit.line,
                    hit.column,
                ));
            }
        }
        let mut title = results.summary();
        if let Some(review) = review
            && results.progress.done
            && !results.progress.cancelled
        {
            title = format!("Review · {title}");
            review.results = Some(results);
            self.notice = "Review matches, then use Search → Apply Folder Replacements".into();
        }
        self.panel(title, rows);
    }
    pub fn replace_question(&self) -> Answer<String> {
        let review = self
            .work
            .replacement
            .as_ref()
            .ok_or("Preview replacements first.")?;
        let results = review
            .results
            .as_ref()
            .ok_or("Wait for the search to finish.")?;
        if results.files.is_empty() {
            return Err("No matches to replace.".into());
        }
        let (title, details) = search::replace_question(
            &review.query.pattern,
            &review.text,
            results,
            &review.excluded,
        );
        Ok(format!("{title}\n\n{details}"))
    }
    pub fn apply_replace(&mut self) -> Answer {
        self.replace_question()?;
        let review = self.work.replacement.take().unwrap();
        self.work.undo.clear();
        let mut answers = vec![];
        for (place, workspace) in self.workspace_ids().into_iter().enumerate() {
            let left = if self.folders.len() > 1 {
                review.excluded.of_folder(place)
            } else {
                review.excluded.clone()
            };
            let mut args = review.query.replace(workspace, &review.text, &left);
            args["search"] = json!(review.id);
            match self.run("search.replace", args) {
                Ok(result) => {
                    if let Some(id) = result["undo"].as_u64() {
                        self.work.undo.push(id);
                    }
                    answers.push(result);
                }
                Err(err) => {
                    self.sync_tabs()?;
                    return Err(format!("Stopped after {} folders. {err}", answers.len()));
                }
            }
        }
        let result = search::merged(&answers);
        self.sync_tabs()?;
        let (title, details) = search::replace_outcome(&result);
        self.notice = title.clone();
        self.panel(
            title,
            details
                .into_iter()
                .flat_map(|s| s.lines().map(|l| Row::new(l, "")).collect::<Vec<_>>())
                .collect(),
        );
        Ok(())
    }
    pub fn undo_replace(&mut self) -> Answer {
        if self.work.undo.is_empty() {
            return Err("No folder replacement to undo.".into());
        }
        let mut answers = vec![];
        while let Some(&undo) = self.work.undo.last() {
            answers.push(self.run("search.undo", json!({"undo":undo}))?);
            self.work.undo.pop();
        }
        let result = search::merged(&answers);
        self.sync_tabs()?;
        let (title, details) = search::undo_outcome(&result);
        self.notice = title.clone();
        self.panel(
            title,
            details.into_iter().map(|s| Row::new(s, "")).collect(),
        );
        Ok(())
    }
    pub fn review_diff(&mut self, path: &str, id: &str, staged: bool) {
        self.work.diff = Some((path.into(), id.into(), staged));
    }
    pub fn diff_args(&self, text: &str) -> Answer<Value> {
        let (path, review, _) = self.work.diff.as_ref().ok_or("Open a diff first.")?;
        let mut numbers = text.split_whitespace().map(|word| {
            word.parse::<usize>()
                .ok()
                .and_then(|n| n.checked_sub(1))
                .ok_or("Use positive hunk and line numbers.")
        });
        let hunk = numbers.next().ok_or("Choose a hunk.")??;
        let lines = numbers.collect::<Result<Vec<_>, _>>()?;
        let mut args = json!({"path":path,"review":review,"hunk":hunk});
        if !lines.is_empty() {
            args["lines"] = json!(lines);
        }
        Ok(args)
    }
    pub fn binding(&self) -> Binding {
        let t = self.tab();
        Binding(t.view, t.revision, t.line, t.column)
    }
    fn check_binding(&self, binding: Binding) -> Answer {
        if binding != self.binding() {
            return Err("The document or cursor changed. Request again.".into());
        }
        Ok(())
    }
    pub fn language_answer(&mut self, name: &str, v: &Value) -> Answer {
        let at = self.work.asked.take().unwrap_or_else(|| self.binding());
        match name {
            "lsp.format" => {
                self.sync_tabs()?;
                self.notice = if v["applied"] == true {
                    "Formatted document"
                } else if num(&v["edits"]) == 0 {
                    "Already formatted"
                } else {
                    "The text changed during formatting"
                }
                .into();
                self.show_results = false;
            }
            "lsp.completion" => {
                self.check_binding(at)?;
                let result: lsp::Completions = lsp::read(v).ok_or("Invalid completion list.")?;
                self.panel(
                    "Completions · Click to insert",
                    result
                        .items
                        .into_iter()
                        .map(|item| {
                            Row::new(&item.label, item.detail.clone().unwrap_or_default())
                                .with(Effect::Completion(at, Box::new(item)))
                        })
                        .collect(),
                );
            }
            "lsp.signature_help" => self.panel(
                "Signatures",
                items(&v["signatures"])
                    .iter()
                    .map(|s| Row::new(word(&s["label"]), word(&s["documentation"])))
                    .collect(),
            ),
            "lsp.rename" => {
                self.check_binding(at)?;
                self.propose(v["edit"].clone())?;
            }
            "lsp.code_actions" => {
                self.check_binding(at)?;
                self.panel(
                    "Code actions",
                    items(&v["actions"])
                        .iter()
                        .map(|a| {
                            let row = Row::new(word(&a["title"]), word(&a["kind"]));
                            if a["edit"].is_object() {
                                row.with(Effect::Propose(at, a["edit"].clone()))
                            } else {
                                Row::new(word(&a["title"]), "Requires a server command")
                            }
                        })
                        .collect(),
                );
            }
            "lsp.call_hierarchy" => {
                let mut rows = Vec::new();
                for item in items(&v["items"]) {
                    for (label, command) in [
                        ("Incoming", "lsp.incoming_calls"),
                        ("Outgoing", "lsp.outgoing_calls"),
                    ] {
                        rows.push(
                            Row::new(
                                format!("{label} · {}", word(&item["name"])),
                                word(&item["path"]),
                            )
                            .with(Effect::Call(
                                command,
                                json!({"item":item,"server":item["server"]}),
                            )),
                        );
                    }
                }
                self.panel("Call hierarchy", rows);
            }
            "lsp.incoming_calls" | "lsp.outgoing_calls" => {
                self.panel(
                    "Calls",
                    items(&v["calls"])
                        .iter()
                        .map(|c| {
                            let i = &c["item"];
                            Row::new(word(&i["name"]), word(&i["path"])).at(
                                word(&i["path"]),
                                num(&i["line"]),
                                num(&i["column"]),
                            )
                        })
                        .collect(),
                );
            }
            "lsp.hover" => self.panel(
                "Hover",
                word(&v["text"])
                    .lines()
                    .map(|line| Row::new(line, ""))
                    .collect(),
            ),
            _ => self.panel(
                "Locations",
                lsp::locations(v)
                    .into_iter()
                    .map(|l| {
                        Row::new(
                            l.text.unwrap_or_default(),
                            format!("{}:{}", l.path, l.span.line + 1),
                        )
                        .at(l.path, l.span.line, l.span.column)
                    })
                    .collect(),
            ),
        }
        Ok(())
    }
    fn propose(&mut self, edit: Value) -> Answer {
        if edit.is_null() {
            return Err("No edit returned.".into());
        }
        let mut summary = String::from("Apply the language server changes?\n\n");
        for file in items(&edit["files"]) {
            summary.push_str(&format!(
                "{}   ·   {} edits\n",
                word(&file["path"]),
                items(&file["edits"]).len()
            ));
        }
        if let Some(ops) = edit["operations"].as_array()
            && !ops.is_empty()
        {
            summary.push_str(&edit["operations"].to_string());
        }
        if summary.len() > 6000 {
            return Err("Change is too large to review here.".into());
        }
        self.work.confirm = Some(Decision::Server(edit, summary, false));
        Ok(())
    }
    pub fn server_edit(&mut self, edit: Value, confirmed: bool) -> Answer {
        let data = self.run("lsp.apply", json!({"edit":edit,"confirmed":confirmed}))?;
        if data["asked"].is_object() {
            let question = format!(
                "{}\n{}",
                word(&data["asked"]["message"]),
                word(&data["asked"]["detail"])
            );
            self.work.confirm = Some(Decision::Server(edit, question, true));
        } else {
            self.sync_tabs()?;
            let failed = items(&data["failed"]);
            if !failed.is_empty() {
                self.panel(
                    "Some changes failed",
                    failed
                        .iter()
                        .map(|f| Row::new(word(&f["path"]), word(&f["why"])))
                        .collect(),
                );
            } else {
                self.show_results = false;
                self.notice = "Language server changes applied".into();
            }
        }
        Ok(())
    }
    pub fn effect(&mut self, effect: Effect) -> Answer {
        match effect {
            Effect::Feature(panel, item) => {
                self.feature_choice = Some((panel, item));
                Ok(())
            }
            Effect::Flow(path, step) => self.flow_step(path, step),
            Effect::Completion(at, item) => {
                self.check_binding(at)?;
                let (_, _, line, column) = (at.0, at.1, at.2, at.3);
                let (start, end) = if let Some(span) = item
                    .replace
                    .filter(|s| s.line == line && s.end_line == line)
                {
                    (span.column.min(column), span.end_column.max(column))
                } else {
                    let frame = self
                        .engine
                        .viewport(at.0, line, 1)
                        .ok_or("Missing document")?;
                    let text = frame.lines.first().map(|l| frame.text(l)).unwrap_or("");
                    (lsp::word_start(text, column), column)
                };
                self.goto(line, start)?;
                self.action(
                    "cursor.set",
                    json!({"line":line,"column":end,"extend":true}),
                )?;
                self.insert(&item.insert)?;
                self.show_results = false;
                if !item.extra.is_empty()
                    && let Some(path) = &self.tab().path
                {
                    self.propose(json!({"files":[{"path":path,"edits":item.extra}]}))?;
                }
                Ok(())
            }
            Effect::Propose(at, edit) => {
                self.check_binding(at)?;
                self.propose(edit)
            }
            Effect::Inspect(cmd, args) => self.git(cmd, args),
            Effect::Call(name, args) => {
                let result = self.run(name, args)?;
                self.job = Some(Job {
                    name,
                    id: num(&result["request"]),
                });
                self.panel("Reading calls…", vec![]);
                Ok(())
            }
        }
    }
}
