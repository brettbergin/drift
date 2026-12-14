//! A read-only census for the native rule assistant. Keep the engine
//! private so even an invalid choice cannot run a mutation command.
use super::{Opened, Options, census, each, open, polled, run, word};
use crate::{agent, git::Repo, seal};
use drift_flow::{Project, policy};
use serde_json::{Value, json};
use std::fmt::Write as _;

/// An isolated snapshot of committed files. No provider sees its contents.
pub struct Discovery {
    opened: Opened,
    id: u64,
    _tree: seal::Private,
    /// Local policy summary. Never sent to the provider.
    pub overview: String,
    /// Bounded census, including uncertain sites for local review.
    pub found: Value,
    project: Project,
}

const ERROR: &str =
    "Could not inspect this commit. Check the project rules and installed language packs.";
impl Discovery {
    /// Read the current revision and resolve inherited policies for an optional path.
    ///
    /// # Errors
    /// Returns an error on invalid policy, incomplete scan or stale revision.
    pub fn read(
        repo: &Repo,
        revision: &str,
        path: &str,
        stop: impl Fn() -> bool,
    ) -> Result<Self, &'static str> {
        if repo.commit_of("HEAD").as_deref() != Ok(revision)
            || revision.len() < 12
            || !revision.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(ERROR);
        }
        let tree = seal::Private::new().map_err(|_| ERROR)?;
        let files=agent::materialize(repo,revision,tree.root(),&stop).map_err(|e|match e{
            "limit_exceeded"=>"This commit exceeds 50,000 entries or 128 MiB. Use the Capabilities view to scan the working folder.",
            _=>ERROR,
        })?;
        let inputs = seal::Files::in_folder(tree.root()).map_err(|_| ERROR)?;
        let project = Project::parse(
            std::str::from_utf8(inputs.flow.as_deref().unwrap_or_default()).map_err(|_| ERROR)?,
        )
        .map_err(|_| ERROR)?;
        let mut overview = format!(
            "Committed rules  ·  {}  ·  {} files\n",
            &revision[..12],
            files.len()
        );
        let gate = match crate::status::of(repo.root()) {
            Ok(status) if status.in_place() => "installed",
            Ok(status) if status.installed.is_none() => "off",
            Ok(_) => "needs attention",
            Err(_) => "unavailable",
        };
        let sign_off = if inputs.seal.is_some() {
            "recorded · verify in Manage Rules"
        } else {
            "none"
        };
        let _ = writeln!(overview, "Commit check  ·  {gate}\nSign-off  ·  {sign_off}");
        if let Some(owners) = inputs
            .owners
            .as_deref()
            .and_then(|b| std::str::from_utf8(b).ok())
        {
            let names = crate::owners::parse(owners)
                .into_iter()
                .take(12)
                .map(|o| o.identity)
                .collect::<Vec<_>>();
            let _ = writeln!(overview, "Policy owners  ·  {}", names.join(", "));
        }
        if !path.is_empty() && (!policy::valid_path(path) || path.chars().any(char::is_control)) {
            return Err("Choose a project-relative path.");
        }
        if !path.is_empty() {
            let _ = writeln!(overview, "Effective rules marked for {path}");
        }
        let rules = project.requirements();
        for rule in rules.iter().take(100) {
            let scope = rule.scope.as_ref().map_or_else(
                || "Repository".to_owned(),
                |s| format!("{:?} {}", s.layer, s.root),
            );
            let state = if path.is_empty() {
                ""
            } else if policy::applies(rule, rules, path) {
                "Effective  ·  "
            } else {
                "Other scope  ·  "
            };
            let _ = writeln!(overview, "\n{state}{}  ·  {scope}", rule.name);
            if !rule.only_in.is_empty() {
                let _ = writeln!(
                    overview,
                    "{} allowed in {}",
                    rule.capability
                        .as_ref()
                        .or(rule.calls.as_ref())
                        .map_or("Calls", String::as_str),
                    rule.only_in.join(", ")
                );
            } else {
                let _ = writeln!(
                    overview,
                    "{} to {} · {}",
                    if rule.from.is_empty() {
                        "All writes"
                    } else {
                        &rule.from
                    },
                    rule.to,
                    rule.through.as_ref().map_or_else(
                        || "no path allowed".to_owned(),
                        |m| format!("through {m} ({:?})", rule.by)
                    )
                );
            }
            if let Some(a) = &rule.authority {
                let _ = writeln!(
                    overview,
                    "{:?} · {} approval(s) · {} delegate(s){}",
                    a.mode,
                    a.approvals,
                    a.delegates.len(),
                    if a.separate {
                        " · separate policy changes"
                    } else {
                        ""
                    }
                );
            }
            if overview.len() > 16384 {
                return Err(
                    "This rule set is too large to summarize. Open Rules for the complete list.",
                );
            }
        }
        if rules.is_empty() {
            overview.push_str("No project rules yet. Choose a standard to get started.\n");
        }
        if rules.len() > 100 {
            overview.push_str("Showing the first 100 rules.\n");
        }
        if !path.is_empty() {
            let caps = rules
                .iter()
                .filter_map(|r| r.capability.as_deref())
                .collect::<std::collections::BTreeSet<_>>();
            for cap in caps.into_iter().take(100) {
                let chain = policy::chain(rules, cap, path);
                if chain.len() > 1 {
                    let _ = writeln!(
                        overview,
                        "{cap} inheritance  ·  {}",
                        chain
                            .iter()
                            .map(|r| r.name.as_str())
                            .collect::<Vec<_>>()
                            .join(" → ")
                    );
                }
            }
        }
        let log = repo
            .git(&[
                "--no-replace-objects",
                "log",
                "-8",
                "--format=%h  %as  %s",
                revision,
                "--",
                ".drift/flow.toml",
                ".drift/accepted.toml",
                ".drift/owners",
                ".drift/seal",
                ".drift/effects.lock",
            ])
            .unwrap_or_default();
        if !log.is_empty() {
            let _ = writeln!(
                overview,
                "\nRecent policy changes\n{}",
                log.chars().take(2200).collect::<String>()
            );
        }
        if stop() || overview.len() > 32768 {
            return Err(ERROR);
        }
        let mut opened = open(&Options {
            path: Some(tree.root().to_path_buf()),
            ..Options::default()
        })
        .map_err(|_| ERROR)?;
        let id = census(&mut opened, None).map_err(|_| ERROR)?;
        let found = polled(&mut opened.engine, id, None, false).map_err(|_| ERROR)?;
        if !each(&found["problems"]).is_empty()
            || found["cancelled"] == true
            || found["truncated"] == true
            || stop()
            || repo.commit_of("HEAD").as_deref() != Ok(revision)
        {
            return Err(ERROR);
        }
        Ok(Self {
            opened,
            id,
            _tree: tree,
            found,
            overview,
            project,
        })
    }

    /// New standards only. Changes to existing rules belong in the console.
    #[must_use]
    pub fn held(&self, name: &str) -> bool {
        self.project
            .requirements()
            .iter()
            .any(|rule| rule.capability.as_deref() == Some(name))
    }

    /// Simulate one known implementation. Never run promotion from chat.
    ///
    /// # Errors
    /// A guessed, ambiguous or previously enforced standard cannot be adopted.
    pub fn simulate(&mut self, cap: &str, place: &str) -> Result<Value, &'static str> {
        let err = "Choose a confirmed implementation of a new standard. Manage existing rules in the console.";
        if self.held(cap)
            || !each(&self.found["capabilities"]).iter().any(|c| {
                word(&c["name"]) == cap
                    && each(&c["sanctioned"]).is_empty()
                    && each(&c["groups"])
                        .iter()
                        .flat_map(|g| each(&g["ways"]))
                        .any(|w| w["sure"] == true && w["place"] == place)
            })
        {
            return Err(err);
        }
        let result = run(
            &mut self.opened.engine,
            "flow.capabilities_propose",
            json!({"capabilities":self.id,"capability":cap,"sanctioned":[place]}),
        )
        .map_err(|_| err)?;
        if !result["already"].is_null()
            || !each(&result["problems"]).is_empty()
            || each(&result["edits"]).iter().any(|e| !e["was"].is_null())
            || word(&result["written"]).is_empty()
        {
            return Err(err);
        }
        Ok(result)
    }
}
