//! The console's Assertions section (docs/flow.md, "The Flow Console";
//! docs/assertions.md, "In the editor"). At its top, how things stand,
//! a row each: the gate, with Install; the seal, with Approve; and the
//! assertions all together. What more each has to say is under its row,
//! shown when something wants doing. Under that, three parts, one shown
//! at a time: the assertions, each a row with how it stands, and the
//! form that writes one, there once it is asked for; the breaks that
//! were accepted, with who and why; and the census ("Find the Ways") a
//! folder is adopted from. Overview shows the same three rows, to read.
//!
//! The gate and the seal are asked through `drift_gate`, as `drift gate
//! status` and `drift gate seal` ask, on a thread of their own: they run
//! git and `ssh-keygen`. The gate is asked twice: by its hooks and its
//! ledger, which is quick, and then with what is not pushed checked
//! again (`drift_gate::status::rechecked`), which takes as long as two
//! checks of the folder do, one at a time and never on the thread that
//! draws; until that answers, the strip says it is the ledger's word
//! alone (`drift_shell::gate_recheck`). What is not drawing is
//! `drift_shell::assertions`.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use super::{Console, Page, button, esc, sign_of};
use crate::flow::adopt;
use drift_shell::arch;
use drift_shell::assertions::{
    self, AcceptedEntry, BreakState, Draft, Gate, Kind, Pane, Proposal, Seal, Tone,
};
use drift_shell::flow_console::{self, Config, Requirement, Section};
use drift_shell::gate_recheck::{self, Answer, Asked, At};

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

/// How the gate stands in `root` with what is not pushed checked
/// again. It runs the engine over the folder, twice: only ever for a
/// thread of its own.
fn rechecked(root: &Path) -> Answer {
    if drift_gate::git::Repo::discover(root).is_none() {
        return Answer::plain(Gate::NoRepository);
    }
    Answer::of(drift_gate::status::rechecked(root).map(|status| status.json()))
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
    pub(super) fn root(&self) -> Option<PathBuf> {
        self.window
            .upgrade()
            .and_then(|window| window.workspace())
            .map(|(_, root)| root)
    }

    /// Opens the form for a new assertion filled in as `draft`, in the
    /// part of Assertions that has it.
    pub(crate) fn start_assertion(&self, draft: Draft) {
        self.asserting.replace(draft);
        self.open.borrow_mut().insert("new".to_owned());
        // Filled in for the person, not by them: nothing is wrong yet.
        self.touched.borrow_mut().remove("new");
        self.pane.set(Pane::Assertions);
    }

    /// Shows the part `pane` of Assertions when it is next drawn.
    pub(crate) fn choose_pane(&self, pane: Pane) {
        self.pane.set(pane);
    }

    /// The folder the strip is of and where the window knows its
    /// checkout to be, without asking git: what a check of what is not
    /// pushed is asked of, and what its answer is held to when it comes.
    fn recheck_asked(&self) -> Option<Asked> {
        let window = self.window.upgrade()?;
        let (_, folder) = window.workspace()?;
        let at = window
            .header_head()
            .filter(|(_, repository)| folder.starts_with(repository))
            .map(|(head, _)| At {
                branch: head.branch,
                commit: head.commit,
            });
        Some(Asked { folder, at })
    }

    /// Asks the gate to check again what is not pushed. One is out at
    /// a time; asked while one is out, one more is started when it is
    /// back (`drift_shell::gate_recheck`).
    fn recheck(self: &Rc<Self>) {
        let Some(asked) = self.recheck_asked() else {
            return;
        };
        let asking = self.rechecks.borrow_mut().ask(asked);
        if let Some(start) = asking.start {
            self.start_recheck(start);
        }
        if asking.forgot {
            // The strip is the ledger's word alone again.
            self.draw();
        }
    }

    /// Runs the check of `asked` on a thread of its own; its answer
    /// comes back on the main loop, and is kept or dropped there.
    fn start_recheck(self: &Rc<Self>, asked: Asked) {
        let weak = Rc::downgrade(self);
        let folder = asked.folder;
        let checking = gio::spawn_blocking(move || rechecked(&folder));
        glib::spawn_future_local(async move {
            let answer = checking
                .await
                .unwrap_or_else(|_| Answer::plain(Gate::Failed("the check stopped".to_owned())));
            let Some(console) = weak.upgrade() else {
                return;
            };
            let now = console.recheck_asked();
            let arrived = console.rechecks.borrow_mut().arrived(answer, now);
            if let Some(start) = arrived.start {
                console.start_recheck(start);
            }
            if arrived.kept {
                console.draw();
            }
        });
    }

    /// Asks again how the gate and the seal stand, and draws them when
    /// the answer differs.
    pub(super) fn read_stands(self: &Rc<Self>) {
        let Some(root) = self.root() else {
            return;
        };
        self.recheck();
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

    pub(super) fn say(&self, text: &str) {
        if let Some(window) = self.window.upgrade() {
            window.say(text);
        }
    }

    pub(super) fn tell(&self, heading: &str, body: &str) {
        if let Some(window) = self.window.upgrade() {
            adopt::tell(&window, heading, body);
        }
    }

    fn install_gate(self: &Rc<Self>) {
        let sandboxed = Path::new("/.flatpak-info").exists();
        let program = match assertions::gate_install_program(gate_program(), sandboxed) {
            Ok(program) => program,
            Err(why) => {
                self.tell("The commit check cannot be turned on", why);
                return;
            }
        };
        self.work(
            "Turning on the commit check",
            move |root| {
                drift_gate::install::install_at(root, &program, drift_gate::install::Missing::Block)
            },
            |console, done| match done {
                Ok(_) => console.say(
                    "The commit check is on: a commit that newly violates a rule is refused here",
                ),
                Err(why) => console.tell("The commit check was not turned on", &why),
            },
        );
    }

    fn uninstall_gate(self: &Rc<Self>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let alert = adw::AlertDialog::new(
            Some("Turn Off the Commit Check?"),
            Some(
                "Its three hooks are taken out, and any that were there before are put back. Commits here are no longer held to the rules. The ledger of what was checked stays.",
            ),
        );
        alert.add_responses(&[("cancel", "Cancel"), ("ok", "Turn Off")]);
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
                "Turning off the commit check",
                drift_gate::install::uninstall_at,
                |console, done| match done {
                    Ok(_) => console.say("The commit check is off: nothing checks a commit here"),
                    Err(why) => console.tell("The commit check was not turned off", &why),
                },
            );
        });
        alert.present(Some(&window.window));
    }

    /// Check Them Now: each commit that went round the gate is checked
    /// against the one before it, and what passes is entered.
    fn check_unchecked(self: &Rc<Self>) {
        self.work(
            "Checking the commits that went around the commit check",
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
                        console.say(
                            "Every commit that went around the commit check passes, and is entered",
                        );
                    } else {
                        console.say(&format!(
                            "{} of the commits that went around the commit check do not pass",
                            said.len()
                        ));
                        console.tell_long("What the check said", &said.join("\n"));
                    }
                }
            },
        );
    }

    /// Something long to read, as a program printed it.
    pub(super) fn tell_long(&self, heading: &str, text: &str) {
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
    pub(super) fn seal(self: &Rc<Self>, starting: bool) {
        self.work(
            if starting {
                "Starting to sign off: your key may ask for you"
            } else {
                "Signing off: your key may ask for you"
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
                        "Already signed off by {signer} ({at}): nothing changed since"
                    ));
                }
                Ok(drift_gate::sealing::Sealed::Made(made)) => {
                    console.say(&format!(
                        "Signed off by {} (number {}). Commit .drift/seal{} with the change it signs off",
                        made.signer,
                        made.serial,
                        if made.owners_written {
                            " and .drift/owners"
                        } else {
                            ""
                        }
                    ));
                    if let Some(warning) = made.warning {
                        console.tell("Signed off, with a key that asks nothing", &warning);
                    }
                }
                Err(why) => console.tell(
                    if starting {
                        "Signing off was not started"
                    } else {
                        "Not signed off"
                    },
                    &assertions::seal_failed(&why, starting),
                ),
            },
        );
    }

    /// Takes an accepted break out of `.drift/accepted.toml`, through
    /// the engine (`flow.unaccept`): the break is marked again, and the
    /// gate holds it again.
    fn remove_accepted(self: &Rc<Self>, fingerprint: &str) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let Some((workspace, _)) = window.workspace() else {
            return;
        };
        match window.engine().run(
            "flow.unaccept",
            serde_json::json!({ "workspace": workspace, "fingerprints": [fingerprint] }),
        ) {
            Ok(answer) => {
                self.say(assertions::unaccepted_said(&answer));
                adopt::changed(&window);
            }
            Err(failure) => self.tell("Not removed", &failure.message),
        }
    }

    /// Whether the folder's assertions are sealed at all.
    pub(super) fn seals(&self) -> bool {
        matches!(&self.stands.borrow().seal, Seal::Status(status) if status.state != "none")
    }

    // MARK: Drawing

    /// How many each part of Assertions lists, for its tab: the
    /// assertions, the entries of `.drift/accepted.toml`, and the
    /// families of a census that is done.
    fn pane_counts(&self, config: &Config) -> [Option<usize>; 3] {
        // What there is still to choose: a family with its standard
        // chosen is done.
        let ways = self
            .window
            .upgrade()
            .as_ref()
            .and_then(|window| adopt::census_to_choose(window, &config.requirements));
        [
            Some(config.requirements.len()),
            Some(self.stands.borrow().accepted.len()),
            ways,
        ]
    }

    /// The parts of Assertions, from the top, each with what it is
    /// drawn from in short: how things stand, the tabs, and the part
    /// that is chosen. The parts not chosen are not there at all, so
    /// nothing of them is laid out. The census and what is accepted
    /// can be long, and are drawn again only when they change.
    pub(super) fn assertion_parts(
        self: &Rc<Self>,
        config: &Config,
        checked: Option<&arch::Progress>,
    ) -> Vec<(&'static str, Option<u64>)> {
        let window = self.window.upgrade();
        let pane = self.pane.get();
        let mut parts = vec![
            ("status", None),
            ("panes", Some(sign_of(&(pane, self.pane_counts(config))))),
        ];
        match pane {
            Pane::Assertions => {
                let checking = window
                    .as_ref()
                    .and_then(crate::flow::checking)
                    .map(|progress| assertions::checking_said(progress.as_ref()));
                // The forms are always drawn again, as they were: they
                // are few. That a check is under way is said over the
                // folder's assertions, in a part of its own, since how
                // far it has read changes ten times a second and a form
                // may be being typed in.
                parts.extend([
                    ("checking", Some(sign_of(&checking))),
                    ("adding", None),
                    ("theirs", None),
                ]);
            }
            Pane::Accepted => {
                let stands = self.stands.borrow();
                parts.push((
                    "accepted",
                    Some(sign_of(&(
                        format!("{:?}", assertions::accepted_rows(&stands.accepted, checked)),
                        stands.problem.clone(),
                        self.more.borrow().get("accepted").copied(),
                    ))),
                ));
            }
            Pane::Ways => {
                let found = window.as_ref().and_then(adopt::census);
                let mut open: Vec<String> = self
                    .open
                    .borrow()
                    .iter()
                    .filter(|key| key.starts_with("family|"))
                    .cloned()
                    .collect();
                open.sort();
                let mut more: Vec<(String, usize)> = self
                    .more
                    .borrow()
                    .iter()
                    .filter(|(key, _)| key.starts_with("family|"))
                    .map(|(key, asked)| (key.clone(), *asked))
                    .collect();
                more.sort();
                // A census that is done does not change: its number says
                // which it is, and how far it has read says the rest.
                parts.push((
                    "census",
                    Some(sign_of(&(
                        window.as_ref().and_then(adopt::census_number),
                        found.as_ref().map(|census| {
                            (
                                census.done,
                                census.cancelled,
                                census.said(),
                                census.families.len(),
                            )
                        }),
                        // A way chosen since is not offered again.
                        found.as_ref().map(|census| {
                            census
                                .families
                                .iter()
                                .map(|family| assertions::chosen(family, &config.requirements))
                                .collect::<Vec<_>>()
                        }),
                        open,
                        more,
                    ))),
                ));
            }
        }
        parts
    }

    /// Draws the part `key` of Assertions.
    pub(super) fn assertion_part(
        self: &Rc<Self>,
        key: &str,
        page: &Page,
        config: &Config,
        checked: Option<&arch::Progress>,
    ) {
        match key {
            "status" => self.status(page, config, checked, true),
            "panes" => self.panes(page, config),
            "checking" => self.checking(page),
            "adding" => self.adding(page, config),
            "theirs" => self.theirs(page, config, checked),
            "census" => self.census(page, config),
            "accepted" => self.accepted(page, checked),
            _ => {}
        }
    }

    /// The tabs of Assertions: its three parts, each with how many it
    /// lists, the chosen one marked.
    fn panes(self: &Rc<Self>, page: &Page, config: &Config) {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        line.add_css_class("linked");
        line.add_css_class("drift-panes");
        line.set_homogeneous(true);
        line.set_halign(gtk::Align::Center);
        let mut first: Option<gtk::ToggleButton> = None;
        for (pane, count) in Pane::ALL.into_iter().zip(self.pane_counts(config)) {
            let tab = gtk::ToggleButton::with_label(&pane.tab(count));
            match &first {
                Some(first) => tab.set_group(Some(first)),
                None => first = Some(tab.clone()),
            }
            tab.set_active(pane == self.pane.get());
            let weak = Rc::downgrade(self);
            tab.connect_toggled(move |tab| {
                if let Some(console) = weak.upgrade()
                    && tab.is_active()
                    && !console.drawing.get()
                    && console.pane.get() != pane
                {
                    console.pane.set(pane);
                    // Not while the tab is in the middle of its click.
                    console.draw_soon();
                }
            });
            line.append(&tab);
        }
        page.add(&line);
    }

    /// Opens `row` as it was left, or as `at_first` says while nobody
    /// has opened or shut it, and keeps what is done to it under `key`.
    pub(super) fn remembers(self: &Rc<Self>, row: &adw::ExpanderRow, key: &str, at_first: bool) {
        let shut = format!("{key}|shut");
        let expanded = {
            let open = self.open.borrow();
            !open.contains(&shut) && (at_first || open.contains(key))
        };
        row.set_expanded(expanded);
        let weak = Rc::downgrade(self);
        let key = key.to_owned();
        row.connect_expanded_notify(move |row| {
            if let Some(console) = weak.upgrade()
                && !console.drawing.get()
            {
                let mut open = console.open.borrow_mut();
                if row.is_expanded() {
                    open.insert(key.clone());
                    open.remove(&shut);
                } else {
                    open.remove(&key);
                    open.insert(shut.clone());
                }
            }
        });
    }

    /// While the assertions are being checked: that they are, and how
    /// far the check has read. A change waits on nothing, and what it
    /// broke or mended is said when the check is done.
    fn checking(self: &Rc<Self>, page: &Page) {
        let Some(progress) = self
            .window
            .upgrade()
            .as_ref()
            .and_then(crate::flow::checking)
        else {
            return;
        };
        page.add(&working(&assertions::checking_said(progress.as_ref())));
    }

    /// The form that adds an assertion, in a group of its own, once it
    /// has been asked for.
    fn adding(self: &Rc<Self>, page: &Page, config: &Config) {
        if !self.open.borrow().contains("new") {
            return;
        }
        let group = adw::PreferencesGroup::new();
        group.set_title("Add a Rule");
        group.set_description(Some(
            "Paths pass a mark, every write goes through one, calls are made only here, or there is no path",
        ));
        let draft = self.asserting.borrow().clone();
        let rows = |row: &gtk::Widget| group.add(row);
        self.assertion_form("new", &draft, config, None, &Rows(&rows));
        page.add(&group);
    }

    /// Asks for the form that adds an assertion.
    fn add_button(self: &Rc<Self>) -> gtk::Button {
        let add = gtk::Button::with_label("Add a Rule");
        add.set_valign(gtk::Align::Center);
        let weak = Rc::downgrade(self);
        add.connect_clicked(move |_| {
            if let Some(console) = weak.upgrade() {
                console.open.borrow_mut().insert("new".to_owned());
                console.draw_soon();
            }
        });
        add
    }

    /// The folder's assertions, each a row with how it stands; or, where
    /// there are none, what to do first.
    fn theirs(self: &Rc<Self>, page: &Page, config: &Config, checked: Option<&arch::Progress>) {
        let adding = self.open.borrow().contains("new");
        if config.requirements.is_empty() {
            if !adding {
                self.nothing_asserted(page, checked);
            }
            return;
        }
        let group = adw::PreferencesGroup::new();
        group.set_title("This Folder's");
        group.set_description(Some(
            "What must stay true of this folder, held to as the code is typed and at every commit. What violates one is underlined where it is. A violation drift is not sure of is said, and never blocks.",
        ));
        if !adding {
            group.set_header_suffix(Some(&self.add_button()));
        }
        for requirement in &config.requirements {
            if requirement.capability.is_some() {
                group.add(&self.held_row(requirement, checked));
            } else {
                group.add(&self.assertion_row(requirement, config, checked));
            }
        }
        page.add(&group);
    }

    /// Where nothing is asserted yet: that, and the two ways to begin.
    fn nothing_asserted(self: &Rc<Self>, page: &Page, checked: Option<&arch::Progress>) {
        let stand = assertions::summary(&[], checked);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
        column.add_css_class("drift-empty");
        column.set_halign(gtk::Align::Center);
        column.set_margin_top(24);
        column.set_margin_bottom(24);
        let title = gtk::Label::new(Some(&stand.title));
        title.add_css_class("title-2");
        column.append(&title);
        if let Some(detail) = &stand.detail {
            let detail = gtk::Label::new(Some(detail));
            detail.add_css_class("dim-label");
            detail.set_wrap(true);
            detail.set_justify(gtk::Justification::Center);
            detail.set_max_width_chars(56);
            column.append(&detail);
        }
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        buttons.set_halign(gtk::Align::Center);
        buttons.set_margin_top(6);
        let find = gtk::Button::with_label("Standardize");
        // A census is taken if there is none: one under way or done
        // is what its part shows.
        let taken = self
            .window
            .upgrade()
            .as_ref()
            .and_then(adopt::census_number)
            .is_some();
        let weak = Rc::downgrade(self);
        find.connect_clicked(move |_| {
            let Some(console) = weak.upgrade() else {
                return;
            };
            console.pane.set(Pane::Ways);
            match console.window.upgrade() {
                // Taking it draws the console again.
                Some(window) if !taken => {
                    let this = window.clone();
                    glib::idle_add_local_once(move || adopt::take_census(&this, None));
                }
                _ => console.draw_soon(),
            }
        });
        buttons.append(&find);
        buttons.append(&self.add_button());
        column.append(&buttons);
        page.add(&column);
    }

    /// An assertion's row, shut: its name, its sentence under it, how
    /// it stands beside it, and a mark for that. It opens by itself
    /// only when there is something to do about it, or when `open`
    /// says so; after that it is as the person left it. `does` is its
    /// button, at its end.
    pub(super) fn assertion_head(
        self: &Rc<Self>,
        requirement: &Requirement,
        checked: Option<&arch::Progress>,
        open: bool,
        does: Option<&gtk::Button>,
    ) -> adw::ExpanderRow {
        let row = adw::ExpanderRow::new();
        row.set_title(&esc(&requirement.name));
        // Its places wrap where they are joined.
        row.set_subtitle(&esc(&assertions::soft(&requirement.sentence())));
        row.set_subtitle_lines(0);
        let stands = assertions::standing(requirement, checked);
        let tone = if !stands.unknown.is_empty() || (stands.checked && stands.broken > 0) {
            Tone::Attention
        } else if stands.checked {
            Tone::Good
        } else {
            Tone::Unknown
        };
        row.add_prefix(&tone_mark(tone, false));
        let said = gtk::Label::new(Some(&stands.said()));
        said.add_css_class("dim-label");
        said.add_css_class("caption");
        said.set_ellipsize(gtk::pango::EllipsizeMode::End);
        said.set_max_width_chars(34);
        said.set_tooltip_text(Some(&stands.said()));
        // A row that opens puts what it is given before what it has:
        // the button first, to be at the end.
        if let Some(does) = does {
            row.add_suffix(does);
        }
        row.add_suffix(&said);
        let key = format!("req|{}", requirement.name);
        if open {
            row.set_expanded(true);
        } else {
            self.remembers(&row, &key, assertions::opens_at_first(&stands));
        }
        if !stands.unknown.is_empty() {
            // Said whole, where there is room for it.
            row.add_row(&lines_row(
                &stands.said(),
                &[],
                Some(&tone_mark(Tone::Attention, false)),
                None,
            ));
        }
        row
    }

    /// One of the folder's assertions: its row, and under it what it
    /// says where it is broken and what breaks it; or, once Edit is
    /// pressed, the form for its kind.
    fn assertion_row(
        self: &Rc<Self>,
        requirement: &Requirement,
        config: &Config,
        checked: Option<&arch::Progress>,
    ) -> adw::ExpanderRow {
        let key = format!("req|{}", requirement.name);
        let editing = self.open.borrow().contains(&form_key(&key));
        let edit = button("Edit", false);
        let row = self.assertion_head(requirement, checked, editing, (!editing).then_some(&edit));
        if editing {
            let draft = self
                .assert_changing
                .borrow_mut()
                .entry(key.clone())
                .or_insert_with(|| Draft::of(requirement))
                .clone();
            let rows = |under: &gtk::Widget| row.add_row(under);
            self.assertion_form(&key, &draft, config, Some(requirement), &Rows(&rows));
        } else {
            let weak = Rc::downgrade(self);
            let edited = key.clone();
            edit.connect_clicked(move |_| {
                if let Some(console) = weak.upgrade() {
                    let mut open = console.open.borrow_mut();
                    open.insert(form_key(&edited));
                    open.remove(&format!("{edited}|shut"));
                    drop(open);
                    console.draw_soon();
                }
            });
            if let Some(message) = requirement
                .message
                .as_deref()
                .filter(|message| !message.is_empty())
            {
                row.add_row(&lines_row(&format!("Says: {message}"), &[], None, None));
            }
        }
        // What breaks it: the broken first, each going to its place.
        let breaks = self.break_rows(checked, &requirement.name);
        if breaks.is_empty() && !editing {
            let none = lines_row(
                if checked.is_some() {
                    "Nothing violates it"
                } else {
                    "Not checked yet"
                },
                &[],
                None,
                None,
            );
            none.add_css_class("dim-label");
            row.add_row(&none);
        }
        for line in breaks {
            row.add_row(&line);
        }
        row
    }

    /// How things stand, at the top of Assertions and of Overview, a
    /// row each: the gate, the seal, and the assertions all together.
    /// With `acts` (Assertions) each has its buttons, and what more it
    /// has to say under it, open when something wants doing; without
    /// (Overview) each is to read, and goes to Assertions.
    pub(super) fn status(
        self: &Rc<Self>,
        page: &Page,
        config: &Config,
        checked: Option<&arch::Progress>,
        acts: bool,
    ) {
        let stands = self.stands.borrow().clone();
        let busy = self.busy.get();
        let group = adw::PreferencesGroup::new();
        if !acts {
            group.set_title("How Things Stand");
        }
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
        let warning = || {
            let image = gtk::Image::from_icon_name("dialog-warning-symbolic");
            image.add_css_class("warning");
            image.upcast::<gtk::Widget>()
        };
        let said = gate_recheck::strip(&stands.gate, &self.rechecks.borrow());
        let gate = said.gate;
        let seal = stands.seal.strip();
        // The one thing to do next is the one marked: approve what
        // waits, then put the gate in place, then check what went
        // round it.
        let next = if seal.approve {
            Next::Approve
        } else if gate.install.is_some() {
            Next::Install
        } else if gate.check {
            Next::Check
        } else {
            Next::Nothing
        };

        // The gate.
        let details = gate.details();
        let head = Head::new(acts && !details.is_empty());
        head.says(&gate.title, gate.summary.as_deref());
        head.widget().add_css_class("drift-gate");
        head.widget().set_tooltip_text(Some(
            "The commit check refuses a commit that newly violates a rule, whatever makes it.",
        ));
        // Neither mark is due until what is not pushed is checked again.
        head.prefix(&tone_mark(
            gate.tone,
            said.waiting || matches!(stands.gate, Gate::Unknown),
        ));
        if acts {
            let mut buttons = Vec::new();
            if gate.check {
                buttons.push(does(
                    "Check Them Now",
                    next == Next::Check,
                    Console::check_unchecked,
                ));
            }
            if gate.uninstall {
                buttons.push(does(
                    "Turn Off Commit Check",
                    false,
                    Console::uninstall_gate,
                ));
            }
            if let Some(label) = gate.install {
                buttons.push(does(label, next == Next::Install, Console::install_gate));
            }
            head.suffixes(&buttons);
            if let Head::Opens(row) = &head {
                for line in &details {
                    row.add_row(&lines_row(line, &[], None, None));
                }
                self.remembers(row, "stand|gate", gate.tone == Tone::Attention);
            }
        } else if let Head::Plain(row) = &head {
            self.goes_to(row, Section::Requirements);
        }
        group.add(head.widget());
        // What asks for something to be done is said whether or not
        // the rest is.
        for notice in &gate.notices {
            let row = lines_row(notice, &[], Some(&warning()), None);
            row.add_css_class("drift-notice");
            group.add(&row);
        }
        if acts {
            for commit in &gate.unchecked {
                let line = adw::ActionRow::new();
                line.set_title(&esc(commit));
                line.add_css_class("monospace");
                line.add_css_class("property");
                group.add(&line);
            }
        }

        // The seal.
        let details = seal.details();
        let head = Head::new(acts && !details.is_empty());
        head.says(&seal.title, seal.summary.as_deref());
        head.widget().add_css_class("drift-seal");
        head.widget().set_tooltip_text(Some(
            "The sign-off is your signature over the rules: a change to them counts only once you sign it off.",
        ));
        head.prefix(&tone_mark(seal.tone, matches!(stands.seal, Seal::Unknown)));
        if acts {
            let mut buttons = Vec::new();
            if seal.approve {
                buttons.push(does("Sign Off", next == Next::Approve, |console| {
                    console.seal(false);
                }));
            }
            if seal.start {
                buttons.push(does("Start Signing Off", false, |console| {
                    console.seal(true)
                }));
            }
            head.suffixes(&buttons);
            if let Head::Opens(row) = &head {
                // Why it waits; then what changed, a row each: what
                // makes the gate hold less first, and marked. Plain
                // rows, and the first of them: accepting a family's
                // debt is hundreds of changes, and each row is laid out.
                let plain = details
                    .iter()
                    .take_while(|line| !line.weaker)
                    .take(if seal.approve { 2 } else { usize::MAX })
                    .count();
                for line in &details[..plain] {
                    row.add_row(&lines_row(&line.text, &[], None, None));
                }
                let changes = &details[plain..];
                for line in changes.iter().take(assertions::CHANGES_SHOWN) {
                    let image = line.weaker.then(&warning);
                    let change = lines_row(&line.text, &[], image.as_ref(), None);
                    if line.weaker {
                        change.add_css_class("drift-weaker");
                    }
                    row.add_row(&change);
                }
                if let Some(more) = assertions::more_changes(changes.len()) {
                    let rest = lines_row(&more, &[], None, None);
                    rest.add_css_class("dim-label");
                    row.add_row(&rest);
                }
                self.remembers(row, "stand|seal", seal.tone == Tone::Attention);
            }
        } else if let Head::Plain(row) = &head {
            self.goes_to(row, Section::Requirements);
        }
        group.add(head.widget());

        // The assertions, all together.
        let stand = assertions::summary(&config.requirements, checked);
        let row = adw::ActionRow::new();
        row.add_css_class("drift-stand");
        row.set_title(&esc(&stand.title));
        row.set_subtitle(&esc(stand.detail.as_deref().unwrap_or_default()));
        row.set_subtitle_lines(0);
        let checking = self
            .window
            .upgrade()
            .as_ref()
            .and_then(crate::flow::checking)
            .is_some();
        row.add_prefix(&tone_mark(
            stand.tone,
            checking && stand.tone == Tone::Unknown,
        ));
        if !acts {
            self.goes_to(&row, Section::Requirements);
        }
        group.add(&row);
        if let Some(doing) = busy.filter(|_| acts) {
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

    /// Marks the form `key` as one the person changed something in.
    fn touch(&self, key: &str) {
        self.touched.borrow_mut().insert(key.to_owned());
    }

    /// Shuts the form `key` and forgets what was typed in it.
    fn shut_form(&self, key: &str) {
        if key == "new" {
            self.asserting.replace(Draft::new());
            self.open.borrow_mut().remove("new");
        } else {
            self.assert_changing.borrow_mut().remove(key);
            self.open.borrow_mut().remove(&form_key(key));
        }
        self.touched.borrow_mut().remove(key);
        self.previews.borrow_mut().remove(key);
    }

    /// The form of an assertion, for its kind, its rows given to `row`:
    /// a new one (`key` "new"), or `requirement` being changed.
    fn assertion_form(
        self: &Rc<Self>,
        key: &str,
        draft: &Draft,
        config: &Config,
        requirement: Option<&Requirement>,
        row: &Rows,
    ) {
        let was = requirement.map(|requirement| requirement.name.clone());

        // How it reads and what is wrong with it, kept in step with what
        // is typed; Save waits while something is wrong. A form nobody
        // has typed in is not told of mistakes: what it still needs is
        // one quiet line.
        let reads = adw::ActionRow::new();
        reads.set_subtitle_lines(0);
        let wrong = gtk::Image::from_icon_name("dialog-warning-symbolic");
        wrong.add_css_class("warning");
        // At its end: a mark not shown leaves its room at the start.
        reads.add_suffix(&wrong);
        let save = button(if requirement.is_some() { "Save" } else { "Add" }, true);
        let update: Rc<dyn Fn()> = {
            let weak = Rc::downgrade(self);
            let (key, was) = (key.to_owned(), was.clone());
            let (reads, save, wrong) = (reads.clone(), save.clone(), wrong.clone());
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
                let quiet = !problems.is_empty() && !console.touched.borrow().contains(&key);
                wrong.set_visible(!problems.is_empty() && !quiet);
                if quiet {
                    reads.remove_css_class("property");
                    reads.add_css_class("dim-label");
                    reads.set_title(&esc(&assertions::still_needed(&problems)));
                    reads.set_subtitle("");
                } else {
                    reads.remove_css_class("dim-label");
                    reads.add_css_class("property");
                    reads.set_title("Reads as");
                    reads.set_subtitle(&esc(&if problems.is_empty() {
                        draft.sentence()
                    } else {
                        problems.join(". ")
                    }));
                }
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
                    console.touch(&key);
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
                self.places(row, key, draft);
            }
        }

        let message = adw::EntryRow::new();
        message.set_title("What to say where it is violated (optional)");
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
                    console.shut_form(&removed);
                    console.read_stands();
                }
            });
            actions.add_suffix(&remove);
        }
        if draft.kind == Kind::OnlyHere {
            let preview = button("What Would This Violate?", false);
            // It takes a census: not while one is under way.
            preview.set_sensitive(
                !self
                    .window
                    .upgrade()
                    .as_ref()
                    .and_then(adopt::census)
                    .is_some_and(|census| census.working()),
            );
            let weak = Rc::downgrade(self);
            let asked = key.to_owned();
            preview.connect_clicked(move |button| {
                button.set_sensitive(false);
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
                console.shut_form(&saved_key);
                console.read_stands();
                console.draw();
            }
        });
        let cancel = button("Cancel", false);
        let weak = Rc::downgrade(self);
        let cancelled = key.to_owned();
        cancel.connect_clicked(move |_| {
            if let Some(console) = weak.upgrade() {
                console.shut_form(&cancelled);
                console.draw_soon();
            }
        });
        actions.add_suffix(&cancel);
        actions.add_suffix(&save);
        row.add_row(&actions);
        update();

        // What it would break today, asked for before it is saved.
        if let Some(preview) = self.previews.borrow().get(key) {
            for line in self.preview_rows(preview) {
                row.add_row(&line);
            }
        }
    }

    /// What is said after a change where the folder seals.
    fn waits_said(&self) -> &'static str {
        if self.seals() {
            ". This waits for sign-off"
        } else {
            ""
        }
    }

    /// The places an Only Here allows, a row each, and the ways to add
    /// one.
    fn places(self: &Rc<Self>, row: &Rows, key: &str, draft: &Draft) {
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
                    console.touch(&changed);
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
                console.touch(&changed);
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
                        console.touch(&changed);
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
        window.say("Scanning to see what it would violate");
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

    fn preview_rows(self: &Rc<Self>, preview: &Preview) -> Vec<adw::PreferencesRow> {
        let plain = |title: &str, subtitle: &str| lines_row(title, &[subtitle], None, None);
        let proposal = match preview {
            Err(why) => return vec![plain("What it would violate", why)],
            Ok(proposal) => proposal,
        };
        let n = proposal.breaks.len();
        let mut rows = vec![plain(
            "What it would violate",
            &match n {
                0 => format!(
                    "Nothing today: every call is inside the places ({} of them)",
                    proposal.allowed
                ),
                1 => {
                    "1 call today, which you can allow as an exception once it is saved".to_owned()
                }
                n => {
                    format!("{n} calls today, which you can allow as an exception once it is saved")
                }
            },
        )];
        let root = self.root();
        for broken in proposal.breaks.iter().take(MOST_BREAKS) {
            let row = lines_row(&broken.line(), &[broken.text.trim()], None, None);
            let weak = self.window.clone();
            let path = root.as_ref().map(|root| root.join(&broken.file));
            let (line, column) = (broken.at.line, broken.at.column);
            goes(&row, move || {
                if let (Some(window), Some(path)) = (weak.upgrade(), path.as_ref()) {
                    window.go_to(path, line, column, true);
                }
            });
            rows.push(row);
        }
        if n > MOST_BREAKS {
            rows.push(lines_row(
                &format!("and {} more", n - MOST_BREAKS),
                &[],
                None,
                None,
            ));
        }
        rows
    }

    pub(super) fn break_rows(
        self: &Rc<Self>,
        checked: Option<&arch::Progress>,
        name: &str,
    ) -> Vec<adw::PreferencesRow> {
        let root = self.root();
        let all = assertions::break_rows(checked, name);
        let left = all.len().saturating_sub(MOST_BREAKS);
        let mut rows: Vec<adw::PreferencesRow> = all
            .into_iter()
            .take(MOST_BREAKS)
            .map(|broken| {
                let icon = match broken.state {
                    BreakState::Broken => "dialog-warning-symbolic",
                    BreakState::NotSure => "dialog-question-symbolic",
                    BreakState::Accepted => "object-select-symbolic",
                };
                let image = gtk::Image::from_icon_name(icon);
                if broken.state == BreakState::Broken {
                    image.add_css_class("warning");
                } else {
                    image.add_css_class("dim-label");
                }
                let take = broken.accept.clone().map(|accept| {
                    let take = button("Allow...", false);
                    let weak = self.window.clone();
                    let what = format!("{}: {}", broken.detail, broken.title);
                    take.connect_clicked(move |_| {
                        if let Some(window) = weak.upgrade() {
                            adopt::accept_asking(&window, vec![accept.clone()], &what);
                        }
                    });
                    take
                });
                let line = lines_row(
                    &broken.title,
                    &[&broken.detail],
                    Some(image.upcast_ref()),
                    take.as_ref().map(|take| take.upcast_ref()),
                );
                let weak = self.window.clone();
                let path = root.as_ref().map(|root| root.join(&broken.file));
                let evidence = checked.and_then(|scan| {
                    scan.broken.iter().find(|b| {
                        b.requirement == name && b.file == broken.file && b.at == broken.at
                    })
                });
                let rule = evidence
                    .map(|b| format!("{}  {}", b.requirement, b.said))
                    .unwrap_or_else(|| name.to_owned());
                let examples = evidence
                    .and_then(|b| b.capability.as_ref())
                    .map(|c| c.uses.clone())
                    .unwrap_or_default();
                let location = format!(
                    "{}:{}:{}",
                    broken.file,
                    broken.at.line + 1,
                    broken.at.column + 1
                );
                let host = self.window.clone();
                let project = root.clone();
                let source = path.clone();
                let (at_line, at_column) = (broken.at.line, broken.at.column);
                let repair = broken.fingerprint.clone().filter(|_| {
                    broken.state == BreakState::Broken
                        && examples.iter().any(|s| s.location().is_some())
                });
                crate::menus::on_row(&line, move |menu| {
                    let weak = host.clone();
                    let path = source.clone();
                    menu.add("Open Location", move |_| {
                        if let (Some(window), Some(path)) = (weak.upgrade(), path.as_ref()) {
                            window.go_to(path, at_line, at_column, true);
                        }
                    });
                    if let Some(id) = repair.clone() {
                        let weak = host.clone();
                        let project = project.clone();
                        menu.add("Preview Fix and Check", move |_| {
                            if let Some(window) = weak.upgrade()
                                && let Some((workspace, root)) = window.workspace()
                                && Some(&root) == project.as_ref()
                            {
                                window.git_view().show_repair(workspace, &id);
                            }
                        });
                    }
                    menu.copy("Copy Location", location.clone());
                    menu.copy("Copy Rule", rule.clone());
                    if let Some(sample) = examples.iter().find(|s| !s.said.is_empty()) {
                        menu.copy("Copy Approved Call", sample.said.clone());
                    }
                    if let Some((file, at)) = examples.iter().find_map(arch::Use::location)
                        && let Some(root) = project.as_ref()
                    {
                        let target = root.join(file);
                        let weak = host.clone();
                        menu.add("Open Approved Example", move |_| {
                            if let Some(w) = weak.upgrade() {
                                w.go_to(&target, at, 0, true);
                            }
                        });
                    }
                    let weak = host.clone();
                    menu.add("Recheck Rules", move |_| {
                        if let Some(w) = weak.upgrade() {
                            crate::flow::check(&w, true);
                        }
                    });
                });
                goes(&line, move || {
                    if let (Some(window), Some(path)) = (weak.upgrade(), path.as_ref()) {
                        window.go_to(path, at_line, at_column, true);
                    }
                });
                line
            })
            .collect();
        if left > 0 {
            rows.push(lines_row(
                &format!("and {left} more: Flow > Check Rules lists every one"),
                &[],
                None,
                None,
            ));
        }
        rows
    }

    // MARK: The census

    /// Find the Ways: how the folder does each thing today, a family at
    /// a time, and "Make This the One Way" on each way. A family's
    /// ways are shown the most called first and a part at a time: a
    /// window lays out every row it is given.
    fn census(self: &Rc<Self>, page: &Page, config: &Config) {
        let window = self.window.upgrade();
        let census = window.as_ref().and_then(adopt::census);
        let working = census.as_ref().is_some_and(assertions::Census::working);
        let group = adw::PreferencesGroup::new();
        group.set_title("Standardize");
        group.set_description(Some(&esc(&match &census {
            None => "Scan this folder and choose a shared helper. Preview which new calls would be blocked. For a sample rule, run drift check --demo in Terminal. Run drift check --start for a suggestion here.".to_owned(),
            // What it is doing is said beside a spinner, below.
            Some(census) if census.working() => "How this folder does each thing today.".to_owned(),
            Some(census) => census.said(),
        })));
        // The one marked button of the page is at its top.
        let take = if census.is_some() {
            button("Scan Again", false)
        } else {
            let take = gtk::Button::with_label("Standardize");
            take.set_valign(gtk::Align::Center);
            take
        };
        // Not while one is under way: a second click starts nothing.
        take.set_sensitive(!working);
        let weak = self.window.clone();
        take.connect_clicked(move |button| {
            button.set_sensitive(false);
            if let Some(window) = weak.upgrade() {
                adopt::take_census(&window, None);
            }
        });
        group.set_header_suffix(Some(&take));
        page.add(&group);
        if let Some(census) = census.as_ref().filter(|_| working) {
            page.add(&self::working(&census.said()));
        }
        let root = self.root();
        // Those with a standard chosen have left what there is to do:
        // they come after the rest, in a group of their own, shut.
        let listed = census.as_ref().map_or_else(Vec::new, |census| {
            assertions::listed(&census.families, &config.requirements)
        });
        let done_count = listed.iter().filter(|one| one.chosen.is_some()).count();
        let done = adw::PreferencesGroup::new();
        done.set_title(&assertions::already_standardized(done_count));
        for one in &listed {
            let (family, chosen) = (one.family, &one.chosen);
            let group = if chosen.is_some() { &done } else { &group };
            let key = format!("family|{}", family.kind);
            // Shut until asked for: a line says it, and what is under
            // it waits. One whose standard was chosen since is shut
            // again, under a key of its own.
            let opened = if chosen.is_some() {
                format!("{key}|done")
            } else {
                key.clone()
            };
            let row = adw::ExpanderRow::new();
            row.set_title(&esc(&family.heading()));
            row.set_subtitle(&esc(&assertions::soft(&family.summary())));
            row.set_subtitle_lines(1);
            row.set_expanded(self.open.borrow().contains(&opened));
            let weak = Rc::downgrade(self);
            row.connect_expanded_notify(move |row| {
                if let Some(console) = weak.upgrade()
                    && !console.drawing.get()
                {
                    let mut open = console.open.borrow_mut();
                    if row.is_expanded() {
                        open.insert(opened.clone());
                    } else {
                        open.remove(&opened);
                    }
                }
            });
            let paged = assertions::paged(
                family.ways.len(),
                self.more.borrow().get(&key).copied().unwrap_or(0),
            );
            // A way chosen is not offered again: the family says which
            // it is, and how to choose another.
            if let Some(chosen) = chosen {
                let said = adw::ActionRow::new();
                said.set_title(&esc(&assertions::soft(&chosen.said())));
                said.set_title_lines(4);
                said.add_prefix(&gtk::Image::from_icon_name("emblem-ok-symbolic"));
                if !chosen.by_capability {
                    let again = button("Choose Again", false);
                    let weak = Rc::downgrade(self);
                    let name = chosen.requirement.clone();
                    again.connect_clicked(move |_| {
                        if let Some(console) = weak.upgrade()
                            && console.apply(
                                vec![flow_console::unrequire(&name)],
                                &format!("{name} is taken out{}", console.waits_said()),
                            )
                        {
                            console.read_stands();
                        }
                    });
                    said.add_suffix(&again);
                }
                row.add_row(&said);
            }
            for line in self.callee_rows(family, &key) {
                row.add_row(&line);
            }
            row.add_row(&heading_row(&assertions::ways_heading(family)));
            for way in family.ways.iter().take(paged.shown) {
                // Offered only while no way of the family is chosen.
                let beside: Option<gtk::Widget> = match chosen {
                    None => {
                        let choose = button("Make This the Standard", false);
                        let weak = self.window.clone();
                        let (kind, place) = (family.kind.clone(), way.place.clone());
                        choose.connect_clicked(move |_| {
                            if let Some(window) = weak.upgrade() {
                                adopt::propose_and_confirm(
                                    &window,
                                    &kind,
                                    std::slice::from_ref(&place),
                                );
                            }
                        });
                        Some(choose.upcast())
                    }
                    Some(chosen) if chosen.is_chosen(way) => {
                        let is = gtk::Label::new(Some(assertions::THE_ONE_WAY));
                        is.add_css_class("success");
                        is.add_css_class("caption");
                        is.set_valign(gtk::Align::Center);
                        Some(is.upcast())
                    }
                    Some(_) => None,
                };
                // The function first, which is what is chosen; its
                // file under it; then who calls it and what it calls.
                let line = lines_row(
                    &way.name(),
                    &[way.file_said(), &way.detail()],
                    None,
                    beside.as_ref(),
                );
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
                    let weak = self.window.clone();
                    let path = root.as_ref().map(|root| root.join(&file));
                    goes(&line, move || {
                        if let (Some(window), Some(path)) = (weak.upgrade(), path.as_ref()) {
                            window.go_to(path, at.line, at.column, true);
                        }
                    });
                }
                row.add_row(&line);
            }
            if let Some(more) = &paged.more {
                row.add_row(&self.more_row(&key, more, "census"));
            }
            group.add(&row);
        }
        if done_count > 0 {
            page.add(&done);
        }
    }

    /// What an open family calls: the capability it is read as, then
    /// each call and how often, the most called first, a few until
    /// all are asked for.
    fn callee_rows(self: &Rc<Self>, family: &assertions::Family, key: &str) -> Vec<gtk::Widget> {
        let mut rows: Vec<gtk::Widget> = Vec::new();
        if let Some(read_as) = family.read_as() {
            let said = lines_row(&read_as, &[], None, None);
            said.add_css_class("dim-label");
            rows.push(said.upcast());
        }
        let all = format!("{key}|calls");
        let calls = assertions::callee_rows(family, self.open.borrow().contains(&all));
        if calls.rows.is_empty() {
            return rows;
        }
        rows.push(heading_row(&assertions::what_it_calls(family)).upcast());
        // One row holds the table: a row a call would be a list of
        // dozens, each as tall as a way.
        let grid = gtk::Grid::new();
        grid.set_row_spacing(4);
        grid.set_column_spacing(24);
        grid.set_margin_top(6);
        grid.set_margin_bottom(9);
        grid.set_margin_start(12);
        grid.set_margin_end(12);
        for (index, callee) in (0i32..).zip(&calls.rows) {
            let name = gtk::Label::new(Some(&assertions::soft(&callee.said)));
            name.set_xalign(0.0);
            name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            name.set_tooltip_text(Some(&callee.said));
            name.add_css_class("monospace");
            name.add_css_class("caption");
            let count = gtk::Label::new(Some(&callee.calls.to_string()));
            count.set_xalign(1.0);
            count.add_css_class("numeric");
            count.add_css_class("dim-label");
            count.add_css_class("caption");
            grid.attach(&name, 0, index, 1, 1);
            grid.attach(&count, 1, index, 1, 1);
        }
        let table = adw::PreferencesRow::new();
        table.set_activatable(false);
        table.set_child(Some(&grid));
        rows.push(table.upcast());
        if let Some(toggle) = &calls.toggle {
            let show = button(toggle, false);
            let weak = Rc::downgrade(self);
            show.connect_clicked(move |_| {
                if let Some(console) = weak.upgrade() {
                    {
                        let mut open = console.open.borrow_mut();
                        if !open.remove(&all) {
                            open.insert(all.clone());
                        }
                    }
                    // Not while the button is in the middle of its click.
                    let console = console.clone();
                    glib::idle_add_local_once(move || console.draw_part("census"));
                }
            });
            show.set_halign(gtk::Align::Start);
            show.set_margin_top(6);
            show.set_margin_bottom(6);
            show.set_margin_start(12);
            let more = adw::PreferencesRow::new();
            more.set_activatable(false);
            more.set_child(Some(&show));
            rows.push(more.upcast());
        }
        rows
    }

    /// The row that ends a list not all shown: what is left, and the
    /// button that shows the next part of it.
    fn more_row(
        self: &Rc<Self>,
        key: &str,
        more: &assertions::More,
        part: &'static str,
    ) -> adw::ActionRow {
        let row = adw::ActionRow::new();
        row.set_title(&esc(&more.said));
        row.add_css_class("dim-label");
        let show = button(&more.label, false);
        let weak = Rc::downgrade(self);
        let key = key.to_owned();
        show.connect_clicked(move |_| {
            if let Some(console) = weak.upgrade() {
                *console.more.borrow_mut().entry(key.clone()).or_default() += 1;
                // Not while the button is in the middle of its click.
                let console = console.clone();
                glib::idle_add_local_once(move || console.draw_part(part));
            }
        });
        row.add_suffix(&show);
        row
    }

    // MARK: Accepted breaks

    fn accepted(self: &Rc<Self>, page: &Page, checked: Option<&arch::Progress>) {
        let stands = self.stands.borrow();
        let group = adw::PreferencesGroup::new();
        group.set_title("Allowed Exceptions");
        if stands.accepted.is_empty() && stands.problem.is_none() {
            let none = lines_row(
                "Nothing is allowed: every violation blocks.",
                &[],
                None,
                None,
            );
            none.add_css_class("dim-label");
            group.add(&none);
            page.add(&group);
            return;
        }
        group.set_description(Some(&esc(&match &stands.problem {
            Some(problem) => format!(
                ".drift/accepted.toml cannot be read: {problem}. Until it is fixed by hand, nothing is allowed."
            ),
            None => "Violations someone said are known, in .drift/accepted.toml: exceptions to fix over time. An allowed exception never blocks. Remove one and the commit check blocks it again.".to_owned(),
        })));
        let root = self.root();
        let rows = assertions::accepted_rows(&stands.accepted, checked);
        let paged = assertions::paged(
            rows.len(),
            self.more.borrow().get("accepted").copied().unwrap_or(0),
        );
        // Plain rows, a part at a time: a folder adopted with debt
        // has hundreds, and each is laid out.
        for accepted in rows.iter().take(paged.shown) {
            let remove = button("Remove", false);
            let weak = Rc::downgrade(self);
            let fingerprint = accepted.fingerprint.clone();
            remove.connect_clicked(move |button| {
                button.set_sensitive(false);
                if let Some(console) = weak.upgrade() {
                    console.remove_accepted(&fingerprint);
                }
            });
            let row = lines_row(
                &accepted.title,
                &[&accepted.detail],
                None,
                Some(remove.upcast_ref()),
            );
            if accepted.current == Some(false) {
                row.add_css_class("dim-label");
            }
            if let Some((file, line, column)) = accepted.jump.clone() {
                let weak = self.window.clone();
                let path = root.as_ref().map(|root| root.join(&file));
                goes(&row, move || {
                    if let (Some(window), Some(path)) = (weak.upgrade(), path.as_ref()) {
                        window.go_to(path, line, column, true);
                    }
                });
            }
            group.add(&row);
        }
        if let Some(more) = &paged.more {
            let more = assertions::More {
                label: more.label.clone(),
                said: more.said.replace(", less called", ""),
            };
            group.add(&self.more_row("accepted", &more, "accepted"));
        }
        page.add(&group);
    }
}

/// The key a requirement's form is open under, from the key of its
/// row (`req|` and its name).
pub(super) fn form_key(key: &str) -> String {
    format!("form|{key}")
}

/// Where a form's rows go: into a group of its own, or under an
/// assertion's row.
struct Rows<'a>(&'a dyn Fn(&gtk::Widget));

impl Rows<'_> {
    fn add_row(&self, row: &impl IsA<gtk::Widget>) {
        (self.0)(row.upcast_ref());
    }
}

/// Which of the buttons at the top is the one thing to do next.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Approve,
    Install,
    Check,
    Nothing,
}

/// A row at the top that says how something stands: one that opens,
/// where it has more to say, or a plain one.
enum Head {
    Plain(adw::ActionRow),
    Opens(adw::ExpanderRow),
}

impl Head {
    fn new(opens: bool) -> Self {
        if opens {
            Head::Opens(adw::ExpanderRow::new())
        } else {
            Head::Plain(adw::ActionRow::new())
        }
    }

    /// Its title, and the one sentence under it.
    fn says(&self, title: &str, summary: Option<&str>) {
        let (title, summary) = (esc(title), esc(summary.unwrap_or_default()));
        match self {
            Head::Plain(row) => {
                row.set_title(&title);
                row.set_subtitle(&summary);
                row.set_subtitle_lines(0);
            }
            Head::Opens(row) => {
                row.set_title(&title);
                row.set_subtitle(&summary);
                row.set_subtitle_lines(0);
            }
        }
    }

    fn prefix(&self, widget: &impl IsA<gtk::Widget>) {
        match self {
            Head::Plain(row) => row.add_prefix(widget),
            Head::Opens(row) => row.add_prefix(widget),
        }
    }

    /// Its buttons, from the left. A row that opens puts each one it
    /// is given before the ones it has, so it is given them backwards.
    fn suffixes(&self, widgets: &[gtk::Button]) {
        match self {
            Head::Plain(row) => widgets.iter().for_each(|widget| row.add_suffix(widget)),
            Head::Opens(row) => widgets
                .iter()
                .rev()
                .for_each(|widget| row.add_suffix(widget)),
        }
    }

    fn widget(&self) -> &gtk::Widget {
        match self {
            Head::Plain(row) => row.upcast_ref(),
            Head::Opens(row) => row.upcast_ref(),
        }
    }
}

/// The mark beside what says how something stands; a spinner while it
/// is `turning`, which is while it is being found out.
pub(super) fn tone_mark(tone: Tone, turning: bool) -> gtk::Widget {
    if turning {
        let spinner = gtk::Spinner::new();
        spinner.start();
        return spinner.upcast();
    }
    let (icon, class) = match tone {
        // A tick every icon theme has: Adwaita has no emblem-ok.
        Tone::Good => ("object-select-symbolic", "success"),
        Tone::Attention => ("dialog-warning-symbolic", "warning"),
        // Nothing is wrong: not sealing yet, say, is a choice.
        Tone::Info => ("dialog-information-symbolic", "dim-label"),
        Tone::Unknown => ("dialog-question-symbolic", "dim-label"),
    };
    let image = gtk::Image::from_icon_name(icon);
    image.add_css_class(class);
    image.upcast()
}

/// A line that says what is being done, beside a spinner that turns
/// while it is.
pub(super) fn working(said: &str) -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    line.add_css_class("drift-working");
    let spinner = gtk::Spinner::new();
    spinner.start();
    line.append(&spinner);
    let label = gtk::Label::new(Some(said));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.add_css_class("dim-label");
    line.append(&label);
    line
}

/// The most breaks listed under one assertion.
const MOST_BREAKS: usize = 50;

/// The most lines one line of a row wraps to before it is cut short.
const MOST_LINES: i32 = 4;

/// A row of lines of text: `first`, and `under` it each of the rest,
/// dimmed. A place in them (`lib/a/b.rb::Module.name`) wraps where it
/// is joined, at `/`, `::` and `.`, and never inside a name
/// (`assertions::soft`); a line that still does not fit is cut short at
/// its end. These are plain labels that wrap by words: a row of
/// libadwaita's whose title wraps anywhere costs a hundred times as
/// much to lay out, which a list of hundreds makes into a window that
/// does not answer.
pub(super) fn lines_row(
    first: &str,
    under: &[&str],
    prefix: Option<&gtk::Widget>,
    suffix: Option<&gtk::Widget>,
) -> adw::PreferencesRow {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 3);
    column.set_hexpand(true);
    column.set_valign(gtk::Align::Center);
    let line = |text: &str, dim: bool| {
        let label = gtk::Label::new(Some(&assertions::soft(text)));
        label.set_xalign(0.0);
        label.set_wrap(true);
        label.set_wrap_mode(gtk::pango::WrapMode::Word);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        label.set_lines(MOST_LINES);
        if dim {
            label.add_css_class("dim-label");
            label.add_css_class("caption");
        }
        label
    };
    column.append(&line(first, false));
    for text in under.iter().filter(|text| !text.is_empty()) {
        column.append(&line(text, true));
    }
    let across = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    across.set_margin_top(9);
    across.set_margin_bottom(9);
    across.set_margin_start(12);
    across.set_margin_end(12);
    if let Some(prefix) = prefix {
        prefix.set_valign(gtk::Align::Center);
        across.append(prefix);
    }
    across.append(&column);
    if let Some(suffix) = suffix {
        suffix.set_valign(gtk::Align::Center);
        across.append(suffix);
    }
    // A row of libadwaita's kind with nothing of its own in it: a
    // group takes it into its list, drawn as its other rows are.
    let row = adw::PreferencesRow::new();
    row.set_activatable(false);
    row.set_child(Some(&across));
    row
}

/// What heads a part of an open row: small, and not dim.
fn heading_row(text: &str) -> adw::PreferencesRow {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.add_css_class("caption-heading");
    label.set_margin_top(9);
    label.set_margin_bottom(3);
    label.set_margin_start(12);
    label.set_margin_end(12);
    let row = adw::PreferencesRow::new();
    row.set_activatable(false);
    row.set_child(Some(&label));
    row
}

/// Makes choosing `row` (a click on it, or Return) run `go`.
pub(super) fn goes(row: &adw::PreferencesRow, go: impl Fn() + 'static) {
    let go = Rc::new(go);
    row.set_activatable(true);
    let click = gtk::GestureClick::new();
    click.set_button(gtk::gdk::BUTTON_PRIMARY);
    let clicked = go.clone();
    click.connect_released(move |gesture, _, _, _| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        clicked();
    });
    row.add_controller(click);
    row.connect_activate(move |_| go());
}
