//! The folder tree down the left of a window opened on a folder, or on
//! several.
//!
//! Its rows are the engine's (`workspace.children`), a folder's read when
//! it is first opened and again when something in it changes on disk;
//! each has its picture from `icons/` (`drift_shell::icons`) and, if git
//! says it has changed, a dot in the change's color
//! (`drift_shell::tree::Marks`), as on the Mac.
//!
//! A row is known by its path in the tree. A tree of one folder has no
//! top row, and a row's path is from the folder. With several, each
//! folder has a top row whose path is its place among the window's
//! folders (`0`, `1`), and a row's path is that place, a slash, and its
//! path from the folder (`drift_shell::window_folders`, the Mac's
//! scheme). Top rows can be dragged into another order.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gdk, gdk_pixbuf, gio, glib, graphene};
use serde_json::{Value, json};

use crate::engine::Shared;
use crate::{git, log};
use drift_shell::icons::FileIcons;
use drift_shell::theme::{Rgb, ThemeColors};
use drift_shell::tree::{self, Entry, Kind, Marks};
use drift_shell::tree_files;
use drift_shell::window_folders;

/// Called with a file's whole path when its row is clicked.
type OpenFile = Box<dyn Fn(&Path)>;
/// Called with a top row's place and the place it was dropped on.
type Reorder = Box<dyn Fn(usize, usize)>;
/// Called with the whole paths of what was dropped on the tree, and the
/// tree's path of the folder it was dropped in.
type Dropped = Box<dyn Fn(Vec<PathBuf>, String)>;
/// Called with the name typed in a row, or `None` if it was let go of.
type Named = Box<dyn Fn(Option<String>)>;

/// How big a row's picture is drawn, in points.
const ICON: i32 = 16;

/// What a drag of a top row carries, before its place.
const DRAGGED: &str = "drift-tree-folder:";

thread_local! {
    static ICON_FOLDER: RefCell<PathBuf> = const { RefCell::new(PathBuf::new()) };
}

/// Says where the file pictures are (`icons/`), for trees made from now
/// on without being told.
pub fn set_icon_folder(folder: &Path) {
    ICON_FOLDER.with(|kept| kept.replace(folder.to_path_buf()));
}

/// Where the file pictures are, as `set_icon_folder` said.
pub fn icon_folder() -> PathBuf {
    ICON_FOLDER.with(|kept| kept.borrow().clone())
}

/// One of the tree's folders.
struct Folder {
    workspace: u64,
    root: PathBuf,
    name: String,
    marks: Marks,
    /// git's word on its checkout for the status line ("main, 2
    /// changed"); None outside a repository, or until git has answered.
    summary: Option<String>,
    /// Where its checkout is, for the window's header; None outside a
    /// repository, or until git has answered.
    head: Option<drift_shell::git::Head>,
    /// The top folder of the repository it is in, as git last said.
    repository: Option<PathBuf>,
}

/// A folder's tree. Cheap to clone.
#[derive(Clone)]
pub struct Sidebar {
    inner: Rc<Inner>,
}

struct Inner {
    engine: Shared,
    icons: Option<FileIcons>,
    icon_folder: PathBuf,
    light: bool,
    pictures: RefCell<HashMap<String, Option<gdk::Texture>>>,
    folders: RefCell<Vec<Folder>>,
    /// Each folder read so far, by its path in the tree ("" for the top).
    stores: RefCell<HashMap<String, gio::ListStore>>,
    monitors: RefCell<HashMap<String, gio::FileMonitor>>,
    /// The watch of the folders' repositories' own files (`.git`): what
    /// is watched, and whether a look is waiting to be taken.
    git_monitors: RefCell<Vec<(PathBuf, gio::FileMonitor)>>,
    git_waiting: Cell<bool>,
    /// Told when a repository changed by something outside drift.
    repository_changed: RefCell<Option<Box<dyn Fn()>>>,
    rows: RefCell<Vec<Rc<Row>>>,
    model: RefCell<Option<gtk::TreeListModel>>,
    selection: RefCell<Option<gtk::MultiSelection>>,
    /// Whether a look at what changed is waiting to run.
    refreshing: Cell<bool>,
    open: RefCell<Option<OpenFile>>,
    reorder: RefCell<Option<Reorder>>,
    dropped: RefCell<Option<Dropped>>,
    /// Told when git has said how a folder's repository stands.
    git_said: RefCell<Option<Box<dyn Fn()>>>,
    /// Told when git did something to a folder's repository through the
    /// engine (a pull, a checkout, a stash popped): files may have been
    /// written.
    git_changed: RefCell<Option<Box<dyn Fn()>>>,
    /// When a row was last clicked, so that the activation of the same
    /// click (a double click's) does not act twice.
    clicked: Cell<Option<Instant>>,
    /// The widget the window shows.
    widget: gtk::Box,
    list: gtk::ListView,
    menu: gtk::PopoverMenu,
}

/// The widgets of one row, which the list recycles from entry to entry.
struct Row {
    expander: gtk::TreeExpander,
    picture: gtk::Image,
    name: gtk::Label,
    /// The row's name as a field, while it is being renamed in place.
    field: gtk::Entry,
    /// What a name typed in `field` is given to, while it is.
    named: RefCell<Option<Named>>,
    mark: gtk::Label,
    entry: RefCell<Option<Entry>>,
    expanded: RefCell<Option<(gtk::TreeListRow, glib::SignalHandlerId)>>,
}

impl Sidebar {
    /// Opens the folder at `path` in the engine, and a tree of it.
    ///
    /// # Errors
    /// The engine's message, when the folder cannot be opened.
    pub fn open(
        engine: &Shared,
        theme: &ThemeColors,
        icon_folder: &Path,
        path: &Path,
    ) -> Result<Self, String> {
        let folder = open_folder(engine, path)?;
        let icons = match FileIcons::read(icon_folder) {
            Ok(icons) => Some(icons),
            Err(error) => {
                log::problem("the file icons could not be read", &error.0);
                None
            }
        };

        let list = gtk::ListView::new(None::<gtk::NoSelection>, None::<gtk::ListItemFactory>);
        list.add_css_class("drift-tree");
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroller.set_vexpand(true);
        scroller.set_child(Some(&list));
        scroller.add_css_class("drift-sidebar");
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.append(&scroller);
        // Not the list's child: the list takes its children out each
        // time its rows are made again.
        let menu = gtk::PopoverMenu::from_model(None::<&gio::MenuModel>);
        menu.set_parent(&widget);
        menu.set_has_arrow(false);
        menu.set_halign(gtk::Align::Start);

        let sidebar = Self {
            inner: Rc::new(Inner {
                engine: engine.clone(),
                icons,
                icon_folder: icon_folder.to_path_buf(),
                light: is_light(theme.background),
                pictures: RefCell::new(HashMap::new()),
                folders: RefCell::new(Vec::new()),
                stores: RefCell::new(HashMap::new()),
                monitors: RefCell::new(HashMap::new()),
                git_monitors: RefCell::new(Vec::new()),
                git_waiting: Cell::new(false),
                repository_changed: RefCell::new(None),
                rows: RefCell::new(Vec::new()),
                model: RefCell::new(None),
                selection: RefCell::new(None),
                refreshing: Cell::new(false),
                open: RefCell::new(None),
                reorder: RefCell::new(None),
                dropped: RefCell::new(None),
                git_said: RefCell::new(None),
                git_changed: RefCell::new(None),
                clicked: Cell::new(None),
                widget,
                list,
                menu,
            }),
        };
        sidebar.set_up_list();
        // The menu takes the pointer while it is up, so the row it was
        // asked for never hears the button come up, nor the pointer
        // leave: no row stays pressed or lit up after.
        let weak = Rc::downgrade(&sidebar.inner);
        sidebar.inner.menu.connect_closed(move |_| {
            let Some(inner) = weak.upgrade() else { return };
            for row in inner.rows.borrow().iter() {
                if let Some(item) = row.expander.parent() {
                    item.unset_state_flags(gtk::StateFlags::ACTIVE | gtk::StateFlags::PRELIGHT);
                }
            }
        });
        sidebar.adopt(folder);
        sidebar.rebuild(&[]);
        Ok(sidebar)
    }

    /// What the window shows.
    pub fn widget(&self) -> &gtk::Box {
        &self.inner.widget
    }

    /// Whether the keyboard is in the tree.
    pub fn has_keyboard(&self) -> bool {
        let list = &self.inner.list;
        list.has_focus() || list.focus_child().is_some()
    }

    /// Puts the keyboard in the tree.
    pub fn focus(&self) {
        self.inner.list.grab_focus();
    }

    /// The first folder's number in the engine.
    pub fn workspace(&self) -> u64 {
        self.inner
            .folders
            .borrow()
            .first()
            .map_or(0, |folder| folder.workspace)
    }

    /// The first folder, by its whole path.
    pub fn root(&self) -> PathBuf {
        self.inner
            .folders
            .borrow()
            .first()
            .map(|folder| folder.root.clone())
            .unwrap_or_default()
    }

    /// Every folder of the tree, in order: its number in the engine, its
    /// whole path, and its name.
    pub fn folders(&self) -> Vec<(u64, PathBuf, String)> {
        self.inner
            .folders
            .borrow()
            .iter()
            .map(|folder| (folder.workspace, folder.root.clone(), folder.name.clone()))
            .collect()
    }

    /// Calls `open` with a file's whole path when its row is clicked.
    pub fn connect_open(&self, open: impl Fn(&Path) + 'static) {
        self.inner.open.replace(Some(Box::new(open)));
    }

    /// Calls `reorder` with the place of a top row dragged onto another
    /// and that other's place.
    pub fn connect_reorder(&self, reorder: impl Fn(usize, usize) + 'static) {
        self.inner.reorder.replace(Some(Box::new(reorder)));
    }

    /// Calls `dropped` with the whole paths of files dragged onto the tree
    /// (its own rows, or from the file manager) and the tree's path of the
    /// folder they were let go of in: the folder under the pointer, the
    /// folder of the file under it, or the top below the rows.
    pub fn connect_drop(&self, dropped: impl Fn(Vec<PathBuf>, String) + 'static) {
        self.inner.dropped.replace(Some(Box::new(dropped)));
    }

    /// Makes the name of the row at `tree_path` a field to type a name
    /// in, with its first `selected` characters selected, and calls
    /// `named` with what is typed once Return is pressed or the field
    /// loses the keyboard, or with `None` on Escape. False if the row is
    /// not drawn (yet).
    pub fn edit_name(
        &self,
        tree_path: &str,
        selected: usize,
        named: impl Fn(Option<String>) + 'static,
    ) -> bool {
        let row = self
            .inner
            .rows
            .borrow()
            .iter()
            .find(|row| {
                row.entry
                    .borrow()
                    .as_ref()
                    .is_some_and(|entry| entry.path == tree_path)
            })
            .cloned();
        let Some(row) = row else { return false };
        if !row.expander.is_mapped() {
            return false;
        }
        row.named.replace(Some(Box::new(named)));
        row.field.set_text(&row.name.text());
        row.name.set_visible(false);
        row.field.set_visible(true);
        row.field.grab_focus();
        row.field
            .select_region(0, i32::try_from(selected).unwrap_or(-1));
        true
    }

    /// Calls `said` whenever git has said again how one of the folders'
    /// repositories stands (`git_summary` may have changed).
    pub fn connect_git_said(&self, said: impl Fn() + 'static) {
        self.inner.git_said.replace(Some(Box::new(said)));
    }

    /// Asks git again how each folder's repository stands: something
    /// outside drift may have changed it.
    pub fn refresh_git(&self) {
        let workspaces: Vec<u64> = self
            .inner
            .folders
            .borrow()
            .iter()
            .map(|folder| folder.workspace)
            .collect();
        for workspace in workspaces {
            self.ask_status_of(workspace);
        }
    }

    /// Calls `changed` whenever git did something to one of the folders'
    /// repositories through the engine, which may have written files.
    pub fn connect_git_changed(&self, changed: impl Fn() + 'static) {
        self.inner.git_changed.replace(Some(Box::new(changed)));
    }

    /// Calls `changed` when one of the folders' repositories changed by
    /// something outside drift: a commit or a reset in a terminal.
    pub fn connect_repository_changed(&self, changed: impl Fn() + 'static) {
        self.inner
            .repository_changed
            .replace(Some(Box::new(changed)));
    }

    /// Watches the own files of the folders' repositories (their `HEAD`,
    /// index and refs; `git::watched_git_folders`), as the Mac's
    /// `watchRepository` does, so that what git is told outside drift
    /// shows in the changes panel and the tree a moment later, and not only
    /// when the window next comes to the front. What drift asks git does
    /// not write there (the engine runs it with `GIT_OPTIONAL_LOCKS=0`), so
    /// asking does not set it off.
    fn watch_repositories(&self) {
        let mut repositories: Vec<PathBuf> = self
            .inner
            .folders
            .borrow()
            .iter()
            .filter_map(|folder| folder.repository.clone())
            .collect();
        repositories.sort();
        repositories.dedup();
        let mut wanted: Vec<PathBuf> = Vec::new();
        for repository in &repositories {
            let own = drift_shell::git::repository_folders(repository);
            for folder in drift_shell::git::watched_git_folders(&own) {
                if !wanted.contains(&folder) {
                    wanted.push(folder);
                }
            }
        }
        let same = {
            let watched = self.inner.git_monitors.borrow();
            watched.len() == wanted.len()
                && watched
                    .iter()
                    .zip(&wanted)
                    .all(|((path, _), want)| path == want)
        };
        if same {
            return;
        }
        for (_, monitor) in self.inner.git_monitors.borrow_mut().drain(..) {
            monitor.cancel();
        }
        let mut monitors = Vec::new();
        for folder in wanted {
            let Ok(monitor) = gio::File::for_path(&folder)
                .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
            else {
                continue;
            };
            let weak = Rc::downgrade(&self.inner);
            monitor.connect_changed(move |_, _, _, _| {
                let Some(inner) = weak.upgrade() else { return };
                Self { inner }.repository_touched();
            });
            monitors.push((folder, monitor));
        }
        self.inner.git_monitors.replace(monitors);
    }

    /// Something in a repository's own files changed: half a second after
    /// a burst of changes is over (the Mac's watcher's latency), the
    /// window is told.
    fn repository_touched(&self) {
        if self.inner.git_waiting.replace(true) {
            return;
        }
        let weak = Rc::downgrade(&self.inner);
        glib::timeout_add_local_once(Duration::from_millis(500), move || {
            let Some(inner) = weak.upgrade() else { return };
            inner.git_waiting.set(false);
            if !crate::git::enabled() {
                return;
            }
            if let Some(changed) = inner.repository_changed.borrow().as_ref() {
                changed();
            }
        });
    }

    /// git's word for the status line on the checkout `path` is in (the
    /// folder holding it, or the first folder for a file in none), as
    /// "main, 2 ahead, 3 changed". None outside a repository.
    pub fn git_summary(&self, path: Option<&Path>) -> Option<String> {
        let folders = self.inner.folders.borrow();
        let holding = path.and_then(|path| {
            folders
                .iter()
                .filter(|folder| path.starts_with(&folder.root))
                .max_by_key(|folder| folder.root.as_os_str().len())
        });
        holding.or_else(|| folders.first())?.summary.clone()
    }

    /// Where the checkout `path` is in stands, as `git_summary` finds it,
    /// and the top folder of its repository: for the window's header.
    pub fn git_head(&self, path: Option<&Path>) -> Option<(drift_shell::git::Head, PathBuf)> {
        let folders = self.inner.folders.borrow();
        let holding = path.and_then(|path| {
            folders
                .iter()
                .filter(|folder| path.starts_with(&folder.root))
                .max_by_key(|folder| folder.root.as_os_str().len())
        });
        let folder = holding.or_else(|| folders.first())?;
        Some((folder.head.clone()?, folder.repository.clone()?))
    }

    /// Lets go of every folder: the engine's workspaces and the watching.
    pub fn close(&self) {
        for (_, monitor) in self.inner.monitors.borrow_mut().drain() {
            monitor.cancel();
        }
        for (_, monitor) in self.inner.git_monitors.borrow_mut().drain(..) {
            monitor.cancel();
        }
        let folders: Vec<u64> = self
            .inner
            .folders
            .borrow_mut()
            .drain(..)
            .map(|folder| folder.workspace)
            .collect();
        for workspace in folders {
            let _ = self
                .inner
                .engine
                .run("workspace.close", json!({ "workspace": workspace }));
        }
    }

    // MARK: Several folders

    /// Adds the folder at `path` below the others, its top row open and
    /// the rest of the tree as it was. Its place.
    ///
    /// # Errors
    /// The engine's message, when the folder cannot be opened.
    pub fn add(&self, path: &Path) -> Result<usize, String> {
        let folder = open_folder(&self.inner.engine, path)?;
        let mut open = self.open_by_folder();
        open.push(vec![String::new()]);
        self.adopt(folder);
        self.rebuild(&window_folders::open_in_tree(&open));
        Ok(open.len() - 1)
    }

    /// Takes the folder at `index` out of the tree, and lets go of it in
    /// the engine. The last one stays: a window's last folder goes with
    /// the whole tree (`close`).
    pub fn remove(&self, index: usize) {
        if index >= self.inner.folders.borrow().len() || self.inner.folders.borrow().len() < 2 {
            return;
        }
        let mut open = self.open_by_folder();
        open.remove(index);
        let gone = self.inner.folders.borrow_mut().remove(index);
        let _ = self
            .inner
            .engine
            .run("workspace.close", json!({ "workspace": gone.workspace }));
        if open.len() == 1 {
            // A tree of one has no top row, and is open.
            open[0].retain(|path| !path.is_empty());
        }
        self.rebuild(&window_folders::open_in_tree(&open));
    }

    /// Puts the folder at place `from` at place `to`. What is open in
    /// each stays open.
    pub fn move_folder(&self, from: usize, to: usize) {
        let count = self.inner.folders.borrow().len();
        if from >= count || from == to {
            return;
        }
        let places = window_folders::moving(&(0..count).collect::<Vec<_>>(), from, to);
        let open = self.open_by_folder();
        let open: Vec<Vec<String>> = places.iter().map(|place| open[*place].clone()).collect();
        {
            let mut folders = self.inner.folders.borrow_mut();
            let mut taken: Vec<Option<Folder>> = folders.drain(..).map(Some).collect();
            for place in &places {
                if let Some(folder) = taken[*place].take() {
                    folders.push(folder);
                }
            }
        }
        self.rebuild(&window_folders::open_in_tree(&open));
    }

    /// Takes in a folder opened in the engine, and listens to git for it.
    fn adopt(&self, (workspace, root, name): (u64, PathBuf, String)) {
        self.inner.folders.borrow_mut().push(Folder {
            workspace,
            root,
            name,
            marks: Marks::default(),
            summary: None,
            head: None,
            repository: None,
        });
        let weak = Rc::downgrade(&self.inner);
        git::listen(workspace, move || {
            let Some(inner) = weak.upgrade() else {
                return false;
            };
            let sidebar = Self { inner };
            let mine = sidebar
                .inner
                .folders
                .borrow()
                .iter()
                .any(|folder| folder.workspace == workspace);
            if mine {
                sidebar.ask_status_of(workspace);
                if let Some(changed) = sidebar.inner.git_changed.borrow().as_ref() {
                    changed();
                }
            }
            mine
        });
        self.ask_status_of(workspace);
    }

    /// Whether the tree has top rows: whether it is of several folders.
    fn several(&self) -> bool {
        self.inner.folders.borrow().len() > 1
    }

    // MARK: Paths

    /// Which folder the row at `tree_path` is of, and its path from that
    /// folder. The empty path is the only folder's own in a tree of one,
    /// and no row's in a tree of several.
    pub fn spot(&self, tree_path: &str) -> Option<(usize, String)> {
        if !self.several() {
            return (!self.inner.folders.borrow().is_empty()).then(|| (0, tree_path.to_owned()));
        }
        window_folders::split(tree_path)
            .filter(|(folder, _)| *folder < self.inner.folders.borrow().len())
    }

    /// The tree's path of `relative`, a path from the folder at `folder`.
    pub fn tree_path(&self, folder: usize, relative: &str) -> String {
        if self.several() {
            window_folders::tree_path(folder, relative)
        } else {
            relative.to_owned()
        }
    }

    /// The whole path of the row at `tree_path`.
    pub fn whole(&self, tree_path: &str) -> Option<PathBuf> {
        let (folder, relative) = self.spot(tree_path)?;
        let root = self.inner.folders.borrow().get(folder)?.root.clone();
        Some(if relative.is_empty() {
            root
        } else {
            root.join(relative)
        })
    }

    /// The tree's path of what is at `whole`, if it is in one of the
    /// tree's folders.
    pub fn tree_path_of(&self, whole: &Path) -> Option<String> {
        let found = self
            .inner
            .folders
            .borrow()
            .iter()
            .enumerate()
            .find_map(|(index, folder)| {
                let rest = whole.strip_prefix(&folder.root).ok()?;
                Some((index, rest.to_string_lossy().into_owned()))
            });
        let (folder, relative) = found?;
        Some(self.tree_path(folder, &relative))
    }

    /// Whether the row at `tree_path` is a folder's top row.
    pub fn is_top_row(&self, tree_path: &str) -> bool {
        self.several() && !tree_path.is_empty() && !tree_path.contains('/')
    }

    // MARK: Selection

    /// The entries of the rows selected, in the tree's order.
    pub fn selected(&self) -> Vec<Entry> {
        let Some(selection) = self.inner.selection.borrow().clone() else {
            return Vec::new();
        };
        let set = selection.selection();
        let mut entries = Vec::new();
        for index in 0..set.size() {
            let position = set.nth(index as u32);
            if let Some(entry) = self.entry_at(position) {
                entries.push(entry);
            }
        }
        entries
    }

    /// The folder something new goes in, by its path in the tree: the
    /// selected row's own folder if it is one, the folder a file's row is
    /// in, and the top (the empty path) with nothing selected.
    pub fn folder_for_new(&self) -> String {
        match self.selected().first() {
            Some(entry) if entry.kind == Kind::Folder => entry.path.clone(),
            Some(entry) => drift_shell::tree_files::folder_of(&entry.path).to_owned(),
            None => String::new(),
        }
    }

    fn entry_at(&self, position: u32) -> Option<Entry> {
        let model = self.inner.model.borrow().clone()?;
        let row = model.item(position).and_downcast::<gtk::TreeListRow>()?;
        row.item().as_ref().and_then(entry_of)
    }

    /// Where the row at `tree_path` is in the list as it is drawn now.
    fn position_of(&self, tree_path: &str) -> Option<u32> {
        let model = self.inner.model.borrow().clone()?;
        (0..model.n_items()).find(|position| {
            self.entry_at(*position)
                .is_some_and(|entry| entry.path == tree_path)
        })
    }

    /// Opens the folders down to the row at `tree_path`, selects it alone
    /// and scrolls it into sight. Whether it is there.
    pub fn reveal(&self, tree_path: &str) -> bool {
        let steps: Vec<&str> = tree_path.split('/').collect();
        for depth in 1..steps.len() {
            let above = steps[..depth].join("/");
            if let Some(position) = self.position_of(&above)
                && let Some(row) = self
                    .inner
                    .model
                    .borrow()
                    .as_ref()
                    .and_then(|model| model.item(position))
                    .and_downcast::<gtk::TreeListRow>()
            {
                row.set_expanded(true);
            }
        }
        let Some(position) = self.position_of(tree_path) else {
            return false;
        };
        self.select(&[tree_path.to_owned()]);
        self.inner.list.scroll_to(
            position,
            gtk::ListScrollFlags::SELECT | gtk::ListScrollFlags::FOCUS,
            None,
        );
        true
    }

    /// Selects the rows at `tree_paths` that are in sight, and only them.
    pub fn select(&self, tree_paths: &[String]) {
        let Some(selection) = self.inner.selection.borrow().clone() else {
            return;
        };
        selection.unselect_all();
        for path in tree_paths {
            if let Some(position) = self.position_of(path) {
                selection.select_item(position, false);
            }
        }
    }

    /// Selects the row of the file at `whole` if it is in sight, without
    /// opening any folder for it: the tree follows the tab in front.
    pub fn follow(&self, whole: &Path) {
        let Some(path) = self.tree_path_of(whole) else {
            return;
        };
        let selected = self.selected();
        if selected.len() == 1 && selected[0].path == path {
            return;
        }
        if self.position_of(&path).is_some() {
            self.select(&[path]);
        }
    }

    // MARK: What is open

    /// The paths in the tree of the folders open in it, in its order.
    pub fn open_paths(&self) -> Vec<String> {
        let Some(model) = self.inner.model.borrow().clone() else {
            return Vec::new();
        };
        (0..model.n_items())
            .filter_map(|position| {
                let row = model.item(position).and_downcast::<gtk::TreeListRow>()?;
                if !row.is_expanded() {
                    return None;
                }
                row.item()
                    .as_ref()
                    .and_then(entry_of)
                    .map(|entry| entry.path)
            })
            .collect()
    }

    /// What is open in each folder, by paths from it; a folder's empty
    /// path for its top row open (always, in a tree of one).
    pub fn open_by_folder(&self) -> Vec<Vec<String>> {
        window_folders::open_by_folder(&self.open_paths(), self.inner.folders.borrow().len())
    }

    /// Opens the folders at these paths in the tree (paths from each
    /// folder, as `open_by_folder` gives them), and closes the others.
    pub fn set_open_by_folder(&self, open: &[Vec<String>]) {
        let mut open = open.to_vec();
        open.resize(self.inner.folders.borrow().len(), Vec::new());
        if open.len() == 1 {
            open[0].retain(|path| !path.is_empty());
        }
        self.rebuild(&window_folders::open_in_tree(&open));
    }

    /// Opens the rows at `tree_paths`, in order, each read as it opens.
    fn expand(&self, tree_paths: &[String]) {
        let wanted: HashSet<&str> = tree_paths.iter().map(String::as_str).collect();
        let Some(model) = self.inner.model.borrow().clone() else {
            return;
        };
        let mut position = 0;
        // Each row opened puts its rows after it, which are looked at in
        // turn.
        while position < model.n_items() {
            if let Some(row) = model.item(position).and_downcast::<gtk::TreeListRow>()
                && let Some(entry) = row.item().as_ref().and_then(entry_of)
                && entry.kind == Kind::Folder
                && wanted.contains(entry.path.as_str())
            {
                row.set_expanded(true);
            }
            position += 1;
        }
    }

    // MARK: Building

    fn set_up_list(&self) {
        let factory = gtk::SignalListItemFactory::new();
        let weak = Rc::downgrade(&self.inner);
        factory.connect_setup(move |_, item| {
            let Some(inner) = weak.upgrade() else { return };
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let row = Rc::new(Row::new());
            item.set_child(Some(&row.expander));
            Self {
                inner: Rc::clone(&inner),
            }
            .listen_to_row(&row);
            inner.rows.borrow_mut().push(row);
        });
        let weak = Rc::downgrade(&self.inner);
        factory.connect_bind(move |_, item| {
            let Some(inner) = weak.upgrade() else { return };
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let Some(row) = inner.row_of(item) else {
                return;
            };
            let Some(list_row) = item.item().and_downcast::<gtk::TreeListRow>() else {
                return;
            };
            row.expander.set_list_row(Some(&list_row));
            row.entry
                .replace(list_row.item().as_ref().and_then(entry_of));
            let sidebar = Self {
                inner: Rc::clone(&inner),
            };
            let weak_row: Weak<Row> = Rc::downgrade(&row);
            let handler = list_row.connect_expanded_notify(move |_| {
                if let Some(row) = weak_row.upgrade() {
                    sidebar.draw(&row);
                }
            });
            if let Some((old, id)) = row.expanded.replace(Some((list_row, handler))) {
                old.disconnect(id);
            }
            Self { inner }.draw(&row);
        });
        let weak = Rc::downgrade(&self.inner);
        factory.connect_unbind(move |_, item| {
            let Some(inner) = weak.upgrade() else { return };
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let Some(row) = inner.row_of(item) else {
                return;
            };
            if let Some((old, id)) = row.expanded.take() {
                old.disconnect(id);
            }
            row.expander.set_list_row(None);
            row.entry.replace(None);
        });
        self.inner.list.set_factory(Some(&factory));

        // Return, or a double click: a file opens, a folder opens or
        // closes. A single click does the same (`listen_to_row`), and the
        // activation of its own double click is not taken twice.
        let weak = Rc::downgrade(&self.inner);
        self.inner.list.connect_activate(move |_, position| {
            let Some(inner) = weak.upgrade() else { return };
            let just_clicked = inner
                .clicked
                .get()
                .is_some_and(|at| at.elapsed() < Duration::from_millis(500));
            if just_clicked {
                return;
            }
            let Some(list_row) = inner
                .model
                .borrow()
                .as_ref()
                .and_then(|model| model.item(position))
                .and_downcast::<gtk::TreeListRow>()
            else {
                return;
            };
            Self { inner }.take(&list_row);
        });

        // A right click below the rows: a new file or folder at the top.
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_SECONDARY);
        let weak = Rc::downgrade(&self.inner);
        click.connect_pressed(move |gesture, _, x, y| {
            let Some(inner) = weak.upgrade() else { return };
            let sidebar = Self { inner };
            if let Some(selection) = sidebar.inner.selection.borrow().as_ref() {
                selection.unselect_all();
            }
            let at = gesture.widget().and_then(|widget| {
                widget.compute_point(
                    &sidebar.inner.widget,
                    &graphene::Point::new(x as f32, y as f32),
                )
            });
            sidebar.pop_menu(None, at);
        });
        self.inner.list.add_controller(click);

        // A file let go of below the rows goes in at the top.
        let drop = gtk::DropTarget::new(
            gdk::FileList::static_type(),
            gdk::DragAction::COPY | gdk::DragAction::MOVE,
        );
        drop.connect_enter(|_, _, _| gdk::DragAction::COPY);
        drop.connect_motion(|_, _, _| gdk::DragAction::COPY);
        let weak = Rc::downgrade(&self.inner);
        drop.connect_drop(move |_, value, _, _| {
            let Some(inner) = weak.upgrade() else {
                return false;
            };
            value
                .get::<gdk::FileList>()
                .is_ok_and(|files| Self { inner }.take_drop(&files, String::new()))
        });
        self.inner.list.add_controller(drop);

        // F2 renames the selected row, in the row (docs/keys.md, In the
        // tree).
        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(&self.inner);
        keys.connect_key_pressed(move |_, key, _, state| {
            if key != gdk::Key::F2 || !state.is_empty() {
                return glib::Propagation::Proceed;
            }
            let Some(inner) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let _ = inner.list.activate_action("win.tree.rename", None);
            glib::Propagation::Stop
        });
        self.inner.list.add_controller(keys);
    }

    /// The clicks a row takes: the first button opens a file or opens
    /// and closes a folder; the second offers what can be done there.
    /// A top row is dragged to put its folder in another place.
    fn listen_to_row(&self, row: &Rc<Row>) {
        self.listen_to_field(row);
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_PRIMARY);
        let weak = Rc::downgrade(&self.inner);
        let weak_row = Rc::downgrade(row);
        click.connect_released(move |gesture, presses, _, _| {
            let (Some(inner), Some(row)) = (weak.upgrade(), weak_row.upgrade()) else {
                return;
            };
            let held = gesture.current_event_state();
            if presses != 1
                || held.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK)
            {
                return;
            }
            inner.clicked.set(Some(Instant::now()));
            let list_row = row.expanded.borrow().as_ref().map(|(row, _)| row.clone());
            if let Some(list_row) = list_row {
                Self { inner }.take(&list_row);
            }
        });
        row.expander.add_controller(click);

        let menu = gtk::GestureClick::new();
        menu.set_button(gdk::BUTTON_SECONDARY);
        let weak = Rc::downgrade(&self.inner);
        let weak_row = Rc::downgrade(row);
        menu.connect_pressed(move |gesture, _, x, y| {
            let (Some(inner), Some(row)) = (weak.upgrade(), weak_row.upgrade()) else {
                return;
            };
            gesture.set_state(gtk::EventSequenceState::Claimed);
            let Some(entry) = row.entry.borrow().clone() else {
                return;
            };
            let sidebar = Self { inner };
            // On one of several selected rows they stay selected, and what
            // is offered is for all of them.
            let selected = sidebar.selected();
            if !selected.iter().any(|each| each.path == entry.path) {
                sidebar.select(std::slice::from_ref(&entry.path));
            }
            let at = row.expander.compute_point(
                &sidebar.inner.widget,
                &graphene::Point::new(x as f32, y as f32),
            );
            sidebar.pop_menu(Some(&entry), at);
        });
        row.expander.add_controller(menu);

        // A top row drags to another top row's place. Any other row
        // carries its file (with the others selected, if it is one of
        // them): moved onto a folder of the tree, copied anywhere else, so
        // that a file never leaves its folder by being dropped on
        // something.
        let drag = gtk::DragSource::new();
        drag.set_actions(gdk::DragAction::COPY);
        let weak = Rc::downgrade(&self.inner);
        let weak_row = Rc::downgrade(row);
        drag.connect_prepare(move |source, _, _| {
            let (Some(inner), Some(row)) = (weak.upgrade(), weak_row.upgrade()) else {
                return None;
            };
            let entry = row.entry.borrow().clone()?;
            if WidgetExt::is_visible(&row.field) {
                return None;
            }
            let sidebar = Self { inner };
            if sidebar.is_top_row(&entry.path) {
                source.set_actions(gdk::DragAction::MOVE);
                return Some(gdk::ContentProvider::for_value(
                    &format!("{DRAGGED}{}", entry.path).to_value(),
                ));
            }
            source.set_actions(gdk::DragAction::COPY);
            let files: Vec<gio::File> = sidebar
                .dragged(&entry.path)
                .iter()
                .filter_map(|path| sidebar.whole(path))
                .map(gio::File::for_path)
                .collect();
            if files.is_empty() {
                return None;
            }
            Some(gdk::ContentProvider::for_value(
                &gdk::FileList::from_array(&files).to_value(),
            ))
        });
        row.expander.add_controller(drag);
        let drop = gtk::DropTarget::new(
            glib::Type::INVALID,
            gdk::DragAction::COPY | gdk::DragAction::MOVE,
        );
        // Files first: a list of files can be read as text too.
        drop.set_types(&[gdk::FileList::static_type(), glib::Type::STRING]);
        let weak_row = Rc::downgrade(row);
        drop.connect_enter(move |_, _, _| {
            if let Some(row) = weak_row.upgrade() {
                row.expander.add_css_class("drift-drop-target");
            }
            gdk::DragAction::COPY
        });
        let weak_row = Rc::downgrade(row);
        drop.connect_leave(move |_| {
            if let Some(row) = weak_row.upgrade() {
                row.expander.remove_css_class("drift-drop-target");
            }
        });
        let weak = Rc::downgrade(&self.inner);
        let weak_row = Rc::downgrade(row);
        drop.connect_drop(move |_, value, _, _| {
            let (Some(inner), Some(row)) = (weak.upgrade(), weak_row.upgrade()) else {
                return false;
            };
            row.expander.remove_css_class("drift-drop-target");
            if let Ok(files) = value.get::<gdk::FileList>() {
                let Some(entry) = row.entry.borrow().clone() else {
                    return false;
                };
                // The folder under the pointer, or the file's folder.
                let folder = match entry.kind {
                    Kind::Folder => entry.path.clone(),
                    Kind::File => tree_files::folder_of(&entry.path).to_owned(),
                };
                return Self { inner }.take_drop(&files, folder);
            }
            let Some(from) = value
                .get::<String>()
                .ok()
                .and_then(|text| text.strip_prefix(DRAGGED).map(str::to_owned))
                .and_then(|path| window_folders::split(&path))
                .map(|(folder, _)| folder)
            else {
                return false;
            };
            let Some(entry) = row.entry.borrow().clone() else {
                return false;
            };
            let Some((to, _)) = window_folders::split(&entry.path) else {
                return false;
            };
            let sidebar = Self { inner };
            if let Some(reorder) = sidebar.inner.reorder.borrow().as_ref() {
                reorder(from, to);
            }
            true
        });
        row.expander.add_controller(drop);
    }

    /// The rows a drag that starts on the row at `tree_path` carries: the
    /// row, or if it is one of several selected, all of those, less what
    /// is in a folder that is carried too.
    fn dragged(&self, tree_path: &str) -> Vec<String> {
        let selected: Vec<String> = self
            .selected()
            .into_iter()
            .map(|entry| entry.path)
            .collect();
        if selected.len() > 1 && selected.iter().any(|path| path == tree_path) {
            return tree_files::outermost(&selected)
                .into_iter()
                .filter(|path| !self.is_top_row(path))
                .collect();
        }
        vec![tree_path.to_owned()]
    }

    /// Hands `files`, dropped in the folder at `folder` (a tree path), to
    /// whoever takes drops. Whether there was something to take.
    fn take_drop(&self, files: &gdk::FileList, folder: String) -> bool {
        let paths: Vec<PathBuf> = files.files().iter().filter_map(gio::File::path).collect();
        if paths.is_empty() {
            return false;
        }
        let Some(dropped) = self.inner.dropped.borrow_mut().take() else {
            return false;
        };
        dropped(paths, folder);
        self.inner.dropped.replace(Some(dropped));
        true
    }

    /// The field a row's name is typed in: Return or the keyboard going
    /// elsewhere gives the name, Escape lets it go.
    fn listen_to_field(&self, row: &Rc<Row>) {
        let weak_row = Rc::downgrade(row);
        row.field.connect_activate(move |_| {
            if let Some(row) = weak_row.upgrade() {
                row.finish_naming(true);
            }
        });
        let keys = gtk::EventControllerKey::new();
        let weak_row = Rc::downgrade(row);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key != gdk::Key::Escape {
                return glib::Propagation::Proceed;
            }
            if let Some(row) = weak_row.upgrade() {
                row.finish_naming(false);
            }
            glib::Propagation::Stop
        });
        row.field.add_controller(keys);
        let focus = gtk::EventControllerFocus::new();
        let weak_row = Rc::downgrade(row);
        focus.connect_leave(move |_| {
            let weak_row = weak_row.clone();
            // Once the click that took the keyboard is over.
            glib::idle_add_local_once(move || {
                if let Some(row) = weak_row.upgrade() {
                    row.finish_naming(true);
                }
            });
        });
        row.field.add_controller(focus);
    }

    /// What a row does when it is taken: a file opens; a folder opens or
    /// closes.
    fn take(&self, list_row: &gtk::TreeListRow) {
        let Some(entry) = list_row.item().as_ref().and_then(entry_of) else {
            return;
        };
        match entry.kind {
            Kind::Folder => list_row.set_expanded(!list_row.is_expanded()),
            Kind::File => {
                if let Some(path) = self.whole(&entry.path)
                    && let Some(open) = self.inner.open.borrow().as_ref()
                {
                    open(&path);
                }
            }
        }
    }

    /// Shows what can be done at a row (`entry`), or below the rows, at
    /// `at` in the sidebar: a new file or folder there and what can be
    /// done to the row; on a folder's top row, Remove Folder from Window
    /// in place of renaming, copying and throwing it away. With several
    /// selected there is no Rename, which is for one.
    pub fn keyboard_menu(&self) {
        self.pop_menu(self.selected().first(), None);
    }

    fn pop_menu(&self, entry: Option<&Entry>, at: Option<graphene::Point>) {
        let menu = gio::Menu::new();
        if let Some(entry) = entry {
            let actions = gio::Menu::new();
            let n = self.selected().len();
            let catalog = drift_shell::commands::catalog();
            for id in drift_shell::commands::context_ids("tree") {
                if id == "tree.open_side" && (n != 1 || entry.kind != Kind::File) {
                    continue;
                }
                if let Some(c) = catalog.iter().find(|c| c.id == id) {
                    let label = if n > 1 {
                        format!("{} ({n})", c.title)
                    } else {
                        c.title.clone()
                    };
                    actions.append(Some(&label), Some(&crate::keys::detailed_action(id)));
                }
            }
            menu.append_section(None, &actions);
        }
        let new = gio::Menu::new();
        new.append(Some("New File"), Some("win.tree.new-file"));
        new.append(Some("New Folder"), Some("win.tree.new-folder"));
        menu.append_section(None, &new);
        let several = self.selected().len() > 1;
        match entry {
            Some(entry) if !several && self.is_top_row(&entry.path) => {
                let top = gio::Menu::new();
                top.append(Some("Reveal in File Manager"), Some("win.tree.reveal"));
                top.append(
                    Some("Remove Folder from Window"),
                    Some("win.file.remove-folder"),
                );
                menu.append_section(None, &top);
            }
            Some(_) => {
                let change = gio::Menu::new();
                if !several {
                    change.append(Some("Rename..."), Some("win.tree.rename"));
                }
                change.append(Some("Duplicate"), Some("win.tree.duplicate"));
                change.append(Some("Move to Trash"), Some("win.tree.trash"));
                menu.append_section(None, &change);
                let show = gio::Menu::new();
                show.append(Some("Reveal in File Manager"), Some("win.tree.reveal"));
                menu.append_section(None, &show);
            }
            None => {}
        }
        let popover = &self.inner.menu;
        popover.set_menu_model(Some(&menu));
        let (x, y) = at.map_or((0, 0), |point| (point.x() as i32, point.y() as i32));
        popover.set_pointing_to(Some(&gdk::Rectangle::new(x, y, 1, 1)));
        popover.popup();
    }

    /// Makes the tree again for the folders, with the rows at
    /// `open_paths` open: what a change of folders does.
    fn rebuild(&self, open_paths: &[String]) {
        for (_, monitor) in self.inner.monitors.borrow_mut().drain() {
            monitor.cancel();
        }
        self.inner.stores.borrow_mut().clear();
        let root_store = self.store("");
        let weak = Rc::downgrade(&self.inner);
        let model = gtk::TreeListModel::new(root_store, false, false, move |item| {
            let inner = weak.upgrade()?;
            let entry = entry_of(item)?;
            (entry.kind == Kind::Folder)
                .then(|| Self { inner }.store(&entry.path).upcast::<gio::ListModel>())
        });
        // A folder opened or closed in the tree is kept with the session.
        model.connect_items_changed(|_, _, _, _| crate::session::book());
        let selection = gtk::MultiSelection::new(Some(model.clone()));
        self.inner.list.set_model(Some(&selection));
        self.inner.model.replace(Some(model));
        self.inner.selection.replace(Some(selection));
        self.expand(open_paths);
    }

    /// A row as its entry, the marks and whether it is open say.
    fn draw(&self, row: &Row) {
        let entry = row.entry.borrow();
        let Some(entry) = entry.as_ref() else { return };
        let open = row
            .expanded
            .borrow()
            .as_ref()
            .is_some_and(|(list_row, _)| list_row.is_expanded());
        let top = self.is_top_row(&entry.path);
        if top {
            let labels = window_folders::labels(&self.roots());
            let label = window_folders::split(&entry.path)
                .and_then(|(folder, _)| labels.get(folder).cloned());
            match label.and_then(|label| label.parent.map(|parent| (label.name, parent))) {
                Some((name, parent)) => row.name.set_markup(&format!(
                    "<b>{}</b>  <span alpha=\"55%\">{}</span>",
                    glib::markup_escape_text(&name),
                    glib::markup_escape_text(&parent)
                )),
                None => row
                    .name
                    .set_markup(&format!("<b>{}</b>", glib::markup_escape_text(&entry.name))),
            }
        } else {
            row.name.set_text(&entry.name);
        }
        row.picture
            .set_paintable(self.picture(entry, open).as_ref());
        let folder = entry.kind == Kind::Folder;
        row.expander.set_hide_expander(!folder);
        row.name.set_opacity(if entry.ignored { 0.4 } else { 1.0 });
        row.picture
            .set_opacity(if entry.ignored { 0.4 } else { 1.0 });
        for class in ["added", "modified", "deleted"] {
            row.mark.remove_css_class(&format!("drift-mark-{class}"));
        }
        match self.mark(&entry.path, folder) {
            Some(mark) => {
                row.mark.add_css_class(match mark {
                    tree::Mark::Added => "drift-mark-added",
                    tree::Mark::Modified => "drift-mark-modified",
                    tree::Mark::Deleted => "drift-mark-deleted",
                });
                row.mark.set_visible(true);
            }
            None => row.mark.set_visible(false),
        }
    }

    /// The mark of the row at `tree_path`: a top row's is its folder's
    /// as a whole.
    fn mark(&self, tree_path: &str, folder: bool) -> Option<tree::Mark> {
        let (index, relative) = self.spot(tree_path)?;
        let folders = self.inner.folders.borrow();
        let marks = &folders.get(index)?.marks;
        if relative.is_empty() {
            marks.whole()
        } else {
            marks.mark(&relative, folder)
        }
    }

    fn roots(&self) -> Vec<PathBuf> {
        self.inner
            .folders
            .borrow()
            .iter()
            .map(|folder| folder.root.clone())
            .collect()
    }

    fn draw_all(&self) {
        let rows = self.inner.rows.borrow().clone();
        for row in rows {
            self.draw(&row);
        }
    }

    /// The picture for `entry`, drawn from its SVG at twice its size so it
    /// is sharp on a screen of two pixels a point.
    fn picture(&self, entry: &Entry, open: bool) -> Option<gdk::Texture> {
        let icons = self.inner.icons.as_ref()?;
        let name = icons.picture(&icons.icon(entry, open), self.inner.light);
        if let Some(known) = self.inner.pictures.borrow().get(&name) {
            return known.clone();
        }
        let path = FileIcons::path(&self.inner.icon_folder, &name);
        let texture = gdk_pixbuf::Pixbuf::from_file_at_size(&path, ICON * 2, ICON * 2)
            .ok()
            .map(|pixbuf| {
                #[allow(deprecated)]
                gdk::Texture::for_pixbuf(&pixbuf)
            });
        self.inner
            .pictures
            .borrow_mut()
            .insert(name, texture.clone());
        texture
    }

    /// The rows of the folder at `folder` (a path in the tree), read the
    /// first time it is asked for, and watched from then on.
    fn store(&self, folder: &str) -> gio::ListStore {
        if let Some(store) = self.inner.stores.borrow().get(folder) {
            return store.clone();
        }
        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        self.inner
            .stores
            .borrow_mut()
            .insert(folder.to_owned(), store.clone());
        self.read(folder);
        self.watch(folder);
        store
    }

    /// What is in the folder at `folder`, a path in the tree, with paths
    /// in the tree: a tree of several's top rows for the empty path.
    fn entries(&self, folder: &str) -> Vec<Entry> {
        if self.several() && folder.is_empty() {
            let labels = window_folders::labels(&self.roots());
            return labels
                .into_iter()
                .enumerate()
                .map(|(index, label)| Entry {
                    name: label.name,
                    path: index.to_string(),
                    kind: Kind::Folder,
                    ignored: false,
                    language: None,
                })
                .collect();
        }
        let Some((index, relative)) = self.spot(folder) else {
            return Vec::new();
        };
        let Some(workspace) = self
            .inner
            .folders
            .borrow()
            .get(index)
            .map(|folder| folder.workspace)
        else {
            return Vec::new();
        };
        let mut args = json!({ "workspace": workspace });
        if !relative.is_empty() {
            args["folder"] = json!(relative);
        }
        let entries = match self.inner.engine.run("workspace.children", args) {
            Ok(answer) => tree::entries(&answer),
            Err(failure) => {
                log::problem("a folder could not be read", &failure.message);
                Vec::new()
            }
        };
        if !self.several() {
            return entries;
        }
        entries
            .into_iter()
            .map(|mut entry| {
                entry.path = window_folders::tree_path(index, &entry.path);
                entry
            })
            .collect()
    }

    /// Reads the folder at `folder` again into its rows, keeping the rows
    /// of entries still there (and so whether they are open).
    fn read(&self, folder: &str) {
        let Some(store) = self.inner.stores.borrow().get(folder).cloned() else {
            return;
        };
        let entries = self.entries(folder);
        let path_at = |index: u32| {
            store
                .item(index)
                .as_ref()
                .and_then(entry_of)
                .map(|entry| entry.path)
        };
        let mut index = 0u32;
        for entry in entries {
            // Rows before it that are gone go; a row that is still there
            // stays, and a new one comes in where it belongs.
            let later =
                (index..store.n_items()).find(|at| path_at(*at).as_deref() == Some(&entry.path));
            match later {
                Some(at) => {
                    if at > index {
                        store.splice(index, at - index, &[] as &[glib::Object]);
                    }
                    if let Some(item) = store.item(index).and_downcast::<glib::BoxedAnyObject>()
                        && *item.borrow::<Entry>() != entry
                    {
                        store.splice(index, 1, &[glib::BoxedAnyObject::new(entry)]);
                    }
                }
                None => store.insert(index, &glib::BoxedAnyObject::new(entry)),
            }
            index += 1;
        }
        if store.n_items() > index {
            store.splice(index, store.n_items() - index, &[] as &[glib::Object]);
        }
    }

    /// Reads a folder again when something in it changes on disk.
    fn watch(&self, folder: &str) {
        if self.several() && folder.is_empty() {
            return;
        }
        let Some(whole) = self.whole(folder) else {
            return;
        };
        let Ok(monitor) = gio::File::for_path(whole)
            .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        else {
            return;
        };
        let weak = Rc::downgrade(&self.inner);
        monitor.connect_changed(move |_, _, _, _| {
            // A file's text changing moves no row, but may change git's
            // marks; anything else may move rows too.
            let Some(inner) = weak.upgrade() else { return };
            Self { inner }.changed();
        });
        self.inner
            .monitors
            .borrow_mut()
            .insert(folder.to_owned(), monitor);
    }

    /// Something changed on disk: a moment later, once a burst of changes
    /// is over, the rows are read again and git is asked again.
    fn changed(&self) {
        if self.inner.refreshing.replace(true) {
            return;
        }
        let weak = Rc::downgrade(&self.inner);
        glib::timeout_add_local_once(Duration::from_millis(250), move || {
            let Some(inner) = weak.upgrade() else { return };
            Self { inner }.reload();
        });
    }

    /// Reads every folder read so far again now, and asks git again:
    /// after the tree's own commands, which should show at once.
    pub fn reload(&self) {
        self.inner.refreshing.set(false);
        let workspaces: Vec<u64> = self
            .inner
            .folders
            .borrow()
            .iter()
            .map(|folder| folder.workspace)
            .collect();
        for workspace in &workspaces {
            let _ = self
                .inner
                .engine
                .run("workspace.refresh", json!({ "workspace": workspace }));
        }
        // Every folder read so far is read again: only those are read,
        // and it is cheap next to keeping count of which changed.
        let selected: Vec<String> = self
            .selected()
            .into_iter()
            .map(|entry| entry.path)
            .collect();
        let mut folders: Vec<String> = self.inner.stores.borrow().keys().cloned().collect();
        folders.sort();
        for folder in folders {
            self.read(&folder);
        }
        self.select(&selected);
        for workspace in workspaces {
            self.ask_status_of(workspace);
        }
    }

    /// Asks git how the repository of the folder `workspace` stands, and
    /// marks its rows by it.
    fn ask_status_of(&self, workspace: u64) {
        let weak = Rc::downgrade(&self.inner);
        git::ask(
            &self.inner.engine,
            "git.status",
            json!({ "workspace": workspace }),
            move |answer| {
                let Some(inner) = weak.upgrade() else { return };
                let status = answer.unwrap_or(Value::Null);
                {
                    let mut folders = inner.folders.borrow_mut();
                    let Some(folder) = folders
                        .iter_mut()
                        .find(|folder| folder.workspace == workspace)
                    else {
                        return;
                    };
                    folder.marks = Marks::new(&status, &folder.root.to_string_lossy());
                    let changes = drift_shell::git::Changes::new(&status);
                    folder.summary = changes.status_summary();
                    folder.head = changes.repository.then_some(changes.head);
                    folder.repository = status
                        .get("root")
                        .and_then(Value::as_str)
                        .filter(|root| !root.is_empty())
                        .map(PathBuf::from);
                }
                Self {
                    inner: Rc::clone(&inner),
                }
                .watch_repositories();
                if let Some(said) = inner.git_said.borrow().as_ref() {
                    said();
                }
                Self { inner }.draw_all();
            },
        );
    }
}

/// Opens the folder at `path` in the engine: its number, its whole path
/// and its name.
fn open_folder(engine: &Shared, path: &Path) -> Result<(u64, PathBuf, String), String> {
    let opened = engine
        .run(
            "workspace.open",
            json!({ "path": path.to_string_lossy(), "lease": true }),
        )
        .map_err(|failure| failure.message)?;
    let workspace = opened.get("id").and_then(Value::as_u64).unwrap_or(0);
    let root = opened
        .get("root")
        .and_then(Value::as_str)
        .map_or_else(|| path.to_path_buf(), PathBuf::from);
    let name = opened
        .get("name")
        .and_then(Value::as_str)
        .map_or_else(|| root.display().to_string(), str::to_owned);
    Ok((workspace, root, name))
}

impl Row {
    fn new() -> Self {
        let picture = gtk::Image::new();
        picture.set_pixel_size(ICON);
        let name = gtk::Label::new(None);
        name.set_xalign(0.0);
        name.set_hexpand(true);
        name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        let mark = gtk::Label::new(Some("\u{25cf}"));
        mark.add_css_class("drift-mark");
        mark.set_visible(false);
        let field = gtk::Entry::new();
        field.set_hexpand(true);
        field.set_visible(false);
        field.add_css_class("drift-tree-field");
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        content.append(&picture);
        content.append(&name);
        content.append(&field);
        content.append(&mark);
        let expander = gtk::TreeExpander::new();
        expander.set_child(Some(&content));
        expander.set_indent_for_icon(true);
        Self {
            expander,
            picture,
            name,
            field,
            named: RefCell::new(None),
            mark,
            entry: RefCell::new(None),
            expanded: RefCell::new(None),
        }
    }
}

impl Row {
    /// The name typed in the row's field is done with: given (`give`), or
    /// let go of. The field goes, and the name shows again.
    fn finish_naming(&self, give: bool) {
        let Some(named) = self.named.take() else {
            return;
        };
        let typed = self.field.text().to_string();
        self.field.set_visible(false);
        self.name.set_visible(true);
        named(give.then_some(typed));
    }
}

impl Inner {
    /// The widgets of the row the list put in `item`.
    fn row_of(&self, item: &gtk::ListItem) -> Option<Rc<Row>> {
        let child = item.child()?;
        self.rows
            .borrow()
            .iter()
            .find(|row| row.expander.upcast_ref::<gtk::Widget>() == &child)
            .cloned()
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.menu.unparent();
    }
}

fn entry_of(item: &glib::Object) -> Option<Entry> {
    item.downcast_ref::<glib::BoxedAnyObject>()
        .and_then(|boxed| boxed.try_borrow::<Entry>().ok().map(|entry| entry.clone()))
}

fn is_light(color: Rgb) -> bool {
    let (r, g, b) = color.fractions();
    0.299 * r + 0.587 * g + 0.114 * b > 0.5
}

/// The tree's colors: its background a step off the editor's, and the
/// change marks in the theme's green, blue and red, as the Mac's.
pub fn style(theme: &ThemeColors) -> String {
    let hex = |color: Rgb| format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
    let background = hex(theme.background.mixed(theme.foreground, 0.04));
    let rule = hex(theme.foreground.mixed(theme.background, 0.85));
    let selected = hex(theme.background.mixed(theme.foreground, 0.14));
    let mark = |mark: tree::Mark| hex(theme.palette[mark.palette()]);
    format!(
        ".drift-sidebar, .drift-sidebar listview {{ background-color: {background}; }}
         .drift-side {{ background-color: {background}; border-right: 1px solid {rule}; }}
         {switcher}
         {search}
         .drift-tree row {{ padding: 2px 8px; border-radius: 5px; margin: 0 5px; }}
         .drift-tree row:hover {{ background-color: alpha({selected}, 0.5); }}
         .drift-tree row:selected {{ background-color: {selected}; }}
         .drift-tree label {{ font-family: monospace; font-size: 0.92em; }}
         .drift-tree .drift-drop-target {{ background-color: {selected}; border-radius: 5px; }}
         .drift-tree entry.drift-tree-field {{ min-height: 0; padding: 0 4px; font-family: monospace; font-size: 0.92em; }}
         .drift-mark {{ font-size: 0.6em; margin-right: 4px; }}
         .drift-mark-added {{ color: {}; }}
         .drift-mark-modified {{ color: {}; }}
         .drift-mark-deleted {{ color: {}; }}",
        mark(tree::Mark::Added),
        mark(tree::Mark::Modified),
        mark(tree::Mark::Deleted),
        switcher = crate::side::style(&rule),
        search = crate::search_panel::style(),
    )
}
