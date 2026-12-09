# A7 on the Mac: Assertions in the Flow Console (brief for the port)

Linux has this on branch `wt/wave3` (0.1.51: A7 for Linux, with A6
for Linux and CI and A8, on main's 0.1.50). The Mac must match it word
for word. The Rust model is the specification: port it function for
function to Swift, and port its tests one to one. It is reproduced
whole in the appendices of this file, so nothing here is from memory:

- Appendix A: `linux/crates/drift-shell/src/assertions.rs` (the model,
  every string the section shows that is not a button or a heading).
- Appendix B: `linux/crates/drift-shell/src/assertions/tests.rs` (19
  tests; each is an expectation the Mac's must meet too, but the one
  about a Flatpak, which is Linux's alone).
- Appendix C: the diff of `flow_console.rs` and `arch.rs` in the shell
  (existing models whose words changed).

Pictures of the Linux result: `build/shots/a7-assertions.png`,
`a7-census.png`, `a7-gate.png`, `a7-propose.png`.

## 1. Commands (docs/keys.md rows, already added; no default keys)

- `flow.sanction`, title "Make This the Sanctioned Way...". In the
  Flow menu (derived from keys.md) and in the editor's context menu,
  in the flow group, after the existing flow rows there.
- `flow.gate_status`, title "Gate Status". Opens the folder's Flow
  Console at the Assertions section (scrolled to the top, where the
  strip is).

`Tests/DriftUITests/MainMenuTests.swift` (`documented()`) holds
docs/keys.md to `MainMenu.commands` row for row, so it fails on this
branch until the Mac's menu has both, with no key.

No other command rows were added. Everything else is buttons inside
the console. The section's id stays `requirements` (command ids and
`Section::Requirements` are unchanged); only its title is
"Assertions". The Overview row is titled "Assertions"; with none it
says "None: nothing is asserted of this folder yet"; broken says
"broken in N places" as before.

## 2. The section, top to bottom

Group "The Gate", description: "The gate refuses a commit that newly
breaks an assertion, whatever makes it. The seal is your signature
over the assertions: a change to them counts only once you approve
it."

1. Gate row: `Gate::strip()` gives `title`, `lines` (joined with
   newlines as the subtitle), `ok` (check mark or warning mark; no
   mark while `Unknown`), `install` (a suggested button with that
   label: "Install" or "Put It Back in Place"), `uninstall` (button
   "Uninstall"), `check` (suggested button "Check Them Now"),
   `unchecked` (one monospace row per commit under the gate row).
2. Seal row: `Seal::strip()` gives `title`, `lines`, `ok`, `approve`
   (suggested button "Approve"), `start` (button "Start Sealing").
   Subtitle: the lines before the first `weaker` one (at most 2 when
   `approve`). Then one row per remaining line: a weaker line has a
   warning mark. Mark of the seal row: not sealing yet (`start && ok`)
   has a neutral information mark, dimmed; otherwise check or warning
   by `ok`. No mark while `Unknown`.
   All buttons of the strip are disabled while one of its actions
   runs.

Group "Assertions", description: "What must stay true of this folder,
held to as the code is typed and at every commit. What breaks one is
underlined where it is. A break drift is not sure of is said, and
never blocks."

3. An expander row "Add an Assertion", subtitle "Paths pass a mark,
   every write goes through one, calls are made only here, or there is
   no path", holding the form (section 3) for a new draft
   (`Draft::new()`), with button "Add".

Group "This Folder's" (only if the folder has any):

4. One expander row per assertion: title its name; subtitle
   "{sentence}. {standing.said()}" (`Requirement::sentence()`,
   `standing(requirement, checked).said()`); mark: check if
   `standing.holds()`, else warning. Opened: the form for
   `Draft::of(requirement)` with "Remove" and "Save", then
   `break_rows(checked, name)`, one row each: title `row.title`,
   subtitle `row.detail`, mark warning (Broken), question (NotSure)
   or check dimmed (Accepted); at most 50 rows; activating the row goes to `row.file`
   at `row.at`; a row with `accept` has a button "Accept..." (section
   5).
   Which rows are open, and what is typed in them, survive a redraw; a
   draft of a row that is closed is dropped on refresh.

Group "Find the Ways" (section 4), then group "Accepted Breaks"
(section 6).

## 3. The form of an assertion

Rows, in order (those of other kinds are not shown):

- "Name": text.
- "It says": a chooser of `Kind::ALL` by `title()`; subtitle
  `kind.about()`. Changing it calls `Draft::set_kind`.
- Through: "Paths from" (chooser, `choices(config, "source", from)`),
  "To" (`"sink"`), "Pass" (`"mark"`), and a switch "By value",
  subtitle "What reaches the sink came out of the mark:
  db.save(encrypt(row)). Off, a call of the mark on the way is
  enough."
- EveryWrite: "Every call of" (sinks), "Is handed what this made"
  (marks, with a first choice "No mark: only what is written out"),
  switch "By value", subtitle "The call is handed what the mark made:
  db.save(encrypt(row)). Off, a call of the mark above it is enough."
- NoPath: "No path from" (sources), "To" (sinks).
- OnlyHere: "Calls of" (`choices(config, "calls", calls)`), then one
  row per place of `only_in` (title the place, subtitle "Only in this
  function" if it has `::`, else "Anywhere in these files", button
  "Remove"), then an entry row with the placeholder "Add a place: a
  file, a glob of files, or file::function" (Return adds it with
  `Draft::add_place`) and a button "Add This File": disabled with the
  tooltip "No file of this folder is open" when none is; else tooltip
  "A file open in this window: the calls may be made anywhere in it";
  one file open adds it, several ask which in a picker titled "Which
  file may make the calls". Files under `.drift` are left out.
- "What to say where it is broken (optional)": text (`message`).
- "Reads as": `draft.sentence()`, redrawn as the form changes.
- `draft.problems(config, was)`: each as a warning row; Save/Add is
  disabled while there is any.
- Buttons: "Remove" (existing only), "What Would This Break?" (OnlyHere
  only), "Save" (existing) or "Add" (new), suggested.

Save/Add: `flow.config_edit {workspace, version, edits:
[draft.edit(was)]}`. Status line: "{name} is written{waits}". Remove:
`flow.config_edit` with `{"op": "unrequire", "name": name}`
(`flow_console::unrequire`, as before A7); status "{name} is taken out{waits}". `{waits}` is ".
This waits for a seal" when the folder seals (its seal state, as last
read, is not "none"), else empty. After either:
`arch` is checked again, the console reads `flow.config` again, and
the gate and seal are read again.

"What Would This Break?": if `calls` is empty or there is no place,
status "Choose what the calls are of, and add a place, first". If no
census is done, take one (status "Taking a census to see what it
would break") and go on when it is done. Then `flow.census_propose
{census, kind: draft.calls, places: draft.only_in}` and show under the
buttons: a row "What it would break" with one of "Nothing today:
every call is inside the places ({allowed} of them)", "1 call today,
which you can accept as debt once it is saved", "{n} calls today,
which you can accept as debt once it is saved"; then a row per break:
title `ProposedBreak::line()`, subtitle its `text`, activating goes
to it. A refusal (`problem` in the answer, or an error) is shown in
that row instead. The preview is dropped when the draft changes.

## 4. Find the Ways (the census)

Group "Find the Ways". Before one is taken, description: "How does
this folder do each thing today? A census lists every place it
encrypts, hashes a password, opens a connection, and the rest. Choose
the one way, and what is there already is accepted as debt, so the
gate blocks only what is new." and a suggested button "Find the
Ways". After: description `Census::said()` and a plain button "Find
Them Again". While it runs the button is disabled and the status line
says the progress.

Engine, in order: `flow.census_start {workspace}` -> `{census}`;
`flow.census_poll {census}` every 100 ms (the poll of a look) until `done`; the answer
deserializes into `Census` (Appendix A). `flow.census_cancel` when
the window closes or a new one starts. An error: status "The census
could not be taken: {failure}". No folder: "A census is of a folder:
open one, or a file in one".

Each family: an expander row (open by default, remembered), title
`Family::heading()`, subtitle "{counts()}  ·  calls {called()}" (the
dot is U+00B7 with two spaces each side). Each way: a row, title
`Way::title()`, subtitle `Way::detail()`, tooltip "Called from:\n" +
each of `caller_sites` by `CallerSite::said()` on a line, then
"\n..." if `callers` is more than the sites listed, activating goes to `Way::jump()`; a button "Make This the
One Way".

"Make This the One Way": `flow.census_propose {census, kind:
family.kind, places: [way.place]}` -> `Proposal`. Error: alert "It
cannot be made the one way" with the engine's words. Else the
confirmation, from `Proposal::confirm()`:

- heading `confirm.heading`
- `confirm.body`
- "This is written to .drift/flow.toml:" and `confirm.written` in a
  monospace frame, selectable (only if `written` is not empty)
- `confirm.debt`
- each of `confirm.breaks` on a monospace line, scrolling past 180 pt
- buttons "Cancel" and `confirm.button` ("Write and Accept N" /
  "Write"), suggested, disabled unless `confirm.can_write`.

On confirm, in this order:

1. `flow.config_edit {workspace, edits: proposal.edits}` (no version).
   Failure: alert "Not written" with the engine's words, and stop.
2. If `proposal.accepts()` is not empty: `flow.accept` with
   `accept_args(workspace, proposal.accepts(), WHY_BEFORE, by)`, `by`
   being `who(git config user.name of the folder, login name)`.
   Failure: alert "The assertion is written, and its breaks were not
   accepted" with the engine's words.
3. Status line: "{name} is written" or "{name} is written.
   {accepted_said(answer)}".
4. `arch` checked again, console refreshed, gate and seal read again.

## 5. Accepting a break

"Accept..." on a broken row asks in a dialog: heading "Accept This
Break"; body "{detail}: {title}\n\nAn accepted break never blocks a
commit. It is written to .drift/accepted.toml with your name and the
reason, for whoever reads it next. Why is it accepted?"; a text field
with the placeholder "search is public"; buttons "Cancel", "Accept".
An empty reason: status "Not accepted: a break is accepted with a
reason". Else `flow.accept` with `accept_args(workspace,
[row.accept], why, by)`; failure: alert "Not accepted"; success:
status `accepted_said(answer)`, then as step 4 above.

## 6. Accepted Breaks

Group "Accepted Breaks", shown when `.drift/accepted.toml` has an
entry or cannot be read. Description: "Breaks someone said are known,
in .drift/accepted.toml: debt to pay down. An accepted break never
blocks. Remove one and the gate holds it again." If the file cannot
be read: ".drift/accepted.toml cannot be read: {problem}. Until it is
fixed by hand, nothing is accepted."

Rows from `accepted_rows(entries, checked)`: title `row.title`,
subtitle `row.detail`, activating goes to `row.jump` if any, button
"Remove".

The entries: Linux reads the file with the engine's own reader
(`drift_flow::accepted::read`), as `AcceptedEntry {fingerprint,
requirement, by, at, why, where}`. The Mac has no Rust link: read
`.drift/accepted.toml` as TOML (`[[accepted]]` tables with those
keys; `at` is a TOML datetime, shown by its date).

Remove: the engine command `flow.unaccept {workspace, fingerprints:
[fingerprint]}` (docs/commands.md; `EngineCommand.flowUnaccept` is in
`Sources/DriftCore/EngineSession.swift`). It answers `{path, removed,
waits_for_seal}`: `removed` lists the fingerprints whose entries were
taken out. Linux calls it too. The file has one writer, so do not
edit it in Swift. Status after: `unaccepted_said(answer)` (Appendix
A): "The break is no longer accepted. This waits for a seal" when
`waits_for_seal`, "The break is no longer accepted: the gate holds it
again" when not, "It was not accepted: nothing was removed" when
`removed` is empty. Failure: alert "Not removed" with the engine's
words. Then as step 4 of section 4 (the engine has already marked the
break again in what is open).

## 7. The gate and the seal

Linux links `drift-gate` as a library. The Mac runs the app's own
`Contents/Helpers/drift-check` with the folder as its working
directory, and reads its JSON, which is what the shell models
deserialize (`GateStatus`, `SealStatus` in Appendix A are those JSON
shapes, schema 1). No text is parsed. Every form below is held by a
test of the program itself (`engine/crates/drift-gate/tests/gate.rs`,
`the_json_says_all_a_window_shows_of_the_gate`; `tests/seal.rs`,
`the_json_says_all_a_window_shows_of_the_seal`):

| What | Run | Exit | Read |
|---|---|---|---|
| How the gate stands | `drift-check gate status --json` | 0 all in place, 1 not, 2 no checkout | standard output, at 0, 1 and 2 |
| Check Them Now | `drift-check gate check-unchecked --json` (the same as `gate status --check --json`) | as above | standard output; standard error has each report too |
| Install | `drift-check gate install --program LAUNCHER` (below) | 0, or 2 with why on standard error | nothing; read the status again |
| Uninstall | `drift-check gate uninstall` | 0, or 2 | nothing; read the status again |
| How the seal stands | `drift-check gate seal --status --json` | 0 sealed or not sealing, 1 not sealed, 2 it could not be read | standard output at 0 and 1; standard error at 2 |
| Approve | `drift-check gate seal --yes` | 0 sealed, 2 it could not | standard error at 2, and at 0 a line starting "drift gate seal: warning:" if there is one; then the seal's status again |
| Start Sealing | `drift-check gate seal --init --identity X --yes` (X: git's `user.email`; leave `--identity` out and the program uses that itself) | as Approve | as Approve |

- Gate: exit 0 or 1 -> `GateStatus` -> `Gate::Status`. Exit 2 with
  an object whose `repository` is null -> `Gate::NoRepository` (new in
  0.1.51: the object is `{schema, drift, repository: null, problem,
  ok: false, in_place: false, installed: null, hooks: [], unchecked:
  [], exit: 2}`). Anything else -> `Gate::Failed(standard error)`.
  Then `Gate::strip()`. The JSON has all the strip shows: `hooks`
  (each `name`, `state`, `program`, `program_present`, `if_missing`,
  `chained`), `hooks_path` (`set`, `away`), `installed`, `unchecked`
  (each `commit`, `subject`, `checked`, and `said` once checked and
  not passing), `checked_now`, `branch`, `ledger`.
- Seal: exit 0 or 1 -> `SealStatus` -> `Seal::Status`; exit 2 ->
  `Seal::Failed(standard error)`. Then `Seal::strip()`. The JSON has
  `state` (`sealed`, `stale`, `unsealed`, `not_owner`, `none`),
  `signer`, `at`, `serial`, `why`, `files`, `changes` (each `file`,
  `effect`: `weaker`, `stronger` or `other`, and `said`), `since`
  (`signer`, `at`), `first_use`, `pinned`. A folder in no repository
  is `state: "none"`.
- What Install names. `drift-check gate install` alone writes hooks
  that run the program that installed them, here the helper inside
  the app bundle. From the launcher (`Scripts/drift`, 0.1.50) the
  hooks run the launcher, `~/.local/bin/drift`, which finds the app
  that is there then. The console should do as the launcher does:
  pass `--program` with the launcher's whole path where it is
  installed. Where it is not, decide and say: the helper's path
  (`/Applications/drift.app/Contents/Helpers/drift-check`) holds only
  while the app stays where it is. There is no Flatpak on the Mac:
  `gate_install_program(found, sandboxed)` in Appendix A is called
  with `sandboxed` false.
- After Approve and Start Sealing the words of the status line come
  from the seal's status read again (`signer`, `serial`, `at`), not
  from what the program printed.
- Both are read off the main thread when the console opens, after
  every action here, and when `.drift/flow.toml`, `accepted.toml`,
  `owners` or `seal` change on disk. A later read wins over an earlier
  one still running.

Actions, each off the main thread, with the status line while it runs
and after:

- Install ("Installing the gate"): `drift-check gate install` as in
  the table (Linux: `install::install_at(folder, program,
  Missing::Block)` with the program from `gate_install_program`). No
  program: alert "The gate cannot be installed" with
  `NO_GATE_PROGRAM`. Done: "The gate is installed: a
  commit that newly breaks an assertion is refused here". Failed:
  alert "The gate was not installed" with what it said.
- Uninstall: first a confirmation, heading "Uninstall the Gate?",
  body "Its three hooks are taken out, and any that were there before
  are put back. Commits here are no longer held to the assertions.
  The ledger of what was checked stays.", buttons "Cancel",
  "Uninstall" (destructive). Running: "Taking the gate out". Done:
  "The gate is taken out: nothing holds a commit here". Failed: alert
  "The gate was not taken out".
- Check Them Now ("Checking the commits that went round the gate"):
  `drift-check gate check-unchecked --json` (Linux:
  `status::check_unchecked`). Each commit of the answer's `unchecked`
  that has `said` is one that does not pass. None: status "Every
  commit that went round the gate passes, and is entered". Some:
  status "{n} of the commits that went round the gate do not pass"
  and a dialog "What the check said" with, for each, "Commit {first 12
  of commit}  {subject}\n{said}" in monospace, scrolling. Failed:
  alert "The commits could not be checked".
  NOTE: `said` on an unchecked commit is new in the JSON in 0.1.51:
  present only where the check of that commit did not pass.
- Approve ("Sealing: your key may ask for you") = `drift-check gate
  seal --yes`; Start Sealing ("Starting to seal: your key may ask for
  you") = `drift-check gate seal --init --identity X --yes`. Run with no terminal attached and
  `SSH_ASKPASS_REQUIRE=force` in the environment, so a passphrase is
  asked by the askpass program or the agent, never on a tty.
  Already sealed: status "Already sealed by {signer} ({at}): nothing
  changed since". Made: status "Sealed by {signer} (number {serial}).
  Commit .drift/seal{ and .drift/owners} with the change it seals"
  (the owners part only when the owners file was written). If the
  seal came with a warning (a key with no passphrase): alert "Sealed,
  with a key that asks nothing" with the warning as said.
  Failed: alert "Sealing was not started" (starting) or "Not sealed",
  body `seal_failed(why, starting)`: what was said, as said, then the
  command to run in a terminal (`drift gate seal`, with `--init` when
  starting).

## 8. Make This the Sanctioned Way... (`flow.sanction`)

1. No folder: status "The sanctioned way is a folder's: open one, or
   a file in one".
2. The function: `syntax.outline` of the document, then
   `function_at(symbols, caret)`. None: status "Put the caret on or in
   a function's definition, in a file of the folder".
3. Take a census if none is done (status "Looking at what {name}
   calls, to ask what it is the one way to do"), then go on.
4. `sanctions(census, file, function)`: the families the function
   calls itself, most used first.
5. Ask, in a dialog: heading "Make {function.last} the Sanctioned
   Way". Body with families: "What is it the one way to do? Choose
   what it calls, and calls of that anywhere else will break the
   assertion; or say it in your own words." Body with none: "What is
   it the one way to do? It calls nothing the packs know as a family,
   so say it in your own words. The function is marked, and you say
   what must go through it." A chooser of each `Sanction.title`, the
   first preselected, and last "Something else, in my own words"; a
   text field (placeholder "check the login") shown only for that
   last choice (always, with no families). Buttons "Cancel",
   "Continue".
6. A family chosen: exactly "Make This the One Way" with `kind` and
   `[sanction.place]` (section 4).
7. Own words: `own_words(file, function, words)`. None (no words):
   status "Not marked: say in a word or two what it is the one way to
   do". Else `flow.config_edit {workspace, edits: [own.edit]}`
   (failure: alert "Not marked"), which writes ONLY a `[[mark]]`; open
   the console at Assertions with the Add form open on `own.draft`
   (through = the new kind, by value on); status "{last} is marked as
   {kind}. Say what must go through it, and Add". No assertion is
   written or guessed.

## 9. Notices and the problems list

`arch.rs` (Appendix C): accepted breaks are not news and not listed;
breaks drift is not sure of are not news, and are listed tagged "(not
sure)"; `standing` counts places; `standing_of` says "N calls break
it" for Only Here, "N writes break it" for every write, "N paths
break it" otherwise. `Requirement.said()` is the same sentence as the
console's.

## 10. Engine and library changes in 0.1.51

- `drift_flow::accepted::remove(text, fingerprint) -> Result<String,
  String>`.
- `drift_gate::status`: `Status`, `Hook`, `Unchecked` public;
  `of(folder)`, `check_unchecked(folder)`; `Unchecked.said`.
- `drift_gate::install`: `install_at(folder, program, missing)`,
  `uninstall_at(folder)`.
- `drift_gate::sealing`: `status_of(folder)`, `seal_folder(folder,
  &Sealing) -> Sealed`, `Sealing {init, identity, key}`, `Sealed
  {Already{signer, at}, Made(Made)}`, `Made {signer, at, serial,
  owners_written, warning}`.
- `drift_gate::seal::ssh_keygen_with(args, input, env)`.
- The CLI's text is unchanged; its status JSON gains `said` on an
  unchecked commit whose check did not pass, and an object with
  `repository: null` where there is no checkout.
- `flow.unaccept {workspace, fingerprints}` -> `{path, removed,
  waits_for_seal}` in drift-kernel, over `accepted::remove`, with
  `case flowUnaccept = "flow.unaccept"` in the Swift mirror.
- A family `hash` in the packs (digests and HMACs), titled "Hashing"
  by the census (`flow.census_poll` answers each family's `title`)
  and in `FAMILIES`; `session` is gone from both.
- `unaccepted_said(answer)` and `gate_install_program(found,
  sandboxed)` in the model (Appendix A), with a test each.

## 11. Things that bit on Linux

- libadwaita 1.5 crashes on an alert with a content width set. Not
  the Mac's problem; the confirmation is about 600 pt wide.
- A selectable label in a dialog must not take the focus, or it opens
  all selected.
- After Remove of an accepted entry on a sealed folder the strip goes
  to CHANGED SINCE SEAL at once: read the seal again after every
  write.



## Appendix A: linux/crates/drift-shell/src/assertions.rs

````rust
//! Assertions: what a folder says must stay true of it, as the Flow
//! Console's Assertions section shows and changes it (docs/assertions.md,
//! "In the editor"; docs/flow.md, "The Flow Console").
//!
//! An assertion is a `[[require]]` of the folder's `.drift/flow.toml`, of
//! one of four kinds: paths pass a mark, every write goes through one,
//! calls are made only here, or there is no path. This is the part that is
//! not drawing: each kind as a sentence, the form that writes one and what
//! is wrong with it before the engine is asked, how each stands (broken,
//! not sure, accepted), the census a folder is adopted from and what
//! choosing a way would write, the breaks that were accepted, and how the
//! gate and the seal stand, in words.
//!
//! The answers read here are the engine's (`flow.config`, `arch.poll`,
//! `flow.census_poll`, `flow.census_propose`: docs/commands.md) and the
//! gate's (`drift gate status --json`, `drift gate seal --status --json`:
//! docs/gate.md). Nothing here words a path as a finding that data
//! arrives, and nothing blocks on what drift is not sure of.

#![allow(
    missing_docs,
    reason = "the fields are the engine's and the gate's answers, described in docs/commands.md and docs/gate.md"
)]

use serde::Deserialize;
use serde_json::{Value, json};

use crate::arch;
use crate::flow::Place;
use crate::flow_console::{Config, Requirement};
use crate::outline::{self, Spot, Symbol};

/// The dot between the parts of a line.
const DOT: &str = "  \u{b7}  ";

fn count(n: u64, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

// MARK: Kinds and sentences

/// What an assertion is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Every path from some sources to some sinks passes a mark.
    Through,
    /// Every call of a sink is handed what passed a mark (no `from`).
    EveryWrite,
    /// The calls of a mark are made only in the places listed.
    OnlyHere,
    /// There is no path from some sources to some sinks.
    NoPath,
}

impl Kind {
    /// Every kind, in the order the chooser lists them.
    pub const ALL: [Kind; 4] = [
        Kind::Through,
        Kind::EveryWrite,
        Kind::OnlyHere,
        Kind::NoPath,
    ];

    /// What the chooser calls it.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Kind::Through => "Paths pass a mark",
            Kind::EveryWrite => "Every write goes through",
            Kind::OnlyHere => "Only here",
            Kind::NoPath => "No path",
        }
    }

    /// What it holds, on a line under the chooser.
    #[must_use]
    pub fn about(self) -> &'static str {
        match self {
            Kind::Through => {
                "Every path, by calls, from these sources to these sinks passes the mark on the way."
            }
            Kind::EveryWrite => {
                "Every call of these sinks, whatever reaches it, is handed what the mark made."
            }
            Kind::OnlyHere => {
                "Calls of this are made only in the places listed. A call anywhere else breaks it, the moment it is written."
            }
            Kind::NoPath => "No path, by calls, leads from these sources to these sinks.",
        }
    }

    /// The kind of a requirement that says these.
    #[must_use]
    pub fn of(from: &str, through: Option<&str>, calls: Option<&str>) -> Kind {
        if calls.is_some() {
            Kind::OnlyHere
        } else if from.trim().is_empty() {
            Kind::EveryWrite
        } else if through.is_some_and(|through| !through.trim().is_empty()) {
            Kind::Through
        } else {
            Kind::NoPath
        }
    }
}

/// The families the packs ship, as the engine's census calls them: the
/// kind of their marks, and what a person calls it.
pub const FAMILIES: [(&str, &str); 9] = [
    ("cipher", "Encryption"),
    ("password-hash", "Password hashing"),
    ("hash", "Hashing"),
    ("token", "Tokens"),
    ("random", "Randomness"),
    ("sql-connect", "Database connections"),
    ("http-client", "HTTP clients"),
    ("subprocess", "Subprocesses"),
    ("deserialize", "Unsafe loading"),
];

/// The kind of the mark that choosing a sanctioned way writes: the
/// answer, not a family.
pub const SANCTIONED: &str = "sanctioned";

/// What a person calls the family `kind`, if the packs ship it.
#[must_use]
pub fn family_title(kind: &str) -> Option<&'static str> {
    FAMILIES
        .iter()
        .find(|(known, _)| *known == kind)
        .map(|(_, title)| *title)
}

fn named(word: &str, any: &str) -> String {
    match word.trim() {
        "*" => any.to_owned(),
        "" => "nothing named".to_owned(),
        word => word.to_owned(),
    }
}

/// A requirement as a sentence, whatever kind it is:
///
/// - "Paths from request to sql pass auth"
/// - "Paths from request to sql pass auth, by value: what reaches sql
///   came out of it"
/// - "Every call of datastore is handed what encrypt made" (by value;
///   by call, "what passed encrypt"; with no mark, "only what is written
///   out")
/// - "No path from request to eval"
/// - "Calls of cipher are made only in app/security/crypto.py::seal"
#[must_use]
pub fn sentence(
    from: &str,
    to: &str,
    through: Option<&str>,
    by_value: bool,
    calls: Option<&str>,
    only_in: &[String],
) -> String {
    let through = through.map(str::trim).filter(|through| !through.is_empty());
    let sink = named(to, "any sink");
    match Kind::of(from, through, calls) {
        Kind::OnlyHere => {
            let places = if only_in.is_empty() {
                "no place named".to_owned()
            } else {
                only_in.join(", ")
            };
            format!(
                "Calls of {} are made only in {places}",
                named(calls.unwrap_or_default(), "any mark")
            )
        }
        Kind::EveryWrite => match through {
            None => format!("Every call of {sink} is handed only what is written out"),
            Some(through) if by_value => format!(
                "Every call of {sink} is handed what {} made",
                named(through, "any mark")
            ),
            Some(through) => format!(
                "Every call of {sink} is handed what passed {}",
                named(through, "any mark")
            ),
        },
        Kind::NoPath => format!("No path from {} to {sink}", named(from, "any source")),
        Kind::Through => {
            let said = format!(
                "Paths from {} to {sink} pass {}",
                named(from, "any source"),
                named(through.unwrap_or_default(), "any mark")
            );
            if by_value {
                format!("{said}, by value: what reaches {sink} came out of it")
            } else {
                said
            }
        }
    }
}

// MARK: How an assertion stands

/// How one assertion stands after the last check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standing {
    /// Breaks drift is sure of that nobody accepted.
    pub broken: u64,
    /// What drift could not tell of. These never block.
    pub unsure: u64,
    /// Breaks the folder's `.drift/accepted.toml` accepts.
    pub accepted: u64,
    /// Whether the folder has been checked at all.
    pub checked: bool,
    /// What it names that nothing is: it could never be broken.
    pub unknown: Vec<String>,
}

impl Standing {
    /// What the row says after the sentence: "2 broken  ·  1 not sure  ·
    /// 3 accepted", "Holds", "Not checked yet".
    #[must_use]
    pub fn said(&self) -> String {
        if !self.unknown.is_empty() {
            return format!("It can never be broken: {}", self.unknown.join("; "));
        }
        if !self.checked {
            return "Not checked yet".to_owned();
        }
        let mut parts = vec![if self.broken == 0 {
            "Holds".to_owned()
        } else {
            format!("{} broken", self.broken)
        }];
        if self.unsure > 0 {
            parts.push(format!("{} not sure", self.unsure));
        }
        if self.accepted > 0 {
            parts.push(format!("{} accepted", self.accepted));
        }
        parts.join(DOT)
    }

    /// Whether the row is marked as holding: checked, and nothing sure
    /// breaks it.
    #[must_use]
    pub fn holds(&self) -> bool {
        self.checked && self.broken == 0
    }
}

/// How the requirement `requirement` stands, by the last check.
#[must_use]
pub fn standing(requirement: &Requirement, checked: Option<&arch::Progress>) -> Standing {
    let found = checked.and_then(|progress| {
        progress
            .requirements
            .iter()
            .find(|found| found.name == requirement.name)
    });
    Standing {
        broken: found.map_or(0, |found| found.broken),
        unsure: found.map_or(0, |found| found.uncertain),
        accepted: found.map_or(0, |found| found.accepted),
        checked: checked.is_some(),
        unknown: requirement.unknown.clone(),
    }
}

/// How a break stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BreakState {
    /// drift is sure of it and nobody accepted it: the gate blocks it.
    Broken,
    /// drift could not tell: said, and never blocks.
    NotSure,
    /// The folder's `.drift/accepted.toml` accepts it.
    Accepted,
}

/// One break of an assertion, as its row lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct BreakRow {
    /// What is said at the place, without the assertion's name twice.
    pub title: String,
    /// Where, and how it stands if not plainly broken.
    pub detail: String,
    pub file: String,
    pub at: Place,
    pub fingerprint: Option<String>,
    pub state: BreakState,
    /// What `flow.accept` takes for it, when it can be accepted: a break
    /// drift is sure of, with a fingerprint, that is not accepted yet.
    pub accept: Option<Value>,
}

fn where_of(file: &str, at: Place) -> String {
    format!("{file}:{}", at.line + 1)
}

/// What a break says, without its requirement's name in front.
fn said_of(broken: &arch::Broken) -> String {
    let prefix = format!("{}: ", broken.requirement);
    broken
        .said
        .strip_prefix(&prefix)
        .unwrap_or(&broken.said)
        .to_owned()
}

/// The breaks of the assertion `name` in the last check: the broken
/// first, then what drift is not sure of, then the accepted.
#[must_use]
pub fn break_rows(checked: Option<&arch::Progress>, name: &str) -> Vec<BreakRow> {
    let mut rows: Vec<BreakRow> = checked
        .map(|progress| {
            progress
                .broken
                .iter()
                .filter(|broken| broken.requirement == name)
                .map(|broken| {
                    let state = if broken.accepted {
                        BreakState::Accepted
                    } else if broken.uncertain {
                        BreakState::NotSure
                    } else {
                        BreakState::Broken
                    };
                    let place = where_of(&broken.file, broken.at);
                    let fingerprint = broken.fingerprint();
                    // An Only Here break names what is called there, where
                    // the assertion's own message stands in its title.
                    let title = said_of(broken);
                    let shown = match broken.callee.as_deref() {
                        Some(callee) if !callee.is_empty() && !title.contains(callee) => {
                            format!("{place}{DOT}calls {callee}")
                        }
                        _ => place.clone(),
                    };
                    BreakRow {
                        title,
                        detail: match state {
                            BreakState::Broken => shown,
                            BreakState::NotSure => {
                                format!("{shown}{DOT}not sure: it does not block")
                            }
                            BreakState::Accepted => format!("{shown}{DOT}accepted"),
                        },
                        file: broken.file.clone(),
                        at: broken.at,
                        accept: fingerprint
                            .as_ref()
                            .filter(|_| state == BreakState::Broken)
                            .map(|fingerprint| {
                                json!({
                                    "fingerprint": fingerprint,
                                    "requirement": broken.requirement,
                                    "where": place,
                                })
                            }),
                        fingerprint,
                        state,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    rows.sort_by_key(|row| row.state);
    rows
}

/// What the side of the console says beside Assertions: how many there
/// are, and how many breaks drift is sure of.
#[must_use]
pub fn side_count(config: &Config, checked: Option<&arch::Progress>) -> String {
    let broken: u64 = checked.map_or(0, |progress| {
        progress.requirements.iter().map(|found| found.broken).sum()
    });
    if broken > 0 {
        format!("{} \u{b7} {broken} broken", config.requirements.len())
    } else {
        config.requirements.len().to_string()
    }
}

// MARK: The form

/// One thing a field of the form can name, and what the chooser calls it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// What is written: `*`, a kind, or a rule's name.
    pub value: String,
    /// What a person reads: "Any source", "Encryption (cipher)".
    pub title: String,
}

fn choice(value: &str, title: String) -> Choice {
    Choice {
        value: value.to_owned(),
        title,
    }
}

/// What a field of the form may name, from the folder's catalog. `what`
/// is `source`, `sink`, `mark` (a mark to pass), or `calls` (the marks an
/// Only Here is about): `*`, then every kind, the packs' families under
/// their plain titles, then every rule's name. A value the form holds
/// that is none of them comes last, said as not known.
#[must_use]
pub fn choices(config: &Config, what: &str, current: &str) -> Vec<Choice> {
    let of = if what == "calls" { "mark" } else { what };
    let any = match what {
        "source" => "Any source",
        "sink" => "Any sink",
        _ => "Any mark",
    };
    let mut choices = vec![choice("*", any.to_owned())];
    for word in config.words(of).into_iter().skip(1) {
        // The sanctioned way is the answer to an Only Here, not what
        // one is about.
        if what == "calls" && word == SANCTIONED {
            continue;
        }
        let title = match family_title(&word).filter(|_| of == "mark") {
            Some(title) => format!("{title} ({word})"),
            None => word.clone(),
        };
        choices.push(choice(&word, title));
    }
    if !current.is_empty() && !choices.iter().any(|choice| choice.value == current) {
        choices.push(choice(current, format!("{current} (not known)")));
    }
    choices
}

/// An assertion being written in the console's form, kept as it is typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub kind: Kind,
    pub name: String,
    pub from: String,
    pub to: String,
    pub through: String,
    /// Whether the mark is passed only by what it made. On for an
    /// assertion made here.
    pub by_value: bool,
    pub calls: String,
    pub only_in: Vec<String>,
    pub message: String,
}

impl Default for Draft {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether `place`, one of an Only Here's places, names somewhere: a glob
/// of files, or a glob and a function after `::`. As the engine reads
/// one.
#[must_use]
pub fn place_is_right(place: &str) -> bool {
    match place.split_once("::") {
        None => !place.trim().is_empty(),
        Some((file, function)) => {
            !file.trim().is_empty()
                && !function.trim().is_empty()
                && function
                    .replace("::", ".")
                    .split('.')
                    .all(|part| !part.trim().is_empty())
        }
    }
}

impl Draft {
    /// A new assertion: paths pass a mark, by value.
    #[must_use]
    pub fn new() -> Self {
        Self {
            kind: Kind::Through,
            name: String::new(),
            from: "*".to_owned(),
            to: "*".to_owned(),
            through: String::new(),
            by_value: true,
            calls: String::new(),
            only_in: Vec::new(),
            message: String::new(),
        }
    }

    /// The form for a requirement the folder has, as it is.
    #[must_use]
    pub fn of(requirement: &Requirement) -> Self {
        Self {
            kind: requirement.kind(),
            name: requirement.name.clone(),
            from: requirement.from.clone(),
            to: requirement.to.clone(),
            through: requirement.through.clone().unwrap_or_default(),
            by_value: requirement.by_value(),
            calls: requirement.calls.clone().unwrap_or_default(),
            only_in: requirement.only_in.clone(),
            message: requirement.message.clone().unwrap_or_default(),
        }
    }

    /// Changes its kind, keeping what the new kind also says. A kind
    /// about paths that had no source named is about any.
    pub fn set_kind(&mut self, kind: Kind) {
        self.kind = kind;
        if matches!(kind, Kind::Through | Kind::NoPath) && self.from.trim().is_empty() {
            self.from = "*".to_owned();
        }
        if kind != Kind::OnlyHere && self.to.trim().is_empty() {
            self.to = "*".to_owned();
        }
    }

    /// Adds a place the calls may be made, once. Whether it was added.
    pub fn add_place(&mut self, place: &str) -> bool {
        let place = place.trim();
        if place.is_empty() || self.only_in.iter().any(|had| had == place) {
            return false;
        }
        self.only_in.push(place.to_owned());
        true
    }

    /// The requirement it writes: only what its kind says.
    #[must_use]
    pub fn requirement(&self) -> Requirement {
        let word = |text: &str| text.trim().to_owned();
        let through = Some(word(&self.through)).filter(|through| !through.is_empty());
        let message = Some(word(&self.message)).filter(|message| !message.is_empty());
        let mut requirement = Requirement {
            name: word(&self.name),
            message,
            ..Requirement::default()
        };
        match self.kind {
            Kind::OnlyHere => {
                requirement.calls = Some(word(&self.calls));
                requirement.only_in = self
                    .only_in
                    .iter()
                    .map(|place| word(place))
                    .filter(|place| !place.is_empty())
                    .collect();
            }
            Kind::Through => {
                requirement.from = word(&self.from);
                requirement.to = word(&self.to);
                requirement.by = Some(if self.by_value { "value" } else { "call" }.to_owned());
                requirement.through = through;
            }
            Kind::EveryWrite => {
                requirement.to = word(&self.to);
                requirement.by = Some(
                    if self.by_value && through.is_some() {
                        "value"
                    } else {
                        "call"
                    }
                    .to_owned(),
                );
                requirement.through = through;
            }
            Kind::NoPath => {
                requirement.from = word(&self.from);
                requirement.to = word(&self.to);
                requirement.by = Some("call".to_owned());
            }
        }
        requirement
    }

    /// It as a sentence, as it would read once written.
    #[must_use]
    pub fn sentence(&self) -> String {
        self.requirement().sentence()
    }

    /// What is wrong with it, as the engine would refuse it: nothing, if
    /// it can be written. `was` is the name of the one being changed.
    #[must_use]
    pub fn problems(&self, config: &Config, was: Option<&str>) -> Vec<String> {
        let mut problems = Vec::new();
        let name = self.name.trim();
        if name.is_empty() {
            problems.push("Give it a name".to_owned());
        } else if Some(name) != was
            && config
                .requirements
                .iter()
                .any(|requirement| requirement.name == name)
        {
            problems.push(format!("Another assertion is called \"{name}\""));
        }
        let empty = |text: &str| text.trim().is_empty();
        match self.kind {
            Kind::OnlyHere => {
                if empty(&self.calls) {
                    problems.push("Choose what the calls are of".to_owned());
                }
                let places: Vec<&String> =
                    self.only_in.iter().filter(|place| !empty(place)).collect();
                if places.is_empty() {
                    problems.push("Add at least one place the calls may be made".to_owned());
                }
                for wrong in places.iter().filter(|place| !place_is_right(place)) {
                    problems.push(format!(
                        "\"{wrong}\" names no place: a file, a glob of files, or file::function"
                    ));
                }
            }
            Kind::Through => {
                if empty(&self.from) {
                    problems.push("Choose where the paths are from".to_owned());
                }
                if empty(&self.to) {
                    problems.push("Choose where the paths are to".to_owned());
                }
                if empty(&self.through) {
                    problems.push("Choose the mark the paths are to pass".to_owned());
                }
            }
            Kind::EveryWrite => {
                if empty(&self.to) {
                    problems.push("Choose what is written to".to_owned());
                }
            }
            Kind::NoPath => {
                if empty(&self.from) {
                    problems.push("Choose where the paths are from".to_owned());
                }
                if empty(&self.to) {
                    problems.push("Choose where the paths are to".to_owned());
                }
            }
        }
        problems
    }

    /// The edit that writes it, called `was` before if it was another.
    #[must_use]
    pub fn edit(&self, was: Option<&str>) -> Value {
        self.requirement().edit(was)
    }
}

// MARK: The census

/// What a family calls, as it is written, and how often.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Callee {
    pub callee: String,
    #[serde(default)]
    pub calls: u64,
}

/// One call of a family, made by a way itself.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Direct {
    pub callee: String,
    #[serde(default)]
    pub rule: String,
    pub at: Place,
    #[serde(default)]
    pub text: String,
}

/// One call of a way's function, from elsewhere in the folder.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct CallerSite {
    pub file: String,
    #[serde(default)]
    pub function: Option<String>,
    pub at: Place,
    #[serde(default)]
    pub unsure: bool,
}

impl CallerSite {
    /// "app/accounts.py:7  in register", and "(not sure)" where drift
    /// matched it by name alone.
    #[must_use]
    pub fn said(&self) -> String {
        let mut said = where_of(&self.file, self.at);
        match &self.function {
            Some(function) => said.push_str(&format!("  in {function}")),
            None => said.push_str("  at the top of the file"),
        }
        if self.unsure {
            said.push_str("  (not sure)");
        }
        said
    }
}

/// One manner in which a folder does what a family is for.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Way {
    /// `wrapper` (a function others call) or `direct`.
    pub kind: String,
    #[serde(default)]
    pub function: Option<String>,
    pub file: String,
    /// The way as a requirement's `only_in` writes it.
    pub place: String,
    /// Where the function's name is; None at the top of a file.
    #[serde(default)]
    pub at: Option<Place>,
    #[serde(default)]
    pub calls: u64,
    #[serde(default)]
    pub direct: Vec<Direct>,
    #[serde(default)]
    pub callers: u64,
    #[serde(default)]
    pub unsure: u64,
    #[serde(default)]
    pub caller_sites: Vec<CallerSite>,
}

impl Way {
    /// Its row's title: the place, the top of a file said as that.
    #[must_use]
    pub fn title(&self) -> String {
        if self.function.is_some() {
            self.place.clone()
        } else {
            format!("{} (top level)", self.file)
        }
    }

    /// What it calls, as written, each once: "Fernet", "AES.new x2".
    #[must_use]
    pub fn callees(&self) -> String {
        let mut seen: Vec<(String, u64)> = Vec::new();
        for direct in &self.direct {
            match seen.iter_mut().find(|(callee, _)| *callee == direct.callee) {
                Some((_, times)) => *times += 1,
                None => seen.push((direct.callee.clone(), 1)),
            }
        }
        seen.into_iter()
            .map(|(callee, times)| {
                if times > 1 {
                    format!("{callee} x{times}")
                } else {
                    callee
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Its row's second line: who calls it, with how many drift is not
    /// sure of, and what it calls. "6 callers (1 not sure)  ·  calls
    /// Fernet"; "direct: nothing calls it  ·  calls AES.new".
    #[must_use]
    pub fn detail(&self) -> String {
        let callers = if self.callers > 0 {
            let mut said = count(self.callers, "caller", "callers");
            if self.unsure > 0 {
                said.push_str(&format!(" ({} not sure)", self.unsure));
            }
            said
        } else if self.function.is_some() {
            "direct: nothing calls it".to_owned()
        } else {
            "direct: at the top of the file".to_owned()
        };
        let callees = self.callees();
        if callees.is_empty() {
            callers
        } else {
            format!("{callers}{DOT}calls {callees}")
        }
    }

    /// Where choosing its row goes: the function's name, or its first
    /// call of the family.
    #[must_use]
    pub fn jump(&self) -> Option<(String, Place)> {
        self.at
            .or_else(|| self.direct.first().map(|direct| direct.at))
            .map(|at| (self.file.clone(), at))
    }
}

/// How a folder does one thing today: every way.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Family {
    /// The marks' kind: `cipher`.
    pub kind: String,
    /// What a person calls it: "Encryption".
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub calls: u64,
    #[serde(default)]
    pub uses: u64,
    #[serde(default)]
    pub ways: Vec<Way>,
    #[serde(default)]
    pub libraries: Vec<String>,
    #[serde(default)]
    pub callees: Vec<Callee>,
}

impl Family {
    /// "Encryption (cipher)"; a folder's own family is its kind alone.
    #[must_use]
    pub fn heading(&self) -> String {
        if self.title.is_empty() || self.title == self.kind {
            self.kind.clone()
        } else {
            format!("{} ({})", self.title, self.kind)
        }
    }

    /// "4 ways, 10 uses".
    #[must_use]
    pub fn counts(&self) -> String {
        format!(
            "{}, {}",
            count(self.ways.len() as u64, "way", "ways"),
            count(self.uses, "use", "uses")
        )
    }

    /// What it calls in all: "AES.new 2, Fernet 2".
    #[must_use]
    pub fn called(&self) -> String {
        self.callees
            .iter()
            .map(|callee| format!("{} {}", callee.callee, callee.calls))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// What `flow.census_poll` says.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Census {
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub cancelled: bool,
    #[serde(default)]
    pub files: u64,
    #[serde(default)]
    pub read: u64,
    #[serde(default)]
    pub tests_left_out: u64,
    #[serde(default)]
    pub problems: Vec<String>,
    #[serde(default)]
    pub families: Vec<Family>,
}

impl Census {
    /// What is said over the families: how it is getting on, or what it
    /// found.
    #[must_use]
    pub fn said(&self) -> String {
        if !self.done {
            return format!("Reading: {} of {} files", self.read, self.files);
        }
        if self.families.is_empty() {
            return "No family the packs know, and no mark of this folder's, is called here."
                .to_owned();
        }
        let several = self
            .families
            .iter()
            .filter(|family| family.ways.len() > 1)
            .count() as u64;
        let mut said = format!(
            "{} found in {}.",
            count(self.families.len() as u64, "family", "families"),
            count(self.files, "file", "files")
        );
        if several > 0 {
            said.push_str(&format!(
                " {} done more than one way.",
                if several == 1 {
                    "1 is".to_owned()
                } else {
                    format!("{several} are")
                }
            ));
        }
        if self.tests_left_out > 0 {
            said.push_str(&format!(
                " {} left out.",
                count(self.tests_left_out, "test file", "test files")
            ));
        }
        said
    }
}

/// One call that would break a proposed assertion today.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ProposedBreak {
    pub fingerprint: String,
    #[serde(default)]
    pub requirement: String,
    pub file: String,
    #[serde(default)]
    pub function: Option<String>,
    pub at: Place,
    #[serde(default)]
    pub callee: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub said: String,
}

impl ProposedBreak {
    /// "billing/export.py:6  Fernet  in export_rows".
    #[must_use]
    pub fn line(&self) -> String {
        format!(
            "{}  {}  {}",
            where_of(&self.file, self.at),
            self.callee,
            match &self.function {
                Some(function) => format!("in {function}"),
                None => "at the top of the file".to_owned(),
            }
        )
    }
}

/// What `flow.census_propose` says: what choosing would write, and break.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Proposal {
    pub kind: String,
    /// The requirement, as `flow.config_edit` takes it.
    #[serde(default)]
    pub requirement: Value,
    #[serde(default)]
    pub mark: Option<Value>,
    /// What to hand `flow.config_edit` when the person says.
    #[serde(default)]
    pub edits: Vec<Value>,
    /// What the edits alone write, as TOML.
    #[serde(default)]
    pub written: String,
    #[serde(default)]
    pub allowed: u64,
    #[serde(default)]
    pub breaks: Vec<ProposedBreak>,
    /// The folder's requirements about the same calls already.
    #[serde(default)]
    pub already: Vec<String>,
    #[serde(default)]
    pub path: String,
    /// Why the rules file would not take the edits.
    #[serde(default)]
    pub problem: Option<String>,
}

/// Why a break that was there when its assertion was made is accepted.
pub const WHY_BEFORE: &str = "there before the assertion";

/// What is shown before a proposal is written, for the person to confirm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirm {
    /// The assertion's name: "One way to encrypt".
    pub heading: String,
    /// What it says, and anything to know first.
    pub body: String,
    /// What is written to `.drift/flow.toml`, as TOML.
    pub written: String,
    /// What is said over the breaks.
    pub debt: String,
    /// Each call that breaks it today, a line each.
    pub breaks: Vec<String>,
    /// Whether it can be written at all.
    pub can_write: bool,
    /// What the button that writes says.
    pub button: String,
}

impl Proposal {
    /// The assertion's name.
    #[must_use]
    pub fn name(&self) -> String {
        self.requirement
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("The assertion")
            .to_owned()
    }

    /// What to show before writing it.
    #[must_use]
    pub fn confirm(&self) -> Confirm {
        let only_in: Vec<String> = self
            .requirement
            .get("only_in")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|place| place.as_str().map(str::to_owned))
            .collect();
        let calls = self
            .requirement
            .get("calls")
            .and_then(Value::as_str)
            .unwrap_or(&self.kind);
        let mut body = format!("{}.", sentence("", "", None, false, Some(calls), &only_in));
        if self.mark.is_some() {
            body.push_str(" The function is marked as the sanctioned way.");
        }
        if !self.already.is_empty() {
            body.push_str(&format!(
                " This folder already has an assertion about the same calls: {}.",
                self.already.join(", ")
            ));
        }
        if let Some(problem) = &self.problem {
            body.push_str(&format!(" It cannot be written: {problem}"));
        }
        let n = self.breaks.len() as u64;
        let debt = if n == 0 {
            "Nothing breaks it today.".to_owned()
        } else {
            format!(
                "{} today. {} accepted as debt in .drift/accepted.toml, so the gate blocks only what is new:",
                if n == 1 {
                    "1 call breaks it".to_owned()
                } else {
                    format!("{n} calls break it")
                },
                if n == 1 { "It is" } else { "They are" }
            )
        };
        Confirm {
            heading: self.name(),
            body,
            written: self.written.clone(),
            debt,
            breaks: self.breaks.iter().map(ProposedBreak::line).collect(),
            can_write: self.problem.is_none() && !self.edits.is_empty(),
            button: if n == 0 {
                "Write".to_owned()
            } else {
                format!("Write and Accept {n}")
            },
        }
    }

    /// What `flow.accept` takes for the breaks it would accept as debt.
    #[must_use]
    pub fn accepts(&self) -> Vec<Value> {
        self.breaks
            .iter()
            .map(|broken| {
                json!({
                    "fingerprint": broken.fingerprint,
                    "requirement": if broken.requirement.is_empty() {
                        self.name()
                    } else {
                        broken.requirement.clone()
                    },
                    "where": where_of(&broken.file, broken.at),
                })
            })
            .collect()
    }
}

/// Who accepts a break: git's `user.name`, or the login name.
#[must_use]
pub fn who(git_name: Option<&str>, login: Option<&str>) -> String {
    [git_name, login]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|name| !name.is_empty())
        .unwrap_or("someone")
        .to_owned()
}

/// What `flow.accept` takes: these breaks, why, and who.
#[must_use]
pub fn accept_args(workspace: u64, breaks: Vec<Value>, why: &str, by: &str) -> Value {
    json!({
        "workspace": workspace,
        "breaks": breaks,
        "why": why.trim(),
        "by": by.trim(),
    })
}

/// What is said once `flow.accept` has answered.
#[must_use]
pub fn accepted_said(answer: &Value) -> String {
    let written = answer.get("written").and_then(Value::as_u64).unwrap_or(0);
    let waits = answer.get("waits_for_seal").and_then(Value::as_bool) == Some(true);
    let mut said = match written {
        0 => "Accepted already: nothing was written".to_owned(),
        1 => "1 break accepted in .drift/accepted.toml".to_owned(),
        n => format!("{n} breaks accepted in .drift/accepted.toml"),
    };
    if waits && written > 0 {
        said.push_str(". It waits for a seal: Approve in the Flow Console, or drift gate seal");
    }
    said
}

/// What is said once `flow.unaccept` has answered.
#[must_use]
pub fn unaccepted_said(answer: &Value) -> &'static str {
    let removed = answer
        .get("removed")
        .and_then(Value::as_array)
        .is_some_and(|removed| !removed.is_empty());
    let waits = answer.get("waits_for_seal").and_then(Value::as_bool) == Some(true);
    match (removed, waits) {
        (false, _) => "It was not accepted: nothing was removed",
        (true, true) => "The break is no longer accepted. This waits for a seal",
        (true, false) => "The break is no longer accepted: the gate holds it again",
    }
}

// MARK: Make This the Sanctioned Way

/// The function the caret is on or in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    /// Its name with what it is written in: `Vault.seal`.
    pub name: String,
    /// Its own name: `seal`.
    pub last: String,
    /// The line its name is on, from 0.
    pub line: u64,
    pub column: u64,
}

impl Function {
    /// It as a requirement's `only_in` writes it, in `file`.
    #[must_use]
    pub fn place(&self, file: &str) -> String {
        format!("{file}::{}", self.name)
    }
}

/// The function `caret` is on or in, by the document's outline: the
/// outermost function or method that holds it, named with the classes it
/// is written in. A function written inside another is its function's, as
/// the census counts it.
#[must_use]
pub fn function_at(symbols: &[Symbol], caret: Spot) -> Option<Function> {
    let around = outline::around(caret, symbols);
    let is_function = |symbol: &Symbol| matches!(symbol.kind.as_str(), "function" | "method");
    let at = around
        .iter()
        .position(|index| is_function(&symbols[*index]))?;
    let symbol = &symbols[around[at]];
    let name = around[..=at]
        .iter()
        .map(|index| symbols[*index].name.as_str())
        .collect::<Vec<_>>()
        .join(".");
    Some(Function {
        name,
        last: symbol.name.clone(),
        line: symbol.line,
        column: symbol.column,
    })
}

/// A family the function calls itself: what it can be made the one way
/// to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sanction {
    /// The family's kind: `cipher`.
    pub kind: String,
    /// What the chooser calls it: "Encryption (cipher): calls Fernet".
    pub title: String,
    /// The way's place, for `flow.census_propose`.
    pub place: String,
}

/// The families the function at `line` of `file` calls itself, by the
/// census: the most called way first.
#[must_use]
pub fn sanctions(census: &Census, file: &str, function: &Function) -> Vec<Sanction> {
    let mut found: Vec<(u64, Sanction)> = Vec::new();
    for family in &census.families {
        for way in &family.ways {
            let here = way.file == file
                && (way.at.is_some_and(|at| at.line == function.line)
                    || way.function.as_deref() == Some(function.name.as_str()));
            if here {
                found.push((
                    way.callers,
                    Sanction {
                        kind: family.kind.clone(),
                        title: format!("{}: calls {}", family.heading(), way.callees()),
                        place: way.place.clone(),
                    },
                ));
            }
        }
    }
    found.sort_by_key(|found| std::cmp::Reverse(found.0));
    found.into_iter().map(|(_, sanction)| sanction).collect()
}

/// A mark's kind from a person's words: "Check the login" is
/// `check-the-login`.
#[must_use]
pub fn kind_word(words: &str) -> String {
    let mut kind = String::new();
    for character in words.trim().chars() {
        if character.is_alphanumeric() {
            kind.extend(character.to_lowercase());
        } else if !kind.ends_with('-') && !kind.is_empty() {
            kind.push('-');
        }
    }
    kind.trim_end_matches('-').to_owned()
}

/// What Make This the Sanctioned Way writes for words of the person's
/// own: a mark on the function, of a kind made from the words, and the
/// form to open, filled in as far as is known. No assertion is guessed.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnWords {
    /// The mark's kind.
    pub kind: String,
    /// The edit that writes the mark.
    pub edit: Value,
    /// The form to open: paths pass the mark, by value, its ends for the
    /// person to choose.
    pub draft: Draft,
}

/// The mark and the form for `function` of `file` as the one way to do
/// what `words` say. None when the words name nothing.
#[must_use]
pub fn own_words(file: &str, function: &Function, words: &str) -> Option<OwnWords> {
    let kind = kind_word(words);
    if kind.is_empty() {
        return None;
    }
    let words = words.trim();
    let name = format!("{} (the one way to {words})", function.last);
    let edit = json!({
        "op": "put",
        "as": "mark",
        "rule": {
            "name": name,
            "kind": kind,
            "symbols": [function.last, format!("*.{}", function.last)],
            "defined": {"file": file, "line": function.line},
        },
    });
    let draft = Draft {
        name: format!("One way to {words}"),
        through: kind.clone(),
        ..Draft::new()
    };
    Some(OwnWords { kind, edit, draft })
}

// MARK: Accepted breaks

/// One entry of `.drift/accepted.toml`, as the engine's reader gives it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct AcceptedEntry {
    pub fingerprint: String,
    #[serde(default)]
    pub requirement: Option<String>,
    #[serde(default)]
    pub by: Option<String>,
    #[serde(default)]
    pub at: Option<String>,
    #[serde(default)]
    pub why: Option<String>,
    #[serde(default, rename = "where")]
    pub place: Option<String>,
}

/// An accepted break, as its row lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct AcceptedRow {
    pub fingerprint: String,
    /// Where, and which assertion: "billing/export.py:6  ·  One way to
    /// encrypt".
    pub title: String,
    /// Who, when, and why: "Ada, 2026-12-09: there before the
    /// assertion".
    pub detail: String,
    /// Whether the last check still finds the break. None before any
    /// check.
    pub current: Option<bool>,
    /// Where choosing it goes, if that is known.
    pub jump: Option<(String, u64, u64)>,
}

/// The day of an RFC 3339 time, or the text as it is.
fn day(at: &str) -> &str {
    let bytes = at.as_bytes();
    if bytes.len() >= 10 && bytes[4] == b'-' && bytes[7] == b'-' && at.is_char_boundary(10) {
        &at[..10]
    } else {
        at
    }
}

/// `file:line` as an accepted entry's `where` writes it, apart.
fn parse_where(place: &str) -> Option<(String, u64, u64)> {
    let (file, line) = place.rsplit_once(':')?;
    let line: u64 = line.trim().parse().ok()?;
    (!file.is_empty()).then(|| (file.to_owned(), line.saturating_sub(1), 0))
}

/// The folder's accepted breaks as rows: those the last check still
/// finds first, then those it does not, said as no longer broken.
#[must_use]
pub fn accepted_rows(
    entries: &[AcceptedEntry],
    checked: Option<&arch::Progress>,
) -> Vec<AcceptedRow> {
    let mut rows: Vec<AcceptedRow> = entries
        .iter()
        .map(|entry| {
            let found = checked.and_then(|progress| {
                progress
                    .broken
                    .iter()
                    .find(|broken| broken.fingerprint().as_deref() == Some(&entry.fingerprint))
            });
            let current = checked.map(|_| found.is_some());
            let place = found
                .map(|broken| where_of(&broken.file, broken.at))
                .or_else(|| entry.place.clone());
            let requirement = entry
                .requirement
                .clone()
                .or_else(|| found.map(|broken| broken.requirement.clone()));
            let title = match (place.as_deref(), requirement.as_deref()) {
                (Some(place), Some(requirement)) => format!("{place}{DOT}{requirement}"),
                (Some(one), None) | (None, Some(one)) => one.to_owned(),
                (None, None) => format!("Break {}", entry.fingerprint),
            };
            let mut detail = match (entry.by.as_deref(), entry.at.as_deref()) {
                (Some(by), Some(at)) => format!("{by}, {}", day(at)),
                (Some(by), None) => by.to_owned(),
                (None, Some(at)) => day(at).to_owned(),
                (None, None) => "Nobody named".to_owned(),
            };
            match entry.why.as_deref().map(str::trim) {
                Some(why) if !why.is_empty() => detail.push_str(&format!(": {why}")),
                _ => detail.push_str(": no reason given"),
            }
            if current == Some(false) {
                detail.push_str(&format!("{DOT}no longer broken"));
            }
            AcceptedRow {
                fingerprint: entry.fingerprint.clone(),
                title,
                detail,
                current,
                jump: found
                    .map(|broken| (broken.file.clone(), broken.at.line, broken.at.column))
                    .or_else(|| entry.place.as_deref().and_then(parse_where)),
            }
        })
        .collect();
    rows.sort_by_key(|row| row.current == Some(false));
    rows
}

// MARK: The gate and the seal

/// One hook, as `drift gate status` finds it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Hook {
    pub name: String,
    /// `drift`, `stale`, `other`, `not_executable`, or `missing`.
    pub state: String,
    #[serde(default)]
    pub program: Option<String>,
    #[serde(default)]
    pub program_present: bool,
    #[serde(default)]
    pub if_missing: Option<String>,
    #[serde(default)]
    pub chained: bool,
}

/// A commit the gate's ledger does not speak for.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Unchecked {
    pub commit: String,
    #[serde(default)]
    pub subject: String,
    /// What checking it now came to, if it was checked: 1, it breaks an
    /// assertion; anything else, its assertions could not be read.
    #[serde(default)]
    pub checked: Option<i64>,
}

impl Unchecked {
    /// "3f0c2a9b81d4  skip the login", and what checking it came to.
    #[must_use]
    pub fn line(&self) -> String {
        let short: String = self.commit.chars().take(12).collect();
        let came = match self.checked {
            None => "",
            Some(1) => "  (checked now: it breaks an assertion, or its assertions are not sealed)",
            Some(_) => "  (checked now: its assertions could not be read)",
        };
        format!("{short}  {}{came}", self.subject)
    }
}

/// Where git looks for hooks, when it has been told.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct HooksPath {
    #[serde(default)]
    pub set: Option<String>,
    #[serde(default)]
    pub away: bool,
}

/// What `drift gate status --json` says.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct GateStatus {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub in_place: bool,
    /// When and by which drift it was installed; None, it is not.
    #[serde(default)]
    pub installed: Option<Value>,
    #[serde(default)]
    pub hooks_dir: String,
    #[serde(default)]
    pub hooks_path: HooksPath,
    #[serde(default)]
    pub hooks: Vec<Hook>,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub unchecked: Vec<Unchecked>,
    #[serde(default)]
    pub checked_now: Vec<String>,
    #[serde(default)]
    pub ledger: u64,
}

/// How the gate stands in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gate {
    /// Not asked yet.
    Unknown,
    /// The folder is in no checkout of a git repository.
    NoRepository,
    /// As `drift gate status` says.
    Status(Box<GateStatus>),
    /// It could not be asked: why.
    Failed(String),
}

/// The gate's half of the strip over Assertions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GateStrip {
    pub title: String,
    pub lines: Vec<String>,
    /// Whether all is in place and nothing went round it.
    pub ok: bool,
    /// What the button that installs says, if there is one: "Install",
    /// or "Put It Back in Place".
    pub install: Option<&'static str>,
    pub uninstall: bool,
    /// The commits that went round it, a line each.
    pub unchecked: Vec<String>,
    /// Whether "Check Them Now" is offered.
    pub check: bool,
}

/// The three hooks, by name.
pub const HOOKS: &str = "pre-commit, reference-transaction and pre-push";

impl Gate {
    /// It as the strip says it.
    #[must_use]
    pub fn strip(&self) -> GateStrip {
        let plain = |title: &str, lines: Vec<String>| GateStrip {
            title: title.to_owned(),
            lines,
            ok: false,
            install: None,
            uninstall: false,
            unchecked: Vec::new(),
            check: false,
        };
        let status = match self {
            Gate::Unknown => return plain("Reading how the gate stands", Vec::new()),
            Gate::NoRepository => {
                return plain(
                    "This folder is not in a git repository",
                    vec![
                        "The gate holds commits, so it needs one. Assertions are still checked as you type."
                            .to_owned(),
                    ],
                );
            }
            Gate::Failed(why) => {
                return plain("How the gate stands could not be read", vec![why.clone()]);
            }
            Gate::Status(status) => status,
        };
        if status.installed.is_none() {
            return GateStrip {
                install: Some("Install"),
                ..plain(
                    "The gate is not installed",
                    vec![format!(
                        "Nothing holds a commit here. Install sets three git hooks ({HOOKS}) that refuse a commit that newly breaks an assertion, whatever makes it."
                    )],
                )
            };
        }
        let unchecked: Vec<String> = status.unchecked.iter().map(Unchecked::line).collect();
        let on = status
            .branch
            .clone()
            .unwrap_or_else(|| "what is checked out".to_owned());
        if !status.in_place {
            let mut lines = Vec::new();
            for hook in &status.hooks {
                let wrong = match hook.state.as_str() {
                    "drift" if hook.program_present => continue,
                    "drift" => format!(
                        "its program {} is gone",
                        hook.program.as_deref().unwrap_or("drift-check")
                    ),
                    "stale" => "drift's, but not as this drift writes it".to_owned(),
                    "other" => "there, and not drift's".to_owned(),
                    "not_executable" => "drift's, but git cannot run it".to_owned(),
                    _ => "missing".to_owned(),
                };
                lines.push(format!("{}: {wrong}", hook.name));
            }
            if status.hooks_path.away {
                lines.push(format!(
                    "core.hooksPath points git at {}, not where the gate was installed: git does not run its hooks.",
                    status.hooks_dir
                ));
            }
            lines.push("Commits are not held until it is put back.".to_owned());
            return GateStrip {
                title: "The gate is NOT in place".to_owned(),
                lines,
                ok: false,
                install: Some("Put It Back in Place"),
                uninstall: true,
                check: false,
                unchecked,
            };
        }
        let hooks = format!("{HOOKS} are drift's, and their program is there.");
        if unchecked.is_empty() {
            return GateStrip {
                title: "The gate is installed".to_owned(),
                lines: vec![
                    hooks,
                    format!("Every commit of {on} made since was checked."),
                ],
                ok: true,
                install: None,
                uninstall: true,
                unchecked,
                check: false,
            };
        }
        GateStrip {
            title: format!(
                "The gate is installed, and {} went round it",
                count(unchecked.len() as u64, "commit", "commits")
            ),
            lines: vec![
                hooks,
                format!(
                    "Never checked on {on}: made round the gate, or brought in from elsewhere."
                ),
            ],
            ok: false,
            install: None,
            uninstall: true,
            check: status
                .unchecked
                .iter()
                .any(|commit| commit.checked.is_none()),
            unchecked,
        }
    }
}

/// One thing that changed since the last seal.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Change {
    pub file: String,
    /// `weaker`, `stronger`, or `other`.
    pub effect: String,
    pub said: String,
}

/// Who made a seal, and when.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Signed {
    #[serde(default)]
    pub signer: String,
    #[serde(default)]
    pub at: String,
}

/// What `drift gate seal --status --json` says.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct SealStatus {
    /// `sealed`, `stale`, `unsealed`, `not_owner`, or `none`.
    pub state: String,
    #[serde(default)]
    pub signer: Option<String>,
    #[serde(default)]
    pub at: Option<String>,
    #[serde(default)]
    pub serial: Option<u64>,
    #[serde(default)]
    pub why: Option<String>,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub changes: Vec<Change>,
    #[serde(default)]
    pub since: Option<Signed>,
    #[serde(default)]
    pub first_use: bool,
    #[serde(default)]
    pub pinned: bool,
}

/// How the seal stands in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seal {
    /// Not asked yet.
    Unknown,
    /// As `drift gate seal --status` says.
    Status(SealStatus),
    /// It could not be asked: why.
    Failed(String),
}

/// One line of the seal's half of the strip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealLine {
    pub text: String,
    /// Whether it is a change that makes the gate hold less.
    pub weaker: bool,
}

/// The seal's half of the strip over Assertions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealStrip {
    pub title: String,
    pub lines: Vec<SealLine>,
    /// Whether the assertions are sealed as they are, or not sealed at
    /// all: nothing waits.
    pub ok: bool,
    /// Whether Approve is offered: a change waits for a seal.
    pub approve: bool,
    /// Whether Start Sealing is offered: the folder does not seal yet.
    pub start: bool,
}

/// The command that seals, for where a window cannot.
pub const SEAL_COMMAND: &str = "drift gate seal";

impl Seal {
    /// Whether a change waits for a seal.
    #[must_use]
    pub fn waits(&self) -> bool {
        matches!(self, Seal::Status(status)
            if matches!(status.state.as_str(), "stale" | "unsealed" | "not_owner"))
    }

    /// It as the strip says it.
    #[must_use]
    pub fn strip(&self) -> SealStrip {
        let line = |text: String| SealLine {
            text,
            weaker: false,
        };
        let status = match self {
            Seal::Unknown => {
                return SealStrip {
                    title: "Reading how the seal stands".to_owned(),
                    lines: Vec::new(),
                    ok: true,
                    approve: false,
                    start: false,
                };
            }
            Seal::Failed(why) => {
                return SealStrip {
                    title: "How the seal stands could not be read".to_owned(),
                    lines: vec![line(why.clone())],
                    ok: false,
                    approve: false,
                    start: false,
                };
            }
            Seal::Status(status) => status,
        };
        let who = |signer: Option<&str>, at: Option<&str>| {
            format!(
                "{} at {}",
                signer.unwrap_or("an owner"),
                at.unwrap_or("no time said")
            )
        };
        match status.state.as_str() {
            "none" => SealStrip {
                title: "Not sealed".to_owned(),
                lines: vec![line(
                    "Whoever can change .drift/flow.toml or .drift/accepted.toml can open the gate. Start sealing, and a change to them counts only once you have signed it with your SSH key."
                        .to_owned(),
                )],
                ok: true,
                approve: false,
                start: true,
            },
            "sealed" => {
                let mut lines = Vec::new();
                if status.first_use {
                    lines.push(line(
                        "The owners were first set here: no commit before lists any, so this folder's own .drift/owners is trusted."
                            .to_owned(),
                    ));
                }
                if status.pinned {
                    lines.push(line("The owners that count are the pinned ones.".to_owned()));
                }
                SealStrip {
                    title: format!(
                        "Sealed by {}",
                        who(status.signer.as_deref(), status.at.as_deref())
                    ),
                    lines,
                    ok: true,
                    approve: false,
                    start: false,
                }
            }
            state => {
                let title = match state {
                    "stale" => "CHANGED SINCE SEAL",
                    "unsealed" => "NOT SEALED YET",
                    _ => "SEALED BY NO OWNER",
                };
                let mut lines = Vec::new();
                if let Some(why) = status.why.as_deref().filter(|why| !why.is_empty()) {
                    let mut why = why.to_owned();
                    if let Some(first) = why.get(..1) {
                        why = format!("{}{}", first.to_uppercase(), &why[1..]);
                    }
                    lines.push(line(format!("{why}.")));
                }
                lines.push(line(match &status.since {
                    Some(since) => format!(
                        "What changed since the last seal by an owner ({}, {}):",
                        since.signer, since.at
                    ),
                    None => {
                        "No seal by an owner is in the history before this, so all of it is new:"
                            .to_owned()
                    }
                }));
                // What makes the gate hold less is read first.
                let mut changes: Vec<&Change> = status.changes.iter().collect();
                changes.sort_by_key(|change| change.effect != "weaker");
                if changes.is_empty() {
                    lines.push(line(
                        "Nothing in the three files: only the seal itself.".to_owned(),
                    ));
                }
                for change in &changes {
                    let weaker = change.effect == "weaker";
                    lines.push(SealLine {
                        text: format!(
                            "{}: {}{}",
                            change.file,
                            change.said,
                            match change.effect.as_str() {
                                "weaker" => " (weaker)",
                                "stronger" => " (stronger)",
                                _ => "",
                            }
                        ),
                        weaker,
                    });
                }
                let weaker = changes
                    .iter()
                    .filter(|change| change.effect == "weaker")
                    .count() as u64;
                if weaker > 0 {
                    lines.push(line(format!(
                        "{} the gate hold less.",
                        if weaker == 1 {
                            "1 of these makes".to_owned()
                        } else {
                            format!("{weaker} of these make")
                        }
                    )));
                }
                lines.push(line(
                    "This waits for a seal: until an owner approves it, the gate refuses every commit."
                        .to_owned(),
                ));
                SealStrip {
                    title: title.to_owned(),
                    lines,
                    ok: false,
                    approve: true,
                    start: false,
                }
            }
        }
    }
}

/// What is said when sealing from the window failed: the failure as it
/// is, and the command to run where a key can ask for its passphrase.
#[must_use]
pub fn seal_failed(why: &str, starting: bool) -> String {
    format!(
        "{}\n\nA window cannot answer a key that asks at a terminal. Run this in a terminal, in the folder:\n\n    {SEAL_COMMAND}{}",
        why.trim(),
        if starting { " --init" } else { "" }
    )
}

/// Where the `drift-check` the gate's hooks run is, the first there is
/// of: beside the app's own program; on the search path; and in a
/// checkout of drift the app was built in (`engine/target/release`,
/// then `debug`).
#[must_use]
pub fn gate_program(
    executable: Option<&std::path::Path>,
    search_path: Option<&str>,
    is_file: impl Fn(&std::path::Path) -> bool,
) -> Option<std::path::PathBuf> {
    const NAME: &str = "drift-check";
    let mut tried: Vec<std::path::PathBuf> = Vec::new();
    if let Some(folder) = executable.and_then(std::path::Path::parent) {
        tried.push(folder.join(NAME));
    }
    for folder in search_path.unwrap_or_default().split(':') {
        if !folder.is_empty() {
            tried.push(std::path::Path::new(folder).join(NAME));
        }
    }
    if let Some(executable) = executable {
        for above in executable.ancestors().skip(1) {
            if is_file(&above.join("engine").join("Cargo.toml")) {
                tried.push(above.join("engine/target/release").join(NAME));
                tried.push(above.join("engine/target/debug").join(NAME));
                break;
            }
        }
    }
    tried.into_iter().find(|path| is_file(path))
}

/// The `drift-check` the Flow Console's Install writes into the gate's
/// hooks, or why it installs none: inside a Flatpak (`sandboxed`) the
/// one found is a path only the sandbox has, which the git outside
/// could not run, so there it is refused as `drift gate install` is
/// (`gate_cli::SANDBOXED`); and with none found there is nothing to
/// name.
///
/// # Errors
///
/// What to say in place of installing.
pub fn gate_install_program(
    found: Option<std::path::PathBuf>,
    sandboxed: bool,
) -> Result<std::path::PathBuf, &'static str> {
    if sandboxed {
        return Err(crate::gate_cli::SANDBOXED);
    }
    found.ok_or(NO_GATE_PROGRAM)
}

/// What is said when there is no `drift-check` to install the gate with.
pub const NO_GATE_PROGRAM: &str = "drift-check, the program the gate's hooks run, was not found beside drift or on the search path. Install it (it comes with drift's releases), or build it in a checkout: cd engine && cargo build --release -p drift-gate";

#[cfg(test)]
mod tests;
````

## Appendix B: linux/crates/drift-shell/src/assertions/tests.rs

````rust
//! The Assertions models, held to the engine's and the gate's answers
//! as they are written (docs/commands.md, docs/gate.md).

use super::*;
use crate::flow_console::Config;
use serde_json::json;

fn requirement(value: Value) -> Requirement {
    serde_json::from_value(value).unwrap()
}

fn config() -> Config {
    serde_json::from_value(json!({
        "path": "/f/.drift/flow.toml",
        "exists": true,
        "version": "aa",
        "look": {"depth": 8, "returns": 1, "each": 3, "limit": 500},
        "usual": {"depth": 8, "returns": 1, "each": 3, "limit": 500},
        "most": {"depth": 32, "returns": 32, "each": 20, "limit": 5000},
        "rules": [
            {"as": "source", "name": "Flask request data", "kind": "request", "from": "pack", "on": true},
            {"as": "sink", "name": "SQL execution", "kind": "sql", "from": "pack", "on": true},
            {"as": "sink", "name": "Database writes", "kind": "datastore", "from": "folder", "on": true},
            {"as": "mark", "name": "Python cipher (cryptography, PyCryptodome, PyNaCl)", "kind": "cipher",
             "language": "python", "from": "pack", "on": true},
            {"as": "mark", "name": "Login check", "kind": "auth", "from": "folder", "on": true},
            {"as": "mark", "name": "seal (the one way to encrypt)", "kind": "sanctioned", "from": "folder", "on": true},
        ],
        "requirements": [
            {"name": "Logins are checked", "from": "request", "to": "sql", "through": "auth",
             "message": null, "by": "call", "calls": null, "only_in": [], "unknown": []},
            {"name": "One way to encrypt", "from": "", "to": "", "through": null,
             "message": "use app.security.crypto.seal", "calls": "cipher",
             "only_in": ["app/security/crypto.py::seal"], "by": "call", "unknown": []},
        ],
    }))
    .unwrap()
}

fn place(line: u64, column: u64) -> Value {
    json!({"line": line, "column": column, "end_line": line, "end_column": column + 6})
}

fn end(file: &str, line: u64) -> Value {
    json!({"rule": "", "kind": "", "file": file, "function": null, "at": place(line, 4), "text": ""})
}

fn broken(requirement: &str, file: &str, line: u64, fingerprint: &str, more: Value) -> Value {
    let callee = more["callee"].as_str().unwrap_or("Fernet");
    let mut broken = json!({
        "requirement": requirement,
        "through": null,
        "by": "call",
        "uncertain": false,
        "said": format!("{requirement}: {callee} is called here, outside app/security/crypto.py::seal"),
        "file": file,
        "at": place(line, 11),
        "fingerprint": fingerprint,
        "path": {"source": end(file, line), "hops": [], "sink": end(file, line), "confidence": 1.0,
                 "fingerprint": fingerprint},
    });
    for (key, value) in more.as_object().unwrap() {
        broken[key] = value.clone();
    }
    broken
}

/// A check of a folder with an Only Here broken three ways (one accepted)
/// and an every-write drift is not sure of, as `arch.poll` says them.
fn checked() -> arch::Progress {
    serde_json::from_value(json!({
        "done": true,
        "requirements": [
            {"name": "One way to encrypt", "from": "", "to": "", "through": null, "calls": "cipher",
             "only_in": ["app/security/crypto.py::seal"], "broken": 2, "accepted": 1},
            {"name": "Every write is encrypted", "from": "", "to": "datastore", "through": "encrypt",
             "calls": null, "only_in": [], "broken": 0, "by": "value", "uncertain": 1},
            {"name": "Logins are checked", "from": "request", "to": "sql", "through": "auth",
             "calls": null, "only_in": [], "broken": 0},
        ],
        "broken": [
            broken("One way to encrypt", "legacy/sync.py", 5, "fd1c", json!({"accepted": true,
                "calls": "cipher", "callee": "AES.new", "only_in": ["app/security/crypto.py::seal"]})),
            broken("One way to encrypt", "billing/export.py", 5, "1fa5", json!({
                "calls": "cipher", "callee": "Fernet", "only_in": ["app/security/crypto.py::seal"]})),
            broken("One way to encrypt", "utils/fields.py", 5, "0ef2", json!({
                "calls": "cipher", "callee": "AES.new", "only_in": ["app/security/crypto.py::seal"]})),
            broken("Every write is encrypted", "app/models.py", 9, "77aa", json!({
                "uncertain": true, "by": "value", "through": "encrypt",
                "said": "Every write is encrypted: drift cannot tell whether what is handed here passed encrypt"})),
        ],
    }))
    .unwrap()
}

#[test]
fn every_kind_reads_as_a_sentence() {
    let through =
        requirement(json!({"name": "a", "from": "request", "to": "sql", "through": "auth"}));
    assert_eq!(through.kind(), Kind::Through);
    assert_eq!(through.sentence(), "Paths from request to sql pass auth");
    let by_value = requirement(
        json!({"name": "a", "from": "request", "to": "sql", "through": "auth", "by": "value"}),
    );
    assert_eq!(
        by_value.sentence(),
        "Paths from request to sql pass auth, by value: what reaches sql came out of it"
    );
    let every = requirement(
        json!({"name": "a", "from": "", "to": "datastore", "through": "encrypt", "by": "value"}),
    );
    assert_eq!(every.kind(), Kind::EveryWrite);
    assert_eq!(
        every.sentence(),
        "Every call of datastore is handed what encrypt made"
    );
    let every_by_call =
        requirement(json!({"name": "a", "to": "datastore", "through": "encrypt", "by": "call"}));
    assert_eq!(
        every_by_call.sentence(),
        "Every call of datastore is handed what passed encrypt"
    );
    let written_out = requirement(json!({"name": "a", "from": "", "to": "datastore"}));
    assert_eq!(
        written_out.sentence(),
        "Every call of datastore is handed only what is written out"
    );
    let none = requirement(json!({"name": "a", "from": "request", "to": "eval", "through": null}));
    assert_eq!(none.kind(), Kind::NoPath);
    assert_eq!(none.sentence(), "No path from request to eval");
    let only = requirement(json!({"name": "a", "from": "", "to": "", "calls": "cipher",
        "only_in": ["app/security/crypto.py::seal"]}));
    assert_eq!(only.kind(), Kind::OnlyHere);
    assert_eq!(
        only.sentence(),
        "Calls of cipher are made only in app/security/crypto.py::seal"
    );
    // Several places, and what names anything.
    assert_eq!(
        sentence(
            "",
            "",
            None,
            false,
            Some("*"),
            &["a.py".into(), "b/**".into()]
        ),
        "Calls of any mark are made only in a.py, b/**"
    );
    assert_eq!(
        sentence("*", "*", Some("*"), false, None, &[]),
        "Paths from any source to any sink pass any mark"
    );
    // An empty end is never written as a hole in the sentence.
    assert_eq!(
        sentence("request", "", None, false, None, &[]),
        "No path from request to nothing named"
    );
    assert_eq!(
        sentence("", "", None, false, Some("cipher"), &[]),
        "Calls of cipher are made only in no place named"
    );
    assert_eq!(
        Kind::ALL.map(Kind::title),
        [
            "Paths pass a mark",
            "Every write goes through",
            "Only here",
            "No path"
        ]
    );
}

#[test]
fn a_row_counts_broken_not_sure_and_accepted() {
    let config = config();
    let checked = checked();
    let only = &config.requirements[1];
    assert_eq!(standing(only, None).said(), "Not checked yet");
    let stands = standing(only, Some(&checked));
    assert_eq!((stands.broken, stands.unsure, stands.accepted), (2, 0, 1));
    assert_eq!(stands.said(), "2 broken  \u{b7}  1 accepted");
    assert!(!stands.holds());
    let every = requirement(json!({"name": "Every write is encrypted", "to": "datastore"}));
    let stands = standing(&every, Some(&checked));
    assert_eq!(stands.said(), "Holds  \u{b7}  1 not sure");
    assert!(stands.holds());
    assert_eq!(
        standing(&config.requirements[0], Some(&checked)).said(),
        "Holds"
    );
    let mut never = config.requirements[0].clone();
    never.unknown = vec!["no mark is called auth".to_owned()];
    assert_eq!(
        standing(&never, Some(&checked)).said(),
        "It can never be broken: no mark is called auth"
    );
    // The side counts what drift is sure of and nobody accepted.
    assert_eq!(side_count(&config, None), "2");
    assert_eq!(side_count(&config, Some(&checked)), "2 \u{b7} 2 broken");
}

#[test]
fn breaks_are_listed_broken_first_and_only_those_can_be_accepted() {
    let checked = checked();
    let rows = break_rows(Some(&checked), "One way to encrypt");
    assert_eq!(
        rows.iter().map(|row| row.state).collect::<Vec<_>>(),
        [BreakState::Broken, BreakState::Broken, BreakState::Accepted]
    );
    assert_eq!(
        rows[0].title,
        "Fernet is called here, outside app/security/crypto.py::seal"
    );
    assert_eq!(rows[0].detail, "billing/export.py:6");
    assert_eq!(
        (rows[0].file.as_str(), rows[0].at.line),
        ("billing/export.py", 5)
    );
    assert_eq!(
        rows[0].accept,
        Some(
            json!({"fingerprint": "1fa5", "requirement": "One way to encrypt",
                    "where": "billing/export.py:6"})
        )
    );
    assert_eq!(rows[2].detail, "legacy/sync.py:6  \u{b7}  accepted");
    assert_eq!(rows[2].accept, None);
    // Where the assertion has a message of its own, what is called is
    // still said.
    let mut worded = checked.clone();
    worded.broken[1].said = "One way to encrypt: use app.security.crypto.seal".to_owned();
    let rows = break_rows(Some(&worded), "One way to encrypt");
    assert_eq!(rows[0].title, "use app.security.crypto.seal");
    assert_eq!(rows[0].detail, "billing/export.py:6  \u{b7}  calls Fernet");
    let unsure = break_rows(Some(&checked), "Every write is encrypted");
    assert_eq!(unsure[0].state, BreakState::NotSure);
    assert_eq!(
        unsure[0].title,
        "drift cannot tell whether what is handed here passed encrypt"
    );
    assert_eq!(
        unsure[0].detail,
        "app/models.py:10  \u{b7}  not sure: it does not block"
    );
    assert_eq!(unsure[0].accept, None);
    assert!(break_rows(None, "One way to encrypt").is_empty());
}

#[test]
fn what_is_accepted_or_not_sure_is_not_news_and_does_not_count() {
    let checked = checked();
    // Two of the four are breaks the gate would block on.
    assert_eq!(arch::newly_broken(&checked, None).len(), 2);
    assert_eq!(
        arch::news(&checked, None).as_deref(),
        Some("Breaks One way to encrypt: billing/export.py:6 (and 1 more)")
    );
    assert_eq!(
        arch::standing(&checked),
        "1 of 3 rules are broken, in 2 places."
    );
    assert_eq!(
        arch::standing_of(&checked.requirements[0]),
        "2 calls break it"
    );
    assert_eq!(
        arch::summary(&checked).as_deref(),
        Some("1 architecture rule broken: One way to encrypt")
    );
    // The list leaves out what is accepted, and says what it is not sure of.
    let rows = arch::rows(&checked);
    assert_eq!(rows.len(), 3);
    assert_eq!(
        rows[0].detail,
        "billing/export.py:6   Fernet is called here, outside app/security/crypto.py::seal"
    );
    assert!(rows[2].detail.ends_with("(not sure)"), "{}", rows[2].detail);
    // Each kind is said in the Flow panel's list of rules.
    assert_eq!(
        checked.requirements[0].said(),
        "Calls of cipher are made only in app/security/crypto.py::seal"
    );
    assert_eq!(
        checked.requirements[1].said(),
        "Every call of datastore is handed what encrypt made"
    );
    // With only accepted and unsure ones left, the last break has gone.
    let mut after = checked.clone();
    after.broken.retain(|broken| !broken.blocks());
    assert_eq!(
        arch::news(&after, Some(&checked)).as_deref(),
        Some("No architecture rule is broken now")
    );
}

#[test]
fn the_form_offers_the_catalog_with_families_under_plain_titles() {
    let config = config();
    let titles = |what: &str, current: &str| -> Vec<String> {
        choices(&config, what, current)
            .into_iter()
            .map(|choice| choice.title)
            .collect()
    };
    assert_eq!(
        titles("source", "*"),
        ["Any source", "request", "Flask request data"]
    );
    assert_eq!(
        titles("mark", ""),
        [
            "Any mark",
            "auth",
            "Encryption (cipher)",
            "sanctioned",
            "Login check",
            "Python cipher (cryptography, PyCryptodome, PyNaCl)",
            "seal (the one way to encrypt)",
        ]
    );
    // The sanctioned way is not what an Only Here is about.
    let calls = choices(&config, "calls", "token");
    assert!(calls.iter().all(|choice| choice.value != "sanctioned"));
    assert_eq!(calls[2].value, "cipher");
    assert_eq!(calls.last().unwrap().title, "token (not known)");
    assert_eq!(family_title("password-hash"), Some("Password hashing"));
    assert_eq!(family_title("hash"), Some("Hashing"));
    assert_eq!(family_title("session"), None);
    assert_eq!(family_title("auth"), None);
}

#[test]
fn a_new_assertion_is_by_value_and_each_kind_writes_only_what_it_says() {
    let config = config();
    let mut draft = Draft::new();
    assert!(draft.by_value);
    assert_eq!(draft.kind, Kind::Through);
    assert_eq!(
        draft.problems(&config, None),
        ["Give it a name", "Choose the mark the paths are to pass"]
    );
    draft.name = " Logins first ".to_owned();
    draft.from = "request".to_owned();
    draft.to = "sql".to_owned();
    draft.through = "auth".to_owned();
    draft.message = " call require_login ".to_owned();
    assert!(draft.problems(&config, None).is_empty());
    assert_eq!(
        draft.sentence(),
        "Paths from request to sql pass auth, by value: what reaches sql came out of it"
    );
    assert_eq!(
        draft.edit(None),
        json!({"op": "require", "requirement": {"name": "Logins first", "from": "request",
            "to": "sql", "through": "auth", "by": "value", "message": "call require_login"}})
    );
    // Every write: no from at all, as the engine reads one.
    draft.set_kind(Kind::EveryWrite);
    draft.to = "datastore".to_owned();
    draft.through = "sanctioned".to_owned();
    assert!(draft.problems(&config, None).is_empty());
    assert_eq!(
        draft.edit(Some("Old")),
        json!({"op": "require", "was": "Old", "requirement": {"name": "Logins first",
            "to": "datastore", "through": "sanctioned", "by": "value",
            "message": "call require_login"}})
    );
    // With no mark it is only what is written out, which is not by value.
    draft.through.clear();
    assert_eq!(draft.edit(None)["requirement"]["by"], json!("call"));
    assert!(draft.edit(None)["requirement"].get("through").is_none());
    // No path: by call, so that a by = "value" the file had goes.
    draft.set_kind(Kind::NoPath);
    assert_eq!(draft.from, "request");
    draft.message.clear();
    assert_eq!(
        draft.edit(None),
        json!({"op": "require", "requirement": {"name": "Logins first", "from": "request",
            "to": "datastore", "by": "call"}})
    );
    // Only here: calls and only_in alone.
    draft.set_kind(Kind::OnlyHere);
    assert_eq!(
        draft.problems(&config, None),
        [
            "Choose what the calls are of",
            "Add at least one place the calls may be made"
        ]
    );
    draft.calls = "cipher".to_owned();
    assert!(draft.add_place(" app/security/crypto.py "));
    assert!(!draft.add_place("app/security/crypto.py"));
    assert!(draft.add_place("legacy/sync.py::Vault.seal"));
    assert!(draft.problems(&config, None).is_empty());
    assert_eq!(
        draft.edit(None),
        json!({"op": "require", "requirement": {"name": "Logins first", "calls": "cipher",
            "only_in": ["app/security/crypto.py", "legacy/sync.py::Vault.seal"]}})
    );
    draft.only_in.push("crypto.py::".to_owned());
    assert_eq!(
        draft.problems(&config, None),
        ["\"crypto.py::\" names no place: a file, a glob of files, or file::function"]
    );
}

#[test]
fn the_form_refuses_what_the_engine_would() {
    let config = config();
    // Two of one name, unless it is the one being changed.
    let mut draft = Draft::of(&config.requirements[0]);
    assert!(!draft.by_value);
    assert!(
        draft
            .problems(&config, Some("Logins are checked"))
            .is_empty()
    );
    assert_eq!(
        draft.problems(&config, None),
        ["Another assertion is called \"Logins are checked\""]
    );
    draft.name = "One way to encrypt".to_owned();
    assert_eq!(
        draft.problems(&config, Some("Logins are checked")),
        ["Another assertion is called \"One way to encrypt\""]
    );
    // An Only Here opens as one, and a missing from is every write.
    let only = Draft::of(&config.requirements[1]);
    assert_eq!(only.kind, Kind::OnlyHere);
    assert_eq!(only.calls, "cipher");
    assert_eq!(only.only_in, ["app/security/crypto.py::seal"]);
    assert!(
        only.problems(&config, Some("One way to encrypt"))
            .is_empty()
    );
    assert_eq!(
        only.edit(Some("One way to encrypt")),
        config.requirements[1].edit(None)
    );
    let every = Draft::of(&requirement(
        json!({"name": "Encrypted", "from": "", "to": "datastore", "through": "encrypt", "by": "value"}),
    ));
    assert_eq!(every.kind, Kind::EveryWrite);
    assert!(every.by_value);
    assert!(every.problems(&config, None).is_empty());
    let mut empty = every.clone();
    empty.to = " ".to_owned();
    assert_eq!(empty.problems(&config, None), ["Choose what is written to"]);
    // Places, as the engine reads them.
    for right in [
        "a.py",
        "app/**",
        "a.py::f",
        "a.py::Vault.seal",
        "a.rs::Vault::seal",
    ] {
        assert!(place_is_right(right), "{right}");
    }
    for wrong in ["", " ", "::f", "a.py::", "a.py::Vault..seal"] {
        assert!(!place_is_right(wrong), "{wrong}");
    }
}

/// The census of the fixture `engine/crates/drift-flow/tests/apps/census/python`,
/// as `flow.census_poll` says it (cut to what is read here).
fn census() -> Census {
    serde_json::from_value(json!({
        "done": true, "cancelled": false, "files": 13, "read": 13, "tests_left_out": 1,
        "problems": [],
        "families": [
            {"kind": "cipher", "title": "Encryption", "calls": 4, "uses": 10,
             "ways": [
                {"kind": "wrapper", "function": "seal", "file": "app/security/crypto.py",
                 "place": "app/security/crypto.py::seal", "at": place(8, 4), "calls": 1,
                 "direct": [{"callee": "Fernet", "rule": "Python cipher", "at": place(9, 11),
                             "text": "return Fernet(KEY).encrypt(data)"}],
                 "callers": 6, "unsure": 1,
                 "caller_sites": [
                    {"file": "app/accounts.py", "function": "register", "at": place(6, 26), "unsure": false},
                    {"file": "tools/cli.py", "function": null, "at": place(3, 0), "unsure": true}]},
                {"kind": "wrapper", "function": "encrypt_field", "file": "utils/fields.py",
                 "place": "utils/fields.py::encrypt_field", "at": place(4, 4), "calls": 2,
                 "direct": [{"callee": "AES.new", "rule": "Python cipher", "at": place(5, 13), "text": ""},
                            {"callee": "AES.new", "rule": "Python cipher", "at": place(7, 13), "text": ""}],
                 "callers": 1, "unsure": 0, "caller_sites": []},
                {"kind": "direct", "function": "export_rows", "file": "billing/export.py",
                 "place": "billing/export.py::export_rows", "at": place(4, 4), "calls": 1,
                 "direct": [{"callee": "Fernet", "rule": "Python cipher", "at": place(5, 11), "text": ""}],
                 "callers": 0, "unsure": 0, "caller_sites": []},
                {"kind": "direct", "function": null, "file": "legacy/sync.py", "place": "legacy/sync.py",
                 "at": null, "calls": 1,
                 "direct": [{"callee": "AES.new", "rule": "Python cipher", "at": place(5, 9), "text": ""}],
                 "callers": 0, "unsure": 0, "caller_sites": []}],
             "libraries": ["Python cipher"],
             "callees": [{"callee": "AES.new", "calls": 2}, {"callee": "Fernet", "calls": 2}]},
            {"kind": "vault", "title": "vault", "calls": 1, "uses": 1,
             "ways": [{"kind": "direct", "function": "seal", "file": "app/security/crypto.py",
                       "place": "app/security/crypto.py::seal", "at": place(8, 4), "calls": 1,
                       "direct": [{"callee": "vault.put", "rule": "Vault", "at": place(10, 4), "text": ""}],
                       "callers": 0, "unsure": 0, "caller_sites": []}],
             "libraries": ["Vault"], "callees": [{"callee": "vault.put", "calls": 1}]},
        ],
    }))
    .unwrap()
}

#[test]
fn the_census_lists_each_family_and_each_way() {
    let census = census();
    assert_eq!(
        census.said(),
        "2 families found in 13 files. 1 is done more than one way. 1 test file left out."
    );
    let cipher = &census.families[0];
    assert_eq!(cipher.heading(), "Encryption (cipher)");
    assert_eq!(cipher.counts(), "4 ways, 10 uses");
    assert_eq!(cipher.called(), "AES.new 2, Fernet 2");
    assert_eq!(census.families[1].heading(), "vault");
    assert_eq!(census.families[1].counts(), "1 way, 1 use");
    let ways = &cipher.ways;
    assert_eq!(ways[0].title(), "app/security/crypto.py::seal");
    assert_eq!(
        ways[0].detail(),
        "6 callers (1 not sure)  \u{b7}  calls Fernet"
    );
    assert_eq!(ways[1].detail(), "1 caller  \u{b7}  calls AES.new x2");
    assert_eq!(
        ways[2].detail(),
        "direct: nothing calls it  \u{b7}  calls Fernet"
    );
    assert_eq!(ways[3].title(), "legacy/sync.py (top level)");
    assert_eq!(
        ways[3].detail(),
        "direct: at the top of the file  \u{b7}  calls AES.new"
    );
    // Choosing a way goes to its name, or to its first call.
    assert_eq!(
        ways[0].jump().map(|(file, at)| (file, at.line)),
        Some(("app/security/crypto.py".into(), 8))
    );
    assert_eq!(
        ways[3].jump().map(|(file, at)| (file, at.line)),
        Some(("legacy/sync.py".into(), 5))
    );
    assert_eq!(
        ways[0].caller_sites[0].said(),
        "app/accounts.py:7  in register"
    );
    assert_eq!(
        ways[0].caller_sites[1].said(),
        "tools/cli.py:4  at the top of the file  (not sure)"
    );
    // Not done yet, and nothing found.
    let reading = Census {
        files: 40,
        read: 12,
        ..Census::default()
    };
    assert_eq!(reading.said(), "Reading: 12 of 40 files");
    let none = Census {
        done: true,
        ..Census::default()
    };
    assert!(none.said().starts_with("No family the packs know"));
}

fn proposal() -> Proposal {
    serde_json::from_value(json!({
        "kind": "cipher",
        "requirement": {"name": "One way to encrypt", "from": "", "to": "", "through": null,
            "message": "use app.security.crypto.seal", "calls": "cipher",
            "only_in": ["app/security/crypto.py::seal"], "by": null},
        "mark": {"name": "seal (the one way to encrypt)", "kind": "sanctioned"},
        "edits": [{"op": "put", "as": "mark", "rule": {"name": "seal (the one way to encrypt)"}},
                  {"op": "require", "requirement": {"name": "One way to encrypt"}}],
        "written": "[[require]]\nname = \"One way to encrypt\"\n",
        "allowed": 1,
        "breaks": [
            {"fingerprint": "1fa52a4e3eedb1bf", "requirement": "One way to encrypt",
             "file": "billing/export.py", "function": "export_rows", "at": place(5, 11),
             "callee": "Fernet", "text": "return Fernet(key).encrypt(rows)",
             "said": "One way to encrypt: use app.security.crypto.seal"},
            {"fingerprint": "fd1c27e87a1da07f", "requirement": "One way to encrypt",
             "file": "legacy/sync.py", "function": null, "at": place(5, 9),
             "callee": "AES.new", "text": "", "said": ""}],
        "already": [],
        "path": "/f/.drift/flow.toml",
        "problem": null,
    }))
    .unwrap()
}

#[test]
fn a_proposal_shows_what_it_writes_and_the_debt_it_accepts() {
    let proposal = proposal();
    let confirm = proposal.confirm();
    assert_eq!(confirm.heading, "One way to encrypt");
    assert_eq!(
        confirm.body,
        "Calls of cipher are made only in app/security/crypto.py::seal. The function is marked as the sanctioned way."
    );
    assert_eq!(
        confirm.written,
        "[[require]]\nname = \"One way to encrypt\"\n"
    );
    assert_eq!(
        confirm.debt,
        "2 calls break it today. They are accepted as debt in .drift/accepted.toml, so the gate blocks only what is new:"
    );
    assert_eq!(
        confirm.breaks,
        [
            "billing/export.py:6  Fernet  in export_rows",
            "legacy/sync.py:6  AES.new  at the top of the file"
        ]
    );
    assert!(confirm.can_write);
    assert_eq!(confirm.button, "Write and Accept 2");
    // What flow.accept is handed, after flow.config_edit took the edits.
    assert_eq!(
        accept_args(3, proposal.accepts(), WHY_BEFORE, " Ada "),
        json!({"workspace": 3, "why": "there before the assertion", "by": "Ada", "breaks": [
            {"fingerprint": "1fa52a4e3eedb1bf", "requirement": "One way to encrypt",
             "where": "billing/export.py:6"},
            {"fingerprint": "fd1c27e87a1da07f", "requirement": "One way to encrypt",
             "where": "legacy/sync.py:6"}]})
    );
    // Nothing breaks it; it is there already; it cannot be written.
    let mut clean = proposal.clone();
    clean.breaks.clear();
    clean.mark = None;
    clean.already = vec!["Ciphers stay put".to_owned()];
    let confirm = clean.confirm();
    assert_eq!(confirm.debt, "Nothing breaks it today.");
    assert_eq!(confirm.button, "Write");
    assert!(
        confirm.body.ends_with(
            "This folder already has an assertion about the same calls: Ciphers stay put."
        )
    );
    let mut refused = proposal;
    refused.problem = Some("line 3: the file is not TOML".to_owned());
    let confirm = refused.confirm();
    assert!(!confirm.can_write);
    assert!(
        confirm
            .body
            .ends_with("It cannot be written: line 3: the file is not TOML")
    );
}

#[test]
fn who_accepts_is_gits_name_or_the_login() {
    assert_eq!(who(Some("Ada Lovelace"), Some("ada")), "Ada Lovelace");
    assert_eq!(who(Some("  "), Some("ada")), "ada");
    assert_eq!(who(None, None), "someone");
    assert_eq!(
        accepted_said(&json!({"written": 2, "waits_for_seal": false})),
        "2 breaks accepted in .drift/accepted.toml"
    );
    assert_eq!(
        accepted_said(&json!({"written": 1, "waits_for_seal": true})),
        "1 break accepted in .drift/accepted.toml. It waits for a seal: Approve in the Flow Console, or drift gate seal"
    );
    assert_eq!(
        accepted_said(&json!({"written": 0, "waits_for_seal": true})),
        "Accepted already: nothing was written"
    );
}

fn symbol(name: &str, kind: &str, depth: usize, lines: (u64, u64)) -> Symbol {
    Symbol {
        name: name.to_owned(),
        kind: kind.to_owned(),
        depth,
        line: lines.0,
        column: 4,
        start: Spot {
            line: lines.0,
            column: 0,
        },
        end: Spot {
            line: lines.1,
            column: 0,
        },
    }
}

#[test]
fn the_sanctioned_way_is_the_function_the_caret_is_in() {
    let symbols = [
        symbol("KEY", "constant", 0, (2, 3)),
        symbol("Vault", "class", 0, (5, 30)),
        symbol("seal", "method", 1, (8, 20)),
        symbol("inner", "function", 2, (10, 12)),
        symbol("open", "method", 1, (22, 30)),
    ];
    let at = |line: u64| function_at(&symbols, Spot { line, column: 6 });
    let seal = at(8).unwrap();
    assert_eq!(
        (seal.name.as_str(), seal.last.as_str(), seal.line),
        ("Vault.seal", "seal", 8)
    );
    assert_eq!(
        seal.place("app/security/crypto.py"),
        "app/security/crypto.py::Vault.seal"
    );
    // In a function written inside it, it is still the outer one.
    assert_eq!(at(11).unwrap().name, "Vault.seal");
    assert_eq!(at(25).unwrap().name, "Vault.open");
    // On a class's own line, or at the top of the file, there is none.
    assert_eq!(at(6), None);
    assert_eq!(at(2), None);
    assert_eq!(at(40), None);
}

#[test]
fn a_function_is_offered_the_families_it_calls_or_words_of_ones_own() {
    let census = census();
    let seal = Function {
        name: "seal".into(),
        last: "seal".into(),
        line: 8,
        column: 4,
    };
    let offered = sanctions(&census, "app/security/crypto.py", &seal);
    assert_eq!(
        offered,
        [
            Sanction {
                kind: "cipher".into(),
                title: "Encryption (cipher): calls Fernet".into(),
                place: "app/security/crypto.py::seal".into(),
            },
            Sanction {
                kind: "vault".into(),
                title: "vault: calls vault.put".into(),
                place: "app/security/crypto.py::seal".into(),
            },
        ]
    );
    // A function that calls no family is offered none.
    let other = Function {
        name: "register".into(),
        last: "register".into(),
        line: 3,
        column: 4,
    };
    assert!(sanctions(&census, "app/accounts.py", &other).is_empty());
    // Words of one's own: the mark alone, tied to the definition, and the
    // form to finish. No assertion is guessed.
    assert_eq!(kind_word(" Check the  Login! "), "check-the-login");
    assert_eq!(kind_word("--"), "");
    let method = Function {
        name: "Guard.require_login".into(),
        last: "require_login".into(),
        line: 14,
        column: 8,
    };
    let own = own_words("auth.py", &method, " check the login ").unwrap();
    assert_eq!(own.kind, "check-the-login");
    assert_eq!(
        own.edit,
        json!({"op": "put", "as": "mark", "rule": {
            "name": "require_login (the one way to check the login)",
            "kind": "check-the-login",
            "symbols": ["require_login", "*.require_login"],
            "defined": {"file": "auth.py", "line": 14}}})
    );
    assert_eq!(own.draft.kind, Kind::Through);
    assert_eq!(own.draft.name, "One way to check the login");
    assert_eq!(own.draft.through, "check-the-login");
    assert!(own.draft.by_value);
    assert_eq!(own_words("auth.py", &method, " ?? "), None);
}

#[test]
fn accepted_breaks_say_who_when_why_and_where() {
    let entries: Vec<AcceptedEntry> = serde_json::from_value(json!([
        {"fingerprint": "gone", "requirement": "Logins are checked", "by": "Ada",
         "at": "2026-12-01T09:30:00Z", "why": "search is public", "where": "db.py:2"},
        {"fingerprint": "fd1c", "requirement": "One way to encrypt", "by": "Ada",
         "at": "2026-12-09T10:00:00Z", "why": "there before the assertion", "where": "legacy/sync.py:9"},
        {"fingerprint": "bare", "requirement": null, "by": null, "at": null, "why": null, "where": null},
    ]))
    .unwrap();
    let checked = checked();
    let rows = accepted_rows(&entries, Some(&checked));
    // What is still broken first; where it is now, not where it was.
    assert_eq!(rows[0].fingerprint, "fd1c");
    assert_eq!(
        rows[0].title,
        "legacy/sync.py:6  \u{b7}  One way to encrypt"
    );
    assert_eq!(
        rows[0].detail,
        "Ada, 2026-12-09: there before the assertion"
    );
    assert_eq!(rows[0].current, Some(true));
    assert_eq!(rows[0].jump, Some(("legacy/sync.py".into(), 5, 11)));
    assert_eq!(rows[1].title, "db.py:2  \u{b7}  Logins are checked");
    assert_eq!(
        rows[1].detail,
        "Ada, 2026-12-01: search is public  \u{b7}  no longer broken"
    );
    assert_eq!(rows[1].jump, Some(("db.py".into(), 1, 0)));
    assert_eq!(rows[2].title, "Break bare");
    assert_eq!(
        rows[2].detail,
        "Nobody named: no reason given  \u{b7}  no longer broken"
    );
    assert_eq!(rows[2].jump, None);
    // Before any check nothing is said to be gone.
    let unchecked = accepted_rows(&entries, None);
    assert_eq!(unchecked[0].fingerprint, "gone");
    assert_eq!(unchecked[0].current, None);
    assert_eq!(unchecked[0].detail, "Ada, 2026-12-01: search is public");
}

fn hook(name: &str, state: &str, present: bool) -> Value {
    json!({"name": name, "state": state, "program": "/usr/bin/drift-check",
           "program_present": present, "if_missing": "block", "chained": false})
}

fn gate(value: Value) -> Gate {
    Gate::Status(Box::new(serde_json::from_value(value).unwrap()))
}

#[test]
fn the_gate_strip_says_each_state() {
    let none = Gate::NoRepository.strip();
    assert_eq!(none.title, "This folder is not in a git repository");
    assert!(none.install.is_none() && !none.uninstall && !none.ok);
    assert_eq!(Gate::Unknown.strip().title, "Reading how the gate stands");
    assert_eq!(
        Gate::Failed("git is not installed".into()).strip().lines,
        ["git is not installed"]
    );

    let hooks = json!([
        hook("pre-commit", "missing", false),
        hook("reference-transaction", "missing", false),
        hook("pre-push", "missing", false)
    ]);
    let not = gate(
        json!({"schema": 1, "ok": false, "in_place": false, "installed": null,
        "hooks_dir": "/r/.git/hooks", "hooks_path": {"set": null, "away": false},
        "hooks": hooks, "branch": "main", "unchecked": [], "checked_now": [], "ledger": 0}),
    )
    .strip();
    assert_eq!(not.title, "The gate is not installed");
    assert_eq!(not.install, Some("Install"));
    assert!(!not.uninstall && !not.ok);
    assert!(not.lines[0].contains("pre-commit, reference-transaction and pre-push"));

    let good = json!([
        hook("pre-commit", "drift", true),
        hook("reference-transaction", "drift", true),
        hook("pre-push", "drift", true)
    ]);
    let installed = json!({"at": "2026-12-09T10:00:00Z", "drift": "0.1.49", "commit": "abc", "hooks": "/r/.git/hooks"});
    let placed = gate(json!({"ok": true, "in_place": true, "installed": installed,
        "hooks_dir": "/r/.git/hooks", "hooks_path": {"set": null, "away": false},
        "hooks": good, "branch": "main", "unchecked": [], "checked_now": [], "ledger": 4}))
    .strip();
    assert_eq!(placed.title, "The gate is installed");
    assert_eq!(
        placed.lines,
        [
            "pre-commit, reference-transaction and pre-push are drift's, and their program is there.",
            "Every commit of main made since was checked."
        ]
    );
    assert!(placed.ok && placed.uninstall && placed.install.is_none() && !placed.check);

    let round = gate(
        json!({"ok": false, "in_place": true, "installed": installed,
        "hooks_dir": "/r/.git/hooks", "hooks_path": {"set": null, "away": false},
        "hooks": good, "branch": null,
        "unchecked": [
            {"commit": "3f0c2a9b81d4e6770000", "subject": "skip the login", "checked": null},
            {"commit": "aaaabbbbccccdddd0000", "subject": "more", "checked": 1}],
        "checked_now": [], "ledger": 4}),
    )
    .strip();
    assert_eq!(
        round.title,
        "The gate is installed, and 2 commits went round it"
    );
    assert_eq!(
        round.lines[1],
        "Never checked on what is checked out: made round the gate, or brought in from elsewhere."
    );
    assert_eq!(
        round.unchecked,
        [
            "3f0c2a9b81d4  skip the login",
            "aaaabbbbcccc  more  (checked now: it breaks an assertion, or its assertions are not sealed)"
        ]
    );
    assert!(round.check && !round.ok && round.uninstall);

    let broken = gate(
        json!({"ok": false, "in_place": false, "installed": installed,
        "hooks_dir": "/r/hooks", "hooks_path": {"set": "hooks", "away": true},
        "hooks": [hook("pre-commit", "drift", false), hook("reference-transaction", "other", false),
                  hook("pre-push", "drift", true)],
        "branch": "main", "unchecked": [], "checked_now": [], "ledger": 4}),
    )
    .strip();
    assert_eq!(broken.title, "The gate is NOT in place");
    assert_eq!(
        broken.lines,
        [
            "pre-commit: its program /usr/bin/drift-check is gone",
            "reference-transaction: there, and not drift's",
            "core.hooksPath points git at /r/hooks, not where the gate was installed: git does not run its hooks.",
            "Commits are not held until it is put back."
        ]
    );
    assert_eq!(broken.install, Some("Put It Back in Place"));
    assert!(broken.uninstall);
}

fn seal(value: Value) -> Seal {
    Seal::Status(serde_json::from_value(value).unwrap())
}

#[test]
fn the_seal_strip_says_each_state_with_what_is_weaker_first() {
    let none = seal(
        json!({"state": "none", "signer": null, "at": null, "serial": null,
        "blocks": false, "why": null, "files": [], "changes": [], "since": null,
        "first_use": false, "pinned": false, "how": "drift gate seal --init"}),
    );
    let strip = none.strip();
    assert_eq!(strip.title, "Not sealed");
    assert!(strip.start && !strip.approve && strip.ok);
    assert!(!none.waits());

    let sealed = seal(json!({"state": "sealed", "signer": "ada@example.com",
        "at": "2026-12-09T10:00:00Z", "serial": 3, "blocks": false, "why": null, "files": [],
        "changes": [], "since": null, "first_use": true, "pinned": false, "how": "drift gate seal"}));
    let strip = sealed.strip();
    assert_eq!(
        strip.title,
        "Sealed by ada@example.com at 2026-12-09T10:00:00Z"
    );
    assert!(strip.ok && !strip.approve && !strip.start);
    assert!(
        strip.lines[0]
            .text
            .starts_with("The owners were first set here")
    );

    let stale = seal(json!({"state": "stale", "signer": "ada@example.com",
        "at": "2026-12-09T10:00:00Z", "serial": 3, "blocks": false,
        "why": ".drift/flow.toml changed since the seal (by ada@example.com, 2026-12-09T10:00:00Z)",
        "files": [".drift/flow.toml", ".drift/accepted.toml"],
        "changes": [
            {"file": ".drift/flow.toml", "effect": "other", "said": "a comment changed"},
            {"file": ".drift/flow.toml", "effect": "stronger", "said": "requirement \"One way to encrypt\" added"},
            {"file": ".drift/accepted.toml", "effect": "weaker",
             "said": "break 1fa5 of \"One way to encrypt\" at billing/export.py:6 accepted by Ada: there before the assertion"},
            {"file": ".drift/flow.toml", "effect": "weaker", "said": "requirement \"Logins are checked\" taken out"}],
        "since": {"signer": "ada@example.com", "at": "2026-12-09T10:00:00Z"},
        "first_use": false, "pinned": false, "how": "drift gate seal"}));
    assert!(stale.waits());
    let strip = stale.strip();
    assert_eq!(strip.title, "CHANGED SINCE SEAL");
    assert!(strip.approve && !strip.start && !strip.ok);
    let texts: Vec<(&str, bool)> = strip
        .lines
        .iter()
        .map(|line| (line.text.as_str(), line.weaker))
        .collect();
    assert_eq!(
        texts,
        [
            (
                ".drift/flow.toml changed since the seal (by ada@example.com, 2026-12-09T10:00:00Z).",
                false
            ),
            (
                "What changed since the last seal by an owner (ada@example.com, 2026-12-09T10:00:00Z):",
                false
            ),
            (
                ".drift/accepted.toml: break 1fa5 of \"One way to encrypt\" at billing/export.py:6 accepted by Ada: there before the assertion (weaker)",
                true
            ),
            (
                ".drift/flow.toml: requirement \"Logins are checked\" taken out (weaker)",
                true
            ),
            (".drift/flow.toml: a comment changed", false),
            (
                ".drift/flow.toml: requirement \"One way to encrypt\" added (stronger)",
                false
            ),
            ("2 of these make the gate hold less.", false),
            (
                "This waits for a seal: until an owner approves it, the gate refuses every commit.",
                false
            ),
        ]
    );

    let unsealed = seal(
        json!({"state": "unsealed", "why": "there is no .drift/seal", "changes": [],
        "since": null}),
    )
    .strip();
    assert_eq!(unsealed.title, "NOT SEALED YET");
    assert_eq!(unsealed.lines[0].text, "There is no .drift/seal.");
    assert_eq!(
        unsealed.lines[1].text,
        "No seal by an owner is in the history before this, so all of it is new:"
    );
    assert_eq!(
        unsealed.lines[2].text,
        "Nothing in the three files: only the seal itself."
    );
    assert_eq!(
        seal(json!({"state": "not_owner", "why": "x"}))
            .strip()
            .title,
        "SEALED BY NO OWNER"
    );
    let failed = Seal::Failed("ssh-keygen could not be run".into()).strip();
    assert_eq!(failed.title, "How the seal stands could not be read");
    assert!(!failed.approve && !failed.start);
}

#[test]
fn a_seal_that_fails_says_why_and_the_command_to_run() {
    assert_eq!(
        seal_failed(
            "ssh-keygen did not sign with the key: incorrect passphrase\n",
            false
        ),
        "ssh-keygen did not sign with the key: incorrect passphrase\n\nA window cannot answer a key that asks at a terminal. Run this in a terminal, in the folder:\n\n    drift gate seal"
    );
    assert!(seal_failed("no key", true).ends_with("    drift gate seal --init"));
}

#[test]
fn the_gates_program_is_found_beside_drift_then_on_the_path_then_in_a_checkout() {
    use std::path::{Path, PathBuf};
    let there = |files: &'static [&'static str]| {
        move |path: &Path| files.iter().any(|file| Path::new(file) == path)
    };
    let exe = Path::new("/opt/drift/bin/drift");
    assert_eq!(
        gate_program(
            Some(exe),
            Some("/usr/bin"),
            there(&["/opt/drift/bin/drift-check", "/usr/bin/drift-check"])
        ),
        Some(PathBuf::from("/opt/drift/bin/drift-check"))
    );
    assert_eq!(
        gate_program(
            Some(exe),
            Some("/bin::/usr/bin"),
            there(&["/usr/bin/drift-check"])
        ),
        Some(PathBuf::from("/usr/bin/drift-check"))
    );
    let built = Path::new("/src/drift/linux/target/debug/drift");
    assert_eq!(
        gate_program(
            Some(built),
            None,
            there(&[
                "/src/drift/engine/Cargo.toml",
                "/src/drift/engine/target/debug/drift-check"
            ])
        ),
        Some(PathBuf::from("/src/drift/engine/target/debug/drift-check"))
    );
    assert_eq!(gate_program(Some(exe), Some("/usr/bin"), there(&[])), None);
}

#[test]
fn install_in_a_flatpak_is_refused_in_the_words_the_command_line_uses() {
    use std::path::PathBuf;
    let found = PathBuf::from("/app/bin/drift-check");
    let refused = gate_install_program(Some(found.clone()), true).unwrap_err();
    assert_eq!(refused, crate::gate_cli::SANDBOXED);
    assert!(refused.contains("Flatpak") && refused.contains("refuse every commit"));
    // With nothing found it is the sandbox that is said, the first
    // thing to mend.
    assert_eq!(
        gate_install_program(None, true),
        Err(crate::gate_cli::SANDBOXED)
    );
    assert_eq!(gate_install_program(Some(found.clone()), false), Ok(found));
    assert_eq!(gate_install_program(None, false), Err(NO_GATE_PROGRAM));
}

#[test]
fn taking_a_break_back_says_whether_it_waits_for_a_seal() {
    assert_eq!(
        unaccepted_said(&json!({"removed": ["abc"], "waits_for_seal": false})),
        "The break is no longer accepted: the gate holds it again"
    );
    assert_eq!(
        unaccepted_said(&json!({"removed": ["abc"], "waits_for_seal": true})),
        "The break is no longer accepted. This waits for a seal"
    );
    assert_eq!(
        unaccepted_said(&json!({"removed": [], "waits_for_seal": true})),
        "It was not accepted: nothing was removed"
    );
}
````

## Appendix C: diff of flow_console.rs, arch.rs and menus.rs in drift-shell

````diff
diff --git a/linux/crates/drift-shell/src/arch.rs b/linux/crates/drift-shell/src/arch.rs
index c2b7fcb..97bc7c3 100644
--- a/linux/crates/drift-shell/src/arch.rs
+++ b/linux/crates/drift-shell/src/arch.rs
@@ -15,6 +15,7 @@
 
 use serde::Deserialize;
 
+use crate::assertions;
 use crate::flow::{Path, Place};
 
 /// When a folder's rules are checked again as it is typed in: a moment
@@ -24,8 +25,8 @@ pub const QUIET_MS: u64 = 500;
 /// The longest a change waits to be checked.
 pub const LONGEST_MS: u64 = 4000;
 
-/// A requirement, and how many paths break it.
-#[derive(Clone, Debug, Deserialize, PartialEq)]
+/// A requirement, and how many paths or calls break it.
+#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
 pub struct Requirement {
     pub name: String,
     #[serde(default)]
@@ -34,47 +35,108 @@ pub struct Requirement {
     pub to: String,
     #[serde(default)]
     pub through: Option<String>,
+    /// How the mark is to be passed, said when it is by value.
+    #[serde(default)]
+    pub by: Option<String>,
+    /// The marks whose calls it is about (Only Here), and where they may
+    /// be made.
+    #[serde(default)]
+    pub calls: Option<String>,
+    #[serde(default)]
+    pub only_in: Vec<String>,
+    /// How many break it for sure and are not accepted.
     #[serde(default)]
     pub broken: u64,
+    /// How many drift could not tell of. They never block.
+    #[serde(default)]
+    pub uncertain: u64,
+    /// How many the folder's `.drift/accepted.toml` accepts.
+    #[serde(default)]
+    pub accepted: u64,
 }
 
 impl Requirement {
-    /// What it requires, in a few words.
+    /// What it requires, as a sentence, whatever kind it is
+    /// ([`assertions::sentence`]).
     pub fn said(&self) -> String {
-        let from = if self.from == "*" {
-            "any source"
-        } else {
-            &self.from
-        };
-        let to = if self.to == "*" { "any sink" } else { &self.to };
-        match &self.through {
-            Some(through) => format!("every path from {from} to {to} passes {through}"),
-            None => format!("no path from {from} to {to}"),
+        assertions::sentence(
+            &self.from,
+            &self.to,
+            self.through.as_deref(),
+            self.by.as_deref() == Some("value"),
+            self.calls.as_deref(),
+            &self.only_in,
+        )
+    }
+
+    /// What breaks one of its kind, in a word: a path, a write, a call.
+    fn breaks(&self, many: bool) -> &'static str {
+        match (
+            assertions::Kind::of(&self.from, self.through.as_deref(), self.calls.as_deref()),
+            many,
+        ) {
+            (assertions::Kind::OnlyHere, false) => "call",
+            (assertions::Kind::OnlyHere, true) => "calls",
+            (assertions::Kind::EveryWrite, false) => "write",
+            (assertions::Kind::EveryWrite, true) => "writes",
+            (_, false) => "path",
+            (_, true) => "paths",
         }
     }
 }
 
-/// A path that breaks a requirement, at its sink.
+/// What breaks a requirement: a path at its sink, a write, or a call made
+/// where it may not be.
 #[derive(Clone, Debug, Deserialize, PartialEq)]
 pub struct Broken {
     pub requirement: String,
     #[serde(default)]
     pub through: Option<String>,
     #[serde(default)]
+    pub by: Option<String>,
+    /// Whether drift could not tell: said, never counted as broken.
+    #[serde(default)]
+    pub uncertain: bool,
+    /// Whether the folder's `.drift/accepted.toml` accepts it.
+    #[serde(default)]
+    pub accepted: bool,
+    #[serde(default)]
     pub said: String,
     pub file: String,
     pub at: Place,
+    /// What it is known by from one check to the next.
+    #[serde(default)]
+    pub fingerprint: Option<String>,
+    /// For a call made where it may not be: the marks the requirement is
+    /// about, what is called as written, and where it may be.
+    #[serde(default)]
+    pub calls: Option<String>,
+    #[serde(default)]
+    pub callee: Option<String>,
+    #[serde(default)]
+    pub only_in: Vec<String>,
     pub path: Path,
 }
 
 impl Broken {
+    /// What it is known by: its own fingerprint, or its path's.
+    pub fn fingerprint(&self) -> Option<String> {
+        self.fingerprint
+            .clone()
+            .or_else(|| self.path.fingerprint.clone())
+    }
+
+    /// Whether it is one the gate would block on: drift is sure of it and
+    /// nobody accepted it.
+    pub fn blocks(&self) -> bool {
+        !self.uncertain && !self.accepted
+    }
+
     fn identity(&self) -> String {
         format!(
             "{}\n{}",
             self.requirement,
-            self.path
-                .fingerprint
-                .clone()
+            self.fingerprint()
                 .unwrap_or_else(|| format!("{}:{}", self.file, self.at.line))
         )
     }
@@ -131,23 +193,23 @@ pub fn standing(progress: &Progress) -> String {
         .iter()
         .filter(|r| r.broken > 0)
         .collect();
-    let paths: u64 = broken.iter().map(|r| r.broken).sum();
+    let places: u64 = broken.iter().map(|r| r.broken).sum();
     let all = progress.requirements.len();
     if all == 0 {
         return "This folder requires nothing yet.".to_owned();
     }
     if broken.is_empty() {
         return if all == 1 {
-            "The 1 rule holds: no path breaks it.".to_owned()
+            "The 1 rule holds: nothing breaks it.".to_owned()
         } else {
-            format!("All {all} rules hold: no path breaks one.")
+            format!("All {all} rules hold: nothing breaks one.")
         };
     }
     format!(
-        "{} of {all} {} broken, by {paths} {}.",
+        "{} of {all} {} broken, in {places} {}.",
         broken.len(),
         if all == 1 { "rule is" } else { "rules are" },
-        if paths == 1 { "path" } else { "paths" }
+        if places == 1 { "place" } else { "places" }
     )
 }
 
@@ -155,25 +217,35 @@ pub fn standing(progress: &Progress) -> String {
 pub fn standing_of(requirement: &Requirement) -> String {
     match requirement.broken {
         0 => "holds".to_owned(),
-        1 => "1 path breaks it".to_owned(),
-        many => format!("{many} paths break it"),
+        1 => format!("1 {} breaks it", requirement.breaks(false)),
+        many => format!("{many} {} break it", requirement.breaks(true)),
     }
 }
 
-/// What breaks a rule in `progress` that did not in `before`.
+/// What breaks a rule in `progress` that did not in `before`: only what
+/// drift is sure of and nobody accepted.
 pub fn newly_broken<'a>(progress: &'a Progress, before: Option<&Progress>) -> Vec<&'a Broken> {
     let had: Vec<String> = before
-        .map(|before| before.broken.iter().map(Broken::identity).collect())
+        .map(|before| {
+            before
+                .broken
+                .iter()
+                .filter(|broken| broken.blocks())
+                .map(Broken::identity)
+                .collect()
+        })
         .unwrap_or_default();
     progress
         .broken
         .iter()
-        .filter(|broken| !had.contains(&broken.identity()))
+        .filter(|broken| broken.blocks() && !had.contains(&broken.identity()))
         .collect()
 }
 
 /// What is said in the status line once a check is done, given the check
-/// before: a break that is new as it appears, and the last one going.
+/// before: a break that is new as it appears, with what is said at the
+/// place, and the last one going. What is accepted, and what drift is not
+/// sure of, is not news.
 pub fn news(progress: &Progress, before: Option<&Progress>) -> Option<String> {
     let new = newly_broken(progress, before);
     if let Some(first) = new.first() {
@@ -188,8 +260,9 @@ pub fn news(progress: &Progress, before: Option<&Progress>) -> Option<String> {
             first.at.line + 1
         ));
     }
-    let had = before.is_some_and(|before| !before.broken.is_empty());
-    (had && progress.broken.is_empty()).then(|| "No architecture rule is broken now".to_owned())
+    let blocks = |progress: &Progress| progress.broken.iter().any(Broken::blocks);
+    let had = before.is_some_and(blocks);
+    (had && !blocks(progress)).then(|| "No architecture rule is broken now".to_owned())
 }
 
 /// A row of the list of what is broken.
@@ -207,12 +280,22 @@ pub fn rows(progress: &Progress) -> Vec<Row> {
     progress
         .broken
         .iter()
+        .filter(|broken| !broken.accepted)
         .map(|broken| {
             let prefix = format!("{}: ", broken.requirement);
             let said = broken.said.strip_prefix(&prefix).unwrap_or(&broken.said);
             Row {
                 title: broken.requirement.clone(),
-                detail: format!("{}:{}   {said}", broken.file, broken.at.line + 1),
+                detail: format!(
+                    "{}:{}   {said}{}",
+                    broken.file,
+                    broken.at.line + 1,
+                    if broken.uncertain {
+                        "   (not sure)"
+                    } else {
+                        ""
+                    }
+                ),
                 file: broken.file.clone(),
                 at: broken.at,
             }
@@ -231,6 +314,13 @@ mod tests {
         Broken {
             requirement: requirement.into(),
             through: Some("auth".into()),
+            by: None,
+            uncertain: false,
+            accepted: false,
+            fingerprint: Some(fingerprint.into()),
+            calls: None,
+            callee: None,
+            only_in: Vec::new(),
             said: format!(
                 "{requirement}: Flask request data at app.py:7 reaches here by calls, passing no auth"
             ),
@@ -254,6 +344,7 @@ mod tests {
                     to: "sql".into(),
                     through: Some("auth".into()),
                     broken: broken.len() as u64,
+                    ..Requirement::default()
                 },
                 Requirement {
                     name: "No eval".into(),
@@ -261,6 +352,7 @@ mod tests {
                     to: "eval".into(),
                     through: None,
                     broken: 0,
+                    ..Requirement::default()
                 },
             ],
             broken,
@@ -281,22 +373,22 @@ mod tests {
         let checked = progress(vec![broken("Logins are checked", "a")]);
         assert_eq!(
             checked.requirements[0].said(),
-            "every path from request to sql passes auth"
+            "Paths from request to sql pass auth"
         );
         assert_eq!(
             checked.requirements[1].said(),
-            "no path from any source to eval"
+            "No path from any source to eval"
         );
         assert_eq!(
             summary(&checked).as_deref(),
             Some("1 architecture rule broken: Logins are checked")
         );
-        assert_eq!(standing(&checked), "1 of 2 rules are broken, by 1 path.");
+        assert_eq!(standing(&checked), "1 of 2 rules are broken, in 1 place.");
         assert_eq!(standing_of(&checked.requirements[1]), "holds");
         assert_eq!(summary(&progress(vec![])), None);
         assert_eq!(
             standing(&progress(vec![])),
-            "All 2 rules hold: no path breaks one."
+            "All 2 rules hold: nothing breaks one."
         );
     }
 
diff --git a/linux/crates/drift-shell/src/flow_console.rs b/linux/crates/drift-shell/src/flow_console.rs
index 8a042ae..1111211 100644
--- a/linux/crates/drift-shell/src/flow_console.rs
+++ b/linux/crates/drift-shell/src/flow_console.rs
@@ -17,6 +17,7 @@ use serde::Deserialize;
 use serde_json::{Value, json};
 
 use crate::arch;
+use crate::assertions;
 use crate::flow::Path;
 
 /// The console's tab: one to a window, as a window has one folder. A
@@ -180,47 +181,83 @@ impl Rule {
     }
 }
 
-/// A requirement of the folder's.
+/// A requirement of the folder's: an assertion, of any kind
+/// ([`crate::assertions::Kind`]).
 #[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
 pub struct Requirement {
     pub name: String,
+    /// The sources its paths are from. Empty: every call of its sinks,
+    /// or it is about where calls are made.
+    #[serde(default)]
     pub from: String,
+    #[serde(default)]
     pub to: String,
     #[serde(default)]
     pub through: Option<String>,
     #[serde(default)]
     pub message: Option<String>,
+    /// How the mark is to be passed: `call` or `value`.
+    #[serde(default)]
+    pub by: Option<String>,
+    /// The marks whose calls it is about (Only Here).
+    #[serde(default)]
+    pub calls: Option<String>,
+    /// Where those calls may be made.
+    #[serde(default)]
+    pub only_in: Vec<String>,
     /// What it names that nothing is: it could never be broken.
     #[serde(default)]
     pub unknown: Vec<String>,
 }
 
 impl Requirement {
-    /// It, as a sentence: "Paths from request to sql must pass auth".
+    /// Which kind of assertion it is.
     #[must_use]
-    pub fn sentence(&self) -> String {
-        let word = |word: &str| if word == "*" { "anything" } else { word }.to_owned();
-        match &self.through {
-            Some(through) => format!(
-                "Paths from {} to {} must pass {}",
-                word(&self.from),
-                word(&self.to),
-                word(through)
-            ),
-            None => format!(
-                "No path from {} to {} may exist",
-                word(&self.from),
-                word(&self.to)
-            ),
-        }
+    pub fn kind(&self) -> assertions::Kind {
+        assertions::Kind::of(&self.from, self.through.as_deref(), self.calls.as_deref())
+    }
+
+    /// Whether its mark is passed only by what it made.
+    #[must_use]
+    pub fn by_value(&self) -> bool {
+        self.by.as_deref() == Some("value")
     }
 
-    /// The edit that writes it, called `was` before if it was another.
+    /// It, as a sentence: "Paths from request to sql pass auth"
+    /// ([`assertions::sentence`]).
+    #[must_use]
+    pub fn sentence(&self) -> String {
+        assertions::sentence(
+            &self.from,
+            &self.to,
+            self.through.as_deref(),
+            self.by_value(),
+            self.calls.as_deref(),
+            &self.only_in,
+        )
+    }
+
+    /// The edit that writes it, called `was` before if it was another:
+    /// one about where calls are made says `calls` and `only_in` alone;
+    /// one with no `from` is every call of its sinks; `by` is said only
+    /// when this says it, so that what the file has stays.
     #[must_use]
     pub fn edit(&self, was: Option<&str>) -> Value {
-        let mut requirement = json!({"name": self.name, "from": self.from, "to": self.to});
-        if let Some(through) = self.through.as_ref().filter(|word| !word.is_empty()) {
-            requirement["through"] = json!(through);
+        let mut requirement = json!({"name": self.name});
+        if let Some(calls) = &self.calls {
+            requirement["calls"] = json!(calls);
+            requirement["only_in"] = json!(self.only_in);
+        } else {
+            if !self.from.trim().is_empty() {
+                requirement["from"] = json!(self.from);
+            }
+            requirement["to"] = json!(self.to);
+            if let Some(through) = self.through.as_ref().filter(|word| !word.is_empty()) {
+                requirement["through"] = json!(through);
+            }
+            if let Some(by) = &self.by {
+                requirement["by"] = json!(by);
+            }
         }
         if let Some(message) = self.message.as_ref().filter(|text| !text.trim().is_empty()) {
             requirement["message"] = json!(message.trim());
@@ -315,7 +352,7 @@ impl Section {
         match self {
             Section::Overview => "Overview",
             Section::Rules => "Sources & Sinks",
-            Section::Requirements => "Requirements",
+            Section::Requirements => "Assertions",
             Section::Reviews => "Reviews",
             Section::Look => "Look",
         }
@@ -600,14 +637,7 @@ pub fn count(config: &Config, section: Section, checked: Option<&arch::Progress>
                 format!("{on} on, {off} off")
             }
         }
-        Section::Requirements => {
-            let broken = checked.map_or(0, |progress| progress.broken.len());
-            if broken > 0 {
-                format!("{} \u{b7} {broken} broken", config.requirements.len())
-            } else {
-                config.requirements.len().to_string()
-            }
-        }
+        Section::Requirements => assertions::side_count(config, checked),
         Section::Reviews => config.reviews.paths.len().to_string(),
         Section::Look => {
             if config.look_set.is_empty() && !config.tests {
@@ -722,11 +752,11 @@ mod tests {
         let config = config();
         assert_eq!(
             config.requirements[0].sentence(),
-            "Paths from request to sql must pass auth"
+            "Paths from request to sql pass auth"
         );
         assert_eq!(
             config.requirements[1].sentence(),
-            "No path from anything to eval may exist"
+            "No path from any source to eval"
         );
         let mut changed = config.requirements[0].clone();
         changed.name = "Logins checked".to_owned();
diff --git a/linux/crates/drift-shell/src/menus.rs b/linux/crates/drift-shell/src/menus.rs
index 30f5d6d..ac0d019 100644
--- a/linux/crates/drift-shell/src/menus.rs
+++ b/linux/crates/drift-shell/src/menus.rs
@@ -218,6 +218,7 @@ const EDITOR_GROUPS: &[&[(&str, Needs)]] = &[
         ("flow.mark_source", Needs::Name),
         ("flow.mark_sink", Needs::Name),
         ("flow.mark_check", Needs::Name),
+        ("flow.sanction", Needs::Nothing),
     ],
     &[
         ("git.blame_line", Needs::Nothing),
````
