//! What was open when drift last ran, to bring back when it starts again:
//! the Mac's `Session` and `SessionStore` (Sources/DriftCore/Session.swift),
//! in the shape the Linux windows have.
//!
//! A window keeps its documents in the order of its tabs, each a file by
//! its path or a document that was never saved by the name of its draft
//! (a file beside the session, `drafts/<name>.txt`); how it was split, what
//! each pane held and showed, and where each pane was in each document it
//! held (the caret, the scroll, what was folded); which pane had the
//! keyboard; its size; whether it wrapped; its folders in order and
//! what was open in each one's tree, what was down its side and how wide
//! the side was, and what its search panel asked for. Pins are every
//! window's, and kept once. A Markdown preview is not kept, as on the Mac.
//!
//! A session file is outside input: what cannot be read costs that part,
//! not the session, and nothing in it names a file outside its folder.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::navigate::{JUMP_LIMIT, JumpList};
use crate::panes::{Node, Pane, PaneLayout};
use crate::pins::Pin;

/// The shape of the file this drift writes. A file of another version is
/// left alone, not misread.
pub const VERSION: u32 = 1;

/// One document of a window: a file, or a draft.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tab {
    /// A file, by its absolute path.
    Path(String),
    /// A document that was never saved, by the name of its draft.
    Draft(String),
}

/// A place in a document: a line and a column, from 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Caret {
    /// The line.
    pub line: u64,
    /// The column, in the engine's units.
    pub column: u64,
}

/// Where a pane was in one document it held.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// Which of the window's tabs, from 0.
    pub tab: usize,
    /// Its primary caret.
    #[serde(default)]
    pub caret: Caret,
    /// How far down it was scrolled, in points.
    #[serde(default)]
    pub scroll: f64,
    /// The lines with something folded under them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folds: Vec<u64>,
}

/// One pane of a window.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PaneState {
    /// The pane's number in the layout.
    pub pane: Pane,
    /// The tabs its bar held, from 0, in the window's order.
    pub tabs: Vec<usize>,
    /// The tab it showed.
    pub showing: usize,
    /// Where it was in each of them.
    #[serde(default)]
    pub places: Vec<Place>,
}

/// What a window's search panel asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Search {
    /// What to look for.
    #[serde(default)]
    pub pattern: String,
    /// Whether it is a regular expression.
    #[serde(default)]
    pub regex: bool,
    /// Whether capitals matter.
    #[serde(default)]
    pub case_sensitive: bool,
    /// Whether only whole words match.
    #[serde(default)]
    pub whole_word: bool,
    /// The files to keep to.
    #[serde(default)]
    pub include: String,
    /// The files to leave out.
    #[serde(default)]
    pub exclude: String,
}

/// One folder of a window, and what was open in its tree.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    /// The folder, by its absolute path.
    pub path: String,
    /// The folders open in its tree, by their paths from it; the empty
    /// path for its top row (in a window of several folders).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open: Vec<String>,
}

/// One window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    /// Its documents, in the order of its tabs.
    #[serde(default)]
    pub tabs: Vec<Tab>,
    /// How it was split.
    #[serde(default = "one_pane")]
    pub layout: Node,
    /// Each pane, with what it held.
    #[serde(default)]
    pub panes: Vec<PaneState>,
    /// The pane with the keyboard.
    #[serde(default)]
    pub focus: Pane,
    /// Its size, in points.
    #[serde(default)]
    pub width: i32,
    /// Its size, in points.
    #[serde(default)]
    pub height: i32,
    /// Whether it was maximized.
    #[serde(default)]
    pub maximized: bool,
    /// Whether its long lines wrapped.
    #[serde(default)]
    pub wrap: bool,
    /// The folder it was on: the first of `folders`, kept for a drift
    /// that knows only one (and read from a session written by one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Every folder it was on, in the order of the tree's top rows, each
    /// with what was open in its tree. Empty in a session written by a
    /// drift with one folder a window: `folder` and `tree_open` say it
    /// (`Window::all_folders`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<Folder>,
    /// Which page was down its side (`files`, `search`, `changes`,
    /// `flows`), and whether the side was shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    /// Whether the side was shown.
    #[serde(default)]
    pub side_shown: bool,
    /// The folders open in its tree, by their paths from `folder`: the
    /// first of `folders`' `open`, without its top row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tree_open: Vec<String>,
    /// How wide its side was, in points; `None` for the usual width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side_width: Option<f64>,
    /// How wide each other page down its side was dragged to, by the
    /// page's name (`search`, `changes`, `flows`, `outline`, `feature`);
    /// a page not here is at its usual width (`side_views::usual_width`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub panel_widths: BTreeMap<String, f64>,
    /// Preferred assistant width in logical pixels, before compact layout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assistant_width: Option<i32>,
    /// What its search panel asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<Search>,
    /// Its jump list (Go Back / Go Forward).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jumps: Option<JumpList>,
}

/// `jumps` with only its places in files that are still there: a
/// document with no file does not outlive the session. Where the list
/// was stays on the place it was at, or the next one kept.
fn restorable_jumps(jumps: &JumpList, is_file: &impl Fn(&Path) -> bool) -> JumpList {
    let mut at = 0;
    let mut places = Vec::new();
    for (index, place) in jumps.places().iter().enumerate() {
        let kept = place
            .path
            .as_deref()
            .is_some_and(|path| path.starts_with('/') && is_file(Path::new(path)));
        if kept {
            if index < jumps.at() {
                at += 1;
            }
            places.push(place.clone());
        }
    }
    JumpList::restored(places, at, JUMP_LIMIT)
}

fn one_pane() -> Node {
    Node::Pane(0)
}

impl Default for Window {
    fn default() -> Self {
        Self {
            tabs: Vec::new(),
            layout: one_pane(),
            panes: Vec::new(),
            focus: 0,
            width: 0,
            height: 0,
            maximized: false,
            wrap: false,
            folder: None,
            folders: Vec::new(),
            side: None,
            side_shown: false,
            tree_open: Vec::new(),
            side_width: None,
            panel_widths: BTreeMap::new(),
            assistant_width: None,
            search: None,
            jumps: None,
        }
    }
}

/// How narrow and how wide a side may be, in points.
pub const SIDE_WIDTHS: (f64, f64) = (120.0, 600.0);

/// What was open, and what was pinned.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Session {
    /// The windows, back to front.
    #[serde(default)]
    pub windows: Vec<Window>,
    /// The pins, by slot.
    #[serde(default)]
    pub pins: Vec<Pin>,
    /// What the search panels looked for, oldest first.
    #[serde(default)]
    pub history: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    #[serde(default)]
    windows: Vec<serde_json::Value>,
    #[serde(default)]
    pins: Vec<serde_json::Value>,
    #[serde(default)]
    history: Vec<String>,
}

/// Whether `name` can name a draft: lower-case letters, digits and
/// hyphens, then `.txt`. Its name becomes a file's, so nothing with a
/// slash or a dot to climb with gets through.
#[must_use]
pub fn is_draft_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".txt") else {
        return false;
    };
    (1..=64).contains(&stem.len())
        && stem
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Whether `path` names something inside a folder, by its path from it:
/// not absolute, not empty, and no name on the way that is empty or
/// climbs.
#[must_use]
pub fn is_inside_folder(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && path
            .split('/')
            .all(|name| !name.is_empty() && name != "." && name != "..")
}

impl Session {
    /// The session in `text`: `None` if it is not one this drift
    /// understands. A window or pin that cannot be read is left out.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let stored: Stored = serde_json::from_str(text).ok()?;
        if stored.version != VERSION {
            return None;
        }
        Some(Self {
            windows: stored
                .windows
                .into_iter()
                .filter_map(|window| serde_json::from_value(window).ok())
                .collect(),
            pins: stored
                .pins
                .into_iter()
                .filter_map(|pin| serde_json::from_value(pin).ok())
                .collect(),
            history: stored.history,
        })
    }

    /// The session as its file holds it.
    #[must_use]
    pub fn write(&self) -> String {
        let stored = Stored {
            version: VERSION,
            windows: self
                .windows
                .iter()
                .filter_map(|window| serde_json::to_value(window).ok())
                .collect(),
            pins: self
                .pins
                .iter()
                .filter_map(|pin| serde_json::to_value(pin).ok())
                .collect(),
            history: self.history.clone(),
        };
        serde_json::to_string_pretty(&stored).unwrap_or_default()
    }

    /// The drafts the session names.
    #[must_use]
    pub fn drafts(&self) -> BTreeSet<String> {
        self.windows
            .iter()
            .flat_map(|window| &window.tabs)
            .filter_map(|tab| match tab {
                Tab::Draft(name) => Some(name.clone()),
                Tab::Path(_) => None,
            })
            .collect()
    }

    /// The part of the session that can be brought back now: tabs on
    /// absolute paths to files that are there (`is_file`) or drafts that
    /// are (`has_draft`), each once in the whole session; the folders that
    /// are there (`is_folder`), and the folders open in their trees that
    /// are. A window with no tab left comes back
    /// only if it is on a folder. A pane's numbers are mended to what is
    /// left (`settled`), and a side width is brought within bounds.
    #[must_use]
    pub fn restorable(
        &self,
        is_file: impl Fn(&Path) -> bool,
        is_folder: impl Fn(&Path) -> bool,
        has_draft: impl Fn(&str) -> bool,
    ) -> Self {
        let mut seen: BTreeSet<Tab> = BTreeSet::new();
        let windows = self
            .windows
            .iter()
            .filter_map(|saved| {
                let mut window = saved.clone();
                window.set_folders(restorable_folders(&saved.all_folders(), &is_folder));
                // Which tabs come back, and where each goes.
                let mut moved: BTreeMap<usize, usize> = BTreeMap::new();
                let mut kept = Vec::new();
                for (index, tab) in saved.tabs.iter().enumerate() {
                    let usable = match tab {
                        Tab::Path(path) => path.starts_with('/') && is_file(Path::new(path)),
                        Tab::Draft(name) => is_draft_name(name) && has_draft(name),
                    };
                    if usable && seen.insert(tab.clone()) {
                        moved.insert(index, kept.len());
                        kept.push(tab.clone());
                    }
                }
                window.tabs = kept;
                for pane in &mut window.panes {
                    pane.tabs = pane
                        .tabs
                        .iter()
                        .filter_map(|tab| moved.get(tab).copied())
                        .collect();
                    pane.showing = moved
                        .get(&pane.showing)
                        .copied()
                        .or_else(|| pane.tabs.first().copied())
                        .unwrap_or(0);
                    pane.places = pane
                        .places
                        .iter()
                        .filter_map(|place| {
                            let tab = *moved.get(&place.tab)?;
                            Some(Place {
                                tab,
                                ..place.clone()
                            })
                        })
                        .collect();
                }
                if window.folder.is_none() {
                    window.side = None;
                    window.side_shown = false;
                    window.search = None;
                    window.side_width = None;
                }
                window.jumps = window
                    .jumps
                    .as_ref()
                    .map(|jumps| restorable_jumps(jumps, &is_file))
                    .filter(|jumps| !jumps.places().is_empty());
                // A feature's panel needs no folder, so these stay.
                window.panel_widths = crate::side_views::kept_widths(&window.panel_widths);
                window.side_width = window
                    .side_width
                    .filter(|width| width.is_finite())
                    .map(|width| width.clamp(SIDE_WIDTHS.0, SIDE_WIDTHS.1));
                if window.tabs.is_empty() {
                    window.panes.clear();
                    window.layout = one_pane();
                    window.focus = 0;
                    return window.folder.is_some().then_some(window);
                }
                Some(window)
            })
            .collect();
        Self {
            windows,
            pins: self.pins.clone(),
            history: self.history.clone(),
        }
    }
}

/// `folders` with only the folders that are there (`is_folder`), each
/// once, and in each only the open folders inside it that are there.
fn restorable_folders(folders: &[Folder], is_folder: &impl Fn(&Path) -> bool) -> Vec<Folder> {
    let mut kept: Vec<Folder> = Vec::new();
    for folder in folders {
        let root = Path::new(&folder.path);
        if !folder.path.starts_with('/')
            || !is_folder(root)
            || kept.iter().any(|had| had.path == folder.path)
        {
            continue;
        }
        let mut open: Vec<String> = Vec::new();
        for path in &folder.open {
            let usable = path.is_empty() || (is_inside_folder(path) && is_folder(&root.join(path)));
            if usable && !open.contains(path) {
                open.push(path.clone());
            }
        }
        kept.push(Folder {
            path: folder.path.clone(),
            open,
        });
    }
    kept
}

impl Window {
    /// Every folder the window was on, in order, with what was open in
    /// each one's tree: `folders`, or for a session written by a drift
    /// with one folder a window, `folder` with `tree_open`.
    #[must_use]
    pub fn all_folders(&self) -> Vec<Folder> {
        if !self.folders.is_empty() {
            return self.folders.clone();
        }
        self.folder
            .iter()
            .map(|path| Folder {
                path: path.clone(),
                open: self.tree_open.clone(),
            })
            .collect()
    }

    /// Puts the window on `folders`: `folders` itself, and `folder` and
    /// `tree_open` as the first of them, for a drift that reads only
    /// those.
    pub fn set_folders(&mut self, folders: Vec<Folder>) {
        self.folder = folders.first().map(|folder| folder.path.clone());
        self.tree_open = folders
            .first()
            .map(|folder| {
                folder
                    .open
                    .iter()
                    .filter(|path| !path.is_empty())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        self.folders = folders;
    }

    /// The layout to bring back: the one kept, or one pane if it cannot be
    /// used.
    #[must_use]
    pub fn pane_layout(&self) -> PaneLayout {
        PaneLayout::from_root(self.layout.clone()).unwrap_or_default()
    }

    /// Where a pane was in a tab, if the session says.
    #[must_use]
    pub fn place(&self, pane: Pane, tab: usize) -> Option<&Place> {
        self.panes
            .iter()
            .find(|state| state.pane == pane)?
            .places
            .iter()
            .find(|place| place.tab == tab)
    }
}

/// Where the session is kept: `DRIFT_SESSION_FILE` if it is set, else
/// `$XDG_STATE_HOME/drift/session.json`, else
/// `~/.local/state/drift/session.json`. `env` reads an environment
/// variable.
#[must_use]
pub fn file(env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if let Some(file) = env("DRIFT_SESSION_FILE").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(file));
    }
    if let Some(state) = env("XDG_STATE_HOME").filter(|value| value.starts_with('/')) {
        return Some(Path::new(&state).join("drift/session.json"));
    }
    let home = env("HOME").filter(|value| value.starts_with('/'))?;
    Some(Path::new(&home).join(".local/state/drift/session.json"))
}

/// The folder of drafts beside the session file `file`.
#[must_use]
pub fn drafts_folder(file: &Path) -> PathBuf {
    file.parent()
        .unwrap_or_else(|| Path::new("."))
        .join("drafts")
}

/// A name no other draft has, from a number that differs each time
/// (the time, the process).
#[must_use]
pub fn new_draft_name(seed: u128) -> String {
    format!("{seed:032x}.txt")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panes::Direction;
    use crate::pins::Query;

    fn window(tabs: &[&str]) -> Window {
        Window {
            tabs: tabs
                .iter()
                .map(|path| Tab::Path((*path).to_owned()))
                .collect(),
            panes: vec![PaneState {
                pane: 0,
                tabs: (0..tabs.len()).collect(),
                showing: tabs.len().saturating_sub(1),
                places: (0..tabs.len())
                    .map(|tab| Place {
                        tab,
                        caret: Caret {
                            line: tab as u64,
                            column: 1,
                        },
                        scroll: 10.0 * tab as f64,
                        folds: vec![2],
                    })
                    .collect(),
            }],
            width: 900,
            height: 700,
            ..Window::default()
        }
    }

    #[test]
    fn a_session_is_written_and_read_back() {
        let mut layout = PaneLayout::new();
        layout.split(0, Direction::Right);
        let mut saved = window(&["/a", "/b"]);
        saved.layout = layout.root().clone();
        saved.folder = Some("/proj".to_owned());
        saved.search = Some(Search {
            pattern: "x".to_owned(),
            ..Search::default()
        });
        saved.tabs.push(Tab::Draft("abc-1.txt".to_owned()));
        let session = Session {
            windows: vec![saved],
            pins: vec![Pin {
                slot: 2,
                query: Query::text("pinned"),
            }],
            history: vec!["old".to_owned()],
        };
        let back = Session::read(&session.write()).unwrap();
        assert_eq!(back, session);
        assert_eq!(back.windows[0].pane_layout().panes(), vec![0, 1]);
        assert_eq!(back.drafts(), BTreeSet::from(["abc-1.txt".to_owned()]));
    }

    #[test]
    fn what_cannot_be_read_costs_only_itself() {
        assert!(Session::read("not json").is_none());
        assert!(Session::read(r#"{"version": 99, "windows": []}"#).is_none());
        let back = Session::read(
            r#"{"version": 1, "windows": [{"tabs": [{"path": "/a"}]}, {"tabs": 7}],
                "pins": [{"slot": 1, "query": {"pattern": "p"}}, {"nonsense": true}]}"#,
        )
        .unwrap();
        assert_eq!(back.windows.len(), 1);
        assert_eq!(back.windows[0].layout, Node::Pane(0));
        assert_eq!(back.pins.len(), 1);
    }

    #[test]
    fn only_what_is_there_comes_back() {
        let mut first = window(&["/gone", "/a", "/b"]);
        first.panes[0].showing = 0;
        first.folder = Some("/missing".to_owned());
        first.side = Some("search".to_owned());
        first.side_width = Some(5000.0);
        let mut second = window(&["/a", "/gone"]);
        second.folder = Some("/proj".to_owned());
        second.tree_open = vec!["src".to_owned(), "../up".to_owned(), "nope".to_owned()];
        second.side_width = Some(10.0);
        second.panel_widths = BTreeMap::from([
            ("search".to_owned(), 9000.0),
            ("flows".to_owned(), f64::INFINITY),
        ]);
        let mut drafts = window(&[]);
        drafts.tabs = vec![
            Tab::Draft("kept.txt".to_owned()),
            Tab::Draft("../climb.txt".to_owned()),
            Tab::Draft("lost.txt".to_owned()),
        ];
        let session = Session {
            windows: vec![first, second, drafts, window(&["/gone"])],
            ..Session::default()
        };
        let back = session.restorable(
            |path| path == Path::new("/a") || path == Path::new("/b"),
            |path| path == Path::new("/proj") || path == Path::new("/proj/src"),
            |name| name == "kept.txt",
        );
        assert_eq!(back.windows.len(), 3);
        let first = &back.windows[0];
        assert_eq!(
            first.tabs,
            vec![Tab::Path("/a".into()), Tab::Path("/b".into())]
        );
        assert_eq!(first.panes[0].tabs, vec![0, 1]);
        // What showed is gone: the first left shows.
        assert_eq!(first.panes[0].showing, 0);
        assert_eq!(first.panes[0].places[0].caret.line, 1);
        assert_eq!(first.folder, None);
        assert_eq!(first.side, None);
        assert_eq!(first.side_width, None);
        // /a is the first window's now; the second keeps its folder.
        let second = &back.windows[1];
        assert!(second.tabs.is_empty());
        assert_eq!(second.folder.as_deref(), Some("/proj"));
        assert_eq!(second.tree_open, vec!["src".to_owned()]);
        assert_eq!(second.side_width, Some(SIDE_WIDTHS.0));
        assert_eq!(
            second.panel_widths,
            BTreeMap::from([("search".to_owned(), 600.0)])
        );
        assert_eq!(back.windows[2].tabs, vec![Tab::Draft("kept.txt".into())]);
    }

    fn folder(path: &str, open: &[&str]) -> Folder {
        Folder {
            path: path.to_owned(),
            open: open.iter().map(|path| (*path).to_owned()).collect(),
        }
    }

    #[test]
    fn a_window_of_several_folders_keeps_them_in_order() {
        let mut saved = window(&["/a"]);
        saved.set_folders(vec![
            folder("/two", &["", "src", "src/deep"]),
            folder("/one", &["docs"]),
        ]);
        saved.side_width = Some(310.0);
        // The first stands for them all to a drift that knows only one.
        assert_eq!(saved.folder.as_deref(), Some("/two"));
        assert_eq!(saved.tree_open, vec!["src", "src/deep"]);
        let session = Session {
            windows: vec![saved],
            ..Session::default()
        };
        let text = session.write();
        let stored: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(stored["windows"][0]["folders"][1]["path"], "/one");
        assert_eq!(stored["windows"][0]["folders"][1]["open"][0], "docs");
        assert_eq!(stored["windows"][0]["side_width"], 310.0);
        let back = Session::read(&text).unwrap();
        assert_eq!(back, session);
        let folders = back.windows[0].all_folders();
        assert_eq!(folders[0], folder("/two", &["", "src", "src/deep"]));
        assert_eq!(folders[1], folder("/one", &["docs"]));
    }

    #[test]
    fn a_session_of_one_folder_a_window_reads_as_its_folders() {
        let back = Session::read(
            r#"{"version": 1, "windows": [{"tabs": [{"path": "/a"}], "folder": "/proj",
                "tree_open": ["src"], "side_width": 200.0}]}"#,
        )
        .unwrap();
        let window = &back.windows[0];
        assert!(window.folders.is_empty());
        assert_eq!(window.all_folders(), vec![folder("/proj", &["src"])]);
        let restored = back.restorable(
            |_| true,
            |path| path == Path::new("/proj") || path == Path::new("/proj/src"),
            |_| false,
        );
        let window = &restored.windows[0];
        assert_eq!(window.folders, vec![folder("/proj", &["src"])]);
        assert_eq!(window.side_width, Some(200.0));
        // No folder at all is no folder.
        assert!(Window::default().all_folders().is_empty());
    }

    #[test]
    fn only_folders_that_are_there_come_back() {
        let mut saved = window(&[]);
        saved.set_folders(vec![
            folder("/gone", &["x"]),
            folder("/two", &["", "src", "../up", "/abs", "nope", "src"]),
            folder("relative", &[]),
            folder("/two", &[]),
            folder("/one", &[]),
        ]);
        let session = Session {
            windows: vec![saved],
            ..Session::default()
        };
        let back = session.restorable(
            |_| false,
            |path| {
                ["/one", "/two", "/two/src"]
                    .iter()
                    .any(|there| path == Path::new(there))
            },
            |_| false,
        );
        let window = &back.windows[0];
        assert_eq!(
            window.folders,
            vec![folder("/two", &["", "src"]), folder("/one", &[])]
        );
        // The first that is left is the one a drift of one folder sees.
        assert_eq!(window.folder.as_deref(), Some("/two"));
        assert_eq!(window.tree_open, vec!["src"]);
        // None left: no window, as it has no tab either.
        let mut lost = window.clone();
        lost.set_folders(vec![folder("/gone", &[])]);
        let session = Session {
            windows: vec![lost],
            ..Session::default()
        };
        assert!(
            session
                .restorable(|_| true, |_| false, |_| false)
                .windows
                .is_empty()
        );
    }

    #[test]
    fn jumps_keep_only_files_that_are_there() {
        use crate::navigate::JumpPlace;
        let place = |path: Option<&str>, line| JumpPlace {
            path: path.map(str::to_owned),
            doc: 1,
            line,
            column: 0,
            mark: Some(9),
        };
        let mut kept = window(&["/a"]);
        kept.jumps = Some(JumpList::restored(
            vec![
                place(Some("/a"), 1),
                place(None, 2),
                place(Some("/gone"), 3),
                place(Some("/a"), 4),
            ],
            2,
            JUMP_LIMIT,
        ));
        let mut emptied = window(&["/b"]);
        emptied.jumps = Some(JumpList::restored(vec![place(None, 1)], 0, JUMP_LIMIT));
        let session = Session {
            windows: vec![kept, emptied],
            ..Session::default()
        };
        let text = serde_json::to_string(&session).unwrap();
        let read: Session = serde_json::from_str(&text).unwrap();
        let back = read.restorable(
            |path| path == Path::new("/a") || path == Path::new("/b"),
            |_| false,
            |_| false,
        );
        let jumps = back.windows[0].jumps.as_ref().unwrap();
        let lines: Vec<u64> = jumps.places().iter().map(|place| place.line).collect();
        assert_eq!(lines, vec![1, 4]);
        // It was at the place in /gone: now at the next one kept.
        assert_eq!(jumps.at(), 1);
        assert!(jumps.places().iter().all(|place| place.mark.is_none()));
        assert_eq!(back.windows[1].jumps, None);
    }

    #[test]
    fn drafts_are_named_plainly() {
        assert!(is_draft_name("0af3-9.txt"));
        assert!(is_draft_name(&new_draft_name(12345)));
        assert!(!is_draft_name(".txt"));
        assert!(!is_draft_name("../x.txt"));
        assert!(!is_draft_name("A.txt"));
        assert!(!is_draft_name("a.md"));
        assert!(is_inside_folder("src/lib"));
        assert!(!is_inside_folder("/etc"));
        assert!(!is_inside_folder("a/../b"));
        assert!(!is_inside_folder(""));
    }

    #[test]
    fn the_file_is_where_the_environment_says() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| (*value).to_owned())
            }
        };
        assert_eq!(
            file(env(&[
                ("DRIFT_SESSION_FILE", "/tmp/s.json"),
                ("HOME", "/h")
            ])),
            Some(PathBuf::from("/tmp/s.json"))
        );
        assert_eq!(
            file(env(&[("XDG_STATE_HOME", "/st"), ("HOME", "/h")])),
            Some(PathBuf::from("/st/drift/session.json"))
        );
        assert_eq!(
            file(env(&[("HOME", "/h")])),
            Some(PathBuf::from("/h/.local/state/drift/session.json"))
        );
        assert_eq!(file(env(&[])), None);
        assert_eq!(
            drafts_folder(Path::new("/st/drift/session.json")),
            PathBuf::from("/st/drift/drafts")
        );
    }
}
