//! The find bar under a window's editor: find and replace in the document,
//! as the Mac's (`find.show`, `find.replace` in docs/keys.md). What it looks
//! for is marked in the text for this window alone (`highlight.set`, slot 0,
//! the window's scope).

use std::cell::{Cell, RefCell};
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
    /// Find in Selection's switch.
    within: gtk::ToggleButton,
    /// The editor whose selection the finds are kept to, while Find in
    /// Selection is on: its document is the one kept in.
    kept: Rc<RefCell<Option<glib::WeakRef<EditorView>>>>,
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
        let within = gtk::ToggleButton::new();
        within.set_icon_name("edit-select-all-symbolic");
        within.set_tooltip_text(Some("Find in Selection"));
        within.add_css_class("flat");
        within.set_valign(gtk::Align::Center);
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
            within.upcast_ref(),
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
            within,
            kept: Rc::new(RefCell::new(None)),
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
        bar.within.connect_toggled(move |button| {
            if this.filling.get() {
                return;
            }
            if button.is_active() {
                // It keeps to what is selected now, before a match is
                // selected in its place; with nothing selected there is
                // nothing to keep to, and it stays off.
                if !this.keep() {
                    this.set_within(false);
                    return;
                }
            } else {
                this.let_go();
            }
            this.look(false, true);
        });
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

    /// The editor the finds are kept to the selection of, while Find in
    /// Selection is on.
    fn kept_editor(&self) -> Option<EditorView> {
        self.kept.borrow().as_ref().and_then(glib::WeakRef::upgrade)
    }

    /// Sets the switch without its handler running.
    fn set_within(&self, on: bool) {
        self.filling.set(true);
        self.within.set_active(on);
        self.filling.set(false);
    }

    /// Keeps the finds to what the editor in front has selected. False,
    /// with nothing kept, when nothing is selected.
    fn keep(&self) -> bool {
        self.let_go();
        let editor = (self.editor)();
        let kept = editor
            .command("find.within", json!({ "keep": true }))
            .ok()
            .and_then(|answer| answer.get("stretches").and_then(Value::as_u64))
            .unwrap_or(0);
        if kept == 0 {
            return false;
        }
        self.kept.replace(Some(editor.downgrade()));
        editor.queue_draw();
        true
    }

    /// Lets go of what the finds were kept to, and turns the switch off:
    /// they look through all of the document again.
    fn let_go(&self) {
        let Some(weak) = self.kept.take() else {
            return;
        };
        if let Some(editor) = weak.upgrade() {
            let _ = editor.command("find.within", json!({ "keep": false }));
            editor.queue_draw();
        }
        self.set_within(false);
    }

    /// Find in Selection is about one document: when another is what
    /// the window shows in front, it is turned off.
    pub fn follow_document(&self) {
        let Some(kept) = self.kept_editor() else {
            if self.kept.borrow().is_some() {
                self.kept.replace(None);
                self.set_within(false);
            }
            return;
        };
        if kept.doc() != (self.editor)().doc() {
            self.let_go();
            if self.revealer.reveals_child() {
                self.mark();
            }
        }
    }

    /// Find in Selection (`find.in_selection`): keeps the bar to what is
    /// selected, or lets go of that, and shows the bar.
    pub fn in_selection(&self) {
        let on = self.kept.borrow().is_none();
        if !self.revealer.reveals_child() {
            self.show(false);
        }
        // The handler keeps (or lets go) and looks.
        self.within.set_active(on);
    }

    /// Use Selection for Find (`find.use_selection`): what is selected
    /// becomes what Find Next looks for, without showing the bar.
    pub fn use_selection(&self) {
        let editor = (self.editor)();
        let Some(pattern) =
            drift_shell::search::seed(&editor.selected_parts(), self.regex.is_active())
        else {
            return;
        };
        self.filling.set(true);
        self.find.set_text(&pattern);
        self.filling.set(false);
        if self.revealer.reveals_child() {
            self.look(false, true);
        }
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
        // Kept to the selection, the selection is where to look, not
        // what to look for.
        if self.kept.borrow().is_none()
            && let Some(pattern) =
                drift_shell::search::seed(&editor.selected_parts(), self.regex.is_active())
        {
            self.filling.set(true);
            self.find.set_text(&pattern);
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
        // The shade goes with the bar: Find Next, with the bar away,
        // looks through all of the document.
        self.let_go();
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
            if let Some(kept) = self.kept_editor() {
                args["within"] = json!(kept.doc());
            }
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
        args["within"] = json!(self.kept.borrow().is_some());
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
        args["within"] = json!(self.kept.borrow().is_some());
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
