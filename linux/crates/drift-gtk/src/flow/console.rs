//! The Flow Console (Flow > Flow Console): everything that sets what Flow
//! looks for in the window's folder, in a tab of its own, and changed
//! there. Down its side: Overview, Sources & Sinks, Requirements,
//! Reviews, and Look. What it shows is the engine's `flow.config`; every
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
use drift_shell::arch;
use drift_shell::flow_console::{self, Config, Requirement, Rule, Section};

/// A rule being written in the console's form, kept as it is typed so
/// that drawing again does not lose it.
#[derive(Clone, Debug, Default)]
struct Draft {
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

/// A requirement being written in the console's form.
#[derive(Clone, Debug, Default)]
struct RequirementDraft {
    name: String,
    from: String,
    to: String,
    through: String,
    message: String,
}

/// What a try of a rule found: the places, or why none.
#[derive(Clone, Debug, Default)]
struct Tried {
    places: Vec<(String, u64, u64, String)>,
    truncated: bool,
    problem: Option<String>,
}

/// One pane's view of the console.
struct Parts {
    root: gtk::Box,
    side: gtk::ListBox,
    holder: gtk::Box,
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
    requiring: RefCell<RequirementDraft>,
    req_changing: RefCell<std::collections::HashMap<String, RequirementDraft>>,
    /// What the last try found, by the key of the form it was of.
    tried: RefCell<std::collections::HashMap<String, Tried>>,
    /// Drawing: what the controls do while they are set is not a change.
    drawing: Cell<bool>,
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
            requiring: RefCell::new(RequirementDraft {
                from: "*".to_owned(),
                to: "*".to_owned(),
                ..RequirementDraft::default()
            }),
            req_changing: RefCell::new(std::collections::HashMap::new()),
            tried: RefCell::new(std::collections::HashMap::new()),
            drawing: Cell::new(false),
        })
    }

    /// Shows `section`.
    pub fn show(self: &Rc<Self>, section: Section) {
        self.section.set(section);
        self.draw();
    }

    /// Lets go of what it watches: its tab closed.
    pub fn close(&self) {
        if let Some((_, monitor)) = self.monitor.borrow_mut().take() {
            monitor.cancel();
        }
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
        };
        self.draw_parts(&parts);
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
        let Some((workspace, root)) = window.workspace() else {
            self.failure.replace(Some(
                "The Flow Console is a folder's: open a folder, or a file in one".to_owned(),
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
            let ours = file
                .basename()
                .and_then(|name| name.to_str().map(str::to_owned))
                .is_some_and(|name| {
                    name == "flow.toml" || name == "flow-reviews.toml" || name == ".drift"
                });
            if ours && let Some(console) = weak.upgrade() {
                console.refresh();
            }
        });
        if let Some((_, old)) = self.monitor.replace(Some((folder, monitor))) {
            old.cancel();
        }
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

    /// Draws every view again.
    pub fn draw(self: &Rc<Self>) {
        let views: Vec<(gtk::Box, gtk::ListBox, gtk::Box)> = self
            .views
            .borrow()
            .iter()
            .map(|parts| (parts.root.clone(), parts.side.clone(), parts.holder.clone()))
            .collect();
        for (root, side, holder) in views {
            self.draw_parts(&Parts { root, side, holder });
        }
    }

    fn draw_parts(self: &Rc<Self>, parts: &Parts) {
        self.drawing.set(true);
        let window = self.window.upgrade();
        let checked = window.as_ref().and_then(super::checked);
        // The side: each section, with its count.
        while let Some(row) = parts.side.first_child() {
            parts.side.remove(&row);
        }
        let config = self.config.borrow().clone();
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
        while let Some(child) = parts.holder.first_child() {
            parts.holder.remove(&child);
        }
        let page = adw::PreferencesPage::new();
        page.set_vexpand(true);
        match (&config, self.failure.borrow().clone()) {
            (_, Some(failure)) => {
                let group = adw::PreferencesGroup::new();
                group.set_title(&esc(&failure));
                page.add(&group);
            }
            (None, None) => {
                let group = adw::PreferencesGroup::new();
                group.set_title("Reading what Flow looks for");
                page.add(&group);
            }
            (Some(config), None) => {
                if let Some(problem) = &config.problem {
                    let group = adw::PreferencesGroup::new();
                    group.set_title("This folder's rules cannot be read");
                    group.set_description(Some(&esc(&format!(
                        "{problem}. Until it is fixed by hand, none of the folder's rules are in force and nothing here can be written."
                    ))));
                    page.add(&group);
                }
                match self.section.get() {
                    Section::Overview => self.overview(&page, config, checked.as_ref()),
                    Section::Rules => self.rules(&page, config),
                    Section::Requirements => self.requirements(&page, config, checked.as_ref()),
                    Section::Reviews => self.reviews(&page, config),
                    Section::Look => self.look(&page, config),
                }
            }
        }
        parts.holder.append(&page);
        self.drawing.set(false);
    }

    fn overview(
        self: &Rc<Self>,
        page: &adw::PreferencesPage,
        config: &Config,
        checked: Option<&arch::Progress>,
    ) {
        let window = self.window.upgrade();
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
        let broken = checked.map_or(0, |progress| progress.broken.len());
        let requirements = row(
            "Requirements",
            &match (config.requirements.len(), checked) {
                (0, _) => "None: the folder requires nothing of its paths".to_owned(),
                (n, None) => format!("{n}, not checked yet"),
                (n, Some(_)) if broken == 0 => format!("{n}, all holding"),
                (n, Some(_)) => format!("{n}, broken by {broken} paths"),
            },
        );
        self.goes_to(&requirements, Section::Requirements);
        group.add(&requirements);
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
    fn goes_to(self: &Rc<Self>, row: &adw::ActionRow, section: Section) {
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

    fn rules(self: &Rc<Self>, page: &adw::PreferencesPage, config: &Config) {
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
            expander.set_title("Add a Rule of This Folder's");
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
            what.set_title("It is a");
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

    // MARK: Requirements

    fn requirements(
        self: &Rc<Self>,
        page: &adw::PreferencesPage,
        config: &Config,
        checked: Option<&arch::Progress>,
    ) {
        let top = adw::PreferencesGroup::new();
        top.set_title("Requirements");
        top.set_description(Some(
            "What the folder requires of its paths, held to as the code is typed: that each path from some sources to some sinks passes a mark, or that there is none. What breaks one is underlined at its sink.",
        ));
        let draft = self.requiring.borrow().clone();
        top.add(&self.requirement_form("new", &draft, config, None, checked));
        page.add(&top);
        if config.requirements.is_empty() {
            return;
        }
        let group = adw::PreferencesGroup::new();
        group.set_title("This folder's");
        for requirement in &config.requirements {
            let key = format!("req|{}", requirement.name);
            if !self.req_changing.borrow().contains_key(&key) {
                self.req_changing.borrow_mut().insert(
                    key.clone(),
                    RequirementDraft {
                        name: requirement.name.clone(),
                        from: requirement.from.clone(),
                        to: requirement.to.clone(),
                        through: requirement.through.clone().unwrap_or_default(),
                        message: requirement.message.clone().unwrap_or_default(),
                    },
                );
            }
            let draft = self
                .req_changing
                .borrow()
                .get(&key)
                .cloned()
                .unwrap_or_default();
            group.add(&self.requirement_form(&key, &draft, config, Some(requirement), checked));
        }
        page.add(&group);
    }

    fn requirement_form(
        self: &Rc<Self>,
        key: &str,
        draft: &RequirementDraft,
        config: &Config,
        requirement: Option<&Requirement>,
        checked: Option<&arch::Progress>,
    ) -> adw::ExpanderRow {
        let row = adw::ExpanderRow::new();
        match requirement {
            None => {
                row.set_title("Add a Requirement");
                row.set_subtitle(
                    "Paths from these sources to these sinks must pass a mark, or must not exist",
                );
            }
            Some(requirement) => {
                row.set_title(&esc(&requirement.name));
                let broken = flow_console::broken(checked, &requirement.name);
                let standing = if !requirement.unknown.is_empty() {
                    format!("It can never be broken: {}", requirement.unknown.join("; "))
                } else if checked.is_none() {
                    "Not checked yet".to_owned()
                } else if broken.is_empty() {
                    "Holds".to_owned()
                } else {
                    format!(
                        "Broken by {} path{}",
                        broken.len(),
                        if broken.len() == 1 { "" } else { "s" }
                    )
                };
                row.set_subtitle(&esc(&format!("{}. {standing}", requirement.sentence())));
                let mark = gtk::Image::from_icon_name(if broken.is_empty() {
                    "emblem-ok-symbolic"
                } else {
                    "dialog-warning-symbolic"
                });
                if checked.is_some() {
                    row.add_prefix(&mark);
                }
            }
        }
        row.set_expanded(self.open.borrow().contains(key));
        let weak = Rc::downgrade(self);
        let opened = key.to_owned();
        row.connect_expanded_notify(move |row| {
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
        let store = {
            let weak = Rc::downgrade(self);
            let key = key.to_owned();
            Rc::new(move |change: &dyn Fn(&mut RequirementDraft)| {
                if let Some(console) = weak.upgrade() {
                    if console.drawing.get() {
                        return;
                    }
                    if key == "new" {
                        change(&mut console.requiring.borrow_mut());
                    } else if let Some(draft) = console.req_changing.borrow_mut().get_mut(&key) {
                        change(draft);
                    }
                }
            })
        };
        let name = adw::EntryRow::new();
        name.set_title("Name");
        name.set_text(&draft.name);
        let s = store.clone();
        name.connect_changed(move |row| {
            let text = row.text().to_string();
            s(&|draft: &mut RequirementDraft| draft.name = text.clone());
        });
        row.add_row(&name);
        let choice = |title: &str,
                      what: &str,
                      current: &str,
                      first: Option<&str>,
                      set: fn(&mut RequirementDraft, String)| {
            let combo = adw::ComboRow::new();
            combo.set_title(title);
            let mut values: Vec<String> = Vec::new();
            let mut titles: Vec<String> = Vec::new();
            if let Some(first) = first {
                values.push(String::new());
                titles.push(first.to_owned());
            }
            for word in config.words(what) {
                titles.push(if word == "*" {
                    format!("Any {what}")
                } else {
                    word.clone()
                });
                values.push(word);
            }
            if !values.iter().any(|value| value == current) {
                values.push(current.to_owned());
                titles.push(format!("{current} (not known)"));
            }
            let refs: Vec<&str> = titles.iter().map(String::as_str).collect();
            combo.set_model(Some(&gtk::StringList::new(&refs)));
            combo.set_selected(
                values
                    .iter()
                    .position(|value| value == current)
                    .unwrap_or(0) as u32,
            );
            let s = store.clone();
            combo.connect_selected_notify(move |combo| {
                let chosen = values
                    .get(combo.selected() as usize)
                    .cloned()
                    .unwrap_or_default();
                s(&|draft: &mut RequirementDraft| set(draft, chosen.clone()));
            });
            combo
        };
        row.add_row(&choice(
            "Paths from",
            "source",
            &draft.from,
            None,
            |d, v| d.from = v,
        ));
        row.add_row(&choice("To", "sink", &draft.to, None, |d, v| d.to = v));
        row.add_row(&choice(
            "Must pass",
            "mark",
            &draft.through,
            Some("No mark: no such path may exist"),
            |d, v| d.through = v,
        ));
        let message = adw::EntryRow::new();
        message.set_title("What to say where it is broken (optional)");
        message.set_text(&draft.message);
        let s = store.clone();
        message.connect_changed(move |row| {
            let text = row.text().to_string();
            s(&|draft: &mut RequirementDraft| draft.message = text.clone());
        });
        row.add_row(&message);
        let actions = adw::ActionRow::new();
        if let Some(requirement) = requirement {
            let remove = button("Remove", false);
            remove.add_css_class("destructive-action");
            let weak = Rc::downgrade(self);
            let name = requirement.name.clone();
            remove.connect_clicked(move |_| {
                if let Some(console) = weak.upgrade() {
                    console.apply(
                        vec![flow_console::unrequire(&name)],
                        &format!("{name} is taken out"),
                    );
                }
            });
            actions.add_suffix(&remove);
        }
        let save = button(if requirement.is_some() { "Save" } else { "Add" }, true);
        let weak = Rc::downgrade(self);
        let saved_key = key.to_owned();
        let was = requirement.map(|requirement| requirement.name.clone());
        save.connect_clicked(move |_| {
            let Some(console) = weak.upgrade() else {
                return;
            };
            let draft = if saved_key == "new" {
                console.requiring.borrow().clone()
            } else {
                console
                    .req_changing
                    .borrow()
                    .get(&saved_key)
                    .cloned()
                    .unwrap_or_default()
            };
            let requirement = Requirement {
                name: draft.name.trim().to_owned(),
                from: draft.from.clone(),
                to: draft.to.clone(),
                through: Some(draft.through.clone()).filter(|word| !word.is_empty()),
                message: Some(draft.message.clone()),
                unknown: Vec::new(),
            };
            let said = format!("{} is written", requirement.name);
            if console.apply(vec![requirement.edit(was.as_deref())], &said) {
                if saved_key == "new" {
                    console.requiring.replace(RequirementDraft {
                        from: "*".to_owned(),
                        to: "*".to_owned(),
                        ..RequirementDraft::default()
                    });
                } else {
                    console.req_changing.borrow_mut().remove(&saved_key);
                }
                console.draw();
            }
        });
        actions.add_suffix(&save);
        row.add_row(&actions);
        // What breaks it, each going to its sink.
        if let Some(requirement) = requirement {
            let root = self
                .window
                .upgrade()
                .and_then(|window| window.workspace())
                .map(|(_, root)| root);
            for broken in flow_console::broken(checked, &requirement.name)
                .into_iter()
                .take(50)
            {
                let line = adw::ActionRow::new();
                line.set_title(&esc(&broken.said));
                line.set_subtitle(&esc(&format!("{}:{}", broken.file, broken.at.line + 1)));
                line.set_activatable(true);
                let weak = self.window.clone();
                let path = root.as_ref().map(|root| root.join(&broken.file));
                let (at_line, at_column) = (broken.at.line, broken.at.column);
                line.connect_activated(move |_| {
                    if let (Some(window), Some(path)) = (weak.upgrade(), path.as_ref()) {
                        window.go_to(path, at_line, at_column, true);
                    }
                });
                row.add_row(&line);
            }
        }
        row
    }

    // MARK: Reviews

    fn reviews(self: &Rc<Self>, page: &adw::PreferencesPage, config: &Config) {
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

    fn look(self: &Rc<Self>, page: &adw::PreferencesPage, config: &Config) {
        let group = adw::PreferencesGroup::new();
        group.set_title("How Far a Look Goes");
        group.set_description(Some(
            "This folder's bounds, in [look] of .drift/flow.toml: Find Flows and the architecture rules go by them. Usual is drift's own.",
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
