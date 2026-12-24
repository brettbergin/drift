//! A keyboard-driven Flow console. Every write carries the version
//! loaded when the user opened this folder's console.
use super::*;
use drift_shell::flow_console::{self as flow, Config, Section};
#[derive(Clone)]
pub enum OptionRow {
    Section(Section),
    Rule(String, Option<usize>),
    Assertion(Option<usize>, bool),
    Places(usize),
    Hold(String),
    Definition(Option<usize>),
    Policy(&'static str),
    Scan,
    Ways,
    Adopt(String, String),
    Findings,
    Exception(Value, bool),
    Explain(String),
    Change(Value),
    Field(&'static str),
    Preview,
    Save,
    Refresh,
    Check,
    Trace,
}
pub struct RulesConsole {
    workspace: u64,
    config: Config,
    raw: Value,
    pub section: Section,
    pub actions: Vec<(String, String, OptionRow)>,
    draft: Value,
}
impl RulesConsole {
    pub fn open(e: &mut Editor) -> Answer<Self> {
        let workspace = e.workspace.ok_or("Choose a project first.")?;
        let raw = e.run("flow.config", json!({"workspace":workspace}))?;
        let config = serde_json::from_value(raw.clone()).map_err(|err| err.to_string())?;
        Ok(Self {
            workspace,
            config,
            raw,
            section: Section::Overview,
            actions: vec![],
            draft: Value::Null,
        })
    }
    fn check(&self, e: &Editor) -> Answer {
        if Some(self.workspace) != e.workspace {
            return Err("The project changed. Open Flow Console again.".into());
        }
        Ok(())
    }
    pub fn list(&mut self, section: Section) -> Vec<(String, String)> {
        use OptionRow as A;
        self.section = section;
        self.draft = Value::Null;
        let c = &self.config;
        let rows = &mut self.actions;
        rows.clear();
        if section != Section::Overview {
            rows.push((
                "Back to Overview".into(),
                "Flow Console".into(),
                A::Section(Section::Overview),
            ));
        }
        match section {
            Section::Overview => {
                rows.push(("Find the ways".into(), "Scan project".into(), A::Scan));
                rows.push((
                    "Adopt a way".into(),
                    "Review completed scan".into(),
                    A::Ways,
                ));
                rows.push((
                    "Review exceptions".into(),
                    "Latest architecture check".into(),
                    A::Findings,
                ));
                for group in Section::ALL.into_iter().skip(1) {
                    rows.push((
                        group.title().into(),
                        flow::count(c, group, None),
                        A::Section(group),
                    ));
                }
                rows.push((
                    "Check architecture rules".into(),
                    "Run check".into(),
                    A::Check,
                ));
                rows.push((
                    "Trace possible paths".into(),
                    "Run analysis".into(),
                    A::Trace,
                ));
                rows.push(("Reload from disk".into(), c.path.clone(), A::Refresh));
                for issue in c
                    .problem
                    .iter()
                    .chain(c.problems.iter())
                    .chain(c.reviews.problem.iter())
                {
                    rows.push((
                        issue.clone(),
                        "Configuration warning".into(),
                        A::Explain(issue.clone()),
                    ));
                }
            }
            Section::Rules => {
                for what in ["source", "sink", "mark"] {
                    rows.push((
                        format!("Add {what}"),
                        "Project".into(),
                        A::Rule(what.into(), None),
                    ));
                }
                for (i, r) in c.rules.iter().enumerate() {
                    let origin = r.language.as_deref().unwrap_or("All languages");
                    let status = if r.overridden {
                        "Overridden"
                    } else if r.on {
                        "On"
                    } else {
                        "Off"
                    };
                    let action = if r.capability.is_some() || r.overridden {
                        A::Explain(r.detail())
                    } else {
                        A::Rule(r.what.clone(), Some(i))
                    };
                    rows.push((
                        format!("{} · {} · {}", r.name, r.what, origin),
                        format!("{status} · {}", r.from),
                        action,
                    ));
                }
                for name in c.stray_disabled() {
                    rows.push((
                        format!("Remove unused exclusion · {name}"),
                        "Disabled".into(),
                        A::Change(flow::switch(&name, true)),
                    ));
                }
            }
            Section::Requirements => {
                rows.push((
                    "Add path rule".into(),
                    "From, to, through".into(),
                    A::Assertion(None, false),
                ));
                rows.push((
                    "Restrict calls to files".into(),
                    "Calls, only in".into(),
                    A::Assertion(None, true),
                ));
                rows.push((
                    "Require a capability".into(),
                    "Restrict where effects occur".into(),
                    A::Hold(String::new()),
                ));
                for (i, r) in c.requirements.iter().enumerate() {
                    rows.push((
                        r.name.clone(),
                        r.sentence(),
                        A::Assertion(Some(i), r.calls.is_some()),
                    ));
                }
            }
            Section::Capabilities => {
                rows.push((
                    "Define capability".into(),
                    "Project".into(),
                    A::Definition(None),
                ));
                for (i, item) in c.capabilities.iter().enumerate() {
                    rows.push((item.name.clone(), item.title.clone(), A::Places(i)));
                }
            }
            Section::Reviews => {
                for r in &c.reviews.paths {
                    rows.push((
                        r.title.clone(),
                        r.verdict.clone(),
                        A::Explain(format!(
                            "{}\n{}\n\n{}\n\n{}",
                            r.title, r.verdict, r.note, r.fingerprint
                        )),
                    ));
                }
            }
            Section::Look => {
                if self.raw["policy_version"].is_null() {
                    rows.push((
                        "Enable policy version 1".into(),
                        "Review inheritance for all rules".into(),
                        A::Change(json!({"op":"version_policy"})),
                    ));
                }
                rows.push((
                    "Package imports".into(),
                    word(&self.raw["imports"]).into(),
                    A::Policy("imports"),
                ));
                rows.push((
                    "Add project ignore pattern".into(),
                    "Glob or !glob".into(),
                    A::Policy("ignore"),
                ));
                let block = self.raw["unrecorded"] != true;
                rows.push((
                    if block {
                        "Block unrecorded packages"
                    } else {
                        "Allow unrecorded packages"
                    }
                    .into(),
                    "Package policy".into(),
                    A::Change(json!({"op":"unrecorded","block":block})),
                ));
                for key in ["unread", "unsupported", "truncated"] {
                    for block in [true, false] {
                        rows.push((
                            format!("{} {key} files", if block { "Block" } else { "Allow" }),
                            "Check policy".into(),
                            A::Change(json!({"op":"check","key":key,"block":block})),
                        ));
                    }
                }
                rows.push((
                    "Include test files".into(),
                    c.tests.to_string(),
                    A::Change(flow::tests(!c.tests)),
                ));
                rows.push((
                    "Ask servers about calls".into(),
                    c.servers.to_string(),
                    A::Change(flow::servers(!c.servers)),
                ));
                for (key, title, desc) in flow::BOUNDS {
                    rows.push((
                        format!("{title} · {desc}"),
                        c.look.get(key).to_string(),
                        A::Field(key),
                    ));
                    if c.look_set.contains_key(key) {
                        rows.push((
                            format!("Reset {title}"),
                            c.usual.get(key).to_string(),
                            A::Change(flow::look(key, None)),
                        ));
                    }
                }
            }
        }
        rows.iter()
            .map(|(label, detail, _)| (label.clone(), detail.clone()))
            .collect()
    }
    fn fields(&mut self, keys: &[&'static str]) {
        self.actions.clear();
        self.actions.push((
            format!("Back to {}", self.section.title()),
            "Discard draft".into(),
            OptionRow::Section(self.section),
        ));
        for &key in keys {
            self.actions.push((
                key.replace('_', " "),
                self.display(key),
                OptionRow::Field(key),
            ));
        }
    }
    fn object_key(&self) -> &'static str {
        match word(&self.draft["op"]) {
            "put" => "rule",
            "require" => "requirement",
            "capability" => "capability",
            _ => "places",
        }
    }
    fn display(&self, key: &str) -> String {
        let value = if matches!(key, "hold" | "path" | "why" | "by_user" | "chosen") {
            &self.draft[key]
        } else if let Some(part) = key.strip_prefix("defined_") {
            &self.draft["rule"]["defined"][part]
        } else if matches!(key, "mode" | "approvals" | "separate" | "delegates") {
            &self.draft["requirement"]["authority"][key]
        } else if key == "places" {
            &self.draft["places"]
        } else {
            &self.draft[self.object_key()][key]
        };
        match value {
            Value::String(s) => s.clone(),
            Value::Array(items) => items.iter().map(word).collect::<Vec<_>>().join(", "),
            Value::Null => String::new(),
            other => other.to_string(),
        }
    }
    pub fn edit_rule(&mut self, what: &str, index: Option<usize>) -> Answer {
        let prior = index.and_then(|i| self.config.rules.get(i)).cloned();
        let entry = prior.as_ref().map(|r| r.entry()).unwrap_or_else(
            || json!({"name":flow::new_name(&self.config,what),"kind":"","symbols":[]}),
        );
        let original = prior
            .as_ref()
            .filter(|r| r.is_folders())
            .map(|r| r.name.as_str());
        self.draft = flow::put(what, entry, original);
        self.section = Section::Rules;
        let mut keys = vec!["name", "kind", "language", "framework", "symbols", "query"];
        keys.extend(["defined_file", "defined_line"]);
        if what == "sink" {
            keys.extend(["argument", "builds"]);
        }
        self.fields(&keys);
        self.actions.push((
            "Try against project".into(),
            "Read only".into(),
            OptionRow::Preview,
        ));
        let label = if prior.is_some() && original.is_none() {
            "Override pack rule"
        } else {
            "Save project rule"
        };
        self.actions
            .push((label.into(), "Review changes".into(), OptionRow::Save));
        if let Some(r) = prior {
            self.actions.push((
                if r.on { "Disable rule" } else { "Enable rule" }.into(),
                r.name.clone(),
                OptionRow::Change(flow::switch(&r.name, !r.on)),
            ));
            if r.is_folders() {
                self.actions.push((
                    "Remove project rule".into(),
                    r.name.clone(),
                    OptionRow::Change(flow::remove(what, &r.name)),
                ));
            }
        }
        Ok(())
    }
    pub fn assertion(&mut self, index: Option<usize>, calls: bool) {
        self.section = Section::Requirements;
        let source = index.and_then(|i| self.config.requirements.get(i)).cloned();
        let old = source.as_ref();
        let name = old.map(|r| r.name.clone());
        self.draft = if let Some(r) = old {
            if let Some(cap) = &r.capability {
                self.draft = json!({"op":"require","was":r.name,"requirement":{"name":r.name,"capability":cap,"only_in":r.only_in,"message":r.message,"no_unrecorded":r.no_unrecorded}});
                if let Some(raw) = index.and_then(|i| self.raw["requirements"].get(i)) {
                    for key in ["scope", "root", "authority", "sealed"] {
                        if !raw[key].is_null() && raw[key] != "" {
                            self.draft["requirement"][key] = raw[key].clone();
                        }
                    }
                }
                self.hold_fields();
                self.actions.push((
                    "Remove rule".into(),
                    r.name.clone(),
                    OptionRow::Change(flow::unrequire(&r.name)),
                ));
                return;
            }
            let mut edit = r.edit(None);
            edit["was"] = json!(r.name);
            if let Some(i) = index
                && self.raw["requirements"][i]["secure"] == true
            {
                edit["requirement"]["secure"] = json!(true);
            }
            edit
        } else {
            json!({"op":"require","requirement":{"name":flow::new_requirement_name(&self.config)}})
        };
        self.fields(if calls {
            &["name", "calls", "only_in", "message"]
        } else if self.raw["policy_version"] == 1 {
            &["name", "from", "to", "through", "by", "secure", "message"]
        } else {
            &["name", "from", "to", "through", "by", "message"]
        });
        self.actions
            .push(("Save rule".into(), "Review changes".into(), OptionRow::Save));
        if let Some(name) = name {
            self.actions.push((
                "Remove rule".into(),
                name.clone(),
                OptionRow::Change(flow::unrequire(&name)),
            ));
        }
    }
    pub fn places(&mut self, index: usize) {
        let c = &self.config.capabilities[index];
        let about = format!(
            "{}\n\n{}\n\nEffects\n{}",
            c.title,
            c.does,
            c.effects.join("\n")
        );
        self.draft = json!({"op":"sanction","capability":c.name,"places":c.sanctioned});
        let name = c.name.clone();
        self.fields(&["places"]);
        self.actions.push((
            "Require this capability".into(),
            name.clone(),
            OptionRow::Hold(name),
        ));
        self.actions.push((
            "Edit definition".into(),
            "Project override".into(),
            OptionRow::Definition(Some(index)),
        ));
        self.actions.push((
            "View capability".into(),
            word(&self.draft["capability"]).into(),
            OptionRow::Explain(about),
        ));
        self.actions.push((
            "Save sanctioned places".into(),
            "Review changes".into(),
            OptionRow::Save,
        ));
    }
    pub fn field(&mut self, key: &str, input: &str) -> Answer {
        let index = self
            .actions
            .iter()
            .position(|(_, _, a)| matches!(a,OptionRow::Field(k) if *k==key))
            .ok_or("No such field.")?;
        let input = input.trim();
        if matches!(
            key,
            "only_in" | "places" | "functions" | "sanctioned" | "chosen"
        ) && input
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .any(|p| !drift_shell::assertions::place_is_right(p))
        {
            return Err("Use a file, a glob or file::function.".into());
        }
        let value = match key {
            "scope"
                if !matches!(
                    input,
                    "organization" | "repository" | "module" | "directory"
                ) =>
            {
                return Err("Choose organization, repository, module or directory.".into());
            }
            "mode" if !matches!(input, "mandatory" | "overridable" | "delegable") => {
                return Err("Choose mandatory, overridable or delegable.".into());
            }
            "approvals" => json!(
                input
                    .parse::<u32>()
                    .ok()
                    .filter(|n| (1..=32).contains(n))
                    .ok_or("Use 1 to 32 approvals.")?
            ),
            "defined_line" if !input.is_empty() => json!(
                input
                    .parse::<u32>()
                    .map_err(|_| "Use a zero-based line number.")?
            ),
            "hold" if !matches!(input, "allow" | "recorded" | "places") => {
                return Err("Use allow, recorded or places.".into());
            }
            "delegates" | "symbols" | "only_in" | "places" | "chosen" | "effects" | "except"
            | "functions" | "sanctioned" | "packages" | "claims" | "words" | "dismissed"
            | "dismissed_packages" => json!(
                input
                    .split(',')
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .collect::<Vec<_>>()
            ),
            "secure" | "separate" | "quiet" | "no_unrecorded" | "builds" => {
                json!(input.parse::<bool>().map_err(|_| "Enter true or false.")?)
            }
            "weight" | "argument" if !input.is_empty() => json!(
                input
                    .parse::<u64>()
                    .map_err(|_| "Enter a nonnegative argument index.")?
            ),
            "by" if !matches!(input, "" | "call" | "value") => {
                return Err("Use call or value.".into());
            }
            "path" | "why" | "by_user" | "capability" | "name" | "kind" | "calls" | "to"
                if input.is_empty() =>
            {
                return Err(format!("{key} is required."));
            }
            _ if input.is_empty() => Value::Null,
            _ => json!(input),
        };
        if matches!(key, "path" | "hold" | "why" | "by_user" | "chosen") {
            self.draft[key] = value;
        } else if let Some(part) = key.strip_prefix("defined_") {
            if value.is_null() {
                self.draft["rule"]
                    .as_object_mut()
                    .unwrap()
                    .remove("defined");
            } else {
                self.draft["rule"]["defined"][part] = value;
            }
        } else if matches!(key, "mode" | "approvals" | "separate" | "delegates") {
            let auth = &mut self.draft["requirement"]["authority"];
            if auth.is_null() {
                *auth = json!({"mode":"mandatory","approvals":1,"separate":false,"delegates":[]});
            }
            auth[key] = value;
        } else if self.section == Section::Look {
            let n = input.parse::<u64>().map_err(|_| "Use a number.")?;
            if !(flow::Bounds::least(key)..=self.config.most.get(key)).contains(&n) {
                return Err("Outside the supported range.".into());
            }
            self.draft = flow::look(key, Some(n));
        } else if key == "places" {
            self.draft["places"] = value;
        } else {
            let object = self.object_key();
            if value.is_null() {
                self.draft[object].as_object_mut().unwrap().remove(key);
            } else {
                self.draft[object][key] = value;
            }
        }
        self.actions[index].1 = input.into();
        for i in 0..self.actions.len() {
            if let OptionRow::Field(k) = self.actions[i].2
                && self.section != Section::Look
            {
                self.actions[i].1 = self.display(k);
            }
        }
        Ok(())
    }
    pub fn preview(&self, e: &mut Editor) -> Answer<usize> {
        self.check(e)?;
        let rule = &self.draft["rule"];
        let language = rule["language"]
            .as_str()
            .ok_or("Choose a language first, such as python.")?;
        let mut args = json!({"workspace":self.workspace,"as":self.draft["as"],"language":language,"query":rule["query"]});
        if let Some(symbols) = rule["symbols"].as_array() {
            args["symbols"] = json!(symbols);
        }
        let result = e.run("flow.config_try", args)?;
        if let Some(problem) = result["problem"].as_str() {
            return Err(problem.into());
        }
        let rows = items(&result["places"])
            .iter()
            .map(|p| {
                let (path, line) = (word(&p["file"]), num(&p["line"]));
                Row::new(word(&p["text"]), format!("{path} · {}", line + 1)).at(
                    e.root.join(path),
                    line,
                    num(&p["column"]),
                )
            })
            .collect::<Vec<_>>();
        let n = rows.len();
        e.panel(
            format!(
                "Rule preview · {n}{}",
                if result["truncated"] == true {
                    " · Partial"
                } else {
                    ""
                }
            ),
            rows,
        );
        Ok(n)
    }
    pub fn proposal(&self) -> Answer<String> {
        if let Some(why) = &self.config.problem {
            return Err(why.clone());
        }
        if self.draft["op"] == "adopt" {
            return Ok(format!(
                "{}\n\n{}\n\n{} existing violations. No exceptions will be granted.\n{}",
                word(&self.draft["summary"]),
                word(&self.draft["written"]),
                items(&self.draft["breaks"]).len(),
                items(&self.draft["breaks"])
                    .iter()
                    .take(12)
                    .map(word)
                    .collect::<Vec<_>>()
                    .join("\n")
            ));
        }
        serde_json::to_string_pretty(&self.draft).map_err(|e| e.to_string())
    }
    pub fn select_change(&mut self, change: Value) -> Value {
        std::mem::replace(&mut self.draft, change)
    }
    pub fn apply(&self, e: &mut Editor) -> Answer {
        self.check(e)?;
        self.proposal()?;
        let dirty = e.tabs.iter().any(|t| {
            t.dirty
                && t.path
                    .as_ref()
                    .is_some_and(|p| p.starts_with(e.root.join(".drift")))
        });
        if dirty {
            return Err("Save open project policy files before applying changes.".into());
        }
        let op = word(&self.draft["op"]);
        if op == "require" {
            let r = &self.draft["requirement"];
            if self
                .config
                .requirements
                .iter()
                .any(|old| r["name"] == old.name && self.draft["was"] != old.name)
            {
                return Err("That rule name is already in use.".into());
            }
            if r["capability"].is_string() {
                if items(&r["only_in"]).is_empty() || word(&r["capability"]).is_empty() {
                    return Err("Choose a capability and at least one place.".into());
                }
            } else {
                let req: flow::Requirement =
                    serde_json::from_value(r.clone()).map_err(|e| e.to_string())?;
                let errors = drift_shell::assertions::Draft::of(&req)
                    .problems(&self.config, self.draft["was"].as_str());
                if !errors.is_empty() {
                    return Err(errors.join("\n"));
                }
            }
        }
        if op == "capability"
            && items(&self.raw["capability_entries"]).iter().any(|c| {
                c["name"] == self.draft["capability"]["name"] && c["name"] != self.draft["was"]
            })
        {
            return Err("Edit the existing capability instead.".into());
        }
        if op == "adopt" {
            e.run("flow.config_edit",json!({"workspace":self.workspace,"version":self.config.version,"edits":self.draft["edits"]}))?;
            return e.flow_config();
        }
        if matches!(op, "accept" | "unaccept") {
            if e.run("flow.config", json!({"workspace":self.workspace}))?["version"]
                != self.config.version
            {
                return Err("Run the architecture check again.".into());
            }
            let b = &self.draft["finding"];
            if op == "accept" {
                let why = word(&self.draft["why"]);
                let who = word(&self.draft["by_user"]);
                if why.is_empty() || who.is_empty() {
                    return Err("Add a reason and reviewer for this exception.".into());
                }
                e.run(
                    "flow.accept",
                    drift_shell::assertions::accept_args(self.workspace, vec![b.clone()], why, who),
                )?;
            } else {
                e.run(
                    "flow.unaccept",
                    json!({"workspace":self.workspace,"fingerprints":[b["fingerprint"]]}),
                )?;
            }
            return e.analyze(true);
        }
        let mut edit = self.draft.clone();
        if op == "require"
            && let Some(old) = items(&self.raw["requirements"])
                .iter()
                .find(|r| r["name"] == edit["was"])
        {
            let entry = &mut edit["requirement"];
            if entry["scope"] == old["scope"] && word(&entry["root"]) == word(&old["root"]) {
                entry.as_object_mut().unwrap().remove("scope");
                entry.as_object_mut().unwrap().remove("root");
            }
            for key in ["authority", "sealed", "secure"] {
                if entry[key] == old[key] {
                    entry.as_object_mut().unwrap().remove(key);
                }
            }
        }
        e.flow_change(&self.config.version, &edit)
    }
}

impl RulesConsole {
    fn save_row(&mut self, label: &str) {
        self.actions
            .push((label.into(), "Review changes".into(), OptionRow::Save));
    }
    pub fn new_hold(&mut self, name: &str) {
        self.section = Section::Requirements;
        let places = self
            .config
            .capabilities
            .iter()
            .find(|c| c.name == name)
            .map(|c| c.sanctioned.clone())
            .unwrap_or_default();
        self.draft = json!({"op":"require","requirement":{"name":flow::new_requirement_name(&self.config),"capability":name,"only_in":places,"no_unrecorded":false}});
        self.hold_fields();
    }
    fn hold_fields(&mut self) {
        let mut keys = vec!["name", "capability", "only_in", "no_unrecorded", "message"];
        if self.raw["policy_version"] == 1 {
            keys.extend([
                "scope",
                "root",
                "mode",
                "approvals",
                "separate",
                "delegates",
            ]);
        }
        self.fields(&keys);
        if let Some(places) = self.draft["requirement"]["sealed"].as_array() {
            self.actions.push((
                "Sealed places".into(),
                "Existing fingerprints preserved".into(),
                OptionRow::Explain(places.iter().map(word).collect::<Vec<_>>().join("\n")),
            ));
        }
        self.save_row("Save capability rule");
    }
    pub fn definition(&mut self, index: Option<usize>) -> Answer {
        let name = index
            .and_then(|i| self.config.capabilities.get(i))
            .map(|c| c.name.clone())
            .unwrap_or_default();
        let existing = items(&self.raw["capability_entries"])
            .iter()
            .find(|c| c["name"] == name);
        let entry = existing.cloned().unwrap_or_else(|| json!({"name":name}));
        let had = existing.is_some();
        self.section = Section::Capabilities;
        self.draft = json!({"op":"capability","capability":entry});
        if had {
            self.draft["was"] = json!(name);
        }
        self.fields(&[
            "name",
            "title",
            "does",
            "effects",
            "except",
            "functions",
            "sanctioned",
            "quiet",
            "weight",
            "packages",
            "claims",
            "words",
            "dismissed",
            "dismissed_packages",
        ]);
        self.save_row("Save capability definition");
        if had {
            self.actions.push((
                "Remove project definition".into(),
                name.clone(),
                OptionRow::Change(json!({"op":"uncapability","name":name})),
            ));
        }
        Ok(())
    }
    pub fn policy(&mut self, op: &str) {
        self.section = Section::Look;
        self.draft = json!({"op":op});
        if op == "imports" {
            self.draft["hold"] = self.raw["imports"].clone();
            self.fields(&["hold"]);
        } else {
            self.fields(&["path"]);
        }
        self.save_row("Save policy");
    }
    pub fn ways(&mut self, e: &Editor) -> Answer {
        let (_, _, _, census) = e
            .work
            .ways
            .as_ref()
            .filter(|(w, v, _, _)| *w == self.workspace && *v == self.config.version)
            .ok_or("Run Find the Ways on the current rules first.")?;
        self.section = Section::Overview;
        self.fields(&[]);
        for family in &census.families {
            for way in &family.ways {
                self.actions.push((
                    format!("{} · {}", family.heading(), way.title()),
                    format!("{} · {}", way.place, way.detail()),
                    OptionRow::Adopt(family.kind.clone(), way.place.clone()),
                ));
            }
        }
        if self.actions.len() == 1 {
            return Err("No candidate ways were found.".into());
        }
        Ok(())
    }
    pub fn choose_way(&mut self, kind: &str, place: &str) {
        self.draft = json!({"op":"choose","kind":kind,"chosen":[place]});
        self.fields(&["chosen"]);
        self.save_row("Preview rule and current violations");
    }
    pub fn pending_choice(&self) -> Option<Value> {
        (self.draft["op"] == "choose").then(|| self.draft.clone())
    }
    pub fn prepare(&mut self, e: &mut Editor) -> Answer {
        if self.draft["op"] == "choose" {
            let kind = word(&self.draft["kind"]).to_string();
            let places = items(&self.draft["chosen"])
                .iter()
                .map(|v| word(v).to_string())
                .collect::<Vec<_>>();
            self.adopt(e, &kind, &places)?;
        }
        Ok(())
    }
    pub fn adopt(&mut self, e: &mut Editor, kind: &str, places: &[String]) -> Answer {
        self.check(e)?;
        let (_, _, id, _) = e
            .work
            .ways
            .as_ref()
            .filter(|(w, v, _, _)| *w == self.workspace && *v == self.config.version)
            .ok_or("Run Find the Ways again.")?;
        let p: drift_shell::assertions::Proposal = serde_json::from_value(e.run(
            "flow.census_propose",
            json!({"census":id,"kind":kind,"places":places}),
        )?)
        .map_err(|e| e.to_string())?;
        let details = p.confirm();
        if !details.can_write {
            return Err(details.body);
        }
        self.draft = json!({"op":"adopt","summary":details.body,"written":details.written,"breaks":details.breaks,"edits":p.edits});
        Ok(())
    }
    pub fn findings(&mut self, e: &Editor) -> Answer {
        let (_, _, report) = e
            .work
            .findings
            .as_ref()
            .filter(|(w, v, _)| *w == self.workspace && *v == self.config.version)
            .ok_or("Run an architecture check on the current rules first.")?;
        self.fields(&[]);
        for b in &report.broken {
            if let Some(id) = b.fingerprint()
                && !b.uncertain
            {
                let at = format!("{}:{}", b.file, b.at.line + 1);
                let entry = json!({"fingerprint":id,"requirement":b.requirement,"where":at});
                self.actions.push((
                    format!(
                        "{} · {}",
                        if b.accepted {
                            "Revoke"
                        } else {
                            "Allow exception"
                        },
                        b.requirement
                    ),
                    at,
                    OptionRow::Exception(entry, b.accepted),
                ));
            }
        }
        if self.actions.len() == 1 {
            return Err("No eligible findings in the last check.".into());
        }
        Ok(())
    }
    pub fn exception(&mut self, finding: Value, revoke: bool) {
        self.draft = json!({"op":if revoke{"unaccept"}else{"accept"},"finding":finding,"by_user":std::env::var("USERNAME").or_else(|_|std::env::var("USER")).unwrap_or_default()});
        self.fields(if revoke { &[] } else { &["why", "by_user"] });
        self.save_row(if revoke {
            "Revoke exception"
        } else {
            "Allow this exception"
        });
    }
    pub fn target(&self) -> &'static str {
        if matches!(word(&self.draft["op"]), "accept" | "unaccept") {
            ".drift/accepted.toml"
        } else {
            ".drift/flow.toml"
        }
    }
}
impl Editor {
    pub fn find_ways(&mut self) -> Answer {
        self.start("census", "flow.census_start", "census", json!({}))
    }
    pub(super) fn poll_ways(&mut self, id: u64) -> Answer<bool> {
        let census: drift_shell::assertions::Census =
            serde_json::from_value(self.run("flow.census_poll", json!({"census":id}))?)
                .map_err(|e| e.to_string())?;
        let mut rows = vec![];
        for family in &census.families {
            rows.push(Row::new(family.heading(), family.summary()));
            for way in &family.ways {
                let mut row = Row::new(way.title(), way.detail());
                if let Some((file, at)) = way.jump() {
                    row = row.at(self.root.join(file), at.line, at.column);
                }
                rows.push(row);
            }
        }
        for msg in &census.problems {
            rows.push(Row::new(msg, "Scan warning"));
        }
        self.panel(census.said(), rows);
        if census.working() {
            return Ok(false);
        }
        if !census.cancelled
            && let Some((workspace, version)) = self.work.scan.take()
        {
            self.work.ways = Some((workspace, version, id, census));
            self.notice = "Use Adopt a Way to review a rule".into();
        }
        Ok(true)
    }
}
