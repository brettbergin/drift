//! Evidence shared by the editor and gate. Coordinates are one-based,
//! independent of a checkout's absolute path and the order of discovery.

use crate::{Breaks, Broken, Path, Place, Resolved};
use serde_json::{Value, json};

pub(crate) fn possible(path: &Path) -> bool {
    path.hops.iter().any(|hop| match hop.resolved {
        Resolved::Name {
            candidates,
            same_file,
        } => candidates != 1 || !same_file,
        Resolved::Import { candidates } | Resolved::Server { candidates } => candidates != 1,
        Resolved::Written => false,
    })
}

fn at(file: &str, at: Place) -> Value {
    json!({"file":file, "line":u64::from(at.line)+1, "column":u64::from(at.column)+1,
           "end_line":u64::from(at.end_line)+1, "end_column":u64::from(at.end_column)+1})
}

impl Broken {
    /// A possible route, or a known call that could carry the capability,
    /// warrants review. An unresolved operation remains unknown.
    #[must_use]
    pub fn confidence(&self) -> &'static str {
        match &self.breaks {
            Breaks::Path(path) if possible(path) => "suspected",
            _ if !self.uncertain => "confirmed",
            Breaks::Capability(site) if site.sure && site.mention.is_none() => "suspected",
            _ => "unknown",
        }
    }

    /// The stable identity is the unique requirement name, as in SARIF.
    /// A finding's separate fingerprint locates an occurrence across edits.
    #[must_use]
    pub fn evidence(&self, requirement: Option<&Value>) -> Value {
        let requirement = requirement.unwrap_or(&Value::Null);
        let end = self.place();
        let mut locations = Vec::new();
        let mut capability = requirement["capability"].clone();
        let mut example = self.through.as_deref();
        let mut reason = self.said();
        match &self.breaks {
            Breaks::Path(path) => {
                locations.push(at(&path.source.file, path.source.at));
                locations.extend(path.hops.iter().map(|hop| at(&hop.file, hop.at)));
                if possible(path) {
                    reason = format!(
                        "A call target is ambiguous or inferred by name across files. {reason}"
                    );
                }
            }
            Breaks::Capability(site) => {
                capability = json!(site.capability);
                example = site.sanctioned.first().map(|way| way.place.as_str());
                reason.clone_from(&site.why);
            }
            Breaks::Call { only_in, .. } => example = only_in.first().map(String::as_str),
            Breaks::Way(way) => example = Some(&way.place),
            Breaks::Import(import) => example = import.places.first().map(String::as_str),
            Breaks::Package(_) => {}
        }
        locations.push(at(&end.file, end.at));
        locations.dedup();
        let secure = requirement["secure"] == true;
        if secure {
            example = requirement["helper"].as_str();
            reason = format!("Check the whole file when edited. {reason}");
        }
        let mut evidence = json!({
            "rule_id":self.requirement,
            "scope":requirement["scope"].as_str().unwrap_or("repository"),
            "root":requirement["root"].as_str().unwrap_or(""),
            "capability":capability,
            "confidence":self.confidence(),
            "reason":reason,
            "example":example,
            "locations":locations,
        });
        if secure {
            evidence["secure"] = json!(true);
        }
        evidence
    }
}
