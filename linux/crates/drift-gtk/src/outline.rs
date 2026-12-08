//! The outline down the side: what the document in front defines, as a
//! tree (`drift_shell::outline`), the things the caret is inside picked
//! out as it moves. A click or Return on a row goes to its name, through
//! the jump list; the triangle beside one with things inside opens and
//! closes it. The Mac lists the same symbols with Go to Symbol and the
//! breadcrumbs; this page is the list kept open.
//!
//! The symbols are the breadcrumbs' (`crumbs::Bar`), asked for once for
//! both.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use adw::prelude::*;

use crate::window::Window;
use drift_shell::outline::{self, Spot, Symbol};

/// The page. Cheap to clone.
#[derive(Clone)]
pub(crate) struct OutlinePage {
    inner: Rc<Inner>,
}

struct Inner {
    widget: gtk::Box,
    list: gtk::ListBox,
    empty: gtk::Label,
    symbols: RefCell<Vec<Symbol>>,
    /// The outline the rows were made from, by the bar's count of them.
    made_from: Cell<Option<u64>>,
    /// The keys of the symbols closed (`outline::key`).
    closed: RefCell<HashSet<String>>,
    /// The symbol each row is.
    rows: RefCell<Vec<usize>>,
    /// Set while the list is changed from here, so that no row is gone to.
    quiet: Cell<bool>,
}

impl OutlinePage {
    /// An empty page whose rows go to their symbols in `window`.
    pub(crate) fn new(window: &Window) -> Self {
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Single);
        list.set_activate_on_single_click(true);
        list.add_css_class("drift-outline");
        let empty = gtk::Label::new(Some("Nothing in this file has a name drift knows"));
        empty.set_wrap(true);
        empty.set_margin_top(18);
        empty.set_margin_start(12);
        empty.set_margin_end(12);
        empty.add_css_class("dim-label");
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroller.set_vexpand(true);
        scroller.set_child(Some(&list));
        let heading = gtk::Label::new(Some("Outline"));
        heading.set_xalign(0.0);
        heading.add_css_class("drift-outline-heading");
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.append(&heading);
        widget.append(&empty);
        widget.append(&scroller);
        let page = Self {
            inner: Rc::new(Inner {
                widget,
                list,
                empty,
                symbols: RefCell::default(),
                made_from: Cell::new(None),
                closed: RefCell::default(),
                rows: RefCell::default(),
                quiet: Cell::new(false),
            }),
        };
        let weak = window.downgrade();
        let this = Rc::downgrade(&page.inner);
        page.inner.list.connect_row_activated(move |_, row| {
            let (Some(window), Some(inner)) = (weak.upgrade(), this.upgrade()) else {
                return;
            };
            if inner.quiet.get() {
                return;
            }
            let index = usize::try_from(row.index()).ok();
            let place = index
                .and_then(|index| inner.rows.borrow().get(index).copied())
                .and_then(|symbol| inner.symbols.borrow().get(symbol).map(Symbol::position));
            if let Some(place) = place {
                crate::navigate::jump_to(&window, place.line, place.column);
            }
        });
        page
    }

    /// What the side shows.
    pub(crate) fn widget(&self) -> &gtk::Box {
        &self.inner.widget
    }

    /// Shows `symbols`, the bar's outline number `made_from`, making the
    /// rows again only when it is another; and picks out the innermost
    /// thing the caret at `caret` is inside.
    pub(crate) fn follow(&self, made_from: u64, symbols: &[Symbol], caret: Spot) {
        if self.inner.made_from.get() != Some(made_from) {
            self.inner.made_from.set(Some(made_from));
            self.inner.symbols.replace(symbols.to_vec());
            self.rebuild();
        }
        self.pick(caret);
    }

    fn rebuild(&self) {
        let inner = &self.inner;
        inner.quiet.set(true);
        inner.list.remove_all();
        let symbols = inner.symbols.borrow();
        let shown = outline::visible(&symbols, &inner.closed.borrow());
        for index in &shown {
            inner.list.append(&self.row(&symbols, *index));
        }
        inner.empty.set_visible(symbols.is_empty());
        inner.rows.replace(shown);
        inner.quiet.set(false);
    }

    fn row(&self, symbols: &[Symbol], index: usize) -> gtk::ListBoxRow {
        let symbol = &symbols[index];
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        line.set_margin_start(6 + 14 * i32::try_from(symbol.depth).unwrap_or(0));
        if outline::has_children(symbols, index) {
            let key = outline::key(symbols, index);
            let closed = self.inner.closed.borrow().contains(&key);
            let toggle = gtk::Button::from_icon_name(if closed {
                "pan-end-symbolic"
            } else {
                "pan-down-symbolic"
            });
            toggle.add_css_class("flat");
            toggle.add_css_class("drift-outline-toggle");
            toggle.set_tooltip_text(Some(if closed { "Open" } else { "Close" }));
            let this = Rc::downgrade(&self.inner);
            toggle.connect_clicked(move |_| {
                let Some(inner) = this.upgrade() else {
                    return;
                };
                {
                    let mut set = inner.closed.borrow_mut();
                    if !set.remove(&key) {
                        set.insert(key.clone());
                    }
                }
                let page = Self { inner };
                // After the click that is still running on the button.
                gtk::glib::idle_add_local_once(move || page.rebuild());
            });
            line.append(&toggle);
        } else {
            let room = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            room.set_size_request(24, -1);
            line.append(&room);
        }
        let name = gtk::Label::new(Some(&symbol.name));
        name.set_xalign(0.0);
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let kind = gtk::Label::new(Some(&symbol.kind));
        kind.add_css_class("dim-label");
        kind.add_css_class("drift-outline-kind");
        kind.set_hexpand(true);
        kind.set_xalign(0.0);
        line.append(&name);
        line.append(&kind);
        let row = gtk::ListBoxRow::new();
        row.set_child(Some(&line));
        row.set_tooltip_text(Some(&format!("{}   Ln {}", symbol.kind, symbol.line + 1)));
        row
    }

    /// Picks out the row of the innermost thing the caret is inside that
    /// is showing.
    fn pick(&self, caret: Spot) {
        let inner = &self.inner;
        let around = outline::around(caret, &inner.symbols.borrow());
        let rows = inner.rows.borrow();
        let at = around
            .iter()
            .rev()
            .find_map(|symbol| rows.iter().position(|row| row == symbol));
        let row = at
            .and_then(|at| i32::try_from(at).ok())
            .and_then(|at| inner.list.row_at_index(at));
        if inner.list.selected_row() == row {
            return;
        }
        inner.quiet.set(true);
        match &row {
            Some(row) => inner.list.select_row(Some(row)),
            None => inner.list.unselect_all(),
        }
        inner.quiet.set(false);
    }
}

/// The page's look.
pub(crate) fn style(subtext: &str) -> String {
    format!(
        "label.drift-outline-heading {{ padding: 8px 12px 4px; font-weight: bold; font-size: 0.85em; color: {subtext}; }}
         list.drift-outline {{ background: none; }}
         list.drift-outline row {{ padding: 1px 4px; min-height: 0; }}
         button.drift-outline-toggle {{ min-width: 20px; min-height: 20px; padding: 0; }}
         label.drift-outline-kind {{ font-size: 0.8em; }}"
    )
}
