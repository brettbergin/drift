//! The folder tree down the left of a window opened on a folder.
//!
//! Its rows are the engine's (`workspace.children`), a folder's read when
//! it is first opened and again when something in it changes on disk;
//! each has its picture from `icons/` (`drift_shell::icons`) and, if git
//! says it has changed, a dot in the change's color
//! (`drift_shell::tree::Marks`), as on the Mac.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::Duration;

use adw::prelude::*;
use gtk::{gdk, gdk_pixbuf, gio, glib};
use serde_json::{Value, json};

use crate::engine::Shared;
use crate::{git, log};
use drift_shell::icons::FileIcons;
use drift_shell::theme::{Rgb, ThemeColors};
use drift_shell::tree::{self, Entry, Kind, Marks};

/// Called with a file's whole path when its row is clicked.
type OpenFile = Box<dyn Fn(&Path)>;

/// How big a row's picture is drawn, in points.
const ICON: i32 = 16;

/// A folder's tree. Cheap to clone.
#[derive(Clone)]
pub struct Sidebar {
    inner: Rc<Inner>,
}

struct Inner {
    engine: Shared,
    workspace: u64,
    root: PathBuf,
    name: String,
    icons: Option<FileIcons>,
    icon_folder: PathBuf,
    light: bool,
    pictures: RefCell<HashMap<String, Option<gdk::Texture>>>,
    /// Each folder read so far, by its path from the root ("" for the root).
    stores: RefCell<HashMap<String, gio::ListStore>>,
    monitors: RefCell<HashMap<String, gio::FileMonitor>>,
    marks: RefCell<Marks>,
    rows: RefCell<Vec<Rc<Row>>>,
    model: RefCell<Option<gtk::TreeListModel>>,
    /// Whether a look at what changed is waiting to run.
    refreshing: Cell<bool>,
    open: RefCell<Option<OpenFile>>,
    /// The widget the window shows.
    widget: gtk::ScrolledWindow,
    list: gtk::ListView,
}

/// The widgets of one row, which the list recycles from entry to entry.
struct Row {
    expander: gtk::TreeExpander,
    picture: gtk::Image,
    name: gtk::Label,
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
        let opened = engine
            .run("workspace.open", json!({ "path": path.to_string_lossy() }))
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
        let icons = match FileIcons::read(icon_folder) {
            Ok(icons) => Some(icons),
            Err(error) => {
                log::problem("the file icons could not be read", &error.0);
                None
            }
        };

        let list = gtk::ListView::new(None::<gtk::NoSelection>, None::<gtk::ListItemFactory>);
        list.set_single_click_activate(true);
        list.add_css_class("drift-tree");
        let widget = gtk::ScrolledWindow::new();
        widget.set_hscrollbar_policy(gtk::PolicyType::Never);
        widget.set_vexpand(true);
        widget.set_child(Some(&list));
        widget.add_css_class("drift-sidebar");

        let sidebar = Self {
            inner: Rc::new(Inner {
                engine: engine.clone(),
                workspace,
                root,
                name,
                icons,
                icon_folder: icon_folder.to_path_buf(),
                light: is_light(theme.background),
                pictures: RefCell::new(HashMap::new()),
                stores: RefCell::new(HashMap::new()),
                monitors: RefCell::new(HashMap::new()),
                marks: RefCell::new(Marks::default()),
                rows: RefCell::new(Vec::new()),
                model: RefCell::new(None),
                refreshing: Cell::new(false),
                open: RefCell::new(None),
                widget,
                list,
            }),
        };
        sidebar.build();
        sidebar.ask_status();
        let weak = Rc::downgrade(&sidebar.inner);
        git::listen(workspace, move || {
            let Some(inner) = weak.upgrade() else {
                return false;
            };
            Self { inner }.ask_status();
            true
        });
        Ok(sidebar)
    }

    /// What the window shows.
    pub fn widget(&self) -> &gtk::ScrolledWindow {
        &self.inner.widget
    }

    /// Puts the keyboard in the tree.
    pub fn focus(&self) {
        self.inner.list.grab_focus();
    }

    /// The folder's name.
    pub fn name(&self) -> &str {
        &self.inner.name
    }

    /// The folder's number in the engine.
    pub fn workspace(&self) -> u64 {
        self.inner.workspace
    }

    /// The folder, by its whole path.
    pub fn root(&self) -> &Path {
        &self.inner.root
    }

    /// Calls `open` with a file's whole path when its row is clicked.
    pub fn connect_open(&self, open: impl Fn(&Path) + 'static) {
        self.inner.open.replace(Some(Box::new(open)));
    }

    /// Lets go of the folder: the engine's workspace and the watching.
    pub fn close(&self) {
        for (_, monitor) in self.inner.monitors.borrow_mut().drain() {
            monitor.cancel();
        }
        let _ = self.inner.engine.run(
            "workspace.close",
            json!({ "workspace": self.inner.workspace }),
        );
    }

    fn build(&self) {
        let root_store = self.store("");
        let weak = Rc::downgrade(&self.inner);
        let model = gtk::TreeListModel::new(root_store, false, false, move |item| {
            let inner = weak.upgrade()?;
            let entry = entry_of(item)?;
            (entry.kind == Kind::Folder)
                .then(|| Self { inner }.store(&entry.path).upcast::<gio::ListModel>())
        });
        let selection = gtk::SingleSelection::new(Some(model.clone()));
        selection.set_autoselect(false);
        selection.set_can_unselect(true);
        self.inner.list.set_model(Some(&selection));
        self.inner.model.replace(Some(model));

        let factory = gtk::SignalListItemFactory::new();
        let weak = Rc::downgrade(&self.inner);
        factory.connect_setup(move |_, item| {
            let Some(inner) = weak.upgrade() else { return };
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let row = Rc::new(Row::new());
            item.set_child(Some(&row.expander));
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

        let weak = Rc::downgrade(&self.inner);
        self.inner.list.connect_activate(move |_, position| {
            let Some(inner) = weak.upgrade() else { return };
            let Some(list_row) = inner
                .model
                .borrow()
                .as_ref()
                .and_then(|model| model.item(position))
                .and_downcast::<gtk::TreeListRow>()
            else {
                return;
            };
            let Some(entry) = list_row.item().as_ref().and_then(entry_of) else {
                return;
            };
            match entry.kind {
                Kind::Folder => list_row.set_expanded(!list_row.is_expanded()),
                Kind::File => {
                    let path = inner.root.join(&entry.path);
                    if let Some(open) = inner.open.borrow().as_ref() {
                        open(&path);
                    }
                }
            }
        });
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
        row.name.set_text(&entry.name);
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
        match self.inner.marks.borrow().mark(&entry.path, folder) {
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

    /// The rows of the folder at `folder`, read the first time it is asked
    /// for, and watched from then on.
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

    /// Reads the folder at `folder` again into its rows, keeping the rows
    /// of entries still there (and so whether they are open).
    fn read(&self, folder: &str) {
        let Some(store) = self.inner.stores.borrow().get(folder).cloned() else {
            return;
        };
        let mut args = json!({ "workspace": self.inner.workspace });
        if !folder.is_empty() {
            args["folder"] = json!(folder);
        }
        let entries = match self.inner.engine.run("workspace.children", args) {
            Ok(answer) => tree::entries(&answer),
            Err(failure) => {
                log::problem("a folder could not be read", &failure.message);
                Vec::new()
            }
        };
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
        let file = gio::File::for_path(self.inner.root.join(folder));
        let Ok(monitor) =
            file.monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        else {
            return;
        };
        let weak = Rc::downgrade(&self.inner);
        let folder_path = folder.to_owned();
        monitor.connect_changed(move |_, _, _, event| {
            // A file's text changing moves no row, but may change git's
            // marks; anything else may move rows too.
            let _ = event;
            let Some(inner) = weak.upgrade() else { return };
            let sidebar = Self { inner };
            sidebar.changed(&folder_path);
        });
        self.inner
            .monitors
            .borrow_mut()
            .insert(folder.to_owned(), monitor);
    }

    /// Something in `folder` changed on disk: a moment later, once a burst
    /// of changes is over, its rows are read again and git is asked again.
    fn changed(&self, folder: &str) {
        // Every folder read so far is read again, not only `folder`: only
        // those are read, and it is cheap next to keeping count of which.
        let _ = folder;
        if self.inner.refreshing.replace(true) {
            return;
        }
        let weak = Rc::downgrade(&self.inner);
        glib::timeout_add_local_once(Duration::from_millis(250), move || {
            let Some(inner) = weak.upgrade() else { return };
            inner.refreshing.set(false);
            let sidebar = Self { inner };
            let _ = sidebar.inner.engine.run(
                "workspace.refresh",
                json!({ "workspace": sidebar.inner.workspace }),
            );
            let folders: Vec<String> = sidebar.inner.stores.borrow().keys().cloned().collect();
            for folder in folders {
                sidebar.read(&folder);
            }
            sidebar.ask_status();
        });
    }

    /// Asks git how the repository stands, and marks the rows by it.
    fn ask_status(&self) {
        let weak = Rc::downgrade(&self.inner);
        git::ask(
            &self.inner.engine,
            "git.status",
            json!({ "workspace": self.inner.workspace }),
            move |answer| {
                let Some(inner) = weak.upgrade() else { return };
                let status = answer.unwrap_or(Value::Null);
                let marks = Marks::new(&status, &inner.root.to_string_lossy());
                inner.marks.replace(marks);
                Self { inner }.draw_all();
            },
        );
    }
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
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        content.append(&picture);
        content.append(&name);
        content.append(&mark);
        let expander = gtk::TreeExpander::new();
        expander.set_child(Some(&content));
        expander.set_indent_for_icon(true);
        Self {
            expander,
            picture,
            name,
            mark,
            entry: RefCell::new(None),
            expanded: RefCell::new(None),
        }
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
