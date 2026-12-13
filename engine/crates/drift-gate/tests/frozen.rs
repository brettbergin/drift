//! Choosing a standard may also freeze resolved call sites of a legacy helper.
mod common;
use common::Repo;

const STANDARD: &str = "config=shop/config.py::read_setting";
const HELPER: &str = "config=shop/legacy.py::get_old_setting";
const OLD: &str =
    "from shop.legacy import get_old_setting\ndef job():\n    return get_old_setting('COUNTRY')\n";

fn service() -> Repo {
    let repo = Repo::new();
    repo.write("shop/__init__.py", "");
    repo.write(
        "shop/config.py",
        "import os\ndef read_setting(key):\n    return os.environ.get(key)\n",
    );
    repo.write(
        "shop/legacy.py",
        "import os\ndef get_old_setting(key):\n    return os.getenv(key)\n",
    );
    repo.write("shop/work.py", OLD);
    repo.write(
        "shop/main.py",
        "from shop.config import read_setting\ndef start():\n    return read_setting('PORT')\n",
    );
    repo.commit("configuration");
    repo
}

fn choose(repo: &Repo) {
    let ran = repo.check(&["gate", "init", "--capability", STANDARD, "--freeze", HELPER]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.commit("hold callers");
}

#[test]
fn preview_and_opt_in_are_separate_from_the_file_baseline() {
    let repo = service();
    let preview = repo.check(&[
        "gate",
        "init",
        "--capability",
        STANDARD,
        "--freeze",
        HELPER,
        "--dry-run",
    ]);
    assert_eq!(preview.code, 0, "{preview:?}");
    for word in ["shop/legacy.py::get_old_setting", "shop/work.py:3"] {
        assert!(preview.out.contains(word), "{preview:?}");
    }
    assert!(!repo.root().join(".drift").exists());
    let normal = repo.check(&["gate", "init", "--capability", STANDARD]);
    assert_eq!(normal.code, 0, "{normal:?}");
    repo.commit("allow legacy callers");
    repo.write("shop/new.py", OLD);
    assert_eq!(repo.check(&["check", "--base", "HEAD"]).code, 0);
}

#[test]
fn new_resolved_call_sites_block_even_in_an_old_caller_but_unrelated_names_pass() {
    let repo = service();
    choose(&repo);
    repo.write(
        "shop/approved.py",
        "from shop.config import read_setting\nprint(read_setting('A'))\n",
    );
    repo.write(
        "shop/unrelated.py",
        "def get_old_setting(key):\n    return key\nget_old_setting('B')\n",
    );
    repo.git(&["add", "-A"]);
    let clean = repo.check(&["check", "--staged", "--base", "HEAD"]);
    assert_eq!(clean.code, 0, "{clean:?}");
    repo.write(
        "shop/work.py",
        &OLD.replace(
            "return get_old_setting",
            "get_old_setting('MORE')\n    return get_old_setting",
        ),
    );
    repo.write(
        "shop/new.py",
        "from shop.legacy import get_old_setting as legacy\nlegacy('A')\n",
    );
    repo.git(&["add", "-A"]);
    let checked = repo.check(&["check", "--staged", "--base", "HEAD", "--json"]);
    assert_eq!(checked.code, 1, "{checked:?}");
    assert_eq!(checked.json()["counts"]["blocking"], 2, "{checked:?}");
    let report = checked.json();
    let added = report["breaks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["file"] == "shop/work.py")
        .unwrap();
    assert_eq!(added["line"], 3, "the new call precedes the original one");
    let output = repo.check(&["check", "--staged", "--base", "HEAD"]);
    for word in ["shop/work.py", "shop/new.py", "read_setting"] {
        assert!(output.out.contains(word), "{output:?}");
    }
    let rules = repo.read(".drift/flow.toml");
    let again = repo.check(&["gate", "init", "--capability", STANDARD, "--freeze", HELPER]);
    assert_eq!(again.code, 0, "{again:?}");
    assert_eq!(repo.read(".drift/flow.toml"), rules);
    assert_eq!(repo.check(&["check", "--base", "HEAD"]).code, 1);
}

#[test]
fn choose_previews_available_callers_and_freezes_only_on_request() {
    let repo = service();
    let preview = repo.check(&["capabilities", "choose", STANDARD, "--dry-run"]);
    assert_eq!(preview.code, 0, "{preview:?}");
    assert!(preview.out.contains("shop/work.py:3"), "{preview:?}");
    assert!(!repo.root().join(".drift").exists());
    let chosen = repo.check(&["capabilities", "choose", STANDARD, "--freeze", HELPER]);
    assert_eq!(chosen.code, 0, "{chosen:?}");
    repo.commit("choice");
    repo.write("shop/new.py", OLD);
    let checked = repo.check(&["check", "--base", "HEAD"]);
    assert_eq!(checked.code, 1, "{checked:?}");
}

#[test]
fn the_signer_sees_a_freeze_and_its_removal() {
    use drift_gate::describe_change::{Texts, describe};
    let plain = "[[require]]\nname='config'\ncapability='config'\nonly_in=['config.py']\n";
    let frozen =
        format!("{plain}frozen=[{{helper='old.py::read', callers=['0123456789abcdef']}}]\n");
    let before = Texts {
        flow: Some(plain),
        ..Default::default()
    };
    let after = Texts {
        flow: Some(&frozen),
        ..Default::default()
    };
    let added = describe(&before, &after);
    let removed = describe(&after, &before);
    assert!(added[0].line().contains("old.py::read") && added[0].line().contains("stronger"));
    assert!(removed[0].line().contains("old.py::read") && removed[0].line().contains("weaker"));
}
