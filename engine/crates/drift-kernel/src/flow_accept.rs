//! Accepting a break, as a command: `flow.accept` writes entries into
//! a folder's `.drift/accepted.toml`, so that a window can do what
//! `drift gate accept` does without the command line.
//!
//! The file has one writer, `drift_flow::accepted::append`, which the
//! gate writes through too: an entry is the same whoever made it, and
//! what the file says already, comments too, stays as it is written.
//! What is accepted is then left out of what the folder's check marks
//! (`arch.poll`), as the gate leaves it out of what blocks.
//!
//! `flow.unaccept` takes entries out again, through
//! `drift_flow::accepted::remove`: the break is marked again, and is
//! the gate's to hold.

use std::fs;

use drift_flow::accepted::{ACCEPTED, Accepted, AcceptedFile, append, now, remove};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::parse;
use crate::{CommandError, CommandSpec, Engine};

/// Where a folder that seals its assertions lists whose keys count
/// (docs/gate.md, The seal): where it is, what is accepted waits for
/// an owner's seal.
const OWNERS: &str = ".drift/owners";

#[derive(Deserialize)]
struct BreakArgs {
    fingerprint: String,
    #[serde(default)]
    requirement: Option<String>,
    #[serde(default, rename = "where")]
    place: Option<String>,
}

#[derive(Deserialize)]
struct AcceptArgs {
    workspace: u64,
    breaks: Vec<BreakArgs>,
    why: String,
    by: String,
}

fn refused(why: String) -> CommandError {
    CommandError::new("not_written", why)
}

/// Writes each break into the folder's `.drift/accepted.toml`, and
/// takes what is accepted out of what the folder's check marked.
fn flow_accept(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let AcceptArgs {
        workspace,
        breaks,
        why,
        by,
    } = parse(args)?;
    let root = engine.workspace(workspace)?.root().to_path_buf();
    let (why, by) = (why.trim(), by.trim());
    if why.is_empty() || by.is_empty() {
        return Err(CommandError::new(
            "bad_arguments",
            "an accepted break says why it was accepted, and by whom",
        ));
    }
    if breaks.is_empty() {
        return Err(CommandError::new(
            "bad_arguments",
            "there is nothing to accept",
        ));
    }
    let path = root.join(ACCEPTED);
    let before = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(why) => return Err(refused(format!("{ACCEPTED}: {why}"))),
    };
    let had = AcceptedFile::parse(&before).map_err(|why| refused(format!("{ACCEPTED}: {why}")))?;
    // What the folder's last check says of each break fills in what
    // was not said: the requirement it breaks, and where.
    let known = engine.arch_broken(workspace);
    let at = now();
    let mut entries: Vec<Accepted> = Vec::new();
    let mut already: Vec<String> = Vec::new();
    for broken in breaks {
        let fingerprint = broken.fingerprint.trim().to_string();
        if fingerprint.is_empty() {
            return Err(CommandError::new(
                "bad_arguments",
                "a break is accepted by its fingerprint",
            ));
        }
        let found = known.iter().find(|(known, _, _, _)| *known == fingerprint);
        if found.is_some_and(|(_, _, _, secure)| *secure) {
            return Err(refused(
                "secure findings require a code change and cannot be accepted".into(),
            ));
        }
        if had.get(&fingerprint).is_some() {
            already.push(fingerprint);
            continue;
        }
        if entries.iter().any(|entry| entry.fingerprint == fingerprint) {
            continue;
        }
        entries.push(Accepted {
            requirement: broken
                .requirement
                .or_else(|| found.map(|(_, requirement, _, _)| requirement.clone())),
            place: broken
                .place
                .or_else(|| found.map(|(_, _, place, _)| place.clone())),
            fingerprint,
            by: Some(by.to_string()),
            at: Some(at.clone()),
            why: Some(why.to_string()),
        });
    }
    let after = append(&before, &entries).map_err(|why| refused(format!("{ACCEPTED}: {why}")))?;
    if after != before {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|why| refused(format!("{ACCEPTED}: {why}")))?;
        }
        fs::write(&path, &after).map_err(|why| refused(format!("{ACCEPTED}: {why}")))?;
    }
    engine.mark_arch_again(workspace);
    Ok(json!({
        "path": ACCEPTED,
        "written": entries.len(),
        "accepted": entries,
        "already": already,
        "waits_for_seal": root.join(OWNERS).is_file(),
    }))
}

#[derive(Deserialize)]
struct UnacceptArgs {
    workspace: u64,
    fingerprints: Vec<String>,
}

/// Takes each fingerprint's entry out of the folder's
/// `.drift/accepted.toml`, and marks again what the folder's check
/// found of them.
fn flow_unaccept(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let UnacceptArgs {
        workspace,
        fingerprints,
    } = parse(args)?;
    let root = engine.workspace(workspace)?.root().to_path_buf();
    let mut asked: Vec<&str> = Vec::new();
    for fingerprint in &fingerprints {
        let fingerprint = fingerprint.trim();
        if fingerprint.is_empty() {
            return Err(CommandError::new(
                "bad_arguments",
                "an accepted break is taken out by its fingerprint",
            ));
        }
        if !asked.contains(&fingerprint) {
            asked.push(fingerprint);
        }
    }
    if asked.is_empty() {
        return Err(CommandError::new(
            "bad_arguments",
            "there is nothing to take out",
        ));
    }
    let path = root.join(ACCEPTED);
    let before = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(why) => return Err(refused(format!("{ACCEPTED}: {why}"))),
    };
    let had = AcceptedFile::parse(&before).map_err(|why| refused(format!("{ACCEPTED}: {why}")))?;
    let mut after = before.clone();
    let mut removed: Vec<&str> = Vec::new();
    for fingerprint in asked {
        if had.get(fingerprint).is_none() {
            continue;
        }
        after = remove(&after, fingerprint).map_err(|why| refused(format!("{ACCEPTED}: {why}")))?;
        removed.push(fingerprint);
    }
    if after != before {
        fs::write(&path, &after).map_err(|why| refused(format!("{ACCEPTED}: {why}")))?;
    }
    engine.mark_arch_again(workspace);
    Ok(json!({
        "path": ACCEPTED,
        "removed": removed,
        "waits_for_seal": root.join(OWNERS).is_file(),
    }))
}

pub(crate) const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "flow.accept",
        title: "Accept a Break of a Requirement",
        run: flow_accept,
    },
    CommandSpec {
        name: "flow.unaccept",
        title: "Take Back an Accepted Break",
        run: flow_unaccept,
    },
];
