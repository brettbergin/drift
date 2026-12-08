//! The find bar under a window's editor: find and replace in the document,
//! as the Mac's (`find.show`, `find.replace` in docs/keys.md). What it looks
//! for is marked in the text for this window alone (`highlight.set`, slot 0,
//! the window's scope).

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use serde_json::{Value, json};

use crate::editor::EditorView;

/// The bar, and how to reach the editor it finds in.
#[derive(Clone)]
pub struct FindBar {
    pub revealer: gtk::Revealer,
    find: gtk::SearchEntry,
    replace: gtk::Entry,
    replace_row: gtk::Box,
    case: gtk::ToggleButton,
    word: gtk::ToggleButton,
    regex: gtk::ToggleButton,
    count: gtk::Label,
    editor: Rc<dyn Fn() -> EditorView>,
    scope: u64,
    /// Set while the bar fills its own entry, so that is not a search.
    filling: Rc<Cell<bool>>,
}

fn toggle(label: &str, tooltip: &str) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::with_label(label);
    button.set_tooltip_text(Some(tooltip));
    button.add_css_class("flat");
    button.set_valign(gtk::Align::Center);
    button
}

fn icon(name: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(name);
    button.set_tooltip_text(Some(tooltip));
    button.add_css_class("flat");
    button.set_valign(gtk::Align::Center);
    button
}

impl FindBar {
    /// A hidden bar that finds in whatever `editor` answers, marking for
    /// `scope`.
    pub fn new(editor: Rc<dyn Fn() -> EditorView>, scope: u64) -> Self {
        let find = gtk::SearchEntry::new();
        find.set_placeholder_text(Some("Find"));
        find.set_search_delay(0);
        find.set_hexpand(true);
        let replace = gtk::Entry::new();
        replace.set_placeholder_text(Some("Replace"));
        replace.set_hexpand(true);
        let case = toggle("Aa", "Match Case");
        let word = toggle("W", "Whole Words");
        let regex = toggle(".*", "Regular Expression");
        let count = gtk::Label::new(None);
        count.add_css_class("dim-label");
        count.set_width_chars(10);
        let previous = icon("go-up-symbolic", "Find Previous (Shift+Enter)");
        let next = icon("go-down-symbolic", "Find Next (Enter)");
        let close = icon("window-close-symbolic", "Close (Escape)");

        let find_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        for widget in [
            find.upcast_ref::<gtk::Widget>(),
            case.upcast_ref(),
            word.upcast_ref(),
            regex.upcast_ref(),
            count.upcast_ref(),
            previous.upcast_ref(),
            next.upcast_ref(),
            close.upcast_ref(),
        ] {
            find_row.append(widget);
        }
        let replace_one = gtk::Button::with_label("Replace");
        let replace_all = gtk::Button::with_label("Replace All");
        let replace_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        replace_row.append(&replace);
        replace_row.append(&replace_one);
        replace_row.append(&replace_all);
        let rows = gtk::Box::new(gtk::Orientation::Vertical, 4);
        rows.set_margin_start(10);
        rows.set_margin_end(10);
        rows.set_margin_top(6);
        rows.set_margin_bottom(6);
        rows.append(&find_row);
        rows.append(&replace_row);
        rows.add_css_class("drift-findbar");
        let revealer = gtk::Revealer::new();
        revealer.set_transition_type(gtk::RevealerTransitionType::SlideUp);
        revealer.set_child(Some(&rows));

        let bar = Self {
            revealer,
            find,
            replace,
            replace_row,
            case,
            word,
            regex,
            count,
            editor,
            scope,
            filling: Rc::new(Cell::new(false)),
        };

        let this = bar.clone();
        bar.find.connect_search_changed(move |_| {
            if !this.filling.get() {
                this.look(false, true);
            }
        });
        let this = bar.clone();
        bar.find.connect_activate(move |_| this.look(false, false));
        for button in [&bar.case, &bar.word, &bar.regex] {
            let this = bar.clone();
            button.connect_toggled(move |_| this.look(false, true));
        }
        let this = bar.clone();
        previous.connect_clicked(move |_| this.look(true, false));
        let this = bar.clone();
        next.connect_clicked(move |_| this.look(false, false));
        let this = bar.clone();
        close.connect_clicked(move |_| this.hide());
        let this = bar.clone();
        replace_one.connect_clicked(move |_| this.replace(false));
        let this = bar.clone();
        replace_all.connect_clicked(move |_| this.replace(true));
        let this = bar.clone();
        bar.replace.connect_activate(move |_| this.replace(false));

        // Shift+Enter goes back; Escape closes.
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let this = bar.clone();
        keys.connect_key_pressed(move |_, key, _, modifiers| match key {
            gdk::Key::Escape => {
                this.hide();
                glib::Propagation::Stop
            }
            gdk::Key::Return | gdk::Key::KP_Enter
                if modifiers.contains(gdk::ModifierType::SHIFT_MASK) && this.find.has_focus() =>
            {
                this.look(true, false);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
        rows.add_controller(keys);
        bar
    }

    fn options(&self) -> Value {
        json!({
            "pattern": self.find.text().as_str(),
            "case_sensitive": self.case.is_active(),
            "whole_word": self.word.is_active(),
            "regex": self.regex.is_active(),
        })
    }

    /// What the bar is looking for, as a pin picks it out: `None` while it
    /// is put away or empty.
    pub fn looking_for(&self) -> Option<drift_shell::pins::Query> {
        if !self.revealer.reveals_child() {
            return None;
        }
        drift_shell::pins::Query::from_args(&self.options())
    }

    /// Whether `widget` is part of the bar: the keyboard is in it.
    pub fn holds(&self, widget: &gtk::Widget) -> bool {
        widget.is_ancestor(&self.revealer)
    }

    /// Shows the bar with the keyboard in it; with `replacing`, the
    /// replace row too. What is selected on one line is what it looks for.
    pub fn show(&self, replacing: bool) {
        let editor = (self.editor)();
        let selected = editor.selected_text();
        if !selected.is_empty() && !selected.contains('\n') {
            self.filling.set(true);
            self.find.set_text(&selected);
            self.filling.set(false);
        }
        self.replace_row.set_visible(replacing);
        self.revealer.set_reveal_child(true);
        self.find.grab_focus();
        self.find.select_region(0, -1);
        self.mark();
    }

    /// Hides the bar and gives the keyboard back to the editor. What it
    /// looked for stays marked until the bar is closed.
    pub fn hide(&self) {
        self.revealer.set_reveal_child(false);
        let editor = (self.editor)();
        let _ = editor
            .engine()
            .run("highlight.clear", json!({ "slot": 0, "scope": self.scope }));
        editor.queue_draw();
        editor.grab_focus();
    }

    /// Marks what is looked for in every document, for this window.
    fn mark(&self) {
        let editor = (self.editor)();
        let engine = editor.engine();
        if self.find.text().is_empty() {
            let _ = engine.run("highlight.clear", json!({ "slot": 0, "scope": self.scope }));
        } else {
            let mut args = self.options();
            args["slot"] = json!(0);
            args["scope"] = json!(self.scope);
            // A pattern that is not a regular expression yet, while it is
            // typed, marks nothing.
            if engine.run("highlight.set", args).is_err() {
                let _ = engine.run("highlight.clear", json!({ "slot": 0, "scope": self.scope }));
            }
        }
        editor.queue_draw();
    }

    /// Goes to the next match (or the one before), and says which it is.
    /// `typing` keeps the match where it is while the pattern grows.
    pub fn look(&self, backward: bool, typing: bool) {
        self.mark();
        if self.find.text().is_empty() {
            self.count.set_text("");
            return;
        }
        let mut args = self.options();
        args["backward"] = json!(backward);
        args["incremental"] = json!(typing);
        let answer = (self.editor)().command("find.next", args);
        self.tell(answer.ok().as_ref());
    }

    fn replace(&self, all: bool) {
        if self.find.text().is_empty() {
            return;
        }
        let mut args = self.options();
        args["replacement"] = json!(self.replace.text().as_str());
        args["all"] = json!(all);
        let answer = (self.editor)().command("find.replace", args).ok();
        self.tell(answer.as_ref());
        if all
            && let Some(replaced) = answer
                .as_ref()
                .and_then(|answer| answer.get("replaced").and_then(Value::as_u64))
        {
            self.count.set_text(&format!("{replaced} replaced"));
        }
    }

    /// Says which match is selected, of how many.
    fn tell(&self, answer: Option<&Value>) {
        let Some(answer) = answer else {
            self.count.set_text("bad pattern");
            return;
        };
        let count = answer.get("count").and_then(Value::as_u64).unwrap_or(0);
        let index = answer.get("index").and_then(Value::as_u64).unwrap_or(0);
        self.count.set_text(&match count {
            0 => "no matches".to_owned(),
            _ if index > 0 => format!("{index} of {count}"),
            _ => format!("{count} found"),
        });
    }
}
