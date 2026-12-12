//! `drift capabilities record PACKAGE... --none [PATH]`: a package
//! whose name is also a folder of the current folder (`config`, `i18n`)
//! is recorded all the same. A folder given after the options is the
//! folder and every word before them a package; with none given, the
//! last word is the folder only if it is one and no manifest of the
//! folder the command would work in lists a package of the name.
//!
//! These need the packs' grammars built: `make grammars`.

mod common;

use common::Repo;

const MANIFEST: &str = "{\n  \"name\": \"app\",\n  \"dependencies\": {\n    \"config\": \"3.3.12\",\n    \"i18n\": \"0.15.1\",\n    \"left-pad\": \"1.3.0\"\n  }\n}\n";

/// A folder whose manifest lists `config` and `i18n`, with folders of
/// the same names in it, and nothing installed.
fn named_as_its_folders() -> Repo {
    let repo = Repo::new();
    repo.write("package.json", MANIFEST);
    repo.write("index.js", "console.log(\"hello\");\n");
    repo.write("config/default.yml", "port: 3000\n");
    repo.write("i18n/en.json", "{}\n");
    repo.commit("first");
    repo
}

fn recorded(repo: &Repo, name: &str) -> bool {
    std::fs::read_to_string(repo.root().join(".drift/effects.lock"))
        .is_ok_and(|lock| lock.contains(&format!("name = \"{name}\"")))
}

#[test]
fn a_package_named_as_a_folder_is_recorded_from_inside_the_folder() {
    let repo = named_as_its_folders();
    let ran = repo.check(&["capabilities", "record", "config", "--none"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out
            .contains("config is added, declared to reach nothing"),
        "{ran:?}"
    );
    assert!(recorded(&repo, "config"));
    // In the folder itself, not in the folder of the name.
    assert!(!repo.root().join("config/.drift").exists());
}

#[test]
fn packages_named_as_folders_are_recorded_together() {
    let repo = named_as_its_folders();
    let ran = repo.check(&["capabilities", "record", "config", "i18n", "--none"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(recorded(&repo, "config"), "{ran:?}");
    assert!(recorded(&repo, "i18n"), "{ran:?}");
    assert!(!repo.root().join("i18n/.drift").exists());
}

#[test]
fn a_package_named_as_a_folder_is_recorded_with_the_folder_given() {
    let repo = named_as_its_folders();
    // From inside, the folder as `.`.
    let ran = repo.check(&["capabilities", "record", "config", "--none", "."]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(recorded(&repo, "config"), "{ran:?}");
    // From inside, the folder whole, and both names at once.
    let whole = repo.root();
    let ran = repo.check(&[
        "capabilities",
        "record",
        "i18n",
        "left-pad",
        "--none",
        whole.to_str().unwrap(),
    ]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(recorded(&repo, "i18n"), "{ran:?}");
    assert!(recorded(&repo, "left-pad"), "{ran:?}");
}

#[test]
fn a_folder_given_before_the_options_is_still_the_folder() {
    let repo = named_as_its_folders();
    // From above the folder, as it was: PACKAGE PATH --none.
    let ran = repo.check_in(
        &repo.top(),
        &["capabilities", "record", "left-pad", "repo", "--none"],
        &[],
    );
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(recorded(&repo, "left-pad"), "{ran:?}");
    // And a package named as a folder of where the command is run,
    // with the folder after it.
    std::fs::create_dir_all(repo.top().join("config")).unwrap();
    let ran = repo.check_in(
        &repo.top(),
        &["capabilities", "record", "config", "repo", "--none"],
        &[],
    );
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(recorded(&repo, "config"), "{ran:?}");
}

#[test]
fn a_folder_no_manifest_lists_is_the_folder_and_after_the_options_always() {
    let repo = named_as_its_folders();
    // `inner` is a folder with a manifest of its own; the folder above
    // lists no package `inner`, so it is where left-pad is recorded.
    repo.write(
        "inner/package.json",
        "{\n  \"name\": \"inner\",\n  \"dependencies\": {\n    \"left-pad\": \"1.3.0\"\n  }\n}\n",
    );
    let ran = repo.check(&["capabilities", "record", "left-pad", "inner", "--none"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        std::fs::read_to_string(repo.root().join("inner/.drift/effects.lock"))
            .is_ok_and(|lock| lock.contains("name = \"left-pad\"")),
        "{ran:?}"
    );
    assert!(!recorded(&repo, "left-pad"));
    // After the options a word is the folder, whatever a manifest
    // lists: `config` here is the folder, which lists no left-pad.
    let ran = repo.check(&[
        "capabilities",
        "record",
        "left-pad",
        "--none",
        "--language",
        "javascript",
        "config",
    ]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        std::fs::read_to_string(repo.root().join("config/.drift/effects.lock"))
            .is_ok_and(|lock| lock.contains("name = \"left-pad\"")),
        "{ran:?}"
    );
    // A folder alone names no package: said, with how to say which.
    let ran = repo.check(&["capabilities", "record", "inner", "--none"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(
        ran.err
            .contains("inner is a folder here, and no manifest lists a package inner"),
        "{ran:?}"
    );
}
