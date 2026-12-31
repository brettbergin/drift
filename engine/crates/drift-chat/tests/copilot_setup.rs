//! Run the shipped protocol with a fake package in a disposable installation.
#![cfg(unix)]
mod fixtures;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead as _, BufReader, Write as _},
    process::{Command, Stdio},
};

#[test]
fn browser_login_is_explicit_cancellable_and_selects_the_saved_account() {
    let temp = drift_gate::seal::Private::new().unwrap();
    let root = temp.root();
    let (helper, runtime) = fixtures::install(root);
    let run = |request: Value, cancel: bool| {
        let mut child = Command::new(&helper)
            .current_dir(root)
            .env_clear()
            .env("HOME", root)
            .env("PATH", "/nonexistent")
            .env("GH_TOKEN", "must-not-reach-sdk")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.as_mut().unwrap();
        writeln!(input, "{request}").unwrap();
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let mut output = Vec::<Value>::new();
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap() != 0 {
            assert!(!line.contains("secret"));
            output.push(serde_json::from_str(&line).unwrap());
            if cancel && output.len() == 1 {
                writeln!(input, "stop").unwrap();
            }
            line.clear();
        }
        child.wait().unwrap();
        output
    };
    let check = || run(json!({"copilot_setup":true}), false);
    let login = || run(json!({"copilot_login":true}), false);
    assert!(
        check()[0]["error"]
            .as_str()
            .unwrap()
            .contains("Reinstall Drift")
    );
    fixtures::install_runtime(&runtime);
    assert!(
        check()[0]["error"]
            .as_str()
            .unwrap()
            .contains("Sign in with GitHub")
    );
    for bad in [
        json!({"copilot_login":true,"prompt":"data"}),
        json!({"copilot_login":false}),
        json!({"copilot_setup":true,"copilot_login":true}),
    ] {
        assert!(run(bad, false)[0]["error"].is_string());
    }
    let mode = |value: &str| fs::write(root.join("mode"), value).unwrap();
    mode("bad_url");
    assert!(login()[0]["error"].is_string());
    mode("plaintext");
    assert!(login()[1]["error"].as_str().unwrap().contains("secure"));
    mode("cancel");
    let cancelled = run(json!({"copilot_login":true}), true);
    assert!(cancelled[0]["copilot_url"].is_string());
    assert!(cancelled[1]["error"].is_string());
    mode("ok");
    let replies = login();
    assert!(
        replies[0]["copilot_url"]
            .as_str()
            .unwrap()
            .starts_with("https://github.com/login/oauth/authorize?")
    );
    assert_eq!(replies[1]["signed_in"], true);
    assert_eq!(check()[0]["login"], "octo");
}
