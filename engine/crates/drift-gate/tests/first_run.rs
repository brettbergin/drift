//! First contact with an installed checker, without changing a checkout.
// What only its Unix tests use.
#![cfg_attr(windows, allow(unused_imports))]

mod common;
use common::Repo;
use std::fs;

#[test]
fn identity_distinguishes_projects_without_claiming_verification() {
    let r = Repo::new();
    let identity = || r.check(&["check", "--identity", "--json"]).json();
    let id = identity();
    assert_eq!(id["repository"], "brettbergin/drift");
    assert!(
        id["executable"]
            .as_str()
            .unwrap()
            .ends_with(&format!("drift-check{}", std::env::consts::EXE_SUFFIX))
    );
    assert_eq!(id["drift"], env!("CARGO_PKG_VERSION"));
    assert_eq!(id["project"], "absent");
    assert_eq!(
        r.check(&["--version"]).out,
        format!("drift check {}\n", env!("CARGO_PKG_VERSION"))
    );
    r.write(".drift/other", "opaque");
    assert_eq!(identity()["project"], "ambiguous");
    assert_eq!(r.check(&["--start"]).code, 2);
    assert_eq!(r.check(&["gate", "init"]).code, 2);
    assert_eq!(r.read(".drift/other"), "opaque");
    assert!(!r.root().join(".drift/flow.toml").exists());
    r.write(".drift/flow.toml", "[check]\nunread = 'block'\n");
    assert_eq!(identity()["project"], "flow.toml present");
    let start = r.check(&["--start"]).out;
    let checker = format!("drift-check{}' check", std::env::consts::EXE_SUFFIX);
    assert!(start.contains(&checker), "{start}");
    // PowerShell takes a quoted path for text unless it is told to run it.
    assert_eq!(start.contains(" & '"), cfg!(windows), "{start}");
    assert_eq!(r.check(&["--demo", "--staged"]).code, 2);
    #[cfg(unix)]
    {
        fs::rename(r.root().join(".drift"), r.root().join("old")).unwrap();
        std::os::unix::fs::symlink("old", r.root().join(".drift")).unwrap();
        assert_eq!(identity()["project"], "ambiguous");
        assert_eq!(r.check(&["--start"]).code, 2);
    }
}

#[test]
fn trial_checks_a_refusal_and_fix_without_touching_the_project() {
    let r = Repo::new();
    r.write(".drift/flow.toml", "invalid");
    r.commit("fixture");
    r.write("feature.py", "my edits");
    let before = r.git(&["status", "--porcelain"]);
    let ran = r.check(&["--demo", "--json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(ran.json()["verdicts"], serde_json::json!([0, 1, 0]));
    assert_eq!(r.read("feature.py"), "my edits");
    assert_eq!(r.read(".drift/flow.toml"), "invalid");
    assert_eq!(before, r.git(&["status", "--porcelain"]));
    assert!(!r.root().join(".git/hooks/pre-commit").exists());
    assert_ne!(
        r.check_with(&["--demo"], &[("DRIFT_PACKS", "/missing/pack-fixture")])
            .code,
        0
    );
}

#[test]
fn discovery_recommends_a_real_preview_only() {
    let r = Repo::new();
    assert!(r.check(&["--start"]).out.contains("--demo"));
    r.write(
        "settings.py",
        "import os\n\ndef read(key):\n    return os.getenv(key)\n",
    );
    r.write("legacy.py", "import os\nlegacy = os.getenv('LEGACY')\n");
    let untracked = r.check(&["--start", "--json"]).json();
    assert_eq!(untracked["preview"], serde_json::Value::Null);
    assert!(untracked["message"].as_str().unwrap().contains("Git index"));
    r.git(&["add", "settings.py", "legacy.py"]);
    r.write("settings.py", "# unstaged changes\n");
    let start = r.check(&["--start", "--json"]);
    assert_eq!(start.code, 0, "{start:?}");
    let v = start.json();
    let checker = r.check(&["--identity", "--json"]).json();
    let path = checker["executable"].as_str().unwrap();
    let args = v["preview_args"]
        .as_array()
        .expect("preview argument list")
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        args,
        [
            "gate",
            "init",
            "--capability",
            "config=settings.py::read",
            "--dry-run"
        ]
    );
    assert_eq!(
        v["preview"],
        if cfg!(windows) {
            // As PowerShell runs a quoted path.
            format!("& '{}' {}", path.replace('\'', "''"), args.join(" "))
        } else {
            format!("'{}' {}", path.replace('\'', "'\\''"), args.join(" "))
        }
    );
    let preview = r.check(&args);
    assert_eq!(preview.code, 0, "{preview:?}");
    assert!(!r.root().join(".drift").exists());
}
