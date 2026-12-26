//! `drift check`: a folder's assertions held as the editor holds them,
//! to the working tree, to what is staged, or to what is new since a
//! commit, with what a person accepted let through. docs/gate.md.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use drift_flow::{Project, names_rule};
use serde_json::{Value, json};

use crate::accepted::{ACCEPTED, AcceptedFile};
use crate::breaks::{Break, Sanctioned, Status, Texts};
use crate::cache::{self, Base};
use crate::drive::{self, Found};
use crate::git::{Repo, Scratch};
use crate::output::{BaseSaid, Format, LeftOut, Report};
use crate::resources::{self, Asked, Resources};
use crate::{EXIT_BAD, EXIT_BLOCKED, EXIT_CLEAN, EXIT_TRUNCATED};

/// Where a folder's assertions are.
pub const ASSERTIONS: &str = ".drift/flow.toml";

/// What `drift check --help` says.
pub const USAGE: &str = "\
drift check: hold a folder to the assertions in its .drift/flow.toml.

Usage: drift check [PATH] [options]

PATH is the folder to check: by default the top of the git repository
the current folder is in, or the current folder.

  --staged            check what is staged, exactly as it will be committed
  --commit REV        check the commit REV as it is, against the commit
                      before it (or --base REV; --no-base: all is new)
  --base REV          block only on what is new since REV (HEAD; or a
                      branch, from where HEAD left it)
  --files FILE...     report only breaks whose path touches these files
  --format FORMAT     text (the default), json, or sarif (--json, --sarif)
  --strict            exit 3 when the check stopped at a bound, and block
                      on an unsealed working tree
  --require-seal      block where the assertions are not sealed at all
                      (no .drift/owners): what CI asks of a repository
                      whose rules an owner must sign (docs/gate.md)
  --owners FILE       the owners whose seal counts, pinned from outside
                      the repository (or DRIFT_OWNERS)
  --packs DIR         the language packs (or DRIFT_PACKS)
  --grammars DIR      their built grammars (or DRIFT_GRAMMARS)
                      A check says when its owners or its packs were
                      pinned from outside. The gate's hooks read none of
                      these from the environment (drift gate install
                      --help).
  --whole             read every file, though only some changed since
                      a base whose breaks are kept
  --all               against a base, list every break that does not
                      block and all drift is not sure of; by default
                      only what the change brings is listed, and the
                      rest counted
  --verbose           say how long each part took, on standard error
  -h, --help          this
  --identity          identify this checker and inspect .drift (no verification)
  --demo              try a rule in a disposable folder, offline
  --start             find a first rule to preview in this project
                      Use these options alone or with --json.
  --version           drift's version
  --license           print drift's license and exit
  --packs-digest      the digest of the language packs a check here
                      would read, as a seal pins it, and nothing else

Exit status: 0 nothing new is broken; 1 something is, or the assertions
are not sealed by an owner (drift gate seal); 2 the assertions,
the folder, or what was asked cannot be read; 3 with --strict, the
check stopped at a bound before it could say. Suspected findings warn
unless [check] suspected is block. Unknowns never block.

Sealing the assertions: drift gate seal --help; accepting a
break: drift gate accept --help. Where drift itself is not installed
(CI), the same program is drift-check: `drift-check check ...`,
`drift-check gate ...` (docs/gate.md).
";

/// What was asked.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// The folder, as given.
    pub path: Option<PathBuf>,
    /// `--staged`.
    pub staged: bool,
    /// `--commit`: a commit checked as it is.
    pub commit: Option<String>,
    /// `--base`.
    pub base: Option<String>,
    /// `--no-base`, with `--commit`: nothing before it, all is new.
    pub no_base: bool,
    /// `--files`.
    pub files: Option<Vec<String>>,
    /// `--format`, if given.
    pub format: Option<Format>,
    /// `--strict`.
    pub strict: bool,
    /// `--require-seal`: a folder whose assertions are not sealed at
    /// all blocks, where it is otherwise only said.
    pub require_seal: bool,
    /// `--verbose`.
    pub verbose: bool,
    /// `--packs` and `--grammars`.
    pub resources: Asked,
    /// `--owners`: the owners whose seal counts, pinned from outside.
    pub owners: Option<PathBuf>,
    /// `--whole`: every file is read, though what the base broke is
    /// kept and only some files changed.
    pub whole: bool,
    /// `--all`: against a base, list every break that does not block
    /// and all drift is not sure of, not only what the change brings.
    pub all: bool,
    /// Nothing kept is read: not what an earlier check found of the
    /// base or of some files (`.git/drift/check-cache`), nor the store
    /// of what was found in files. Every file is read through. What
    /// the gate asks for when it checks again what the ledger says
    /// passed (crate::gate::How::Fresh); not on the command line.
    pub fresh: bool,
    /// `--help`.
    pub help: bool,
    /// `--version`.
    pub version: bool,
    /// Print the terms carried by this binary.
    pub license: bool,
    /// `--packs-digest`: say the digest of the packs a check would
    /// read, and check nothing.
    pub packs_digest: bool,
}

impl Options {
    /// Reads `args`, the program's name and the subcommand left out.
    ///
    /// # Errors
    ///
    /// What is wrong with them, for a person.
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = args.iter().peekable();
        let format = |options: &mut Self, format: Format| -> Result<(), String> {
            if options.format.is_some_and(|already| already != format) {
                return Err("only one format can be asked for".into());
            }
            options.format = Some(format);
            Ok(())
        };
        while let Some(arg) = args.next() {
            let mut value = |name: &str| {
                args.next()
                    .cloned()
                    .ok_or_else(|| format!("{name} needs a value"))
            };
            match arg.as_str() {
                "-h" | "--help" => options.help = true,
                "--version" => options.version = true,
                "--license" => options.license = true,
                "--packs-digest" => options.packs_digest = true,
                "--staged" | "--cached" => options.staged = true,
                "--strict" => options.strict = true,
                "--require-seal" => options.require_seal = true,
                "-v" | "--verbose" => options.verbose = true,
                "--base" => options.base = Some(value("--base")?),
                "--commit" => options.commit = Some(value("--commit")?),
                "--no-base" => options.no_base = true,
                "--whole" => options.whole = true,
                "--all" => options.all = true,
                "--owners" => options.owners = Some(value("--owners")?.into()),
                "--packs" => options.resources.packs = Some(value("--packs")?.into()),
                "--grammars" => options.resources.grammars = Some(value("--grammars")?.into()),
                "--format" => {
                    let name = value("--format")?;
                    let named = Format::named(&name)
                        .ok_or_else(|| format!("--format is text, json, or sarif, not {name:?}"))?;
                    format(&mut options, named)?;
                }
                "--json" => format(&mut options, Format::Json)?,
                "--sarif" => format(&mut options, Format::Sarif)?,
                "--files" => {
                    let files = options.files.get_or_insert_with(Vec::new);
                    while let Some(file) = args.next_if(|next| !next.starts_with("--")) {
                        files.push(file.clone());
                    }
                }
                other if other.starts_with('-') && other != "-" => {
                    return Err(format!("{other} is not an option of drift check"));
                }
                path => {
                    if options.path.is_some() {
                        return Err("drift check takes one folder".into());
                    }
                    options.path = Some(path.into());
                }
            }
        }
        if options.commit.is_some() && options.staged {
            return Err("--commit and --staged are two things to check: ask for one".into());
        }
        if options.no_base && (options.base.is_some() || options.commit.is_none()) {
            return Err("--no-base goes with --commit, and without --base".into());
        }
        Ok(options)
    }
}

/// Why a check could not say: exit 2, with this on standard error.
#[derive(Debug)]
pub struct Unreadable(pub String);

impl<T: Into<String>> From<T> for Unreadable {
    fn from(why: T) -> Self {
        Self(why.into())
    }
}

/// How long each part took, said with `--verbose`.
struct Timings {
    verbose: bool,
    started: Instant,
}

impl Timings {
    fn say(&self, what: &str, took: Duration) {
        if self.verbose {
            eprintln!("drift check: {what}: {} ms", took.as_millis());
        }
    }
}

/// The folder asked for, whole; else the top of the repository the
/// current folder is in; else the current folder.
pub(crate) fn folder_of(options: &Options) -> Result<PathBuf, Unreadable> {
    let here = std::env::current_dir()
        .map_err(|why| format!("the current folder cannot be read: {why}"))?;
    if let Some(path) = &options.path {
        let whole = drift_buffer::file::real_path(here.join(path))
            .map_err(|why| format!("{}: {why}", path.display()))?;
        if !whole.is_dir() {
            return Err(format!("{} is not a folder", path.display()).into());
        }
        return Ok(whole);
    }
    Ok(Repo::discover(&here)
        .and_then(|repo| drift_buffer::file::real_path(repo.root()).ok())
        .unwrap_or(here))
}

/// `file` from `folder`, as the engine names files: given whole or from
/// the current folder.
fn from_folder(file: &str, folder: &Path) -> String {
    let here = std::env::current_dir().unwrap_or_default();
    let whole = here.join(file);
    let whole = whole
        .parent()
        .and_then(|parent| drift_buffer::file::real_path(parent).ok())
        .and_then(|parent| whole.file_name().map(|name| parent.join(name)))
        .unwrap_or(whole);
    crate::git::within(folder, &whole).map_or_else(
        || file.trim_start_matches("./").to_string(),
        |inside| inside.to_string_lossy().into_owned(),
    )
}

/// Reads the folder's file at `name`, if it has one.
fn read_file(root: &Path, name: &str) -> Result<Option<String>, Unreadable> {
    match fs::read_to_string(root.join(name)) {
        Ok(text) => Ok(Some(text)),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(why) => Err(format!("{name}: {why}").into()),
    }
}

/// Runs the engine over `root`, and refuses what says the assertions
/// cannot be read. What the folder's packages reach is read only
/// where it has `requirements`: new packages alone read none. `tree`
/// says `root` was written out of git, so that every file in it is
/// read, also one an ignore file names (`drive::check_tree`).
fn checked(
    resources: &Resources,
    root: &Path,
    requirements: bool,
    kept: bool,
    tree: bool,
) -> Result<Found, Unreadable> {
    let found = drive::check_tree(resources, root, kept, requirements, tree)?;
    if let Some(problem) = found
        .problems
        .iter()
        .find(|problem| problem.starts_with(ASSERTIONS))
    {
        return Err(problem.clone().into());
    }
    Ok(found)
}

/// The sanctioned way past each requirement: its `through` names one
/// mark, and that mark is tied to one definition.
fn sanctioned(config: &Value, through: &str) -> Option<Sanctioned> {
    let marks: Vec<&Value> = config["rules"]
        .as_array()?
        .iter()
        .filter(|rule| rule["as"] == "mark" && rule["on"] != false && rule["overridden"] != true)
        .filter(|rule| {
            names_rule(
                through,
                rule["name"].as_str().unwrap_or(""),
                rule["kind"].as_str().unwrap_or(""),
            )
        })
        .collect();
    let [mark] = marks.as_slice() else {
        return None;
    };
    let defined = &mark["defined"];
    let name = mark["symbols"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .map(|symbol| symbol.trim_start_matches("*."))
        .next()?;
    Some(Sanctioned {
        name: name.to_string(),
        mark: mark["name"].as_str()?.to_string(),
        file: defined["file"].as_str()?.to_string(),
        line: defined["line"].as_u64()? + 1,
    })
}

/// What `found` comes to when a later check is compared with it.
fn as_base(found: &Found) -> Base {
    let of = |unsure: bool| {
        found
            .broken
            .iter()
            .filter(|broken| broken["uncertain"].as_bool().unwrap_or(false) == unsure)
            .flat_map(|broken| {
                std::iter::once(crate::breaks::fingerprint(broken))
                    .chain(broken["implementation"].as_str().map(str::to_owned))
            })
            .collect()
    };
    Base {
        fingerprints: of(false),
        unsure: of(true),
        truncated: found.truncated,
        files: Some(
            found
                .broken
                .iter()
                .filter_map(|broken| broken["file"].as_str().map(str::to_string))
                .collect(),
        ),
        calls: found
            .broken
            .iter()
            .filter(|broken| broken["callee"].is_string())
            .map(|broken| {
                (
                    crate::breaks::fingerprint(broken),
                    cache::moved_key(
                        broken["requirement"].as_str().unwrap_or(""),
                        broken["file"].as_str().unwrap_or(""),
                        broken["callee"].as_str().unwrap_or(""),
                    ),
                )
            })
            .collect(),
    }
}

/// The most files that changed for a check to read only them.
const MOST_NARROW: usize = 2000;

/// What a check that reads only some files goes by.
struct Narrow {
    /// The tree checked.
    tree: String,
    /// Its files to read, from the top of the repository: those that
    /// changed since the base, those that held a break there, and what
    /// the folder says of itself.
    paths: Vec<String>,
    /// How many of them changed.
    changed: usize,
}

/// Whether every requirement of `project` is about where calls are
/// made, of marks found in a file alone: then what a file breaks is
/// told by that file, and a file that is as it was at the base breaks
/// what it broke there. New packages are told by the manifests and the
/// lock alone, which are read whole ([`narrow_of`]).
fn by_file(project: &Project) -> bool {
    // Where a package may be imported is told by every file's imports
    // against the lock: every file is read.
    if project.imports().holds() {
        return false;
    }
    let requirements = project.requirements();
    if requirements.is_empty() {
        return project.unrecorded_blocks();
    }
    requirements.iter().all(|requirement| {
        requirement.calls.as_deref().is_some_and(|calls| {
            // A mark tied to one definition is one only where its
            // call is worked out to be to it: other files say.
            !project.rules().any(|(_, _, rule)| {
                rule.defined.is_some() && drift_flow::names_rule(calls, &rule.name, &rule.kind)
            })
        })
    })
}

/// What is staged (`commit` None), or a commit, can be checked by
/// reading only some files when every requirement is told file by
/// file ([`by_file`]), what the base broke by these assertions is kept
/// with the files that broke them, and few files changed since. None
/// otherwise, and whenever anything is not as expected: every file is
/// then read.
fn narrow_of(
    repo: &Repo,
    commit: Option<&str>,
    options: &Options,
    folder: &Path,
    sub: &Path,
    packs: &str,
) -> Option<Narrow> {
    let sub_said = sub.to_string_lossy();
    let under = |name: &str| {
        if sub_said.is_empty() {
            name.to_string()
        } else {
            format!("{}/{name}", sub_said.trim_matches('/'))
        }
    };
    let tree = match commit {
        Some(commit) => repo.tree_of(commit).ok()?,
        None => repo.staged_tree(&Scratch::new().ok()?).ok()?,
    };
    // The assertions as the tree has them. What is on disk and not
    // staged is held too, by reading every file.
    let assertions = repo
        .git_raw(&["cat-file", "-p", &format!("{tree}:{}", under(ASSERTIONS))])
        .ok()?;
    if commit.is_none() && on_disk_only(repo, &tree, folder, &under(ACCEPTED)) {
        return None;
    }
    let project = Project::parse(&assertions).ok()?;
    if !by_file(&project) {
        return None;
    }
    let base = match (commit, &options.base) {
        (Some(commit), None) => repo.first_parent(commit)?,
        (Some(commit), Some(rev)) => repo.merge_base(&repo.commit_of(rev).ok()?, commit)?,
        (None, Some(rev)) => repo.base_of(rev).ok()??,
        (None, None) => return None,
    };
    let base_tree = repo.tree_of(&base).ok()?;
    // What the base broke is kept by the assertions and the lock as
    // they are in the tree checked (`keyed`, as `base_found` keeps it).
    let lock = repo
        .git_raw(&[
            "cat-file",
            "-p",
            &format!("{tree}:{}", under(drift_flow::LOCK)),
        ])
        .ok();
    let kept = cache::read(&cache::entry(
        &repo.common_dir().ok()?,
        &base_tree,
        &keyed(&assertions, lock.as_deref(), packs),
        &sub_said,
    ))?;
    let broke = kept.files?;
    let lead = under("");
    let mut paths: Vec<String> = repo
        .changed(&base_tree, &tree)
        .ok()?
        .into_iter()
        .filter(|path| path.starts_with(&lead))
        .collect();
    let changed = paths.len();
    // A lock that changed may change what a file that did not breaks:
    // every file is read then.
    if changed > MOST_NARROW || paths.contains(&under(drift_flow::LOCK)) {
        return None;
    }
    paths.extend(broke.iter().map(|file| under(file)));
    // New packages are told by every manifest against the lock.
    if project.unrecorded_blocks() {
        paths.extend(
            repo.manifests(&tree)
                .ok()?
                .into_iter()
                .filter(|path| path.starts_with(&lead)),
        );
    }
    for name in [
        ASSERTIONS,
        ACCEPTED,
        crate::seal::SEAL,
        crate::owners::OWNERS,
        drift_flow::LOCK,
    ] {
        paths.push(under(name));
    }
    paths.sort();
    paths.dedup();
    Some(Narrow {
        tree,
        paths,
        changed,
    })
}

/// Whether `path` is a file on disk that `tree` does not hold.
fn on_disk_only(repo: &Repo, tree: &str, folder: &Path, path: &str) -> bool {
    let name = path.rsplit_once(".drift/").map_or(path, |(_, name)| name);
    folder.join(".drift").join(name).is_file()
        && repo
            .git(&["rev-parse", "-q", "--verify", &format!("{tree}:{path}")])
            .is_err()
}

/// What a commit was found to break, by the assertions as they are now:
/// kept from an earlier check if one was made, or found.
/// What a check is kept by, beside the tree: the assertions, the
/// effects lock where there is one (what it records holds), and the
/// packs that read it (`packs`, crate::resources::packs_mark), so that
/// what other packs found is not read as these packs'.
fn keyed(assertions: &str, lock: Option<&str>, packs: &str) -> String {
    match lock {
        Some(lock) => format!("{assertions}\0{}\0{lock}\0packs\0{packs}", drift_flow::LOCK),
        None => format!("{assertions}\0packs\0{packs}"),
    }
}

fn base_found(
    repo: &Repo,
    commit: &str,
    sub: &Path,
    (assertions, lock): (&str, Option<&str>),
    (resources, packs): (&Resources, &str),
    timings: &Timings,
    (requirements, fresh): (bool, bool),
) -> Result<(Base, bool), Unreadable> {
    let tree = repo.tree_of(commit)?;
    let entry = repo.common_dir().ok().map(|git_dir| {
        cache::entry(
            &git_dir,
            &tree,
            &keyed(assertions, lock, packs),
            &sub.to_string_lossy(),
        )
    });
    // Checked again, nothing kept is read: what is found is kept over
    // whatever was there.
    if !fresh && let Some(base) = entry.as_deref().and_then(cache::read) {
        if timings.verbose {
            eprintln!("drift check: base: kept from an earlier check");
        }
        return Ok((base, true));
    }
    let started = Instant::now();
    let scratch = Scratch::new()?;
    repo.write_commit(commit, &scratch)?;
    let root = scratch.tree().join(sub);
    // The assertions as they are now, so that one added since does not
    // make what already broke it new.
    let rules = root.join(ASSERTIONS);
    if let Some(folder) = rules.parent() {
        fs::create_dir_all(folder).map_err(|why| format!("the base: {why}"))?;
    }
    fs::write(&rules, assertions).map_err(|why| format!("the base: {why}"))?;
    // And the effects lock as it is now, so that a package recorded
    // since does not make what already called it new.
    if let Some(lock) = lock {
        fs::write(root.join(drift_flow::LOCK), lock).map_err(|why| format!("the base: {why}"))?;
    }
    timings.say("base: written out", started.elapsed());
    let started = Instant::now();
    let found = checked(resources, &root, requirements, !fresh, true)?;
    timings.say("base: checked", started.elapsed());
    let base = as_base(&found);
    if let Some(entry) = &entry {
        cache::write(entry, &base);
    }
    Ok((base, false))
}

/// What the tree written out at `root` adds to its manifests, beside
/// what they list, that `lock` does not record and no manifest of the
/// commit `base` named (`drift_flow::added_packages`): each as
/// `arch.poll` says a new package. The base's manifests are read from
/// git, and only when something may have been added: not where no
/// manifest differs between the base and `checked`, the tree written
/// out, when it is one git knows.
fn added_packages(
    repo: &Repo,
    (base, checked): (&str, Option<&str>),
    sub: &Path,
    root: &Path,
    project: &Project,
    lock: Option<&str>,
) -> Result<Vec<Value>, Unreadable> {
    let left = drift_flow::Left::of(Some(project));
    let lock = lock.map(|text| drift_flow::Lock::parse(text).0);
    let now = drift_flow::Named::on_disk(root, &left);
    let nothing = drift_flow::Named::default();
    if drift_flow::added_packages(&now, &nothing, lock.as_ref()).is_empty() {
        return Ok(Vec::new());
    }
    let tree = repo.tree_of(base)?;
    if let Some(checked) = checked
        && !repo
            .changed(&tree, checked)?
            .iter()
            .any(|path| drift_flow::is_manifest(path))
    {
        return Ok(Vec::new());
    }
    let lead = sub.to_string_lossy();
    let lead = lead.trim_matches('/');
    let paths: Vec<String> = repo
        .manifests(&tree)?
        .into_iter()
        .filter(|path| {
            lead.is_empty()
                || path
                    .strip_prefix(lead)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
        .collect();
    let scratch = Scratch::new()?;
    repo.write_paths(&tree, &scratch, &paths)?;
    let before = drift_flow::Named::on_disk(&scratch.tree().join(sub), &left);
    Ok(drift_flow::added_packages(&now, &before, lock.as_ref())
        .iter()
        .map(|broken| {
            let place = broken.place();
            let mut entry = json!({
                "evidence":broken.evidence(None),
                "requirement": broken.requirement,
                "through": broken.through,
                "by": broken.by,
                "uncertain": broken.uncertain,
                "said": broken.said(),
                "file": place.file,
                "at": place.at,
                "fingerprint": broken.fingerprint,
            });
            if let drift_flow::Breaks::Package(package) = &broken.breaks {
                entry["package"] = json!({
                    "language": package.language,
                    "name": package.name,
                });
            }
            entry
        })
        .collect())
}

/// The files of the working tree of `repo` that are not as they are in
/// `commit`, or are in no commit yet and not ignored, from the folder
/// `sub` of it. None if git cannot say.
fn worktree_changed(repo: &Repo, commit: &str, sub: &Path) -> Option<Vec<String>> {
    let names = |args: &[&str]| -> Option<Vec<String>> {
        Some(
            repo.git_raw(args)
                .ok()?
                .split('\0')
                .filter(|path| !path.is_empty())
                .map(str::to_string)
                .collect(),
        )
    };
    let mut paths = names(&["diff", "--name-only", "--no-renames", "-z", commit])?;
    paths.extend(names(&[
        "ls-files",
        "--others",
        "--exclude-standard",
        "--full-name",
        "-z",
    ])?);
    let lead = sub.to_string_lossy();
    let lead = lead.trim_matches('/');
    Some(
        paths
            .into_iter()
            .filter_map(|path| {
                if lead.is_empty() {
                    Some(path)
                } else {
                    path.strip_prefix(lead)
                        .and_then(|rest| rest.strip_prefix('/'))
                        .map(str::to_string)
                }
            })
            .collect(),
    )
}

/// Checks as `options` ask, and says what was found as a report whose
/// `exit` is the exit status.
///
/// # Errors
///
/// When the folder, its assertions, what it accepted, or what was asked
/// cannot be read: exit 2.
pub fn run(options: &Options) -> Result<(Report, Format), Unreadable> {
    run_inner(options, None)
}

// The agent adapter passes a private copy of the exact base commit.
// Compare both sides with the same engine and status logic as a check.
// Never associate an uncommitted proposal with a cached Git tree.
pub(crate) struct Proposal<'a> {
    pub tree: &'a Path,
    pub edits: &'a [(&'a str, &'a str)],
    pub removed: &'a [&'a str],
}

pub(crate) fn proposal(
    repo: &Repo,
    revision: &str,
    change: Proposal<'_>,
) -> Result<Report, Unreadable> {
    let options = Options {
        path: Some(repo.root().to_owned()),
        base: Some(revision.to_owned()),
        fresh: true,
        whole: true,
        all: true,
        strict: true,
        ..Options::default()
    };
    run_inner(&options, Some(change)).map(|(report, _)| report)
}

fn run_inner(
    options: &Options,
    proposal: Option<Proposal<'_>>,
) -> Result<(Report, Format), Unreadable> {
    let timings = Timings {
        verbose: options.verbose,
        started: Instant::now(),
    };
    // The same for whoever runs it: the gate does not look at who.
    let format = options.format.unwrap_or(Format::Text);
    let folder = folder_of(options)?;
    let repo = Repo::discover(&folder);
    if (options.staged || options.base.is_some() || options.commit.is_some()) && repo.is_none() {
        return Err(format!(
            "{} is in no git repository (or git is not installed): --staged, --commit, and --base need one",
            folder.display()
        )
        .into());
    }
    let (resources, from) = resources::of(&options.resources);
    if let Some(missing) = resources.missing() {
        return Err(missing.into());
    }
    let packs = crate::output::Packs {
        path: resources.packs.to_string_lossy().into_owned(),
        from,
        digest: resources::packs_digest(&resources.packs),
    };
    let packs_mark = packs.mark();
    let sub: PathBuf = repo
        .as_ref()
        .and_then(|repo| {
            let top = drift_buffer::file::real_path(repo.root()).ok()?;
            crate::git::within(&top, &folder)
        })
        .unwrap_or_default();
    let mut notes = Vec::new();
    // Packs named from outside the installed drift decide what is
    // found: said, so that a pass with them is not read as the gate's.
    match from {
        resources::From::Flag => notes.push(format!(
            "the language packs were pinned from outside with --packs or --grammars ({}), not the ones beside this drift",
            packs.path
        )),
        resources::From::Environment => notes.push(format!(
            "the language packs were pinned from outside by DRIFT_PACKS, DRIFT_GRAMMARS, or DRIFT_RESOURCES ({}), not the ones beside this drift; the gate's hooks do not read those",
            packs.path
        )),
        resources::From::Install => notes.push(format!(
            "the language packs are the ones `drift gate install --packs` recorded ({}), not the ones beside this drift",
            packs.path
        )),
        resources::From::Beside => {}
    }

    // What is checked: the folder, or what is staged written out.
    let mut scratch = None;
    // Whether what is staged was held to assertions that are not
    // staged: then it is not the tree a commit of it will hold.
    let mut borrowed = false;
    // The commit checked, when one is (`--commit`), by its hash.
    let commit = match (&repo, &options.commit) {
        (Some(repo), Some(rev)) => Some(repo.commit_of(rev)?),
        _ => None,
    };
    // Only the files that changed since a base whose breaks are kept,
    // where that says as much as all of them.
    let narrow = match &repo {
        Some(repo)
            if (options.staged || commit.is_some())
                && !options.no_base
                && !options.whole
                && !options.fresh =>
        {
            narrow_of(repo, commit.as_deref(), options, &folder, &sub, &packs_mark)
        }
        _ => None,
    };
    let root = match (&repo, options.staged) {
        _ if proposal.is_some() => proposal.as_ref().unwrap().tree.to_owned(),
        (Some(repo), _) if narrow.is_some() => {
            let started = Instant::now();
            let narrow = narrow.as_ref().expect("checked above");
            let made = Scratch::new()?;
            repo.write_paths(&narrow.tree, &made, &narrow.paths)?;
            let root = made.tree().join(&sub);
            fs::create_dir_all(&root).map_err(|why| format!("what changed: {why}"))?;
            timings.say(
                &format!(
                    "{} files that changed since the base, and {} more that broke something there or are read with them: written out",
                    narrow.changed,
                    narrow.paths.len().saturating_sub(narrow.changed)
                ),
                started.elapsed(),
            );
            scratch = Some(made);
            root
        }
        (Some(repo), _) if commit.is_some() => {
            let started = Instant::now();
            let made = Scratch::new()?;
            repo.write_commit(commit.as_deref().unwrap_or_default(), &made)?;
            let root = made.tree().join(&sub);
            fs::create_dir_all(&root).map_err(|why| format!("the commit: {why}"))?;
            timings.say("commit: written out", started.elapsed());
            scratch = Some(made);
            root
        }
        (Some(repo), true) => {
            let started = Instant::now();
            let made = Scratch::new()?;
            repo.write_staged(&made)?;
            let root = made.tree().join(&sub);
            fs::create_dir_all(&root).map_err(|why| format!("what is staged: {why}"))?;
            // Assertions written and not yet added are still the
            // person's: held, and said to be.
            for name in [ASSERTIONS, ACCEPTED] {
                let ours = folder.join(name);
                if !root.join(name).exists() && ours.is_file() {
                    if let Some(parent) = root.join(name).parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    fs::copy(&ours, root.join(name)).map_err(|why| format!("{name}: {why}"))?;
                    notes.push(format!("{name} is not staged; it is held as it is on disk"));
                    borrowed = true;
                }
            }
            timings.say("staged: written out", started.elapsed());
            scratch = Some(made);
            root
        }
        _ => folder.clone(),
    };

    let assertions = read_file(&root, ASSERTIONS)?.unwrap_or_default();
    let lock = read_file(&root, drift_flow::LOCK)?;
    let project = Project::parse(&assertions).map_err(|why| format!("{ASSERTIONS}: {why}"))?;
    let accepted = match read_file(&root, ACCEPTED)? {
        None => AcceptedFile::default(),
        Some(text) => AcceptedFile::parse(&text).map_err(|why| format!("{ACCEPTED}: {why}"))?,
    };
    let mode = match (&commit, options.staged) {
        (Some(_), _) => "commit",
        (None, true) => "staged",
        (None, false) => "worktree",
    };
    // The seal: whether an owner sealed the assertions as they are in
    // the tree checked. What is staged, and a commit, are held to it; a
    // working tree a person is editing is told, and held only when
    // strict.
    let seal = match &commit {
        // A commit's seal is judged by the owners the commit before it
        // listed; one compared with another commit (it came by several
        // commits at once), by the owners there, and each change of
        // owners on the way that those owners sealed.
        Some(commit) => {
            let anchor = crate::seal::anchor_of(
                &folder,
                &sub,
                options.base.as_deref().filter(|_| !options.no_base),
                options.base.is_none() && !options.no_base,
                commit,
                options.owners.as_deref(),
            );
            crate::seal::held(&crate::seal::Ask {
                folder: &folder,
                sub: &sub,
                tree: crate::seal::Tree::Commit(commit),
                anchor: Some(&anchor),
                tip: Some(commit),
                pin: options.owners.as_deref(),
                hold: true,
            })?
        }
        None => crate::seal::held(&crate::seal::Ask {
            folder: &folder,
            sub: &sub,
            tree: crate::seal::Tree::Folder(&root),
            anchor: options.base.as_deref(),
            tip: None,
            pin: options.owners.as_deref(),
            hold: options.staged || options.strict,
        })?,
    };
    // The pin: an owner sealed these assertions against one drift's
    // packs. With others nothing is checked: an answer by other tables
    // is not the one that was sealed, pass or block (docs/gate.md, The
    // pin).
    if let Some(refused) = seal.pin.as_ref().and_then(|pin| {
        pin.refusal(
            drift_kernel::version(),
            packs.digest.as_deref(),
            &packs.path,
        )
    }) {
        return Err(refused.into());
    }
    if seal.pinned {
        notes.push(
            "the owners whose seal counts were pinned from outside (--owners or DRIFT_OWNERS), not read from the commit before; the gate's hooks do not read a pin"
                .to_string(),
        );
    }
    let mut seal = seal;
    if !seal.adopted() && (root.join(ASSERTIONS).is_file() || root.join(ACCEPTED).is_file()) {
        if options.require_seal {
            // Asked to: unsealed assertions are whoever's can write
            // them, so nothing they say is held (gate-refuse.sh,
            // ci-unsealed-widen).
            seal.blocks = true;
            seal.why = crate::seal::Said::REQUIRED.to_string();
        } else {
            notes.push(crate::seal::Said::NOT_ADOPTED.to_string());
        }
    }
    let folder_said = folder.to_string_lossy().into_owned();
    if project.requirements().is_empty()
        && !project.unrecorded_blocks()
        && !project.imports().holds()
    {
        let report = Report {
            folder: folder_said,
            mode,
            commit,
            base: None,
            requirements: Vec::new(),
            broken: 0,
            breaks: Vec::new(),
            not_sure: Vec::new(),
            unsure_before: Vec::new(),
            all: options.all,
            truncated: false,
            problems: Vec::new(),
            notes,
            left_out: None,
            holds: project.holds(),
            exit: if seal.blocks {
                EXIT_BLOCKED
            } else {
                EXIT_CLEAN
            },
            seal,
            packs,
        };
        return Ok((report, format));
    }

    // What is broken now.
    let requirements = !project.requirements().is_empty();
    let mut prior = None;
    if let Some(change) = &proposal {
        let baseline = checked(&resources, &root, requirements, false, true)?;
        if baseline.truncated || !baseline.problems.is_empty() {
            return Err("incomplete base analysis".to_owned().into());
        }
        prior = Some(as_base(&baseline));
        for path in change.removed {
            fs::remove_file(root.join(path)).map_err(|e| e.to_string())?;
        }
        for (path, content) in change.edits {
            let target = root.join(path);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::write(target, content).map_err(|e| e.to_string())?;
        }
    }
    let found = checked(
        &resources,
        &root,
        requirements,
        !options.fresh,
        scratch.is_some() || proposal.is_some(),
    )?;
    timings.say(&format!("listed {} files", found.files), found.listing);
    timings.say("checked", found.checking);
    // What a commit breaks is kept, as a base's is: the commit after it
    // is compared with it.
    // So is what is staged: the commit made of it is the next one's
    // base. Not where its assertions were not staged with it.
    let tree_checked = match (&repo, &commit, &narrow) {
        (_, _, Some(narrow)) => Some(narrow.tree.clone()),
        (Some(repo), Some(commit), None) => repo.tree_of(commit).ok(),
        (Some(repo), None, None) if options.staged && !borrowed => Scratch::new()
            .ok()
            .and_then(|scratch| repo.staged_tree(&scratch).ok()),
        _ => None,
    };
    if let (Some(repo), Some(tree)) = (&repo, &tree_checked)
        && let Ok(git_dir) = repo.common_dir()
    {
        let entry = cache::entry(
            &git_dir,
            tree,
            &keyed(&assertions, lock.as_deref(), &packs_mark),
            &sub.to_string_lossy(),
        );
        cache::write(&entry, &as_base(&found));
    }

    // What was broken at the base.
    let mut base_said = None;
    let mut before: Option<Base> = None;
    // A commit is compared with the one before it unless told what
    // with; the first commit of all has none before it.
    let against = match (&commit, &options.base) {
        _ if options.no_base => None,
        (Some(commit), None) => repo
            .as_ref()
            .and_then(|repo| repo.first_parent(commit))
            .map(|_| format!("{commit}^")),
        (_, base) => base.clone(),
    };
    if let (Some(repo), Some(rev)) = (&repo, &against) {
        let commit = match &commit {
            None => repo.base_of(rev)?,
            Some(commit) => {
                let named = repo.commit_of(rev)?;
                Some(repo.merge_base(&named, commit).ok_or_else(|| {
                    format!("{rev} and the commit checked have no commit in common")
                })?)
            }
        };
        let kept = match &commit {
            None => {
                before = Some(Base::default());
                false
            }
            Some(_) if prior.is_some() => {
                before = prior.take();
                false
            }
            Some(commit) => {
                let (base, kept) = base_found(
                    repo,
                    commit,
                    &sub,
                    (&assertions, lock.as_deref()),
                    (&resources, &packs_mark),
                    &timings,
                    (requirements, options.fresh),
                )?;
                before = Some(base);
                kept
            }
        };
        base_said = Some(BaseSaid {
            rev: rev.clone(),
            commit,
            kept,
        });
    }

    // What the change adds to a manifest beside what the manifests
    // list (a development file, an optional group, `setup.py`): new
    // against the commit before, so told only where there is one.
    let mut found = found;
    if project.unrecorded_blocks()
        && let Some(repo) = &repo
        && let Some(base) = base_said.as_ref().and_then(|base| base.commit.as_deref())
    {
        let added = added_packages(
            repo,
            (base, tree_checked.as_deref()),
            &sub,
            &root,
            &project,
            lock.as_deref(),
        )?;
        found.broken.extend(added);
    }

    // What was left out: of the files the change touches, where the
    // check is of a change; else of the whole folder.
    let changed: Option<Vec<String>> = match (&repo, &tree_checked, &base_said) {
        (Some(repo), Some(tree), Some(base)) => base
            .commit
            .as_deref()
            .and_then(|commit| repo.tree_of(commit).ok())
            .and_then(|before| repo.changed(&before, tree).ok())
            .map(|paths| {
                let lead = sub.to_string_lossy();
                let lead = lead.trim_matches('/');
                paths
                    .into_iter()
                    .filter_map(|path| {
                        if lead.is_empty() {
                            Some(path)
                        } else {
                            path.strip_prefix(lead)
                                .and_then(|rest| rest.strip_prefix('/'))
                                .map(str::to_string)
                        }
                    })
                    .collect()
            }),
        _ => None,
    };
    let changed = proposal
        .as_ref()
        .map(|p| {
            p.edits
                .iter()
                .map(|(path, _)| path.to_string())
                .chain(p.removed.iter().map(|p| p.to_string()))
                .collect::<Vec<_>>()
        })
        .or(changed);
    // Never use the working copy to decide whether a staged file changed.
    // With no provable comparison, hold every confirmed secure finding.
    let working = if proposal.is_none()
        && !options.staged
        && commit.is_none()
        && project.requirements().iter().any(|r| r.secure.is_some())
    {
        repo.as_ref()
            .zip(base_said.as_ref().and_then(|b| b.commit.as_deref()))
            .and_then(|(repo, base)| worktree_changed(repo, base, &sub))
    } else {
        None
    };
    let edited = changed.as_ref().or(working.as_ref());
    let messages: Vec<(&str, Option<String>, Option<String>)> = found.config["requirements"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|requirement| {
            (
                requirement["name"].as_str().unwrap_or(""),
                requirement["message"].as_str().map(str::to_string),
                requirement["through"].as_str().map(str::to_string),
            )
        })
        .collect();
    let mut texts = Texts::new(&root);
    let mut elsewhere = 0;
    let mut breaks: Vec<Break> = found
        .broken
        .iter()
        .map(|broken| {
            let of = messages
                .iter()
                .find(|(name, _, _)| broken["requirement"].as_str() == Some(name));
            let mut read = Break::read(
                broken,
                of.and_then(|(_, message, _)| message.clone()),
                &mut texts,
            );
            read.sanctioned = of
                .and_then(|(_, _, through)| through.as_deref())
                .and_then(|through| sanctioned(&found.config, through));
            if read.status == Status::NotSure {
                // A team may hold new suspicions. Their evidence never
                // becomes confirmed, and unknowns remain informational.
                if broken["would_block"] == true
                    && read.evidence["confidence"] == "suspected"
                    && before
                        .as_ref()
                        .is_none_or(|base| !base.unsure.contains(&read.fingerprint))
                {
                    read.status = Status::Blocking;
                }
            } else if read.evidence["secure"] == true {
                // Even an exact acceptance cannot waive a secure finding.
                if edited.is_some_and(|paths| !paths.contains(&read.file))
                    && before
                        .as_ref()
                        .is_some_and(|base| base.fingerprints.contains(&read.fingerprint))
                {
                    read.status = Status::Existing;
                }
            } else if let Some(accepted) = accepted.get(&read.fingerprint).or_else(|| {
                // A recorded file exception expires as soon as a clean
                // base no longer contains that implementation. Recreating
                // a deleted path cannot revive a dormant acceptance.
                let key = broken["implementation"].as_str()?;
                if before
                    .as_ref()
                    .is_some_and(|base| !base.fingerprints.contains(key))
                {
                    return None;
                }
                accepted.get(key)
            }) {
                read.status = Status::Accepted;
                read.accepted = Some(accepted.clone());
            } else if before
                .as_ref()
                .is_some_and(|base| base.fingerprints.contains(&read.fingerprint))
            {
                read.status = Status::Existing;
            }
            read
        })
        .collect();
    // A call that was there at the base, in the same file, and is now
    // known by another fingerprint because the function around it was
    // renamed, or it was moved to another function of the file, is not
    // new: each call of the base's that is gone speaks for one such.
    if let Some(base) = &before {
        let now: std::collections::BTreeSet<String> = breaks
            .iter()
            .map(|broken| broken.fingerprint.clone())
            .collect();
        let mut gone: Vec<&str> = base
            .calls
            .iter()
            .filter(|(fingerprint, _)| !now.contains(fingerprint))
            .map(|(_, key)| key.as_str())
            .collect();
        let mut moved = 0;
        for broken in &mut breaks {
            let Some(only) = &broken.only_here else {
                continue;
            };
            if broken.status != Status::Blocking || broken.uncertain {
                continue;
            }
            let key = cache::moved_key(&broken.requirement, &broken.file, &only.callee);
            if let Some(at) = gone.iter().position(|had| *had == key) {
                gone.swap_remove(at);
                broken.status = Status::Existing;
                moved += 1;
            }
        }
        if moved > 0 {
            notes.push(format!(
                "{moved} of the calls broken before {} known by another fingerprint now: the function around {} was renamed, or {} moved within {} file. What was accepted of {} is to be accepted again (drift gate accept)",
                if moved == 1 { "is" } else { "are" },
                if moved == 1 { "it" } else { "them" },
                if moved == 1 { "it was" } else { "they were" },
                if moved == 1 { "its" } else { "their" },
                if moved == 1 { "it" } else { "them" },
            ));
        }
    }
    if let Some(files) = &options.files {
        let files: Vec<String> = files
            .iter()
            .map(|file| from_folder(file, &folder))
            .collect();
        let sure = |broken: &Break| broken.status != Status::NotSure;
        let found = breaks.iter().filter(|broken| sure(broken)).count();
        breaks.retain(|broken| broken.touches(&files));
        elsewhere = found - breaks.iter().filter(|broken| sure(broken)).count();
    }
    let mut left_out = LeftOut::read(&found.left_out, changed.as_deref());
    // What was not read blocks where the sealed rules say so, and only
    // of a change: a file it adds or changes (or every file, where
    // nothing came before it). What was there at the base is not the
    // change's.
    let holds = project.holds();
    let (unread, unsupported) = (holds.unread == Some(true), holds.unsupported == Some(true));
    if unread || unsupported {
        // Which of the files listed are the change's: all, where the
        // list is of the change already or nothing came before; of a
        // working tree against a base, those that differ from it.
        let of_change: Option<Option<Vec<String>>> = match (&base_said, &commit) {
            _ if changed.is_some() => Some(None),
            (Some(base), _) if base.commit.is_none() => Some(None),
            (None, Some(_)) => Some(None),
            (Some(base), None) if !options.staged => repo
                .as_ref()
                .zip(base.commit.as_deref())
                .and_then(|(repo, commit)| worktree_changed(repo, commit, &sub))
                .map(Some),
            _ => None,
        };
        if let Some(only) = of_change {
            left_out.hold(unread, unsupported, only.as_deref());
        }
    }
    let (not_sure, breaks): (Vec<Break>, Vec<Break>) = breaks
        .into_iter()
        .partition(|broken| broken.status == Status::NotSure);
    let broken = breaks.len() + elsewhere;
    drop(scratch);

    let requirements: Vec<Value> = found
        .requirements
        .iter()
        .map(|requirement| {
            let message = messages
                .iter()
                .find(|(name, _, _)| requirement["name"].as_str() == Some(name))
                .and_then(|(_, message, _)| message.clone());
            // How many break it, whether accepted or not: the engine
            // counts what is accepted apart (`arch.poll`), and here it
            // is each break that says whether it is.
            let count = |unsure: bool| {
                found
                    .broken
                    .iter()
                    .filter(|broken| {
                        broken["requirement"] == requirement["name"]
                            && broken["uncertain"].as_bool().unwrap_or(false) == unsure
                    })
                    .count()
            };
            let mut said = json!({
                "name": requirement["name"],
                "from": requirement["from"],
                "to": requirement["to"],
                "through": requirement["through"],
                "message": message,
                "broken": count(false),
            });
            // Said only where they are not the usual, as the engine
            // says them: one about where calls are made, one by value,
            // and how many drift could not tell of.
            if !requirement["calls"].is_null() {
                said["calls"] = requirement["calls"].clone();
                said["only_in"] = requirement["only_in"].clone();
            }
            if !requirement["by"].is_null() {
                said["by"] = requirement["by"].clone();
            }
            if !requirement["capability"].is_null() {
                said["capability"] = requirement["capability"].clone();
                if !requirement["scope"].is_null() {
                    said["scope"] = requirement["scope"].clone();
                    said["root"] = requirement["root"].clone();
                }
                said["only_in"] = requirement["only_in"].clone();
                if requirement["no_unrecorded"] == json!(true) {
                    said["no_unrecorded"] = json!(true);
                }
                if !requirement["sealed"].is_null() {
                    said["sealed"] = requirement["sealed"].clone();
                }
            }
            if count(true) > 0 {
                said["uncertain"] = json!(count(true));
            }
            said
        })
        .collect();
    let truncated = found.truncated || before.as_ref().is_some_and(|base| base.truncated);
    let blocking = breaks
        .iter()
        .filter(|broken| broken.status == Status::Blocking)
        .count();
    let exit = if blocking > 0 || seal.blocks || !left_out.blocking.is_empty() {
        EXIT_BLOCKED
    } else if truncated && (options.strict || holds.truncated == Some(true)) {
        EXIT_TRUNCATED
    } else {
        EXIT_CLEAN
    };
    if truncated {
        notes.push(
            "the check stopped at a bound ([look] in .drift/flow.toml), so more may be broken"
                .to_string(),
        );
    }
    // What is staged and passed is the tree of the commit about to be
    // made: kept, so that the hook asked about that commit a moment
    // later does not check the same tree again (gate::gate_check).
    if options.staged
        && commit.is_none()
        && exit == EXIT_CLEAN
        && !borrowed
        && options.files.is_none()
        // Not under pinned owners: the hold reads no pin.
        && !seal.pinned
        && let Some(repo) = &repo
        && let Ok(scratch) = Scratch::new()
        && let (Ok(tree), Ok(git_dir)) = (repo.staged_tree(&scratch), repo.common_dir())
    {
        let sub = sub.to_string_lossy();
        cache::keep_passed(&cache::passed_entry(
            &git_dir,
            &tree,
            base_said.as_ref().and_then(|base| base.commit.as_deref()),
            &cache::assertions_of(repo, "", &sub),
            &sub,
            &packs_mark,
        ));
    }
    timings.say("in all", timings.started.elapsed());
    let report = Report {
        folder: folder_said,
        mode,
        commit,
        base: base_said,
        requirements,
        broken,
        breaks,
        not_sure,
        unsure_before: before
            .as_ref()
            .map(|base| base.unsure.iter().cloned().collect())
            .unwrap_or_default(),
        all: options.all,
        truncated,
        problems: found.problems,
        notes,
        left_out: Some(left_out),
        holds,
        exit,
        seal,
        packs,
    };
    Ok((report, format))
}

/// `drift check` with `args`: what it prints, and its exit status.
#[must_use]
pub fn main(args: &[String]) -> i32 {
    if let Some(code) = crate::first_run::dispatch(args) {
        return code;
    }
    let options = match Options::parse(args) {
        Ok(options) => options,
        Err(why) => {
            eprintln!("drift check: {why}\n\n{USAGE}");
            return EXIT_BAD;
        }
    };
    if options.help {
        print!("{USAGE}");
        return EXIT_CLEAN;
    }
    if options.license {
        print!("{}", include_str!("../../../../LICENSE"));
        return EXIT_CLEAN;
    }
    if options.version {
        println!("drift check {}", drift_kernel::version());
        return EXIT_CLEAN;
    }
    if options.packs_digest {
        // The packs as a check finds them, so that what is said is what
        // a seal made here would pin: the Mac app, Linux and the gate's
        // tarball are held to one (Scripts/pack-check.sh).
        let (resources, _) = resources::of(&options.resources);
        return match resources::packs_digest(&resources.packs) {
            Some(digest) => {
                println!("sha256:{digest}");
                EXIT_CLEAN
            }
            None => {
                eprintln!(
                    "drift check: no language packs can be read at {}",
                    resources.packs.display()
                );
                EXIT_BAD
            }
        };
    }
    match run(&options) {
        Err(Unreadable(why)) => {
            // A rejected pin must leave stdout empty even for JSON.
            // Only missing resources have a structured startup error.
            if matches!(options.format, Some(Format::Json))
                && resources::of(&options.resources).0.missing().as_ref() == Some(&why)
            {
                println!(
                    "{}",
                    json!({"schema":crate::output::SCHEMA,"analysis":"error","error":why,"exit":EXIT_BAD})
                );
            }
            eprintln!("drift check: {why}");
            EXIT_BAD
        }
        Ok((report, format)) => {
            for problem in &report.problems {
                eprintln!("drift check: warning: {problem}");
            }
            for note in &report.notes {
                eprintln!("drift check: {note}");
            }
            print!("{}", report.said(format));
            // A commit that passed, whole, is one the gate has checked.
            if options.files.is_none() {
                crate::ledger::enter_checked(&report);
            }
            report.exit
        }
    }
}
