//! The engine, driven by the commands the apps send it: the packs
//! configured, the folder opened and listed, its requirements checked
//! (`arch.start`, `arch.wait`, `arch.poll`), and what sets them read
//! (`flow.config`). What the gate finds is what the editor underlines.
//!
//! What the folder's packages reach is read the way the editor reads
//! it too (`flow.packages_start`): from the folder's effects lock
//! where that names a package, so that a commit has one answer on
//! every machine. Nothing is refused for it yet.

use std::path::Path;
use std::time::{Duration, Instant};

use drift_kernel::Engine;
use serde_json::{Value, json};

use crate::resources::Resources;

/// What a check of a folder found, as the engine said it.
#[derive(Debug, Default)]
pub struct Found {
    /// Each path or place that breaks a requirement, as `arch.poll`
    /// gives it.
    pub broken: Vec<Value>,
    /// Each requirement with how many break it, as `arch.poll` gives
    /// them.
    pub requirements: Vec<Value>,
    /// Whether the check stopped at a bound, so that there may be more.
    pub truncated: bool,
    /// What the engine said was wrong.
    pub problems: Vec<String>,
    /// What sets what is looked for (`flow.config`): the marks and the
    /// requirements' messages are read from it.
    pub config: Value,
    /// What the folder's packages reach, as `flow.packages_poll` says
    /// it: null for a folder with no effects lock, whose packages
    /// are not read by a check. Nothing breaks by it.
    pub packages: Value,
    /// What the check left out, as `arch.poll` says it: how many
    /// files by each rule, each of them, and each held though a name
    /// alone would leave it out.
    pub left_out: Value,
    /// How many files the folder has, and how many were read.
    pub files: u64,
    /// How long listing the folder took, and checking it.
    pub listing: Duration,
    /// How long the check took.
    pub checking: Duration,
}

fn run(engine: &mut Engine, name: &str, args: Value) -> Result<Value, String> {
    engine
        .run(name, args)
        .map_err(|error| format!("{name}: {}", error.message))
}

/// Tells `engine` to keep what Flow finds in files beyond this run, in
/// the store the apps keep it in (`flow.store`), so that a check reads
/// through only the files no drift has read before: or where
/// `DRIFT_FLOW_STORE` says, or nowhere if it says `off`. A store that
/// cannot be opened is said and done without. In a hook of the gate's
/// only `off` is taken from the environment.
pub fn keep_findings(engine: &mut Engine) {
    // The gate takes no store from the environment of whoever commits
    // (crate::resources::as_gate): only that there be none.
    let args = match crate::resources::environment("DRIFT_FLOW_STORE") {
        Some(off) if off == "off" => return,
        Some(path) if !path.is_empty() => json!({"path": path}),
        _ => json!({}),
    };
    if let Err(why) = run(engine, "flow.store", args) {
        eprintln!("drift: warning: every file is read through: {why}");
    }
}

/// What the packages of an open folder reach: from its effects lock
/// for each package that names, and read where it is installed for
/// the rest, as the editor has it (`flow.packages_poll`).
///
/// # Errors
///
/// When the engine refuses.
pub fn packages(engine: &mut Engine, workspace: u64) -> Result<Value, String> {
    let read = run(
        engine,
        "flow.packages_start",
        json!({"workspace": workspace}),
    )?["packages"]
        .as_u64()
        .ok_or("flow.packages_start gave no read")?;
    run(engine, "flow.packages_wait", json!({"packages": read}))?;
    let polled = run(engine, "flow.packages_poll", json!({"packages": read}))?;
    run(engine, "flow.packages_cancel", json!({"packages": read}))?;
    Ok(polled)
}

/// Checks the requirements of the folder at `root`.
///
/// # Errors
///
/// When the engine refuses: the packs cannot be read, or the folder
/// cannot be opened.
pub fn check(resources: &Resources, root: &Path) -> Result<Found, String> {
    check_with(resources, root, true)
}

/// Checks the requirements of the folder at `root`, keeping what is
/// found in files beyond this run ([`keep_findings`]) only if `kept`.
///
/// # Errors
///
/// As [`check`].
pub fn check_with(resources: &Resources, root: &Path, kept: bool) -> Result<Found, String> {
    check_reading(resources, root, kept, true)
}

/// Checks the requirements of the folder at `root` as [`check_with`]
/// does, reading what its packages reach only if `packages`: a folder
/// held to nothing but its new packages (docs/flow.md, New packages)
/// has them told by its manifests and its lock, with no package read.
///
/// # Errors
///
/// As [`check`].
pub fn check_reading(
    resources: &Resources,
    root: &Path,
    kept: bool,
    packages_too: bool,
) -> Result<Found, String> {
    check_tree(resources, root, kept, packages_too, false)
}

/// [`check_reading`], with `whole` when `root` is a tree written out
/// of git (what is staged, a commit): every file in it is one git
/// holds, so each is read, also one an ignore file names. git ignores
/// nothing it holds, and a file added though `.gitignore` names its
/// path (`git add -f`) is in the commit like any other.
///
/// # Errors
///
/// As [`check`].
pub fn check_tree(
    resources: &Resources,
    root: &Path,
    kept: bool,
    packages_too: bool,
    whole: bool,
) -> Result<Found, String> {
    let mut engine = Engine::new();
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": resources.packs, "grammars": resources.grammars}),
    )
    .map_err(|why| format!("the language packs could not be read: {why}"))?;
    if kept {
        keep_findings(&mut engine);
    }
    let started = Instant::now();
    let opened = run(
        &mut engine,
        "workspace.open",
        json!({"path": root, "whole": whole}),
    )?;
    let workspace = opened["id"]
        .as_u64()
        .ok_or("workspace.open gave no folder")?;
    run(
        &mut engine,
        "workspace.wait",
        json!({"workspace": workspace}),
    )?;
    let listing = started.elapsed();
    let started = Instant::now();
    let check = run(&mut engine, "arch.start", json!({"workspace": workspace}))?["check"]
        .as_u64()
        .ok_or("arch.start gave no check")?;
    run(&mut engine, "arch.wait", json!({"check": check}))?;
    let mut polled = run(
        &mut engine,
        "arch.poll",
        json!({"check": check, "left_out": true}),
    )?;
    let checking = started.elapsed();
    let config = run(&mut engine, "flow.config", json!({"workspace": workspace}))?;
    // Only a folder that has a lock: without one what a package
    // reaches is this machine's answer, and a check is the commit's.
    let locked = if packages_too {
        run(
            &mut engine,
            "flow.lock_read",
            json!({"workspace": workspace}),
        )?
    } else {
        Value::Null
    };
    let packages = if locked["exists"] == json!(true) {
        packages(&mut engine, workspace)?
    } else {
        Value::Null
    };
    let strings = |value: &Value| -> Vec<String> {
        value
            .as_array()
            .map(|all| {
                all.iter()
                    .map(|one| one.as_str().map_or_else(|| one.to_string(), str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    Ok(Found {
        broken: polled["broken"]
            .as_array_mut()
            .map(std::mem::take)
            .unwrap_or_default(),
        requirements: polled["requirements"]
            .as_array_mut()
            .map(std::mem::take)
            .unwrap_or_default(),
        truncated: polled["truncated"].as_bool().unwrap_or(false),
        problems: strings(&polled["problems"]),
        config,
        packages,
        left_out: polled["left_out"].take(),
        files: polled["files"].as_u64().unwrap_or(0),
        listing,
        checking,
    })
}
