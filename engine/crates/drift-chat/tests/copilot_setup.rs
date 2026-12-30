//! Settings checks sign-in outside any project. No real accounts or models.
#![cfg(unix)]
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead as _, BufReader, Write as _},
    process::{Command, Stdio},
};

#[test]
fn check_only_sign_in_and_explain_setup_failures() {
    if ![
        "/opt/homebrew/bin/node",
        "/usr/local/bin/node",
        "/usr/bin/node",
        "/bin/node",
    ]
    .iter()
    .any(|p| std::path::Path::new(p).is_file())
    {
        return;
    }
    let temp = drift_gate::seal::Private::new().unwrap();
    let marker = temp.file("local", b"").unwrap();
    let root = marker.parent().unwrap();
    let run = |request: Value| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_drift-chat"))
            .current_dir(root)
            .env_clear()
            .env("HOME", root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.as_mut().unwrap(), "{request}").unwrap();
        let mut reply = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut reply)
            .unwrap();
        child.wait().unwrap();
        serde_json::from_str::<Value>(&reply).unwrap()
    };
    let check = || run(json!({"copilot_setup":true}));
    assert!(
        check()["error"]
            .as_str()
            .unwrap()
            .contains("SDK is missing")
    );
    let sdk = root.join(".local/share/drift/copilot/node_modules/@github/copilot-sdk");
    fs::create_dir_all(sdk.join("dist")).unwrap();
    let manifest = sdk.join("package.json");
    fs::write(&manifest, r#"{"version":"1.0.35","type":"module"}"#).unwrap();
    assert!(
        check()["error"]
            .as_str()
            .unwrap()
            .contains("requires SDK 1.0.34")
    );
    fs::write(&manifest, r#"{"version":"1.0.34","type":"module"}"#).unwrap();
    assert!(
        check()["error"]
            .as_str()
            .unwrap()
            .contains("load the Copilot SDK")
    );
    for (auth, signed_in) in [
        ("false", false),
        ("true, authType:'gh-cli'", false),
        ("true, authType:'user'", true),
    ] {
        fs::write(
            sdk.join("dist/index.js"),
            format!(
                r#"
            export class CopilotClient {{
                async start() {{ if (process.cwd() === process.env.HOME) throw Error("project"); }}
                async getAuthStatus() {{ return {{ login:"private", isAuthenticated:{auth} }}; }}
                async listModels() {{ throw Error("network"); }}
                async stop() {{}}
            }}"#
            ),
        )
        .unwrap();
        let reply = check();
        if signed_in {
            assert_eq!(reply, json!({"action":"done","signed_in":true}));
        } else {
            assert!(reply["error"].as_str().unwrap().contains("copilot login"));
            assert!(!reply.to_string().contains("private"));
        }
    }
    for invalid in [
        json!({"copilot_setup":true,"prompt":"secret"}),
        json!({"copilot_setup":false}),
    ] {
        assert!(run(invalid)["error"].is_string());
    }
}
