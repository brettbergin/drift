//! The side and the panes beside it, with a divider between them that
//! drags. Its width is the window's to keep (`Window::sidebar_width`),
//! and the session's: the side shows again at the width it had, a new
//! window starts at the width the last one was dragged to, and a window
//! brought back at the width it had when drift quit.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;

/// How wide the side is until it is dragged, in pixels.
const DEFAULT_WIDTH: i32 = 260;
/// The narrowest it is laid out.
const MIN_WIDTH: i32 = 160;

thread_local! {
    /// The width a side was last dragged to, for the next window.
    static LAST_WIDTH: Cell<i32> = const { Cell::new(DEFAULT_WIDTH) };
}

/// The side and the panes. Cheap to clone.
#[derive(Clone)]
pub struct SideSplit {
    paned: gtk::Paned,
    side: gtk::Widget,
    width: Rc<Cell<i32>>,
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
        let width = Rc::new(Cell::new(LAST_WIDTH.with(Cell::get)));
        paned.set_position(width.get());
        let split = Self {
            paned,
            side: side.clone().upcast(),
            width,
        };
        let kept = split.clone();
        split.paned.connect_position_notify(move |paned| {
            let position = paned.position();
            if kept.side.is_visible() && position >= MIN_WIDTH && position != kept.width.get() {
                kept.width.set(position);
                LAST_WIDTH.with(|last| last.set(position));
                // Kept with the session once the dragging settles.
                crate::session::book();
            }
        });
        split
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
        let width = self.width.get();
        self.side.set_visible(show);
        if show {
            self.paned.set_position(width);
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

    /// The side's width in pixels, whether it is showing or not.
    pub fn width(&self) -> i32 {
        self.width.get()
    }

    /// Sets the side's width in pixels; it shows at it from now on.
    pub fn set_width(&self, width: i32) {
        let width = width.max(MIN_WIDTH);
        self.width.set(width);
        if self.side.is_visible() {
            self.paned.set_position(width);
        }
    }
}
