//! Translate asynchronous command answers into navigable sidebar rows.
//! Each window follows one request at a time. No wait commands in the UI.
use super::*;
use drift_shell::{arch, capabilities, flow, git, navigate, outline, search};

impl Editor {
    pub fn panel(&mut self, title: impl Into<String>, rows: Vec<Row>) {
        self.work.side_focus = None;
        self.work.empty_index_visible = false;
        self.heading = title.into();
        self.rows = rows;
        self.show_results = true;
        self.sidebar = true;
    }
    fn project(&self) -> Answer<u64> {
        self.workspace.ok_or_else(|| "Open a folder first".into())
    }
    pub fn find_files(&mut self, query: &str, symbols: bool) -> Answer {
        self.project()?;
        let data = self.run(
            if symbols {
                "symbols.find"
            } else {
                "workspace.find"
            },
            self.folder_query(json!({"query":query,"limit":200})),
        )?;
        if symbols {
            let (list, _) = navigate::folder_symbols(&data, "symbols");
            self.panel(
                "Symbols",
                list.into_iter()
                    .map(|s| {
                        Row::new(&s.name, navigate::symbol_detail(&s)).at(
                            self.folder_root(s.workspace).join(&s.path),
                            s.line,
                            s.column,
                        )
                    })
                    .collect(),
            );
        } else {
            self.panel(
                "Files",
                items(&data["matches"])
                    .iter()
                    .map(|v| {
                        let path = word(&v["path"]);
                        Row::new(
                            Path::new(path)
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy(),
                            path,
                        )
                        .at(
                            self.folder_root(v["workspace"].as_u64()).join(path),
                            0,
                            0,
                        )
                    })
                    .collect(),
            );
        }
        Ok(())
    }
    pub fn outline(&mut self) -> Answer {
        let data = self.action("syntax.outline", json!({}))?;
        let (list, pending) = outline::read(&data);
        let path = self.tab().path.clone().unwrap_or_default();
        self.panel(
            if pending { "Parsing…" } else { "Outline" },
            outline::rows(&list)
                .into_iter()
                .map(|r| Row::new(r.title, r.detail).at(&path, r.position.line, r.position.column))
                .collect(),
        );
        Ok(())
    }
    pub fn cancel(&mut self) {
        if let Some(job) = self.job.take() {
            let (cmd, args) = match job.name {
                "search" => ("search.cancel", json!({"search":job.id})),
                "capabilities" => ("flow.capabilities_cancel", json!({"capabilities":job.id})),
                "flow" => ("flow.cancel", json!({"flow":job.id})),
                "why" => ("flow.summary_cancel", json!({"summary":job.id})),
                "point" => ("flow.capabilities_cancel", json!({"capabilities":job.id})),
                "census" => ("flow.census_cancel", json!({"census":job.id})),
                "origin" => ("flow.origin_cancel", json!({"origin":job.id})),
                "arch" | "repair" => ("arch.cancel", json!({"check":job.id})),
                cmd if cmd.starts_with("git.") => ("git.cancel", json!({"request":job.id})),
                cmd if cmd.starts_with("lsp.") => ("lsp.cancel", json!({"request":job.id})),
                _ => return,
            };
            let _ = self.run(cmd, args);
        }
    }
    pub(super) fn start(
        &mut self,
        name: &'static str,
        command: &str,
        key: &str,
        mut args: Value,
    ) -> Answer {
        if !args["workspaces"].is_array() {
            args["workspace"] = json!(self.project()?);
        }
        if !matches!(name, "git.show" | "git.diff")
            || name == "git.diff" && args["commit"].is_null()
        {
            self.work.review_stack.clear();
        }
        self.cancel();
        if name == "flow" {
            self.work.look_again = None;
            self.work.graph = None;
            self.work.flow = None;
        }
        if matches!(name, "census" | "arch") {
            let workspace = self.project()?;
            let info = self.run("flow.config", json!({"workspace":workspace}))?;
            self.work.scan = Some((workspace, word(&info["version"]).to_owned()));
            if name == "arch" {
                self.work.findings = None;
            } else {
                self.work.ways = None;
            }
        }
        let reply = self.run(command, args)?;
        let id = reply[key].as_u64().ok_or("No request number")?;
        self.job = Some(Job { name, id });
        let progress = match name {
            "git.log" => "Loading history…",
            "git.show" => "Reading commit…",
            "git.diff" => "Loading changes…",
            "arch" => "Checking architecture rules…",
            "search" => "Searching files…",
            "index" => "Indexing project…",
            _ if name.starts_with("git.") => "Running Git…",
            _ => "Working…",
        };
        self.panel(progress, vec![]);
        Ok(())
    }
    pub fn search(&mut self, pattern: &str) -> Answer {
        if self.wait_for_index(pattern, None)? {
            return Ok(());
        }
        let args = self.search_args(&self.query(pattern), None)?;
        self.work.replacement = None;
        self.start("search", "search.start", "search", args)
    }
    pub fn preview_repair(&mut self, index: usize) -> Answer {
        let fingerprint = self
            .rows
            .get(index)
            .and_then(|row| row.repair.clone())
            .ok_or("Recheck rules first.")?;
        let workspace = self.project()?;
        self.cancel();
        let mut data = self.run(
            "arch.start",
            json!({"workspace":workspace,"preview":fingerprint}),
        )?;
        let id = data["check"].as_u64().ok_or("Missing check")?;
        let change: arch::Repair =
            serde_json::from_value(data["preview"].take()).map_err(|e| e.to_string())?;
        let mut plus = Row::new(
            format!("+ {}", change.after),
            "Proposed · right-click to copy",
        );
        plus.proposed = Some(change.after);
        let rows = vec![
            Row::new(
                format!("− {}", change.before),
                format!("{}:{}", change.file, change.line + 1),
            )
            .at(self.root.join(&change.file), change.line, 0),
            plus,
            Row::new(
                change.example,
                format!("Approved · {}:{}", change.approved, change.definition + 1),
            )
            .at(self.root.join(change.approved), change.definition, 0),
            Row::new(
                "Review imports and arguments",
                "No file has changed · Alt+Up to return",
            ),
        ];
        self.remember_review(index);
        self.panel("Checking proposed line…", rows);
        self.job = Some(Job { name: "repair", id });
        Ok(())
    }
    pub fn analyze(&mut self, rules: bool) -> Answer {
        if rules {
            self.start("arch", "arch.start", "check", json!({}))
        } else {
            self.start("flow", "flow.start", "flow", json!({}))
        }
    }
    pub fn capabilities(&mut self) -> Answer {
        self.start(
            "capabilities",
            "flow.capabilities_start",
            "capabilities",
            json!({}),
        )
    }
    pub fn repo_root(&self) -> Answer<&Path> {
        self.root
            .ancestors()
            .find(|dir| dir.join(".git").exists())
            .ok_or_else(|| "Open a folder in a Git repository".into())
    }
    pub fn repo_path(&self) -> Answer<String> {
        let file = self.tab().path.as_deref().ok_or("Save the file first")?;
        let root = self.repo_root()?;
        // Git's work queue uses paths relative to the repository, even
        // when the folder that was opened is a subdirectory.
        if !file.starts_with(&self.root)
            || file
                .ancestors()
                .skip(1)
                .find(|dir| dir.join(".git").exists())
                != Some(root)
        {
            return Err("Open a file in the active project and repository".into());
        }
        Ok(file
            .strip_prefix(root)
            .map_err(|e| e.to_string())?
            .to_str()
            .ok_or("Invalid file name")?
            .replace('\\', "/"))
    }
    pub fn git(&mut self, cmd: &'static str, mut args: Value) -> Answer {
        if !self.options.git {
            return Err("Git is disabled in Settings".into());
        }
        if matches!(cmd, "git.stage" | "git.unstage" | "git.discard") && args["paths"].is_null() {
            args["paths"] = json!([self.repo_path()?]);
        }
        if matches!(
            cmd,
            "git.diff" | "git.blame" | "git.history" | "git.conflicts" | "git.resolve"
        ) && args["path"].is_null()
        {
            args["path"] = json!(self.repo_path()?);
        }
        if matches!(cmd, "git.history" | "git.blame") {
            args["doc"] = json!(self.tab().document);
        }
        if cmd == "git.history" {
            let c = self.action("cursor.list", json!({}))?;
            let primary = &c["cursors"][num(&c["primary"]) as usize];
            let a = num(&primary["anchor"]["line"]);
            let b = num(&primary["head"]["line"]);
            args["start"] = json!(a.min(b));
            args["end"] = json!(a.max(b));
        }
        self.work.git_args = args.clone();
        self.start(cmd, cmd, "request", args)
    }
    fn git_answer(&mut self, cmd: &'static str, data: &Value) -> Answer {
        if let Some((title, prompt)) = git::confirm(data) {
            let mut args = self.work.git_args.clone();
            if args["confirmed"] == true {
                return Err(prompt);
            }
            args["confirmed"] = json!(true);
            self.work.confirm = Some(Decision::Git(cmd, args, format!("{title}\n\n{prompt}")));
            return Ok(());
        }
        let inspect = |id: &str| Effect::Inspect("git.show", json!({"commit":id}));
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        match cmd {
            "git.status" => {
                let status = git::Changes::new(data);
                let mut rows = vec![];
                for (side, list, staged) in [
                    ("Conflict", &status.conflicted, None),
                    ("Staged", &status.staged, Some(true)),
                    ("Working tree", &status.unstaged, Some(false)),
                ] {
                    for file in list {
                        rows.push(
                            Row::new(
                                format!("{}  {}", file.kind.letter(), file.name()),
                                format!("{side}  {}", file.folder()),
                            )
                            .change(staged)
                            .at(
                                Path::new(&status.root).join(&file.path),
                                0,
                                0,
                            ),
                        );
                    }
                }
                self.panel(
                    status
                        .status_summary()
                        .unwrap_or_else(|| "No repository".into()),
                    rows,
                );
                self.work.empty_index_visible = status.repository && status.staged.is_empty();
            }
            "git.log" => self.panel(
                "History",
                git::commits(data)
                    .into_iter()
                    .map(|c| {
                        Row::new(c.subject, format!("{}  {}", git::short(&c.id), c.author))
                            .with(inspect(&c.id))
                    })
                    .collect(),
            ),
            "git.show" => {
                let shown = git::shown(data);
                let mut rows = shown
                    .message
                    .lines()
                    .map(|line| Row::new(line, &shown.commit.author))
                    .collect::<Vec<_>>();
                for (path, kind) in shown.files {
                    rows.push(Row::new(format!("{kind}  {path}"), "Show patch").with(
                        Effect::Inspect("git.diff", json!({"path":path,"commit":shown.commit.id})),
                    ));
                }
                self.panel(format!("Commit {}", git::short(&shown.commit.id)), rows);
            }
            "git.stashes" => self.panel(
                "Stashes",
                git::stashes(data)
                    .into_iter()
                    .map(|s| Row::new(format!("#{}   {}", s.index, s.message), s.detail()))
                    .collect(),
            ),
            "git.tags" => self.panel(
                "Tags",
                git::tags(data)
                    .into_iter()
                    .map(|t| Row::new(&t.name, t.summary(now)).with(inspect(&t.commit)))
                    .collect(),
            ),
            "git.submodules" => self.panel(
                "Submodules",
                git::submodules(data)
                    .into_iter()
                    .map(|m| Row::new(&m.path, m.summary()))
                    .collect(),
            ),
            "git.reflog" => self.panel(
                "Reflog",
                items(&data["entries"])
                    .iter()
                    .map(|r| {
                        Row::new(word(&r["what"]), word(&r["name"]))
                            .with(inspect(word(&r["commit"])))
                    })
                    .collect(),
            ),
            "git.blame" => self.panel(
                "Blame",
                git::blame_runs(data)
                    .into_iter()
                    .map(|b| {
                        let row =
                            Row::new(format!("{}   {}", b.first + 1, b.summary), b.heading(now));
                        if b.committed {
                            row.with(inspect(&b.commit))
                        } else {
                            row
                        }
                    })
                    .collect(),
            ),
            "git.history" => {
                let mut rows = vec![];
                for version in items(&data["versions"]) {
                    let commit = &version["commit"];
                    let row = Row::new(
                        word(&commit["subject"]),
                        format!("{} · {}", word(&version["path"]), num(&version["line"]) + 1),
                    );
                    rows.push(if let Some(id) = commit["id"].as_str() {
                        row.with(inspect(id))
                    } else {
                        row
                    });
                    for line in items(&version["lines"]) {
                        rows.push(Row::new(
                            word(&line["text"]),
                            if line["came"] == true { "Added" } else { "" },
                        ));
                    }
                }
                self.panel("Line history", rows);
            }
            "git.conflicts" => {
                let path = self.repo_root()?.join(word(&self.work.git_args["path"]));
                self.panel(
                    "Conflicts",
                    git::conflicts(data)
                        .into_iter()
                        .map(|c| {
                            Row::new(
                                format!("Line {}", c.start_line + 1),
                                format!("{}  /  {}", c.ours_label, c.theirs_label),
                            )
                            .at(&path, c.start_line, 0)
                        })
                        .collect(),
                );
            }
            "git.branches" => self.panel(
                "Branches",
                git::branches(data)
                    .into_iter()
                    .map(|b| {
                        Row::new(
                            if b.current {
                                format!("● {}", b.name)
                            } else {
                                b.name
                            },
                            b.subject,
                        )
                    })
                    .collect(),
            ),
            "git.worktrees" => self.panel(
                "Worktrees",
                git::worktrees(data)
                    .into_iter()
                    .map(|w| Row::new(w.branch.unwrap_or_default(), w.path))
                    .collect(),
            ),
            "git.diff" => {
                let diff = git::Diff::new(data);
                let mut rows = vec![];
                self.work.diff = None;
                self.work.changes = None;
                if let Some(review) = &diff.review
                    && self.work.git_args["commit"].is_null()
                {
                    self.review_diff(&diff.path, review, self.work.git_args["staged"] == true);
                    self.work.changes = Some(diff.clone());
                }
                let editable = self.work.diff.is_some() && !diff.untracked;
                for (index, h) in diff.hunks.into_iter().enumerate() {
                    rows.push(
                        Row::new(format!("Hunk {}   {}", index + 1, h.header), "")
                            .reviewed(editable.then_some((index, None))),
                    );
                    for (offset, line) in h.lines.into_iter().enumerate() {
                        let prefix = match line.kind {
                            git::LineKind::Context => " ",
                            git::LineKind::Added => "+",
                            git::LineKind::Removed => "-",
                        };
                        rows.push(
                            Row::new(
                                format!("{prefix} {}", line.text),
                                format!("Hunk {} · Line {}", index + 1, offset + 1),
                            )
                            .reviewed(
                                editable.then_some((index, (prefix != " ").then_some(offset))),
                            )
                            .at(
                                self.repo_root()?.join(&diff.path),
                                line.new.unwrap_or(h.new_start).saturating_sub(1),
                                0,
                            ),
                        );
                    }
                }
                self.panel(
                    if diff.untracked {
                        "Untracked file"
                    } else if diff.binary {
                        "Binary file"
                    } else {
                        "Changes"
                    },
                    rows,
                );
            }
            _ => {
                self.work.diff = None;
                if matches!(
                    cmd,
                    "git.switch"
                        | "git.pull"
                        | "git.stash"
                        | "git.stash_pop"
                        | "git.stash_apply"
                        | "git.resolve"
                        | "git.discard"
                        | "git.discard_hunk"
                        | "git.discard_lines"
                ) {
                    self.refresh()?;
                    self.sync_tabs()?;
                    if self.tabs.iter().any(|t| t.path.is_some()) {
                        self.notice =
                            "Working tree updated · Revert to Saved reloads an open tab".into();
                    }
                } else {
                    self.notice = "Git operation completed".into();
                }
                self.git("git.status", json!({}))?;
            }
        }
        Ok(())
    }
    pub fn language(&mut self, name: &'static str) -> Answer {
        self.language_args(name, json!({}))
    }
    pub fn language_args(&mut self, name: &'static str, args: Value) -> Answer {
        self.language_ready(name, args, self.options.get_servers)
    }
    pub(super) fn language_ready(
        &mut self,
        name: &'static str,
        args: Value,
        allow_setup: bool,
    ) -> Answer {
        if !self.language_servers {
            return Err("Language servers are disabled in settings".into());
        }
        let server = self.action("lsp.open", json!({}))?;
        if let Some(problem) = server["problem"].as_str() {
            return Err(problem.into());
        }
        if let Some(program) = server["missing"]["program"].as_str() {
            #[cfg(windows)]
            if allow_setup
                && let Some(provide) =
                    drift_shell::server_supply::Provide::read(&server["missing"]["provide"])
            {
                return self.fetch_server(&server["missing"], provide, name, args);
            }
            #[cfg(not(windows))]
            let _ = allow_setup;
            return Err(format!(
                "Missing server · {program}  {}",
                word(&server["missing"]["install"])
            ));
        }
        if server["server"].is_null() {
            return Err(
                "No language server for this file. Save it and choose a supported language.".into(),
            );
        }
        self.lsp = true;
        if name == "lsp.open" {
            self.notice = format!("Language server · {}", word(&server["server"]["name"]));
            return Ok(());
        }
        self.cancel();
        self.work.asked = Some(self.binding());
        let data = self.action(name, args)?;
        self.job = Some(Job {
            name,
            id: num(&data["request"]),
        });
        self.panel("Language server…", vec![]);
        Ok(())
    }
    pub fn problems(&mut self) -> Answer {
        let data = self.run("lsp.problems", json!({}))?;
        let mut rows = vec![];
        for f in items(&data["files"]) {
            for d in items(&f["diagnostics"]) {
                let path = word(&f["path"]);
                rows.push(Row::new(word(&d["message"]), path).at(
                    path,
                    num(&d["line"]),
                    num(&d["column"]),
                ));
            }
        }
        self.panel("Problems", rows);
        Ok(())
    }
    pub fn poll(&mut self) -> Answer<bool> {
        #[cfg(windows)]
        let mut dirty = self.poll_task()? | self.poll_supply()?;
        #[cfg(not(windows))]
        let mut dirty = false;
        for i in 0..self.tabs.len() {
            if self.tabs[i].loading {
                let v = self.run("doc.loading", json!({"view":self.tabs[i].view}))?;
                self.tabs[i].update(&v["info"]);
                if let Some(problem) = v["failed"].as_str() {
                    self.notice = problem.into()
                }
                dirty = true;
            }
        }
        if self.lsp {
            let events = self.run("lsp.poll", json!({}))?;
            for event in items(&events["events"]) {
                dirty = true;
                if self
                    .job
                    .as_ref()
                    .is_some_and(|j| j.name.starts_with("lsp.") && event["request"] == j.id)
                    && event["type"] == "answer"
                {
                    let name = self.job.take().unwrap().name;
                    if let Some(msg) = event["error"].as_str() {
                        return Err(msg.into());
                    }
                    self.language_answer(name, &event["result"])?;
                }
            }
        }
        if self.job.is_none()
            && let Some((workspace, time)) = self.work.look_again
            && time.elapsed().as_millis() >= 850
        {
            self.work.look_again = None;
            if self.options.auto_look
                && self.workspace == Some(workspace)
                && self.work.flow.is_some()
                && self.work.graph.is_none()
                && (!self.show_results || self.heading.starts_with("Flow ·"))
            {
                self.analyze(false)?;
                return Ok(true);
            }
        }
        let Some(Job { name, id }) = self.job.take() else {
            return Ok(dirty);
        };
        let done = match name {
            "gate" => self.poll_gate()?,
            "why" | "point" => self.poll_capability(name, id)?,
            "tracked" => {
                self.run("git.poll", json!({}))?;
                let answer = self.run("git.lines", json!({"doc":id}))?;
                if answer["current"] != true {
                    false
                } else if id != self.tab().document {
                    return Err("The active document changed.".into());
                } else {
                    let changes = git::line_changes(&answer);
                    if let Some(line) =
                        git::next_change(&changes, self.tab().line, self.work.change_back)
                    {
                        self.goto(line, 0)?;
                    } else {
                        self.notice = "No changes from the index".into();
                    }
                    self.show_results = false;
                    true
                }
            }
            "origin" => self.origin_poll(id)?,
            "census" => self.poll_ways(id)?,
            "index" => {
                if self.run("workspace.status", json!({"workspace":id}))?["indexing"] == true {
                    false
                } else {
                    if let Some((text, replacement)) = self.work.waiting.take() {
                        if let Some(new) = replacement {
                            self.preview_replace(&text, &new)?;
                        } else {
                            self.search(&text)?;
                        }
                    }
                    true
                }
            }
            "search" => {
                let data = self.run("search.poll", json!({"search":id,"after":0}))?;
                let mut results = if self.folders.len() > 1 {
                    search::Results::across(self.folders.len())
                } else {
                    search::Results::default()
                };
                results.take(&data);
                let done = results.progress.done || results.progress.cancelled;
                self.search_results(id, results);
                done
            }
            "capabilities" => {
                let data = self.run("flow.capabilities_poll", json!({"capabilities":id}))?;
                let result: capabilities::Census =
                    serde_json::from_value(data).map_err(|e| e.to_string())?;
                let mut rows = vec![];
                for cap in result.loud() {
                    rows.push(Row::new(cap.heading(), cap.summary()));
                    for way in cap.ways() {
                        rows.push(Row::new(format!("   {}", way.name()), way.where_()).at(
                            self.root.join(&way.file),
                            way.at.line,
                            way.at.column,
                        ));
                    }
                }
                for msg in &result.problems {
                    rows.push(Row::new(msg, "Analysis warning"));
                }
                self.panel(
                    format!(
                        "Capabilities · {} · {}/{} files",
                        result.loud().count(),
                        result.read,
                        result.files
                    ),
                    rows,
                );
                !result.working()
            }
            "flow" => {
                let data = self.run("flow.poll", json!({"flow":id}))?;
                let mut result: flow::Progress =
                    serde_json::from_value(data).map_err(|e| e.to_string())?;
                let mut rows = vec![];
                let mut list = flow::FlowList::default();
                list.set_grouping(self.options.grouping);
                list.update(std::mem::take(&mut result.paths));
                result.paths = list.paths().to_vec();
                let mut headings = list.groups().iter().peekable();
                for (i, path) in result.paths.iter().enumerate() {
                    if headings.peek().is_some_and(|g| g.start == i)
                        && let Some(group) = headings.next()
                    {
                        rows.push(Row::new(&group.key, format!("{} paths", group.count)));
                    }
                    rows.push(
                        Row::new(path.row_title(list.grouping_shown()), path.listed_summary())
                            .with(Effect::Flow(i, 0)),
                    );
                    for (j, step) in path.steps().into_iter().enumerate() {
                        rows.push(
                            Row::new(format!("   {}", step.title), step.place())
                                .with(Effect::Flow(i, j)),
                        );
                    }
                }
                for problem in &result.problems {
                    rows.push(Row::new(problem, "Analysis warning"));
                }
                self.panel(
                    format!(
                        "Flow · {} paths · {}/{} files",
                        result.paths.len(),
                        result.read,
                        result.files
                    ),
                    rows,
                );
                let done = result.done || result.cancelled;
                if result.done && !result.cancelled {
                    self.work.flow = Some((id, result));
                    self.work.path = 0;
                    self.work.step = None;
                }
                done
            }
            "repair" => {
                let data = self.run("arch.poll", json!({"check":id}))?;
                if data["done"] == true {
                    self.heading = arch::verification(&data).into();
                    self.notice.clone_from(&self.heading);
                    true
                } else {
                    self.heading = format!("Checking {} of {} files…", data["read"], data["files"]);
                    false
                }
            }
            "arch" => {
                let data = self.run("arch.poll", json!({"check":id}))?;
                let result: arch::Progress =
                    serde_json::from_value(data).map_err(|e| e.to_string())?;
                let mut rows = vec![];
                for b in &result.broken {
                    let kind = if b.uncertain {
                        "Uncertain"
                    } else if b.accepted {
                        "Accepted"
                    } else {
                        "Finding"
                    };
                    rows.push(
                        Row::new(
                            format!("{kind} · {}", b.requirement),
                            format!("{}:{} {}", b.file, b.at.line + 1, b.said),
                        )
                        .finding(b)
                        .at(
                            self.root.join(&b.file),
                            b.at.line,
                            b.at.column,
                        ),
                    );
                }
                for msg in &result.problems {
                    rows.push(Row::new(msg, "Analysis warning"));
                }
                self.panel(arch::standing(&result), rows);
                if result.done
                    && !result.cancelled
                    && let Some((workspace, version)) = self.work.scan.take()
                {
                    self.work.findings = Some((workspace, version, result));
                    return Ok(true);
                }
                result.done || result.cancelled
            }
            _ if name.starts_with("git.") => {
                let events = self.run("git.poll", json!({}))?;
                let mut ready = false;
                for event in items(&events["events"]) {
                    if event["type"] == "answer" && event["request"] == id {
                        if !event["error"].is_null() {
                            return Err(event["error"]["message"]
                                .as_str()
                                .unwrap_or("Git failed")
                                .into());
                        }
                        if name == "git.track" {
                            self.job = Some(Job {
                                name: "tracked",
                                id: num(&self.work.git_args["doc"]),
                            });
                        } else {
                            self.git_answer(name, &event["result"])?;
                        }
                        ready = true;
                    }
                }
                ready
            }
            _ => false,
        };
        if !done {
            self.job = Some(Job { name, id })
        }
        Ok(true)
    }
}
