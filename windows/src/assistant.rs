//! Assistant protocol shared by the native controls and headless tests.
//! Only an explicit decision can advance a permission boundary.
mod pipe;
use crate::editor::{Answer, Editor};
#[cfg(windows)]
pub use pipe::Pipe;
use serde_json::{Value, json};
use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Idle,
    Busy,
    Send,
    Plan,
    Review,
    Check,
    Run,
    Buffer,
    Write,
    Restore,
    Choice,
    Applying,
}
impl Step {
    pub fn button(self) -> &'static str {
        match self {
            Self::Idle => "Preview",
            Self::Busy => "Working…",
            Self::Applying => "Applying…",
            Self::Send => "Send",
            Self::Plan => "Approve plan",
            Self::Review | Self::Check => "Check",
            Self::Run => "Run make",
            Self::Buffer => "Apply to tabs",
            Self::Write => "Save to disk",
            Self::Restore => "Restore files",
            Self::Choice => "Simulate",
        }
    }
}

fn word(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn items(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

pub fn current(e: &Editor) -> Answer<String> {
    let path = e.tab().path.as_ref().ok_or("Open a file in this folder.")?;
    let path = path
        .strip_prefix(&e.root)
        .ok()
        .and_then(Path::to_str)
        .ok_or("The active file is outside this folder.")?;
    if path.contains(',') || path.trim() != path {
        return Err("Choose a path without commas or surrounding spaces.".into());
    }
    Ok(path.replace('\\', "/"))
}
pub fn selections(e: &mut Editor) -> Answer<Value> {
    let name = if e.tab().path.is_some() {
        current(e)?
    } else {
        "Untitled".into()
    };
    let cursors = e.action("cursor.list", json!({}))?;
    let texts = e.action("doc.selected_text", json!({}))?;
    let mut selected = Vec::new();
    let mut bytes = 0;
    for (cursor, value) in items(&cursors["cursors"]).iter().zip(items(&texts)) {
        let text = word(value);
        if text.is_empty() {
            continue;
        }
        bytes += text.len();
        if selected.len() >= 8 || bytes > 65536 {
            return Err("Select up to eight ranges totaling 64 KiB.".into());
        }
        let line = |key: &str| cursor[key]["line"].as_u64().unwrap_or(0);
        let first = 1 + line("anchor").min(line("head"));
        let last = first + text.lines().count() as u64 - 1;
        selected.push(json!({"path":name,"text":text,"first":first,"last":last}));
    }
    if selected.is_empty() {
        return Err("Select some text first.".into());
    }
    Ok(json!(selected))
}

pub fn context(turns: &[Value]) -> Vec<Value> {
    let mut result = vec![];
    let mut remaining = 24576;
    for turn in turns
        .iter()
        .rev()
        .take_while(|t| t["plain"] == true)
        .take(6)
    {
        let (user, assistant) = (word(&turn["user"]), word(&turn["assistant"]));
        let size = user.len() + assistant.len();
        if size > remaining {
            break;
        }
        remaining -= size;
        result.push(json!({"user":user,"assistant":assistant}));
    }
    result.reverse();
    result
}

pub fn transcript(turns: &[Value]) -> String {
    let mut output = String::new();
    for turn in turns {
        let _ = writeln!(output, "You\n{}\n", word(&turn["user"]));
        if !word(&turn["references"]).is_empty() {
            let _ = writeln!(output, "Context · {}", word(&turn["references"]));
        }
        let _ = writeln!(
            output,
            "Drift   ·   {}\n{}\n",
            word(&turn["model"]),
            word(&turn["assistant"])
        );
    }
    output
}

#[derive(Default)]
pub struct Review {
    pub proposal: drift_shell::review::Preview,
    pub part: usize,
    pub step: Step,
    pub title: String,
    pub page: String,
    pub details: String,
    pub reference: String,
    pub turns: Vec<Value>,
    pub colors: Vec<Vec<CodeRole>>,
    fallback: Option<String>,
    pub chat_id: Value,
    pub handoff: Value,
    pub models: Vec<String>,
    pub rows: Vec<Value>,
    pub more: bool,
    pub sent: bool,
    pub completed: bool,
    pub opened: bool,
    root: PathBuf,
    snapshot: Value,
    workspace: bool,
    pub goal: String,
    paths: Value,
    writing: Vec<(u64, PathBuf)>,
    turn: Value,
    answer_start: usize,
    pub suggestions: Vec<String>,
    count: usize,
    approved: bool,
    project_id: Option<String>,
    reviewed_project: Option<String>,
}
impl Review {
    pub fn needs_project_review(&self, frame: &Value) -> bool {
        let id = frame["project_id"].as_str();
        id.is_some() && id != self.reviewed_project.as_deref()
    }
    pub fn forget_project(&mut self) {
        self.reviewed_project = None;
        self.project_id = None;
        for turn in &mut self.turns {
            turn["plain"] = json!(false);
        }
    }
    pub fn begin(&mut self, e: &mut Editor, draft: &Value) -> Answer {
        if self.step != Step::Idle {
            return Err("Finish or stop the current request first.".into());
        }
        if e.workspace.is_none() {
            return Err("Open a project folder first.".into());
        }
        if !self.root.as_os_str().is_empty() && self.root != e.root {
            *self = Self::default();
        }
        self.root = e.root.clone();
        self.snapshot = Value::Null;
        if matches!(word(&draft["mode"]), "edit" | "agent") {
            if draft["include_source"] != true || word(&draft["path"]).is_empty() {
                return Err("Attach open files and select Committed source.".into());
            }
            let paths = word(&draft["path"])
                .split(',')
                .map(|p| e.root.join(p.trim()))
                .collect::<Vec<_>>();
            self.snapshot = e.run("edit.snapshot", json!({"paths":paths}))?;
        }
        self.workspace = draft["workspace"].is_object();
        self.goal = if self.workspace && draft["workspace"]["rollback"] != true {
            word(&draft["workspace"]["goal"]).to_owned()
        } else {
            String::new()
        };
        self.turn = if draft["mode"] == "ask" {
            json!({"user":draft["prompt"],"model":draft["model"],"provider":draft["provider"],"port":draft["port"],"assistant":"",
            "plain":word(&draft["path"]).is_empty()&&draft["include_source"]!=true&&items(&draft["selections"]).is_empty()&&draft["search_history"]!=true&&draft["handoff"].is_null()})
        } else {
            Value::Null
        };
        self.fallback = items(&draft["selections"])
            .first()
            .and_then(|v| v["path"].as_str())
            .or_else(|| {
                draft["path"]
                    .as_str()
                    .and_then(|s| s.split(',').next())
                    .filter(|s| !s.is_empty())
            })
            .and_then(|s| Path::new(s.trim()).extension()?.to_str())
            .map(str::to_owned)
            .or_else(|| e.tabs.get(e.current).map(|t| t.language.clone()));
        self.step = Step::Busy;
        self.sent = false;
        self.project_id = None;
        self.completed = false;
        self.opened = false;
        self.approved = false;
        self.details.clear();
        self.reference.clear();
        self.writing.clear();
        self.paths = Value::Null;
        self.title = "Preparing request…".into();
        self.suggestions.clear();
        self.pending_turn();
        Ok(())
    }
    fn pending_turn(&mut self) {
        self.page.clear();
        if !self.goal.is_empty() {
            let _ = writeln!(self.page, "You\n{}\n", self.goal);
        }
        if self.turn.is_object() {
            self.page = transcript(&self.turns);
            let _ = writeln!(self.page, "You\n{}\n", word(&self.turn["user"]));
        }
        self.answer_start = self.page.len();
    }
    fn show_sharing(&mut self, frame: &Value) {
        let summary = frame["sharing"].as_str().unwrap_or("this request");
        self.page.insert_str(0, &format!("Share {summary}?\n\n"));
    }

    pub fn streaming(&self) -> bool {
        self.step == Step::Busy && self.turn.is_object() && self.sent
    }
    pub fn switch_workflow(&mut self, mode: &str) {
        if !matches!(mode, "ask" | "agent" | "edit") {
            self.handoff = Value::Null;
        }
        self.suggestions.clear();
    }
    pub fn reply(&mut self, e: &mut Editor, choice: &str) -> Answer<String> {
        if self.root != e.root {
            return Err("Project changed. Start again.".into());
        }
        let choice = choice.trim();
        let mut next = Step::Busy;
        let line = match self.step {
            Step::Plan | Step::Review if !choice.is_empty() => {
                json!({"approve":choice}).to_string()
            }
            Step::Plan => return Err("Enter a plan first.".into()),
            Step::Review => {
                return Err("Choose hunk numbers or file IDs, for example 1 3 F2.".into());
            }
            Step::Choice => {
                let number = choice
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (1..=self.count).contains(n))
                    .ok_or("Enter a listed choice number.")?;
                json!({"choice":number}).to_string()
            }
            Step::Send => {
                self.sent = true;
                if self.turn.is_object() && self.project_id.is_some() {
                    self.reviewed_project = self.project_id.take();
                }
                "send".into()
            }
            Step::Check => "check".into(),
            Step::Run => "run".into(),
            Step::Buffer => {
                self.approved = true;
                next = Step::Applying;
                "apply".into()
            }
            Step::Write | Step::Restore => {
                e.run("edit.snapshot", json!({"paths":self.paths,"disk":true}))?;
                for path in items(&self.paths) {
                    let path = PathBuf::from(word(path));
                    let canonical = drift_kernel::real_path(&path).unwrap_or(path);
                    for t in &e.tabs {
                        if t.path.as_ref() == Some(&canonical) {
                            self.writing.push((t.view, canonical.clone()));
                        }
                    }
                }
                next = Step::Applying;
                if self.step == Step::Write {
                    "apply".into()
                } else {
                    "restore".into()
                }
            }
            _ => return Err("No pending decision.".into()),
        };
        self.step = next;
        self.title = if next == Step::Applying {
            "Applying reviewed changes…"
        } else {
            "Waiting for Drift…"
        }
        .into();
        self.pending_turn();
        self.details.clear();
        Ok(line)
    }

    fn buffers(&mut self, e: &mut Editor, mut edits: Value) -> Answer {
        if !self.approved || self.snapshot.is_null() {
            return Err("This edit was not approved.".into());
        }
        for edit in edits.as_array_mut().ok_or("Missing edit list.")? {
            let path = drift_kernel::real_path(word(&edit["path"]))
                .map_err(|_| "File changed. Preview again.")?;
            edit["path"] = json!(path);
        }
        let changed = e.run(
            "edit.reviewed",
            json!({"snapshot":self.snapshot,"edits":edits}),
        )?;
        for i in 0..e.tabs.len() {
            let info = e.run("doc.info", json!({"view":e.tabs[i].view}))?;
            e.tabs[i].update(&info);
        }
        e.reveal();
        self.handoff = Value::Null;
        self.title = "Applied to open tabs".into();
        self.page = format!(
            "{} file(s) changed. Review the changes and save, or use Undo in each tab.",
            items(&changed).len()
        );
        Ok(())
    }

    fn reload(&mut self, e: &mut Editor) -> Answer {
        for (view, path) in self.writing.drain(..) {
            if let Some(index) = e
                .tabs
                .iter()
                .position(|t| t.view == view && t.path.as_ref() == Some(&path))
            {
                if !path.is_file() || e.tabs[index].dirty {
                    self.page.push_str(
                        "\nAn open tab was kept because it changed or its file was removed.",
                    );
                    continue;
                }
                let info = e.run("doc.reload", json!({"view":view}))?;
                e.tabs[index].update(&info);
            }
        }
        e.refresh()
    }

    fn log(&mut self, log: &Value) {
        if log["action"] == "new" || log["turns"].is_array() {
            self.reviewed_project = None;
        }
        if log["action"] == "new" {
            self.chat_id = log["id"].clone();
            self.turns.clear();
            self.handoff = Value::Null;
            self.opened = true;
            self.title = format!("New chat #{}", self.chat_id);
        } else if log["turns"].is_array() {
            self.title = format!("Chat #{}", log["id"]);
            self.page = transcript(items(&log["turns"]));
            if log["archived"] == true {
                self.chat_id = Value::Null;
                self.turns.clear();
                self.handoff = Value::Null;
                self.title.push_str(" · Archived, read only");
            } else {
                self.turns = items(&log["turns"]).to_vec();
                self.chat_id = log["id"].clone();
                self.handoff = Value::Null;
                self.opened = true;
            }
        } else {
            self.rows = items(&log["rows"]).to_vec();
            self.more = log["more"] == true;
            if matches!(word(&log["action"]), "delete" | "archive") && self.chat_id == log["id"] {
                self.chat_id = Value::Null;
                self.turns.clear();
            }
            self.title = "Saved chats · This project".into();
            self.page = String::new();
            for row in &self.rows {
                let _ = writeln!(
                    self.page,
                    "#{}    {}    ·    {} turns{}\n",
                    row["id"],
                    word(&row["title"]),
                    row["count"],
                    if row["eligible"] == true {
                        "    ·    Eligible for deletion"
                    } else {
                        ""
                    }
                );
            }
            if self.rows.is_empty() {
                self.page = "No matching chats.".into();
            }
        }
    }

    pub fn receive(&mut self, e: &mut Editor, v: Value) -> Answer {
        if !matches!(self.step, Step::Busy | Step::Applying) || self.root != e.root {
            return Err("Unexpected assistant response.".into());
        }
        if let Some(error) = v["error"].as_str() {
            return Err(error.into());
        }
        if v["activity"].is_object() {
            self.title = drift_shell::agent_options::activity_label(&v["activity"]).into();
            return Ok(());
        }
        if v["event"]["usage"].is_object() && self.sent && self.turn.is_object() {
            self.turn["usage"] = v["event"]["usage"].clone();
            return Ok(());
        }
        if let Some(delta) = v["event"]["text"].as_str() {
            if self.turn.is_null() || !self.sent {
                return Err("Unexpected reply.".into());
            }
            if self.page.len() == self.answer_start {
                if delta.trim().is_empty() {
                    return Ok(());
                }
                let _ = writeln!(self.page, "Drift   ·   {}", word(&self.turn["model"]));
                self.answer_start = self.page.len();
            }
            self.page.push_str(delta);
            self.title = "Receiving reply…".into();
            return Ok(());
        }
        self.details.clear();
        self.reference.clear();
        self.step = Step::Idle;
        if let Some(text) = v["preview"].as_str() {
            self.step = Step::Send;
            self.project_id = v["project_id"].as_str().map(str::to_owned);
            self.title = if v["project_reference"].is_string() {
                "Review project excerpts before sharing"
            } else {
                "Review what will be shared"
            }
            .into();
            self.show_sharing(&v);
            self.details = text.to_owned();
            if let Some(reference) = v["reference"].as_str().filter(|s| !s.is_empty()) {
                self.reference = format!("Local copy · {}\n\n{reference}", word(&v["path"]));
            }
            if self.turn.is_object() {
                let labels = [word(&v["path"]), word(&v["project_reference"])];
                self.turn["references"] = json!(
                    labels
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
            if !v["rule_reference"].is_null() && self.turn.is_object() {
                self.turn["plain"] = json!(false);
            }
        } else if let Some(text) = v["plan"].as_str() {
            self.step = Step::Plan;
            self.title = "Edit this local plan before approval".into();
            self.page = text.into();
        } else if v["handoff"].is_string() {
            self.title = "Plan approved · Preview a follow-up in Ask".into();
            self.page = word(&v["handoff"]).into();
            self.handoff = v;
        } else if let Some(text) = v["review"].as_str() {
            if self.snapshot.is_null() || !self.sent {
                return Err("Unexpected edit.".into());
            }
            self.step = Step::Review;
            self.proposal = drift_shell::review::Preview::read(&v);
            self.part = 0;
            self.title = "Review changes · Choose hunks or files below".into();
            self.page = text.into();
        } else if let Some(text) = v["checked"].as_str() {
            if self.snapshot.is_null() || !self.sent {
                return Err("Unexpected check.".into());
            }
            self.step = Step::Buffer;
            self.title = "Checks passed · Apply in memory?".into();
            self.page = text.into();
        } else if v["edits"].is_array() {
            self.buffers(e, v["edits"].clone())?;
        } else if v["event"] == "done" && self.sent && self.turn.is_object() {
            if v["truncated"] == true {
                self.turn["plain"] = json!(false);
            }
            let answer = self
                .page
                .get(self.answer_start..)
                .filter(|s| !s.trim().is_empty())
                .ok_or("The provider returned an empty answer.")?;
            self.colors.resize_with(self.turns.len(), Vec::new);
            self.colors
                .push(code_roles(e, answer, self.fallback.as_deref()));
            self.turn["assistant"] = json!(answer);
            self.turns.push(self.turn.take());
            if v["chat_id"].is_number() {
                self.chat_id = v["chat_id"].clone();
            }
            self.title = if v["unsaved"] == true {
                "Reply received · History could not be saved".into()
            } else if !v["chat_id"].is_null() {
                format!("Saved · Chat #{}", v["chat_id"])
            } else {
                "Reply received".into()
            };
            self.page = transcript(&self.turns);
            self.handoff = Value::Null;
            self.completed = true;
        } else if v["live"].is_object() {
            let live = &v["live"];
            self.step = Step::Busy;
            self.title = format!("{}  ·  {}", word(&live["kind"]), word(&live["path"]));
            self.page = live["note"]
                .as_str()
                .map(|n| format!("{n}\n\n"))
                .unwrap_or_default();
            for row in items(&live["rows"]) {
                let _ = writeln!(
                    self.page,
                    "{:>5}  {}  {}",
                    row[0],
                    word(&row[1]),
                    word(&row[2])
                );
            }
        } else if v["models"].is_array() || v["suggestions"].is_array() {
            let models = v["models"].is_array();
            let entries = items(if models {
                &v["models"]
            } else {
                &v["suggestions"]
            })
            .iter()
            .filter_map(Value::as_str)
            .map(String::from)
            .collect::<Vec<_>>();
            self.title = if models {
                "Choose or type a model"
            } else {
                "Suggested paths · Add to the files field"
            }
            .into();
            self.page = entries.join("\n");
            if models {
                self.models = entries;
            } else {
                self.suggestions = entries;
            }
        } else if v["report"].is_string() {
            self.title = "Review local rule candidates".into();
            self.page = word(&v["report"]).into();
            self.count = items(&v["choices"]).len();
            if self.count > 0 {
                self.step = Step::Choice;
            }
        } else if v["proposal"].is_string() {
            self.title = "Proposed architecture rule · No files changed".into();
            self.page = format!("{}\n\n{}", word(&v["proposal"]), word(&v["written"]));
        } else if v["log"].is_object() {
            self.log(&v["log"]);
            if self.opened {
                self.colors = self
                    .turns
                    .iter()
                    .map(|turn| code_roles(e, word(&turn["assistant"]), None))
                    .collect();
            }
        } else if v["stored"] == true {
            self.title = "API key saved in Windows Credential Manager".into();
        } else if v["repository"] == "ready" {
            self.title = "Git checkout ready".into();
        } else if self.workspace {
            self.step = match word(&v["action"]) {
                "working" => Step::Busy,
                "send" => Step::Send,
                "check" => Step::Check,
                "run" => Step::Run,
                "apply" => Step::Write,
                "restore" => Step::Restore,
                "done" => Step::Idle,
                _ => return Err("Unknown workspace request.".into()),
            };
            self.paths = v["paths"].clone();
            self.title = word(&v["title"]).into();
            self.pending_turn();
            if self.step == Step::Send {
                self.show_sharing(&v);
            } else if self.step != Step::Busy {
                self.page.push_str(word(&v["workspace"]));
            }
            self.details = word(&v["details"]).into();
            if self.step == Step::Idle && !self.writing.is_empty() {
                self.reload(e)?;
            } else if self.step == Step::Idle {
                e.refresh()?;
            }
        } else {
            return Err("Unrecognized assistant response.".into());
        }
        Ok(())
    }
}
pub fn same_model(turns: &[Value], provider: &str, port: Option<&str>, model: &str) -> Vec<Value> {
    let first = turns
        .iter()
        .rposition(|t| {
            t["provider"] != provider || t["model"] != model || t["port"].as_str() != port
        })
        .map_or(0, |i| i + 1);
    context(&turns[first..])
}
pub fn attach(saved: &mut Vec<Value>, e: &mut Editor) -> Answer {
    let extra = selections(e)?;
    let all = saved.iter().chain(items(&extra));
    if all.clone().count() > 8 || all.map(|s| word(&s["text"]).len()).sum::<usize>() > 65536 {
        return Err("Select up to eight ranges totaling 64 KiB.".into());
    }
    saved.extend(items(&extra).iter().cloned());
    Ok(())
}

type CodeRole = (usize, usize, &'static str);
/// RichEdit uses UTF-16 offsets into the rendered text. Each block gets a
/// short-lived kernel document, never a view in the editor's tab list.
pub fn code_roles(e: &mut Editor, answer: &str, fallback: Option<&str>) -> Vec<CodeRole> {
    use drift_shell::markdown::{LanguageNames, Style, pack_for_fence, styled};
    let body = styled(answer);
    if !body.runs.iter().any(|r| matches!(r.style, Style::Block(_))) {
        return vec![];
    }
    let Ok(data) = e.run("syntax.languages", json!({})) else {
        return vec![];
    };
    let languages = items(&data["languages"])
        .iter()
        .map(|v| LanguageNames {
            name: word(&v["name"]).to_owned(),
            names: items(&v["names"])
                .iter()
                .map(|v| word(v).to_owned())
                .collect(),
        })
        .collect::<Vec<_>>();
    let mut positions = body.text.char_indices().map(|c| c.0).collect::<Vec<_>>();
    positions.push(body.text.len());
    let mut budget = 32768;
    let mut results = vec![];
    let roles = drift_kernel::roles();
    for run in body
        .runs
        .iter()
        .filter(|r| matches!(&r.style, Style::Block(_)))
        .take(24)
    {
        let Style::Block(hint) = &run.style else {
            continue;
        };
        let Some(pack) = pack_for_fence(hint.as_deref().or(fallback), &languages) else {
            continue;
        };
        let (Some(&a), Some(&b)) = (positions.get(run.start), positions.get(run.end)) else {
            continue;
        };
        let code = &body.text[a..b];
        if code.len() > budget {
            break;
        }
        budget -= code.len();
        let Ok(temp) = e.run("doc.new", json!({"text":code})) else {
            continue;
        };
        let view = temp["view"].as_u64().unwrap_or_default();
        if e.run("doc.set_language", json!({"view":view,"language":pack}))
            .is_ok()
            && e.run("syntax.wait", json!({"view":view})).is_ok()
            && let Some(v) = e.engine.viewport(view, 0, code.split('\n').count() as u32)
        {
            let mut start = body.text[..a].encode_utf16().count();
            for line in &v.lines {
                for span in v.styles(line) {
                    if let Some(&role) = roles.get(span.role as usize)
                        && role != "plain"
                        && span.end > span.start
                    {
                        results.push((
                            start + span.start as usize,
                            start + span.end as usize,
                            role,
                        ));
                    }
                }
                start += v.text(line).encode_utf16().count() + 1;
            }
        }
        let _ = e.run("doc.close", json!({"view":view}));
    }
    results
}

// Windows run in separate processes. Only a change in the active recipient
// should cancel a conversation. The local port is irrelevant while hosted.
#[derive(Clone)]
pub struct Service {
    pub provider: String,
    pub port: String,
}
impl Service {
    pub fn read(e: &mut Editor) -> Answer<Self> {
        let mut get = |name: &str| -> Answer<Value> {
            Ok(e.run("config.get", json!({"kind":"setting","name":name}))?["value"].clone())
        };
        let provider = get("ai.provider")?;
        let port = get("ai.local_port")?
            .as_u64()
            .filter(|p| (1..=65535).contains(p))
            .unwrap_or(1234);
        Ok(Self {
            provider: word(&provider).to_owned(),
            port: port.to_string(),
        })
    }
    pub fn changed(&self, next: &Self) -> bool {
        self.provider != next.provider || (next.provider == "local" && self.port != next.port)
    }
}

/// Editor zoom scales the 15px default at 96 DPI, independently of monitor DPI.
pub fn chat_font_height(size: f32, dpi: i32) -> i32 {
    (15. * crate::editor::ui_scale(size, dpi as f32)).round() as i32
}

/// The dock uses the full width only when there is no room for an editor.
pub fn dock_width(pixels: i32, dpi: i32, requested: i32) -> i32 {
    let room = pixels - 360 * dpi / 96;
    if room < 400 * dpi / 96 {
        pixels
    } else {
        (requested.clamp(400, 760) * dpi / 96).min(room)
    }
}

/// Top of the prompt in a compact assistant after reserving both toolbars.
pub fn prompt_top(height: i32, output: i32, input: i32) -> i32 {
    // Leave two lines and a hint even when the form has to scroll.
    (height - 74 - input).max(output + 80)
}
