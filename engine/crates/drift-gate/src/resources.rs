//! Where the language packs and their built grammars are, found as the
//! apps find them, so that the gate reads a folder as the editor does.
//!
//! In order: `--packs` and `--grammars`; `DRIFT_PACKS` and
//! `DRIFT_GRAMMARS`; `DRIFT_RESOURCES` naming a folder that holds
//! `packs` and `grammars` (as on Linux); beside the executable, as each
//! app lays itself out (the Mac's bundle, `Contents/Resources/packs`
//! and `Contents/Frameworks/grammars` from a helper in
//! `Contents/Helpers` or `Contents/MacOS`; an installed Linux layout,
//! `PREFIX/share/drift/{packs,grammars}` from `PREFIX/bin`); and a
//! checkout of drift, `packs` and `build/grammars` in a folder above the
//! executable.

use std::path::{Path, PathBuf};

/// The packs and the grammars.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resources {
    /// The language packs.
    pub packs: PathBuf,
    /// Their built grammars.
    pub grammars: PathBuf,
}

/// What was said on the command line, if anything.
#[derive(Clone, Debug, Default)]
pub struct Asked {
    /// `--packs`.
    pub packs: Option<PathBuf>,
    /// `--grammars`.
    pub grammars: Option<PathBuf>,
}

fn has_grammars(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.ends_with(".so") || name.ends_with(".dylib") || name.ends_with(".dll")
        })
    })
}

/// Where each layout an executable at `executable` can be in puts the
/// packs and the grammars, the likeliest first.
fn beside(executable: &Path) -> Vec<Resources> {
    let mut laid_out = Vec::new();
    let Some(folder) = executable.parent() else {
        return laid_out;
    };
    if let Some(above) = folder.parent() {
        // The Mac: Contents/Helpers/drift-check or Contents/MacOS.
        laid_out.push(Resources {
            packs: above.join("Resources/packs"),
            grammars: above.join("Frameworks/grammars"),
        });
        // Linux, installed: PREFIX/bin/drift-check.
        laid_out.push(Resources {
            packs: above.join("share/drift/packs"),
            grammars: above.join("share/drift/grammars"),
        });
    }
    // Both beside it, as a tarball of the gate alone may have them.
    laid_out.push(Resources {
        packs: folder.join("packs"),
        grammars: folder.join("grammars"),
    });
    // A checkout: engine/target/debug/drift-check, and the like.
    for up in folder.ancestors() {
        laid_out.push(Resources {
            packs: up.join("packs"),
            grammars: up.join("build/grammars"),
        });
    }
    laid_out
}

/// Finds the packs and the grammars. `env` reads an environment
/// variable; `executable` is where this program is. What is asked for
/// is taken whether or not it is there, so that what is missing is said
/// of it; otherwise the first layout with both is.
#[must_use]
pub fn find(
    asked: &Asked,
    env: impl Fn(&str) -> Option<String>,
    executable: Option<&Path>,
) -> Resources {
    let set = |name: &str| {
        env(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let shared = set("DRIFT_RESOURCES");
    let found = executable
        .map(beside)
        .unwrap_or_default()
        .into_iter()
        .find(|layout| layout.packs.is_dir() && has_grammars(&layout.grammars));
    let packs = asked
        .packs
        .clone()
        .or_else(|| set("DRIFT_PACKS"))
        .or_else(|| shared.as_ref().map(|root| root.join("packs")));
    let grammars = asked
        .grammars
        .clone()
        .or_else(|| set("DRIFT_GRAMMARS"))
        .or_else(|| shared.as_ref().map(|root| root.join("grammars")));
    let fallback = found.unwrap_or_else(|| Resources {
        packs: PathBuf::from("packs"),
        grammars: PathBuf::from("build/grammars"),
    });
    Resources {
        packs: packs.unwrap_or(fallback.packs),
        grammars: grammars.unwrap_or(fallback.grammars),
    }
}

impl Resources {
    /// What is missing, said for a person, if anything is.
    #[must_use]
    pub fn missing(&self) -> Option<String> {
        if !self.packs.is_dir() {
            return Some(format!(
                "the language packs are not at {} (give --packs or DRIFT_PACKS)",
                self.packs.display()
            ));
        }
        if !has_grammars(&self.grammars) {
            return Some(format!(
                "no built grammars are at {} (give --grammars or DRIFT_GRAMMARS; in a checkout of drift, `make grammars` builds them)",
                self.grammars.display()
            ));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(root: &Path, packs: &str, grammars: &str) {
        std::fs::create_dir_all(root.join(packs)).unwrap();
        std::fs::create_dir_all(root.join(grammars)).unwrap();
        std::fs::write(root.join(grammars).join("python.so"), b"").unwrap();
    }

    fn scratch(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "drift-gate-resources-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn the_mac_bundle_and_an_installed_linux_are_found_beside_the_executable() {
        let mac = scratch("mac");
        layout(
            &mac,
            "drift.app/Contents/Resources/packs",
            "drift.app/Contents/Frameworks/grammars",
        );
        let found = find(
            &Asked::default(),
            |_| None,
            Some(&mac.join("drift.app/Contents/Helpers/drift-check")),
        );
        assert_eq!(found.packs, mac.join("drift.app/Contents/Resources/packs"));
        assert_eq!(found.missing(), None);

        let linux = scratch("linux");
        layout(&linux, "share/drift/packs", "share/drift/grammars");
        let found = find(
            &Asked::default(),
            |_| None,
            Some(&linux.join("bin/drift-check")),
        );
        assert_eq!(found.grammars, linux.join("share/drift/grammars"));

        let checkout = scratch("checkout");
        layout(&checkout, "packs", "build/grammars");
        let found = find(
            &Asked::default(),
            |_| None,
            Some(&checkout.join("engine/target/debug/drift-check")),
        );
        assert_eq!(found.packs, checkout.join("packs"));
        for root in [mac, linux, checkout] {
            let _ = std::fs::remove_dir_all(root);
        }
    }

    #[test]
    fn what_is_asked_for_goes_over_the_environment_and_the_layout() {
        let env = |name: &str| match name {
            "DRIFT_PACKS" => Some("/env/packs".to_string()),
            "DRIFT_RESOURCES" => Some("/shared".to_string()),
            _ => None,
        };
        let asked = Asked {
            packs: None,
            grammars: Some(PathBuf::from("/asked/grammars")),
        };
        let found = find(&asked, env, None);
        assert_eq!(found.packs, PathBuf::from("/env/packs"));
        assert_eq!(found.grammars, PathBuf::from("/asked/grammars"));
        let found = find(&Asked::default(), env, None);
        assert_eq!(found.grammars, PathBuf::from("/shared/grammars"));
        assert!(found.missing().is_some());
    }
}
