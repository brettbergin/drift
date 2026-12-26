//! Define by pointing and look-alikes, as commands. What `drift-flow`
//! works out is tested there; the app is its fixture
//! (`drift-flow/tests/apps/lookalike`), read and never run.
//!
//! These need the packs' grammars built: `make grammars`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use drift_kernel::Engine;
use serde_json::{Value, json};

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

fn refused(engine: &mut Engine, name: &str, args: Value) -> String {
    match engine.run(name, args) {
        Ok(answer) => panic!("{name} answered: {answer}"),
        Err(error) => error.code.to_string(),
    }
}

fn checkout() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A copy of the fixture app, gone when this is dropped.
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
    fn app() -> Self {
        let root = std::env::temp_dir().join(format!(
            "drift-kernel-lookalikes-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        copy(
            &checkout().join("engine/crates/drift-flow/tests/apps/lookalike"),
            &root,
        );
        Self(drift_buffer::file::real_path(&root).unwrap())
    }

    fn write(&self, path: &str, text: &str) {
        let whole = self.0.join(path);
        fs::create_dir_all(whole.parent().unwrap()).unwrap();
        fs::write(whole, text).unwrap();
    }

    fn open(&self) -> (Engine, u64) {
        let root = checkout();
        let mut engine = Engine::new();
        run(
            &mut engine,
            "syntax.configure",
            json!({"packs": root.join("packs"), "grammars": root.join("build/grammars")}),
        );
        let opened = run(&mut engine, "workspace.open", json!({"path": self.0}));
        let id = opened["id"].as_u64().expect("an id");
        run(&mut engine, "workspace.wait", json!({"workspace": id}));
        (engine, id)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Takes the census and waits for it: its number.
fn counted(engine: &mut Engine, args: Value) -> u64 {
    let id = run(engine, "flow.capabilities_start", args)["capabilities"]
        .as_u64()
        .expect("a census");
    run(
        engine,
        "flow.capabilities_wait",
        json!({"capabilities": id}),
    );
    id
}

fn poll(engine: &mut Engine, mut args: Value, id: u64) -> Value {
    args["capabilities"] = json!(id);
    let polled = run(engine, "flow.capabilities_poll", args);
    assert_eq!(polled["done"], json!(true), "{polled}");
    assert_eq!(polled["phase"], json!("done"), "{polled}");
    polled
}

fn capability<'a>(polled: &'a Value, name: &str) -> &'a Value {
    polled["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|found| found["name"] == name)
        .unwrap_or_else(|| panic!("no {name} in {polled}"))
}

fn places(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|one| one["place"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn the_census_lists_look_alikes_of_what_was_pointed_at_and_counts_none() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let id = counted(&mut engine, json!({"workspace": workspace}));
    let polled = poll(&mut engine, json!({}), id);
    let money = capability(&polled, "money");
    assert_eq!(money["ways_total"], json!(1));
    assert_eq!(money["ways_sure"], json!(1));
    assert_eq!(
        places(&money["lookalikes"]),
        [
            "app/billing/invoice.py::to_cents_value",
            "app/billing/totals.py::rounded_total"
        ]
    );
    assert_eq!(money["lookalikes_more"], json!(0));
    for one in money["lookalikes"].as_array().unwrap() {
        assert_eq!(one["suggested"], json!(true));
        assert!(one["score"].as_f64().unwrap() >= 0.6, "{one}");
        assert!(!one["evidence"].as_array().unwrap().is_empty());
    }
    // A capability nobody pointed at or chose has none.
    let config = capability(&polled, "config");
    assert!(config.get("lookalikes").is_none(), "{config}");
}

#[test]
fn pointing_at_a_function_says_what_it_looks_like_and_what_is_like_it() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    // Pointing in a folder with no census sets one going.
    let first = run(
        &mut engine,
        "flow.capability_point",
        json!({"workspace": workspace, "file": "app/net/retry.py", "line": 7, "column": 4}),
    );
    assert_eq!(first["done"], json!(false), "{first}");
    assert_eq!(first["started"], json!(true), "{first}");
    let id = first["capabilities"].as_u64().unwrap();
    run(
        &mut engine,
        "flow.capabilities_wait",
        json!({"capabilities": id}),
    );
    let pointed = run(
        &mut engine,
        "flow.capability_point",
        json!({"workspace": workspace, "file": "app/net/retry.py", "line": 7, "column": 4}),
    );
    assert_eq!(pointed["done"], json!(true), "{pointed}");
    assert_eq!(
        pointed["function"]["place"],
        json!("app/net/retry.py::get_with_retry")
    );
    let print = &pointed["fingerprint"];
    assert_eq!(
        print["shape"]["parameters"],
        json!(["url", "attempts", "delay"])
    );
    assert_eq!(print["shape"]["returns"], json!(true));
    assert!(
        print["effects_sure"]
            .as_array()
            .unwrap()
            .contains(&json!("clock.sleep"))
    );
    assert!(print["id"].as_str().unwrap().starts_with("f1-"));
    assert!(print.get("grams").is_none());
    // `time.sleep` is the clock's, which leaves sleeping out: no
    // capability it fits is any but quiet ones.
    assert!(
        pointed["fits"]
            .as_array()
            .unwrap()
            .iter()
            .all(|fit| fit["name"] != "clock"),
        "{pointed}"
    );
    assert_eq!(
        places(&pointed["lookalikes"]),
        ["app/jobs/sync.py::fetch_again"]
    );
    assert_eq!(pointed["more"], json!(0));
    // Paged.
    let paged = run(
        &mut engine,
        "flow.capability_lookalikes",
        json!({"capabilities": id, "place": "app/net/retry.py::get_with_retry", "limit": 1}),
    );
    assert_eq!(
        places(&paged["lookalikes"]),
        ["app/jobs/sync.py::fetch_again"]
    );
    assert_eq!(paged["more"], json!(0));
    // A line in no function is said.
    assert_eq!(
        refused(
            &mut engine,
            "flow.capability_point",
            json!({"capabilities": id, "file": "app/net/retry.py", "line": 0, "column": 0}),
        ),
        "no_such_function"
    );
}

#[test]
fn defining_by_pointing_writes_a_capability_with_its_fingerprint() {
    let tree = Tree::app();
    tree.write(".drift/flow.toml", "");
    let (mut engine, workspace) = tree.open();
    let id = counted(&mut engine, json!({"workspace": workspace}));
    let defined = run(
        &mut engine,
        "flow.capability_define",
        json!({
            "workspace": workspace,
            "capabilities": id,
            "name": "validation",
            "title": "Validation",
            "file": "app/forms.py",
            "function": "validate_email",
        }),
    );
    assert_eq!(defined["did"], json!("defined"), "{defined}");
    let written = fs::read_to_string(tree.0.join(".drift/flow.toml")).unwrap();
    let fingerprint = defined["fingerprint"].as_str().unwrap();
    assert_eq!(
        written,
        format!(
            "[[capability]]\nname = \"validation\"\ntitle = \"Validation\"\n\
             functions = [\"app/forms.py::validate_email\"]\n\
             sanctioned = [\"app/forms.py::validate_email\"]\n\
             fingerprint = \"{fingerprint}\"\n"
        )
    );
    // The next census has its look-alike, and says it has not changed.
    let id = counted(&mut engine, json!({"workspace": workspace}));
    let polled = poll(&mut engine, json!({}), id);
    let validation = capability(&polled, "validation");
    assert_eq!(
        places(&validation["lookalikes"]),
        ["app/billing/signup.py::check_signup_email"]
    );
    assert_eq!(validation["fingerprint"]["changed"], json!(false));
    // A function whose effects fit a capability is made its sanctioned
    // way instead.
    let sanctioned = run(
        &mut engine,
        "flow.capability_define",
        json!({
            "workspace": workspace,
            "name": "settings",
            "file": "app/settings.py",
            "function": "setting",
        }),
    );
    assert_eq!(sanctioned["did"], json!("sanctioned"), "{sanctioned}");
    assert_eq!(sanctioned["capability"], json!("config"));
    let written = fs::read_to_string(tree.0.join(".drift/flow.toml")).unwrap();
    assert!(
        written.contains("name = \"config\"\nsanctioned = [\"app/settings.py::setting\"]"),
        "{written}"
    );
    // Unless it is asked to be a capability of its own.
    let own = run(
        &mut engine,
        "flow.capability_define",
        json!({
            "workspace": workspace,
            "name": "settings",
            "file": "app/settings.py",
            "function": "setting",
            "new": true,
        }),
    );
    assert_eq!(own["did"], json!("defined"), "{own}");
    // The function changed: the census says so.
    let retry = tree.0.join("app/forms.py");
    let text = fs::read_to_string(&retry).unwrap();
    tree.write(
        "app/forms.py",
        &text.replace(
            "    return value.lower()",
            "    value = value.lower()\n    return value",
        ),
    );
    let id = counted(&mut engine, json!({"workspace": workspace}));
    let polled = poll(&mut engine, json!({}), id);
    assert_eq!(
        capability(&polled, "validation")["fingerprint"]["changed"],
        json!(true)
    );
}
