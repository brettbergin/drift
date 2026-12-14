//! An independent review surface in the same sidebar. The helper can
//! suggest a choice. Only the native console can adopt a standard.
use super::{Panel, Rc, Value, json, root};
use drift_shell::flow_console::Section;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};

#[derive(Default)]
pub(super) struct Assistant {
    pub(super) toggle: gtk::Button,
    pub(super) pages: gtk::Stack,
    goal: gtk::Entry,
    path: gtk::Entry,
    result: gtk::TextView,
    status: gtk::Label,
    picker: gtk::DropDown,
    action: gtk::Button,
    cancel: gtk::Button,
    pending: RefCell<Option<Value>>,
    sending: Cell<bool>,
}

impl Assistant {
    fn reset(&self) {
        self.pending.take();
        self.sending.set(false);
        self.picker.set_visible(false);
        self.action.set_visible(false);
        self.cancel.set_visible(false);
    }
    pub(super) fn clear(&self) {
        self.reset();
        self.goal.set_text("");
        self.path.set_text("");
        self.result.buffer().set_text("");
        if self.pages.child_by_name("chat").is_some() {
            self.pages.set_visible_child_name("chat");
        }
    }
    pub(super) fn receive(&self, value: &Value) -> bool {
        if let Some(report) = value["report"].as_str() {
            if let Some(preview) = value["preview"].as_str() {
                self.sending.set(true);
                self.status.set_label("Review the request below. Send shares the listed project metadata with the selected model.");
                self.result
                    .buffer()
                    .set_text(&format!("{preview}\n\nLocal only\n{report}"));
                self.action.set_label("Send to Model");
            } else {
                self.result.buffer().set_text(report);
                let names: Vec<_> = value["choices"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect();
                if names.is_empty() {
                    self.reset();
                    self.status.set_label("No new standards found.");
                    return false;
                }
                self.picker.set_model(Some(&gtk::StringList::new(&names)));
                self.picker.set_selected(0);
                self.picker.set_visible(true);
                self.status.set_label(
                    "Choose a standard below or ask the model to compare implementations.",
                );
                self.action.set_label("Simulate");
            }
            self.action.set_visible(true);
            return true;
        }
        self.reset();
        if let Some(proposal) = value["proposal"].as_str() {
            self.result.buffer().set_text(proposal);
            self.pending.replace(Some(value.clone()));
            self.status.set_label("Pending review · No changes made");
            self.action.set_label("Review in Rules");
            self.action.set_visible(true);
        } else {
            self.status.set_label(
                value["error"]
                    .as_str()
                    .unwrap_or("Could not read this proposal. Scan again."),
            );
        }
        false
    }
}
impl Panel {
    pub(super) fn cancel_rules(&self) {
        self.generation.set(self.generation.get() + 1);
        if let Some(input) = self.input.take() {
            let _ = input.send("stop".to_owned());
        }
        self.rules.reset();
    }
    fn scan(self: &Rc<Self>, compare: bool) {
        if root(&self.host).as_ref() != Some(&self.folder) {
            return;
        }
        let assistant = &self.rules;
        let goal = if compare {
            assistant.goal.text().to_string()
        } else {
            String::new()
        };
        if compare && goal.trim().is_empty() {
            assistant
                .status
                .set_label("Describe the convention you want to enforce.");
            return;
        }
        if compare && self.selected_model().is_none() {
            assistant
                .status
                .set_label("Load a model in chat first, or choose an implementation locally.");
            return;
        }
        self.cancel_rules();
        assistant.cancel.set_visible(true);
        assistant.status.set_label("Scanning the latest commit…");
        assistant.result.buffer().set_text("");
        let mut query = json!({"goal":goal,"provider":self.service.get(),"model":self.selected_model().unwrap_or_default().as_str(),"path":assistant.path.text().as_str()});
        if self.service.get() == "local" {
            query["port"] = json!(self.port.get().to_string());
        }
        self.start(json!({"rules":query}), false);
    }

    fn rule_action(&self) {
        let a = &self.rules;
        if root(&self.host).as_ref() != Some(&self.folder) {
            return;
        }
        a.picker.set_visible(false);
        a.action.set_visible(false);
        if let Some(expected) = a.pending.take() {
            self.host.open_console();
            if let Some(console) = self.host.console() {
                console.show(Section::Capabilities);
                console.review_standard(expected);
                a.status.set_label(
                    "Check the working folder and approve the exact change in Capabilities.",
                );
            }
            return;
        }
        if let Some(input) = self.input.borrow().as_ref() {
            let command = if a.sending.get() {
                a.status.set_label("Comparing implementations…");
                "send".to_owned()
            } else {
                a.status.set_label("Simulating this rule…");
                json!({"choice":a.picker.selected().saturating_add(1)}).to_string()
            };
            let _ = input.send(command);
        }
    }

    pub(super) fn rule_pages(self: &Rc<Self>, body: &gtk::Box) {
        let a = &self.rules;
        a.toggle.set_label("Rules");
        a.toggle.set_tooltip_text(Some(
            "Inspect rules, compare patterns and simulate a standard",
        ));
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
        panel.set_margin_start(12);
        panel.set_margin_end(12);
        panel.set_margin_top(10);
        panel.set_margin_bottom(10);
        a.pages.set_hhomogeneous(false);
        a.pages.set_vhomogeneous(false);
        a.pages.add_named(body, Some("chat"));
        a.pages.add_named(&panel, Some("rules"));
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let title = gtk::Label::new(Some("Rules"));
        title.add_css_class("heading");
        title.set_hexpand(true);
        title.set_xalign(0.0);
        header.append(&title);
        let back = gtk::Button::with_label("Back to Chat");
        header.append(&back);
        panel.append(&header);
        let links = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        for (label, section) in [
            ("Manage Rules", Section::Requirements),
            ("Capabilities", Section::Capabilities),
        ] {
            let btn = gtk::Button::with_label(label);
            let weak = Rc::downgrade(self);
            btn.connect_clicked(move |_| {
                if let Some(p) = weak.upgrade() {
                    p.host.open_console();
                    if let Some(c) = p.host.console() {
                        c.show(section);
                    }
                }
            });
            links.append(&btn);
        }
        panel.append(&links);
        a.path
            .set_placeholder_text(Some("Scope lookup · optional project path"));
        a.goal
            .set_placeholder_text(Some("e.g. Standardize our logging"));
        panel.append(&a.path);
        panel.append(&a.goal);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let local = gtk::Button::with_label("Scan locally");
        let ask = gtk::Button::with_label("Ask model");
        a.cancel.set_label("Stop");
        for b in [&local, &ask, &a.cancel] {
            actions.append(b);
        }
        panel.append(&actions);
        a.status.set_wrap(true);
        a.status.set_xalign(0.);
        a.status.add_css_class("dim-label");
        a.status.set_max_width_chars(32);
        panel.append(&a.status);
        a.result.set_editable(false);
        a.result.set_wrap_mode(gtk::WrapMode::WordChar);
        a.result.set_left_margin(8);
        a.result.set_right_margin(8);
        a.result.set_top_margin(8);
        a.result.set_bottom_margin(8);
        panel.append(
            &gtk::ScrolledWindow::builder()
                .child(&a.result)
                .min_content_height(100)
                .vexpand(true)
                .has_frame(true)
                .build(),
        );
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, obj| {
            let Some(item) = obj.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            item.set_child(Some(
                &gtk::Label::builder()
                    .ellipsize(gtk::pango::EllipsizeMode::Middle)
                    .max_width_chars(35)
                    .build(),
            ));
        });
        factory.connect_bind(|_, obj| {
            if let Some(item) = obj.downcast_ref::<gtk::ListItem>()
                && let Some(label) = item.child().and_downcast::<gtk::Label>()
                && let Some(text) = item.item().and_downcast::<gtk::StringObject>()
            {
                label.set_label(&text.string());
                label.set_tooltip_text(Some(&text.string()));
            }
        });
        a.picker.set_factory(Some(&factory));
        panel.append(&a.picker);
        a.action.add_css_class("suggested-action");
        panel.append(&a.action);
        a.reset();
        let weak = Rc::downgrade(self);
        a.toggle.connect_clicked(move |_| {
            if let Some(p) = weak.upgrade()
                && p.input.borrow().is_none()
            {
                let path = p
                    .host
                    .front_path()
                    .and_then(|file| {
                        file.strip_prefix(&p.folder)
                            .ok()
                            .map(|f| f.to_string_lossy().to_string())
                    })
                    .unwrap_or_default();
                p.rules.path.set_text(&path);
                p.rules.pages.set_visible_child_name("rules");
                p.scan(false);
                p.rules.goal.grab_focus();
            }
        });
        let weak = Rc::downgrade(self);
        back.connect_clicked(move |_| {
            if let Some(p) = weak.upgrade() {
                p.cancel_rules();
                p.rules.clear();
                p.question.grab_focus();
            }
        });
        let weak = Rc::downgrade(self);
        a.cancel.connect_clicked(move |_| {
            if let Some(p) = weak.upgrade() {
                p.cancel_rules();
                p.rules.status.set_label("Stopped. No rule was changed.");
            }
        });
        let weak = Rc::downgrade(self);
        a.action.connect_clicked(move |_| {
            if let Some(p) = weak.upgrade() {
                p.rule_action();
            }
        });
        for (btn, compare) in [(&local, false), (&ask, true)] {
            let weak = Rc::downgrade(self);
            btn.connect_clicked(move |_| {
                if let Some(p) = weak.upgrade() {
                    p.scan(compare);
                }
            });
        }
        let weak = Rc::downgrade(self);
        a.goal.connect_activate(move |_| {
            if let Some(p) = weak.upgrade() {
                p.scan(true);
            }
        });
    }
}
