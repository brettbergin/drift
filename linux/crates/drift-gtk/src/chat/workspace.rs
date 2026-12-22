use super::{Panel, Rc, Speaker, Value, json, root};
use gtk::prelude::*;
use std::cell::{Cell, RefCell};

#[derive(Default)]
pub(super) struct Task {
    pub(super) controls: gtk::Box,
    scope: gtk::Entry,
    access: gtk::DropDown,
    recipe: gtk::DropDown,
    repair: gtk::CheckButton,
    action: RefCell<Option<String>>,
    paths: RefCell<Value>,
    previous: RefCell<Option<gtk::TextBuffer>>,
    goal: RefCell<Option<String>>,
    clock: RefCell<Option<(std::time::Instant, String, u64)>>,
    writing: gtk::TextView,
    pane: gtk::ScrolledWindow,
    path: RefCell<String>,
    scrolled: Rc<Cell<bool>>,
}

impl Panel {
    pub(super) fn reset_task(&self) {
        self.task.scope.set_text("");
        self.task.access.set_selected(1);
        self.task.recipe.set_selected(0);
        self.task.repair.set_active(true);
    }
    pub(super) fn workspace(&self) -> bool {
        self.mode.selected() == 3 && self.file.text().is_empty() && self.handoff.borrow().is_null()
    }
    pub(super) fn tasks(self: &Rc<Self>, body: &gtk::Box) {
        let t = &self.task;
        t.controls.set_orientation(gtk::Orientation::Vertical);
        t.controls.set_spacing(4);
        t.scope
            .set_placeholder_text(Some("Open folder by default. / for entire checkout"));
        t.access.set_model(Some(&gtk::StringList::new(&[
            "Read only",
            "Create and edit",
            "Manage files",
        ])));
        t.access.set_selected(1);
        t.access.set_tooltip_text(Some(
            "Manage files also permits reviewed moves and deletions.",
        ));
        t.recipe.set_model(Some(&gtk::StringList::new(&[
            "Drift check",
            "+ make build",
            "+ make test",
            "+ make lint",
        ])));
        t.recipe.set_selected(0);
        let recipe = t.recipe.clone();
        let repair = t.repair.clone();
        t.access.connect_selected_notify(move |access| {
            recipe.set_sensitive(access.selected() != 0);
            repair.set_sensitive(access.selected() != 0);
        });
        t.repair.set_label(Some("Repair failures"));
        t.repair.set_active(true);
        t.repair
            .set_tooltip_text(Some("Allow up to two repairs after a failed check."));
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        row.append(&t.access);
        row.append(&t.recipe);
        let second = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let undo = gtk::Button::with_label("Undo Task");
        let weak = Rc::downgrade(self);
        undo.connect_clicked(move |_| {
            if let Some(panel) = weak.upgrade() {
                panel.start_task(true);
            }
        });
        second.append(&t.repair);
        second.append(&undo);
        t.controls.append(&t.scope);
        t.controls.append(&row);
        t.controls.append(&second);
        body.append(&t.controls);
        t.writing.set_monospace(true);
        t.writing.set_editable(false);
        t.writing.set_cursor_visible(false);
        t.writing.set_wrap_mode(gtk::WrapMode::Char);
        t.writing.set_left_margin(14);
        t.writing.set_top_margin(12);
        t.writing.set_pixels_above_lines(2);
        t.pane.set_child(Some(&t.writing));
        let events = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let manual = t.scrolled.clone();
        events.connect_scroll(move |_, _, _| {
            manual.set(true);
            gtk::glib::Propagation::Proceed
        });
        t.pane.add_controller(events);
    }
    pub(super) fn start_task(self: &Rc<Self>, rollback: bool) {
        if self.input.borrow().is_some()
            || root(&self.host).as_ref() != Some(&self.folder)
            || self.log.read_only.get()
        {
            return;
        }
        let t = &self.task;
        let access = match t.access.selected() {
            1 => "edit",
            2 => "manage",
            _ => "read",
        };
        let recipe = match t.recipe.selected() {
            1 => "build",
            2 => "test",
            3 => "lint",
            _ => "",
        };
        let mut task = json!({"scope":t.scope.text().trim(),"goal":self.draft().as_str(),"access":access,"task":if access=="read"{""}else{recipe},"repair":t.repair.is_active(),"rollback":rollback,"provider":self.service.get(),"model":self.selected_model().unwrap_or_default().as_str()});
        if self.service.get() == "local" {
            task["port"] = json!(self.port.get().to_string());
        }
        if !rollback {
            t.goal.replace(Some(self.draft().to_string()));
            self.question.buffer().set_text("");
        }
        t.previous.replace(Some(self.transcript.buffer()));
        self.transcript
            .set_buffer(Some(&gtk::TextBuffer::new(None)));
        self.busy(true);
        self.status.set_label(if rollback {
            "Checking the latest checkpoint…"
        } else {
            "Finding project files…"
        });
        self.start(json!({"workspace":task}), false);
    }
    pub(super) fn dismiss_lines(&self) {
        let t = &self.task;
        if t.pane.parent().is_some() {
            self.host.writing_layer().remove_overlay(&t.pane);
        }
        t.writing.buffer().set_text("");
        t.path.take();
    }
    pub(super) fn end_task(&self) {
        self.dismiss_lines();
        let t = &self.task;
        t.clock.take();
        if let Some(goal) = t.goal.take() {
            self.question.buffer().set_text(&goal);
        }
        t.action.take();
        t.paths.take();
        if let Some(old) = t.previous.take() {
            self.transcript.set_buffer(Some(&old));
        }
    }
    pub(super) fn task_send(&self) -> bool {
        let Some(action) = self.task.action.take() else {
            return false;
        };
        if matches!(action.as_str(), "apply" | "restore")
            && self
                .host
                .engine()
                .run(
                    "edit.snapshot",
                    json!({"paths":*self.task.paths.borrow(),"disk":true}),
                )
                .is_err()
        {
            self.stop();
            self.status
                .set_label("Save or set aside pending edits before changing these files.");
            return true;
        }
        self.send.set_sensitive(false);
        self.inspector.set_visible(false);
        if matches!(action.as_str(), "apply" | "restore") {
            self.stop_button.set_sensitive(false);
        }
        if let Some(input) = self.input.borrow().as_ref() {
            let _ = input.send(action);
        }
        self.status.set_label("Working…");
        true
    }
    pub(super) fn tick_task(&self) {
        if let Some((start, title, last)) = self.task.clock.borrow_mut().as_mut() {
            let now = start.elapsed().as_secs();
            if now != *last {
                self.status.set_label(&format!("{title} · {now}s elapsed"));
                *last = now;
            }
        }
    }
    pub(super) fn task_page(&self, v: &Value) -> bool {
        let title = v["title"].as_str().unwrap_or("Agent");
        self.status.set_label(title);
        let action = v["action"].as_str().unwrap_or_default();
        let text = v["workspace"].as_str().unwrap_or_default();
        if action == "working" && v["progress"] == true {
            let start = self
                .task
                .clock
                .take()
                .map(|s| s.0)
                .unwrap_or_else(std::time::Instant::now);
            self.task
                .clock
                .replace(Some((start, title.to_owned(), u64::MAX)));
            self.tick_task();
            self.send.set_sensitive(false);
            if !text.is_empty() {
                self.transcript.buffer().set_text(text);
            }
            return true;
        }
        self.task.clock.take();
        if action == "working" {
            self.send.set_sensitive(false);
            self.transcript.buffer().set_text(text);
            return true;
        }
        if action == "done" {
            let target = self
                .task
                .paths
                .borrow()
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(std::path::PathBuf::from)
                .find(|p| p.is_file());
            if matches!(title, "Saved to disk" | "Task undone") {
                self.host.reload_changed_files();
            }
            self.end_task();
            if title != "Task undone" {
                self.heading(Speaker::You, "Agent\n");
                self.append(&format!("{}\n", self.draft()));
            }
            self.heading(Speaker::Drift, &format!("Drift  ·  {title}\n"));
            self.append(&format!("{text}\n"));
            if matches!(title, "Saved to disk" | "Agent summary") {
                self.question.buffer().set_text("");
            }
            if let Some(path) = target {
                self.host.open_file(&path);
            }
            return false;
        }
        let payload = v["details"].as_str().unwrap_or_default();
        self.payload.replace(payload.to_owned());
        self.details.buffer().set_text(payload);
        self.inspector.set_visible(false);
        self.inspect.set_visible(!payload.is_empty());
        self.welcome.set_visible(false);
        self.task.action.replace(Some(action.to_owned()));
        self.task.paths.replace(v["paths"].clone());
        self.transcript.buffer().set_text(text);
        self.transcript.scroll_to_iter(
            &mut self.transcript.buffer().start_iter(),
            0.,
            true,
            0.,
            0.,
        );
        self.send.set_label(match action {
            "apply" => "Apply to Disk",
            "restore" => "Restore",
            "run" => "Run",
            "check" => "Check",
            _ => "Send",
        });
        self.send.set_sensitive(true);
        true
    }
    pub(super) fn project_lines(&self, frame: &Value) {
        if !self
            .host
            .chat()
            .split
            .end_child()
            .is_some_and(|p| p.get_visible())
        {
            return;
        }
        let t = &self.task;
        let Some(rows) = frame["rows"].as_array() else {
            return;
        };
        let path = frame["path"].as_str().unwrap_or_default();
        if t.path.replace(path.to_owned()) != path {
            t.scrolled.set(false);
        }
        if t.pane.parent().is_none() {
            self.host.writing_layer().add_overlay(&t.pane);
        }
        let b = t.writing.buffer();
        let prior = t.pane.vadjustment().value();
        b.set_text("");
        let tag = |key: &str, color: &str| {
            b.tag_table().lookup(key).unwrap_or_else(|| {
                let t = gtk::TextTag::builder()
                    .name(key)
                    .paragraph_background(color)
                    .build();
                b.tag_table().add(&t);
                t
            })
        };
        let green = tag("add", "rgba(52,190,110,0.14)");
        let red = tag("remove", "rgba(235,85,85,0.14)");
        let focus = tag("writing", "rgba(52,190,110,0.28)");
        let target = frame["focus"].as_u64().unwrap_or(0) as usize;
        b.insert(
            &mut b.end_iter(),
            &format!(
                "{}   /   {path}\n\n",
                frame["kind"].as_str().unwrap_or_default()
            ),
        );
        let mut source = String::new();
        let mut mapping = Vec::new();
        let mut offset = 0;
        for (index, row) in rows.iter().enumerate() {
            let n = row[0].as_u64().unwrap_or(0);
            let mark = row[1].as_str().unwrap_or(" ");
            let text = row[2].as_str().unwrap_or_default();
            let prefix = format!("{n:5}  {mark}  ");
            let line = format!("{prefix}{text}\n");
            let end = offset + text.chars().count();
            mapping.push((
                offset,
                end,
                b.char_count() as usize + prefix.chars().count(),
            ));
            offset = end + 1;
            source.push_str(text);
            source.push('\n');
            match mark {
                "+" => b.insert_with_tags(
                    &mut b.end_iter(),
                    &line,
                    &[if target == index { &focus } else { &green }],
                ),
                "-" => b.insert_with_tags(&mut b.end_iter(), &line, &[&red]),
                _ => b.insert(&mut b.end_iter(), &line),
            }
        }
        if source.len() <= 32768 {
            let colors = crate::config::colors();
            let hint = std::path::Path::new(path)
                .extension()
                .and_then(|s| s.to_str());
            for (from, to, role) in crate::preview::chat_colors(&self.host.engine(), hint, &source)
            {
                let i = mapping.partition_point(|&(_, end, _)| end < from);
                if let Some(&(start, end, display)) = mapping.get(i)
                    && start <= from
                    && to <= end
                {
                    let key = format!("syntax-{role}");
                    let color = b.tag_table().lookup(&key).unwrap_or_else(|| {
                        let tag = gtk::TextTag::builder()
                            .name(&key)
                            .foreground(colors.role_color(role).written())
                            .build();
                        b.tag_table().add(&tag);
                        tag
                    });
                    b.apply_tag(
                        &color,
                        &b.iter_at_offset((display + from - start) as i32),
                        &b.iter_at_offset((display + to - start) as i32),
                    );
                }
            }
        }
        if t.scrolled.get() {
            t.pane.vadjustment().set_value(prior);
        } else if let Some(mut at) = b.iter_at_line((target + 2) as i32) {
            t.writing.scroll_to_iter(&mut at, 0.1, true, 0., 0.48);
        }
    }
}
