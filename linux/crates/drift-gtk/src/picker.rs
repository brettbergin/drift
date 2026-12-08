//! A list that narrows as you type, over a window: the command palette
//! and the file finder. The arrows move through it, Return (or a click)
//! takes the one selected, and Escape puts it away.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gdk, glib};

/// One row.
#[derive(Clone, Debug, Default)]
pub struct Item {
    /// What it is.
    pub title: String,
    /// Which characters of the title fit what was typed.
    pub title_marks: Vec<usize>,
    /// Beside it, dimmer: a command's group, a file's folder.
    pub detail: String,
    /// Which characters of the detail fit what was typed.
    pub detail_marks: Vec<usize>,
    /// At the end: a command's key.
    pub key: String,
}

/// What a query found.
#[derive(Default)]
pub struct Found {
    /// Best first.
    pub items: Vec<Item>,
    /// More may fit shortly (a folder still being gathered): ask again.
    pub pending: bool,
}

/// How a picker finds rows and what it does with the one taken.
pub struct Source {
    /// Shown in the empty field.
    pub placeholder: &'static str,
    /// The rows for what was typed.
    pub search: Box<dyn Fn(&str) -> Found>,
    /// Takes the row at this index of the last search's rows. Runs once
    /// the picker is put away.
    pub choose: Box<dyn Fn(usize)>,
}

struct Picker {
    dialog: adw::Dialog,
    entry: gtk::SearchEntry,
    list: gtk::ListBox,
    scroller: gtk::ScrolledWindow,
    source: Source,
    /// Counts searches, so a retry for a search typed over does nothing.
    generation: Cell<u64>,
    count: Cell<usize>,
    /// What the rows shown were found for.
    searched: RefCell<glib::GString>,
    chosen: RefCell<Option<usize>>,
}

/// Puts a picker over `parent`.
pub fn present(parent: &impl IsA<gtk::Widget>, source: Source) {
    let placeholder = source.placeholder;
    present_as(parent, source, placeholder);
}

/// Puts a picker over `parent`, saying `placeholder` in its empty field
/// in place of its source's.
pub fn present_as(parent: &impl IsA<gtk::Widget>, source: Source, placeholder: &str) {
    let entry = gtk::SearchEntry::new();
    entry.set_placeholder_text(Some(placeholder));
    entry.set_hexpand(true);
    // Each key narrows the list at once, so that Return takes what
    // was typed, however fast.
    entry.set_search_delay(0);
    entry.add_css_class("drift-picker-entry");
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Browse);
    list.set_activate_on_single_click(true);
    list.add_css_class("drift-picker-list");
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_vexpand(true);
    scroller.set_child(Some(&list));
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.append(&entry);
    body.append(&scroller);
    body.add_css_class("drift-picker");
    body.add_css_class(drift_shell::chrome::CLASS);

    let dialog = adw::Dialog::new();
    dialog.set_content_width(680);
    dialog.set_content_height(440);
    dialog.set_child(Some(&body));

    let picker = Rc::new(Picker {
        dialog: dialog.clone(),
        entry: entry.clone(),
        list: list.clone(),
        scroller,
        source,
        generation: Cell::new(0),
        count: Cell::new(0),
        searched: RefCell::new(glib::GString::default()),
        chosen: RefCell::new(None),
    });

    let this = Rc::clone(&picker);
    entry.connect_search_changed(move |_| this.search());
    let this = Rc::clone(&picker);
    entry.connect_activate(move |_| this.take_selected());
    let this = Rc::clone(&picker);
    entry.connect_stop_search(move |_| {
        this.dialog.close();
    });
    let this = Rc::clone(&picker);
    list.connect_row_activated(move |_, row| this.take(row.index()));

    // The arrows move the selection while the keyboard is in the field.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let this = Rc::clone(&picker);
    keys.connect_key_pressed(move |_, key, _, _| {
        let step: i64 = match key {
            gdk::Key::Down | gdk::Key::KP_Down => 1,
            gdk::Key::Up | gdk::Key::KP_Up => -1,
            gdk::Key::Page_Down | gdk::Key::KP_Page_Down => 10,
            gdk::Key::Page_Up | gdk::Key::KP_Page_Up => -10,
            _ => return glib::Propagation::Proceed,
        };
        this.step(step);
        glib::Propagation::Stop
    });
    entry.add_controller(keys);

    let this = Rc::clone(&picker);
    dialog.connect_closed(move |_| {
        // The choice runs once the picker is gone, so that the editor has
        // the keyboard back for it.
        if let Some(index) = this.chosen.take() {
            let this = Rc::clone(&this);
            glib::idle_add_local_once(move || (this.source.choose)(index));
        }
    });

    picker.search();
    dialog.present(Some(parent));
    entry.grab_focus();
}

impl Picker {
    fn search(self: &Rc<Self>) {
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        let query = self.entry.text();
        let found = (self.source.search)(&query);
        self.searched.replace(query);
        self.show(&found.items);
        if found.pending {
            let this = Rc::clone(self);
            glib::timeout_add_local_once(Duration::from_millis(150), move || {
                if this.generation.get() == generation && this.dialog.root().is_some() {
                    this.search();
                }
            });
        }
    }

    fn show(&self, items: &[Item]) {
        self.list.remove_all();
        for item in items {
            self.list.append(&row(item));
        }
        self.count.set(items.len());
        if let Some(first) = self.list.row_at_index(0) {
            self.list.select_row(Some(&first));
        }
        self.scroller.vadjustment().set_value(0.0);
    }

    fn step(&self, step: i64) {
        let count = self.count.get() as i64;
        if count == 0 {
            return;
        }
        let at = self
            .list
            .selected_row()
            .map_or(0, |row| i64::from(row.index()));
        let to = (at + step).clamp(0, count - 1);
        if let Some(row) = self.list.row_at_index(to as i32) {
            self.list.select_row(Some(&row));
            // Keep it in sight.
            let adjustment = self.scroller.vadjustment();
            if let Some(bounds) = row.compute_bounds(&self.list) {
                let top = f64::from(bounds.y());
                let bottom = top + f64::from(bounds.height());
                if top < adjustment.value() {
                    adjustment.set_value(top);
                } else if bottom > adjustment.value() + adjustment.page_size() {
                    adjustment.set_value(bottom - adjustment.page_size());
                }
            }
        }
    }

    fn take_selected(self: &Rc<Self>) {
        if *self.searched.borrow() != self.entry.text() {
            self.search();
        }
        if let Some(row) = self.list.selected_row() {
            self.take(row.index());
        }
    }

    fn take(&self, index: i32) {
        if let Ok(index) = usize::try_from(index)
            && index < self.count.get()
        {
            self.chosen.replace(Some(index));
            self.dialog.close();
        }
    }
}

/// `text` as Pango markup, the characters at `marks` drawn strong.
pub fn marked(text: &str, marks: &[usize]) -> String {
    let mut markup = String::new();
    let mut open = false;
    for (index, character) in text.chars().enumerate() {
        let mark = marks.contains(&index);
        if mark != open {
            markup.push_str(if mark { "<b>" } else { "</b>" });
            open = mark;
        }
        markup.push_str(&glib::markup_escape_text(
            character.encode_utf8(&mut [0; 4]),
        ));
    }
    if open {
        markup.push_str("</b>");
    }
    markup
}

fn row(item: &Item) -> gtk::ListBoxRow {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let title = gtk::Label::new(None);
    title.set_markup(&marked(&item.title, &item.title_marks));
    title.set_xalign(0.0);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    line.append(&title);
    let detail = gtk::Label::new(None);
    detail.set_markup(&marked(&item.detail, &item.detail_marks));
    detail.set_xalign(0.0);
    detail.set_hexpand(true);
    detail.set_ellipsize(gtk::pango::EllipsizeMode::Start);
    detail.add_css_class("dim-label");
    line.append(&detail);
    if !item.key.is_empty() {
        let key = gtk::Label::new(Some(&item.key));
        key.add_css_class("dim-label");
        key.add_css_class("drift-picker-key");
        line.append(&key);
    }
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&line));
    row.add_css_class("drift-picker-row");
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_drawn_strong_and_text_is_escaped() {
        assert_eq!(marked("a<b", &[0, 1]), "<b>a&lt;</b>b");
        assert_eq!(marked("ab", &[]), "ab");
    }
}
