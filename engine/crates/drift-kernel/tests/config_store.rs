//! The settings database (`config.*`): seeded with what drift comes
//! with, a person's entries over those, the files drift read before
//! taken in once.

use std::fs;
use std::path::PathBuf;

use drift_kernel::Engine;
use serde_json::{Value, json};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("drift-config-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("a scratch folder");
        Self(root)
    }

    fn db(&self) -> PathBuf {
        self.0.join("data").join("drift.sqlite")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name}: {}: {}", error.code, error.message))
}

fn opened(scratch: &Scratch) -> Engine {
    let mut engine = Engine::new();
    run(&mut engine, "config.open", json!({"path": scratch.db()}));
    engine
}

fn get(engine: &mut Engine, kind: &str, name: &str) -> Value {
    run(engine, "config.get", json!({"kind": kind, "name": name}))
}

#[test]
fn nothing_is_kept_until_a_shell_says_where() {
    let mut engine = Engine::new();
    for (name, args) in [
        (
            "config.get",
            json!({"kind": "setting", "name": "editor.soft_wrap"}),
        ),
        ("config.list", json!({"kind": "setting"})),
        (
            "config.set",
            json!({"kind": "setting", "name": "a", "value": 1}),
        ),
        ("config.reset", json!({"kind": "setting"})),
        ("config.changed", json!({})),
        ("config.export", json!({})),
        ("config.import", json!({})),
    ] {
        let error = engine.run(name, args).expect_err(name);
        assert_eq!(error.code, "no_config", "{name}");
    }
}

#[test]
fn a_new_database_is_seeded_with_what_drift_comes_with() {
    let scratch = Scratch::new("seeded");
    let mut engine = Engine::new();
    let first = run(&mut engine, "config.open", json!({"path": scratch.db()}));
    assert_eq!(first["seeded"], json!(true));
    assert!(scratch.db().is_file());

    let wrap = get(&mut engine, "setting", "editor.soft_wrap");
    assert_eq!(
        wrap,
        json!({"name": "editor.soft_wrap", "value": false, "origin": "seed", "seed": false})
    );
    for (name, value) in [
        ("ai.provider", json!("copilot")),
        ("ai.local_port", json!(1234)),
    ] {
        assert_eq!(
            get(&mut engine, "setting", name),
            json!({"name": name, "value": value, "origin": "seed", "seed": value})
        );
    }
    let settings = run(&mut engine, "config.list", json!({"kind": "setting"}));
    assert_eq!(settings["entries"].as_array().map(Vec::len), Some(23));
    let themes = run(&mut engine, "config.list", json!({"kind": "theme"}));
    let themes = themes["entries"].as_array().expect("themes");
    assert_eq!(themes.len(), 11);
    let nord = themes
        .iter()
        .find(|theme| theme["name"] == "Nord")
        .expect("Nord");
    assert_eq!(nord["value"]["background"], json!("#2e3440"));
    assert_eq!(nord["value"]["palette"].as_array().map(Vec::len), Some(16));

    // Opened again, by this drift or another, nothing is seeded twice.
    let mut other = Engine::new();
    let again = run(&mut other, "config.open", json!({"path": scratch.db()}));
    assert_eq!(again["seeded"], json!(false));
    assert_eq!(again["revision"], first["revision"]);
}

#[test]
fn what_a_person_sets_counts_over_the_seed_and_outlives_the_run() {
    let scratch = Scratch::new("set");
    let mut engine = opened(&scratch);
    run(
        &mut engine,
        "config.set",
        json!({"kind": "setting", "name": "editor.soft_wrap", "value": true}),
    );
    drop(engine);

    let mut engine = opened(&scratch);
    assert_eq!(
        get(&mut engine, "setting", "editor.soft_wrap"),
        json!({"name": "editor.soft_wrap", "value": true, "origin": "user", "seed": false})
    );
    // An entry drift comes with nothing for.
    run(
        &mut engine,
        "config.set",
        json!({"kind": "key", "name": "pane.zoom", "value": "f6"}),
    );
    assert_eq!(
        get(&mut engine, "key", "pane.zoom"),
        json!({"name": "pane.zoom", "value": "f6", "origin": "user", "seed": null})
    );
    assert_eq!(
        get(&mut engine, "key", "pane.none"),
        json!({"name": "pane.none", "value": null, "origin": null, "seed": null})
    );
}

#[test]
fn set_to_what_drift_comes_with_an_entry_is_the_seeds_again() {
    let scratch = Scratch::new("same");
    let mut engine = opened(&scratch);
    let set = |engine: &mut Engine, value: Value| {
        run(
            engine,
            "config.set",
            json!({"kind": "setting", "name": "appearance.font_size", "value": value}),
        );
    };
    set(&mut engine, json!(18));
    assert_eq!(
        get(&mut engine, "setting", "appearance.font_size")["origin"],
        "user"
    );
    set(&mut engine, json!(14));
    assert_eq!(
        get(&mut engine, "setting", "appearance.font_size"),
        json!({"name": "appearance.font_size", "value": 14, "origin": "seed", "seed": 14})
    );
    assert_eq!(
        run(&mut engine, "config.export", json!({}))["kinds"],
        json!({})
    );
}

#[test]
fn reset_takes_away_one_entry_or_a_whole_kind_and_never_the_seed() {
    let scratch = Scratch::new("reset");
    let mut engine = opened(&scratch);
    let defaults = run(&mut engine, "config.list", json!({"kind": "setting"}));
    for (name, value) in [
        ("ai.provider", json!("local")),
        ("ai.local_port", json!(11434)),
        ("editor.soft_wrap", json!(true)),
        ("git.enabled", json!(false)),
        ("flow.group_by", json!("file")),
    ] {
        run(
            &mut engine,
            "config.set",
            json!({"kind": "setting", "name": name, "value": value}),
        );
    }
    let one = run(
        &mut engine,
        "config.reset",
        json!({"kind": "setting", "name": "git.enabled"}),
    );
    assert_eq!(one["removed"], json!(1));
    assert_eq!(
        get(&mut engine, "setting", "git.enabled")["value"],
        json!(true)
    );
    assert_eq!(
        get(&mut engine, "setting", "flow.group_by")["value"],
        json!("file")
    );

    let all = run(&mut engine, "config.reset", json!({"kind": "setting"}));
    assert_eq!(all["removed"], json!(4));
    let settings = run(&mut engine, "config.list", json!({"kind": "setting"}));
    let settings = settings["entries"].as_array().expect("settings");
    assert_eq!(settings.len(), 23);
    assert_eq!(Some(settings), defaults["entries"].as_array());
    assert!(settings.iter().all(|entry| entry["origin"] == "seed"));
}

#[test]
fn a_value_cannot_be_null_and_a_kind_is_a_plain_word() {
    let scratch = Scratch::new("refused");
    let mut engine = opened(&scratch);
    for args in [
        json!({"kind": "setting", "name": "a", "value": null}),
        json!({"kind": "Setting", "name": "a", "value": 1}),
        json!({"kind": "", "name": "a", "value": 1}),
        json!({"kind": "setting", "name": "", "value": 1}),
    ] {
        let error = engine.run("config.set", args.clone()).expect_err("refused");
        assert_eq!(error.code, "bad_arguments", "{args}");
    }
}

#[test]
fn a_change_is_seen_by_another_drift_by_its_kind() {
    let scratch = Scratch::new("changed");
    let mut here = opened(&scratch);
    let mut there = opened(&scratch);
    let seen = run(&mut there, "config.changed", json!({}))["revision"].clone();
    assert_eq!(
        run(&mut there, "config.changed", json!({"since": seen}))["kinds"],
        json!([])
    );

    run(
        &mut here,
        "config.set",
        json!({"kind": "key", "name": "pane.zoom", "value": "f6"}),
    );
    let after = run(&mut there, "config.changed", json!({"since": seen}));
    assert_eq!(after["kinds"], json!(["key"]));
    assert!(after["revision"].as_i64() > seen.as_i64());
    assert_eq!(get(&mut there, "key", "pane.zoom")["value"], json!("f6"));

    // A reset that takes nothing away is no change.
    let seen = after["revision"].clone();
    run(&mut here, "config.reset", json!({"kind": "theme"}));
    assert_eq!(
        run(&mut there, "config.changed", json!({"since": seen})),
        json!({"revision": seen, "kinds": []})
    );
}

#[test]
fn a_shell_seeds_its_own_kinds_and_not_the_engines() {
    let scratch = Scratch::new("shell-seed");
    let mut engine = opened(&scratch);
    let keys = json!({"kind": "key", "entries": {"pane.zoom": "f6", "file.save": "cmd+s"}});
    assert_eq!(
        run(&mut engine, "config.seed", keys.clone())["changed"],
        json!(true)
    );
    assert_eq!(
        run(&mut engine, "config.seed", keys)["changed"],
        json!(false)
    );

    run(
        &mut engine,
        "config.set",
        json!({"kind": "key", "name": "pane.zoom", "value": "f7"}),
    );
    run(
        &mut engine,
        "config.set",
        json!({"kind": "key", "name": "file.save", "value": "cmd+shift+s"}),
    );
    // A later drift comes with other keys: one the person's now equals,
    // one gone.
    run(
        &mut engine,
        "config.seed",
        json!({"kind": "key", "entries": {"pane.zoom": "f7", "file.close": "cmd+w"}}),
    );
    assert_eq!(
        get(&mut engine, "key", "pane.zoom"),
        json!({"name": "pane.zoom", "value": "f7", "origin": "seed", "seed": "f7"})
    );
    assert_eq!(
        get(&mut engine, "key", "file.save"),
        json!({"name": "file.save", "value": "cmd+shift+s", "origin": "user", "seed": null})
    );
    assert_eq!(get(&mut engine, "key", "file.close")["origin"], "seed");

    let error = engine
        .run("config.seed", json!({"kind": "setting", "entries": {}}))
        .expect_err("the engine's own");
    assert_eq!(error.code, "bad_request");
}

#[test]
fn the_files_drift_read_before_are_taken_in_once() {
    let scratch = Scratch::new("import");
    let files = scratch.0.join("config");
    fs::create_dir_all(files.join("themes")).expect("themes");
    fs::write(
        files.join("config.toml"),
        r#"
# What I like.
[editor]
soft_wrap = true

[appearance]
font_family = ["Iosevka", "Menlo"]
font_size = 14

[servers.clangd]
command = ["clangd", "--background-index"]

[servers.pyright.settings.python.analysis]
typeCheckingMode = "strict"

[features.todo]
item = "Task"
"#,
    )
    .expect("config.toml");
    fs::write(
        files.join("keys.toml"),
        "file.revert = \"cmd+shift+r\"\n[pane]\nzoom = \"f6\"\n[selection]\nadd_cursor_above = \"\"\n",
    )
    .expect("keys.toml");
    fs::write(
        files.join("theme.toml"),
        "[syntax]\nkeyword = \"#ff79c6\"\ncomment = 8\n[italic]\nparameter = false\n",
    )
    .expect("theme.toml");
    fs::write(
        files.join("themes/Mine.toml"),
        "background = \"#101418\"\nforeground = \"#d0d6de\"\n",
    )
    .expect("Mine.toml");
    fs::write(files.join("themes/Broken.toml"), "background = \n").expect("Broken.toml");

    let mut engine = opened(&scratch);
    let taken = run(&mut engine, "config.import", json!({"folder": files}));
    assert_eq!(taken["files"].as_array().map(Vec::len), Some(4), "{taken}");
    assert_eq!(taken["entries"], json!(13));
    let problems = taken["problems"].as_array().expect("problems");
    assert_eq!(problems.len(), 1, "{taken}");
    assert!(
        problems[0]["file"]
            .as_str()
            .is_some_and(|file| file.ends_with("Broken.toml"))
    );

    assert_eq!(
        get(&mut engine, "setting", "editor.soft_wrap")["value"],
        json!(true)
    );
    assert_eq!(
        get(&mut engine, "setting", "appearance.font_family")["value"],
        json!(["Iosevka", "Menlo"])
    );
    // What the file said that drift comes with anyway is not the person's.
    assert_eq!(
        get(&mut engine, "setting", "appearance.font_size")["origin"],
        "seed"
    );
    assert_eq!(
        get(&mut engine, "server", "clangd")["value"],
        json!({"command": ["clangd", "--background-index"]})
    );
    assert_eq!(
        get(&mut engine, "server", "pyright")["value"],
        json!({"settings": {"python": {"analysis": {"typeCheckingMode": "strict"}}}})
    );
    assert_eq!(
        get(&mut engine, "feature", "todo.item")["value"],
        json!("Task")
    );
    assert_eq!(
        get(&mut engine, "key", "file.revert")["value"],
        json!("cmd+shift+r")
    );
    assert_eq!(get(&mut engine, "key", "pane.zoom")["value"], json!("f6"));
    assert_eq!(
        get(&mut engine, "key", "selection.add_cursor_above")["value"],
        json!("")
    );
    assert_eq!(
        get(&mut engine, "syntax_color", "keyword")["value"],
        json!("#ff79c6")
    );
    assert_eq!(
        get(&mut engine, "syntax_color", "comment")["value"],
        json!(8)
    );
    assert_eq!(
        get(&mut engine, "italic", "parameter")["value"],
        json!(false)
    );
    assert_eq!(
        get(&mut engine, "theme", "Mine")["value"],
        json!({"background": "#101418", "foreground": "#d0d6de"})
    );

    // Each file taken in is kept under another name; the broken one stays.
    for name in ["config.toml", "keys.toml", "theme.toml", "themes/Mine.toml"] {
        assert!(!files.join(name).exists(), "{name}");
        assert!(files.join(format!("{name}.imported")).is_file(), "{name}");
    }
    assert!(files.join("themes/Broken.toml").is_file());

    // So a second time there is nothing to take in.
    let again = run(&mut engine, "config.import", json!({"folder": files}));
    assert_eq!(again["files"], json!([]));
    assert_eq!(again["entries"], json!(0));

    // A file put there later is taken in too, and the one kept from
    // before is not written over.
    fs::write(files.join("keys.toml"), "pane.zoom = \"f7\"\n").expect("keys.toml");
    run(&mut engine, "config.import", json!({"folder": files}));
    assert_eq!(get(&mut engine, "key", "pane.zoom")["value"], json!("f7"));
    assert!(
        fs::read_to_string(files.join("keys.toml.imported"))
            .expect("the first")
            .contains("f6")
    );
    assert!(files.join("keys.toml.imported.2").is_file());
}

#[test]
fn kept_files_stay_where_they_are() {
    let scratch = Scratch::new("keep");
    let files = scratch.0.join("config");
    fs::create_dir_all(&files).expect("folder");
    fs::write(files.join("keys.toml"), "pane.zoom = \"f6\"\n").expect("keys.toml");
    let mut engine = opened(&scratch);
    run(
        &mut engine,
        "config.import",
        json!({"folder": files, "keep": true}),
    );
    assert!(files.join("keys.toml").is_file());
    assert_eq!(get(&mut engine, "key", "pane.zoom")["value"], json!("f6"));
}

#[test]
fn what_is_exported_loads_into_another_database() {
    let from = Scratch::new("export");
    let mut engine = opened(&from);
    run(
        &mut engine,
        "config.set",
        json!({"kind": "setting", "name": "editor.soft_wrap", "value": true}),
    );
    run(
        &mut engine,
        "config.set",
        json!({"kind": "key", "name": "pane.zoom", "value": "f6"}),
    );
    let exported = run(&mut engine, "config.export", json!({}));
    assert_eq!(
        exported["kinds"],
        json!({"key": {"pane.zoom": "f6"}, "setting": {"editor.soft_wrap": true}})
    );

    let to = Scratch::new("load");
    let mut other = opened(&to);
    run(
        &mut other,
        "config.set",
        json!({"kind": "setting", "name": "git.enabled", "value": false}),
    );
    let loaded = run(
        &mut other,
        "config.load",
        json!({"kinds": exported["kinds"]}),
    );
    assert_eq!(loaded["loaded"], json!(2));
    assert_eq!(
        get(&mut other, "setting", "git.enabled")["value"],
        json!(false)
    );
    assert_eq!(get(&mut other, "key", "pane.zoom")["value"], json!("f6"));

    // Replacing, what was set and is not loaded goes.
    run(
        &mut other,
        "config.load",
        json!({"kinds": exported["kinds"], "replace": true}),
    );
    assert_eq!(get(&mut other, "setting", "git.enabled")["origin"], "seed");
    assert_eq!(run(&mut other, "config.export", json!({})), exported);
}

#[test]
fn off_lets_go_of_the_database() {
    let scratch = Scratch::new("off");
    let mut engine = opened(&scratch);
    let off = run(&mut engine, "config.open", json!({"off": true}));
    assert_eq!(off["path"], Value::Null);
    let error = engine
        .run("config.list", json!({"kind": "setting"}))
        .expect_err("off");
    assert_eq!(error.code, "no_config");
    assert!(scratch.db().is_file());
}

#[test]
fn simultaneous_first_windows_all_get_the_seeded_preferences() {
    let scratch = Scratch::new("concurrent-open");
    let start = std::sync::Barrier::new(8);
    std::thread::scope(|scope| {
        let windows: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    let mut engine = Engine::new();
                    start.wait();
                    let result = run(&mut engine, "config.open", json!({"path": scratch.db()}));
                    assert_eq!(get(&mut engine, "setting", "control.socket")["value"], true);
                    result["revision"].as_u64().unwrap()
                })
            })
            .collect();
        let revision = windows
            .into_iter()
            .map(|w| w.join().unwrap())
            .collect::<Vec<_>>();
        assert!(revision.iter().all(|&r| r > 0 && r == revision[0]));
    });
}
