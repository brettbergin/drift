//! Provider-independent edit events. A preview overlays exactly one
//! file on HEAD, tracked or new, and cannot stage, accept or write.
use std::{fs, io::Read as _, path::Path};

use crate::{
    agent, check,
    git::Repo,
    permissions::{self, Action, Operation},
    seal,
};
use serde::Deserialize;
use serde_json::{Value, json};

const MAX: usize = 1024 * 1024;
const MISSING: &str = "unavailable";
const UNKNOWN: &str = "unsupported";
const DENIED: &str = "denied";
type Answer<T> = Result<T, &'static str>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Event {
    pub schema: u8,
    pub revision: String,
    pub path: String,
    pub event: String,
    pub content: Option<String>,
}

fn disk(repo: &Repo, path: &str) -> Answer<String> {
    let file = repo.root().join(path);
    let info = file.symlink_metadata().map_err(|_| MISSING)?;
    if !info.is_file() || info.len() > MAX as u64 {
        return Err(UNKNOWN);
    }
    fs::read_to_string(file).map_err(|_| MISSING)
}

/// Whether `path`, which HEAD does not have, can be added to a tree
/// holding `files`: no file is where one of its folders would be, and
/// it is not itself a folder of the tree.
fn addable(files: &std::collections::BTreeSet<String>, path: &str) -> bool {
    let mut folder = String::new();
    for part in path.split('/') {
        if !folder.is_empty() && files.contains(&folder) {
            return false;
        }
        if !folder.is_empty() {
            folder.push('/');
        }
        folder.push_str(part);
    }
    let inside = format!("{path}/");
    !files
        .range(inside.clone()..)
        .next()
        .is_some_and(|file| file.starts_with(&inside))
}

fn permission(repo: &Repo, event: &Event, action: Action, proposed: &str) -> Answer<()> {
    let operation = Operation {
        action,
        path: &event.path,
        revision: &event.revision,
        proposed: proposed.as_bytes(),
    };
    permissions::execute(
        repo.root(),
        &permissions::personal().map_err(|_| DENIED)?,
        &operation,
        None,
        || (),
    )
    .map_err(|_| DENIED)
}

pub(crate) fn assess(repo: &Repo, event: &Event) -> Answer<Value> {
    if event.schema != 1 {
        return Err(UNKNOWN);
    }
    if event.event == "cancelled" {
        return Err("cancelled");
    }
    if repo.commit_of("HEAD").as_ref() != Ok(&event.revision) {
        return Err(MISSING);
    }
    permission(repo, event, Action::Check, "")?;
    let proposed = match (event.event.as_str(), &event.content) {
        ("proposed", Some(text)) if text.len() <= MAX => {
            permission(repo, event, Action::Edit, text)?;
            text.clone()
        }
        ("completed", None) => disk(repo, &event.path)?,
        _ => return Err(UNKNOWN),
    };
    let scratch = seal::Private::new().map_err(|_| MISSING)?;
    let tree = scratch.root();
    let files = agent::materialize(repo, &event.revision, tree, &|| false).map_err(|_| MISSING)?;
    // A file HEAD does not have is checked as an addition to the tree:
    // clean is allowed, a break blocked, as for any other edit. Only
    // where it cannot be laid on the tree (a tracked file is where one
    // of its folders would be, or it is a folder) is it refused.
    if !files.contains(&event.path) && !addable(&files, &event.path) {
        return Err(UNKNOWN);
    }
    let input = seal::Files::in_folder(tree).map_err(|_| MISSING)?;
    let text =
        std::str::from_utf8(input.flow.as_deref().unwrap_or_default()).map_err(|_| MISSING)?;
    let policy = drift_flow::Project::parse(text).map_err(|_| MISSING)?;
    let report = check::proposal(
        repo,
        &event.revision,
        check::Proposal {
            tree,
            edits: &[(&event.path, &proposed)],
            removed: &[],
        },
    )
    .map_err(|_| MISSING)?;
    if repo.commit_of("HEAD").as_ref() != Ok(&event.revision)
        || (event.event == "completed" && disk(repo, &event.path)? != proposed)
    {
        return Err(MISSING);
    }
    if report.exit > 1 || report.truncated || !report.problems.is_empty() {
        return Err(MISSING);
    }
    if report.exit == 0
        && report
            .left_out
            .as_ref()
            .is_some_and(|left| !left.not_checked().is_empty())
    {
        return Err(UNKNOWN);
    }
    let findings=report.breaks.iter().chain(&report.not_sure)
        .filter(|b|b.file==event.path || b.status==crate::breaks::Status::Blocking)
        .map(|b|json!({"rule":b.requirement,"path":b.file,"line":b.line,"confidence":b.evidence["confidence"],"status":b.status}))
        .collect::<Vec<_>>();
    let mut repairs = Vec::new();
    for rule in policy
        .requirements()
        .iter()
        .filter(|r| findings.iter().any(|f| f["rule"] == r.name))
    {
        let info = agent::rule_info(rule, &files);
        for example in info["examples"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|e| e["available"] == true)
        {
            repairs.push(json!({"rule":rule.name,"path":example["path"]}));
        }
    }
    let (decision, reason) = if report.exit == 0 {
        ("allow", "No new blocking finding in this single-file check")
    } else {
        (
            "block",
            "Review the gate findings and use a permitted implementation",
        )
    };
    let answer = json!({"schema":1,"decision":decision,"reason":reason,"revision":event.revision,"path":event.path,
        "event":event.event,"findings":findings,"repairs":repairs});
    if answer.to_string().len() > 65536 {
        return Err(MISSING);
    }
    Ok(answer)
}

// Only Claude Code's documented Edit and Write events. No shell
// interpretation and no permissionDecision that grants access.
fn claude(repo: &Repo, msg: &Value) -> Answer<Event> {
    let input = &msg["tool_input"];
    let target = Path::new(input["file_path"].as_str().ok_or(UNKNOWN)?);
    let path = target
        .strip_prefix(repo.root())
        .ok()
        .and_then(Path::to_str)
        .ok_or(DENIED)?;
    let mut evt = Event {
        schema: 1,
        path: path.to_owned(),
        revision: repo.commit_of("HEAD").map_err(|_| MISSING)?,
        event: "completed".into(),
        content: None,
    };
    if !matches!(msg["tool_name"].as_str(), Some("Write" | "Edit")) {
        return Err(UNKNOWN);
    }
    match msg["hook_event_name"].as_str() {
        Some("PostToolUse") => return Ok(evt),
        Some("PreToolUse") => (),
        _ => return Err(UNKNOWN),
    }
    permission(repo, &evt, Action::Check, "")?;
    let proposal = if msg["tool_name"] == "Write" {
        input["content"].as_str().ok_or(UNKNOWN)?.to_owned()
    } else {
        let before = disk(repo, path)?;
        let old = input["old_string"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or(UNKNOWN)?;
        let new = input["new_string"].as_str().ok_or(UNKNOWN)?;
        let count = before.matches(old).count();
        if count == 0
            || (count > 1 && input["replace_all"] != true)
            || count.saturating_mul(new.len()) > MAX
        {
            return Err(UNKNOWN);
        }
        before.replace(old, new)
    };
    evt.event = "proposed".into();
    evt.content = Some(proposal);
    Ok(evt)
}

pub(crate) fn request() -> Answer<Value> {
    let mut buf = Vec::new();
    std::io::stdin()
        .take((MAX + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|_| MISSING)?;
    if buf.len() > MAX {
        return Err(UNKNOWN);
    }
    serde_json::from_slice(&buf).map_err(|_| UNKNOWN)
}

fn run(provider: bool) -> Answer<Value> {
    let repo = Repo::discover(Path::new(".")).ok_or(MISSING)?;
    let msg = request()?;
    let event = if provider {
        claude(&repo, &msg)?
    } else {
        serde_json::from_value(msg).map_err(|_| UNKNOWN)?
    };
    assess(&repo, &event)
}

pub(crate) fn main(provider: bool) -> i32 {
    let answer = run(provider).unwrap_or_else(|decision| {
        json!({"schema":1,"decision":decision,"reason":match decision{
            DENIED=>"Permission or scope refused",
            UNKNOWN=>"Unsupported operation, file or analysis coverage",
            "cancelled"=>"Check cancelled",
            _=>"Check unavailable or revision changed",
        }})
    });
    let code = match answer["decision"].as_str() {
        Some("allow") => 0,
        Some("block") => 1,
        Some("cancelled") => 3,
        _ => 2,
    };
    if provider {
        if code != 0 {
            eprintln!("drift: {answer}");
            return 2;
        }
    } else {
        println!("{answer}");
    }
    code
}
