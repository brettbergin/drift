//! The Flow Console (Flow > Flow Console): everything that sets what Flow
//! looks for in the window's folder, in a tab of its own, and changed
//! there. Down its side: Overview, Sources & Sinks, Assertions
//! (`console/assertions.rs`), Reviews, and Look. Overview and Assertions
//! say first how the gate, the seal and the assertions stand. What it
//! shows is the engine's `flow.config`; every
//! change is a `flow.config_edit`, written to `.drift/flow.toml` as text
//! with its comments and order kept, against the version last read, so a
//! change made by hand meanwhile is never written over. After a change a
//! look is made again if one has been, and the rules are checked again.
//!
//! What is not drawing is `drift_shell::flow_console`.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};

use crate::window::{WeakWindow, Window};

mod assertions;
mod capabilities;
use drift_shell::arch;
use drift_shell::assertions as assertions_model;
use drift_shell::assertions::Draft as Assertion;
use drift_shell::assertions::Reread;
use drift_shell::flow_console::{self, Config, Rule, Section};

/// A rule being written in the console's form, kept as it is typed so
/// that drawing again does not lose it.
#[derive(Clone, Debug, Default)]
struct Draft {
    example: String,
    guided: bool,
    what: String,
    language: Option<String>,
    name: String,
    kind: String,
    symbols: String,
    query: String,
    /// A sink's argument judged, as typed: blank for all of them.
    argument: String,
    builds: bool,
}

impl Draft {
    fn entry(&self) -> Value {
        let mut entry = json!({
            "name": self.name.trim(),
            "kind": self.kind.trim(),
            "symbols": flow_console::names(&self.symbols),
        });
        if let Some(language) = &self.language {
            entry["language"] = json!(language);
        }
        if !self.query.trim().is_empty() {
            entry["query"] = json!(self.query.trim());
        }
        if self.what == "sink" {
            if let Ok(argument) = self.argument.trim().parse::<u64>() {
                entry["argument"] = json!(argument);
            }
            if self.builds {
                entry["builds"] = json!(true);
            }
        }
        entry
    }
}

/// What a try of a rule found: the places, or why none.
#[derive(Clone, Debug, Default)]
struct Tried {
    places: Vec<(String, u64, u64, String)>,
    truncated: bool,
    problem: Option<String>,
}

/// The widest a section's column is drawn: it takes the width there
/// is up to this, and past it the lines are too long to read.
const WIDEST: i32 = 1040;

/// How long after a file of the folder's changes it is read again: the
/// changes one action makes come together, and are read once.
const SETTLE: std::time::Duration = std::time::Duration::from_millis(120);

/// A section's page: its groups down one column.
pub(super) struct Page {
    column: gtk::Box,
}

impl Page {
    /// Adds a group under the ones there.
    pub(super) fn add(&self, group: &impl IsA<gtk::Widget>) {
        self.column.append(group);
    }
}

/// One part of a section, drawn again by itself: a part whose `sign`
/// is as it was when it was drawn is left as it is, with its rows and
/// where it is scrolled to. Laying out a long list again is what makes
/// a window wait, so what did not change is not drawn again.
struct Slot {
    key: &'static str,
    /// What it was drawn from, in short; None for a part that is always
    /// drawn again.
    sign: Option<u64>,
    holder: gtk::Box,
}

/// A section as it is drawn in one pane.
struct Built {
    section: Section,
    scroller: gtk::ScrolledWindow,
    slots: Vec<Slot>,
}

/// One pane's view of the console.
#[derive(Clone)]
struct Parts {
    root: gtk::Box,
    side: gtk::ListBox,
    holder: gtk::Box,
    built: Rc<RefCell<Option<Built>>>,
}

/// What a part is drawn from, in short.
pub(super) fn sign_of(of: &impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    of.hash(&mut hasher);
    hasher.finish()
}

/// The window's Flow Console.
pub struct Console {
    window: WeakWindow,
    config: RefCell<Option<Config>>,
    failure: RefCell<Option<String>>,
    section: Cell<Section>,
    filter: RefCell<String>,
    views: RefCell<Vec<Parts>>,
    monitor: RefCell<Option<(PathBuf, gio::FileMonitor)>>,
    /// Which rows are open, by a key of each, so drawing again keeps them.
    open: RefCell<HashSet<String>>,
    /// The forms, as typed: a new rule, each folder rule being changed
    /// (by its key), and a new requirement.
    adding: RefCell<Draft>,
    changing: RefCell<std::collections::HashMap<String, Draft>>,
    /// An assertion being added, and each one being changed, by its key.
    asserting: RefCell<Assertion>,
    assert_changing: RefCell<std::collections::HashMap<String, Assertion>>,
    /// What a form's "What Would This Break?" last found, by its key.
    previews: RefCell<std::collections::HashMap<String, assertions::Preview>>,
    /// How the gate, the seal, and what is accepted stand, as last read;
    /// the count of the readings asked for; and what is being done to
    /// them now.
    stands: RefCell<assertions::Stands>,
    stands_asked: Cell<u64>,
    /// The gate's check of what is not pushed, which is slow: the one
    /// that is out on a thread of its own, and its last answer kept.
    rechecks: RefCell<drift_shell::gate_recheck::Rechecks>,
    busy: Cell<Option<&'static str>>,
    /// What the last try found, by the key of the form it was of.
    tried: RefCell<std::collections::HashMap<String, Tried>>,
    /// Drawing: what the controls do while they are set is not a change.
    drawing: Cell<bool>,
    /// How many times more of a long list was asked for, by its key.
    more: RefCell<std::collections::HashMap<String, usize>>,
    /// What changes to the folder's files ask to be read again, once
    /// they have settled, and the timer that waits for that.
    reread: Cell<Reread>,
    settling: RefCell<Option<glib::SourceId>>,
    /// The Capabilities section's census, packages and lock.
    caps: RefCell<capabilities::Caps>,
    /// Which part of Assertions is shown: it stays the one chosen
    /// through every drawing and reading.
    pane: Cell<assertions_model::Pane>,
    /// The assertion forms the person has changed something in, by
    /// their keys: only those are told what is wrong with them.
    touched: RefCell<HashSet<String>>,
}

/// Escapes `text` for a row's title, which libadwaita reads as markup.
fn esc(text: &str) -> String {
    glib::markup_escape_text(text).to_string()
}

fn key_of(rule: &Rule) -> String {
    format!(
        "{}|{}|{}|{}",
        rule.from,
        rule.what,
        rule.language.as_deref().unwrap_or("*"),
        rule.name
    )
}

fn draft_of(rule: &Rule) -> Draft {
    Draft {
        example: String::new(),
        guided: false,
        what: rule.what.clone(),
        language: rule.language.clone(),
        name: rule.name.clone(),
        kind: rule.kind.clone(),
        symbols: rule.symbols.join(", "),
        query: rule.query.clone().unwrap_or_default(),
        argument: rule.argument.map(|at| at.to_string()).unwrap_or_default(),
        builds: rule.builds,
    }
}

fn button(label: &str, suggested: bool) -> gtk::Button {
    let button = gtk::Button::with_label(label);
    button.set_valign(gtk::Align::Center);
    if suggested {
        button.add_css_class("suggested-action");
    } else {
        button.add_css_class("flat");
    }
    button
}

impl Console {
    /// The console of `window`'s folder, with nothing read yet.
    pub fn new(window: &Window) -> Rc<Self> {
        Rc::new(Self {
            window: window.downgrade(),
            config: RefCell::new(None),
            failure: RefCell::new(None),
            section: Cell::new(Section::Overview),
            filter: RefCell::new(String::new()),
            views: RefCell::new(Vec::new()),
            monitor: RefCell::new(None),
            open: RefCell::new(HashSet::new()),
            adding: RefCell::new(Draft {
                what: "sink".to_owned(),
                ..Draft::default()
            }),
            changing: RefCell::new(std::collections::HashMap::new()),
            asserting: RefCell::new(Assertion::new()),
            assert_changing: RefCell::new(std::collections::HashMap::new()),
            previews: RefCell::new(std::collections::HashMap::new()),
            stands: RefCell::new(assertions::Stands::default()),
            stands_asked: Cell::new(0),
            rechecks: RefCell::new(drift_shell::gate_recheck::Rechecks::default()),
            busy: Cell::new(None),
            tried: RefCell::new(std::collections::HashMap::new()),
            drawing: Cell::new(false),
            more: RefCell::new(std::collections::HashMap::new()),
            reread: Cell::new(Reread::Nothing),
            settling: RefCell::new(None),
            caps: RefCell::new(capabilities::Caps::default()),
            pane: Cell::new(assertions_model::Pane::Assertions),
            touched: RefCell::new(HashSet::new()),
        })
    }

    /// Shows `section`.
    pub fn show(self: &Rc<Self>, section: Section) {
        self.section.set(section);
        if section == Section::Capabilities {
            self.capabilities_shown();
        }
        self.draw();
        // Overview and Assertions say how the gate and the seal stand:
        // asked now, if they never were.
        if matches!(section, Section::Overview | Section::Requirements)
            && self.stands_asked.get() == 0
        {
            self.read_stands();
        }
    }

    /// Lets go of what it watches: its tab closed.
    pub fn close(&self) {
        if let Some((_, monitor)) = self.monitor.borrow_mut().take() {
            monitor.cancel();
        }
        if let Some(source) = self.settling.borrow_mut().take() {
            source.remove();
        }
        self.close_capabilities();
        self.views.borrow_mut().clear();
    }

    /// A view of it for a pane.
    pub fn view(self: &Rc<Self>) -> gtk::Widget {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.add_css_class("drift-console");
        root.set_hexpand(true);
        root.set_vexpand(true);
        root.set_focusable(true);
        let side = gtk::ListBox::new();
        side.add_css_class("navigation-sidebar");
        side.set_selection_mode(gtk::SelectionMode::Single);
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroller.set_child(Some(&side));
        scroller.set_size_request(210, -1);
        root.append(&scroller);
        root.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
        holder.set_hexpand(true);
        holder.set_vexpand(true);
        root.append(&holder);
        let weak = Rc::downgrade(self);
        side.connect_row_selected(move |_, row| {
            let Some(console) = weak.upgrade() else {
                return;
            };
            let Some(row) = row else {
                return;
            };
            if console.drawing.get() {
                return;
            }
            let index = usize::try_from(row.index()).unwrap_or_default();
            if let Some(section) = Section::ALL.get(index).copied()
                && section != console.section.get()
            {
                // Not while the list is in the middle of choosing.
                glib::idle_add_local_once(move || console.show(section));
            }
        });
        let parts = Parts {
            root: root.clone(),
            side,
            holder,
            built: Rc::new(RefCell::new(None)),
        };
        self.draw_parts(&parts, None);
        self.views.borrow_mut().push(parts);
        root.upcast()
    }

    /// Forgets a pane's view.
    pub fn drop_view(&self, view: &gtk::Widget) {
        self.views
            .borrow_mut()
            .retain(|parts| parts.root.upcast_ref::<gtk::Widget>() != view);
    }

    // MARK: Reading and writing

    /// Reads the configuration again and draws it.
    pub fn refresh(self: &Rc<Self>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        // This reading answers for whatever waited to be read.
        self.reread.set(Reread::Nothing);
        if let Some(source) = self.settling.borrow_mut().take() {
            source.remove();
        }
        let Some((workspace, root)) = window.workspace() else {
            self.failure.replace(Some(
                "Open a project folder to use the Flow Console.".to_owned(),
            ));
            self.config.replace(None);
            self.draw();
            return;
        };
        match window
            .engine()
            .run("flow.config", json!({ "workspace": workspace }))
            .map(serde_json::from_value::<Config>)
        {
            Ok(Ok(config)) => {
                if !config.requirements.is_empty() {
                    super::check_soon(&window);
                }
                // A form that is not open shows the file as it is now.
                let open = self.open.borrow();
                self.assert_changing
                    .borrow_mut()
                    .retain(|key, _| open.contains(&assertions::form_key(key)));
                drop(open);
                self.config.replace(Some(config));
                self.failure.replace(None);
            }
            Ok(Err(error)) => {
                crate::log::problem(
                    "flow.config answered what was not understood",
                    &error.to_string(),
                );
                self.failure
                    .replace(Some("What Flow looks for could not be read".to_owned()));
            }
            Err(failure) => {
                self.failure.replace(Some(format!(
                    "What Flow looks for could not be read: {}",
                    failure.message
                )));
            }
        }
        self.watch(&root);
        self.draw();
        self.read_stands();
    }

    /// Watches the folder's `.drift`, so a change made by hand, or by a
    /// mark or a review, shows here.
    fn watch(self: &Rc<Self>, root: &Path) {
        // `.drift` once there is one; until then the folder, to see it come.
        let drift = root.join(".drift");
        let folder = if drift.is_dir() {
            drift
        } else {
            root.to_path_buf()
        };
        if self
            .monitor
            .borrow()
            .as_ref()
            .is_some_and(|(watched, _)| *watched == folder)
        {
            return;
        }
        let Ok(monitor) = gio::File::for_path(&folder)
            .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        else {
            return;
        };
        let weak = Rc::downgrade(self);
        monitor.connect_changed(move |_, file, _, _| {
            let asks = file
                .basename()
                .and_then(|name| name.to_str().map(assertions_model::reread))
                .unwrap_or(Reread::Nothing);
            if let Some(console) = weak.upgrade() {
                console.read_soon(asks);
            }
        });
        if let Some((_, old)) = self.monitor.replace(Some((folder, monitor))) {
            old.cancel();
        }
    }

    /// A file of the folder's changed and asks for `asks` to be read
    /// again. One action writes several files, and each write is seen
    /// more than once: what they ask is read once, a moment after the
    /// first, and no more than the most any of them asks.
    fn read_soon(self: &Rc<Self>, asks: Reread) {
        if asks == Reread::Nothing {
            return;
        }
        self.reread.set(self.reread.get().max(asks));
        if self.settling.borrow().is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(SETTLE, move || {
            let Some(console) = weak.upgrade() else {
                return;
            };
            console.settling.replace(None);
            match console.reread.replace(Reread::Nothing) {
                Reread::Nothing => {}
                Reread::Stands => console.read_stands(),
                Reread::Config => console.refresh(),
            }
        });
        self.settling.replace(Some(source));
    }

    /// Makes `edits` to the folder's rules, says `said` once they are, and
    /// makes a look and a check again.
    fn apply(self: &Rc<Self>, edits: Vec<Value>, said: &str) -> bool {
        let Some(window) = self.window.upgrade() else {
            return false;
        };
        let Some((workspace, _)) = window.workspace() else {
            return false;
        };
        let version = self
            .config
            .borrow()
            .as_ref()
            .map(|config| config.version.clone());
        let mut args = json!({ "workspace": workspace, "edits": edits });
        if let Some(version) = version {
            args["version"] = json!(version);
        }
        match window.engine().run("flow.config_edit", args) {
            Ok(answer) => {
                if answer.get("changed").and_then(Value::as_bool) == Some(true) {
                    window.say(said);
                    super::config_changed(&window);
                }
                self.refresh();
                true
            }
            Err(failure) if failure.code == "changed" => {
                window.say("The rules were changed meanwhile: here they are as they are now");
                self.refresh();
                false
            }
            Err(failure) => {
                window.say(&format!("Not written: {}", failure.message));
                false
            }
        }
    }

    /// Finds what a rule would find before it is written, for the form
    /// `key`.
    fn try_rule(self: &Rc<Self>, key: &str, draft: &Draft) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let Some((workspace, _)) = window.workspace() else {
            return;
        };
        let Some(language) = draft.language.clone().or_else(|| {
            self.config
                .borrow()
                .as_ref()
                .and_then(|config| config.languages().first().cloned())
        }) else {
            return;
        };
        let mut args = json!({
            "workspace": workspace,
            "as": draft.what,
            "language": language,
            "symbols": flow_console::names(&draft.symbols),
        });
        if !draft.query.trim().is_empty() {
            args["query"] = json!(draft.query.trim());
        }
        let tried = match window.engine().run("flow.config_try", args) {
            Ok(answer) => Tried {
                places: answer
                    .get("places")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|place| {
                        (
                            place
                                .get("file")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_owned(),
                            place
                                .get("line")
                                .and_then(Value::as_u64)
                                .unwrap_or_default(),
                            place
                                .get("column")
                                .and_then(Value::as_u64)
                                .unwrap_or_default(),
                            place
                                .get("text")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_owned(),
                        )
                    })
                    .collect(),
                truncated: answer.get("truncated").and_then(Value::as_bool) == Some(true),
                problem: answer
                    .get("problem")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            },
            Err(failure) => Tried {
                problem: Some(failure.message),
                ..Tried::default()
            },
        };
        self.tried.borrow_mut().insert(key.to_owned(), tried);
        self.draw();
    }

    // MARK: Drawing

    /// Draws every view again: each part of the section whose making
    /// changed, and no other.
    pub fn draw(self: &Rc<Self>) {
        let views: Vec<Parts> = self.views.borrow().clone();
        for parts in views {
            self.draw_parts(&parts, None);
        }
    }

    /// Draws one part of the section again in every view, if the
    /// section has it: what changes often (how far a census or a check
    /// has read) is drawn by itself.
    pub(super) fn draw_part(self: &Rc<Self>, key: &'static str) {
        let views: Vec<Parts> = self.views.borrow().clone();
        for parts in views {
            self.draw_parts(&parts, Some(key));
            if key == "census" {
                // Its tab counts what it found.
                self.draw_parts(&parts, Some("panes"));
            }
        }
    }

    /// The parts of the section as it stands, each with what it is
    /// drawn from in short, or None for one always drawn again.
    fn plan(self: &Rc<Self>, checked: Option<&arch::Progress>) -> Vec<(&'static str, Option<u64>)> {
        let config = self.config.borrow();
        match (&*config, &*self.failure.borrow()) {
            (_, Some(_)) => vec![("failure", None)],
            (None, None) => vec![("reading", None)],
            (Some(config), None) => {
                let mut plan: Vec<(&'static str, Option<u64>)> = Vec::new();
                if config.problem.is_some() {
                    plan.push(("problem", None));
                }
                if self.section.get() == Section::Requirements {
                    plan.extend(self.assertion_parts(config, checked));
                } else if self.section.get() == Section::Capabilities {
                    plan.extend(self.capability_parts(config, checked));
                } else {
                    plan.push(("all", None));
                }
                plan
            }
        }
    }

    /// Draws the part `key` into `page`.
    fn draw_slot(
        self: &Rc<Self>,
        key: &str,
        page: &Page,
        config: Option<&Config>,
        checked: Option<&arch::Progress>,
    ) {
        let said = |title: &str, description: Option<&str>| {
            let group = adw::PreferencesGroup::new();
            group.set_title(&esc(title));
            if let Some(description) = description {
                group.set_description(Some(&esc(description)));
            }
            page.add(&group);
        };
        match (key, config) {
            ("failure", _) => said(&self.failure.borrow().clone().unwrap_or_default(), None),
            ("reading", _) => said("Reading what Flow looks for", None),
            ("problem", Some(config)) => said(
                "This folder's rules cannot be read",
                Some(&format!(
                    "{}. Until it is fixed by hand, none of the folder's rules are in force and nothing here can be written.",
                    config.problem.clone().unwrap_or_default()
                )),
            ),
            ("all", Some(config)) => match self.section.get() {
                Section::Overview => self.overview(page, config, checked),
                Section::Rules => self.rules(page, config),
                Section::Reviews => self.reviews(page, config),
                Section::Look => self.look(page, config),
                Section::Requirements | Section::Capabilities => {}
            },
            (key, Some(config)) if key.starts_with("caps") => {
                self.capability_part(key, page, config, checked);
            }
            (key, Some(config)) => self.assertion_part(key, page, config, checked),
            _ => {}
        }
    }

    fn draw_parts(self: &Rc<Self>, parts: &Parts, only: Option<&'static str>) {
        self.drawing.set(true);
        let window = self.window.upgrade();
        let checked = window.as_ref().and_then(super::checked);
        let config = self.config.borrow().clone();
        if only.is_none() {
            // The side: each section, with its count.
            while let Some(row) = parts.side.first_child() {
                parts.side.remove(&row);
            }
            for section in Section::ALL {
                let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                let title = gtk::Label::new(Some(section.title()));
                title.set_xalign(0.0);
                title.set_hexpand(true);
                line.append(&title);
                if let Some(config) = &config {
                    let count = gtk::Label::new(Some(&flow_console::count(
                        config,
                        section,
                        checked.as_ref(),
                    )));
                    count.add_css_class("dim-label");
                    line.append(&count);
                }
                let row = gtk::ListBoxRow::new();
                row.set_child(Some(&line));
                parts.side.append(&row);
                if section == self.section.get() {
                    parts.side.select_row(Some(&row));
                }
            }
        }
        let plan = self.plan(checked.as_ref());
        let section = self.section.get();
        // The page as it is, if it is this section's with these parts:
        // then only what changed is drawn, and it stays scrolled where
        // it was.
        let same = parts.built.borrow().as_ref().is_some_and(|built| {
            built.section == section
                && built.slots.len() == plan.len()
                && built
                    .slots
                    .iter()
                    .zip(&plan)
                    .all(|(slot, (key, _))| slot.key == *key)
        });
        if !same {
            if only.is_some() {
                // Not this section's part: the whole of it is drawn
                // when it is next asked for.
                self.drawing.set(false);
                return;
            }
            while let Some(child) = parts.holder.first_child() {
                parts.holder.remove(&child);
            }
            let column = gtk::Box::new(gtk::Orientation::Vertical, 24);
            column.set_margin_top(24);
            column.set_margin_bottom(24);
            column.set_margin_start(12);
            column.set_margin_end(12);
            let slots: Vec<Slot> = plan
                .iter()
                .map(|(key, _)| {
                    let holder = gtk::Box::new(gtk::Orientation::Vertical, 24);
                    column.append(&holder);
                    Slot {
                        key,
                        // Not drawn yet: any sign differs from this.
                        sign: None,
                        holder,
                    }
                })
                .collect();
            // The column takes the width there is, up to what reads.
            let clamp = adw::Clamp::new();
            clamp.set_maximum_size(WIDEST);
            clamp.set_tightening_threshold(WIDEST - 240);
            clamp.set_child(Some(&column));
            let scroller = gtk::ScrolledWindow::new();
            scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
            scroller.set_vexpand(true);
            scroller.set_hexpand(true);
            scroller.set_child(Some(&clamp));
            parts.holder.append(&scroller);
            parts.built.replace(Some(Built {
                section,
                scroller,
                slots,
            }));
        }
        // Each part to draw: its holder, taken first, since drawing one
        // may ask for another drawing.
        let todo: Vec<(usize, &'static str, gtk::Box)> = parts
            .built
            .borrow()
            .as_ref()
            .map(|built| {
                built
                    .slots
                    .iter()
                    .zip(&plan)
                    .enumerate()
                    .filter(|(_, (slot, (key, sign)))| match only {
                        Some(only) => only == *key && (sign.is_none() || slot.sign != *sign),
                        // A page just made has nothing in it yet.
                        None => !same || sign.is_none() || slot.sign != *sign,
                    })
                    .map(|(at, (slot, (key, _)))| (at, *key, slot.holder.clone()))
                    .collect()
            })
            .unwrap_or_default();
        // Where the page is scrolled to, to put it back if a part is
        // drawn again from a control of its own (Show More): the page
        // must not move under the pointer.
        let mut moved = false;
        let scrolled = parts
            .built
            .borrow()
            .as_ref()
            .filter(|_| same && !todo.is_empty())
            .map(|built| (built.scroller.clone(), built.scroller.vadjustment().value()));
        for (at, key, holder) in todo {
            // The focus is not left in what is about to go: it would
            // be handed to the first control of the part, and the page
            // scrolled to that.
            if holder.focus_child().is_some() {
                parts.root.grab_focus();
                moved = true;
            }
            while let Some(child) = holder.first_child() {
                holder.remove(&child);
            }
            self.draw_slot(
                key,
                &Page {
                    column: holder.clone(),
                },
                config.as_ref(),
                checked.as_ref(),
            );
            // A part with nothing in it takes no room between the others.
            holder.set_visible(holder.first_child().is_some());
            if let Some(built) = parts.built.borrow_mut().as_mut()
                && let Some(slot) = built.slots.get_mut(at)
            {
                slot.sign = plan[at].1;
            }
        }
        if let Some((scroller, at)) = scrolled.filter(|_| moved) {
            // Once the new rows are laid out, over the next frames.
            let frames = Cell::new(0);
            scroller.add_tick_callback(move |scroller, _| {
                let adjustment = scroller.vadjustment();
                let most = (adjustment.upper() - adjustment.page_size()).max(0.0);
                if (adjustment.value() - at).abs() > 0.5 {
                    adjustment.set_value(at.min(most));
                }
                frames.set(frames.get() + 1);
                if frames.get() < 3 {
                    glib::ControlFlow::Continue
                } else {
                    glib::ControlFlow::Break
                }
            });
        }
        self.drawing.set(false);
    }

    fn overview(self: &Rc<Self>, page: &Page, config: &Config, checked: Option<&arch::Progress>) {
        let window = self.window.upgrade();
        // First, how things stand: the gate, the seal, the assertions.
        self.status(page, config, checked, false);
        let group = adw::PreferencesGroup::new();
        group.set_title("What Flow looks for here");
        group.set_description(Some(
            "Flow finds the ways, by calls, from where a stranger's data comes in (a source) to where it must not reach unchecked (a sink). It is reachability, not proof.",
        ));
        let row = |title: &str, subtitle: &str| {
            let row = adw::ActionRow::new();
            row.set_title(&esc(title));
            row.set_subtitle(&esc(subtitle));
            row
        };
        let file = row(
            "Rules file",
            &if config.exists {
                config.path.clone()
            } else {
                format!(
                    "{} (not written yet: the packs' rules are in force)",
                    config.path
                )
            },
        );
        group.add(&file);
        let languages = config.languages();
        group.add(&row(
            "Languages",
            &if languages.is_empty() {
                "No language here has a catalog".to_owned()
            } else {
                languages.join(", ")
            },
        ));
        let (on, off) = config.on_off();
        let rules = row(
            "Sources, sinks and marks",
            &format!("{on} switched on, {off} off"),
        );
        self.goes_to(&rules, Section::Rules);
        group.add(&rules);
        let reviews = row(
            "Reviews",
            &format!(
                "{} fine, {} needing a fix",
                config.reviews.fine, config.reviews.fix
            ),
        );
        self.goes_to(&reviews, Section::Reviews);
        group.add(&reviews);
        let look = row(
            "How far a look goes",
            &format!(
                "{} hops, {} paths at most{}",
                config.look.depth,
                config.look.limit,
                if config.tests { ", test files too" } else { "" }
            ),
        );
        self.goes_to(&look, Section::Look);
        group.add(&look);
        let last = window.as_ref().and_then(super::last_progress).map_or_else(
            || "No look made yet".to_owned(),
            |progress| progress.summary(false),
        );
        let looked = row("Last look", &last);
        let find = button("Find Flows", true);
        if let Some(window) = &window {
            let window = window.clone();
            find.connect_clicked(move |_| {
                let _ = gtk::prelude::WidgetExt::activate_action(
                    &window.window,
                    &format!("win.{}", drift_shell::commands::action_name("flow.find")),
                    None,
                );
            });
        }
        looked.add_suffix(&find);
        group.add(&looked);
        page.add(&group);
        let problems: Vec<String> = config
            .problems
            .iter()
            .cloned()
            .chain(config.reviews.problem.iter().cloned())
            .collect();
        if !problems.is_empty() {
            let group = adw::PreferencesGroup::new();
            group.set_title("Problems");
            for problem in problems {
                group.add(&row("", &problem));
            }
            page.add(&group);
        }
    }

    /// Makes `row` show `section` when it is chosen.
    pub(super) fn goes_to(self: &Rc<Self>, row: &adw::ActionRow, section: Section) {
        row.set_activatable(true);
        row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
        let weak = Rc::downgrade(self);
        row.connect_activated(move |_| {
            if let Some(console) = weak.upgrade() {
                console.show(section);
            }
        });
    }

    // MARK: Sources & Sinks

    fn rules(self: &Rc<Self>, page: &Page, config: &Config) {
        let hits = self
            .window
            .upgrade()
            .and_then(|window| super::last_progress(&window))
            .map(|progress| flow_console::hits(&progress.paths));
        // Filter, and a rule of the folder's own to add.
        let top = adw::PreferencesGroup::new();
        top.set_title("Sources &amp; Sinks");
        top.set_description(Some(
            "Every rule Flow knows here. Switching one off writes its name in disable; a rule of the folder's own takes the place of a pack's of the same name.",
        ));
        let filter = gtk::SearchEntry::new();
        filter.set_placeholder_text(Some("Filter by name, kind, language or symbol"));
        filter.set_text(&self.filter.borrow());
        filter.set_margin_bottom(6);
        let weak = Rc::downgrade(self);
        filter.connect_search_changed(move |entry| {
            if let Some(console) = weak.upgrade() {
                console.filter.replace(entry.text().to_string());
                let this = console.clone();
                glib::idle_add_local_once(move || {
                    this.draw();
                    this.focus_filter();
                });
            }
        });
        top.add(&filter);
        let adding = self.adding.borrow().clone();
        top.add(&self.rule_form("new", &adding, config, None));
        page.add(&top);
        let stray = config.stray_disabled();
        if !stray.is_empty() {
            let left = adw::PreferencesGroup::new();
            left.set_title("Switched Off, but No Rule Has the Name");
            left.set_description(Some(
                "Names in disable that no rule has now: left from a rule taken out, or misspelled.",
            ));
            for name in stray {
                let row = adw::ActionRow::new();
                row.set_title(&esc(&name));
                let take = button("Take Out", false);
                let weak = Rc::downgrade(self);
                let named = name.clone();
                take.connect_clicked(move |_| {
                    if let Some(console) = weak.upgrade() {
                        console.apply(
                            vec![flow_console::switch(&named, true)],
                            &format!("{named} is out of disable"),
                        );
                    }
                });
                row.add_suffix(&take);
                left.add(&row);
            }
            page.add(&left);
        }
        for group in config.groups(&self.filter.borrow()) {
            let shown = adw::PreferencesGroup::new();
            shown.set_title(&esc(&group.title));
            for index in group.rules {
                let rule = &config.rules[index];
                let hit = hits
                    .as_ref()
                    .map(|hits| hits.get(&rule.name).copied().unwrap_or_default());
                shown.add(&self.rule_row(rule, hit, config));
            }
            page.add(&shown);
        }
    }

    fn focus_filter(&self) {
        for parts in self.views.borrow().iter() {
            let mut next = parts.holder.first_child();
            while let Some(widget) = next {
                if let Some(entry) = find_search(&widget) {
                    entry.grab_focus();
                    entry.set_position(-1);
                    return;
                }
                next = widget.next_sibling();
            }
        }
    }

    fn rule_row(
        self: &Rc<Self>,
        rule: &Rule,
        hits: Option<usize>,
        config: &Config,
    ) -> adw::ExpanderRow {
        let key = key_of(rule);
        let row = adw::ExpanderRow::new();
        row.set_title(&esc(&rule.name));
        row.set_subtitle(&esc(&rule.detail()));
        if rule.overridden || !rule.on {
            row.add_css_class("dim-label");
        }
        if let Some(hits) = hits {
            let count = gtk::Label::new(Some(&match hits {
                0 => "no paths".to_owned(),
                1 => "1 path".to_owned(),
                n => format!("{n} paths"),
            }));
            count.add_css_class("dim-label");
            row.add_suffix(&count);
        }
        let switch = gtk::Switch::new();
        switch.set_active(rule.on);
        switch.set_valign(gtk::Align::Center);
        switch.set_tooltip_text(Some(
            "Switched on: looked for. Off: its name is in disable, in every language",
        ));
        let weak = Rc::downgrade(self);
        let name = rule.name.clone();
        switch.connect_state_set(move |_, on| {
            if let Some(console) = weak.upgrade()
                && !console.drawing.get()
            {
                let said = format!("{name} is switched {}", if on { "on" } else { "off" });
                console.apply(vec![flow_console::switch(&name, on)], &said);
            }
            glib::Propagation::Stop
        });
        row.add_suffix(&switch);
        // What it holds is made when it is first opened: a folder has
        // many rules, and most are never opened.
        let filled = Rc::new(Cell::new(false));
        let fill = {
            let weak = Rc::downgrade(self);
            let rule = rule.clone();
            let config = config.clone();
            let filled = filled.clone();
            move |row: &adw::ExpanderRow| {
                if filled.replace(true) {
                    return;
                }
                if let Some(console) = weak.upgrade() {
                    console.fill_rule(row, &rule, &config);
                }
            }
        };
        let open = self.open.borrow().contains(&key);
        if open {
            fill(&row);
            row.set_expanded(true);
        }
        let weak = Rc::downgrade(self);
        let opened = key.clone();
        row.connect_expanded_notify(move |row| {
            if row.is_expanded() {
                fill(row);
            }
            if let Some(console) = weak.upgrade()
                && !console.drawing.get()
            {
                if row.is_expanded() {
                    console.open.borrow_mut().insert(opened.clone());
                } else {
                    console.open.borrow_mut().remove(&opened);
                }
            }
        });
        row
    }

    /// What a rule's row holds once opened: its form if it is the
    /// folder's, or what it finds and a way to override it if a pack's.
    fn fill_rule(self: &Rc<Self>, row: &adw::ExpanderRow, rule: &Rule, config: &Config) {
        let key = key_of(rule);
        if rule.is_folders() {
            let draft = self
                .changing
                .borrow()
                .get(&key)
                .cloned()
                .unwrap_or_else(|| draft_of(rule));
            row.add_row(&self.rule_form(&key, &draft, config, Some(rule)));
        } else {
            let shows = |title: &str, text: &str| {
                let line = adw::ActionRow::new();
                line.set_title(&esc(title));
                line.set_subtitle(&esc(text));
                line.set_subtitle_selectable(true);
                line
            };
            if !rule.symbols.is_empty() {
                row.add_row(&shows("Calls of", &rule.symbols.join(", ")));
            }
            if let Some(query) = &rule.query {
                row.add_row(&shows("Query", query));
            }
            if let Some(argument) = rule.argument {
                row.add_row(&shows(
                    "Argument judged",
                    &format!("{argument}, from 0: the others are not looked at"),
                ));
            }
            if rule.builds {
                row.add_row(&shows(
                    "Builds what it hands on",
                    "A sink even when handed only what is written out",
                ));
            }
            let over = adw::ActionRow::new();
            over.set_title("Override in This Folder");
            over.set_subtitle("Copy it into .drift/flow.toml, to change it there");
            let copy = button("Copy", false);
            let weak = Rc::downgrade(self);
            let entry = rule.entry();
            let (what, name) = (rule.what.clone(), rule.name.clone());
            copy.connect_clicked(move |_| {
                if let Some(console) = weak.upgrade() {
                    let said = format!("{name} is now this folder's own, to change");
                    console.apply(vec![flow_console::put(&what, entry.clone(), None)], &said);
                }
            });
            over.add_suffix(&copy);
            row.add_row(&over);
        }
    }

    /// The form of a folder's rule: a new one (`key` "new"), or `rule`.
    fn rule_form(
        self: &Rc<Self>,
        key: &str,
        draft: &Draft,
        config: &Config,
        rule: Option<&Rule>,
    ) -> gtk::Widget {
        let holder = gtk::ListBox::new();
        holder.add_css_class("boxed-list");
        holder.set_selection_mode(gtk::SelectionMode::None);
        let form: gtk::Widget = if rule.is_none() {
            let expander = adw::ExpanderRow::new();
            expander.set_title("Create a rule from an example");
            expander
                .set_subtitle("A source, a sink, or a mark, found by names called or by a query");
            expander.set_expanded(self.open.borrow().contains(key));
            let weak = Rc::downgrade(self);
            let opened = key.to_owned();
            expander.connect_expanded_notify(move |row| {
                if let Some(console) = weak.upgrade()
                    && !console.drawing.get()
                {
                    if row.is_expanded() {
                        console.open.borrow_mut().insert(opened.clone());
                    } else {
                        console.open.borrow_mut().remove(&opened);
                    }
                }
            });
            holder.append(&expander);
            expander.upcast()
        } else {
            holder.clone().upcast()
        };
        let add = |row: &gtk::Widget| {
            if let Some(expander) = form.downcast_ref::<adw::ExpanderRow>() {
                expander.add_row(row);
            } else if let Some(list) = form.downcast_ref::<gtk::ListBox>() {
                list.append(row);
            }
        };
        let store = {
            let weak = Rc::downgrade(self);
            let key = key.to_owned();
            move |change: &dyn Fn(&mut Draft)| {
                if let Some(console) = weak.upgrade() {
                    if console.drawing.get() {
                        return;
                    }
                    console.tried.borrow_mut().remove(&key);
                    if key == "new" {
                        change(&mut console.adding.borrow_mut());
                    } else {
                        let mut changing = console.changing.borrow_mut();
                        if let Some(draft) = changing.get_mut(&key) {
                            change(draft);
                        }
                    }
                }
            }
        };
        if rule.is_some() && !self.changing.borrow().contains_key(key) {
            self.changing
                .borrow_mut()
                .insert(key.to_owned(), draft.clone());
        }
        let store = Rc::new(store);
        if rule.is_none() {
            let what = adw::ComboRow::new();
            what.set_title("1. What does the call do?");
            what.set_subtitle(
                "Source introduces data. Sink uses it. Mark identifies a step such as a check.",
            );
            let whats = ["source", "sink", "mark"];
            what.set_model(Some(&gtk::StringList::new(&["Source", "Sink", "Mark"])));
            what.set_selected(whats.iter().position(|w| *w == draft.what).unwrap_or(1) as u32);
            let s = store.clone();
            what.connect_selected_notify(move |row| {
                let chosen = whats
                    .get(row.selected() as usize)
                    .copied()
                    .unwrap_or("sink");
                s(&|draft: &mut Draft| draft.what = chosen.to_owned());
            });
            add(what.upcast_ref());
        }
        let languages = config.languages();
        let language = adw::ComboRow::new();
        language.set_title("Language");
        let mut names = vec!["Every language".to_owned()];
        names.extend(languages.iter().cloned());
        let titles: Vec<&str> = names.iter().map(String::as_str).collect();
        language.set_model(Some(&gtk::StringList::new(&titles)));
        let at = draft
            .language
            .as_ref()
            .and_then(|language| languages.iter().position(|l| l == language))
            .map_or(0, |index| index + 1);
        language.set_selected(at as u32);
        let s = store.clone();
        language.connect_selected_notify(move |row| {
            let chosen = row
                .selected()
                .checked_sub(1)
                .and_then(|index| languages.get(index as usize).cloned());
            s(&|draft: &mut Draft| draft.language = chosen.clone());
        });
        add(language.upcast_ref());
        let entry = |title: &str, text: &str, set: fn(&mut Draft, String)| {
            let row = adw::EntryRow::new();
            row.set_title(title);
            row.set_text(text);
            let s = store.clone();
            row.connect_changed(move |row| {
                let text = row.text().to_string();
                s(&|draft: &mut Draft| set(draft, text.clone()));
            });
            row
        };
        if rule.is_none() {
            let example = entry(
                "2. Enter a call, e.g. db.run_query(user_id)",
                &draft.example,
                |d, t| d.example = t,
            );
            add(example.upcast_ref());
            let guide = adw::ActionRow::new();
            guide.set_title("3. Choose what stays fixed");
            guide.set_subtitle(
                "Arguments may vary. Choose a language, then use Try It to check matches on disk.",
            );
            for (label, general) in [("Exact name", false), ("Any receiver", true)] {
                let choose = button(label, false);
                let weak = Rc::downgrade(self);
                let example = example.clone();
                choose.connect_clicked(move |_| {
                    let Some(console) = weak.upgrade() else {
                        return;
                    };
                    let Some(symbol) = flow_console::example_call(&example.text(), general) else {
                        example.set_title("Enter one call, such as db.run_query(q)");
                        example.grab_focus();
                        return;
                    };
                    {
                        let mut d = console.adding.borrow_mut();
                        d.guided = true;
                        if d.name.trim().is_empty() {
                            d.name = format!("{} {}", d.what, symbol);
                        }
                        if d.kind.trim().is_empty() {
                            d.kind = if d.what == "mark" { "check" } else { "custom" }.to_owned();
                        }
                        d.symbols = symbol;
                        d.query.clear();
                    }
                    console.tried.borrow_mut().remove("new");
                    console.draw();
                });
                guide.add_suffix(&choose);
            }
            add(guide.upcast_ref());
        }
        add(entry("Name", &draft.name, |d, t| d.name = t).upcast_ref());
        let kind = entry(
            "Kind, in a word (request, sql, auth)",
            &draft.kind,
            |d, t| d.kind = t,
        );
        add(kind.upcast_ref());
        add(entry(
            "Calls of (names, with commas: *.execute, os.system)",
            &draft.symbols,
            |d, t| d.symbols = t,
        )
        .upcast_ref());
        add(entry(
            "Query (needs a language): captures @source, @sink or @mark",
            &draft.query,
            |d, t| d.query = t,
        )
        .upcast_ref());
        // What a sink judges of what its calls are handed.
        add(entry(
            "A sink's argument judged, from 0 (blank: all of them)",
            &draft.argument,
            |d, t| d.argument = t,
        )
        .upcast_ref());
        let builds = adw::SwitchRow::new();
        builds.set_title("A sink that builds what it hands on");
        builds.set_subtitle(
            "Its calls are a sink even when handed only what is written out: Command::new(\"ping\").arg(host)",
        );
        builds.set_active(draft.builds);
        let s = store.clone();
        builds.connect_active_notify(move |row| {
            let on = row.is_active();
            s(&|draft: &mut Draft| draft.builds = on);
        });
        add(builds.upcast_ref());
        // Its buttons: try it, write it, take it out.
        let actions = adw::ActionRow::new();
        actions.set_title(if rule.is_some() { "This rule" } else { "" });
        let try_it = button("Try It", false);
        let weak = Rc::downgrade(self);
        let tried_key = key.to_owned();
        try_it.connect_clicked(move |_| {
            if let Some(console) = weak.upgrade() {
                let draft = console.current_draft(&tried_key);
                console.try_rule(&tried_key, &draft);
            }
        });
        actions.add_suffix(&try_it);
        if let Some(rule) = rule {
            let remove = button("Remove", false);
            remove.add_css_class("destructive-action");
            let weak = Rc::downgrade(self);
            let (what, name) = (rule.what.clone(), rule.name.clone());
            remove.connect_clicked(move |_| {
                if let Some(console) = weak.upgrade() {
                    console.apply(
                        vec![flow_console::remove(&what, &name)],
                        &format!("{name} is taken out"),
                    );
                }
            });
            actions.add_suffix(&remove);
        }
        let save = button(if rule.is_some() { "Save" } else { "Add" }, true);
        let weak = Rc::downgrade(self);
        let saved_key = key.to_owned();
        let was = rule.map(|rule| rule.name.clone());
        save.connect_clicked(move |_| {
            let Some(console) = weak.upgrade() else {
                return;
            };
            let draft = console.current_draft(&saved_key);
            if draft.guided && (draft.language.is_none() || !console.tried.borrow().get(&saved_key).is_some_and(|review|review.problem.is_none())) {
                console.tried.borrow_mut().insert(saved_key.clone(),Tried{problem:Some("Choose a language and use Try It to review the current matches before adding this rule.".to_owned()),..Tried::default()});
                console.draw();
                return;
            }
            let what = draft.what.clone();
            let said = format!("{} is written", draft.name.trim());
            if console.apply(
                vec![flow_console::put(&what, draft.entry(), was.as_deref())],
                &said,
            ) {
                if saved_key == "new" {
                    console.adding.replace(Draft {
                        what,
                        ..Draft::default()
                    });
                } else {
                    console.changing.borrow_mut().remove(&saved_key);
                }
                console.tried.borrow_mut().remove(&saved_key);
                console.draw();
            }
        });
        actions.add_suffix(&save);
        add(actions.upcast_ref());
        if let Some(tried) = self.tried.borrow().get(key) {
            for row in self.tried_rows(tried) {
                add(&row);
            }
        }
        if rule.is_none() {
            holder.upcast()
        } else {
            form
        }
    }

    fn current_draft(&self, key: &str) -> Draft {
        if key == "new" {
            self.adding.borrow().clone()
        } else {
            self.changing.borrow().get(key).cloned().unwrap_or_default()
        }
    }

    fn tried_rows(self: &Rc<Self>, tried: &Tried) -> Vec<gtk::Widget> {
        let mut rows = Vec::new();
        let head = adw::ActionRow::new();
        head.set_title("Try It");
        head.set_subtitle(&esc(&match (&tried.problem, tried.places.len()) {
            (Some(problem), _) => problem.clone(),
            (None, 0) => "It finds nothing in this folder".to_owned(),
            (None, n) => format!(
                "It finds {n} place{}{}",
                if n == 1 { "" } else { "s" },
                if tried.truncated { ", and more" } else { "" }
            ),
        }));
        rows.push(head.upcast());
        let root = self
            .window
            .upgrade()
            .and_then(|window| window.workspace())
            .map(|(_, root)| root);
        for (file, line, column, text) in tried.places.iter().take(50) {
            let row = adw::ActionRow::new();
            row.set_title(&esc(text));
            row.set_subtitle(&esc(&format!("{file}:{}", line + 1)));
            row.set_activatable(true);
            let weak = self.window.clone();
            let (path, line, column) = (root.as_ref().map(|root| root.join(file)), *line, *column);
            row.connect_activated(move |_| {
                if let (Some(window), Some(path)) = (weak.upgrade(), path.as_ref()) {
                    window.go_to(path, line, column, true);
                }
            });
            rows.push(row.upcast());
        }
        rows
    }

    // MARK: Reviews

    fn reviews(self: &Rc<Self>, page: &Page, config: &Config) {
        let group = adw::PreferencesGroup::new();
        group.set_title("Reviews");
        group.set_description(Some(
            "What has been said of the folder's paths, kept in .drift/flow-reviews.toml by each path's fingerprint. A review of a path the last look did not find may be of one that is gone.",
        ));
        let paths = self
            .window
            .upgrade()
            .and_then(|window| super::last_progress(&window))
            .map(|progress| progress.paths);
        if config.reviews.paths.is_empty() {
            let none = adw::ActionRow::new();
            none.set_title("Nothing has been said of any path yet");
            none.set_subtitle(
                "Flow > Mark Path Reviewed, Fine... or Needs Fixing... on a path in the list",
            );
            group.add(&none);
        }
        for reviewed in &config.reviews.paths {
            let row = adw::ActionRow::new();
            row.set_title(&esc(if reviewed.title.is_empty() {
                &reviewed.fingerprint
            } else {
                &reviewed.title
            }));
            let verdict = if reviewed.verdict == "fine" {
                "Fine"
            } else {
                "Needs fixing"
            };
            let mut said = verdict.to_owned();
            if !reviewed.note.is_empty() {
                said.push_str(": ");
                said.push_str(&reviewed.note);
            }
            if let Some(paths) = &paths
                && !flow_console::found(paths, &reviewed.fingerprint)
            {
                said.push_str("  \u{b7}  not found in the last look");
            }
            row.set_subtitle(&esc(&said));
            let clear = button("Clear", false);
            let weak = Rc::downgrade(self);
            let fingerprint = reviewed.fingerprint.clone();
            clear.connect_clicked(move |_| {
                if let Some(console) = weak.upgrade() {
                    console.clear_review(&fingerprint);
                }
            });
            row.add_suffix(&clear);
            group.add(&row);
        }
        page.add(&group);
    }

    fn clear_review(self: &Rc<Self>, fingerprint: &str) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let Some((workspace, _)) = window.workspace() else {
            return;
        };
        match window.engine().run(
            "flow.review",
            json!({ "workspace": workspace, "fingerprint": fingerprint, "verdict": null }),
        ) {
            Ok(_) => {
                window.say("What was said of the path is taken back");
                super::config_changed(&window);
            }
            Err(failure) => window.say(&format!("Not taken back: {}", failure.message)),
        }
        self.refresh();
    }

    // MARK: Look

    fn look(self: &Rc<Self>, page: &Page, config: &Config) {
        let group = adw::PreferencesGroup::new();
        group.set_title("How Far a Look Goes");
        group.set_description(Some(
            "This folder's bounds, in [look] of .drift/flow.toml: Find Flows and the check of the rules go by them. Usual is drift's own.",
        ));
        for (name, title, about) in flow_console::BOUNDS {
            let least = flow_console::Bounds::least(name) as f64;
            let most = config.most.get(name) as f64;
            let row = adw::SpinRow::with_range(least, most, 1.0);
            row.set_title(title);
            let usual = config.usual.get(name);
            row.set_subtitle(&esc(&if config.sets(name) {
                format!("{about}. Usual: {usual}")
            } else {
                format!("{about}. The usual")
            }));
            row.set_value(config.look.get(name) as f64);
            let weak = Rc::downgrade(self);
            row.connect_notify_local(Some("value"), move |row, _| {
                let Some(console) = weak.upgrade() else {
                    return;
                };
                if console.drawing.get() {
                    return;
                }
                let value = row.value().round() as u64;
                // Typed value settles a moment after the last change.
                let this = console.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
                    let current = this
                        .config
                        .borrow()
                        .as_ref()
                        .map(|config| config.look.get(name));
                    if current != Some(value) {
                        this.apply(
                            vec![flow_console::look(name, Some(value))],
                            &format!("{title} is {value}"),
                        );
                    }
                });
            });
            if config.sets(name) {
                let back = button("Usual", false);
                let weak = Rc::downgrade(self);
                back.connect_clicked(move |_| {
                    if let Some(console) = weak.upgrade() {
                        console.apply(
                            vec![flow_console::look(name, None)],
                            &format!("{title} is back to the usual"),
                        );
                    }
                });
                row.add_suffix(&back);
            }
            group.add(&row);
        }
        page.add(&group);
        let reading = adw::PreferencesGroup::new();
        reading.set_title("What Is Read");
        let tests = adw::SwitchRow::new();
        tests.set_title("Look through test files too");
        tests.set_subtitle(
            "Each language's pack says which files are tests; they are left out unless this is on",
        );
        tests.set_active(config.tests);
        let weak = Rc::downgrade(self);
        tests.connect_active_notify(move |row| {
            if let Some(console) = weak.upgrade()
                && !console.drawing.get()
            {
                let on = row.is_active();
                console.apply(
                    vec![flow_console::tests(on)],
                    if on {
                        "Test files are looked through"
                    } else {
                        "Test files are left out"
                    },
                );
            }
        });
        reading.add(&tests);
        let servers = adw::SwitchRow::new();
        servers.set_title("Ask language servers where calls go");
        servers.set_subtitle(
            "A look's calls followed by name are put to the language's server, and the look made again by what it says: fewer paths that are not there. It takes longer, and needs the server installed",
        );
        servers.set_active(config.servers);
        let weak = Rc::downgrade(self);
        servers.connect_active_notify(move |row| {
            if let Some(console) = weak.upgrade()
                && !console.drawing.get()
            {
                let on = row.is_active();
                console.apply(
                    vec![flow_console::servers(on)],
                    if on {
                        "Calls are put to the language servers"
                    } else {
                        "Calls are followed by name"
                    },
                );
            }
        });
        reading.add(&servers);
        page.add(&reading);
    }
}

/// The search entry in `widget`, if it holds one.
fn find_search(widget: &gtk::Widget) -> Option<gtk::SearchEntry> {
    if let Some(entry) = widget.downcast_ref::<gtk::SearchEntry>() {
        return Some(entry.clone());
    }
    let mut next = widget.first_child();
    while let Some(child) = next {
        if let Some(found) = find_search(&child) {
            return Some(found);
        }
        next = child.next_sibling();
    }
    None
}
