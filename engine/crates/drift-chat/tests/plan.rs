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
