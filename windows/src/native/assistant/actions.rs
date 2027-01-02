use super::*;
use windows::Win32::UI::Controls::{EM_GETFIRSTVISIBLELINE, EM_LINESCROLL};

impl Assistant {
    pub(in crate::native) fn applying(&self) -> bool {
        self.review.step == Step::Applying
    }
    pub(super) fn hide(&mut self) {
        if self.applying() {
            return;
        }
        if self.signing_in {
            self.stop("GitHub sign-in cancelled.");
        }
        self.set(Secret, "");
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            if let Ok(owner) = GetParent(self.hwnd) {
                let _ = SetFocus(Some(owner));
            }
        }
    }
    pub(super) fn show_service(&self) {
        self.select(
            Provider,
            SERVICES
                .iter()
                .position(|s| self.service_settings.provider == *s)
                .unwrap_or(0),
        );
        self.set(Port, &self.service_settings.port);
    }
    fn sync_service(&mut self, e: &mut Editor) -> bool {
        self.polled = std::time::Instant::now();
        if !e.config || self.applying() {
            return false;
        }
        let Ok(next) = Service::read(e) else {
            return false;
        };
        let port_changed = self.service_settings.port != next.port;
        let changed = self.service_settings.changed(&next);
        self.service_settings = next;
        if changed {
            self.stop("Service changed");
            self.reset();
            self.show_service();
            self.fill(Model, &[]);
            self.review.title =
                "Provider settings changed in another window. Choose a model to start again."
                    .into();
            self.render();
        } else if port_changed {
            self.set(Port, &self.service_settings.port);
        }
        changed
    }
    fn stop(&mut self, note: &str) {
        self.signing_in = false;
        if self.pending() && !self.review.goal.is_empty() {
            self.set(Prompt, &self.review.goal);
        }
        if let Some(pipe) = self.pipe.take() {
            let _ = pipe.send("stop".into());
        }
        self.review.step = Step::Idle;
        self.review.title = note.into();
        self.review.details.clear();
        self.review.reference.clear();
        self.last_request.clear();
        self.inspecting = None;
        self.render();
    }
    pub(super) fn error(&mut self, why: &str) {
        self.set(Status, why);
    }
    fn reset(&mut self) {
        self.review = Review::default();
        self.drafts = Default::default();
        self.attachments.clear();
        self.last_request.clear();
        self.conversation = false;
        self.inspecting = None;
        for id in [Files, Prompt, Choice, Secret, Query] {
            self.set(id, "");
        }
        for id in [Save, Selection, Source, Recall, Repair, Archived] {
            self.check(id, false);
        }
        self.select(Access, 0);
        self.select(Task, 0);
        self.offset = 0;
        self.review.title = "New chat · No files attached".into();
    }
    pub(super) fn mode_changed(&mut self, e: &mut Editor) -> Answer {
        let mode = self.index(Mode);
        if self.last_mode != mode {
            self.set(Secret, "");
            self.check(Selection, false);
            self.check(Source, matches!(mode, 2 | 3));
            if self.review.handoff.is_null() || !matches!(mode, 0 | 2 | 3) {
                self.drafts[self.last_mode] = (self.text(Prompt), self.text(Files));
                self.set(Prompt, &self.drafts[mode].0);
                self.set(Files, &self.drafts[mode].1);
            }
            self.review.switch_workflow(match mode {
                0 => "ask",
                2 => "edit",
                3 => "agent",
                _ => "other",
            });
            self.last_mode = mode;
            self.inspecting = None;
            self.conversation = mode == 0;
            self.review.page = if mode == 0 {
                assistant::transcript(&self.review.turns)
            } else {
                String::new()
            };
            self.review.title = HINTS[mode].into();
        }
        if matches!(mode, 1..=3)
            && self.review.handoff.is_null()
            && self.text(Files).is_empty()
            && let Ok(path) = assistant::current(e)
        {
            self.set(Files, &path);
        }
        self.render();
        if mode == 6 {
            self.offset = 0;
            self.begin(e, Search)?;
        }
        Ok(())
    }
    pub(super) fn attach(&mut self, e: &mut Editor) -> Answer {
        assistant::attach(&mut self.attachments, e)?;
        self.excerpts();
        Ok(())
    }
    fn excerpts(&self) {
        let names: Vec<_> = self
            .attachments
            .iter()
            .map(|item| {
                format!(
                    "{}   ·   Lines {}–{}",
                    item["path"].as_str().unwrap_or("Untitled"),
                    item["first"],
                    item["last"]
                )
            })
            .collect();
        self.fill(
            Excerpts,
            &names.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        if !names.is_empty() {
            self.select(Excerpts, names.len() - 1);
        }
        self.layout();
    }
    fn service(&self) -> &'static str {
        SERVICES[self.index(Provider)]
    }
    fn log(&self, action: &str, id: &Value) -> Value {
        json!({"log":{"action":action,"query":self.text(Query),"archived":self.checked(Archived),
            "offset":self.offset,"id":id,"confirmed":action=="delete"}})
    }
    fn request(&self, id: Id) -> Answer<Value> {
        let mode = self.index(Mode);
        let provider = self.service();
        let port = (provider == "local").then(|| self.text(Port));
        let model = self.text(Model).trim().to_owned();
        let prompt = self.text(Prompt);
        let path = self.text(Files).trim().replace('\\', "/");
        match id {
            New => return Ok(self.log("new", &Value::Null)),
            Refresh => return Ok(json!({"repository_status":true})),
            Login if provider == "copilot" => return Ok(json!({"copilot_login":true})),
            Load => return Ok(json!({"list_models":provider,"port":port})),
            Suggest => return Ok(json!({"suggest":prompt})),
            Search => return Ok(self.log("list", &Value::Null)),
            Archive | Delete | Open => {
                let row = self
                    .review
                    .rows
                    .get(self.index(Chat))
                    .ok_or("Select a saved chat.")?;
                let action = match id {
                    Open => "open",
                    Archive if self.checked(Archived) => "restore",
                    Archive => "archive",
                    _ => "delete",
                };
                return Ok(self.log(action, &row["id"]));
            }
            UndoTask => (),
            _ if mode == 7 => {
                if !matches!(provider, "anthropic" | "openai") {
                    return Err("Choose Anthropic or OpenAI first.".into());
                }
                let key = self.text(Secret);
                self.set(Secret, "");
                if key.trim().is_empty() {
                    return Err("Enter a key first.".into());
                }
                return Ok(json!({"save_key":provider,"key":key.trim()}));
            }
            _ if mode == 5 => {
                return Ok(
                    json!({"rules":{"goal":prompt,"path":path,"provider":provider,"model":model,"port":port}}),
                );
            }
            _ if mode == 6 => return Ok(self.log("list", &Value::Null)),
            _ if prompt.trim().is_empty() => return Err("Enter a question or goal first.".into()),
            _ if mode != 1 && model.is_empty() => {
                return Err("Load models or type a model name first.".into());
            }
            _ => (),
        }
        if mode == 4 {
            return Ok(
                json!({"workspace":{"activity":true,"project_context":self.checked(ProjectContext),"goal":prompt,"scope":path,"access":(["read","edit","manage"][self.index(Access)]),
                "task":(["","build","test","lint"][self.index(Task)]),"repair":self.checked(Repair),
                "rollback":id==UndoTask,"provider":provider,"model":model,"port":port}}),
            );
        }
        let plain = mode == 0 && self.review.handoff.is_null();
        let selections = if plain {
            json!(self.attachments)
        } else {
            json!([])
        };
        let save = plain && self.checked(Save);
        let history = if plain {
            assistant::same_model(&self.review.turns, provider, port.as_deref(), &model)
        } else {
            vec![]
        };
        Ok(
            json!({"activity":true,"mode":(["ask","plan","edit","agent"][mode]),"provider":provider,"model":model,"port":port,
            "prompt":prompt,"project_context":self.checked(ProjectContext),"path":path,"include_source":self.checked(Source),"live":true,"selections":selections,
            "save_chat":save,"chat_id":if save{self.review.chat_id.clone()}else{Value::Null},
            "history":history,"search_history":plain&&self.checked(Recall),"handoff":self.review.handoff}),
        )
    }
    pub(super) fn begin(&mut self, e: &mut Editor, id: Id) -> Answer {
        if self.folder != e.root {
            return Err("Project changed. Reopen the assistant.".into());
        }
        if self.sync_service(e) {
            return Ok(());
        }
        let port = self.text(Port);
        if self.service() == "local" && port != self.service_settings.port {
            let value = port
                .parse::<u16>()
                .ok()
                .filter(|p| *p > 0)
                .ok_or("Use port 1 to 65535.")?;
            e.setting("ai.local_port", json!(value))?;
            self.service_settings.port = value.to_string();
            self.set(Port, &self.service_settings.port);
            self.reset();
            self.fill(Model, &[]);
            self.render();
            if id != Load {
                return Err("Port changed. Reload models and start a new chat.".into());
            }
        }
        let request = self.request(id)?;
        if request.to_string().len() >= 262144 {
            return Err("Shorten the request to fit within 256 KiB.".into());
        }
        self.review.begin(e, &request)?;
        self.signing_in = id == Login;
        self.conversation = false;
        self.direct = id == SendNow && request["mode"] == "ask" && self.review.handoff.is_null();
        self.started = std::time::Instant::now();
        self.elapsed = 0;
        match Pipe::start(&self.folder, &request) {
            Ok(pipe) => self.pipe = Some(pipe),
            Err(error) => {
                self.stop(&error);
                return Err(error);
            }
        }
        if !self.review.goal.is_empty() {
            self.expanded = false;
            self.set(Prompt, "");
        }
        self.set(Choice, "");
        self.inspecting = None;
        self.render();
        Ok(())
    }
    pub(super) fn click(&mut self, e: &mut Editor, which: usize, code: u32) -> Answer {
        let is = |id: Id| id as usize == which;
        if (is(Files) && code == EN_CHANGE) || ((is(Source) || is(Recall)) && code == BN_CLICKED) {
            self.scope();
        }
        if code == BN_CLICKED {
            if is(BackEditor) {
                self.hide();
                return Ok(());
            }
            if is(SizeDock) {
                e.assistant_width = match e.assistant_width {
                    0..=440 => 500,
                    441..=600 => 700,
                    _ => 420,
                };
                return Ok(());
            }
            if is(ContextOptions) {
                self.expanded = !self.expanded;
                self.render();
                return Ok(());
            }
            if is(Go) || is(SendNow) {
                self.expanded = false;
            }
        }

        if self.review.step == Step::Review && !self.review.proposal.parts.is_empty() {
            if is(Parts) && code == CBN_SELCHANGE {
                self.review.part = self.index(Parts);
                self.render();
                return Ok(());
            }
            if code == BN_CLICKED
                && [AcceptHunk, RejectHunk, AcceptFile, RejectFile]
                    .into_iter()
                    .any(is)
            {
                self.review.proposal.decide(
                    self.review.part,
                    is(AcceptFile) || is(RejectFile),
                    is(AcceptFile) || is(AcceptHunk),
                );
                self.render();
                return Ok(());
            }
        }
        if self.review.step == Step::Idle && code == CBN_SELCHANGE {
            if is(Mode) {
                return self.mode_changed(e);
            }
            if is(Provider) {
                self.reset();
                self.fill(Model, &[]);
                if let Err(err) = e.setting("ai.provider", json!(self.service())) {
                    self.show_service();
                    self.render();
                    return Err(err);
                }
                self.service_settings.provider = self.service().to_owned();
                self.render();
            } else if is(Chat) {
                self.render();
            }
            return Ok(());
        }
        if code != BN_CLICKED {
            return Ok(());
        }
        if is(ProjectContext) && self.review.step == Step::Idle {
            self.review.forget_project();
            self.review.title = if self.checked(ProjectContext) {
                "Choose Preview, then View request to inspect committed excerpts."
            } else {
                "Automatic excerpts off. Explicit attachments still apply."
            }
            .into();
            self.render();
            return Ok(());
        }
        if is(Hide) {
            self.hide();
            return Ok(());
        }
        if is(Stop) && !self.applying() {
            self.stop("Request stopped.");
            return Ok(());
        }
        if is(Latest) {
            self.latest();
            return Ok(());
        }
        if is(Details) || is(FilePreview) {
            let control = if is(Details) { Details } else { FilePreview };
            self.inspecting = (self.inspecting != Some(control)).then_some(control);
            self.render();
            return Ok(());
        }
        if is(New) && !self.applying() {
            if self.pending() {
                self.stop("Starting a new chat…");
            }
            return self.begin(e, New);
        }
        if self.review.step != Step::Idle {
            if is(Go) && self.sync_service(e) {
                return Ok(());
            }
            if is(Go) && !matches!(self.review.step, Step::Busy | Step::Applying) {
                let value = if self.review.step == Step::Plan {
                    self.text(Output)
                } else if self.review.step == Step::Review && !self.review.proposal.parts.is_empty()
                {
                    self.review.proposal.choice()
                } else {
                    self.text(Choice)
                };
                let line = self.review.reply(e, &value)?;
                if let Err(err) = self
                    .pipe
                    .as_ref()
                    .ok_or("Assistant disconnected.")?
                    .send(line)
                {
                    self.stop(&err);
                    return Err(err);
                }
                self.inspecting = None;
                self.render();
            }
            return Ok(());
        }
        if is(Retry) || is(CopyReply) {
            let turn = self.review.turns.last().ok_or("Ask a question first.")?;
            if is(Retry) {
                self.set(Prompt, turn["user"].as_str().unwrap_or(""));
                self.focus();
            } else {
                clipboard(self.hwnd, Some(turn["assistant"].as_str().unwrap_or("")))?;
                self.set(Status, "Reply copied as Markdown.");
            }
            return Ok(());
        }
        if is(Selection) {
            return self.attach(e);
        }
        if is(Remove) {
            let index = self.index(Excerpts);
            if index < self.attachments.len() {
                self.attachments.remove(index);
            }
            self.excerpts();
            return Ok(());
        }
        if is(SendNow) {
            return self.begin(e, SendNow);
        }
        if is(Key) {
            self.select(Mode, 7);
            self.mode_changed(e)?;
            self.focus();
        } else if is(Attach) || is(AddMatch) {
            let path = if is(AddMatch) {
                self.review
                    .suggestions
                    .get(self.index(Matches))
                    .ok_or("Select a file first.")?
                    .clone()
            } else {
                assistant::current(e)?
            };
            if path.contains(',') {
                return Err(
                    "Files with commas cannot be attached by path. Attach a selection instead."
                        .into(),
                );
            }
            let mut files = self.text(Files);
            if self.index(Mode) >= 4 || files.trim().is_empty() {
                files = path;
            } else if !files.split(',').any(|s| s.trim() == path) {
                if files.split(',').count() >= 8 {
                    return Err("Attach up to eight files.".into());
                }
                files.push_str(", ");
                files.push_str(&path);
            }
            self.set(Files, &files);
        } else if is(Archived) || is(Search) || is(Next) || is(Previous) {
            self.offset = if is(Next) {
                self.offset + 5
            } else if is(Previous) {
                self.offset.saturating_sub(5)
            } else {
                0
            };
            self.begin(e, Search)?;
        } else {
            for id in [
                Go, Load, Login, Suggest, UndoTask, Delete, Open, Archive, Refresh,
            ] {
                if !is(id) {
                    continue;
                }
                if id == Delete {
                    let Some(row) = self
                        .review
                        .rows
                        .get(self.index(Chat))
                        .filter(|r| r["eligible"] == true)
                    else {
                        return Err(
                            "Only archived chats untouched for seven days can be deleted.".into(),
                        );
                    };
                    if unsafe {
                        MessageBoxW(
                            Some(self.hwnd),
                            &HSTRING::from(format!("Permanently delete chat #{}?", row["id"])),
                            w!("Drift"),
                            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
                        )
                    } != IDYES
                    {
                        return Ok(());
                    }
                }
                return self.begin(e, id);
            }
        }
        Ok(())
    }

    pub(in crate::native) fn poll(&mut self, e: &mut Editor) -> bool {
        if self.polled.elapsed().as_millis() >= 750 && self.sync_service(e) {
            return true;
        }
        if self.pipe.is_none() {
            return false;
        }
        let mut changed = false;
        for _ in 0..48 {
            let Some(pipe) = self.pipe.as_ref() else {
                break;
            };
            let frame = match pipe.next() {
                Ok(None) => break,
                Ok(Some(frame)) => frame,
                Err(err) => {
                    self.stop(&err);
                    return true;
                }
            };
            changed = true;
            if self.signing_in {
                if let Some(url) = frame["copilot_url"].as_str() {
                    if !url.starts_with("https://github.com/login/oauth/authorize?")
                        || unsafe {
                            ShellExecuteW(
                                Some(self.hwnd),
                                w!("open"),
                                &HSTRING::from(url),
                                None,
                                None,
                                SW_SHOWNORMAL,
                            )
                            .0 as usize
                                <= 32
                        }
                    {
                        self.stop(
                            "Couldn't open GitHub. Check your default browser and try again.",
                        );
                        return true;
                    }
                    self.review.title = "Finish signing in through your browser.".into();
                    continue;
                }
                self.signing_in = false;
                if frame["signed_in"] == true {
                    self.pipe = None;
                    self.review.step = Step::Idle;
                    if let Err(error) = self.begin(e, Load) {
                        self.stop(&error);
                    }
                    return true;
                }
            }
            let send = self.direct
                && frame["preview"].is_string()
                && frame["confirm_rules"] != true
                && !self.review.needs_project_review(&frame);
            if let Some(text) = frame["preview"].as_str() {
                self.last_request = text.into();
                self.direct = false;
            }
            let new_chat = frame["log"]["action"] == "new";
            let (models, log, plan) = (
                frame["models"].is_array(),
                frame["log"]["rows"].is_array(),
                frame["handoff"].is_string(),
            );
            if let Err(err) = self.review.receive(e, frame) {
                self.stop(&err);
                return true;
            }
            if send && self.sync_service(e) {
                return true;
            }
            if send
                && self.review.step == Step::Send
                && let Err(err) = self
                    .review
                    .reply(e, "")
                    .and_then(|line| self.pipe.as_ref().unwrap().send(line))
            {
                self.stop(&err);
                return true;
            }
            if models {
                let previous = self.text(Model);
                self.fill(
                    Model,
                    &self
                        .review
                        .models
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>(),
                );
                if let Some(index) = self.review.models.iter().position(|m| m == &previous) {
                    self.select(Model, index);
                }
            }
            if !self.review.suggestions.is_empty() {
                self.fill(
                    Matches,
                    &self
                        .review
                        .suggestions
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>(),
                );
            }
            if log {
                let rows = self
                    .review
                    .rows
                    .iter()
                    .map(|row| format!("#{}   {}", row["id"], row["title"].as_str().unwrap_or("")))
                    .collect::<Vec<_>>();
                self.fill(Chat, &rows.iter().map(String::as_str).collect::<Vec<_>>());
            }
            if self.review.step == Step::Idle {
                self.pipe = None;
                if self.review.completed || self.review.opened {
                    self.set(Prompt, "");
                    self.check(Recall, false);
                    self.attachments.clear();
                    self.conversation = true;
                    if self.review.opened {
                        self.drafts = Default::default();
                        self.last_request.clear();
                    }
                    if new_chat {
                        self.check(Repair, false);
                        self.select(Access, 0);
                        self.select(Task, 0);
                    }
                    if self.review.opened {
                        self.select(Mode, 0);
                        self.last_mode = 0;
                        self.check(Save, true);
                        self.check(Recall, false);
                        self.check(Source, false);
                        self.set(Files, "");
                    }
                }
                if plan {
                    self.select(Mode, 0);
                    self.last_mode = 0;
                    self.set(Prompt, "Review the approved plan.");
                    if let Some(path) = self.review.handoff["scope"].as_str() {
                        self.set(Files, path);
                    }
                    for id in [Selection, Source, Save, Recall] {
                        self.check(id, false);
                    }
                }
            }
            if self.review.step != Step::Busy {
                break;
            }
        }
        if changed {
            self.render();
            if self.review.step != Step::Busy {
                self.focus();
            }
        }
        let elapsed = self.started.elapsed().as_secs();
        if self.review.step == Step::Busy && (elapsed != self.elapsed || changed) {
            self.elapsed = elapsed;
            self.set(
                Status,
                &format!("{}    ·    {}s", self.review.title, elapsed),
            );
        }
        changed
    }

    fn latest(&self) {
        let end = unsafe { GetWindowTextLengthW(self.get(Output)) };
        self.send(Output, EM_SETSEL, end as usize, end as isize);
        self.send(Output, EM_SCROLLCARET, 0, 0);
    }
    fn reading_line(&self) -> Option<isize> {
        if !self.review.streaming() {
            return None;
        }
        let mut info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_POS | SIF_PAGE,
            ..Default::default()
        };
        unsafe {
            GetScrollInfo(self.get(Output), SB_VERT, &mut info).ok()?;
        }
        (info.nPage > 0 && info.nPos.saturating_add(info.nPage as i32) < info.nMax)
            .then(|| self.send(Output, EM_GETFIRSTVISIBLELINE, 0, 0))
    }
    fn scope(&self) {
        let mut summary = drift_shell::agent_options::scope(
            if self.index(Mode) == 1 {
                "Offline plan"
            } else {
                self.service()
            },
            &self.text(Files),
            self.checked(Source),
            self.attachments.len(),
            self.checked(ProjectContext),
        );
        if self.checked(Recall) {
            summary.push_str(" · History");
        }
        if !self.last_request.is_empty() {
            summary.push_str(if self.review.step == Step::Idle {
                " · Previous request"
            } else {
                " · Request prepared"
            });
        }
        self.set(ScopeLine, &summary);
    }
    pub(super) fn render(&self) {
        let mode = self.index(Mode);
        let step = self.review.step;
        let idle = step == Step::Idle;
        self.set(
            ContextOptions,
            if self.expanded { "Collapse" } else { "Context" },
        );
        self.scope();

        self.set(
            Go,
            if idle {
                match mode {
                    1 => "Create plan",
                    5 => "Explore rules",
                    7 => "Save key",
                    _ => "Preview",
                }
            } else {
                step.button()
            },
        );
        self.set(
            Stop,
            if matches!(step, Step::Busy | Step::Idle | Step::Applying) {
                "Stop"
            } else {
                "Decline"
            },
        );
        self.set(
            Details,
            if self.inspecting == Some(Details) {
                "Summary"
            } else {
                "View request"
            },
        );
        self.set(
            FilePreview,
            if self.inspecting == Some(FilePreview) {
                "Summary"
            } else {
                "View file"
            },
        );
        self.set(FilesLabel, if mode == 4 { "Scope" } else { "Files" });
        self.set(
            Archive,
            if self.checked(Archived) {
                "Restore"
            } else {
                "Archive"
            },
        );
        self.set(
            Status,
            if self.inspecting == Some(FilePreview) {
                "Local copy · View request shows exactly what will be sent"
            } else {
                &self.review.title
            },
        );
        let proposal = &self.review.proposal;
        let reviewing = step == Step::Review && !proposal.parts.is_empty();
        let chosen = proposal
            .parts
            .iter()
            .filter(|p| p.accepted == Some(true))
            .count();
        let progress = format!(
            "{chosen} of {} accepted. Check includes only accepted changes. Apply is separate.",
            proposal.parts.len()
        );
        if reviewing {
            let labels: Vec<_> = proposal.parts.iter().map(|p| p.title()).collect();
            self.fill(
                Parts,
                &labels.iter().map(String::as_str).collect::<Vec<_>>(),
            );
            self.select(Parts, self.review.part);
        }
        let hint = match step {
            Step::Review if reviewing => &progress,
            Step::Review => "Hunk numbers or file IDs, separated by spaces (for example 1 3 F2)",
            Step::Choice => "Enter the number of a rule to simulate.",
            Step::Plan => "Edit the plan above. Approving prepares a new request for review.",
            Step::Send => "Only Send shares this request. Decline discards the preview.",
            Step::Run => "This runs project code with your permissions. Review the command above.",
            _ => HINTS[mode],
        };
        self.set(
            Hint,
            if step == Step::Send && self.inspecting.is_some() {
                "Return to Summary to send."
            } else {
                hint
            },
        );
        let reading = self.reading_line();
        self.send(Output, EM_SETREADONLY, usize::from(step != Step::Plan), 0);
        self.set(
            Output,
            match self.inspecting {
                Some(FilePreview) => &self.review.reference,
                Some(Details) if self.review.details.is_empty() => &self.last_request,
                Some(Details) => &self.review.details,
                _ if reviewing => proposal
                    .parts
                    .get(self.review.part)
                    .map_or("", |part| &part.diff),
                _ => &self.review.page,
            },
        );
        if self.formatted() {
            self.markdown();
        }
        if let Some(line) = reading {
            let now = self.send(Output, EM_GETFIRSTVISIBLELINE, 0, 0);
            self.send(Output, EM_LINESCROLL, 0, line - now);
        } else if (self.review.completed || step == Step::Busy)
            && !self.review.page.is_empty()
            && self.inspecting.is_none()
        {
            self.latest();
        }
        for id in [
            Mode,
            Provider,
            Model,
            Load,
            Login,
            Port,
            Key,
            Files,
            Attach,
            Suggest,
            Source,
            ProjectContext,
            Selection,
            Save,
            Recall,
            Access,
            Task,
            Repair,
            UndoTask,
            Prompt,
            Secret,
            New,
            Query,
            Search,
            Archived,
            Chat,
            Refresh,
            Excerpts,
            Remove,
            SendNow,
        ] {
            self.enable(id, idle);
        }
        self.enable(New, !self.applying());
        self.enable(Retry, idle && !self.review.turns.is_empty());
        self.enable(CopyReply, idle && !self.review.turns.is_empty());
        self.enable(
            Go,
            (!reviewing || chosen > 0)
                && !matches!(step, Step::Busy | Step::Applying)
                && (idle || self.inspecting.is_none()),
        );
        self.enable(Stop, !idle && step != Step::Applying);
        self.enable(Next, idle && self.review.more);
        self.enable(Previous, idle && self.offset > 0);
        let row = self.review.rows.get(self.index(Chat));
        for id in [Open, Archive] {
            self.enable(id, idle && row.is_some());
        }
        self.enable(Delete, idle && row.is_some_and(|v| v["eligible"] == true));
        if self.review.handoff.is_object() {
            for id in [
                Selection, Save, Recall, Files, Attach, SendNow, Suggest, AddMatch,
            ] {
                self.enable(id, false);
            }
        }
        self.layout();
    }
}
