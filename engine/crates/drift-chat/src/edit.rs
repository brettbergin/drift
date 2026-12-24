//! Model output is data. Resolve unique matches against the reviewed
//! snapshot, then ask separately to check and apply the selected subset.
use super::{
    Repo, emit,
    permissions::{self, Action, Decision, Operation},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Receiver,
    },
};

const BAD: &str = "No safe edit. Use distinct exact matches in selected files.";
const STOP: &str = "Edit stopped. No buffers changed.";
const DENIED: &str = "Edit or check permission changed or denied.";
const STALE: &str = "File or revision changed. Preview again.";
type Files = BTreeMap<String, String>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Patch {
    path: String,
    old: String,
    new: String,
}

struct Hunk {
    file: usize,
    start: usize,
    patch: Patch,
}

fn parse(files: &Files, response: &str) -> Result<(Vec<Hunk>, String), String> {
    let patches: Vec<Patch> = serde_json::from_str(response).map_err(|_| BAD)?;
    if !(1..=64).contains(&patches.len()) {
        return Err(BAD.into());
    }
    let mut hunks: Vec<Hunk> = Vec::new();
    let mut diff = String::new();
    for patch in patches {
        let text = files.get(&patch.path).ok_or(BAD)?;
        let file = files.keys().position(|p| p == &patch.path).ok_or(BAD)? + 1;
        let start = text.find(&patch.old).ok_or(BAD)?;
        let end = start + patch.old.len();
        if patch.old.is_empty()
            || patch.old == patch.new
            || text.rfind(&patch.old) != Some(start)
            || patch.new.contains(['\r', '\0'])
            || text.contains('\r')
            || hunks
                .iter()
                .any(|h| h.file == file && h.start < end && start < h.start + h.patch.old.len())
        {
            return Err(BAD.into());
        }
        let line = text[..start].bytes().filter(|&c| c == b'\n').count() + 1;
        let _ = writeln!(
            diff,
            "\nF{file} {:?} · hunk {} · line {line} · byte {start}",
            patch.path,
            hunks.len() + 1
        );
        for (sign, segment) in [("-", &patch.old), ("+", &patch.new)] {
            let _ = writeln!(diff, "{sign} {}", segment.escape_default());
        }
        hunks.push(Hunk { file, start, patch });
    }
    if diff.len() > 262144 {
        return Err(BAD.into());
    }
    Ok((hunks, diff))
}

fn select(files: &Files, hunks: &[Hunk], choice: &str) -> Result<Files, String> {
    let mut wanted = BTreeSet::new();
    for token in choice.split_whitespace() {
        let mut found = false;
        for (i, h) in hunks.iter().enumerate() {
            if token == format!("F{}", h.file) || token == (i + 1).to_string() {
                wanted.insert((h.start, i));
                found = true;
            }
        }
        if !found {
            return Err("Use hunk numbers or file IDs separated by spaces.".into());
        }
    }
    if wanted.is_empty() {
        return Err(STOP.into());
    }
    let mut output = Files::new();
    for (start, index) in wanted.into_iter().rev() {
        let patch = &hunks[index].patch;
        let text = output
            .entry(patch.path.clone())
            .or_insert_with(|| files[&patch.path].clone());
        text.replace_range(start..start + patch.old.len(), &patch.new);
        if text.len() > 65536 {
            return Err(BAD.into());
        }
    }
    Ok(output)
}

pub(super) enum Outcome {
    Applied,
    Blocked(String),
}

pub(super) fn review(
    repo: &Repo,
    revision: &str,
    files: &Files,
    response: &str,
    rx: &Receiver<String>,
    stop: &AtomicBool,
) -> Result<Outcome, String> {
    let (hunks, diff) = parse(files, response)?;
    emit(
        &json!({"review":format!("Send approved. Proposed replacements\n{diff}\nCheck runs the local gate on your selection. Apply requires a separate decision.")}),
    );
    let next = || rx.recv().map_err(|_| STOP);
    let decision: Value = serde_json::from_str(&next()?).map_err(|_| STOP)?;
    let selected = decision["approve"].as_str().ok_or(STOP)?;
    let output = select(files, &hunks, selected)?;
    let profile = permissions::personal().map_err(|_| DENIED)?;
    let payload = serde_json::to_vec(&output).map_err(|_| BAD)?;
    let mut reviews = Vec::new();
    let mut edits = Vec::new();
    let mut changes = Vec::new();
    let active = || {
        if stop.load(Ordering::Acquire) {
            Err(STOP)
        } else {
            Ok(())
        }
    };
    for (path, after) in &output {
        active()?;
        let before = &files[path];
        let op = Operation {
            action: Action::Edit,
            revision,
            path,
            proposed: &payload,
        };
        let permission = permissions::review(repo.root(), &profile, &op).map_err(|_| DENIED)?;
        if permission.decision() == Decision::Deny {
            return Err(DENIED.into());
        }
        let check = Operation {
            action: Action::Check,
            ..op
        };
        let consent = permissions::review(repo.root(), &profile, &check).map_err(|_| DENIED)?;
        permissions::execute(repo.root(), &profile, &check, consent.confirm(), || ())
            .map_err(|_| DENIED)?;
        reviews.push((op, permission));
        edits.push((path.as_str(), after.as_str()));
        changes.push(json!({"path":repo.root().join(path),"before":before,"after":after}));
    }
    active()?;
    let report = drift_gate::agent::verify_edits(repo, revision, &edits)
        .map_err(|_| "Check unavailable or incomplete. Nothing applied.")?;
    active()?;
    if report["passed"] != true {
        let mut feedback = String::from(
            "Blocked. No changes applied. Use the approved implementation and check the revised edits again.\n",
        );
        for item in report["findings"].as_array().into_iter().flatten() {
            let _ = writeln!(
                feedback,
                "{} line {} · {} · {}\nApproved alternatives: {}",
                item["path"], item["line"], item["rule"], item["status"], item["alternatives"]
            );
        }
        return Ok(Outcome::Blocked(feedback));
    }
    emit(
        &json!({"checked":format!("Check permission granted. Local gate passed selection {selected:?} together on HEAD. Remaining findings (up to 100)\n{}\nApply in open buffers only?",report["findings"])}),
    );
    if next()?.trim() != "apply" {
        return Err(STOP.into());
    }
    for (op, permission) in reviews {
        active()?;
        permissions::execute(repo.root(), &profile, &op, permission.confirm(), || ())
            .map_err(|_| DENIED)?;
        let path = repo.root().join(op.path);
        let disk = fs::read_to_string(&path).map_err(|_| STALE)?;
        #[cfg(windows)]
        let disk = drift_kernel::win_file::checkout_text(&disk);
        if disk != files[op.path] {
            return Err(STALE.into());
        }
    }
    active()?;
    emit(&json!({"edits":changes}));
    Ok(Outcome::Applied)
}
