//! `drift gate init`: adopting the gate on a codebase that exists
//! (docs/gate.md, docs/assertions.md).
//!
//! It leads with the capabilities the folder does
//! (`flow.capabilities_start`), and then takes the census the engine
//! takes by family (`flow.census_start`): for each, every way the
//! folder does it today, the most called first, so that "encryption is
//! done four ways" is there to read. A family the packs once listed is
//! read now as its capability (`drift_flow::families`), and a
//! capability's name given to `--choose` is `--capability`.
//! Choosing one as the sanctioned way, with `--choose` or when asked at
//! a terminal, writes the assertion that the family is called only
//! there into `.drift/flow.toml` (by `flow.config_edit`, so what the
//! file says stays as it is written), and writes each call that breaks
//! it today into `.drift/accepted.toml`, so that the gate blocks only
//! what is new. Nothing else is written without a choice but that new
//! packages block (`[packages] unrecorded = "block"`, docs/flow.md, New
//! packages), which it writes unless the folder says otherwise or
//! `--unrecorded allow` is given.
//! And each directory kept for someone else's code that the folder
//! has today is listed in `ignore` ([`kept_for_others`]), so that the
//! exemption is one an owner seals (docs/gate.md, What a check leaves
//! out).

use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use drift_kernel::Engine;
use serde_json::{Value, json};

use crate::accepted::{self, ACCEPTED, Accepted};
use crate::check::{self, ASSERTIONS};
use crate::resources::{self, Asked};
use crate::{EXIT_BAD, EXIT_CLEAN};

/// Why each break of a new assertion is accepted.
pub const WHY: &str = "there before the assertion (gate init)";

/// What `drift gate init --help` says.
pub const USAGE: &str = "\
drift gate init: see how a folder does each thing today, and choose the
sanctioned way.

Usage: drift gate init [PATH] [options]

It leads with the capabilities the folder does (calling out over HTTP,
reading its configuration, encrypting, running programs), with how
many ways each is done; drift capabilities lists the ways, and
--capability makes one the only way.

Then it lists the same by the families older assertions name: cipher
(the capability encryption), password-hash and hash (hashing, by a
key derivation or a digest), token (signing), random, sql-connect
(database), http-client (http), subprocess, deserialize (still a
mark the packs ship), and the folder's own marks. Each way is a
function that does it, the most called first. Choosing one writes the
assertion that the family is called only there into .drift/flow.toml
(calls = KIND, held as its capability), and accepts the calls that
break it today in .drift/accepted.toml, so that only a new one
blocks. At a terminal it asks; no assertion is written without a choice.

It also writes [packages] unrecorded = \"block\" to .drift/flow.toml,
unless the folder says otherwise: a commit that adds a dependency
.drift/effects.lock does not record is refused at its line of the
manifest. Record what the manifests list with drift capabilities sync
(and drift capabilities record NAME --none for one installed nowhere).

And [check] unread = \"block\", unless the folder says otherwise: a
commit that adds or changes a file of a language drift reads that it
cannot read (not UTF-8, over 2 MB) is refused; what is there today is
left alone (docs/gate.md, What a check does not read).

And [packages] imports = \"recorded\", unless the folder says
otherwise: the folder's own code may not import a package the lock
does not record; nor, outside the places of a capability's one way, a
package the lock records only in them. A package used in one file
that is no one way's place may still be imported elsewhere: --imports
places holds that one to its file too. A package imported today that
is installed nowhere drift looks is accepted as it stands
(.drift/accepted.toml): only one a commit adds blocks. Where a held
package is imported is written to the lock by drift capabilities sync
(imported_in), and sealed with it (docs/capabilities.md, Imports of a
package).

And it lists in ignore each directory called node_modules, vendor,
third_party or thirdparty the folder has today (\"vendor/**\"), so that
what is left out as someone else's code is what an owner sealed: a
directory of such a name made later is held wherever the folder's own
code reaches it (docs/gate.md, What a check leaves out).

  --choose KIND=PLACE   the sanctioned way of a family: a function as
                        listed (cipher=app/security/crypto.py::seal),
                        or a file or glob of files; several places with
                        commas between; may be given more than once.
                        A capability's name (encryption=...) is
                        --capability
  --freeze CAP=FILE::FUNCTION
                        keep existing resolved calls to a legacy helper
                        and refuse new ones. Repeat for more helpers.
  --capability CAP=PLACE
                        the one way of a capability (http=app/net/client.py::request),
                        as drift capabilities choose makes it; may be
                        given more than once
  --unrecorded block|allow
                        whether a dependency the lock does not record
                        blocks a commit (default: block, unless the
                        folder says)
  --unread block|say    whether a file drift cannot read, added or
                        changed by a commit, blocks it (default: block,
                        unless the folder says)
  --imports places|recorded|allow
                        what is held of where the folder's own code
                        imports a package (default: recorded, unless
                        the folder says): places also holds a package
                        recorded in one file to that file; allow holds
                        nothing
  --dry-run             write nothing; show what would be written
                        Capability choices baseline confirmed exceptions
                        by file from the Git index. Repeating a choice
                        retires cleaned files without adding exceptions.
  --all                 list every way (the first 10 of a family are)
  --json                the census, and what was chosen, as JSON
  --packs DIR           the language packs (or DRIFT_PACKS)
  --grammars DIR        their built grammars (or DRIFT_GRAMMARS)
  -h, --help            this

Exit status: 0 done; 2 the folder or what was asked cannot be read, or
a choice names a place that makes no such call.
";

/// How many ways of a family are listed without `--all`.
const MOST_WAYS: usize = 10;

/// What was asked.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// The folder, as given.
    pub path: Option<PathBuf>,
    /// `--choose`: a family, and the places its calls may be made.
    pub choose: Vec<(String, Vec<String>)>,
    /// `--capability`: a capability, and its one way.
    pub capabilities: Vec<(String, Vec<String>)>,
    /// Legacy helpers whose existing callers the owner reviewed.
    pub freeze: std::collections::BTreeMap<String, Vec<String>>,
    /// `--unrecorded`: whether a dependency the lock does not record
    /// blocks (true), or not; None, as the folder says, else it does.
    pub unrecorded: Option<bool>,
    /// `--unread`: whether a file drift cannot read that a commit adds
    /// or changes blocks (true), or is only said; None, as the folder
    /// says, else it blocks.
    pub unread: Option<bool>,
    /// `--imports`: what is held of where the folder's own code
    /// imports a package; None, as the folder says, else `recorded`.
    pub imports: Option<drift_flow::Imports>,
    /// `--dry-run`.
    pub dry_run: bool,
    /// `--all`.
    pub all: bool,
    /// `--json`.
    pub json: bool,
    /// `--packs` and `--grammars`.
    pub resources: Asked,
    /// `--help`.
    pub help: bool,
}

impl Options {
    /// Reads `args`, with `gate init` left out.
    ///
    /// # Errors
    ///
    /// What is wrong with them, for a person.
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let mut value = |name: &str| {
                args.next()
                    .cloned()
                    .ok_or_else(|| format!("{name} needs a value"))
            };
            match arg.as_str() {
                "-h" | "--help" => options.help = true,
                "--dry-run" | "-n" => options.dry_run = true,
                "--unrecorded" => {
                    options.unrecorded = match value("--unrecorded")?.as_str() {
                        "block" => Some(true),
                        "allow" => Some(false),
                        other => {
                            return Err(format!("--unrecorded is block or allow, not {other:?}"));
                        }
                    };
                }
                "--unread" => {
                    options.unread = match value("--unread")?.as_str() {
                        "block" => Some(true),
                        "say" => Some(false),
                        other => {
                            return Err(format!("--unread is block or say, not {other:?}"));
                        }
                    };
                }
                "--imports" => {
                    let said = value("--imports")?;
                    options.imports = Some(drift_flow::Imports::of(&said).ok_or_else(|| {
                        format!("--imports is places, recorded or allow, not {said:?}")
                    })?);
                }
                "--all" => options.all = true,
                "--json" => options.json = true,
                "--packs" => options.resources.packs = Some(value("--packs")?.into()),
                "--grammars" => options.resources.grammars = Some(value("--grammars")?.into()),
                "--choose" => options.chosen(&value("--choose")?)?,
                "--freeze" => {
                    let (name, helper) = crate::capabilities::freeze_option(&value("--freeze")?)?;
                    options.freeze.entry(name).or_default().push(helper);
                }
                "--capability" => {
                    let said = value("--capability")?;
                    let (capability, places) = said
                        .split_once('=')
                        .map(|(capability, places)| {
                            let places: Vec<String> = places
                                .split(',')
                                .map(|place| place.trim().to_string())
                                .filter(|place| !place.is_empty())
                                .collect();
                            (capability.trim().to_string(), places)
                        })
                        .filter(|(capability, places)| !capability.is_empty() && !places.is_empty())
                        .ok_or_else(|| {
                            format!(
                                "--capability is CAP=PLACE, as http=app/net/client.py::request, \
                                 not {said:?}"
                            )
                        })?;
                    options.capabilities.push((capability, places));
                }
                other if other.starts_with("--choose=") => {
                    options.chosen(&other["--choose=".len()..])?;
                }
                other if other.starts_with('-') && other != "-" => {
                    return Err(format!("{other} is not an option of drift gate init"));
                }
                path => {
                    if options.path.is_some() {
                        return Err("drift gate init takes one folder".into());
                    }
                    options.path = Some(path.into());
                }
            }
        }
        Ok(options)
    }

    /// Takes one `--choose`: `KIND=PLACE[,PLACE]`.
    fn chosen(&mut self, said: &str) -> Result<(), String> {
        let wrong = || {
            format!("--choose is KIND=PLACE, as cipher=app/security/crypto.py::seal, not {said:?}")
        };
        let (kind, places) = said.split_once('=').ok_or_else(wrong)?;
        let kind = kind.trim();
        let places: Vec<String> = places
            .split(',')
            .map(|place| place.trim().to_string())
            .filter(|place| !place.is_empty())
            .collect();
        if kind.is_empty() || places.is_empty() {
            return Err(wrong());
        }
        self.choose_places(kind, places);
        Ok(())
    }

    fn choose_places(&mut self, kind: &str, places: Vec<String>) {
        match self.choose.iter_mut().find(|(had, _)| had == kind) {
            Some((_, had)) => had.extend(places),
            None => self.choose.push((kind.to_string(), places)),
        }
    }
}

pub(crate) fn run(engine: &mut Engine, name: &str, args: Value) -> Result<Value, String> {
    engine
        .run(name, args)
        .map_err(|error| format!("{name}: {}", error.message))
}

fn word(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}

fn each(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// `count` of a thing, said: "1 way", "4 ways".
fn counted(count: u64, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// The ways of `family` that are listed.
fn listed(family: &Value, all: bool) -> &[Value] {
    let ways = each(&family["ways"]);
    if all {
        ways
    } else {
        &ways[..ways.len().min(MOST_WAYS)]
    }
}

/// What a call is of, to show: with what it is sent to where the
/// engine says that (`shown`), else as it is written (`callee`).
fn shown(call: &Value) -> &str {
    match word(&call["shown"]) {
        "" => word(&call["callee"]),
        shown => shown,
    }
}

/// What a way calls, on its line: for a wrapper each thing once, for a
/// direct use each call with its line.
fn calls_said(way: &Value) -> String {
    let direct = each(&way["direct"]);
    let wrapper = way["kind"] == "wrapper";
    let mut said: Vec<String> = Vec::new();
    for call in direct {
        let one = if wrapper {
            shown(call).to_string()
        } else {
            format!(
                "{} (line {})",
                shown(call),
                call["at"]["line"].as_u64().unwrap_or(0) + 1
            )
        };
        if !said.contains(&one) {
            said.push(one);
        }
    }
    let more = said.len().saturating_sub(3);
    said.truncate(3);
    let mut said = said.join(", ");
    if more > 0 {
        let _ = write!(said, ", and {more} more");
    }
    said
}

/// How a way is named on its line.
fn way_said(way: &Value) -> String {
    if way["function"].is_null() {
        format!("{} (top level)", word(&way["file"]))
    } else {
        word(&way["place"]).to_string()
    }
}

/// The census as a person reads it at a glance.
#[must_use]
pub fn census_text(folder: &str, census: &Value, all: bool) -> String {
    let mut out = census_head(folder, census);
    out.push_str(&families_text(census, all));
    out
}

/// What `drift gate init` prints before anything is chosen: the
/// census's first line, the capabilities the folder does, and then the
/// families as older assertions name them, each read now as its
/// capability.
#[must_use]
pub fn init_text(folder: &str, census: &Value, capabilities: &Value, all: bool) -> String {
    let mut out = census_head(folder, census);
    out.push_str(&capabilities_text(capabilities));
    let families = families_text(census, all);
    if !each(&census["families"]).is_empty() {
        let _ = write!(
            out,
            "\nBy the families older assertions name, each read now as its capability ({}); \
             --choose KIND=PLACE writes calls = KIND:\n",
            drift_flow::families::RETIRED
                .iter()
                .map(|family| format!("{} is {}", family.kind, family.capability))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    out.push_str(&families);
    out
}

/// The census's first line: the folder, and how many files were read.
fn census_head(folder: &str, census: &Value) -> String {
    let mut out = String::new();
    let left_out = census["tests_left_out"].as_u64().unwrap_or(0);
    let _ = write!(
        out,
        "drift gate init: how {folder} does each thing today ({} read",
        counted(census["files"].as_u64().unwrap_or(0), "file", "files")
    );
    if left_out > 0 {
        let _ = write!(
            out,
            ", {} left out",
            counted(left_out, "test file", "test files")
        );
    }
    out.push_str(").\n");
    out
}

/// Each family of the census with its ways, the first few unless
/// `all`.
fn families_text(census: &Value, all: bool) -> String {
    let mut out = String::new();
    let families = each(&census["families"]);
    if families.is_empty() {
        out.push_str(
            "\nNothing here does what a family is (cipher, password-hash, hash, token, random, \
             sql-connect, http-client, subprocess, deserialize) or calls a mark of the folder's \
             own.\n",
        );
        return out;
    }
    for family in families {
        let ways = each(&family["ways"]);
        let _ = writeln!(
            out,
            "\n{} ({}): {}, {}",
            word(&family["title"]),
            word(&family["kind"]),
            counted(ways.len() as u64, "way", "ways"),
            counted(family["uses"].as_u64().unwrap_or(0), "use", "uses"),
        );
        let shown = listed(family, all);
        let rows: Vec<(String, String, String)> = shown
            .iter()
            .map(|way| {
                let callers = way["callers"].as_u64().unwrap_or(0);
                let unsure = way["unsure"].as_u64().unwrap_or(0);
                let called = if way["kind"] == "wrapper" {
                    let mut said = counted(callers, "caller", "callers");
                    if unsure > 0 {
                        let _ = write!(said, " ({unsure} not sure)");
                    }
                    said
                } else {
                    "direct".to_string()
                };
                (way_said(way), called, calls_said(way))
            })
            .collect();
        let wide = |of: fn(&(String, String, String)) -> &String| {
            rows.iter()
                .map(|row| of(row).chars().count())
                .max()
                .unwrap_or(0)
        };
        let (place, called) = (wide(|row| &row.0), wide(|row| &row.1));
        for (index, (where_, how, what)) in rows.iter().enumerate() {
            let _ = writeln!(
                out,
                "  {:>2}. {where_:<place$}   {how:<called$}   {what}",
                index + 1
            );
        }
        if shown.len() < ways.len() {
            let _ = writeln!(
                out,
                "      and {} more (--all lists them)",
                ways.len() - shown.len()
            );
        }
    }
    out
}

/// The capabilities the folder does, a line each, the quiet ones left
/// out: how many ways, and where to go on.
#[must_use]
pub fn capabilities_text(found: &Value) -> String {
    let shown: Vec<&Value> = each(&found["capabilities"])
        .iter()
        .filter(|one| one["quiet"] != json!(true))
        .collect();
    if shown.is_empty() {
        return String::new();
    }
    let mut out = String::from("\nCapabilities (drift capabilities lists their ways):\n");
    for one in shown {
        let _ = writeln!(
            out,
            "  {} ({}): {}, in {}",
            word(&one["title"]),
            word(&one["name"]),
            counted(one["ways_total"].as_u64().unwrap_or(0), "way", "ways"),
            counted(one["files"].as_u64().unwrap_or(0), "file", "files"),
        );
    }
    out.push_str(
        "  To make one way the only way: drift gate init --capability CAP=PLACE, or drift \
         capabilities choose CAP=PLACE\n",
    );
    out
}

/// Asks, for each family done more than one way, which is the
/// sanctioned one: a number of the list, a number and `f` for that
/// way's whole file, or nothing to skip.
///
/// # Errors
///
/// When what is asked cannot be written or the answer read.
pub fn ask(
    census: &Value,
    all: bool,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> std::io::Result<Vec<(String, Vec<String>)>> {
    let mut chosen = Vec::new();
    for family in each(&census["families"]) {
        let ways = listed(family, all);
        if each(&family["ways"]).len() < 2 {
            continue;
        }
        loop {
            write!(
                out,
                "\n{} ({}) is done {}. Which is the sanctioned one? \
                 [1-{}, a number and f for its whole file, Enter to skip] ",
                word(&family["title"]),
                word(&family["kind"]),
                counted(each(&family["ways"]).len() as u64, "way", "ways"),
                ways.len()
            )?;
            out.flush()?;
            let mut line = String::new();
            if input.read_line(&mut line)? == 0 {
                return Ok(chosen);
            }
            let answer = line.trim().to_lowercase();
            if answer.is_empty() || answer == "s" || answer == "skip" {
                break;
            }
            let (number, file) = match answer.strip_suffix('f') {
                Some(number) => (number.trim(), true),
                None => (answer.as_str(), false),
            };
            let way = number
                .parse::<usize>()
                .ok()
                .and_then(|number| number.checked_sub(1))
                .and_then(|index| ways.get(index));
            let Some(way) = way else {
                writeln!(out, "That is not one of them.")?;
                continue;
            };
            let place = if file { &way["file"] } else { &way["place"] };
            chosen.push((
                word(&family["kind"]).to_string(),
                vec![word(place).to_string()],
            ));
            break;
        }
    }
    Ok(chosen)
}

/// Days since 1970-01-01 as a date of the calendar.
fn date(days: u64) -> (u64, u64, u64) {
    // Howard Hinnant's civil_from_days, for days that are not before 1970.
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

/// `seconds` since 1970 as RFC 3339, in UTC.
fn rfc3339(seconds: u64) -> String {
    let (year, month, day) = date(seconds / 86_400);
    let of_day = seconds % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        of_day / 3600,
        of_day % 3600 / 60,
        of_day % 60
    )
}

/// The imports that stand where a folder comes to hold its imports
/// (`[packages] imports`, written just now): each package the folder's
/// own code imports that `drift capabilities sync` would not record
/// (it is in no lock, and the lock as it would be written now has no
/// entry of it: installed nowhere drift looks), as the entry
/// that accepts it. Once a package, as the check breaks once a package;
/// a package that is installed is left for the lock to record.
fn imports_standing(
    engine: &mut Engine,
    workspace: u64,
    by: &str,
    at: &str,
) -> Result<Vec<Accepted>, String> {
    let check = run(engine, "arch.start", json!({"workspace": workspace}))?["check"]
        .as_u64()
        .ok_or("arch.start gave no check")?;
    run(engine, "arch.wait", json!({"check": check}))?;
    let checked = run(engine, "arch.poll", json!({"check": check}))?;
    let standing: Vec<&Value> = each(&checked["broken"])
        .iter()
        .filter(|broken| {
            broken["package"]["import"] == json!("unrecorded") && broken["accepted"] != json!(true)
        })
        .collect();
    if standing.is_empty() {
        return Ok(Vec::new());
    }
    // What the lock would say, were it written now: nothing is.
    let read = run(
        engine,
        "flow.packages_start",
        json!({"workspace": workspace, "recording": true}),
    )?["packages"]
        .as_u64()
        .ok_or("flow.packages_start gave no read")?;
    run(engine, "flow.packages_wait", json!({"packages": read}))?;
    let would = run(
        engine,
        "flow.lock_write",
        json!({"workspace": workspace, "packages": read, "dry_run": true}),
    )?;
    // Not by the list of what is installed nowhere (`unknown`), which
    // is of the packages the folder's calls are followed into: one
    // taken in by its name where it is used is in neither.
    let recorded: Vec<&str> = each(&would["changes"]["packages_added"])
        .iter()
        .map(word)
        .collect();
    Ok(standing
        .into_iter()
        .filter(|broken| !recorded.contains(&word(&broken["package"]["name"])))
        .map(|broken| Accepted {
            fingerprint: word(&broken["fingerprint"]).to_string(),
            requirement: Some(word(&broken["requirement"]).to_string()),
            by: Some(by.to_string()),
            at: Some(at.to_string()),
            why: Some(format!(
                "imports {}, there before the folder held its imports (gate init)",
                word(&broken["package"]["name"])
            )),
            place: Some(format!(
                "{}:{}",
                word(&broken["file"]),
                broken["at"]["line"].as_u64().unwrap_or(0) + 1
            )),
        })
        .collect())
}

/// Who accepts: git's `user.name` in the folder, else who git is told
/// the author is, else who is logged in.
pub(crate) fn who(folder: &Path) -> String {
    let named = drift_git::Git::find(&[])
        .and_then(|git| git.run(folder, &["config", "user.name"]).ok())
        .map(|printed| String::from_utf8_lossy(&printed).trim().to_string())
        .filter(|name| !name.is_empty());
    named
        .or_else(|| {
            ["GIT_AUTHOR_NAME", "USER", "LOGNAME"]
                .iter()
                .filter_map(|name| std::env::var(name).ok())
                .map(|name| name.trim().to_string())
                .find(|name| !name.is_empty())
        })
        .unwrap_or_else(|| "unknown".to_string())
}

/// What choosing wrote, or would write, as a person reads it.
fn proposal_text(proposal: &Value, dry_run: bool) -> String {
    let mut out = String::new();
    let requirement = &proposal["requirement"];
    let places: Vec<&str> = each(&requirement["only_in"]).iter().map(word).collect();
    let _ = writeln!(
        out,
        "\n{}: {} is called only in {}",
        word(&requirement["name"]),
        word(&proposal["kind"]),
        places.join(" and ")
    );
    let _ = writeln!(out, "  Its message: {}", word(&requirement["message"]));
    for name in each(&proposal["already"]) {
        let _ = writeln!(
            out,
            "  Note: the requirement \"{}\" is already about these calls, and stays.",
            word(name)
        );
    }
    let _ = writeln!(
        out,
        "  {} {ASSERTIONS}:",
        if dry_run {
            "Would be written to"
        } else {
            "Written to"
        }
    );
    for line in word(&proposal["written"]).trim().lines() {
        let _ = writeln!(out, "    {line}");
    }
    let breaks = each(&proposal["breaks"]);
    if breaks.is_empty() {
        out.push_str("  Nothing breaks it today.\n");
        return out;
    }
    let _ = writeln!(
        out,
        "  {} it today, {} in {ACCEPTED} as debt to pay down:",
        if breaks.len() == 1 {
            "1 call breaks".to_string()
        } else {
            format!("{} calls break", breaks.len())
        },
        if dry_run {
            "to be accepted"
        } else {
            "accepted"
        },
    );
    for broken in breaks {
        let within = match broken["function"].as_str() {
            Some(name) if !name.is_empty() => format!(" in {name}"),
            _ => String::new(),
        };
        let _ = writeln!(
            out,
            "    {}:{}  {}{within}  {}",
            word(&broken["file"]),
            broken["at"]["line"].as_u64().unwrap_or(0) + 1,
            shown(broken),
            word(&broken["fingerprint"]),
        );
    }
    out
}

/// How deep a directory kept for someone else's code is looked for.
const DEEPEST_KEPT: usize = 6;

/// The directories of the folder that are called what someone else's
/// code is kept in (`drift_flow::KEPT_FOR_OTHERS`: `vendor`,
/// `node_modules`, `third_party`, `thirdparty`) and hold a file git
/// tracks, or would (not ignored); in a folder git does not have,
/// any file. Each as `ignore` lists one (`app/vendor/**`), the
/// outermost only, less those the folder's rules already list or say
/// are its own.
fn kept_for_others(folder: &Path) -> Vec<String> {
    let project = fs::read_to_string(folder.join(ASSERTIONS))
        .ok()
        .and_then(|text| drift_flow::Project::parse(&text).ok());
    let left = drift_flow::Left::of(project.as_ref());
    let mut found: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut take = |path: &str| {
        let parts: Vec<&str> = path.split('/').collect();
        let Some(at) = parts[..parts.len().saturating_sub(1)]
            .iter()
            .position(|part| drift_flow::KEPT_FOR_OTHERS.contains(part))
        else {
            return;
        };
        if at >= DEEPEST_KEPT || left.listed(path) || left.says_own(path) {
            return;
        }
        found.insert(format!("{}/**", parts[..=at].join("/")));
    };
    let tracked = crate::git::Repo::discover(folder).and_then(|repo| {
        let top = fs::canonicalize(repo.root()).ok()?;
        let sub = folder
            .strip_prefix(&top)
            .ok()?
            .to_string_lossy()
            .into_owned();
        let printed = repo
            .git_raw(&[
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
                "--full-name",
                "--",
                if sub.is_empty() { "." } else { sub.as_str() },
            ])
            .ok()?;
        Some((sub, printed))
    });
    match tracked {
        Some((sub, printed)) => {
            for path in printed.split('\0').filter(|path| !path.is_empty()) {
                let inside = if sub.is_empty() {
                    Some(path)
                } else {
                    path.strip_prefix(sub.as_str())
                        .and_then(|rest| rest.strip_prefix('/'))
                };
                if let Some(inside) = inside {
                    take(inside);
                }
            }
        }
        None => {
            fn walk(top: &Path, dir: &Path, depth: usize, take: &mut dyn FnMut(&str)) {
                let Ok(entries) = fs::read_dir(dir) else {
                    return;
                };
                for entry in entries.flatten() {
                    let path = entry.path();
                    let name = entry.file_name();
                    if name == ".git" {
                        continue;
                    }
                    let Ok(inside) = path.strip_prefix(top) else {
                        continue;
                    };
                    let inside = inside.to_string_lossy().replace('\\', "/");
                    if path.is_dir() {
                        let kept = name
                            .to_str()
                            .is_some_and(|name| drift_flow::KEPT_FOR_OTHERS.contains(&name));
                        if kept {
                            // Any file under it will do.
                            take(&format!("{inside}/_"));
                        } else if depth < DEEPEST_KEPT {
                            walk(top, &path, depth + 1, take);
                        }
                    }
                }
            }
            walk(folder, folder, 0, &mut take);
        }
    }
    found.into_iter().collect()
}

/// `drift gate init` as `options` ask: what it prints, and its exit
/// status. At a terminal (`interactive`) a family done several ways is
/// asked about on `input`, and what was chosen is confirmed before it
/// is written.
///
/// # Errors
///
/// When the folder, the packs, or a choice cannot be read: exit 2.
pub fn run_init(
    options: &Options,
    interactive: bool,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Result<i32, String> {
    let said = |why: std::io::Error| format!("standard output: {why}");
    let folder = check::folder_of(&check::Options {
        path: options.path.clone(),
        ..check::Options::default()
    })
    .map_err(|why| why.0)?;
    crate::first_run::guard_init(&folder)?;
    let resources = resources::find(
        &options.resources,
        |name| std::env::var(name).ok(),
        std::env::current_exe().ok().as_deref(),
    );
    if let Some(missing) = resources.missing() {
        return Err(missing);
    }
    // What is accepted is read before anything is written: a file that
    // cannot be read is not written beside.
    let accepted_path = folder.join(ACCEPTED);
    let accepted_before = match fs::read_to_string(&accepted_path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(why) => return Err(format!("{ACCEPTED}: {why}")),
    };
    accepted::append(&accepted_before, &[]).map_err(|why| format!("{ACCEPTED}: {why}"))?;

    let mut engine = Engine::new();
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": resources.packs, "grammars": resources.grammars}),
    )
    .map_err(|why| format!("the language packs could not be read: {why}"))?;
    crate::drive::keep_findings(&mut engine);
    let workspace = run(&mut engine, "workspace.open", json!({"path": folder}))?["id"]
        .as_u64()
        .ok_or("workspace.open gave no folder")?;
    run(
        &mut engine,
        "workspace.wait",
        json!({"workspace": workspace}),
    )?;
    let id = run(
        &mut engine,
        "flow.census_start",
        json!({"workspace": workspace}),
    )?["census"]
        .as_u64()
        .ok_or("flow.census_start gave no census")?;
    run(&mut engine, "flow.census_wait", json!({"census": id}))?;
    let census = run(&mut engine, "flow.census_poll", json!({"census": id}))?;
    for problem in each(&census["problems"]) {
        let problem = word(problem);
        if problem.starts_with(ASSERTIONS) {
            return Err(problem.to_string());
        }
        eprintln!("drift gate init: warning: {problem}");
    }
    let folder_said = folder.to_string_lossy().into_owned();
    // Whether new packages block: as asked, else as the folder says,
    // else they do. Written where that is not what the folder says.
    let said_project = fs::read_to_string(folder.join(ASSERTIONS))
        .ok()
        .and_then(|text| drift_flow::Project::parse(&text).ok());
    let said_unrecorded = said_project
        .as_ref()
        .and_then(drift_flow::Project::unrecorded);
    // What is held of imports: as asked, else as the folder says, else
    // a package is held to where the lock records it. Written where
    // that is not what the folder says.
    let said_imports = said_project
        .as_ref()
        .and_then(drift_flow::Project::imports_said);
    let imports = options
        .imports
        .or(said_imports)
        .unwrap_or(drift_flow::Imports::Recorded);
    let imports_switch = (said_imports != Some(imports)
        && (imports.holds() || said_imports.is_some()))
    .then_some(imports);
    let unrecorded = options.unrecorded.or(said_unrecorded).unwrap_or(true);
    let switch = (said_unrecorded != Some(unrecorded) && (unrecorded || said_unrecorded.is_some()))
        .then_some(unrecorded);
    // Whether a file drift cannot read blocks the commit that adds or
    // changes it: as asked, else as the folder says, else it does.
    // Written where the folder says nothing and it is to block, or
    // where what was asked is not what the folder says.
    let said_now = fs::read_to_string(folder.join(ASSERTIONS))
        .ok()
        .and_then(|text| drift_flow::Project::parse(&text).ok());
    let said_unread = said_now.as_ref().and_then(|project| project.holds().unread);
    let unread = options.unread.or(said_unread).unwrap_or(true);
    // Only where the folder is held to something: a check of a folder
    // that asserts nothing reads nothing, and holds nothing by this.
    let held_to_something = unrecorded
        || !options.choose.is_empty()
        || !options.capabilities.is_empty()
        || said_now
            .as_ref()
            .is_some_and(|project| !project.requirements().is_empty());
    let unread_switch =
        (held_to_something && said_unread != Some(unread) && (unread || said_unread.is_some()))
            .then_some(unread);
    // The directories kept for someone else's code that the folder
    // has today, each listed in `ignore` so that the exemption is one
    // an owner seals: after this, only what is listed stays out of a
    // requirement over a capability whatever calls it.
    let kept = kept_for_others(&folder);
    // The capabilities, beside the families.
    let capable = run(
        &mut engine,
        "flow.capabilities_start",
        json!({"workspace": workspace}),
    )?["capabilities"]
        .as_u64()
        .ok_or("flow.capabilities_start gave no census")?;
    run(
        &mut engine,
        "flow.capabilities_wait",
        json!({"capabilities": capable}),
    )?;
    let capabilities = run(
        &mut engine,
        "flow.capabilities_poll",
        json!({"capabilities": capable, "limit": 1}),
    )?;
    if !options.json {
        write!(
            out,
            "{}",
            init_text(&folder_said, &census, &capabilities, options.all)
        )
        .map_err(said)?;
    }

    // A capability's name given to --choose is that capability's one
    // way (--capability); a family's kind, or a mark's, is an Only Here
    // of `calls`, as it always was, read now as its capability.
    let mut choose = Vec::new();
    let mut by_capability = options.capabilities.clone();
    for (kind, places) in &options.choose {
        let a_family = drift_flow::families::retired(kind).is_some()
            || each(&census["families"])
                .iter()
                .any(|family| word(&family["kind"]) == kind);
        let a_capability = each(&capabilities["capabilities"])
            .iter()
            .any(|one| word(&one["name"]) == kind);
        if !a_family && a_capability {
            by_capability.push((kind.clone(), places.clone()));
        } else {
            choose.push((kind.clone(), places.clone()));
        }
    }
    let asking =
        interactive && !options.json && options.choose.is_empty() && by_capability.is_empty();
    if asking {
        choose = ask(&census, options.all, input, out).map_err(said)?;
    }
    let mut proposals = Vec::new();
    for (kind, places) in &choose {
        let proposal = run(
            &mut engine,
            "flow.census_propose",
            json!({"census": id, "kind": kind, "places": places}),
        )
        .map_err(|why| format!("--choose {kind}: {why}"))?;
        if let Some(problem) = proposal["problem"].as_str() {
            return Err(problem.to_string());
        }
        proposals.push(proposal);
    }
    let mut chosen_capabilities = Vec::new();
    let mut choices = std::collections::BTreeMap::<String, Vec<String>>::new();
    for (name, places) in by_capability {
        choices.entry(name).or_default().extend(places);
    }
    if let Some(name) = options
        .freeze
        .keys()
        .find(|name| !choices.contains_key(*name))
    {
        return Err(format!("--freeze needs a choice for {name}"));
    }
    let indexed = if choices.is_empty() {
        None
    } else {
        crate::baseline::indexed(&mut engine, &folder)?
    };
    let census_id = indexed.as_ref().map_or(capable, |snapshot| snapshot.census);
    let mut baseline = accepted_before.clone();
    let by = who(&folder);
    for (capability, places) in &choices {
        let args = json!({"capabilities":census_id,"capability":capability,"sanctioned":places,
            "freeze":options.freeze.get(capability).cloned().unwrap_or_default()});
        let mut answer = run(&mut engine, "flow.capabilities_propose", args)
            .map_err(|why| format!("--capability {capability}: {why}"))?;
        answer["path"] = json!(folder.join(ASSERTIONS));
        let plan = crate::baseline::Plan::new(&answer, &baseline, &by)?;
        answer["baseline"] = plan.diff();
        if !options.json {
            write!(
                out,
                "{}",
                crate::capabilities::legacy_preview(&answer, options.dry_run)
            )
            .map_err(said)?;

            writeln!(
                out,
                "\n{capability} implementation baseline (+ added, - removed)"
            )
            .map_err(said)?;
            for file in plan.added.keys() {
                writeln!(out, "  + {file}").map_err(said)?;
            }
            for file in plan.removed.keys() {
                writeln!(out, "  - {file}").map_err(said)?;
            }
            if plan.added.is_empty() && plan.removed.is_empty() {
                writeln!(out, "  unchanged").map_err(said)?;
            }
        }
        answer["accepted"] = json!(plan.added.values().collect::<Vec<_>>());
        baseline = plan.apply(baseline)?;
        chosen_capabilities.push(answer);
    }
    if !options.json {
        out.flush().map_err(said)?;
    }
    for ((capability, places), answer) in choices.iter().zip(&mut chosen_capabilities) {
        if !options.dry_run {
            let promoted = run(
                &mut engine,
                "flow.capabilities_promote",
                json!({"capabilities":census_id,"capability":capability,"sanctioned":places,"accept":false,"freeze":options.freeze.get(capability).cloned().unwrap_or_default()}),
            )?;
            answer["wrote"] = promoted["wrote"].clone();
            answer["wrote"]["accepted"] = json!(each(&answer["accepted"]).len());
            answer["waits_for_seal"] = json!(folder.join(crate::owners::OWNERS).is_file());
        }
        if !options.json {
            write!(
                out,
                "\n{}: {} ({}) only in {}; {} today, {} drift is not sure of{}\n",
                word(&answer["requirement"]["name"]),
                word(&answer["title"]),
                capability,
                each(&answer["requirement"]["only_in"])
                    .iter()
                    .map(word)
                    .collect::<Vec<_>>()
                    .join(" and "),
                counted(
                    each(&answer["blocking"]).len() as u64,
                    "call breaks it",
                    "calls break it"
                ),
                each(&answer["not_sure"]).len(),
                if options.dry_run {
                    " (nothing written)"
                } else if answer["already"].is_null() {
                    ": written, and accepted as debt"
                } else {
                    ": existing rule, no new file exceptions"
                }
            )
            .map_err(said)?;
        }
    }
    let baseline_written = !options.dry_run && baseline != accepted_before;
    if !options.dry_run
        && let Some(snapshot) = &indexed
    {
        snapshot.persist(&folder, &baseline, &accepted_before)?;
    } else if baseline_written {
        fs::write(&accepted_path, baseline).map_err(|why| format!("{ACCEPTED}: {why}"))?;
    }
    let mut write_it = !options.dry_run && !proposals.is_empty();
    if !options.json {
        for proposal in &proposals {
            write!(out, "{}", proposal_text(proposal, !write_it || asking)).map_err(said)?;
        }
        if asking && write_it {
            write!(out, "\nWrite this? [y/N] ").map_err(said)?;
            out.flush().map_err(said)?;
            let mut line = String::new();
            let _ = input.read_line(&mut line);
            write_it = matches!(line.trim().to_lowercase().as_str(), "y" | "yes");
        }
    }

    // What is accepted: each break of each new assertion, once.
    let at = rfc3339(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs()),
    );
    let debt: Vec<Accepted> = proposals
        .iter()
        .flat_map(|proposal| each(&proposal["breaks"]))
        .map(|broken| Accepted {
            fingerprint: word(&broken["fingerprint"]).to_string(),
            requirement: Some(word(&broken["requirement"]).to_string()),
            by: Some(by.clone()),
            at: Some(at.clone()),
            why: Some(WHY.to_string()),
            place: Some(format!(
                "{}:{}",
                word(&broken["file"]),
                broken["at"]["line"].as_u64().unwrap_or(0) + 1
            )),
        })
        .collect();
    let accepted_after =
        accepted::append(&accepted_before, &debt).map_err(|why| format!("{ACCEPTED}: {why}"))?;
    let switch_written = switch.is_some() && !options.dry_run;
    let imports_written = imports_switch.is_some() && !options.dry_run;
    let mut edits: Vec<Value> = Vec::new();
    if write_it {
        edits.extend(
            proposals
                .iter()
                .flat_map(|proposal| each(&proposal["edits"]).iter().cloned()),
        );
    }
    if let (Some(block), true) = (switch, switch_written) {
        edits.push(json!({"op": "unrecorded", "block": block}));
    }
    if let (Some(hold), true) = (imports_switch, imports_written) {
        edits.push(json!({"op": "imports", "hold": hold.word()}));
    }
    let unread_written = unread_switch.is_some() && !options.dry_run;
    if let (Some(block), true) = (unread_switch, unread_written) {
        edits.push(json!({"op": "check", "key": "unread", "block": block}));
    }
    let kept_written = !kept.is_empty() && !options.dry_run;
    if kept_written {
        edits.extend(
            kept.iter()
                .map(|path| json!({"op": "ignore", "path": path})),
        );
    }
    if !edits.is_empty() {
        run(
            &mut engine,
            "flow.config_edit",
            json!({"workspace": workspace, "edits": edits}),
        )?;
    }
    // What is accepted is added to the file as it is now, not as it
    // was read before writing the file baseline above.
    let accept = |entries: &[Accepted]| -> Result<(), String> {
        let had = match fs::read_to_string(&accepted_path) {
            Ok(text) => text,
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(why) => return Err(format!("{ACCEPTED}: {why}")),
        };
        let with = accepted::append(&had, entries).map_err(|why| format!("{ACCEPTED}: {why}"))?;
        if with != had {
            if let Some(parent) = accepted_path.parent() {
                fs::create_dir_all(parent).map_err(|why| format!("{ACCEPTED}: {why}"))?;
            }
            fs::write(&accepted_path, with).map_err(|why| format!("{ACCEPTED}: {why}"))?;
        }
        Ok(())
    };
    if write_it && accepted_after != accepted_before {
        accept(&debt)?;
    }
    // Where this wrote that the folder holds its imports: what is
    // imported today that the lock will not record stands, accepted as
    // the breaks of a new assertion are. Worked out as the check works
    // it out, now that the rule is written.
    let imports_debt = if imports_written && imports.holds() {
        imports_standing(&mut engine, workspace, &by, &at)?
    } else {
        Vec::new()
    };
    if !imports_debt.is_empty() {
        accept(&imports_debt)?;
    }

    // Whether the folder's assertions are sealed: what was written
    // then waits for an owner's seal.
    let sealing = folder.join(crate::owners::OWNERS).is_file();
    if options.json {
        let report = json!({
            "schema": 1,
            "drift": drift_kernel::version(),
            "folder": folder_said,
            "files": census["files"],
            "tests_left_out": census["tests_left_out"],
            "families": census["families"],
            "proposals": proposals,
            "capabilities": each(&capabilities["capabilities"])
                .iter()
                .map(|one| json!({
                    "name": one["name"],
                    "title": one["title"],
                    "quiet": one["quiet"],
                    "ways": one["ways_total"],
                    "sure": one["ways_sure"],
                    "files": one["files"],
                }))
                .collect::<Vec<_>>(),
            "capabilities_chosen": chosen_capabilities,
            "accepted": debt,
            "dry_run": options.dry_run,
            "written": write_it || baseline_written || chosen_capabilities.iter().any(|answer| answer["wrote"]["flow"]==true || answer["wrote"]["lock"]==true),
            "new_packages": if unrecorded { "block" } else { "allow" },
            "new_packages_written": switch_written,
            "unread": if unread { "block" } else { "say" },
            "unread_written": unread_written,
            "imports": imports.word(),
            "imports_written": imports_written,
            "imports_accepted": imports_debt,
            "ignore": kept,
            "ignore_written": kept_written,
            "waits_for_seal": ((write_it && !proposals.is_empty())
                || baseline_written
                || chosen_capabilities.iter().any(|answer| answer["wrote"]["flow"]==true || answer["wrote"]["lock"]==true)
                || switch_written
                || imports_written
                || unread_written
                || kept_written)
                && sealing,
        });
        let text = serde_json::to_string_pretty(&report).unwrap_or_default();
        writeln!(out, "{text}").map_err(said)?;
        return Ok(EXIT_CLEAN);
    }
    let last = if proposals.is_empty() && !chosen_capabilities.is_empty() {
        if options.dry_run {
            "Nothing was written (--dry-run).".to_string()
        } else {
            format!(
                "drift gate init: wrote the one way of {} to {ASSERTIONS}, and reviewed its file \
                 baseline. Commit the changes in .drift.",
                counted(
                    chosen_capabilities.len() as u64,
                    "capability",
                    "capabilities"
                )
            )
        }
    } else if proposals.is_empty() {
        let nothing = if switch_written || imports_written {
            "No sanctioned way was chosen."
        } else {
            "Nothing was written."
        };
        let example = each(&census["families"])
            .iter()
            .find(|family| each(&family["ways"]).len() > 1)
            .or_else(|| each(&census["families"]).first())
            .map(|family| {
                format!(
                    "{}={}",
                    word(&family["kind"]),
                    word(&family["ways"][0]["place"])
                )
            });
        match example {
            None => nothing.to_string(),
            Some(example) => format!(
                "{nothing} To make one the sanctioned way: drift gate init --choose {example}"
            ),
        }
    } else if write_it {
        format!(
            "drift gate init: wrote {} to {ASSERTIONS} and accepted {} in {ACCEPTED}. Only a \
             new call blocks now; commit both files.",
            counted(proposals.len() as u64, "assertion", "assertions"),
            counted(debt.len() as u64, "break", "breaks"),
        )
    } else if options.dry_run {
        "Nothing was written (--dry-run).".to_string()
    } else {
        "Nothing was written.".to_string()
    };
    if let Some(block) = switch {
        let setting = if block { "block" } else { "allow" };
        if switch_written && block {
            writeln!(
                out,
                "\ndrift gate init: wrote [packages] unrecorded = \"block\" to {ASSERTIONS}: a \
                 commit that adds a dependency {} does not record is refused at its line. \
                 Record what the manifests list now: drift capabilities sync (and drift \
                 capabilities record NAME --none for one installed nowhere).",
                drift_flow::LOCK
            )
            .map_err(said)?;
        } else if switch_written {
            writeln!(
                out,
                "\ndrift gate init: wrote [packages] unrecorded = \"allow\" to {ASSERTIONS}: a \
                 dependency the lock does not record blocks nothing."
            )
            .map_err(said)?;
        } else {
            writeln!(
                out,
                "\nWould be written to {ASSERTIONS}: [packages] unrecorded = \"{setting}\""
            )
            .map_err(said)?;
        }
    }
    if let Some(block) = unread_switch {
        if unread_written && block {
            writeln!(
                out,
                "\ndrift gate init: wrote [check] unread = \"block\" to {ASSERTIONS}: a commit \
                 that adds or changes a file of a language drift reads, and that it cannot read \
                 (not UTF-8, over 2 MB), is refused. What is there today is left alone; an owner \
                 lists a file that need not be read under ignore."
            )
            .map_err(said)?;
        } else if unread_written {
            writeln!(
                out,
                "\ndrift gate init: took [check] unread out of {ASSERTIONS}: a file drift cannot \
                 read is said, and blocks nothing."
            )
            .map_err(said)?;
        } else {
            writeln!(
                out,
                "\nWould be written to {ASSERTIONS}: [check] unread = \"{}\"",
                if block { "block" } else { "say" }
            )
            .map_err(said)?;
        }
    }
    if let Some(hold) = imports_switch {
        if !imports_written {
            writeln!(
                out,
                "\nWould be written to {ASSERTIONS}: [packages] imports = \"{}\"",
                hold.word()
            )
            .map_err(said)?;
        } else if hold.holds() {
            writeln!(
                out,
                "\ndrift gate init: wrote [packages] imports = \"{}\" to {ASSERTIONS}: a commit \
                 whose code imports a package {} does not record is refused at the import, and \
                 so is one that imports a package the lock records only in the places of a \
                 capability's one way{}. What is imported today stands. Record where each \
                 package is imported: drift capabilities sync.",
                hold.word(),
                drift_flow::LOCK,
                if hold == drift_flow::Imports::Places {
                    ", or in one file, anywhere else"
                } else {
                    " outside them"
                }
            )
            .map_err(said)?;
            if !imports_debt.is_empty() {
                writeln!(
                    out,
                    "Accepted in {ACCEPTED}, as they stand: {} imported today and installed nowhere \
                     drift looks, which the lock will not record. Only a package a commit adds \
                     blocks.",
                    counted(imports_debt.len() as u64, "package", "packages")
                )
                .map_err(said)?;
                for one in &imports_debt {
                    writeln!(
                        out,
                        "  {} {}",
                        one.place.as_deref().unwrap_or_default(),
                        one.why.as_deref().unwrap_or_default()
                    )
                    .map_err(said)?;
                }
            }
        } else {
            writeln!(
                out,
                "\ndrift gate init: took [packages] imports out of {ASSERTIONS}: where a package \
                 is imported blocks nothing."
            )
            .map_err(said)?;
        }
    }
    if !kept.is_empty() {
        writeln!(
            out,
            "\n{} ignore = [{}]: someone else's code kept in the folder today. What is listed \
             stays out of every requirement over a capability whatever calls it; a directory \
             of such a name that is not listed is held wherever the folder's own code reaches \
             it (docs/gate.md, What a check leaves out).",
            if kept_written {
                format!("drift gate init: wrote to {ASSERTIONS}:")
            } else {
                format!("Would be written to {ASSERTIONS}:")
            },
            kept.iter()
                .map(|path| format!("\"{path}\""))
                .collect::<Vec<_>>()
                .join(", ")
        )
        .map_err(said)?;
    }
    writeln!(out, "\n{last}").map_err(said)?;
    if (write_it && !proposals.is_empty())
        || switch_written
        || imports_written
        || unread_written
        || kept_written
    {
        // What is next: the change counts once sealed, where the
        // folder's assertions are; and it is held where the gate is in.
        if sealing {
            writeln!(
                out,
                "This waits for a seal: it counts once an owner has read it and run: {}",
                crate::seal::HOW
            )
            .map_err(said)?;
        } else {
            writeln!(
                out,
                "The assertions here are not sealed: whoever can change {ASSERTIONS} or \
                 {ACCEPTED} can open the gate. To start: drift gate seal --init"
            )
            .map_err(said)?;
        }
        writeln!(out, "To hold every commit to them: drift gate install").map_err(said)?;
    }
    Ok(EXIT_CLEAN)
}

/// `drift gate init` with `args`: what it prints, and its exit status.
#[must_use]
pub fn main(args: &[String]) -> i32 {
    let options = match Options::parse(args) {
        Ok(options) => options,
        Err(why) => {
            eprintln!("drift gate init: {why}\n\n{USAGE}");
            return EXIT_BAD;
        }
    };
    if options.help {
        print!("{USAGE}");
        return EXIT_CLEAN;
    }
    let (stdin, stdout) = (std::io::stdin(), std::io::stdout());
    let interactive = stdin.is_terminal() && stdout.is_terminal();
    match run_init(&options, interactive, &mut stdin.lock(), &mut stdout.lock()) {
        Ok(exit) => exit,
        Err(why) => {
            eprintln!("drift gate init: {why}");
            EXIT_BAD
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn census() -> Value {
        let way = |kind: &str, file: &str, function: Option<&str>, callers: u64| {
            json!({
                "kind": kind,
                "function": function,
                "file": file,
                "place": function.map_or(file.to_string(), |name| format!("{file}::{name}")),
                "calls": 1,
                "direct": [{"callee": "Fernet", "at": {"line": 87}}],
                "callers": callers,
                "unsure": u64::from(callers == 31),
            })
        };
        json!({
            "files": 12,
            "tests_left_out": 1,
            "families": [
                {"kind": "cipher", "title": "Encryption", "calls": 3, "uses": 33, "ways": [
                    way("wrapper", "app/crypto.py", Some("seal"), 31),
                    way("direct", "billing/export.py", Some("export_rows"), 0),
                    way("direct", "legacy/sync.py", None, 0),
                ]},
                {"kind": "token", "title": "Tokens", "calls": 1, "uses": 4, "ways": [
                    way("wrapper", "app/auth.py", Some("sign"), 4),
                ]},
            ],
        })
    }

    #[test]
    fn the_census_reads_at_a_glance() {
        let text = census_text("/shop", &census(), false);
        assert_eq!(
            text,
            "drift gate init: how /shop does each thing today (12 files read, 1 test file left out).\n\
             \n\
             Encryption (cipher): 3 ways, 33 uses\n   \
             1. app/crypto.py::seal              31 callers (1 not sure)   Fernet\n   \
             2. billing/export.py::export_rows   direct                    Fernet (line 88)\n   \
             3. legacy/sync.py (top level)       direct                    Fernet (line 88)\n\
             \n\
             Tokens (token): 1 way, 4 uses\n   \
             1. app/auth.py::sign   4 callers   Fernet\n"
        );
    }

    #[test]
    fn asking_takes_a_number_a_file_or_nothing_and_only_of_what_is_done_several_ways() {
        let asked = |answers: &str| {
            let mut out = Vec::new();
            let chosen = ask(&census(), false, &mut answers.as_bytes(), &mut out).unwrap();
            (chosen, String::from_utf8(out).unwrap())
        };
        let (chosen, said) = asked("1\n");
        assert_eq!(
            chosen,
            [(
                "cipher".to_string(),
                vec!["app/crypto.py::seal".to_string()]
            )]
        );
        // One way is not asked about.
        assert!(!said.contains("Tokens"), "{said}");
        assert_eq!(
            asked("9\n1f\n").0,
            [("cipher".to_string(), vec!["app/crypto.py".to_string()])]
        );
        assert!(asked("9\n1f\n").1.contains("not one of them"));
        assert!(asked("\n").0.is_empty());
        assert!(asked("").0.is_empty());
    }

    #[test]
    fn choices_are_read_and_times_are_written() {
        let args =
            |args: &[&str]| -> Vec<String> { args.iter().map(|arg| (*arg).into()).collect() };
        let options = Options::parse(&args(&[
            "--choose",
            "cipher=a.py::seal, b.py",
            "--choose=token=auth.py",
            "--choose",
            "cipher=c.py",
            "--dry-run",
            "shop",
        ]))
        .unwrap();
        assert_eq!(
            options.choose,
            [
                (
                    "cipher".to_string(),
                    vec![
                        "a.py::seal".to_string(),
                        "b.py".to_string(),
                        "c.py".to_string()
                    ]
                ),
                ("token".to_string(), vec!["auth.py".to_string()]),
            ]
        );
        assert!(options.dry_run);
        assert_eq!(options.path, Some("shop".into()));
        assert!(Options::parse(&args(&["--choose", "cipher"])).is_err());
        assert!(Options::parse(&args(&["--choose", "=a.py"])).is_err());
        assert!(Options::parse(&args(&["--nope"])).is_err());
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_796_810_400), "2026-12-09T10:00:00Z");
        assert_eq!(rfc3339(951_782_399), "2000-02-28T23:59:59Z");
        assert_eq!(rfc3339(951_868_800), "2000-03-01T00:00:00Z");
    }
}
