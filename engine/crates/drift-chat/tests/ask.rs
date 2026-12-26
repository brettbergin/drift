//! End-to-end consent boundary using a disposable repository and no keys.
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead as _, BufReader, Write as _},
    process::{Command, Stdio},
};

#[test]
fn preview_is_scoped_and_a_changed_revision_cannot_be_sent() {
    let private = drift_gate::seal::Private::new().unwrap();
    let marker = private.file("note", b"").unwrap();
    let root = marker.parent().unwrap();
    let git = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("HOME", root)
            .env("LOCALAPPDATA", root.join(".config"))
            .current_dir(root)
            .status()
            .unwrap();
        assert!(status.success());
    };
    git(&["init", "-q"]);
    fs::write(root.join("sample.py"), "print(4)\n").unwrap();
    fs::write(root.join("ignored.py"), "sensitive\n").unwrap();
    git(&["add", "sample.py", "ignored.py"]);
    let commit = || {
        git(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qam",
            "one",
        ])
    };
    commit();
    let checkout = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut process = Command::new(env!("CARGO_BIN_EXE_drift-chat"))
        .current_dir(root)
        .env_clear()
        .env("HOME", root)
        .env("LOCALAPPDATA", root.join(".config"))
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("GIT_CONFIG_NOSYSTEM", "1")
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
    let mut reader = BufReader::new(process.stdout.take().unwrap());
    let draft = json!({"provider":"anthropic","model":"test","mode":"ask","path":"sample.py","prompt":"explain","include_source":false});
    writeln!(input, "{draft}").unwrap();
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let reply: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(reply["reference"], "print(4)\n");
    let preview = reply["preview"].as_str().unwrap();
    assert!(
        preview.contains("sample.py")
            && preview.contains("anthropic")
            && preview.contains("policy")
    );
    assert!(!preview.contains("print(4)") && !line.contains("sensitive"));
    fs::write(root.join("sample.py"), "pass\n").unwrap();
    commit();
    writeln!(input, "send").unwrap();
    line.clear();
    reader.read_line(&mut line).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&line).unwrap()["error"],
        "Context changed. Preview again."
    );
    drop(input);
    assert!(!process.wait().unwrap().success());
    assert_eq!(
        fs::read_to_string(root.join("sample.py")).unwrap(),
        "pass\n"
    );
}

#[test]
fn workspace_integrity_nested_attachment() {
    let private = drift_gate::seal::Private::new().unwrap();
    let marker = private.file("note", b"").unwrap();
    let root = marker.parent().unwrap();
    let git = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("HOME", root)
            .env("LOCALAPPDATA", root.join(".config"))
            .current_dir(root)
            .status()
            .unwrap();
        assert!(status.success());
    };
    git(&["init", "-q"]);
    fs::write(root.join("sample.py"), "print(4)\n").unwrap();
    fs::write(root.join("ignored.py"), "sensitive\n").unwrap();
    fs::create_dir(root.join("pkg")).unwrap();
    fs::write(root.join("pkg/sample.py"), "nested").unwrap();
    git(&["add", "sample.py", "pkg/sample.py"]);
    let commit = || {
        git(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qam",
            "one",
        ])
    };
    commit();
    let checkout = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut process = Command::new(env!("CARGO_BIN_EXE_drift-chat"))
        .current_dir(root.join("pkg"))
        .env_clear()
        .env("HOME", root)
        .env("LOCALAPPDATA", root.join(".config"))
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("GIT_CONFIG_NOSYSTEM", "1")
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
    let mut reader = BufReader::new(process.stdout.take().unwrap());
    let draft = json!({"provider":"anthropic","model":"test","mode":"ask","path":"sample.py","prompt":"explain","include_source":true});
    writeln!(input, "{draft}").unwrap();
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let reply: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(reply["reference"], "nested");
    drop(input);
    process.wait().unwrap();
}

#[test]
fn credentials_are_never_suggested_or_attached() {
    for name in [
        ".envrc",
        ".env-prod",
        ".npmrc",
        ".netrc",
        ".pypirc",
        ".aws/credentials",
        "credentials.json",
        "secrets.yml",
        "EXAMPLE.PEM",
        "id_rsa",
        "config/master.key",
        "id_ed25519",
        "secrets.yaml",
        "private.p12",
        "private.pfx",
        "service-account.json",
    ] {
        assert!(
            !drift_chat::allowed_path(&format!("package/{name}")),
            "{name}"
        );
    }
    for name in [
        "env.rs",
        "key.js",
        "credentials_test.rs",
        ".github/workflows/check.yml",
        "secrets.example.md",
    ] {
        assert!(drift_chat::allowed_path(name));
    }
}
