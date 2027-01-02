//! The search panel, a page of the side beside the tree (`find.in_files`
//! in docs/keys.md): a search of the window's folder as you type, with
//! the Mac's options, its results by file, and Replace All with an undo.
//!
//! The engine searches on its own threads (`search.start`); the panel
//! polls it from the main loop while it runs (`search.poll`). What the
//! answers mean, the rows, what is left out of Replace All and the words
//! around it are `drift_shell::search`; this file draws them.
//!
//! A window of several folders searches them all at once (`search.start`
//! with `workspaces`); each file's row then names its folder, and Replace
//! All replaces in each folder, one undo for them all.
//!
//! In the results, the arrows show each match in the editor, Return or a
//! click opens it with the keyboard there, and Delete leaves a match (or,
//! on a file's row, the whole file) out of Replace All, or takes it back.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use serde_json::{Value, json};

use crate::engine::Shared;
use drift_shell::search::{self, History, Hit, LeftOut, Query, Results, Row};

/// How often a running search is asked what it has found.
const POLL: Duration = Duration::from_millis(40);

/// How long typing rests before the search starts.
const SETTLE: u32 = 200;

/// How many letters of a line a row shows before its match.
const LEAD: usize = 24;

/// Called with a match's file, the match, and whether the keyboard goes
/// to the editor.
type OpenMatch = Box<dyn Fn(&Path, &Hit, bool)>;
/// Called once files have been written under open documents, with the
/// documents the engine read again.
type Written = Box<dyn Fn(&[u64])>;

/// The panel. Cheap to clone.
#[derive(Clone)]
pub struct SearchPanel {
    inner: Rc<Inner>,
}

struct Inner {
    engine: Shared,
    /// The folders searched, in order: each one's number, its whole path
    /// and the name its rows show.
    folders: RefCell<Vec<(u64, PathBuf, String)>>,
    widget: gtk::Box,
    field: gtk::SearchEntry,
    case: gtk::ToggleButton,
    word: gtk::ToggleButton,
    regex: gtk::ToggleButton,
    replace: gtk::Entry,
    replace_all: gtk::Button,
    undo: gtk::Button,
    include: gtk::Entry,
    exclude: gtk::Entry,
    summary: gtk::Label,
    /// "Results may be out of date", and Search Again.
    stale: gtk::FlowBox,
    search_again: gtk::Button,
    list: gtk::ListView,
    store: gio::ListStore,
    selection: gtk::SingleSelection,
    results: RefCell<Results>,
    left_out: RefCell<LeftOut>,
    query: RefCell<Query>,
    /// The search running, by the engine's number.
    search: Cell<Option<u64>>,
    /// Counts searches, so a poll of one called off stops.
    generation: Cell<u64>,
    history: RefCell<History>,
    /// The last replace, to undo: one for each folder it wrote in.
    last_replace: RefCell<Vec<u64>>,
    /// Set while the panel fills its own fields, so that is no search.
    filling: Cell<bool>,
    /// Text the panel put in its field itself, whose search (which the
    /// field asks for a moment later) is already done or not wanted.
    quiet: RefCell<Option<String>>,
    /// What the last replace or undo did, said before the summary until
    /// the next search is typed.
    note: RefCell<Option<String>>,
    open: RefCell<Option<OpenMatch>>,
    written: RefCell<Option<Written>>,
}

fn toggle(label: &str, tooltip: &str) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::with_label(label);
    button.set_tooltip_text(Some(tooltip));
    button.add_css_class("flat");
    button.add_css_class("drift-search-option");
    button.set_valign(gtk::Align::Center);
    button
}

impl SearchPanel {
    /// A panel searching every one of `folders` (each one's number, whole
    /// path and name).
    pub fn new_across(engine: &Shared, folders: Vec<(u64, PathBuf, String)>) -> Self {
        let field = gtk::SearchEntry::new();
        field.set_placeholder_text(Some("Search"));
        field.set_search_delay(SETTLE);
        field.set_hexpand(true);
        let case = toggle("Aa", "Match Case");
        let word = toggle("W", "Whole Words");
        let regex = toggle(".*", "Regular Expression");
        let find_row = crate::wrap::row(2);
        crate::wrap::add(&find_row, &field);
        crate::wrap::add(&find_row, &case);
        crate::wrap::add(&find_row, &word);
        crate::wrap::add(&find_row, &regex);

        let replace = gtk::Entry::new();
        replace.set_placeholder_text(Some("Replace"));
        replace.set_hexpand(true);
        let replace_all = gtk::Button::from_icon_name("edit-find-replace-symbolic");
        replace_all.set_tooltip_text(Some("Replace All"));
        replace_all.add_css_class("flat");
        replace_all.set_sensitive(false);
        let undo = gtk::Button::from_icon_name("edit-undo-symbolic");
        undo.set_tooltip_text(Some("Undo Replace in Files"));
        undo.add_css_class("flat");
        undo.set_visible(false);
        let replace_row = crate::wrap::row(2);
        crate::wrap::add(&replace_row, &replace);
        crate::wrap::add(&replace_row, &replace_all);
        crate::wrap::add(&replace_row, &undo);

        let include = gtk::Entry::new();
        include.set_placeholder_text(Some("Files to include, as src/**, *.rs"));
        let exclude = gtk::Entry::new();
        exclude.set_placeholder_text(Some("Files to exclude"));
        let filters = gtk::Box::new(gtk::Orientation::Vertical, 4);
        filters.append(&include);
        filters.append(&exclude);
        let more = gtk::Expander::new(Some("Files"));
        more.set_child(Some(&filters));
        more.add_css_class("drift-search-files");

        let summary = gtk::Label::new(None);
        summary.set_xalign(0.0);
        summary.set_wrap(true);
        summary.add_css_class("drift-search-summary");

        // Said when a file has changed since it was searched, as on the
        // Mac, with a button that searches again.
        let stale_label = gtk::Label::new(Some(drift_shell::search::STALE_NOTICE));
        stale_label.set_xalign(0.0);
        stale_label.set_hexpand(true);
        stale_label.set_wrap(true);
        stale_label.add_css_class("drift-search-summary");
        let search_again = gtk::Button::with_label("Search Again");
        search_again.add_css_class("flat");
        search_again.add_css_class("drift-search-again");
        let stale = crate::wrap::row(4);
        crate::wrap::add(&stale, &stale_label);
        crate::wrap::add(&stale, &search_again);
        stale.set_visible(false);

        let controls = gtk::Box::new(gtk::Orientation::Vertical, 4);
        controls.add_css_class("drift-search-controls");
        controls.append(&find_row);
        controls.append(&replace_row);
        controls.append(&more);
        controls.append(&summary);
        controls.append(&stale);

        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::SingleSelection::new(Some(store.clone()));
        selection.set_autoselect(false);
        selection.set_can_unselect(true);
        let list = gtk::ListView::new(Some(selection.clone()), None::<gtk::ListItemFactory>);
        list.set_single_click_activate(true);
        list.add_css_class("drift-tree");
        list.add_css_class("drift-search-results");
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroller.set_vexpand(true);
        scroller.set_child(Some(&list));

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("drift-sidebar");
        widget.append(&controls);
        widget.append(&scroller);

        let panel = Self {
            inner: Rc::new(Inner {
                engine: engine.clone(),
                folders: RefCell::new(folders),
                widget,
                field,
                case,
                word,
                regex,
                replace,
                replace_all,
                undo,
                include,
                exclude,
                summary,
                stale,
                search_again,
                list,
                store,
                selection,
                results: RefCell::new(Results::default()),
                left_out: RefCell::new(LeftOut::default()),
                query: RefCell::new(Query::default()),
                search: Cell::new(None),
                generation: Cell::new(0),
                history: RefCell::new(History::default()),
                last_replace: RefCell::new(Vec::new()),
                filling: Cell::new(false),
                quiet: RefCell::new(None),
                note: RefCell::new(None),
                open: RefCell::new(None),
                written: RefCell::new(None),
            }),
        };
        panel.build();
        panel
    }

    /// What the side shows.
    pub fn widget(&self) -> &gtk::Box {
        &self.inner.widget
    }

    /// Calls `open` with a match to show: its file's whole path, the
    /// match, and whether the keyboard goes to the editor.
    pub fn connect_open(&self, open: impl Fn(&Path, &Hit, bool) + 'static) {
        self.inner.open.replace(Some(Box::new(open)));
    }

    /// Calls `written` after a replace or its undo wrote files.
    pub fn connect_written(&self, written: impl Fn(&[u64]) + 'static) {
        self.inner.written.replace(Some(Box::new(written)));
    }

    /// Puts the keyboard in the search field, with `seed` in it if given,
    /// all of it selected.
    pub fn focus_field(&self, seed: Option<&str>) {
        if let Some(seed) = seed.filter(|seed| !seed.is_empty()) {
            self.inner.field.set_text(seed);
        }
        self.inner.field.grab_focus();
        self.inner.field.select_region(0, -1);
    }

    /// Find References with no server: looks through the folder for
    /// `name`, whole and as it is written, with the keyboard in the list
    /// once there is something in it.
    pub fn search_word(&self, name: &str) {
        let inner = &self.inner;
        inner.filling.set(true);
        inner.quiet.replace(Some(name.to_owned()));
        inner.field.set_text(name);
        inner.case.set_active(true);
        inner.word.set_active(true);
        inner.regex.set_active(false);
        inner.filling.set(false);
        self.start();
        self.focus_list_soon();
    }

    /// Find References while a server is asked: the panel on the name,
    /// saying who is being asked, until `show_places` has the answer.
    pub fn show_asking(&self, name: &str, server: &str) {
        let inner = &self.inner;
        self.cancel();
        inner.generation.set(inner.generation.get() + 1);
        inner.filling.set(true);
        inner.quiet.replace(Some(name.to_owned()));
        inner.field.set_text(name);
        inner.case.set_active(true);
        inner.word.set_active(true);
        inner.regex.set_active(false);
        inner.filling.set(false);
        inner.results.replace(Results::default());
        inner.left_out.replace(LeftOut::default());
        inner.store.remove_all();
        inner.replace_all.set_sensitive(false);
        inner.summary.set_text(&format!("Asking {server}..."));
    }

    /// Find References, as a server answered: every place it says `name`
    /// is used, by file, each with its line, and the keyboard in the list.
    /// Replace All is for searches, and stays off.
    pub fn show_places(&self, server: &str, places: &[drift_shell::lsp::Location]) {
        let inner = &self.inner;
        let roots: Vec<PathBuf> = inner
            .folders
            .borrow()
            .iter()
            .map(|(_, root, _)| root.clone())
            .collect();
        let answer = drift_shell::search::places_answer(places, &roots, |path| {
            std::fs::read_to_string(path).ok()
        });
        let mut results = Results::default();
        results.take(&answer);
        let rows: Vec<glib::BoxedAnyObject> = results
            .rows()
            .into_iter()
            .map(glib::BoxedAnyObject::new)
            .collect();
        let summary = format!("{}, as {server} says", results.summary());
        inner.results.replace(results);
        inner.store.remove_all();
        inner.store.extend_from_slice(&rows);
        inner.summary.set_text(&summary);
        inner.replace_all.set_sensitive(false);
        self.focus_list_soon();
    }

    /// Puts the keyboard on the first match once the list has one.
    fn focus_list_soon(&self) {
        let generation = self.inner.generation.get();
        let weak = Rc::downgrade(&self.inner);
        let mut tries = 0;
        glib::timeout_add_local(POLL, move || {
            tries += 1;
            let Some(inner) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if inner.generation.get() != generation || tries > 100 {
                return glib::ControlFlow::Break;
            }
            if inner.store.n_items() < 2 {
                return glib::ControlFlow::Continue;
            }
            // The first match: the row under the first file's.
            Self { inner }.select(1);
            glib::ControlFlow::Break
        });
    }

    /// Searches `folders` from now on (each one's number, whole path and
    /// name), and searches again if something was looked for.
    pub fn set_folders(&self, folders: Vec<(u64, PathBuf, String)>) {
        self.inner.folders.replace(folders);
        self.inner.last_replace.replace(Vec::new());
        self.inner.undo.set_visible(false);
        self.start();
    }

    /// Calls off whatever search is running.
    pub fn close(&self) {
        self.cancel();
    }

    fn build(&self) {
        let inner = &self.inner;
        let weak = Rc::downgrade(inner);
        let restart = move || {
            if let Some(inner) = weak.upgrade() {
                let panel = Self { inner };
                if !panel.inner.filling.get() {
                    panel.start();
                }
            }
        };
        let again = restart.clone();
        let weak = Rc::downgrade(inner);
        inner.field.connect_search_changed(move |field| {
            let quiet = weak
                .upgrade()
                .and_then(|inner| inner.quiet.take())
                .is_some_and(|quiet| quiet == field.text());
            if !quiet {
                again();
            }
        });
        for button in [&inner.case, &inner.word, &inner.regex] {
            let again = restart.clone();
            button.connect_toggled(move |_| again());
        }
        for entry in [&inner.replace, &inner.include, &inner.exclude] {
            let again = restart.clone();
            entry.connect_changed(move |_| again());
        }

        // Return in the field takes the keyboard to the first result and
        // shows it; Escape gives the keyboard back to the editor.
        let weak = Rc::downgrade(inner);
        inner.field.connect_activate(move |field| {
            let Some(inner) = weak.upgrade() else { return };
            inner.history.borrow_mut().add(&field.text());
            let panel = Self { inner };
            if panel.inner.store.n_items() > 0 {
                panel.select(0);
                panel.show_selected(false);
            }
        });
        // The arrows step through what was looked for before.
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(inner);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let Some(inner) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if !modifiers.is_empty() {
                return glib::Propagation::Proceed;
            }
            let shown = inner.field.text().to_string();
            let step = match key {
                gdk::Key::Up => inner.history.borrow_mut().older(&shown),
                gdk::Key::Down => inner.history.borrow_mut().newer(&shown),
                _ => return glib::Propagation::Proceed,
            };
            if let Some(text) = step {
                inner.field.set_text(&text);
                inner.field.set_position(-1);
            }
            glib::Propagation::Stop
        });
        inner.field.add_controller(keys);

        let weak = Rc::downgrade(inner);
        inner.search_again.connect_clicked(move |_| {
            if let Some(inner) = weak.upgrade() {
                Self { inner }.start();
            }
        });
        let weak = Rc::downgrade(inner);
        inner.replace_all.connect_clicked(move |_| {
            if let Some(inner) = weak.upgrade() {
                Self { inner }.ask_replace();
            }
        });
        let weak = Rc::downgrade(inner);
        inner.undo.connect_clicked(move |_| {
            if let Some(inner) = weak.upgrade() {
                Self { inner }.undo();
            }
        });

        let factory = gtk::SignalListItemFactory::new();
        let host = Rc::downgrade(inner);
        factory.connect_setup(move |_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let label = gtk::Label::new(None);
            label.set_xalign(0.0);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            item.set_child(Some(&label));
            let click = gtk::GestureClick::new();
            click.set_button(3);
            let weak = host.clone();
            let slot = item.downgrade();
            click.connect_pressed(move |g, _, x, y| {
                if let (Some(inner), Some(item), Some(anchor)) =
                    (weak.upgrade(), slot.upgrade(), g.widget())
                {
                    Self { inner }.result_actions(item.position(), &anchor, x as i32, y as i32);
                    g.set_state(gtk::EventSequenceState::Claimed);
                }
            });
            label.add_controller(click);
        });
        let weak = Rc::downgrade(inner);
        factory.connect_bind(move |_, item| {
            let Some(inner) = weak.upgrade() else { return };
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let Some(label) = item.child().and_downcast::<gtk::Label>() else {
                return;
            };
            let Some(row) = item.item().as_ref().and_then(row_of) else {
                return;
            };
            label.set_markup(&inner.markup(row));
            let file = matches!(row, Row::File(_));
            label.set_margin_start(if file { 0 } else { 18 });
        });
        inner.list.set_factory(Some(&factory));

        let weak = Rc::downgrade(inner);
        inner.selection.connect_selected_notify(move |_| {
            let Some(inner) = weak.upgrade() else { return };
            // A selection the keyboard moved is shown; the panel's own
            // filling is not.
            if inner.list.has_focus() || inner.list.focus_child().is_some() {
                Self { inner }.show_selected(false);
            }
        });
        let weak = Rc::downgrade(inner);
        inner.list.connect_activate(move |_, position| {
            let Some(inner) = weak.upgrade() else { return };
            inner.selection.set_selected(position);
            Self { inner }.show_selected(true);
        });
        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(inner);
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(inner) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if (key == gdk::Key::Menu
                || key == gdk::Key::F10 && state.contains(gdk::ModifierType::SHIFT_MASK))
                && let Some(anchor) = inner.list.focus_child()
            {
                let position = inner.selection.selected();
                Self { inner }.result_actions(position, &anchor, 20, anchor.height() / 2);
                return glib::Propagation::Stop;
            }
            match key {
                gdk::Key::Delete | gdk::Key::BackSpace | gdk::Key::KP_Delete => {
                    Self { inner }.toggle_left_out();
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        inner.list.add_controller(keys);
    }

    /// Hold the store object across menu tracking. The list recycles
    /// visible widgets even when another query has the same row count.
    fn result_actions(&self, position: u32, anchor: &gtk::Widget, x: i32, y: i32) {
        let inner = &self.inner;
        let Some(item) = inner.store.item(position) else {
            return;
        };
        let Some(row) = row_of(&item) else { return };
        let results = inner.results.borrow();
        let menu = gio::Menu::new();
        let group = gio::SimpleActionGroup::new();
        let add = |label: &str, run: Box<dyn Fn(&Self)>| {
            let name = format!("do{}", menu.n_items());
            let action = gio::SimpleAction::new(&name, None);
            let weak = Rc::downgrade(inner);
            let original = item.clone();
            action.connect_activate(move |_, _| {
                if let Some(inner) = weak.upgrade()
                    && inner.store.item(position).as_ref() == Some(&original)
                {
                    run(&Self { inner });
                }
            });
            menu.append(Some(label), Some(&format!("hit.{name}")));
            group.add_action(&action);
        };
        if let Some((file, hit)) = results.hit(row) {
            let location = format!("{}:{}:{}", file.path, hit.line + 1, hit.column + 1);
            for (title, focus) in [("Open Location", true), ("Preview", false)] {
                add(
                    title,
                    Box::new(move |panel| {
                        panel.inner.selection.set_selected(position);
                        panel.show_selected(focus);
                    }),
                );
            }
            add(
                "Copy Location",
                Box::new(move |p| p.inner.list.clipboard().set_text(&location)),
            );
        } else if let Row::File(i) = row
            && let Some(file) = results.files.get(i)
        {
            let path = file.path.clone();
            add(
                "Copy Relative Path",
                Box::new(move |p| p.inner.list.clipboard().set_text(&path)),
            );
        }
        let omitted = inner.left_out.borrow().is_left_out(&results, row);
        add(
            if omitted {
                "Include in Replace All"
            } else {
                "Exclude from Replace All"
            },
            Box::new(move |p| {
                if p.inner
                    .left_out
                    .borrow()
                    .is_left_out(&p.inner.results.borrow(), row)
                    == omitted
                {
                    p.inner.selection.set_selected(position);
                    p.toggle_left_out();
                }
            }),
        );
        drop(results);
        let popup = gtk::PopoverMenu::from_model(Some(&menu));
        popup.insert_action_group("hit", Some(&group));
        popup.set_parent(anchor);
        popup.set_pointing_to(Some(&gdk::Rectangle::new(x, y, 1, 1)));
        popup.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || {
                if p.parent().is_some() {
                    p.unparent()
                }
            });
        });
        popup.popup();
    }

    /// What the fields ask for, as a session keeps it.
    pub fn fields(&self) -> drift_shell::session::Search {
        let query = self.query_now();
        drift_shell::session::Search {
            pattern: query.pattern,
            regex: query.regex,
            case_sensitive: query.case_sensitive,
            whole_word: query.whole_word,
            include: query.include,
            exclude: query.exclude,
        }
    }

    /// Puts back what a session kept the fields asking for, and looks for
    /// it again.
    pub fn set_fields(&self, kept: &drift_shell::session::Search) {
        let inner = &self.inner;
        inner.filling.set(true);
        inner.case.set_active(kept.case_sensitive);
        inner.word.set_active(kept.whole_word);
        inner.regex.set_active(kept.regex);
        inner.include.set_text(&kept.include);
        inner.exclude.set_text(&kept.exclude);
        inner.field.set_text(&kept.pattern);
        inner.filling.set(false);
        if !kept.pattern.is_empty() {
            self.start();
        }
    }

    /// What was looked for, oldest first.
    pub fn history(&self) -> Vec<String> {
        self.inner.history.borrow().entries().to_vec()
    }

    /// Puts back what a session kept as looked for.
    pub fn set_history(&self, entries: &[String]) {
        self.inner
            .history
            .replace(drift_shell::search::History::of(entries));
    }

    /// What the panel is looking for, as a pin picks it out; `None` while
    /// its field is empty.
    pub fn looking_for(&self) -> Option<drift_shell::pins::Query> {
        let query = self.query_now();
        (!query.pattern.is_empty()).then_some(drift_shell::pins::Query {
            pattern: query.pattern,
            regex: query.regex,
            case_sensitive: query.case_sensitive,
            whole_word: query.whole_word,
        })
    }

    /// Whether `widget` is part of the panel: the keyboard is in it.
    pub fn holds(&self, widget: &gtk::Widget) -> bool {
        widget.is_ancestor(self.widget()) || widget == self.widget().upcast_ref::<gtk::Widget>()
    }

    /// The query the fields hold now.
    fn query_now(&self) -> Query {
        let inner = &self.inner;
        Query {
            pattern: inner.field.text().to_string(),
            regex: inner.regex.is_active(),
            case_sensitive: inner.case.is_active(),
            whole_word: inner.word.is_active(),
            include: inner.include.text().to_string(),
            exclude: inner.exclude.text().to_string(),
        }
    }

    /// Starts a search for what the fields say, in place of the one
    /// running, and polls it until it is over.
    fn start(&self) {
        let inner = &self.inner;
        let query = self.query_now();
        inner.generation.set(inner.generation.get() + 1);
        inner.note.replace(None);
        inner.stale.set_visible(false);
        inner.results.replace(Results::default());
        inner.left_out.replace(LeftOut::default());
        inner.store.remove_all();
        inner.replace_all.set_sensitive(false);
        if query.pattern.is_empty() {
            self.cancel();
            inner.summary.set_text("");
            inner.query.replace(query);
            return;
        }
        let replacement = inner.replace.text().to_string();
        let replacement = (!replacement.is_empty()).then_some(replacement);
        let workspaces: Vec<u64> = inner
            .folders
            .borrow()
            .iter()
            .map(|(workspace, _, _)| *workspace)
            .collect();
        let args = if let [only] = workspaces.as_slice() {
            query.start(*only, replacement.as_deref())
        } else {
            inner.results.replace(Results::across(workspaces.len()));
            query.start_across(&workspaces, replacement.as_deref())
        };
        inner.query.replace(query);
        match inner.engine.run("search.start", args) {
            Ok(answer) => {
                inner
                    .search
                    .set(answer.get("search").and_then(Value::as_u64));
                inner.summary.set_text("Searching...");
                self.poll_soon();
            }
            Err(failure) => {
                inner.search.set(None);
                // A pattern half typed is not a fault to report.
                inner.summary.set_text(&failure.message);
            }
        }
    }

    fn cancel(&self) {
        if let Some(search) = self.inner.search.take() {
            let _ = self
                .inner
                .engine
                .run("search.cancel", json!({ "search": search }));
        }
    }

    fn poll_soon(&self) {
        let generation = self.inner.generation.get();
        let weak = Rc::downgrade(&self.inner);
        glib::timeout_add_local(POLL, move || {
            let Some(inner) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if inner.generation.get() != generation {
                return glib::ControlFlow::Break;
            }
            let running = Self { inner }.poll();
            if running {
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });
    }

    /// Takes in what the search has found since the last poll. Whether
    /// it is still running.
    fn poll(&self) -> bool {
        let inner = &self.inner;
        let Some(search) = inner.search.get() else {
            return false;
        };
        let after = inner.results.borrow().after();
        let after_args = inner.results.borrow().after_args();
        let answer = match inner.engine.run(
            "search.poll",
            json!({ "search": search, "after": after_args }),
        ) {
            Ok(answer) => answer,
            Err(failure) => {
                inner.summary.set_text(&failure.message);
                return false;
            }
        };
        let new = inner.results.borrow_mut().take(&answer);
        if new > 0 {
            let rows: Vec<glib::BoxedAnyObject> = {
                let results = inner.results.borrow();
                results
                    .rows()
                    .into_iter()
                    .filter(|row| {
                        let file = match row {
                            Row::File(file) | Row::Hit(file, _) => *file,
                        };
                        file >= after
                    })
                    .map(glib::BoxedAnyObject::new)
                    .collect()
            };
            inner.store.extend_from_slice(&rows);
        }
        let results = inner.results.borrow();
        let summary = match inner.note.borrow().as_deref() {
            Some(note) => format!("{note}. {}", results.summary()),
            None => results.summary(),
        };
        inner.summary.set_text(&summary);
        inner
            .replace_all
            .set_sensitive(results.progress.matches > 0);
        !results.progress.done
    }

    /// Asks whether the files searched are still as they were, and says
    /// so if any is not: when the window comes to the front, and after a
    /// save. The rows of a listed file that has changed are drawn
    /// fainter; a file that had no match and has changed may have one
    /// now, and has no row to show it.
    pub fn check_stale(&self) {
        self.current_preview();
    }

    fn current_preview(&self) -> bool {
        let inner = &self.inner;
        let Some(search) = inner.search.get() else {
            return false;
        };
        {
            let results = inner.results.borrow();
            if !results.progress.done || results.files.is_empty() {
                return false;
            }
        }
        let Ok(answer) = inner
            .engine
            .run("search.stale", json!({ "search": search }))
        else {
            return false;
        };
        if !inner.results.borrow_mut().mark_stale(&answer) {
            return !inner.results.borrow().is_stale();
        }
        inner.stale.set_visible(inner.results.borrow().is_stale());
        // Every row is made again, fainter or not: the list would keep
        // the rows it has for the same items. The selection stays.
        let selected = inner.selection.selected();
        let rows: Vec<glib::BoxedAnyObject> = inner
            .results
            .borrow()
            .rows()
            .into_iter()
            .map(glib::BoxedAnyObject::new)
            .collect();
        inner.filling.set(true);
        inner.store.splice(0, inner.store.n_items(), &rows);
        if selected != gtk::INVALID_LIST_POSITION {
            inner.selection.set_selected(selected);
        }
        inner.filling.set(false);
        !inner.results.borrow().is_stale()
    }

    /// Shows the selected row's match in the editor.
    fn show_selected(&self, focus: bool) {
        let inner = &self.inner;
        let Some(row) = inner.selection.selected_item().as_ref().and_then(row_of) else {
            return;
        };
        let found = {
            let results = inner.results.borrow();
            results
                .hit(row)
                .and_then(|(file, hit)| Some((inner.whole(&file.path)?, hit.clone())))
        };
        let Some((path, hit)) = found else { return };
        inner.history.borrow_mut().add(&inner.field.text());
        if let Some(open) = inner.open.borrow().as_ref() {
            open(&path, &hit, focus);
        }
        // Opening a tab puts the keyboard in its editor; a match only
        // shown leaves it on the row.
        if !focus {
            self.select(inner.selection.selected());
        }
    }

    /// Selects the row at `position`, with the keyboard on it.
    fn select(&self, position: u32) {
        // scroll_to moves the keyboard only within the list.
        self.inner.list.grab_focus();
        self.inner.list.scroll_to(
            position,
            gtk::ListScrollFlags::FOCUS | gtk::ListScrollFlags::SELECT,
            None,
        );
    }

    /// Leaves the selected row out of Replace All, or takes it back in.
    fn toggle_left_out(&self) {
        let inner = &self.inner;
        let position = inner.selection.selected();
        let Some(row) = inner.selection.selected_item().as_ref().and_then(row_of) else {
            return;
        };
        inner
            .left_out
            .borrow_mut()
            .toggle(&inner.results.borrow(), row);
        // Draw the rows of its file again.
        let file = match row {
            Row::File(file) | Row::Hit(file, _) => file,
        };
        let (first, count) = {
            let rows = inner.results.borrow().rows();
            let first = rows
                .iter()
                .position(|each| *each == Row::File(file))
                .unwrap_or(0);
            let count = rows[first..]
                .iter()
                .skip(1)
                .take_while(|each| matches!(each, Row::Hit(of, _) if *of == file))
                .count()
                + 1;
            (first, count)
        };
        let fresh: Vec<glib::BoxedAnyObject> = (first..first + count)
            .filter_map(|at| inner.store.item(at as u32).as_ref().and_then(row_of))
            .map(glib::BoxedAnyObject::new)
            .collect();
        inner.store.splice(first as u32, count as u32, &fresh);
        self.select(position);
    }

    /// Asks before replacing every match in the folder, then does.
    fn ask_replace(&self) {
        let inner = &self.inner;
        let query = inner.query.borrow().clone();
        let Some(preview) = inner.search.get() else {
            return;
        };
        if query.pattern.is_empty() || query != self.query_now() || !self.current_preview() {
            return;
        }
        if inner.results.borrow().progress.truncated || inner.results.borrow().progress.cancelled {
            self.tell(
                "The preview is incomplete",
                "Narrow the search to preview every replacement.",
            );
            return;
        }
        let excluded = inner.left_out.borrow().clone();
        let replacement = inner.replace.text().to_string();
        let (heading, body) = search::replace_question(
            &query.pattern,
            &replacement,
            &inner.results.borrow(),
            &inner.left_out.borrow(),
        );
        let alert = adw::AlertDialog::new(Some(&heading), Some(&body));
        alert.add_responses(&[("cancel", "Cancel"), ("replace", "Replace All")]);
        alert.set_response_appearance("replace", adw::ResponseAppearance::Destructive);
        alert.set_default_response(Some("replace"));
        alert.set_close_response("cancel");
        let weak = Rc::downgrade(inner);
        alert.connect_response(None, move |_, response| {
            if response != "replace" {
                return;
            }
            if let Some(inner) = weak.upgrade() {
                let panel = Self { inner };
                if panel.inner.search.get() == Some(preview)
                    && panel.query_now() == query
                    && panel.inner.replace.text().as_str() == replacement.as_str()
                    && *panel.inner.left_out.borrow() == excluded
                    && panel.current_preview()
                {
                    panel.replace(&query, &replacement, preview);
                }
            }
        });
        alert.present(Some(&inner.widget));
    }

    fn replace(&self, query: &Query, replacement: &str, preview: u64) {
        let inner = &self.inner;
        let folders = inner.folders.borrow().clone();
        let several = folders.len() > 1;
        let mut answers = Vec::new();
        let mut undos = Vec::new();
        for (place, (workspace, _, _)) in folders.iter().enumerate() {
            let left_out = if several {
                inner.left_out.borrow().of_folder(place)
            } else {
                inner.left_out.borrow().clone()
            };
            let mut args = query.replace(*workspace, replacement, &left_out);
            args["search"] = json!(preview);
            match inner.engine.run("search.replace", args) {
                Ok(answer) => {
                    undos.extend(answer.get("undo").and_then(Value::as_u64));
                    answers.push(answer);
                }
                Err(failure) => {
                    crate::log::problem("a replace in files did not run", &failure.message);
                    self.tell("The files could not be changed", &failure.message);
                }
            }
        }
        if answers.is_empty() {
            return;
        }
        inner.undo.set_visible(!undos.is_empty());
        inner.last_replace.replace(undos);
        let merged = search::merged(&answers);
        let (line, more) = search::replace_outcome(&merged);
        self.after_writing(&line, more, &merged);
    }

    /// Whether the last Replace All can be undone.
    pub fn can_undo(&self) -> bool {
        !self.inner.last_replace.borrow().is_empty()
    }

    /// Undo Replace in Files: puts back the files the last Replace All
    /// wrote, as they were before it.
    pub fn undo(&self) {
        let inner = &self.inner;
        let undos = inner.last_replace.take();
        if undos.is_empty() {
            return;
        }
        inner.undo.set_visible(false);
        let mut answers = Vec::new();
        for undo in undos {
            match inner.engine.run("search.undo", json!({ "undo": undo })) {
                Ok(answer) => {
                    if answer["skipped"].as_array().is_some_and(|v| !v.is_empty()) {
                        inner.last_replace.borrow_mut().push(undo);
                        inner.undo.set_visible(true);
                        inner
                            .undo
                            .set_tooltip_text(Some("Resolve unsaved edits and retry Undo"));
                    }
                    answers.push(answer);
                }
                Err(failure) => {
                    crate::log::problem("an undo of a replace did not run", &failure.message);
                    self.tell("The files could not be put back", &failure.message);
                }
            }
        }
        if !answers.is_empty() {
            let merged = search::merged(&answers);
            let (line, more) = search::undo_outcome(&merged);
            self.after_writing(&line, more, &merged);
        }
    }

    /// After files were written: open documents are drawn again, the
    /// search runs again, and what happened is said.
    fn after_writing(&self, line: &str, more: Option<String>, answer: &Value) {
        let reloaded: Vec<u64> = answer
            .get("reloaded")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .collect();
        if let Some(written) = self.inner.written.borrow().as_ref() {
            written(&reloaded);
        }
        self.start();
        self.inner.note.replace(Some(line.to_owned()));
        self.inner.summary.set_text(line);
        if let Some(more) = more {
            self.tell(line, &more);
        }
    }

    fn tell(&self, heading: &str, body: &str) {
        let alert = adw::AlertDialog::new(Some(heading), Some(body));
        alert.add_response("ok", "OK");
        alert.present(Some(&self.inner.widget));
    }
}

impl Inner {
    /// The whole path of a file of the results.
    fn whole(&self, path: &str) -> Option<PathBuf> {
        let folders = self.folders.borrow();
        if let [(_, root, _)] = folders.as_slice() {
            return Some(root.join(path));
        }
        // A place a server named outside every folder.
        if Path::new(path).is_absolute() {
            return Some(PathBuf::from(path));
        }
        let (place, relative) = drift_shell::window_folders::split(path)?;
        Some(folders.get(place)?.1.join(relative))
    }

    /// A file of the results as its row names it: of several folders,
    /// from its folder's name.
    fn shown_path(&self, path: &str) -> String {
        let folders = self.folders.borrow();
        if folders.len() < 2 {
            return path.to_owned();
        }
        match drift_shell::window_folders::split(path) {
            Some((place, relative)) => match folders.get(place) {
                Some((_, _, name)) => format!("{name}/{relative}"),
                None => relative,
            },
            None => path.to_owned(),
        }
    }

    /// What a row says, in Pango's markup.
    fn markup(&self, row: Row) -> String {
        let results = self.results.borrow();
        let left_out = self.left_out.borrow().is_left_out(&results, row);
        let Some((file, hit)) = results.hit(row) else {
            return String::new();
        };
        let text = match row {
            Row::File(_) => {
                let shown = self.shown_path(&file.path);
                let (folder, name) = match shown.rsplit_once('/') {
                    Some((folder, name)) => (folder, name),
                    None => ("", shown.as_str()),
                };
                format!(
                    "<b>{}</b>  <span alpha=\"60%\">{}</span>  <span alpha=\"60%\" size=\"small\">{}</span>",
                    glib::markup_escape_text(name),
                    glib::markup_escape_text(folder),
                    file.hits.len()
                )
            }
            Row::Hit(..) => {
                let (before, matched, after) = hit.excerpt(LEAD);
                let found = match &hit.replaced {
                    Some(replaced) => format!(
                        "<span background=\"#e0606050\" strikethrough=\"true\">{}</span><span background=\"#60c06050\">{}</span>",
                        glib::markup_escape_text(&matched),
                        glib::markup_escape_text(replaced)
                    ),
                    None => format!(
                        "<span background=\"#f0c04050\">{}</span>",
                        glib::markup_escape_text(&matched)
                    ),
                };
                format!(
                    "<span alpha=\"50%\" size=\"small\">{}</span>  {}{}{}",
                    hit.line + 1,
                    glib::markup_escape_text(&before),
                    found,
                    glib::markup_escape_text(&after)
                )
            }
        };
        if left_out {
            format!("<span strikethrough=\"true\" alpha=\"50%\">{text}</span>")
        } else if results.is_stale_row(row) {
            // A match in a file that has changed since may not be there
            // any more: fainter, as on the Mac.
            format!("<span alpha=\"45%\">{text}</span>")
        } else {
            text
        }
    }
}

fn row_of(item: &glib::Object) -> Option<Row> {
    item.downcast_ref::<glib::BoxedAnyObject>()
        .and_then(|boxed| boxed.try_borrow::<Row>().ok().map(|row| *row))
}

/// The panel's look.
pub fn style() -> String {
    ".drift-search-controls { padding: 8px 8px 6px 8px; }
     .drift-search-option { min-width: 22px; padding: 0 4px; font-family: monospace; font-size: 0.85em; }
     .drift-search-summary { font-size: 0.85em; opacity: 0.7; padding: 2px 2px 0 2px; }
     .drift-search-files { font-size: 0.85em; }
     .drift-search-results row { padding: 1px 8px; }"
        .to_owned()
}
