//! `drift capabilities`: how a folder does each capability today, and
//! choosing one way of it (docs/capabilities.md, docs/gate.md).
//!
//! - With no word after it, the census (`flow.capabilities_start`):
//!   each capability the folder does, ranked by spread, with its ways
//!   grouped by what they go through, and whether drift is sure of each.
//! - `explain FILE:LINE`: what the line does that carries a capability,
//!   how drift knows it, and what a requirement says of it there.
//! - `point FILE:LINE`: what the function there looks like (its
//!   effects, shape and callees), the capabilities its effects fit and
//!   their ways, and the functions shaped like it
//!   (`flow.capability_point`). Under each capability a person pointed
//!   at or chose a way of, the census says such functions as "looks
//!   like" lines: suggestions, counted in nothing.
//! - `sync`: writes `.drift/effects.lock` from what the folder's
//!   packages are read to do (`flow.lock_write`), and says what changed;
//!   with `--check`, writes nothing, and exits 1 if it would change.
//!   Calls already in the folder that the recorded packages make break
//!   a held capability are said; `--accept` accepts them as debt. So
//!   are those that would, once a person confirms what their package
//!   reaches.
//! - `review`: the packages whose calls reach what a capability is by
//!   what drift read of them, and no person confirmed
//!   (`flow.capabilities_review`): said, and blocking nothing, until a
//!   person confirms them.
//! - `record PACKAGE... --none`: a person's word that packages the
//!   folder's manifests list, installed nowhere drift looks, reach
//!   nothing (`flow.capabilities_record`): recorded, they are no new
//!   package (docs/flow.md, New packages).
//!   A package may be named as a folder is: a word before the options
//!   is the folder only when it is the last, a folder, and no manifest
//!   lists it (`record_folder`; docs/gate.md).
//! - `confirm PACKAGE [EFFECT...]` and `unconfirm`: a person's word on
//!   what drift read of a package, in `.drift/effects.lock`
//!   (`flow.capabilities_confirm`, `flow.capabilities_unconfirm`).
//! - `claim PACKAGE CAPABILITY`: claims a package the census suggests
//!   (one whose calls carry no capability but other network, or none)
//!   for a capability (`flow.capabilities_claim`); `dismiss PACKAGE
//!   [CAPABILITY]` says it is not that capability's, or not any it was
//!   suggested for (`dismiss_package` of `flow.config_edit`).
//! - `fingerprint`: takes the fingerprint of each place a requirement
//!   seals as it is now (`sealed`; docs/capabilities.md, "Sealing the
//!   way itself"), and writes it to `.drift/flow.toml`
//!   (`seal_way` of `flow.config_edit`), where it waits for an owner's
//!   seal. `choose --sealed` seals the places chosen and does this.
//! - `choose CAP=PLACE[,PLACE]`: makes the places the one way of the
//!   capability (`flow.capabilities_promote`): the capability and its
//!   requirement in `.drift/flow.toml`, the lock where it is needed, and
//!   what breaks it today accepted as debt, so only what is new blocks.

/// Read-only proposal session for the native rule assistant.
pub mod discovery;

use std::fmt::Write as _;
use std::path::PathBuf;

use drift_kernel::Engine;
use serde_json::{Value, json};

use crate::check::{self, ASSERTIONS};
use crate::resources::{self, Asked};
use crate::{EXIT_BAD, EXIT_BLOCKED, EXIT_CLEAN};

/// What `drift capabilities --help` says.
pub const USAGE: &str = "\
drift capabilities: how a folder does each capability today, and
choosing one way of it.

Usage: drift capabilities [PATH] [options]
       drift capabilities explain FILE:LINE [PATH] [options]
       drift capabilities policy FILE --capability NAME [PATH] [--json]
       drift capabilities point FILE:LINE [PATH] [options]
       drift capabilities sync [PATH] [--check] [--live] [options]
       drift capabilities review [PATH] [options]
       drift capabilities record PACKAGE... --none [PATH] [options]
       drift capabilities confirm PACKAGE [EFFECT...] [PATH] [options]
       drift capabilities unconfirm PACKAGE [EFFECT...] [PATH] [options]
       drift capabilities choose CAP=PLACE[,PLACE] [PATH] [options]
       drift capabilities claim PACKAGE CAPABILITY [PATH] [options]
       drift capabilities dismiss PACKAGE [CAPABILITY] [PATH] [options]
       drift capabilities fingerprint [PATH] [options]

With no word, the census: each capability the folder does (calling out
over HTTP, reading its configuration, running programs), the most
spread first, and every way it does each, grouped by what it goes
through. A way drift is not sure of is said so. Under a capability a
person pointed at or chose a way of, the functions shaped like that way
are said as \"looks like\": suggestions, never counted, never blocking.
Under Unclaimed packages, the packages the folder calls whose calls
carry no capability but other network (a database driver written in
the language reaches only a socket), or none (a cipher written in the
language reaches no door), with what each could be claimed for:
suggestions too.

  explain FILE:LINE   what the line does that carries a capability, how
                      drift knows (the door, or the package and how its
                      effect is known), and what a requirement says there
  point FILE:LINE     what the function there looks like (its effects,
                      parameters and callees), the capabilities its
                      effects fit and their ways, and the functions
                      shaped like it
  sync                write .drift/effects.lock from what the folder's
                      packages are read to do, and say what changed:
                      each package its manifests list that is installed
                      is recorded, called or not; one installed nowhere
                      drift looks is said, with how to record it
    --check           write nothing; exit 1 if the lock would change
    --live            read every installed package again, not only what
                      the lock lacks
    --accept          accept, as debt in .drift/accepted.toml, each call
                      in the folder that the lock makes break a held
                      capability (by default they are said, and block)
  review              the packages whose calls reach what a capability is
                      by what drift read of them, and no person confirmed:
                      said, never blocking, until one does; each with how
                      far it is called, what drift read to the door, and
                      what to run
  record PACKAGE... --none
                      record in .drift/effects.lock that each PACKAGE (as
                      a manifest lists it) reaches nothing: for one drift
                      cannot read, installed nowhere it looks. Recorded,
                      it is no new package where new packages block
                      PATH after the options is the folder, and every
                      word before them a package. With none after, the
                      last word before them is the folder only if it is
                      one and no manifest here lists a package of the
                      name (config, with a folder config beside it, is
                      the package; record config --none . says so too)
    --language NAME   its language, where no manifest lists it
  confirm PACKAGE [EFFECT...]
                      vouch in .drift/effects.lock that PACKAGE does EFFECT
                      (by its exact name: net does not confirm net.http;
                      none named, every effect the lock records its names
                      reach certainly): calls of it that reach one block
                      from then on where they break a requirement
    --accept          accept, as debt, each call in the folder that then
                      breaks a held capability
  unconfirm PACKAGE [EFFECT...]
                      take a confirmation back (none named, every one)
    --language NAME   the language, where two have a package of the name
  claim PACKAGE CAP   claim PACKAGE for CAP in .drift/flow.toml: its calls
                      carry CAP from then on, and a requirement holds them
  dismiss PACKAGE [CAP]
                      PACKAGE is not CAP's (left out: not any it was
                      suggested for): it is not suggested for it again
  choose CAP=PLACE    make PLACE (a way's place as the census lists it,
                      app/net/client.py::request, or files by glob) the
                      one way of CAP: the capability and its requirement
                      are written to .drift/flow.toml, the lock where a
                      package's calls are to hold, and what breaks it
                      today is accepted in .drift/accepted.toml, so only
                      what is new blocks
    --freeze CAP=FILE::FUNCTION
                      hold a legacy helper to its existing callers
    --package NAME    a package whose calls are CAP and nothing else it
                      claims (httpx is HTTP); may be given more than once
    --no-accept       accept nothing: what breaks it today blocks
    --no-unrecorded   a call of a package the lock does not record breaks
                      the requirement too
    --sealed          seal the places chosen: what is at each is held as
                      it is, and a change to it, or a second definition
                      of the function, breaks the requirement until its
                      fingerprint is taken again and an owner seals that
    --dry-run         write nothing; say what would be written
  fingerprint         take the fingerprint of each place a requirement
                      seals (sealed = [...] in .drift/flow.toml) as it is
                      now, and write it there: after an owner has read a
                      change to a sealed place. Where the folder has
                      owners it counts once one has run drift gate seal

  --capability NAME   only this capability (the census)
  --all               every way, and the quiet capabilities too
  --json              as JSON
  --packs DIR         the language packs (or DRIFT_PACKS)
  --grammars DIR      their built grammars (or DRIFT_GRAMMARS)
  -h, --help          this

Only a lookup blocks: a door of the runtime's table, or what a person
said (a declared entry of the lock, a claim, a confirmation), and, where
the folder says [packages] unrecorded = \"block\" (drift gate init
writes it), a dependency a manifest lists that the lock does not record.
What drift works out by reading a package is said, and blocks nothing
until a person confirms it.

Exit status: 0 done; 1 sync --check found the lock would change; 2 the
folder or what was asked cannot be read, a choice names a place where
nothing carries the capability, or a confirmation names what the lock
does not record.
";

/// How many ways of a capability are listed without `--all`.
const MOST_WAYS: u64 = 10;
/// How many are asked for at a time with `--all`.
const PAGE: u64 = 200;

/// What `drift capabilities` is asked to do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Doing {
    /// `review`.
    Review,
    /// `record PACKAGE... --none`.
    Record {
        /// The packages, by the names the folder's manifests list them
        /// by.
        packages: Vec<String>,
    },
    /// `confirm PACKAGE [EFFECT...]`.
    Confirm {
        /// The package, by the name it is imported by.
        package: String,
        /// The effects, by their exact names; none, every one the lock
        /// records its names reach certainly.
        effects: Vec<String>,
    },
    /// `unconfirm PACKAGE [EFFECT...]`.
    Unconfirm {
        /// The package, by the name it is imported by.
        package: String,
        /// The effects, by their exact names; none, every one
        /// confirmed.
        effects: Vec<String>,
    },
    /// The census.
    #[default]
    Census,
    /// `explain FILE:LINE`.
    Explain {
        /// The file, as given.
        file: String,
        /// The line, from 1.
        line: u64,
    },
    /// Resolve a capability standard for a repository-relative file.
    Policy(String),
    /// `point FILE:LINE`.
    Point {
        /// The file, as given.
        file: String,
        /// The line, from 1.
        line: u64,
    },
    /// `sync`.
    Sync,
    /// `fingerprint`.
    Fingerprint,
    /// `choose CAP=PLACE`.
    Choose(Vec<(String, Vec<String>)>),
    /// `claim PACKAGE CAPABILITY`.
    Claim {
        /// The package, by the name it is imported by.
        package: String,
        /// The capability, by its name.
        capability: String,
    },
    /// `dismiss PACKAGE [CAPABILITY]`.
    Dismiss {
        /// The package, by the name it is imported by.
        package: String,
        /// The capability; none, every one it was suggested for.
        capability: Option<String>,
    },
}

/// What was asked.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// What to do.
    pub doing: Doing,
    /// The folder, as given.
    pub path: Option<PathBuf>,
    /// `--capability`.
    pub capability: Option<String>,
    /// `--all`.
    pub all: bool,
    /// `--json`.
    pub json: bool,
    /// `--check`, for sync.
    pub check: bool,
    /// `--live`, for sync.
    pub live: bool,
    /// `--accept`, for sync: accept the calls the lock makes break a
    /// held capability.
    pub accept: bool,
    /// `--package`, for choose.
    pub packages: Vec<String>,
    /// Which helpers may keep existing callers only.
    pub freeze: std::collections::BTreeMap<String, Vec<String>>,
    /// `--no-accept`, for choose.
    pub no_accept: bool,
    /// `--no-unrecorded`, for choose.
    pub no_unrecorded: bool,
    /// `--sealed`, for choose.
    pub sealed: bool,
    /// `--dry-run`, for choose.
    pub dry_run: bool,
    /// `--language`, for confirm and unconfirm: where two languages
    /// have a package of the name; for record, where no manifest lists
    /// it.
    pub language: Option<String>,
    /// `--none`, for record: each package reaches nothing.
    pub none: bool,
    /// `--packs` and `--grammars`.
    pub resources: Asked,
    /// `--help`.
    pub help: bool,
}

impl Options {
    /// Reads `args`, with `capabilities` left out.
    ///
    /// # Errors
    ///
    /// What is wrong with them, for a person.
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = args.iter().peekable();
        match args.peek().map(|word| word.as_str()) {
            Some(asked @ ("explain" | "point")) => {
                let asked = asked.to_string();
                args.next();
                let at = args
                    .next()
                    .ok_or_else(|| format!("{asked} needs a place: FILE:LINE, as app/sync.py:4"))?;
                let (file, line) = at
                    .rsplit_once(':')
                    .and_then(|(file, line)| Some((file, line.parse::<u64>().ok()?)))
                    .filter(|(file, line)| !file.is_empty() && *line > 0)
                    .ok_or_else(|| {
                        format!("{asked} takes FILE:LINE, as app/sync.py:4, not {at:?}")
                    })?;
                let file = file.to_string();
                options.doing = if asked == "point" {
                    Doing::Point { file, line }
                } else {
                    Doing::Explain { file, line }
                };
            }
            Some("policy") => {
                args.next();
                options.doing = Doing::Policy(
                    args.next()
                        .filter(|v| !v.starts_with('-'))
                        .ok_or("policy needs FILE")?
                        .clone(),
                );
            }
            Some("sync") => {
                args.next();
                options.doing = Doing::Sync;
            }
            Some("fingerprint") => {
                args.next();
                options.doing = Doing::Fingerprint;
            }
            Some("review") => {
                args.next();
                options.doing = Doing::Review;
            }
            Some("record") => {
                args.next();
                // Each word up to an option is a package; whether the
                // last of them is the folder is settled once the
                // options are read (`record_folder`).
                let mut packages = Vec::new();
                while let Some(package) = args.next_if(|word| !word.starts_with('-')) {
                    packages.push(package.clone());
                }
                if packages.is_empty() {
                    return Err(
                        "record takes PACKAGE... --none, as: record left-pad --none".to_string()
                    );
                }
                options.doing = Doing::Record { packages };
            }
            Some(asked @ ("confirm" | "unconfirm")) => {
                let asked = asked.to_string();
                args.next();
                let package = args
                    .next()
                    .filter(|word| !word.starts_with('-'))
                    .ok_or_else(|| {
                        format!(
                            "{asked} takes PACKAGE [EFFECT...], as: {asked} pg db (drift \
                             capabilities review lists what waits)"
                        )
                    })?
                    .clone();
                // An effect is one of drift's (`net.http`); anything
                // else is the folder.
                let mut effects = Vec::new();
                while let Some(effect) =
                    args.next_if(|word| drift_flow::EFFECTS.contains(&word.as_str()))
                {
                    effects.push(effect.clone());
                }
                options.doing = if asked == "confirm" {
                    Doing::Confirm { package, effects }
                } else {
                    Doing::Unconfirm { package, effects }
                };
            }
            Some("claim") => {
                args.next();
                let wrong = "claim takes PACKAGE CAPABILITY, as: claim pg database";
                let package = args.next().ok_or(wrong)?.clone();
                let capability = args.next().ok_or(wrong)?.clone();
                options.doing = Doing::Claim {
                    package,
                    capability,
                };
            }
            Some("dismiss") => {
                args.next();
                let package = args
                    .next()
                    .ok_or("dismiss takes PACKAGE [CAPABILITY], as: dismiss pg database")?
                    .clone();
                // A capability's name is lower-case words with hyphens
                // between; a folder is a path.
                let capability = args
                    .next_if(|word| {
                        !word.is_empty()
                            && word
                                .chars()
                                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                            && !std::path::Path::new(word.as_str()).exists()
                    })
                    .cloned();
                options.doing = Doing::Dismiss {
                    package,
                    capability,
                };
            }
            Some("choose") => {
                args.next();
                let said = args
                    .next()
                    .ok_or("choose needs CAP=PLACE, as http=app/net/client.py::request")?;
                options.doing = Doing::Choose(Vec::new());
                options.chosen(said)?;
            }
            _ => {}
        }
        while let Some(arg) = args.next() {
            let mut value = |name: &str| {
                args.next()
                    .cloned()
                    .ok_or_else(|| format!("{name} needs a value"))
            };
            match arg.as_str() {
                "-h" | "--help" => options.help = true,
                "--all" => options.all = true,
                "--json" => options.json = true,
                "--check" => options.check = true,
                "--live" => options.live = true,
                "--accept" => options.accept = true,
                "--none" => options.none = true,
                "--no-accept" => options.no_accept = true,
                "--no-unrecorded" => options.no_unrecorded = true,
                "--freeze" => {
                    let said = value("--freeze")?;
                    let (name, helper) = freeze_option(&said)?;
                    options.freeze.entry(name).or_default().push(helper);
                }
                "--sealed" => options.sealed = true,
                "--dry-run" | "-n" => options.dry_run = true,
                "--capability" => options.capability = Some(value("--capability")?),
                "--language" => options.language = Some(value("--language")?),
                "--package" => options.packages.push(value("--package")?),
                "--packs" => options.resources.packs = Some(value("--packs")?.into()),
                "--grammars" => options.resources.grammars = Some(value("--grammars")?.into()),
                other if matches!(options.doing, Doing::Choose(_)) && other.contains('=') => {
                    options.chosen(other)?;
                }
                other if other.starts_with('-') && other != "-" => {
                    return Err(format!("{other} is not an option of drift capabilities"));
                }
                path => {
                    if options.path.is_some() {
                        return Err("drift capabilities takes one folder".into());
                    }
                    options.path = Some(path.into());
                }
            }
        }
        let only = |what: &str, asked: bool, fits: bool| {
            if asked && !fits {
                Err(format!("{what} is not an option here"))
            } else {
                Ok(())
            }
        };
        let choosing = matches!(options.doing, Doing::Choose(_));
        let confirming = matches!(options.doing, Doing::Confirm { .. });
        only("--check", options.check, options.doing == Doing::Sync)?;
        only("--live", options.live, options.doing == Doing::Sync)?;
        only(
            "--accept",
            options.accept && !options.check,
            options.doing == Doing::Sync || confirming,
        )?;
        let recording = matches!(options.doing, Doing::Record { .. });
        only(
            "--language",
            options.language.is_some(),
            confirming || recording || matches!(options.doing, Doing::Unconfirm { .. }),
        )?;
        only("--none", options.none, recording)?;
        if options.accept && options.check {
            return Err("--accept writes, and --check writes nothing: ask for one".into());
        }
        only("--package", !options.packages.is_empty(), choosing)?;
        only("--no-accept", options.no_accept, choosing)?;
        only("--no-unrecorded", options.no_unrecorded, choosing)?;
        only("--freeze", !options.freeze.is_empty(), choosing)?;
        if let Doing::Choose(chosen) = &options.doing
            && let Some(name) = options
                .freeze
                .keys()
                .find(|n| !chosen.iter().any(|(cap, _)| cap == *n))
        {
            return Err(format!("--freeze needs a choice for {name}"));
        }
        only("--sealed", options.sealed, choosing)?;
        only("--dry-run", options.dry_run, choosing)?;
        if options.path.is_none()
            && let Doing::Record { packages } = &mut options.doing
        {
            options.path = record_folder(
                packages,
                |word| std::path::Path::new(word).is_dir(),
                listed_here,
            )?;
        }
        Ok(options)
    }

    /// Takes one `CAP=PLACE[,PLACE]`.
    fn chosen(&mut self, said: &str) -> Result<(), String> {
        let wrong =
            || format!("choose takes CAP=PLACE, as http=app/net/client.py::request, not {said:?}");
        let (capability, places) = said.split_once('=').ok_or_else(wrong)?;
        let capability = capability.trim();
        let places: Vec<String> = places
            .split(',')
            .map(|place| place.trim().to_string())
            .filter(|place| !place.is_empty())
            .collect();
        if capability.is_empty() || places.is_empty() {
            return Err(wrong());
        }
        let Doing::Choose(chosen) = &mut self.doing else {
            return Err(wrong());
        };
        match chosen.iter_mut().find(|(had, _)| had == capability) {
            Some((_, had)) => had.extend(places),
            None => chosen.push((capability.to_string(), places)),
        }
        Ok(())
    }
}

/// The folder of `record`, where none was given after its options: the
/// last of the words before them, taken out of `packages`, when it is
/// a folder (`is_dir`) and no manifest of the folder the command would
/// otherwise work in lists a package of the name (`listed`). A package
/// may be named as a folder beside it is (`config`, `i18n`): listed, the
/// word is the package. Only the last word is asked about, so every
/// word before it is a package, and with a folder after the options
/// every word is.
fn record_folder(
    packages: &mut Vec<String>,
    is_dir: impl Fn(&str) -> bool,
    listed: impl FnOnce(&str) -> bool,
) -> Result<Option<PathBuf>, String> {
    let Some(last) = packages.last() else {
        return Ok(None);
    };
    if !is_dir(last) || listed(last) {
        return Ok(None);
    }
    if packages.len() == 1 {
        return Err(format!(
            "{last} is a folder here, and no manifest lists a package {last}: record takes \
             PACKAGE... --none [PATH]; for a package of the name, give the folder after the \
             options, as: record {last} --none ."
        ));
    }
    Ok(packages.pop().map(PathBuf::from))
}

/// Whether a manifest of the folder a command with no folder given
/// works in (the top of the repository the current folder is in, else
/// the current folder) lists a package `name`.
fn listed_here(name: &str) -> bool {
    let Ok(folder) = check::folder_of(&check::Options::default()) else {
        return false;
    };
    let project = std::fs::read_to_string(folder.join(ASSERTIONS))
        .ok()
        .and_then(|text| drift_flow::Project::parse(&text).ok());
    let left = drift_flow::Left::of(project.as_ref());
    drift_flow::dependencies_on_disk(&folder, &left)
        .iter()
        .any(|one| one.named(name))
}

fn run(engine: &mut Engine, name: &str, args: Value) -> Result<Value, String> {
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

fn number(value: &Value) -> u64 {
    value.as_u64().unwrap_or(0)
}

fn counted(count: u64, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// An engine with the folder open.
struct Opened {
    engine: Engine,
    workspace: u64,
    folder: PathBuf,
}

fn open(options: &Options) -> Result<Opened, String> {
    let folder = check::folder_of(&check::Options {
        path: options.path.clone(),
        ..check::Options::default()
    })
    .map_err(|why| why.0)?;
    let resources = resources::find(
        &options.resources,
        |name| std::env::var(name).ok(),
        std::env::current_exe().ok().as_deref(),
    );
    if let Some(missing) = resources.missing() {
        return Err(missing);
    }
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
    Ok(Opened {
        engine,
        workspace,
        folder,
    })
}

/// Takes the census, over a summary that is done when one is given.
fn census(opened: &mut Opened, summary: Option<u64>) -> Result<u64, String> {
    let mut args = json!({"workspace": opened.workspace});
    if let Some(summary) = summary {
        args["summary"] = json!(summary);
    }
    let id = run(&mut opened.engine, "flow.capabilities_start", args)?["capabilities"]
        .as_u64()
        .ok_or("flow.capabilities_start gave no census")?;
    run(
        &mut opened.engine,
        "flow.capabilities_wait",
        json!({"capabilities": id}),
    )?;
    Ok(id)
}

/// The census as it is polled: each capability, with every way when
/// `all`, page by page.
fn polled(
    engine: &mut Engine,
    id: u64,
    capability: Option<&str>,
    all: bool,
) -> Result<Value, String> {
    let mut args = json!({"capabilities": id, "limit": if all { PAGE } else { MOST_WAYS }});
    if let Some(capability) = capability {
        args["capability"] = json!(capability);
    }
    let mut found = run(engine, "flow.capabilities_poll", args)?;
    if !all {
        return Ok(found);
    }
    let names: Vec<String> = each(&found["capabilities"])
        .iter()
        .filter(|one| number(&one["more"]) > 0)
        .map(|one| word(&one["name"]).to_string())
        .collect();
    for name in names {
        let mut offset = PAGE;
        loop {
            let page = run(
                engine,
                "flow.capabilities_poll",
                json!({"capabilities": id, "capability": name, "offset": offset, "limit": PAGE}),
            )?;
            let Some(more) = page["capabilities"].get(0).cloned() else {
                break;
            };
            let Some(into) = found["capabilities"]
                .as_array_mut()
                .and_then(|all| all.iter_mut().find(|one| one["name"] == json!(name)))
            else {
                break;
            };
            for group in each(&more["groups"]) {
                let groups = into["groups"].as_array_mut();
                let Some(groups) = groups else { break };
                match groups
                    .iter_mut()
                    .find(|had| had["via"] == group["via"] && had["from"] == group["from"])
                {
                    Some(had) => {
                        if let Some(ways) = had["ways"].as_array_mut() {
                            ways.extend(each(&group["ways"]).iter().cloned());
                        }
                    }
                    None => groups.push(group.clone()),
                }
            }
            into["more"] = more["more"].clone();
            if number(&more["more"]) == 0 {
                break;
            }
            offset += PAGE;
        }
    }
    Ok(found)
}

/// How a way is called, on its line.
fn called(way: &Value) -> String {
    if way["kind"] == "wrapper" {
        let mut said = counted(number(&way["callers"]), "caller", "callers");
        let unsure = number(&way["unsure_callers"]);
        if unsure > 0 {
            let _ = write!(said, " ({unsure} not sure)");
        }
        said
    } else {
        "direct".to_string()
    }
}

fn way_said(way: &Value) -> String {
    if way["function"].is_null() {
        format!("{} (top level)", word(&way["file"]))
    } else {
        word(&way["place"]).to_string()
    }
}

/// What a group goes through, in words.
fn through(group: &Value) -> String {
    let via = word(&group["via"]);
    let from = word(&group["from"]);
    let language = word(&group["language"]);
    match (via, from) {
        ("", "pointed") => "functions a person pointed at".to_string(),
        ("", _) => format!("{language}'s own names"),
        (via, "package") => match group["version"].as_str() {
            Some(version) => format!("{via} {version} (a package)"),
            None => format!("{via} (a package)"),
        },
        (via, "native") => format!("{via} (compiled)"),
        (via, _) => format!("{via} ({language}'s runtime)"),
    }
}

/// A look-alike on its line: where it is, how alike, and what it
/// shares.
fn looks_like(lookalike: &Value) -> String {
    let evidence: Vec<&str> = each(&lookalike["evidence"]).iter().map(word).collect();
    format!(
        "looks like: {}  {:.2}  ({})",
        word(&lookalike["place"]),
        lookalike["score"].as_f64().unwrap_or(0.0),
        evidence.join("; ")
    )
}

/// An unclaimed package on its lines: what drift knows of it, how far
/// it is called, and what it could be claimed for.
fn unclaimed_said(one: &Value) -> String {
    let mut said = word(&one["package"]).to_string();
    if let Some(version) = one["version"].as_str() {
        let _ = write!(said, " {version}");
    }
    let _ = write!(
        said,
        ": {}; {}, {}",
        word(&one["known"]),
        counted(number(&one["files"]), "file", "files"),
        counted(number(&one["calls"]), "call", "calls")
    );
    let could: Vec<String> = each(&one["could"])
        .iter()
        .map(|could| {
            let words: Vec<&str> = each(&could["words"]).iter().map(word).collect();
            if words.is_empty() {
                word(&could["capability"]).to_string()
            } else {
                format!("{} ({})", word(&could["capability"]), words.join(", "))
            }
        })
        .collect();
    let _ = write!(said, "\n    could be: {}", could.join(", "));
    evidence_said(&mut said, one);
    said
}

/// The constants of an algorithm or a wire protocol a package's own
/// files carry, a line each: evidence for a person, never a block.
fn evidence_said(said: &mut String, one: &Value) {
    for evidence in each(&one["constants"]) {
        let _ = write!(
            said,
            "\n    evidence for {}: {}",
            word(&evidence["capability"]),
            word(&evidence["said"])
        );
    }
}

/// The packages the census suggests claiming, where there are some.
fn unclaimed_section(out: &mut String, found: &Value) {
    let unclaimed = each(&found["unclaimed"]);
    if !unclaimed.is_empty() {
        out.push_str(
            "\nUnclaimed packages (suggestions: never counted, never blocking; claim one or \
             dismiss it):\n",
        );
        for one in unclaimed {
            let _ = writeln!(out, "  {}", unclaimed_said(one));
        }
        let more = number(&found["unclaimed_more"]);
        if more > 0 {
            let _ = writeln!(out, "    and {more} more (--json lists them)");
        }
        if let Some(one) = unclaimed.first() {
            let _ = writeln!(
                out,
                "  To claim one: drift capabilities claim {} {}",
                word(&one["package"]),
                word(&one["could"][0]["capability"])
            );
        }
    }
}

/// The census as a person reads it.
#[must_use]
pub fn census_text(folder: &str, found: &Value, all: bool) -> String {
    let mut out = String::new();
    let _ = write!(
        out,
        "drift capabilities: how {folder} does each capability today ({} read",
        counted(number(&found["files"]), "file", "files")
    );
    let left_out = number(&found["tests_left_out"]);
    if left_out > 0 {
        let _ = write!(
            out,
            ", {} left out",
            counted(left_out, "test file", "test files")
        );
    }
    out.push_str(").\n");
    let capabilities = each(&found["capabilities"]);
    let quiet = capabilities
        .iter()
        .filter(|one| one["quiet"] == json!(true))
        .count();
    if capabilities.is_empty() {
        out.push_str("\nNothing here carries a capability drift knows.\n");
        unclaimed_section(&mut out, found);
        return out;
    }
    for capability in capabilities {
        if capability["quiet"] == json!(true) && !all {
            continue;
        }
        let total = number(&capability["ways_total"]);
        let sure = number(&capability["ways_sure"]);
        let _ = writeln!(
            out,
            "\n{} ({}): {}, {} sure, through {}, in {}{}",
            word(&capability["title"]),
            word(&capability["name"]),
            counted(total, "way", "ways"),
            sure,
            counted(number(&capability["vias"]), "thing", "things"),
            counted(number(&capability["files"]), "file", "files"),
            if capability["quiet"] == json!(true) {
                " (quiet)"
            } else {
                ""
            }
        );
        let sanctioned = each(&capability["sanctioned"]);
        if !sanctioned.is_empty() {
            let places: Vec<&str> = sanctioned.iter().map(word).collect();
            let _ = writeln!(out, "  sanctioned: {}", places.join(", "));
        }
        // The places that name one of its doors and do not call it.
        let mentions = number(&capability["mentions"]);
        if mentions > 0 {
            let _ = writeln!(
                out,
                "  named, not called: {} ({} would block outside a sanctioned way)",
                counted(mentions, "place", "places"),
                number(&capability["mentions_sure"])
            );
            for seen in each(&capability["mentioned"]) {
                let _ = writeln!(
                    out,
                    "    {}:{}  {} ({}{})",
                    word(&seen["file"]),
                    number(&seen["at"]["line"]) + 1,
                    word(&seen["door"]),
                    word(&seen["kind"]),
                    if seen["sure"] == json!(true) {
                        ""
                    } else {
                        ", not sure"
                    }
                );
            }
        }
        let mut index = 0;
        for group in each(&capability["groups"]) {
            let ways = each(&group["ways"]);
            if ways.is_empty() {
                continue;
            }
            let _ = writeln!(
                out,
                "  through {}: {}",
                through(group),
                counted(number(&group["total"]), "way", "ways")
            );
            for way in ways {
                index += 1;
                let mut marks = Vec::new();
                if way["sanctioned"] == json!(true) {
                    marks.push("sanctioned".to_string());
                }
                marks.push(if way["sure"] == json!(true) {
                    "sure".to_string()
                } else {
                    "not sure".to_string()
                });
                let _ = writeln!(
                    out,
                    "    {index:>2}. {}   {}   {}",
                    way_said(way),
                    called(way),
                    marks.join(", ")
                );
            }
        }
        let more = number(&capability["more"]);
        if more > 0 {
            let _ = writeln!(
                out,
                "      and {} more (--all lists them)",
                counted(more, "way", "ways")
            );
        }
        for lookalike in each(&capability["lookalikes"]) {
            let _ = writeln!(out, "  {}", looks_like(lookalike));
        }
        let more = number(&capability["lookalikes_more"]);
        if more > 0 {
            let _ = writeln!(
                out,
                "    and {more} more {} (drift capabilities point lists them)",
                if more == 1 {
                    "look-alike"
                } else {
                    "look-alikes"
                }
            );
        }
    }
    unclaimed_section(&mut out, found);
    if quiet > 0 && !all {
        let _ = writeln!(
            out,
            "\nAnd {} every program does (logging, the clock): --all lists them.",
            counted(quiet as u64, "quiet capability", "quiet capabilities")
        );
    }
    let example = capabilities
        .iter()
        .find(|one| one["quiet"] != json!(true) && number(&one["ways_total"]) > 1)
        .and_then(|one| {
            let way = each(&one["groups"])
                .iter()
                .flat_map(|group| each(&group["ways"]))
                .find(|way| way["kind"] == "wrapper")?;
            Some(format!("{}={}", word(&one["name"]), word(&way["place"])))
        });
    if let Some(example) = example {
        let _ = writeln!(
            out,
            "\nTo make one way the only way: drift capabilities choose {example}"
        );
    }
    out
}

/// Inferred standards are suggestions. Only explicit requirements gate a commit.
fn policy_main(options: &Options, path: &str) -> Result<(String, i32), String> {
    if !drift_flow::policy::valid_path(path) {
        return Err("policy needs a canonical repository-relative file path".into());
    }
    let capability = options
        .capability
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or("policy needs --capability NAME")?;
    let mut opened = open(options)?;
    let rules = opened.folder.join(ASSERTIONS);
    let text = match std::fs::read_to_string(&rules) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(why) => return Err(format!("{ASSERTIONS}: {why}")),
    };
    let project =
        drift_flow::Project::parse(&text).map_err(|why| format!("{ASSERTIONS}: {why}"))?;
    let config = run(
        &mut opened.engine,
        "flow.config",
        json!({"workspace":opened.workspace}),
    )?;
    if !each(&config["capabilities"])
        .iter()
        .any(|entry| entry["name"] == capability)
    {
        return Err(format!("unknown capability {capability}"));
    }
    let chain = drift_flow::policy::chain(project.requirements(), capability, path);
    let mut result = json!({
        "schema":1, "path":path, "capability":capability,
        "chain":chain.iter().map(|rule| &rule.name).collect::<Vec<_>>(),
    });
    if let Some(rule) = chain.last() {
        if rule.scope.is_none() && chain.len() > 1 {
            return Err("multiple legacy rules apply independently, review each before selecting a standard".into());
        }
        result["source"] = json!(ASSERTIONS);
        result["rule"] = json!(rule.name);
        result["scope"] = rule
            .scope
            .as_ref()
            .map_or_else(|| json!("repository"), |s| json!(s.layer));
        result["root"] = json!(rule.scope.as_ref().map_or("", |s| &s.root));
        result["only_in"] = json!(rule.only_in);
        let mut authorities = Vec::new();
        for parent in &chain {
            if let Some(auth) = &parent.authority {
                let mut entry = json!(auth);
                entry["rule"] = json!(parent.name);
                entry["summary"] = json!(crate::describe_change::authority(parent));
                authorities.push(entry);
            }
        }
        result["authorities"] = json!(authorities);
        result["no_unrecorded"] = json!(rule.no_unrecorded);
        result["confidence"] = json!("explicit");
    } else {
        let id = census(&mut opened, None)?;
        let found = polled(&mut opened.engine, id, None, true)?;
        if let Some(problem) = each(&found["problems"]).first() {
            return Err(format!("cannot infer {capability}: {}", word(problem)));
        }
        let mut counts = std::collections::BTreeMap::new();
        for cap in each(&found["capabilities"])
            .iter()
            .filter(|c| c["name"] == capability)
        {
            for group in each(&cap["groups"]) {
                for way in each(&group["ways"]) {
                    let place = word(&way["place"]);
                    let count = number(&way["sure_sites"]);
                    if !place.is_empty() && count > 0 && way["from"] == "own" {
                        *counts.entry(place).or_insert(0u64) += count;
                    }
                }
            }
        }
        result["source"] = json!("local census");
        result["evidence"] = json!(counts);
        let max = counts.values().max();
        let leaders: Vec<_> = counts
            .iter()
            .filter(|(_, n)| Some(*n) == max)
            .map(|(place, _)| place)
            .collect();
        if let [place] = leaders.as_slice() {
            result["confidence"] = json!("inferred");
            result["only_in"] = json!([place]);
        } else {
            result["confidence"] = json!("uncertain");
            result["reason"] = json!(if leaders.is_empty() {
                "no evidence"
            } else {
                "tie"
            });
        }
    }
    if options.json {
        return Ok((pretty(&result), EXIT_CLEAN));
    }
    let mut out = format!(
        "{capability} in {path} ({}, {})\n",
        word(&result["confidence"]),
        word(&result["source"])
    );
    if let Some(rule) = result["rule"].as_str() {
        let _ = writeln!(
            out,
            "  {rule} ({} {})",
            word(&result["scope"]),
            word(&result["root"])
        );
    }
    for authority in each(&result["authorities"]) {
        let _ = writeln!(
            out,
            "  {} requires {}",
            word(&authority["rule"]),
            word(&authority["summary"])
        );
    }
    if let Some(reason) = result["reason"].as_str() {
        let _ = writeln!(out, "  No standard selected ({reason})");
    }
    for place in each(&result["only_in"]) {
        let _ = writeln!(out, "  {}", word(place));
    }
    Ok((out, EXIT_CLEAN))
}

pub(crate) fn first_scan(folder: PathBuf) -> Result<Value, String> {
    let mut opened = open(&Options {
        path: Some(folder),
        ..Options::default()
    })?;
    // gate init takes its baseline from the index. Untracked helpers or
    // unstaged edits must not turn into unusable recommendations.
    let indexed = crate::baseline::indexed(&mut opened.engine, &opened.folder)?;
    let id = match &indexed {
        Some(snapshot) => snapshot.census,
        None => census(&mut opened, None)?,
    };
    let mut scan = polled(&mut opened.engine, id, None, false)?;
    scan["indexed"] = json!(indexed.is_some());
    Ok(scan)
}

fn census_main(options: &Options) -> Result<(String, i32), String> {
    let mut opened = open(options)?;
    let id = census(&mut opened, None)?;
    let found = polled(
        &mut opened.engine,
        id,
        options.capability.as_deref(),
        options.all,
    )?;
    for problem in each(&found["problems"]) {
        eprintln!("drift capabilities: warning: {}", word(problem));
    }
    let folder = opened.folder.to_string_lossy().into_owned();
    if options.json {
        let report = json!({
            "schema": 1,
            "drift": drift_kernel::version(),
            "folder": folder,
            "files": found["files"],
            "tests_left_out": found["tests_left_out"],
            "capabilities": found["capabilities"],
            "unclaimed": unclaimed_all(&mut opened.engine, id)?,
            "problems": found["problems"],
        });
        return Ok((pretty(&report), EXIT_CLEAN));
    }
    Ok((census_text(&folder, &found, options.all), EXIT_CLEAN))
}

/// `value` with every place in it counted from 1, as `drift check
/// --json` counts (docs/gate.md): an object with a `line` and a
/// `column` (and an `end_line` and `end_column`) is a place, which the
/// engine counts from 0.
fn from_one(value: &mut Value) {
    match value {
        Value::Object(object) => {
            if object.get("line").is_some_and(Value::is_u64)
                && object.get("column").is_some_and(Value::is_u64)
            {
                for key in ["line", "column", "end_line", "end_column"] {
                    if let Some(at) = object.get(key).and_then(Value::as_u64) {
                        object.insert(key.to_string(), json!(at + 1));
                    }
                }
            }
            for inner in object.values_mut() {
                from_one(inner);
            }
        }
        Value::Array(all) => all.iter_mut().for_each(from_one),
        _ => {}
    }
}

/// What the engine answered, as `--json` says it: places counted from
/// 1.
fn pretty(value: &Value) -> String {
    let mut value = value.clone();
    from_one(&mut value);
    let mut text = serde_json::to_string_pretty(&value).unwrap_or_default();
    text.push('\n');
    text
}

/// The file as the folder names it.
fn from_folder(file: &str, folder: &std::path::Path) -> String {
    let path = std::path::Path::new(file);
    let whole = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|here| here.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let whole = drift_buffer::file::real_path(&whole).unwrap_or(whole);
    match whole.strip_prefix(folder) {
        Ok(inside) => inside.to_string_lossy().replace('\\', "/"),
        Err(_) => file.trim_start_matches("./").to_string(),
    }
}

/// What `flow.capability_point` says, as a person reads it.
#[must_use]
pub fn point_text(pointed: &Value) -> String {
    let mut out = String::new();
    let function = &pointed["function"];
    let print = &pointed["fingerprint"];
    let _ = writeln!(
        out,
        "{}, at {}:{}",
        word(&function["place"]),
        word(&function["file"]),
        number(&function["at"]["line"]) + 1
    );
    let words = |list: &Value| -> String {
        let all: Vec<&str> = each(list).iter().map(word).collect();
        if all.is_empty() {
            "none".to_string()
        } else {
            all.join(", ")
        }
    };
    let _ = writeln!(
        out,
        "  effects: {} sure; {} not sure",
        words(&print["effects_sure"]),
        words(&print["effects_unsure"])
    );
    let shape = &print["shape"];
    let mut how = vec![format!(
        "takes {}",
        if each(&shape["parameters"]).is_empty() {
            "nothing".to_string()
        } else {
            words(&shape["parameters"])
        }
    )];
    if shape["returns"] == json!(true) {
        how.push("returns a value".to_string());
    }
    if shape["async"] == json!(true) {
        how.push("async".to_string());
    }
    let _ = writeln!(out, "  shape: {}", how.join(", "));
    let calls: Vec<String> = each(&print["calls"])
        .iter()
        .map(|call| match call["package"].as_str() {
            Some(package) => format!("{} ({package})", word(&call["name"])),
            None => word(&call["name"]).to_string(),
        })
        .collect();
    let _ = writeln!(
        out,
        "  calls: {}",
        if calls.is_empty() {
            "nothing".to_string()
        } else {
            calls.join(", ")
        }
    );
    if !each(&print["resolved"]).is_empty() {
        let _ = writeln!(
            out,
            "  calls of the folder's: {}",
            words(&print["resolved"])
        );
    }
    let _ = writeln!(
        out,
        "  fingerprint: {} ({} tokens)",
        word(&print["id"]),
        number(&print["tokens"])
    );
    let named = each(&pointed["named_by"]);
    if !named.is_empty() {
        let _ = writeln!(out, "  already a way of: {}", words(&pointed["named_by"]));
    }
    let fits = each(&pointed["fits"]);
    if fits.is_empty() {
        out.push_str(
            "
Its effects fit no capability: flow.capability_define can name one for it.
",
        );
    } else {
        out.push_str(
            "
Its effects fit:
",
        );
        for fit in fits {
            let _ = writeln!(
                out,
                "  {} ({}){}: {}",
                word(&fit["title"]),
                word(&fit["name"]),
                if fit["sure"] == json!(true) {
                    ""
                } else {
                    ", not sure"
                },
                counted(number(&fit["ways_total"]), "way", "ways")
            );
            for way in each(&fit["ways"]) {
                let _ = writeln!(
                    out,
                    "    {}{}",
                    word(&way["place"]),
                    if way["sanctioned"] == json!(true) {
                        "   sanctioned"
                    } else {
                        ""
                    }
                );
            }
        }
    }
    let lookalikes = each(&pointed["lookalikes"]);
    if pointed["trivial"] == json!(true) {
        out.push_str(
            "
It is too small to say what is shaped like it.
",
        );
    } else if lookalikes.is_empty() {
        out.push_str(
            "
Nothing in the folder is shaped like it.
",
        );
    } else {
        out.push_str(
            "
Shaped like it (suggestions; none is counted or blocks):
",
        );
        for lookalike in lookalikes {
            let _ = writeln!(out, "  {}", looks_like(lookalike));
        }
        let more = number(&pointed["more"]);
        if more > 0 {
            let _ = writeln!(
                out,
                "  and {more} more {} (--all lists them)",
                if more == 1 {
                    "look-alike"
                } else {
                    "look-alikes"
                }
            );
        }
    }
    out
}

fn point_main(options: &Options, file: &str, line: u64) -> Result<(String, i32), String> {
    let mut opened = open(options)?;
    let file = from_folder(file, &opened.folder);
    let text = std::fs::read_to_string(opened.folder.join(&file))
        .map_err(|why| format!("{file}: {why}"))?;
    let Some(written) = text
        .lines()
        .nth(usize::try_from(line - 1).unwrap_or(usize::MAX))
    else {
        return Err(format!("{file} has no line {line}"));
    };
    let column = written[..written.len() - written.trim_start().len()]
        .encode_utf16()
        .count();
    let id = census(&mut opened, None)?;
    let limit = if options.all { 200 } else { 10 };
    let mut point = |column: usize| {
        run(
            &mut opened.engine,
            "flow.capability_point",
            json!({"capabilities": id, "file": file, "line": line - 1, "column": column,
                   "limit": limit}),
        )
    };
    // The line's first word may be outside the function it starts
    // (`export const f = (..) => {`): then its last, which is in it.
    let pointed = match point(column) {
        Ok(pointed) => pointed,
        Err(why) => {
            let last = written.trim_end().encode_utf16().count().saturating_sub(1);
            if last > column {
                point(last).map_err(|_| why)?
            } else {
                return Err(why);
            }
        }
    };
    if options.json {
        return Ok((pretty(&pointed), EXIT_CLEAN));
    }
    Ok((point_text(&pointed), EXIT_CLEAN))
}

/// Whether a site of a census, as JSON, is one drift read of a
/// package, sure and certain, that holds once a person confirms what
/// it reaches (docs/capabilities.md, "Confirmed").
fn awaits_confirmation(site: &Value) -> bool {
    matches!(word(&site["origin"]), "read" | "lock")
        && site["sure"] == json!(true)
        && site["certain"] == json!(true)
        && site["holds"] == json!(false)
}

fn explain_main(options: &Options, file: &str, line: u64) -> Result<(String, i32), String> {
    let mut opened = open(options)?;
    let file = from_folder(file, &opened.folder);
    let text = std::fs::read_to_string(opened.folder.join(&file))
        .map_err(|why| format!("{file}: {why}"))?;
    let Some(written) = text
        .lines()
        .nth(usize::try_from(line - 1).unwrap_or(usize::MAX))
    else {
        return Err(format!("{file} has no line {line}"));
    };
    let summary = run(
        &mut opened.engine,
        "flow.summary_start",
        json!({"workspace": opened.workspace}),
    )?["summary"]
        .as_u64()
        .ok_or("flow.summary_start gave no summary")?;
    run(
        &mut opened.engine,
        "flow.summary_wait",
        json!({"summary": summary}),
    )?;
    let id = census(&mut opened, Some(summary))?;
    let found = polled(&mut opened.engine, id, None, true)?;
    // Each site of a way of the file on the line, with its capability.
    let mut carried: Vec<Value> = Vec::new();
    for capability in each(&found["capabilities"]) {
        for group in each(&capability["groups"]) {
            for way in each(&group["ways"]) {
                if word(&way["file"]) != file {
                    continue;
                }
                for site in each(&way["shown"]) {
                    if number(&site["at"]["line"]) + 1 == line {
                        carried.push(json!({
                            "capability": capability["name"],
                            "title": capability["title"],
                            "quiet": capability["quiet"],
                            "way": way["place"],
                            "sanctioned": way["sanctioned"],
                            "site": site,
                        }));
                    }
                }
            }
        }
    }
    // How drift knows: the chain of what the line calls to its door.
    let column = written.chars().take_while(|c| c.is_whitespace()).count();
    let why = run(
        &mut opened.engine,
        "flow.why",
        json!({"summary": summary, "file": file, "line": line - 1, "column": column}),
    )
    .unwrap_or(Value::Null);
    let mut chains: Vec<Value> = Vec::new();
    let effects = if why["call"].is_object() {
        each(&why["call"]["effects"]).to_vec()
    } else {
        each(&why["function"]["effects"])
            .iter()
            .filter(|effect| {
                let first = &effect["chain"][0];
                let at = if first.is_object() {
                    &first["at"]
                } else {
                    &effect["door"]["at"]
                };
                at.is_object() && number(&at["line"]) + 1 == line
            })
            .cloned()
            .collect()
    };
    for effect in &effects {
        chains.push(json!({
            "effect": effect["effect"],
            "sure": effect["sure"],
            "lines": effect["lines"],
        }));
    }
    // What the requirements say of it there.
    let check = run(
        &mut opened.engine,
        "arch.start",
        json!({"workspace": opened.workspace}),
    )?["check"]
        .as_u64()
        .ok_or("arch.start gave no check")?;
    run(&mut opened.engine, "arch.wait", json!({"check": check}))?;
    let checked = run(&mut opened.engine, "arch.poll", json!({"check": check}))?;
    let broken: Vec<Value> = each(&checked["broken"])
        .iter()
        .filter(|broken| {
            word(&broken["file"]) == file
                && number(&broken["at"]["line"]) + 1 == line
                && broken["capability"].is_object()
        })
        .cloned()
        .collect();
    let requirements: Vec<Value> = each(&checked["requirements"])
        .iter()
        .filter(|requirement| !requirement["capability"].is_null())
        .cloned()
        .collect();
    if options.json {
        return Ok((
            pretty(&json!({
                "schema": 1,
                "file": file,
                "line": line,
                "text": written.trim(),
                "carries": carried,
                "chains": chains,
                "broken": broken,
                "requirements": requirements,
            })),
            EXIT_CLEAN,
        ));
    }
    let mut out = format!("{file}:{line}: {}\n", written.trim());
    if carried.is_empty() && chains.is_empty() {
        out.push_str("Nothing on this line carries a capability drift knows.\n");
        return Ok((out, EXIT_CLEAN));
    }
    for one in &carried {
        let site = &one["site"];
        let callee = if word(&site["name"]).is_empty() {
            word(&site["module"]).to_string()
        } else if word(&site["module"]).is_empty() {
            word(&site["name"]).to_string()
        } else {
            format!("{}.{}", word(&site["module"]), word(&site["name"]))
        };
        let _ = writeln!(
            out,
            "carries: {} ({}): {} reaches {}{}",
            word(&one["capability"]),
            word(&one["title"]),
            callee,
            word(&site["effect"]),
            if site["sure"] == json!(true) && site["holds"] != json!(false) {
                ""
            } else if awaits_confirmation(site) {
                " (not confirmed)"
            } else {
                " (not sure)"
            }
        );
        if let Some(package) = site["package"].as_object() {
            let how = match word(&site["origin"]) {
                "lock" if site["confirmed"] == json!(true) => {
                    "recorded in .drift/effects.lock, and confirmed by a person".to_string()
                }
                "lock" if awaits_confirmation(site) => format!(
                    "recorded in .drift/effects.lock, and not confirmed by a person, so it does \
                     not block (drift capabilities confirm {} {})",
                    package.get("name").and_then(Value::as_str).unwrap_or(""),
                    word(&site["effect"])
                ),
                "lock" => "recorded in .drift/effects.lock".to_string(),
                "declared" => "declared in .drift/effects.lock by a person".to_string(),
                _ => "read where it is installed, not yet recorded or confirmed, so it does not \
                      block (drift capabilities sync, then drift capabilities confirm)"
                    .to_string(),
            };
            let _ = writeln!(
                out,
                "  package: {}{}, {how}{}",
                package.get("name").and_then(Value::as_str).unwrap_or(""),
                package
                    .get("version")
                    .and_then(Value::as_str)
                    .map(|version| format!(" {version}"))
                    .unwrap_or_default(),
                if site["inside"] == json!(true) {
                    "; what it reads of the environment it uses inside, and does not hand \
                     out (not configuration)"
                } else if site["certain"] == json!(false) {
                    "; worked out through a call by a method's name inside it"
                } else {
                    ""
                }
            );
        }
        let _ = writeln!(
            out,
            "  in the way {}{}",
            word(&one["way"]),
            if one["sanctioned"] == json!(true) {
                ", which is sanctioned"
            } else {
                ""
            }
        );
    }
    for chain in &chains {
        let lines = each(&chain["lines"]);
        if lines.is_empty() {
            continue;
        }
        let _ = writeln!(
            out,
            "why {}{}:",
            word(&chain["effect"]),
            if chain["sure"] == json!(true) {
                ""
            } else {
                " (not sure)"
            }
        );
        for said in lines {
            let _ = writeln!(out, "  {}", word(said));
        }
    }
    for broken in &broken {
        let carrying = &broken["capability"];
        let state = if broken["accepted"] == json!(true) {
            "accepted"
        } else if broken["uncertain"] == json!(true) {
            "not sure: does not block"
        } else {
            "blocks"
        };
        let _ = writeln!(
            out,
            "breaks \"{}\" ({state}): {}",
            word(&broken["requirement"]),
            word(&carrying["why"])
        );
        let uses: Vec<String> = each(&carrying["use"])
            .iter()
            .map(|way| match (way["file"].as_str(), way["line"].as_u64()) {
                (Some(file), Some(line)) => {
                    format!("{}, defined at {file}:{line}", word(&way["said"]))
                }
                _ => word(&way["said"]).to_string(),
            })
            .collect();
        if !uses.is_empty() {
            let _ = writeln!(out, "  use: {}", uses.join("; or "));
        }
    }
    if broken.is_empty() {
        for one in &carried {
            let held: Vec<&Value> = requirements
                .iter()
                .filter(|requirement| requirement["capability"] == one["capability"])
                .collect();
            for requirement in held {
                let _ = writeln!(
                    out,
                    "\"{}\" lets it be here (only in {})",
                    word(&requirement["name"]),
                    each(&requirement["only_in"])
                        .iter()
                        .map(word)
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
        }
    }
    Ok((out, EXIT_CLEAN))
}

/// The breaks of a held capability that block, by a call of a package
/// the lock records, and are not accepted: what recording a package
/// makes of calls already in the folder.
/// The calls already in the folder that break a held capability
/// through what `.drift/effects.lock` says (not accepted): those that
/// block, and those that would once a person confirmed what their
/// package reaches (docs/capabilities.md, "Confirmed").
struct ThroughTheLock {
    breaking: Vec<Value>,
    waiting: Vec<Value>,
}

fn through_the_lock(opened: &mut Opened) -> Result<ThroughTheLock, String> {
    let check = run(
        &mut opened.engine,
        "arch.start",
        json!({"workspace": opened.workspace}),
    )?["check"]
        .as_u64()
        .ok_or("arch.start gave no check")?;
    run(&mut opened.engine, "arch.wait", json!({"check": check}))?;
    let checked = run(&mut opened.engine, "arch.poll", json!({"check": check}))?;
    let mut found = ThroughTheLock {
        breaking: Vec::new(),
        waiting: Vec::new(),
    };
    for broken in each(&checked["broken"]) {
        let carrying = &broken["capability"];
        if !carrying.is_object() || broken["accepted"] == json!(true) {
            continue;
        }
        if broken["uncertain"] != json!(true)
            && carrying["holds"] == json!(true)
            && matches!(carrying["origin"].as_str(), Some("lock" | "declared"))
        {
            found.breaking.push(broken.clone());
        } else if carrying["unconfirmed"].is_object() {
            found.waiting.push(broken.clone());
        }
    }
    Ok(found)
}

/// Accepts `breaking` as debt in `.drift/accepted.toml`, with `why`.
fn accept_breaking(opened: &mut Opened, breaking: &[Value], why: &str) -> Result<Value, String> {
    let breaks: Vec<Value> = breaking
        .iter()
        .map(|broken| {
            json!({
                "fingerprint": broken["fingerprint"],
                "requirement": broken["requirement"],
                "where": format!(
                    "{}:{}",
                    word(&broken["file"]),
                    number(&broken["at"]["line"]) + 1
                ),
            })
        })
        .collect();
    run(
        &mut opened.engine,
        "flow.accept",
        json!({
            "workspace": opened.workspace,
            "breaks": breaks,
            "why": why,
            "by": crate::init::who(&opened.folder),
        }),
    )
}

/// What `breaking` and `waiting` come to, for a person: the calls that
/// block now, accepted or how to accept them, and those that wait for a
/// confirmation.
fn through_the_lock_said(out: &mut String, found: &ThroughTheLock, accepted: &Value) {
    let lock = drift_flow::LOCK;
    let breaking = &found.breaking;
    if !breaking.is_empty() {
        let _ = writeln!(
            out,
            "{} in the folder {} through what {lock} records, and {} a held capability:",
            counted(breaking.len() as u64, "call", "calls"),
            if breaking.len() == 1 { "holds" } else { "hold" },
            if breaking.len() == 1 {
                "breaks"
            } else {
                "break"
            },
        );
        for broken in breaking {
            let _ = writeln!(
                out,
                "  {}:{}: {}: {}",
                word(&broken["file"]),
                number(&broken["at"]["line"]) + 1,
                word(&broken["requirement"]),
                word(&broken["capability"]["why"])
            );
        }
        if accepted.is_null() {
            let _ = writeln!(
                out,
                "They block, as anything new would. To accept them as debt: drift capabilities \
                 sync --accept (written to {}; it waits for a seal where the folder is sealed).",
                crate::accepted::ACCEPTED
            );
        } else {
            let _ = writeln!(
                out,
                "drift capabilities: accepted {} in {}{}.",
                number(&accepted["written"]),
                crate::accepted::ACCEPTED,
                if accepted["waits_for_seal"] == json!(true) {
                    "; it counts once an owner has sealed it"
                } else {
                    ""
                }
            );
        }
    }
    let waiting = &found.waiting;
    if !waiting.is_empty() {
        let _ = writeln!(
            out,
            "{} in the folder would break a held capability once a person confirms what {} \
             package reaches; until then {} said, and {} not block (drift capabilities review):",
            counted(waiting.len() as u64, "call", "calls"),
            if waiting.len() == 1 { "its" } else { "their" },
            if waiting.len() == 1 {
                "it is"
            } else {
                "they are"
            },
            if waiting.len() == 1 { "does" } else { "do" },
        );
        for broken in waiting {
            let _ = writeln!(
                out,
                "  {}:{}: {}: {}",
                word(&broken["file"]),
                number(&broken["at"]["line"]) + 1,
                word(&broken["requirement"]),
                word(&broken["capability"]["unconfirmed"]["command"])
            );
        }
    }
}

fn fs_text(path: &std::path::Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

fn sync_main(options: &Options) -> Result<(String, i32), String> {
    let mut opened = open(options)?;
    let lock_there = opened.folder.join(drift_flow::LOCK).is_file();
    let read = run(
        &mut opened.engine,
        "flow.packages_start",
        json!({"workspace": opened.workspace, "live": options.live, "recording": true}),
    )?["packages"]
        .as_u64()
        .ok_or("flow.packages_start gave no read")?;
    run(
        &mut opened.engine,
        "flow.packages_wait",
        json!({"packages": read}),
    )?;
    // A folder with no lock and nothing to record is as its packages
    // are: no lock that says nothing is written.
    let empty = !lock_there && {
        let would = run(
            &mut opened.engine,
            "flow.lock_write",
            json!({"workspace": opened.workspace, "packages": read, "dry_run": true}),
        )?;
        number(&would["packages"]) == 0
    };
    let wrote = run(
        &mut opened.engine,
        "flow.lock_write",
        json!({"workspace": opened.workspace, "packages": read,
               "dry_run": options.check || empty}),
    )?;
    let differs = wrote["differs"] == json!(true) && !empty;
    // What the lock, as written, makes of calls already in the folder.
    let held = !options.check
        && fs_text(&opened.folder.join(ASSERTIONS)).is_some_and(|text| text.contains("capability"));
    let found = if held {
        through_the_lock(&mut opened)?
    } else {
        ThroughTheLock {
            breaking: Vec::new(),
            waiting: Vec::new(),
        }
    };
    let mut accepted = Value::Null;
    if options.accept && !found.breaking.is_empty() {
        accepted = accept_breaking(
            &mut opened,
            &found.breaking,
            "there when drift capabilities sync recorded its package",
        )?;
    }
    let exit = if options.check && differs {
        EXIT_BLOCKED
    } else {
        EXIT_CLEAN
    };
    if options.json {
        let mut said = wrote.clone();
        said["breaking"] = json!(found.breaking);
        said["not_confirmed"] = json!(found.waiting);
        said["accepted"] = accepted;
        return Ok((pretty(&said), exit));
    }
    let lock = drift_flow::LOCK;
    let mut out = String::new();
    if empty {
        let _ = writeln!(
            out,
            "drift capabilities sync: no package to record, and no {lock}: nothing is written."
        );
    }
    let lines = each(&wrote["changes"]["lines"]);
    match (differs, options.check) {
        (false, _) if empty => {}
        (false, _) => {
            let _ = writeln!(
                out,
                "drift capabilities sync: {lock} is as the packages are ({}).",
                counted(number(&wrote["packages"]), "package", "packages")
            );
        }
        (true, true) => {
            let _ = writeln!(
                out,
                "drift capabilities sync: {lock} is not as the packages are; drift capabilities \
                 sync would change it:"
            );
        }
        (true, false) => {
            let _ = writeln!(
                out,
                "drift capabilities sync: wrote {lock} ({}):",
                counted(number(&wrote["packages"]), "package", "packages")
            );
        }
    }
    for line in lines {
        let _ = writeln!(out, "  {}", word(line));
    }
    let unknown: Vec<&str> = each(&wrote["unknown"]).iter().map(word).collect();
    if !unknown.is_empty() {
        let _ = writeln!(
            out,
            "Not installed here and in no lock, so what they do is not known: {}",
            unknown.join(", ")
        );
    }
    not_recorded_said(&mut out, &wrote["not_recorded"]);
    through_the_lock_said(&mut out, &found, &accepted);
    if differs && !options.check {
        let sealing = opened.folder.join(crate::owners::OWNERS).is_file();
        if sealing {
            let _ = writeln!(
                out,
                "This waits for a seal: it counts once an owner has read it and run: {}",
                crate::seal::HOW
            );
        }
    }
    Ok((out, exit))
}

pub(crate) fn freeze_option(said: &str) -> Result<(String, String), String> {
    let (cap, place) = said
        .split_once('=')
        .filter(|(name, helper)| !name.is_empty() && helper.contains("::"))
        .ok_or("--freeze needs CAP=FILE::FUNCTION")?;
    Ok((cap.to_owned(), place.to_owned()))
}

pub(crate) fn legacy_preview(answer: &Value, all: bool) -> String {
    let mut out = String::new();
    for choice in each(&answer["legacy"]) {
        let heading = if choice["selected"] == true {
            "Freeze new calls to"
        } else if all {
            "Optional legacy helper"
        } else {
            continue;
        };
        let _ = writeln!(out, "{heading} {}", word(&choice["helper"]));
        for caller in each(&choice["callers"]) {
            let _ = writeln!(out, "  existing call {}", word(caller));
        }
        for caller in each(&choice["ambiguous"]) {
            let _ = writeln!(out, "  ambiguous call {}", word(caller));
        }
    }
    out
}

fn choose_main(
    options: &Options,
    chosen: &[(String, Vec<String>)],
) -> Result<(String, i32), String> {
    let mut opened = open(options)?;
    let id = census(&mut opened, None)?;
    let by = crate::init::who(&opened.folder);
    let mut answers = Vec::new();
    for (capability, places) in chosen {
        let mut args = json!({
            "capabilities": id,
            "capability": capability,
            "sanctioned": places,
        });
        if let Some(helpers) = options.freeze.get(capability) {
            args["freeze"] = json!(helpers);
        }
        if !options.packages.is_empty() {
            args["packages"] = json!(options.packages);
        }
        if options.no_unrecorded {
            args["no_unrecorded"] = json!(true);
        }
        if options.sealed {
            args["sealed"] = json!(true);
        }
        let answer = if options.dry_run {
            run(&mut opened.engine, "flow.capabilities_propose", args)
        } else {
            args["accept"] = json!(!options.no_accept);
            args["by"] = json!(by);
            run(&mut opened.engine, "flow.capabilities_promote", args)
        }
        .map_err(|why| format!("choose {capability}: {why}"))?;
        answers.push(answer);
    }
    // The places sealed are held from here on: each as it is now.
    let taken = if options.sealed && !options.dry_run {
        fingerprints_taken(&mut opened)?.taken
    } else {
        Vec::new()
    };
    if options.json {
        let mut said = json!({
            "schema": 1,
            "drift": drift_kernel::version(),
            "folder": opened.folder.to_string_lossy(),
            "dry_run": options.dry_run,
            "chosen": answers,
        });
        if options.sealed {
            said["sealed"] = json!(taken);
        }
        return Ok((pretty(&said), EXIT_CLEAN));
    }
    let mut out = String::new();
    for answer in &answers {
        out.push_str(&choice_text(answer, options));
    }
    for one in &taken {
        let _ = writeln!(
            out,
            "{} is sealed as it is now ({}): a change to it, or a second definition, breaks \
             \"{}\" until its fingerprint is taken again (drift capabilities fingerprint).",
            word(&one["place"]),
            word(&one["now"]),
            word(&one["requirement"]),
        );
    }
    let wrote = answers
        .iter()
        .any(|answer| answer["wrote"]["flow"] == json!(true));
    if options.dry_run {
        out.push_str("\nNothing was written (--dry-run).\n");
    } else if wrote {
        if answers
            .iter()
            .any(|answer| answer["waits_for_seal"] == json!(true))
        {
            let _ = writeln!(
                out,
                "\nThis waits for a seal: it counts once an owner has read it and run: {}",
                crate::seal::HOW
            );
        }
        out.push_str("Only what is new blocks now; commit what was written in .drift.\n");
    }
    Ok((out, EXIT_CLEAN))
}

/// What taking the fingerprints of the sealed places came to.
struct Taken {
    /// Each fingerprint written, `{requirement, place, stored, now}`.
    taken: Vec<Value>,
    /// How many places the folder's requirements seal.
    sealed: usize,
    /// Whether what was written waits for an owner's seal.
    waits_for_seal: bool,
}

/// Takes the fingerprint of every sealed place that is not as its
/// entry says, as a check finds them (so that what is written is what
/// a check compares), and writes each to `.drift/flow.toml`.
fn fingerprints_taken(opened: &mut Opened) -> Result<Taken, String> {
    let check = run(
        &mut opened.engine,
        "arch.start",
        json!({"workspace": opened.workspace}),
    )?["check"]
        .as_u64()
        .ok_or("arch.start gave no check")?;
    run(&mut opened.engine, "arch.wait", json!({"check": check}))?;
    let checked = run(&mut opened.engine, "arch.poll", json!({"check": check}))?;
    let sealed = each(&checked["requirements"])
        .iter()
        .map(|requirement| each(&requirement["sealed"]).len())
        .sum();
    let taken: Vec<Value> = each(&checked["broken"])
        .iter()
        .filter(|broken| broken["way"].is_object())
        .map(|broken| {
            json!({
                "requirement": broken["requirement"],
                "place": broken["way"]["place"],
                "stored": broken["way"]["stored"],
                "now": broken["way"]["now"],
            })
        })
        .collect();
    if taken.is_empty() {
        return Ok(Taken {
            taken,
            sealed,
            waits_for_seal: false,
        });
    }
    let edits: Vec<Value> = taken
        .iter()
        .map(|one| {
            json!({
                "op": "seal_way",
                "requirement": one["requirement"],
                "place": one["place"],
                "fingerprint": one["now"],
            })
        })
        .collect();
    run(
        &mut opened.engine,
        "flow.config_edit",
        json!({"workspace": opened.workspace, "edits": edits}),
    )?;
    Ok(Taken {
        taken,
        sealed,
        waits_for_seal: opened.folder.join(crate::owners::OWNERS).is_file(),
    })
}

fn fingerprint_main(options: &Options) -> Result<(String, i32), String> {
    let mut opened = open(options)?;
    let found = fingerprints_taken(&mut opened)?;
    if options.json {
        return Ok((
            pretty(&json!({
                "schema": 1,
                "drift": drift_kernel::version(),
                "folder": opened.folder.to_string_lossy(),
                "sealed": found.sealed,
                "taken": found.taken,
                "waits_for_seal": found.waits_for_seal,
            })),
            EXIT_CLEAN,
        ));
    }
    let mut out = String::new();
    if found.sealed == 0 {
        let _ = writeln!(
            out,
            "No requirement seals a place: nothing was written. To hold a sanctioned function \
             as it is, list its place under sealed in its requirement in {ASSERTIONS} (or: drift \
             capabilities choose CAP=PLACE --sealed)."
        );
        return Ok((out, EXIT_CLEAN));
    }
    if found.taken.is_empty() {
        let _ = writeln!(
            out,
            "Every sealed place is as its fingerprint says: nothing was written."
        );
        return Ok((out, EXIT_CLEAN));
    }
    let _ = writeln!(out, "Sealed places, as they are now:");
    for one in &found.taken {
        let _ = writeln!(
            out,
            "  {}: {} ({})",
            word(&one["place"]),
            word(&one["now"]),
            match one["stored"].as_str() {
                Some(stored) => format!("it was {stored}"),
                None => "none was taken before".to_string(),
            }
        );
    }
    let _ = writeln!(out, "Written to {ASSERTIONS}.");
    if found.waits_for_seal {
        let _ = writeln!(
            out,
            "This waits for a seal: it counts once an owner has read what changed at these \
             places and run: {}",
            crate::seal::HOW
        );
    }
    Ok((out, EXIT_CLEAN))
}

/// Every package the census `id` suggests claiming.
fn unclaimed_all(engine: &mut Engine, id: u64) -> Result<Vec<Value>, String> {
    let mut all = Vec::new();
    loop {
        let page = run(
            engine,
            "flow.capabilities_unclaimed",
            json!({"capabilities": id, "offset": all.len(), "limit": PAGE}),
        )?;
        all.extend(each(&page["unclaimed"]).iter().cloned());
        if number(&page["more"]) == 0 || each(&page["unclaimed"]).is_empty() {
            return Ok(all);
        }
    }
}

/// What waits for a seal, said once something was written.
fn seal_said(out: &mut String, answer: &Value) {
    if answer["waits_for_seal"] == json!(true) {
        let _ = writeln!(
            out,
            "This waits for a seal: it counts once an owner has read it and run: {}",
            crate::seal::HOW
        );
    }
}

/// Every package the census `id` says waits for a person to confirm it.
fn unconfirmed_all(engine: &mut Engine, id: u64) -> Result<Vec<Value>, String> {
    let mut all = Vec::new();
    loop {
        let page = run(
            engine,
            "flow.capabilities_review",
            json!({"capabilities": id, "offset": all.len(), "limit": PAGE}),
        )?;
        all.extend(each(&page["unconfirmed"]).iter().cloned());
        if number(&page["more"]) == 0 || each(&page["unconfirmed"]).is_empty() {
            return Ok(all);
        }
    }
}

/// A package waiting for a confirmation, on its lines: how far it is
/// called, each effect with what drift read to the door, where it is
/// first called, and what to run.
fn unconfirmed_said(one: &Value) -> String {
    let mut said = word(&one["package"]).to_string();
    if let Some(version) = one["version"].as_str() {
        let _ = write!(said, " {version}");
    }
    let _ = write!(
        said,
        " ({}): {}, {}",
        if one["how"] == json!("lock") {
            "recorded in the lock"
        } else {
            "read where it is installed, not recorded"
        },
        counted(number(&one["files"]), "file", "files"),
        counted(number(&one["calls"]), "call", "calls")
    );
    for effect in each(&one["effects"]) {
        let capabilities: Vec<&str> = each(&effect["capabilities"]).iter().map(word).collect();
        let names: Vec<&str> = each(&effect["names"]).iter().map(word).collect();
        let _ = write!(
            said,
            "\n    {} ({}): {}, {}; {} reaches it through {}",
            word(&effect["effect"]),
            capabilities.join(", "),
            counted(number(&effect["files"]), "file", "files"),
            counted(number(&effect["calls"]), "call", "calls"),
            names.join(", "),
            word(&effect["via"])
        );
        for line in each(&effect["chain"]) {
            let _ = write!(said, "\n      {}", word(line));
        }
    }
    let confirmed: Vec<&str> = each(&one["confirmed"]).iter().map(word).collect();
    if !confirmed.is_empty() {
        let _ = write!(said, "\n    confirmed already: {}", confirmed.join(", "));
    }
    evidence_said(&mut said, one);
    if one["first"].is_object() {
        let _ = write!(
            said,
            "\n    first called at {}:{}",
            word(&one["first"]["file"]),
            number(&one["first"]["at"]["line"]) + 1
        );
    }
    let _ = write!(said, "\n    to confirm: {}", word(&one["command"]));
    said
}

/// `drift capabilities review`: the packages whose calls wait for a
/// person to confirm what drift read of them.
fn review_main(options: &Options) -> Result<(String, i32), String> {
    let mut opened = open(options)?;
    let id = census(&mut opened, None)?;
    let waiting = unconfirmed_all(&mut opened.engine, id)?;
    if options.json {
        let mut report = json!({
            "schema": 1,
            "drift": drift_kernel::version(),
            "folder": opened.folder.to_string_lossy(),
            "unconfirmed": waiting,
        });
        from_one(&mut report);
        return Ok((pretty(&report), EXIT_CLEAN));
    }
    let lock = drift_flow::LOCK;
    let mut out = String::new();
    if waiting.is_empty() {
        let _ = writeln!(
            out,
            "drift capabilities review: no package waits for a confirmation: what the folder's \
             calls of its packages reach is confirmed or declared by a person, a guess, or \
             quiet."
        );
        return Ok((out, EXIT_CLEAN));
    }
    let _ = writeln!(
        out,
        "drift capabilities review: {} the folder calls {} what a capability is by what drift \
         read of {}, and no person confirmed it in {lock}. Until one does, {} said and never \
         block. Read what drift read, then confirm what you vouch for:",
        counted(waiting.len() as u64, "package", "packages"),
        if waiting.len() == 1 {
            "reaches"
        } else {
            "reach"
        },
        if waiting.len() == 1 { "it" } else { "them" },
        if waiting.len() == 1 {
            "its calls are"
        } else {
            "their calls are"
        },
    );
    for one in &waiting {
        let _ = writeln!(out, "\n  {}", unconfirmed_said(one));
    }
    let _ = writeln!(
        out,
        "\nA confirmation is of an effect by its exact name (net does not confirm net.http); \
         drift capabilities unconfirm takes one back."
    );
    Ok((out, EXIT_CLEAN))
}

/// `drift capabilities confirm` and `unconfirm`: a person's word on
/// what drift read of a package, written to `.drift/effects.lock`.
fn confirmation_main(
    options: &Options,
    package: &str,
    effects: &[String],
    confirm: bool,
) -> Result<(String, i32), String> {
    let mut opened = open(options)?;
    let asked = if confirm { "confirm" } else { "unconfirm" };
    let mut args = json!({
        "workspace": opened.workspace,
        "package": package,
        "effects": effects,
    });
    if let Some(language) = &options.language {
        args["language"] = json!(language);
    }
    let answer = run(
        &mut opened.engine,
        &format!("flow.capabilities_{asked}"),
        args,
    )
    .map_err(|why| format!("{asked} {package}: {why}"))?;
    // What the lock, as written, makes of calls already in the folder.
    let held =
        fs_text(&opened.folder.join(ASSERTIONS)).is_some_and(|text| text.contains("capability"));
    let found = if held && answer["written"] == json!(true) {
        through_the_lock(&mut opened)?
    } else {
        ThroughTheLock {
            breaking: Vec::new(),
            waiting: Vec::new(),
        }
    };
    let mut accepted = Value::Null;
    if options.accept && !found.breaking.is_empty() {
        accepted = accept_breaking(
            &mut opened,
            &found.breaking,
            &format!("there when {package} was confirmed"),
        )?;
    }
    if options.json {
        let mut said = answer.clone();
        said["breaking"] = json!(found.breaking);
        said["not_confirmed"] = json!(found.waiting);
        said["accepted"] = accepted;
        return Ok((pretty(&said), EXIT_CLEAN));
    }
    let lock = drift_flow::LOCK;
    let changed: Vec<&str> = each(&answer[if confirm { "added" } else { "removed" }])
        .iter()
        .map(word)
        .collect();
    let now: Vec<&str> = each(&answer["confirmed"]).iter().map(word).collect();
    let name = word(&answer["package"]);
    let mut out = String::new();
    match (confirm, changed.is_empty()) {
        (true, false) => {
            let _ = writeln!(
                out,
                "{name}: confirmed {} in {lock}: calls of it that reach {} block from now on \
                 where they break a requirement.",
                changed.join(", "),
                if changed.len() == 1 { "it" } else { "them" }
            );
        }
        (true, true) => {
            let _ = writeln!(
                out,
                "{name}: {} confirmed already: nothing was written.",
                match now.len() {
                    0 => "nothing it reaches certainly is".to_string(),
                    1 => format!("{} is", now[0]),
                    _ => format!("{} are", now.join(", ")),
                }
            );
        }
        (false, false) => {
            let _ = writeln!(
                out,
                "{name}: took back {} in {lock}: calls of it that reach {} are said from now \
                 on, and do not block.",
                changed.join(", "),
                if changed.len() == 1 { "it" } else { "them" }
            );
        }
        (false, true) => {
            let _ = writeln!(
                out,
                "{name}: nothing of what was asked is confirmed: nothing was written."
            );
        }
    }
    if answer["written"] == json!(true) {
        for line in each(&answer["lines"]) {
            let _ = writeln!(out, "  {}", word(line));
        }
        through_the_lock_said(&mut out, &found, &accepted);
        seal_said(&mut out, &answer);
    }
    Ok((out, EXIT_CLEAN))
}

/// `record PACKAGE... --none`: each package recorded in the lock as a
/// person's, reaching nothing.
fn record_main(options: &Options, packages: &[String]) -> Result<(String, i32), String> {
    let mut opened = open(options)?;
    let mut args = json!({
        "workspace": opened.workspace,
        "packages": packages,
        "none": options.none,
    });
    if let Some(language) = &options.language {
        args["language"] = json!(language);
    }
    let answer = run(&mut opened.engine, "flow.capabilities_record", args)
        .map_err(|why| format!("record {}: {why}", packages.join(" ")))?;
    if options.json {
        return Ok((pretty(&answer), EXIT_CLEAN));
    }
    let lock = drift_flow::LOCK;
    let mut out = String::new();
    let recorded: Vec<String> = each(&answer["recorded"])
        .iter()
        .map(|one| format!("{} ({})", word(&one["name"]), word(&one["language"])))
        .collect();
    let _ = writeln!(
        out,
        "drift capabilities record: {} in {lock}, as reaching nothing:",
        recorded.join(", ")
    );
    for line in each(&answer["lines"]) {
        let _ = writeln!(out, "  {}", word(line));
    }
    not_recorded_said(&mut out, &answer["not_recorded"]);
    seal_said(&mut out, &answer);
    Ok((out, EXIT_CLEAN))
}

/// What the folder's manifests list that the lock still does not
/// record, a line each at its line, and what records them.
fn not_recorded_said(out: &mut String, not_recorded: &Value) {
    let left = each(not_recorded);
    if left.is_empty() {
        return;
    }
    let _ = writeln!(
        out,
        "Listed in a manifest and not recorded in {} (installed nowhere drift looks; where new \
         packages block, a commit that adds one is refused):",
        drift_flow::LOCK
    );
    let mut names: Vec<&str> = Vec::new();
    for one in left {
        let _ = writeln!(
            out,
            "  {}:{} {}",
            word(&one["file"]),
            number(&one["at"]["line"]) + 1,
            word(&one["name"])
        );
        if !names.contains(&word(&one["name"])) {
            names.push(word(&one["name"]));
        }
    }
    let _ = writeln!(
        out,
        "Install them and run drift capabilities sync, or record them as reaching nothing: \
         drift capabilities record {} --none",
        names.join(" ")
    );
}

fn claim_main(options: &Options, package: &str, capability: &str) -> Result<(String, i32), String> {
    let mut opened = open(options)?;
    let id = census(&mut opened, None)?;
    let answer = run(
        &mut opened.engine,
        "flow.capabilities_claim",
        json!({"capabilities": id, "package": package, "capability": capability}),
    )
    .map_err(|why| format!("claim {package}: {why}"))?;
    if options.json {
        return Ok((pretty(&answer), EXIT_CLEAN));
    }
    let mut out = format!(
        "{package} is claimed for {capability}: its calls carry it from now on{}.\n",
        match each(&answer["claims"]) {
            [] => String::new(),
            claims => format!(
                " where they reach {}",
                claims.iter().map(word).collect::<Vec<_>>().join(" or ")
            ),
        }
    );
    if answer["written"] == json!(true) {
        let _ = writeln!(out, "Written to {ASSERTIONS}.");
        seal_said(&mut out, &answer);
    } else {
        out.push_str("It was claimed already: nothing was written.\n");
    }
    Ok((out, EXIT_CLEAN))
}

fn dismiss_main(
    options: &Options,
    package: &str,
    capability: Option<&str>,
) -> Result<(String, i32), String> {
    let mut opened = open(options)?;
    let capabilities: Vec<String> = match capability {
        Some(capability) => vec![capability.to_string()],
        None => {
            let id = census(&mut opened, None)?;
            let suggested = unclaimed_all(&mut opened.engine, id)?;
            let one = suggested
                .iter()
                .find(|one| word(&one["package"]) == package)
                .ok_or_else(|| {
                    format!(
                        "{package} is not suggested for any capability: say which to dismiss it \
                         for (dismiss {package} CAPABILITY)"
                    )
                })?;
            each(&one["could"])
                .iter()
                .map(|could| word(&could["capability"]).to_string())
                .collect()
        }
    };
    let edits: Vec<Value> = capabilities
        .iter()
        .map(|capability| {
            json!({"op": "dismiss_package", "capability": capability, "package": package})
        })
        .collect();
    let answer = run(
        &mut opened.engine,
        "flow.config_edit",
        json!({"workspace": opened.workspace, "edits": edits}),
    )
    .map_err(|why| format!("dismiss {package}: {why}"))?;
    if options.json {
        return Ok((pretty(&answer), EXIT_CLEAN));
    }
    let mut out = format!(
        "{package} is not suggested for {} again.\n",
        capabilities.join(" or ")
    );
    if answer["changed"] == json!(true) {
        let _ = writeln!(out, "Written to {ASSERTIONS}.");
    }
    Ok((out, EXIT_CLEAN))
}

/// What choosing one way wrote, or would write.
fn choice_text(answer: &Value, options: &Options) -> String {
    let mut out = String::new();
    out.push_str(&legacy_preview(answer, options.dry_run));
    let requirement = &answer["requirement"];
    let places: Vec<&str> = each(&requirement["only_in"]).iter().map(word).collect();
    let _ = writeln!(
        out,
        "\n{}: {} ({}) only in {}",
        word(&requirement["name"]),
        word(&answer["title"]),
        word(&answer["capability"]),
        places.join(" and ")
    );
    let _ = writeln!(out, "  Its message: {}", word(&requirement["message"]));
    if let Some(already) = answer["already"].as_str() {
        let _ = writeln!(out, "  Added to the requirement there was: {already}");
    }
    let _ = writeln!(
        out,
        "  {} {ASSERTIONS}:",
        if options.dry_run {
            "Would be written to"
        } else {
            "Written to"
        }
    );
    for line in word(&answer["written"]).trim().lines() {
        let _ = writeln!(out, "    {line}");
    }
    let lock = each(&answer["lock_changes"]);
    if !lock.is_empty() {
        let _ = writeln!(
            out,
            "  {} {}:",
            if options.dry_run {
                "Would be recorded in"
            } else {
                "Recorded in"
            },
            drift_flow::LOCK
        );
        for line in lock {
            let _ = writeln!(out, "    {}", word(line));
        }
    }
    let blocking = each(&answer["blocking"]);
    let unsure = each(&answer["not_sure"]);
    let _ = writeln!(
        out,
        "  Today: {} would block, {} drift is not sure of, {} inside the way",
        counted(blocking.len() as u64, "call", "calls"),
        unsure.len(),
        number(&answer["allowed"])
    );
    for broken in blocking.iter().chain(unsure) {
        let within = match broken["function"].as_str() {
            Some(name) if !name.is_empty() => format!(" in {name}"),
            _ => String::new(),
        };
        let _ = writeln!(
            out,
            "    {}{within}  {}{}",
            word(&broken["where"]),
            word(&broken["callee"]),
            if broken["holds"] == json!(true) {
                ""
            } else {
                " (not sure)"
            }
        );
    }
    if !options.dry_run {
        let accepted = number(&answer["wrote"]["accepted"]);
        if options.no_accept {
            out.push_str("  Nothing was accepted: what breaks it today blocks.\n");
        } else if accepted > 0 {
            let _ = writeln!(
                out,
                "  Accepted {} in {} as debt to pay down.",
                counted(accepted, "break", "breaks"),
                crate::accepted::ACCEPTED
            );
        }
    }
    out
}

/// `drift capabilities` with `args`: what it prints, and its exit
/// status.
#[must_use]
pub fn main(args: &[String]) -> i32 {
    let options = match Options::parse(args) {
        Ok(options) => options,
        Err(why) => {
            eprintln!("drift capabilities: {why}\n\n{USAGE}");
            return EXIT_BAD;
        }
    };
    if options.help {
        print!("{USAGE}");
        return EXIT_CLEAN;
    }
    let done = match &options.doing {
        Doing::Census => census_main(&options),
        Doing::Policy(path) => policy_main(&options, path),
        Doing::Explain { file, line } => explain_main(&options, file, *line),
        Doing::Point { file, line } => point_main(&options, file, *line),
        Doing::Sync => sync_main(&options),
        Doing::Fingerprint => fingerprint_main(&options),
        Doing::Review => review_main(&options),
        Doing::Record { packages } => record_main(&options, packages),
        Doing::Confirm { package, effects } => confirmation_main(&options, package, effects, true),
        Doing::Unconfirm { package, effects } => {
            confirmation_main(&options, package, effects, false)
        }
        Doing::Choose(chosen) => choose_main(&options, chosen),
        Doing::Claim {
            package,
            capability,
        } => claim_main(&options, package, capability),
        Doing::Dismiss {
            package,
            capability,
        } => dismiss_main(&options, package, capability.as_deref()),
    };
    match done {
        Ok((said, exit)) => {
            print!("{said}");
            exit
        }
        Err(why) => {
            eprintln!("drift capabilities: {why}");
            EXIT_BAD
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_string()).collect()
    }

    #[test]
    fn the_folder_of_record_is_its_last_word_only_when_no_manifest_lists_it() {
        let settle = |words: &[&str], dirs: &[&str], listed: &[&str]| {
            let mut packages = args(words);
            let folder = record_folder(
                &mut packages,
                |word| dirs.contains(&word),
                |word| listed.contains(&word),
            );
            (packages, folder)
        };
        // No folder among them: all packages.
        assert_eq!(
            settle(&["left-pad", "is-even"], &[], &[]),
            (args(&["left-pad", "is-even"]), Ok(None))
        );
        // A folder last, which no manifest lists: the folder.
        assert_eq!(
            settle(&["left-pad", "app"], &["app"], &[]),
            (args(&["left-pad"]), Ok(Some(PathBuf::from("app"))))
        );
        // A folder last that a manifest lists: the package.
        assert_eq!(
            settle(&["config"], &["config"], &["config"]),
            (args(&["config"]), Ok(None))
        );
        assert_eq!(
            settle(
                &["config", "i18n"],
                &["config", "i18n"],
                &["config", "i18n"]
            ),
            (args(&["config", "i18n"]), Ok(None))
        );
        // Only the last is asked about: a folder before it is a package.
        assert_eq!(
            settle(&["config", "app"], &["config", "app"], &[]),
            (args(&["config"]), Ok(Some(PathBuf::from("app"))))
        );
        assert_eq!(
            settle(&["app", "left-pad"], &["app"], &[]),
            (args(&["app", "left-pad"]), Ok(None))
        );
        // A folder alone names no package.
        let (_, alone) = settle(&["app"], &["app"], &[]);
        assert!(alone.unwrap_err().contains("record app --none ."));
    }

    #[test]
    fn a_folder_after_the_options_of_record_leaves_every_word_a_package() {
        // `/` is a folder wherever the tests run: after the options it
        // is the folder, and before them, as it was.
        let options = Options::parse(&args(&["record", "/", "left-pad", "--none", "/"])).unwrap();
        assert_eq!(
            options.doing,
            Doing::Record {
                packages: args(&["/", "left-pad"])
            }
        );
        assert_eq!(options.path, Some(PathBuf::from("/")));
        let options = Options::parse(&args(&["record", "left-pad", "/", "--none"])).unwrap();
        assert_eq!(
            options.doing,
            Doing::Record {
                packages: args(&["left-pad"])
            }
        );
        assert_eq!(options.path, Some(PathBuf::from("/")));
    }

    #[test]
    fn review_confirm_and_unconfirm_are_read_with_their_effects_and_the_folder() {
        assert_eq!(
            Options::parse(&args(&["review", "--json"])).unwrap().doing,
            Doing::Review
        );
        let confirm = Options::parse(&args(&[
            "confirm", "pg", "db", "net.raw", "app", "--accept",
        ]))
        .unwrap();
        assert_eq!(
            confirm.doing,
            Doing::Confirm {
                package: "pg".to_string(),
                effects: vec!["db".to_string(), "net.raw".to_string()],
            }
        );
        assert_eq!(confirm.path, Some(PathBuf::from("app")));
        assert!(confirm.accept);
        // No effect named: every one recorded as certain.
        let all = Options::parse(&args(&["confirm", "octokit"])).unwrap();
        assert_eq!(
            all.doing,
            Doing::Confirm {
                package: "octokit".to_string(),
                effects: Vec::new(),
            }
        );
        let unconfirm =
            Options::parse(&args(&["unconfirm", "pg", "--language", "javascript"])).unwrap();
        assert_eq!(
            unconfirm.doing,
            Doing::Unconfirm {
                package: "pg".to_string(),
                effects: Vec::new(),
            }
        );
        assert_eq!(unconfirm.language.as_deref(), Some("javascript"));
        // A package is needed, there is no blanket flag, and taking
        // back accepts nothing.
        assert!(Options::parse(&args(&["confirm"])).is_err());
        assert!(Options::parse(&args(&["confirm", "--all"])).is_err());
        assert!(Options::parse(&args(&["unconfirm", "pg", "--accept"])).is_err());
        assert!(Options::parse(&args(&["review", "--language", "go"])).is_err());
    }

    #[test]
    fn what_is_asked_is_read() {
        let census = Options::parse(&args(&["shop", "--capability", "http", "--all"])).unwrap();
        assert_eq!(census.doing, Doing::Census);
        assert_eq!(census.path, Some("shop".into()));
        assert_eq!(census.capability.as_deref(), Some("http"));
        assert!(census.all);
        let explain = Options::parse(&args(&["explain", "app/sync.py:4", "--json"])).unwrap();
        assert_eq!(
            explain.doing,
            Doing::Explain {
                file: "app/sync.py".into(),
                line: 4
            }
        );
        let point = Options::parse(&args(&["point", "app/money.py:4"])).unwrap();
        assert_eq!(
            point.doing,
            Doing::Point {
                file: "app/money.py".into(),
                line: 4
            }
        );
        assert!(Options::parse(&args(&["point", "app/money.py"])).is_err());
        assert!(Options::parse(&args(&["explain", "app/sync.py"])).is_err());
        assert!(Options::parse(&args(&["explain", "app/sync.py:0"])).is_err());
        let sync = Options::parse(&args(&["sync", "--check"])).unwrap();
        assert_eq!(sync.doing, Doing::Sync);
        assert!(sync.check);
        assert!(Options::parse(&args(&["--check"])).is_err());
        let choose = Options::parse(&args(&[
            "choose",
            "http=app/net/client.py::request, app/net/**",
            "config=app/settings.py::setting",
            "--package",
            "httpx",
            "--no-accept",
        ]))
        .unwrap();
        assert_eq!(
            choose.doing,
            Doing::Choose(vec![
                (
                    "http".into(),
                    vec!["app/net/client.py::request".into(), "app/net/**".into()]
                ),
                ("config".into(), vec!["app/settings.py::setting".into()]),
            ])
        );
        assert_eq!(choose.packages, ["httpx"]);
        assert!(choose.no_accept);
        assert!(Options::parse(&args(&["choose", "http"])).is_err());
        assert!(Options::parse(&args(&["choose"])).is_err());
        assert!(Options::parse(&args(&["--package", "httpx"])).is_err());
    }

    #[test]
    fn claim_and_dismiss_are_read() {
        let claim = Options::parse(&args(&["claim", "pg", "database", "--json"])).unwrap();
        assert_eq!(
            claim.doing,
            Doing::Claim {
                package: "pg".into(),
                capability: "database".into()
            }
        );
        assert!(claim.json);
        assert!(Options::parse(&args(&["claim", "pg"])).is_err());
        let dismiss = Options::parse(&args(&["dismiss", "crypto-js"])).unwrap();
        assert_eq!(
            dismiss.doing,
            Doing::Dismiss {
                package: "crypto-js".into(),
                capability: None
            }
        );
        let dismiss = Options::parse(&args(&["dismiss", "crypto-js", "hashing", "/x/y"])).unwrap();
        assert_eq!(
            dismiss.doing,
            Doing::Dismiss {
                package: "crypto-js".into(),
                capability: Some("hashing".into())
            }
        );
        assert_eq!(dismiss.path, Some("/x/y".into()));
    }

    #[test]
    fn unclaimed_packages_are_said_after_the_census() {
        let found = json!({
            "files": 3,
            "capabilities": [],
            "unclaimed": [{
                "package": "pg", "version": "8.11.0", "known": "reaches only a socket",
                "files": 4, "calls": 9,
                "could": [{"capability": "database", "words": ["query"]}, {"capability": "http", "words": []}],
            }],
            "unclaimed_more": 2,
        });
        let text = census_text("/app", &found, false);
        assert!(
            text.contains(
                "  pg 8.11.0: reaches only a socket; 4 files, 9 calls\n    could be: database (query), http\n    and 2 more"
            ),
            "{text}"
        );
        assert!(
            text.contains("drift capabilities claim pg database"),
            "{text}"
        );
    }

    #[test]
    fn the_constants_a_package_carries_are_said_as_evidence() {
        let evidence = json!([{
            "set": "SHA-256 round constants", "capability": "hashing",
            "found": 64, "needed": 16, "of": 64, "file": "tinysha/index.js", "line": 3,
            "said": "contains 64 of 64 SHA-256 round constants (tinysha/index.js:4)",
        }]);
        let found = json!({
            "files": 3,
            "capabilities": [],
            "unclaimed": [{
                "package": "tinysha", "version": "1.0.0",
                "known": "reaches no door: code of its own", "files": 1, "calls": 1,
                "could": [{"capability": "hashing", "words": [],
                           "constants": ["SHA-256 round constants"]}],
                "constants": evidence,
            }],
        });
        let text = census_text("/app", &found, false);
        assert!(
            text.contains(
                "  tinysha 1.0.0: reaches no door: code of its own; 1 file, 1 call\n    \
                 could be: hashing\n    \
                 evidence for hashing: contains 64 of 64 SHA-256 round constants \
                 (tinysha/index.js:4)\n"
            ),
            "{text}"
        );
        // In the review, next to what drift read: it never blocks.
        let waiting = json!({
            "package": "wire", "version": "2.0.0", "how": "read", "files": 1, "calls": 1,
            "effects": [{"effect": "net.raw", "capabilities": ["network"], "via": "net.connect",
                         "chain": ["wire/index.js:7  attach reaches net.connect: net.raw"],
                         "names": ["wire.attach"], "files": 1, "calls": 1}],
            "confirmed": [],
            "first": {"file": "mix.js", "at": {"line": 7}},
            "command": "drift capabilities confirm wire net.raw",
            "constants": [{
                "set": "Postgres startup codes", "capability": "database",
                "found": 2, "needed": 2, "of": 4, "file": "wire/index.js", "line": 2,
                "said": "contains 2 of 4 Postgres startup codes (wire/index.js:3)",
            }],
        });
        assert_eq!(
            unconfirmed_said(&waiting),
            "wire 2.0.0 (read where it is installed, not recorded): 1 file, 1 call\n    \
             net.raw (network): 1 file, 1 call; wire.attach reaches it through net.connect\n      \
             wire/index.js:7  attach reaches net.connect: net.raw\n    \
             evidence for database: contains 2 of 4 Postgres startup codes (wire/index.js:3)\n    \
             first called at mix.js:8\n    \
             to confirm: drift capabilities confirm wire net.raw"
        );
    }

    #[test]
    fn the_census_reads_at_a_glance() {
        let way = |place: &str, kind: &str, callers: u64, sure: bool, sanctioned: bool| {
            let (file, function) = place.split_once("::").unwrap_or((place, ""));
            json!({"kind": kind, "file": file, "place": place,
                   "function": if function.is_empty() { Value::Null } else { json!(function) },
                   "callers": callers, "unsure_callers": 0, "sure": sure,
                   "sanctioned": sanctioned})
        };
        let found = json!({
            "files": 9, "tests_left_out": 1,
            "capabilities": [
                {"name": "http", "title": "Calls out over HTTP", "quiet": false,
                 "ways_total": 3, "ways_sure": 2, "vias": 2, "files": 3, "more": 0,
                 "sanctioned": ["app/net/client.py::request"],
                 "groups": [
                    {"via": "urllib.request", "language": "python", "from": "runtime", "total": 2,
                     "ways": [way("app/net/client.py::request", "wrapper", 3, true, true),
                              way("app/sync.py", "direct", 0, true, false)]},
                    {"via": "loose", "language": "python", "from": "package", "version": "0.3",
                     "total": 1, "ways": [way("app/feed.py::pull", "direct", 0, false, false)]},
                 ]},
                {"name": "logging", "title": "Logs", "quiet": true, "ways_total": 1,
                 "ways_sure": 1, "vias": 1, "files": 1, "more": 0, "sanctioned": [],
                 "groups": []},
            ],
        });
        assert_eq!(
            census_text("/shop", &found, false),
            "drift capabilities: how /shop does each capability today (9 files read, 1 test \
             file left out).\n\
             \n\
             Calls out over HTTP (http): 3 ways, 2 sure, through 2 things, in 3 files\n  \
             sanctioned: app/net/client.py::request\n  \
             through urllib.request (python's runtime): 2 ways\n     \
             1. app/net/client.py::request   3 callers   sanctioned, sure\n     \
             2. app/sync.py (top level)   direct   sure\n  \
             through loose 0.3 (a package): 1 way\n     \
             3. app/feed.py::pull   direct   not sure\n\
             \n\
             And 1 quiet capability every program does (logging, the clock): --all lists them.\n\
             \n\
             To make one way the only way: drift capabilities choose \
             http=app/net/client.py::request\n"
        );
    }

    #[test]
    fn look_alikes_are_said_under_their_capability() {
        let found = json!({
            "files": 3, "tests_left_out": 0,
            "capabilities": [
                {"name": "money", "title": "Money arithmetic", "quiet": false,
                 "ways_total": 1, "ways_sure": 1, "vias": 1, "files": 1, "more": 0,
                 "sanctioned": ["app/money.py::round_money"],
                 "groups": [
                    {"via": "", "language": "python", "from": "pointed", "total": 1,
                     "ways": [{"kind": "wrapper", "file": "app/money.py",
                               "place": "app/money.py::round_money", "function": "round_money",
                               "callers": 2, "unsure_callers": 1, "sure": true,
                               "sanctioned": true}]},
                 ],
                 "lookalikes": [
                    {"place": "app/billing/invoice.py::to_cents_value", "score": 0.96,
                     "evidence": ["the same normalised body", "both return a value"]},
                 ],
                 "lookalikes_more": 2},
            ],
        });
        let said = census_text("/shop", &found, false);
        assert!(
            said.contains(
                "     1. app/money.py::round_money   2 callers (1 not sure)   sanctioned, sure\n  \
                 looks like: app/billing/invoice.py::to_cents_value  0.96  (the same normalised \
                 body; both return a value)\n    \
                 and 2 more look-alikes (drift capabilities point lists them)\n"
            ),
            "{said}"
        );
    }

    #[test]
    fn what_a_function_looks_like_reads_at_a_glance() {
        let pointed = json!({
            "function": {"file": "app/net/retry.py", "function": "get_with_retry",
                         "place": "app/net/retry.py::get_with_retry", "at": {"line": 5}},
            "fingerprint": {"effects_sure": ["clock.sleep"], "effects_unsure": [],
                            "shape": {"parameters": ["url", "attempts", "delay"],
                                      "returns": true, "async": false},
                            "calls": [{"name": "get", "package": "requests"}, {"name": "range"}],
                            "resolved": [], "id": "f1-0123456789ab", "tokens": 60},
            "trivial": false, "fits": [], "named_by": [],
            "lookalikes": [{"place": "app/jobs/sync.py::fetch_again", "score": 0.91,
                            "evidence": ["both loop"]}],
            "more": 0,
        });
        assert_eq!(
            point_text(&pointed),
            "app/net/retry.py::get_with_retry, at app/net/retry.py:6\n  \
             effects: clock.sleep sure; none not sure\n  \
             shape: takes url, attempts, delay, returns a value\n  \
             calls: get (requests), range\n  \
             fingerprint: f1-0123456789ab (60 tokens)\n\
             \n\
             Its effects fit no capability: flow.capability_define can name one for it.\n\
             \n\
             Shaped like it (suggestions; none is counted or blocks):\n  \
             looks like: app/jobs/sync.py::fetch_again  0.91  (both loop)\n"
        );
    }
}
