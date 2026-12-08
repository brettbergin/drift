//! Open Recent (`file.open_recent`): the folders and files opened lately
//! (`drift_shell::recent`, kept where the Mac keeps them, beside the
//! session), noted as they open and offered in a picker.

use std::path::Path;

use adw::prelude::*;

use crate::picker::{self, Found, Item, Source};
use crate::window::Window;
use drift_shell::fuzzy;
use drift_shell::recent::RecentStore;

fn store() -> Option<RecentStore> {
    RecentStore::standard(|name| std::env::var(name).ok())
}

/// Notes that the folder or file at `path` was opened.
pub fn note(path: &Path) {
    let Some(store) = store() else { return };
    let whole = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if let Err(error) = store.note(&whole) {
        crate::log::problem("the recent files could not be kept", &error.to_string());
    }
}

/// A picker of the folders and files opened lately that are still there;
/// choosing a folder puts the window in front on it, a file opens.
pub fn picker(window: &Window) {
    let Some(store) = store() else { return };
    let home = std::env::var("HOME").unwrap_or_default();
    let rows = store.load().existing().rows(&home);
    if rows.is_empty() {
        window.say_briefly("Nothing has been opened lately.");
        return;
    }
    let shown = std::rc::Rc::new(std::cell::RefCell::new(Vec::<usize>::new()));
    let listed = std::rc::Rc::clone(&shown);
    let all = rows.clone();
    let search = move |query: &str| {
        let mut ranked: Vec<(i64, usize, Item)> = all
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let title = fuzzy::matches(query, &row.title);
                let detail = fuzzy::matches(query, &row.detail);
                let score = match (&title, &detail) {
                    (Some(title), _) => title.score,
                    (None, Some(detail)) => detail.score - 1,
                    (None, None) if query.is_empty() => 0,
                    (None, None) => return None,
                };
                Some((
                    score,
                    index,
                    Item {
                        title: row.title.clone(),
                        title_marks: title.map(|found| found.positions).unwrap_or_default(),
                        detail: row.detail.clone(),
                        detail_marks: Vec::new(),
                        key: String::new(),
                    },
                ))
            })
            .collect();
        if !query.is_empty() {
            ranked.sort_by_key(|(score, index, _)| (-score, *index));
        }
        listed.replace(ranked.iter().map(|(_, index, _)| *index).collect());
        Found {
            items: ranked.into_iter().map(|(_, _, item)| item).collect(),
            pending: false,
        }
    };
    let gtk_window = window.window.clone();
    let choose = move |chosen: usize| {
        let Some(row) = shown
            .borrow()
            .get(chosen)
            .and_then(|index| rows.get(*index))
        else {
            return;
        };
        let action = if row.folder {
            "app.open-folder-in-front"
        } else {
            "app.open-path"
        };
        let _ = WidgetExt::activate_action(&gtk_window, action, Some(&row.path.to_variant()));
    };
    picker::present(
        &window.window,
        Source {
            placeholder: "Open a folder or a file opened lately",
            search: Box::new(search),
            choose: Box::new(choose),
        },
    );
}
