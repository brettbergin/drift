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
    time::Duration,
};

struct Panel {
    host: Window,
    folder: PathBuf,
    provider: gtk::DropDown,
    mode: gtk::DropDown,
    model: gtk::DropDown,
    reload: gtk::Button,
    port: gtk::Entry,
    port_label: gtk::Label,
    file: gtk::Entry,
    selection: gtk::Entry,
    snapshot: RefCell<Value>,
    question: gtk::Entry,
    source: gtk::CheckButton,
    transcript: gtk::TextView,
    send: gtk::Button,
    view: gtk::Button,
    status: gtk::Label,
    reference: RefCell<String>,
    input: RefCell<Option<Sender<String>>>,
    handoff: RefCell<Value>,
    generation: Cell<u64>,
}

impl Panel {
    fn append(&self, text: &str) {
        let buffer = self.transcript.buffer();
        buffer.insert(&mut buffer.end_iter(), text);
        self.transcript
            .scroll_to_iter(&mut buffer.end_iter(), 0.0, false, 0.0, 0.0);
    }

    fn busy(&self, busy: bool) {
        self.transcript.set_editable(false);
        self.selection.set_visible(false);
        self.selection.set_text("");
        if !busy {
            self.snapshot.take();
        }
        self.send.set_label("Send");
        self.send.set_sensitive(false);
        self.provider.set_sensitive(!busy);
        self.mode.set_sensitive(!busy);
        self.model
            .set_sensitive(!busy && self.model.model().is_some_and(|m| m.n_items() > 1));
        self.reload.set_sensitive(!busy);
        self.port.set_sensitive(!busy);
        self.file.set_sensitive(!busy);
        self.source.set_sensitive(!busy);
        self.question.set_sensitive(!busy);
    }

    fn stop(&self) {
        self.generation.set(self.generation.get() + 1);
        if let Some(input) = self.input.take() {
            let _ = input.send("stop".to_owned());
        }
        self.busy(false);
        self.status.set_label("Stopped.");
    }

    fn clear(&self) {
        self.stop();
        self.handoff.take();
        self.file.set_text("");
        self.question.set_text("");
        self.reference.borrow_mut().clear();
        self.view.set_sensitive(false);
        self.source.set_active(false);
        self.transcript.buffer().set_text("");
        self.status.set_label("Cleared.");
    }

    fn send(&self) {
        if root(&self.host).as_ref() != Some(&self.folder) {
            self.clear();
            return;
        }
        self.send.set_sensitive(false);
        match self.send.label().as_deref() {
            Some("Check") | Some("Apply") => {
                let applying = self.send.label().as_deref() == Some("Apply");
                self.selection.set_sensitive(false);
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
        self.status.set_label("Waiting for provider...");
        if let Some(input) = self.input.borrow().as_ref() {
            let _ = input.send("send".to_owned());
        }
    }

    fn receive(&self, value: &Value) -> bool {
        if let Some(review) = value["review"].as_str() {
            if self.mode.selected() == 3 {
                self.append(&format!("\n{review}\n"));
            } else {
                self.transcript.buffer().set_text(review);
            }
            self.selection.set_text("");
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
            self.question.set_text("Review the approved plan.");
            self.source.set_active(false);
            self.status
                .set_label("Plan approved locally. Preview again before sharing.");
            return false;
        } else if let Some(preview) = value["preview"].as_str() {
            self.selection.set_visible(false);
            self.send.set_label("Send");
            self.append(&format!("\n{preview}\n\n"));
            self.reference.replace(format!(
                "\nSnapshot {} @ {}\n{}\n",
                value["path"],
                value["revision"],
                value["reference"].as_str().unwrap_or_default()
            ));
            self.view.set_sensitive(value["path"] != "");
            self.send.set_sensitive(true);
            self.status
                .set_label("Review above. Send shares this turn with the selected provider.");
        } else if let Some(err) = value["error"].as_str() {
            self.append(&format!("\n{err}\n"));
            self.status
                .set_label(err.lines().next().unwrap_or("Stopped."));
            return false;
        } else if let Some(text) = value["event"]["text"].as_str() {
            self.append(text);
        } else if value["event"] == "done" {
            self.status
                .set_label("Finished. Only the next preview is sent on a new turn.");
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
        self.model.set_model(Some(&list));
        self.model.set_selected(selected);
        self.model.set_sensitive(!ids.is_empty());
        self.reload.set_label(if ids.is_empty() {
            "Load Models"
        } else {
            "Refresh"
        });
    }

    fn catalog_result(&self, value: &Value) {
        let ids =
            serde_json::from_value::<Vec<String>>(value["models"].clone()).unwrap_or_default();
        self.set_models(&ids);
        self.status
            .set_label(value["error"].as_str().unwrap_or(if ids.is_empty() {
                "No models available. Check the provider and try again."
            } else {
                "Models loaded. Review your selection before sending."
            }));
    }

    fn service(&self) -> Option<&'static str> {
        ["copilot", "anthropic", "openai", "local"]
            .get(self.provider.selected() as usize)
            .copied()
    }

    fn load_models(self: &Rc<Self>) {
        if self.input.borrow().is_some() || root(&self.host).as_ref() != Some(&self.folder) {
            return;
        }
        let Some(provider) = self.service() else {
            return;
        };
        let mut request = json!({"list_models":provider});
        if provider == "local" {
            request["port"] = json!(self.port.text().as_str());
        }
        self.model.set_sensitive(false);
        self.reload.set_sensitive(false);
        self.status.set_label("Loading available models...");
        self.start(request, true);
    }

    fn preview(self: &Rc<Self>) {
        self.stop();
        if root(&self.host).as_ref() != Some(&self.folder) {
            self.clear();
            return;
        }
        let Some(provider) = self.service() else {
            return;
        };
        let selected = self.selected_model();
        if self.mode.selected() != 1 && selected.is_none() {
            self.status
                .set_label("Load models and choose one before previewing.");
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
        let mut draft = json!({"provider":provider,"model":selected.as_deref().unwrap_or_default(),"mode":mode,"handoff":*self.handoff.borrow(),
            "path":self.file.text().as_str(),"include_source":self.source.is_active(),"prompt":self.question.text().as_str()});
        if provider == "local" {
            draft["port"] = json!(self.port.text().as_str());
        }
        self.view.set_sensitive(false);
        self.busy(true);
        self.status.set_label("Reading local policy...");
        self.start(draft, false);
    }

    fn start(self: &Rc<Self>, draft: Value, catalog: bool) {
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
            for _ in 0..64 {
                match rx.try_recv() {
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
    let panel = Rc::new(Panel {
        host: host.clone(),
        folder: folder.to_owned(),
        provider: gtk::DropDown::from_strings(&["GitHub Copilot", "Anthropic", "OpenAI", "Local"]),
        mode: gtk::DropDown::from_strings(&["Ask", "Plan", "Edit", "Agent"]),
        port_label: gtk::Label::builder().label("Port").visible(false).build(),
        port: gtk::Entry::builder()
            .text("1234")
            .width_chars(6)
            .max_width_chars(6)
            .visible(false)
            .tooltip_text("127.0.0.1 only. LM Studio uses 1234 and Ollama uses 11434.")
            .build(),
        model: gtk::DropDown::from_strings(&["Select model"]),
        reload: gtk::Button::with_label("Load Models"),
        file: gtk::Entry::builder()
            .placeholder_text("Tracked paths, separated by commas")
            .hexpand(true)
            .build(),
        snapshot: RefCell::default(),
        selection: gtk::Entry::builder()
            .placeholder_text("Hunks or whole files, e.g. 1 3 F2")
            .build(),
        question: gtk::Entry::builder()
            .placeholder_text("Ask a question about this project")
            .build(),
        source: gtk::CheckButton::with_label("Include committed source"),
        transcript: gtk::TextView::builder()
            .editable(false)
            .wrap_mode(gtk::WrapMode::WordChar)
            .build(),
        send: gtk::Button::with_label("Send"),
        view: gtk::Button::with_label("View file"),
        status: gtk::Label::new(Some(
            "Choose a provider and load models. Plan works offline.",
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
    panel.port.connect_changed(move |_| {
        if let Some(panel) = weak.upgrade() {
            panel.stop();
            panel.set_models(&[]);
            panel
                .status
                .set_label("Load models from the new local port.");
        }
    });
    let weak = Rc::downgrade(&panel);
    panel.provider.connect_selected_notify(move |_| {
        if let Some(panel) = weak.upgrade() {
            panel.clear();
            panel.set_models(&[]);
            let local = panel.provider.selected() == 3;
            panel.port.set_text("1234");
            panel.port.set_visible(local);
            panel.port_label.set_visible(local);
            panel.status.set_label(if local {
                "Check the port and load models from 127.0.0.1."
            } else {
                "Provider changed. Load models and select new context."
            });
        }
    });
    panel
}

fn root(host: &Window) -> Option<PathBuf> {
    host.folder()?;
    host.workspace_opened().map(|(_, path)| path)
}

pub(crate) struct Dock {
    split: gtk::Paned,
    panel: RefCell<Option<Rc<Panel>>>,
}

impl Dock {
    pub(crate) fn new(editor: &impl IsA<gtk::Widget>) -> Self {
        let split = gtk::Paned::new(gtk::Orientation::Horizontal);
        split.set_start_child(Some(editor));
        split.set_resize_end_child(false);
        split.set_shrink_end_child(false);
        split.set_shrink_start_child(false);
        Self {
            split,
            panel: RefCell::default(),
        }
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
            view.set_visible(false);
            return;
        }
        view.set_visible(true);
    } else {
        let panel = controls(host, &folder);
        if let Some(path) = host.front_path()
            && let Ok(name) = path.strip_prefix(&folder)
        {
            panel.file.set_text(&name.to_string_lossy());
        }
        let view = build(&panel);
        dock.split.set_end_child(Some(&view));
        dock.panel.replace(Some(panel));
        if dock.split.width() > 0 {
            dock.split.set_position((dock.split.width() - 390).max(0));
        }
    }
    if let Some(panel) = dock.panel.borrow().as_ref() {
        if panel.question.is_sensitive() {
            panel.question.grab_focus();
        } else if panel.selection.get_visible() && panel.selection.is_sensitive() {
            panel.selection.grab_focus();
        } else {
            panel.transcript.grab_focus();
        }
    }
}

fn build(panel: &Rc<Panel>) -> gtk::ScrolledWindow {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_start(12);
    body.set_margin_end(12);
    body.set_margin_top(12);
    body.set_margin_bottom(12);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let title = gtk::Label::new(Some("Ask Drift"));
    title.add_css_class("heading");
    title.set_hexpand(true);
    title.set_xalign(0.0);
    header.append(&title);
    let clear = gtk::Button::with_label("New Chat");
    clear.set_tooltip_text(Some("Stop and clear the conversation and file selection"));
    header.append(&clear);
    let collapse = gtk::Button::with_label("Hide");
    collapse.set_action_name(Some("win.flow.chat"));
    header.append(&collapse);
    body.append(&header);
    let repo = gtk::Label::new(Some(&panel.folder.to_string_lossy()));
    repo.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    body.append(&repo);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.append(&panel.mode);
    row.append(&panel.provider);
    row.append(&panel.reload);
    body.append(&row);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.append(&panel.model);
    panel.port_label.set_mnemonic_widget(Some(&panel.port));
    row.append(&panel.port_label);
    row.append(&panel.port);
    body.append(&row);
    let files = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    body.append(&panel.file);
    files.append(&panel.source);
    files.append(&panel.view);
    body.append(&files);
    body.append(
        &gtk::ScrolledWindow::builder()
            .vexpand(true)
            .min_content_height(110)
            .child(&panel.transcript)
            .build(),
    );
    panel.status.set_wrap(true);
    body.append(&panel.status);
    body.append(&panel.question);
    body.append(&panel.selection);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    panel.status.set_max_width_chars(38);
    let retry = gtk::Button::with_label("Retry");
    let stop = gtk::Button::with_label("Stop");
    let preview = gtk::Button::with_label("Preview");
    panel.view.set_sensitive(false);
    panel.busy(false);
    for (button, action) in [
        (&clear, Panel::clear as fn(&Panel)),
        (&stop, Panel::stop),
        (&panel.send, Panel::send),
    ] {
        let weak = Rc::downgrade(panel);
        button.connect_clicked(move |_| {
            if let Some(p) = weak.upgrade() {
                action(&p)
            }
        });
    }
    for button in [&preview, &retry] {
        let weak = Rc::downgrade(panel);
        button.connect_clicked(move |_| {
            if let Some(p) = weak.upgrade() {
                p.preview()
            }
        });
    }
    let weak = Rc::downgrade(panel);
    panel.question.connect_activate(move |_| {
        if let Some(p) = weak.upgrade() {
            p.preview()
        }
    });
    let weak = Rc::downgrade(panel);
    panel.view.connect_clicked(move |_| {
        if let Some(p) = weak.upgrade() {
            p.append(&p.reference.borrow())
        }
    });
    for button in [&stop, &retry, &preview, &panel.send] {
        buttons.append(button);
    }
    body.append(&buttons);
    let keys = gtk::EventControllerKey::new();
    let weak = Rc::downgrade(panel);
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Escape
            && let Some(panel) = weak.upgrade()
        {
            show(&panel.host);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    body.add_controller(keys);
    gtk::ScrolledWindow::builder()
        .min_content_width(350)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&body)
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
        assert!(p.model.is::<gtk::DropDown>());
        let view = dock.split.end_child().unwrap();
        assert!(view.is_ancestor(&host.window));
        p.question.set_text("draft");
        p.append("partial");
        show(&host);
        assert!(!view.get_visible());
        p.append(" answer");
        show(&host);
        assert!(view.get_visible());
        assert_eq!(p.question.text(), "draft");
        assert_eq!(p.transcript.buffer().char_count(), 14);
        p.set_models(&["fixture".into()]);
        p.model.set_selected(1);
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
        p.port.set_text("123");
        assert!(p.selected_model().is_none() && !p.model.is_sensitive());
        p.catalog_result(&json!({"models":[]}));
        assert!(p.status.text().contains("No models"));
        assert_eq!(p.transcript.buffer().char_count(), 0);
        p.question.set_text("sensitive");
        host.close_folder();
        assert!(dock.panel.borrow().is_none() && dock.split.end_child().is_none());
        assert!(p.question.text().is_empty());
        std::fs::remove_dir(&project).unwrap();
        let p = controls(&host, &std::env::temp_dir());
        assert_eq!(p.provider.model().unwrap().n_items(), 4);
        for provider in 0..4 {
            for mode in 0..4 {
                p.provider.set_selected(provider);
                assert_eq!(p.port.get_visible(), provider == 3);
                assert_eq!(p.port.text(), "1234");
                if provider == 3 {
                    p.port.set_text("11434");
                }
                p.mode.set_selected(mode);
                p.set_models(&["fixture".into()]);
                p.model.set_selected(1);
                p.file.set_text("one.py");
                p.question.set_text("goal");
                p.source.set_active(true);
                let message = match mode {
                    0 => json!({"preview":"private"}),
                    1 => json!({"plan":"local"}),
                    _ => json!({"review":"diff"}),
                };
                assert!(p.receive(&message));
                assert!(p.send.is_sensitive());
                p.provider.set_selected((provider + 1) % 4);
                assert!(!p.send.is_sensitive());
                assert!(
                    p.selected_model().is_none()
                        && !p.model.is_sensitive()
                        && p.file.text().is_empty()
                );
                assert!(!p.source.is_active() && p.question.text().is_empty());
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
