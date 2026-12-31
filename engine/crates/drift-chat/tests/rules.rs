//! A disposable SDK exercises the actual helper without provider access.
#[cfg(unix)]
mod fixtures;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead as _, BufReader, Write as _},
    process::{Command, Stdio},
};

#[test]
fn rules_are_read_only_and_tied_to_observed_choices() {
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

    fs::write(root.join("lib.py"), "def log_event(x):\n    print(x)\n").unwrap();
    fs::write(
        root.join("old.py"),
        "def old(x):\n    print('private string')\n",
    )
    .unwrap();
    fs::write(
        root.join("ok.py"),
        "from lib import log_event\nlog_event('ok')\n",
    )
    .unwrap();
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
        fs::write(root.join("mode"), "rules").unwrap();
        helper
    };
    #[cfg(not(unix))]
    let helper = std::path::PathBuf::from(env!("CARGO_BIN_EXE_drift-chat"));
    for action in ["manual", "stale", "model", "invent", "unsupported", "held"] {
        if action == "held" {
            fs::create_dir_all(root.join(".drift")).unwrap();
            fs::write(
                root.join(".drift/flow.toml"),
                r#"
policy_version = 1
[[require]]
name="All teams"
scope="organization"
capability="logging"
only_in=["lib.py","old.py"]
[[require]]
name="Project"
scope="repository"
capability="logging"
only_in=["lib.py"]
"#,
            )
            .unwrap();
            git(&["add", ".drift/flow.toml"]);
            commit();
        }
        let online = matches!(action, "model" | "invent" | "unsupported");
        if online && !cfg!(unix) {
            continue;
        }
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
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            serde_json::from_str::<Value>(&line).unwrap()
        };

        let goal = if online { action } else { "" };
        writeln!(
            input,
            "{}",
            json!({"rules":{"goal":goal,"provider":"copilot","model":"fixture","path":"ok.py"}})
        )
        .unwrap();
        let scan = next(&mut read);
        assert!(
            scan["report"]
                .as_str()
                .is_some_and(|t| t.contains("logging")
                    && t.contains("lib.py::log_event")
                    && t.contains("old.py")),
            "{scan}"
        );
        assert!(!scan.to_string().contains("private string"));
        let options = scan["choices"].as_array().unwrap();
        if action == "held" {
            assert!(options.is_empty());
            let summary = scan["report"].as_str().unwrap();
            for term in [
                "All teams → Project",
                "Effective  ·  Project",
                "Recent policy changes",
                "Commit check",
                "Sign-off",
            ] {
                assert!(summary.contains(term), "{summary}");
            }
            process.wait().unwrap();
            continue;
        }
        let idx = options
            .iter()
            .position(|x| x.as_str().unwrap().contains("lib.py::log_event"))
            .unwrap()
            + 1;
        if online {
            assert!(scan["preview"].as_str().unwrap().contains("fixture"));
            writeln!(input, "send").unwrap();
        } else {
            if action == "stale" {
                fs::write(root.join("other.py"), "pass").unwrap();
                git(&["add", "."]);
                commit();
            }
            writeln!(input, "{}", json!({"choice":idx})).unwrap();
        }
        let result = next(&mut read);
        if matches!(action, "stale" | "invent" | "unsupported") {
            assert!(
                result["error"].is_string() && result["proposal"].is_null(),
                "{result}"
            );
        } else {
            let report = result["proposal"]
                .as_str()
                .unwrap_or_else(|| panic!("{result}"));
            assert!(
                report.contains("old.py")
                    && report.contains("only_in")
                    && report.contains("exception")
                    && report.contains("Pass")
                    && report.contains("Fail"),
                "{report}"
            );
            assert_eq!(result["capability"], "logging");
            if online {
                assert!(report.contains("shared wrapper"));
            }
        }
        process.wait().unwrap();
        assert!(!root.join(".drift/flow.toml").exists());
    }
}
