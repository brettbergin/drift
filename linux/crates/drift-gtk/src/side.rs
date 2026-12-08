//! What is down the left of a window opened on a folder: one page at a
//! time (the tree, the search panel, the changes) with a row
//! of buttons at its foot to switch between them, as the Mac's
//! `SideSwitcherView`. A page is added under its kind; adding one again
//! puts the new widget in the old one's place. The row's width is shared
//! out among the pages; when they would need shares narrower than the
//! narrowest, the last is a "More" button whose menu lists the rest
//! (`drift_shell::side_views::RowLayout`), the page shown keeping a
//! button of its own.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use drift_shell::side_views::RowLayout;

/// A page of the side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// The folder's tree.
    Files,
    /// Search in files.
    Search,
    /// What has changed in the folder's repository.
    Changes,
    /// What flow found (docs/flow.md).
    Flows,
    /// What the document in front defines.
    Outline,
    /// A feature's panel (docs/extending.md).
    Feature,
}

impl Page {
    /// Every page, in the order the row shows them.
    pub const ALL: [Self; 6] = [
        Self::Files,
        Self::Search,
        Self::Changes,
        Self::Outline,
        Self::Flows,
        Self::Feature,
    ];

    /// Its name in the stack.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Files => "files",
            Self::Search => "search",
            Self::Changes => "changes",
            Self::Flows => "flows",
            Self::Outline => "outline",
            Self::Feature => "feature",
        }
    }

    /// The symbol its button is drawn with.
    fn icon(self) -> &'static str {
        match self {
            Self::Files => "folder-symbolic",
            Self::Search => "system-search-symbolic",
            Self::Changes => "document-edit-symbolic",
            Self::Flows => "emblem-shared-symbolic",
            Self::Outline => "view-list-symbolic",
            Self::Feature => "application-x-addon-symbolic",
        }
    }

    /// What its button says under the pointer.
    fn help(self) -> &'static str {
        match self {
            Self::Files => "Files (Ctrl+Shift+E)",
            Self::Search => "Search (Ctrl+Shift+F)",
            Self::Changes => "Changes (Ctrl+Alt+Shift+G)",
            Self::Flows => "Flows",
            Self::Outline => "Outline",
            Self::Feature => "Feature",
        }
    }
}

/// The side. Cheap to clone.
#[derive(Clone)]
pub struct Side {
    inner: Rc<Inner>,
}

struct Inner {
    widget: gtk::Box,
    stack: gtk::Stack,
    row: gtk::Box,
    buttons: RefCell<Vec<(Page, gtk::ToggleButton)>>,
    /// The button for the pages that did not fit.
    more: gtk::MenuButton,
    /// How wide the row is, in pixels, as it was last laid out.
    width: Cell<i32>,
}

impl Side {
    /// An empty side.
    pub fn new() -> Self {
        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.set_transition_type(gtk::StackTransitionType::None);
        // As narrow as the page shown can be, not the widest page.
        stack.set_hhomogeneous(false);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.set_homogeneous(true);
        row.add_css_class("drift-side-switcher");
        // What the row has to share out: a probe as wide as it, over it,
        // that takes no clicks.
        let probe = gtk::DrawingArea::new();
        probe.set_can_target(false);
        let holder = gtk::Overlay::new();
        holder.set_child(Some(&row));
        holder.add_overlay(&probe);
        let more = gtk::MenuButton::new();
        more.set_icon_name("view-more-symbolic");
        more.set_tooltip_text(Some("More"));
        more.add_css_class("flat");
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("drift-side");
        widget.append(&stack);
        widget.append(&holder);
        let side = Self {
            inner: Rc::new(Inner {
                widget,
                stack,
                row,
                buttons: RefCell::new(Vec::new()),
                more,
                width: Cell::new(0),
            }),
        };
        let weak = Rc::downgrade(&side.inner);
        probe.connect_resize(move |_, width, _| {
            let Some(inner) = weak.upgrade() else { return };
            if inner.width.get() == width {
                return;
            }
            inner.width.set(width);
            // Not while the side is being laid out.
            let weak = Rc::downgrade(&inner);
            glib::idle_add_local_once(move || {
                if let Some(inner) = weak.upgrade() {
                    Self { inner }.buttons();
                }
            });
        });
        side
    }

    /// What the window shows.
    pub fn widget(&self) -> &gtk::Box {
        &self.inner.widget
    }

    /// Puts `child` in as `page`, in place of what it had.
    pub fn set(&self, page: Page, child: &impl IsA<gtk::Widget>) {
        let stack = &self.inner.stack;
        let was_shown = self.shown() == Some(page);
        if let Some(old) = stack.child_by_name(page.name()) {
            stack.remove(&old);
        }
        stack.add_named(child, Some(page.name()));
        if was_shown {
            stack.set_visible_child_name(page.name());
        }
        self.buttons();
    }

    /// Takes `page` out of the side, if it has it.
    pub fn remove(&self, page: Page) {
        if let Some(old) = self.inner.stack.child_by_name(page.name()) {
            self.inner.stack.remove(&old);
        }
        self.buttons();
    }

    /// Calls `changed` when another page is shown.
    pub fn connect_changed(&self, changed: impl Fn() + 'static) {
        self.inner
            .stack
            .connect_visible_child_name_notify(move |_| changed());
    }

    /// Whether the side has `page`.
    pub fn has(&self, page: Page) -> bool {
        self.inner.stack.child_by_name(page.name()).is_some()
    }

    /// The page showing, if any.
    pub fn shown(&self) -> Option<Page> {
        let name = self.inner.stack.visible_child_name()?;
        Page::ALL.into_iter().find(|page| page.name() == name)
    }

    /// Shows `page`, if the side has it.
    pub fn show(&self, page: Page) {
        if self.inner.stack.child_by_name(page.name()).is_none() {
            return;
        }
        self.inner.stack.set_visible_child_name(page.name());
        let has_button = self
            .inner
            .buttons
            .borrow()
            .iter()
            .any(|(each, _)| *each == page);
        if !has_button {
            // From "More": it takes a button of its own.
            self.buttons();
            return;
        }
        for (each, button) in self.inner.buttons.borrow().iter() {
            button.set_active(*each == page);
        }
    }

    /// The pages the side has, in the row's order.
    fn pages(&self) -> Vec<Page> {
        Page::ALL
            .into_iter()
            .filter(|page| self.inner.stack.child_by_name(page.name()).is_some())
            .collect()
    }

    /// A button for each page the side has that fits, the one showing
    /// pressed, and "More" for the rest.
    fn buttons(&self) {
        let row = &self.inner.row;
        while let Some(child) = row.first_child() {
            row.remove(&child);
        }
        let shown = self.shown();
        let pages = self.pages();
        let width = self.inner.width.get();
        let layout = if width > 0 {
            RowLayout::fit(&pages, shown, f64::from(width), 1.0)
        } else {
            RowLayout {
                shown: pages.clone(),
                overflow: Vec::new(),
            }
        };
        let mut buttons = Vec::new();
        let mut group: Option<gtk::ToggleButton> = None;
        for page in layout.shown.iter().copied() {
            let button = gtk::ToggleButton::new();
            button.set_icon_name(page.icon());
            button.set_tooltip_text(Some(page.help()));
            button.add_css_class("flat");
            button.set_active(shown == Some(page));
            if let Some(first) = &group {
                button.set_group(Some(first));
            } else {
                group = Some(button.clone());
            }
            let weak = Rc::downgrade(&self.inner);
            button.connect_clicked(move |_| {
                if let Some(inner) = weak.upgrade() {
                    Self { inner }.show(page);
                }
            });
            row.append(&button);
            buttons.push((page, button));
        }
        if layout.has_more() {
            self.inner
                .more
                .set_popover(Some(&self.more_menu(&layout.overflow)));
            row.append(&self.inner.more);
        }
        // One page needs no row to switch.
        row.set_visible(pages.len() > 1);
        self.inner.buttons.replace(buttons);
    }

    /// The menu behind "More": each page that did not fit, in order.
    fn more_menu(&self, overflow: &[Page]) -> gtk::Popover {
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let popover = gtk::Popover::new();
        popover.set_has_arrow(false);
        popover.add_css_class("menu");
        popover.set_position(gtk::PositionType::Top);
        for page in overflow.iter().copied() {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            line.append(&gtk::Image::from_icon_name(page.icon()));
            let name = page.help().split(" (").next().unwrap_or_default();
            line.append(&gtk::Label::new(Some(name)));
            let button = gtk::Button::new();
            button.set_child(Some(&line));
            button.add_css_class("flat");
            let weak = Rc::downgrade(&self.inner);
            let closing = popover.downgrade();
            button.connect_clicked(move |_| {
                if let Some(popover) = closing.upgrade() {
                    popover.popdown();
                }
                if let Some(inner) = weak.upgrade() {
                    Self { inner }.show(page);
                }
            });
            list.append(&button);
        }
        popover.set_child(Some(&list));
        popover
    }
}

/// The row's look: a rule above it, its buttons faint but the one
/// showing.
pub fn style(rule: &str) -> String {
    format!(
        ".drift-side-switcher {{ border-top: 1px solid {rule}; padding: 2px 4px; }}
         .drift-side-switcher button {{ min-height: 24px; min-width: 20px; padding: 0; opacity: 0.55; }}
         .drift-side-switcher button:checked {{ opacity: 1; background: none; color: @accent_color; }}"
    )
}
