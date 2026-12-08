//! A tab's right click, what each tab is called, when the row of tabs
//! shows, and the tab only being looked at from a search's results: the
//! Mac's `TabMenu`, `TabTitles`, `TabBarRule` and preview tabs
//! (EditorWindowController+TabMenu.swift, +Search.swift), whose rules are
//! `drift_shell::tab_titles`.

use std::collections::HashMap;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use serde_json::Value;

use super::{Doc, Window};
use drift_shell::markdown;
use drift_shell::panes::Pane;
use drift_shell::tab_titles::{self, Action};

impl Window {
    /// Gives `tab`, the tab of `doc` on `pane`'s bar, its right-click menu.
    pub(super) fn give_tab_menu(&self, tab: &gtk::Box, pane: Pane, doc: Doc) {
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_SECONDARY);
        let weak = self.downgrade();
        let anchor = tab.downgrade();
        click.connect_pressed(move |gesture, _, x, y| {
            let (Some(window), Some(tab)) = (weak.upgrade(), anchor.upgrade()) else {
                return;
            };
            gesture.set_state(gtk::EventSequenceState::Claimed);
            window.pop_tab_menu(&tab, pane, doc, x, y);
        });
        tab.add_controller(click);
    }

    /// Shows the menu for the tab of `doc` on `pane`'s bar, at `x`, `y` in
    /// `tab`.
    fn pop_tab_menu(&self, tab: &gtk::Box, pane: Pane, doc: Doc, x: f64, y: f64) {
        let (first, here) = {
            let tabs = self.inner.tabs.borrow();
            (tabs.first_pane() == pane, tabs.tabs(pane).len())
        };
        let items = tab_titles::menu(first, here, self.document_count(), true);
        let model = gio::Menu::new();
        let mut section = gio::Menu::new();
        let group = gio::SimpleActionGroup::new();
        for item in items {
            let Some(item) = item else {
                model.append_section(None, &section);
                section = gio::Menu::new();
                continue;
            };
            let action = gio::SimpleAction::new(item.action.name(), None);
            action.set_enabled(item.enabled);
            let weak = self.downgrade();
            let chosen = item.action;
            action.connect_activate(move |_, _| {
                let weak = weak.clone();
                // Once the menu has gone: the bar it was on is drawn again.
                glib::idle_add_local_once(move || {
                    if let Some(window) = weak.upgrade() {
                        window.choose_from_tab_menu(chosen, pane, doc);
                    }
                });
            });
            group.add_action(&action);
            section.append(
                Some(item.title),
                Some(&format!("tab.{}", item.action.name())),
            );
        }
        model.append_section(None, &section);
        tab.insert_action_group("tab", Some(&group));
        let popover = gtk::PopoverMenu::from_model(Some(&model));
        popover.set_parent(tab);
        popover.set_has_arrow(false);
        popover.set_position(gtk::PositionType::Bottom);
        #[allow(clippy::cast_possible_truncation)]
        popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        popover.connect_closed(|popover| {
            let popover = popover.clone();
            glib::idle_add_local_once(move || popover.unparent());
        });
        popover.popup();
    }

    /// Does what the tab menu's item `action` says, to the tab of `doc` on
    /// `pane`'s bar.
    fn choose_from_tab_menu(&self, action: Action, pane: Pane, doc: Doc) {
        if !self.inner.tabs.borrow().tabs(pane).contains(&doc) {
            return;
        }
        match action {
            Action::AddToSplitScreen | Action::ExitSplitScreen => {
                self.split_screen(pane, doc, action == Action::AddToSplitScreen);
            }
            Action::MoveToNewWindow => self.to_new_window(pane, doc),
            Action::Close => self.close_tab(pane, doc),
        }
    }

    /// Add to Split Screen (`add`) or Exit Split Screen: the tab of `doc`
    /// moves out of `pane`, with its editor (its carets, its scroll).
    pub(super) fn split_screen(&self, pane: Pane, doc: Doc, add: bool) {
        let to = {
            let mut tabs = self.inner.tabs.borrow_mut();
            let had = tabs.holders(doc);
            let moved = if add {
                tabs.add_to_split_screen(doc, pane)
            } else {
                tabs.exit_split_screen(doc, pane)
            };
            if !moved {
                return;
            }
            let to = tabs.focus();
            (!had.contains(&to)).then_some(to)
        };
        // Choosing it was choosing it: it stays.
        self.keep_looked_at(doc);
        if let Some(to) = to {
            let mut shown = self.inner.shown.borrow_mut();
            if let Some(moving) = shown.remove(&(pane, doc)) {
                shown.insert((to, doc), moving);
            }
        }
        self.render();
    }

    /// What each tab of the window is called, by its document: its name,
    /// with as many of its folders as tell it from another of the same
    /// name (`index.ts - src`).
    pub(super) fn tab_titles(&self) -> HashMap<Doc, String> {
        let docs: Vec<Doc> = self
            .inner
            .tabs
            .borrow()
            .order()
            .iter()
            .copied()
            .filter(|tab| !markdown::is_preview_number(*tab))
            .collect();
        let named: Vec<(String, Option<String>)> = docs
            .iter()
            .map(|doc| {
                let info = self.info(*doc);
                let name = info
                    .as_ref()
                    .and_then(|info| info.get("name").and_then(Value::as_str))
                    .unwrap_or("Untitled")
                    .to_owned();
                let path = info
                    .as_ref()
                    .and_then(|info| info.get("path").and_then(Value::as_str))
                    .map(str::to_owned);
                (name, path)
            })
            .collect();
        docs.into_iter().zip(tab_titles::unique(&named)).collect()
    }

    /// Whether the window's row of tabs shows: with one pane, not for a
    /// window's one untitled document (`TabBarRule`); always while it is
    /// split, where each pane's bar is how its tabs are reached.
    pub(super) fn bar_shows(&self) -> bool {
        let (order, split) = {
            let tabs = self.inner.tabs.borrow();
            (
                tabs.order().to_vec(),
                tabs.layout().panes().len() > 1 && tabs.layout().zoomed().is_none(),
            )
        };
        if split {
            return true;
        }
        let only_has_file = order
            .first()
            .is_some_and(|tab| markdown::is_preview_number(*tab) || self.path_of(*tab).is_some());
        tab_titles::bar_shows(order.len(), only_has_file, self.inner.transient.get())
    }

    // MARK: Looked at

    /// The tab only being looked at, from a search's results, if any.
    pub(super) fn looked_at(&self) -> Option<Doc> {
        self.inner.looked_at.get()
    }

    /// `doc` is open to stay: it is no longer only being looked at.
    pub(super) fn keep_looked_at(&self, doc: Doc) {
        if self.inner.looked_at.get() == Some(doc) {
            self.inner.looked_at.set(None);
        }
    }

    /// A search's match in `doc`'s file was shown: `had` is whether the
    /// window had a tab on it before, `keep` whether it was opened to stay.
    /// A file only looked at takes the place of the one looked at before,
    /// which closes unless it has changes.
    pub(super) fn looked(&self, doc: Doc, had: bool, keep: bool) {
        let order = self.inner.tabs.borrow().order().to_vec();
        let looked = tab_titles::look(
            self.inner.looked_at.get(),
            doc,
            had,
            keep,
            |tab| order.contains(&tab),
            |tab| self.dirty(tab),
        );
        self.inner.looked_at.set(looked.preview);
        if let Some(gone) = looked.close {
            let holders = self.inner.tabs.borrow().holders(gone);
            for holder in holders {
                self.close_tab_now(holder, gone);
            }
        }
        self.update();
    }
}
