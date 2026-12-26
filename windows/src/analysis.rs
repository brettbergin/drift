//! The selected possible path and the completed report have the same
//! lifetime as the workspace. A review always uses its fingerprint.
use super::*;
use drift_shell::{flow, flow_console, flow_graph};

impl Editor {
    fn report(&self) -> Answer<&(u64, flow::Progress)> {
        self.work
            .flow
            .as_ref()
            .ok_or_else(|| "Finish tracing call paths first.".into())
    }

    pub fn flow_export(&mut self, format: &str) -> Answer<String> {
        let id = self.report()?.0;
        self.run("flow.export", json!({"flow":id,"format":format}))?["text"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "No report returned.".into())
    }

    pub fn catalog(&mut self) -> Answer {
        let c: flow::Catalog =
            serde_json::from_value(self.run("flow.catalog", json!({"workspace":self.workspace}))?)
                .map_err(|e| e.to_string())?;
        self.panel(
            "What Flow looks for",
            flow::catalog_rows(&c, &[])
                .into_iter()
                .map(|r| Row::new(r.name, r.detail))
                .collect(),
        );
        Ok(())
    }
    pub fn flow_config(&mut self) -> Answer {
        let c: flow_console::Config =
            serde_json::from_value(self.run("flow.config", json!({"workspace":self.workspace}))?)
                .map_err(|e| e.to_string())?;
        let mut rows = vec![];
        if c.exists {
            rows.push(Row::new("Open Flow rules", &c.path).at(self.root.join(&c.path), 0, 0));
        }
        for issue in c
            .problem
            .into_iter()
            .chain(c.reviews.problem)
            .chain(c.problems)
        {
            rows.push(Row::new(issue, "Configuration warning"));
        }
        for rule in c.rules {
            rows.push(Row::new(&rule.name, rule.detail()));
        }
        for r in c.requirements {
            rows.push(Row::new(&r.name, r.sentence()));
        }
        for r in c.reviews.paths {
            rows.push(Row::new(format!("{} · {}", r.verdict, r.title), r.note));
        }
        self.panel(
            format!(
                "Flow rules · {} fine · {} to fix",
                c.reviews.fine, c.reviews.fix
            ),
            rows,
        );
        Ok(())
    }
    pub fn flow_graph(&mut self) -> Answer {
        let g = flow_graph::FlowGraph::new(&self.report()?.1.paths);
        let mut rows = Vec::new();
        if g.nodes.is_empty() {
            return Err("No possible paths in this report.".into());
        }
        for edge in &g.edges {
            let node = &g.nodes[edge.to];
            let mut row = Row::new(
                format!("{} → {}", g.nodes[edge.from].title(), node.title()),
                format!("{} paths · {}", edge.paths, node.place()),
            );
            if let Some(at) = &node.at {
                row = row.at(self.root.join(&node.file), at.line, at.column);
            }
            rows.push(row);
        }
        self.work.graph = Some(g);
        self.work.pan = (0., 0.);
        self.panel("Possible calls", rows);
        self.notice =
            "Choose a function or call · Scroll to pan · Shift for horizontal · Esc to close"
                .into();
        Ok(())
    }
    fn path_at(&self, index: usize) -> Answer<&flow::Path> {
        self.report()?
            .1
            .paths
            .get(index)
            .ok_or_else(|| "Choose a possible path in the report.".into())
    }
    pub fn flow_step(&mut self, path: usize, index: usize) -> Answer {
        let steps = self.path_at(path)?.steps();
        let Some(step) = steps.get(index) else {
            return Err("No step at that position.".into());
        };
        self.jump(&self.root.join(&step.file), step.at.line, step.at.column)?;
        self.work.path = path;
        self.work.step = Some(index);
        self.notice = format!(
            "Path {} · Step {}/{} · {}",
            path + 1,
            index + 1,
            steps.len(),
            step.title
        );
        Ok(())
    }
    pub fn advance(&mut self, back: bool) -> Answer {
        let path = self.work.path;
        let count = self.path_at(path)?.steps().len().max(1);
        let index = match (back, self.work.step) {
            (true, i) => (i.unwrap_or_default() + count - 1) % count,
            (false, Some(i)) => (i + 1) % count,
            _ => 0,
        };
        self.flow_step(path, index)
    }
    pub fn analyze_since(&mut self, revision: &str) -> Answer {
        self.start("flow", "flow.start", "flow", json!({"since":revision}))
    }
    pub fn trace(&mut self, what: &str) -> Answer {
        let args = if what == "since" {
            json!({"since":"HEAD"})
        } else {
            json!({"ask":{"file":crate::assistant::current(self)?,"line":self.tab().line,"column":self.tab().column,"what":what}})
        };
        self.start("flow", "flow.start", "flow", args)
    }
    pub fn review_title(&self) -> Answer<String> {
        if self.work.step.is_none() {
            return Err("Select a step in a completed Flow report.".into());
        }
        Ok(self.path_at(self.work.path)?.title())
    }
    pub fn review_flow(&mut self, verdict: Option<&str>, note: &str, origin: bool) -> Answer {
        let title = self.review_title()?;
        let fingerprint = self
            .path_at(self.work.path)?
            .fingerprint
            .as_ref()
            .ok_or("This path cannot be reviewed.")?;
        if origin {
            let args = json!({"flow":self.report()?.0,"fingerprint":fingerprint});
            return self.start("origin", "flow.origin", "origin", args);
        }
        self.run("flow.review",json!({"workspace":self.workspace,"title":title,"fingerprint":fingerprint,"verdict":verdict,"note":note}))?;
        self.flow_config()
    }
    pub fn mark_flow(&mut self, name: &str, what: &str) -> Answer {
        self.run(
            "flow.mark",
            json!({"workspace":self.workspace,"name":name,"as":what}),
        )?;
        self.flow_config()
    }
    pub(super) fn origin_poll(&mut self, id: u64) -> Answer<bool> {
        let data = self.run("flow.origin_poll", json!({"origin":id}))?;
        let mut rows = Vec::new();
        if let Some(subject) = data["commit"]["subject"].as_str() {
            let commit = &data["commit"]["id"];
            rows.push(
                Row::new(subject, commit.as_str().unwrap_or_default())
                    .with(Effect::Inspect("git.show", json!({"commit":commit}))),
            );
        }
        if data["uncommitted"] == true {
            rows.push(Row::new(
                "Uncommitted changes",
                "Path first appears in the working tree",
            ));
        }
        for p in items(&data["problems"]) {
            rows.push(Row::new(p.as_str().unwrap_or_default(), "History warning"));
        }
        self.panel(format!("Path origin · {} checked", data["checked"]), rows);
        Ok(data["done"] == true || data["cancelled"] == true)
    }
}
#[cfg(windows)]
#[path = "task.rs"]
mod task;
#[cfg(windows)]
pub(super) use task::Console;

impl Editor {
    pub fn servers(&mut self) -> Answer {
        let status = self.run("lsp.status", json!({}))?;
        let servers = self.run("lsp.servers", json!({}))?;
        let mut rows: Vec<_> = drift_shell::lsp::server_lines(
            &status,
            &std::env::var("USERPROFILE").unwrap_or_default(),
        )
        .into_iter()
        .map(|line| Row::new(line.title, line.detail))
        .collect();
        for server in items(&servers["servers"]) {
            let location = server["found"]
                .as_str()
                .or_else(|| server["install"].as_str())
                .unwrap_or("Unavailable on PATH");
            rows.push(Row::new(
                format!("{} · {}", word(&server["title"]), word(&server["name"])),
                location,
            ));
        }
        self.panel("Language servers", rows);
        Ok(())
    }
    pub fn problem(&mut self, back: bool) -> Answer {
        self.problems()?;
        let n = self.rows.len();
        if n == 0 {
            return Err("No diagnostics.".into());
        }
        let i = match (back, self.work.problem) {
            (true, previous) => (previous.unwrap_or_default() + n - 1) % n,
            (false, Some(previous)) => (previous + 1) % n,
            _ => 0,
        };
        self.work.problem = Some(i);
        self.visit(i)?;
        self.notice = format!("{} of {} · {}", i + 1, n, self.rows[i].label);
        Ok(())
    }
    pub fn change(&mut self, back: bool) -> Answer {
        self.repo_path()?;
        self.work.change_back = back;
        self.git("git.track", json!({"doc":self.tab().document}))
    }
    pub fn inspect_capability(&mut self, why: bool) -> Answer {
        let (file, line, column) = (
            crate::assistant::current(self)?,
            self.tab().line,
            self.tab().column,
        );
        self.work.asked_at = json!({"file":file,"line":line,"column":column});
        self.work.pointed = None;
        if why {
            self.start("why", "flow.summary_start", "summary", json!({}))
        } else {
            self.start(
                "point",
                "flow.capabilities_start",
                "capabilities",
                json!({}),
            )
        }
    }
    pub(super) fn poll_capability(&mut self, name: &str, id: u64) -> Answer<bool> {
        use drift_shell::{capabilities, lookalikes};
        let mut args = self.work.asked_at.clone();
        let why = name == "why";
        let data = if why {
            self.run("flow.summary_poll", json!({"summary":id,"limit":1}))?
        } else {
            self.run("flow.capabilities_poll", json!({"capabilities":id}))?
        };
        if data["cancelled"] == true {
            return Ok(true);
        }
        if data["done"] != true {
            self.heading = format!("Reading capabilities · {}/{}", data["read"], data["files"]);
            return Ok(false);
        }
        let mut rows = vec![];
        if why {
            args["summary"] = json!(id);
            let line = num(&args["line"]);
            let answer: capabilities::Why =
                serde_json::from_value(self.run("flow.why", args)?).map_err(|e| e.to_string())?;
            let config: flow_console::Config = serde_json::from_value(
                self.run("flow.config", json!({"workspace":self.workspace}))?,
            )
            .map_err(|e| e.to_string())?;
            let (heading, shown) = capabilities::why_shown(&answer, &config.capabilities, line);
            for entry in shown {
                rows.push(Row::new(entry.heading, ""));
                for step in entry.steps {
                    let mut row = Row::new(step.text, step.file.as_deref().unwrap_or_default());
                    if let (Some(file), Some(line)) = (step.file, step.line) {
                        row = row.at(self.root.join(file), line, 0);
                    }
                    rows.push(row);
                }
            }
            if rows.is_empty() {
                rows.push(Row::new(&heading, ""));
            }
            self.panel(heading, rows);
        } else {
            args["capabilities"] = json!(id);
            let pointed: lookalikes::Pointed =
                serde_json::from_value(self.run("flow.capability_point", args)?)
                    .map_err(|e| e.to_string())?;
            let offer = pointed.offer();
            rows.push(Row::new(&pointed.function.function, offer.looks));
            for fit in offer.fits {
                rows.push(Row::new(fit, "Capability"));
            }
            rows.push(Row::new(offer.lookalikes_heading, "Suggestions only"));
            for other in offer.lookalikes {
                rows.push(Row::new(other.function, &other.file).at(
                    self.root.join(&other.file),
                    other.at.line,
                    other.at.column,
                ));
            }
            self.panel("Function capabilities", rows);
            self.work.pointed = Some(pointed);
        }
        Ok(true)
    }
    pub fn sanction(&mut self, name: &str) -> Answer {
        let pointed = self
            .work
            .pointed
            .as_ref()
            .ok_or("Inspect a function's capabilities first.")?;
        let new = !pointed.fits.iter().any(|fit| fit.name == name);
        let args = pointed.define_args(self.workspace.ok_or("Project closed.")?, name, "", "", new);
        let result = self.run("flow.capability_define", args)?;
        self.work.pointed = None;
        self.notice = drift_shell::lookalikes::defined_said(&result);
        self.flow_config()
    }
}

pub struct Marked {
    pub name: String,
    pub rule: flow_console::Rule,
}
impl Editor {
    pub fn user_marks(&mut self) -> Answer<(String, Vec<Marked>)> {
        let cfg: flow_console::Config =
            serde_json::from_value(self.run("flow.config", json!({"workspace":self.workspace}))?)
                .map_err(|e| e.to_string())?;
        if let Some(why) = cfg.problem {
            return Err(why);
        }
        Ok((
            cfg.version,
            cfg.rules
                .into_iter()
                .filter(flow_console::Rule::is_folders)
                .map(|rule| {
                    let name = rule
                        .name
                        .strip_suffix(" (marked)")
                        .unwrap_or(&rule.name)
                        .to_owned();
                    Marked { name, rule }
                })
                .collect(),
        ))
    }
    pub fn remove_mark(&mut self, marked: &Marked, version: &str) -> Answer {
        let rule = &marked.rule;
        if !rule.is_folders() {
            return Err("Select a project rule.".into());
        }
        let edit = flow_console::remove(&rule.what, &rule.name);
        self.run(
            "flow.config_edit",
            json!({"workspace":self.workspace,"edits":[edit],"version":version}),
        )?;
        self.flow_config()
    }
    pub fn mark_here(&mut self, name: &str, what: &str, kind: Option<&str>) -> Answer {
        let mut args = json!({"workspace":self.workspace,"name":name,"as":what,"kind":kind});
        if kind.is_none() {
            args["defined"] =
                json!({"file":crate::assistant::current(self)?,"line":self.tab().line});
        }
        self.run("flow.mark", args)?;
        self.flow_config()
    }
}

impl Editor {
    pub fn gate_status(&mut self) -> Answer {
        use drift_shell::assertions::{Gate, Seal};
        let id = self.workspace.ok_or("Open a project first.")?;
        let root = self.root.clone();
        self.cancel();
        let (tx, rx) = std::sync::mpsc::channel();
        self.work.status = Some(rx);
        self.job = Some(Job { name: "gate", id });
        self.panel("Reading commit check…", vec![]);
        std::thread::spawn(move || {
            let repo = root.ancestors().any(|d| d.join(".git").exists())
                && drift_gate::git::Repo::discover(&root).is_some();
            let gate = if repo {
                drift_shell::gate_recheck::Answer::of(
                    drift_gate::status::of(&root).map(|status| status.json()),
                )
                .gate
            } else {
                Gate::NoRepository
            };
            let strip = gate.strip();
            let mut rows = vec![Row::new(strip.title, strip.summary.unwrap_or_default())];
            for line in strip.lines.into_iter().chain(strip.unchecked) {
                rows.push(Row::new(line, "Commit check"));
            }
            if repo {
                let seal = match drift_gate::sealing::status_of(&root) {
                    Ok(status) => serde_json::from_value(status.json())
                        .map_or_else(|e| Seal::Failed(e.to_string()), Seal::Status),
                    Err(e) => Seal::Failed(e),
                };
                let strip = seal.strip();
                rows.push(Row::new(strip.title, strip.summary.unwrap_or_default()));
                for line in strip.lines {
                    rows.push(Row::new(line.text, "Seal"));
                }
            }
            let _ = tx.send(rows);
        });
        Ok(())
    }
    pub(super) fn poll_gate(&mut self) -> Answer<bool> {
        use std::sync::mpsc::TryRecvError;
        match self
            .work
            .status
            .as_ref()
            .ok_or("No pending check.")?
            .try_recv()
        {
            Ok(rows) => {
                self.work.status = None;
                self.panel("Commit check and seal", rows);
                Ok(true)
            }
            Err(TryRecvError::Disconnected) => Err("Commit check was interrupted.".into()),
            Err(TryRecvError::Empty) => Ok(false),
        }
    }
}

impl Editor {
    pub fn graph_click(&mut self, x: f64, y: f64) -> Answer<bool> {
        use flow_graph::Layout;
        let Some(graph) = self.work.graph.as_ref() else {
            return Ok(false);
        };
        let (x, y) = (x + self.work.pan.0, y + self.work.pan.1);
        if let Some(i) = Layout::node_at(graph, x, y) {
            let n = &graph.nodes[i];
            let pos = n.at.unwrap_or_default();
            self.jump(&self.root.join(&n.file), pos.line, pos.column)?;
        } else if let Some(i) = Layout::edge_at(graph, x, y, |i| {
            graph
                .trail(self.work.path)
                .is_some_and(|t| t.edges.contains(&i))
        }) && let Some((path, hop)) = graph.hop(i, Some(self.work.path))
        {
            self.flow_step(path, hop + 1)?;
        } else {
            return Ok(false);
        }
        self.work.graph = None;
        Ok(true)
    }
    pub fn pan_graph(&mut self, dx: f64, dy: f64) {
        if let Some(g) = &self.work.graph {
            let (width, height) = flow_graph::Layout::size(g);
            self.work.pan.0 = (self.work.pan.0 + dx).clamp(0., (width - 140.).max(0.));
            self.work.pan.1 = (self.work.pan.1 + dy).clamp(0., (height - 80.).max(0.));
        }
    }

    pub fn gate_folder(&self) -> Answer<PathBuf> {
        self.workspace.ok_or("Open a Git project first.")?;
        let repo = drift_gate::install::repo_at(Some(&self.root))?;
        let root = drift_kernel::real_path(repo.root()).map_err(|e| e.to_string())?;
        if !self.root.starts_with(&root) {
            return Err("The repository is outside this project.".into());
        }
        let git = drift_kernel::real_path(repo.common_dir()?).map_err(|e| e.to_string())?;
        let hooks = drift_gate::install::hooks_dir(&repo)?;
        let normal = git.join("hooks");
        if drift_kernel::real_path(&hooks).unwrap_or_else(|_| hooks.clone()) != normal
            && hooks != normal
            || hooks.symlink_metadata().is_ok_and(|m| !m.is_dir())
        {
            return Err(
                "This repository uses a custom hooks folder. Use drift-check gate directly.".into(),
            );
        }
        Ok(normal)
    }
    pub fn change_gate(&mut self, exe: &Path, install: bool) -> Answer {
        use drift_gate::install;
        self.gate_folder()?;
        let result = if install {
            if !exe.is_absolute() || !exe.is_file() {
                return Err("Missing drift-check.exe beside Drift.".into());
            }
            let program = exe
                .to_str()
                .ok_or("Choose a Unicode installation folder.")?;
            #[cfg(windows)]
            let program = program
                .strip_prefix(r"\\?\")
                .unwrap_or(program)
                .replace('\\', "/");
            install::install_at(&self.root, Path::new(&program), install::Missing::Block)?
        } else {
            install::uninstall_at(&self.root)?
        };
        self.panel(
            "Commit check",
            result.lines().map(|line| Row::new(line, "")).collect(),
        );
        Ok(())
    }
}

pub type FlowChoices = (String, Vec<(String, Value)>);
impl Editor {
    pub fn flow_choices(&mut self) -> Answer<FlowChoices> {
        let c: flow_console::Config =
            serde_json::from_value(self.run("flow.config", json!({"workspace":self.workspace}))?)
                .map_err(|e| e.to_string())?;
        if let Some(problem) = c.problem {
            return Err(problem);
        }
        let mut entries = vec![
            (
                if c.tests {
                    "Exclude tests"
                } else {
                    "Include tests"
                }
                .into(),
                flow_console::tests(!c.tests),
            ),
            (
                if c.servers {
                    "Disable server lookups"
                } else {
                    "Enable server lookups"
                }
                .into(),
                flow_console::servers(!c.servers),
            ),
        ];
        for (key, title, _) in flow_console::BOUNDS {
            let current = c.look.get(key);
            for value in [current.saturating_sub(1), current + 1] {
                if value != current
                    && (flow_console::Bounds::least(key)..=c.most.get(key)).contains(&value)
                {
                    entries.push((
                        format!("{title} · {current} → {value}"),
                        flow_console::look(key, Some(value)),
                    ));
                }
            }
            if c.look_set.contains_key(key) {
                entries.push((
                    format!("Reset {title} · {}", c.usual.get(key)),
                    flow_console::look(key, None),
                ));
            }
        }
        let mut seen = std::collections::HashSet::new();
        for rule in c.rules {
            if seen.insert(rule.name.clone()) {
                entries.push((
                    format!(
                        "{} · {}",
                        if rule.on { "Disable" } else { "Enable" },
                        rule.name
                    ),
                    flow_console::switch(&rule.name, !rule.on),
                ));
            }
        }
        Ok((c.version, entries))
    }
    pub fn flow_change(&mut self, version: &str, edit: &Value) -> Answer {
        self.run(
            "flow.config_edit",
            json!({"workspace":self.workspace,"edits":[edit],"version":version}),
        )?;
        self.flow_saved();
        self.flow_config()
    }
    pub fn check_seal(&self, reviewed: &drift_gate::seal::Files) -> Answer {
        if self.workspace.is_none()
            || self.tabs.iter().any(|t| {
                t.dirty
                    && t.path
                        .as_ref()
                        .is_some_and(|path| path.starts_with(self.root.join(".drift")))
            })
        {
            return Err("Save project rules and review them again first.".into());
        }
        if drift_gate::seal::Files::in_folder(&self.root)? != *reviewed {
            return Err("The rules changed. Review the new version before signing.".into());
        }
        Ok(())
    }
}
