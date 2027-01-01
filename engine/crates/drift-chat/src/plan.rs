//! Local plans use committed policy evidence. They can only hand text
//! to a new review. They cannot edit a file or dispatch a command.
use super::{Draft, INVALID, STALE, emit, line};
use drift_gate::{agent, git::Repo};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fmt::Write as _};

/// The replacements a goal spells out as "from A to B", in its words.
/// Quotes round either are left off. B ends with its quote, or else at
/// " in ", a comma, or the end of a sentence.
fn replacements(goal: &str) -> Vec<(&str, &str)> {
    let unquoted = |s: &str| -> Option<(usize, usize)> {
        let close = match s.chars().next()? {
            c @ ('"' | '\'' | '`') => c,
            '\u{201c}' => '\u{201d}',
            _ => return None,
        };
        let open = s.chars().next()?.len_utf8();
        Some((open, open + s[open..].find(close)?))
    };
    let mut found = Vec::new();
    for (at, word) in goal.match_indices("from ") {
        if at > 0 && !goal[..at].ends_with(char::is_whitespace) {
            continue;
        }
        let rest = &goal[at + word.len()..];
        let Some(to) = rest.find(" to ") else {
            continue;
        };
        let old = &rest[..to];
        let old = unquoted(old).map_or(old, |(a, b)| &old[a..b]);
        let new = &rest[to + 4..];
        let new = if let Some((a, b)) = unquoted(new) {
            &new[a..b]
        } else {
            let end = [" in ", ", ", "; ", ". ", "\n"]
                .iter()
                .filter_map(|stop| new.find(stop))
                .min()
                .unwrap_or(new.len());
            new[..end].trim_end().trim_end_matches('.')
        };
        if !old.trim().is_empty() && !new.is_empty() && !old.contains('\n') {
            found.push((old, new));
        }
    }
    found
}

/// What to do in `path`: each replacement the goal spells out, at the
/// lines that hold it in `source`; or that no line was found, said.
fn step(goal: &str, source: Option<&str>) -> String {
    let mut said = Vec::new();
    for (old, new) in replacements(goal) {
        let lines: Vec<_> = source
            .unwrap_or_default()
            .lines()
            .enumerate()
            .filter(|(_, line)| line.contains(old))
            .map(|(i, _)| (i + 1).to_string())
            .collect();
        if lines.is_empty() {
            continue;
        }
        let more = if lines.len() > 8 { " and more" } else { "" };
        said.push(format!(
            "{} {}{more}: change \"{old}\" to \"{new}\".",
            if lines.len() == 1 { "line" } else { "lines" },
            lines[..lines.len().min(8)].join(", ")
        ));
    }
    if said.is_empty() {
        "make the change in the goal. This plan did not find the lines: locate them first.".into()
    } else {
        said.join(" ")
    }
}

pub(super) fn create(
    repo: &Repo,
    revision: &str,
    draft: &Draft,
) -> Result<(String, String), &'static str> {
    if draft.prompt.trim().is_empty() {
        return Err("Enter a goal for the plan.");
    }
    let mut plan = format!("{}\n\n", draft.prompt.trim());
    // The rules apart from the steps: a rule of the folder holds
    // whatever is changed, and is not itself something to do.
    let mut rules_said = String::new();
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
        let source = draft
            .include_source
            .then(|| repo.committed_file(revision, path, 256 * 1024))
            .flatten()
            .and_then(|bytes| String::from_utf8(bytes).ok());
        if draft.mode == super::Mode::Plan
            && let Some(text) = &source
        {
            draft.activity.snapshot("read", path, text);
        }
        let _ = writeln!(
            plan,
            "{}. {path} - {}",
            index + 1,
            step(&draft.prompt, source.as_deref())
        );
        let _ = writeln!(rules_said, "{path}");
        let rules = answer["rules"].as_array().ok_or(INVALID)?;
        if rules.is_empty() {
            rules_said.push_str("   Assumption: confirm the convention with the team.\n");
        }
        for rule in rules {
            let _ = writeln!(rules_said, "   Follow {}.", rule["name"]);
            if let Some(places) = rule["only_in"].as_array().filter(|a| !a.is_empty()) {
                let _ = writeln!(
                    rules_said,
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
                    rules_said,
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
                let _ = writeln!(rules_said, "   Validate through {}.", rule["through"]);
            }
            for example in rule["examples"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|e| e["available"] == true)
            {
                let _ = writeln!(rules_said, "   Example {}", example["path"]);
            }
        }
        if answer["analysis"] != "complete" {
            rules_said.push_str("   Assumption: check unexamined paths manually.\n");
        }
        if plan.len() + rules_said.len() > 65536 {
            return Err(INVALID);
        }
    }
    let _ = write!(
        plan,
        "\nConstraints from the committed rules, not steps. Each applies only if this change touches what it names:\n{rules_said}"
    );
    plan.push_str("\nAssumption: nothing else depends on what changes. Look for callers if you change a name, parameters or a return value.\nVerify with drift check and drift check --staged. Review the diff before committing.");
    Ok((
        plan,
        policy
            .and_then(|p| p.as_str().map(str::to_owned))
            .ok_or(INVALID)?,
    ))
}

pub(super) fn run(
    repo: &Repo,
    revision: &str,
    mut draft: Draft,
    project: &[drift_chat::Context],
) -> Result<(), &'static str> {
    // Local discovery can propose starting points. Approval never
    // promotes them to explicitly selected files in a later edit.
    let explicit = draft.path.clone();
    if explicit.trim().is_empty() && !project.is_empty() {
        draft.path = project
            .iter()
            .map(|f| f.path.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        draft.include_source = true;
    }
    let (mut plan, policy) = create(repo, revision, &draft)?;
    if let Some(label) = super::project::label(project) {
        let _ = write!(plan, "\n\n{label}");
    }
    emit(&json!({"plan":plan,"revision":revision,"policy":policy}));
    let decision: Value = serde_json::from_str(&line()?).map_err(|_| "Plan not approved.")?;
    let approved = decision["approve"]
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 65536)
        .ok_or(INVALID)?;
    if repo.commit_of("HEAD").as_deref() != Ok(revision)
        || create(repo, revision, &draft)?.1 != policy
    {
        return Err(STALE);
    }
    emit(&json!({"revision":revision,"policy":policy,"handoff":approved,"scope":explicit}));
    Ok(())
}
