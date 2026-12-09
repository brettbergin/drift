//! The engine, driven by the commands the apps send it: the packs
//! configured, the folder opened and listed, its requirements checked
//! (`arch.start`, `arch.wait`, `arch.poll`), and what sets them read
//! (`flow.config`). What the gate finds is what the editor underlines.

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
/// cannot be opened is said and done without.
pub fn keep_findings(engine: &mut Engine) {
    let args = match std::env::var("DRIFT_FLOW_STORE") {
        Ok(off) if off == "off" => return,
        Ok(path) if !path.is_empty() => json!({"path": path}),
        _ => json!({}),
    };
    if let Err(why) = run(engine, "flow.store", args) {
        eprintln!("drift: warning: every file is read through: {why}");
    }
}

/// Checks the requirements of the folder at `root`.
///
/// # Errors
///
/// When the engine refuses: the packs cannot be read, or the folder
/// cannot be opened.
pub fn check(resources: &Resources, root: &Path) -> Result<Found, String> {
    let mut engine = Engine::new();
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": resources.packs, "grammars": resources.grammars}),
    )
    .map_err(|why| format!("the language packs could not be read: {why}"))?;
    keep_findings(&mut engine);
    let started = Instant::now();
    let opened = run(&mut engine, "workspace.open", json!({"path": root}))?;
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
    let mut polled = run(&mut engine, "arch.poll", json!({"check": check}))?;
    let checking = started.elapsed();
    let config = run(&mut engine, "flow.config", json!({"workspace": workspace}))?;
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
        files: polled["files"].as_u64().unwrap_or(0),
        listing,
        checking,
    })
}
