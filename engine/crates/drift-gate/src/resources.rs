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
//!
//! The gate itself (a git hook, `drift gate status`) takes none of that
//! from the environment ([`as_gate`]): a commit's environment is
//! whoever made the commit's, and a variable there must not decide what
//! the commit is held to. It reads the packs beside its own program, or
//! the ones `drift gate install --packs` recorded, and says which
//! variables it ignored.
//!
//! [`packs_digest`] is what names a set of packs: every line of the
//! ledger carries it, so that what judged a commit is on record.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The variables that change what a check finds or whose seal counts:
/// read by `drift check` run by hand or in CI, and said and ignored by
/// the gate ([`as_gate`]).
pub const OVERRIDES: [&str; 5] = [
    "DRIFT_OWNERS",
    "DRIFT_PACKS",
    "DRIFT_GRAMMARS",
    "DRIFT_RESOURCES",
    "DRIFT_FLOW_STORE",
];

/// Set once this process is the gate: what the install recorded.
static GATE: OnceLock<Asked> = OnceLock::new();

/// Makes this process the gate's: from here on [`environment`] gives
/// none of [`OVERRIDES`], and [`of`] finds the packs `recorded` names
/// (what `drift gate install --packs` and `--grammars` wrote down), or
/// the ones beside this program. Each variable that is set and now
/// ignored is returned, with its value, for the caller to say.
pub fn as_gate(recorded: Asked) -> Vec<(&'static str, String)> {
    let ignored = OVERRIDES
        .iter()
        .filter_map(|name| {
            let value = std::env::var(name).ok().filter(|value| !value.is_empty())?;
            // A store turned off reads every file through: it cannot
            // change what is found, and is left as asked.
            (!(*name == "DRIFT_FLOW_STORE" && value == "off")).then_some((*name, value))
        })
        .collect();
    let _ = GATE.set(recorded);
    ignored
}

/// Whether this process is the gate's ([`as_gate`]).
#[must_use]
pub fn is_gate() -> bool {
    GATE.get().is_some()
}

/// What the gate says of the variables it ignored, a line for each, each
/// line led by `who`: nothing where none is set.
#[must_use]
pub fn ignored_said(who: &str, ignored: &[(&'static str, String)]) -> String {
    ignored
        .iter()
        .map(|(name, value)| {
            format!(
                "{who}: {name} is set in this environment ({value}) and is ignored: the gate \
                 takes neither its owners, its language packs, nor its findings from the \
                 environment of whoever commits (docs/gate.md).\n"
            )
        })
        .collect()
}

/// The environment variable `name`, as this process may read it: none
/// of [`OVERRIDES`] once it is the gate (but a store turned `off`).
#[must_use]
pub fn environment(name: &str) -> Option<String> {
    let value = std::env::var(name).ok()?;
    if is_gate() && OVERRIDES.contains(&name) && !(name == "DRIFT_FLOW_STORE" && value == "off") {
        return None;
    }
    Some(value)
}

/// Where the packs a check read were said to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    /// Beside the program, as drift is installed.
    Beside,
    /// `--packs` or `--grammars`.
    Flag,
    /// `DRIFT_PACKS`, `DRIFT_GRAMMARS`, or `DRIFT_RESOURCES`.
    Environment,
    /// What `drift gate install --packs` recorded, read by the gate.
    Install,
}

impl From {
    /// The word for it, in JSON.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Beside => "beside",
            Self::Flag => "flag",
            Self::Environment => "environment",
            Self::Install => "install",
        }
    }

    /// Whether the packs were named from outside the installed drift.
    #[must_use]
    pub fn outside(self) -> bool {
        self != Self::Beside
    }
}

fn same(one: &Path, other: &Path) -> bool {
    let whole =
        |path: &Path| drift_buffer::file::real_path(path).unwrap_or_else(|_| path.to_path_buf());
    whole(one) == whole(other)
}

/// Whether `resources` are the ones beside the program at
/// `executable`, as drift is installed.
#[must_use]
pub fn usual(resources: &Resources, executable: &Path) -> bool {
    installed_beside(executable).is_some_and(|beside| {
        same(&beside.packs, &resources.packs) && same(&beside.grammars, &resources.grammars)
    })
}

/// The packs and grammars this process reads, and where they were said
/// to be: `asked` and the environment for a check run by hand; for the
/// gate ([`as_gate`]), what its install recorded, and nothing else.
/// Packs that are named and are the very ones beside this program are
/// said as those: nothing was pinned from outside.
#[must_use]
pub fn of(asked: &Asked) -> (Resources, From) {
    let executable = std::env::current_exe().ok();
    let (found, from) = if let Some(recorded) = GATE.get() {
        let from = if recorded.packs.is_some() || recorded.grammars.is_some() {
            From::Install
        } else {
            From::Beside
        };
        (find(recorded, |_| None, executable.as_deref()), from)
    } else {
        let set = |name: &str| std::env::var(name).is_ok_and(|value| !value.is_empty());
        let from = if asked.packs.is_some() || asked.grammars.is_some() {
            From::Flag
        } else if set("DRIFT_PACKS") || set("DRIFT_GRAMMARS") || set("DRIFT_RESOURCES") {
            From::Environment
        } else {
            From::Beside
        };
        (
            find(
                asked,
                |name| std::env::var(name).ok(),
                executable.as_deref(),
            ),
            from,
        )
    };
    if from.outside()
        && executable
            .as_deref()
            .is_some_and(|executable| usual(&found, executable))
    {
        return (found, From::Beside);
    }
    (found, from)
}

/// The packs and grammars beside the program at `executable`, as drift
/// is installed: None where no layout there has both.
#[must_use]
pub fn installed_beside(executable: &Path) -> Option<Resources> {
    beside(executable)
        .into_iter()
        .find(|layout| layout.packs.is_dir() && has_grammars(&layout.grammars))
}

fn files_under(folder: &Path, lead: &str, into: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if path.is_dir() {
            // A pack's own tests are not read by a check.
            if name != "tests" {
                files_under(&path, &format!("{lead}{name}/"), into);
            }
        } else if path
            .extension()
            .is_some_and(|kind| kind == "toml" || kind == "scm")
        {
            // A table or a query: what a check reads. Not the notice
            // (which only some installs carry) or anything else left
            // there, so the same packs have one digest wherever they
            // are installed.
            into.push((format!("{lead}{name}"), path));
        }
    }
}

/// What names the language packs at `packs`: the SHA-256, as 64 hex
/// digits, over every file there that a check can read (each pack's
/// tables and queries, the capabilities: the `.toml` and `.scm` files;
/// not a pack's `tests`, and not the notice), by its
/// path from `packs` and its bytes, line ends as LF whatever a checkout
/// made them, in the order of the paths. The same on every machine for
/// the same packs, and another for any change to an effects table. None
/// where the packs cannot be read.
///
/// A line of the ledger carries its first 16 digits
/// ([`crate::ledger`]), and `drift gate status` says it whole.
#[must_use]
pub fn packs_digest(packs: &Path) -> Option<String> {
    let mut files = Vec::new();
    files_under(packs, "", &mut files);
    if files.is_empty() {
        return None;
    }
    files.sort();
    let mut all = Vec::new();
    for (name, path) in files {
        let bytes = crate::seal::plain(&std::fs::read(&path).ok()?);
        all.extend_from_slice(name.as_bytes());
        all.push(0);
        all.extend_from_slice(bytes.len().to_string().as_bytes());
        all.push(0);
        all.extend_from_slice(&bytes);
    }
    Some(crate::sha256::hex(&all))
}

/// The first 16 digits of [`packs_digest`], as a line of the ledger
/// and a kept check carry it; `-` where the packs cannot be read.
#[must_use]
pub fn packs_mark(packs: &Path) -> String {
    packs_digest(packs).map_or_else(|| "-".to_string(), |digest| digest[..16].to_string())
}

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
    fn the_digest_of_the_packs_is_of_what_a_check_reads() {
        let root = scratch("digest");
        let packs = root.join("packs");
        std::fs::create_dir_all(packs.join("python/tests")).unwrap();
        std::fs::write(packs.join("capabilities.toml"), "a").unwrap();
        std::fs::write(packs.join("python/effects.toml"), "b").unwrap();
        let first = packs_digest(&packs).unwrap();
        assert_eq!(first.len(), 64);
        assert_eq!(packs_mark(&packs), first[..16]);
        // A pack's tests are not what a check reads.
        std::fs::write(packs.join("python/tests/case.py"), "c").unwrap();
        assert_eq!(packs_digest(&packs).unwrap(), first);
        // Nor is what is neither a table nor a query: the notice, which
        // the Linux releases carry and the Mac app does not, and what a
        // file manager leaves behind. The same packs have one digest
        // wherever they are installed, or a seal made on a Mac would pin
        // a drift no Linux runner has (docs/gate.md, The pin).
        std::fs::write(packs.join("NOTICE.md"), "d").unwrap();
        std::fs::write(packs.join("python/.DS_Store"), "e").unwrap();
        assert_eq!(packs_digest(&packs).unwrap(), first);
        // A query is read.
        std::fs::create_dir_all(packs.join("python/queries")).unwrap();
        std::fs::write(packs.join("python/queries/tags.scm"), "f").unwrap();
        let with_query = packs_digest(&packs).unwrap();
        assert_ne!(with_query, first);
        std::fs::remove_dir_all(packs.join("python/queries")).unwrap();
        assert_eq!(packs_digest(&packs).unwrap(), first);
        // A table that changes, or moves, is another set of packs.
        std::fs::write(packs.join("python/effects.toml"), "").unwrap();
        let emptied = packs_digest(&packs).unwrap();
        assert_ne!(emptied, first);
        std::fs::rename(
            packs.join("python/effects.toml"),
            packs.join("python/flow.toml"),
        )
        .unwrap();
        assert_ne!(packs_digest(&packs).unwrap(), emptied);
        assert_eq!(packs_digest(&root.join("none")), None);
        assert_eq!(packs_mark(&root.join("none")), "-");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_digest_of_the_packs_is_the_same_however_a_checkout_ends_lines() {
        let root = scratch("digest-lines");
        let digest = |name: &str, end: &str| {
            let packs = root.join(name);
            std::fs::create_dir_all(packs.join("python/queries")).unwrap();
            for file in ["python/effects.toml", "python/queries/tags.scm"] {
                std::fs::write(packs.join(file), format!("a{end}b{end}")).unwrap();
            }
            packs_digest(&packs).unwrap()
        };
        let lf = digest("lf", "\n");
        assert_eq!(digest("crlf", "\r\n"), lf);
        assert_ne!(digest("cr", "\r"), lf);
        // The digest of LF packs is the one seals already hold: over
        // each path, its length, and its bytes.
        let before = b"python/effects.toml\x004\0a\nb\npython/queries/tags.scm\x004\0a\nb\n";
        assert_eq!(lf, crate::sha256::hex(before));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn what_the_gate_ignored_is_said_by_name() {
        let said = ignored_said(
            "drift gate (pre-commit)",
            &[("DRIFT_PACKS", "/tmp/x".into())],
        );
        assert!(said.starts_with("drift gate (pre-commit): DRIFT_PACKS is set"));
        assert!(said.contains("/tmp/x") && said.contains("ignored"));
        assert_eq!(ignored_said("x", &[]), "");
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
