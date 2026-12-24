//! The commands for flow: the ways, by calls, from where a stranger's
//! data comes into a folder's code to where it must not reach.
//!
//! - `flow.start` sets a look through a folder going and answers at
//!   once; `flow.poll` says how it is getting on, and hands over what
//!   was found once it is done. A folder has one look at a time:
//!   starting another calls off the one before. Text that is open and
//!   not saved is read as it is, not as it is on disk. A file whose
//!   text is as it was the look before is not read through again, and
//!   a script with no ending to its name is read by what its first
//!   line says runs it.
//! - `flow.export` writes what a look found as Markdown or as SARIF.
//! - A folder's own rules are in `.drift/flow.toml`, read over the
//!   packs' each time a look starts. `flow.mark` adds a rule to it,
//!   and `flow.catalog` says what is being looked for.
//! - What a person has said of a path (`flow.review`) is in the
//!   folder's `.drift/flow-reviews.toml`, and is put on each path as
//!   it is handed over or written out: read each time, so that what
//!   is said shows on a look that was made before it was said.
//! - A look can be compared with what the folder was at a commit
//!   (`since`): each path then says whether a step of it is on a line
//!   written since, and whether the path was there before. The lines
//!   are git's (the installed one, run on the look's own thread), and
//!   what was there before is found by looking through the files as
//!   the commit has them, by the rules as they are now.
//! - A look can be asked about one function instead of the rules'
//!   ends (`ask`): what reaches it, with it as the one sink, or where
//!   what it has goes, with it as the one source. The function is the
//!   one a place is in, or, asked again after the file was written
//!   in, the one of that name nearest it.
//! - `flow.wait` is for tests.
//!
//! A look can be told what a language server said calls reach
//! (`calls`): those calls are taken to reach that and nothing else,
//! and the rest are worked out by name. The look does not ask a server
//! itself: servers are the main thread's, and are asked only about
//! documents they have been shown, so the shell asks
//! (`lsp.call_hierarchy`, `lsp.outgoing_calls`) and hands the answers
//! over when it starts the look.
//!
//! What is found is `drift-flow`'s to say. It is reachability, not
//! proof.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;

use drift_flow::{
    Asked, Bounds, Catalogs, Defined, File, Found, Kept, Known, Project, Readers, Review, Reviews,
    Rule, Spot, Verdict, ask, function_at, function_named, markdown, paths_with, sarif,
};
use drift_git::{Git, LinesChanged, Repo};
use drift_syntax::{Languages, Packs};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::{io_error, parse};
use crate::{CommandError, CommandSpec, Engine};

/// Where a folder keeps its own rules, from its root.
pub(crate) const PROJECT: &str = ".drift/flow.toml";
/// Where it keeps what has been said of its paths.
pub(crate) const REVIEWS: &str = ".drift/flow-reviews.toml";

/// What has been said of the paths of the folder at `root`: nothing,
/// if it has no such file.
pub(crate) fn reviews_of(root: &Path) -> Result<Reviews, String> {
    match fs::read_to_string(root.join(REVIEWS)) {
        Ok(text) => Reviews::parse(&text).map_err(|why| format!("{REVIEWS}: {why}")),
        Err(_) => Ok(Reviews::default()),
    }
}

/// What a look found, with what has been said of each path as it is
/// now; and what was wrong with what has been said, if it could not be
/// read.
fn reviewed(look: &Look, found: &Found) -> (Found, Option<String>) {
    let mut found = found.clone();
    match reviews_of(&look.root) {
        Ok(reviews) => {
            found.reviewed(&reviews);
            (found, None)
        }
        Err(why) => (found, Some(why)),
    }
}

/// The most that may be asked for of each bound: more is not looking
/// further, it is not coming back.
const MOST_DEPTH: usize = drift_flow::Look::MOST_DEPTH;
const MOST_EACH: usize = drift_flow::Look::MOST_EACH;
const MOST_PATHS: usize = drift_flow::Look::MOST_PATHS;
/// The most calls a look may be told a server's answer for.
const MOST_CALLS: usize = 100_000;

/// How a look is getting on, and what it found.
#[derive(Default)]
pub(crate) struct Progress {
    /// How many files it has to read, and how many it has.
    pub(crate) files: usize,
    pub(crate) read: usize,
    /// How many of them it read through: the rest were as they were
    /// the look before.
    pub(crate) parsed: usize,
    /// How many files of a language with a catalog it left out as
    /// tests.
    pub(crate) tests_left_out: usize,
    pub(crate) done: bool,
    pub(crate) cancelled: bool,
    /// What it was compared with, if it was: the name asked for, and
    /// the commit that came to.
    pub(crate) since: Option<(String, String)>,
    /// The one function it was asked about, if it was, as it is
    /// handed over.
    pub(crate) asked: Option<Value>,
    pub(crate) found: Found,
    pub(crate) problems: Vec<String>,
    /// For a check of a folder's requirements: what breaks them, and
    /// each requirement with how many paths do.
    pub(crate) checked: drift_flow::Checked,
    pub(crate) requirements: Vec<Value>,
    /// For a check of a folder's requirements: each file that was
    /// left out of it, with the rule that left it out, and each held
    /// though a name alone would leave it out, with the file that
    /// reaches it.
    pub(crate) left_out: Vec<(String, &'static str)>,
    pub(crate) judged: Vec<(String, String)>,
    /// For a census: what it found, and the files it read, which what
    /// choosing a way would break is worked out from.
    pub(crate) census: Option<(drift_flow::Census, Arc<Vec<File>>)>,
    /// For a census: every file is read, and who calls what is being
    /// worked out.
    pub(crate) counting: bool,
    pub(crate) hold_suspected: bool,
}

/// What a look and whoever asks about it share.
pub(crate) struct Shared {
    pub(crate) cancelled: AtomicBool,
    pub(crate) progress: Mutex<Progress>,
    pub(crate) done: Condvar,
}

impl Shared {
    pub(crate) fn new() -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            progress: Mutex::new(Progress::default()),
            done: Condvar::new(),
        }
    }

    pub(crate) fn change(&self, change: impl FnOnce(&mut Progress)) {
        change(&mut self.progress.lock().unwrap_or_else(PoisonError::into_inner));
    }

    pub(crate) fn finish(&self, change: impl FnOnce(&mut Progress)) {
        self.change(|progress| {
            change(progress);
            progress.done = true;
        });
        self.done.notify_all();
    }

    /// Runs `work`, the whole of what a thread of its own does for a look,
    /// a check or a census. If it panics, that is a problem of `what`,
    /// said, and it is over: nothing waits on it for ever, and the app it
    /// is in goes on.
    pub(crate) fn run(&self, what: &str, work: impl FnOnce()) {
        if let Err(panic) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)) {
            let why = panic
                .downcast_ref::<&str>()
                .map(|why| (*why).to_owned())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "for no reason it gave".to_owned());
            self.finish(|progress| {
                progress
                    .problems
                    .push(format!("the {what} stopped part way: {why}"));
            });
        }
    }
}

/// What a look through a folder found in each of its files, for the
/// look after it.
pub(crate) type KeptFiles = Arc<Mutex<Kept>>;

/// What a look found in a folder as a commit has it: what was read of
/// each file, and the fingerprint of every path, with what they were
/// found by (the commit, the rules, the bounds). A look compared with
/// the same commit by the same rules does not look through it again.
#[derive(Default)]
pub(crate) struct Before {
    kept: Kept,
    by: String,
    fingerprints: HashSet<String>,
}

impl Before {
    /// Where what is found in files is kept beyond this run from now on.
    pub(crate) fn set_lasting(&mut self, lasting: Option<Arc<dyn drift_flow::Lasting>>) {
        self.kept.set_lasting(lasting);
    }
}

pub(crate) type BeforeKept = Arc<Mutex<Before>>;

/// What a look is compared with, and what with.
struct Since {
    /// The name of the commit: `HEAD`, or a branch.
    name: String,
    git: Option<Git>,
    before: BeforeKept,
}

/// A look through a folder, under way or over.
pub(crate) struct Look {
    /// The folder's root, which the files' paths are from.
    pub(crate) root: PathBuf,
    pub(crate) shared: Arc<Shared>,
    /// Whether it was told to look through tests, and how far it
    /// looked: what a look for where one of its paths came in looks
    /// with.
    pub(crate) tests: Option<bool>,
    pub(crate) bounds: Bounds,
    /// Its calls put to the language servers, if they are to be.
    pub(crate) servers: Option<crate::flow_servers::Pass>,
}

impl Look {
    /// The folder it looks through.
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// Whether it looks through tests, and how far.
    pub(crate) fn how(&self) -> (bool, Bounds) {
        (
            self.tests.unwrap_or_else(|| tests_wanted(&self.root)),
            self.bounds,
        )
    }

    /// The resolved function, including the name a caret lookup found.
    pub(crate) fn question(&self) -> Option<AskArgs> {
        let progress = self
            .shared
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let item = progress.asked.as_ref()?;
        Some(AskArgs {
            what: item["what"].as_str()?.to_owned(),
            file: item["file"].as_str()?.to_owned(),
            name: item["function"].as_str().map(str::to_owned),
            line: u32::try_from(item["at"]["line"].as_u64()?).ok()?,
            column: 0,
        })
    }

    /// The path of `fingerprint` it found, once it is done: None if it
    /// is not done or found none.
    pub(crate) fn path(&self, fingerprint: &str) -> Option<drift_flow::Path> {
        let progress = self
            .shared
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !progress.done {
            return None;
        }
        progress
            .found
            .paths
            .iter()
            .find(|path| path.fingerprint == fingerprint)
            .cloned()
    }
}

impl Drop for Look {
    fn drop(&mut self) {
        self.shared.cancelled.store(true, Ordering::Relaxed);
    }
}

/// The packs' catalogs with the rules of the folder at `root` over
/// them, and what was wrong with any of it.
pub(crate) fn catalogs_for(root: &Path, packs: &Packs) -> (Catalogs, Vec<String>) {
    let (catalogs, mut problems) = Catalogs::load(packs);
    // No file is a folder with no rules of its own.
    let Ok(text) = fs::read_to_string(root.join(PROJECT)) else {
        return (catalogs, problems);
    };
    match Project::parse(&text) {
        Ok(project) => (catalogs.over(&project), problems),
        Err(why) => {
            problems.push(format!("{PROJECT}: {why}"));
            (catalogs, problems)
        }
    }
}

/// Whether the folder at `root` says in its own rules that its tests
/// are looked through. Rules that cannot be read say nothing of it:
/// what is wrong with them is said where the rules are read.
/// How far the folder at `root` says a look goes (`[look]`): nothing,
/// if its rules cannot be read.
pub(crate) fn look_wanted(root: &Path) -> drift_flow::Look {
    fs::read_to_string(root.join(PROJECT))
        .ok()
        .and_then(|text| Project::parse(&text).ok())
        .map(|project| project.look())
        .unwrap_or_default()
}

/// What the folder at `root` leaves out of its ways: what its own
/// rules say (`ignore`), and the directories that hold someone
/// else's code (`drift_flow::Left`).
pub(crate) fn left_wanted(root: &Path) -> drift_flow::Left {
    let project = fs::read_to_string(root.join(PROJECT))
        .ok()
        .and_then(|text| Project::parse(&text).ok());
    drift_flow::Left::of(project.as_ref())
}

pub(crate) fn tests_wanted(root: &Path) -> bool {
    fs::read_to_string(root.join(PROJECT))
        .ok()
        .and_then(|text| Project::parse(&text).ok())
        .is_some_and(|project| project.tests())
}

/// Reads `files`, which are paths from `root`, and finds the paths
/// through them. `unsaved` is the text of those that are open in an
/// editor and not saved, and `kept` what the look before found in
/// each file.
///
/// A file is read if its language has a catalog: by its name, or, for
/// a script with no ending to its name, by what its first line says
/// runs it. One its language's pack calls a test is not, unless
/// `tests` says so, or, if it says nothing, the folder's own rules do.
/// Says of each path of `found` how it stands against what the folder
/// at `root` was at the commit `since` names: whether a step of it is
/// on a line written since, and whether it was there before. Gives
/// back the commit, or why the two could not be compared.
#[allow(clippy::too_many_arguments)]
fn compare(
    root: &Path,
    since: &Since,
    tests: bool,
    bounds: &Bounds,
    languages: &mut Languages,
    readers: &mut Readers,
    found: &mut Found,
    shared: &Shared,
) -> Result<String, String> {
    let said = |why: &dyn std::fmt::Display| format!("since {}: {why}", since.name);
    let git = since
        .git
        .as_ref()
        .ok_or_else(|| said(&"git was not found"))?;
    // Git names its folder as it really is, links followed.
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let repo = Repo::discover(git, &root).map_err(|why| said(&why))?;
    let commit = repo.base_of(&since.name).map_err(|why| said(&why))?;
    // The folder's place in the repository, which git's paths are from.
    let prefix = root
        .strip_prefix(repo.root())
        .ok()
        .map(|inside| inside.to_string_lossy().into_owned())
        .filter(|inside| !inside.is_empty())
        .map_or_else(String::new, |inside| format!("{inside}/"));
    let changed: HashMap<String, LinesChanged> = repo
        .changed_since(&commit)
        .map_err(|why| said(&why))?
        .into_iter()
        .filter_map(|lines| {
            let path = lines.path.strip_prefix(prefix.as_str())?.to_string();
            Some((path, lines))
        })
        .collect();

    let rules = fs::read_to_string(root.join(PROJECT)).unwrap_or_default();
    let by = format!("{commit}\n{tests}\n{bounds:?}\n{rules}");
    let mut before = since.before.lock().unwrap_or_else(PoisonError::into_inner);
    if before.by != by {
        let found = found_at(
            &repo,
            &commit,
            &prefix,
            tests,
            bounds,
            languages,
            readers,
            &mut before.kept,
            None,
            &|| !shared.cancelled.load(Ordering::Relaxed),
        )
        .map_err(|why| said(&why))?;
        before.fingerprints = found.into_iter().map(|path| path.fingerprint).collect();
        before.by = by;
    }
    found.compared(
        |file, first, last| {
            changed
                .get(file)
                .is_some_and(|lines| lines.touches(first, last))
        },
        &before.fingerprints,
    );
    Ok(commit)
}

/// The paths through the folder at `prefix` in `repo` (its place from
/// the repository's top, ending in `/`, or nothing for the top) as
/// `commit` has it, by the rules as they are now. `kept` is what was
/// read of each file before, by its text, and is added to; reading
/// stops when `going` says not to.
#[allow(clippy::too_many_arguments)]
pub(crate) fn found_at(
    repo: &Repo,
    commit: &str,
    prefix: &str,
    tests: bool,
    bounds: &Bounds,
    languages: &mut Languages,
    readers: &mut Readers,
    kept: &mut Kept,
    question: Option<&AskArgs>,
    going: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<drift_flow::Path>, String> {
    let said = |why: &dyn std::fmt::Display| why.to_string();
    // The files the commit has under the folder that a catalog may
    // read: by their names, and, for what may be a script, by what
    // their first lines say.
    let asked: Vec<String> = repo
        .files_at(commit)
        .map_err(|why| said(&why))?
        .into_iter()
        .filter(|path| {
            path.strip_prefix(prefix).is_some_and(|inside| {
                let name = inside.rsplit('/').next().unwrap_or(inside);
                // A go.mod or a Cargo.toml says where the packages of
                // the files beside it are: it is read with them.
                !name.contains('.')
                    || matches!(name, "go.mod" | "Cargo.toml")
                    || readers.language_of(languages, inside, || None).is_some()
            })
        })
        .collect();
    let texts: HashMap<String, String> = repo
        .texts_at(commit, &asked)
        .map_err(|why| said(&why))?
        .into_iter()
        .filter_map(|(path, bytes)| {
            let inside = path.strip_prefix(prefix)?.to_string();
            Some((inside, String::from_utf8(bytes).ok()?))
        })
        .collect();
    let mut wanted: Vec<(String, String)> = texts
        .iter()
        .filter_map(|(path, text)| {
            let language =
                readers.language_of(languages, path, || Some(text.chars().take(256).collect()))?;
            let is_test = languages
                .packs()
                .pack(&language)
                .is_some_and(|pack| pack.is_test(path));
            (tests || !is_test).then(|| (path.clone(), language))
        })
        .collect();
    wanted.sort();
    let read = readers.read_all(
        languages,
        &wanted,
        &|path| texts.get(path).cloned(),
        kept,
        going,
    );
    if read.stopped {
        return Err("the look was called off".to_string());
    }
    let mut files: Vec<File> = read.files.iter().map(|file| File::clone(file)).collect();
    if let Some(question) = question {
        // Replay the same synthetic source or sink before comparing shapes.
        // A function that did not exist yet cannot have this path.
        let Ok(selected) = asked_of(&mut files, question, Path::new(""), &|path| {
            texts.get(path).cloned()
        }) else {
            return Ok(Vec::new());
        };
        if question
            .name
            .as_ref()
            .is_some_and(|name| selected["function"] != *name)
        {
            return Ok(Vec::new());
        }
    }
    Ok(paths_with(&files, bounds, &[]).paths)
}

/// The byte of `text` that column `column` of its line `line` is at,
/// the column counted as an editor counts it, in UTF-16. Past the
/// line's end is its end; None past the text's.
fn byte_at(text: &str, line: u32, column: u32) -> Option<usize> {
    let mut start = 0;
    for _ in 0..line {
        start += text[start..].find('\n')? + 1;
    }
    let rest = &text[start..];
    let rest = &rest[..rest.find('\n').unwrap_or(rest.len())];
    let mut units = 0;
    for (byte, char) in rest.char_indices() {
        if units >= column as usize {
            return Some(start + byte);
        }
        units += char.len_utf16();
    }
    Some(start + rest.len())
}

/// Makes the function `asked` names the one end of `files` it asks
/// for, and says which function that is, as it is handed over; or
/// says why not.
fn asked_of(
    files: &mut [File],
    asked: &AskArgs,
    root: &Path,
    text_of: &dyn Fn(&str) -> Option<String>,
) -> Result<Value, String> {
    let path = Path::new(&asked.file)
        .strip_prefix(root)
        .map_or(asked.file.clone(), |from| {
            from.to_string_lossy().into_owned()
        });
    let file = files
        .iter()
        .position(|file| file.path == path)
        .ok_or_else(|| format!("{path} is not a file flow reads here"))?;
    let text = text_of(&path).unwrap_or_default();
    let named = asked
        .name
        .as_deref()
        .and_then(|name| function_named(&files[file], name, asked.line));
    let function = named
        .or_else(|| function_at(&files[file], byte_at(&text, asked.line, asked.column)?))
        .ok_or_else(|| {
            format!(
                "{path}:{}: this is in no function to ask about",
                asked.line + 1
            )
        })?;
    let line = files[file].facts.functions[function].at.line;
    let shown = text
        .lines()
        .nth(line as usize)
        .unwrap_or_default()
        .to_string();
    let what = if asked.what == "goes" {
        Asked::Goes
    } else {
        Asked::Reaches
    };
    let of = ask(files, file, function, what, &shown);
    Ok(json!({
        "what": asked.what,
        "file": path,
        "function": of.name,
        "at": of.at,
    }))
}

/// Reads `files`, which are paths from `root`, by `readers`: those
/// whose language has a catalog, and of those the ones its pack calls
/// tests only if `tests`. `unsaved` is the text of those open in an
/// editor and not saved, and `kept` what was found in each file the
/// look before. Says how it is getting on in `shared`. None if it was
/// called off.
#[allow(clippy::too_many_arguments)]
pub(crate) fn read_folder(
    root: &Path,
    files: &[String],
    tests: bool,
    languages: &mut Languages,
    readers: &mut Readers,
    unsaved: &HashMap<String, String>,
    kept: &Mutex<Kept>,
    shared: &Shared,
) -> Option<Vec<File>> {
    read_folder_with(
        root, files, tests, false, languages, readers, unsaved, kept, shared,
    )
    .map(|(files, _)| files)
}

/// As [`read_folder`], and the files a pack calls tests that are left
/// out (none where `tests` says they are looked through), by their
/// paths. With `tests_too` those are read as well, and are among the
/// files given back: a check of requirements over capabilities then
/// asks which of them the folder's own code reaches
/// (`drift_flow::left_reach`), and holds only those.
#[allow(clippy::too_many_arguments)]
pub(crate) fn read_folder_with(
    root: &Path,
    files: &[String],
    tests: bool,
    tests_too: bool,
    languages: &mut Languages,
    readers: &mut Readers,
    unsaved: &HashMap<String, String>,
    kept: &Mutex<Kept>,
    shared: &Shared,
) -> Option<(Vec<File>, std::collections::BTreeSet<String>)> {
    let unread = Mutex::new((0_usize, Vec::new()));
    let text_of = |path: &str| {
        if let Some(text) = unsaved.get(path) {
            return Some(text.clone());
        }
        match fs::read_to_string(root.join(path)) {
            Ok(text) => Some(text),
            Err(e) => {
                // The reader also probes for optional manifests such as go.mod.
                if !files.iter().any(|file| file == path) {
                    return None;
                }
                let mut skipped = unread.lock().unwrap_or_else(PoisonError::into_inner);
                skipped.0 += 1;
                if skipped.1.len() < 8 {
                    skipped.1.push(format!("Skipped {path}: {e}"));
                }
                None
            }
        }
    };
    let mut tests_left_out = 0;
    let mut left_as_tests = std::collections::BTreeSet::new();
    let wanted: Vec<(String, String)> = files
        .iter()
        .filter_map(|path| {
            let language =
                readers.language_of(languages, path, || match unsaved.get(path.as_str()) {
                    Some(text) => Some(text.clone()),
                    None => drift_syntax::read_start(&root.join(path)),
                })?;
            let is_test = || {
                languages
                    .packs()
                    .pack(&language)
                    .is_some_and(|pack| pack.is_test(path))
            };
            if !tests && is_test() {
                tests_left_out += 1;
                left_as_tests.insert(path.clone());
                if !tests_too {
                    return None;
                }
            }
            Some((path.clone(), language))
        })
        .collect();
    shared.change(|progress| {
        progress.files = wanted.len() - if tests_too { tests_left_out } else { 0 };
        progress.tests_left_out = tests_left_out;
    });
    let read = {
        // One look at a time reads a folder: a look that was called
        // off stops at its next file, and this one waits that long.
        let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
        readers.read_all(languages, &wanted, &text_of, &mut kept, &|| {
            shared.change(|progress| progress.read += 1);
            !shared.cancelled.load(Ordering::Relaxed)
        })
    };
    if read.stopped || shared.cancelled.load(Ordering::Relaxed) {
        return None;
    }
    let (count, mut errors) = unread.into_inner().unwrap_or_else(PoisonError::into_inner);
    shared.change(|progress| {
        progress.parsed = read.parsed;
        progress.read = progress.read.saturating_sub(count);
        if count > 0 {
            progress.problems.push(format!(
                "Incomplete scan. Could not read {count} source file(s)."
            ));
            progress.problems.append(&mut errors);
        }
    });
    // What is kept stays as it is: the search has its own of each.
    Some((
        read.files.iter().map(|file| File::clone(file)).collect(),
        left_as_tests,
    ))
}

#[allow(clippy::too_many_arguments)]
fn look(
    root: &Path,
    files: &[String],
    tests: Option<bool>,
    packs: Packs,
    unsaved: &HashMap<String, String>,
    bounds: &Bounds,
    known: &[Known],
    kept: &Mutex<Kept>,
    since: Option<&Since>,
    asked: Option<&AskArgs>,
    shared: &Shared,
) {
    let mut languages = Languages::new(packs);
    let (catalogs, mut problems) = catalogs_for(root, languages.packs());
    let mut readers = Readers::new(catalogs);
    let text_of = |path: &str| {
        unsaved
            .get(path)
            .cloned()
            .or_else(|| fs::read_to_string(root.join(path)).ok())
    };
    let tests = tests.unwrap_or_else(|| tests_wanted(root));
    let Some(mut files) = read_folder(
        root,
        files,
        tests,
        &mut languages,
        &mut readers,
        unsaved,
        kept,
        shared,
    ) else {
        shared.finish(|progress| progress.cancelled = true);
        return;
    };
    // One function for an end, if that was asked: or nothing found,
    // if there is no such function.
    let of = asked.map(|asked| asked_of(&mut files, asked, root, &text_of));
    let (of, mut found) = match of {
        Some(Err(why)) => {
            problems.push(why);
            (None, Found::default())
        }
        Some(Ok(of)) => (Some(of), paths_with(&files, bounds, known)),
        None => (None, paths_with(&files, bounds, known)),
    };
    // The line of each hop, from the few files the paths go through.
    let mut texts: HashMap<String, Option<String>> = HashMap::new();
    found.show(|file, line| {
        let text = texts
            .entry(file.to_string())
            .or_insert_with(|| text_of(file));
        text.as_deref()?
            .lines()
            .nth(line as usize)
            .map(str::to_string)
    });
    // How each path stands against a change, if that was asked.
    let mut compared = None;
    if let Some(since) = since {
        match compare(
            root,
            since,
            tests,
            bounds,
            &mut languages,
            &mut readers,
            &mut found,
            shared,
        ) {
            Ok(commit) => compared = Some((since.name.clone(), commit)),
            Err(why) => problems.push(why),
        }
    }
    problems.extend(readers.take_problems());
    problems.extend(languages.take_problems());
    shared.finish(|progress| {
        progress.since = compared;
        progress.asked = of;
        progress.found = found;
        progress.problems = problems;
    });
}

#[derive(Deserialize)]
struct StartArgs {
    workspace: u64,
    /// The most hops a path may have.
    depth: Option<usize>,
    /// The most of them that may go back to a caller.
    returns: Option<usize>,
    /// The most paths kept from one source to one sink.
    each: Option<usize>,
    /// The most paths kept in all.
    limit: Option<usize>,
    /// What a language server said calls reach.
    calls: Option<Vec<CallArgs>>,
    /// Whether the look's calls are put to the language servers once
    /// it is done, and it is made again by what they say.
    servers: Option<bool>,
    /// Whether test files are looked through: if not given, as the
    /// folder's own rules say, and if they say nothing, not.
    tests: Option<bool>,
    /// The commit to compare the folder with, by a name git knows it
    /// by: `HEAD`, or a branch.
    since: Option<String>,
    /// The one function to ask about, in place of the rules' sinks or
    /// their sources.
    ask: Option<AskArgs>,
}

/// What to ask of one function, and which.
#[derive(Deserialize)]
pub(crate) struct AskArgs {
    /// `reaches` or `goes`.
    what: String,
    /// Its file, by its whole path or its path from the folder's root.
    file: String,
    /// A place in it, as an editor counts.
    line: u32,
    column: u32,
    /// Its name, if it is known: then it is the function of that name
    /// nearest the line, wherever the place now is.
    #[serde(default)]
    name: Option<String>,
}

/// A place a server named: a file, by its whole path or its path from
/// the folder's root, and a line and column there. What a server's
/// call item has besides is let be, so that one can be handed over as
/// it came.
#[derive(Deserialize)]
struct SpotArgs {
    path: String,
    line: u32,
    column: u32,
}

/// What a server said a call reaches: where the call is, and the name
/// of the function it reaches, or null for nothing in the folder.
#[derive(Deserialize)]
struct CallArgs {
    #[serde(flatten)]
    at: SpotArgs,
    to: Option<SpotArgs>,
}

impl SpotArgs {
    /// As flow takes it, with its path from `root`.
    fn spot(self, root: &Path) -> Spot {
        let path = Path::new(&self.path)
            .strip_prefix(root)
            .map_or(self.path.clone(), |from| {
                from.to_string_lossy().into_owned()
            });
        Spot {
            file: path,
            line: self.line,
            column: self.column,
        }
    }
}

#[derive(Deserialize)]
struct FlowArgs {
    flow: u64,
}

fn no_such_flow(id: u64) -> CommandError {
    CommandError::new("no_such_flow", format!("there is no flow {id}"))
}

impl Engine {
    pub(crate) fn flow(&self, id: u64) -> Result<&Look, CommandError> {
        self.flows
            .get(&id)
            .map(|(_, look)| look)
            .ok_or_else(|| no_such_flow(id))
    }
}

/// Sets a look through a folder going. Whatever look that folder had
/// is called off.
fn flow_start(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let (workspace, look, listing) = begin(engine, args)?;
    engine.flows.retain(|_, (of, _)| *of != workspace);
    let id = engine.next_id();
    engine.flows.insert(id, (workspace, look));
    // A folder still being listed is looked through as far as it is
    // listed.
    Ok(json!({"flow": id, "listing": listing}))
}

/// A look through a folder set going, as `flow.start` is asked for it:
/// the folder's number, the look, and whether the folder was still
/// being listed.
pub(crate) fn begin(engine: &mut Engine, args: Value) -> Result<(u64, Look, bool), CommandError> {
    let again = args.clone();
    let StartArgs {
        workspace,
        depth,
        returns,
        each,
        limit,
        calls,
        servers,
        tests,
        since,
        ask,
    } = parse(args)?;
    if let Some(ask) = &ask
        && !matches!(ask.what.as_str(), "reaches" | "goes")
    {
        return Err(CommandError::new(
            "bad_arguments",
            "what is asked of a function is what \"reaches\" it or where it \"goes\"",
        ));
    }
    if ask.is_some() && since.is_some() {
        return Err(CommandError::new(
            "bad_arguments",
            "a look that asks about one function is not compared with a commit",
        ));
    }
    let calls = calls.unwrap_or_default();
    if calls.len() > MOST_CALLS {
        return Err(CommandError::new(
            "bad_arguments",
            format!("calls: a look is told of at most {MOST_CALLS}"),
        ));
    }
    // What is open and not saved is read as it is now.
    let unsaved: HashMap<String, String> = engine
        .open_under(workspace)?
        .into_iter()
        .filter(|(_, document)| document.buffer.is_dirty())
        .map(|(path, document)| {
            let text = document.buffer.text();
            (path, text.slice_to_string(0..text.len_bytes()))
        })
        .collect();
    let folder = engine.workspace(workspace)?;
    let (root, files, listing) = (
        folder.root().to_path_buf(),
        folder.files(),
        folder.is_indexing(),
    );
    // What is asked goes over what the folder says, and that over the
    // usual.
    let usual = look_wanted(&root).over(Bounds::default());
    let bounds = Bounds {
        depth: depth.unwrap_or(usual.depth).min(MOST_DEPTH),
        returns: returns.unwrap_or(usual.returns).min(MOST_DEPTH),
        each: each.unwrap_or(usual.each).clamp(1, MOST_EACH),
        limit: limit.unwrap_or(usual.limit).clamp(1, MOST_PATHS),
        ..usual
    };
    let servers = (calls.is_empty()
        && servers.unwrap_or_else(|| look_wanted(&root).servers.unwrap_or(false)))
    .then(|| crate::flow_servers::Pass::Wanted { args: again });
    let packs = engine.languages.borrow().packs().clone();
    let known: Vec<Known> = calls
        .into_iter()
        .map(|call| Known {
            at: call.at.spot(&root),
            to: call.to.map(|to| to.spot(&root)),
        })
        .collect();
    let kept = engine.kept_for(workspace);
    let since = since.map(|name| Since {
        name,
        git: engine.git.git(),
        before: {
            let lasting = engine.lasting();
            engine
                .flow_before
                .entry(workspace)
                .or_insert_with(|| {
                    Arc::new(Mutex::new(Before {
                        kept: Kept::lasting(lasting),
                        ..Before::default()
                    }))
                })
                .clone()
        },
    });
    let shared = Arc::new(Shared {
        cancelled: AtomicBool::new(false),
        progress: Mutex::new(Progress::default()),
        done: Condvar::new(),
    });
    let (running, from) = (shared.clone(), root.clone());
    let spawned = thread::Builder::new()
        .name("drift-flow".to_owned())
        .spawn(move || {
            let shared = running.clone();
            shared.run("look", || {
                look(
                    &from,
                    &files,
                    tests,
                    packs,
                    &unsaved,
                    &bounds,
                    &known,
                    &kept,
                    since.as_ref(),
                    ask.as_ref(),
                    &running,
                )
            });
        });
    if spawned.is_err() {
        // No thread to be had: a look that found nothing, and says so.
        shared.finish(|progress| {
            progress
                .problems
                .push("no thread could be started to look".to_string())
        });
    }
    Ok((
        workspace,
        Look {
            root,
            shared,
            tests,
            bounds,
            servers,
        },
        listing,
    ))
}

/// How a look is getting on; and, once it is done, what it found.
fn flow_poll(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FlowArgs { flow } = parse(args)?;
    engine.flow(flow)?;
    crate::flow_servers::advance(engine, flow)?;
    let look = engine.flow(flow)?;
    let asking = look.servers.as_ref().filter(|pass| pass.pending());
    let servers = look
        .servers
        .as_ref()
        .map(crate::flow_servers::Pass::described);
    if asking.is_some() {
        // The look by name is done; the one by what the servers say is
        // not yet begun.
        let progress = look
            .shared
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        return Ok(json!({
            "done": false,
            "cancelled": false,
            "files": progress.files,
            "read": progress.read,
            "parsed": progress.parsed,
            "tests_left_out": progress.tests_left_out,
            "paths": [],
            "since": null,
            "asked": null,
            "truncated": false,
            "servers": servers,
            "problems": [],
        }));
    }
    let progress = look
        .shared
        .progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut problems = progress.problems.clone();
    let paths = if progress.found.paths.is_empty() {
        Vec::new()
    } else {
        let (found, wrong) = reviewed(look, &progress.found);
        problems.extend(wrong);
        found.paths
    };
    Ok(json!({
        "done": progress.done,
        "cancelled": progress.cancelled,
        "files": progress.files,
        "read": progress.read,
        "parsed": progress.parsed,
        "tests_left_out": progress.tests_left_out,
        "paths": paths,
        "since": progress.since.as_ref().map(|(name, commit)| json!({"name": name, "commit": commit})),
        "asked": progress.asked,
        "truncated": progress.found.truncated,
        "servers": servers,
        "problems": problems,
    }))
}

/// Does not answer until a look is over. For tests.
fn flow_wait(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FlowArgs { flow } = parse(args)?;
    let shared = engine.flow(flow)?.shared.clone();
    let mut progress = shared
        .progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    while !progress.done {
        progress = shared
            .done
            .wait(progress)
            .unwrap_or_else(PoisonError::into_inner);
    }
    Ok(Value::Null)
}

/// Calls a look off and forgets it.
fn flow_cancel(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let FlowArgs { flow } = parse(args)?;
    engine
        .flows
        .remove(&flow)
        .map(|_| Value::Null)
        .ok_or_else(|| no_such_flow(flow))
}

#[derive(Deserialize)]
struct ExportArgs {
    flow: u64,
    /// `markdown` or `sarif`.
    format: String,
}

/// What a look found, written out.
fn flow_export(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ExportArgs { flow, format } = parse(args)?;
    let look = engine.flow(flow)?;
    let progress = look
        .shared
        .progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let (found, _) = reviewed(look, &progress.found);
    let text = match format.as_str() {
        "markdown" => markdown(&found),
        "sarif" => {
            let log = sarif(
                &found,
                Some(&look.root.to_string_lossy()),
                env!("CARGO_PKG_VERSION"),
            );
            let mut text = serde_json::to_string_pretty(&log).unwrap_or_default();
            text.push('\n');
            text
        }
        _ => {
            return Err(CommandError::new(
                "bad_arguments",
                "what is found is written out as \"markdown\" or as \"sarif\"",
            ));
        }
    };
    Ok(json!({"text": text}))
}

#[derive(Deserialize)]
struct MarkArgs {
    workspace: u64,
    /// The name whose calls are to be sources, or sinks.
    name: String,
    /// `source`, `sink`, or `mark`.
    #[serde(rename = "as")]
    what: String,
    /// For a mark, what the places are for, in a word: `auth`.
    #[serde(default)]
    kind: Option<String>,
    /// The one function whose calls are meant, if only one's are: its
    /// file, from the folder, and the line its name is on, from 0.
    #[serde(default)]
    defined: Option<Defined>,
}

/// Adds a rule to a folder's own that makes calls of a name sources,
/// or sinks.
fn flow_mark(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let MarkArgs {
        workspace,
        name,
        what,
        kind,
        defined,
    } = parse(args)?;
    let sink = match what.as_str() {
        "sink" => Some(true),
        "source" => Some(false),
        "mark" => None,
        _ => {
            return Err(CommandError::new(
                "bad_arguments",
                "a name is marked as a \"source\", a \"sink\", or a \"mark\"",
            ));
        }
    };
    let kind = kind.as_deref().map(str::trim).unwrap_or_default();
    let is_a_word = !kind.is_empty()
        && kind
            .chars()
            .all(|character| character.is_alphanumeric() || "_-".contains(character));
    if sink.is_none() && !is_a_word {
        return Err(CommandError::new(
            "bad_arguments",
            "a mark says what its places are for in a word: its \"kind\", such as \"auth\"",
        ));
    }
    if sink.is_none() && defined.is_some() {
        return Err(CommandError::new(
            "bad_arguments",
            "a mark is of a name, not of one definition",
        ));
    }
    let name = name.trim();
    let is_a_name = !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_alphanumeric() || "_$.".contains(character));
    if !is_a_name {
        return Err(CommandError::new(
            "bad_arguments",
            "what is marked is a name: letters, digits, `_`, `$`, and `.`",
        ));
    }
    if let Some(at) = &defined {
        let inside = !at.file.is_empty()
            && std::path::Path::new(&at.file)
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)));
        if !inside {
            return Err(CommandError::new(
                "bad_arguments",
                "a definition's file is a path inside the folder, from it",
            ));
        }
    }
    let path = engine.workspace(workspace)?.root().join(PROJECT);
    let before = fs::read_to_string(&path).unwrap_or_default();
    let mut text = before.clone();
    match sink {
        Some(sink) => Project::mark_defined(&mut text, name, sink, defined.as_ref()),
        None => Project::mark_as(&mut text, name, kind),
    }
    let changed = text != before;
    if changed {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|error| io_error(&error))?;
        }
        fs::write(&path, text).map_err(|error| io_error(&error))?;
    }
    Ok(json!({"path": path, "changed": changed, "defined": defined.is_some()}))
}

#[derive(Deserialize)]
struct ReviewArgs {
    workspace: u64,
    /// The path, by the fingerprint a look gave it.
    fingerprint: String,
    /// `fine` or `fix`; null takes back what was said.
    verdict: Option<String>,
    /// Why, in a person's words.
    #[serde(default)]
    note: String,
    /// What the path is called, for a person reading the file.
    #[serde(default)]
    title: String,
}

/// The most a note may be, in bytes: a note is a sentence or two.
const MOST_NOTE: usize = 4000;

/// Says of a path that it was looked at and is fine, or that it needs
/// fixing; or takes back what was said. Kept in the folder's
/// `.drift/flow-reviews.toml`, which a file that cannot be read is not
/// written over.
fn flow_review(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let ReviewArgs {
        workspace,
        fingerprint,
        verdict,
        note,
        title,
    } = parse(args)?;
    let verdict = match verdict.as_deref() {
        None => None,
        Some("fine") => Some(Verdict::Fine),
        Some("fix") => Some(Verdict::Fix),
        Some(_) => {
            return Err(CommandError::new(
                "bad_arguments",
                "a path is said to be \"fine\", or to need a \"fix\"; null takes that back",
            ));
        }
    };
    let is_a_fingerprint = !fingerprint.is_empty()
        && fingerprint.len() <= 64
        && fingerprint.chars().all(|c| c.is_ascii_hexdigit());
    if !is_a_fingerprint {
        return Err(CommandError::new(
            "bad_arguments",
            "a path is named by the fingerprint a look gave it: hex digits",
        ));
    }
    if note.len() > MOST_NOTE || title.len() > MOST_NOTE {
        return Err(CommandError::new(
            "bad_arguments",
            format!("a note is at most {MOST_NOTE} bytes"),
        ));
    }
    let root = engine.workspace(workspace)?.root().to_path_buf();
    let mut reviews = reviews_of(&root).map_err(|why| CommandError::new("bad_reviews", why))?;
    let review = verdict.map(|verdict| Review {
        verdict,
        note: note.trim().to_string(),
    });
    let changed = reviews.set(&fingerprint, title.trim(), review);
    let path = root.join(REVIEWS);
    if changed {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|error| io_error(&error))?;
        }
        fs::write(&path, reviews.text()).map_err(|error| io_error(&error))?;
    }
    Ok(json!({"path": path, "changed": changed}))
}

#[derive(Deserialize)]
struct WorkspaceArgs {
    workspace: u64,
}

/// What is looked for in a folder: for each language that has a
/// catalog, its sources and sinks, with the folder's own rules over
/// the pack's.
fn flow_catalog(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let WorkspaceArgs { workspace } = parse(args)?;
    let root = engine.workspace(workspace)?.root().to_path_buf();
    let (catalogs, problems) = catalogs_for(&root, engine.languages.borrow().packs());
    // What the folder switches off, of what the packs and it say.
    let disabled: Vec<Value> = fs::read_to_string(root.join(PROJECT))
        .ok()
        .and_then(|text| Project::parse(&text).ok())
        .map(|project| {
            let (whole, _) = Catalogs::load(engine.languages.borrow().packs());
            whole
                .disabled(&project)
                .into_iter()
                .map(|(pack, sink, rule)| {
                    json!({
                        "name": rule.name,
                        "language": pack,
                        "kind": rule.kind,
                        "framework": rule.framework,
                        "as": if sink { "sink" } else { "source" },
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let rules = |rules: &[Rule]| -> Vec<Value> {
        rules
            .iter()
            .map(|rule| json!({"name": rule.name, "kind": rule.kind, "framework": rule.framework}))
            .collect()
    };
    let languages: Vec<Value> = catalogs
        .packs()
        .into_iter()
        .filter_map(|pack| {
            let catalog = catalogs.get(pack)?;
            Some(json!({
                "pack": pack,
                "family": catalogs.family(pack),
                "sources": rules(&catalog.sources),
                "sinks": rules(&catalog.sinks),
                "marks": rules(&catalog.marks),
            }))
        })
        .collect();
    // What the folder requires of its paths.
    let requirements: Vec<Value> = fs::read_to_string(root.join(PROJECT))
        .ok()
        .and_then(|text| Project::parse(&text).ok())
        .map(|project| {
            project
                .requirements()
                .iter()
                .map(|requirement| {
                    json!({
                        "name": requirement.name,
                        "from": requirement.from,
                        "to": requirement.to,
                        "through": requirement.through,
                        "message": requirement.message,
                        "by": requirement.by,
                        "calls": requirement.calls,
                        "only_in": requirement.only_in,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(json!({
        "languages": languages,
        "disabled": disabled,
        "requirements": requirements,
        "problems": problems,
    }))
}

pub(crate) const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "flow.cancel",
        title: "Stop Looking for Flows",
        run: flow_cancel,
    },
    CommandSpec {
        name: "flow.catalog",
        title: "What Flow Looks For",
        run: flow_catalog,
    },
    CommandSpec {
        name: "flow.export",
        title: "Write Out Flows",
        run: flow_export,
    },
    CommandSpec {
        name: "flow.mark",
        title: "Mark a Name as a Source or a Sink",
        run: flow_mark,
    },
    CommandSpec {
        name: "flow.poll",
        title: "Flows Found So Far",
        run: flow_poll,
    },
    CommandSpec {
        name: "flow.review",
        title: "Say What a Flow Is",
        run: flow_review,
    },
    CommandSpec {
        name: "flow.start",
        title: "Look for Flows in a Folder",
        run: flow_start,
    },
    CommandSpec {
        name: "flow.wait",
        title: "Wait for Flows",
        run: flow_wait,
    },
];

#[cfg(test)]
mod tests {
    use super::Shared;

    #[test]
    fn work_that_panics_is_a_problem_of_its_own_and_over() {
        let shared = Shared::new();
        shared.run("census", || panic!("a file it could not read"));
        let progress = shared.progress.lock().unwrap();
        assert!(progress.done);
        assert_eq!(
            progress.problems,
            ["the census stopped part way: a file it could not read"]
        );
    }

    #[test]
    fn work_that_ends_is_left_to_say_so_itself() {
        let shared = Shared::new();
        shared.run("check", || {});
        assert!(!shared.progress.lock().unwrap().done);
    }
}
