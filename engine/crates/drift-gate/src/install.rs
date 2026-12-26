//! `drift gate install` and `uninstall`: the gate's three git hooks,
//! written where git looks for hooks, beside any already there.
//!
//! Each hook is a small `sh` script marked `# drift gate` that runs
//! `drift-check gate hook <name>` by the program's whole path. A hook
//! that was there before is kept as `<name>.drift-chained` and run
//! first, with what git handed the hook; uninstalling puts it back. The
//! scripts depend on git, `sh`, and drift, and on nothing an agent or
//! its maker provides.

use std::fs;
use std::path::{Path, PathBuf};

use crate::git::Repo;
use crate::ledger;
use crate::{EXIT_BAD, EXIT_CLEAN};

/// The hooks the gate sets, in the order git comes to them.
pub const HOOKS: [&str; 3] = ["pre-commit", "reference-transaction", "pre-push"];

/// The line that marks a hook as the gate's.
pub const MARK: &str = "# drift gate";

/// What a hook that was there before is kept as, after its name.
pub const CHAINED: &str = ".drift-chained";

/// What a hook does when the program it names is gone, and none is on
/// the search path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// Refuse, saying how to mend it: a gate that is gone must not open
    /// without a word.
    Block,
    /// Let through, saying so.
    Allow,
}

impl Missing {
    /// The word for it, in a script and on the command line.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Allow => "allow",
        }
    }

    fn named(word: &str) -> Option<Self> {
        match word {
            "block" => Some(Self::Block),
            "allow" => Some(Self::Allow),
            _ => None,
        }
    }
}

/// `text` as one word of `sh`, in single quotes.
pub(crate) fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// What comes before a hook does anything: which it is, the program,
/// and the hook that was there before.
fn head(hook: &str, program: &str, missing: Missing) -> String {
    format!(
        "#!/bin/sh\n\
         {MARK}\n\
         # The {hook} hook of drift's gate (docs/gate.md): it holds what is committed\n\
         # to the assertions in .drift/flow.toml. Written by `drift gate install`;\n\
         # `drift gate uninstall` takes it out and puts back a hook that was here before,\n\
         # which is kept beside this one as {hook}{CHAINED} and run first.\n\
         hook={hook}\n\
         drift={}\n\
         missing={}\n\
         chained=\"$(dirname \"$0\")/$hook{CHAINED}\"\n",
        quoted(program),
        missing.word()
    )
}

/// Finds the program, or says it is gone and blocks (or lets through,
/// if the gate was installed to).
const FIND: &str = "\
if [ ! -x \"$drift\" ]; then
    if command -v drift-check >/dev/null 2>&1; then
        drift=\"$(command -v drift-check)\"
    else
        echo \"drift gate ($hook): drift-check is not at $drift, and not on the search path, so nothing here can be checked.\" >&2
        if [ \"$missing\" = allow ]; then
            echo \"drift gate ($hook): let through unchecked (the gate was installed with --if-missing allow).\" >&2
            exit 0
        fi
        echo \"drift gate ($hook): refused. To mend it, install drift and run its 'gate install' in this repository again.\" >&2
        echo \"drift gate ($hook): to take the gate out by hand, remove the hooks marked '# drift gate' from $(dirname \"$0\"); a hook that was there before is beside each as NAME.drift-chained.\" >&2
        exit 1
    fi
fi
";

/// The script for `hook`, running the program at `program`.
#[must_use]
pub fn script(hook: &str, program: &str, missing: Missing) -> String {
    let mut text = head(hook, program, missing);
    match hook {
        // The hold. git runs this for every change of every ref, three
        // times over; only a branch about to move is drift's business,
        // and nothing else starts the program.
        "reference-transaction" => {
            text.push_str(
                "\
feed() {
    if [ -n \"$input\" ]; then printf '%s\\n' \"$input\"; fi
}
if [ -x \"$chained\" ]; then
    input=$(cat)
    feed | \"$chained\" \"$@\" || exit $?
    [ \"$1\" = prepared ] || exit 0
else
    [ \"$1\" = prepared ] || exit 0
    input=$(cat)
fi
moves=
while read -r old new name; do
    case \"$name\" in
    refs/heads/*)
        case \"$new\" in
        *[!0]*) [ \"$old\" = \"$new\" ] || moves=1 ;;
        esac
        ;;
    esac
done <<DRIFT_GATE_REFS
$input
DRIFT_GATE_REFS
[ -n \"$moves\" ] || exit 0
",
            );
            text.push_str(FIND);
            text.push_str("feed | \"$drift\" gate hook \"$hook\" \"$@\"\n");
        }
        "pre-push" => {
            text.push_str(
                "\
input=$(cat)
feed() {
    if [ -n \"$input\" ]; then printf '%s\\n' \"$input\"; fi
}
if [ -x \"$chained\" ]; then
    feed | \"$chained\" \"$@\" || exit $?
fi
[ -n \"$input\" ] || exit 0
",
            );
            text.push_str(FIND);
            text.push_str("feed | \"$drift\" gate hook \"$hook\" \"$@\"\n");
        }
        _ => {
            text.push_str(
                "\
if [ -x \"$chained\" ]; then
    \"$chained\" \"$@\" || exit $?
fi
",
            );
            text.push_str(FIND);
            text.push_str("exec \"$drift\" gate hook \"$hook\" \"$@\"\n");
        }
    }
    text
}

/// The value of the line `name=...` of a hook's script, out of its
/// quotes.
fn set_in(script: &str, name: &str) -> Option<String> {
    let value = script
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))?;
    Some(
        match value
            .strip_prefix('\'')
            .and_then(|rest| rest.strip_suffix('\''))
        {
            Some(inside) => inside.replace("'\\''", "'"),
            None => value.to_string(),
        },
    )
}

/// The program a hook's script names.
#[must_use]
pub fn program_in(script: &str) -> Option<String> {
    set_in(script, "drift")
}

/// What a hook's script does when its program is gone.
#[must_use]
pub fn missing_in(script: &str) -> Option<Missing> {
    Missing::named(&set_in(script, "missing")?)
}

/// Whether `script` is one of the gate's, of this version or another.
#[must_use]
pub fn is_ours(script: &str) -> bool {
    script.lines().any(|line| line == MARK)
}

/// The folder git runs this checkout's hooks from: `core.hooksPath` if
/// it is set, else `hooks` under git's own folder, which every worktree
/// of the repository shares.
///
/// # Errors
///
/// When git cannot say.
pub fn hooks_dir(repo: &Repo) -> Result<PathBuf, String> {
    Ok(repo
        .root()
        .join(repo.git(&["rev-parse", "--git-path", "hooks"])?))
}

/// Whether `one` and `other` are the same folder, however written.
pub(crate) fn same_folder(one: &Path, other: &Path) -> bool {
    let whole =
        |path: &Path| drift_buffer::file::real_path(path).unwrap_or_else(|_| path.to_path_buf());
    whole(one) == whole(other)
}

/// When and where the gate was installed: `drift/gate.json` under git's
/// own folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Installed {
    /// When, RFC 3339.
    pub at: String,
    /// The drift that installed it.
    #[serde(default)]
    pub drift: String,
    /// The commit checked out then, if there was one.
    #[serde(default)]
    pub commit: Option<String>,
    /// The folder the hooks were written to.
    #[serde(default)]
    pub hooks: String,
    /// What every branch, here and of a remote, was at then: commits
    /// that were there before the gate, which it is not asked about.
    #[serde(default)]
    pub heads: Vec<String>,
    /// The language packs the hooks read, where `gate install --packs`
    /// said: None, the ones beside the program they run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub packs: Option<String>,
    /// Their built grammars, where `--grammars` said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grammars: Option<String>,
}

impl Installed {
    /// The packs and grammars recorded for the hooks, as what a check
    /// is asked for.
    #[must_use]
    pub fn resources(&self) -> crate::resources::Asked {
        crate::resources::Asked {
            packs: self.packs.as_ref().map(PathBuf::from),
            grammars: self.grammars.as_ref().map(PathBuf::from),
        }
    }
}

/// Makes this process the gate's ([`crate::resources::as_gate`]), with
/// the packs the install under `git_dir` recorded: what was ignored of
/// the environment, to be said.
pub fn as_gate(git_dir: &Path) -> Vec<(&'static str, String)> {
    crate::resources::as_gate(
        installed(git_dir)
            .map(|installed| installed.resources())
            .unwrap_or_default(),
    )
}

/// Where the record of the install is, under git's own folder.
#[must_use]
pub fn record(git_dir: &Path) -> PathBuf {
    git_dir.join("drift/gate.json")
}

/// Where a drift before 0.1.57 wrote the record, as TOML. Read where it
/// is the only one, and taken away when the gate is installed again or
/// uninstalled.
fn record_before(git_dir: &Path) -> PathBuf {
    git_dir.join("drift/gate.toml")
}

/// The record of the install, if the gate is installed.
#[must_use]
pub fn installed(git_dir: &Path) -> Option<Installed> {
    if let Ok(text) = fs::read_to_string(record(git_dir)) {
        return serde_json::from_str(&text).ok();
    }
    let table: toml::Table =
        toml::from_str(&fs::read_to_string(record_before(git_dir)).ok()?).ok()?;
    let word = |key: &str| table.get(key).and_then(toml::Value::as_str);
    Some(Installed {
        at: word("at")?.to_string(),
        drift: word("drift").unwrap_or_default().to_string(),
        commit: word("commit")
            .filter(|commit| !commit.is_empty())
            .map(str::to_string),
        hooks: word("hooks").unwrap_or_default().to_string(),
        heads: table
            .get("heads")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|head| head.as_str().map(str::to_string))
            .collect(),
        packs: None,
        grammars: None,
    })
}

fn write_record(
    repo: &Repo,
    git_dir: &Path,
    hooks: &Path,
    resources: &crate::resources::Asked,
) -> Result<(), String> {
    let commit = repo.commit_of("HEAD").ok();
    let mut heads: Vec<String> = repo
        .git(&[
            "for-each-ref",
            "--format=%(objectname)",
            "refs/heads",
            "refs/remotes",
        ])
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .chain(commit.clone())
        .collect();
    heads.sort();
    heads.dedup();
    // What `drift gate status` reads to say which commits made since
    // were never checked, and `drift gate uninstall` removes.
    let installed = Installed {
        at: ledger::now(),
        drift: drift_kernel::version().to_string(),
        commit,
        hooks: hooks.to_string_lossy().into_owned(),
        heads,
        packs: resources.packs.as_ref().map(|path| said_whole(path)),
        grammars: resources.grammars.as_ref().map(|path| said_whole(path)),
    };
    keep_record(git_dir, &installed)
}

fn said_whole(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Writes `installed` as the record of the install.
fn keep_record(git_dir: &Path, installed: &Installed) -> Result<(), String> {
    let mut text = serde_json::to_string_pretty(installed).map_err(|why| why.to_string())?;
    text.push('\n');
    let path = record(git_dir);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|why| format!("{}: {why}", folder.display()))?;
    }
    fs::write(&path, text).map_err(|why| format!("{}: {why}", path.display()))
}

/// Writes `text` at `path` as a program: beside it first and moved
/// over, so that git never runs half of one.
fn write_program(path: &Path, text: &str) -> Result<(), String> {
    let beside = path.with_extension(format!("drift-new-{}", std::process::id()));
    let written = fs::write(&beside, text).and_then(|()| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&beside, fs::Permissions::from_mode(0o755))?;
        }
        fs::rename(&beside, path)
    });
    written.map_err(|why| {
        let _ = fs::remove_file(&beside);
        format!("{}: {why}", path.display())
    })
}

/// What `drift gate install --help` says.
pub const USAGE: &str = "\
drift gate install: hold every commit of a repository to its assertions.

Usage: drift gate install [PATH] [--if-missing block|allow] [--program FILE]
                          [--packs DIR] [--grammars DIR]
       drift gate uninstall [PATH]

Writes three git hooks (pre-commit, reference-transaction, pre-push)
where git looks for hooks: under core.hooksPath if that is set, else in
the repository's own hooks folder, which its worktrees share. A hook
already there is kept as NAME.drift-chained and still runs, first.
Installing again changes nothing; uninstall puts back what was there.

  --if-missing WHAT   what a hook does when drift-check is gone: block
                      (the default; it says how to mend it) or allow
  --program FILE      the drift-check the hooks run, by its whole path
                      (by default the one that is installing them)
  --packs DIR         the language packs the hooks read, written down in
  --grammars DIR      the repository's .git with their built grammars;
                      by default the ones beside the program. The hooks
                      read no DRIFT_PACKS, DRIFT_GRAMMARS, DRIFT_RESOURCES
                      or DRIFT_OWNERS from the environment of whoever
                      commits: this is how they are given other packs,
                      and `drift gate status` says where they are.
                      Uninstalling forgets them.
";

/// What was asked of install or uninstall.
struct Asked {
    path: Option<PathBuf>,
    missing: Missing,
    program: Option<String>,
    resources: crate::resources::Asked,
    help: bool,
}

fn parse(args: &[String]) -> Result<Asked, String> {
    let mut asked = Asked {
        path: None,
        missing: Missing::Block,
        program: None,
        resources: crate::resources::Asked::default(),
        help: false,
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| {
            args.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match arg.as_str() {
            "-h" | "--help" => asked.help = true,
            "--if-missing" => {
                let word = value("--if-missing")?;
                asked.missing = Missing::named(&word)
                    .ok_or_else(|| format!("--if-missing is block or allow, not {word:?}"))?;
            }
            "--program" => asked.program = Some(value("--program")?),
            "--packs" => asked.resources.packs = Some(value("--packs")?.into()),
            "--grammars" => asked.resources.grammars = Some(value("--grammars")?.into()),
            other if other.starts_with('-') => {
                return Err(format!("{other} is not an option here"));
            }
            path => {
                if asked.path.is_some() {
                    return Err("one folder at a time".into());
                }
                asked.path = Some(path.into());
            }
        }
    }
    Ok(asked)
}

/// The checkout `path` (or the current folder) is in.
///
/// # Errors
///
/// When it is in none: the gate holds a working copy.
pub fn repo_at(path: Option<&Path>) -> Result<Repo, String> {
    let here = std::env::current_dir()
        .map_err(|why| format!("the current folder cannot be read: {why}"))?;
    let folder = path.map_or(here.clone(), |path| here.join(path));
    Repo::discover(&folder).ok_or_else(|| {
        format!(
            "{} is not in a checkout of a git repository (or git is not installed): the gate holds a working copy, and a bare repository is held by CI (docs/gate.md)",
            folder.display()
        )
    })
}

/// The packs and grammars named at install, each by its whole path.
/// What is not there is not written down: the hooks would refuse every
/// commit.
fn named(asked: &crate::resources::Asked) -> Result<crate::resources::Asked, String> {
    let whole = |path: &Option<PathBuf>, what: &str| -> Result<Option<PathBuf>, String> {
        path.as_ref()
            .map(|path| {
                drift_buffer::file::real_path(path)
                    .ok()
                    .filter(|whole| whole.is_dir())
                    .ok_or_else(|| format!("{what} {} is not a folder", path.display()))
            })
            .transpose()
    };
    Ok(crate::resources::Asked {
        packs: whole(&asked.packs, "--packs")?,
        grammars: whole(&asked.grammars, "--grammars")?,
    })
}

fn install_in(asked: &Asked) -> Result<String, String> {
    let repo = repo_at(asked.path.as_deref())?;
    let resources = named(&asked.resources)?;
    let given = resources.packs.is_some() || resources.grammars.is_some();
    let program = match &asked.program {
        Some(program) => program.clone(),
        None => std::env::current_exe()
            .map_err(|why| format!("drift-check cannot tell where it is itself: {why}"))?
            .to_string_lossy()
            .into_owned(),
    };
    let dir = hooks_dir(&repo)?;
    fs::create_dir_all(&dir).map_err(|why| format!("{}: {why}", dir.display()))?;
    let mut said = String::new();
    // Each is looked at before any is written: all three or none.
    for hook in HOOKS {
        let path = dir.join(hook);
        let chained = dir.join(format!("{hook}{CHAINED}"));
        let theirs = fs::read_to_string(&path).is_ok_and(|text| !is_ours(&text))
            || (path.exists() && fs::read_to_string(&path).is_err());
        if theirs && chained.exists() {
            return Err(format!(
                "{} is not drift's, and {} is already there from an install before: move one of them away",
                path.display(),
                chained.display()
            ));
        }
    }
    for hook in HOOKS {
        let path = dir.join(hook);
        let chained = dir.join(format!("{hook}{CHAINED}"));
        let wanted = script(hook, &program, asked.missing);
        match fs::read_to_string(&path) {
            Ok(text) if text == wanted => {
                said.push_str(&format!("  {hook}: already in place\n"));
                continue;
            }
            Ok(text) if is_ours(&text) => {
                said.push_str(&format!("  {hook}: written again\n"));
            }
            _ if path.exists() => {
                fs::rename(&path, &chained).map_err(|why| format!("{}: {why}", path.display()))?;
                said.push_str(&format!(
                    "  {hook}: set; the hook that was there is kept as {hook}{CHAINED} and runs first\n"
                ));
            }
            _ => said.push_str(&format!("  {hook}: set\n")),
        }
        write_program(&path, &wanted)?;
    }
    let git_dir = repo.common_dir()?;
    match installed(&git_dir) {
        None => write_record(&repo, &git_dir, &dir, &resources)?,
        // Installed again with packs named: they are written down, and
        // when the gate came is as it was.
        Some(mut before) if given => {
            if let Some(packs) = &resources.packs {
                before.packs = Some(said_whole(packs));
            }
            if let Some(grammars) = &resources.grammars {
                before.grammars = Some(said_whole(grammars));
            }
            keep_record(&git_dir, &before)?;
            let _ = fs::remove_file(record_before(&git_dir));
        }
        // A record an earlier drift wrote as TOML is written as it now
        // is, saying what it said, and the old file taken away.
        Some(mut before) if !record(&git_dir).exists() => {
            if !same_folder(Path::new(&before.hooks), &dir) {
                before.hooks = dir.to_string_lossy().into_owned();
            }
            keep_record(&git_dir, &before)?;
            let _ = fs::remove_file(record_before(&git_dir));
        }
        // Written where git runs hooks now (a `core.hooksPath` set
        // since, or a copy of the repository): the record says so, or
        // status would go on saying the gate is not in place. When it
        // was installed, and what was there before it, stand.
        Some(mut before) if !same_folder(Path::new(&before.hooks), &dir) => {
            before.hooks = dir.to_string_lossy().into_owned();
            keep_record(&git_dir, &before)?;
        }
        Some(_) => {}
    }
    let recorded = installed(&git_dir).unwrap_or_default();
    let mut reads = String::new();
    for (what, path) in [
        ("the language packs", &recorded.packs),
        ("the built grammars", &recorded.grammars),
    ] {
        if let Some(path) = path {
            reads.push_str(&format!(
                "  they read {what} at {path}, as said here, and not the ones beside that program\n"
            ));
        }
    }
    Ok(format!(
        "drift gate: installed in {}\n{said}  they run {program}\n{reads}\
         A commit that newly breaks an assertion of .drift/flow.toml is now refused, whatever makes it.\n",
        dir.display()
    ))
}

fn uninstall_in(asked: &Asked) -> Result<String, String> {
    let repo = repo_at(asked.path.as_deref())?;
    let dir = hooks_dir(&repo)?;
    let git_dir = repo.common_dir()?;
    // Where git looks now, and where the gate was put if git has been
    // pointed elsewhere since.
    let mut dirs = vec![dir.clone()];
    if let Some(installed) = installed(&git_dir) {
        let was = PathBuf::from(installed.hooks);
        if was.is_dir()
            && drift_buffer::file::real_path(&was).ok() != drift_buffer::file::real_path(&dir).ok()
        {
            dirs.push(was);
        }
    }
    let mut said = String::new();
    for (dir, hook) in dirs
        .iter()
        .flat_map(|dir| HOOKS.iter().map(move |hook| (dir, hook)))
    {
        let path = dir.join(hook);
        let chained = dir.join(format!("{hook}{CHAINED}"));
        match fs::read_to_string(&path) {
            Ok(text) if is_ours(&text) => {
                fs::remove_file(&path).map_err(|why| format!("{}: {why}", path.display()))?;
                if chained.exists() {
                    fs::rename(&chained, &path)
                        .map_err(|why| format!("{}: {why}", chained.display()))?;
                    said.push_str(&format!(
                        "  {hook}: taken out; the hook that was there is back\n"
                    ));
                } else {
                    said.push_str(&format!("  {hook}: taken out\n"));
                }
            }
            _ if path.exists() => {
                said.push_str(&format!("  {hook}: not drift's; left as it is\n"));
            }
            _ if chained.exists() => {
                fs::rename(&chained, &path)
                    .map_err(|why| format!("{}: {why}", chained.display()))?;
                said.push_str(&format!("  {hook}: the hook that was there is back\n"));
            }
            _ => said.push_str(&format!("  {hook}: not there\n")),
        }
    }
    // The ledger stays: what was checked was checked.
    let _ = fs::remove_file(record(&git_dir));
    let _ = fs::remove_file(record_before(&git_dir));
    Ok(format!(
        "drift gate: taken out of {}\n{said}",
        dir.display()
    ))
}

/// Installs the gate in the checkout `folder` is in, as `drift gate
/// install` does, with hooks that run `program` (a `drift-check`, by
/// its whole path): for a window, which is not itself the program the
/// hooks are to run. What it did, as the command prints it.
///
/// # Errors
///
/// When `folder` is in no checkout, or a hook cannot be written: then
/// none is.
pub fn install_at(folder: &Path, program: &Path, missing: Missing) -> Result<String, String> {
    install_in(&Asked {
        path: Some(folder.to_path_buf()),
        missing,
        program: Some(program.to_string_lossy().into_owned()),
        resources: crate::resources::Asked::default(),
        help: false,
    })
}

/// Takes the gate out of the checkout `folder` is in, as `drift gate
/// uninstall` does, putting back the hooks that were there. What it
/// did, as the command prints it.
///
/// # Errors
///
/// When `folder` is in no checkout, or a hook cannot be taken out.
pub fn uninstall_at(folder: &Path) -> Result<String, String> {
    uninstall_in(&Asked {
        path: Some(folder.to_path_buf()),
        missing: Missing::Block,
        program: None,
        resources: crate::resources::Asked::default(),
        help: false,
    })
}

fn run(args: &[String], what: fn(&Asked) -> Result<String, String>) -> i32 {
    let asked = match parse(args) {
        Ok(asked) => asked,
        Err(why) => {
            eprintln!("drift gate: {why}\n\n{USAGE}");
            return EXIT_BAD;
        }
    };
    if asked.help {
        print!("{USAGE}");
        return EXIT_CLEAN;
    }
    match what(&asked) {
        Ok(said) => {
            print!("{said}");
            EXIT_CLEAN
        }
        Err(why) => {
            eprintln!("drift gate: {why}");
            EXIT_BAD
        }
    }
}

/// `drift gate install` with `args`.
#[must_use]
pub fn install(args: &[String]) -> i32 {
    run(args, install_in)
}

/// `drift gate uninstall` with `args`.
#[must_use]
pub fn uninstall(args: &[String]) -> i32 {
    run(args, uninstall_in)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_says_what_it_runs_and_can_be_read_back() {
        for hook in HOOKS {
            let text = script(hook, "/opt/it's here/drift-check", Missing::Allow);
            assert!(text.starts_with("#!/bin/sh\n# drift gate\n"), "{text}");
            assert!(is_ours(&text));
            assert_eq!(
                program_in(&text).as_deref(),
                Some("/opt/it's here/drift-check")
            );
            assert_eq!(missing_in(&text), Some(Missing::Allow));
            assert!(text.is_ascii());
        }
        assert!(!is_ours("#!/bin/sh\necho '# drift gate'\n"));
    }
}
