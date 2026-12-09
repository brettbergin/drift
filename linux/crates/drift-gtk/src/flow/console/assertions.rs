//! The console's Assertions section (docs/flow.md, "The Flow Console";
//! docs/assertions.md, "In the editor"): over it, how the gate and the
//! seal stand, with Install and Approve; then each assertion as a
//! sentence with how it stands, in a form for its kind; the census
//! ("Find the Ways") a folder is adopted from; and the breaks that were
//! accepted, with who and why.
//!
//! The gate and the seal are asked through `drift_gate`, as `drift gate
//! status` and `drift gate seal` ask, on a thread of their own: they run
//! git and `ssh-keygen`. What is not drawing is
//! `drift_shell::assertions`.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use super::{Console, button, esc};
use crate::flow::adopt;
use drift_shell::arch;
use drift_shell::assertions::{self, AcceptedEntry, BreakState, Draft, Gate, Kind, Proposal, Seal};
use drift_shell::flow_console::{self, Config, Requirement};

/// How the gate, the seal, and what is accepted stand in a folder.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Stands {
    gate: Gate,
    seal: Seal,
    accepted: Vec<AcceptedEntry>,
    /// Why `.drift/accepted.toml` could not be read.
    problem: Option<String>,
}

impl Default for Stands {
    fn default() -> Self {
        Self {
            gate: Gate::Unknown,
            seal: Seal::Unknown,
            accepted: Vec::new(),
            problem: None,
        }
    }
}

/// What a form's "What Would This Break?" found.
pub(super) type Preview = Result<Proposal, String>;

fn gate_of(root: &Path) -> Gate {
    if drift_gate::git::Repo::discover(root).is_none() {
        return Gate::NoRepository;
    }
    match drift_gate::status::of(root) {
        Ok(status) => serde_json::from_value(status.json())
            .map_or_else(|error| Gate::Failed(error.to_string()), Gate::Status),
        Err(why) => Gate::Failed(why),
    }
}

fn seal_of(root: &Path) -> Seal {
    match drift_gate::sealing::status_of(root) {
        Ok(said) => serde_json::from_value(said.json())
            .map_or_else(|error| Seal::Failed(error.to_string()), Seal::Status),
        Err(why) => Seal::Failed(why),
    }
}

fn accepted_path(root: &Path) -> PathBuf {
    root.join(drift_flow::accepted::ACCEPTED)
}

/// Reads how things stand in `root`. It runs git and `ssh-keygen`: not
/// for the thread that draws.
fn stands(root: &Path) -> Stands {
    let (accepted, problem) = match std::fs::read_to_string(accepted_path(root)) {
        Err(_) => (Vec::new(), None),
        Ok(text) => match drift_flow::accepted::AcceptedFile::parse(&text) {
            Ok(file) => (
                file.all()
                    .filter_map(|entry| {
                        serde_json::to_value(entry)
                            .ok()
                            .and_then(|entry| serde_json::from_value(entry).ok())
                    })
                    .collect(),
                None,
            ),
            Err(why) => (Vec::new(), Some(why)),
        },
    };
    Stands {
        gate: gate_of(root),
        seal: seal_of(root),
        accepted,
        problem,
    }
}

/// Where the `drift-check` the gate's hooks run is.
fn gate_program() -> Option<PathBuf> {
    let executable = std::env::current_exe().ok();
    let path = std::env::var("PATH").ok();
    assertions::gate_program(executable.as_deref(), path.as_deref(), |path| {
        path.is_file()
    })
}

impl Console {
    fn root(&self) -> Option<PathBuf> {
        self.window
            .upgrade()
            .and_then(|window| window.workspace())
            .map(|(_, root)| root)
    }

    /// Opens the form for a new assertion filled in as `draft`.
    pub(crate) fn start_assertion(&self, draft: Draft) {
        self.asserting.replace(draft);
        self.open.borrow_mut().insert("new".to_owned());
    }

    /// Asks again how the gate and the seal stand, and draws them when
    /// the answer differs.
    pub(super) fn read_stands(self: &Rc<Self>) {
        let Some(root) = self.root() else {
            return;
        };
        let asked = self.stands_asked.get() + 1;
        self.stands_asked.set(asked);
        let weak = Rc::downgrade(self);
        let reading = gio::spawn_blocking(move || stands(&root));
        glib::spawn_future_local(async move {
            let Ok(found) = reading.await else {
                return;
            };
            let Some(console) = weak.upgrade() else {
                return;
            };
            // A later asking answers for this one.
            if console.stands_asked.get() != asked {
                return;
            }
            let changed = *console.stands.borrow() != found;
            if changed {
                console.stands.replace(found);
                console.draw();
            }
        });
    }

    /// Runs `work` off the thread that draws, saying `doing` meanwhile,
    /// and hands what it came to to `then`.
    fn work<T: Send + 'static>(
        self: &Rc<Self>,
        doing: &'static str,
        work: impl FnOnce(&Path) -> T + Send + 'static,
        then: impl FnOnce(&Rc<Self>, T) + 'static,
    ) {
        let Some(root) = self.root() else {
            return;
        };
        if self.busy.get().is_some() {
            return;
        }
        self.busy.set(Some(doing));
        self.draw();
        let weak = Rc::downgrade(self);
        let working = gio::spawn_blocking(move || work(&root));
        glib::spawn_future_local(async move {
            let done = working.await;
            let Some(console) = weak.upgrade() else {
                return;
            };
            console.busy.set(None);
            if let Ok(done) = done {
                then(&console, done);
            }
            console.draw();
            console.read_stands();
        });
    }

    fn say(&self, text: &str) {
        if let Some(window) = self.window.upgrade() {
            window.say(text);
        }
    }

    fn tell(&self, heading: &str, body: &str) {
        if let Some(window) = self.window.upgrade() {
            adopt::tell(&window, heading, body);
        }
    }

    fn install_gate(self: &Rc<Self>) {
        let Some(program) = gate_program() else {
            self.tell("The gate cannot be installed", assertions::NO_GATE_PROGRAM);
            return;
        };
        self.work(
            "Installing the gate",
            move |root| {
                drift_gate::install::install_at(
                    root,
                    &program,
                    drift_gate::install::Missing::Block,
                )
            },
            |console, done| match done {
                Ok(_) => console.say(
                    "The gate is installed: a commit that newly breaks an assertion is refused here",
                ),
                Err(why) => console.tell("The gate was not installed", &why),
            },
        );
    }

    fn uninstall_gate(self: &Rc<Self>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let alert = adw::AlertDialog::new(
            Some("Uninstall the Gate?"),
            Some(
                "Its three hooks are taken out, and any that were there before are put back. Commits here are no longer held to the assertions. The ledger of what was checked stays.",
            ),
        );
        alert.add_responses(&[("cancel", "Cancel"), ("ok", "Uninstall")]);
        alert.set_response_appearance("ok", adw::ResponseAppearance::Destructive);
        alert.set_default_response(Some("cancel"));
        alert.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        alert.connect_response(None, move |_, response| {
            let Some(console) = weak.upgrade() else {
                return;
            };
            if response != "ok" {
                return;
            }
            console.work(
                "Taking the gate out",
                drift_gate::install::uninstall_at,
                |console, done| match done {
                    Ok(_) => console.say("The gate is taken out: nothing holds a commit here"),
                    Err(why) => console.tell("The gate was not taken out", &why),
                },
            );
        });
        alert.present(Some(&window.window));
    }

    /// Check Them Now: each commit that went round the gate is checked
    /// against the one before it, and what passes is entered.
    fn check_unchecked(self: &Rc<Self>) {
        self.work(
            "Checking the commits that went round the gate",
            drift_gate::status::check_unchecked,
            |console, done| match done {
                Err(why) => console.tell("The commits could not be checked", &why),
                Ok(status) => {
                    let said: Vec<String> = status
                        .unchecked
                        .iter()
                        .filter_map(|commit| {
                            commit.said.as_ref().map(|said| {
                                format!(
                                    "Commit {}  {}\n{said}",
                                    commit.commit.chars().take(12).collect::<String>(),
                                    commit.subject
                                )
                            })
                        })
                        .collect();
                    if said.is_empty() {
                        console.say("Every commit that went round the gate passes, and is entered");
                    } else {
                        console.say(&format!(
                            "{} of the commits that went round the gate do not pass",
                            said.len()
                        ));
                        console.tell_long("What the check said", &said.join("\n"));
                    }
                }
            },
        );
    }

    /// Something long to read, as a program printed it.
    fn tell_long(&self, heading: &str, text: &str) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let alert = adw::AlertDialog::new(Some(heading), None);
        // The dialog is not given a width itself: libadwaita 1.5 crashes
        // measuring an alert whose content width is set.
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_min_content_height(280);
        scroller.set_min_content_width(640);
        scroller.set_child(Some(&adopt::written(text)));
        alert.set_extra_child(Some(&scroller));
        alert.add_responses(&[("ok", "OK")]);
        alert.set_close_response("ok");
        alert.present(Some(&window.window));
    }

    /// Approve, and Start Sealing: signs the assertions as they are with
    /// the person's key, as `drift gate seal` does. It has no terminal to
    /// ask at: where the key needs one, it says so and how.
    fn seal(self: &Rc<Self>, starting: bool) {
        self.work(
            if starting {
                "Starting to seal: your key may ask for you"
            } else {
                "Sealing: your key may ask for you"
            },
            move |root| {
                drift_gate::sealing::seal_folder(
                    root,
                    &drift_gate::sealing::Sealing {
                        init: starting,
                        ..drift_gate::sealing::Sealing::default()
                    },
                )
            },
            move |console, done| match done {
                Ok(drift_gate::sealing::Sealed::Already { signer, at }) => {
                    console.say(&format!(
                        "Already sealed by {signer} ({at}): nothing changed since"
                    ));
                }
                Ok(drift_gate::sealing::Sealed::Made(made)) => {
                    console.say(&format!(
                        "Sealed by {} (number {}). Commit .drift/seal{} with the change it seals",
                        made.signer,
                        made.serial,
                        if made.owners_written {
                            " and .drift/owners"
                        } else {
                            ""
                        }
                    ));
                    if let Some(warning) = made.warning {
                        console.tell("Sealed, with a key that asks nothing", &warning);
                    }
                }
                Err(why) => console.tell(
                    if starting {
                        "Sealing was not started"
                    } else {
                        "Not sealed"
                    },
                    &assertions::seal_failed(&why, starting),
                ),
            },
        );
    }

    /// Takes an accepted break out of `.drift/accepted.toml`, by the
    /// engine's own writer: the gate holds the break again.
    fn remove_accepted(self: &Rc<Self>, fingerprint: &str) {
        let Some(root) = self.root() else {
            return;
        };
        let path = accepted_path(&root);
        let done = std::fs::read_to_string(&path)
            .map_err(|why| why.to_string())
            .and_then(|text| drift_flow::accepted::remove(&text, fingerprint))
            .and_then(|text| std::fs::write(&path, text).map_err(|why| why.to_string()));
        match done {
            Ok(()) => {
                self.say(if self.stands.borrow().seal.waits() || self.seals() {
                    "The break is no longer accepted. This waits for a seal"
                } else {
                    "The break is no longer accepted: the gate holds it again"
                });
                if let Some(window) = self.window.upgrade() {
                    adopt::changed(&window);
                }
            }
            Err(why) => self.tell("Not removed", &format!(".drift/accepted.toml: {why}")),
        }
    }

    /// Whether the folder's assertions are sealed at all.
    fn seals(&self) -> bool {
        matches!(&self.stands.borrow().seal, Seal::Status(status) if status.state != "none")
    }

    // MARK: Drawing

    pub(super) fn assertions(
        self: &Rc<Self>,
        page: &adw::PreferencesPage,
        config: &Config,
        checked: Option<&arch::Progress>,
    ) {
        self.strip(page);
        let top = adw::PreferencesGroup::new();
        top.set_title("Assertions");
        top.set_description(Some(
            "What must stay true of this folder, held to as the code is typed and at every commit. What breaks one is underlined where it is. A break drift is not sure of is said, and never blocks.",
        ));
        let draft = self.asserting.borrow().clone();
        top.add(&self.assertion_form("new", &draft, config, None, checked));
        page.add(&top);
        if !config.requirements.is_empty() {
            let group = adw::PreferencesGroup::new();
            group.set_title("This Folder's");
            for requirement in &config.requirements {
                let key = format!("req|{}", requirement.name);
                let draft = self
                    .assert_changing
                    .borrow_mut()
                    .entry(key.clone())
                    .or_insert_with(|| Draft::of(requirement))
                    .clone();
                group.add(&self.assertion_form(&key, &draft, config, Some(requirement), checked));
            }
            page.add(&group);
        }
        self.census(page);
        self.accepted(page, checked);
    }

    /// The strip over Assertions: the gate, and the seal.
    fn strip(self: &Rc<Self>, page: &adw::PreferencesPage) {
        let stands = self.stands.borrow().clone();
        let busy = self.busy.get();
        let group = adw::PreferencesGroup::new();
        group.set_title("The Gate");
        group.set_description(Some(
            "The gate refuses a commit that newly breaks an assertion, whatever makes it. The seal is your signature over the assertions: a change to them counts only once you approve it.",
        ));
        let mark = |ok: bool| {
            let image = gtk::Image::from_icon_name(if ok {
                "emblem-ok-symbolic"
            } else {
                "dialog-warning-symbolic"
            });
            image.add_css_class(if ok { "success" } else { "warning" });
            image
        };
        let does = |label: &str, suggested: bool, run: fn(&Rc<Console>)| {
            let made = button(label, suggested);
            made.set_sensitive(busy.is_none());
            let weak = Rc::downgrade(self);
            made.connect_clicked(move |_| {
                if let Some(console) = weak.upgrade() {
                    run(&console);
                }
            });
            made
        };

        // The gate.
        let gate = stands.gate.strip();
        let row = adw::ActionRow::new();
        row.add_css_class("drift-gate");
        row.set_title(&esc(&gate.title));
        row.set_subtitle(&esc(&gate.lines.join("\n")));
        row.set_subtitle_lines(0);
        if !matches!(stands.gate, Gate::Unknown) {
            row.add_prefix(&mark(gate.ok));
        }
        if gate.check {
            row.add_suffix(&does("Check Them Now", true, Console::check_unchecked));
        }
        if gate.uninstall {
            row.add_suffix(&does("Uninstall", false, Console::uninstall_gate));
        }
        if let Some(label) = gate.install {
            row.add_suffix(&does(label, true, Console::install_gate));
        }
        group.add(&row);
        for commit in &gate.unchecked {
            let line = adw::ActionRow::new();
            line.set_title(&esc(commit));
            line.add_css_class("monospace");
            line.add_css_class("property");
            group.add(&line);
        }

        // The seal.
        let seal = stands.seal.strip();
        let row = adw::ActionRow::new();
        row.add_css_class("drift-seal");
        row.set_title(&esc(&seal.title));
        let plain: Vec<&str> = seal
            .lines
            .iter()
            .take_while(|line| !line.weaker)
            .take(if seal.approve { 2 } else { usize::MAX })
            .map(|line| line.text.as_str())
            .collect();
        row.set_subtitle(&esc(&plain.join("\n")));
        row.set_subtitle_lines(0);
        if !matches!(stands.seal, Seal::Unknown) {
            if seal.start && seal.ok {
                // Not sealing yet is a choice, and nothing is wrong.
                let image = gtk::Image::from_icon_name("dialog-information-symbolic");
                image.add_css_class("dim-label");
                row.add_prefix(&image);
            } else {
                row.add_prefix(&mark(seal.ok));
            }
        }
        if seal.approve {
            row.add_suffix(&does("Approve", true, |console| console.seal(false)));
        }
        if seal.start {
            row.add_suffix(&does("Start Sealing", false, |console| console.seal(true)));
        }
        group.add(&row);
        if seal.approve {
            // What changed, a row each: what makes the gate hold less
            // first, and marked.
            for line in seal.lines.iter().skip(plain.len()) {
                let change = adw::ActionRow::new();
                change.set_title(&esc(&line.text));
                change.set_title_lines(0);
                if line.weaker {
                    let image = gtk::Image::from_icon_name("dialog-warning-symbolic");
                    image.add_css_class("warning");
                    change.add_prefix(&image);
                    change.add_css_class("drift-weaker");
                }
                group.add(&change);
            }
        }
        if let Some(doing) = busy {
            let row = adw::ActionRow::new();
            row.set_title(&esc(doing));
            let spinner = gtk::Spinner::new();
            spinner.start();
            row.add_prefix(&spinner);
            group.add(&row);
        }
        page.add(&group);
    }

    /// The files open in the window that are in the folder, from its
    /// root: what "Add This File" offers.
    fn open_files(&self) -> Vec<String> {
        let Some(window) = self.window.upgrade() else {
            return Vec::new();
        };
        let Some(root) = self.root() else {
            return Vec::new();
        };
        window
            .documents()
            .into_iter()
            .filter_map(|(_, path)| path)
            .filter_map(|path| {
                path.strip_prefix(&root)
                    .ok()
                    .map(|file| file.to_string_lossy().into_owned())
            })
            .filter(|file| !file.starts_with(".drift"))
            .collect()
    }

    fn draft_at(&self, key: &str) -> Draft {
        if key == "new" {
            self.asserting.borrow().clone()
        } else {
            self.assert_changing
                .borrow()
                .get(key)
                .cloned()
                .unwrap_or_default()
        }
    }

    fn change_draft(&self, key: &str, change: impl FnOnce(&mut Draft)) {
        if key == "new" {
            change(&mut self.asserting.borrow_mut());
        } else if let Some(draft) = self.assert_changing.borrow_mut().get_mut(key) {
            change(draft);
        }
    }

    /// Draws again once the control that asked has finished.
    fn draw_soon(self: &Rc<Self>) {
        let this = self.clone();
        glib::idle_add_local_once(move || this.draw());
    }

    /// An assertion's row: its sentence and how it stands, and under it
    /// the form for its kind and what breaks it.
    fn assertion_form(
        self: &Rc<Self>,
        key: &str,
        draft: &Draft,
        config: &Config,
        requirement: Option<&Requirement>,
        checked: Option<&arch::Progress>,
    ) -> adw::ExpanderRow {
        let row = adw::ExpanderRow::new();
        match requirement {
            None => {
                row.set_title("Add an Assertion");
                row.set_subtitle(
                    "Paths pass a mark, every write goes through one, calls are made only here, or there is no path",
                );
            }
            Some(requirement) => {
                row.set_title(&esc(&requirement.name));
                let stands = assertions::standing(requirement, checked);
                row.set_subtitle(&esc(&format!(
                    "{}. {}",
                    requirement.sentence(),
                    stands.said()
                )));
                row.set_subtitle_lines(0);
                if checked.is_some() {
                    let mark = gtk::Image::from_icon_name(if stands.holds() {
                        "emblem-ok-symbolic"
                    } else {
                        "dialog-warning-symbolic"
                    });
                    mark.add_css_class(if stands.holds() { "success" } else { "warning" });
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
        let was = requirement.map(|requirement| requirement.name.clone());

        // How it reads and what is wrong with it, kept in step with what
        // is typed; Save waits while something is wrong.
        let reads = adw::ActionRow::new();
        reads.add_css_class("property");
        reads.set_subtitle_lines(0);
        let save = button(if requirement.is_some() { "Save" } else { "Add" }, true);
        let update: Rc<dyn Fn()> = {
            let weak = Rc::downgrade(self);
            let (key, was) = (key.to_owned(), was.clone());
            let (reads, save) = (reads.clone(), save.clone());
            Rc::new(move || {
                let Some(console) = weak.upgrade() else {
                    return;
                };
                let draft = console.draft_at(&key);
                let problems = console
                    .config
                    .borrow()
                    .as_ref()
                    .map(|config| draft.problems(config, was.as_deref()))
                    .unwrap_or_default();
                reads.set_title("Reads as");
                reads.set_subtitle(&esc(&if problems.is_empty() {
                    draft.sentence()
                } else {
                    problems.join(". ")
                }));
                save.set_sensitive(problems.is_empty());
            })
        };
        let store = {
            let weak = Rc::downgrade(self);
            let key = key.to_owned();
            let update = update.clone();
            Rc::new(move |change: &dyn Fn(&mut Draft)| {
                if let Some(console) = weak.upgrade() {
                    if console.drawing.get() {
                        return;
                    }
                    console.change_draft(&key, |draft| change(draft));
                    update();
                }
            })
        };

        let name = adw::EntryRow::new();
        name.set_title("Name");
        name.set_text(&draft.name);
        let s = store.clone();
        name.connect_changed(move |row| {
            let text = row.text().to_string();
            s(&|draft: &mut Draft| draft.name = text.clone());
        });
        row.add_row(&name);

        let kind = adw::ComboRow::new();
        kind.set_title("It says");
        kind.set_subtitle(draft.kind.about());
        kind.set_subtitle_lines(0);
        kind.set_model(Some(&gtk::StringList::new(&Kind::ALL.map(Kind::title))));
        kind.set_selected(
            Kind::ALL
                .iter()
                .position(|kind| *kind == draft.kind)
                .unwrap_or(0) as u32,
        );
        let s = store.clone();
        let weak = Rc::downgrade(self);
        kind.connect_selected_notify(move |combo| {
            let chosen = Kind::ALL
                .get(combo.selected() as usize)
                .copied()
                .unwrap_or(Kind::Through);
            s(&|draft: &mut Draft| draft.set_kind(chosen));
            // Its fields are another kind's now.
            if let Some(console) = weak.upgrade()
                && !console.drawing.get()
            {
                console.draw_soon();
            }
        });
        row.add_row(&kind);

        let choice = |title: &str,
                      what: &str,
                      current: &str,
                      first: Option<&str>,
                      set: fn(&mut Draft, String)| {
            let combo = adw::ComboRow::new();
            combo.set_title(title);
            let mut values: Vec<String> = Vec::new();
            let mut titles: Vec<String> = Vec::new();
            if let Some(first) = first {
                values.push(String::new());
                titles.push(first.to_owned());
            }
            for choice in assertions::choices(config, what, current) {
                values.push(choice.value);
                titles.push(choice.title);
            }
            let refs: Vec<&str> = titles.iter().map(String::as_str).collect();
            combo.set_model(Some(&gtk::StringList::new(&refs)));
            let at = values.iter().position(|value| value == current);
            // What is shown is what is held: a form that names nothing
            // yet holds the first.
            if at.is_none()
                && let Some(first) = values.first().cloned()
            {
                self.change_draft(key, |draft| set(draft, first));
            }
            combo.set_selected(at.unwrap_or(0) as u32);
            let s = store.clone();
            combo.connect_selected_notify(move |combo| {
                let chosen = values
                    .get(combo.selected() as usize)
                    .cloned()
                    .unwrap_or_default();
                s(&|draft: &mut Draft| set(draft, chosen.clone()));
            });
            combo
        };
        let by_value = |subtitle: &str| {
            let switch = adw::SwitchRow::new();
            switch.set_title("By value");
            switch.set_subtitle(subtitle);
            switch.set_subtitle_lines(0);
            switch.set_active(draft.by_value);
            let s = store.clone();
            switch.connect_active_notify(move |switch| {
                let on = switch.is_active();
                s(&|draft: &mut Draft| draft.by_value = on);
            });
            switch
        };
        match draft.kind {
            Kind::Through => {
                row.add_row(&choice(
                    "Paths from",
                    "source",
                    &draft.from,
                    None,
                    |d, v| {
                        d.from = v;
                    },
                ));
                row.add_row(&choice("To", "sink", &draft.to, None, |d, v| d.to = v));
                row.add_row(&choice("Pass", "mark", &draft.through, None, |d, v| {
                    d.through = v;
                }));
                row.add_row(&by_value(
                    "What reaches the sink came out of the mark: db.save(encrypt(row)). Off, a call of the mark on the way is enough.",
                ));
            }
            Kind::EveryWrite => {
                row.add_row(&choice("Every call of", "sink", &draft.to, None, |d, v| {
                    d.to = v;
                }));
                row.add_row(&choice(
                    "Is handed what this made",
                    "mark",
                    &draft.through,
                    Some("No mark: only what is written out"),
                    |d, v| d.through = v,
                ));
                row.add_row(&by_value(
                    "The call is handed what the mark made: db.save(encrypt(row)). Off, a call of the mark above it is enough.",
                ));
            }
            Kind::NoPath => {
                row.add_row(&choice(
                    "No path from",
                    "source",
                    &draft.from,
                    None,
                    |d, v| {
                        d.from = v;
                    },
                ));
                row.add_row(&choice("To", "sink", &draft.to, None, |d, v| d.to = v));
            }
            Kind::OnlyHere => {
                row.add_row(&choice("Calls of", "calls", &draft.calls, None, |d, v| {
                    d.calls = v;
                }));
                self.places(&row, key, draft);
            }
        }

        let message = adw::EntryRow::new();
        message.set_title("What to say where it is broken (optional)");
        message.set_text(&draft.message);
        let s = store.clone();
        message.connect_changed(move |row| {
            let text = row.text().to_string();
            s(&|draft: &mut Draft| draft.message = text.clone());
        });
        row.add_row(&message);

        row.add_row(&reads);
        let actions = adw::ActionRow::new();
        if let Some(requirement) = requirement {
            let remove = button("Remove", false);
            remove.add_css_class("destructive-action");
            let weak = Rc::downgrade(self);
            let name = requirement.name.clone();
            let removed = key.to_owned();
            remove.connect_clicked(move |_| {
                if let Some(console) = weak.upgrade()
                    && console.apply(
                        vec![flow_console::unrequire(&name)],
                        &format!("{name} is taken out{}", console.waits_said()),
                    )
                {
                    console.assert_changing.borrow_mut().remove(&removed);
                    console.read_stands();
                }
            });
            actions.add_suffix(&remove);
        }
        if draft.kind == Kind::OnlyHere {
            let preview = button("What Would This Break?", false);
            let weak = Rc::downgrade(self);
            let asked = key.to_owned();
            preview.connect_clicked(move |_| {
                if let Some(console) = weak.upgrade() {
                    console.preview(&asked);
                }
            });
            actions.add_suffix(&preview);
        }
        let weak = Rc::downgrade(self);
        let saved_key = key.to_owned();
        save.connect_clicked(move |_| {
            let Some(console) = weak.upgrade() else {
                return;
            };
            let draft = console.draft_at(&saved_key);
            let said = format!("{} is written{}", draft.name.trim(), console.waits_said());
            if console.apply(vec![draft.edit(was.as_deref())], &said) {
                if saved_key == "new" {
                    console.asserting.replace(Draft::new());
                    console.open.borrow_mut().remove("new");
                } else {
                    console.assert_changing.borrow_mut().remove(&saved_key);
                }
                console.previews.borrow_mut().remove(&saved_key);
                console.read_stands();
                console.draw();
            }
        });
        actions.add_suffix(&save);
        row.add_row(&actions);
        update();

        // What it would break today, asked for before it is saved.
        if let Some(preview) = self.previews.borrow().get(key) {
            for line in self.preview_rows(preview) {
                row.add_row(&line);
            }
        }
        // What breaks it: the broken first, each going to its place.
        if let Some(requirement) = requirement {
            for line in self.break_rows(checked, &requirement.name) {
                row.add_row(&line);
            }
        }
        row
    }

    /// What is said after a change where the folder seals.
    fn waits_said(&self) -> &'static str {
        if self.seals() {
            ". This waits for a seal"
        } else {
            ""
        }
    }

    /// The places an Only Here allows, a row each, and the ways to add
    /// one.
    fn places(self: &Rc<Self>, row: &adw::ExpanderRow, key: &str, draft: &Draft) {
        for (index, place) in draft.only_in.iter().enumerate() {
            let line = adw::ActionRow::new();
            line.set_title(&esc(place));
            line.set_subtitle(if place.contains("::") {
                "Only in this function"
            } else {
                "Anywhere in these files"
            });
            let take = button("Remove", false);
            let weak = Rc::downgrade(self);
            let changed = key.to_owned();
            take.connect_clicked(move |_| {
                if let Some(console) = weak.upgrade() {
                    console.change_draft(&changed, |draft| {
                        if index < draft.only_in.len() {
                            draft.only_in.remove(index);
                        }
                    });
                    console.draw_soon();
                }
            });
            line.add_suffix(&take);
            row.add_row(&line);
        }
        let add = adw::EntryRow::new();
        add.set_title("Add a place: a file, a glob of files, or file::function");
        add.set_show_apply_button(true);
        let weak = Rc::downgrade(self);
        let changed = key.to_owned();
        add.connect_apply(move |entry| {
            if let Some(console) = weak.upgrade() {
                let place = entry.text().to_string();
                console.change_draft(&changed, |draft| {
                    draft.add_place(&place);
                });
                console.draw_soon();
            }
        });
        let files = self.open_files();
        let this_file = button("Add This File", false);
        this_file.set_sensitive(!files.is_empty());
        this_file.set_tooltip_text(Some(if files.is_empty() {
            "No file of this folder is open"
        } else {
            "A file open in this window: the calls may be made anywhere in it"
        }));
        let weak = Rc::downgrade(self);
        let changed = key.to_owned();
        this_file.connect_clicked(move |_| {
            let Some(console) = weak.upgrade() else {
                return;
            };
            let add = {
                let weak = Rc::downgrade(&console);
                let changed = changed.clone();
                move |file: &str| {
                    if let Some(console) = weak.upgrade() {
                        console.change_draft(&changed, |draft| {
                            draft.add_place(file);
                        });
                        console.draw_soon();
                    }
                }
            };
            match files.as_slice() {
                [only] => add(only),
                several => {
                    let Some(window) = console.window.upgrade() else {
                        return;
                    };
                    let several = several.to_vec();
                    let items = several
                        .iter()
                        .map(|file| crate::picker::Item {
                            title: file.clone(),
                            ..crate::picker::Item::default()
                        })
                        .collect();
                    crate::gitui::pick(
                        &window.window,
                        "Which file may make the calls",
                        items,
                        move |at| add(&several[at]),
                    );
                }
            }
        });
        add.add_suffix(&this_file);
        row.add_row(&add);
    }

    /// What Would This Break?: asks the engine what the form's Only Here
    /// would break today, by a census taken now. Nothing is written.
    fn preview(self: &Rc<Self>, key: &str) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let draft = self.draft_at(key);
        let (kind, places) = (draft.calls.trim().to_owned(), draft.requirement().only_in);
        if kind.is_empty() || places.is_empty() {
            self.previews.borrow_mut().insert(
                key.to_owned(),
                Err("Choose what the calls are of, and add a place, first".to_owned()),
            );
            self.draw();
            return;
        }
        let weak = Rc::downgrade(self);
        let key = key.to_owned();
        window.say("Taking a census to see what it would break");
        adopt::take_census(
            &window,
            Some(Box::new(move |window, _| {
                let Some(console) = weak.upgrade() else {
                    return;
                };
                let found = adopt::propose(window, &kind, &places);
                console.previews.borrow_mut().insert(key, found);
                console.draw();
            })),
        );
    }

    fn preview_rows(self: &Rc<Self>, preview: &Preview) -> Vec<adw::ActionRow> {
        let plain = |title: &str, subtitle: &str| {
            let row = adw::ActionRow::new();
            row.set_title(&esc(title));
            row.set_subtitle(&esc(subtitle));
            row.set_subtitle_lines(0);
            row.add_css_class("property");
            row
        };
        let proposal = match preview {
            Err(why) => return vec![plain("What it would break", why)],
            Ok(proposal) => proposal,
        };
        let n = proposal.breaks.len();
        let mut rows = vec![plain(
            "What it would break",
            &match n {
                0 => format!(
                    "Nothing today: every call is inside the places ({} of them)",
                    proposal.allowed
                ),
                1 => "1 call today, which you can accept as debt once it is saved".to_owned(),
                n => format!("{n} calls today, which you can accept as debt once it is saved"),
            },
        )];
        let root = self.root();
        for broken in proposal.breaks.iter().take(50) {
            let row = adw::ActionRow::new();
            row.set_title(&esc(&broken.line()));
            row.set_subtitle(&esc(broken.text.trim()));
            row.set_activatable(true);
            let weak = self.window.clone();
            let path = root.as_ref().map(|root| root.join(&broken.file));
            let (line, column) = (broken.at.line, broken.at.column);
            row.connect_activated(move |_| {
                if let (Some(window), Some(path)) = (weak.upgrade(), path.as_ref()) {
                    window.go_to(path, line, column, true);
                }
            });
            rows.push(row);
        }
        rows
    }

    fn break_rows(
        self: &Rc<Self>,
        checked: Option<&arch::Progress>,
        name: &str,
    ) -> Vec<adw::ActionRow> {
        let root = self.root();
        assertions::break_rows(checked, name)
            .into_iter()
            .take(50)
            .map(|broken| {
                let line = adw::ActionRow::new();
                line.set_title(&esc(&broken.title));
                line.set_title_lines(0);
                line.set_subtitle(&esc(&broken.detail));
                line.set_activatable(true);
                let icon = match broken.state {
                    BreakState::Broken => "dialog-warning-symbolic",
                    BreakState::NotSure => "dialog-question-symbolic",
                    BreakState::Accepted => "emblem-ok-symbolic",
                };
                let image = gtk::Image::from_icon_name(icon);
                if broken.state == BreakState::Broken {
                    image.add_css_class("warning");
                } else {
                    image.add_css_class("dim-label");
                }
                line.add_prefix(&image);
                let weak = self.window.clone();
                let path = root.as_ref().map(|root| root.join(&broken.file));
                let (at_line, at_column) = (broken.at.line, broken.at.column);
                line.connect_activated(move |_| {
                    if let (Some(window), Some(path)) = (weak.upgrade(), path.as_ref()) {
                        window.go_to(path, at_line, at_column, true);
                    }
                });
                if let Some(accept) = broken.accept {
                    let take = button("Accept...", false);
                    let weak = self.window.clone();
                    let what = format!("{}: {}", broken.detail, broken.title);
                    take.connect_clicked(move |_| {
                        if let Some(window) = weak.upgrade() {
                            adopt::accept_asking(&window, vec![accept.clone()], &what);
                        }
                    });
                    line.add_suffix(&take);
                }
                line
            })
            .collect()
    }

    // MARK: The census

    /// Find the Ways: how the folder does each thing today, a family at
    /// a time, and "Make This the One Way" on each way.
    fn census(self: &Rc<Self>, page: &adw::PreferencesPage) {
        let window = self.window.upgrade();
        let census = window.as_ref().and_then(adopt::census);
        let group = adw::PreferencesGroup::new();
        group.set_title("Find the Ways");
        group.set_description(Some(&esc(&match &census {
            None => "How does this folder do each thing today? A census lists every place it encrypts, hashes a password, opens a connection, and the rest. Choose the one way, and what is there already is accepted as debt, so the gate blocks only what is new.".to_owned(),
            Some(census) => census.said(),
        })));
        let take = button(
            if census.is_some() {
                "Find Them Again"
            } else {
                "Find the Ways"
            },
            census.is_none(),
        );
        take.set_sensitive(census.as_ref().is_none_or(|census| census.done));
        let weak = self.window.clone();
        take.connect_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                adopt::take_census(&window, None);
            }
        });
        group.set_header_suffix(Some(&take));
        let root = self.root();
        for family in census.iter().flat_map(|census| &census.families) {
            let key = format!("family|{}", family.kind);
            let row = adw::ExpanderRow::new();
            row.set_title(&esc(&family.heading()));
            row.set_subtitle(&esc(&format!(
                "{}  \u{b7}  calls {}",
                family.counts(),
                family.called()
            )));
            // A family done more than one way is what to read: open.
            let open = if self.open.borrow().contains(&format!("{key}|shut")) {
                false
            } else {
                family.ways.len() > 1 || self.open.borrow().contains(&key)
            };
            row.set_expanded(open);
            let weak = Rc::downgrade(self);
            let (opened, several) = (key.clone(), family.ways.len() > 1);
            row.connect_expanded_notify(move |row| {
                if let Some(console) = weak.upgrade()
                    && !console.drawing.get()
                {
                    let mut open = console.open.borrow_mut();
                    let shut = format!("{opened}|shut");
                    if row.is_expanded() {
                        open.insert(opened.clone());
                        open.remove(&shut);
                    } else {
                        open.remove(&opened);
                        if several {
                            open.insert(shut);
                        }
                    }
                }
            });
            for way in &family.ways {
                let line = adw::ActionRow::new();
                line.set_title(&esc(&way.title()));
                line.set_subtitle(&esc(&way.detail()));
                line.set_subtitle_lines(0);
                if !way.caller_sites.is_empty() {
                    let callers: Vec<String> = way
                        .caller_sites
                        .iter()
                        .map(assertions::CallerSite::said)
                        .collect();
                    line.set_tooltip_text(Some(&format!(
                        "Called from:\n{}{}",
                        callers.join("\n"),
                        if way.callers > way.caller_sites.len() as u64 {
                            "\n..."
                        } else {
                            ""
                        }
                    )));
                }
                if let Some((file, at)) = way.jump() {
                    line.set_activatable(true);
                    let weak = self.window.clone();
                    let path = root.as_ref().map(|root| root.join(&file));
                    line.connect_activated(move |_| {
                        if let (Some(window), Some(path)) = (weak.upgrade(), path.as_ref()) {
                            window.go_to(path, at.line, at.column, true);
                        }
                    });
                }
                let choose = button("Make This the One Way", false);
                let weak = self.window.clone();
                let (kind, place) = (family.kind.clone(), way.place.clone());
                choose.connect_clicked(move |_| {
                    if let Some(window) = weak.upgrade() {
                        adopt::propose_and_confirm(&window, &kind, std::slice::from_ref(&place));
                    }
                });
                line.add_suffix(&choose);
                row.add_row(&line);
            }
            group.add(&row);
        }
        page.add(&group);
    }

    // MARK: Accepted breaks

    fn accepted(self: &Rc<Self>, page: &adw::PreferencesPage, checked: Option<&arch::Progress>) {
        let stands = self.stands.borrow();
        if stands.accepted.is_empty() && stands.problem.is_none() {
            return;
        }
        let group = adw::PreferencesGroup::new();
        group.set_title("Accepted Breaks");
        group.set_description(Some(&esc(&match &stands.problem {
            Some(problem) => format!(
                ".drift/accepted.toml cannot be read: {problem}. Until it is fixed by hand, nothing is accepted."
            ),
            None => "Breaks someone said are known, in .drift/accepted.toml: debt to pay down. An accepted break never blocks. Remove one and the gate holds it again.".to_owned(),
        })));
        let root = self.root();
        for accepted in assertions::accepted_rows(&stands.accepted, checked) {
            let row = adw::ActionRow::new();
            row.set_title(&esc(&accepted.title));
            row.set_subtitle(&esc(&accepted.detail));
            row.set_subtitle_lines(0);
            if accepted.current == Some(false) {
                row.add_css_class("dim-label");
            }
            if let Some((file, line, column)) = accepted.jump.clone() {
                row.set_activatable(true);
                let weak = self.window.clone();
                let path = root.as_ref().map(|root| root.join(&file));
                row.connect_activated(move |_| {
                    if let (Some(window), Some(path)) = (weak.upgrade(), path.as_ref()) {
                        window.go_to(path, line, column, true);
                    }
                });
            }
            let remove = button("Remove", false);
            let weak = Rc::downgrade(self);
            let fingerprint = accepted.fingerprint.clone();
            remove.connect_clicked(move |_| {
                if let Some(console) = weak.upgrade() {
                    console.remove_accepted(&fingerprint);
                }
            });
            row.add_suffix(&remove);
            group.add(&row);
        }
        page.add(&group);
    }
}
