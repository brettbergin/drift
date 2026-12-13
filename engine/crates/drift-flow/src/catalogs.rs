//! Every pack's catalog together.

use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;

use drift_syntax::Packs;

use crate::{Catalog, Constants, Effects, Project, Rule};

/// Every pack's catalog, each made whole: what it inherits is in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalogs {
    /// For each pack that has one, its catalog and its family.
    whole: BTreeMap<String, (Catalog, String)>,
    /// The constants of algorithms and wire protocols, the same for
    /// every language (`packs/constants.toml`).
    constants: Arc<Constants>,
}

/// `base`, which is whole, with `own` over it: `own`'s word for what a
/// function, a call and an import are where it has one, and its rules after
/// `base`'s, each taking the place of one of the same name. Its doors
/// are `base`'s and then its own.
fn over(base: &Catalog, own: &Catalog) -> Catalog {
    let rules = |base: &[Rule], own: &[Rule]| {
        let mut rules = base.to_vec();
        for rule in own {
            rules.retain(|theirs| theirs.name != rule.name);
            rules.push(rule.clone());
        }
        rules
    };
    Catalog {
        inherits: None,
        coverage: own.coverage.clone().or_else(|| base.coverage.clone()),
        functions: own.functions.clone().or_else(|| base.functions.clone()),
        calls: own.calls.clone().or_else(|| base.calls.clone()),
        imports: own.imports.clone().or_else(|| base.imports.clone()),
        builtins: {
            let mut builtins = base.builtins.clone();
            builtins.extend(
                own.builtins
                    .iter()
                    .filter(|name| !base.builtins.contains(name))
                    .cloned(),
            );
            builtins
        },
        uses: own.uses.clone().or_else(|| base.uses.clone()),
        spaces: own.spaces.clone().or_else(|| base.spaces.clone()),
        globals: if own.globals.is_empty() {
            base.globals.clone()
        } else {
            own.globals.clone()
        },
        literals: own.literals.clone().or_else(|| base.literals.clone()),
        effects: {
            let mut doors = base.effects.clone();
            doors.extend(
                own.effects
                    .iter()
                    .filter(|door| !base.effects.contains(door))
                    .cloned(),
            );
            doors
        },
        loaders: {
            let mut loaders = base.loaders.clone();
            loaders.extend(
                own.loaders
                    .iter()
                    .filter(|loader| !base.loaders.contains(loader))
                    .cloned(),
            );
            loaders
        },
        sources: rules(&base.sources, &own.sources),
        sinks: rules(&base.sinks, &own.sinks),
        marks: rules(&base.marks, &own.marks),
    }
}

impl Catalogs {
    /// Reads the `flow.toml` of each of `packs` that has one, and says
    /// what was wrong with any that could not be used.
    #[must_use]
    pub fn load(packs: &Packs) -> (Self, Vec<String>) {
        let mut raw = BTreeMap::new();
        let mut problems = Vec::new();
        for name in packs.names() {
            let Some(pack) = packs.pack(name) else {
                continue;
            };
            let Ok(text) = fs::read_to_string(pack.root.join("flow.toml")) else {
                continue;
            };
            match Catalog::parse(&text) {
                Ok(mut catalog) => {
                    // Its doors, from the table beside it.
                    if let Ok(table) = fs::read_to_string(pack.root.join("effects.toml")) {
                        let (effects, wrong) = Effects::parse(&table);
                        catalog.effects = effects.doors;
                        catalog.loaders = effects.loaders;
                        problems.extend(
                            wrong
                                .into_iter()
                                .map(|why| format!("{name}/effects.toml: {}", why.trim())),
                        );
                    }
                    raw.insert(name.to_string(), catalog);
                }
                Err(why) => problems.push(format!("{name}/flow.toml: {}", why.trim())),
            }
        }
        let (mut catalogs, unresolved) = Self::resolve(raw);
        problems.extend(unresolved);
        let (constants, wrong) = Constants::load(packs);
        problems.extend(wrong);
        catalogs.constants = Arc::new(constants);
        problems.sort();
        (catalogs, problems)
    }

    /// Makes each of `raw`, the catalogs as their files say them, by
    /// pack, whole; and says which could not be.
    #[must_use]
    pub fn resolve(mut raw: BTreeMap<String, Catalog>) -> (Self, Vec<String>) {
        let mut whole: BTreeMap<String, (Catalog, String)> = BTreeMap::new();
        // Those that stand alone, then those that inherit from what is
        // whole already, until a pass makes nothing whole.
        loop {
            let ready: Vec<String> = raw
                .iter()
                .filter(|(_, catalog)| {
                    catalog
                        .inherits
                        .as_ref()
                        .is_none_or(|base| whole.contains_key(base))
                })
                .map(|(pack, _)| pack.clone())
                .collect();
            if ready.is_empty() {
                break;
            }
            for pack in ready {
                let Some(own) = raw.remove(&pack) else {
                    continue;
                };
                let made = match own.inherits.as_ref().and_then(|base| whole.get(base)) {
                    Some((base, family)) => (over(base, &own), family.clone()),
                    None => (own, pack.clone()),
                };
                whole.insert(pack, made);
            }
        }
        let problems = raw
            .iter()
            .map(|(pack, catalog)| {
                let base = catalog.inherits.as_deref().unwrap_or_default();
                let why = if base == pack {
                    "it inherits itself".to_string()
                } else if raw.contains_key(base) {
                    format!("it inherits {base}, whose catalog cannot be made whole")
                } else {
                    format!("it inherits {base}, which has no catalog")
                };
                format!("{pack}/flow.toml: {why}")
            })
            .collect();
        (
            Self {
                whole,
                constants: Arc::default(),
            },
            problems,
        )
    }

    /// These with `constants` to look for in packages' files.
    #[must_use]
    pub fn with_constants(mut self, constants: Constants) -> Self {
        self.constants = Arc::new(constants);
        self
    }

    /// The constants of algorithms and wire protocols looked for in
    /// packages' files.
    #[must_use]
    pub fn constants(&self) -> &Arc<Constants> {
        &self.constants
    }

    /// The packs that have a catalog, in order.
    #[must_use]
    pub fn packs(&self) -> Vec<&str> {
        self.whole.keys().map(String::as_str).collect()
    }

    /// The catalog of the pack `pack`.
    #[must_use]
    pub fn get(&self, pack: &str) -> Option<&Catalog> {
        self.whole.get(pack).map(|(catalog, _)| catalog)
    }

    /// The family the pack `pack` is of: the pack whose catalog its
    /// own goes back to. Languages of one family call each other's
    /// functions.
    #[must_use]
    pub fn family(&self, pack: &str) -> Option<&str> {
        self.whole.get(pack).map(|(_, family)| family.as_str())
    }

    /// The rules `project` switches off, of each pack in order of its
    /// name: the pack, whether it is a sink, and the rule.
    #[must_use]
    pub fn disabled(&self, project: &Project) -> Vec<(String, bool, Rule)> {
        let mut off = Vec::new();
        for (pack, (catalog, _)) in &self.whole {
            let (sources, sinks) = project.disabled(catalog.clone(), pack);
            off.extend(sources.into_iter().map(|rule| (pack.clone(), false, rule)));
            off.extend(sinks.into_iter().map(|rule| (pack.clone(), true, rule)));
        }
        off
    }

    /// These, with `project`'s rules over each.
    #[must_use]
    pub fn over(&self, project: &Project) -> Self {
        let whole = self
            .whole
            .iter()
            .map(|(pack, (catalog, family))| {
                (
                    pack.clone(),
                    (project.over(catalog.clone(), pack), family.clone()),
                )
            })
            .collect();
        Self {
            whole,
            constants: self.constants.clone(),
        }
    }
}
