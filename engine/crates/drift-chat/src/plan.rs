//! Local plans use committed policy evidence. They can only hand text
//! to a new review. They cannot edit a file or dispatch a command.
use super::{Draft, INVALID, STALE, emit, line};
use drift_gate::{agent, git::Repo};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fmt::Write as _};

pub(super) fn create(
    repo: &Repo,
    revision: &str,
    draft: &Draft,
) -> Result<(String, String), &'static str> {
    if draft.prompt.trim().is_empty() {
        return Err("Enter a goal for the plan.");
    }
    let mut plan = format!("{}\n\n", draft.prompt.trim());
    let mut seen = BTreeSet::new();
    let mut policy = None;
    for (index, path) in draft.path.split(',').map(str::trim).enumerate() {
        if path.is_empty() || index >= 8 || !seen.insert(path) {
            return Err("Choose one to eight distinct tracked paths, separated by commas.");
        }
        let answer = agent::inspect(repo, revision, path).map_err(|_| STALE)?;
        if policy.as_ref().is_some_and(|id| id != &answer["policy"]) {
            return Err(STALE);
        }
        policy = Some(answer["policy"].clone());
        let _ = writeln!(
            plan,
            "{}. {path} - review the affected calls and implement the goal.",
            index + 1
        );
        let rules = answer["rules"].as_array().ok_or(INVALID)?;
        if rules.is_empty() {
            plan.push_str("   Assumption: confirm the convention with the team.\n");
        }
        for rule in rules {
            let _ = writeln!(plan, "   Follow {}.", rule["name"]);
            if let Some(places) = rule["only_in"].as_array().filter(|a| !a.is_empty()) {
                let _ = writeln!(
                    plan,
                    "   Only implement {} in {}.",
                    rule["capability"]
                        .as_str()
                        .or(rule["calls"].as_str())
                        .unwrap_or("this operation"),
                    places
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
            if let Some(to) = rule["to"].as_str().filter(|s| !s.is_empty()) {
                let from = rule["from"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("all writes");
                let _ = writeln!(
                    plan,
                    "   {from} to {to} · {}",
                    if rule["through"].is_null() {
                        "forbidden"
                    } else if rule["by"] == "value" {
                        "pass the returned value"
                    } else {
                        "required check"
                    }
                );
            }
            if !rule["through"].is_null() {
                let _ = writeln!(plan, "   Validate through {}.", rule["through"]);
            }
            for example in rule["examples"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|e| e["available"] == true)
            {
                let _ = writeln!(plan, "   Example {}", example["path"]);
            }
        }
        if answer["analysis"] != "complete" {
            plan.push_str("   Assumption: check unexamined paths manually.\n");
        }
        if plan.len() > 65536 {
            return Err(INVALID);
        }
    }
    plan.push_str("\nAssumption: confirm no additional callers need migration.\nVerify with drift check and drift check --staged. Review the diff before committing.");
    Ok((
        plan,
        policy
            .and_then(|p| p.as_str().map(str::to_owned))
            .ok_or(INVALID)?,
    ))
}

pub(super) fn run(repo: &Repo, revision: &str, draft: &Draft) -> Result<(), &'static str> {
    let (plan, policy) = create(repo, revision, draft)?;
    emit(&json!({"plan":plan,"revision":revision,"policy":policy}));
    let decision: Value = serde_json::from_str(&line()?).map_err(|_| "Plan not approved.")?;
    let approved = decision["approve"]
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 65536)
        .ok_or(INVALID)?;
    if repo.commit_of("HEAD").as_deref() != Ok(revision)
        || create(repo, revision, draft)?.1 != policy
    {
        return Err(STALE);
    }
    emit(&json!({"revision":revision,"policy":policy,"handoff":approved,"scope":draft.path}));
    Ok(())
}
