//! A feature's panel, drawn down the side of a window (docs/extending.md,
//! Panels): a row for each item of a list, a tree, or a table; a text; or
//! a form's fields and its button. What it shows and which row is selected
//! is `drift_shell::feature_list::FeatureList`; this draws it, as the
//! Mac's `FeatureListView` does.
//!
//! The arrows move; Return or a double click chooses the row, which its
//! feature is told of; in a tree Right opens a row and Left closes it, as
//! a click on its arrow does, and Space opens or closes it. Escape gives
//! the editor the keyboard.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use serde_json::Value;

use drift_shell::feature_list::FeatureList;
use drift_shell::features::{FieldKind, Kind, Panel};

/// A panel. Cheap to clone.
#[derive(Clone)]
pub struct FeaturePanel {
    inner: Rc<Inner>,
}

struct Inner {
    widget: gtk::Box,
    title: gtk::Label,
    scroller: gtk::ScrolledWindow,
    list: gtk::ListBox,
    shown: RefCell<FeatureList>,
    /// Give the editor the keyboard.
    leave: RefCell<Option<Box<dyn Fn()>>>,
}

impl FeaturePanel {
    /// An empty panel.
    pub fn new() -> Self {
        let title = gtk::Label::new(None);
        title.set_xalign(0.0);
        title.add_css_class("heading");
        title.set_margin_start(12);
        title.set_margin_top(8);
        title.set_margin_bottom(6);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Single);
        list.set_activate_on_single_click(false);
        list.add_css_class("drift-feature-list");
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_vexpand(true);
        scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("drift-feature-panel");
        widget.append(&title);
        widget.append(&scroller);
        let panel = Self {
            inner: Rc::new(Inner {
                widget,
                title,
                scroller,
                list,
                shown: RefCell::new(FeatureList::default()),
                leave: RefCell::new(None),
            }),
        };
        panel.connect_list();
        panel
    }

    /// What the window shows.
    pub fn widget(&self) -> &gtk::Box {
        &self.inner.widget
    }

    /// The panel shown, by its id.
    pub fn panel_id(&self) -> Option<String> {
        self.inner
            .shown
            .borrow()
            .panel()
            .map(|panel| panel.id.clone())
    }

    /// Calls `leave` when Escape gives the editor the keyboard.
    pub fn connect_leave(&self, leave: impl Fn() + 'static) {
        self.inner.leave.replace(Some(Box::new(leave)));
    }

    /// Gives the panel the keyboard.
    pub fn focus(&self) {
        let inner = &self.inner;
        if inner.list.parent().is_some() {
            let row = inner.shown.borrow().selection();
            if let Some(row) = inner.list.row_at_index(row as i32) {
                row.grab_focus();
                return;
            }
            inner.list.grab_focus();
        } else {
            inner.scroller.child_focus(gtk::DirectionType::TabForward);
        }
    }

    /// Shows `panel` as it is now; nothing is drawn again if it is as it
    /// was.
    pub fn show(&self, panel: Option<Panel>) {
        if self.inner.shown.borrow().panel() == panel.as_ref() {
            return;
        }
        self.inner.shown.borrow_mut().show(panel);
        self.draw();
    }

    fn draw(&self) {
        let inner = &self.inner;
        let had_focus = inner.list.focus_child().is_some();
        let shown = inner.shown.borrow().clone();
        let Some(panel) = shown.panel() else {
            inner.title.set_text("");
            inner.scroller.set_child(None::<&gtk::Widget>);
            return;
        };
        inner.title.set_text(&panel.title);
        match panel.kind {
            Kind::Text => {
                let text = gtk::Label::new(Some(shown.text()));
                text.set_wrap(true);
                text.set_wrap_mode(gtk::pango::WrapMode::WordChar);
                text.set_selectable(true);
                text.set_xalign(0.0);
                text.set_yalign(0.0);
                text.set_valign(gtk::Align::Start);
                text.add_css_class("monospace");
                text.set_margin_start(12);
                text.set_margin_end(12);
                text.set_margin_top(4);
                inner.scroller.set_child(Some(&text));
            }
            Kind::Form => self.draw_form(&shown),
            Kind::List | Kind::Tree | Kind::Table => {
                self.draw_rows(&shown);
                if inner.list.parent().is_none() {
                    inner.scroller.set_child(Some(&inner.list));
                }
                if had_focus {
                    self.focus();
                }
            }
        }
    }

    /// The rows of a list, a tree, or a table, the selected one selected.
    fn draw_rows(&self, shown: &FeatureList) {
        let list = &self.inner.list;
        list.remove_all();
        let columns = shown.columns();
        if !columns.is_empty() {
            list.set_header_func({
                let columns: Vec<String> = columns.to_vec();
                move |row, _| {
                    if row.index() == 0 {
                        row.set_header(Some(&cells(&columns, true)));
                    } else {
                        row.set_header(None::<&gtk::Widget>);
                    }
                }
            });
        } else {
            list.unset_header_func();
        }
        for (index, line) in shown.lines().iter().enumerate() {
            let content: gtk::Widget = if columns.is_empty() {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                row.set_margin_start(12 + 14 * line.depth as i32);
                row.set_margin_end(12);
                let arrow = gtk::Label::new(Some(match line.opens {
                    Some(true) => "\u{25be}",
                    Some(false) => "\u{25b8}",
                    None => "",
                }));
                arrow.set_width_chars(1);
                if shown.panel().is_some_and(|panel| panel.kind == Kind::Tree) {
                    let click = gtk::GestureClick::new();
                    let this = self.clone();
                    click.connect_pressed(move |gesture, _, _, _| {
                        gesture.set_state(gtk::EventSequenceState::Claimed);
                        this.inner.shown.borrow_mut().select(index);
                        this.inner.shown.borrow_mut().toggle();
                        this.redraw_rows();
                    });
                    arrow.add_controller(click);
                    row.append(&arrow);
                }
                let title = gtk::Label::new(Some(&line.item.title));
                title.set_xalign(0.0);
                title.set_hexpand(true);
                title.set_ellipsize(gtk::pango::EllipsizeMode::End);
                row.append(&title);
                if !line.item.detail.is_empty() {
                    let detail = gtk::Label::new(Some(&line.item.detail));
                    detail.add_css_class("dim-label");
                    row.append(&detail);
                }
                row.upcast()
            } else {
                cells(&line.item.cells, false).upcast()
            };
            content.set_margin_top(3);
            content.set_margin_bottom(3);
            list.append(&content);
        }
        if let Some(row) = list.row_at_index(shown.selection() as i32) {
            list.select_row(Some(&row));
        }
    }

    /// Draws the rows again after the model changed under them.
    fn redraw_rows(&self) {
        let shown = self.inner.shown.borrow().clone();
        self.draw_rows(&shown);
        self.focus();
    }

    /// The keys and clicks of the rows.
    fn connect_list(&self) {
        let list = &self.inner.list;
        let this = self.clone();
        list.connect_row_selected(move |_, row| {
            if let Some(row) = row
                && let Ok(mut shown) = this.inner.shown.try_borrow_mut()
            {
                shown.select(row.index().max(0) as usize);
            }
        });
        let this = self.clone();
        list.connect_row_activated(move |_, row| {
            this.inner
                .shown
                .borrow_mut()
                .select(row.index().max(0) as usize);
            this.choose();
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let this = self.clone();
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            if !modifiers.is_empty() {
                return glib::Propagation::Proceed;
            }
            let tree = this
                .inner
                .shown
                .borrow()
                .panel()
                .is_some_and(|panel| panel.kind == Kind::Tree);
            match key {
                gdk::Key::Right if tree => this.inner.shown.borrow_mut().open(),
                gdk::Key::Left if tree => this.inner.shown.borrow_mut().close(),
                gdk::Key::space if tree => this.inner.shown.borrow_mut().toggle(),
                gdk::Key::Escape => {
                    if let Some(leave) = this.inner.leave.borrow().as_ref() {
                        leave();
                    }
                    return glib::Propagation::Stop;
                }
                _ => return glib::Propagation::Proceed,
            }
            this.redraw_rows();
            glib::Propagation::Stop
        });
        list.add_controller(keys);
    }

    /// The selected row was chosen: its feature is told.
    fn choose(&self) {
        let (panel, item) = {
            let shown = self.inner.shown.borrow();
            let Some(panel) = shown.panel() else { return };
            let Some(item) = shown.selected() else { return };
            (panel.id.clone(), item.id.clone())
        };
        crate::control::choose(&panel, &item);
    }

    /// A form: each field with its label, and the button.
    fn draw_form(&self, shown: &FeatureList) {
        let form = gtk::Box::new(gtk::Orientation::Vertical, 8);
        form.set_margin_start(12);
        form.set_margin_end(12);
        form.set_margin_top(4);
        let values = shown.values();
        for field in shown.fields() {
            let id = field.id.clone();
            let value = values.get(&id).cloned().unwrap_or(Value::Null);
            match field.kind {
                FieldKind::Check => {
                    let check = gtk::CheckButton::with_label(&field.label);
                    check.set_active(value.as_bool().unwrap_or(false));
                    let this = self.clone();
                    check.connect_toggled(move |check| {
                        this.inner
                            .shown
                            .borrow_mut()
                            .set(&id, Value::Bool(check.is_active()));
                    });
                    form.append(&check);
                }
                FieldKind::Text => {
                    form.append(&label(&field.label));
                    let entry = gtk::Entry::new();
                    entry.set_text(value.as_str().unwrap_or_default());
                    let this = self.clone();
                    entry.connect_changed(move |entry| {
                        this.inner
                            .shown
                            .borrow_mut()
                            .set(&id, Value::String(entry.text().to_string()));
                    });
                    let this = self.clone();
                    entry.connect_activate(move |_| this.submit());
                    form.append(&entry);
                }
                FieldKind::Choice => {
                    form.append(&label(&field.label));
                    let options: Vec<&str> = field.options.iter().map(String::as_str).collect();
                    let choice = gtk::DropDown::from_strings(&options);
                    let at = field
                        .options
                        .iter()
                        .position(|option| Some(option.as_str()) == value.as_str())
                        .unwrap_or(0);
                    choice.set_selected(at as u32);
                    let this = self.clone();
                    let words = field.options.clone();
                    choice.connect_selected_notify(move |choice| {
                        if let Some(word) = words.get(choice.selected() as usize) {
                            this.inner
                                .shown
                                .borrow_mut()
                                .set(&id, Value::String(word.clone()));
                        }
                    });
                    form.append(&choice);
                }
            }
        }
        let button = gtk::Button::with_label(
            shown
                .panel()
                .map_or("Submit", |panel| panel.submit.as_str()),
        );
        button.add_css_class("suggested-action");
        button.set_halign(gtk::Align::End);
        let this = self.clone();
        button.connect_clicked(move |_| this.submit());
        form.append(&button);
        self.inner.scroller.set_child(Some(&form));
    }

    /// The form's button: its feature is sent what the fields hold.
    fn submit(&self) {
        let (panel, values) = {
            let shown = self.inner.shown.borrow();
            let Some(panel) = shown.panel() else { return };
            (panel.id.clone(), shown.values())
        };
        crate::control::submit(&panel, values);
    }
}

fn label(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.add_css_class("dim-label");
    label
}

/// A table's row of cells, or its columns' names.
fn cells(words: &[String], heading: bool) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_homogeneous(true);
    row.set_margin_start(12);
    row.set_margin_end(12);
    for word in words {
        let cell = gtk::Label::new(Some(word));
        cell.set_xalign(0.0);
        cell.set_ellipsize(gtk::pango::EllipsizeMode::End);
        if heading {
            cell.add_css_class("heading");
            cell.set_margin_top(3);
            cell.set_margin_bottom(3);
        }
        row.append(&cell);
    }
    row
}
