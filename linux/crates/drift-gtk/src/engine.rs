//! The engine, shared by every window of the app on the GTK main thread.
//!
//! The shell links `drift-kernel` as Rust and calls the same named commands
//! the Mac sends through the C ABI (docs/commands.md), so there is no
//! mirror of the command list to keep in step: the compiler holds the two
//! sides together.

use std::cell::{Ref, RefCell, RefMut};
use std::path::Path;
use std::rc::Rc;

use drift_kernel::Engine;
use drift_shell::places::Resources;
use serde_json::Value;

/// A handle on the one engine. Cheap to clone.
#[derive(Clone)]
pub struct Shared {
    engine: Rc<RefCell<Engine>>,
    roles: Rc<Vec<&'static str>>,
}

/// Why a command did not run, for a person.
#[derive(Debug, Clone)]
pub struct Failure {
    /// The engine's word for it: `no_path`, `io`, `loading`...
    pub code: &'static str,
    /// What went wrong.
    pub message: String,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl Shared {
    /// A new engine, told where the language packs are.
    pub fn new(resources: &Resources) -> Self {
        let shared = Self {
            engine: Rc::new(RefCell::new(Engine::new())),
            roles: Rc::new(drift_kernel::roles()),
        };
        if let Err(failure) = shared.run(
            "syntax.configure",
            serde_json::json!({
                "packs": path_text(&resources.packs),
                "grammars": path_text(&resources.grammars),
            }),
        ) {
            crate::log::problem("the language packs could not be read", &failure.message);
        }
        // What Flow finds in files is kept beyond this run, so that no
        // look, census, or check reads a file through again that drift
        // has read before (~/.cache/drift/flow.sqlite).
        if let Err(failure) = shared.run("flow.store", serde_json::json!({})) {
            crate::log::problem("Flow's findings will not be kept", &failure.message);
        }
        shared
    }

    /// Runs the command `name` with `args`.
    pub fn run(&self, name: &str, args: Value) -> Result<Value, Failure> {
        self.engine
            .borrow_mut()
            .run(name, args)
            .map_err(|error| Failure {
                code: error.code,
                message: error.message,
            })
    }

    /// The engine itself, to read a viewport.
    pub fn borrow(&self) -> Ref<'_, Engine> {
        self.engine.borrow()
    }

    /// The engine itself, to fill a viewport in place.
    #[allow(dead_code)]
    pub fn borrow_mut(&self) -> RefMut<'_, Engine> {
        self.engine.borrow_mut()
    }

    /// The name of the role numbered `role` (`LineStyle::role`).
    pub fn role(&self, role: u8) -> &'static str {
        self.roles
            .get(usize::from(role))
            .copied()
            .unwrap_or("plain")
    }
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_shell_knows_every_engine_role_in_its_order() {
        assert_eq!(drift_kernel::roles(), drift_shell::theme::ROLES);
    }
}
