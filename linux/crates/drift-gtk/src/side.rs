//! What is down the left of a window opened on a folder: one page at a
//! time (the tree, the search panel, the changes) with a row
//! of buttons at its foot to switch between them, as the Mac's
//! `SideSwitcherView`. A page is added under its kind; adding one again
//! puts the new widget in the old one's place.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;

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
}

impl Side {
    /// An empty side.
    pub fn new() -> Self {
        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.set_transition_type(gtk::StackTransitionType::None);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.set_homogeneous(true);
        row.add_css_class("drift-side-switcher");
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("drift-side");
        widget.append(&stack);
        widget.append(&row);
        Self {
            inner: Rc::new(Inner {
                widget,
                stack,
                row,
                buttons: RefCell::new(Vec::new()),
            }),
        }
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
        for (each, button) in self.inner.buttons.borrow().iter() {
            button.set_active(*each == page);
        }
    }

    /// A button for each page the side has, the one showing pressed.
    fn buttons(&self) {
        let row = &self.inner.row;
        while let Some(child) = row.first_child() {
            row.remove(&child);
        }
        let shown = self.shown();
        let mut buttons = Vec::new();
        let mut group: Option<gtk::ToggleButton> = None;
        for page in Page::ALL {
            if self.inner.stack.child_by_name(page.name()).is_none() {
                continue;
            }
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
        // One page needs no row to switch.
        row.set_visible(buttons.len() > 1);
        self.inner.buttons.replace(buttons);
    }
}

/// The row's look: a rule above it, its buttons faint but the one
/// showing.
pub fn style(rule: &str) -> String {
    format!(
        ".drift-side-switcher {{ border-top: 1px solid {rule}; padding: 2px 4px; }}
         .drift-side-switcher button {{ min-height: 24px; padding: 0; opacity: 0.55; }}
         .drift-side-switcher button:checked {{ opacity: 1; background: none; color: @accent_color; }}"
    )
}
