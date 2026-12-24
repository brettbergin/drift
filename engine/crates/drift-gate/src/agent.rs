//! The common read boundary for local agent integrations. Callers choose
//! one file and the expected revision. Neither a command nor arbitrary
//! engine arguments, a folder or a rules file can be supplied.
use std::collections::BTreeSet;
use std::fs;
use std::io::Write as _;
use std::path::Path;

use drift_flow::{Project, Requirement, policy};
use serde_json::{Value, json};

use crate::git::Repo;
use crate::{drive, resources, seal, sha256};

type Answer<T> = Result<T, &'static str>;
const UNAVAILABLE: &str = "snapshot_unavailable";
const LIMIT: &str = "limit_exceeded";

fn canonical(name: &str) -> bool {
    #[cfg(windows)]
    if !drift_buffer::win_file::safe_relative(name) {
        return false;
    }
    policy::valid_path(name)
        && !name.chars().any(char::is_control)
        && !name
            .split('/')
            .any(|part| part.eq_ignore_ascii_case(".git"))
}

// Read raw objects. A checkout could run a configured smudge filter,
// resolve a link, or read a different version than the one requested.
pub(crate) fn materialize(
    repo: &Repo,
    revision: &str,
    root: &Path,
    stop: &impl Fn() -> bool,
) -> Answer<BTreeSet<String>> {
    materialize_for(repo, revision, root, stop, None)
}

fn materialize_for(
    repo: &Repo,
    revision: &str,
    root: &Path,
    stop: &impl Fn() -> bool,
    requested: Option<&str>,
) -> Answer<BTreeSet<String>> {
    if stop() {
        return Err("cancelled");
    }
    let git = repo.local_reader();
    let listing = git
        .run(repo.root(), &["ls-tree", "-rlz", revision])
        .map_err(|_| UNAVAILABLE)?;
    let listing = std::str::from_utf8(&listing).map_err(|_| UNAVAILABLE)?;
    let mut files = BTreeSet::new();
    let mut blobs = Vec::new();
    let mut input = String::new();
    let mut budget = 128 * 1024 * 1024_usize;
    for (index, entry) in listing.split_terminator('\0').enumerate() {
        let (meta, file) = entry.split_once('\t').ok_or(UNAVAILABLE)?;
        let mut fields = meta.split_ascii_whitespace();
        if index >= 50_000 {
            return Err(LIMIT);
        }
        if !canonical(file) {
            return Err(UNAVAILABLE);
        }
        match (fields.next(), fields.next()) {
            (Some("100644" | "100755"), Some("blob")) => (),
            // Never materialize links, their targets or submodule trees.
            // Omitting policy could change the verdict, so refuse it.
            (Some("120000"), Some("blob")) | (Some("160000"), Some("commit"))
                if Some(file) != requested
                    && !file.split('/').any(|p| p.eq_ignore_ascii_case(".drift")) =>
            {
                continue;
            }
            _ => return Err(UNAVAILABLE),
        }
        let id = fields.next().ok_or(UNAVAILABLE)?;
        let size: usize = fields
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or(UNAVAILABLE)?;
        budget = budget.checked_sub(size).ok_or(LIMIT)?;
        files.insert(file.to_owned());
        blobs.push((file, id, size, meta.starts_with("100755 ")));
        input.push_str(id);
        input.push('\n');
    }
    if stop() {
        return Err("cancelled");
    }
    let output = git
        .feed(repo.root(), &["cat-file", "--batch"], input.as_bytes())
        .map_err(|_| UNAVAILABLE)?;
    let mut rest = output.as_slice();
    for (file, id, size, executable) in blobs {
        if stop() {
            return Err("cancelled");
        }
        rest = rest
            .strip_prefix(format!("{id} blob {size}\n").as_bytes())
            .ok_or(UNAVAILABLE)?;
        let (bytes, next) = rest.split_at_checked(size).ok_or(UNAVAILABLE)?;
        rest = next.strip_prefix(b"\n").ok_or(UNAVAILABLE)?;
        let path = root.join(file);
        fs::create_dir_all(path.parent().ok_or(UNAVAILABLE)?).map_err(|_| UNAVAILABLE)?;
        fs::File::create_new(path)
            .and_then(|mut out| {
                #[cfg(unix)]
                use std::os::unix::fs::PermissionsExt as _;
                out.write_all(bytes)?;
                #[cfg(windows)]
                let _ = executable;
                #[cfg(unix)]
                if executable {
                    out.set_permissions(fs::Permissions::from_mode(0o700))?;
                }
                Ok(())
            })
            .map_err(|_| UNAVAILABLE)?;
    }
    Ok(files)
}

pub(crate) fn rule_info(rule: &Requirement, files: &BTreeSet<String>) -> Value {
    let mut places = rule.only_in.clone();
    if let Some((defined, name)) = &rule.secure {
        places.push(format!("{}::{name}", defined.file));
    }
    let examples: Vec<_> = places
        .iter()
        .filter_map(|place| {
            let file = place.split("::").next()?;
            if !canonical(file) || file.contains(['*', '?', '[']) {
                return None;
            }
            Some(json!({"path": file, "available": files.contains(file)}))
        })
        .collect();
    let mut info = rule_fields(rule);
    info["examples"] = json!(examples);
    info
}

fn rule_fields(rule: &Requirement) -> Value {
    json!({
        "name":rule.name, "scope":rule.scope, "capability":rule.capability,
        "from":rule.from,"to":rule.to,"through":rule.through,"by":rule.by,
        "calls":rule.calls,"only_in":rule.only_in,"no_unrecorded":rule.no_unrecorded,
        "secure":rule.secure.as_ref().map(|(d,s)|json!({"path":d.file,"line":d.line,"symbol":s}))
    })
}

/// Root policy for an explicit Ask request. Read only the named regular
/// blob, even in a checkout too large for a source census. No custom
/// messages, owner identities, exceptions, or source lines are included.
///
/// # Errors
/// Refuse unsafe, invalid, oversized or stale policy inputs.
pub fn committed_rules(repo: &Repo, revision: &str) -> Answer<Vec<Value>> {
    if repo.commit_of("HEAD").as_deref() != Ok(revision) {
        return Err(UNAVAILABLE);
    }
    let git = repo.local_reader();
    let list = |path: &str| {
        git.run(repo.root(), &["ls-tree", "-z", revision, "--", path])
            .map_err(|_| UNAVAILABLE)
    };
    let dir = list(".drift")?;
    if dir.is_empty() {
        return Ok(Vec::new());
    }
    if !dir.starts_with(b"040000 tree ") {
        return Err(UNAVAILABLE);
    }
    let path = ".drift/flow.toml";
    if list(path)?.is_empty() {
        return Ok(Vec::new());
    }
    let bytes = repo
        .committed_file(revision, path, 256 * 1024)
        .ok_or(UNAVAILABLE)?;
    let project = Project::parse(std::str::from_utf8(&bytes).map_err(|_| UNAVAILABLE)?)
        .map_err(|_| UNAVAILABLE)?;
    let mut rules = Vec::new();
    let mut remaining = 32_usize * 1024;
    for rule in project.requirements() {
        let value = rule_fields(rule);
        remaining = remaining
            .checked_sub(value.to_string().len())
            .ok_or(LIMIT)?;
        rules.push(value);
    }
    Ok(rules)
}

// Expose only fixed, described read operations. Do not forward the
// engine's full results, which include source lines and custom messages.
fn sources() -> Answer<Vec<Value>> {
    let mut engine = drift_kernel::Engine::new();
    ["flow.config", "arch.poll"]
        .into_iter()
        .map(|name| {
            let description = engine
                .run("commands.describe", json!({"command":name}))
                .map_err(|_| UNAVAILABLE)?;
            let command = &description["commands"][0];
            if command["access"] != "read" {
                return Err(UNAVAILABLE);
            }
            Ok(json!({"name":name,"title":command["title"],"access":"read"}))
        })
        .collect()
}

fn inspect_tree(
    root: &Path,
    files: &BTreeSet<String>,
    revision: &str,
    path: &str,
) -> Answer<Value> {
    if !files.contains(path) {
        return Err("invalid_path");
    }
    let input = seal::Files::in_folder(root).map_err(|_| UNAVAILABLE)?;
    let text = std::str::from_utf8(input.flow.as_deref().unwrap_or_default())
        .map_err(|_| "invalid_policy")?;
    let project = Project::parse(text).map_err(|_| "invalid_policy")?;
    let (packs, _) = resources::of(&resources::Asked::default());
    let digest = resources::packs_digest(&packs.packs).ok_or(UNAVAILABLE)?;
    let mut identity = vec![digest];
    for bytes in [
        input.flow,
        input.accepted,
        input.owners,
        input.seal,
        input.lock,
    ] {
        identity.push(seal::hash(bytes.as_deref()));
    }
    let rules = project.requirements();
    let effective: Vec<_> = rules
        .iter()
        .filter(|rule| policy::applies(rule, rules, path))
        .map(|rule| rule_info(rule, files))
        .collect();
    let sources = sources()?;
    let found =
        drive::check_tree(&packs, root, false, false, true).map_err(|_| "analysis_unavailable")?;
    let diagnostics: Vec<_> = found
        .broken
        .iter()
        .filter(|b| b["file"] == path)
        .map(|b| {
            json!({"rule":b["requirement"],"line":b["at"]["line"].as_u64().unwrap_or(0)+1,
               "column":b["at"]["column"].as_u64().unwrap_or(0)+1,
               "confidence":b["evidence"]["confidence"]})
        })
        .collect();
    let omitted = crate::output::LeftOut::read(&found.left_out, None);
    let incomplete = found.truncated
        || !found.problems.is_empty()
        || omitted.files.iter().any(|(file, _)| file == path);
    let response = json!({
        "schema":1, "revision":revision, "policy":sha256::hex(identity.join("\n").as_bytes()),
        "path":path,"sources":sources,"rules":effective,"diagnostics":diagnostics,
        "analysis":if incomplete {"incomplete"} else {"complete"}
    });
    if response.to_string().len() > 64 * 1024 {
        return Err(LIMIT);
    }
    Ok(response)
}

/// Return one path's evidence at the supplied full HEAD commit.
///
/// # Errors
/// A stable error code for stale, unavailable or out-of-scope input.
pub fn inspect(repo: &Repo, revision: &str, path: &str) -> Answer<Value> {
    inspect_until(repo, revision, path, || false)
}

pub(crate) fn inspect_until(
    repo: &Repo,
    revision: &str,
    path: &str,
    stop: impl Fn() -> bool,
) -> Answer<Value> {
    if !canonical(path) || path.starts_with(".drift/") {
        return Err("invalid_path");
    }
    let current = || {
        if repo.commit_of("HEAD").as_deref() == Ok(revision) {
            Ok(())
        } else {
            Err("stale_revision")
        }
    };
    current()?;
    let tree = seal::Private::new().map_err(|_| UNAVAILABLE)?;
    let files = materialize_for(repo, revision, tree.root(), &stop, Some(path))?;
    if stop() {
        return Err("cancelled");
    }
    let result = inspect_tree(tree.root(), &files, revision, path)?;
    current()?;
    Ok(result)
}

fn request(args: &[String]) -> Answer<Value> {
    let [verb, key, a, other, b] = args else {
        return Err("invalid_request");
    };
    let (revision, path) = match (verb.as_str(), key.as_str(), other.as_str()) {
        ("inspect", "--revision", "--path") => (a, b),
        ("inspect", "--path", "--revision") => (b, a),
        _ => return Err("invalid_request"),
    };
    let repo = Repo::discover(Path::new(".")).ok_or("no_repository")?;
    inspect(&repo, revision, path)
}

pub(crate) fn main(args: &[String]) -> i32 {
    if args == ["hook"] || args == ["claude"] {
        return crate::agent_hook::main(args == ["claude"]);
    }
    if args.first().is_some_and(|a| a == "repair") {
        return crate::repair::main(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "watch") {
        return crate::watch::main(&args[1..]);
    }
    if args == ["mcp"] {
        return crate::mcp::main();
    }
    if args.first().is_some_and(|a| a == "guide") {
        return crate::guide::main(&args[1..]);
    }
    match request(args) {
        Ok(value) => {
            println!("{value}");
            crate::EXIT_CLEAN
        }
        Err(code) => {
            println!("{}", json!({"schema":1,"error":code}));
            crate::EXIT_BAD
        }
    }
}

/// Evaluate a bounded set of existing file replacements together on a private
/// copy of HEAD. The host is responsible for check permission and review.
///
/// # Errors
/// Stale base, unavailable analysis, incomplete coverage or invalid paths.
pub fn verify_edits(repo: &Repo, revision: &str, edits: &[(&str, &str)]) -> Answer<Value> {
    if !(1..=8).contains(&edits.len()) {
        return Err(UNAVAILABLE);
    }
    verify_changes(repo, revision, edits, &[], false)
}

/// Check creations, replacements and removals together against HEAD.
/// The caller must validate the on-disk preimages before any write.
///
/// # Errors
/// Returns an error on stale policy, unsafe targets or incomplete coverage.
pub fn verify_workspace(
    repo: &Repo,
    revision: &str,
    edits: &[(&str, &str)],
    removed: &[&str],
) -> Answer<Value> {
    verify_changes(repo, revision, edits, removed, true)
}

fn verify_changes(
    repo: &Repo,
    revision: &str,
    edits: &[(&str, &str)],
    removed: &[&str],
    create: bool,
) -> Answer<Value> {
    if !(1..=16).contains(&(edits.len() + removed.len()))
        || repo.commit_of("HEAD").as_deref() != Ok(revision)
    {
        return Err(UNAVAILABLE);
    }
    let scratch = seal::Private::new().map_err(|_| UNAVAILABLE)?;
    let tree = scratch.root();
    let files = materialize(repo, revision, tree, &|| false)?;
    let mut seen = BTreeSet::new();
    for &path in removed {
        if !canonical(path)
            || !files.contains(path)
            || !seen.insert(path)
            || path.split('/').any(|p| p.eq_ignore_ascii_case(".drift"))
        {
            return Err(UNAVAILABLE);
        }
    }
    for &(path, text) in edits {
        if !canonical(path)
            || (!create && !files.contains(path))
            || !seen.insert(path)
            || text.len() > 65536
            || text.contains('\0')
            || path.split('/').any(|p| p.eq_ignore_ascii_case(".drift"))
        {
            return Err(UNAVAILABLE);
        }
    }
    let report = crate::check::proposal(
        repo,
        revision,
        crate::check::Proposal {
            tree,
            edits,
            removed,
        },
    )
    .map_err(|_| UNAVAILABLE)?;
    if report.exit > 1
        || report.truncated
        || !report.problems.is_empty()
        || repo.commit_of("HEAD").as_deref() != Ok(revision)
        || (report.exit == 0
            && report
                .left_out
                .as_ref()
                .is_some_and(|l| !l.not_checked().is_empty()))
    {
        return Err(UNAVAILABLE);
    }
    let findings = report
        .breaks
        .iter()
        .chain(&report.not_sure)
        .filter(|b| seen.contains(b.file.as_str()) || b.status == crate::breaks::Status::Blocking)
        .take(100)
        .map(|b|{
            // Include only sanctioned references. Never forward a source line or a custom rule message.
            let alternatives:Vec<_>=b.capability.iter().flat_map(|c|c.uses.iter().map(|u|u.place.as_str()))
                .chain(b.only_here.iter().flat_map(|o|o.only_in.iter().map(String::as_str)))
                .chain(b.sanctioned.iter().map(|s|s.file.as_str())).take(8).collect();
            json!({"rule":b.requirement,"path":b.file,"line":b.line,"status":b.status,"alternatives":alternatives})
        })
        .collect::<Vec<_>>();
    Ok(json!({"passed":report.exit==0,"findings":findings}))
}

/// Materialize a private regular-file copy for a reviewed project command.
/// Symlinks and submodules are never followed.
///
/// # Errors
/// A stale or oversized snapshot is refused.
pub fn command_copy(repo: &Repo, revision: &str, stop: impl Fn() -> bool) -> Answer<seal::Private> {
    if repo.commit_of("HEAD").as_deref() != Ok(revision) {
        return Err(UNAVAILABLE);
    }
    let tree = seal::Private::new().map_err(|_| UNAVAILABLE)?;
    materialize(repo, revision, tree.root(), &stop)?;
    Ok(tree)
}

/// List bounded regular file names without reading source blobs.
///
/// # Errors
/// A stale or oversized tree is refused.
pub fn catalog(repo: &Repo, revision: &str) -> Answer<Vec<String>> {
    scoped_catalog(repo, revision, "")
}

/// Enumerate the literal scope before limiting the Git response.
/// # Errors
/// Refuses invalid scope, stale HEAD or oversized listings.
pub fn scoped_catalog(repo: &Repo, revision: &str, scope: &str) -> Answer<Vec<String>> {
    if (!scope.is_empty() && !canonical(scope)) || repo.commit_of("HEAD").as_deref() != Ok(revision)
    {
        return Err(UNAVAILABLE);
    }
    let enumerate = |args: &[&str]| {
        let mut command = vec!["--literal-pathspecs"];
        command.extend_from_slice(args);
        if !scope.is_empty() {
            command.extend(["--", scope]);
        }
        let output = repo
            .local_reader()
            .run(repo.root(), &command)
            .map_err(|_| UNAVAILABLE)?;
        if output.len() > 16 * 1024 * 1024 {
            return Err(LIMIT);
        }
        Ok(output)
    };
    let listing = enumerate(&["ls-tree", "-rz", revision])?;
    let excluded = enumerate(&[
        "ls-files",
        "-z",
        "--cached",
        "--ignored",
        "--exclude-standard",
    ])?;
    let ignored: BTreeSet<_> = excluded.split(|&b| b == 0).collect();
    let mut names = Vec::new();
    for entry in listing.split(|&byte| byte == 0) {
        if let Ok(line) = std::str::from_utf8(entry)
            && (line.starts_with("100644 blob ") || line.starts_with("100755 blob "))
            && let Some((_, path)) = line.split_once('\t')
            && canonical(path)
            && !ignored.contains(path.as_bytes())
        {
            names.push(path.to_owned());
        }
    }
    Ok(names)
}

/// Check even absent destinations against Git's ignore rules and index.
///
/// # Errors
/// Refuse existing index entries and any ambiguous Git result.
pub fn allow_creation(repo: &Repo, path: &str) -> Answer<()> {
    if !canonical(path) {
        return Err(UNAVAILABLE);
    }
    let git = repo.local_reader();
    let index = git
        .run(
            repo.root(),
            &[
                "--literal-pathspecs",
                "ls-files",
                "-z",
                "--cached",
                "--",
                path,
            ],
        )
        .map_err(|_| UNAVAILABLE)?;
    if !index.is_empty() {
        return Err(UNAVAILABLE);
    }
    match git.run(
        repo.root(),
        &["check-ignore", "-q", "--no-index", "--", path],
    ) {
        Err(drift_git::Error::Failed(f)) if f.status == Some(1) => Ok(()),
        _ => Err(UNAVAILABLE),
    }
}
