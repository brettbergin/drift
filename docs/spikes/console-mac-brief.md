# B1: the Assertions console on a large folder. Brief for the Mac port

Branch `wt/b1-perf` (two commits on origin/main 0.1.51): `fe45bd2` engine,
`c2c108c` Linux shell and docs. Not pushed.

## Conclusion first

On GitLab's `app/` and `lib/` (15,031 files read, 820 ways in 9 families)
each Assertions action held the Linux window for 25 to 40 s. The engine was
never the wait. The window was: every refresh took the whole page down and
built it again (820 rows whose titles wrap anywhere), GTK laid that out in 5
to 14 s, twice per drawing, and each action drew three times or more.

The Mac console must be checked for the same three things, in this order:

1. Does it rebuild every row of the census on each `refresh`/`draw`?
2. Does one action cause several refreshes (busy on, busy off, gate status
   read, each FSEvents echo of its own write)?
3. How long does AppKit take to lay out 820 census rows with wrapping
   labels? Measure it before assuming it is fine: open the console on a
   folder with a census of several hundred ways and time the main thread
   (Instruments, or a signpost round the redraw). On GTK it was 40 ms a row.

## Measured (release build, Xvfb 2560x1440, scale 2, 4 cores)

| Action | Before: UI updated / CPU quiet | After: UI updated / CPU quiet |
|---|---|---|
| Find the Ways (census) | 38.4 s / 39 s (engine had it at 10.8 s) | 8.7 s / 8.9 s |
| Write and Accept 5 | row at 5.5 s, checked at 28.3 s / 28 s | row at 0.3 s, checked at 8.7 s / 8.9 s |
| Start Sealing | 24.6 s / 29.7 s | 0.6 s / 2.1 s |
| Install | 21.4 s / 26.5 s | 0.5 s / 1.5 s |
| Longest main-loop stall | 13.9 s | 0.25 s |

CLI on the same folder: `drift gate init --json` 7.0 to 7.7 s wall (read
6.4 s on four cores, counting 0.4 s); `drift check` 6.8 s. So the census in
the app is 1.13x to 1.24x the CLI, and the check after a write is the CLI's
check, run once, off the window's thread.

## Engine API changes (all additive JSON; ABI_VERSION is unchanged)

- `flow.census_poll` gains `phase`: `reading` | `counting` | `done` |
  `cancelled`. `counting` is set once every file is read and who calls what
  is being worked out. Say the phase; do not guess it from `read == files`.
- `flow.census_poll`: each `callees[]` entry is now `{callee, shown, calls}`
  and each `ways[].direct[]` is `{callee, shown, rule, at, text}`. `shown`
  is `callee` with what it is sent to where the catalog takes the name alone
  (Ruby: `callee` `new`, `shown` `OpenSSL::Cipher.new`). `callees` is now
  grouped by `shown`, so Ruby's one `new 6` is `OpenSSL::Cipher.new 3`,
  `ActiveSupport::MessageEncryptor.new 2`, `Lockbox.new 1`.
- `flow.census_propose`: each `breaks[]` entry gains `shown`.
- `arch.poll`: an Only Here break gains `shown` beside `callee`.
- `drift check --json`: `only_here` is `{calls, callee, shown, only_in}`,
  and the one step's `to` is `shown`.
- Fingerprints are unchanged: they are made of `callee`
  (`engine/crates/drift-flow/tests/shown.rs` holds the two fingerprints
  0.1.51 gave a Ruby fixture). Decoders that ignore unknown keys need no
  change; to show the receiver, read `shown` and fall back to `callee` when
  it is absent or empty.

## Strings said by the engine that changed

A Swift test that reads these from the engine (not from a fixture) will see
the new text.

| Where | Old | New |
|---|---|---|
| `arch.cancel` title | Stop Checking Architecture Rules | Stop Checking Assertions |
| `arch.poll` title | Architecture Rules Broken So Far | Assertions Broken So Far |
| `arch.start` title | Check Architecture Rules | Check Assertions |
| `arch.wait` title | Wait for Architecture Rules | Wait for the Check of Assertions |
| a break's `said` (Only Here, no message) | `<name>: <callee> is called here, outside <places>` | the same with `<shown>`; differs only where `shown` differs (Ruby) |
| `drift gate init`, nothing chosen | To make one the sanctioned way: drift-check gate init --choose ... | To make one the sanctioned way: drift gate init --choose ... |
| `drift gate init`, not sealed | To start: drift-check gate seal --init | To start: drift gate seal --init |
| `drift gate init`, last line | To hold every commit to them: drift-check gate install | To hold every commit to them: drift gate install |
| a hook that cannot find the repository | `drift-check gate uninstall` takes the gate out. | `drift gate uninstall` takes the gate out. |
| every `--help` usage line | Usage: drift-check gate ... / drift-check [check] [PATH] [options] | Usage: drift gate ... / drift check [PATH] [options] |
| `drift check --help`, last lines | Sealing the assertions: drift-check gate seal --help; accepting a break: drift-check gate accept --help. | ... drift gate seal --help ... drift gate accept --help. Where drift itself is not installed (CI), the same program is drift-check: `drift-check check ...`, `drift-check gate ...` (docs/gate.md). |
| `drift gate --help`, last lines | git runs `drift-check gate hook NAME` from the hooks; it is not for a person to type. | The hooks run the program behind `drift gate`, drift-check, as `drift-check gate hook NAME`; that is not for a person to type. |
| `drift check` text, The call: | `<callee>` | `<shown>` |

`drift-check` is still named where it is the file itself: "drift-check is
not at $drift, and not on the search path" (the hook's script), "drift-check
cannot tell where it is itself", "it refuses every commit unless drift-check
is on the search path" (status), and `--program FILE` / `--if-missing` help.

## Strings said by the shell: old -> new (match these in Swift)

| Old | New |
|---|---|
| No architecture rule is broken now | No assertion is broken now |
| 1 architecture rule broken: NAME | 1 assertion broken: NAME |
| N architecture rules broken: NAME | N assertions broken: NAME |
| The 1 rule holds: nothing breaks it. | The 1 assertion holds: nothing breaks it. |
| All N rules hold: nothing breaks one. | All N assertions hold: nothing breaks one. |
| B of N rule is broken / rules are broken, in P place(s). | B of N assertion is broken / assertions are broken, in P place(s). |
| Architecture rules are a folder's: open one, or a file in one | Assertions are a folder's: open one, or a file in one |
| The architecture rules could not be checked: WHY | The assertions could not be checked: WHY |
| What breaks an architecture rule (picker placeholder) | What breaks an assertion |
| Architecture rules (Flow panel heading) | Assertions |
| ...Find Flows and the architecture rules go by them. (Look) | ...Find Flows and the check of the assertions go by them. |
| Check Architecture Rules (menu, `flow.check_rules`) | Check Assertions (id kept) |
| Reading: R of F files (census) | Counting the ways: R of F files read... |

The Mac's own that still say it (not touched here, yours to change):
`ArchRules.swift:187, 201, 208, 210, 251`,
`EditorWindowController+Architecture.swift:77, 118, 194, 195, 196`, and the
expectations in `AssertionsTests.swift:211, 225`, `ArchRulesTests.swift:57`.

`Sources/DriftUI/Commands/MainMenu.swift:297` WAS changed here (to "Check
Assertions") because `docs/keys.md` is where Linux reads its menu titles
and the Mac's test compares the two. Not compiled or tested on a Mac: check
it. The test named "Mark as a Check... and Check Architecture Rules are on
only with a folder" (`ArchRulesWindowTests.swift:134`) still has the old
words in its name only.

New strings (the model is `linux/crates/drift-shell/src/assertions.rs`;
every one has a test in `assertions/tests.rs`):

- Census under way, by `phase`:
  - `files == 0`: `Counting the ways: listing the folder's files...`
  - reading: `Counting the ways: R of F files read...`
  - counting: `Counting the ways: R of F files read, working out who calls what...`
  - cancelled: `The census was called off.`
  - the group's description while it runs: `How this folder does each thing today.`
- Check under way: `Checking the assertions...`, and once the engine has
  said how many, `Checking the assertions: R of F files read...`
- A long list: button `Show 50 More` (or `Show N More` for a last part under
  50), beside `L more, less called` for ways and `L more` for accepted
  breaks.
- Changes since a seal past the twelfth:
  `and N more changes: drift gate seal in a terminal lists every one`
  (`and 1 more change: ...`).
- Breaks under an assertion past the fiftieth:
  `and N more: Flow > Check Assertions lists every one`.
- What Would This Break? past the fiftieth: `and N more`.
- A way at the top of a file is named `BASENAME, at the top of the file`
  (was the title `FILE (top level)`), with the file under it.

## What the Mac console must do

1. **Draw what changed.** Split the Assertions page into parts and redraw a
   part only when what it is drawn from changed: strip (gate, seal), the Add
   form, the checking line, the folder's assertions, the census, accepted
   breaks. Linux keys the census and the accepted list by a hash of their
   inputs (`Console::assertion_parts`) and leaves them, and the scroll
   position, alone otherwise. The forms are redrawn each time (they are
   few). Progress ticks redraw only the census part or the checking line.
2. **Page long lists.** `assertions::paged(all, asked)`: 10 at first, 50
   more per click (`WAYS_AT_FIRST`, `WAYS_MORE`). Used for each family's
   ways and for accepted breaks. Changes since a seal: the first 12
   (`CHANGES_SHOWN`), weaker first as now. Breaks under an assertion and
   What Would This Break?: 50, as before, now with a last line that says how
   many more. Redrawing after Show More must not move the scroll position.
3. **Update the action's own state at once.** After the signing returns,
   read the seal and gate status (off the main thread) and redraw the strip;
   the same after Install/Uninstall; after Write and Accept (or Accept,
   Remove, Save) read `flow.config` and redraw, then let the check run. None
   of these waits for `arch.poll`.
4. **One check per change, none for a seal or an install.**
   `assertions::Rechecks`: remember the text of `.drift/flow.toml` and
   `.drift/accepted.toml` that the last `arch.start` read; when the folder
   watch reports a change under `.drift`, start a check only if those two
   now read differently. `seal` and `owners` are not inputs of a check
   (`checked_file`): ignore them for checks and looks.
5. **Coalesce re-reads.** Several `.drift` change events within about
   120 ms cause one re-read, the widest any asks (`assertions::reread`:
   `flow.toml`, `flow-reviews.toml`, `.drift` -> config and status;
   `accepted.toml`, `owners`, `seal` -> status only). A direct refresh
   cancels a pending one.
6. **Say what is running, and make its button wait.**
   - Census: a spinner and `Census.said()` on the Find the Ways section;
     Find the Ways / Find Them Again and What Would This Break? disabled
     while `Census.working()`.
   - Check: a spinner and `checking_said(progress)` over "This Folder's",
     while an `arch.start` is under way.
   - Gate and seal work: the strip's busy row (already there) and its
     buttons disabled (already so on Linux); Remove disables itself on
     click.
7. **Rows.** A way is three lines: `Way.name()` (the function), then
   `Way.file_said()` dimmed, then `Way.detail()` dimmed. Run every place
   through `assertions::soft`, which puts U+200B after `/`, after `::`, and
   after a `.` between the parts of a dotted name (not before a file's
   ending, not inside a number), and wrap by words, never by characters and
   never with hyphenation: `lib/|gitlab/|encryption/|db_key_base_lockbox_keys.rb::|Gitlab.|Encryption.|DbKeyBaseLockboxKeys.|db_key_base_lockbox`.
   Do not put `soft` text where it can be copied (selectable labels, the
   pasteboard). The assertion's sentence under its name is run through it
   too.
8. **Width.** The content column takes the width there is up to 1040 pt
   (it was fixed near 580).
9. **Confirmation (Make This the One Way).** What is written scrolls in a
   frame at most 190 pt tall. Each break is two lines,
   `ProposedBreak.what()` (`OpenSSL::Cipher.new  in seal`) then
   `ProposedBreak.place()` (`lib/a.rb:28`) dimmed, truncated in the middle
   with the whole line as its tooltip, in a list five breaks tall that
   scrolls.
10. **Show `shown`.** `Family.called()`, `Way.callees()`,
    `ProposedBreak.line()` and a break row's "calls X" use `shown`, falling
    back to `callee`.

## Tests added (to mirror in Swift where there is a twin)

`linux/crates/drift-shell/src/assertions/tests.rs`:
`a_place_breaks_at_its_separators_and_nowhere_inside_a_name`,
`a_way_is_its_function_first_and_its_file_under_it`,
`what_is_called_is_shown_with_what_it_is_sent_to`,
`a_census_says_what_it_is_doing_by_the_engines_phase`,
`a_long_list_is_shown_a_part_at_a_time`,
`a_seal_with_many_changes_lists_the_first_and_counts_the_rest`,
`a_change_the_check_under_way_already_read_asks_for_no_other`,
`sealing_and_installing_ask_for_no_check`,
`what_is_under_way_is_said_and_its_button_waits`.

Engine: `drift-flow/tests/shown.rs` (3), `drift-kernel` `flow_census`
unit test `a_census_says_what_it_is_doing`, and `phase` asserted in
`tests/flow_census.rs`; `drift-gate/tests/init.rs` now requires that what
`gate init` prints never says `drift-check`.

## Not done here

- No automated guard for layout cost. The guards are the model's (paging,
  one check per change). A bench that draws a census of several hundred ways
  and holds the first frame to a limit (`make linux-bench`, `make bench`)
  would catch a row that is expensive again.
- The window's own write is still read twice by the console (once directly,
  once when the watch reports it); that is `flow.config` and a redraw of the
  small parts, a few tens of ms, and no second check.
- The check after a write reads the folder again when the write changed a
  rule (a new mark changes the catalog), so it costs what `drift check`
  costs: 7 to 9 s on GitLab, off the window's thread.
