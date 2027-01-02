//! A drift window: a header bar, panes with a tab bar each, and a status
//! line.
//!
//! What the window holds (its tabs, its panes, which pane shows which tab,
//! and which has the keyboard) is `drift_shell::tabs::WindowTabs`; this file
//! only draws it and turns clicks and keys into its changes. A tab is a
//! document; each pane holding it shows it through a view of its own
//! (`view.open`), so two panes on one file keep their own carets.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};

use crate::changes::ChangesPanel;
use crate::editor::EditorView;
use crate::engine::Shared;
use crate::findbar::FindBar;
use crate::gitview::GitView;
use crate::preview::{Preview, PreviewView};
use crate::search_panel::SearchPanel;
use crate::side::{Page, Side};
use crate::sidebar::Sidebar;
use crate::{keys, palette};
use side_split::SideSplit;

mod disk;
pub(crate) use disk::documents_changed;
mod features_side;
mod folders;
mod side_split;
mod tab_menu;
mod tree_commands;
use drift_shell::commands;
use drift_shell::flow_console;
use drift_shell::markdown::{self, Placement, Toggle};
use drift_shell::panes::{Axis, Direction, Node, Pane};
use drift_shell::pins;
use drift_shell::session;
use drift_shell::tabs::WindowTabs;
use drift_shell::theme::ThemeColors;

/// A document: the engine's number for it.
pub(crate) type Doc = u64;

/// A tab being dragged: the window it is of (by its scope), the pane it
/// was picked up from, and the tab. What a tab bar or a pane takes in.
#[derive(Clone, Copy, Debug, glib::Boxed)]
#[boxed_type(name = "DriftTabDrag")]
pub(crate) struct TabDrag {
    scope: u64,
    pane: Pane,
    tab: Doc,
}

/// Where a dragged tab is let go of.
#[derive(Clone, Copy, Debug)]
enum Spot {
    /// In a gap of a pane's row of tabs: 0 is before the first.
    Gap(usize),
    /// At a pane's edge: a pane is made there for it.
    Edge(Direction),
}

/// A document on its way from one window to another: its first view, the
/// view the pane it was dragged from had (its carets and folds), how far
/// that was scrolled, and whether it was its Markdown preview that was
/// dragged.
struct Carried {
    doc: Doc,
    first: u64,
    view: Option<u64>,
    scroll: f64,
    preview: bool,
}

/// Makes a window of its own for a tab (Move Tab to New Window): a window
/// on a new blank document, on the folder given if there is one.
type WindowMaker = Rc<dyn Fn(Option<&Path>) -> Option<Window>>;

/// A window as the list of every window keeps it: its scope, and it.
type Kept = (
    u64,
    std::rc::Weak<Inner>,
    glib::WeakRef<adw::ApplicationWindow>,
);

thread_local! {
    /// Every window, by its scope, so that a tab dragged out of one can be
    /// taken by another.
    static WINDOWS: RefCell<Vec<Kept>> =
        const { RefCell::new(Vec::new()) };
    static MAKER: RefCell<Option<WindowMaker>> = const { RefCell::new(None) };
}

/// Says how a window of its own is made for a tab: the app's way, which
/// keeps its list of windows.
pub fn set_window_maker(maker: impl Fn(Option<&Path>) -> Option<Window> + 'static) {
    MAKER.with(|kept| kept.replace(Some(Rc::new(maker))));
}

/// The window whose scope is `scope`, if it is still open.
fn by_scope(scope: u64) -> Option<Window> {
    WINDOWS.with(|windows| {
        windows.borrow().iter().find_map(|(kept, inner, window)| {
            (*kept == scope).then(|| {
                Some(Window {
                    window: window.upgrade()?,
                    inner: inner.upgrade()?,
                })
            })?
        })
    })
}

/// How far a key moves a divider, in points: the Mac's step.
const DIVIDER_STEP: f64 = 10.0;

/// Where a caret is: its document, line and column.
type Caret = (Doc, u64, u64);

/// Panes and the tabs they hold.
type Views = Vec<(Pane, Doc)>;

/// One pane's view of one document.
struct Shown {
    editor: EditorView,
    scroller: gtk::ScrolledWindow,
    view: u64,
}

struct Inner {
    grid: gtk::Box,
    writing: gtk::Overlay,
    pages: gtk::Stack,
    split: SideSplit,
    chat: crate::chat::Dock,
    /// The breadcrumbs over the panes.
    crumbs: crate::crumbs::Bar,
    /// The outline down the side, once the window is on a folder.
    outline: RefCell<Option<crate::outline::OutlinePage>>,
    /// Where a task's output shows, under the panes.
    task_panel: crate::tasks::TaskPanel,
    task_split: gtk::Paned,
    /// The folder's tree, once the window is on a folder.
    sidebar: RefCell<Option<Sidebar>>,
    /// The search panel of that folder.
    search: RefCell<Option<SearchPanel>>,
    /// What is down the left: the tree and the search panel, one at a
    /// time.
    side: Side,
    sidebar_button: gtk::ToggleButton,
    title: adw::WindowTitle,
    status: gtk::Label,
    /// The left of the status line: git's word (a fetch running, a
    /// line's blame).
    git_status: gtk::Label,
    activity: gtk::Button,
    recent: RefCell<drift_shell::activity::History>,
    /// The pins' chips, at the very left of the status line.
    pins: gtk::Box,
    /// The changes panel, once the window is on a folder.
    changes: RefCell<Option<ChangesPanel>>,
    /// The window beside this one where git's longer answers are shown.
    git_view: RefCell<Option<GitView>>,
    /// The fetch, pull, or push running, to call off.
    git_running: Cell<Option<u64>>,
    /// The window's flows: its look, its list, its graph, its rules.
    flows: Rc<crate::flow::Flows>,
    engine: Shared,
    tabs: RefCell<WindowTabs<Doc>>,
    pinned: RefCell<std::collections::HashSet<Doc>>,
    /// Each pane's view of each document it holds.
    shown: RefCell<HashMap<(Pane, Doc), Shown>>,
    /// Each document's first view, which `doc.open` made and which goes
    /// only with the document.
    first_views: RefCell<HashMap<Doc, u64>>,
    /// A view a document brought with it from another window, for the
    /// pane it is let go of in to take: its carets and folds come with it.
    spare_views: RefCell<HashMap<Doc, u64>>,
    /// The window's Markdown previews, by their tabs' numbers
    /// (`markdown::FIRST_NUMBER` on): each of one document's.
    previews: RefCell<HashMap<Doc, Rc<Preview>>>,
    /// Each pane's view of each preview it holds.
    preview_views: RefCell<HashMap<(Pane, Doc), PreviewView>>,
    /// The Flow Console, while the window has its tab
    /// (`flow_console::TAB`), and each pane's view of it.
    console: RefCell<Option<Rc<crate::flow::console::Console>>>,
    console_views: RefCell<HashMap<Pane, gtk::Widget>>,
    /// The name on each tab, kept up to date as documents change.
    labels: RefCell<HashMap<(Pane, Doc), gtk::Label>>,
    /// Each pane's tab bar, to mark the pane with the keyboard.
    bars: RefCell<HashMap<Pane, gtk::Box>>,
    /// The editor with the keyboard, which the find bar finds in.
    current: Rc<RefCell<Option<EditorView>>>,
    find: FindBar,
    /// Who this window is to the engine's marks: its find is its own.
    scope: u64,
    /// Whether long lines go on over more rows, in every pane.
    wrap: Cell<bool>,
    /// The window was closed: it is no longer one of the session's.
    closed: Cell<bool>,
    /// Opened for `drift --wait`, which is told when it closes: not one
    /// to come back to, and with no row of tabs for its one file (the
    /// Mac's `isTransient`).
    transient: Cell<bool>,
    /// The folder in front, opened in the engine: its number and its
    /// path. On a window of folders, the one the file in front is in, or
    /// the first (`note_folder_in_front`); on a window of none, the
    /// repository the first file with a path is in, or that file's
    /// folder.
    folder: RefCell<Option<(u64, PathBuf)>>,
    /// The documents git marks the lines of (`gitmarks`).
    tracked: RefCell<std::collections::HashSet<Doc>>,
    /// The folders whose repositories the window listens to for marks.
    git_listening: RefCell<std::collections::HashSet<u64>>,
    /// The documents the control socket has been told this window has
    /// tabs on, with their files then (`features_side`).
    announced: RefCell<HashMap<Doc, Option<PathBuf>>>,
    /// What `app.say` said, and where the caret was then.
    said: RefCell<Option<(String, Option<Caret>)>>,
    /// The features' status items, at the end of the status line.
    feature_status: gtk::Label,
    /// The gate's light, the folders and the branch in the header bar,
    /// and the title as the palette's button (`header`).
    header: crate::header::Header,
    /// A feature's panel, once one has been shown down the side.
    feature_panel: RefCell<Option<crate::feature_panel::FeaturePanel>>,
    /// The tab only being looked at, from a search's results: the next
    /// file looked at takes its place (`tab_menu`).
    looked_at: Cell<Option<Doc>>,
    /// The menus below the header bar, made again when what features added
    /// changes (the Features menu).
    menu_bar: gtk::PopoverMenuBar,
    /// What the Features menu held when the menus were last made.
    features_menu: RefCell<String>,
    /// The documents whose files are still being read (`disk`).
    loading: RefCell<std::collections::BTreeSet<Doc>>,
    /// Whether they are being asked after.
    load_polling: Cell<bool>,
    /// The documents asked about once already, their files having
    /// changed on disk under unsaved changes.
    asked_disk: RefCell<std::collections::HashSet<Doc>>,
    /// Whether the window's folder is a worktree git made (its `.git` is
    /// a file), which closes when the folder is gone.
    worktree: RefCell<Option<PathBuf>>,
}

thread_local! {
    static LAST_SCOPE: Cell<u64> = const { Cell::new(0) };
}

/// A window, not kept alive by being held.
#[derive(Clone)]
pub struct WeakWindow {
    window: glib::WeakRef<adw::ApplicationWindow>,
    inner: std::rc::Weak<Inner>,
}

impl WeakWindow {
    /// The window, if it is still there.
    pub fn upgrade(&self) -> Option<Window> {
        Some(Window {
            window: self.window.upgrade()?,
            inner: self.inner.upgrade()?,
        })
    }
}

/// A window and what it shows. Cheap to clone.
#[derive(Clone)]
pub struct Window {
    pub window: adw::ApplicationWindow,
    inner: Rc<Inner>,
}

impl Window {
    /// A window on a document already open in the engine (`doc.open` or
    /// `doc.new`'s answer).
    pub fn new(app: &adw::Application, engine: &Shared, _theme: &ThemeColors, doc: &Value) -> Self {
        let (id, view) = ids(doc);
        let scope = LAST_SCOPE.with(|last| {
            last.set(last.get() + 1);
            last.get()
        });
        let current: Rc<RefCell<Option<EditorView>>> = Rc::new(RefCell::new(None));
        let reach = Rc::clone(&current);
        let find = FindBar::new(
            Rc::new(move || {
                reach
                    .borrow()
                    .clone()
                    .expect("a window shows an editor once it is made")
            }),
            scope,
        );

        let title = adw::WindowTitle::new("drift", "");
        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&title));
        let open = gtk::Button::from_icon_name("document-open-symbolic");
        open.set_tooltip_text(Some("Open a File (Ctrl+O)"));
        open.set_action_name(Some("app.file.open"));
        header.pack_start(&open);
        let split = gtk::Button::from_icon_name("view-dual-symbolic");
        split.set_tooltip_text(Some("Split Right"));
        split.set_action_name(Some("win.pane.split-right"));
        header.pack_start(&split);
        let sidebar_button = gtk::ToggleButton::new();
        sidebar_button.set_icon_name("sidebar-show-symbolic");
        sidebar_button.set_tooltip_text(Some("Sidebar (Ctrl+B)"));
        sidebar_button.set_visible(false);
        header.pack_start(&sidebar_button);
        let menu_button = gtk::MenuButton::new();
        menu_button.set_icon_name("open-menu-symbolic");
        menu_button.set_tooltip_text(Some("Main Menu"));
        header.pack_end(&menu_button);
        let chat_button = gtk::Button::with_label("Chat");
        chat_button.set_tooltip_text(Some("Toggle Ask Drift (Ctrl+Alt+Shift+A)"));
        chat_button.set_action_name(Some("win.flow.chat"));
        header.pack_end(&chat_button);
        // A menu per area, made once the window has its actions.
        let menu_bar = gtk::PopoverMenuBar::from_model(None::<&gio::MenuModel>);
        menu_bar.add_css_class("drift-menubar");
        let header_parts = crate::header::Header::new(&header, &title);

        let grid = gtk::Box::new(gtk::Orientation::Vertical, 0);
        grid.set_hexpand(true);
        grid.set_vexpand(true);

        let status = gtk::Label::new(None);
        status.set_xalign(1.0);
        // What does not fit loses its start, as on the Mac: the git
        // summary at its end stays.
        status.set_ellipsize(gtk::pango::EllipsizeMode::Start);
        status.add_css_class("drift-status");
        // Which drift is running, at the very left, as on the Mac; an
        // update's button goes after it.
        let version = gtk::Label::new(
            drift_shell::status_line::version_label(drift_kernel::version()).as_deref(),
        );
        version.add_css_class("drift-status");
        version.add_css_class("drift-version");
        version.set_tooltip_text(Some("The version of drift that is running"));
        let git_status = gtk::Label::new(None);
        git_status.set_xalign(0.0);
        git_status.set_hexpand(true);
        git_status.set_ellipsize(gtk::pango::EllipsizeMode::End);
        git_status.add_css_class("drift-status");
        let pins = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        pins.add_css_class("drift-pins");
        let status_line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        status_line.add_css_class(drift_shell::chrome::CLASS);
        status_line.append(&version);
        let activity = gtk::Button::with_label("Activity");
        activity.add_css_class("flat");
        activity.add_css_class("drift-status");
        activity.set_tooltip_text(Some("Running work and recent messages"));
        status_line.append(&activity);
        let more = gtk::Button::from_icon_name("view-more-symbolic");
        more.add_css_class("flat");
        more.set_focus_on_click(false);
        more.set_tooltip_text(Some("More actions (Shift+F10)"));
        more.set_action_name(Some(&crate::keys::detailed_action("go.context_menu")));
        status_line.append(&more);
        let pinned = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_width(true)
            .child(&pins)
            .build();
        status_line.append(&pinned);
        status_line.append(&git_status);
        status_line.append(&status);
        let feature_status = gtk::Label::new(None);
        feature_status.add_css_class("drift-status");
        feature_status.set_ellipsize(gtk::pango::EllipsizeMode::End);
        feature_status.set_visible(false);
        status_line.append(&feature_status);
        status_line.append(&crate::updates::notice_button());

        // The breadcrumbs over the panes, and a task's output under them.
        let crumbs = crate::crumbs::Bar::new();
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.append(crumbs.widget());
        let writing = gtk::Overlay::new();
        writing.set_vexpand(true);
        writing.set_child(Some(&grid));
        let pages = gtk::Stack::new();
        pages.set_vexpand(true);
        pages.set_hhomogeneous(false);
        pages.set_vhomogeneous(false);
        pages.add_named(&writing, Some("editing"));
        column.append(&pages);
        let task_panel = crate::tasks::TaskPanel::new();
        task_panel.widget().set_visible(false);
        let task_split = gtk::Paned::new(gtk::Orientation::Vertical);
        task_split.add_css_class("drift-panes");
        task_split.set_wide_handle(false);
        task_split.set_start_child(Some(&column));
        task_split.set_end_child(Some(task_panel.widget()));
        task_split.set_shrink_start_child(false);
        task_split.set_shrink_end_child(false);
        task_split.set_resize_end_child(false);

        // The tree goes beside the panes once the window is on a folder.
        let side = Side::new();
        let split = SideSplit::new(side.widget(), &task_split);
        // The side, the tabs and the panels are in drift's font.
        split.widget().add_css_class(drift_shell::chrome::CLASS);
        side.widget()
            .bind_property("visible", &sidebar_button, "active")
            .bidirectional()
            .sync_create()
            .build();

        let body = adw::ToolbarView::new();
        body.add_top_bar(&header);
        // Keep the right edge (including Chat) reachable on laptop
        // displays even when the folder and branch names are long.
        body.add_top_bar(&menu_bar);
        let chat = crate::chat::Dock::new(split.widget());
        body.set_content(Some(chat.widget()));
        body.add_bottom_bar(&find.revealer);
        body.add_bottom_bar(&status_line);

        let window = adw::ApplicationWindow::new(app);
        window.set_default_size(1100, 760);
        window.set_content(Some(&body));
        window.add_css_class("drift-window");

        let this = Self {
            window,
            inner: Rc::new(Inner {
                writing,
                pages,
                grid,
                split,
                chat,
                crumbs,
                outline: RefCell::new(None),
                task_panel,
                task_split,
                sidebar: RefCell::new(None),
                search: RefCell::new(None),
                side,
                sidebar_button,
                title,
                status,
                git_status,
                activity,
                recent: RefCell::default(),
                pins,
                changes: RefCell::new(None),
                git_view: RefCell::new(None),
                git_running: Cell::new(None),
                flows: Rc::default(),
                engine: engine.clone(),
                tabs: RefCell::new(WindowTabs::new(id)),
                pinned: RefCell::default(),
                shown: RefCell::new(HashMap::new()),
                first_views: RefCell::new(HashMap::from([(id, view)])),
                spare_views: RefCell::new(HashMap::new()),
                previews: RefCell::new(HashMap::new()),
                preview_views: RefCell::new(HashMap::new()),
                console: RefCell::new(None),
                console_views: RefCell::new(HashMap::new()),
                labels: RefCell::new(HashMap::new()),
                bars: RefCell::new(HashMap::new()),
                current,
                find,
                scope,
                wrap: Cell::new(false),
                closed: Cell::new(false),
                transient: Cell::new(false),
                folder: RefCell::new(None),
                tracked: RefCell::default(),
                git_listening: RefCell::new(std::collections::HashSet::new()),
                announced: RefCell::default(),
                said: RefCell::new(None),
                feature_status,
                header: header_parts,
                loading: RefCell::default(),
                load_polling: Cell::new(false),
                asked_disk: RefCell::default(),
                worktree: RefCell::new(None),
                feature_panel: RefCell::new(None),
                looked_at: Cell::new(None),
                menu_bar: menu_bar.clone(),
                features_menu: RefCell::new(crate::menus::features_signature()),
            }),
        };
        this.add_actions();
        // Each page down the side shows at its own width.
        let paged = this.downgrade();
        this.inner.side.connect_changed(move || {
            if let Some(window) = paged.upgrade()
                && let Some(page) = window.inner.side.shown()
            {
                window.inner.split.set_page(page.name());
            }
        });
        // A feature's panel's button in the row at the foot of the side.
        let picks = this.downgrade();
        this.inner.side.connect_panel(move |id| {
            if let Some(window) = picks.upgrade() {
                window.show_feature_panel(id, false);
            }
        });
        this.inner.crumbs.connect(&this);
        let weak = this.downgrade();
        let shows = this.downgrade();
        this.inner.task_panel.connect(
            move |path, line, column| {
                if let Some(window) = weak.upgrade() {
                    window.go_to(path, line, column, true);
                }
            },
            move |show| {
                if let Some(window) = shows.upgrade() {
                    window.show_task_panel(show);
                }
            },
        );
        crate::flow::install(&this);
        let (areas, app_menu) = crate::menus::main_menus(&this.window);
        menu_bar.set_menu_model(Some(&areas));
        menu_button.set_menu_model(Some(&app_menu));
        WINDOWS.with(|windows| {
            let mut windows = windows.borrow_mut();
            windows.retain(|(_, inner, _)| inner.strong_count() > 0);
            windows.push((scope, Rc::downgrade(&this.inner), this.window.downgrade()));
        });
        this.render();
        this.show_pins();
        this.features_changed();
        let weak = this.downgrade();
        this.window.connect_is_active_notify(move |window| {
            if window.is_active()
                && let Some(this) = weak.upgrade()
            {
                this.became_active();
            }
        });
        this
    }

    // MARK: What is showing

    /// The engine.
    pub fn engine(&self) -> Shared {
        self.inner.engine.clone()
    }

    /// The editor of the pane with the keyboard. In a Markdown preview,
    /// an editor of the preview's file: what acts on a document acts on
    /// that file, as on the Mac.
    pub(crate) fn editor(&self) -> Option<EditorView> {
        let tabs = self.inner.tabs.borrow();
        let doc = tabs.current()?;
        if let Some(source) = self.source_of(doc) {
            return self.editor_of(source, Some(tabs.focus()));
        }
        self.inner
            .shown
            .borrow()
            .get(&(tabs.focus(), doc))
            .map(|shown| shown.editor.clone())
    }

    /// An editor of `doc`: the one a pane shows (`prefer` first), or else
    /// any.
    fn editor_of(&self, doc: Doc, prefer: Option<Pane>) -> Option<EditorView> {
        let tabs = self.inner.tabs.borrow();
        let shown = self.inner.shown.borrow();
        let mut holders = tabs.holders(doc);
        holders.sort_by_key(|pane| (Some(*pane) != prefer, tabs.showing(*pane) != Some(doc)));
        holders
            .into_iter()
            .find_map(|pane| shown.get(&(pane, doc)))
            .map(|shown| shown.editor.clone())
    }

    /// The document `tab` previews, if it is a preview.
    fn source_of(&self, tab: Doc) -> Option<Doc> {
        if !markdown::is_preview_number(tab) {
            return None;
        }
        self.inner
            .previews
            .borrow()
            .get(&tab)
            .map(|preview| preview.source)
    }

    /// The document of `tab`: its own, or the one it previews.
    fn document_of(&self, tab: Doc) -> Doc {
        self.source_of(tab).unwrap_or(tab)
    }

    fn info(&self, doc: Doc) -> Option<Value> {
        self.engine().run("doc.info", json!({ "doc": doc })).ok()
    }

    /// Whether `doc` has changes that are not saved.
    fn dirty(&self, doc: Doc) -> bool {
        self.info(doc)
            .and_then(|info| info.get("dirty").and_then(Value::as_bool))
            .unwrap_or(false)
    }

    /// Draws the names of the tabs and the title again: what a document's
    /// file being moved, in this window or another, changes.
    pub fn refresh_names(&self) {
        self.update();
    }

    /// Whether the tab showing is an empty, untouched new document, which
    /// a file opened next can take the place of.
    pub fn is_blank(&self) -> bool {
        let Some(doc) = self.inner.tabs.borrow().current() else {
            return false;
        };
        self.info(doc).is_some_and(|info| {
            info.get("path").is_none_or(Value::is_null)
                && !info.get("dirty").and_then(Value::as_bool).unwrap_or(false)
        })
    }

    /// Opens the document `doc` (`doc.open` or `doc.new`'s answer) as a tab
    /// of the pane with the keyboard, in place of a blank tab showing there.
    pub fn show(&self, doc: &Value) {
        let (id, view) = ids(doc);
        self.inner.first_views.borrow_mut().insert(id, view);
        let blank = self
            .is_blank()
            .then(|| self.inner.tabs.borrow().current())
            .flatten();
        match blank {
            Some(old) if old != id => {
                self.drop_doc_views(old);
                self.inner.tabs.borrow_mut().replace(old, id);
                let _ = self.engine().run("doc.close", json!({ "doc": old }));
            }
            _ => self.inner.tabs.borrow_mut().open(id),
        }
        self.render();
        crate::flow::opened(self);
    }

    // MARK: Drawing

    /// Makes a view for every pane and tab that has none, lets go of
    /// views no longer needed, and lays the panes out again.
    fn render(&self) {
        self.reconcile();
        self.watch_loading();
        let inner = &self.inner;
        if let Some(child) = inner.grid.first_child() {
            inner.grid.remove(&child);
        }
        // The theme may have changed while a tab was not in sight.
        let colors = crate::config::colors();
        for shown in inner.shown.borrow().values() {
            detach(&shown.scroller);
            shown.editor.set_theme(colors.clone());
        }
        for view in inner.preview_views.borrow().values() {
            detach(&view.scroller);
        }
        for view in inner.console_views.borrow().values() {
            detach(view);
        }
        for preview in inner.previews.borrow().values() {
            preview.draw();
        }
        inner.labels.borrow_mut().clear();
        inner.bars.borrow_mut().clear();
        let layout = inner.tabs.borrow().layout().clone();
        let widget = match layout.zoomed() {
            Some(pane) => self.pane_widget(pane),
            None => self.node_widget(layout.root(), Vec::new()),
        };
        inner.grid.append(&widget);
        self.announce();
        self.update();
        self.grab_focus();
        // The tree follows the file in front.
        if let Some(sidebar) = inner.sidebar.borrow().clone()
            && let Some(path) = self.front_path()
        {
            sidebar.follow(&path);
        }
        crate::session::book();
    }

    /// Gives the keyboard to what the pane with it shows.
    pub(crate) fn grab_focus(&self) {
        let (focus, current) = {
            let tabs = self.inner.tabs.borrow();
            (tabs.focus(), tabs.current())
        };
        if current.is_some_and(flow_console::is_console) {
            if let Some(view) = self.inner.console_views.borrow().get(&focus) {
                view.grab_focus();
            }
            return;
        }
        if let Some(current) = current
            && markdown::is_preview_number(current)
        {
            if let Some(view) = self.inner.preview_views.borrow().get(&(focus, current)) {
                view.text.grab_focus();
            }
            return;
        }
        if let Some(editor) = self.editor() {
            editor.grab_focus();
        }
    }

    fn reconcile(&self) {
        let (wanted, previews): (Views, Views) = self
            .inner
            .tabs
            .borrow()
            .views()
            .into_iter()
            .partition(|(_, tab)| !markdown::is_preview_number(*tab));
        let (consoles, previews): (Views, Views) = previews
            .into_iter()
            .partition(|(_, tab)| flow_console::is_console(*tab));
        self.reconcile_console(&consoles);
        self.reconcile_previews(&previews);
        // Let go of what no pane holds now.
        let gone: Vec<(Pane, Doc)> = self
            .inner
            .shown
            .borrow()
            .keys()
            .filter(|key| !wanted.contains(key))
            .copied()
            .collect();
        for key in gone {
            if let Some(shown) = self.inner.shown.borrow_mut().remove(&key) {
                detach(&shown.scroller);
                let first = self.inner.first_views.borrow().get(&key.1) == Some(&shown.view);
                let open = self.inner.tabs.borrow().order().contains(&key.1);
                if open && !first {
                    let _ = self
                        .engine()
                        .run("view.close", json!({ "view": shown.view }));
                }
            }
        }
        // Make what a pane holds and has no view of.
        for (pane, doc) in wanted {
            if self.inner.shown.borrow().contains_key(&(pane, doc)) {
                continue;
            }
            let Some(view) = self.free_view(doc) else {
                continue;
            };
            let editor = EditorView::new(self.engine().clone(), doc, view, crate::config::colors());
            editor.set_scope(self.inner.scope);
            editor.set_wrap(self.inner.wrap.get());
            crate::lsp::attach(&editor);
            crate::menus::attach(self, &editor);
            let scroller = gtk::ScrolledWindow::new();
            scroller.set_hexpand(true);
            scroller.set_vexpand(true);
            scroller.set_child(Some(&editor));
            self.watch(&editor);
            if !self.inner.tracked.borrow().contains(&doc) {
                crate::gitmarks::track(self, doc);
            }
            // Its previews follow where it is scrolled to.
            let this = self.clone();
            let scrolled = editor.clone();
            scroller.vadjustment().connect_value_changed(move |_| {
                this.editor_scrolled(&scrolled);
            });
            self.inner.shown.borrow_mut().insert(
                (pane, doc),
                Shown {
                    editor,
                    scroller,
                    view,
                },
            );
        }
    }

    /// Makes a view of the Flow Console for each pane that holds it and
    /// has none, and lets go of those no pane holds now.
    fn reconcile_console(&self, wanted: &[(Pane, Doc)]) {
        let panes: Vec<Pane> = wanted.iter().map(|(pane, _)| *pane).collect();
        let Some(console) = self.inner.console.borrow().clone() else {
            return;
        };
        let gone: Vec<Pane> = self
            .inner
            .console_views
            .borrow()
            .keys()
            .filter(|pane| !panes.contains(pane))
            .copied()
            .collect();
        for pane in gone {
            if let Some(view) = self.inner.console_views.borrow_mut().remove(&pane) {
                detach(&view);
                console.drop_view(&view);
            }
        }
        for pane in panes {
            if self.inner.console_views.borrow().contains_key(&pane) {
                continue;
            }
            let view = console.view();
            self.inner.console_views.borrow_mut().insert(pane, view);
        }
    }

    /// Opens the Flow Console in the pane with the keyboard, or shows it
    /// where it is if the window has it already.
    pub(crate) fn open_console(&self) {
        let had = self.inner.console.borrow().clone();
        let console = match had {
            Some(console) => {
                let holders = self.inner.tabs.borrow().holders(flow_console::TAB);
                let pane = holders.first().copied();
                match pane {
                    Some(pane) => {
                        self.inner.tabs.borrow_mut().select(pane, flow_console::TAB);
                    }
                    None => self.inner.tabs.borrow_mut().open(flow_console::TAB),
                }
                console
            }
            None => {
                let console = crate::flow::console::Console::new(self);
                self.inner.console.replace(Some(console.clone()));
                self.inner.tabs.borrow_mut().open(flow_console::TAB);
                console
            }
        };
        self.render();
        console.refresh();
    }

    /// The Flow Console, if the window has its tab.
    pub(crate) fn console(&self) -> Option<Rc<crate::flow::console::Console>> {
        self.inner.console.borrow().clone()
    }

    /// Lets go of the Flow Console, whose last tab closed.
    fn drop_console(&self) {
        for (_, view) in self.inner.console_views.borrow_mut().drain() {
            detach(&view);
        }
        if let Some(console) = self.inner.console.borrow_mut().take() {
            console.close();
        }
    }

    /// Makes a view for each pane and preview that has none, and lets go
    /// of those no pane holds now.
    fn reconcile_previews(&self, wanted: &[(Pane, Doc)]) {
        let gone: Vec<(Pane, Doc)> = self
            .inner
            .preview_views
            .borrow()
            .keys()
            .filter(|key| !wanted.contains(key))
            .copied()
            .collect();
        for key in gone {
            if let Some(view) = self.inner.preview_views.borrow_mut().remove(&key) {
                detach(&view.scroller);
                if let Some(preview) = self.inner.previews.borrow().get(&key.1) {
                    preview.drop_view(&view);
                }
            }
        }
        for &(pane, tab) in wanted {
            if self.inner.preview_views.borrow().contains_key(&(pane, tab)) {
                continue;
            }
            let Some(preview) = self.inner.previews.borrow().get(&tab).cloned() else {
                continue;
            };
            let this = self.clone();
            let view = preview.view(move || {
                let moved = this.inner.tabs.borrow().focus() != pane;
                if moved && this.inner.tabs.borrow_mut().set_focus(pane) {
                    this.update();
                }
            });
            self.inner
                .preview_views
                .borrow_mut()
                .insert((pane, tab), view);
        }
    }

    /// `editor` was scrolled: each preview of its document puts the line
    /// at the top of it at its own top. Scrolling a preview moves no file.
    fn editor_scrolled(&self, editor: &EditorView) {
        let doc = editor.doc();
        let previews: Vec<Rc<Preview>> = self
            .inner
            .previews
            .borrow()
            .values()
            .filter(|preview| preview.source == doc)
            .cloned()
            .collect();
        if previews.is_empty() {
            return;
        }
        // Asked of the editor only when a preview wants it.
        let line = editor.top_line();
        for preview in previews {
            preview.follow(line);
        }
    }

    /// A view of `doc` no pane is using: its first view if that is free,
    /// or another opened from it, with its cursors where those of the view
    /// it came from are.
    fn free_view(&self, doc: Doc) -> Option<u64> {
        if let Some(spare) = self.inner.spare_views.borrow_mut().remove(&doc) {
            return Some(spare);
        }
        let first = *self.inner.first_views.borrow().get(&doc)?;
        let used = self
            .inner
            .shown
            .borrow()
            .values()
            .any(|shown| shown.view == first);
        if !used {
            return Some(first);
        }
        // Open it from the view the pane with the keyboard has of `doc`,
        // so a split starts where the caret was.
        let from = {
            let tabs = self.inner.tabs.borrow();
            self.inner
                .shown
                .borrow()
                .iter()
                .find(|((pane, shown_doc), _)| *shown_doc == doc && *pane != tabs.focus())
                .map_or(first, |(_, shown)| shown.view)
        };
        match self.engine().run("view.open", json!({ "view": from })) {
            Ok(answer) => answer.get("view").and_then(Value::as_u64),
            Err(failure) => {
                crate::log::problem("another view could not be opened", &failure.message);
                None
            }
        }
    }

    fn watch(&self, editor: &EditorView) {
        let this = self.clone();
        editor.connect_changed(move |changed| {
            // Other panes on the same document draw what changed, and its
            // previews what it says now.
            let doc = changed.doc();
            let previews: Vec<Rc<Preview>> = this
                .inner
                .previews
                .borrow()
                .values()
                .filter(|preview| preview.source == doc)
                .cloned()
                .collect();
            for preview in previews {
                preview.draw();
            }
            for ((_, shown_doc), shown) in this.inner.shown.borrow().iter() {
                if *shown_doc == doc && shown.editor != *changed {
                    shown.editor.queue_draw();
                }
            }
            this.update();
            crate::flow::edited(&this);
            crate::gitmarks::edited(&this, doc);
            if let Some(view) = this.inner.git_view.borrow().as_ref() {
                view.edited(doc);
            }
        });
        // The pane it is in now: a tab dragged to another pane takes its
        // editor along.
        let focus = gtk::EventControllerFocus::new();
        let this = self.clone();
        let me = editor.downgrade();
        focus.connect_enter(move |_| {
            let Some(me) = me.upgrade() else { return };
            let pane = this
                .inner
                .shown
                .borrow()
                .iter()
                .find(|(_, shown)| shown.editor == me)
                .map(|((pane, _), _)| *pane);
            let Some(pane) = pane else { return };
            let moved = this.inner.tabs.borrow().focus() != pane;
            if moved && this.inner.tabs.borrow_mut().set_focus(pane) {
                this.update();
            }
        });
        editor.add_controller(focus);
    }

    fn node_widget(&self, node: &Node, path: Vec<usize>) -> gtk::Widget {
        match node {
            Node::Pane(pane) => self.pane_widget(*pane),
            Node::Split {
                axis,
                first,
                second,
                ..
            } => {
                let orientation = match axis {
                    Axis::Horizontal => gtk::Orientation::Horizontal,
                    Axis::Vertical => gtk::Orientation::Vertical,
                };
                let paned = gtk::Paned::new(orientation);
                paned.add_css_class("drift-panes");
                paned.set_wide_handle(false);
                paned.set_shrink_start_child(false);
                paned.set_shrink_end_child(false);
                let mut lead = path.clone();
                lead.push(0);
                let mut rest = path.clone();
                rest.push(1);
                paned.set_start_child(Some(&self.node_widget(first, lead)));
                paned.set_end_child(Some(&self.node_widget(second, rest)));
                self.follow_divider(&paned, path);
                paned.upcast()
            }
        }
    }

    /// Keeps a divider at its split's ratio as the window changes size,
    /// and the ratio where a drag leaves the divider.
    fn follow_divider(&self, paned: &gtk::Paned, path: Vec<usize>) {
        let extent = Rc::new(Cell::new(0));
        let this = self.clone();
        let seen = Rc::clone(&extent);
        let at = path.clone();
        paned.connect_max_position_notify(move |paned| {
            let max = paned.max_position();
            seen.set(max);
            let ratio = ratio_at(this.inner.tabs.borrow().layout().root(), &at);
            if max > 0
                && let Some(ratio) = ratio
            {
                paned.set_position((ratio * f64::from(max)).round() as i32);
            }
        });
        let this = self.clone();
        paned.connect_position_notify(move |paned| {
            let max = paned.max_position();
            // A change of size moves the divider too: only one the size
            // did not change for is a drag.
            if max > 0
                && max == extent.get()
                && let Ok(mut tabs) = this.inner.tabs.try_borrow_mut()
            {
                tabs.set_ratio(&path, f64::from(paned.position()) / f64::from(max));
            }
        });
    }

    fn pane_widget(&self, pane: Pane) -> gtk::Widget {
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.add_css_class("drift-pane");
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        bar.add_css_class("drift-tabbar");
        let strip = gtk::ScrolledWindow::new();
        strip.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
        strip.set_child(Some(&bar));
        strip.set_visible(self.bar_shows());
        column.append(&strip);

        let (tabs, showing) = {
            let tabs = self.inner.tabs.borrow();
            (tabs.tabs(pane), tabs.showing(pane))
        };
        for doc in tabs {
            let tab = self.tab_widget(pane, doc, Some(doc) == showing);
            bar.append(&tab);
            if Some(doc) == showing {
                let tab = tab.downgrade();
                strip.hadjustment().connect_changed(move |scroll| {
                    if let Some(tab) = tab.upgrade()
                        && let Some(parent) = tab.parent()
                        && let Some(bounds) = tab.compute_bounds(&parent)
                    {
                        let left = f64::from(bounds.x());
                        let width = f64::from(bounds.width()).min(scroll.page_size());
                        scroll.clamp_page(left, left + width);
                    }
                });
            }
        }
        self.take_drops_on_bar(&strip, &bar, pane);
        self.take_drops_at_edges(&column, &strip, pane);
        self.inner.bars.borrow_mut().insert(pane, bar);

        if let Some(doc) = showing
            && let Some(shown) = self.inner.shown.borrow().get(&(pane, doc))
        {
            column.append(&shown.scroller);
        } else if let Some(doc) = showing
            && let Some(view) = self.inner.preview_views.borrow().get(&(pane, doc))
        {
            column.append(&view.scroller);
        } else if showing.is_some_and(flow_console::is_console)
            && let Some(view) = self.inner.console_views.borrow().get(&pane)
        {
            column.append(view);
        }
        column.upcast()
    }

    fn tab_widget(&self, pane: Pane, doc: Doc, showing: bool) -> gtk::Widget {
        let tab = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        tab.add_css_class("drift-tab");
        if showing {
            tab.add_css_class("drift-tab-showing");
        }
        let label = gtk::Label::new(None);
        let pick = gtk::Button::new();
        pick.set_child(Some(&label));
        pick.add_css_class("flat");
        pick.add_css_class("drift-tab-name");
        let this = self.clone();
        pick.connect_clicked(move |_| {
            if let Some(view) = this.inner.git_view.borrow().as_ref() {
                view.close();
            }
            if this.inner.tabs.borrow_mut().select(pane, doc) {
                this.render();
            }
        });
        let close = gtk::Button::from_icon_name("window-close-symbolic");
        close.add_css_class("flat");
        close.add_css_class("circular");
        close.add_css_class("drift-tab-close");
        close.set_tooltip_text(Some("Close Tab"));
        let this = self.clone();
        close.connect_clicked(move |_| this.close_tab(pane, doc));
        tab.append(&pick);
        tab.append(&close);
        self.drag_from(&tab, pane, doc);
        self.give_tab_menu(&tab, pane, doc);
        self.inner.labels.borrow_mut().insert((pane, doc), label);
        tab.upcast()
    }

    /// The names on the tabs, the title, the pane with the keyboard, and
    /// the status line.
    fn update(&self) {
        self.inner.header.refresh(self);
        let focus = self.inner.tabs.borrow().focus();
        for (pane, bar) in self.inner.bars.borrow().iter() {
            if *pane == focus {
                bar.add_css_class("drift-tabbar-focused");
            } else {
                bar.remove_css_class("drift-tabbar-focused");
            }
        }
        // A file looked at, once typed in, is open to stay.
        if let Some(looked) = self.looked_at()
            && self.inner.tabs.borrow().current() == Some(looked)
            && self.dirty(looked)
        {
            self.keep_looked_at(looked);
        }
        let shows = self.bar_shows();
        for bar in self.inner.bars.borrow().values() {
            if let Some(strip) = bar.ancestor(gtk::ScrolledWindow::static_type()) {
                strip.set_visible(shows);
            }
        }
        let titles = self.tab_titles();
        let looked = self.looked_at();
        for ((_, tab), label) in self.inner.labels.borrow().iter() {
            if Some(*tab) == looked {
                label.add_css_class("drift-tab-looked");
            } else {
                label.remove_css_class("drift-tab-looked");
            }
            if flow_console::is_console(*tab) {
                label.set_text(flow_console::TITLE);
                continue;
            }
            if let Some(source) = self.source_of(*tab) {
                let name = self
                    .info(source)
                    .and_then(|info| info.get("name").and_then(Value::as_str).map(str::to_owned))
                    .unwrap_or_else(|| "Untitled".to_owned());
                label.set_text(&markdown::title(&name));
                continue;
            }
            let Some(info) = self.info(*tab) else {
                continue;
            };
            let name = titles.get(tab).map_or_else(
                || {
                    info.get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("Untitled")
                },
                String::as_str,
            );
            let dirty = info.get("dirty").and_then(Value::as_bool).unwrap_or(false);
            label.set_text(&if dirty {
                format!("{name} \u{2022}")
            } else {
                name.to_owned()
            });
        }

        // Panes without the keyboard fade, while the window is split.
        let split = {
            let tabs = self.inner.tabs.borrow();
            tabs.layout().panes().len() > 1 && tabs.layout().zoomed().is_none()
        };
        for ((pane, _), shown) in self.inner.shown.borrow().iter() {
            shown.editor.set_faded(split && *pane != focus);
        }
        let opacity = crate::config::unfocused_pane_opacity();
        for (pane, view) in self.inner.console_views.borrow().iter() {
            view.set_opacity(if split && *pane != focus {
                opacity
            } else {
                1.0
            });
        }
        for ((pane, _), view) in self.inner.preview_views.borrow().iter() {
            view.scroller.set_opacity(if split && *pane != focus {
                opacity
            } else {
                1.0
            });
        }
        let several = self.document_count() > 1;
        if let Some(action) = self
            .window
            .lookup_action(&commands::action_name("tab.to_new_window"))
            .and_downcast::<gio::SimpleAction>()
        {
            action.set_enabled(several);
        }
        if let Some(action) = self
            .window
            .lookup_action(&commands::action_name("code.restart_servers"))
            .and_downcast::<gio::SimpleAction>()
        {
            action.set_enabled(crate::lsp::can_restart());
        }

        crate::session::book();
        let Some(editor) = self.editor() else {
            return;
        };
        self.inner.current.replace(Some(editor.clone()));
        self.inner.find.follow_document();
        self.note_folder_in_front();
        let Some(info) = self.info(editor.doc()) else {
            return;
        };
        let name = info
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Untitled");
        let dirty = info.get("dirty").and_then(Value::as_bool).unwrap_or(false);
        let parent = info
            .get("path")
            .and_then(Value::as_str)
            .and_then(|path| Path::new(path).parent());
        // Inside the window's folder, the file's place in it; else its
        // folder from home.
        let folders = self.search_folders();
        let folder = match parent {
            Some(parent) => folders
                .iter()
                .find_map(|(_, root, name)| {
                    let rest = parent.strip_prefix(root).ok()?;
                    Some(if rest.as_os_str().is_empty() {
                        name.clone()
                    } else {
                        format!("{name}/{}", rest.display())
                    })
                })
                .unwrap_or_else(|| home_relative(parent)),
            None => folders
                .iter()
                .map(|(_, _, name)| name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        };
        let title = &self.inner.title;
        title.set_title(&if dirty {
            format!("{name} \u{2022}")
        } else {
            name.to_owned()
        });
        title.set_subtitle(&folder);
        self.window.set_title(Some(&format!("{name} - drift")));
        let has_folder =
            self.inner.folder.borrow().is_some() || info.get("path").is_some_and(Value::is_string);
        if let Some(action) = self
            .window
            .lookup_action("go.file")
            .and_downcast::<gio::SimpleAction>()
        {
            action.set_enabled(has_folder);
        }
        self.enable_folder_actions();
        let on_folder = self.inner.search.borrow().is_some();
        let undoable = self
            .inner
            .search
            .borrow()
            .as_ref()
            .is_some_and(SearchPanel::can_undo);
        if let Some(action) = self
            .window
            .lookup_action(&commands::action_name("find.undo_replace_in_files"))
            .and_downcast::<gio::SimpleAction>()
        {
            action.set_enabled(undoable);
        }
        for name in ["find.in-files", "view.files"] {
            if let Some(action) = self
                .window
                .lookup_action(name)
                .and_downcast::<gio::SimpleAction>()
            {
                action.set_enabled(on_folder);
            }
        }
        let (line, column) = editor.caret();
        self.caret_now((editor.doc(), line, u64::from(column)));
        crate::control::caret(
            editor.doc(),
            info.get("path").and_then(Value::as_str).map(str::to_owned),
            line,
            u64::from(column),
        );
        let problems = crate::lsp::summary(&self.inner.engine, editor.doc());
        let path = info.get("path").and_then(Value::as_str).map(PathBuf::from);
        let git = self
            .inner
            .sidebar
            .borrow()
            .as_ref()
            .and_then(|sidebar| sidebar.git_summary(path.as_deref()));
        self.inner.status.set_text(&drift_shell::status_line::rest(
            &problems,
            // The pane's own carets and selection.
            &drift_shell::status_line::document(
                &self
                    .engine()
                    .run("doc.info", json!({ "view": editor.view() }))
                    .unwrap_or_else(|_| info.clone()),
            ),
            git.as_deref(),
        ));
        self.follow_caret(&editor, &info);
    }

    /// Brings the breadcrumbs and the outline up to the caret of `editor`,
    /// the editor in front, `info` being what its document says of itself.
    pub(crate) fn follow_caret(&self, editor: &EditorView, info: &Value) {
        let root = self.workspace_opened().map(|(_, root)| root);
        self.inner
            .crumbs
            .follow(self, editor, info, root.as_deref());
        if let Some(page) = self.inner.outline.borrow().as_ref() {
            let (asked, symbols) = self.inner.crumbs.outline();
            let (line, column) = editor.caret();
            page.follow(
                asked,
                &symbols,
                drift_shell::outline::Spot {
                    line,
                    column: u64::from(column),
                },
            );
        }
    }

    /// Draws the chrome of the window's own drawing again: the theme or
    /// the font size changed.
    pub(crate) fn restyle(&self) {
        self.inner.crumbs.redraw();
    }

    /// The window's task panel.
    pub(crate) fn task_panel(&self) -> crate::tasks::TaskPanel {
        self.inner.task_panel.clone()
    }

    /// Shows the task panel under the panes, a third of the window high,
    /// or puts it away and gives the editor the keyboard back.
    fn show_task_panel(&self, show: bool) {
        let panel = self.inner.task_panel.widget();
        if show == panel.is_visible() {
            return;
        }
        panel.set_visible(show);
        if show {
            let height = self.inner.task_split.height();
            if height > 0 {
                self.inner.task_split.set_position(height * 2 / 3);
            }
        } else {
            self.grab_focus();
        }
    }

    // MARK: Commands

    /// The window's commands, each an action named after it
    /// (`commands::action_name`), which the palette offers and
    /// `keys.toml` gives keys.
    fn add_actions(&self) {
        crate::lsp::add_actions(self);
        crate::navigate::add_actions(self);
        let window = &self.window;
        let add = |command: &str, run: Box<dyn Fn(&Self)>| {
            let action = gio::SimpleAction::new(&commands::action_name(command), None);
            let this = self.clone();
            action.connect_activate(move |_, _| run(&this));
            window.add_action(&action);
        };
        add("file.save", Box::new(|this| this.save(false)));
        add("file.save_as", Box::new(|this| this.save(true)));
        add("file.new_tab", Box::new(Self::new_tab));
        add("file.close", Box::new(Self::close));
        add("file.close_window", Box::new(|this| this.window.close()));
        add(
            "file.close_tab",
            Box::new(|this| {
                let (pane, doc) = {
                    let tabs = this.inner.tabs.borrow();
                    (tabs.focus(), tabs.current())
                };
                if let Some(doc) = doc {
                    this.close_tab(pane, doc);
                }
            }),
        );
        add(
            "pane.split_right",
            Box::new(|this| this.split(Direction::Right)),
        );
        add(
            "pane.split_down",
            Box::new(|this| this.split(Direction::Down)),
        );
        for (command, direction) in [
            ("pane.focus_left", Direction::Left),
            ("pane.focus_right", Direction::Right),
            ("pane.focus_up", Direction::Up),
            ("pane.focus_down", Direction::Down),
        ] {
            add(
                command,
                Box::new(move |this| {
                    let moved = this
                        .inner
                        .tabs
                        .borrow_mut()
                        .focus_toward(direction)
                        .is_some();
                    if moved {
                        this.update();
                        this.grab_focus();
                    }
                }),
            );
        }
        for id in drift_shell::commands::context_ids("tab").filter(|id| !id.is_empty()) {
            add(
                id,
                Box::new(move |this| {
                    let current = this.inner.tabs.borrow().current();
                    if let Some(doc) = current {
                        this.tab_action(doc, id);
                    }
                }),
            );
        }
        add(
            "go.context_menu",
            Box::new(|this| {
                if let Some(sidebar) = this
                    .inner
                    .sidebar
                    .borrow()
                    .as_ref()
                    .filter(|s| s.has_keyboard())
                {
                    sidebar.keyboard_menu();
                } else if let Some(editor) = this.editor() {
                    crate::menus::keyboard(this, &editor);
                }
            }),
        );
        add(
            "tab.next",
            Box::new(|this| {
                this.inner.tabs.borrow_mut().step(1);
                this.render();
            }),
        );
        add(
            "tab.previous",
            Box::new(|this| {
                this.inner.tabs.borrow_mut().step(-1);
                this.render();
            }),
        );
        for (command, direction) in [
            ("pane.divider_left", Direction::Left),
            ("pane.divider_right", Direction::Right),
            ("pane.divider_up", Direction::Up),
            ("pane.divider_down", Direction::Down),
        ] {
            add(command, Box::new(move |this| this.move_divider(direction)));
        }
        add("pin.add", Box::new(Self::pin));
        add("task.run", Box::new(crate::tasks::show_run_task));
        add(
            "task.stop",
            Box::new(|this| {
                if !this.inner.task_panel.stop_one() {
                    this.say_briefly("No task is running");
                }
            }),
        );
        add(
            "pin.clear",
            Box::new(|this| {
                let engine = this.engine();
                let listed = engine.run("highlight.list", json!({}));
                for pin in listed.map(|listed| pins::read(&listed)).unwrap_or_default() {
                    let _ = engine.run("highlight.clear", json!({ "slot": pin.slot }));
                }
                pins_changed();
            }),
        );
        add(
            "tab.to_new_window",
            Box::new(|this| {
                let (pane, tab) = {
                    let tabs = this.inner.tabs.borrow();
                    (tabs.focus(), tabs.current())
                };
                if let Some(tab) = tab {
                    this.to_new_window(pane, tab);
                }
            }),
        );
        add(
            "pane.zoom",
            Box::new(|this| {
                this.inner.tabs.borrow_mut().toggle_zoom();
                this.render();
            }),
        );
        add(
            "pane.equalize",
            Box::new(|this| {
                this.inner.tabs.borrow_mut().equalize();
                this.render();
            }),
        );

        // What a text field does with the keyboard in it (the find bar's,
        // a picker's), since a window's keys come before its widgets'.
        for (command, field) in [
            ("edit.undo", "text.undo"),
            ("edit.redo", "text.redo"),
            ("edit.select_all", "selection.select-all"),
            ("edit.cut", "clipboard.cut"),
            ("edit.copy", "clipboard.copy"),
            ("edit.paste", "clipboard.paste"),
        ] {
            add(
                command,
                Box::new(move |this| {
                    if let Some(focus) = this.field() {
                        let _ = focus.activate_action(field, None);
                        return;
                    }
                    let Some(editor) = this.editor() else {
                        return;
                    };
                    match command {
                        "edit.cut" => editor.cut(),
                        "edit.copy" => {
                            editor.copy();
                        }
                        "edit.paste" => editor.paste(),
                        "edit.select_all" => {
                            let _ = editor.command("cursor.select_all", json!({}));
                        }
                        _ => {
                            let _ = editor.command(command, json!({}));
                        }
                    }
                }),
            );
        }
        // What the editor does, run in the pane with the keyboard.
        for (command, engine) in [
            ("edit.toggle_comment", "edit.toggle_comment"),
            (
                "selection.select_next_occurrence",
                "cursor.select_next_occurrence",
            ),
            ("view.fold", "fold.at"),
            ("view.unfold", "fold.open"),
            ("view.fold_all", "fold.all"),
            ("view.unfold_all", "fold.none"),
            ("selection.expand", "selection.expand"),
            ("selection.shrink", "selection.shrink"),
        ] {
            add(
                command,
                Box::new(move |this| {
                    if let Some(editor) = this.editor() {
                        let _ = editor.command(engine, json!({}));
                    }
                }),
            );
        }
        for (command, points) in [
            ("view.increase_font_size", Some(1.0)),
            ("view.decrease_font_size", Some(-1.0)),
            ("view.reset_font_size", None),
        ] {
            add(
                command,
                Box::new(move |_| {
                    crate::editor::font_size(points);
                }),
            );
        }
        for (command, direction) in [
            ("selection.add_cursor_above", -1),
            ("selection.add_cursor_below", 1),
        ] {
            add(
                command,
                Box::new(move |this| {
                    if let Some(editor) = this.editor() {
                        let _ = editor
                            .command("cursor.add_vertically", json!({ "direction": direction }));
                    }
                }),
            );
        }
        add(
            "go.command_palette",
            Box::new(|this| {
                if let Some(keys) = keys::shared() {
                    palette::command_palette(this, &keys);
                }
            }),
        );
        let weak = self.downgrade();
        self.inner.activity.connect_clicked(move |_| {
            if let Some(host) = weak.upgrade() {
                host.show_activity();
            }
        });
        add("go.activity", Box::new(Self::show_activity));
        add("go.file", Box::new(palette::file_finder));
        add("view.markdown_preview", Box::new(Self::toggle_preview));
        add(
            "view.sidebar",
            Box::new(|this| {
                if this.inner.sidebar.borrow().is_some() {
                    let split = &this.inner.split;
                    split.set_show_sidebar(!split.shows_sidebar());
                }
            }),
        );
        add("find.in_files", Box::new(Self::find_in_files));
        add("file.add_folder", Box::new(Self::choose_folder_to_add));
        add("file.remove_folder", Box::new(Self::remove_folder_chosen));
        add("file.close_folder", Box::new(Self::close_folder));
        self.add_tree_actions();
        self.add_feature_actions();
        add(
            "find.undo_replace_in_files",
            Box::new(|this| {
                let search = this.inner.search.borrow().clone();
                if let Some(search) = search {
                    search.undo();
                }
            }),
        );
        add("view.language", Box::new(palette::set_language));
        add("view.files", Box::new(Self::show_files));
        let this = self.clone();
        self.window.connect_destroy(move |_| {
            this.inner.closed.set(true);
            this.inner.chat.discard();
            crate::session::book();
            if let Some(search) = this.inner.search.take() {
                search.close();
            }
            if let Some(sidebar) = this.inner.sidebar.take() {
                sidebar.close();
            }
            this.inner.flows.close(&this.engine());
            if let Some(view) = this.inner.git_view.take() {
                view.destroy();
            }
        });
        crate::gitcmds::add_actions(self);

        for (command, run) in [
            (
                "find.show",
                (|bar: &FindBar| bar.show(false)) as fn(&FindBar),
            ),
            ("find.replace", |bar| bar.show(true)),
            ("find.next", |bar| bar.look(false, false)),
            ("find.previous", |bar| bar.look(true, false)),
            ("find.use_selection", FindBar::use_selection),
            ("find.in_selection", FindBar::in_selection),
        ] {
            let action = gio::SimpleAction::new(&commands::action_name(command), None);
            let this = self.clone();
            action.connect_activate(move |_, _| run(&this.inner.find));
            self.window.add_action(&action);
        }

        // A window starts as editor.soft_wrap says (docs/config.md); the
        // action then switches this window alone, every pane of it.
        let wraps = crate::config::loaded().settings.soft_wrap;
        self.inner.wrap.set(wraps);
        let wrap = gio::SimpleAction::new_stateful("view.soft-wrap", None, &wraps.to_variant());
        let this = self.clone();
        wrap.connect_activate(move |action, _| {
            let on = !this.inner.wrap.get();
            action.set_state(&on.to_variant());
            this.inner.wrap.set(on);
            for shown in this.inner.shown.borrow().values() {
                shown.editor.set_wrap(on);
            }
        });
        self.window.add_action(&wrap);

        let this = self.clone();
        self.window
            .connect_close_request(move |_| this.close_request());
        for property in ["default-width", "default-height", "maximized"] {
            self.window
                .connect_notify_local(Some(property), |_, _| crate::session::book());
        }
    }

    // MARK: The session

    /// What the window is, as a session keeps it. A document that was never
    /// saved is kept as the draft `draft_of` names for it, or left out if
    /// it names none (an empty one); a Markdown preview is not kept.
    pub(crate) fn session_state(
        &self,
        draft_of: &mut dyn FnMut(Doc) -> Option<String>,
    ) -> session::Window {
        let tabs = self.inner.tabs.borrow().clone();
        let mut kept = Vec::new();
        let mut index: HashMap<Doc, usize> = HashMap::new();
        for &doc in tabs.order() {
            if markdown::is_preview_number(doc) {
                continue;
            }
            let tab = match self.path_of(doc) {
                Some(path) => session::Tab::Path(path.to_string_lossy().into_owned()),
                None => match draft_of(doc) {
                    Some(name) => session::Tab::Draft(name),
                    None => continue,
                },
            };
            index.insert(doc, kept.len());
            kept.push(tab);
        }
        let shown = self.inner.shown.borrow();
        let panes = tabs
            .layout()
            .panes()
            .into_iter()
            .map(|pane| {
                let held: Vec<Doc> = tabs.tabs(pane);
                let showing = tabs
                    .showing(pane)
                    .map(|tab| self.document_of(tab))
                    .and_then(|doc| index.get(&doc).copied())
                    .unwrap_or(0);
                let places = held
                    .iter()
                    .filter_map(|doc| {
                        let tab = *index.get(doc)?;
                        let shown = shown.get(&(pane, *doc))?;
                        Some(place_of(&shown.editor, &shown.scroller, tab))
                    })
                    .collect();
                session::PaneState {
                    pane,
                    tabs: held
                        .iter()
                        .filter_map(|doc| index.get(doc).copied())
                        .collect(),
                    showing,
                    places,
                }
            })
            .collect();
        let search = self.inner.search.borrow().as_ref().map(SearchPanel::fields);
        let folder = self.folder();
        let folders: Vec<session::Folder> = self
            .folders()
            .into_iter()
            .zip(self.expanded_folders())
            .map(|(path, open)| session::Folder {
                path: path.to_string_lossy().into_owned(),
                open,
            })
            .collect();
        let mut state = session::Window {
            tabs: kept,
            layout: tabs.layout().root().clone(),
            panes,
            focus: tabs.focus(),
            width: self.window.default_width(),
            height: self.window.default_height(),
            maximized: self.window.is_maximized(),
            wrap: self.inner.wrap.get(),
            side: folder
                .as_ref()
                .and_then(|_| self.inner.side.shown())
                .map(|page| page.name().to_owned()),
            side_shown: folder.is_some() && self.inner.split.shows_sidebar(),
            folder: None,
            folders: Vec::new(),
            tree_open: Vec::new(),
            side_width: folder.is_some().then(|| f64::from(self.sidebar_width())),
            assistant_width: self.chat().remember(),
            panel_widths: {
                let mut widths = self.inner.split.dragged();
                widths.remove(Page::Files.name());
                widths
            },
            search: search.filter(|search| !search.pattern.is_empty()),
            jumps: Some(crate::navigate::jumps(self)).filter(|jumps| !jumps.places().is_empty()),
        };
        state.set_folders(folders);
        state
    }

    /// What the search panel looked for, oldest first.
    pub(crate) fn search_history(&self) -> Vec<String> {
        self.inner
            .search
            .borrow()
            .as_ref()
            .map(SearchPanel::history)
            .unwrap_or_default()
    }

    /// Puts the window back as `saved` kept it. `docs` are its tabs'
    /// documents, opened, by their place in `saved.tabs` (`None` for one
    /// that could not be); the window was made on the first of them.
    /// `icons` is the folder of the tree's pictures.
    pub(crate) fn bring_back(
        &self,
        saved: &session::Window,
        docs: &[Option<Value>],
        icons: &Path,
        history: &[String],
    ) {
        if saved.width > 0 && saved.height > 0 {
            self.window.set_default_size(saved.width, saved.height);
        }
        if saved.maximized {
            self.window.maximize();
        }
        if saved.wrap != self.inner.wrap.get() {
            gio::prelude::ActionGroupExt::activate_action(
                &self.window,
                &commands::action_name("view.soft_wrap"),
                None,
            );
        }
        let by_index: HashMap<usize, Doc> = docs
            .iter()
            .enumerate()
            .filter_map(|(index, doc)| {
                let doc = doc.as_ref()?;
                let (id, view) = ids(doc);
                self.inner.first_views.borrow_mut().insert(id, view);
                Some((index, id))
            })
            .collect();
        let order: Vec<Doc> = (0..docs.len())
            .filter_map(|index| by_index.get(&index).copied())
            .collect();
        let held = saved
            .panes
            .iter()
            .map(|pane| {
                let tabs = pane
                    .tabs
                    .iter()
                    .filter_map(|tab| by_index.get(tab).copied())
                    .collect();
                (pane.pane, tabs)
            })
            .collect();
        let showing = saved
            .panes
            .iter()
            .filter_map(|pane| Some((pane.pane, *by_index.get(&pane.showing)?)))
            .collect();
        if let Some(tabs) =
            WindowTabs::restored(saved.pane_layout(), order, held, showing, saved.focus)
        {
            self.inner.tabs.replace(tabs);
        }
        self.render();
        // Where each pane was in each document.
        let mut scrolls = Vec::new();
        for state in &saved.panes {
            for place in &state.places {
                let Some(doc) = by_index.get(&place.tab) else {
                    continue;
                };
                let shown = self.inner.shown.borrow();
                let Some(shown) = shown.get(&(state.pane, *doc)) else {
                    continue;
                };
                let editor = &shown.editor;
                for line in &place.folds {
                    let _ = editor.command("fold.toggle", json!({ "line": line }));
                }
                let _ = editor.command(
                    "cursor.set",
                    json!({ "line": place.caret.line, "column": place.caret.column }),
                );
                scrolls.push((shown.scroller.vadjustment(), place.scroll));
            }
        }
        // Once the panes have their sizes.
        glib::idle_add_local_once(move || {
            for (adjustment, value) in scrolls {
                adjustment.set_value(value);
            }
        });
        // A feature's panel needs no folder, so these come back with or
        // without one.
        self.chat().restore(saved.assistant_width);
        for (page, width) in &saved.panel_widths {
            #[allow(clippy::cast_possible_truncation, reason = "kept within 120..600")]
            self.inner.split.set_width_of(page, width.round() as i32);
        }
        let folders = saved.all_folders();
        if !folders.is_empty() {
            self.bring_back_folders(&folders, icons);
            if let Some(width) = saved.side_width {
                // Points from the session, whole pixels here.
                #[allow(clippy::cast_possible_truncation, reason = "kept within 120..600")]
                self.set_sidebar_width(width.round() as i32);
            }
            if let Some(search) = self.inner.search.borrow().as_ref() {
                search.set_history(history);
                if let Some(fields) = &saved.search {
                    search.set_fields(fields);
                }
            }
            if let Some(page) = Page::ALL
                .into_iter()
                .find(|page| Some(page.name()) == saved.side.as_deref())
                && self.inner.side.has(page)
            {
                self.inner.side.show(page);
            }
            self.inner.split.set_show_sidebar(saved.side_shown);
        }
        if let Some(jumps) = &saved.jumps {
            crate::navigate::set_jumps(self, jumps);
        }
        self.update();
    }

    // MARK: Pins

    /// Pin Selection: what is selected on one line, as it is written; or,
    /// with the keyboard in the find bar or the search panel, what that is
    /// looking for. With nothing selected, whichever of the two is up.
    /// Nothing with nothing to pin, or when all eight are taken.
    fn pin(&self) {
        let focus = GtkWindowExt::focus(&self.window);
        let find = self.inner.find.looking_for();
        let search = self
            .inner
            .search
            .borrow()
            .as_ref()
            .filter(|panel| panel.widget().is_mapped())
            .and_then(SearchPanel::looking_for);
        let in_find = focus
            .as_ref()
            .is_some_and(|focus| self.inner.find.holds(focus));
        let in_search = focus.as_ref().is_some_and(|focus| {
            self.inner
                .search
                .borrow()
                .as_ref()
                .is_some_and(|panel| panel.holds(focus))
        });
        let selected = self
            .editor()
            .map(|editor| editor.selected_text())
            .filter(|text| !text.is_empty() && !text.contains('\n'))
            .map(|text| pins::Query::text(&text));
        let query = match (in_find, in_search) {
            (true, _) if find.is_some() => find,
            (_, true) if search.is_some() => search,
            _ => selected.or(find).or(search),
        };
        let Some(query) = query else {
            self.window.error_bell();
            return;
        };
        let engine = self.engine();
        let pinned = engine
            .run("highlight.list", json!({}))
            .map(|listed| pins::read(&listed))
            .unwrap_or_default();
        let Some(slot) = pins::slot_for(&pinned, &query) else {
            self.window.error_bell();
            return;
        };
        // A pattern that is not one is not pinned.
        if engine.run("highlight.set", query.args(slot)).is_err() {
            self.window.error_bell();
        }
        pins_changed();
    }

    /// Draws the pins' chips again, from what the engine has pinned.
    fn show_pins(&self) {
        let row = &self.inner.pins;
        while let Some(chip) = row.first_child() {
            row.remove(&chip);
        }
        let pinned = self
            .engine()
            .run("highlight.list", json!({}))
            .map(|listed| pins::read(&listed))
            .unwrap_or_default();
        row.set_visible(!pinned.is_empty());
        for pin in pinned {
            let chip = gtk::Button::with_label(&pins::chip_text(&pin.query.pattern));
            chip.add_css_class("drift-pin");
            chip.add_css_class(&format!("drift-pin-{}", pin.slot));
            chip.set_tooltip_text(Some(&format!(
                "Pinned: {}\nClick to let go of it.",
                pin.query.pattern
            )));
            let engine = self.engine();
            let slot = pin.slot;
            chip.connect_clicked(move |_| {
                let _ = engine.run("highlight.clear", json!({ "slot": slot }));
                pins_changed();
            });
            row.append(&chip);
        }
    }

    // MARK: Dragging tabs

    /// How many documents the window has: a Markdown preview counts as its
    /// file.
    fn document_count(&self) -> usize {
        let order: Vec<Doc> = self.inner.tabs.borrow().order().to_vec();
        let mut docs: Vec<Doc> = order.iter().map(|tab| self.document_of(*tab)).collect();
        docs.sort_unstable();
        docs.dedup();
        docs.len()
    }

    /// Lets `tab`, the widget of `doc` in `pane`'s bar, be dragged: along
    /// the bar, to another pane's bar or edge, to another window's, or out
    /// of every window, where it becomes a window of its own.
    fn drag_from(&self, tab: &gtk::Box, pane: Pane, doc: Doc) {
        let source = gtk::DragSource::new();
        source.set_actions(gtk::gdk::DragAction::MOVE);
        // Before the name's button, which would take the press as a click.
        source.set_propagation_phase(gtk::PropagationPhase::Capture);
        let scope = self.inner.scope;
        source.connect_prepare(move |_, _, _| {
            Some(gtk::gdk::ContentProvider::for_value(
                &TabDrag {
                    scope,
                    pane,
                    tab: doc,
                }
                .to_value(),
            ))
        });
        let picture = tab.downgrade();
        source.connect_drag_begin(move |source, _| {
            if let Some(tab) = picture.upgrade() {
                source.set_icon(Some(&gtk::WidgetPaintable::new(Some(&tab))), 12, 12);
            }
        });
        // Let go of where nothing takes it: a window of its own, as on the
        // Mac. After the drag is over, since the bar it came from is drawn
        // again.
        source.connect_drag_cancel(move |_, _, reason| {
            if reason == gtk::gdk::DragCancelReason::NoTarget {
                glib::idle_add_local_once(move || {
                    if let Some(window) = by_scope(scope) {
                        window.to_new_window(pane, doc);
                    }
                });
                return true;
            }
            false
        });
        tab.add_controller(source);
    }

    /// Takes tabs let go of over `pane`'s bar (`strip` scrolls `bar`), in
    /// the gap between the tabs nearest the pointer.
    fn take_drops_on_bar(&self, strip: &gtk::ScrolledWindow, bar: &gtk::Box, pane: Pane) {
        let target = gtk::DropTarget::new(TabDrag::static_type(), gtk::gdk::DragAction::MOVE);
        let mark = bar.downgrade();
        let scroll = strip.hadjustment();
        let gap_at = move |x: f64| -> Option<(usize, gtk::Box)> {
            let bar = mark.upgrade()?;
            let x = x + scroll.value();
            let tabs: Vec<gtk::Widget> = children(bar.upcast_ref());
            let gap = tabs
                .iter()
                .filter(|tab| {
                    tab.compute_bounds(&bar)
                        .is_some_and(|bounds| f64::from(bounds.x() + bounds.width() / 2.0) < x)
                })
                .count();
            Some((gap, bar))
        };
        let show = gap_at.clone();
        target.connect_motion(move |_, x, _| {
            if let Some((gap, bar)) = show(x) {
                mark_gap(&bar, Some(gap));
            }
            gtk::gdk::DragAction::MOVE
        });
        let clear = bar.downgrade();
        target.connect_leave(move |_| {
            if let Some(bar) = clear.upgrade() {
                mark_gap(&bar, None);
            }
        });
        let this = self.clone();
        target.connect_drop(move |_, value, x, _| {
            let Ok(drag) = value.get::<TabDrag>() else {
                return false;
            };
            let Some((gap, bar)) = gap_at(x) else {
                return false;
            };
            mark_gap(&bar, None);
            let this = this.clone();
            // After the drag is over: the bars are drawn again.
            glib::idle_add_local_once(move || this.take_drop(drag, pane, Spot::Gap(gap)));
            true
        });
        strip.add_controller(target);
    }

    /// Takes tabs let go of near an edge of `pane` (`column`, under its bar
    /// `strip`): a pane is made on that side for the tab. Over the middle
    /// of a pane nothing takes it, and it becomes a window of its own, as
    /// on the Mac.
    fn take_drops_at_edges(&self, column: &gtk::Box, strip: &gtk::ScrolledWindow, pane: Pane) {
        let target = gtk::DropTarget::new(TabDrag::static_type(), gtk::gdk::DragAction::MOVE);
        target.set_preload(true);
        let bar = strip.downgrade();
        let area = column.downgrade();
        let this = self.clone();
        let edge_at = move |value: Option<&glib::Value>, x: f64, y: f64| -> Option<Direction> {
            let column = area.upgrade()?;
            let top = bar.upgrade().map_or(0.0, |bar| f64::from(bar.height()));
            let width = f64::from(column.width());
            let height = f64::from(column.height()) - top;
            let y = y - top;
            if y < 0.0 || width <= 0.0 || height <= 0.0 {
                return None;
            }
            let near = [
                (x / width, Direction::Left),
                ((width - x) / width, Direction::Right),
                (y / height, Direction::Up),
                ((height - y) / height, Direction::Down),
            ]
            .into_iter()
            .filter(|(share, _)| *share < 0.25)
            .min_by(|a, b| a.0.total_cmp(&b.0))?
            .1;
            // A pane's only tab cannot be split off from its own pane.
            if let Some(drag) = value.and_then(|value| value.get::<TabDrag>().ok())
                && drag.scope == this.inner.scope
                && drag.pane == pane
                && this.inner.tabs.borrow().tabs(pane).len() < 2
            {
                return None;
            }
            Some(near)
        };
        let show = edge_at.clone();
        let marked = column.downgrade();
        target.connect_motion(move |target, x, y| {
            let edge = show(target.value().as_ref(), x, y);
            if let Some(column) = marked.upgrade() {
                mark_edge(&column, edge);
            }
            if edge.is_some() {
                gtk::gdk::DragAction::MOVE
            } else {
                gtk::gdk::DragAction::empty()
            }
        });
        let cleared = column.downgrade();
        target.connect_leave(move |_| {
            if let Some(column) = cleared.upgrade() {
                mark_edge(&column, None);
            }
        });
        let this = self.clone();
        let dropped = column.downgrade();
        target.connect_drop(move |_, value, x, y| {
            if let Some(column) = dropped.upgrade() {
                mark_edge(&column, None);
            }
            let Some(edge) = edge_at(Some(value), x, y) else {
                return false;
            };
            let Ok(drag) = value.get::<TabDrag>() else {
                return false;
            };
            let this = this.clone();
            glib::idle_add_local_once(move || this.take_drop(drag, pane, Spot::Edge(edge)));
            true
        });
        column.add_controller(target);
    }

    /// Puts the dragged tab where it was let go of: in this window, or
    /// brought from the window it was in.
    fn take_drop(&self, drag: TabDrag, pane: Pane, spot: Spot) {
        if drag.scope == self.inner.scope {
            self.move_here(drag.pane, drag.tab, pane, spot);
            return;
        }
        let Some(source) = by_scope(drag.scope) else {
            return;
        };
        if !self.inner.tabs.borrow().layout().contains(pane) {
            return;
        }
        if let Some(carried) = source.hand_over(drag.pane, drag.tab) {
            self.adopt(carried, pane, spot);
            self.window.present();
        }
    }

    /// Moves `tab` from the pane `from` to `pane` of this window, its
    /// editor with it.
    fn move_here(&self, from: Pane, tab: Doc, pane: Pane, spot: Spot) {
        // Moving it was choosing it: it stays.
        self.keep_looked_at(tab);
        let to = {
            let mut tabs = self.inner.tabs.borrow_mut();
            match spot {
                Spot::Gap(gap) => {
                    let had = tabs.holders(tab).contains(&pane);
                    if !tabs.move_tab(tab, from, pane, gap) {
                        return;
                    }
                    (!had && from != pane).then_some(pane)
                }
                Spot::Edge(direction) => match tabs.split_move(tab, from, pane, direction) {
                    Some(new) => Some(new),
                    None => return,
                },
            }
        };
        if let Some(to) = to {
            // The editor goes with the tab, carets, folds, scroll and all.
            let mut shown = self.inner.shown.borrow_mut();
            if !shown.contains_key(&(to, tab))
                && let Some(moving) = shown.remove(&(from, tab))
            {
                shown.insert((to, tab), moving);
            }
        }
        self.render();
    }

    /// Lets go of `tab` (in `pane`), which another window is taking: its
    /// document leaves this window, with the view `pane` had of it. A
    /// Markdown preview takes its file along. The window closes if it has
    /// nothing left.
    fn hand_over(&self, pane: Pane, tab: Doc) -> Option<Carried> {
        self.keep_looked_at(tab);
        let preview = markdown::is_preview_number(tab);
        let doc = self.document_of(tab);
        let first = *self.inner.first_views.borrow().get(&doc)?;
        // The view the tab was dragged from, or for a preview its file's.
        let (view, scroll) = {
            let tabs = self.inner.tabs.borrow();
            let shown = self.inner.shown.borrow();
            let mut holders = tabs.holders(doc);
            holders.sort_by_key(|holder| (*holder != pane, tabs.showing(*holder) != Some(doc)));
            holders
                .into_iter()
                .find_map(|holder| shown.get(&(holder, doc)))
                .map_or((None, 0.0), |shown| {
                    (Some(shown.view), shown.scroller.vadjustment().value())
                })
        };
        // Its previews close here.
        let previews: Vec<Doc> = self
            .inner
            .previews
            .borrow()
            .values()
            .filter(|preview| preview.source == doc)
            .map(|preview| preview.id)
            .collect();
        for preview in previews {
            self.inner.tabs.borrow_mut().take(preview);
            self.drop_preview(preview);
        }
        let closed = self.inner.tabs.borrow_mut().take(doc);
        let gone: Vec<(Pane, Doc)> = self
            .inner
            .shown
            .borrow()
            .keys()
            .filter(|(_, shown)| *shown == doc)
            .copied()
            .collect();
        for key in gone {
            if let Some(shown) = self.inner.shown.borrow_mut().remove(&key) {
                detach(&shown.scroller);
                if shown.view != first && Some(shown.view) != view {
                    let _ = self
                        .engine()
                        .run("view.close", json!({ "view": shown.view }));
                }
            }
        }
        self.inner.first_views.borrow_mut().remove(&doc);
        self.inner.spare_views.borrow_mut().remove(&doc);
        if closed.window_empty || self.inner.tabs.borrow().order().is_empty() {
            self.inner.shown.borrow_mut().clear();
            self.window.destroy();
        } else {
            self.render();
        }
        Some(Carried {
            doc,
            first,
            view,
            scroll,
            preview,
        })
    }

    /// Takes in a document another window let go of (`hand_over`), where
    /// it was let go of: in gap `spot` of `pane`'s row, or at its edge.
    fn adopt(&self, carried: Carried, pane: Pane, spot: Spot) {
        let doc = carried.doc;
        self.inner
            .first_views
            .borrow_mut()
            .insert(doc, carried.first);
        if let Some(view) = carried.view.filter(|view| *view != carried.first) {
            self.inner.spare_views.borrow_mut().insert(doc, view);
        }
        {
            let mut tabs = self.inner.tabs.borrow_mut();
            match spot {
                Spot::Gap(gap) => {
                    tabs.insert(doc, pane, gap);
                }
                Spot::Edge(direction) => {
                    tabs.insert(doc, pane, 0);
                    tabs.split_move(doc, pane, pane, direction);
                }
            }
        }
        self.render();
        // Scrolled where it was, once it has its size.
        let this = self.clone();
        glib::idle_add_local_once(move || {
            let tabs = this.inner.tabs.borrow();
            let shown = this.inner.shown.borrow();
            if let Some(shown) = tabs
                .holders(doc)
                .into_iter()
                .find_map(|holder| shown.get(&(holder, doc)))
            {
                shown.scroller.vadjustment().set_value(carried.scroll);
            }
        });
        if carried.preview
            && let Some(preview) = self.open_preview(doc)
        {
            let holder = self.inner.tabs.borrow().holders(preview).first().copied();
            if let Some(holder) = holder
                && self.inner.tabs.borrow_mut().select(holder, preview)
            {
                self.render();
            }
        }
        crate::flow::opened(self);
    }

    /// Move Tab to New Window: `tab` (in `pane`) becomes a window of its
    /// own, on the same folder, as big as this one, with its unsaved text,
    /// undo, carets and scroll. Nothing while the window has one document:
    /// it has a window of its own already.
    fn to_new_window(&self, pane: Pane, tab: Doc) {
        if self.document_count() < 2 {
            return;
        }
        let Some(maker) = MAKER.with(|maker| maker.borrow().clone()) else {
            return;
        };
        let roots: Vec<_> = self
            .git_folders()
            .into_iter()
            .map(|(_, root)| root)
            .collect();
        let path = self.path(self.document_of(tab));
        let folder = match path {
            Some(file) => {
                drift_shell::window_folders::holding(&file, &roots).map(|i| roots[i].clone())
            }
            None => self.workspace_opened().map(|(_, root)| root),
        };
        let Some(fresh) = maker(folder.as_deref()) else {
            return;
        };
        fresh
            .window
            .set_default_size(self.window.width(), self.window.height());
        if fresh.inner.wrap.get() != self.inner.wrap.get() {
            gio::prelude::ActionGroupExt::activate_action(
                &fresh.window,
                &commands::action_name("view.soft_wrap"),
                None,
            );
        }
        let blank = fresh.inner.tabs.borrow().current();
        let Some(carried) = self.hand_over(pane, tab) else {
            fresh.window.destroy();
            return;
        };
        fresh.adopt(carried, 0, Spot::Gap(0));
        if let Some(blank) = blank {
            let holders = fresh.inner.tabs.borrow().holders(blank);
            for holder in holders {
                fresh.close_tab_now(holder, blank);
            }
        }
        fresh.window.present();
    }

    /// Move Divider Left, Right, Up, Down: the nearest divider across that
    /// way from the pane with the keyboard, by the Mac's step.
    fn move_divider(&self, direction: Direction) {
        let width = f64::from(self.inner.grid.width());
        let height = f64::from(self.inner.grid.height());
        let moved = self
            .inner
            .tabs
            .borrow_mut()
            .resize(direction, DIVIDER_STEP, width, height);
        if moved {
            self.render();
        }
    }

    // MARK: What Flow asks of a window

    /// The window's flows.
    pub(crate) fn flows(&self) -> Rc<crate::flow::Flows> {
        Rc::clone(&self.inner.flows)
    }

    pub(crate) fn writing_layer(&self) -> &gtk::Overlay {
        &self.inner.writing
    }

    pub(crate) fn chat(&self) -> &crate::chat::Dock {
        &self.inner.chat
    }

    /// The folder the window is on or has opened already, without opening
    /// one: what a check made by itself looks through.
    pub(crate) fn workspace_opened(&self) -> Option<(u64, PathBuf)> {
        self.inner.folder.borrow().clone()
    }

    /// Puts flow's `panel` down the side as its own page, and shows it; or,
    /// given none, the folder's tree again (or nothing, on a window with no
    /// folder).
    pub(crate) fn set_side(&self, panel: Option<&gtk::Widget>) {
        let split = &self.inner.split;
        match panel {
            Some(panel) => {
                if !self.inner.side.has(Page::Flows) {
                    self.inner.side.set(Page::Flows, panel);
                }
                self.inner.side.show(Page::Flows);
                split.set_show_sidebar(true);
                self.inner.sidebar_button.set_visible(true);
            }
            None if self.inner.sidebar.borrow().is_some() => self.inner.side.show(Page::Files),
            None => {
                split.set_show_sidebar(false);
                self.inner.sidebar_button.set_visible(false);
            }
        }
    }

    /// Whether flow's list is what is down the side now, and showing.
    pub(crate) fn side_is_flows(&self) -> bool {
        self.inner.split.shows_sidebar() && self.inner.side.shown() == Some(Page::Flows)
    }

    /// Calls `changed` when the side shows another page, or is shown or
    /// put away.
    pub(crate) fn connect_side_changed(&self, changed: impl Fn() + Clone + 'static) {
        let again = changed.clone();
        self.inner.side.connect_changed(changed);
        self.inner.split.connect_show_sidebar_notify(again);
    }

    /// The window's documents, each with its file if it has one.
    pub(crate) fn documents(&self) -> Vec<(Doc, Option<PathBuf>)> {
        let order: Vec<Doc> = self.inner.tabs.borrow().order().to_vec();
        order
            .into_iter()
            .map(|doc| (doc, self.path_of(doc)))
            .collect()
    }

    /// Draws every editor of the window again.
    pub(crate) fn redraw(&self) {
        self.redraw_editors();
    }

    /// A handle that does not keep the window alive.
    pub(crate) fn downgrade(&self) -> WeakWindow {
        WeakWindow {
            window: self.window.downgrade(),
            inner: Rc::downgrade(&self.inner),
        }
    }

    /// The documents git marks the lines of.
    pub(crate) fn tracked(&self) -> &RefCell<std::collections::HashSet<Doc>> {
        &self.inner.tracked
    }

    /// The folder whose repository the window listens to for marks.
    pub(crate) fn git_listening(&self) -> &RefCell<std::collections::HashSet<u64>> {
        &self.inner.git_listening
    }

    /// The file `doc` is, if it is one.
    pub(crate) fn path(&self, doc: Doc) -> Option<PathBuf> {
        self.path_of(doc)
    }

    /// Makes this a window opened for `drift --wait`: not kept in the
    /// session, and with no row of tabs for its one file.
    pub(crate) fn set_transient(&self) {
        self.inner.transient.set(true);
        self.render();
    }

    /// Whether this is a window opened for `drift --wait`.
    pub(crate) fn is_transient(&self) -> bool {
        self.inner.transient.get()
    }

    /// Whether the window has a folder open in the engine already.
    pub(crate) fn has_folder(&self) -> bool {
        self.inner.folder.borrow().is_some()
    }

    fn redraw_editors(&self) {
        for shown in self.inner.shown.borrow().values() {
            shown.editor.queue_draw();
        }
    }

    /// Shows the file at `path` with the caret at `line` and `column`, its
    /// line in sight; and gives the editor the keyboard if `focus`.
    pub(crate) fn go_to(&self, path: &Path, line: u64, column: u64, focus: bool) {
        if focus {
            crate::navigate::record(self);
        }
        self.open_file(path);
        let Some(editor) = self.editor() else {
            return;
        };
        if self.path_of(editor.doc()).as_deref() != Some(path) {
            return;
        }
        let _ = editor.command("cursor.set", json!({ "line": line, "column": column }));
        editor.scroll_to_caret();
        // A tab just made has no size yet: scroll again once it has one.
        let later = editor.clone();
        glib::idle_add_local_once(move || later.place_caret_line());
        if focus {
            editor.grab_focus();
        }
    }

    /// The text field that has the keyboard, if one has it: the find
    /// bar's, a picker's, or a Markdown preview's text, which copies and
    /// selects what it shows.
    fn field(&self) -> Option<gtk::Widget> {
        GtkWindowExt::focus(&self.window)
            .filter(|focus| focus.is::<gtk::Text>() || focus.is::<gtk::TextView>())
    }

    /// The file `doc` is, if it has one.
    fn path_of(&self, doc: Doc) -> Option<PathBuf> {
        self.info(doc)
            .and_then(|info| info.get("path").and_then(Value::as_str).map(PathBuf::from))
    }

    /// Shows the tab on the file `matches` takes, if the window has one, in
    /// the first pane that holds it. Its document.
    pub fn reveal(&self, matches: impl Fn(&Path) -> bool) -> Option<Doc> {
        let order: Vec<Doc> = self.inner.tabs.borrow().order().to_vec();
        let doc = order
            .into_iter()
            .find(|doc| self.path_of(*doc).is_some_and(|path| matches(&path)))?;
        let pane = *self.inner.tabs.borrow().holders(doc).first()?;
        self.inner.tabs.borrow_mut().select(pane, doc);
        self.render();
        Some(doc)
    }

    /// The folder the file finder looks through, opened in the engine if
    /// it is not yet: its number and its path. `None` while no tab is on
    /// a file.
    pub fn workspace(&self) -> Option<(u64, PathBuf)> {
        if let Some(open) = self.inner.folder.borrow().clone() {
            return Some(open);
        }
        let order: Vec<Doc> = self.inner.tabs.borrow().order().to_vec();
        let current = self.inner.tabs.borrow().current();
        let path = current
            .into_iter()
            .chain(order)
            .find_map(|doc| self.path_of(doc))?;
        let folder = drift_shell::places::project_folder(&path)?;
        let opened = self
            .engine()
            .run(
                "workspace.open",
                json!({ "path": folder.to_string_lossy() }),
            )
            .map_err(|failure| {
                crate::log::problem("a folder could not be opened", &failure.message);
            })
            .ok()?;
        let id = opened.get("id").and_then(Value::as_u64)?;
        let root = opened
            .get("root")
            .and_then(Value::as_str)
            .map_or(folder, PathBuf::from);
        self.inner.folder.replace(Some((id, root.clone())));
        Some((id, root))
    }

    /// Puts the window on the folder at `path`, in place of the one it was
    /// on, with the folder's tree down its left. `icons` is the folder the
    /// file pictures are in.
    pub fn open_folder(&self, path: &Path, icons: &Path) {
        // Every folder goes, which is worth asking about when there are
        // several (the Mac's question and words).
        if self.folders().len() > 1 {
            let (heading, body, go) = drift_shell::window_folders::CLOSE_FOLDERS;
            let alert = adw::AlertDialog::new(Some(heading), Some(body));
            alert.add_responses(&[("cancel", "Cancel"), ("open", go)]);
            alert.set_default_response(Some("open"));
            alert.set_close_response("cancel");
            let (this, path, icons) = (self.clone(), path.to_path_buf(), icons.to_path_buf());
            alert.connect_response(None, move |_, response| {
                if response == "open" {
                    this.open_folder_asked(&path, &icons);
                }
            });
            alert.present(Some(&self.window));
            return;
        }
        self.open_folder_asked(path, icons);
    }

    /// Open Folder, once a window of several folders has said yes.
    fn open_folder_asked(&self, path: &Path, icons: &Path) {
        // A task running in the folder going is asked about first.
        if self.inner.task_panel.running().is_some() && self.inner.folder.borrow().is_some() {
            let (path, icons) = (path.to_path_buf(), icons.to_path_buf());
            self.ask_to_stop_tasks(move |this| this.open_folder_now(&path, &icons));
            return;
        }
        self.open_folder_now(path, icons);
    }

    fn open_folder_now(&self, path: &Path, icons: &Path) {
        let sidebar = match Sidebar::open(&self.inner.engine, &crate::config::colors(), icons, path)
        {
            Ok(sidebar) => sidebar,
            Err(message) => {
                crate::log::problem("a folder could not be opened", &message);
                let alert =
                    adw::AlertDialog::new(Some("The folder could not be opened"), Some(&message));
                alert.add_response("ok", "OK");
                alert.present(Some(&self.window));
                return;
            }
        };
        if let Some(old) = self.inner.search.take() {
            old.close();
        }
        self.inner.chat.discard();
        if let Some(old) = self.inner.sidebar.replace(Some(sidebar.clone())) {
            old.close();
        }
        crate::recents::note(&sidebar.root());
        let search = SearchPanel::new_across(&self.inner.engine, self.search_folders());
        let this = self.clone();
        search.connect_open(move |path, hit, focus| this.show_match(path, hit, focus));
        let this = self.clone();
        search.connect_written(move |reloaded| this.files_written(reloaded));
        self.inner.search.replace(Some(search.clone()));
        self.inner
            .folder
            .replace(Some((sidebar.workspace(), sidebar.root())));
        let this = self.clone();
        sidebar.connect_open(move |path| this.open_file(path));
        let this = self.clone();
        sidebar.connect_reorder(move |from, to| this.move_folder(from, to));
        let this = self.clone();
        sidebar.connect_drop(move |paths, folder| this.tree_drop(&paths, &folder));
        let weak = self.downgrade();
        sidebar.connect_git_said(move || {
            if let Some(this) = weak.upgrade() {
                this.update();
                // What a commit would be refused for may have changed.
                this.check_gate();
            }
        });
        // git may have written files: a discard, a branch switched to, a
        // pull, a stash popped.
        let weak = self.downgrade();
        sidebar.connect_git_changed(move || {
            if let Some(this) = weak.upgrade() {
                this.reload_changed_files();
            }
        });
        // git told something outside drift (a commit or a reset in a
        // terminal): the tree's marks, the changes panel and the margin's
        // marks follow, as on the Mac.
        let weak = self.downgrade();
        sidebar.connect_repository_changed(move || {
            if let Some(this) = weak.upgrade() {
                this.repository_changed();
            }
        });
        self.inner.worktree.replace(
            sidebar
                .root()
                .join(".git")
                .is_file()
                .then(|| sidebar.root()),
        );
        self.inner.side.set(Page::Files, sidebar.widget());
        self.inner.side.set(Page::Search, search.widget());
        self.inner.side.show(Page::Files);
        self.set_changes_panel();
        let outline = crate::outline::OutlinePage::new(self);
        self.inner.side.set(Page::Outline, outline.widget());
        self.inner.outline.replace(Some(outline));
        // Under Xvfb, libadwaita 1.5 warns of a width that is not one while
        // the sidebar slides in (its animation's progress is not a number
        // for some frames); where it lands is right.
        self.inner.split.set_show_sidebar(true);
        self.inner.sidebar_button.set_visible(true);
        self.update();
    }

    // MARK: Git

    /// The editor with the keyboard, if a tab is showing.
    pub(crate) fn front_editor(&self) -> Option<EditorView> {
        self.editor()
    }

    /// The file of the tab with the keyboard, if it has one.
    pub(crate) fn front_path(&self) -> Option<PathBuf> {
        let doc = self.inner.tabs.borrow().current()?;
        self.path_of(doc)
    }

    pub(crate) fn record_activity(&self, text: &str) {
        self.inner.recent.borrow_mut().record(text);
        self.inner
            .activity
            .set_label(if self.inner.recent.borrow().failed() {
                "Activity !"
            } else {
                "Activity"
            });
    }

    fn show_activity(&self) {
        let popup = gtk::Popover::new();
        popup.set_parent(&self.inner.activity);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let mut lines = vec![self.said(), self.inner.status.text().to_string()];
        lines.extend(self.inner.recent.borrow().entries().map(str::to_owned));
        lines.retain(|s| !s.trim().is_empty());
        lines.dedup();
        if lines.is_empty() {
            lines.push("No recent messages".into());
        }
        for text in lines {
            let label = gtk::Label::new(Some(&text));
            label.set_xalign(0.);
            label.set_selectable(true);
            label.set_max_width_chars(60);
            label.set_wrap(true);
            label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            column.append(&label);
        }
        for title in ["Review Git Changes", "Recheck Rules", "Clear Activity"] {
            let button = gtk::Button::with_label(title);
            let host = self.downgrade();
            let end = popup.downgrade();
            button.connect_clicked(move |_| {
                if let Some(p) = end.upgrade() {
                    p.popdown();
                }
                if let Some(w) = host.upgrade() {
                    match title {
                        "Review Git Changes" => w.show_changes(),
                        "Recheck Rules" => {
                            let _ = gtk::prelude::WidgetExt::activate_action(
                                &w.window,
                                &crate::keys::detailed_action("flow.check_rules"),
                                None,
                            );
                        }
                        _ => {
                            w.inner.recent.borrow_mut().clear();
                            w.inner.activity.set_label("Activity");
                        }
                    }
                }
            });
            column.append(&button);
        }
        let scroll = gtk::ScrolledWindow::builder()
            .min_content_width(300)
            .max_content_height(380)
            .propagate_natural_height(true)
            .child(&column)
            .build();
        popup.set_child(Some(&scroll));
        popup.connect_closed(|p| p.unparent());
        popup.popup();
    }

    /// Says `text` at the left of the status line (empty clears it).
    pub(crate) fn say(&self, text: &str) {
        self.record_activity(text);
        self.inner.git_status.set_text(text);
    }

    /// What the left of the status line says now.
    pub(crate) fn said(&self) -> String {
        self.inner.git_status.text().to_string()
    }

    /// Says `text` there for a few seconds.
    pub(crate) fn say_briefly(&self, text: &str) {
        self.say(text);
        let label = self.inner.git_status.downgrade();
        let said = text.to_owned();
        glib::timeout_add_seconds_local_once(8, move || {
            if let Some(label) = label.upgrade()
                && label.text() == said
            {
                label.set_text("");
            }
        });
    }

    /// The fetch, pull, or push running, if one is.
    pub(crate) fn git_running(&self) -> &Cell<Option<u64>> {
        &self.inner.git_running
    }

    /// `git.enabled` changed: off, the window lets go of what git said
    /// (its line marks, the tree's marks, the changes panel, the views
    /// beside it) and its git commands go off; on, it asks git again.
    /// The Mac's `gitWasTurned`.
    pub(crate) fn git_turned(&self) {
        let on = crate::git::enabled();
        if !on {
            let tracked: Vec<Doc> = self.inner.tracked.borrow_mut().drain().collect();
            for doc in tracked {
                let _ = self.inner.engine.run("git.untrack", json!({ "doc": doc }));
            }
            // The folders' listeners stay: with git off nothing is polled,
            // so they hear nothing until it is on again.
            if let Some(view) = self.inner.git_view.borrow_mut().take() {
                view.destroy();
            }
            self.inner.git_status.set_text("");
        } else {
            crate::gitmarks::track_all(self);
        }
        if let Some(sidebar) = self.inner.sidebar.borrow().clone() {
            sidebar.reload();
        }
        if let Some(panel) = self.changes_panel() {
            panel.refresh();
        }
        crate::gitcmds::enable(self);
        self.redraw_editors();
    }

    /// The changes panel, once the window is on a folder.
    pub(crate) fn changes_panel(&self) -> Option<ChangesPanel> {
        self.inner.changes.borrow().clone()
    }

    /// Shows the changes panel in the sidebar, with the keyboard in it; or
    /// the tree again if it is showing already.
    pub(crate) fn show_changes(&self) {
        let Some(panel) = self.changes_panel() else {
            return;
        };
        let split = &self.inner.split;
        let side = &self.inner.side;
        if split.shows_sidebar() && side.shown() == Some(Page::Changes) {
            side.show(Page::Files);
            return;
        }
        side.show(Page::Changes);
        split.set_show_sidebar(true);
        panel.refresh();
        panel.focus();
    }

    /// The window beside this one where git's longer answers are shown.
    pub(crate) fn git_view(&self) -> GitView {
        if let Some(view) = self.inner.git_view.borrow().as_ref() {
            return view.clone();
        }
        let view = GitView::new(&self.inner.pages, &self.inner.engine);
        let this = self.clone();
        view.connect_goto(move |path, line| this.goto(&path, line));
        let this = self.clone();
        view.connect_save_first(move |path| {
            let open = this
                .documents()
                .into_iter()
                .find(|(_, each)| each.as_deref() == Some(path));
            if let Some((doc, _)) = open
                && this.dirty(doc)
            {
                this.save_to(doc, None);
            }
        });
        self.inner.git_view.replace(Some(view.clone()));
        view
    }

    /// Opens the file at `path` at its line `line` (from 0), and brings
    /// this window forward.
    pub(crate) fn goto(&self, path: &Path, line: u64) {
        crate::navigate::record(self);
        self.open_file(path);
        if let Some(editor) = self.editor() {
            let _ = editor.command("cursor.set", json!({ "line": line, "column": 0 }));
            editor.scroll_to_caret();
            editor.grab_focus();
        }
        self.window.present();
    }

    /// Find in Files: the search panel where the tree was, with the
    /// keyboard in its field and what is selected on one line in it.
    fn find_in_files(&self) {
        let Some(search) = self.inner.search.borrow().clone() else {
            return;
        };
        let seed = self
            .editor()
            .map(|editor| editor.selected_text())
            .filter(|text| !text.contains('\n'));
        self.inner.split.set_show_sidebar(true);
        self.inner.side.show(Page::Search);
        search.focus_field(seed.as_deref());
    }

    /// The search panel, shown where the tree was; `None` while the
    /// window is on no folder.
    pub(crate) fn show_search_panel(&self) -> Option<crate::search_panel::SearchPanel> {
        let search = self.inner.search.borrow().clone()?;
        self.inner.split.set_show_sidebar(true);
        self.inner.side.show(Page::Search);
        Some(search)
    }

    /// Shows the tab of `doc`, if the window has one, in the first pane
    /// that holds it. Whether it had one.
    pub(crate) fn reveal_doc(&self, doc: Doc) -> bool {
        if let Some(view) = self.inner.git_view.borrow().as_ref() {
            view.close();
        }
        let Some(pane) = self.inner.tabs.borrow().holders(doc).first().copied() else {
            return false;
        };
        self.inner.tabs.borrow_mut().select(pane, doc);
        self.render();
        true
    }

    /// Show Files: the folder's tree, where the search panel was, with
    /// the keyboard in it.
    fn show_files(&self) {
        let Some(sidebar) = self.inner.sidebar.borrow().clone() else {
            return;
        };
        self.inner.split.set_show_sidebar(true);
        self.inner.side.show(Page::Files);
        sidebar.focus();
    }

    /// Shows a search's match: its file's tab (opened if the window has
    /// none), with the match selected; the keyboard goes there if `focus`.
    fn show_match(&self, path: &Path, hit: &drift_shell::search::Hit, focus: bool) {
        // A tab already showing is not laid out again, which would take
        // the keyboard from the results.
        if focus {
            crate::navigate::record(self);
        }
        let showing = self
            .editor()
            .is_some_and(|editor| self.path_of(editor.doc()).as_deref() == Some(path));
        let had = self
            .documents()
            .iter()
            .any(|(_, open)| open.as_deref() == Some(path));
        if !showing {
            self.open_file(path);
        }
        let Some(editor) = self.editor() else { return };
        if self.path_of(editor.doc()).as_deref() != Some(path) {
            return;
        }
        // Looked at with the arrows, a file not open has a tab that the
        // next one looked at takes the place of.
        self.looked(editor.doc(), had, focus);
        let Some(editor) = self.editor() else { return };
        let (end_line, end_column) = hit.end();
        let _ = editor.command(
            "cursor.set",
            json!({ "line": hit.line, "column": hit.column }),
        );
        let _ = editor.command(
            "cursor.set",
            json!({ "line": end_line, "column": end_column, "extend": true }),
        );
        if focus {
            editor.grab_focus();
        }
    }

    /// A replace across files wrote files under open documents, which the
    /// engine read again: every pane draws what it has now.
    fn files_written(&self, reloaded: &[Doc]) {
        for shown in self.inner.shown.borrow().values() {
            shown.editor.queue_draw();
        }
        self.update();
        documents_changed(reloaded);
    }

    /// The folder the window is on, if it is on one.
    pub fn folder(&self) -> Option<PathBuf> {
        self.inner
            .sidebar
            .borrow()
            .as_ref()
            .map(|sidebar| sidebar.root().to_path_buf())
    }

    /// Shows the file at `path`, as a click in the tree asks: its tab if
    /// the window has one, else a new tab in the pane with the keyboard.
    pub(crate) fn open_file(&self, path: &Path) {
        if let Some(view) = self.inner.git_view.borrow().as_ref() {
            view.close();
        }
        if self.reveal(|shown| shown == path).is_some() {
            return;
        }
        match self
            .engine()
            .run("doc.open", json!({ "path": path.to_string_lossy() }))
        {
            Ok(doc) => {
                crate::recents::note(path);
                self.show(&doc);
            }
            Err(failure) => {
                crate::log::problem("a file could not be opened", &failure.message);
                let alert = adw::AlertDialog::new(
                    Some("The file could not be opened"),
                    Some(&failure.message),
                );
                alert.add_response("ok", "OK");
                alert.present(Some(&self.window));
            }
        }
    }

    fn new_tab(&self) {
        if let Some(view) = self.inner.git_view.borrow().as_ref() {
            view.close();
        }
        match self.engine().run("doc.new", json!({})) {
            Ok(doc) => {
                let (id, view) = ids(&doc);
                self.inner.first_views.borrow_mut().insert(id, view);
                self.inner.tabs.borrow_mut().open(id);
                self.render();
            }
            Err(failure) => {
                crate::log::problem("a new document could not be made", &failure.message);
            }
        }
    }

    fn split(&self, direction: Direction) {
        if self.inner.tabs.borrow_mut().split(direction).is_some() {
            self.render();
        }
    }

    /// Close: the pane with the keyboard while the window is split, else
    /// the tab showing; the last tab goes with the window.
    fn close(&self) {
        let (pane, split, doc) = {
            let tabs = self.inner.tabs.borrow();
            (
                tabs.focus(),
                tabs.layout().panes().len() > 1,
                tabs.current(),
            )
        };
        if split {
            self.inner.tabs.borrow_mut().close_pane(pane);
            self.render();
        } else if let Some(doc) = doc {
            self.close_tab(pane, doc);
        }
    }

    /// Takes `doc` out of `pane`, asking first if that is the last pane
    /// holding it and it has changes that are not saved.
    fn close_tab(&self, pane: Pane, doc: Doc) {
        let last = self.inner.tabs.borrow().holders(doc) == [pane];
        if !last || !self.dirty(doc) {
            self.close_tab_now(pane, doc);
            return;
        }
        if let Some(view) = self.inner.git_view.borrow().as_ref() {
            view.close();
        }
        if self.inner.tabs.borrow_mut().select(pane, doc) {
            self.render();
        }
        let alert = save_alert(
            "Save changes before closing?",
            "What you have not saved is lost if you close without saving.",
        );
        let this = self.clone();
        alert.connect_response(None, move |_, response| match response {
            "discard" => this.close_tab_now(pane, doc),
            "save" => {
                let this = this.clone();
                this.clone()
                    .save_then(doc, move || this.close_tab_now(pane, doc));
            }
            _ => {}
        });
        alert.present(Some(&self.window));
    }

    fn close_tab_now(&self, pane: Pane, doc: Doc) {
        let closed = self.inner.tabs.borrow_mut().close_tab(pane, doc);
        if closed.left_window {
            self.keep_looked_at(doc);
        }
        if closed.left_window && flow_console::is_console(doc) {
            self.drop_console();
        } else if closed.left_window && markdown::is_preview_number(doc) {
            self.drop_preview(doc);
        } else if closed.left_window {
            self.drop_doc_views(doc);
            self.inner.first_views.borrow_mut().remove(&doc);
            self.inner.tracked.borrow_mut().remove(&doc);
            let _ = self.engine().run("doc.close", json!({ "doc": doc }));
            // Its previews close with it.
            let previews: Vec<Doc> = self
                .inner
                .previews
                .borrow()
                .values()
                .filter(|preview| preview.source == doc)
                .map(|preview| preview.id)
                .collect();
            for preview in previews {
                let holders = self.inner.tabs.borrow().holders(preview);
                for holder in holders {
                    let closed = self.inner.tabs.borrow_mut().close_tab(holder, preview);
                    if closed.window_empty {
                        self.inner.shown.borrow_mut().clear();
                        self.announce_all_closed();
                        self.window.destroy();
                        return;
                    }
                }
                self.drop_preview(preview);
            }
        }
        if closed.window_empty {
            self.inner.shown.borrow_mut().clear();
            self.announce_all_closed();
            self.window.destroy();
            return;
        }
        self.render();
    }

    /// Forgets the preview `tab`, which no pane holds now.
    fn drop_preview(&self, tab: Doc) {
        self.inner
            .preview_views
            .borrow_mut()
            .retain(|(_, shown), view| {
                if *shown == tab {
                    detach(&view.scroller);
                }
                *shown != tab
            });
        self.inner.previews.borrow_mut().remove(&tab);
    }

    // MARK: Markdown preview

    /// Toggle Markdown Preview: in a preview, closes it; in a Markdown
    /// file, opens its preview in the pane on the right, or closes the one
    /// it has. Nothing for a file that is not Markdown.
    fn toggle_preview(&self) {
        let Some(current) = self.inner.tabs.borrow().current() else {
            return;
        };
        let focused = markdown::is_preview_number(current).then_some(current);
        let doc = self.document_of(current);
        let language = self.info(doc).and_then(|info| {
            info.get("language")
                .and_then(Value::as_str)
                .map(str::to_owned)
        });
        let existing = self.preview_of(doc);
        match markdown::toggle(focused, language.as_deref(), existing) {
            Toggle::Open => {
                if self.open_preview(doc).is_none() {
                    self.window.error_bell();
                }
            }
            Toggle::Close(preview) => self.close_preview(preview),
            Toggle::Nothing => self.window.error_bell(),
        }
    }

    /// The preview of `doc` in this window, if it has one.
    pub fn preview_of(&self, doc: Doc) -> Option<Doc> {
        self.inner
            .previews
            .borrow()
            .values()
            .find(|preview| preview.source == doc)
            .map(|preview| preview.id)
    }

    /// Opens a preview of `doc` in the pane on the right of the one that
    /// shows it, or a pane made there, and answers with its tab; the file
    /// keeps the keyboard. Its preview if it has one already.
    pub fn open_preview(&self, doc: Doc) -> Option<Doc> {
        if let Some(had) = self.preview_of(doc) {
            return Some(had);
        }
        let source = {
            let tabs = self.inner.tabs.borrow();
            let holders = tabs.holders(doc);
            if tabs.showing(tabs.focus()) == Some(doc) {
                tabs.focus()
            } else {
                holders
                    .iter()
                    .copied()
                    .find(|pane| tabs.showing(*pane) == Some(doc))
                    .or_else(|| holders.first().copied())?
            }
        };
        let preview = Preview::new(&self.engine(), doc);
        let id = preview.id;
        let placed = {
            let mut tabs = self.inner.tabs.borrow_mut();
            match markdown::placement(source, tabs.layout()) {
                Placement::Pane(beside) => tabs.place(id, beside, Some(doc)),
                Placement::SplitRight => tabs
                    .split_off(source, Direction::Right, id, Some(doc))
                    .is_some(),
            }
        };
        if !placed {
            return None;
        }
        self.inner
            .previews
            .borrow_mut()
            .insert(id, Rc::clone(&preview));
        self.render();
        // At the place the file is scrolled to.
        if let Some(editor) = self.editor_of(doc, Some(source)) {
            preview.follow(editor.top_line());
        }
        Some(id)
    }

    /// Closes the preview `tab` in every pane that holds it.
    fn close_preview(&self, tab: Doc) {
        let holders = self.inner.tabs.borrow().holders(tab);
        for pane in holders {
            self.close_tab_now(pane, tab);
        }
    }

    /// Forgets every view of `doc`, which is about to close with its views.
    fn drop_doc_views(&self, doc: Doc) {
        self.inner.shown.borrow_mut().retain(|(_, shown), view| {
            if *shown == doc {
                detach(&view.scroller);
            }
            *shown != doc
        });
    }

    fn save(&self, choose: bool) {
        let Some(tab) = self.inner.tabs.borrow().current() else {
            return;
        };
        let doc = self.document_of(tab);
        if choose {
            self.save_as(doc, || {});
        } else {
            self.save_then(doc, || {});
        }
    }

    /// Saves `doc`, asking where if it has no file yet, then runs `then`
    /// if it saved.
    fn save_then(&self, doc: Doc, then: impl Fn() + 'static) {
        let has_path = self
            .info(doc)
            .and_then(|info| info.get("path").and_then(Value::as_str).map(str::to_owned))
            .is_some();
        if has_path {
            if self.save_to(doc, None) {
                then();
            }
        } else {
            self.save_as(doc, then);
        }
    }

    fn save_as(&self, doc: Doc, then: impl Fn() + 'static) {
        let dialog = gtk::FileDialog::new();
        dialog.set_title("Save As");
        let this = self.clone();
        dialog.save(
            Some(&self.window),
            None::<&gio::Cancellable>,
            move |chosen| {
                if let Some(path) = chosen.ok().and_then(|file| file.path())
                    && this.save_to(doc, Some(&path))
                {
                    then();
                }
            },
        );
    }

    fn save_to(&self, doc: Doc, path: Option<&Path>) -> bool {
        let mut args = json!({ "doc": doc });
        if let Some(path) = path {
            args["path"] = json!(path.to_string_lossy());
        }
        match self.engine().run("doc.save", args) {
            Ok(_) => {
                self.update();
                self.check_gate();
                if let Some(search) = self.inner.search.borrow().clone() {
                    search.check_stale();
                }
                crate::flow::saved(self);
                crate::control::saved(
                    doc,
                    self.path_of(doc)
                        .map(|path| path.to_string_lossy().into_owned()),
                );
                true
            }
            Err(failure) => {
                let alert = adw::AlertDialog::new(
                    Some("The file could not be saved"),
                    Some(&failure.message),
                );
                alert.add_response("ok", "OK");
                alert.present(Some(&self.window));
                false
            }
        }
    }

    fn close_everything(&self) {
        // A task of the window's ends with it, as on the Mac.
        self.inner.task_panel.stop();
        let docs: Vec<Doc> = self
            .inner
            .tabs
            .borrow()
            .order()
            .iter()
            .copied()
            .filter(|tab| !markdown::is_preview_number(*tab))
            .collect();
        self.inner.shown.borrow_mut().clear();
        self.inner.preview_views.borrow_mut().clear();
        self.inner.previews.borrow_mut().clear();
        self.drop_console();
        self.announce_all_closed();
        for doc in docs {
            let _ = self.engine().run("doc.close", json!({ "doc": doc }));
        }
    }

    fn close_request(&self) -> glib::Propagation {
        // The last window closing is drift quitting: the session keeps it.
        let last = all().iter().all(|window| window.window == self.window);
        let was_quitting = crate::session::quitting();
        if last {
            crate::session::set_quitting(true);
        }
        // Quitting keeps a document never saved in its draft: no question.
        let quitting = crate::session::quitting();
        let dirty: Vec<Doc> = self
            .inner
            .tabs
            .borrow()
            .order()
            .iter()
            .copied()
            .filter(|doc| {
                self.dirty(*doc)
                    && !(quitting && self.path_of(*doc).is_none() && crate::session::is_kept(*doc))
            })
            .collect();
        if dirty.is_empty() {
            self.close_everything();
            return glib::Propagation::Proceed;
        }
        let alert = save_alert(
            if dirty.len() == 1 {
                "Save changes before closing?"
            } else {
                "Save changes to these documents before closing?"
            },
            "What you have not saved is lost if you close without saving.",
        );
        let this = self.clone();
        alert.connect_response(None, move |_, response| match response {
            "discard" => {
                this.close_everything();
                this.window.destroy();
            }
            "save" => this.save_all_then_close(dirty.clone()),
            // Called off: not quitting after all.
            _ if !was_quitting => crate::session::set_quitting(false),
            _ => {}
        });
        alert.present(Some(&self.window));
        glib::Propagation::Stop
    }

    /// Saves each of `docs` in turn (asking where for one with no file),
    /// then closes the window; stops at the first that does not save.
    fn save_all_then_close(&self, mut docs: Vec<Doc>) {
        let Some(doc) = docs.pop() else {
            self.close_everything();
            self.window.destroy();
            return;
        };
        if let Some(pane) = self.inner.tabs.borrow().holders(doc).first().copied() {
            self.inner.tabs.borrow_mut().select(pane, doc);
        }
        self.render();
        let this = self.clone();
        self.save_then(doc, move || this.save_all_then_close(docs.clone()));
    }
}

fn save_alert(heading: &str, body: &str) -> adw::AlertDialog {
    let alert = adw::AlertDialog::new(Some(heading), Some(body));
    alert.add_responses(&[
        ("cancel", "Cancel"),
        ("discard", "Close Without Saving"),
        ("save", "Save"),
    ]);
    alert.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
    alert.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    alert.set_default_response(Some("save"));
    alert.set_close_response("cancel");
    alert
}

/// The document and view numbers of `doc.open` or `doc.new`'s answer.
fn ids(doc: &Value) -> (Doc, u64) {
    let id = doc.get("id").and_then(Value::as_u64).unwrap_or(0);
    let view = doc.get("view").and_then(Value::as_u64).unwrap_or(id);
    (id, view)
}

/// The ratio of the split at `path`.
fn ratio_at(node: &Node, path: &[usize]) -> Option<f64> {
    match (node, path.split_first()) {
        (Node::Split { ratio, .. }, None) => Some(*ratio),
        (Node::Split { first, .. }, Some((0, rest))) => ratio_at(first, rest),
        (Node::Split { second, .. }, Some((1, rest))) => ratio_at(second, rest),
        _ => None,
    }
}

/// Takes `widget` out of the pane it was in, so another can hold it.
fn detach(widget: &impl IsA<gtk::Widget>) {
    if let Some(parent) = widget.parent() {
        match parent.downcast::<gtk::Box>() {
            Ok(column) => column.remove(widget),
            Err(_) => widget.unparent(),
        }
    }
}

/// `folder` with the home folder written `~`.
fn home_relative(folder: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME")
        && let Ok(rest) = folder.strip_prefix(&home)
    {
        return if rest.as_os_str().is_empty() {
            "~".to_owned()
        } else {
            format!("~/{}", rest.display())
        };
    }
    folder.display().to_string()
}

/// The children of `widget`, in order.
fn children(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut all = Vec::new();
    let mut child = widget.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        all.push(widget);
    }
    all
}

/// Marks where in `bar` a dragged tab would go: before the tab at `gap`, or
/// after the last; `None` clears it.
fn mark_gap(bar: &gtk::Box, gap: Option<usize>) {
    let tabs = children(bar.upcast_ref());
    for tab in &tabs {
        tab.remove_css_class("drift-tab-drop-before");
        tab.remove_css_class("drift-tab-drop-after");
    }
    let Some(gap) = gap else { return };
    match tabs.get(gap) {
        Some(tab) => tab.add_css_class("drift-tab-drop-before"),
        None => {
            if let Some(last) = tabs.last() {
                last.add_css_class("drift-tab-drop-after");
            }
        }
    }
}

/// Marks the edge of a pane a dragged tab would make a pane at.
fn mark_edge(column: &gtk::Box, edge: Option<Direction>) {
    for (direction, class) in [
        (Direction::Left, "drift-pane-drop-left"),
        (Direction::Right, "drift-pane-drop-right"),
        (Direction::Up, "drift-pane-drop-up"),
        (Direction::Down, "drift-pane-drop-down"),
    ] {
        if edge == Some(direction) {
            column.add_css_class(class);
        } else {
            column.remove_css_class(class);
        }
    }
}

/// Every window that is open, oldest first.
pub(crate) fn all() -> Vec<Window> {
    WINDOWS.with(|windows| {
        windows
            .borrow()
            .iter()
            .filter(|(_, inner, _)| inner.upgrade().is_some_and(|inner| !inner.closed.get()))
            .filter_map(|(_, inner, window)| {
                Some(Window {
                    window: window.upgrade()?,
                    inner: inner.upgrade()?,
                })
            })
            .collect()
    })
}

/// Pins are every window's: each draws its chips and its panes again.
pub(crate) fn pins_changed() {
    for window in all() {
        window.show_pins();
        window.redraw();
    }
    crate::session::book();
}

/// Where `editor` is in its document, as a session keeps it for tab
/// `tab`: its caret, how far `scroller` is scrolled, and the lines with
/// something folded under them.
fn place_of(editor: &EditorView, scroller: &gtk::ScrolledWindow, tab: usize) -> session::Place {
    let (line, column) = editor.caret();
    let folds = editor
        .command("view.state", json!({}))
        .ok()
        .and_then(|state| {
            state.get("hidden").and_then(Value::as_array).map(|hidden| {
                hidden
                    .iter()
                    .filter_map(|stretch| stretch.get(0).and_then(Value::as_u64))
                    .filter_map(|first| first.checked_sub(1))
                    .collect()
            })
        })
        .unwrap_or_default();
    session::Place {
        tab,
        caret: session::Caret {
            line,
            column: u64::from(column),
        },
        scroll: scroller.vadjustment().value(),
        folds,
    }
}
