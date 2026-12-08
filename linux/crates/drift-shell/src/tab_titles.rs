//! What each tab of a window is called, when its row of tabs shows, and
//! what a right click on a tab offers: the Mac's `TabTitles`,
//! `TabBarRule` and `TabMenu` (Sources/DriftCore).

use std::collections::{BTreeMap, BTreeSet};

/// A title for each of `documents` (each its name, and its file's whole
/// path if it has one), in their order: the document's name, and where
/// several files have one name, the name and as many of the folders each
/// is in as tells them apart (`index.ts - src`, `index.ts - lib`).
/// Documents with no file keep their name, however many share it.
#[must_use]
pub fn unique(documents: &[(String, Option<String>)]) -> Vec<String> {
    let mut titles: Vec<String> = documents.iter().map(|(name, _)| name.clone()).collect();
    // For each name, the files that have it: which document each is, and
    // the folders it is in, outermost first.
    let mut named: BTreeMap<&str, Vec<(usize, Vec<&str>)>> = BTreeMap::new();
    for (index, (name, path)) in documents.iter().enumerate() {
        let Some(path) = path else { continue };
        let mut folders: Vec<&str> = path.split('/').filter(|step| !step.is_empty()).collect();
        folders.pop();
        named.entry(name).or_default().push((index, folders));
    }
    for (name, files) in named {
        let different = files
            .iter()
            .map(|(_, folders)| folders)
            .collect::<BTreeSet<_>>()
            .len();
        if different < 2 {
            continue;
        }
        // The fewest folders, counted from the file outward, that tell
        // every one of them from the others.
        let deepest = files
            .iter()
            .map(|(_, folders)| folders.len())
            .max()
            .unwrap_or(0);
        let needed = (1..=deepest.max(1))
            .find(|count| {
                files
                    .iter()
                    .map(|(_, folders)| suffix(folders, *count))
                    .collect::<BTreeSet<_>>()
                    .len()
                    == different
            })
            .unwrap_or(deepest);
        for (index, folders) in &files {
            let shown = suffix(folders, needed).join("/");
            titles[*index] = format!("{name} - {}", if shown.is_empty() { "/" } else { &shown });
        }
    }
    titles
}

fn suffix<'a>(folders: &'a [&'a str], count: usize) -> &'a [&'a str] {
    &folders[folders.len().saturating_sub(count)..]
}

/// Whether a window shows its row of tabs, for a window of `tabs` tabs
/// whose only tab, if it has one, is on a file or not (`only_has_file`).
///
/// A tab is how a document is closed, so the row shows whenever there is
/// one to close: for more than one tab, and for a single tab on a file.
/// It stays away for a window's one untitled document, which is what a
/// window has when nothing is open, and in a window opened for one thing
/// that closes with it (`transient`).
#[must_use]
pub fn bar_shows(tabs: usize, only_has_file: bool, transient: bool) -> bool {
    if tabs > 1 {
        return true;
    }
    tabs == 1 && only_has_file && !transient
}

/// What choosing an item of a tab's menu does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Moves the tab, and what it shows, out of the first pane into the
    /// split screen on its right, made for it if there is none.
    AddToSplitScreen,
    /// Moves the tab back into the first pane. A pane left with no tab
    /// closes.
    ExitSplitScreen,
    /// Makes the tab a window of its own.
    MoveToNewWindow,
    /// Closes the tab.
    Close,
}

impl Action {
    /// What the item is called in a menu's actions: `split`, `unsplit`,
    /// `to-new-window`, `close`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::AddToSplitScreen => "split",
            Self::ExitSplitScreen => "unsplit",
            Self::MoveToNewWindow => "to-new-window",
            Self::Close => "close",
        }
    }
}

/// One item of a tab's menu: what it says, what it does, and whether it
/// can be chosen now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// What it says.
    pub title: &'static str,
    /// What it does.
    pub action: Action,
    /// Whether it can be chosen now.
    pub enabled: bool,
}

/// The menu for a tab, `None` between groups, on the bar of the pane it
/// is in. The first pane is the window's own; the others are its split
/// screen. A tab in the first pane can be added to the split screen while
/// that pane would still have a tab; one in another pane can exit it,
/// back to the first. `here` is how many tabs the pane holds, and `tabs`
/// how many the window has. `can_move` is whether the window lets a tab
/// go to a window of its own at all.
#[must_use]
pub fn menu(in_first_pane: bool, here: usize, tabs: usize, can_move: bool) -> Vec<Option<Item>> {
    let split = if in_first_pane {
        Item {
            title: "Add to Split Screen",
            action: Action::AddToSplitScreen,
            enabled: here > 1,
        }
    } else {
        Item {
            title: "Exit Split Screen",
            action: Action::ExitSplitScreen,
            enabled: true,
        }
    };
    vec![
        Some(split),
        None,
        Some(Item {
            title: "Move Tab to New Window",
            action: Action::MoveToNewWindow,
            enabled: can_move && tabs > 1,
        }),
        Some(Item {
            title: "Close Tab",
            action: Action::Close,
            enabled: true,
        }),
    ]
}

/// What showing a search's match did to the tab that is only being
/// looked at (a preview tab): which tab is that now, and which one is to
/// close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Looked<T> {
    /// The tab only being looked at now, if any.
    pub preview: Option<T>,
    /// The tab that was only being looked at and gives way, if any.
    pub close: Option<T>,
}

/// A match in `shown`'s file was shown, from a search's results: `had`
/// is whether the window had a tab on it before, `keep` whether it was
/// opened to stay (Return, a double click) rather than looked at (the
/// arrows). `preview` is the tab only being looked at until now; `open`
/// says whether a tab is still in the window and `dirty` whether its
/// document has changes not saved.
///
/// A file looked at that was not open gets a tab that the next one looked
/// at takes the place of; opening it to stay, or typing in it, keeps it.
/// A preview with changes is kept rather than closed.
pub fn look<T: Copy + Eq>(
    preview: Option<T>,
    shown: T,
    had: bool,
    keep: bool,
    open: impl Fn(T) -> bool,
    dirty: impl Fn(T) -> bool,
) -> Looked<T> {
    if had {
        let preview = if keep && preview == Some(shown) {
            None
        } else {
            preview
        };
        return Looked {
            preview,
            close: None,
        };
    }
    let close = preview.filter(|old| *old != shown && open(*old) && !dirty(*old));
    Looked {
        preview: (!keep).then_some(shown),
        close,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(name: &str, path: Option<&str>) -> (String, Option<String>) {
        (name.to_owned(), path.map(str::to_owned))
    }

    #[test]
    fn a_name_alone_is_the_title() {
        assert_eq!(
            unique(&[
                doc("a.rs", Some("/p/src/a.rs")),
                doc("b.rs", Some("/p/b.rs"))
            ]),
            ["a.rs", "b.rs"]
        );
    }

    #[test]
    fn same_names_get_their_folders() {
        assert_eq!(
            unique(&[
                doc("index.ts", Some("/p/src/index.ts")),
                doc("index.ts", Some("/p/lib/index.ts")),
                doc("other.ts", Some("/p/src/other.ts")),
            ]),
            ["index.ts - src", "index.ts - lib", "other.ts"]
        );
    }

    #[test]
    fn as_many_folders_as_tell_them_apart() {
        assert_eq!(
            unique(&[
                doc("mod.rs", Some("/a/x/src/mod.rs")),
                doc("mod.rs", Some("/b/x/src/mod.rs")),
                doc("mod.rs", Some("/b/y/src/mod.rs")),
            ]),
            ["mod.rs - a/x/src", "mod.rs - b/x/src", "mod.rs - b/y/src"]
        );
    }

    #[test]
    fn a_file_at_the_top_is_slash() {
        assert_eq!(
            unique(&[doc("f", Some("/f")), doc("f", Some("/d/f"))]),
            ["f - /", "f - d"]
        );
    }

    #[test]
    fn documents_with_no_file_keep_their_name() {
        assert_eq!(
            unique(&[doc("Untitled", None), doc("Untitled", None)]),
            ["Untitled", "Untitled"]
        );
    }

    #[test]
    fn the_same_file_twice_is_not_told_apart() {
        assert_eq!(
            unique(&[doc("a", Some("/p/a")), doc("a", Some("/p/a"))]),
            ["a", "a"]
        );
    }

    #[test]
    fn the_bar_is_away_for_one_untitled_document() {
        assert!(!bar_shows(1, false, false));
        assert!(bar_shows(1, true, false));
        assert!(!bar_shows(1, true, true));
        assert!(bar_shows(2, false, false));
        assert!(bar_shows(2, false, true));
        assert!(!bar_shows(0, false, false));
    }

    #[test]
    fn the_first_pane_offers_add_to_split_screen() {
        let items = menu(true, 2, 2, true);
        let titles: Vec<Option<&str>> = items
            .iter()
            .map(|item| item.as_ref().map(|item| item.title))
            .collect();
        assert_eq!(
            titles,
            [
                Some("Add to Split Screen"),
                None,
                Some("Move Tab to New Window"),
                Some("Close Tab")
            ]
        );
        assert!(items.iter().flatten().all(|item| item.enabled));
    }

    #[test]
    fn a_lone_tab_cannot_leave_its_pane_or_window() {
        let items = menu(true, 1, 1, true);
        let enabled: Vec<bool> = items.iter().flatten().map(|item| item.enabled).collect();
        assert_eq!(enabled, [false, false, true]);
        let moving = menu(true, 3, 3, false);
        assert!(!moving[2].as_ref().unwrap().enabled);
    }

    #[test]
    fn the_split_screen_offers_exit() {
        let items = menu(false, 1, 2, true);
        let first = items[0].as_ref().unwrap();
        assert_eq!(first.title, "Exit Split Screen");
        assert_eq!(first.action, Action::ExitSplitScreen);
        assert!(first.enabled);
    }

    #[test]
    fn a_file_looked_at_gives_way_to_the_next() {
        let open = |_: u32| true;
        let clean = |_: u32| false;
        let first = look(None, 1, false, false, open, clean);
        assert_eq!(
            first,
            Looked {
                preview: Some(1),
                close: None
            }
        );
        let second = look(first.preview, 2, false, false, open, clean);
        assert_eq!(
            second,
            Looked {
                preview: Some(2),
                close: Some(1)
            }
        );
    }

    #[test]
    fn a_preview_with_changes_stays() {
        let looked = look(Some(1), 2, false, false, |_| true, |doc| doc == 1);
        assert_eq!(
            looked,
            Looked {
                preview: Some(2),
                close: None
            }
        );
    }

    #[test]
    fn opening_to_stay_keeps_it() {
        // Return on the one being looked at.
        let kept = look(Some(1), 1, true, true, |_| true, |_| false);
        assert_eq!(
            kept,
            Looked {
                preview: None,
                close: None
            }
        );
        // Return on a file not open: it stays, the one looked at goes.
        let other = look(Some(1), 2, false, true, |_| true, |_| false);
        assert_eq!(
            other,
            Looked {
                preview: None,
                close: Some(1)
            }
        );
    }

    #[test]
    fn a_tab_open_already_is_only_shown() {
        let looked = look(Some(1), 3, true, false, |_| true, |_| false);
        assert_eq!(
            looked,
            Looked {
                preview: Some(1),
                close: None
            }
        );
        // A preview closed meanwhile is not closed again.
        let gone = look(Some(1), 2, false, false, |_| false, |_| false);
        assert_eq!(gone.close, None);
    }
}
