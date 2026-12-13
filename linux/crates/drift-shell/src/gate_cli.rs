//! `drift check ...` and `drift gate ...`: the gate (docs/gate.md), typed
//! as drift's own; and `drift capabilities ...` (docs/capabilities.md),
//! and agent inspection. They start no window. All run the `drift-check`
//! installed beside `drift` (`PREFIX/bin`), run in this program's place
//! with every word as it was typed: `drift check X` is `drift-check
//! check X`, `drift gate Y` is `drift-check gate Y`. What it reads,
//! prints and exits with are its own.
//!
//! A file called `check` or `gate` is opened as `./check`, as with
//! `ctl`.
//!
//! `gate install` writes git hooks that name the `drift-check` that
//! wrote them by its whole path. Run through here that is
//! `PREFIX/bin/drift-check`, which stays where it is when apt upgrades
//! drift and when a tarball install updates itself (the folder is
//! swapped, at the same path). Inside a Flatpak it is a path only the
//! sandbox has, which the git outside could not run, and a hook whose
//! program is gone refuses every commit: so there `gate install` is
//! refused unless `--program` names one outside.

use std::path::{Path, PathBuf};

/// The gate's program, as it is installed beside `drift`.
pub const PROGRAM: &str = "drift-check";

/// Why a drift inside a Flatpak does not install the gate's hooks with
/// its own `drift-check`: said at the command line, and by the Flow
/// Console's Install.
pub const SANDBOXED: &str = "this drift is a Flatpak, and the hooks would name a drift-check that \
     only its sandbox has: git, outside it, could not run them, and would refuse every commit. \
     Install drift from the apt repository or the tarball for the gate, or give --program FILE \
     naming a drift-check outside the sandbox.";

/// What to do with a command line that is the gate's.
#[derive(Debug, PartialEq, Eq)]
pub enum Launch {
    /// Run `program` with `arguments` in this program's place.
    Run {
        /// The `drift-check` found.
        program: PathBuf,
        /// What it is handed: every word typed after `drift`.
        arguments: Vec<String>,
    },
    /// It cannot be done: what to say, and what to exit with.
    Refused {
        /// For standard error.
        complaint: String,
        /// The exit status.
        status: i32,
    },
}

/// Where the `drift-check` of the drift at `executable` can be, the
/// likeliest first: beside it, as installed; and, for a drift run from
/// a checkout (`linux/target/debug/drift`), the engine's build of the
/// same kind (`engine/target/debug/drift-check`).
#[must_use]
pub fn candidates(executable: &Path) -> Vec<PathBuf> {
    let mut places = Vec::new();
    let Some(folder) = executable.parent() else {
        return places;
    };
    places.push(folder.join(PROGRAM));
    if let Some(kind) = folder.file_name() {
        for up in folder.ancestors().skip(1) {
            places.push(up.join("engine/target").join(kind).join(PROGRAM));
        }
    }
    places
}

/// Whether `arguments` (after `gate`) install the gate's hooks without
/// saying which program they run.
fn installs_with_its_own_path(arguments: &[String]) -> bool {
    arguments.first().map(String::as_str) == Some("install")
        && !arguments.iter().any(|word| {
            word == "--program"
                || word.starts_with("--program=")
                || word == "--help"
                || word == "-h"
        })
}

/// What `arguments` (every word after `drift`) ask of the gate, or
/// `None` when they are not the gate's. `executable` is where this
/// drift is, `is_program` says whether a path is a program that can be
/// run, and `sandboxed` whether this drift is inside a Flatpak.
#[must_use]
pub fn launch(
    arguments: &[String],
    executable: Option<&Path>,
    is_program: impl Fn(&Path) -> bool,
    sandboxed: bool,
) -> Option<Launch> {
    let command = arguments.first().map(String::as_str)?;
    if !matches!(command, "check" | "gate" | "capabilities" | "agent") {
        return None;
    }
    if sandboxed && command == "gate" && installs_with_its_own_path(&arguments[1..]) {
        return Some(Launch::Refused {
            complaint: format!("drift gate install: {SANDBOXED}\n"),
            status: 69,
        });
    }
    let places = executable.map(candidates).unwrap_or_default();
    let Some(program) = places.iter().find(|place| is_program(place)) else {
        let beside = places.first().map_or_else(
            || PROGRAM.to_string(),
            |place| place.to_string_lossy().into_owned(),
        );
        return Some(Launch::Refused {
            complaint: format!(
                "drift {command}: {beside} is not there: this drift was installed without the \
                 gate. Install drift again (docs/gate.md).\n"
            ),
            status: 69,
        });
    };
    Some(Launch::Run {
        program: program.clone(),
        arguments: arguments.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &[&str]) -> Vec<String> {
        line.iter().map(ToString::to_string).collect()
    }

    fn installed(path: &Path) -> bool {
        path == Path::new("/opt/drift/bin/drift-check")
    }

    const DRIFT: &str = "/opt/drift/bin/drift";

    #[test]
    fn check_and_gate_run_the_drift_check_beside_drift_with_every_word() {
        for line in [
            &["check", "--staged", "--base", "HEAD"][..],
            &["check"],
            &["gate", "install", "--if-missing", "allow"],
            &["gate", "seal", "sub folder", "--key", "~/.ssh/id"],
            &["check", "--", "-odd name"],
        ] {
            let asked = words(line);
            assert_eq!(
                launch(&asked, Some(Path::new(DRIFT)), installed, false),
                Some(Launch::Run {
                    program: PathBuf::from("/opt/drift/bin/drift-check"),
                    arguments: asked.clone(),
                }),
                "{line:?}"
            );
        }
    }

    #[test]
    fn agent_and_capabilities_run_the_drift_check_beside_drift_too() {
        for line in [
            &["agent", "inspect", "--path", "src/main.rs"][..],
            &["capabilities"][..],
            &["capabilities", "sync", "--check"],
            &["capabilities", "choose", "http=app/net/client.py::request"],
        ] {
            let asked = words(line);
            assert_eq!(
                launch(&asked, Some(Path::new(DRIFT)), installed, false),
                Some(Launch::Run {
                    program: PathBuf::from("/opt/drift/bin/drift-check"),
                    arguments: asked.clone(),
                }),
                "{line:?}"
            );
        }
    }

    #[test]
    fn anything_else_is_not_the_gates() {
        for line in [
            &[][..],
            &["notes.txt"],
            &["./check"],
            &["ctl", "check"],
            &["--wait", "gate"],
            &["folder", "check"],
            &["--add", "gate"],
            &["Check"],
        ] {
            assert_eq!(
                launch(&words(line), Some(Path::new(DRIFT)), installed, false),
                None,
                "{line:?}"
            );
        }
    }

    #[test]
    fn a_drift_without_its_drift_check_says_where_it_looked() {
        let said = launch(
            &words(&["gate", "status"]),
            Some(Path::new(DRIFT)),
            |_| false,
            false,
        );
        let Some(Launch::Refused { complaint, status }) = said else {
            panic!("{said:?}");
        };
        assert_eq!(status, 69);
        assert!(
            complaint.contains("/opt/drift/bin/drift-check is not there"),
            "{complaint}"
        );
        // And when drift cannot tell where it is itself.
        let said = launch(&words(&["check"]), None, |_| true, false);
        assert!(matches!(said, Some(Launch::Refused { status: 69, .. })));
    }

    #[test]
    fn a_drift_run_from_a_checkout_finds_the_engines_build_of_its_kind() {
        let built = |path: &Path| path == Path::new("/src/drift/engine/target/debug/drift-check");
        let asked = words(&["check", "--version"]);
        assert_eq!(
            launch(
                &asked,
                Some(Path::new("/src/drift/linux/target/debug/drift")),
                built,
                false
            ),
            Some(Launch::Run {
                program: PathBuf::from("/src/drift/engine/target/debug/drift-check"),
                arguments: asked,
            })
        );
        // A release build does not take a debug drift-check.
        assert!(matches!(
            launch(
                &words(&["check"]),
                Some(Path::new("/src/drift/linux/target/release/drift")),
                built,
                false
            ),
            Some(Launch::Refused { .. })
        ));
        // Beside it comes first.
        assert_eq!(
            candidates(Path::new(DRIFT)).first(),
            Some(&PathBuf::from("/opt/drift/bin/drift-check"))
        );
    }

    #[test]
    fn a_flatpak_does_not_install_hooks_that_name_a_path_in_its_sandbox() {
        let app = Path::new("/app/bin/drift");
        let there = |path: &Path| path == Path::new("/app/bin/drift-check");
        for line in [
            &["gate", "install"][..],
            &["gate", "install", "repo", "--if-missing", "allow"],
        ] {
            let said = launch(&words(line), Some(app), there, true);
            let Some(Launch::Refused { complaint, status }) = said else {
                panic!("{line:?}: {said:?}");
            };
            assert_eq!(status, 69);
            assert!(complaint.contains("--program"), "{complaint}");
        }
        // Told which program, asked for help, or anything but install:
        // it runs.
        for line in [
            &["gate", "install", "--program", "/usr/local/bin/drift-check"][..],
            &["gate", "install", "--program=/usr/local/bin/drift-check"],
            &["gate", "install", "--help"],
            &["gate", "status"],
            &["gate", "uninstall"],
            &["check", "install"],
        ] {
            assert!(
                matches!(
                    launch(&words(line), Some(app), there, true),
                    Some(Launch::Run { .. })
                ),
                "{line:?}"
            );
        }
        // Outside a sandbox, install runs as typed.
        assert!(matches!(
            launch(&words(&["gate", "install"]), Some(app), there, false),
            Some(Launch::Run { .. })
        ));
    }
}
