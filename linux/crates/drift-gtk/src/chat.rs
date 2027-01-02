//! The editor window owns a collapsible chat pane. A separate helper owns the single-use consent and
//! provider stream. It has no editor command channel.
use crate::window::Window;
use gtk::{glib, prelude::*};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    io::{BufRead as _, BufReader, Write as _},
    path::PathBuf,
    rc::Rc,
    sync::mpsc::{self, Sender},
    thread,
    time::{Duration, Instant},
};

mod history;
mod options;
mod rules;
mod workspace;

#[derive(Clone, Copy)]
enum Speaker {
    You,
    Drift,
}

struct Panel {
    task: workspace::Task,
    rules: rules::Assistant,
    log: history::Browser,
    host: Window,
    folder: PathBuf,
    provider: gtk::Button,
    mode: gtk::DropDown,
    model: gtk::DropDown,
    reload: gtk::Button,
    login: gtk::Button,
    service: Cell<&'static str>,
    port: Cell<u16>,
    file: gtk::Entry,
    selection: gtk::Entry,
    proposal: RefCell<drift_shell::review::Preview>,
    changes: gtk::Box,
    expand_diff: gtk::Button,
    diff_page: Cell<Option<u64>>,
    hunks: gtk::DropDown,
    snapshot: RefCell<Value>,
    question: gtk::TextView,
    setup: gtk::Button,
    summary: gtk::Label,
    scope: gtk::Label,
    heading_label: gtk::Label,
    settings: gtk::Box,
    latest: gtk::Button,
    follow: Cell<bool>,
    scroll_queued: Cell<bool>,
    reply_start: Cell<Option<i32>>,
    reply_language: RefCell<Option<String>>,
    last_render: Cell<Option<Instant>>,
    add_code: gtk::Button,
    attached: gtk::Box,
    excerpts: RefCell<Vec<Value>>,
    replacing_models: Cell<bool>,
    primary: gtk::Button,
    stop_button: gtk::Button,
    preview_button: gtk::Button,
    retry: gtk::Button,
    copy: gtk::Button,
    details: gtk::TextView,
    inspector: gtk::ScrolledWindow,
    inspect: gtk::Button,
    files: gtk::Button,
    context: gtk::Box,
    matches: gtk::DropDown,
    welcome: gtk::Label,
    direct: Cell<bool>,
    rule_reference: RefCell<Option<String>>,
    project: gtk::CheckButton,
    project_reference: RefCell<Option<String>>,
    project_id: RefCell<Option<String>>,
    reviewed_project: RefCell<Option<String>>,
    pending: RefCell<Option<String>>,
    answer: RefCell<String>,
    previous: RefCell<(String, String)>,
    history: RefCell<Vec<Value>>,
    payload: RefCell<String>,
    source: gtk::CheckButton,
    transcript: gtk::TextView,
    send: gtk::Button,
    view: gtk::Button,
    refresh_git: gtk::Button,
    status: gtk::Label,
    reference: RefCell<String>,
    input: RefCell<Option<Sender<String>>>,
    handoff: RefCell<Value>,
    generation: Cell<u64>,
}

fn excerpt_label(clip: &Value) -> String {
    let path = clip["path"].as_str().unwrap_or_default();
    let first = &clip["first"];
    let last = &clip["last"];
    if first == last {
        format!("{path}:{first}")
    } else {
        format!("{path}:{first}-{last}")
    }
}

impl Panel {
    fn show_setup(&self, expanded: bool) {
        let selected = self.selected_model();
        let expanded = expanded || selected.is_none();
        self.heading_label.set_visible(expanded);
        self.settings.set_visible(expanded);
        self.setup.set_visible(selected.is_some());
        self.setup.set_hexpand(!expanded);
        let name = |list: &gtk::DropDown| {
            list.selected_item()
                .and_downcast::<gtk::StringObject>()
                .map(|s| s.string())
                .unwrap_or_default()
        };
        let heading = format!(
            "{} · {}",
            name(&self.mode),
            self.provider.label().unwrap_or_default(),
        );
        let model = selected.unwrap_or_default();
        if expanded {
            self.summary.set_text("Done");
        } else {
            self.summary.set_markup(&format!(
                "{}\n<span weight=\"normal\">{}</span>",
                glib::markup_escape_text(&heading),
                glib::markup_escape_text(&model)
            ));
        }
        self.setup
            .update_property(&[gtk::accessible::Property::Label(
                self.summary.text().as_str(),
            )]);
        self.setup.set_tooltip_text(Some(&format!(
            "{heading}\n{model}\n{}",
            self.folder.display()
        )));
    }

    // Rebuild only the current reply. Buffer offsets and Markdown runs are
    // counted in Unicode characters. Provider links are never activated.
    fn render_reply(&self, finished: bool) {
        use drift_shell::markdown::{self, Style};
        let buffer = self.transcript.buffer();
        let Some(start) = self.reply_start.get() else {
            return;
        };
        let position = self.reading_position();
        let styled = markdown::styled(&self.answer.borrow());
        // Keep existing paragraphs anchored while the user reads a long reply.
        let shared = if position.is_some() {
            let from = buffer.iter_at_offset(start);
            let to = buffer.end_iter();
            let previous = buffer.text(&from, &to, true);
            buffer.remove_all_tags(&from, &to);
            previous
                .chars()
                .zip(styled.text.chars())
                .take_while(|(a, b)| a == b)
                .count()
        } else {
            0
        };
        buffer.delete(
            &mut buffer.iter_at_offset(start + shared as i32),
            &mut buffer.end_iter(),
        );
        let offset = styled
            .text
            .char_indices()
            .nth(shared)
            .map_or(styled.text.len(), |(i, _)| i);
        buffer.insert(&mut buffer.end_iter(), &styled.text[offset..]);
        let table = buffer.tag_table();
        let gap = table.lookup("gap").unwrap_or_else(|| {
            let tag = gtk::TextTag::builder().name("gap").scale(0.45).build();
            table.add(&tag);
            tag
        });
        let mut newline = false;
        for (offset, ch) in styled.text.chars().enumerate() {
            if newline && ch == '\n' {
                let at = start + offset as i32;
                buffer.apply_tag(
                    &gap,
                    &buffer.iter_at_offset(at),
                    &buffer.iter_at_offset(at + 1),
                );
            }
            newline = ch == '\n';
        }
        let colors = crate::config::colors();
        let fallback = self.reply_language.borrow();
        let mut characters = None;
        let mut remaining = 32768;
        let mut blocks = 24;
        for run in styled.runs {
            let name = match &run.style {
                Style::Block(_) => "block",
                Style::Code | Style::Table => "code",
                Style::Heading => "heading",
                Style::Strong => "strong",
                Style::Emphasis => "emphasis",
                Style::Item { .. } => "item",
                Style::Link(_) | Style::WrapsUnder(_) => continue,
            };
            let tag = table.lookup(name).unwrap_or_else(|| {
                let tag = gtk::TextTag::builder().name(name);
                let tag = match name {
                    "code" => tag.family("monospace"),
                    "block" => tag
                        .family("monospace")
                        .left_margin(10)
                        .right_margin(10)
                        .indent(-16)
                        .pixels_above_lines(1)
                        .pixels_below_lines(1)
                        .paragraph_background(colors.background.written())
                        .foreground(colors.foreground.written()),
                    "heading" => tag.weight(700).scale(1.16),
                    "strong" => tag.weight(700),
                    "item" => tag.left_margin(16).indent(-14),
                    _ => tag.style(gtk::pango::Style::Italic),
                }
                .build();
                table.add(&tag);
                tag
            });
            buffer.apply_tag(
                &tag,
                &buffer.iter_at_offset(start + run.start as i32),
                &buffer.iter_at_offset(start + run.end as i32),
            );
            // Only parse completed examples and bound work on the UI thread.
            if finished
                && blocks > 0
                && run.end - run.start <= remaining
                && let Style::Block(language) = &run.style
            {
                let chars =
                    characters.get_or_insert_with(|| styled.text.chars().collect::<Vec<_>>());
                let code: String = chars[run.start..run.end].iter().collect();
                if code.len() > remaining {
                    continue;
                }
                remaining -= code.len();
                blocks -= 1;
                let hint = language.as_deref().or(fallback.as_deref());
                for (from, to, role) in
                    crate::preview::chat_colors(&self.host.engine(), hint, &code)
                {
                    let name = format!("syntax-{role}");
                    let syntax = table.lookup(&name).unwrap_or_else(|| {
                        let tag = gtk::TextTag::builder()
                            .name(&name)
                            .foreground(colors.role_color(role).written())
                            .build();
                        if colors.role_is_italic(role) {
                            tag.set_style(gtk::pango::Style::Italic);
                        }
                        table.add(&tag);
                        tag
                    });
                    buffer.apply_tag(
                        &syntax,
                        &buffer.iter_at_offset(start + (run.start + from) as i32),
                        &buffer.iter_at_offset(start + (run.start + to) as i32),
                    );
                }
            }
        }
        self.restore_position(position);
        self.last_render.set(Some(Instant::now()));
    }

    fn draft(&self) -> glib::GString {
        let buf = self.question.buffer();
        buf.text(&buf.start_iter(), &buf.end_iter(), true)
    }

    fn can_send_directly(&self) -> bool {
        self.mode.selected() == 0 && self.handoff.borrow().is_null()
    }

    // Only attachment-free questions belong in automatic conversation history.
    fn plain(&self) -> bool {
        self.can_send_directly()
            && self.rule_reference.borrow().is_none()
            && !self.log.recall.is_active()
            && self.excerpts.borrow().is_empty()
            && self.file.text().is_empty()
            && !self.source.is_active()
    }

    fn update_scope(&self) {
        let provider = self.provider.label().unwrap_or_default();
        let mut label = drift_shell::agent_options::scope(
            if self.mode.selected() == 1 {
                "Offline plan"
            } else {
                &provider
            },
            self.file.text().as_str(),
            self.source.is_active(),
            self.excerpts.borrow().len(),
            self.project.is_active(),
        );
        if self.log.recall.is_active() {
            label.push_str(" · History");
        }
        if !self.payload.borrow().is_empty() {
            label.push_str(if self.question.is_editable() {
                " · Previous request"
            } else {
                " · Request prepared"
            });
        }
        self.scope.set_label(&label);
        self.setup
            .update_property(&[gtk::accessible::Property::Description(&label)]);
    }

    fn actions(&self) {
        self.update_scope();
        let idle = self.question.is_editable();
        self.log.toggle.set_sensitive(idle);
        self.log.drawer.set_sensitive(idle);
        self.log.recall.set_sensitive(idle);
        self.log.recall.set_visible(
            self.can_send_directly()
                && !self.log.read_only.get()
                && (self.log.drawer.get_visible() || self.log.recall.is_active()),
        );
        self.primary.set_sensitive(!self.log.read_only.get());
        self.preview_button.set_sensitive(!self.log.read_only.get());
        self.task
            .options
            .configure(self.workspace(), idle && !self.log.read_only.get());
        let keyboard_help = if self.workspace() {
            "Agent task. Return to review the request, Shift Return for a new line."
        } else {
            "Message Drift. Return to send, Shift Return for a new line."
        };
        if self.question.tooltip_text().as_deref() != Some(keyboard_help) {
            self.question.set_tooltip_text(Some(keyboard_help));
            self.question
                .update_property(&[gtk::accessible::Property::Label(keyboard_help)]);
        }
        self.primary.set_label(if self.workspace() {
            "Review request"
        } else if self.can_send_directly() {
            "Send"
        } else if self.mode.selected() == 1 {
            "Plan"
        } else {
            "Review"
        });
        self.mode
            .set_sensitive(idle && self.excerpts.borrow().is_empty());
        self.add_code
            .set_visible(self.mode.selected() == 0 && self.handoff.borrow().is_null());
        self.add_code.set_sensitive(idle);
        self.attached.set_sensitive(idle);
        self.attached
            .set_visible(!self.excerpts.borrow().is_empty());
        self.primary.set_visible(idle);
        self.preview_button
            .set_visible(idle && self.can_send_directly());
        self.stop_button.set_visible(!idle);
        self.send.set_visible(!idle);
        self.retry.set_visible(
            idle && self.question.buffer().char_count() == 0
                && !self.previous.borrow().0.is_empty(),
        );
        self.copy.set_visible(!self.previous.borrow().1.is_empty());
        self.inspect.set_visible(!self.payload.borrow().is_empty());
        self.files.set_label(if !self.context.get_visible() {
            "+ Files"
        } else if self.file.text().is_empty() {
            "Done"
        } else {
            "Remove files"
        });
        self.welcome.set_visible(
            self.transcript.buffer().char_count() == 0 && !self.transcript.is_editable(),
        );
    }

    fn request_preview(&self, text: &str) {
        self.inspector.set_visible(false);
        self.details.buffer().set_text("");
        self.payload.replace(text.to_owned());
        self.update_scope();
        self.inspect.set_visible(!text.is_empty());
    }

    fn sharing_question(&self, value: &Value) -> String {
        let sharing = value["sharing"].as_str().unwrap_or("this request");
        let provider = self.provider.label().unwrap_or_default();
        format!("Share {sharing} with {provider}?")
    }

    fn forget(&self) {
        self.log.recall.set_active(false);
        self.project_reference.take();
        self.project_id.take();
        self.reviewed_project.take();
        self.reference.take();
        self.view.set_visible(false);
        self.history.take();
        self.previous.take();
        self.request_preview("");
        self.matches.set_visible(false);
        self.matches.set_model(None::<&gtk::StringList>);
        self.actions();
    }

    fn capture(&self) -> Option<Vec<Value>> {
        let editor = self.host.front_editor()?;
        let path = match self.host.front_path() {
            Some(path) => path.strip_prefix(&self.folder).ok()?.to_str()?.to_owned(),
            None => "Untitled".to_owned(),
        };
        let cursors = self
            .host
            .engine()
            .run("cursor.list", json!({"view":editor.view()}))
            .ok()?;
        let cursors = cursors["cursors"].as_array()?;
        let parts = editor.selected_parts();
        if parts.len() != cursors.len() {
            return None;
        }
        let mut clips = Vec::new();
        for (cursor, text) in cursors.iter().zip(parts) {
            if text.is_empty() {
                continue;
            }
            let first = cursor["anchor"]["line"]
                .as_u64()?
                .min(cursor["head"]["line"].as_u64()?)
                + 1;
            let last = first + text.lines().count() as u64 - 1;
            clips.push(json!({"path":path,"first":first,"last":last,"text":text}));
        }
        Some(clips)
    }

    fn add_selection(self: &Rc<Self>) {
        let batch = self.capture().unwrap_or_default();
        if batch.is_empty() {
            self.status
                .set_label("Highlight code in a project tab, then choose + Selection.");
            return;
        }
        let mut combined = self.excerpts.borrow().clone();
        for clip in batch {
            if !combined.contains(&clip) {
                combined.push(clip);
            }
        }
        if combined.len() > 8
            || combined
                .iter()
                .map(|v| v["text"].as_str().unwrap_or_default().len())
                .sum::<usize>()
                > 65536
        {
            self.status
                .set_label("Choose at most eight ranges totaling 64 KiB.");
            return;
        }
        self.clear_excerpts();
        self.excerpts.replace(combined);
        for clip in self.excerpts.borrow().iter() {
            let remove = gtk::Button::new();
            let name = excerpt_label(clip);
            let label = gtk::Label::builder()
                .label(format!("×  {name}"))
                .ellipsize(gtk::pango::EllipsizeMode::Middle)
                .xalign(0.)
                .build();
            remove.set_child(Some(&label));
            remove.set_tooltip_text(Some(&format!("Remove {name}")));
            let weak = Rc::downgrade(self);
            let selected = clip.clone();
            remove.connect_clicked(move |button| {
                if let Some(p) = weak.upgrade() {
                    p.excerpts.borrow_mut().retain(|v| v != &selected);
                    p.attached.remove(button);
                    p.actions();
                    p.status.set_label("Selection removed.");
                }
            });
            self.attached.append(&remove);
        }
        self.actions();
        self.status
            .set_label("Send includes selected text, even unsaved changes.");
        self.question.grab_focus();
    }

    fn clear_excerpts(&self) {
        self.excerpts.take();
        while let Some(child) = self.attached.first_child() {
            self.attached.remove(&child);
        }
    }

    fn attach(&self, path: &str) {
        let current = self.file.text();
        let mut list: Vec<_> = current
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if path.is_empty()
            || path.contains([',', '�'])
            || path.trim() != path
            || path.chars().any(char::is_control)
            || list.contains(&path)
            || list.len() >= 8
        {
            self.status
                .set_label("Choose up to eight distinct tracked files without commas.");
            return;
        }
        list.push(path);
        self.file.set_text(&list.join(", "));
    }

    fn file_changed(&self) {
        self.view.set_visible(false);
        self.actions();
        if self.mode.selected() == 0 {
            self.status.set_label(if self.source.is_active() {
                "Send includes committed contents. Use + Selection for unsaved text."
            } else {
                "File rules and findings only. Selected excerpts are separate."
            });
        }
    }

    fn heading(&self, speaker: Speaker, name: &str) {
        let buf = self.transcript.buffer();
        let (key, light_color, dark_color) = match speaker {
            Speaker::You => ("speaker", "#7126b5", "#c6a0ff"),
            Speaker::Drift => ("drift-speaker", "#a34600", "#ffab64"),
        };
        let tag = buf.tag_table().lookup(key).unwrap_or_else(|| {
            let tag = gtk::TextTag::builder()
                .name(key)
                .weight(700)
                .pixels_above_lines(6)
                .pixels_below_lines(2)
                .build();
            adw::StyleManager::default()
                .bind_property("dark", &tag, "foreground")
                .transform_to(move |_, dark: bool| {
                    Some(if dark { dark_color } else { light_color })
                })
                .sync_create()
                .build();
            buf.tag_table().add(&tag);
            tag
        });
        buf.insert_with_tags(&mut buf.end_iter(), name, &[&tag]);
    }

    fn start_reply(&self, model: &str) {
        self.heading(Speaker::Drift, &format!("Drift  ·  {model}\n"));
        self.reply_start
            .set(Some(self.transcript.buffer().char_count()));
    }

    fn remember(&self, user: String, assistant: String) {
        if self.plain() && !assistant.is_empty() {
            let mut history = self.history.borrow_mut();
            history.push(json!({"user":user,"assistant":assistant}));
            while history.len() > 6
                || history
                    .iter()
                    .map(|v| {
                        v["user"].as_str().unwrap().len() + v["assistant"].as_str().unwrap().len()
                    })
                    .sum::<usize>()
                    > 24576
            {
                history.remove(0);
            }
        }
        self.clear_excerpts();
        self.previous.replace((user, assistant));
        self.handoff.take();
        self.question.buffer().set_text("");
    }

    fn above_latest(adj: &gtk::Adjustment) -> bool {
        adj.upper() - adj.page_size() - adj.value() > 20.
    }

    fn reading_position(&self) -> Option<f64> {
        self.pending.borrow().as_ref()?;
        if self.follow.get() {
            return None;
        }
        Some(self.transcript.vadjustment()?.value())
    }

    fn restore_position(&self, position: Option<f64>) {
        self.follow.set(position.is_none());
        if let Some(adj) = self.transcript.vadjustment() {
            adj.set_value(position.unwrap_or_else(|| adj.upper() - adj.page_size()));
        }
    }

    fn append(&self, text: &str) {
        let position = self.reading_position();
        let buffer = self.transcript.buffer();
        buffer.insert(&mut buffer.end_iter(), text);
        self.restore_position(position);
    }

    fn show_part(&self) {
        let proposal = self.proposal.borrow();
        let Some(part) = proposal.parts.get(self.hunks.selected() as usize) else {
            return;
        };
        self.expand_diff.set_tooltip_text(Some(&part.title()));
        if let Some(id) = self.diff_page.get() {
            self.diff_page
                .set(self.host.git_view().proposal(Some(id), part));
        }
        let ids = proposal.choice();
        self.selection.set_text(&ids);
        self.send
            .set_sensitive(!ids.is_empty() && self.changes.is_sensitive());
        let count = ids.split_whitespace().count();
        self.status.set_label(&format!(
            "{} of {} accepted. Check includes only accepted changes. Apply is separate.",
            count,
            proposal.parts.len()
        ));
    }

    fn refresh_parts(&self, index: u32) {
        let titles = self
            .proposal
            .borrow()
            .parts
            .iter()
            .map(|p| p.title())
            .collect::<Vec<_>>();
        self.hunks.set_model(Some(&gtk::StringList::new(
            &titles.iter().map(String::as_str).collect::<Vec<_>>(),
        )));
        self.hunks.set_selected(index);
        self.show_part();
    }

    fn busy(&self, busy: bool) {
        self.refresh_git.set_sensitive(!busy);
        self.stop_button.set_sensitive(true);
        self.inspector.set_visible(false);
        self.rules.toggle.set_sensitive(!busy);
        self.transcript.set_editable(false);
        self.selection.set_visible(false);
        self.changes.set_visible(false);
        if let Some(id) = self.diff_page.take() {
            self.host.git_view().close_proposal(id);
        }
        self.proposal.take();
        self.hunks.set_model(None::<&gtk::StringList>);
        self.selection.set_text("");
        if !busy {
            self.end_task();
            self.snapshot.take();
        }
        self.send.set_label("Send");
        self.send.set_sensitive(false);
        self.provider.set_sensitive(!busy);
        self.mode.set_sensitive(!busy);
        self.model
            .set_sensitive(!busy && self.model.model().is_some_and(|m| m.n_items() > 1));
        self.reload.set_sensitive(!busy);
        self.login.set_sensitive(!busy);
        self.file.set_sensitive(!busy);
        self.source.set_sensitive(!busy);
        self.project.set_sensitive(!busy);
        self.question.set_editable(!busy);
        self.files.set_sensitive(!busy);
        self.context.set_sensitive(!busy);
        self.view.set_sensitive(!self.reference.borrow().is_empty());
        if !busy {
            self.direct.set(false);
            if let Some(user) = self.pending.take() {
                self.question.buffer().set_text(&user);
            }
            self.answer.take();
        }
        self.actions();
    }

    fn stop(&self) {
        self.log.recall.set_active(false);
        if self.pending.borrow().is_some() {
            self.append(if self.reply_start.get().is_none() {
                "Stopped"
            } else {
                "\nStopped"
            });
        }
        self.generation.set(self.generation.get() + 1);
        if let Some(input) = self.input.take() {
            let _ = input.send("stop".to_owned());
        }
        self.request_preview("");
        self.busy(false);
        self.status.set_label("Stopped.");
    }

    fn clear(&self) {
        self.task.options.reset();
        self.rules.clear();
        self.log.current.set(None);
        self.log.read_only.set(false);
        self.log.drawer.set_visible(false);
        self.stop();
        self.clear_excerpts();
        self.handoff.take();
        self.file.set_text("");
        self.question.buffer().set_text("");
        self.reference.borrow_mut().clear();
        self.view.set_visible(false);
        self.view.set_sensitive(false);
        self.source.set_active(false);
        self.transcript.buffer().set_text("");
        self.context.set_visible(false);
        self.forget();
        self.status.set_label(if self.project.is_active() {
            "New chat • Project context on."
        } else {
            "New chat • No files attached."
        });
    }

    fn send(&self) {
        if root(&self.host).as_ref() != Some(&self.folder) {
            self.clear();
            return;
        }
        self.send.set_sensitive(false);
        if self.task_send() {
            return;
        }
        match self.send.label().as_deref() {
            Some("Check") | Some("Apply") => {
                let applying = self.send.label().as_deref() == Some("Apply");
                self.selection.set_sensitive(false);
                self.changes.set_sensitive(false);
                if let Some(input) = self.input.borrow().as_ref() {
                    let _ = input.send(if applying {
                        "apply".into()
                    } else {
                        json!({"approve":self.selection.text().as_str()}).to_string()
                    });
                }
                self.status
                    .set_label("Checking selected edits, permissions and buffers...");
                return;
            }
            _ => (),
        }
        if self.transcript.is_editable() {
            self.transcript.set_editable(false);
            let buffer = self.transcript.buffer();
            let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
            if let Some(input) = self.input.borrow().as_ref() {
                let _ = input.send(json!({"approve":text.as_str()}).to_string());
            }
            self.status.set_label("Checking the plan revision...");
            return;
        }
        self.inspector.set_visible(false);
        if self.mode.selected() == 0 {
            let question = self.draft().to_string();
            if self.transcript.buffer().char_count() > 0 {
                self.append("\n");
            }
            self.heading(Speaker::You, "You\n");
            if let Some(label) = self.project_reference.borrow().as_ref() {
                self.append(&format!("{label}\n"));
                self.reviewed_project
                    .replace(self.project_id.borrow().clone());
            }
            if let Some(label) = self.rule_reference.borrow().as_ref() {
                self.append(&format!("{label}\n"));
            }
            if !self.file.text().is_empty() {
                let kind = if self.source.is_active() {
                    "Committed"
                } else {
                    "Rules only"
                };
                self.append(&format!("{kind} · {}\n", self.file.text()));
            }
            for clip in self.excerpts.borrow().iter() {
                self.append(&format!("{}\n", excerpt_label(clip)));
            }
            if self.log.recall.is_active() {
                self.append(&format!("History · {} matches\n", self.log.matches.get()));
            }
            self.append(&format!("{}\n", self.draft()));
            self.pending.replace(Some(question));
            self.question.buffer().set_text("");
            self.reply_start.set(None);
            let path = self
                .excerpts
                .borrow()
                .first()
                .and_then(|clip| clip["path"].as_str())
                .map(PathBuf::from)
                .or_else(|| {
                    self.file
                        .text()
                        .split(',')
                        .map(str::trim)
                        .find(|p| !p.is_empty())
                        .map(PathBuf::from)
                })
                .or_else(|| self.host.front_path());
            self.reply_language
                .replace(path.and_then(|p| p.extension()?.to_str().map(str::to_owned)));
            self.last_render.set(None);
        }
        self.status.set_label("Waiting for provider...");
        if let Some(input) = self.input.borrow().as_ref() {
            let _ = input.send("send".to_owned());
        }
    }

    fn receive(self: &Rc<Self>, value: &Value) -> bool {
        if value["repository"] == "ready" {
            self.refresh_git.set_visible(false);
            self.status
                .set_label("Git is ready. Your chat and draft are unchanged.");
            return false;
        }
        if value["activity"].is_object() {
            self.host
                .record_activity(drift_shell::agent_options::activity_label(
                    &value["activity"],
                ));
            self.status
                .set_label(drift_shell::agent_options::activity_label(
                    &value["activity"],
                ));
            return true;
        }
        if value["live"].is_object() {
            self.project_lines(&value["live"]);
            return true;
        }
        if value["workspace"].is_string() {
            self.welcome.set_visible(false);
            self.refresh_git.set_visible(false);
            return self.task_page(value);
        }
        if value["log"].is_object() {
            self.display_log(&value["log"]);
            return false;
        }
        self.welcome.set_visible(false);
        if let Some(paths) = value["suggestions"].as_array() {
            let names: Vec<_> = std::iter::once("Matches")
                .chain(paths.iter().filter_map(Value::as_str))
                .collect();
            self.matches.set_model(Some(&gtk::StringList::new(&names)));
            self.matches.set_selected(0);
            self.matches.set_visible(!paths.is_empty());
            self.status.set_label(if paths.is_empty() {
                "No matches. Try a filename in your question."
            } else {
                "Choose a file from Matches to attach it."
            });
            return false;
        }
        if let Some(review) = value["review"].as_str() {
            self.selection.set_text("");
            let preview = drift_shell::review::Preview::read(value);
            if !preview.parts.is_empty() {
                self.proposal.replace(preview);
                self.selection.set_visible(false);
                self.changes.set_visible(true);
                self.changes.set_sensitive(true);
                self.view.set_sensitive(false);
                self.send.set_label("Check");
                self.refresh_parts(0);
                if let Some(view) = self.host.chat().split.end_child()
                    && GtkWindowExt::focus(&self.host.window).is_some_and(|w| w.is_ancestor(&view))
                {
                    self.expand_diff.emit_clicked();
                    self.hunks.grab_focus();
                }
                return false;
            }
            self.append(&format!("\n{review}\n"));
            self.selection.set_visible(true);
            self.selection.set_sensitive(true);
            // A background reply must not take focus away from an editor.
            if let Some(view) = self.host.chat().split.end_child()
                && GtkWindowExt::focus(&self.host.window).is_some_and(|w| w.is_ancestor(&view))
            {
                self.selection.grab_focus();
            }
            self.view.set_sensitive(false);
            self.send.set_label("Check");
            self.send.set_sensitive(true);
            self.status
                .set_label("Enter file or hunk IDs to allow a local gate check. Stop rejects all.");
        } else if let Some(checked) = value["checked"].as_str() {
            self.append(&format!("\n{checked}\n"));
            self.send.set_label("Apply");
            self.send.set_sensitive(true);
            self.status
                .set_label("Apply selected changes to open buffers? Undo in each tab.");
        } else if let Some(edits) = value.get("edits") {
            match self.host.engine().run(
                "edit.reviewed",
                json!({"snapshot":self.snapshot.take(),"edits":edits}),
            ) {
                Ok(changed) => {
                    self.host.redraw();
                    self.host.refresh_names();
                    self.append(&format!("\nChanged buffers\n{changed:#}\n"));
                    self.status
                        .set_label("Applied in open buffers. Review before saving.");
                }
                Err(_) => self
                    .status
                    .set_label("Files changed or unavailable. Nothing applied."),
            }
            return false;
        } else if let Some(plan) = value["plan"].as_str() {
            self.transcript.buffer().set_text(plan);
            self.transcript.set_editable(true);
            self.send.set_label("Approve");
            self.send.set_sensitive(true);
            self.status.set_label(
                "Local plan. Edit the steps, then approve for review or stop to reject.",
            );
        } else if let Some(text) = value["handoff"].as_str() {
            self.handoff.replace(value.clone());
            self.transcript.buffer().set_text(text);
            self.mode.set_selected(0);
            self.question.buffer().set_text("Review the approved plan.");
            self.source.set_active(false);
            self.status
                .set_label("Plan approved locally. Preview again before sharing.");
            return false;
        } else if let Some(preview) = value["preview"].as_str() {
            self.selection.set_visible(false);
            self.send.set_label("Send");
            self.log
                .matches
                .set(value["matches"].as_u64().unwrap_or_default());
            self.rule_reference
                .replace(value["rule_reference"].as_str().map(str::to_owned));
            self.project_reference
                .replace(value["project_reference"].as_str().map(str::to_owned));
            let id = value["project_id"].as_str();
            let needs_review = id.is_some() && id != self.reviewed_project.borrow().as_deref();
            self.project_id.replace(id.map(str::to_owned));
            self.request_preview(preview);
            let has_files = value["path"].as_str().is_some_and(|p| !p.is_empty());
            self.reference.replace(if has_files {
                format!(
                    "Snapshot {} @ {}\n{}\n",
                    value["path"],
                    value["revision"],
                    value["reference"].as_str().unwrap_or_default()
                )
            } else {
                String::new()
            });
            self.view.set_visible(has_files);
            self.view.set_sensitive(has_files);
            self.send.set_sensitive(true);
            if self.direct.replace(false)
                && !needs_review
                && value["confirm_rules"] != true
                && self.can_send_directly()
                && value["path"].as_str() == Some(self.file.text().trim())
            {
                self.send();
            } else {
                self.status.set_label(&self.sharing_question(value));
            }
        } else if let Some(err) = value["error"].as_str() {
            if self.pending.borrow().is_some() {
                self.append(if self.reply_start.get().is_none() {
                    "No reply received"
                } else {
                    "\nReply interrupted"
                });
            }
            self.status
                .set_label(err.lines().next().unwrap_or("Stopped."));
            return false;
        } else if let Some(text) = value["event"]["text"].as_str() {
            self.answer.borrow_mut().push_str(text);
            if self.pending.borrow().is_some() && self.reply_start.get().is_none() {
                if text.trim().is_empty() {
                    return true;
                }
                self.start_reply(&self.selected_model().unwrap_or_default());
                self.status.set_label("Receiving reply…");
            }
            if self.pending.borrow().is_some()
                && self.answer.borrow().len() <= 32768
                && self
                    .last_render
                    .get()
                    .is_none_or(|last| last.elapsed() >= Duration::from_millis(125))
            {
                self.render_reply(false);
            } else {
                self.append(text);
            }
        } else if value["event"] == "done" {
            if self.pending.borrow().is_some() && self.reply_start.get().is_none() {
                self.status
                    .set_label("The model returned no text. Try again or choose another model.");
                return false;
            }
            if self.pending.borrow().is_some() {
                self.render_reply(true);
            }
            if let Some(user) = self.pending.take() {
                let answer = self.answer.take();
                if value["truncated"] != true {
                    self.remember(user, answer);
                }
                if let Some(id) = value["chat_id"].as_i64() {
                    self.log.current.set(Some(id));
                }
                self.log.recall.set_active(false);
            }
            let count = self.history.borrow().len();
            if count > 0 {
                self.status.set_label(&format!(
                    "Next Ask includes {count} recent {}.",
                    if count == 1 { "turn" } else { "turns" }
                ));
            } else {
                self.status.set_label("Ready for your next question.");
            }
            if value["truncated"] == true {
                self.status
                    .set_label("Reply stopped at the limit. Paste the last lines to continue.");
            }
            if value["unsaved"] == true {
                self.status
                    .set_label("Reply received but could not be saved. Copy it before leaving.");
            }
            return false;
        }
        true
    }

    fn selected_model(&self) -> Option<glib::GString> {
        if self.model.selected() == 0 {
            return None;
        }
        self.model
            .selected_item()
            .and_downcast::<gtk::StringObject>()
            .map(|v| v.string())
    }

    fn set_models(&self, ids: &[String]) {
        let current = self.selected_model();
        let list = gtk::StringList::new(&["Select model"]);
        let mut selected = 0;
        for id in ids {
            if Some(id.as_str()) == current.as_deref() {
                selected = list.n_items();
            }
            list.append(id);
        }
        self.replacing_models.set(true);
        self.model.set_model(Some(&list));
        self.model.set_selected(selected);
        self.replacing_models.set(false);
        if self.selected_model().is_none() {
            self.show_setup(true);
        }
        if current != self.selected_model() {
            self.forget();
        }
        self.model.set_sensitive(!ids.is_empty());
        self.reload.set_label(if ids.is_empty() {
            "Load Models"
        } else {
            "Refresh"
        });
    }

    fn catalog_result(&self, value: &Value) {
        if let Some(error) = value["error"].as_str() {
            if self.selected_model().is_some() {
                self.status.set_label(&format!("Refresh failed. {error}"));
            } else {
                self.host
                    .record_activity(&format!("Assistant error: {error}"));
                self.status.set_label(error);
            }
            return;
        }
        let Ok(ids) = serde_json::from_value::<Vec<String>>(value["models"].clone()) else {
            self.status
                .set_label("Couldn’t read the model list. Try loading it again.");
            return;
        };
        self.set_models(&ids);
        self.status.set_label(if ids.is_empty() {
            "No models available. Check the provider in Settings > AI."
        } else if self.selected_model().is_none() {
            "Choose a model to start chatting."
        } else {
            "Model list updated."
        });
    }

    fn configure(&self, provider: (&'static str, &'static str), port: u16) {
        let (id, title) = provider;
        self.login.set_visible(id == "copilot");
        let changed = self.service.replace(id) != id;
        let port_changed = self.port.replace(port) != port;
        if !changed && !(id == "local" && port_changed) {
            return;
        }
        self.clear();
        let label = if id == "local" {
            format!("Local · {port}")
        } else {
            title.to_owned()
        };
        self.provider.set_label(&label);
        self.set_models(&[]);
        self.status
            .set_label("Provider settings changed. Load models to continue.");
    }

    fn load_models(self: &Rc<Self>) {
        if self.input.borrow().is_some() || root(&self.host).as_ref() != Some(&self.folder) {
            return;
        }
        let provider = self.service.get();
        let mut request = json!({"list_models":provider});
        if provider == "local" {
            request["port"] = json!(self.port.get().to_string());
        }
        self.busy(true);
        self.status.set_label("Loading available models...");
        self.start(request, true);
    }

    fn preview(self: &Rc<Self>, directly: bool) {
        if self.log.read_only.get() || self.input.borrow().is_some() {
            return;
        }
        if self.draft().trim().is_empty() {
            self.status.set_label("Type a message to get started.");
            return;
        }
        if root(&self.host).as_ref() != Some(&self.folder) {
            self.clear();
            return;
        }
        let provider = self.service.get();
        let selected = self.selected_model();
        if self.mode.selected() != 1 && selected.is_none() {
            self.status
                .set_label("Load models and choose one to start chatting.");
            return;
        }
        if self.workspace() {
            self.start_task(false);
            return;
        }
        let mode = if self.mode.selected() == 1 {
            self.handoff.take();
            "plan"
        } else if self.mode.selected() >= 2 {
            let paths = self
                .file
                .text()
                .split(',')
                .map(|v| self.folder.join(v.trim()))
                .collect::<Vec<_>>();
            let Ok(snapshot) = self
                .host
                .engine()
                .run("edit.snapshot", json!({"paths":paths}))
            else {
                self.status
                    .set_label("Open clean, distinct UTF-8 files and preview again.");
                return;
            };
            self.snapshot.replace(snapshot);
            if self.mode.selected() == 3 {
                "agent"
            } else {
                "edit"
            }
        } else {
            "ask"
        };
        let mut draft = json!({"activity":true,"live":true,"provider":provider,"model":selected.as_deref().unwrap_or_default(),"mode":mode,"handoff":*self.handoff.borrow(),
            "project_context":self.project.is_active(),"path":self.file.text().as_str(),"include_source":self.source.is_active(),"prompt":self.draft().as_str()});
        if provider == "local" {
            draft["port"] = json!(self.port.get().to_string());
        }
        if mode == "ask" && self.handoff.borrow().is_null() {
            draft["history"] = json!(*self.history.borrow());
            draft["save_chat"] = json!(true);
            draft["chat_id"] = json!(self.log.current.get());
            draft["search_history"] = json!(self.log.recall.is_active());
        }
        self.log.drawer.set_visible(false);
        draft["selections"] = json!(*self.excerpts.borrow());
        self.direct.set(directly && self.can_send_directly());
        self.reference.take();
        self.request_preview("");
        self.busy(true);
        self.status.set_label("Preparing request…");
        self.start(draft, false);
    }

    fn start(self: &Rc<Self>, draft: Value, catalog: bool) {
        let rules = draft["rules"].is_object();
        let login = draft["copilot_login"] == true;
        let folder = self.folder.clone();
        let (tx, rx) = mpsc::sync_channel::<Value>(32);
        let (control, commands) = mpsc::channel();
        self.input.replace(Some(control));
        thread::spawn(move || {
            let Ok(mut child) = drift_kernel::start_assistant(&folder) else {
                return;
            };
            let mut input = child.stdin.take().expect("pipe");
            thread::spawn(move || {
                if writeln!(input, "{draft}").is_err() {
                    return;
                }
                for cmd in commands {
                    if writeln!(input, "{cmd}").is_err() || cmd == "stop" {
                        break;
                    }
                }
            });
            for line in BufReader::new(child.stdout.take().expect("pipe"))
                .lines()
                .map_while(Result::ok)
            {
                if let Ok(msg) = serde_json::from_str(&line)
                    && tx.send(msg).is_err()
                {
                    break;
                }
            }
            let _ = child.wait();
        });
        let generation = self.generation.get();
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(35), move || {
            let Some(panel) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if panel.generation.get() != generation {
                return glib::ControlFlow::Break;
            }
            if root(&panel.host).as_ref() != Some(&panel.folder) {
                panel.clear();
                return glib::ControlFlow::Break;
            }
            panel.tick_task();
            for _ in 0..64 {
                match rx.try_recv() {
                    Ok(msg) if msg["repository"].is_string() && msg["error"].is_string() => {
                        panel.refresh_git.set_visible(true);
                        panel
                            .status
                            .set_label(msg["error"].as_str().unwrap_or_default());
                    }
                    Ok(msg) if rules => {
                        if panel.rules.receive(&msg) {
                            continue;
                        }
                        panel.input.take();
                        return glib::ControlFlow::Break;
                    }
                    Err(mpsc::TryRecvError::Disconnected) if rules => {
                        panel.rules.receive(&Value::Null);
                        panel.input.take();
                        return glib::ControlFlow::Break;
                    }
                    Ok(msg) if login && msg["copilot_url"].is_string() => {
                        let url = msg["copilot_url"].as_str().unwrap_or_default();
                        if !url.starts_with("https://github.com/login/oauth/authorize?") {
                            panel.stop();
                            panel.status.set_label("Invalid GitHub sign-in address.");
                            return glib::ControlFlow::Break;
                        }
                        let window = panel.login.root().and_downcast::<gtk::Window>();
                        let weak = Rc::downgrade(&panel);
                        panel
                            .status
                            .set_label("Finish signing in through your browser.");
                        gtk::UriLauncher::new(url).launch(window.as_ref(), None::<&gtk::gio::Cancellable>, move |result| {
                            if result.is_err() && let Some(panel) = weak.upgrade()
                                && generation == panel.generation.get() && panel.input.borrow().is_some() {
                                panel.stop();
                                panel.status.set_label("Could not open GitHub. Check your default browser and try again.");
                            }
                        });
                        continue;
                    }
                    Ok(msg) if login && msg["signed_in"] == true => {
                        panel.input.take();
                        panel.busy(false);
                        panel.load_models();
                        return glib::ControlFlow::Break;
                    }
                    Ok(msg) if catalog => panel.catalog_result(&msg),
                    Ok(msg) if panel.receive(&msg) => continue,
                    Ok(_) => (),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => panel
                        .status
                        .set_label("Chat helper unavailable or interrupted."),
                }
                panel.busy(false);
                panel.input.take();
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
    }
}

fn controls(host: &Window, folder: &std::path::Path) -> Rc<Panel> {
    let settings = crate::config::loaded().settings;
    let provider = gtk::Button::with_label(settings.ai_provider.1);
    if settings.ai_provider.0 == "local" {
        provider.set_label(&format!("Local · {}", settings.local_port));
    }
    provider.set_tooltip_text(Some("Open Settings → AI to change provider or local port"));
    let panel = Rc::new(Panel {
        task:workspace::Task::default(),
        rules:rules::Assistant::default(),
        log: history::Browser::new(),
        host: host.clone(),
        folder: folder.to_owned(),
        provider,
        mode: gtk::DropDown::from_strings(&["Ask", "Plan", "Edit", "Agent"]),
        port: Cell::new(settings.local_port),
        service: Cell::new(settings.ai_provider.0),
        model: gtk::DropDown::from_strings(&["Select model"]),
        reload: gtk::Button::with_label("Load Models"),
        login: gtk::Button::with_label("Sign in with GitHub"),
        file: gtk::Entry::builder()
            .placeholder_text("Tracked paths, separated by commas")
            .hexpand(true)
            .build(),
        snapshot: RefCell::default(),
        proposal: RefCell::default(),
        changes: gtk::Box::new(gtk::Orientation::Vertical, 4),
        expand_diff: gtk::Button::with_label("Review in Editor"),
        diff_page: Cell::new(None),
        hunks: gtk::DropDown::from_strings(&[]),
        selection: gtk::Entry::builder()
            .placeholder_text("Hunks or whole files, e.g. 1 3 F2")
            .build(),
        setup: gtk::Button::new(),
        scope: gtk::Label::builder().wrap(true).xalign(0.).build(),
        summary: gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .build(),
        settings:gtk::Box::new(gtk::Orientation::Vertical,4),
        heading_label:gtk::Label::new(Some("Ask Drift")),
        latest:gtk::Button::with_label("↓ Latest"),
        follow:Cell::new(true),
        scroll_queued:Cell::new(false),
        reply_start:Cell::default(),
        reply_language:RefCell::default(),
        last_render:Cell::default(),
        add_code: gtk::Button::with_label("+ Selection"),
        attached:gtk::Box::new(gtk::Orientation::Vertical,3),
        excerpts: RefCell::default(),
        replacing_models: Cell::default(),
        question: gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).top_margin(8).left_margin(8).right_margin(8).accepts_tab(false).build(),
        primary:gtk::Button::with_label("Send"),
        stop_button:gtk::Button::with_label("Stop"),
        preview_button:gtk::Button::with_label("Preview"),
        retry:gtk::Button::with_label("Retry"),
        copy:gtk::Button::with_label("Copy reply"),
        details:gtk::TextView::builder().editable(false).monospace(true).wrap_mode(gtk::WrapMode::WordChar).build(),
        inspector:gtk::ScrolledWindow::builder().min_content_height(128).visible(false).build(),
        inspect:gtk::Button::with_label("View request"),
        files:gtk::Button::with_label("+ Files"),
        context:gtk::Box::new(gtk::Orientation::Vertical,6),
        matches:gtk::DropDown::from_strings(&[]),
        welcome:gtk::Label::builder().label("What can I help with?\n\nAsk about this project or a coding idea. Choose Preview to check what you’ll share.").wrap(true).max_width_chars(32).justify(gtk::Justification::Center).can_target(false).build(),
        direct:Cell::default(),
        rule_reference:RefCell::default(),
        project:gtk::CheckButton::with_label("Project context"),
        project_reference:RefCell::default(),
        project_id:RefCell::default(),
        reviewed_project:RefCell::default(),
        pending:RefCell::default(),
        answer:RefCell::default(),
        previous:RefCell::default(),
        history:RefCell::default(),
        payload:RefCell::default(),
        source: gtk::CheckButton::with_label("Include committed source"),
        transcript: gtk::TextView::builder().left_margin(12).right_margin(12).bottom_margin(12).pixels_below_lines(1)
            .editable(false)
            .wrap_mode(gtk::WrapMode::WordChar)
            .build(),
        send: gtk::Button::with_label("Send"),
        view: gtk::Button::with_label("View file"),
        refresh_git:gtk::Button::with_label("Refresh Git"),
        status: gtk::Label::new(Some(
            "Load models to start chatting. Plan works offline.",
        )),
        reference: RefCell::default(),
        input: RefCell::default(),
        handoff: RefCell::default(),
        generation: Cell::new(0),
    });
    // Long IDs should never make the editor wider. Keep the full ID in
    // the list model for searching, preview and dispatch.
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
            let label = gtk::Label::builder()
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::Middle)
                .max_width_chars(40)
                .build();
            item.set_child(Some(&label));
        }
    });
    factory.connect_bind(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        if let (Some(label), Some(id)) = (
            item.child().and_downcast::<gtk::Label>(),
            item.item().and_downcast::<gtk::StringObject>(),
        ) {
            let text = id.string();
            label.set_text(&text);
            label.set_tooltip_text((text.len() > 24).then_some(text.as_str()));
        }
    });
    panel
        .model
        .set_expression(Some(gtk::StringObject::this_expression("string")));
    panel.model.set_factory(Some(&factory));
    panel.model.set_hexpand(true);
    panel.model.set_enable_search(true);
    panel.login.set_visible(panel.service.get() == "copilot");
    let weak = Rc::downgrade(&panel);
    panel.login.connect_clicked(move |_| {
        if let Some(panel) = weak.upgrade()
            && panel.service.get() == "copilot"
            && panel.input.borrow().is_none()
        {
            panel.busy(true);
            panel.status.set_label("Opening GitHub...");
            panel.start(json!({"copilot_login":true}), true);
        }
    });
    panel.reload.set_tooltip_text(Some(
        "Contact the selected provider to list models without sending the question or files",
    ));
    panel.set_models(&[]);
    let weak = Rc::downgrade(&panel);
    panel.reload.connect_clicked(move |_| {
        if let Some(panel) = weak.upgrade() {
            panel.load_models();
        }
    });
    let weak = Rc::downgrade(&panel);
    panel.provider.connect_clicked(move |_| {
        if let Some(panel) = weak.upgrade() {
            crate::settings_window::present_ai(&panel.host);
        }
    });
    panel
}

fn root(host: &Window) -> Option<PathBuf> {
    host.folder()?;
    host.workspace_opened().map(|(_, path)| path)
}

pub(crate) struct Dock {
    preferred: Cell<i32>,
    split: gtk::Paned,
    panel: RefCell<Option<Rc<Panel>>>,
}

impl Dock {
    pub(crate) fn settings_changed(&self, settings: &drift_shell::settings::Settings) {
        if let Some(panel) = self.panel.borrow().as_ref() {
            panel.configure(settings.ai_provider, settings.local_port);
        }
    }

    pub(crate) fn new(editor: &impl IsA<gtk::Widget>) -> Self {
        let split = gtk::Paned::new(gtk::Orientation::Horizontal);
        split.set_start_child(Some(editor));
        split.set_resize_end_child(false);
        split.set_shrink_end_child(false);
        split.set_shrink_start_child(false);
        Self {
            split,
            panel: RefCell::default(),
            preferred: Cell::new(390),
        }
    }

    pub(crate) fn remember(&self) -> Option<i32> {
        if let Some(side) = self.split.end_child()
            && side.get_visible()
            && side.width() >= 330
        {
            self.preferred.set(side.width().clamp(330, 720));
        }
        Some(self.preferred.get()).filter(|w| *w != 390)
    }

    pub(crate) fn restore(&self, width: Option<i32>) {
        self.preferred.set(width.unwrap_or(390).clamp(330, 720));
    }

    pub(crate) fn widget(&self) -> &gtk::Paned {
        &self.split
    }

    pub(crate) fn discard(&self) {
        if let Some(panel) = self.panel.take() {
            panel.clear();
            self.split.set_end_child(None::<&gtk::Widget>);
            self.split.set_position(-1);
        }
    }
}

pub(crate) fn from_editor(host: &Window, edit: bool) {
    let dock = host.chat();
    if !dock
        .split
        .end_child()
        .is_some_and(|view| view.get_visible())
    {
        show(host);
    }
    let Some(p) = dock.panel.borrow().clone() else {
        return;
    };
    if p.input.borrow().is_some()
        || !p.handoff.borrow().is_null()
        || !p.question.is_editable()
        || root(host).as_ref() != Some(&p.folder)
    {
        host.say("Finish the current review before changing context.");
        return;
    }
    if edit {
        if let Some(path) = host.front_path()
            && let Ok(relative) = path.strip_prefix(&p.folder)
        {
            p.mode.set_selected(2);
            p.attach(&relative.to_string_lossy());
        } else {
            p.status.set_label("Open a file in this project first.");
        }
    } else {
        p.mode.set_selected(0);
        p.add_selection();
    }
    p.question.grab_focus();
}

pub(crate) fn show_rules(host: &Window) {
    let dock = host.chat();
    if !dock
        .split
        .end_child()
        .is_some_and(|view| view.get_visible())
    {
        show(host);
    }
    let Some(panel) = dock.panel.borrow().clone() else {
        return;
    };
    if panel.rules.pages.visible_child_name().as_deref() == Some("rules") {
        return;
    }
    if panel.input.borrow().is_some() {
        host.say("Finish or stop the current request to open Rules.");
    } else {
        panel.rules.toggle.emit_clicked();
    }
}

pub(crate) fn show(host: &Window) {
    let Some(folder) = root(host) else {
        host.say("Open a Git repository before asking a question.");
        return;
    };
    let dock = host.chat();
    if dock
        .panel
        .borrow()
        .as_ref()
        .is_some_and(|p| p.folder != folder)
    {
        dock.discard();
    }
    if let Some(view) = dock.split.end_child() {
        if view.get_visible() {
            host.grab_focus();
            dock.remember();
            if let Some(panel) = dock.panel.borrow().as_ref() {
                panel.dismiss_lines();
            }
            view.set_visible(false);
            return;
        }
        view.set_visible(true);
    } else {
        let panel = controls(host, &folder);
        let view = build(&panel);
        dock.split.set_end_child(Some(&view));
        dock.panel.replace(Some(panel));
        if dock.split.width() > 0 {
            dock.split.set_position(
                (dock.split.width()
                    - dock
                        .preferred
                        .get()
                        .min((dock.split.width() - 240).max(330)))
                .max(0),
            );
        }
    }
    if let Some(panel) = dock.panel.borrow().as_ref() {
        if panel.question.is_editable() {
            panel.question.grab_focus();
        } else if panel.changes.get_visible() && panel.changes.is_sensitive() {
            panel.hunks.grab_focus();
        } else if panel.selection.get_visible() && panel.selection.is_sensitive() {
            panel.selection.grab_focus();
        } else {
            panel.transcript.grab_focus();
        }
    }
}

fn build(panel: &Rc<Panel>) -> gtk::ScrolledWindow {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 5);
    body.set_margin_start(12);
    body.set_margin_end(12);
    body.set_margin_top(12);
    body.set_margin_bottom(12);
    // Keep the mode, provider and model together across the full pane.
    // The actions used to leave room for just an ellipsis at dock widths.
    let header = gtk::Box::new(gtk::Orientation::Vertical, 0);
    header.add_css_class("drift-chat-header");
    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    header.append(&heading);
    let title = &panel.heading_label;
    title.add_css_class("heading");
    title.set_hexpand(true);
    title.set_xalign(0.0);
    heading.append(title);
    // Keep the disclosure mark outside the text so wrapped lines align with the mode.
    let setup = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let arrow = gtk::Label::new(Some("⌄"));
    arrow.set_valign(gtk::Align::Start);
    panel
        .settings
        .bind_property("visible", &arrow, "visible")
        .invert_boolean()
        .sync_create()
        .build();
    setup.append(&arrow);
    panel.summary.set_hexpand(true);
    setup.append(&panel.summary);
    panel.setup.set_child(Some(&setup));
    panel.setup.add_css_class("flat");
    heading.append(&panel.setup);
    let weak = Rc::downgrade(panel);
    panel.setup.connect_clicked(move |_| {
        if let Some(p) = weak.upgrade() {
            p.show_setup(!p.settings.get_visible());
        }
    });
    let clear = gtk::Button::with_label("New Chat");
    clear.set_tooltip_text(Some("Stop and start a new saved chat in this project"));
    let collapse = gtk::Button::with_label("Hide");
    collapse.set_action_name(Some("win.flow.chat"));
    let actions = crate::wrap::row(4);
    for button in [&panel.rules.toggle, &panel.log.toggle, &clear, &collapse] {
        button.add_css_class("flat");
        button.set_hexpand(true);
        crate::wrap::add(&actions, button);
    }
    header.append(&actions);
    body.append(&header);
    panel.history_controls(&body, &clear);
    let repo = gtk::Label::new(Some(&panel.folder.to_string_lossy()));
    repo.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    body.append(&panel.settings);
    panel.settings.append(&repo);
    panel.scope.add_css_class("dim-label");
    panel.scope.add_css_class("caption");
    panel.settings.append(&panel.scope);
    let row = crate::wrap::row(8);
    crate::wrap::add(&row, &panel.mode);
    crate::wrap::add(&row, &panel.provider);
    crate::wrap::add(&row, &panel.reload);
    panel.settings.append(&row);
    let row = crate::wrap::row(8);
    crate::wrap::add(&row, &panel.model);
    crate::wrap::add(&row, &panel.login);
    panel.settings.append(&row);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(
        &gtk::ScrolledWindow::builder()
            .vexpand(true)
            .min_content_height(110)
            .child(&panel.transcript)
            .build(),
    ));
    panel.welcome.add_css_class("dim-label");
    panel.welcome.set_valign(gtk::Align::Center);
    overlay.add_overlay(&panel.welcome);
    overlay.set_clip_overlay(&panel.welcome, true);
    body.append(&overlay);
    let tools = crate::wrap::row(4);
    for btn in [&panel.files, &panel.add_code, &panel.copy] {
        btn.add_css_class("flat");
        crate::wrap::add(&tools, btn);
    }
    panel.project.set_active(true);
    panel.project.set_tooltip_text(Some("Include relevant committed excerpts as read-only context. Choose View request to inspect the exact text before sending."));
    let context = crate::wrap::row(4);
    panel.project.set_hexpand(true);
    panel.inspect.add_css_class("flat");
    crate::wrap::add(&context, &panel.project);
    crate::wrap::add(&context, &panel.inspect);
    body.append(&context);
    body.append(&tools);
    body.append(&panel.attached);
    panel
        .add_code
        .set_tooltip_text(Some("Attach selected text, including unsaved changes"));
    let weak = Rc::downgrade(panel);
    panel.add_code.connect_clicked(move |_| {
        if let Some(p) = weak.upgrade() {
            p.add_selection();
        }
    });
    let current = gtk::Button::with_label("Current file");
    let suggest = gtk::Button::with_label("Suggest");
    suggest.set_tooltip_text(Some(
        "Find committed filenames related to your question locally",
    ));
    let choices = crate::wrap::row(4);
    crate::wrap::add(&choices, &current);
    crate::wrap::add(&choices, &suggest);
    panel.matches.set_visible(false);
    panel.matches.set_factory(panel.model.factory().as_ref());
    crate::wrap::add(&choices, &panel.matches);
    panel.context.append(&choices);
    panel.context.append(&panel.file);
    panel.context.append(&panel.source);
    panel.context.set_visible(false);
    body.append(&panel.context);
    panel.tasks(&body);
    panel.inspector.set_child(Some(&panel.details));
    body.append(&panel.inspector);
    panel.status.set_wrap(true);
    panel.status.add_css_class("dim-label");
    panel.status.add_css_class("caption");
    panel.status.set_xalign(0.);
    body.append(&panel.status);
    panel.refresh_git.set_visible(false);
    let weak = Rc::downgrade(panel);
    panel.refresh_git.connect_clicked(move |_| {
        if let Some(p) = weak.upgrade() {
            if p.input.borrow().is_some() {
                return;
            }
            p.busy(true);
            p.start(json!({"repository_status":true}), false);
        }
    });
    body.append(&panel.refresh_git);
    body.append(
        &gtk::ScrolledWindow::builder()
            .has_frame(true)
            .propagate_natural_height(true)
            .max_content_height(92)
            .min_content_height(40)
            .child(&panel.question)
            .build(),
    );
    body.append(&panel.selection);
    panel.hunks.set_enable_search(true);
    panel
        .hunks
        .set_tooltip_text(Some("Choose a change by file and line"));
    panel.changes.append(&panel.hunks);
    panel.changes.append(&panel.expand_diff);
    let weak = Rc::downgrade(panel);
    panel.expand_diff.connect_clicked(move |_| {
        if let Some(p) = weak.upgrade()
            && let Some(part) = p.proposal.borrow().parts.get(p.hunks.selected() as usize)
        {
            p.diff_page.set(p.host.git_view().proposal(None, part));
        }
    });
    let weak = Rc::downgrade(panel);
    panel.hunks.connect_selected_notify(move |_| {
        if let Some(p) = weak.upgrade() {
            p.show_part();
        }
    });
    for (file, names) in [
        (false, ["Accept Hunk", "Reject Hunk"]),
        (true, ["Accept File", "Reject File"]),
    ] {
        let row = crate::wrap::row(6);
        row.set_homogeneous(true);
        for (i, name) in names.into_iter().enumerate() {
            let button = gtk::Button::with_label(name);
            let weak = Rc::downgrade(panel);
            button.connect_clicked(move |_| {
                if let Some(p) = weak.upgrade() {
                    let index = p.hunks.selected();
                    p.proposal.borrow_mut().decide(index as usize, file, i == 0);
                    p.refresh_parts(index);
                }
            });
            crate::wrap::add(&row, &button);
        }
        panel.changes.append(&row);
    }
    body.append(&panel.changes);

    let buttons = crate::wrap::row(6);
    panel.status.set_max_width_chars(38);
    panel.busy(false);
    let weak = Rc::downgrade(panel);
    panel.files.connect_clicked(move |_| {
        if let Some(p) = weak.upgrade() {
            if p.context.get_visible() {
                p.file.set_text("");
                p.source.set_active(false);
                p.matches.set_visible(false);
                p.status.set_label("Whole files removed.");
            } else if p.mode.selected() == 0
                && p.file.text().is_empty()
                && p.handoff.borrow().is_null()
            {
                p.source.set_active(true);
            }
            p.context.set_visible(!p.context.get_visible());
            p.actions();
        }
    });
    let weak = Rc::downgrade(panel);
    current.connect_clicked(move |_| {
        if let Some(p) = weak.upgrade() {
            if let Some(path) = p.host.front_path()
                && let Ok(relative) = path.strip_prefix(&p.folder)
            {
                p.attach(&relative.to_string_lossy());
            } else {
                p.status.set_label("Open a file in this project first.");
            }
        }
    });
    let weak = Rc::downgrade(panel);
    suggest.connect_clicked(move |_| {
        if let Some(p) = weak.upgrade()
            && p.input.borrow().is_none()
        {
            p.busy(true);
            p.status.set_label("Finding related filenames locally…");
            p.start(json!({"suggest":p.draft().as_str()}), false);
        }
    });
    let weak = Rc::downgrade(panel);
    panel.matches.connect_selected_notify(move |list| {
        if let Some(p) = weak.upgrade()
            && list.selected() > 0
            && let Some(name) = list.selected_item().and_downcast::<gtk::StringObject>()
        {
            p.attach(&name.string());
            list.set_selected(0);
        }
    });
    let weak = Rc::downgrade(panel);
    panel.copy.connect_clicked(move |_| {
        if let Some(p) = weak.upgrade() {
            p.copy.clipboard().set_text(&p.previous.borrow().1);
            p.status.set_label("Reply copied.");
        }
    });
    let weak = Rc::downgrade(panel);
    panel.retry.connect_clicked(move |_| {
        if let Some(p) = weak.upgrade() {
            p.question.buffer().set_text(&p.previous.borrow().0);
            p.question.grab_focus();
        }
    });
    let weak = Rc::downgrade(panel);
    panel.inspect.connect_clicked(move |_| {
        if let Some(p) = weak.upgrade() {
            let buffer = p.details.buffer();
            let payload = p.payload.borrow();
            let hide = p.inspector.get_visible()
                && buffer
                    .text(&buffer.start_iter(), &buffer.end_iter(), true)
                    .as_str()
                    == payload.as_str();
            if !hide {
                buffer.set_text(&payload);
            }
            p.inspector.set_visible(!hide);
        }
    });
    let weak = Rc::downgrade(panel);
    panel.mode.connect_selected_notify(move |mode| {
        if let Some(p) = weak.upgrade() {
            p.log.recall.set_active(false);
            p.show_setup(p.settings.get_visible());
            if mode.selected() != 0 {
                p.context.set_visible(!p.workspace());
                if p.workspace() {
                    p.status
                        .set_label("Agent finds files in the latest commit.");
                }
            }
            p.actions();
        }
    });
    let weak = Rc::downgrade(panel);
    panel.model.connect_selected_notify(move |_| {
        if let Some(p) = weak.upgrade()
            && !p.replacing_models.get()
        {
            p.forget();
            p.show_setup(false);
            p.status
                .set_label("Previous messages stay local. Review any attachments.");
        }
    });
    let weak = Rc::downgrade(panel);
    panel.file.connect_changed(move |_| {
        if let Some(p) = weak.upgrade() {
            p.file_changed();
        }
    });
    let weak = Rc::downgrade(panel);
    panel.project.connect_toggled(move |_| {
        if let Some(p) = weak.upgrade() {
            p.update_scope();
            p.forget();
            p.status.set_label(if p.project.is_active() {
                "Project context on. Preview to review committed excerpts."
            } else {
                "Automatic excerpts off. Explicit attachments still apply."
            });
        }
    });
    let weak = Rc::downgrade(panel);
    panel.source.connect_toggled(move |_| {
        if let Some(p) = weak.upgrade() {
            p.file_changed();
        }
    });
    let weak = Rc::downgrade(panel);
    panel.question.buffer().connect_changed(move |_| {
        if let Some(p) = weak.upgrade() {
            p.matches.set_visible(false);
            p.actions();
        }
    });
    for (button, action) in [
        (&panel.stop_button, Panel::stop as fn(&Panel)),
        (&panel.send, Panel::send),
    ] {
        let weak = Rc::downgrade(panel);
        button.connect_clicked(move |_| {
            if let Some(p) = weak.upgrade() {
                action(&p)
            }
        });
    }
    for (button, direct) in [(&panel.preview_button, false), (&panel.primary, true)] {
        let weak = Rc::downgrade(panel);
        button.connect_clicked(move |_| {
            if let Some(p) = weak.upgrade() {
                p.preview(direct);
            }
        });
    }
    let submit = gtk::EventControllerKey::new();
    submit.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(panel);
    submit.connect_key_pressed(move |_, key, _, state| {
        if matches!(key, gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter)
            && !state.contains(gtk::gdk::ModifierType::SHIFT_MASK)
            && let Some(p) = weak.upgrade()
        {
            p.preview(true);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    panel.question.add_controller(submit);
    let weak = Rc::downgrade(panel);
    panel.view.connect_clicked(move |_| {
        if let Some(p) = weak.upgrade() {
            p.details.buffer().set_text(&p.reference.borrow());
            p.inspector.set_visible(true);
        }
    });
    body.insert_child_after(&panel.view, Some(&panel.context));
    panel.view.add_css_class("flat");
    panel.view.set_visible(false);
    panel.primary.add_css_class("suggested-action");
    panel.send.add_css_class("suggested-action");
    let hint = gtk::Label::builder()
        .label("Shift Return for a new line")
        .hexpand(true)
        .xalign(0.)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    hint.add_css_class("caption");
    hint.add_css_class("dim-label");
    panel
        .task
        .options
        .controls
        .bind_property("visible", &hint, "visible")
        .invert_boolean()
        .sync_create()
        .build();
    panel.latest.set_visible(false);
    panel
        .latest
        .set_tooltip_text(Some("Jump to the latest message"));
    if let Some(adj) = panel.transcript.vadjustment() {
        // The text view computes its height asynchronously. Follow each
        // layout pass until the reader scrolls away from the bottom.
        let weak = Rc::downgrade(panel);
        adj.connect_changed(move |adj| {
            if let Some(p) = weak.upgrade() {
                if p.follow.get() && !p.scroll_queued.replace(true) {
                    let weak = weak.clone();
                    gtk::glib::idle_add_local_once(move || {
                        if let Some(p) = weak.upgrade() {
                            p.scroll_queued.set(false);
                            if p.follow.get() {
                                p.restore_position(None);
                            }
                        }
                    });
                }
                p.latest
                    .set_visible(!p.follow.get() && Panel::above_latest(adj));
            }
        });
        let weak = Rc::downgrade(panel);
        let last_y = Cell::new(adj.value());
        adj.connect_value_changed(move |adj| {
            if let Some(p) = weak.upgrade() {
                let reading = Panel::above_latest(adj);
                // GTK can extend the range during a programmatic scroll.
                // Only an upward move should interrupt an active follow.
                let previous = last_y.replace(adj.value());
                if !reading || adj.value() < previous {
                    p.follow.set(!reading);
                }
                p.latest.set_visible(reading && !p.follow.get());
            }
        });
        panel
            .latest
            .connect_clicked(move |_| adj.set_value(adj.upper() - adj.page_size()));
    }
    crate::wrap::add(&buttons, &panel.latest);
    let guidance = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    guidance.set_hexpand(true);
    guidance.append(&hint);
    guidance.append(&panel.task.options.approval);
    crate::wrap::add(&buttons, &guidance);
    for button in [
        &panel.stop_button,
        &panel.retry,
        &panel.preview_button,
        &panel.primary,
        &panel.send,
    ] {
        crate::wrap::add(&buttons, button);
    }
    body.append(&buttons);
    let keys = gtk::EventControllerKey::new();
    let weak = Rc::downgrade(panel);
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Escape
            && let Some(panel) = weak.upgrade()
        {
            if !panel.task.options.collapse(true) {
                show(&panel.host);
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    body.add_controller(keys);
    panel.rule_pages(&body);
    gtk::ScrolledWindow::builder()
        .min_content_width(350)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&panel.rules.pages)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a disposable graphical session and home"]
    fn chat_provider_matrix() {
        adw::init().unwrap();
        let app = adw::Application::builder()
            .application_id("org.example.DriftChatTest")
            .build();
        app.register(None::<&gtk::gio::Cancellable>).unwrap();
        let resources = drift_shell::places::find_resources(|_| None, None, &crate::source_root());
        let engine = crate::engine::Shared::new(&resources);
        crate::config::start(Some(&engine));
        let doc = engine.run("doc.new", json!({})).unwrap();
        let host = Window::new(&app, &engine, &crate::config::colors(), &doc);
        let project = std::env::temp_dir().join(format!("drift-chat-dock-{}", std::process::id()));
        std::fs::create_dir(&project).unwrap();
        host.open_folder(&project, &crate::sidebar::icon_folder());
        let before = gtk::Window::list_toplevels().len();
        let git = host.git_view();
        let (workspace, root) = host.workspace().unwrap();
        git.show_history(workspace, root, None);
        assert!(git.showing());
        assert_eq!(
            gtk::Window::list_toplevels().len(),
            before,
            "Git belongs in the editor"
        );
        git.close();
        assert!(!git.showing());
        show(&host);
        assert!(
            !app.windows()
                .iter()
                .any(|w| w.title().as_deref() == Some("Ask Drift"))
        );
        assert!(!gtk::Window::list_toplevels().iter().any(|w| {
            w.downcast_ref::<gtk::Window>()
                .is_some_and(|dialog| dialog.title().as_deref() == Some("Ask Drift"))
        }));
        let dock = host.chat();
        let p = dock.panel.borrow().clone().unwrap();
        p.transcript.buffer().set_text("Keep this conversation");
        p.receive(&json!({"review":"review", "patches":[
            {"id":1,"path":"a","line":1,"old":"x","new":"y"},
            {"id":2,"path":"a","line":3,"old":"z","new":"w"}
        ]}));
        assert!(p.changes.get_visible() && !p.selection.get_visible() && !p.send.is_sensitive());
        let buffer = p.transcript.buffer();
        assert_eq!(
            buffer.text(&buffer.start_iter(), &buffer.end_iter(), true),
            "Keep this conversation"
        );
        p.expand_diff.emit_clicked();
        assert!(git.showing());
        p.hunks.set_selected(1);
        assert!(git.showing());

        let buttons = p.changes.last_child().unwrap();
        buttons
            .first_child()
            .and_downcast::<gtk::FlowBoxChild>()
            .and_then(|cell| cell.child())
            .and_downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked();
        assert_eq!(p.selection.text(), "1 2");
        assert!(p.send.is_sensitive());
        buttons
            .last_child()
            .and_downcast::<gtk::FlowBoxChild>()
            .and_then(|cell| cell.child())
            .and_downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked();
        assert_eq!(p.selection.text(), "");
        assert!(!p.send.is_sensitive());
        p.busy(false);
        assert!(!git.showing());
        p.transcript.buffer().set_text("");
        assert!(p.provider.is::<gtk::Button>() && !p.provider.is::<gtk::DropDown>());
        assert!(p.model.is::<gtk::DropDown>() && p.model.parent().is_some());
        let view = dock.split.end_child().unwrap();
        assert!(view.is_ancestor(&host.window));
        fn has_rules(widget: &gtk::Widget) -> bool {
            if widget
                .downcast_ref::<gtk::Button>()
                .is_some_and(|b| b.label().as_deref() == Some("Rules"))
            {
                return true;
            }
            let mut child = widget.first_child();
            while let Some(w) = child {
                if has_rules(&w) {
                    return true;
                }
                child = w.next_sibling();
            }
            false
        }
        assert!(has_rules(&view));
        p.mode.set_selected(3);
        assert_eq!(p.primary.label().as_deref(), Some("Review request"));
        assert!(
            p.question
                .tooltip_text()
                .unwrap()
                .contains("Return to review")
        );
        p.check_workspace_options();
        assert!(p.receive(
            &json!({"action":"send","workspace":"Check failed","repair_attempt":1,
            "sharing":"edits and output","details":"full request"})
        ));
        let page = p.transcript.buffer();
        assert!(
            !page
                .text(&page.start_iter(), &page.end_iter(), true)
                .contains("Check failed")
        );
        assert!(!p.inspector.get_visible() && p.inspect.get_visible());
        p.inspect.emit_clicked();
        assert!(p.inspector.get_visible());
        let body = p.details.buffer();
        assert_eq!(
            body.text(&body.start_iter(), &body.end_iter(), true),
            "full request"
        );
        assert_eq!(p.send.label().as_deref(), Some("Send for revision"));
        assert!(p.receive(&json!({"action":"run","workspace":"Review command","target":"test"})));
        assert_eq!(p.send.label().as_deref(), Some("Run make test"));
        let (tx, rx) = std::sync::mpsc::channel();
        p.input.replace(Some(tx));
        p.send();
        assert_eq!(rx.try_recv().unwrap(), "run");
        assert!(rx.try_recv().is_err());
        p.stop();
        assert!(p.receive(&json!({"live":{"path":"one.py","kind":"Editing","note":"Preview, not applied yet.","rows":[[1,"-","x=1"],[1,"+","x=2"]],"focus":1}})));
        let writing = p.task.writing.buffer();
        let written = writing.text(&writing.start_iter(), &writing.end_iter(), true);
        assert!(written.starts_with("Editing   /   one.py\nPreview, not applied yet.\n\n"));
        fn projected(widget: &gtk::Widget) -> bool {
            if let Some(text) = widget.downcast_ref::<gtk::TextView>() {
                let b = text.buffer();
                let s = b.text(&b.start_iter(), &b.end_iter(), true);
                if s.contains("x=1") && s.contains("x=2") {
                    return true;
                }
            }
            let mut child = widget.first_child();
            while let Some(w) = child {
                if projected(&w) {
                    return true;
                }
                child = w.next_sibling();
            }
            false
        }
        assert!(projected(host.window.upcast_ref()));
        assert!(!projected(view.upcast_ref()));
        assert!(p.receive(&json!({"action":"check","title":"Review","workspace":"Change x"})));
        assert_eq!(p.send.label().as_deref(), Some("Check"));
        p.stop();
        assert!(!projected(host.window.upcast_ref()));
        p.mode.set_selected(0);
        p.question.buffer().set_text("draft stays");
        p.rules.toggle.emit_clicked();
        assert_eq!(p.rules.pages.visible_child_name().as_deref(), Some("rules"));
        p.cancel_rules();
        assert!(
            p.rules
                .receive(&json!({"report":"Summary","choices":["logging"]}))
        );
        assert!(
            !p.rules
                .receive(&json!({"proposal":"Review","capability":"logging"}))
        );
        p.rules.clear();
        assert_eq!(p.rules.pages.visible_child_name().as_deref(), Some("chat"));
        assert_eq!(p.draft().as_str(), "draft stays");
        p.question.buffer().set_text("");
        p.receive(&json!({"log":{"action":"open","id":41,"turns":[
            {"user":"First","assistant":"Hello","references":"History · 1 match","plain":false,"model":"fixture"}]}}));
        assert!(p.transcript.buffer().char_count() > 0);
        assert!(p.history.borrow().is_empty());
        p.receive(&json!({"log":{"action":"new","id":42}}));
        assert_eq!(p.transcript.buffer().char_count(), 0);
        assert_eq!(p.log.current.get(), Some(42));
        p.log.recall.set_active(true);
        p.stop();
        assert!(!p.log.recall.is_active());
        p.set_models(&["fixture".into()]);
        p.model.set_selected(1);
        p.question.buffer().set_text("draft");
        assert!(p.receive(&json!({"activity":{"kind":"project","state":"running"}})));
        assert!(p.status.text().contains("Scanning project"));
        assert!(!p.send.is_sensitive() && p.transcript.buffer().char_count() == 0);
        p.receive(&json!({"preview":"internal request","path":""}));
        assert_eq!(p.transcript.buffer().char_count(), 0);
        p.stop();
        p.busy(true);
        let (tx, rx) = std::sync::mpsc::channel();
        p.input.replace(Some(tx));
        p.direct.set(true);
        p.receive(&json!({"preview":"private","path":""}));
        assert_eq!(rx.try_recv().unwrap(), "send");
        let waiting = p.transcript.buffer();
        let transcript = || waiting.text(&waiting.start_iter(), &waiting.end_iter(), true);
        assert_eq!(transcript(), "You\ndraft\n");
        p.receive(&json!({"event":{"text":" \n"}}));
        assert_eq!(transcript(), "You\ndraft\n");
        p.receive(&json!({"error":"offline"}));
        p.busy(false);
        assert_eq!(p.draft(), "draft");
        assert!(!transcript().contains("Drift"));
        p.busy(true);
        p.direct.set(true);
        p.receive(&json!({"preview":"private","path":""}));
        assert_eq!(rx.try_recv().unwrap(), "send");
        p.receive(&json!({"event":{"text":"Hel"}}));
        assert!(transcript().contains("Drift  ·  fixture\nHel"));
        p.receive(&json!({"event":{"text":"lo"}}));
        assert_eq!(transcript().matches("Drift  ·  fixture").count(), 1);
        assert!(!p.receive(&json!({"event":"done"})));
        assert_eq!(p.history.borrow()[0]["assistant"], "Hello");
        p.busy(false);
        p.busy(true);
        p.catalog_result(&json!({"error":"offline"}));
        p.busy(false);
        assert_eq!(p.selected_model().as_deref(), Some("fixture"));
        assert!(p.status.text().contains("offline") && p.model.is_sensitive());
        assert_eq!(p.history.borrow()[0]["assistant"], "Hello");
        host.window.present();
        assert!(p.project.is_active());
        let settle = || {
            let context = gtk::glib::MainContext::default();
            for _ in 0..25 {
                while context.pending() {
                    context.iteration(false);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        p.inspector.set_visible(true);
        let settings_visible = p.settings.is_visible();
        p.settings.set_visible(true);
        let sizes = || {
            settle();
            [
                p.question.upcast_ref::<gtk::Widget>(),
                p.transcript.upcast_ref(),
                p.details.upcast_ref(),
                host.window.upcast_ref(),
                p.scope.upcast_ref(),
                p.project.upcast_ref(),
            ]
            .map(|view| view.pango_context().font_description().unwrap().size())
        };
        let original = sizes();
        p.question.buffer().set_text("Keep this draft");
        crate::editor::font_size(Some(6.0));
        let zoom = drift_shell::chrome::scale(
            crate::editor::metrics::look().font_size,
            crate::editor::metrics::settled_size(),
        );
        for (now, before) in sizes().into_iter().zip(original) {
            assert!(now > before, "chat text did not grow: {before} to {now}");
            assert!(
                (f64::from(now) / f64::from(before) - zoom).abs() < 0.02,
                "zoom should apply once"
            );
        }
        crate::editor::font_size(Some(-8.0));
        for (now, before) in sizes().into_iter().zip(original) {
            assert!(now < before, "chat text did not shrink: {before} to {now}");
        }
        crate::editor::font_size(None);
        assert_eq!(sizes(), original);
        p.inspector.set_visible(false);
        p.settings.set_visible(settings_visible);
        assert_eq!(p.draft(), "Keep this draft");
        assert!(p.scope.text().contains("Committed excerpts"));
        p.question.buffer().set_text("What does this repo do?");
        p.busy(true);
        p.direct.set(true);
        p.receive(&json!({"preview":"committed excerpts","path":"","project_reference":"Project · README.md","project_id":"a"}));
        assert!(rx.try_recv().is_err() && !p.inspector.is_visible());
        p.inspect.emit_clicked();
        assert!(p.inspector.is_visible());
        assert!(p.reviewed_project.borrow().is_none());
        p.send();
        assert_eq!(rx.try_recv().unwrap(), "send");
        assert_eq!(p.reviewed_project.borrow().as_deref(), Some("a"));
        assert!(transcript().contains("Project · README.md"));
        p.receive(&json!({"error":"offline"}));
        p.busy(false);
        p.question.buffer().set_text("Can you see my Drift rules?");
        p.busy(true);
        p.direct.set(true);
        p.receive(&json!({"preview":"private","path":"","rule_reference":"Project rules · 1","confirm_rules":true}));
        assert!(rx.try_recv().is_err());
        assert!(!p.inspector.is_visible() && p.inspect.is_visible());
        p.send();
        assert_eq!(rx.try_recv().unwrap(), "send");
        assert!(transcript().contains("Project rules · 1"));
        p.receive(&json!({"event":{"text":"Use the logger"}}));
        assert!(!p.receive(&json!({"event":"done"})));
        p.busy(false);
        assert_eq!(p.history.borrow().len(), 1);
        p.question.buffer().set_text("Explain **this**");
        p.busy(true);
        p.direct.set(true);
        p.receive(&json!({"preview":"private","path":""}));
        assert_eq!(rx.try_recv().unwrap(), "send");
        let raw = "\n\n## Heading\n\nRuns as `git`.\n\n```sh\n#!/bin/sh\n  echo 'a * b'\n```\n\n- **Check** the result 🦀";
        p.receive(&json!({"event":{"text":raw}}));
        assert!(!p.receive(&json!({"event":"done"})));
        let buf = p.transcript.buffer();
        let rendered = buf.text(&buf.start_iter(), &buf.end_iter(), true);
        assert!(rendered.contains("Hello") && rendered.contains("Explain **this**"));
        assert!(rendered.contains("Runs as git.") && rendered.contains("• Check the result 🦀"));
        assert!(rendered.contains("#!/bin/sh\n  echo 'a * b'") && !rendered.contains("```"));
        assert_eq!(p.history.borrow()[1]["assistant"], raw);
        p.busy(false);
        p.question.buffer().set_text("Explain");
        p.busy(true);
        p.direct.set(true);
        p.receive(&json!({"preview":"private","path":""}));
        assert_eq!(rx.try_recv().unwrap(), "send");
        let ruby = "🦀 Example\n\n```rb\ndef connect\n  puts \"hello\"\nend\n```\n\nMore";
        p.receive(&json!({"event":{"text":ruby}}));
        assert!(!p.receive(&json!({"event":"done"})));
        let rendered = buf.text(&buf.start_iter(), &buf.end_iter(), true);
        let tags_at = |word: &str| {
            let before = &rendered[..rendered.find(word).unwrap()];
            buf.iter_at_offset(before.chars().count() as i32).tags()
        };
        assert!(
            tags_at("def connect")
                .iter()
                .any(|tag| tag.name().as_deref() == Some("syntax-keyword"))
        );
        assert!(
            tags_at("hello")
                .iter()
                .any(|tag| tag.name().as_deref() == Some("syntax-string"))
        );
        assert!(
            tags_at("def connect")
                .iter()
                .any(|tag| tag.indent() < 0 && tag.paragraph_background_rgba().is_some())
        );
        assert!(
            !tags_at("Example")
                .iter()
                .any(|tag| tag.name().as_deref() == Some("syntax-keyword"))
        );
        assert_eq!(p.history.borrow()[2]["assistant"], ruby);
        let speaker = buf.tag_table().lookup("speaker").unwrap();
        assert!(tags_at("You").contains(&speaker) && !tags_at("Drift").contains(&speaker));
        let drift = buf.tag_table().lookup("drift-speaker").unwrap();
        assert!(tags_at("Drift").contains(&drift) && !tags_at("You").contains(&drift));
        assert!(!tags_at("Example").contains(&drift));
        let orange = drift.foreground_rgba().unwrap();
        assert!(orange.red() > orange.green() && orange.green() > orange.blue());
        assert!(!tags_at("Example").contains(&speaker));
        let purple = speaker.foreground_rgba().unwrap();
        assert!(purple.blue() > purple.red() && purple.red() > purple.green());
        assert!(p.draft().is_empty());
        p.excerpts.replace(vec![
            json!({"path":"file.py","first":3,"last":5,"text":"a\nb\nc"}),
        ]);
        assert!(!p.plain());
        assert_eq!(excerpt_label(&p.excerpts.borrow()[0]), "file.py:3-5");
        p.busy(false);
        p.question.buffer().set_text("What does this code do?");
        p.busy(true);
        p.direct.set(true);
        p.receive(&json!({"preview":"private","path":""}));
        assert_eq!(rx.try_recv().unwrap(), "send");
        assert!(!p.inspector.get_visible());
        p.receive(&json!({"event":{"text":"selected"}}));
        assert!(!p.receive(&json!({"event":"done"})));
        assert!(p.excerpts.borrow().is_empty());
        assert_eq!(p.history.borrow().len(), 3);
        p.busy(false);
        p.files.emit_clicked();
        p.attach("one.py");
        assert!(p.source.is_active());
        assert!(!p.plain());
        assert_eq!(p.primary.label().as_deref(), Some("Send"));
        assert!(p.preview_button.get_visible());
        p.question.buffer().set_text("Explain the file");
        p.busy(true);
        p.receive(&json!({"preview":"private","path":"one.py"}));
        assert!(!p.inspector.get_visible() && rx.try_recv().is_err());
        p.inspect.emit_clicked();
        assert!(p.inspector.get_visible() && rx.try_recv().is_err());
        p.busy(false);
        p.busy(true);
        p.direct.set(true);
        p.receive(&json!({"preview":"private","path":"one.py"}));
        assert_eq!(rx.try_recv().unwrap(), "send");
        assert!(!p.inspector.get_visible() && rx.try_recv().is_err());
        p.receive(&json!({"event":{"text":"file answer"}}));
        assert!(!p.receive(&json!({"event":"done"})));
        assert_eq!(p.history.borrow().len(), 3);
        p.busy(false);
        p.source.set_active(false);
        p.attach("two.py");
        assert!(!p.source.is_active());
        p.files.emit_clicked();
        assert!(!p.source.is_active() && p.file.text().is_empty());
        p.files.emit_clicked();
        p.file.set_text("typed.py");
        assert!(p.source.is_active());
        p.clear();
        assert!(p.history.borrow().is_empty());
        p.question.buffer().set_text("draft");
        p.append("partial");
        show(&host);
        assert!(!view.get_visible());
        p.append(" answer");
        show(&host);
        assert!(view.get_visible());
        assert_eq!(p.draft(), "draft");
        assert_eq!(p.transcript.buffer().char_count(), 14);
        p.set_models(&["fixture".into()]);
        p.model.set_selected(1);
        assert!(!p.settings.get_visible());
        p.setup.emit_clicked();
        assert!(p.settings.get_visible());
        assert_eq!(p.summary.text(), "Done");
        p.setup.emit_clicked();
        assert!(!p.settings.get_visible());
        let long = "local/".to_string() + &"a".repeat(100);
        p.set_models(std::slice::from_ref(&long));
        p.model.set_selected(1);
        assert_eq!(p.selected_model().as_deref(), Some(long.as_str()));
        assert!(
            p.model.measure(gtk::Orientation::Horizontal, -1).0 <= 240,
            "long names must fit beside Port"
        );
        p.set_models(&["fixture".into()]);
        p.model.set_selected(1);
        p.clear();
        assert_eq!(p.selected_model().as_deref(), Some("fixture"));
        p.catalog_result(&json!({"models":["a","fixture"]}));
        assert_eq!(p.model.selected(), 2);
        let local = drift_shell::settings::AI_PROVIDERS[3];
        p.configure(local, 1234);
        p.set_models(&["fixture".into()]);
        p.model.set_selected(1);
        p.configure(local, 1234);
        assert_eq!(p.selected_model().as_deref(), Some("fixture"));
        p.configure(local, 11434);
        assert_eq!(p.provider.label().as_deref(), Some("Local · 11434"));
        assert!(p.selected_model().is_none() && !p.model.is_sensitive());
        p.catalog_result(&json!({"models":[]}));
        assert!(p.status.text().contains("No models"));
        assert_eq!(p.transcript.buffer().char_count(), 0);
        let editor = host.front_editor().unwrap();
        let view = editor.view();
        engine
            .run(
                "edit.insert",
                json!({"view":view,"text":"zero\none\ntwo\nomit\nfour"}),
            )
            .unwrap();
        engine
            .run(
                "cursor.set_all",
                json!({"view":view,"cursors":[
                    {"anchor":{"line":3,"column":0},"head":{"line":1,"column":0}},
                    {"anchor":{"line":4,"column":1},"head":{"line":4,"column":4}}
                ]}),
            )
            .unwrap();
        p.add_code.emit_clicked();
        assert_eq!(p.excerpts.borrow().len(), 2);
        assert_eq!(p.excerpts.borrow()[0]["text"], "one\ntwo\n");
        assert_eq!(p.excerpts.borrow()[0]["last"], 3);
        assert_eq!(p.excerpts.borrow()[1]["text"], "our");
        assert_eq!(p.primary.label().as_deref(), Some("Send"));
        assert!(p.preview_button.get_visible());
        p.attached
            .first_child()
            .unwrap()
            .downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked();
        assert_eq!(p.excerpts.borrow().len(), 1);
        p.clear();
        engine.run("edit.undo", json!({"view":view})).unwrap();
        // Check the allocated header at a typical width and the dock minimum.
        host.window.present();
        p.configure(drift_shell::settings::AI_PROVIDERS[0], 11434);
        p.mode.set_selected(3);
        p.set_models(&["fixture".into()]);
        p.model.set_selected(1);
        settle();
        let sidebar = dock.split.end_child().unwrap();
        let resize = |width| {
            dock.split
                .set_position(dock.split.position() + sidebar.width() - width);
            settle();
            assert_eq!(sidebar.width(), width);
        };
        let check_header = |model: &str| {
            let heading = "Agent · GitHub Copilot\n";
            assert_eq!(p.summary.text().as_str(), format!("{heading}{model}"));
            let layout = p.summary.layout();
            assert!(!layout.is_ellipsized());
            let agent = layout.index_to_pos(0);
            let name = layout.index_to_pos(heading.len() as i32);
            assert_eq!(name.x(), agent.x());
            assert!(name.y() > agent.y());
            layout.line_count()
        };
        for width in [480, 350] {
            resize(width);
            assert_eq!(check_header("fixture"), 2);
        }
        crate::editor::font_size(Some(7.0));
        settle();
        resize(350);
        p.mode.set_selected(0);
        settle();
        resize(350);
        for button in [&p.primary, &p.preview_button] {
            assert!(button.is_mapped());
            let bounds = button.compute_bounds(&sidebar).unwrap();
            assert!(
                bounds.x() >= 0.0 && bounds.x() + bounds.width() <= 350.0,
                "{bounds:?}"
            );
        }
        p.mode.set_selected(3);
        let row = crate::wrap::row(4);
        for label in ["Replace", "Replace All", "Find in Selection", "Next"] {
            crate::wrap::add(&row, &gtk::Button::with_label(label));
        }
        let measure = |width| row.measure(gtk::Orientation::Vertical, width).0;
        assert!(measure(300) > measure(1000));
        crate::editor::font_size(None);
        settle();

        let long = "local/".to_owned() + &"a".repeat(100);
        p.set_models(std::slice::from_ref(&long));
        p.model.set_selected(1);
        settle();
        assert!(check_header(&long) > 2);
        assert_eq!(sidebar.width(), 350);

        // Keep the reading position through a raw delta and the final Markdown layout.
        p.mode.set_selected(0);
        p.set_models(&["fixture".into()]);
        p.model.set_selected(1);
        p.question.buffer().set_text("Long answer");
        p.busy(true);
        p.direct.set(true);
        p.receive(&json!({"preview":"private","path":""}));
        assert!(p.pending.borrow().is_some());
        settle();
        p.receive(&json!({"event":{"text":"paragraph\n\n".repeat(120)}}));
        settle();
        let adj = p.transcript.vadjustment().unwrap();
        assert!(adj.page_size() > 0.);
        assert!(
            !Panel::above_latest(&adj),
            "reply should follow to the end, at {} of {}",
            adj.value(),
            adj.upper()
        );
        assert!(adj.upper() > adj.page_size() + 300.);
        adj.set_value(140.);
        p.receive(&json!({"event":{"text":"more"}}));
        settle();
        assert!((adj.value() - 140.).abs() < 2., "stream at {}", adj.value());
        assert!(!p.receive(&json!({"event":"done"})));
        p.busy(false);
        settle();
        assert!(
            (adj.value() - 140.).abs() < 2.,
            "completion at {}",
            adj.value()
        );
        assert!(p.latest.is_visible());
        p.latest.emit_clicked();
        settle();
        assert!(!p.latest.is_visible() && !Panel::above_latest(&adj));
        p.clear();
        p.append("Unsaved answer");
        p.question.buffer().set_text("Unsent draft");
        p.file.set_text("one.py");
        let new_chat = p
            .log
            .toggle
            .parent()
            .unwrap()
            .next_sibling()
            .and_downcast::<gtk::FlowBoxChild>()
            .and_then(|cell| cell.child())
            .unwrap()
            .downcast::<gtk::Button>()
            .unwrap();
        assert_eq!(new_chat.label().as_deref(), Some("New Chat"));
        new_chat.emit_clicked();
        assert!(!p.receive(&json!({"error":"History unavailable"})));
        p.stop();
        assert_eq!(p.draft(), "Unsent draft");
        assert_eq!(p.file.text(), "one.py");
        assert_eq!(transcript(), "Unsaved answer");
        p.receive(&json!({"log":{"action":"new","id":43}}));
        assert!(p.draft().is_empty() && p.file.text().is_empty() && transcript().is_empty());
        p.question.buffer().set_text("sensitive");
        host.close_folder();
        assert!(dock.panel.borrow().is_none() && dock.split.end_child().is_none());
        assert!(p.draft().is_empty());
        std::fs::remove_dir(&project).unwrap();
        let p = controls(&host, &std::env::temp_dir());
        let providers = drift_shell::settings::AI_PROVIDERS;
        assert_eq!(providers.len(), 4);
        for provider in 0..4 {
            for mode in 0..4 {
                p.configure(providers[provider], 11434);
                assert_eq!(p.service.get(), providers[provider].0);
                assert_eq!(p.port.get(), 11434);
                p.mode.set_selected(mode);
                p.set_models(&["fixture".into()]);
                p.model.set_selected(1);
                p.file.set_text("one.py");
                p.question.buffer().set_text("goal");
                p.source.set_active(true);
                let message = match mode {
                    0 => json!({"preview":"private"}),
                    1 => json!({"plan":"local"}),
                    _ => json!({"review":"diff"}),
                };
                assert!(p.receive(&message));
                assert!(p.send.is_sensitive());
                p.configure(providers[(provider + 1) % 4], 11434);
                assert_eq!(p.port.get(), 11434);
                assert!(!p.send.is_sensitive());
                assert!(
                    p.selected_model().is_none()
                        && !p.model.is_sensitive()
                        && p.file.text().is_empty()
                );
                assert!(!p.source.is_active() && p.draft().is_empty());
                assert_eq!(p.transcript.buffer().char_count(), 0);
            }
        }
        assert!(
            !engine.run("doc.info", json!({"doc":doc["id"]})).unwrap()["dirty"]
                .as_bool()
                .unwrap()
        );
    }
}
