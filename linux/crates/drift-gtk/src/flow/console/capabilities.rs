//! The console's Capabilities section (docs/capabilities.md; docs/flow.md,
//! "The census over capabilities" and "The Flow Console"): the census of
//! how the folder does each common thing today, ranked as the engine
//! ranks it, the quiet ones folded under Everywhere by Nature; each
//! capability with whether a requirement holds it, and its ways grouped
//! by what they go through, a page at a time from the engine; on a way,
//! Why (its chains) and Make This the One Way; on a held one, Add a
//! Sanctioned Place and Stop Holding; after its ways, the functions that
//! look like its sanctioned way, as suggestions with Confirm and Dismiss;
//! after the capabilities, the packages no effect puts in one (Unclaimed
//! Packages), as suggestions with Claim (a capability picked) and
//! Dismiss; and under it all the packages the folder uses, each the
//! lock records as drift read it with Confirm and Unconfirm (only what
//! a person confirmed blocks), with Record in the Lock. A package whose
//! own files carry the constants of an algorithm or a wire protocol
//! (`packs/constants.toml`) says them under it in both, as evidence
//! that never blocks; and what the
//! manifests list that the lock does not record (Not Recorded), each
//! with Record as None (docs/flow.md, New packages).
//!
//! A census and a read of packages are started and asked after
//! (`*_start`, `*_poll`) off the window's thread; what is drawn is a
//! page of ways at a time, and only the capabilities that are open: a
//! window lays out every row it is given (docs/linux.md). What is not
//! drawing is `drift_shell::capabilities`.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use adw::prelude::*;
use gtk::glib;
use serde_json::{Value, json};

use super::assertions::{goes, lines_row, working};
use super::{Console, Page, button, esc, sign_of};
use crate::flow::{POLL, adopt};
use drift_shell::arch;
use drift_shell::assertions::paged;
use drift_shell::capabilities::{
    self as model, Capability, Census, Package, Packages, Proposal, Reached, Way,
};
use drift_shell::flow_console::{Config, Requirement, Section};
use drift_shell::lookalikes;
use drift_shell::unclaimed::{self, Unclaimed};

/// How wide the column of a way's buttons is: the same on every row, so
/// that they line up.
const WAY_ACTIONS_WIDTH: i32 = 220;

/// What the section has asked of the engine, and what it answered.
#[derive(Default)]
pub(super) struct Caps {
    expected: Option<Value>,
    /// The census under way or last taken, by the engine's number.
    census: Option<u64>,
    /// How the census under way is getting on.
    working: Option<Census>,
    /// The last census that is done, and its number: what is drawn and
    /// chosen from while another is taken.
    found: Option<Census>,
    done: Option<u64>,
    polling: Option<glib::SourceId>,
    /// Counts each change to what is drawn of the census.
    found_changes: u64,
    /// The read of the folder's packages, how it stands, and what
    /// writing the lock would change.
    packages: Option<u64>,
    packages_found: Option<Packages>,
    packages_polling: Option<glib::SourceId>,
    lock_preview: Option<(String, Vec<String>, bool)>,
    packages_changes: u64,
    /// The chains of each way asked Why of, by its capability and key.
    whys: HashMap<String, Result<Vec<Reached>, String>>,
    /// When what is about to be drawn was answered or asked for: the
    /// time to its paint is said when `DRIFT_CONSOLE_TIMES` is set.
    since: Option<(Instant, &'static str)>,
}

/// Says how long the next paint after `since` took, when asked to.
fn time_paint(widget: &impl IsA<gtk::Widget>, since: Option<(Instant, &'static str)>) {
    let Some((since, what)) = since else {
        return;
    };
    if std::env::var_os("DRIFT_CONSOLE_TIMES").is_none() {
        return;
    }
    let Some(clock) = widget.frame_clock() else {
        return;
    };
    let handler = Rc::new(std::cell::RefCell::new(None));
    let held = handler.clone();
    let id = clock.connect_after_paint(move |clock| {
        crate::log::note(&format!(
            "console: {what} painted {} ms after",
            since.elapsed().as_millis()
        ));
        if let Some(id) = held.borrow_mut().take() {
            clock.disconnect(id);
        }
    });
    handler.replace(Some(id));
}

fn way_key(capability: &str, way: &Way) -> String {
    format!("{capability}#{}", way.key())
}

impl Console {
    // MARK: Asking the engine

    /// Lets go of the census and the read of packages: the console is
    /// closing.
    pub(super) fn close_capabilities(&self) {
        let mut caps = self.caps.borrow_mut();
        for source in [caps.polling.take(), caps.packages_polling.take()]
            .into_iter()
            .flatten()
        {
            source.remove();
        }
        if let Some(window) = self.window.upgrade() {
            if let Some(census) = caps.census.take() {
                let _ = window.engine().run(
                    "flow.capabilities_cancel",
                    json!({ "capabilities": census }),
                );
            }
            if let Some(packages) = caps.packages.take() {
                let _ = window
                    .engine()
                    .run("flow.packages_cancel", json!({ "packages": packages }));
            }
        }
    }

    /// Takes the census if none has been: the section is shown.
    pub(super) fn capabilities_shown(self: &Rc<Self>) {
        if self.caps.borrow().census.is_none() {
            self.take_capabilities();
        }
    }

    /// Takes a census over capabilities, in place of the one the folder
    /// had; what the last one found stays drawn meanwhile.
    pub(crate) fn review_standard(self: &Rc<Self>, expected: Value) {
        self.take_capabilities();
        if self.caps.borrow().working.is_some() {
            self.caps.borrow_mut().expected = Some(expected);
        }
    }

    fn take_capabilities(self: &Rc<Self>) {
        self.caps.borrow_mut().expected = None;
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let Some((workspace, _)) = window.workspace() else {
            return;
        };
        match window
            .engine()
            .run("flow.capabilities_start", json!({ "workspace": workspace }))
        {
            Ok(started) => {
                let mut caps = self.caps.borrow_mut();
                caps.census = started.get("capabilities").and_then(Value::as_u64);
                caps.working = Some(Census::default());
            }
            Err(failure) => {
                self.say(&format!("The scan could not be run: {failure}"));
                return;
            }
        }
        self.draw_part("caps_head");
        if self.caps.borrow().polling.is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local(POLL, move || {
            let Some(console) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if console.poll_capabilities() {
                glib::ControlFlow::Continue
            } else {
                console.caps.borrow_mut().polling = None;
                glib::ControlFlow::Break
            }
        });
        self.caps.borrow_mut().polling = Some(source);
    }

    /// Asks how the census is getting on. Whether to ask again.
    fn poll_capabilities(self: &Rc<Self>) -> bool {
        let Some(window) = self.window.upgrade() else {
            return false;
        };
        let Some(id) = self.caps.borrow().census else {
            return false;
        };
        let polled: Census = match window
            .engine()
            .run("flow.capabilities_poll", json!({ "capabilities": id }))
            .map(serde_json::from_value)
        {
            Ok(Ok(polled)) => polled,
            Ok(Err(error)) => {
                crate::log::problem(
                    "flow.capabilities_poll answered what was not understood",
                    &error.to_string(),
                );
                self.caps.borrow_mut().working = None;
                self.draw_part("caps_head");
                return false;
            }
            Err(_) => {
                let mut caps = self.caps.borrow_mut();
                caps.working = None;
                caps.census = None;
                drop(caps);
                self.draw_part("caps_head");
                return false;
            }
        };
        if polled.working() {
            let changed = self
                .caps
                .borrow()
                .working
                .as_ref()
                .is_none_or(|had| had.said() != polled.said());
            if changed {
                self.caps.borrow_mut().working = Some(polled);
                self.draw_part("caps_head");
            }
            return true;
        }
        for problem in &polled.problems {
            crate::log::problem("a scan over capabilities has a problem", problem);
        }
        {
            let mut caps = self.caps.borrow_mut();
            caps.working = None;
            if polled.done && !polled.cancelled {
                let mut found = polled;
                found.first_pages();
                caps.found = Some(found);
                caps.done = Some(id);
                caps.found_changes += 1;
                caps.whys.clear();
                caps.since = Some((Instant::now(), "the scan"));
            }
        }
        self.draw();
        let pending = self.caps.borrow_mut().expected.take();
        if let Some(expected) = pending {
            let cap = expected["capability"].as_str().unwrap_or_default();
            let place = expected["place"].as_str().unwrap_or_default();
            let valid = self.caps.borrow().found.as_ref().is_some_and(|c| {
                c.done
                    && !c.cancelled
                    && !c.truncated
                    && c.problems.is_empty()
                    && c.capabilities.iter().any(|item| {
                        item.name == cap
                            && item.sanctioned.is_empty()
                            && item
                                .groups
                                .iter()
                                .flat_map(|g| &g.ways)
                                .any(|w| w.place == place && w.sure)
                    })
            });
            if valid && self.caps.borrow().done == Some(id) {
                self.choose_checked(cap, place, Some(&expected));
            } else {
                self.say("The standard no longer matches this folder. Check the current scan.");
            }
        }
        // The packages are read once the census has read the folder:
        // the two do not read it at once.
        self.read_packages();
        false
    }

    /// Asks the engine for the next page of the ways of `name`.
    fn more_ways(self: &Rc<Self>, name: &str) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let (Some(id), Some(args)) = ({
            let caps = self.caps.borrow();
            (
                caps.done,
                caps.found
                    .as_ref()
                    .and_then(|found| found.capability(name))
                    .zip(caps.done)
                    .map(|(capability, id)| capability.next_page(id)),
            )
        }) else {
            return;
        };
        let _ = id;
        match window
            .engine()
            .run("flow.capabilities_poll", args)
            .map(serde_json::from_value::<Census>)
        {
            Ok(Ok(page)) => {
                let mut caps = self.caps.borrow_mut();
                if let Some(found) = caps.found.as_mut() {
                    found.merge_page(page);
                }
                caps.found_changes += 1;
                caps.since = Some((Instant::now(), "a page of ways"));
            }
            Ok(Err(error)) => crate::log::problem(
                "flow.capabilities_poll answered what was not understood",
                &error.to_string(),
            ),
            Err(failure) => self.say(&format!("No more ways could be had: {}", failure.message)),
        }
        let console = self.clone();
        glib::idle_add_local_once(move || console.draw_part("caps_list"));
    }

    /// Why: asks the engine for the way's page again with its chains,
    /// and shows them under it; asked again, puts them away.
    fn toggle_why(self: &Rc<Self>, capability: &str, way: &Way) {
        let key = way_key(capability, way);
        if self.caps.borrow_mut().whys.remove(&key).is_none() {
            let found = self.chains_of(capability, way);
            self.caps.borrow_mut().whys.insert(key, found);
        }
        self.caps.borrow_mut().found_changes += 1;
        let console = self.clone();
        glib::idle_add_local_once(move || console.draw_part("caps_list"));
    }

    fn chains_of(&self, capability: &str, way: &Way) -> Result<Vec<Reached>, String> {
        let window = self.window.upgrade().ok_or("The window is gone")?;
        let id = self.caps.borrow().done.ok_or("The scan is not done")?;
        let (offset, limit) = way.page;
        let answer = window
            .engine()
            .run(
                "flow.capabilities_poll",
                json!({
                    "capabilities": id,
                    "capability": capability,
                    "offset": offset,
                    "limit": limit.max(1),
                    "chains": true,
                }),
            )
            .map_err(|failure| failure.message)?;
        let page: Census = serde_json::from_value(answer).map_err(|error| error.to_string())?;
        page.capability(capability)
            .and_then(|found| found.way(&way.key()))
            .map(|found| found.chains.clone())
            .ok_or_else(|| "The way is not in the scan now: scan again".to_owned())
    }

    /// Reads the folder's packages, in place of the read it had.
    fn read_packages(self: &Rc<Self>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let Some((workspace, _)) = window.workspace() else {
            return;
        };
        // Read as for the lock: what the manifests list is read too,
        // so that Record in the Lock records it as sync does.
        match window.engine().run(
            "flow.packages_start",
            json!({ "workspace": workspace, "recording": true }),
        ) {
            Ok(started) => {
                let mut caps = self.caps.borrow_mut();
                caps.packages = started.get("packages").and_then(Value::as_u64);
                caps.lock_preview = None;
            }
            Err(failure) => {
                crate::log::problem("the packages could not be read", &failure.message);
                return;
            }
        }
        if self.caps.borrow().packages_polling.is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local(POLL, move || {
            let Some(console) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if console.poll_packages() {
                glib::ControlFlow::Continue
            } else {
                console.caps.borrow_mut().packages_polling = None;
                glib::ControlFlow::Break
            }
        });
        self.caps.borrow_mut().packages_polling = Some(source);
    }

    fn poll_packages(self: &Rc<Self>) -> bool {
        let Some(window) = self.window.upgrade() else {
            return false;
        };
        let Some(id) = self.caps.borrow().packages else {
            return false;
        };
        let polled: Packages = match window
            .engine()
            .run("flow.packages_poll", json!({ "packages": id }))
            .map(serde_json::from_value)
        {
            Ok(Ok(polled)) => polled,
            _ => {
                self.caps.borrow_mut().packages = None;
                return false;
            }
        };
        let working = polled.working();
        let changed = self
            .caps
            .borrow()
            .packages_found
            .as_ref()
            .is_none_or(|had| had.said() != polled.said() || !working);
        if changed {
            let mut caps = self.caps.borrow_mut();
            caps.packages_found = Some(polled);
            caps.packages_changes += 1;
        }
        if working {
            if changed {
                self.draw_part("caps_packages");
            }
            return true;
        }
        // What recording would change, nothing written.
        if let Some((workspace, _)) = window.workspace() {
            let preview = window
                .engine()
                .run(
                    "flow.lock_write",
                    json!({ "workspace": workspace, "packages": id, "dry_run": true }),
                )
                .ok()
                .map(|answer| {
                    let (heading, lines) = model::lock_said(&answer);
                    let differs = answer.get("differs").and_then(Value::as_bool) == Some(true);
                    (heading, lines, differs)
                });
            let mut caps = self.caps.borrow_mut();
            caps.lock_preview = preview;
            caps.packages_changes += 1;
        }
        self.draw_part("caps_packages");
        false
    }

    /// Confirm and Unconfirm for a package the lock records as drift
    /// read it: a person's word on what it does, which is what blocks
    /// (docs/capabilities.md, "Confirmed"). None for a package with
    /// nothing to confirm or take back.
    fn confirm_buttons(self: &Rc<Self>, package: &Package) -> Option<gtk::Box> {
        if !package.can_confirm() && !package.can_unconfirm() {
            return None;
        }
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        actions.set_valign(gtk::Align::Center);
        for (label, confirm, can, tip) in [
            (
                "Confirm",
                true,
                package.can_confirm(),
                format!(
                    "Vouch in .drift/effects.lock that {} reaches {}: calls of it that do block from then on where they violate a rule. It waits for sign-off like any change to .drift.",
                    package.name,
                    package.unconfirmed().join(", ")
                ),
            ),
            (
                "Unconfirm",
                false,
                package.can_unconfirm(),
                format!(
                    "Take back what was confirmed of {} ({}): calls of it are said, and do not block.",
                    package.name,
                    package.confirmed.join(", ")
                ),
            ),
        ] {
            if !can {
                continue;
            }
            let one = button(label, false);
            one.set_tooltip_text(Some(&tip));
            let weak = Rc::downgrade(self);
            let package = package.clone();
            one.connect_clicked(move |button| {
                button.set_sensitive(false);
                if let Some(console) = weak.upgrade() {
                    console.confirm_package(&package, confirm);
                }
            });
            actions.append(&one);
        }
        Some(actions)
    }

    /// Confirms what drift read of a package, every effect the lock
    /// records it reaches certainly, or takes it all back; says what
    /// came of it, and takes the census again.
    fn confirm_package(self: &Rc<Self>, package: &Package, confirm: bool) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let Some((workspace, _)) = window.workspace() else {
            return;
        };
        let command = if confirm {
            "flow.capabilities_confirm"
        } else {
            "flow.capabilities_unconfirm"
        };
        match window
            .engine()
            .run(command, model::confirm_args(workspace, package))
        {
            Ok(answer) => {
                let mut said = model::confirmation_said(&answer, confirm);
                if !self.seals() {
                    said =
                        said.replace(". It waits for sign-off, as any change to .drift does", "");
                }
                self.say(&said);
                adopt::changed(&window);
                // The census reads the packages again once it is done.
                self.take_capabilities();
            }
            Err(failure) => self.tell(
                if confirm {
                    "It was not confirmed"
                } else {
                    "It was not taken back"
                },
                &failure.message,
            ),
        }
    }

    /// Record as None: a person's word in `.drift/effects.lock` that a
    /// dependency the manifests list, which drift cannot read, reaches
    /// nothing; says what came of it, and takes the census again.
    fn record_none(self: &Rc<Self>, one: &model::NotRecorded) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let Some((workspace, _)) = window.workspace() else {
            return;
        };
        match window.engine().run(
            "flow.capabilities_record",
            model::record_none_args(workspace, one),
        ) {
            Ok(answer) => {
                let mut said = model::record_said(&answer);
                if !self.seals() {
                    said =
                        said.replace(". It waits for sign-off, as any change to .drift does", "");
                }
                self.say(&said);
                adopt::changed(&window);
                self.take_capabilities();
            }
            Err(failure) => self.tell("It was not recorded", &failure.message),
        }
    }

    /// Record in the Lock: writes `.drift/effects.lock` from the read of
    /// the packages, and says what changed in words.
    fn record_lock(self: &Rc<Self>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let (Some((workspace, _)), Some(id)) = (window.workspace(), self.caps.borrow().packages)
        else {
            return;
        };
        match window.engine().run(
            "flow.lock_write",
            json!({ "workspace": workspace, "packages": id }),
        ) {
            Ok(answer) => {
                let (mut heading, lines) = model::lock_said(&answer);
                if !self.seals() {
                    heading = heading
                        .replace(". It waits for sign-off, as any change to .drift does", "");
                }
                if lines.is_empty() {
                    self.say(&heading);
                } else {
                    self.say(&heading);
                    self.tell_long("What the lock records now", &lines.join("\n"));
                }
                adopt::changed(&window);
                self.take_capabilities();
            }
            Err(failure) => self.tell("The lock was not written", &failure.message),
        }
    }

    /// The folder's capabilities changed from outside the section (Make
    /// This the Sanctioned Way...): the census is taken again if one was.
    pub(crate) fn capabilities_changed(self: &Rc<Self>) {
        if self.caps.borrow().census.is_some() {
            self.take_capabilities();
        }
    }

    /// Hold `capability` to `place`, from the editor's Make This the
    /// Sanctioned Way...: what it would write and break, by `census` if
    /// the section has none done, shown before anything is written.
    pub(crate) fn hold_to(self: &Rc<Self>, census: u64, capability: &str, place: &str) {
        {
            let mut caps = self.caps.borrow_mut();
            if caps.done.is_none() {
                caps.done = Some(census);
            }
        }
        self.choose(capability, place);
    }

    // MARK: Look-alikes

    /// Confirm or Dismiss a look-alike of `capability`: written with
    /// `flow.config_edit`, then the census is taken again.
    fn decide(
        self: &Rc<Self>,
        capability: &str,
        called: &str,
        alike: &str,
        place: &str,
        confirm: bool,
    ) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let Some((workspace, _)) = window.workspace() else {
            return;
        };
        let edit = if confirm {
            lookalikes::confirm_edit(capability, place)
        } else {
            lookalikes::dismiss_edit(capability, place)
        };
        match window.engine().run(
            "flow.config_edit",
            json!({ "workspace": workspace, "edits": [edit] }),
        ) {
            Ok(_) => {
                self.say(&lookalikes::decided_said(confirm, alike, called));
                adopt::changed(&window);
                self.take_capabilities();
            }
            Err(failure) => self.tell("Not written", &failure.message),
        }
    }

    // MARK: Unclaimed packages

    /// Claim `package` for `capability` (`flow.capabilities_claim`), or
    /// with none, Dismiss it for each capability it was suggested for
    /// (`flow.config_edit`); then the census is taken again.
    fn decide_package(self: &Rc<Self>, one: &Unclaimed, capability: Option<&str>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let Some((workspace, _)) = window.workspace() else {
            return;
        };
        let answered = match capability {
            Some(capability) => {
                let Some(id) = self.caps.borrow().done else {
                    self.say("The scan is not done yet");
                    return;
                };
                window.engine().run(
                    "flow.capabilities_claim",
                    unclaimed::claim_args(id, &one.package, capability),
                )
            }
            None => window.engine().run(
                "flow.config_edit",
                json!({ "workspace": workspace, "edits": unclaimed::dismiss_edits(one) }),
            ),
        };
        match answered {
            Ok(_) => {
                self.say(&unclaimed::decided_said(capability, &one.package));
                adopt::changed(&window);
                self.take_capabilities();
            }
            Err(failure) => self.tell("Not written", &failure.message),
        }
    }

    /// Unclaimed Packages: after the capabilities and apart from them,
    /// the packages the census suggests claiming, each with what drift
    /// knows of it, Claim with the capability picked, and Dismiss.
    fn unclaimed_group(self: &Rc<Self>, page: &Page, found: &Census) {
        if found.unclaimed.is_empty() {
            return;
        }
        let group = adw::PreferencesGroup::new();
        group.set_title(&esc(&unclaimed::heading(
            found.unclaimed.len(),
            found.unclaimed_more,
        )));
        group.set_description(Some(&esc(unclaimed::SUGGESTIONS_ONLY)));
        group.add_css_class("drift-caps-unclaimed");
        let root = self.root();
        for one in &found.unclaimed {
            group.add(&self.unclaimed_row(one, root.as_deref()));
        }
        page.add(&group);
    }

    /// An unclaimed package's row: its name, what drift knows and how
    /// far it is called, what it could be; a capability to pick, Claim
    /// and Dismiss. Choosing it goes to where it is first called.
    fn unclaimed_row(
        self: &Rc<Self>,
        one: &Unclaimed,
        root: Option<&std::path::Path>,
    ) -> adw::PreferencesRow {
        let detail = one.detail();
        let could = one.could_said();
        let evidence = one.evidence();
        let mut lines: Vec<&str> = vec![&detail, &could];
        lines.extend(evidence.iter().map(String::as_str));
        let row = lines_row(&format!("{}  (unclaimed)", one.title()), &lines, None, None);
        row.set_tooltip_text(Some("A suggestion: not a way, never counted"));
        if let Some(column) = row
            .child()
            .and_then(|across| across.last_child())
            .and_downcast::<gtk::Box>()
        {
            let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let names: Vec<String> = one.could.iter().map(|could| could.said()).collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let pick = gtk::DropDown::from_strings(&names);
            pick.set_tooltip_text(Some("The capability to claim it for"));
            buttons.append(&pick);
            let claim = button("Claim", false);
            claim.set_tooltip_text(Some(
                "Write it among the capability's packages in .drift/flow.toml: its calls carry the capability, and a rule holds them",
            ));
            let weak = Rc::downgrade(self);
            let (chosen, picked) = (one.clone(), pick.clone());
            claim.connect_clicked(move |button| {
                let at = picked.selected() as usize;
                let Some(could) = chosen.could.get(at) else {
                    return;
                };
                button.set_sensitive(false);
                if let Some(console) = weak.upgrade() {
                    console.decide_package(&chosen, Some(&could.capability));
                }
            });
            buttons.append(&claim);
            let dismiss = button("Dismiss", false);
            dismiss.set_tooltip_text(Some(
                "Not any of these capabilities': never suggested for them again",
            ));
            let weak = Rc::downgrade(self);
            let chosen = one.clone();
            dismiss.connect_clicked(move |button| {
                button.set_sensitive(false);
                if let Some(console) = weak.upgrade() {
                    console.decide_package(&chosen, None);
                }
            });
            buttons.append(&dismiss);
            column.append(&buttons);
        }
        if let Some(first) = &one.first {
            let weak = self.window.clone();
            let path = root.map(|root| root.join(&first.file));
            let at = first.at;
            goes(&row, move || {
                if let (Some(window), Some(path)) = (weak.upgrade(), path.as_ref()) {
                    window.go_to(path, at.line, at.column, true);
                }
            });
        }
        row
    }

    // MARK: Choosing the one way

    /// Make This the One Way, and Add a Sanctioned Place: what choosing
    /// `place` for `capability` would write and break, shown before
    /// anything is written.
    fn choose(self: &Rc<Self>, capability: &str, place: &str) {
        self.choose_checked(capability, place, None);
    }
    fn choose_checked(self: &Rc<Self>, capability: &str, place: &str, expected: Option<&Value>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let Some(id) = self.caps.borrow().done else {
            self.say("The scan is not done yet");
            return;
        };
        let answer = window.engine().run(
            "flow.capabilities_propose",
            json!({ "capabilities": id, "capability": capability, "sanctioned": [place] }),
        );
        match answer.map(serde_json::from_value::<Proposal>) {
            Ok(Ok(proposal)) => {
                if let Some(preview) = expected
                    && (proposal.already.is_some()
                        || !proposal.problems.is_empty()
                        || preview["written"] != proposal.written
                        || preview["blocking"]
                            != json!(
                                proposal
                                    .blocking
                                    .iter()
                                    .map(|b| &b.fingerprint)
                                    .collect::<Vec<_>>()
                            )
                        || preview["uncertain"]
                            != json!(
                                proposal
                                    .not_sure
                                    .iter()
                                    .map(|b| &b.fingerprint)
                                    .collect::<Vec<_>>()
                            ))
                {
                    self.tell(
                        "The rule or findings changed",
                        "Review the working folder and run the simulation again.",
                    );
                    return;
                }
                self.confirm_choice(proposal, place.to_owned());
            }
            Ok(Err(error)) => {
                crate::log::problem(
                    "flow.capabilities_propose answered what was not understood",
                    &error.to_string(),
                );
                self.tell(
                    "It cannot be made the standard way",
                    "What it would write could not be read",
                );
            }
            Err(failure) => self.tell("It cannot be made the standard way", &failure.message),
        }
    }

    /// Shows what a choice would write and break; Confirm writes it.
    fn confirm_choice(self: &Rc<Self>, proposal: Proposal, place: String) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let confirm = proposal.confirm();
        let alert = adw::AlertDialog::new(Some(&confirm.heading), None);
        // libadwaita 1.5 crashes measuring an alert whose content width
        // is set: the width is asked of what is in it.
        let column = gtk::Box::new(gtk::Orientation::Vertical, 8);
        column.set_size_request(680, -1);
        let line = |text: &str, dim: bool| {
            let label = gtk::Label::new(Some(text));
            label.set_wrap(true);
            label.set_xalign(0.0);
            if dim {
                label.add_css_class("dim-label");
            }
            label
        };
        column.append(&line(&confirm.body, false));
        let mut text = format!(
            "This is written to .drift/flow.toml:\n\n{}",
            confirm.written
        );
        if !confirm.lock.is_empty() {
            text.push_str("\nAnd .drift/effects.lock records:\n");
            for entry in &confirm.lock {
                text.push_str(&format!("  {entry}\n"));
            }
        }
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroller.set_propagate_natural_height(true);
        scroller.set_max_content_height(180);
        scroller.set_child(Some(&adopt::written(&text)));
        column.append(&scroller);
        column.append(&line(&confirm.blocking, false));
        if !confirm.not_sure.is_empty() {
            column.append(&line(&confirm.not_sure, true));
        }
        if !confirm.files.is_empty() {
            // How many in each file, then each call: what is accepted.
            let mut listed: Vec<String> = confirm.files.clone();
            listed.push(String::new());
            listed.extend(proposal.blocking.iter().map(model::ProposedBreak::line));
            listed.extend(
                proposal
                    .not_sure
                    .iter()
                    .map(|broken| format!("{}   (not sure)", broken.line())),
            );
            let scroller = gtk::ScrolledWindow::new();
            scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
            scroller.set_propagate_natural_height(true);
            scroller.set_max_content_height(200);
            scroller.set_child(Some(&adopt::written(&listed.join("\n"))));
            column.append(&scroller);
        }
        let mut choices = Vec::new();
        if !proposal.legacy.is_empty() {
            let rows = gtk::Box::new(gtk::Orientation::Vertical, 4);
            for helper in &proposal.legacy {
                let button = gtk::CheckButton::with_label(&helper.helper);
                rows.append(&button);
                let callers = if helper.callers.is_empty() {
                    "No existing calls".to_owned()
                } else {
                    format!("Keep {}", helper.callers.join(", "))
                };
                rows.append(&line(&callers, true));
                if !helper.ambiguous.is_empty() {
                    rows.append(&line(
                        &format!("Unresolved {}", helper.ambiguous.join(", ")),
                        true,
                    ));
                }
                choices.push((helper.helper.clone(), button));
            }
            let scroll = gtk::ScrolledWindow::new();
            scroll.set_propagate_natural_height(true);
            scroll.set_max_content_height(140);
            scroll.set_child(Some(&rows));
            column.append(&scroll);
        }
        alert.set_extra_child(Some(&column));
        alert.add_responses(&[("cancel", "Cancel"), ("write", &confirm.button)]);
        alert.set_response_appearance("write", adw::ResponseAppearance::Suggested);
        alert.set_default_response(Some("cancel"));
        alert.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        let reviewed = self.caps.borrow().done;
        let capability = proposal.capability.clone();
        alert.connect_response(None, move |_, response| {
            if response != "write" {
                return;
            }
            if let Some(console) = weak.upgrade() {
                if console.caps.borrow().done != reviewed {
                    console.say("The scan changed. Review the standard again.");
                    return;
                }
                let freeze: Vec<_> = choices
                    .iter()
                    .filter(|(_, button)| button.is_active())
                    .map(|(helper, _)| helper.clone())
                    .collect();
                console.promote(&capability, &place, &freeze);
            }
        });
        alert.present(Some(&window.window));
    }

    /// Writes a choice the person confirmed, accepting what breaks it
    /// today as debt; then says that it waits for a seal, with Approve.
    fn promote(self: &Rc<Self>, capability: &str, place: &str, freeze: &[String]) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let (Some(id), Some(root)) = (self.caps.borrow().done, self.root()) else {
            return;
        };
        match window.engine().run(
            "flow.capabilities_promote",
            json!({
                "capabilities": id,
                "capability": capability,
                "sanctioned": [place],
                "freeze":freeze,
                "accept": true,
                "by": adopt::who(&root),
            }),
        ) {
            Ok(answer) => {
                let said = model::promoted_said(&answer);
                adopt::changed(&window);
                self.take_capabilities();
                if answer.get("waits_for_seal").and_then(Value::as_bool) == Some(true) {
                    self.offer_approve(&said);
                } else {
                    self.say(&said);
                }
            }
            Err(failure) => self.tell("Not written", &failure.message),
        }
    }

    /// Says that what was written waits for a seal, and offers Approve
    /// (the seal of Assertions).
    fn offer_approve(self: &Rc<Self>, said: &str) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        // The dialog offers Approve itself, so the status line's pointer
        // to Assertions is left out.
        let said = said.split(". It waits for sign-off").next().unwrap_or(said);
        let alert = adw::AlertDialog::new(
            Some("Written: It Waits for Sign-Off"),
            Some(&format!(
                "{said}.\n\nThe folder's rules are signed off, so the change counts at a commit only once an owner signs it off. Sign Off signs it now with your key."
            )),
        );
        alert.add_responses(&[("later", "Later"), ("approve", "Sign Off")]);
        alert.set_response_appearance("approve", adw::ResponseAppearance::Suggested);
        alert.set_default_response(Some("approve"));
        alert.set_close_response("later");
        let weak = Rc::downgrade(self);
        alert.connect_response(None, move |_, response| {
            if response == "approve"
                && let Some(console) = weak.upgrade()
            {
                console.seal(false);
            }
        });
        alert.present(Some(&window.window));
    }

    /// Stop Holding: takes the requirement over `capability` out, after
    /// asking, and says the debt it leaves orphaned.
    fn stop_holding(self: &Rc<Self>, capability: &str, called: &str) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let alert = adw::AlertDialog::new(
            Some(&format!("Stop Enforcing {called}?")),
            Some(
                "The rule over it is taken out of .drift/flow.toml: another way is no longer refused. The capability and its standard ways stay. What was allowed as its exceptions stays in .drift/accepted.toml, orphaned, to take out.",
            ),
        );
        alert.add_responses(&[("cancel", "Cancel"), ("stop", "Stop Enforcing")]);
        alert.set_response_appearance("stop", adw::ResponseAppearance::Destructive);
        alert.set_default_response(Some("cancel"));
        alert.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        let capability = capability.to_owned();
        alert.connect_response(None, move |_, response| {
            if response != "stop" {
                return;
            }
            let Some(console) = weak.upgrade() else {
                return;
            };
            let Some(window) = console.window.upgrade() else {
                return;
            };
            let Some((workspace, _)) = window.workspace() else {
                return;
            };
            match window.engine().run(
                "flow.capabilities_demote",
                json!({ "workspace": workspace, "capability": capability }),
            ) {
                Ok(answer) => {
                    console.say(&model::demoted_said(&answer));
                    adopt::changed(&window);
                    console.take_capabilities();
                }
                Err(failure) => console.tell("Not taken out", &failure.message),
            }
        });
        alert.present(Some(&window.window));
    }

    // MARK: Drawing

    /// The parts of Capabilities, each with what it is drawn from in
    /// short: the census is drawn again only when it, what is open, or
    /// what holds a capability changes.
    pub(super) fn capability_parts(
        self: &Rc<Self>,
        config: &Config,
        checked: Option<&arch::Progress>,
    ) -> Vec<(&'static str, Option<u64>)> {
        let caps = self.caps.borrow();
        let head = sign_of(&(
            caps.working.as_ref().map(Census::said),
            caps.found.as_ref().map(Census::said),
        ));
        let mut open: Vec<String> = self
            .open
            .borrow()
            .iter()
            .filter(|key| key.starts_with("cap"))
            .cloned()
            .collect();
        open.sort();
        let held: Vec<Option<model::Held>> = caps
            .found
            .iter()
            .flat_map(|found| &found.capabilities)
            .map(|capability| model::held(&capability.name, config, checked))
            .collect();
        let list = sign_of(&(caps.found_changes, caps.done, open, held));
        let packages = sign_of(&(caps.packages_changes, caps.lock_preview.clone()));
        vec![
            ("caps_head", Some(head)),
            ("caps_list", Some(list)),
            ("caps_packages", Some(packages)),
        ]
    }

    /// Draws the part `key` of Capabilities.
    pub(super) fn capability_part(
        self: &Rc<Self>,
        key: &str,
        page: &Page,
        config: &Config,
        checked: Option<&arch::Progress>,
    ) {
        match key {
            "caps_head" => self.capabilities_head(page),
            "caps_list" => {
                self.capabilities_list(page, config, checked);
                let since = self.caps.borrow_mut().since.take();
                time_paint(&page.column, since);
            }
            "caps_packages" => self.packages(page),
            _ => {}
        }
    }

    fn capabilities_head(self: &Rc<Self>, page: &Page) {
        let caps = self.caps.borrow();
        let group = adw::PreferencesGroup::new();
        group.set_title("Capabilities");
        group.set_description(Some(&esc(&match &caps.found {
            Some(found) => format!(
                "{} Choose the standard way of a capability, and what is there already is allowed as an exception: the commit check then refuses only a new way.",
                found.said()
            ),
            None => "How does this folder do each common thing today: call out over HTTP, read its configuration, run another program? Told by what the code does at the edge of the runtime, not by lists of libraries.".to_owned(),
        })));
        let again = button(
            if caps.found.is_some() {
                "Scan Again"
            } else {
                "Scan"
            },
            caps.found.is_none() && caps.working.is_none(),
        );
        again.set_sensitive(caps.working.is_none());
        let weak = Rc::downgrade(self);
        again.connect_clicked(move |button| {
            button.set_sensitive(false);
            if let Some(console) = weak.upgrade() {
                console.take_capabilities();
            }
        });
        group.set_header_suffix(Some(&again));
        page.add(&group);
        if let Some(working) = &caps.working {
            page.add(&working_line(&working.said()));
        }
    }

    fn capabilities_list(
        self: &Rc<Self>,
        page: &Page,
        config: &Config,
        checked: Option<&arch::Progress>,
    ) {
        let Some(found) = self.caps.borrow().found.clone() else {
            return;
        };
        if found.capabilities.is_empty() {
            self.unclaimed_group(page, &found);
            return;
        }
        let group = adw::PreferencesGroup::new();
        for capability in found.loud() {
            group.add(&self.capability_row(capability, config, checked));
        }
        page.add(&group);
        self.unclaimed_group(page, &found);
        if let Some(said) = found.quiet_said() {
            let shown = self.open.borrow().contains("cap-quiet");
            let quiet = adw::PreferencesGroup::new();
            quiet.set_title("Everywhere by Nature");
            quiet.set_description(Some(&esc(&format!(
                "{}. What a program does everywhere by its nature: counted like the rest, and seldom what to standardize.",
                said.trim_start_matches("Everywhere by nature: ")
            ))));
            let toggle = button(if shown { "Hide" } else { "Show" }, false);
            let weak = Rc::downgrade(self);
            toggle.connect_clicked(move |_| {
                if let Some(console) = weak.upgrade() {
                    {
                        let mut open = console.open.borrow_mut();
                        if !open.remove("cap-quiet") {
                            open.insert("cap-quiet".to_owned());
                        }
                    }
                    let console = console.clone();
                    glib::idle_add_local_once(move || console.draw_part("caps_list"));
                }
            });
            quiet.set_header_suffix(Some(&toggle));
            if shown {
                for capability in found.quiet() {
                    quiet.add(&self.capability_row(capability, config, checked));
                }
            }
            page.add(&quiet);
        }
    }

    /// A capability's row: what it is, how far it has spread, whether it
    /// is held; opened, its ways. Its ways are made only while it is
    /// open.
    fn capability_row(
        self: &Rc<Self>,
        capability: &Capability,
        config: &Config,
        checked: Option<&arch::Progress>,
    ) -> adw::ExpanderRow {
        let key = format!("cap|{}", capability.name);
        let held = model::held(&capability.name, config, checked);
        let row = adw::ExpanderRow::new();
        row.set_title(&esc(&capability.heading()));
        // One line: how sure, through what, and whether it is enforced;
        // each in full on hover.
        row.set_subtitle(&esc(&format!(
            "{}  \u{b7}  {}",
            capability.summary(),
            model::enforced_said(held.as_ref())
        )));
        row.set_subtitle_lines(1);
        row.set_tooltip_text(Some(&format!(
            "{}\n{}",
            capability.counts(),
            held.as_ref()
                .map_or_else(|| model::NOT_HELD.to_owned(), model::Held::said)
        )));
        if held.is_some() {
            let mark = gtk::Image::from_icon_name("object-select-symbolic");
            mark.add_css_class(if held.as_ref().is_some_and(|held| held.broken == 0) {
                "success"
            } else {
                "warning"
            });
            mark.set_tooltip_text(Some("Enforced as the standard by a rule"));
            row.add_prefix(&mark);
        }
        let open = self.open.borrow().contains(&key);
        row.set_expanded(open);
        let weak = Rc::downgrade(self);
        let opened = key.clone();
        row.connect_expanded_notify(move |row| {
            let Some(console) = weak.upgrade() else {
                return;
            };
            if console.drawing.get() {
                return;
            }
            if row.is_expanded() {
                console.open.borrow_mut().insert(opened.clone());
                console.caps.borrow_mut().since = Some((Instant::now(), "a capability opened"));
            } else {
                console.open.borrow_mut().remove(&opened);
            }
            // Its ways are made now, or let go of.
            let console = console.clone();
            glib::idle_add_local_once(move || console.draw_part("caps_list"));
        });
        if !open {
            return row;
        }
        if let Some(held) = &held {
            let stop = button("Stop Enforcing", false);
            let weak = Rc::downgrade(self);
            let (name, called) = (capability.name.clone(), capability.called().to_owned());
            stop.connect_clicked(move |_| {
                if let Some(console) = weak.upgrade() {
                    console.stop_holding(&name, &called);
                }
            });
            row.add_row(&lines_row(
                &format!("Enforced by {}", held.requirement),
                &[
                    &held.said(),
                    "Also Allow Here on a way below makes it one of the places too.",
                ],
                None,
                Some(stop.upcast_ref()),
            ));
        }
        if !capability.sanctioned_missing.is_empty() {
            row.add_row(&lines_row(
                &format!(
                    "Standard, and no way today: {}",
                    capability.sanctioned_missing.join(", ")
                ),
                &[],
                None,
                None,
            ));
        }
        if let Some(said) = lookalikes::shape_said(capability) {
            row.add_row(&lines_row(&said, &[], None, None));
        }
        let root = self.root();
        let whys = self.caps.borrow().whys.clone();
        for group in &capability.groups {
            let head = lines_row(&group.heading(), &[], None, None);
            head.add_css_class("drift-caps-group");
            row.add_row(&head);
            for way in &group.ways {
                row.add_row(&self.way_row(capability, way, held.is_some(), root.as_deref()));
                if let Some(found) = whys.get(&way_key(&capability.name, way)) {
                    for why in self.why_rows(found, root.as_deref()) {
                        row.add_row(&why);
                    }
                }
            }
        }
        if let Some(more) = capability.more() {
            let line = adw::ActionRow::new();
            line.set_title(&esc(&more.said));
            line.add_css_class("dim-label");
            let show = button(&more.label, false);
            let weak = Rc::downgrade(self);
            let name = capability.name.clone();
            show.connect_clicked(move |button| {
                button.set_sensitive(false);
                if let Some(console) = weak.upgrade() {
                    console.more_ways(&name);
                }
            });
            line.add_suffix(&show);
            row.add_row(&line);
        }
        // Looks like: functions shaped like a sanctioned one, after the
        // ways and apart from them; suggestions, never counted.
        if let Some(looks) = lookalikes::looks_like(capability) {
            let head = lines_row(&looks.heading, &[&looks.note], None, None);
            head.add_css_class("drift-caps-group");
            head.add_css_class("drift-caps-lookalikes");
            row.add_row(&head);
            let root = self.root();
            for alike in &looks.lookalikes {
                row.add_row(&self.lookalike_row(capability, alike, root.as_deref()));
            }
        }
        row
    }

    /// A look-alike's row: its function, where it is and how alike, what
    /// they share; Confirm and Dismiss. Choosing it goes to it.
    fn lookalike_row(
        self: &Rc<Self>,
        capability: &Capability,
        alike: &lookalikes::Lookalike,
        root: Option<&std::path::Path>,
    ) -> adw::PreferencesRow {
        let evidence = alike.evidence_said();
        let row = lines_row(
            &format!("{}  (looks like)", alike.name()),
            &[&alike.detail(), &evidence],
            None,
            None,
        );
        row.set_tooltip_text(Some("A suggestion: not a way, never counted"));
        if let Some(column) = row
            .child()
            .and_then(|across| across.last_child())
            .and_downcast::<gtk::Box>()
        {
            let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            for (label, confirm) in [("Confirm", true), ("Dismiss", false)] {
                let decide = button(label, false);
                decide.set_tooltip_text(Some(if confirm {
                    "Make it a way of this capability, pointed at"
                } else {
                    "Not a way of this capability: never suggested again"
                }));
                let weak = Rc::downgrade(self);
                let (name, called) = (capability.name.clone(), capability.called().to_owned());
                let (function, place) = (alike.name().to_owned(), alike.place.clone());
                decide.connect_clicked(move |button| {
                    button.set_sensitive(false);
                    if let Some(console) = weak.upgrade() {
                        console.decide(&name, &called, &function, &place, confirm);
                    }
                });
                buttons.append(&decide);
            }
            column.append(&buttons);
        }
        let weak = self.window.clone();
        let path = root.map(|root| root.join(&alike.file));
        let at = alike.at;
        goes(&row, move || {
            if let (Some(window), Some(path)) = (weak.upgrade(), path.as_ref()) {
                window.go_to(path, at.line, at.column, true);
            }
        });
        row
    }

    /// A way's row: its function, where it is, what kind, who calls it,
    /// its first sites (each going to where it is), whether drift is
    /// sure; and Why and Make This the One Way.
    fn way_row(
        self: &Rc<Self>,
        capability: &Capability,
        way: &Way,
        held: bool,
        root: Option<&std::path::Path>,
    ) -> adw::PreferencesRow {
        let (sites, more) = way.site_lines();
        let summary = way.summary();
        // Why and Make Standard at the end of the row, in a column as wide
        // on every row, so that they line up.
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        buttons.set_size_request(WAY_ACTIONS_WIDTH, -1);
        buttons.set_hexpand(false);
        // Why last, at the end of the row, where it is on every row.
        let ends = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        ends.set_halign(gtk::Align::End);
        ends.set_hexpand(true);
        buttons.append(&ends);
        let row = lines_row(
            &if way.sanctioned {
                format!("{}  (standard)", way.name())
            } else {
                way.name()
            },
            &[&summary],
            None,
            Some(buttons.upcast_ref()),
        );
        buttons.set_valign(gtk::Align::Start);
        // Each line one line, cut short, with the whole of it on hover.
        let column = row
            .child()
            .and_then(|across| across.first_child())
            .and_downcast::<gtk::Box>();
        if let Some(column) = &column {
            let mut line = column.first_child();
            while let Some(label) = line.and_downcast_ref::<gtk::Label>() {
                label.set_wrap(false);
                label.set_lines(1);
                label.set_tooltip_text(Some(&label.text()));
                line = label.next_sibling();
            }
            if let Some(detail) = column.first_child().and_then(|first| first.next_sibling()) {
                let full: Vec<String> = std::iter::once(way.detail())
                    .chain(way.not_sure_said())
                    .collect();
                detail.set_tooltip_text(Some(&full.join("\n")));
            }
        }
        if let Some(column) = &column {
            for site in sites {
                let go = gtk::Button::with_label(&site.line());
                go.add_css_class("flat");
                go.add_css_class("monospace");
                go.add_css_class("caption");
                go.add_css_class("drift-caps-site");
                go.set_tooltip_text(Some(&site.line()));
                go.set_halign(gtk::Align::Start);
                if let Some(label) = go.child().and_downcast::<gtk::Label>() {
                    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
                    label.set_xalign(0.0);
                }
                let weak = self.window.clone();
                let path = root.map(|root| root.join(&way.file));
                let at = site.at;
                go.connect_clicked(move |_| {
                    if let (Some(window), Some(path)) = (weak.upgrade(), path.as_ref()) {
                        window.go_to(path, at.line, at.column, true);
                    }
                });
                column.append(&go);
            }
            if let Some(more) = more {
                let label = gtk::Label::new(Some(&more));
                label.set_xalign(0.0);
                label.add_css_class("dim-label");
                label.add_css_class("caption");
                column.append(&label);
            }
            let open = self
                .caps
                .borrow()
                .whys
                .contains_key(&way_key(&capability.name, way));
            let why = button(if open { "Hide Why" } else { "Why" }, false);
            why.set_tooltip_text(Some(&format!(
                "Why this is a way to {}: the calls from it to the edge of the runtime",
                capability.does
            )));
            let weak = Rc::downgrade(self);
            let (name, this) = (capability.name.clone(), way.clone());
            why.connect_clicked(move |_| {
                if let Some(console) = weak.upgrade() {
                    console.toggle_why(&name, &this);
                }
            });
            ends.append(&why);
            if !way.sanctioned && !way.pointed {
                let choose = button(model::choose_label(held), false);
                choose.set_tooltip_text(Some(&model::choose_tip(&capability.does, held)));
                let weak = Rc::downgrade(self);
                let (name, place) = (capability.name.clone(), way.place.clone());
                choose.connect_clicked(move |_| {
                    if let Some(console) = weak.upgrade() {
                        console.choose(&name, &place);
                    }
                });
                ends.prepend(&choose);
            }
        }
        let weak = self.window.clone();
        let path = root.map(|root| root.join(&way.file));
        let at = way.at;
        goes(&row, move || {
            if let (Some(window), Some(path)) = (weak.upgrade(), path.as_ref()) {
                window.go_to(path, at.line, at.column, true);
            }
        });
        row
    }

    /// The rows of a way's chains: each effect, then its calls, a line
    /// each; a line of the folder's goes to where it is.
    fn why_rows(
        self: &Rc<Self>,
        found: &Result<Vec<Reached>, String>,
        root: Option<&std::path::Path>,
    ) -> Vec<adw::PreferencesRow> {
        let chains = match found {
            Err(why) => {
                return vec![lines_row(
                    &format!("Why cannot be said: {why}"),
                    &[],
                    None,
                    None,
                )];
            }
            Ok(chains) if chains.is_empty() => {
                return vec![lines_row(
                    "Its sites are its own calls of the doors: there is no chain to follow",
                    &[],
                    None,
                    None,
                )];
            }
            Ok(chains) => chains,
        };
        let mut rows = Vec::new();
        for reached in chains {
            let steps = reached.steps();
            let text: Vec<&str> = steps.iter().map(|step| step.text.as_str()).collect();
            let row = lines_row(&format!("Why: {}", reached.heading()), &text, None, None);
            row.add_css_class("drift-caps-why");
            // The first step of the folder's own is where to go.
            let first = steps.iter().find_map(|step| {
                let path = root?.join(step.file.as_ref()?);
                path.is_file().then_some((path, step.line?))
            });
            if let Some((path, line)) = first {
                let weak = self.window.clone();
                goes(&row, move || {
                    if let Some(window) = weak.upgrade() {
                        window.go_to(&path, line, 0, true);
                    }
                });
            }
            rows.push(row);
        }
        rows
    }

    /// The packages the folder uses, the lists that want something
    /// done, and Record in the Lock.
    fn packages(self: &Rc<Self>, page: &Page) {
        let caps = self.caps.borrow();
        let Some(packages) = caps.packages_found.clone() else {
            return;
        };
        let preview = caps.lock_preview.clone();
        drop(caps);
        let group = adw::PreferencesGroup::new();
        group.set_title("Packages");
        group.set_description(Some(&esc(&packages.said())));
        let record = button("Record in the Lock", false);
        record.set_sensitive(
            !packages.working() && preview.as_ref().is_some_and(|(_, _, differs)| *differs),
        );
        record.set_tooltip_text(Some(
            "Write .drift/effects.lock: what each package the folder calls does, the same on every machine. It waits for sign-off like any change to .drift.",
        ));
        let weak = Rc::downgrade(self);
        record.connect_clicked(move |button| {
            button.set_sensitive(false);
            if let Some(console) = weak.upgrade() {
                console.record_lock();
            }
        });
        group.set_header_suffix(Some(&record));
        if packages.working() {
            page.add(&group);
            page.add(&working_line(&packages.said()));
            return;
        }
        if let Some((heading, lines, differs)) = &preview
            && *differs
        {
            let lines: Vec<&str> = lines.iter().map(String::as_str).take(12).collect();
            group.add(&lines_row(heading, &lines, None, None));
        }
        let used: Vec<_> = packages.used().collect();
        let paged = paged(
            used.len(),
            self.more
                .borrow()
                .get("caps-packages")
                .copied()
                .unwrap_or(0),
        );
        for package in used.iter().take(paged.shown) {
            let actions = self.confirm_buttons(package);
            // Next to what drift read: the constants its files carry,
            // for the person who confirms it. Evidence never blocks.
            let detail = package.detail();
            let evidence = package.evidence();
            let mut lines: Vec<&str> = vec![&detail];
            lines.extend(evidence.iter().map(String::as_str));
            group.add(&lines_row(
                &package.title(),
                &lines,
                None,
                actions.as_ref().map(|actions| actions.upcast_ref()),
            ));
        }
        if let Some(more) = &paged.more {
            let line = adw::ActionRow::new();
            line.set_title(&esc(&more.said.replace(", less called", "")));
            line.add_css_class("dim-label");
            let show = button(&more.label, false);
            let weak = Rc::downgrade(self);
            show.connect_clicked(move |_| {
                if let Some(console) = weak.upgrade() {
                    *console
                        .more
                        .borrow_mut()
                        .entry("caps-packages".to_owned())
                        .or_default() += 1;
                    console.caps.borrow_mut().packages_changes += 1;
                    let console = console.clone();
                    glib::idle_add_local_once(move || console.draw_part("caps_packages"));
                }
            });
            line.add_suffix(&show);
            group.add(&line);
        }
        page.add(&group);
        if !packages.not_recorded.is_empty() {
            let listed = adw::PreferencesGroup::new();
            listed.set_title("Not Recorded");
            listed.set_description(Some(&esc(
                "Listed in a manifest and not recorded in .drift/effects.lock: where new packages block, a commit that adds one is refused. Record in the Lock records one that is installed; Record as None, one installed nowhere drift looks.",
            )));
            for one in packages.not_recorded.iter().take(50) {
                let record = button("Record as None", false);
                record.set_tooltip_text(Some(&format!(
                    "Record in .drift/effects.lock that {} reaches nothing: a person's word, for a package drift cannot read. It waits for sign-off like any change to .drift.",
                    one.name
                )));
                let weak = Rc::downgrade(self);
                let shown = one.clone();
                record.connect_clicked(move |button| {
                    button.set_sensitive(false);
                    if let Some(console) = weak.upgrade() {
                        console.record_none(&shown);
                    }
                });
                listed.add(&lines_row(
                    &one.title(),
                    &[&one.detail()],
                    None,
                    Some(record.upcast_ref()),
                ));
            }
            if packages.not_recorded.len() > 50 {
                let line = adw::ActionRow::new();
                line.set_title(&esc(&format!(
                    "and {} more: drift capabilities sync lists them all",
                    packages.not_recorded.len() - 50
                )));
                line.add_css_class("dim-label");
                listed.add(&line);
            }
            page.add(&listed);
        }
        for list in packages.lists() {
            let shown: Vec<String> = list.items.iter().take(20).cloned().collect();
            let mut items = shown.join(", ");
            if list.items.len() > shown.len() {
                items.push_str(&format!(", and {} more", list.items.len() - shown.len()));
            }
            let row = lines_row(
                &format!("{} ({})", list.title, list.items.len()),
                &[list.meaning, &items],
                None,
                None,
            );
            let one = adw::PreferencesGroup::new();
            one.add(&row);
            page.add(&one);
        }
    }

    /// A requirement over a capability under Assertions: its sentence and
    /// how it stands, its breaks, and the way to Capabilities, where it
    /// is changed. It has no form: the census writes it.
    pub(super) fn held_row(
        self: &Rc<Self>,
        requirement: &Requirement,
        checked: Option<&arch::Progress>,
    ) -> adw::ExpanderRow {
        let row = self.assertion_head(requirement, checked, false, None);
        let go = button("Show in Capabilities", false);
        let weak = Rc::downgrade(self);
        let key = requirement
            .capability
            .clone()
            .map(|capability| format!("cap|{capability}"));
        go.connect_clicked(move |_| {
            if let Some(console) = weak.upgrade() {
                if let Some(key) = &key {
                    console.open.borrow_mut().insert(key.clone());
                }
                let console = console.clone();
                glib::idle_add_local_once(move || console.show(Section::Capabilities));
            }
        });
        row.add_row(&lines_row(
            "Enforced over a capability: chosen, added to, and let go of under Capabilities",
            &[],
            None,
            Some(go.upcast_ref()),
        ));
        for broken in self.break_rows(checked, &requirement.name) {
            row.add_row(&broken);
        }
        row
    }
}

/// A line that says what is under way, beside a spinner.
fn working_line(said: &str) -> gtk::Box {
    working(said)
}
