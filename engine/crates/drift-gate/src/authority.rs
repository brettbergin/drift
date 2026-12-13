//! Authorization for changes to explicitly governed capability policies.
//! Only the old rules supply keys. A new threshold can add obligations,
//! never remove them in the change that introduces it.

use crate::owners;
use crate::seal::{self, Files, Ground, History, Seal, Trust};
use drift_flow::{Project, Requirement};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Approval {
    pub signer: String,
    pub signature: String,
}

pub(crate) struct Plan {
    pub allowed: Vec<u8>,
    pub required: usize,
    pub separate: bool,
    pub unchanged: bool,
    base: String,
    original_pin: Option<seal::Pin>,
    owners: Vec<u8>,
}

fn text(files: &Files) -> &str {
    files
        .flow
        .as_deref()
        .and_then(|f| std::str::from_utf8(f).ok())
        .unwrap_or("")
}

// Compare all policy content, including fields outside the rules that
// Project reads. A delegate may change only one existing only_in list.
fn unchanged_rest(old: &str, new: &str, except: Option<&str>) -> bool {
    let read = |source: &str| {
        let mut table = source.parse::<toml::Table>().ok()?;
        let rules = table.get_mut("require").and_then(toml::Value::as_array_mut);
        if let Some(name) = except {
            let rule = rules?
                .iter_mut()
                .find(|rule| rule.get("name").and_then(toml::Value::as_str) == Some(name))?;
            rule.as_table_mut()?.remove("only_in")?;
        } else {
            table.remove("require");
        }
        Some(table)
    };
    read(old).zip(read(new)).is_some_and(|(a, b)| a == b)
}

fn delegates<'a>(before: &'a Requirement, after: &Requirement) -> Option<&'a [String]> {
    let authority = before.authority.as_ref()?;
    let root = &before.scope.as_ref()?.root;
    let inside = |place: &String| {
        let file = place
            .split_once("::")
            .map_or(place.as_str(), |(file, _)| file);
        drift_flow::policy::valid_path(file)
            && !file.contains(['*', '?', '[', ']'])
            && file
                .strip_prefix(root)
                .is_some_and(|rest| rest.starts_with('/'))
    };
    after
        .only_in
        .iter()
        .filter(|p| !before.only_in.contains(p))
        .chain(before.only_in.iter().filter(|p| !after.only_in.contains(p)))
        .all(inside)
        .then_some(&authority.delegates)
}

pub(crate) fn plan(
    history: Option<&History>,
    sub: &Path,
    ground: &Ground,
    files: &Files,
    signing_pin: Option<&Option<seal::Pin>>,
) -> Result<Option<Plan>, String> {
    let old = match (history, ground.base.as_ref()) {
        (Some(history), Some(base)) => Files::at_commit(history, base, sub)?,
        _ => Files::default(),
    };
    let old_text = text(&old);
    let new_text = text(files);
    // Preserve legacy behavior for a malformed file being repaired.
    let governed = |s: &str| {
        s.parse::<toml::Table>()
            .ok()
            .and_then(|t| {
                t.get("require")?
                    .as_array()
                    .map(|rules| rules.iter().any(|r| r.get("authority").is_some()))
            })
            .unwrap_or(false)
    };
    if !governed(old_text) && !governed(new_text) {
        return Ok(None);
    }
    let before = Project::parse(old_text)?;
    let after = Project::parse(new_text)?;
    // Ordinary seals retain trust on first use. An authority change
    // cannot introduce the very owners who authorize it.
    let owners = match &ground.trust {
        Trust::FirstUse => Vec::new(),
        Trust::Base(keys) | Trust::Pinned(keys) => keys.clone(),
    };
    let previous = old
        .seal
        .as_deref()
        .and_then(|s| Seal::parse(&String::from_utf8_lossy(s)).ok());
    let mut plan = Plan {
        allowed: owners.clone(),
        owners,
        required: 1,
        separate: false,
        unchanged: old == *files && old.seal.is_some(),
        base: seal::hash(old.seal.as_deref()),
        original_pin: previous.as_ref().and_then(|s| s.pin.clone()),
    };
    // Creating or moving an override and changing the authority itself
    // affect the trust boundary. Apply the strongest requirements on
    // either side, including the policy that would be removed.
    let boundaries = |p: &Project| {
        p.requirements()
            .iter()
            .map(|rule| {
                (
                    rule.name.clone(),
                    (
                        rule.scope.clone(),
                        rule.capability.clone(),
                        rule.authority.clone(),
                    ),
                )
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let incoming = files
        .seal
        .as_deref()
        .and_then(|s| Seal::parse(&String::from_utf8_lossy(s)).ok())
        .and_then(|s| s.pin);
    let global = boundaries(&before) != boundaries(&after)
        || signing_pin.unwrap_or(&incoming) != &plan.original_pin
        || old.owners != files.owners
        || old.accepted != files.accepted
        || old.lock != files.lock
        || !unchanged_rest(old_text, new_text, None);
    let get = |policy: &Project, name: &str| {
        policy
            .requirements()
            .iter()
            .find(|r| r.name == name)
            .cloned()
    };
    // An owner editing a child still needs the parent's review, unless
    // this particular change was explicitly delegated by the base.
    let can_delegate = if !global
        && matches!(ground.trust, Trust::Base(_))
        && let Some(prior) = &previous
        && prior.changed(&old).is_empty()
        && before.requirements().iter().any(|r| {
            r.authority
                .as_ref()
                .is_some_and(|a| !a.delegates.is_empty())
        }) {
        let mut keys = plan.owners.clone();
        for authority in before
            .requirements()
            .iter()
            .filter_map(|rule| rule.authority.as_ref())
        {
            for key in &authority.delegates {
                keys.push(b'\n');
                keys.extend_from_slice(key.as_bytes());
            }
        }
        seal::signed_by(&keys, prior)?.is_ok()
    } else {
        false
    };
    let grant = if can_delegate {
        before.requirements().iter().find_map(|rule| {
            let next = get(&after, &rule.name)?;
            let keys = delegates(rule, &next)?;
            (!keys.is_empty()
                && rule.only_in != next.only_in
                && unchanged_rest(old_text, new_text, Some(&rule.name)))
            .then_some(keys)
        })
    } else {
        None
    };
    for (a, b) in [(&before, &after), (&after, &before)] {
        for rule in a.requirements() {
            if !global && get(b, &rule.name).as_ref() == Some(rule) {
                continue;
            }
            for parent in a.requirements() {
                let Some(auth) = &parent.authority else {
                    continue;
                };
                let inherited = grant.is_none()
                    && rule.capability == parent.capability
                    && parent
                        .scope
                        .as_ref()
                        .zip(rule.scope.as_ref())
                        .is_some_and(|(above, child)| above.governs(child));
                if parent.name == rule.name || inherited {
                    plan.required = plan.required.max(auth.approvals);
                    plan.separate |= auth.separate;
                }
            }
        }
    }
    // An unchanged seal can have been signed under any existing
    // delegation. Changed policies use only the single grant above.
    let mut allow = |keys: &[String]| {
        for key in keys {
            plan.allowed.push(b'\n');
            plan.allowed.extend_from_slice(key.as_bytes());
        }
    };
    if let Some(keys) = grant {
        allow(keys);
    } else if can_delegate && plan.unchanged {
        for rule in before.requirements() {
            if let Some(auth) = &rule.authority {
                allow(&auth.delegates);
            }
        }
    }
    Ok(Some(plan))
}

impl Plan {
    pub fn message(&self, primary: &Seal, who: &str) -> String {
        format!(
            "drift-approval 1\nparent {}\nseal {}\napprover {who}\n",
            self.base,
            seal::hash(Some(primary.written().as_bytes()))
        )
    }

    // Verify against the exact entry used to count a key. Two names
    // sharing one key and two keys sharing a name both count once.
    pub fn verify(&self, primary: &Seal, approvals: &[Approval]) -> Result<usize, String> {
        let allowed = if primary.pin == self.original_pin {
            &self.allowed
        } else {
            &self.owners
        };
        let list = String::from_utf8_lossy(allowed);
        let mut names = BTreeSet::new();
        let mut keys = BTreeSet::new();
        let mut verify = |who: &str, signature: &str, message: String| -> Result<(), String> {
            if !names.insert(who.to_owned()) {
                return Err("duplicate signing identity".into());
            }
            for line in list.lines() {
                let entries = owners::parse(line);
                let [owner] = entries.as_slice() else {
                    continue;
                };
                if owner.identity == who
                    && !who.contains(['*', '?', ',', '!'])
                    && seal::verified(line.as_bytes(), who, signature, &message)?.is_ok()
                {
                    if !keys.insert(owner.key.clone()) {
                        return Err("duplicate signing key".into());
                    }
                    return Ok(());
                }
            }
            Err(format!("invalid or out-of-scope approval by {who}"))
        };
        verify(&primary.signer, &primary.signature, primary.message())?;
        for approval in approvals {
            verify(
                &approval.signer,
                &approval.signature,
                self.message(primary, &approval.signer),
            )?;
        }
        Ok(keys.len())
    }
}

pub(crate) fn approvals(files: &Files) -> Result<Vec<Approval>, String> {
    let raw = files.seal.as_deref().ok_or("missing seal")?;
    let mut table = String::from_utf8_lossy(raw)
        .parse::<toml::Table>()
        .map_err(|e| e.to_string())?;
    let Some(rows) = table.remove("approval") else {
        return Ok(Vec::new());
    };
    let rows: Vec<Approval> = rows
        .try_into()
        .map_err(|e: toml::de::Error| e.to_string())?;
    if rows.len() >= 32 {
        return Err("too many approvals".into());
    }
    Ok(rows)
}
