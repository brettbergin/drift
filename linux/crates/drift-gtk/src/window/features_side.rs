//! What a window does for the control socket (docs/extending.md): it says
//! which tabs it has (`app.windows`), tells the socket when a tab opens or
//! closes, draws a feature's panel down its side and the features' status
//! items at the end of its status line, takes in what a program changed in
//! the engine, and says what `app.say` asks until the caret next moves.

use std::path::PathBuf;

use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::Value;

use super::{Doc, Window};
use crate::feature_panel::FeaturePanel;
use crate::side::Page;
use drift_shell::control::Changed;
use drift_shell::control_server::TabInfo;
use drift_shell::markdown;

impl Window {
    /// The window's tabs on documents, in order, as `app.windows` tells of
    /// them.
    pub fn tab_infos(&self) -> Vec<TabInfo> {
        let (order, current) = {
            let tabs = self.inner.tabs.borrow();
            (tabs.order().to_vec(), tabs.current())
        };
        order
            .into_iter()
            .filter(|tab| !markdown::is_preview_number(*tab))
            .filter_map(|doc| {
                let info = self.info(doc)?;
                Some(crate::control::tab_info(
                    doc,
                    info.get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("Untitled")
                        .to_owned(),
                    info.get("path").and_then(Value::as_str).map(str::to_owned),
                    current == Some(doc),
                    info.get("dirty").and_then(Value::as_bool).unwrap_or(false),
                ))
            })
            .collect()
    }

    /// Tells the socket of the tabs that opened and closed since it was
    /// last told.
    pub(super) fn announce(&self) {
        let now: Vec<Doc> = self
            .inner
            .tabs
            .borrow()
            .order()
            .iter()
            .copied()
            .filter(|tab| !markdown::is_preview_number(*tab))
            .collect();
        let gone: Vec<(Doc, Option<PathBuf>)> = self
            .inner
            .announced
            .borrow()
            .iter()
            .filter(|(doc, _)| !now.contains(doc))
            .map(|(doc, path)| (*doc, path.clone()))
            .collect();
        for (doc, path) in gone {
            self.inner.announced.borrow_mut().remove(&doc);
            let path = self.path_of(doc).or(path);
            crate::control::closed(doc, path.map(|path| path.to_string_lossy().into_owned()));
        }
        for doc in now {
            if self.inner.announced.borrow().contains_key(&doc) {
                continue;
            }
            let path = self.path_of(doc);
            self.inner.announced.borrow_mut().insert(doc, path.clone());
            crate::control::opened(doc, path.map(|path| path.to_string_lossy().into_owned()));
        }
    }

    /// Tells the socket every tab has closed: the window is going.
    pub(super) fn announce_all_closed(&self) {
        let gone: Vec<(Doc, Option<PathBuf>)> = self.inner.announced.borrow_mut().drain().collect();
        for (doc, path) in gone {
            crate::control::closed(doc, path.map(|path| path.to_string_lossy().into_owned()));
        }
    }

    /// A program changed what the engine holds: the panes on what it may
    /// have changed draw it again.
    pub fn engine_changed(&self, changed: Changed) {
        if let Changed::Document(doc) = changed {
            let holds = self.inner.tabs.borrow().order().contains(&doc);
            if !holds {
                return;
            }
        }
        self.redraw_editors();
        self.update();
    }

    /// Says `text` at the left of the status line until the caret next
    /// moves (`app.say`).
    pub fn say_until_moved(&self, text: &str) {
        let caret = self.editor().map(|editor| {
            let (line, column) = editor.caret();
            (editor.doc(), line, u64::from(column))
        });
        self.say(text);
        self.inner.said.replace(Some((text.to_owned(), caret)));
    }

    /// The caret is at `caret` now: what `app.say` said goes once it has
    /// moved.
    pub(super) fn caret_now(&self, caret: (Doc, u64, u64)) {
        let gone = matches!(&*self.inner.said.borrow(), Some((_, at)) if *at != Some(caret));
        if gone
            && let Some((text, _)) = self.inner.said.take()
            && self.inner.git_status.text() == text
        {
            self.say("");
        }
    }

    /// What features added changed: the status items, and the panel down
    /// the side, which goes if its feature has.
    pub fn features_changed(&self) {
        let now = crate::menus::features_signature();
        if *self.inner.features_menu.borrow() != now {
            self.inner.features_menu.replace(now);
            let (areas, _) = crate::menus::main_menus(&self.window);
            self.inner.menu_bar.set_menu_model(Some(&areas));
        }
        let features = crate::control::features();
        let items: Vec<String> = features
            .statuses()
            .into_iter()
            .map(|status| status.text)
            .collect();
        self.inner.feature_status.set_text(&items.join("    "));
        self.inner.feature_status.set_visible(!items.is_empty());
        self.inner.side.set_panels(
            features
                .panels()
                .into_iter()
                .map(|panel| (panel.id, panel.title))
                .collect(),
        );
        let Some(panel) = self.inner.feature_panel.borrow().clone() else {
            return;
        };
        let Some(id) = panel.panel_id() else { return };
        match features.panel(&id) {
            Some(now) => panel.show(Some(now.clone())),
            None => {
                self.inner.feature_panel.replace(None);
                self.inner.side.set_panel_shown(None);
                let shown = self.inner.side.shown() == Some(Page::Feature);
                self.inner.side.remove(Page::Feature);
                if shown {
                    self.set_side(None);
                }
            }
        }
    }

    /// The Features menu's Show <panel>: `win.feature-panel` with the
    /// panel's id.
    pub(super) fn add_feature_actions(&self) {
        let action = gio::SimpleAction::new("feature-panel", Some(glib::VariantTy::STRING));
        let weak = self.downgrade();
        action.connect_activate(move |_, id| {
            if let (Some(window), Some(id)) =
                (weak.upgrade(), id.and_then(glib::Variant::get::<String>))
            {
                window.show_feature_panel(&id, true);
            }
        });
        self.window.add_action(&action);
    }

    /// Puts the feature's panel `id` down the side, in place of the tree,
    /// its button in the row at the foot of the side pressed; the
    /// keyboard goes there if `focus`.
    pub fn show_feature_panel(&self, id: &str, focus: bool) {
        let Some(shown) = crate::control::features().panel(id).cloned() else {
            return;
        };
        let panel = self.inner.feature_panel.borrow().clone();
        let panel = panel.unwrap_or_else(|| {
            let panel = FeaturePanel::new();
            let this = self.clone();
            panel.connect_leave(move || {
                if let Some(editor) = this.editor() {
                    editor.grab_focus();
                }
            });
            self.inner.feature_panel.replace(Some(panel.clone()));
            panel
        });
        panel.show(Some(shown));
        self.inner.side.set_panel_shown(Some(id));
        if !self.inner.side.has(Page::Feature) {
            self.inner.side.set(Page::Feature, panel.widget());
        }
        self.inner.side.show(Page::Feature);
        self.inner.split.set_show_sidebar(true);
        self.inner.sidebar_button.set_visible(true);
        if focus {
            panel.focus();
        }
    }
}
