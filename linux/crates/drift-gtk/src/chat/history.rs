//! Project-local session browser. Only the explicit recall control affects a provider request.
use super::*;
use adw::prelude::{AdwDialogExt, AlertDialogExt, AlertDialogExtManual};

pub(super) struct Browser {
    pub toggle: gtk::Button,
    pub drawer: gtk::Box,
    pub recall: gtk::CheckButton,
    rows: gtk::Box,
    query: gtk::Entry,
    archived: gtk::CheckButton,
    previous: gtk::Button,
    next: gtk::Button,
    offset: Cell<usize>,
    pub current: Cell<Option<i64>>,
    pub read_only: Cell<bool>,
    pub matches: Cell<u64>,
}

impl Browser {
    pub fn new() -> Self {
        let drawer = gtk::Box::new(gtk::Orientation::Vertical, 4);
        drawer.set_visible(false);
        let bar = crate::wrap::row(4);
        let query = gtk::Entry::builder()
            .placeholder_text("Search this project")
            .hexpand(true)
            .width_chars(7)
            .build();
        let archived = gtk::CheckButton::with_label("Archived");
        let previous = gtk::Button::with_label("‹");
        let next = gtk::Button::with_label("›");
        previous.set_tooltip_text(Some("Previous chats"));
        next.set_tooltip_text(Some("More chats"));
        crate::wrap::add(&bar, &query);
        crate::wrap::add(&bar, &archived);
        crate::wrap::add(&bar, &previous);
        crate::wrap::add(&bar, &next);
        drawer.append(&bar);
        let rows = gtk::Box::new(gtk::Orientation::Vertical, 2);
        drawer.append(&rows);
        let recall = gtk::CheckButton::with_label("Share matching chats with next Ask");
        recall.set_tooltip_text(Some("Include relevant excerpts from active and archived chats. Use Preview to inspect them."));
        Self {
            toggle: gtk::Button::with_label("History"),
            drawer,
            rows,
            query,
            archived,
            previous,
            next,
            recall,
            current: Cell::default(),
            read_only: Cell::default(),
            matches: Cell::default(),
            offset: Cell::default(),
        }
    }
}

impl Panel {
    pub(super) fn history_controls(self: &Rc<Self>, body: &gtk::Box, new: &gtk::Button) {
        let log = &self.log;
        body.append(&log.drawer);
        body.append(&log.recall);
        let weak = Rc::downgrade(self);
        new.connect_clicked(move |_| {
            if let Some(p) = weak.upgrade() {
                // Only discard unsaved work once display_log receives the new ID.
                p.stop();
                p.status.set_label("Starting a new chat…");
                p.manage("new", 0);
            }
        });
        let weak = Rc::downgrade(self);
        log.toggle.connect_clicked(move |_| {
            if let Some(p) = weak.upgrade() {
                p.log.drawer.set_visible(!p.log.drawer.get_visible());
                if p.log.drawer.get_visible() {
                    p.list_chats(0);
                }
                p.actions();
            }
        });
        let weak = Rc::downgrade(self);
        log.archived.connect_toggled(move |_| {
            if let Some(p) = weak.upgrade() {
                p.list_chats(0)
            }
        });
        let weak = Rc::downgrade(self);
        log.query.connect_activate(move |_| {
            if let Some(p) = weak.upgrade() {
                p.list_chats(0)
            }
        });
        for (btn, delta) in [(&log.previous, -5), (&log.next, 5)] {
            let weak = Rc::downgrade(self);
            btn.connect_clicked(move |_| {
                if let Some(p) = weak.upgrade() {
                    p.list_chats(p.log.offset.get().saturating_add_signed(delta));
                }
            });
        }
    }

    fn list_chats(self: &Rc<Self>, offset: usize) {
        self.log.offset.set(offset);
        self.manage("list", 0);
    }

    fn manage(self: &Rc<Self>, action: &str, id: i64) {
        if self.input.borrow().is_some() || root(&self.host).as_ref() != Some(&self.folder) {
            return;
        }
        let current = self.log.current.get() == Some(id);
        if action == "open" && current {
            self.status.set_label("This chat is already open.");
            return;
        }
        if (action == "open" || (action == "archive" && current))
            && (!self.draft().is_empty()
                || !self.file.text().is_empty()
                || !self.excerpts.borrow().is_empty())
        {
            let alert = adw::AlertDialog::new(
                Some("Discard your unsent message and attachments?"),
                Some("Switching chats clears this draft."),
            );
            alert.add_responses(&[("cancel", "Keep Editing"), ("discard", "Discard Draft")]);
            alert.set_default_response(Some("cancel"));
            alert.set_close_response("cancel");
            alert.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
            let weak = Rc::downgrade(self);
            let action = action.to_owned();
            alert.connect_response(None, move |_, response| {
                if response == "discard"
                    && let Some(panel) = weak.upgrade()
                {
                    panel.manage_confirmed(&action, id);
                }
            });
            alert.present(Some(&self.host.window));
            return;
        }
        self.manage_confirmed(action, id);
    }
    fn manage_confirmed(self: &Rc<Self>, action: &str, id: i64) {
        if self.input.borrow().is_some() || root(&self.host).as_ref() != Some(&self.folder) {
            return;
        }
        self.busy(true);
        self.start(json!({"log":{"action":action,"id":id,"confirmed":action=="delete",
            "archived":self.log.archived.is_active(),"query":self.log.query.text().as_str(),"offset":self.log.offset.get()}}),false);
    }

    fn confirm_delete(self: &Rc<Self>, id: i64) {
        let alert = adw::AlertDialog::new(
            Some(&format!("Permanently delete chat #{id}?")),
            Some("This removes its saved messages from this computer. You can’t undo this."),
        );
        alert.add_responses(&[("cancel", "Cancel"), ("delete", "Delete")]);
        alert.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        alert.set_default_response(Some("cancel"));
        alert.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        alert.connect_response(None, move |_, response| {
            if response == "delete"
                && let Some(p) = weak.upgrade()
            {
                p.manage("delete", id)
            }
        });
        alert.present(Some(&self.host.window));
    }

    fn row(self: &Rc<Self>, item: &Value) {
        let Some(id) = item["id"].as_i64() else {
            return;
        };
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let title = item["title"].as_str().unwrap_or_default();
        let marker = if self.log.current.get() == Some(id) {
            "● "
        } else {
            ""
        };
        let label = gtk::Label::builder()
            .label(format!("{marker}#{id}  {title}"))
            .xalign(0.)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        let open = gtk::Button::builder().child(&label).hexpand(true).build();
        open.add_css_class("flat");
        let date = glib::DateTime::from_unix_local(item["touched"].as_i64().unwrap_or_default())
            .and_then(|d| d.format("%x %X"))
            .unwrap_or_default();
        open.set_tooltip_text(Some(&format!("{title}\n{} turns · {date}", item["count"])));
        let archived = self.log.archived.is_active();
        let archive = gtk::Button::with_label(if archived { "Restore" } else { "Archive" });
        let delete = gtk::Button::with_label("Delete");
        delete.set_visible(item["eligible"] == true);
        for (btn, action) in [
            (&open, "open"),
            (&archive, if archived { "restore" } else { "archive" }),
            (&delete, "delete"),
        ] {
            row.append(btn);
            let weak = Rc::downgrade(self);
            btn.connect_clicked(move |_| {
                if let Some(p) = weak.upgrade() {
                    if action == "delete" {
                        p.confirm_delete(id)
                    } else {
                        p.manage(action, id)
                    }
                }
            });
        }
        self.log.rows.append(&row);
    }

    pub(super) fn display_log(self: &Rc<Self>, result: &Value) {
        let log = &self.log;
        let id = result["id"].as_i64();
        if let Some(rows) = result["rows"].as_array() {
            if id.is_some() && log.current.get() == id {
                if result["action"] == "restore" {
                    log.read_only.set(false)
                } else {
                    self.clear();
                    log.drawer.set_visible(true);
                }
            }
            while let Some(row) = log.rows.first_child() {
                log.rows.remove(&row);
            }
            log.previous.set_visible(log.offset.get() != 0);
            log.next.set_visible(result["more"] == true);
            if rows.is_empty() {
                log.rows
                    .append(&gtk::Label::new(Some("No chats on this page.")))
            }
            for item in rows {
                self.row(item)
            }
            self.status
                .set_label("Saved locally. Archived chats can be deleted after 7 idle days.");
            return;
        }
        let Some(id) = id else { return };
        self.clear();
        self.mode.set_selected(0);
        log.current.set(Some(id));
        log.read_only.set(result["archived"] == true);
        self.reply_language.take();
        for turn in result["turns"].as_array().into_iter().flatten() {
            let (Some(user), Some(answer), Some(model)) = (
                turn["user"].as_str(),
                turn["assistant"].as_str(),
                turn["model"].as_str(),
            ) else {
                continue;
            };
            if self.transcript.buffer().char_count() > 0 {
                self.append("\n")
            }
            self.heading(Speaker::You, "You\n");
            if let Some(labels) = turn["references"].as_str().filter(|s| !s.is_empty()) {
                self.append(&format!("{labels}\n"))
            }
            self.append(&format!("{user}\n"));
            self.start_reply(model);
            self.answer.replace(answer.to_owned());
            self.render_reply(true);
            self.answer.take();
            if turn["truncated"] == true {
                self.append("\nReply stopped at the limit. Paste the last lines to continue.\n");
            }
            if turn["truncated"] != true
                && turn["plain"] == true
                && Some(model) == self.selected_model().as_deref()
                && turn["provider"].as_str() == Some(self.service.get())
                && (self.service.get() != "local"
                    || turn["port"]
                        .as_str()
                        .and_then(|port| port.parse::<u16>().ok())
                        == Some(self.port.get()))
            {
                self.remember(user.to_owned(), answer.to_owned());
            } else {
                self.previous.replace((user.to_owned(), answer.to_owned()));
            }
        }
        let status = if log.read_only.get() {
            format!("Archived chat #{id}. Restore in History to continue.")
        } else {
            format!("Chat #{id} • Saved locally.")
        };
        self.status.set_label(&status);
        self.actions();
    }
}
