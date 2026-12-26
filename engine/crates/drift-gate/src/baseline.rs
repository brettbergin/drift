//! Capability adoption is scoped to confirmed violations in tracked
//! files. A repeated choice can retire exceptions but never acquire new
//! ones. Per-site acceptances and other requirements remain independent.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use drift_flow::accepted::{self, Accepted, AcceptedFile};
use drift_kernel::Engine;
use serde_json::{Value, json};

use crate::git::{Repo, Scratch};
use crate::init::run;

pub(crate) struct Indexed {
    _scratch: Scratch,
    root: PathBuf,
    pub census: u64,
    originals: BTreeMap<&'static str, Option<Vec<u8>>>,
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    if path.is_symlink() {
        return Err(format!("{} is a link", path.display()));
    }
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(why) => Err(format!("{}: {why}", path.display())),
    }
}

impl Indexed {
    /// Publish only changed policy files after every choice succeeded
    /// against the same snapshot that produced the preview.
    pub fn persist(&self, folder: &Path, baseline: &str, previous: &str) -> Result<(), String> {
        let mut writes = Vec::new();
        for (name, old) in &self.originals {
            let dest = folder.join(name);
            if read(&dest)? != *old {
                return Err(format!("{name} changed while planning adoption"));
            }
            let new = if *name == accepted::ACCEPTED {
                if old.as_deref().unwrap_or_default() != previous.as_bytes() {
                    return Err(format!("{name} changed while reading the census"));
                }
                if baseline == previous {
                    continue;
                }
                Some(baseline.as_bytes().to_vec())
            } else {
                read(&self.root.join(name))?
            };
            if new != *old
                && let Some(bytes) = new
            {
                writes.push((dest, bytes));
            }
        }
        fs::create_dir_all(folder.join(".drift")).map_err(|why| why.to_string())?;
        for (path, bytes) in writes {
            fs::write(&path, bytes).map_err(|why| format!("{}: {why}", path.display()))?;
        }
        Ok(())
    }
}

/// A separate census over the index. The policy being edited may not
/// yet be staged, so take the rules and lock from the open folder.
pub(crate) fn indexed(engine: &mut Engine, folder: &Path) -> Result<Option<Indexed>, String> {
    let Some(repo) = Repo::discover(folder) else {
        return Ok(None);
    };
    let top = drift_buffer::file::real_path(repo.root()).map_err(|why| why.to_string())?;
    let sub = folder.strip_prefix(top).map_err(|why| why.to_string())?;
    let scratch = Scratch::new()?;
    repo.write_staged(&scratch)?;
    let mut root = scratch.tree();
    for part in sub.components() {
        root.push(part);
        if root.is_symlink() {
            return Err("a staged link cannot be an adoption root".into());
        }
    }
    let policy = root.join(".drift");
    if policy.is_symlink() {
        return Err("a staged .drift link cannot hold policy".into());
    }
    fs::create_dir_all(&policy).map_err(|why| why.to_string())?;
    if folder.join(".drift").is_symlink() {
        return Err("cannot adopt through a .drift symlink".into());
    }
    let mut originals = BTreeMap::new();
    for name in [
        crate::check::ASSERTIONS,
        drift_flow::LOCK,
        accepted::ACCEPTED,
    ] {
        let path = root.join(name);
        let original = read(&folder.join(name))?;
        if path.is_symlink() {
            return Err(format!("{name} is a staged link"));
        }
        match &original {
            Some(bytes) => fs::write(&path, bytes).map_err(|why| format!("{name}: {why}"))?,
            None if path.exists() => {
                fs::remove_file(&path).map_err(|why| format!("{name}: {why}"))?
            }
            None => {}
        }
        originals.insert(name, original);
    }
    let opened = run(engine, "workspace.open", json!({"path":root,"whole":true}))?;
    let workspace = opened["id"].as_u64().ok_or("no staged workspace")?;
    run(engine, "workspace.wait", json!({"workspace":workspace}))?;
    let capable = run(
        engine,
        "flow.capabilities_start",
        json!({"workspace":workspace}),
    )?["capabilities"]
        .as_u64()
        .ok_or("no staged census")?;
    run(
        engine,
        "flow.capabilities_wait",
        json!({"capabilities":capable}),
    )?;
    Ok(Some(Indexed {
        _scratch: scratch,
        root,
        census: capable,
        originals,
    }))
}

/// The only source of changes to file exceptions. The preview and the
/// writer share this plan, including removal of obsolete entries.
pub(crate) struct Plan {
    pub added: BTreeMap<String, Accepted>,
    pub removed: BTreeMap<String, String>,
}

impl Plan {
    pub fn new(proposal: &Value, text: &str, by: &str) -> Result<Self, String> {
        let requirement = proposal["requirement"]["name"]
            .as_str()
            .ok_or("missing requirement")?;
        let capability = proposal["capability"]
            .as_str()
            .ok_or("missing capability")?;
        let known = AcceptedFile::parse(text)?;
        let mut removed: BTreeMap<_, _> = known
            .all()
            .filter_map(|entry| {
                let file = accepted::implementation_file(entry, requirement, capability)?;
                Some((file, entry.fingerprint.clone()))
            })
            .collect();
        let mut added = BTreeMap::new();
        for site in proposal["blocking"]
            .as_array()
            .ok_or("missing blocking sites")?
        {
            let file = site["file"].as_str().ok_or("missing implementation file")?;
            if removed.remove(file).is_some() || !proposal["already"].is_null() {
                continue;
            }
            added.entry(file.to_owned()).or_insert_with(|| Accepted {
                fingerprint: accepted::implementation(requirement, capability, file),
                requirement: Some(requirement.to_string()),
                by: Some(by.to_owned()),
                at: None,
                why: Some(format!(
                    "existing {capability} implementation in this file at adoption"
                )),
                place: site["where"].as_str().map(str::to_owned),
            });
        }
        Ok(Self { added, removed })
    }

    pub fn diff(&self) -> Value {
        json!({"added":self.added.keys().collect::<Vec<_>>(),"removed":self.removed.keys().collect::<Vec<_>>()})
    }

    pub fn apply(&self, mut text: String) -> Result<String, String> {
        for key in self.removed.values() {
            text = accepted::remove(&text, key)?;
        }
        let entries: Vec<_> = self.added.values().cloned().collect();
        accepted::append(&text, &entries)
    }
}
