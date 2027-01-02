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

#[derive(Deserialize, serde::Serialize)]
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
    let patches: Vec<Patch> = serde_json::from_str(response)
        .map_err(|_| "No safe edit. Unexpected response format. Retry with a smaller edit.")?;
    if patches.is_empty() {
        return Err(
            "No safe edit. The model proposed no changes. Clarify the change and retry.".into(),
        );
    }
    if patches.len() > 64 {
        return Err("No safe edit. Too many replacements. Retry with fewer files.".into());
    }
    let mut verified: Vec<Hunk> = Vec::new();
    let mut diff = String::new();
    for patch in patches {
        let text = files.get(&patch.path).ok_or("No safe edit. A file is outside the approved selection. Check the attached files and preview again.")?;
        let file = files.keys().position(|p| p == &patch.path).ok_or(BAD)? + 1;
        if patch.old.is_empty() || patch.old == patch.new {
            return Err(
                "No safe edit. The replacement is empty or unchanged. Specify the text to change."
                    .into(),
            );
        }
        if patch.new.contains(['\r', '\0']) || text.contains('\r') {
            return Err("No safe edit. Unsupported line endings or control characters. Review the file and retry.".into());
        }
        let start = text.find(&patch.old).ok_or("No safe edit. The proposed text no longer matches the reviewed file. Refresh the context and retry.")?;
        let end = start + patch.old.len();
        if text.rfind(&patch.old) != Some(start) {
            return Err("No safe edit. The original text has multiple matches. Select more surrounding lines and retry.".into());
        }
        if verified
            .iter()
            .any(|h| h.file == file && h.start < end && start < h.start + h.patch.old.len())
        {
            return Err(
                "No safe edit. The replacements overlap. Request one change at a time.".into(),
            );
        }
        verified.push(Hunk { file, start, patch });
    }
    // Validate uniqueness and overlap on the original matches. A model
    // may return a whole function for two independent line changes.
    let mut hunks = Vec::new();
    for h in verified {
        let old: Vec<_> = h.patch.old.split_inclusive('\n').collect();
        let new: Vec<_> = h.patch.new.split_inclusive('\n').collect();
        let ranges = crate::review::ranges(&old, &new);
        if ranges.len() < 2 {
            hunks.push(h);
            continue;
        }
        for (before, after) in ranges {
            let start = h.start + old[..before.start].iter().map(|s| s.len()).sum::<usize>();
            hunks.push(Hunk {
                file: h.file,
                start,
                patch: Patch {
                    path: h.patch.path.clone(),
                    old: old[before].concat(),
                    new: new[after].concat(),
                },
            });
        }
    }
    for (index, Hunk { file, start, patch }) in hunks.iter().enumerate() {
        let line = files[&patch.path][..*start]
            .bytes()
            .filter(|&c| c == b'\n')
            .count()
            + 1;
        let _ = writeln!(
            diff,
            "\nF{file} {:?} · hunk {} · line {line} · byte {start}",
            patch.path,
            index + 1
        );
        for (sign, segment) in [("-", &patch.old), ("+", &patch.new)] {
            let _ = writeln!(diff, "{sign} {}", segment.escape_default());
        }
        if diff.len() > 262144 {
            return Err(
                "No safe edit. The proposed diff is too large. Request a smaller edit.".into(),
            );
        }
    }
    Ok((hunks, diff))
}

fn selection(hunks: &[Hunk], choice: &str) -> Result<BTreeSet<(usize, usize, usize)>, String> {
    let mut wanted = BTreeSet::new();
    for token in choice.split_whitespace() {
        const INVALID: &str = "Use hunk numbers or file IDs separated by spaces.";
        let number = token.strip_prefix('F').unwrap_or(token);
        let id = number.parse::<usize>().map_err(|_| INVALID)?;
        if id == 0 || number != id.to_string() {
            return Err(INVALID.into());
        }
        if token.starts_with('F') {
            let mut matches = hunks
                .iter()
                .enumerate()
                .filter(|(_, h)| h.file == id)
                .peekable();
            matches.peek().ok_or(INVALID)?;
            for (i, h) in matches {
                wanted.insert((h.start, h.patch.old.len(), i));
            }
        } else {
            let h = hunks.get(id - 1).ok_or(INVALID)?;
            wanted.insert((h.start, h.patch.old.len(), id - 1));
        }
    }
    if wanted.is_empty() {
        return Err(STOP.into());
    }
    Ok(wanted)
}

fn select(files: &Files, hunks: &[Hunk], choice: &str) -> Result<Files, String> {
    let mut output = Files::new();
    for (start, _, index) in selection(hunks, choice)?.into_iter().rev() {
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
    Blocked(String, String),
}

pub(super) struct Controls<'a> {
    pub rx: &'a Receiver<String>,
    pub stop: &'a AtomicBool,
    pub activity: crate::live::Activity,
    pub can_repair: bool,
}

pub(super) fn review(
    repo: &Repo,
    revision: &str,
    files: &Files,
    response: &str,
    controls: Controls<'_>,
) -> Result<Outcome, String> {
    let rx = controls.rx;
    let (hunks, diff) = parse(files, response)?;
    let patches = hunks
        .iter()
        .enumerate()
        .map(|(index, h)| {
            let p = &h.patch;
            crate::review::Part::new(
                index + 1,
                &p.path,
                &files[&p.path],
                h.start..h.start + p.old.len(),
                &p.new,
                files[&p.path][..h.start]
                    .bytes()
                    .filter(|b| *b == b'\n')
                    .count()
                    + 1,
            )
        })
        .collect::<Vec<_>>();
    emit(
        &json!({"patches":patches,"review":format!("Send approved. Proposed replacements\n{diff}\nCheck runs the local gate on your selection. Apply requires a separate decision.")}),
    );
    let next = || rx.recv().map_err(|_| STOP);
    let decision: Value = serde_json::from_str(&next()?).map_err(|_| STOP)?;
    let selected = decision["approve"].as_str().ok_or(STOP)?;
    let output = select(files, &hunks, selected)?;
    // Reuse only the approved subset. Reacquire permissions for every
    // check, and ask separately before returning edits.
    while let Some(feedback) = check(repo, revision, files, &output, &controls)? {
        if controls.activity.actions() {
            emit(&json!({"check_failed":feedback, "repair":controls.can_repair}));
            match next()?.trim() {
                "rerun" => {
                    if repo.commit_of("HEAD").as_deref() != Ok(revision) {
                        return Err(STALE.into());
                    }
                    for path in output.keys() {
                        unchanged(repo, path, &files[path])?;
                    }
                    continue;
                }
                "repair" if controls.can_repair => (),
                _ => return Err(STOP.into()),
            }
        }
        let accepted = selection(&hunks, selected)?
            .into_iter()
            .map(|(_, _, i)| &hunks[i].patch)
            .collect::<Vec<_>>();
        return Ok(Outcome::Blocked(feedback, json!(accepted).to_string()));
    }
    Ok(Outcome::Applied)
}

fn unchanged(repo: &Repo, path: &str, original: &str) -> Result<(), String> {
    let disk = fs::read_to_string(repo.root().join(path)).map_err(|_| STALE)?;
    #[cfg(windows)]
    let disk = drift_kernel::win_file::checkout_text(&disk);
    if disk != original {
        return Err(STALE.into());
    }
    Ok(())
}

fn check(
    repo: &Repo,
    revision: &str,
    files: &Files,
    output: &Files,
    controls: &Controls<'_>,
) -> Result<Option<String>, String> {
    let activity = controls.activity;
    let stop = controls.stop;
    let profile = permissions::personal().map_err(|_| DENIED)?;
    let payload = serde_json::to_vec(output).map_err(|_| BAD)?;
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
    for (path, after) in output {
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
    activity.rules(output.keys(), "");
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
        activity.checked(&report, "Drift check failed", |path| {
            output.get(path).map(String::as_str)
        });
        return Ok(Some(feedback));
    }
    let mut checked =
        String::from("The selected changes passed Drift rules against the latest commit.");
    activity.checked(&report, &checked, |path| {
        output.get(path).map(String::as_str)
    });
    if let Some(findings) = report["findings"].as_array().filter(|v| !v.is_empty()) {
        let _ = write!(
            checked,
            "\nRemaining findings (up to 100)\n{}",
            json!(findings)
        );
    }
    emit(&json!({"checked":checked}));
    if controls.rx.recv().map_err(|_| STOP)?.trim() != "apply" {
        return Err(STOP.into());
    }
    for (op, permission) in reviews {
        active()?;
        permissions::execute(repo.root(), &profile, &op, permission.confirm(), || ())
            .map_err(|_| DENIED)?;
        unchanged(repo, op.path, &files[op.path])?;
    }
    active()?;
    emit(&json!({"edits":changes}));
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusal_explains_what_to_retry_without_echoing_the_reply() {
        let files = Files::from([("private-name".into(), "same same".into())]);
        for (response, reason) in [
            ("secret".into(),"format"),
            ("[]".into(),"no changes"),
            (json!([{"path":"other","old":"same","new":"secret"}]).to_string(),"outside"),
            (json!([{"path":"private-name","old":"gone","new":"secret"}]).to_string(),"no longer matches"),
            (json!([{"path":"private-name","old":"same","new":"secret"}]).to_string(),"multiple"),
            (json!([{"path":"private-name","old":"same s","new":"secret"},{"path":"private-name","old":"e same","new":"x"}]).to_string(),"overlap"),
        ] {
            let message = parse(&files,&response).err().unwrap();
            assert!(message.contains(reason), "{message}");
            assert!(!message.contains("private-name") && !message.contains("secret"));
        }
    }

    #[test]
    fn one_exact_replacement_can_contain_separately_reviewable_hunks() {
        let path = "main.py";
        let before = "head\none\nsame\ntwo\ntail\n";
        let files = Files::from([(path.to_owned(), before.to_owned())]);
        let reply =
            json!([{"path":path, "old":"one\nsame\ntwo", "new":"first\nextra\nsame\nsecond"}]);
        let (hunks, _) = parse(&files, &reply.to_string()).unwrap();
        assert_eq!(hunks.len(), 2);
        assert_eq!(
            select(&files, &hunks, "2").unwrap()[path],
            "head\none\nsame\nsecond\ntail\n"
        );
        assert_eq!(
            select(&files, &hunks, "1 2").unwrap()[path],
            "head\nfirst\nextra\nsame\nsecond\ntail\n"
        );
    }
}
