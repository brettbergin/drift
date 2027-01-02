//! A disposable SDK exercises the actual helper without provider access.
#![cfg(unix)]
mod fixtures;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead as _, BufReader, Write as _},
    process::{Command, Stdio},
};

#[test]
fn review_selected_hunks_and_check_the_combined_result() {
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
        fs::write(root.join(path), "pass\nz=0\n").unwrap();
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
    #[cfg(unix)]
    let installation = drift_gate::seal::Private::new().unwrap();
    #[cfg(unix)]
    let helper = {
        let (helper, runtime) = fixtures::install(installation.root());
        fixtures::install_runtime(&runtime);
        fs::write(root.join("mode"), "edit").unwrap();
        fs::create_dir_all(root.join(".local/share/drift")).unwrap();
        fs::write(root.join(".local/share/drift/copilot-account"), "one").unwrap();
        helper
    };
    #[cfg(not(unix))]
    let helper = std::path::PathBuf::from(env!("CARGO_BIN_EXE_drift-chat"));
    for action in [
        "activity-repair",
        "agent-reject",
        "agent-stop",
        "agent-interrupt",
        "agent-check-fail",
        "agent-repair",
        "agent-repeat",
        "agent-stale",
        "reject",
        "partial",
        "block",
        "stale",
    ] {
        fs::write(root.join("two.py"), "pass\nz=0\n").unwrap();
        let profile = root.join(".config/drift/agent.toml");
        fs::create_dir_all(profile.parent().unwrap()).unwrap();
        fs::write(&profile, "").unwrap();
        let agent = action.starts_with("agent-");
        let mut process = command(helper.to_str().unwrap())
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
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let v = serde_json::from_str::<Value>(&line).unwrap();
                if v["activity"].is_null() {
                    break v;
                }
                if v["activity"]["state"] == "failed" {
                    let place = &v["activity_locations"][0];
                    assert_eq!(place["path"], "one.py");
                    assert_eq!(place["line"], 2);
                    assert!(place["text"].as_str().unwrap().contains("print(2)"));
                }
            }
        };
        writeln!(input,"{}",json!({"activity":if action=="activity-repair" { json!({"details":true,"actions":true}) } else {json!(false)}, "mode":if agent{"agent"}else{"edit"},"provider":"copilot","model":"fixture","path":"one.py, two.py","include_source":true,"prompt":action})).unwrap();
        let preview = next(&mut read);
        assert!(preview["preview"].is_string(), "{preview}");
        if agent {
            assert!(preview["preview"].as_str().unwrap().contains("1. one.py"));
            assert!(preview["preview"].as_str().unwrap().contains("drift check"));
            assert!(preview["preview"].as_str().unwrap().contains("permission"));
        }
        writeln!(input, "send").unwrap();
        let reply = next(&mut read);
        if action == "agent-interrupt" {
            assert!(reply["error"].is_string() && reply["review"].is_null());
            assert!(!process.wait().unwrap().success());
            continue;
        }
        assert!(
            reply["review"]
                .as_str()
                .is_some_and(|v| v.contains("one.py")
                    && v.contains("two.py")
                    && v.contains("+ x=1")),
            "{reply}"
        );
        let patches = reply["patches"]
            .as_array()
            .expect("structured diff for review");
        assert_eq!(patches.len(), 3);
        assert_eq!(patches[0]["path"], "one.py");
        assert_eq!(patches[0]["old"], "pass\n");
        assert_eq!(patches[0]["new"], "x=1\n");
        assert_eq!(patches[1]["id"], 2);
        assert_eq!(patches[1]["line"], 2);
        assert_eq!(patches[2]["path"], "two.py");
        if action == "agent-check-fail" {
            fs::write(&profile, "check='deny'\n").unwrap();
            writeln!(input, "{}", json!({"approve":"1"})).unwrap();
            let answer = next(&mut read);
            assert!(answer["error"].is_string() && answer["edits"].is_null());
        } else if [
            "agent-repair",
            "agent-repeat",
            "agent-stop",
            "activity-repair",
        ]
        .contains(&action)
        {
            writeln!(input, "{}", json!({"approve":"F1 F2"})).unwrap();
            if action == "activity-repair" {
                for decision in ["rerun", "repair"] {
                    let page = next(&mut read);
                    assert_eq!(page["repair"], true, "{page}");
                    assert!(page["check_failed"].as_str().unwrap().contains("logging"));
                    writeln!(input, "{decision}").unwrap();
                }
            }
            let repair = next(&mut read);
            let summary = repair["sharing"].as_str().unwrap();
            assert!(
                summary.contains("edits")
                    && summary.contains("findings")
                    && !summary.contains("logging")
            );
            assert!(
                repair["preview"]
                    .as_str()
                    .is_some_and(|s| s.contains("Repair request") && s.contains("logging")),
                "{repair}"
            );
            assert!(
                repair["preview"]
                    .as_str()
                    .unwrap()
                    .contains("Approved alternatives"),
                "{repair}"
            );
            if action == "agent-stop" {
                writeln!(input, "stop").unwrap();
            } else {
                writeln!(input, "send").unwrap();
                let reply = next(&mut read);
                if action == "agent-repeat" {
                    assert!(reply["error"].is_string() && reply["review"].is_null());
                } else {
                    assert!(reply["review"].as_str().unwrap().contains("z=2"));
                    writeln!(input, "{}", json!({"approve":"F1 F2"})).unwrap();
                    assert!(next(&mut read)["checked"].is_string());
                    writeln!(input, "apply").unwrap();
                    let result = next(&mut read);
                    assert_eq!(result["edits"][0]["after"], "x=1\nz=2\n", "{result}");
                }
            }
        } else if action.ends_with("reject") {
            writeln!(input, "stop").unwrap();
        } else {
            writeln!(
                input,
                "{}",
                json!({"approve": if action=="block" {"F1 F2"} else {"1 F2"}})
            )
            .unwrap();
            let report = next(&mut read);
            if action == "block" {
                assert!(
                    report["error"].is_string() && report.to_string().contains("logging"),
                    "{report}"
                );
            } else {
                assert!(report["checked"].is_string(), "{report}");
                if action.ends_with("stale") {
                    fs::write(root.join("two.py"), "local\n").unwrap();
                }
                writeln!(input, "apply").unwrap();
                let result = next(&mut read);
                if action == "partial" {
                    assert_eq!(result["edits"][0]["after"], "x=1\nz=0\n", "{result}");
                    assert_eq!(result["edits"][1]["after"], "y=3\nz=0\n");
                } else {
                    assert!(result["error"].is_string() && result["edits"].is_null());
                }
            }
        }
        drop(input);
        assert_eq!(
            process.wait().unwrap().success(),
            action == "partial" || action == "agent-repair" || action == "activity-repair"
        );
        assert_eq!(
            fs::read_to_string(root.join("one.py")).unwrap(),
            "pass\nz=0\n"
        );
    }
}
