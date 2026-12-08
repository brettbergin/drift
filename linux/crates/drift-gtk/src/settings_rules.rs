//! The Architecture Rules page of the Settings window: the marks and
//! requirements of the front window's folder (`[[mark]]` and `[[require]]`
//! in its `.drift/flow.toml`, docs/flow.md), a group for each, to change,
//! take out, and add to. The Linux twin of the Mac's `SettingsRules.swift`.
//!
//! Like everything in the window, a change waits until Apply, and is then
//! made to the file as it is at that moment (`drift_shell::arch_edit`):
//! what was written there by hand stays. What a requirement's ends can be
//! chosen from is what the folder's catalog looks for (`flow.catalog`); how
//! many paths break each is what the window's last check found. Neither is
//! needed to change a rule.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;
use serde_json::json;

use crate::window::Window;
use drift_shell::arch;
use drift_shell::arch_edit::{self, Catalog, Change, Choices, Mark, Named, Requirement};

/// What the page says under its title, as the Mac's category does.
const SUMMARY: &str = "What a folder requires of its paths by calls, kept in its .drift/flow.toml.";

/// What a requirement's `from` offers before the kinds.
const ANY_SOURCE: &[(&str, &str)] = &[("*", "Any source")];
/// What its `to` offers before the kinds.
const ANY_SINK: &[(&str, &str)] = &[("*", "Any sink")];
/// What its `through` offers before the kinds.
const MARKS_FIRST: &[(&str, &str)] = &[("", "No mark: no such path may go"), ("*", "Any mark")];

/// What the window's last check of its folder's rules found, if it has
/// checked them.
fn found(window: &Window) -> Option<arch::Progress> {
    crate::flow::checked(window)
}

/// A pop-up of a requirement's end: the row, and the value of each item.
struct Choice {
    row: adw::ComboRow,
    values: RefCell<Vec<String>>,
}

impl Choice {
    /// Offers `first`, then the kinds, then the rules' names. What the
    /// requirement says is listed too if it is none of them, so that
    /// showing it changes nothing.
    fn fill(&self, first: &[(&str, &str)], named: &Named, current: &str) {
        let mut items: Vec<(String, String)> = first
            .iter()
            .map(|(value, title)| ((*value).to_owned(), (*title).to_owned()))
            .collect();
        items.extend(named.kinds.iter().map(|kind| (kind.clone(), kind.clone())));
        items.extend(named.names.iter().map(|name| (name.clone(), name.clone())));
        if !items.iter().any(|(value, _)| value == current) {
            items.push((current.to_owned(), format!("{current} (not known)")));
        }
        let titles: Vec<&str> = items.iter().map(|(_, title)| title.as_str()).collect();
        self.row.set_model(Some(&gtk::StringList::new(&titles)));
        let at = items
            .iter()
            .position(|(value, _)| value == current)
            .unwrap_or(0);
        self.row.set_selected(at as u32);
        self.values
            .replace(items.into_iter().map(|(value, _)| value).collect());
    }

    fn chosen(&self) -> Option<String> {
        self.values
            .borrow()
            .get(self.row.selected() as usize)
            .cloned()
    }
}

/// The page, and what it holds while it is shown.
pub struct Rules {
    /// The page itself, in the window's stack.
    pub page: adw::PreferencesPage,
    groups: RefCell<Vec<adw::PreferencesGroup>>,
    /// The window in front when the Settings window was opened.
    front: RefCell<Option<Window>>,
    /// Its folder, by the engine's number, and its path.
    folder: RefCell<Option<(u64, PathBuf)>>,
    /// The changes waiting for Apply.
    pub draft: RefCell<arch_edit::Draft>,
    /// What the folder's catalog looks for, once asked; `Some(None)` when
    /// it could not be asked.
    catalog: RefCell<Option<Option<Catalog>>>,
    /// The marks and the requirements shown, each as its group has it now.
    marks: RefCell<Vec<Mark>>,
    requirements: RefCell<Vec<Requirement>>,
    /// While controls are being set, their changes are not changes.
    updating: Cell<bool>,
    standing: RefCell<Option<adw::ActionRow>>,
    problems: RefCell<Option<adw::ActionRow>>,
    refused: RefCell<Option<adw::ActionRow>>,
    requirement_groups: RefCell<Vec<adw::PreferencesGroup>>,
    throughs: RefCell<Vec<Rc<Choice>>>,
    /// Told when what waits changes, so the window's buttons follow.
    changed: RefCell<Option<Box<dyn Fn()>>>,
    ticking: RefCell<Option<glib::SourceId>>,
}

impl Rules {
    /// The page, empty until it is given a window.
    pub fn new() -> Rc<Self> {
        let page = adw::PreferencesPage::new();
        let rules = Rc::new(Self {
            page,
            groups: RefCell::new(Vec::new()),
            front: RefCell::new(None),
            folder: RefCell::new(None),
            draft: RefCell::new(arch_edit::Draft::default()),
            catalog: RefCell::new(None),
            marks: RefCell::new(Vec::new()),
            requirements: RefCell::new(Vec::new()),
            updating: Cell::new(false),
            standing: RefCell::new(None),
            problems: RefCell::new(None),
            refused: RefCell::new(None),
            requirement_groups: RefCell::new(Vec::new()),
            throughs: RefCell::new(Vec::new()),
            changed: RefCell::new(None),
            ticking: RefCell::new(None),
        });
        // What a check found is said again as a window's check ends.
        let weak = Rc::downgrade(&rules);
        let source = glib::timeout_add_local(Duration::from_secs(1), move || {
            let Some(rules) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if rules.page.is_mapped() {
                rules.refresh_standing();
            }
            glib::ControlFlow::Continue
        });
        rules.ticking.replace(Some(source));
        rules.rebuild();
        rules
    }

    /// Calls `changed` when what waits for Apply changes.
    pub fn on_change(&self, changed: impl Fn() + 'static) {
        self.changed.replace(Some(Box::new(changed)));
    }

    /// Stops saying how the rules stand: the window is going.
    pub fn stop(&self) {
        if let Some(source) = self.ticking.take() {
            source.remove();
        }
    }

    /// Shows the rules of `front`'s folder, as the window in front now.
    pub fn set_front(self: &Rc<Self>, front: Option<Window>) {
        let folder = front.as_ref().and_then(Window::workspace);
        self.front.replace(front);
        self.folder.replace(folder);
        self.catalog.replace(None);
        self.rebuild();
    }

    fn root(&self) -> Option<PathBuf> {
        self.folder.borrow().as_ref().map(|(_, root)| root.clone())
    }

    /// The text of the shown folder's rules with what waits made.
    fn text(&self) -> String {
        self.root().map_or_else(String::new, |root| {
            self.draft.borrow().text_of(&root, &arch_edit::read(&root))
        })
    }

    /// Whether Apply would change any folder's rules.
    pub fn has_changes(&self) -> bool {
        let draft = self.draft.borrow();
        draft.folders().iter().any(|folder| {
            let disk = arch_edit::read(folder);
            draft.text_of(folder, &disk) != disk
        })
    }

    /// The first thing the engine would refuse a folder's file for that
    /// was made here: while there is one, nothing is applied.
    pub fn refused(&self) -> Option<String> {
        let draft = self.draft.borrow();
        draft.folders().iter().find_map(|folder| {
            let disk = arch_edit::read(folder);
            arch_edit::new_problems(&disk, &draft.text_of(folder, &disk))
                .into_iter()
                .next()
        })
    }

    /// Writes what waits to each folder's file, and has the window in
    /// front check its rules again.
    ///
    /// # Errors
    /// When a file cannot be written: what was not written still waits.
    pub fn apply(self: &Rc<Self>) -> std::io::Result<()> {
        let folders = self.draft.borrow().folders();
        let mut wrote = false;
        for folder in &folders {
            let disk = arch_edit::read(folder);
            let text = self.draft.borrow().text_of(folder, &disk);
            if text != disk {
                arch_edit::write(folder, &text)?;
                wrote = true;
            }
            self.draft
                .borrow_mut()
                .changes
                .retain(|waiting| &waiting.folder != folder);
        }
        self.catalog.replace(None);
        if wrote && let Some(front) = self.front.borrow().clone() {
            crate::flow::saved(&front);
        }
        self.rebuild();
        Ok(())
    }

    /// Forgets what waits.
    pub fn discard(self: &Rc<Self>) {
        self.draft.borrow_mut().discard();
        self.rebuild();
    }

    fn make(&self, change: Change) {
        let Some(root) = self.root() else {
            return;
        };
        self.draft.borrow_mut().make(change, &root);
        self.refresh_standing();
        let changed = self.changed.borrow();
        if let Some(changed) = changed.as_ref() {
            changed();
        }
    }

    /// What a requirement of the shown folder can be from, to, and through,
    /// with what waits for Apply taken in.
    fn choices(&self) -> Choices {
        let asked = self.catalog.borrow().is_some();
        if !asked {
            let catalog = self
                .front
                .borrow()
                .as_ref()
                .zip(self.folder.borrow().as_ref().map(|(id, _)| *id))
                .and_then(|(front, workspace)| {
                    front
                        .engine()
                        .run("flow.catalog", json!({ "workspace": workspace }))
                        .ok()
                })
                .and_then(|answer| serde_json::from_value::<Catalog>(answer).ok());
            self.catalog.replace(Some(catalog));
        }
        let catalog = self.catalog.borrow();
        arch_edit::choices(catalog.as_ref().and_then(Option::as_ref), &self.text())
    }

    // MARK: Building

    fn add_group(&self, group: &adw::PreferencesGroup) {
        self.page.add(group);
        self.groups.borrow_mut().push(group.clone());
    }

    /// Makes the page again from the folder's rules as they would be.
    pub fn rebuild(self: &Rc<Self>) {
        for group in self.groups.take() {
            self.page.remove(&group);
        }
        self.requirement_groups.borrow_mut().clear();
        self.throughs.borrow_mut().clear();
        self.standing.replace(None);
        self.problems.replace(None);
        self.refused.replace(None);
        self.updating.set(true);
        self.build();
        self.updating.set(false);
        self.refresh_standing();
    }

    fn build(self: &Rc<Self>) {
        let top = adw::PreferencesGroup::new();
        top.set_title("Architecture Rules");
        top.set_description(Some(SUMMARY));
        self.add_group(&top);
        let Some(root) = self.root() else {
            let none = adw::ActionRow::new();
            none.set_use_markup(false);
            none.set_title(
                "No folder is open in the window in front. Open a folder, and its architecture rules are here.",
            );
            none.set_title_lines(0);
            top.add(&none);
            return;
        };
        let text = self.text();
        self.marks.replace(arch_edit::marks(&text));
        self.requirements.replace(arch_edit::requirements(&text));
        let choices = self.choices();

        let folder = adw::ActionRow::new();
        folder.set_title("Folder");
        folder.set_subtitle(&glib::markup_escape_text(&root.display().to_string()));
        folder.set_subtitle_selectable(true);
        top.add(&folder);
        let standing = adw::ActionRow::new();
        standing.set_use_markup(false);
        standing.set_title_lines(0);
        top.add(&standing);
        self.standing.replace(Some(standing));
        let problems = adw::ActionRow::new();
        problems.set_use_markup(false);
        problems.set_title_lines(0);
        problems.add_css_class("warning");
        top.add(&problems);
        self.problems.replace(Some(problems));
        let refused = adw::ActionRow::new();
        refused.set_use_markup(false);
        refused.set_title_lines(0);
        refused.add_css_class("error");
        top.add(&refused);
        self.refused.replace(Some(refused));

        // Marks.
        let marks = adw::PreferencesGroup::new();
        marks.set_title("Marks");
        marks.set_description(Some(
            "A mark says what calls of some names are for, in a word: calls of require_login are for auth. \
             Names are written with commas between; *.require_login is the name called on anything. \
             A requirement below names a mark by that word, or by the mark's own name.",
        ));
        let add = gtk::Button::with_label("Add Mark");
        add.set_valign(gtk::Align::Center);
        let this = Rc::clone(self);
        add.connect_clicked(move |_| this.add_mark());
        marks.set_header_suffix(Some(&add));
        self.add_group(&marks);
        let count = self.marks.borrow().len();
        for index in 0..count {
            self.mark_group(index, &choices.marks.kinds);
        }

        // Requirements.
        let requirements = adw::PreferencesGroup::new();
        requirements.set_title("Requirements");
        requirements.set_description(Some(
            "A requirement is about the paths, by calls, from some sources to some sinks. With a mark to pass, every \
             such path must pass it before it goes on; with none, there must be no such path at all. It is by \
             calls and not by values: a mark on the way is passed whether or not it checks what goes by.",
        ));
        let add = gtk::Button::with_label("Add Requirement");
        add.set_valign(gtk::Align::Center);
        let this = Rc::clone(self);
        add.connect_clicked(move |_| this.add_requirement());
        requirements.set_header_suffix(Some(&add));
        self.add_group(&requirements);
        let count = self.requirements.borrow().len();
        for index in 0..count {
            self.requirement_group(index, &choices);
        }

        // The file.
        let file = adw::PreferencesGroup::new();
        file.set_description(Some(
            "Kept in the folder's .drift/flow.toml, which can still be written by hand: only what you change here is \
             written over, on Apply. A mark's query, and the folder's own sources and sinks, are written there.",
        ));
        let open = adw::ActionRow::new();
        open.set_title("flow.toml");
        let path = root.join(arch_edit::FILE);
        let button = gtk::Button::with_label("Open flow.toml");
        button.set_valign(gtk::Align::Center);
        if !path.exists() {
            button.set_sensitive(false);
            button.set_tooltip_text(Some(
                "The folder has no .drift/flow.toml yet: Apply makes it",
            ));
        }
        let front = self.front.borrow().clone();
        button.connect_clicked(move |_| {
            if let Some(front) = &front {
                front.open_file(&path);
                front.window.present();
            }
        });
        open.add_suffix(&button);
        file.add(&open);
        self.add_group(&file);
    }

    fn entry(title: &str, text: &str) -> adw::EntryRow {
        let row = adw::EntryRow::new();
        row.set_title(title);
        row.set_text(text);
        row
    }

    fn remove_button() -> gtk::Button {
        let remove = gtk::Button::with_label("Remove");
        remove.set_valign(gtk::Align::Center);
        remove.add_css_class("flat");
        remove
    }

    /// A group for one mark: its name, what it is for, and the names whose
    /// calls it is of.
    fn mark_group(self: &Rc<Self>, index: usize, kinds: &[String]) {
        let mark = self.marks.borrow()[index].clone();
        let group = adw::PreferencesGroup::new();
        group.set_title(&glib::markup_escape_text(&title_of(&mark.name, "A mark")));
        let remove = Self::remove_button();
        let this = Rc::clone(self);
        remove.connect_clicked(move |_| {
            let Some(mark) = this.marks.borrow().get(index).cloned() else {
                return;
            };
            this.make(Change::RemoveMark(mark));
            this.rebuild();
        });
        group.set_header_suffix(Some(&remove));

        let name = Self::entry("Name", &mark.name);
        let this = Rc::clone(self);
        let titled = group.clone();
        name.connect_changed(move |row| {
            let typed = row.text().trim().to_owned();
            titled.set_title(&glib::markup_escape_text(&title_of(&typed, "A mark")));
            this.change_mark(index, |mark| mark.name = typed);
        });
        group.add(&name);

        let kind = Self::entry("For, in a word: auth", &mark.kind);
        let this = Rc::clone(self);
        kind.connect_changed(move |row| {
            let typed = row.text().trim().to_owned();
            this.change_mark(index, |mark| mark.kind = typed);
        });
        if !kinds.is_empty() {
            kind.add_suffix(&kinds_menu(&kind, kinds));
        }
        group.add(&kind);

        let title = if mark.has_query {
            "Calls of (or found by a query, in flow.toml)"
        } else {
            "Calls of, with commas between: require_login, *.require_login"
        };
        let symbols = Self::entry(title, &mark.symbols.join(", "));
        let this = Rc::clone(self);
        symbols.connect_changed(move |row| {
            let names: Vec<String> = row
                .text()
                .split(',')
                .map(|name| name.trim().to_owned())
                .filter(|name| !name.is_empty())
                .collect();
            this.change_mark(index, |mark| mark.symbols = names);
        });
        group.add(&symbols);
        self.add_group(&group);
    }

    fn change_mark(&self, index: usize, change: impl FnOnce(&mut Mark)) {
        if self.updating.get() {
            return;
        }
        let Some(was) = self.marks.borrow().get(index).cloned() else {
            return;
        };
        let mut now = was.clone();
        change(&mut now);
        if now == was {
            return;
        }
        self.marks.borrow_mut()[index] = now.clone();
        self.make(Change::ChangeMark { was, to: now });
        // What a path can be required to pass has changed with it.
        self.refresh_choices();
    }

    fn add_mark(self: &Rc<Self>) {
        let names: Vec<String> = self.marks.borrow().iter().map(|m| m.name.clone()).collect();
        let name = arch_edit::new_name("New mark", &names);
        self.make(Change::AddMark(Mark::new(&name, "auth", &[])));
        self.rebuild();
    }

    /// A group for one requirement: its name, where its paths are from and
    /// to, what they are to pass, and what to say where one does not.
    fn requirement_group(self: &Rc<Self>, index: usize, choices: &Choices) {
        let requirement = self.requirements.borrow()[index].clone();
        let group = adw::PreferencesGroup::new();
        group.set_title(&glib::markup_escape_text(&title_of(
            &requirement.name,
            "A requirement",
        )));
        let remove = Self::remove_button();
        let this = Rc::clone(self);
        remove.connect_clicked(move |_| {
            let Some(requirement) = this.requirements.borrow().get(index).cloned() else {
                return;
            };
            this.make(Change::RemoveRequirement(requirement));
            this.rebuild();
        });
        group.set_header_suffix(Some(&remove));

        let name = Self::entry("Rule", &requirement.name);
        let this = Rc::clone(self);
        let titled = group.clone();
        name.connect_changed(move |row| {
            let typed = row.text().trim().to_owned();
            titled.set_title(&glib::markup_escape_text(&title_of(
                &typed,
                "A requirement",
            )));
            this.change_requirement(index, |requirement| requirement.name = typed);
        });
        group.add(&name);

        let from = self.choice("From", index, |requirement, value| {
            requirement.from = value;
        });
        from.fill(ANY_SOURCE, &choices.sources, &requirement.from);
        group.add(&from.row);
        let to = self.choice("To", index, |requirement, value| requirement.to = value);
        to.fill(ANY_SINK, &choices.sinks, &requirement.to);
        group.add(&to.row);
        let through = self.choice("Passing", index, |requirement, value| {
            requirement.through = (!value.is_empty()).then_some(value);
        });
        through.fill(
            MARKS_FIRST,
            &choices.marks,
            requirement.through.as_deref().unwrap_or_default(),
        );
        group.add(&through.row);
        self.throughs.borrow_mut().push(through);

        let message = Self::entry(
            "Say, where a path breaks it",
            requirement.message.as_deref().unwrap_or_default(),
        );
        let this = Rc::clone(self);
        message.connect_changed(move |row| {
            let typed = row.text().trim().to_owned();
            this.change_requirement(index, |requirement| {
                requirement.message = (!typed.is_empty()).then_some(typed);
            });
        });
        group.add(&message);
        self.add_group(&group);
        self.requirement_groups.borrow_mut().push(group);
    }

    fn choice(
        self: &Rc<Self>,
        title: &str,
        index: usize,
        set: impl Fn(&mut Requirement, String) + 'static,
    ) -> Rc<Choice> {
        let row = adw::ComboRow::new();
        row.set_title(title);
        let choice = Rc::new(Choice {
            row,
            values: RefCell::new(Vec::new()),
        });
        let this: Weak<Self> = Rc::downgrade(self);
        let chosen = Rc::downgrade(&choice);
        choice.row.connect_selected_notify(move |_| {
            let (Some(this), Some(chosen)) = (this.upgrade(), chosen.upgrade()) else {
                return;
            };
            if let Some(value) = chosen.chosen() {
                this.change_requirement(index, |requirement| set(requirement, value));
            }
        });
        choice
    }

    fn change_requirement(&self, index: usize, change: impl FnOnce(&mut Requirement)) {
        if self.updating.get() {
            return;
        }
        let Some(was) = self.requirements.borrow().get(index).cloned() else {
            return;
        };
        let mut now = was.clone();
        change(&mut now);
        if now == was {
            return;
        }
        self.requirements.borrow_mut()[index] = now.clone();
        self.make(Change::ChangeRequirement { was, to: now });
    }

    fn add_requirement(self: &Rc<Self>) {
        let choices = self.choices();
        let names: Vec<String> = self
            .requirements
            .borrow()
            .iter()
            .map(|r| r.name.clone())
            .collect();
        let name = arch_edit::new_name("New rule", &names);
        let has = |named: &Named, kind: &str| named.kinds.iter().any(|k| k == kind);
        let requirement = Requirement {
            through: choices.marks.kinds.first().cloned(),
            ..Requirement::new(
                &name,
                if has(&choices.sources, "request") {
                    "request"
                } else {
                    "*"
                },
                if has(&choices.sinks, "sql") {
                    "sql"
                } else {
                    "*"
                },
            )
        };
        self.make(Change::AddRequirement(requirement));
        self.rebuild();
    }

    // MARK: What changes without the page being made again

    /// Fills each requirement's Passing again: a mark's name or what it is
    /// for was typed over, and it offers it.
    fn refresh_choices(&self) {
        let choices = self.choices();
        let requirements = self.requirements.borrow().clone();
        self.updating.set(true);
        for (through, requirement) in self.throughs.borrow().iter().zip(&requirements) {
            through.fill(
                MARKS_FIRST,
                &choices.marks,
                requirement.through.as_deref().unwrap_or_default(),
            );
        }
        self.updating.set(false);
    }

    /// Says how the shown folder's rules stand, over the groups and beside
    /// each requirement, as the window's check last found them; and what
    /// keeps Apply from writing them.
    pub fn refresh_standing(&self) {
        let Some(root) = self.root() else {
            return;
        };
        let found = self.front.borrow().as_ref().and_then(found);
        let waiting = self.draft.borrow().has(&root);
        let disk = arch_edit::read(&root);
        if let Some(standing) = self.standing.borrow().as_ref() {
            standing.set_title(&arch_edit::standing(
                found.as_ref(),
                arch::requires(&disk),
                waiting,
            ));
        }
        if let Some(problems) = self.problems.borrow().as_ref() {
            let said = found
                .as_ref()
                .map(|found| found.problems.join("\n"))
                .unwrap_or_default();
            problems.set_visible(!said.is_empty());
            problems.set_title(&said);
        }
        if let Some(refused) = self.refused.borrow().as_ref() {
            let said = arch_edit::new_problems(&disk, &self.text()).join("\n");
            refused.set_visible(!said.is_empty());
            refused.set_title(&said);
        }
        let requirements = self.requirements.borrow();
        for (group, requirement) in self
            .requirement_groups
            .borrow()
            .iter()
            .zip(requirements.iter())
        {
            let said = arch_edit::standing_of(&requirement.name, found.as_ref());
            group.set_description(Some(&glib::markup_escape_text(&said)));
        }
    }
}

/// A group's title: the entry's name, or what it is when it has none.
fn title_of(name: &str, none: &str) -> String {
    if name.is_empty() {
        none.to_owned()
    } else {
        name.to_owned()
    }
}

/// A button beside what a mark is for that offers the kinds there are.
/// The popover is the button's, never a list's.
fn kinds_menu(entry: &adw::EntryRow, kinds: &[String]) -> gtk::MenuButton {
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    for kind in kinds {
        let label = gtk::Label::new(Some(kind));
        label.set_xalign(0.0);
        label.set_margin_start(6);
        label.set_margin_end(6);
        label.set_margin_top(4);
        label.set_margin_bottom(4);
        let row = gtk::ListBoxRow::new();
        row.set_child(Some(&label));
        row.set_widget_name(kind);
        list.append(&row);
    }
    let popover = gtk::Popover::new();
    popover.set_child(Some(&list));
    let button = gtk::MenuButton::new();
    button.set_icon_name("pan-down-symbolic");
    button.set_tooltip_text(Some("The kinds there are"));
    button.set_valign(gtk::Align::Center);
    button.add_css_class("flat");
    button.set_popover(Some(&popover));
    let entry = entry.clone();
    list.connect_row_activated(move |_, row| {
        entry.set_text(&row.widget_name());
        popover.popdown();
    });
    button
}
