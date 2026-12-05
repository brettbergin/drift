//! Which of a language's files are its tests: what `[tests]` in a
//! pack's `language.toml` says, and what the packs drift carries say.
//! No grammar is loaded here; a pack is data.

mod common;

use std::fs;
use std::path::PathBuf;

use drift_syntax::Packs;

/// A folder of packs made for one test, removed when it goes.
struct Folder(PathBuf);

impl Folder {
    fn new(tag: &str, packs: &[(&str, &str)]) -> Self {
        let root =
            std::env::temp_dir().join(format!("drift-test-files-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (name, toml) in packs {
            fs::create_dir_all(root.join(name)).unwrap();
            fs::write(root.join(name).join("language.toml"), toml).unwrap();
        }
        Self(root)
    }

    fn packs(&self) -> (Packs, Vec<String>) {
        Packs::load(&self.0, &self.0.join("grammars"))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const GO: &str = r#"
name = "go"

[detect]
extensions = ["go"]

[tests]
files = ["*_test.go"]
folders = ["testdata", "src/test"]
"#;

const C: &str = r#"
name = "c"

[detect]
extensions = ["c", "h"]
"#;

#[test]
fn a_pack_says_which_of_its_files_are_tests() {
    let folder = Folder::new("says", &[("go", GO), ("c", C)]);
    let (packs, problems) = folder.packs();
    assert_eq!(problems, Vec::<String>::new());
    let go = packs.pack("go").unwrap();
    assert_eq!(go.tests.files, vec!["*_test.go".to_string()]);
    assert_eq!(
        go.tests.folders,
        vec!["testdata".to_string(), "src/test".to_string()]
    );
    // A file's whole name, `*` standing for any run of characters.
    assert!(go.is_test("server_test.go"));
    assert!(go.is_test("api/v1/server_test.go"));
    assert!(!go.is_test("server.go"));
    assert!(!go.is_test("server_test.go.orig"));
    assert!(
        !go.is_test("api_test.go/server.go"),
        "a folder's name is not a file's"
    );
    // Any folder on the way of that name, and a run of folders for one
    // with a `/` in it.
    assert!(go.is_test("testdata/fixture.go"));
    assert!(go.is_test("cmd/testdata/deep/fixture.go"));
    assert!(!go.is_test("mytestdata/fixture.go"));
    assert!(
        !go.is_test("testdata.go"),
        "a file's name is not a folder's"
    );
    assert!(go.is_test("app/src/test/thing.go"));
    assert!(!go.is_test("src/thing.go"));
    assert!(!go.is_test("test/src/thing.go"));
    // A pack that declares none has no tests.
    let c = packs.pack("c").unwrap();
    assert!(c.tests.files.is_empty() && c.tests.folders.is_empty());
    assert!(!c.is_test("tests/a.c"));
    assert!(!c.is_test("a_test.c"));
}

#[test]
fn a_test_pattern_that_cannot_match_is_a_problem() {
    let wrong = |tests: &str| {
        let pack = format!("name = \"go\"\n\n[tests]\n{tests}\n");
        let folder = Folder::new(&format!("wrong-{}", tests.len()), &[("go", &pack)]);
        let (packs, problems) = folder.packs();
        assert!(packs.pack("go").is_none(), "{tests}: {problems:?}");
        assert_eq!(problems.len(), 1, "{problems:?}");
        problems[0].clone()
    };
    assert_eq!(
        wrong("files = [\"cmd/*_test.go\"]"),
        "go/language.toml: tests: \"cmd/*_test.go\" is a file's name, which has no `/` in it"
    );
    assert_eq!(
        wrong("files = [\"\"]"),
        "go/language.toml: tests: a file's name is empty"
    );
    assert_eq!(
        wrong("folders = [\"/tests/\"]"),
        "go/language.toml: tests: \"/tests/\" is not folders' names with `/` between"
    );
    assert_eq!(
        wrong("folders = [\"a/../b\"]"),
        "go/language.toml: tests: \"a/../b\" is not folders' names with `/` between"
    );
    assert_eq!(
        wrong("folders = [\"te*\"]"),
        "go/language.toml: tests: \"te*\" is not folders' names with `/` between"
    );
    assert!(
        wrong("fixtures = [\"x\"]").starts_with("go/language.toml: "),
        "a word the table does not know is refused"
    );
}

/// The packs drift carries.
fn carried() -> Packs {
    let root = common::root();
    let (packs, problems) = Packs::load(&root.join("packs"), &root.join("build/grammars"));
    assert!(problems.is_empty(), "{problems:?}");
    packs
}

#[test]
fn the_packs_drift_carries_know_their_languages_tests() {
    let packs = carried();
    let says = |pack: &str, path: &str| packs.pack(pack).unwrap().is_test(path);
    let tests = [
        ("go", "handlers/server_test.go"),
        ("go", "internal/testdata/input.go"),
        ("python", "test_app.py"),
        ("python", "store/db_test.py"),
        ("python", "conftest.py"),
        ("python", "tests/helpers.py"),
        ("javascript", "src/server.test.js"),
        ("javascript", "src/server.spec.mjs"),
        ("javascript", "src/__tests__/server.js"),
        ("typescript", "src/server.test.ts"),
        ("typescript", "src/server.spec.ts"),
        ("typescript", "src/__tests__/server.ts"),
        ("tsx", "src/App.test.tsx"),
        ("tsx", "src/__tests__/App.tsx"),
        ("rust", "tests/api.rs"),
        ("rust", "crates/web/tests/common/mod.rs"),
        ("c", "tests/check_parse.c"),
        ("c", "test/main.c"),
        ("swift", "Tests/AppTests/AppTests.swift"),
        ("bash", "tests/run.sh"),
    ];
    for (pack, path) in tests {
        assert!(says(pack, path), "{pack} does not call {path} a test");
    }
    let program = [
        ("go", "handlers/server.go"),
        ("go", "testing.go"),
        ("python", "app.py"),
        ("python", "latest.py"),
        ("python", "contest.py"),
        ("python", "testing/tools.py"),
        ("javascript", "src/server.js"),
        ("javascript", "src/attest.js"),
        ("typescript", "src/server.ts"),
        ("tsx", "src/App.tsx"),
        ("rust", "src/main.rs"),
        ("c", "src/main.c"),
        ("swift", "Sources/App/App.swift"),
        ("bash", "deploy.sh"),
    ];
    for (pack, path) in program {
        assert!(!says(pack, path), "{pack} calls {path} a test");
    }
    // A language with no such convention declares none.
    for pack in [
        "css",
        "html",
        "json",
        "markdown",
        "toml",
        "yaml",
        "make",
        "dockerfile",
    ] {
        let pack = packs.pack(pack).unwrap();
        assert!(
            pack.tests.files.is_empty() && pack.tests.folders.is_empty(),
            "{} declares tests",
            pack.name
        );
    }
}
