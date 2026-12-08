//! The side and the panes beside it, with a divider between them that
//! drags. Each page down the side (the tree, search, changes, flows, the
//! outline, a feature's panel) has a width of its own, as on the Mac
//! (`panelWidths`): it shows at the width it was last dragged to, else at
//! its usual one (`drift_shell::side_views::usual_width`). The widths are
//! the window's to keep, and the session's: a new window starts at the
//! widths the last one was dragged to, and a window brought back at the
//! widths it had when drift quit.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use gtk::prelude::*;

use drift_shell::side_views;

/// The narrowest it is laid out.
const MIN_WIDTH: i32 = 160;

thread_local! {
    /// The width each page was last dragged to, for the next window.
    static LAST_WIDTHS: RefCell<HashMap<String, i32>> = RefCell::new(HashMap::new());
}

/// How wide `page` is before it is dragged, in whole pixels.
#[allow(clippy::cast_possible_truncation, reason = "a few hundred pixels")]
fn usual(page: &str) -> i32 {
    side_views::usual_width(page) as i32
}

/// The side and the panes. Cheap to clone.
#[derive(Clone)]
pub struct SideSplit {
    paned: gtk::Paned,
    side: gtk::Widget,
    /// The page down the side, by its name.
    page: Rc<RefCell<String>>,
    /// The width each page was dragged to.
    widths: Rc<RefCell<HashMap<String, i32>>>,
    /// The side is being laid out at a page's width, not dragged.
    placing: Rc<Cell<bool>>,
}

impl SideSplit {
    /// `side` on the left of `content`, put away to start with.
    pub fn new(side: &impl IsA<gtk::Widget>, content: &impl IsA<gtk::Widget>) -> Self {
        let paned = gtk::Paned::new(gtk::Orientation::Horizontal);
        paned.set_wide_handle(false);
        paned.set_resize_start_child(false);
        paned.set_shrink_start_child(false);
        paned.set_shrink_end_child(false);
        side.set_size_request(MIN_WIDTH, -1);
        side.set_visible(false);
        paned.set_start_child(Some(side));
        paned.set_end_child(Some(content));
        let widths = LAST_WIDTHS.with(|last| last.borrow().clone());
        let split = Self {
            paned,
            side: side.clone().upcast(),
            page: Rc::new(RefCell::new("files".to_owned())),
            widths: Rc::new(RefCell::new(widths)),
            placing: Rc::new(Cell::new(false)),
        };
        split.paned.set_position(split.width());
        let kept = split.clone();
        split.paned.connect_position_notify(move |paned| {
            let position = paned.position();
            if kept.placing.get()
                || !kept.side.is_visible()
                || position < MIN_WIDTH
                || position == kept.width()
            {
                return;
            }
            let page = kept.page.borrow().clone();
            kept.widths.borrow_mut().insert(page.clone(), position);
            LAST_WIDTHS.with(|last| last.borrow_mut().insert(page, position));
            // Kept with the session once the dragging settles.
            crate::session::book();
        });
        split
    }

    /// Lays the side out at `width`, which is no drag.
    fn place(&self, width: i32) {
        self.placing.set(true);
        self.paned.set_position(width);
        self.placing.set(false);
    }

    /// The page down the side is `page` now (`Page::name`): the side
    /// takes its width.
    pub fn set_page(&self, page: &str) {
        if *self.page.borrow() == page {
            return;
        }
        self.page.replace(page.to_owned());
        if self.side.is_visible() {
            self.place(self.width());
        }
    }

    /// How wide `page` shows, in pixels.
    pub fn width_of(&self, page: &str) -> i32 {
        self.widths
            .borrow()
            .get(page)
            .copied()
            .unwrap_or_else(|| usual(page))
    }

    /// Sets how wide `page` shows, in pixels (no narrower than it can be
    /// laid out).
    pub fn set_width_of(&self, page: &str, width: i32) {
        let width = width.max(MIN_WIDTH);
        if width == usual(page) {
            self.widths.borrow_mut().remove(page);
        } else {
            self.widths.borrow_mut().insert(page.to_owned(), width);
        }
        if *self.page.borrow() == page && self.side.is_visible() {
            self.place(width);
        }
    }

    /// The widths pages were dragged to, by their names, in points: each
    /// one not at its usual width.
    pub fn dragged(&self) -> BTreeMap<String, f64> {
        self.widths
            .borrow()
            .iter()
            .filter(|(page, width)| **width != usual(page))
            .map(|(page, width)| (page.clone(), f64::from(*width)))
            .collect()
    }

    /// What the window shows.
    pub fn widget(&self) -> &gtk::Paned {
        &self.paned
    }

    /// Shows or puts away the side.
    pub fn set_show_sidebar(&self, show: bool) {
        if show == self.side.is_visible() {
            return;
        }
        let width = self.width();
        self.side.set_visible(show);
        if show {
            self.place(width);
        }
    }

    /// Whether the side is showing.
    pub fn shows_sidebar(&self) -> bool {
        self.side.is_visible()
    }

    /// Calls `changed` when the side is shown or put away.
    pub fn connect_show_sidebar_notify(&self, changed: impl Fn() + 'static) {
        self.side.connect_visible_notify(move |_| changed());
    }

    /// The width of the page down the side, in pixels, whether it is
    /// showing or not.
    pub fn width(&self) -> i32 {
        let page = self.page.borrow().clone();
        self.width_of(&page)
    }
}
