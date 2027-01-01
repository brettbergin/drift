//! Planning never starts a provider or executes verification commands.
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead as _, BufReader, Write as _},
    process::{Command, Stdio},
};

#[test]
fn edit_approve_reject_and_invalidate_a_two_file_plan() {
    let temp = drift_gate::seal::Private::new().unwrap();
    let marker = temp.file("local", b"").unwrap();
    let root = marker.parent().unwrap();
    let command = |binary: &str| {
        let mut cmd = Command::new(binary);
        cmd.current_dir(root)
            .env_clear()
            .env("HOME", root)
            .env("LOCALAPPDATA", root.join(".config"))
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("GIT_CONFIG_NOSYSTEM", "1");
        cmd
    };
    let git = |args: &[&str]| assert!(command("git").args(args).status().unwrap().success());
    git(&["init", "-q"]);
    fs::create_dir(root.join(".drift")).unwrap();
    fs::write(
        root.join(".drift/flow.toml"),
        "[[require]]\nname='logging'\ncapability='logging'\nonly_in=['lib.py']\n",
    )
    .unwrap();
    for path in ["one.py", "two.py", "lib.py"] {
        fs::write(root.join(path), "pass\n").unwrap();
    }
    git(&["add", "."]);
    let commit = || {
        git(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qam",
            "change",
        ])
    };
    commit();
    let checkout = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    for action in ["reject", "approve", "stale"] {
        let mut process = command(env!("CARGO_BIN_EXE_drift-chat"))
            .env("TMPDIR", std::env::temp_dir())
            // The same of Windows, and what its programs do not start without.
            .env("TEMP", std::env::temp_dir())
            .envs(std::env::var_os("SystemRoot").map(|root| ("SystemRoot", root)))
            .env("DRIFT_PACKS", checkout.join("packs"))
            .env("DRIFT_GRAMMARS", checkout.join("build/grammars"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = process.stdin.take().unwrap();
        let mut read = BufReader::new(process.stdout.take().unwrap());
        let next = |reader: &mut BufReader<_>| {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            serde_json::from_str::<Value>(&line).unwrap()
        };
        writeln!(input,"{}",json!({"mode":"plan","provider":"","model":"","path":"one.py, two.py","include_source":false,"prompt":"Add telemetry"})).unwrap();
        let response = next(&mut read);
        let plan = response["plan"].as_str().expect("editable local plan");
        for term in [
            "1. one.py",
            "2. two.py",
            "logging",
            "lib.py",
            "drift check --staged",
            "Assumption",
            "Add telemetry",
        ] {
            assert!(plan.contains(term), "{plan}");
        }
        if action == "stale" {
            fs::write(root.join(".drift/flow.toml"), "").unwrap();
            commit();
        }
        if action == "reject" {
            writeln!(input, "stop").unwrap();
        } else {
            writeln!(
                input,
                "{}",
                json!({"approve":format!("{plan}\nReview metrics")})
            )
            .unwrap();
        }
        drop(input);
        let answer = next(&mut read);
        if action == "approve" {
            assert!(
                answer["handoff"]
                    .as_str()
                    .unwrap()
                    .contains("Review metrics")
            );
            assert_eq!(answer["revision"], response["revision"]);
        } else {
            assert!(answer["error"].is_string() && answer["handoff"].is_null());
        }
        assert_eq!(process.wait().unwrap().success(), action == "approve");
        assert_eq!(fs::read_to_string(root.join("one.py")).unwrap(), "pass\n");
        assert_eq!(fs::read_to_string(root.join("two.py")).unwrap(), "pass\n");
    }
}

/// The plan for `goal` over `path` in a repository of `files`.
fn planned(files: &[(&str, &str)], path: &str, goal: &str, source: bool) -> String {
    let temp = drift_gate::seal::Private::new().unwrap();
    let marker = temp.file("local", b"").unwrap();
    let root = marker.parent().unwrap();
    let command = |binary: &str| {
        let mut cmd = Command::new(binary);
        cmd.current_dir(root)
            .env_clear()
            .env("HOME", root)
            .env("LOCALAPPDATA", root.join(".config"))
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("GIT_CONFIG_NOSYSTEM", "1");
        cmd
    };
    for (name, text) in files {
        let file = root.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let who = [
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.invalid",
    ];
    for args in [
        vec!["init", "-q"],
        vec!["add", "."],
        [&who[..], &["commit", "-qm", "first"]].concat(),
    ] {
        assert!(command("git").args(args).status().unwrap().success());
    }
    let checkout = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut process = command(env!("CARGO_BIN_EXE_drift-chat"))
        .env("TMPDIR", std::env::temp_dir())
        // The same of Windows, and what its programs do not start without.
        .env("TEMP", std::env::temp_dir())
        .envs(std::env::var_os("SystemRoot").map(|root| ("SystemRoot", root)))
        .env("DRIFT_PACKS", checkout.join("packs"))
        .env("DRIFT_GRAMMARS", checkout.join("build/grammars"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = process.stdin.take().unwrap();
    writeln!(input, "{}", json!({"mode":"plan","activity":true,"provider":"","model":"","path":path,"include_source":source,"prompt":goal})).unwrap();
    let mut line = String::new();
    // Held until it stops, or it has nobody to say so to.
    let mut read = BufReader::new(process.stdout.take().unwrap());
    read.read_line(&mut line).unwrap();
    if source {
        let event: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(
            event["activity"],
            json!({"kind":"read","state":"done","path":path})
        );
        line.clear();
        read.read_line(&mut line).unwrap();
    }
    writeln!(input, "stop").unwrap();
    drop(input);
    process.wait().unwrap();
    let answer: Value = serde_json::from_str(&line).unwrap();
    answer["plan"].as_str().expect("a plan").to_owned()
}

const POLICY: &str = "[[sink]]\nname='Store'\nkind='demo-store'\nsymbols=['*.save']\n\n[[mark]]\nname='Hash'\nkind='password-hash'\nsymbols=['hash_password']\n\n[[require]]\nname='Hash before store'\nto='demo-store'\nthrough='password-hash'\nby='value'\n";
const APP: &str = "from flask import Flask\napp = Flask(__name__)\n\n@app.route('/')\ndef root():\n    return \"Hello World\"\n";

#[test]
fn a_greeting_change_is_the_step_and_a_rule_is_only_a_constraint() {
    let goal = "Change the root endpoint greeting from Hello World to Hello QA in app.py. Do not alter password handling.";
    let files = [
        (".drift/flow.toml", POLICY),
        ("app.py", APP),
        ("README.md", "# Demo\n"),
    ];
    let plan = planned(&files, "app.py", goal, true);
    let (steps, rules) = plan
        .split_once("Constraints")
        .expect("rules apart from the steps");
    assert!(
        steps.contains("1. app.py - line 6: change \"Hello World\" to \"Hello QA\"."),
        "{plan}"
    );
    assert!(!steps.contains("Hash before store"), "{plan}");
    assert!(
        rules.contains("Hash before store") && rules.contains("demo-store"),
        "{plan}"
    );
    assert!(rules.contains("not steps"), "{plan}");
    assert!(
        !plan.contains("migration") && !plan.contains("affected calls"),
        "{plan}"
    );

    // What is not in the file is not claimed to be.
    let unsure = planned(
        &files,
        "README.md",
        "Change the title from Sample to Example.",
        true,
    );
    assert!(unsure.contains("1. README.md - "), "{unsure}");
    assert!(unsure.contains("did not find the lines"), "{unsure}");
    assert!(!unsure.contains("line 1"), "{unsure}");

    // Source that was not included is not read for the plan.
    let unread = planned(&files, "app.py", goal, false);
    assert!(!unread.contains("line 6"), "{unread}");
    assert!(unread.contains("did not find the lines"), "{unread}");
}
