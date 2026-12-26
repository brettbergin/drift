//! A folder's packages and its effects lock, as commands: what the
//! packages a folder imports reach, the lock written and read back,
//! and the summaries of a folder with what its packages reach among
//! its doors. What `drift-flow` works out is tested there; the app
//! and its packages are its fixture
//! (`drift-flow/tests/apps/packages`), read and never run.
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

fn fixture() -> PathBuf {
    checkout().join("engine/crates/drift-flow/tests/apps/packages")
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A copy of the fixture, the app and its packages beside it, gone
/// when this is dropped.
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
            "drift-kernel-packages-{}-{}",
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

    fn lock(&self) -> PathBuf {
        self.app().join(".drift/effects.lock")
    }

    /// Takes the packages away: a machine with nothing installed.
    fn uninstall(&self) {
        fs::remove_dir_all(self.0.join("site-packages")).unwrap();
    }

    fn open(&self) -> (Engine, u64) {
        let root = checkout();
        let mut engine = Engine::new();
        run(
            &mut engine,
            "syntax.configure",
            json!({"packs": root.join("packs"), "grammars": root.join("build/grammars")}),
        );
        let opened = run(&mut engine, "workspace.open", json!({"path": self.app()}));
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

/// Reads a folder's packages and waits for it: the read's number.
fn packaged(engine: &mut Engine, args: Value) -> u64 {
    let id = run(engine, "flow.packages_start", args)["packages"]
        .as_u64()
        .expect("a read");
    run(engine, "flow.packages_wait", json!({"packages": id}));
    id
}

fn poll(engine: &mut Engine, id: u64) -> Value {
    let polled = run(engine, "flow.packages_poll", json!({"packages": id}));
    assert_eq!(polled["done"], json!(true), "{polled}");
    assert_eq!(polled["phase"], json!("done"), "{polled}");
    polled
}

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("no list: {value}"))
        .iter()
        .map(|line| line.as_str().unwrap())
        .collect()
}

/// Each name the folder calls on a line, with how it is known:
/// `name origin: effect, effect?` (`?`: not certain).
fn names(polled: &Value) -> Vec<String> {
    let mut lines = Vec::new();
    for package in polled["packages"].as_array().unwrap() {
        for name in package["names"].as_array().unwrap() {
            let effects: Vec<String> = name["effects"]
                .as_array()
                .unwrap()
                .iter()
                .map(|effect| {
                    format!(
                        "{}{}",
                        effect["effect"].as_str().unwrap(),
                        if effect["certain"] == json!(true) {
                            ""
                        } else {
                            "?"
                        }
                    )
                })
                .collect();
            lines.push(format!(
                "{} {}: {}",
                name["name"].as_str().unwrap(),
                name["origin"].as_str().unwrap(),
                effects.join(", ")
            ));
        }
    }
    lines
}

const READ: &[&str] = &[
    "absent.call read: ",
    "crowd.calm read: ",
    "crowd.pair read: proc?",
    "crowd.start read: ",
    "fakehttp.Session read: env, net.http",
    "fakehttp.get read: env, net.http",
    "fakehttp.helpers.CaseDict read: ",
    "fakehttp.helpers.quote read: ",
    "mixed.fast read: native",
    "mixed.slow read: ",
    "single.double read: ",
    "single.stamp read: clock",
    "speedy.go read: native",
    "wrapper.fetch read: env, net.http",
    "wrapper.label read: ",
];

#[test]
fn a_folders_packages_are_read_where_they_are_installed() {
    let tree = Tree::new();
    let (mut engine, workspace) = tree.open();
    let id = packaged(&mut engine, json!({"workspace": workspace}));
    let polled = poll(&mut engine, id);
    assert_eq!(names(&polled), READ, "{polled}");
    assert_eq!(polled["locked"], json!(false));
    assert_eq!(polled["live"], json!(false));
    assert_eq!(polled["lock"], json!(".drift/effects.lock"));
    assert_eq!(strings(&polled["unknown"]), ["absent"]);
    // With no lock nothing is "not in the lock".
    assert_eq!(strings(&polled["unrecorded"]), [] as [&str; 0]);
    assert_eq!(polled["stale"], json!([]));
    let fakehttp = polled["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|package| package["name"] == json!("fakehttp"))
        .expect("fakehttp");
    assert_eq!(fakehttp["version"], json!("1.2.3"));
    assert_eq!(fakehttp["how"], json!("read"));
    assert_eq!(fakehttp["direct"], json!(true));
    assert_eq!(strings(&fakehttp["reaches"]), ["env", "net.http"]);
    // The chain is given when it is asked for, and not otherwise.
    assert!(fakehttp["names"][0]["effects"][0].get("chain").is_none());
    let chained = run(
        &mut engine,
        "flow.packages_poll",
        json!({"packages": id, "chains": true}),
    );
    let chain = chained["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|package| package["name"] == json!("fakehttp"))
        .unwrap()["names"]
        .as_array()
        .unwrap()
        .iter()
        .find(|name| name["name"] == json!("fakehttp.get"))
        .unwrap()["effects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|effect| effect["effect"] == json!("net.http"))
        .unwrap()["chain"]
        .clone();
    let chain = strings(&chain);
    assert!(chain.len() >= 2, "{chain:?}");
    assert!(chain[0].contains("fakehttp"), "{chain:?}");
    assert!(
        chain.last().unwrap().contains("http.client.HTTPConnection"),
        "{chain:?}"
    );
}

#[test]
fn the_lock_is_written_as_the_fixture_has_it_and_read_back() {
    let tree = Tree::new();
    let (mut engine, workspace) = tree.open();
    let none = run(
        &mut engine,
        "flow.lock_read",
        json!({"workspace": workspace}),
    );
    assert_eq!(none["exists"], json!(false));
    assert_eq!(none["packages"], json!([]));

    let id = packaged(&mut engine, json!({"workspace": workspace}));
    let wrote = run(
        &mut engine,
        "flow.lock_write",
        json!({"workspace": workspace, "packages": id}),
    );
    assert_eq!(wrote["written"], json!(true), "{wrote}");
    assert_eq!(wrote["path"], json!(".drift/effects.lock"));
    assert_eq!(wrote["packages"], json!(6));
    assert_eq!(strings(&wrote["unknown"]), ["absent"]);
    let text = fs::read_to_string(tree.lock()).unwrap();
    assert_eq!(
        text,
        fs::read_to_string(fixture().join("expected.lock")).unwrap()
    );
    assert_eq!(wrote["bytes"], json!(text.len()));
    let changes = &wrote["changes"];
    assert_eq!(
        strings(&changes["packages_added"]),
        ["crowd", "fakehttp", "mixed", "single", "speedy", "wrapper"]
    );
    assert!(
        strings(&changes["lines"])
            .iter()
            .any(|line| line.contains("fakehttp") && line.contains("1.2.3")),
        "{changes}"
    );

    let read = run(
        &mut engine,
        "flow.lock_read",
        json!({"workspace": workspace}),
    );
    assert_eq!(read["exists"], json!(true));
    assert_eq!(read["problems"], json!([]));
    let single = &read["packages"][3];
    assert_eq!(single["name"], json!("single"));
    assert_eq!(single["how"], json!("read"));
    assert_eq!(single["version"], json!("2.0"));
    assert_eq!(
        single["names"][1],
        json!({
            "name": "single.stamp",
            "effects": [{"effect": "clock", "certain": true, "via": "time.time"}],
            "unresolved": false,
        })
    );

    // Written again from a new read, it is the same bytes: nothing is
    // written, and nothing changed.
    let id = packaged(&mut engine, json!({"workspace": workspace, "live": true}));
    let again = run(
        &mut engine,
        "flow.lock_write",
        json!({"workspace": workspace, "packages": id}),
    );
    assert_eq!(again["written"], json!(false), "{again}");
    assert_eq!(again["live"], json!(true));
    assert_eq!(again["changes"]["lines"], json!([]));
    assert_eq!(fs::read_to_string(tree.lock()).unwrap(), text);
}

#[test]
fn a_dry_run_says_what_writing_the_lock_would_change_and_writes_nothing() {
    let tree = Tree::new();
    let (mut engine, workspace) = tree.open();
    let id = packaged(&mut engine, json!({"workspace": workspace}));
    let dry = run(
        &mut engine,
        "flow.lock_write",
        json!({"workspace": workspace, "packages": id, "dry_run": true}),
    );
    assert_eq!(dry["written"], json!(false), "{dry}");
    assert_eq!(dry["differs"], json!(true));
    assert_eq!(dry["packages"], json!(6));
    assert!(!tree.lock().exists());
    let wrote = run(
        &mut engine,
        "flow.lock_write",
        json!({"workspace": workspace, "packages": id}),
    );
    assert_eq!(
        (wrote["written"].clone(), wrote["differs"].clone()),
        (json!(true), json!(true))
    );
    assert_eq!(wrote["changes"], dry["changes"]);
    let again = run(
        &mut engine,
        "flow.lock_write",
        json!({"workspace": workspace, "packages": id, "dry_run": true}),
    );
    assert_eq!(again["differs"], json!(false), "{again}");
}

#[test]
fn with_the_lock_a_machine_with_nothing_installed_answers_the_same() {
    let tree = Tree::new();
    fs::create_dir_all(tree.lock().parent().unwrap()).unwrap();
    fs::copy(fixture().join("expected.lock"), tree.lock()).unwrap();
    let (mut engine, workspace) = tree.open();
    let id = packaged(&mut engine, json!({"workspace": workspace}));
    let here = poll(&mut engine, id);
    let summed_here = summary(&mut engine, workspace);
    drop(engine);

    tree.uninstall();
    let (mut engine, workspace) = tree.open();
    let id = packaged(&mut engine, json!({"workspace": workspace}));
    let bare = poll(&mut engine, id);
    assert_eq!(bare["locked"], json!(true));
    assert_eq!(names(&bare), names(&here));
    let locked: Vec<String> = READ
        .iter()
        .map(|line| {
            if line.starts_with("absent.") {
                (*line).to_string()
            } else {
                line.replace(" read:", " lock:")
            }
        })
        .collect();
    assert_eq!(names(&bare), locked, "{bare}");
    assert_eq!(strings(&bare["unknown"]), ["absent"]);
    assert_eq!(bare["stale"], json!([]));
    assert_eq!(bare["parsed"], json!(0));
    assert_eq!(summary(&mut engine, workspace), summed_here);
}

/// Each function's effects on a line, `place effect sure|unsure`, and
/// what the summary says of the folder's packages.
fn summary(engine: &mut Engine, workspace: u64) -> (Vec<String>, Value) {
    let id = run(
        engine,
        "flow.summary_start",
        json!({"workspace": workspace}),
    )["summary"]
        .as_u64()
        .expect("a summary");
    run(engine, "flow.summary_wait", json!({"summary": id}));
    let polled = run(engine, "flow.summary_poll", json!({"summary": id}));
    assert_eq!(polled["done"], json!(true), "{polled}");
    let mut lines = Vec::new();
    for function in polled["functions"].as_array().unwrap() {
        for effect in function["effects"].as_array().unwrap() {
            lines.push(format!(
                "{} {} {}",
                function["place"].as_str().unwrap(),
                effect["effect"].as_str().unwrap(),
                if effect["sure"] == json!(true) {
                    "sure"
                } else {
                    "unsure"
                },
            ));
        }
    }
    (lines, polled["packages"].clone())
}

#[test]
fn a_summary_has_what_the_folders_packages_reach() {
    let tree = Tree::new();
    let (mut engine, workspace) = tree.open();
    let (lines, packages) = summary(&mut engine, workspace);
    assert_eq!(
        lines,
        [
            "main.py::sync env sure",
            "main.py::sync net.http sure",
            "main.py::relay env sure",
            "main.py::relay net.http sure",
            "main.py::clock clock sure",
            "main.py::native native sure",
            "main.py::workers proc unsure",
            "main.py::elsewhere env sure",
        ],
        "{packages}"
    );
    assert_eq!(packages["locked"], json!(false));
    assert_eq!(strings(&packages["unknown"]), ["absent"]);

    // Why: the door is the package's name, with where it comes from
    // and the runtime's door it reaches; then the calls inside the
    // package.
    let id = run(
        &mut engine,
        "flow.summary_start",
        json!({"workspace": workspace}),
    )["summary"]
        .as_u64()
        .unwrap();
    run(&mut engine, "flow.summary_wait", json!({"summary": id}));
    let why = run(
        &mut engine,
        "flow.why",
        json!({"summary": id, "file": "main.py", "line": 27, "column": 20}),
    );
    assert_eq!(why["call"]["callee"], json!("wrapper.fetch"));
    let effect = why["call"]["effects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|effect| effect["effect"] == json!("net.http"))
        .unwrap_or_else(|| panic!("no net.http: {why}"));
    let door = &effect["door"];
    assert_eq!(door["origin"], json!("read"), "{why}");
    assert_eq!(door["certain"], json!(true));
    assert_eq!(
        door["package"],
        json!({
            "name": "wrapper",
            "version": "0.5",
            "how": "read",
            "via": "http.client.HTTPConnection",
        })
    );
    assert_eq!(
        strings(&effect["lines"]),
        [
            "main.py:28  relay reaches wrapper.fetch: net.http (read of its package)",
            "wrapper/__init__.py:6  fetch calls fakehttp.get",
            "fakehttp/api.py:10  get calls request",
            "fakehttp/api.py:6  request calls session.request",
            "fakehttp/sessions.py:24  Session.request calls self.send",
            "fakehttp/sessions.py:27  Session.send calls self.adapter.send",
            "fakehttp/adapters.py:9  Adapter.send calls self.connect",
            "fakehttp/adapters.py:14  Adapter.connect reaches http.client.HTTPConnection: net.http",
        ]
    );

    // A call inside the package that was worked out by a name alone
    // makes the door not certain, and the effect not sure.
    let why = run(
        &mut engine,
        "flow.why",
        json!({"summary": id, "file": "main.py", "line": 39, "column": 38}),
    );
    assert_eq!(why["call"]["callee"], json!("crowd.pair"), "{why}");
    let effect = &why["call"]["effects"][0];
    assert_eq!(effect["effect"], json!("proc"));
    assert_eq!(effect["sure"], json!(false));
    assert_eq!(effect["door"]["certain"], json!(false));
    assert_eq!(effect["door"]["origin"], json!("read"));
}

#[test]
fn a_lock_stands_over_what_is_installed_and_a_persons_entry_is_kept() {
    let tree = Tree::new();
    fs::create_dir_all(tree.lock().parent().unwrap()).unwrap();
    // A person says what `absent` does, and the lock says `single`
    // reaches nothing: both stand over what is installed.
    let text = fs::read_to_string(fixture().join("expected.lock"))
        .unwrap()
        .replace(
            "effects = [\n    { effect = \"clock\", certain = true, via = \"time.time\" },\n]",
            "effects = []",
        )
        + "\n[[package]]\nlanguage = \"python\"\nname = \"absent\"\nhow = \"declared\"\neffects = [\"db\"]\n";
    fs::write(tree.lock(), text).unwrap();
    let (mut engine, workspace) = tree.open();
    let id = packaged(&mut engine, json!({"workspace": workspace}));
    let polled = poll(&mut engine, id);
    let said = names(&polled);
    assert!(
        said.contains(&"absent.call declared: db".to_string()),
        "{said:?}"
    );
    assert!(
        said.contains(&"single.stamp lock: ".to_string()),
        "{said:?}"
    );
    assert_eq!(strings(&polled["unknown"]), [] as [&str; 0]);
    let (lines, _) = summary(&mut engine, workspace);
    assert!(
        lines.contains(&"main.py::elsewhere db sure".to_string()),
        "{lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.starts_with("main.py::clock")),
        "{lines:?}"
    );

    // Read live and written again: drift's entry is as installed, and
    // the person's is still there.
    let id = packaged(&mut engine, json!({"workspace": workspace, "live": true}));
    let wrote = run(
        &mut engine,
        "flow.lock_write",
        json!({"workspace": workspace, "packages": id}),
    );
    assert_eq!(wrote["written"], json!(true), "{wrote}");
    assert_eq!(
        strings(&wrote["changes"]["lines"]),
        ["single.stamp gains clock"],
        "{wrote}"
    );
    let text = fs::read_to_string(tree.lock()).unwrap();
    assert!(
        text.contains("name = \"absent\"\nhow = \"declared\"\neffects = [\"db\"]"),
        "{text}"
    );
}

#[test]
fn a_lock_is_not_written_from_what_is_not_there() {
    let tree = Tree::new();
    let other = Tree::new();
    let (mut engine, workspace) = tree.open();
    assert_eq!(
        refused(
            &mut engine,
            "flow.packages_poll",
            json!({"packages": 999_999})
        ),
        "no_such_packages"
    );
    assert_eq!(
        refused(
            &mut engine,
            "flow.lock_write",
            json!({"workspace": workspace, "packages": 999_999})
        ),
        "no_such_packages"
    );
    let elsewhere = run(&mut engine, "workspace.open", json!({"path": other.app()}))["id"]
        .as_u64()
        .unwrap();
    run(
        &mut engine,
        "workspace.wait",
        json!({"workspace": elsewhere}),
    );
    let id = packaged(&mut engine, json!({"workspace": elsewhere}));
    assert_eq!(
        refused(
            &mut engine,
            "flow.lock_write",
            json!({"workspace": workspace, "packages": id})
        ),
        "bad_arguments"
    );
    // A lock that cannot be read in full is left alone.
    fs::create_dir_all(tree.lock().parent().unwrap()).unwrap();
    fs::write(tree.lock(), "version = 1\n\n[[package]]\nname = 3\n").unwrap();
    let id = packaged(&mut engine, json!({"workspace": workspace}));
    let polled = run(&mut engine, "flow.packages_poll", json!({"packages": id}));
    assert!(
        strings(&polled["problems"])
            .iter()
            .any(|why| why.starts_with(".drift/effects.lock")),
        "{polled}"
    );
    assert_eq!(
        refused(
            &mut engine,
            "flow.lock_write",
            json!({"workspace": workspace, "packages": id})
        ),
        "not_written"
    );
    assert_eq!(
        fs::read_to_string(tree.lock()).unwrap(),
        "version = 1\n\n[[package]]\nname = 3\n"
    );
    run(&mut engine, "flow.packages_cancel", json!({"packages": id}));
    assert_eq!(
        refused(&mut engine, "flow.packages_poll", json!({"packages": id})),
        "no_such_packages"
    );
}

/// Takes the census over capabilities and waits for it: what it says.
fn census(engine: &mut Engine, args: Value) -> Value {
    let id = run(engine, "flow.capabilities_start", args)["capabilities"]
        .as_u64()
        .expect("a census");
    run(
        engine,
        "flow.capabilities_wait",
        json!({"capabilities": id}),
    );
    let polled = run(
        engine,
        "flow.capabilities_poll",
        json!({"capabilities": id}),
    );
    assert_eq!(polled["done"], json!(true), "{polled}");
    polled
}

/// The way at `place` of the capability `name`, and the group it is in.
fn way<'a>(polled: &'a Value, name: &str, place: &str) -> (&'a Value, &'a Value) {
    let capability = polled["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|found| found["name"] == name)
        .unwrap_or_else(|| panic!("no {name} in {polled}"));
    for group in capability["groups"].as_array().unwrap() {
        for way in group["ways"].as_array().unwrap() {
            if way["place"] == place {
                return (group, way);
            }
        }
    }
    panic!("no way {place} in {capability}")
}

#[test]
fn the_census_over_capabilities_counts_a_packages_names_as_ways_through_it() {
    let tree = Tree::new();
    let (mut engine, workspace) = tree.open();
    // With no summary handed, the census reads the folder as a
    // summary does: its packages too.
    let live = census(&mut engine, json!({"workspace": workspace}));
    let (group, sync) = way(&live, "http", "main.py::sync");
    assert_eq!(
        json!({
            "via": group["via"], "from": group["from"],
            "version": group["version"], "language": group["language"],
        }),
        json!({"via": "fakehttp", "from": "package", "version": "1.2.3", "language": "python"})
    );
    assert_eq!(
        (&sync["via"], &sync["from"], &sync["version"]),
        (&json!("fakehttp"), &json!("package"), &json!("1.2.3"))
    );
    // Read now, and confirmed by no person: said, and not counted as
    // sure (docs/capabilities.md, "Confirmed").
    assert_eq!(
        (&sync["sites"], &sync["sure_sites"]),
        (&json!(2), &json!(0))
    );
    assert_eq!(
        sync["shown"][0],
        json!({
            "effect": "net.http",
            "module": "fakehttp",
            "name": "get",
            "at": {"line": 15, "column": 11, "end_line": 15, "end_column": 23},
            "text": "page = fakehttp.get(url)",
            "indent": 4,
            "call": true,
            "native": false,
            "sure": true,
            "origin": "read",
            "certain": true,
            "holds": false,
            "package": {"name": "fakehttp", "version": "1.2.3", "how": "read"},
        })
    );
    // By a method's name inside the package, and only read now: said,
    // and not counted as sure.
    let (group, workers) = way(&live, "subprocess", "main.py::workers");
    assert_eq!(
        (&group["via"], &group["from"]),
        (&json!("crowd"), &json!("package"))
    );
    assert_eq!(
        (&workers["sites"], &workers["sure_sites"], &workers["sure"]),
        (&json!(1), &json!(0), &json!(false))
    );
    let site = &workers["shown"][0];
    assert_eq!(
        (
            &site["sure"],
            &site["origin"],
            &site["certain"],
            &site["holds"]
        ),
        (&json!(true), &json!("read"), &json!(false), &json!(false))
    );
    // A chain says the package's own calls, as `flow.why` does.
    let id = run(
        &mut engine,
        "flow.capabilities_start",
        json!({"workspace": workspace}),
    )["capabilities"]
        .as_u64()
        .unwrap();
    run(
        &mut engine,
        "flow.capabilities_wait",
        json!({"capabilities": id}),
    );
    let chained = run(
        &mut engine,
        "flow.capabilities_poll",
        json!({"capabilities": id, "capability": "subprocess", "chains": true}),
    );
    let (_, workers) = way(&chained, "subprocess", "main.py::workers");
    let lines = strings(&workers["chains"][0]["lines"]);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("Shell.flip reaches subprocess.run: proc")),
        "{lines:?}"
    );

    // Handed a summary that is done, the same: one read, both ways.
    let summary = run(
        &mut engine,
        "flow.summary_start",
        json!({"workspace": workspace}),
    )["summary"]
        .as_u64()
        .unwrap();
    run(
        &mut engine,
        "flow.summary_wait",
        json!({"summary": summary}),
    );
    let handed = census(
        &mut engine,
        json!({"workspace": workspace, "summary": summary}),
    );
    assert_eq!(handed["capabilities"], live["capabilities"]);

    // The lock written: it records what `crowd.pair` does as drift
    // worked it out, by a method's name (`certain = false`), and a
    // guess recorded is still a guess: the site does not hold.
    let id = packaged(&mut engine, json!({"workspace": workspace}));
    run(
        &mut engine,
        "flow.lock_write",
        json!({"workspace": workspace, "packages": id}),
    );
    let locked = census(&mut engine, json!({"workspace": workspace}));
    let (_, workers) = way(&locked, "subprocess", "main.py::workers");
    assert_eq!(
        (&workers["sites"], &workers["sure_sites"], &workers["sure"]),
        (&json!(1), &json!(0), &json!(false))
    );
    let site = &workers["shown"][0];
    assert_eq!(
        (
            &site["sure"],
            &site["origin"],
            &site["certain"],
            &site["holds"]
        ),
        (&json!(true), &json!("lock"), &json!(false), &json!(false))
    );
    assert_eq!(site["package"]["how"], json!("lock"));
    // And with nothing installed, by the lock alone, the same.
    tree.uninstall();
    let alone = census(&mut engine, json!({"workspace": workspace}));
    assert_eq!(alone["capabilities"], locked["capabilities"]);
}

#[test]
fn what_a_folder_leaves_out_is_listed_in_no_summary_and_is_no_way() {
    let tree = Tree::new();
    let app = tree.app();
    fs::create_dir_all(app.join("thirdparty")).unwrap();
    fs::write(
        app.join("thirdparty/six.py"),
        "import os\n\n\ndef home():\n    return os.getenv(\"HOME\")\n",
    )
    .unwrap();
    fs::create_dir_all(app.join("gen")).unwrap();
    fs::write(
        app.join("gen/stubs.py"),
        "import os\n\n\ndef stub():\n    return os.getenv(\"STUB\")\n",
    )
    .unwrap();
    fs::write(
        app.join(".drift/flow.toml"),
        "ignore = [\"gen/**\"]\n\n[dependencies]\npython = [\"../site-packages\"]\n",
    )
    .unwrap();
    let (mut engine, workspace) = tree.open();
    let id = run(
        &mut engine,
        "flow.summary_start",
        json!({"workspace": workspace}),
    )["summary"]
        .as_u64()
        .unwrap();
    run(&mut engine, "flow.summary_wait", json!({"summary": id}));
    let polled = run(
        &mut engine,
        "flow.summary_poll",
        json!({"summary": id, "effect": "env", "limit": 500}),
    );
    assert_eq!(polled["left_out"], json!(2), "{polled}");
    let files: Vec<&str> = polled["functions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|function| function["file"].as_str().unwrap())
        .collect();
    assert!(files.contains(&"main.py"), "{files:?}");
    assert!(
        !files
            .iter()
            .any(|file| file.starts_with("thirdparty/") || file.starts_with("gen/")),
        "{files:?}"
    );
    // Asked for by its file, a file left out says what it has: it was
    // read like any other.
    let one = run(
        &mut engine,
        "flow.summary_poll",
        json!({"summary": id, "file": "thirdparty/six.py"}),
    );
    assert_eq!(one["total"], json!(1), "{one}");
    assert_eq!(one["functions"][0]["function"], json!("home"));
    // And neither is a way of reading the configuration.
    let counted = census(&mut engine, json!({"workspace": workspace, "summary": id}));
    let config = counted["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|found| found["name"] == "config")
        .expect("config");
    let places: Vec<&str> = config["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|group| group["ways"].as_array().unwrap())
        .map(|way| way["place"].as_str().unwrap())
        .collect();
    assert!(places.contains(&"main.py::elsewhere"), "{places:?}");
    assert!(
        !places
            .iter()
            .any(|place| place.starts_with("thirdparty/") || place.starts_with("gen/")),
        "{places:?}"
    );
}

/// What `flow.effects` says of main.py: each site as `effect name
/// origin line`, the line from 1.
fn effect_lines(answer: &Value) -> Vec<String> {
    answer["effects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|site| {
            format!(
                "{} {}.{} {} {}",
                site["effect"].as_str().unwrap(),
                site["module"].as_str().unwrap(),
                site["name"].as_str().unwrap(),
                site["origin"].as_str().unwrap(),
                site["at"]["line"].as_u64().unwrap() + 1
            )
        })
        .collect()
}

#[test]
fn a_files_effects_have_its_packages_sites_once_the_folders_read_is_done() {
    let tree = Tree::new();
    let (mut engine, workspace) = tree.open();
    let main = tree.app().join("main.py");
    let path = main.to_string_lossy().into_owned();

    // No read of the packages: the runtime's own doors, by the table.
    let before = run(&mut engine, "flow.effects", json!({"path": path}));
    assert_eq!(before["table_only"], json!(true), "{before}");
    let table = effect_lines(&before);
    assert!(
        table.iter().all(|line| line.contains(" table ")),
        "{table:?}"
    );
    assert!(
        table.contains(&"env os.getenv table 44".to_owned()),
        "{table:?}"
    );

    // The read done: each call of a package's name that reaches a door
    // is a site, with its package; the table's sites are as they were.
    packaged(&mut engine, json!({"workspace": workspace}));
    let after = run(&mut engine, "flow.effects", json!({"path": path}));
    assert_eq!(after["table_only"], json!(false), "{after}");
    let lines = effect_lines(&after);
    for line in &table {
        assert!(lines.contains(line), "{line} in {lines:?}");
    }
    assert!(
        lines.contains(&"net.http fakehttp.get read 16".to_owned()),
        "{lines:?}"
    );
    let get = after["effects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|site| site["name"] == json!("get") && site["module"] == json!("fakehttp"))
        .unwrap();
    assert_eq!(get["package"]["name"], json!("fakehttp"), "{get}");
    assert_eq!(get["package"]["how"], json!("read"), "{get}");
    assert!(get["certain"].is_boolean(), "{get}");
    // In the order of the file.
    let starts: Vec<u64> = after["effects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|site| site["bytes"][0].as_u64().unwrap())
        .collect();
    assert!(starts.windows(2).all(|two| two[0] <= two[1]), "{starts:?}");

    // A text that is not what was read: the table alone, as before.
    let text = fs::read_to_string(&main).unwrap() + "\n\ndef more():\n    return 1\n";
    let changed = run(
        &mut engine,
        "flow.effects",
        json!({"path": path, "text": text}),
    );
    assert_eq!(changed["table_only"], json!(true), "{changed}");
    assert_eq!(effect_lines(&changed), table);
}

/// The packages a census says are waiting for a person: their calls
/// reach what a capability is, by what drift read, and nobody confirmed
/// it (docs/capabilities.md, "Confirmed").
fn waiting(polled: &Value) -> Vec<(String, String, Vec<String>)> {
    polled["unconfirmed"]
        .as_array()
        .map(|all| {
            all.iter()
                .map(|one| {
                    (
                        one["package"].as_str().unwrap_or("").to_string(),
                        one["how"].as_str().unwrap_or("").to_string(),
                        one["effects"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|effect| effect["effect"].as_str().unwrap_or("").to_string())
                            .collect(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_person_confirms_what_drift_read_of_a_package_and_only_then_its_calls_count() {
    let tree = Tree::new();
    let (mut engine, workspace) = tree.open();
    let fakehttp = (
        "fakehttp".to_string(),
        "read".to_string(),
        vec!["net.http".to_string()],
    );
    // Read where it is installed: said as waiting, and not sure.
    let live = census(&mut engine, json!({"workspace": workspace}));
    assert!(waiting(&live).contains(&fakehttp), "{:?}", waiting(&live));
    let (_, sync) = way(&live, "http", "main.py::sync");
    assert_eq!(sync["sure_sites"], json!(0));
    // Nothing to confirm before the lock records it.
    assert_eq!(
        refused(
            &mut engine,
            "flow.capabilities_confirm",
            json!({"workspace": workspace, "package": "fakehttp"})
        ),
        "bad_confirmation"
    );
    // Recorded: still waiting, now by the lock.
    let id = packaged(&mut engine, json!({"workspace": workspace}));
    run(
        &mut engine,
        "flow.lock_write",
        json!({"workspace": workspace, "packages": id}),
    );
    let id = run(
        &mut engine,
        "flow.capabilities_start",
        json!({"workspace": workspace}),
    )["capabilities"]
        .as_u64()
        .unwrap();
    run(
        &mut engine,
        "flow.capabilities_wait",
        json!({"capabilities": id}),
    );
    let page = run(
        &mut engine,
        "flow.capabilities_review",
        json!({"capabilities": id, "limit": 1}),
    );
    assert_eq!(page["offset"], json!(0));
    assert_eq!(page["unconfirmed"].as_array().map(Vec::len), Some(1));
    let all = run(
        &mut engine,
        "flow.capabilities_review",
        json!({"capabilities": id}),
    );
    let listed = waiting(&all);
    assert!(
        listed.contains(&(
            "fakehttp".to_string(),
            "lock".to_string(),
            vec!["net.http".to_string()]
        )),
        "{listed:?}"
    );
    assert_eq!(all["more"], json!(0));
    let one = all["unconfirmed"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["package"] == "fakehttp")
        .unwrap();
    assert_eq!(
        one["command"],
        json!("drift capabilities confirm fakehttp net.http")
    );
    // A confirmation is of an effect by its exact name.
    assert_eq!(
        refused(
            &mut engine,
            "flow.capabilities_confirm",
            json!({"workspace": workspace, "package": "fakehttp", "effects": ["net"]})
        ),
        "bad_confirmation"
    );
    let before = fs::read_to_string(tree.lock()).unwrap();
    // Confirmed: written, and its calls count.
    let confirmed = run(
        &mut engine,
        "flow.capabilities_confirm",
        json!({"workspace": workspace, "package": "fakehttp", "effects": ["net.http"]}),
    );
    assert_eq!(
        (
            &confirmed["package"],
            &confirmed["added"],
            &confirmed["confirmed"],
            &confirmed["written"],
            &confirmed["waits_for_seal"]
        ),
        (
            &json!("fakehttp"),
            &json!(["net.http"]),
            &json!(["net.http"]),
            &json!(true),
            &json!(false)
        )
    );
    assert_eq!(
        strings(&confirmed["lines"]),
        ["fakehttp: net.http is confirmed"]
    );
    let lock = fs::read_to_string(tree.lock()).unwrap();
    assert!(lock.contains("confirmed = [\"net.http\"]"), "{lock}");
    let now = census(&mut engine, json!({"workspace": workspace}));
    assert!(!waiting(&now).iter().any(|one| one.0 == "fakehttp"));
    let (_, sync) = way(&now, "http", "main.py::sync");
    assert_eq!(sync["sure_sites"], json!(2));
    assert_eq!(
        (&sync["shown"][0]["holds"], &sync["shown"][0]["confirmed"]),
        (&json!(true), &json!(true))
    );
    // Again: nothing to write.
    let again = run(
        &mut engine,
        "flow.capabilities_confirm",
        json!({"workspace": workspace, "package": "fakehttp", "effects": ["net.http"]}),
    );
    assert_eq!(
        (&again["added"], &again["written"]),
        (&json!([]), &json!(false))
    );
    // Taken back: the lock is as it was.
    let taken = run(
        &mut engine,
        "flow.capabilities_unconfirm",
        json!({"workspace": workspace, "package": "fakehttp"}),
    );
    assert_eq!(
        (&taken["removed"], &taken["confirmed"], &taken["written"]),
        (&json!(["net.http"]), &json!([]), &json!(true))
    );
    assert_eq!(fs::read_to_string(tree.lock()).unwrap(), before);
    // A package the lock does not have is refused.
    assert_eq!(
        refused(
            &mut engine,
            "flow.capabilities_unconfirm",
            json!({"workspace": workspace, "package": "requests"})
        ),
        "bad_confirmation"
    );
}
