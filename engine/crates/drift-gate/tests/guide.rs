//! Guidance is refreshed independently and only inside its own markers.
mod common;
use common::Repo;

fn fixture() -> Repo {
    let repo = Repo::new();
    repo.write(
        ".drift/flow.toml",
        r#"
policy_version = 1
[[require]]
name = "default"
scope = "repository"
capability = "logging"
only_in = ["lib.py","other.py"]
[[require]]
name = "service"
scope = "directory"
root = "svc"
capability = "logging"
only_in = ["lib.py"]
"#,
    );
    repo.write("lib.py", "print(123)\n");
    repo.write("svc/main.py", "print(456)\n");
    repo.commit("initial");
    repo
}

fn guide(repo: &Repo, file: &str, mode: &str) -> common::Ran {
    let rev = repo.git(&["rev-parse", "HEAD"]);
    let mut args = vec![
        "agent",
        "guide",
        "--revision",
        rev.trim(),
        "--path",
        "svc/main.py",
        "--target",
        file,
    ];
    if !mode.is_empty() {
        args.push(mode);
    }
    repo.check(&args)
}

#[test]
fn preview_check_and_refresh_only_one_file() {
    let repo = fixture();
    let agents = "AGENTS.md";
    let claude = "CLAUDE.md";
    assert_eq!(guide(&repo, agents, "--check").code, 1);
    let preview = guide(&repo, agents, "");
    assert_eq!(preview.code, 0, "{preview:?}");
    for word in [
        "svc/main.py",
        "lib.py",
        "logging",
        "service",
        "drift check --staged",
        "Policy",
    ] {
        assert!(preview.out.contains(word), "{preview:?}");
    }
    assert!(!preview.out.contains("other.py"));
    assert!(!repo.root().join(agents).exists());
    assert_eq!(guide(&repo, agents, "--write").code, 0);
    assert_eq!(repo.read(agents), preview.out);
    assert_eq!(guide(&repo, agents, "--check").code, 0);
    assert!(!repo.root().join(claude).exists());
    repo.write(claude, "Keep me\r\n");
    assert_eq!(guide(&repo, claude, "--write").code, 0);
    assert!(repo.read(claude).starts_with("Keep me\r\n"));
    let original = format!("before\n{}after\r\n", repo.read(agents));
    repo.write(agents, &original);
    repo.commit("guides");
    assert_eq!(guide(&repo, agents, "--check").code, 0);
    assert_eq!(guide(&repo, agents, "--write").code, 0);
    assert_eq!(repo.read(agents), original);
    repo.write(".drift/flow.toml", "");
    repo.commit("no convention");
    assert_eq!(guide(&repo, agents, "--check").code, 1);
    assert_eq!(repo.read(agents), original);
    assert_eq!(guide(&repo, agents, "--write").code, 0);
    let updated = repo.read(agents);
    assert!(updated.starts_with("before\n") && updated.ends_with("after\r\n"));
    assert!(updated.contains("No explicit standard"));
    assert!(!updated.contains("service"));
    assert_eq!(guide(&repo, claude, "--check").code, 1);
}

#[test]
fn edited_or_ambiguous_sections_are_never_replaced() {
    let repo = fixture();
    let file = "AGENTS.md";
    let preview = guide(&repo, file, "");
    assert_eq!(preview.code, 0);
    for text in [
        preview.out.replace("lib.py", "edited.py"),
        preview.out.repeat(2),
        preview.out.lines().next().unwrap().to_string(),
    ] {
        repo.write(file, &text);
        assert_eq!(guide(&repo, file, "--write").code, 2);
        assert_eq!(repo.read(file), text);
    }
    assert_eq!(guide(&repo, "svc/main.py", "--write").code, 2);
    assert_eq!(repo.read("svc/main.py"), "print(456)\n");
}

#[cfg(unix)]
#[test]
fn refuse_linked_files() {
    let repo = fixture();
    std::os::unix::fs::symlink("lib.py", repo.root().join("AGENTS.md")).unwrap();
    std::fs::hard_link(repo.root().join("lib.py"), repo.root().join("CLAUDE.md")).unwrap();
    for file in ["AGENTS.md", "CLAUDE.md"] {
        assert_eq!(guide(&repo, file, "--write").code, 2);
    }
    assert_eq!(repo.read("lib.py"), "print(123)\n");
}
