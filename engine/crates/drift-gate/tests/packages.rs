//! What a folder's packages reach, as the gate has it: the same facts
//! the editor has, from the folder's effects lock (docs/flow.md, "The
//! effects lock"), and nothing refused for them. The app and its
//! packages are `drift-flow`'s fixture
//! (`drift-flow/tests/apps/packages`), read and never run.
//!
//! These need the packs' grammars built: `make grammars`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use drift_gate::drive;
use drift_gate::resources::Resources;
use drift_kernel::Engine;
use serde_json::{Value, json};

fn checkout() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn fixture() -> PathBuf {
    checkout().join("engine/crates/drift-flow/tests/apps/packages")
}

fn resources() -> Resources {
    Resources {
        packs: checkout().join("packs"),
        grammars: checkout().join("build/grammars"),
    }
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A copy of the fixture, gone when this is dropped.
struct Tree(PathBuf);

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let (path, target) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() {
            copy(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

impl Tree {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "drift-gate-packages-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        copy(&fixture(), &root);
        Self(drift_buffer::file::real_path(&root).unwrap())
    }

    fn app(&self) -> PathBuf {
        self.0.join("app")
    }

    fn lock(&self) {
        fs::create_dir_all(self.app().join(".drift")).unwrap();
        fs::copy(
            fixture().join("expected.lock"),
            self.app().join(".drift/effects.lock"),
        )
        .unwrap();
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What the editor has of the folder's packages: the engine asked
/// directly.
fn editor(root: &Path) -> Value {
    let mut run = {
        let mut engine = Engine::new();
        move |name: &str, args: Value| {
            engine
                .run(name, args)
                .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
        }
    };
    let resources = resources();
    run(
        "syntax.configure",
        json!({"packs": resources.packs, "grammars": resources.grammars}),
    );
    let workspace = run("workspace.open", json!({"path": root}))["id"]
        .as_u64()
        .unwrap();
    run("workspace.wait", json!({"workspace": workspace}));
    let read = run("flow.packages_start", json!({"workspace": workspace}))["packages"]
        .as_u64()
        .unwrap();
    run("flow.packages_wait", json!({"packages": read}));
    run("flow.packages_poll", json!({"packages": read}))
}

/// The facts of a read, without how long it took.
fn facts(mut polled: Value) -> Value {
    for package in polled["packages"].as_array_mut().unwrap() {
        package.as_object_mut().unwrap().remove("millis");
    }
    polled
}

#[test]
fn the_gate_has_the_facts_the_editor_has() {
    let tree = Tree::new();
    tree.lock();
    let found = drive::check_with(&resources(), &tree.app(), false).unwrap();
    assert_eq!(found.packages["locked"], json!(true), "{}", found.packages);
    assert_eq!(found.packages["unknown"], json!(["absent"]));
    assert_eq!(facts(found.packages.clone()), facts(editor(&tree.app())));
    // From the lock: the same with nothing installed.
    fs::remove_dir_all(tree.0.join("site-packages")).unwrap();
    let bare = drive::check_with(&resources(), &tree.app(), false).unwrap();
    let names = |polled: &Value| -> Vec<Value> {
        polled["packages"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|package| package["names"].as_array().unwrap().clone())
            .collect()
    };
    assert_eq!(names(&bare.packages), names(&found.packages));
    assert!(!names(&bare.packages).is_empty());
    // Nothing is refused for what a package reaches.
    assert!(found.broken.is_empty(), "{:?}", found.broken);
    assert!(bare.broken.is_empty(), "{:?}", bare.broken);
}

#[test]
fn a_folder_with_no_lock_has_its_packages_left_unread() {
    let tree = Tree::new();
    let found = drive::check_with(&resources(), &tree.app(), false).unwrap();
    assert_eq!(found.packages, Value::Null);
    assert!(found.broken.is_empty(), "{:?}", found.broken);
}

#[test]
fn a_check_held_to_new_packages_alone_reads_no_package() {
    // A folder with a lock whose rules hold nothing but its new
    // packages: they are told by its manifests and its lock, and what
    // its packages reach is not read (docs/flow.md, New packages).
    let tree = Tree::new();
    tree.lock();
    let found = drive::check_reading(&resources(), &tree.app(), false, false).unwrap();
    assert_eq!(found.packages, Value::Null);
    let read = drive::check_reading(&resources(), &tree.app(), false, true).unwrap();
    assert_eq!(read.packages["locked"], json!(true));
}
