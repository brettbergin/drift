//! What a folder leaves out by a name alone is no free pass
//! (docs/flow.md, "What is left out, and what the gate still holds"):
//! a file under `vendor/`, `third_party/`, `node_modules/`, `.github/`
//! or `benches/`, or one its language's pack calls a test, is left out
//! of a requirement over a capability only while nothing of the
//! folder's own code imports it or calls into it. Once something
//! does, it is the folder's code wherever it sits, and is held as
//! any other; unless the folder's own rules list it in `ignore`,
//! which an owner seals.
//!
//! A copy of a package kept where its language says packages are kept
//! (Go's `vendor/` under a `go.mod`, a crate of its own under a
//! directory of such a name, a package under `node_modules` asked for
//! by its name) stays a package: it is what the lock is for.

mod common;

use std::collections::BTreeSet;

use common::{folder, languages};
use drift_flow::{
    Bounds, Breaks, Broken, Capabilities, File, Holding, Left, LeftBy, Packages, Project,
    Requirement, check_capabilities, left_reach,
};

fn shipped() -> Capabilities {
    let (capabilities, problems) = Capabilities::load(languages().packs());
    assert_eq!(problems, Vec::<String>::new());
    capabilities
}

fn only(capability: &str, only_in: &[&str]) -> Requirement {
    Requirement {
        name: format!("one way to do {capability}"),
        capability: Some(capability.to_string()),
        only_in: only_in.iter().map(|place| (*place).to_string()).collect(),
        ..Requirement::default()
    }
}

/// What the folder's rules (`rules`, the text of its
/// `.drift/flow.toml`) leave out of `files`, as a check has it: with
/// what its own code reaches judged. `tests` are the files a pack
/// calls tests.
fn left_of(files: &[File], rules: &str, tests: &[&str]) -> Left {
    let project = Project::parse(rules).expect("rules");
    let left = Left::of(Some(&project));
    let tests: BTreeSet<String> = tests.iter().map(|path| (*path).to_string()).collect();
    let reach = left_reach(files, &left, &tests, &Bounds::default());
    left.judging(tests, reach)
}

/// Each break of `requirement` in `files`, as `file:line callee`, with
/// whether it blocks.
fn breaks(files: &[File], requirement: &Requirement, left: &Left) -> Vec<String> {
    said(&found(files, requirement, left))
}

fn found(files: &[File], requirement: &Requirement, left: &Left) -> Vec<Broken> {
    let checked = check_capabilities(
        files,
        std::slice::from_ref(requirement),
        &Holding {
            capabilities: &shipped(),
            packages: &Packages::default(),
            left,
        },
        &Bounds::default(),
        &[],
    );
    assert_eq!(checked.problems, Vec::<String>::new());
    checked.broken
}

fn said(found: &[Broken]) -> Vec<String> {
    found
        .iter()
        .map(|broken| {
            let Breaks::Capability(carrying) = &broken.breaks else {
                panic!("not a capability's break: {broken:?}");
            };
            format!(
                "{}:{} {} {}",
                carrying.site.file,
                carrying.site.at.line + 1,
                carrying.callee,
                if broken.uncertain {
                    "not sure"
                } else {
                    "blocks"
                },
            )
        })
        .collect()
}

const CLIENT: &str = "\
import http.client


def request(host, path):
    return http.client.HTTPSConnection(host)
";

const DOOR: &str = "\
import http.client


def fetch(host):
    return http.client.HTTPSConnection(host).request(\"HEAD\", \"/\")
";

fn ping(module: &str) -> String {
    format!("from {module} import fetch\n\n\ndef ping(host):\n    return fetch(host)\n")
}

/// The audit's table (finding 3): a door under each directory drift
/// leaves out by its name, imported from `app/billing`.
#[test]
fn a_door_under_a_directory_left_out_by_its_name_is_held_once_the_folders_code_imports_it() {
    for (dir, module, tests) in [
        ("app/vendor", "app.vendor.client", false),
        ("app/third_party", "app.third_party.client", false),
        ("app/thirdparty", "app.thirdparty.client", false),
        ("app/node_modules/x", "app.node_modules.x.client", false),
        ("benches", "benches.client", false),
        ("benchsuite", "benchsuite.client", false),
        (".github/scripts", "scripts.client", false),
        ("tests", "tests.client", true),
        ("app/tests", "app.tests.client", true),
    ] {
        let door = format!("{dir}/client.py");
        let caller = ping(module);
        let files = folder(&[
            ("app/net/client.py", CLIENT),
            ("app/billing/ping.py", &caller),
            (&door, DOOR),
        ]);
        let tests: Vec<&str> = if tests { vec![door.as_str()] } else { vec![] };
        let left = left_of(&files, "", &tests);
        assert_eq!(
            breaks(
                &files,
                &only("http", &["app/net/client.py::request"]),
                &left
            ),
            [format!("{door}:5 http.client.HTTPSConnection blocks")],
            "{dir}"
        );
        assert_eq!(left.judged(&door), Some("app/billing/ping.py"), "{dir}");
        // With nothing of the folder's importing it, it is left out as
        // it was: someone else's code, or a test.
        let files = folder(&[("app/net/client.py", CLIENT), (&door, DOOR)]);
        let left = left_of(&files, "", &tests);
        assert_eq!(
            breaks(
                &files,
                &only("http", &["app/net/client.py::request"]),
                &left
            ),
            Vec::<String>::new(),
            "{dir}, not imported"
        );
        assert!(left.out(&door), "{dir}");
        assert_eq!(
            left.by(&door),
            Some(if tests.is_empty() {
                LeftBy::Name
            } else {
                LeftBy::Tests
            }),
            "{dir}"
        );
    }
}

#[test]
fn what_the_sealed_rules_list_in_ignore_is_left_out_though_the_folders_code_imports_it() {
    let caller = ping("app.vendor.client");
    let files = folder(&[
        ("app/net/client.py", CLIENT),
        ("app/billing/ping.py", &caller),
        ("app/vendor/client.py", DOOR),
    ]);
    let left = left_of(&files, "ignore = [\"app/vendor/**\"]\n", &[]);
    assert_eq!(
        breaks(
            &files,
            &only("http", &["app/net/client.py::request"]),
            &left
        ),
        Vec::<String>::new()
    );
    assert_eq!(left.by("app/vendor/client.py"), Some(LeftBy::Ignore));
    assert_eq!(left.judged("app/vendor/client.py"), None);
    // So is a test the rules list.
    let caller = ping("tests.client");
    let files = folder(&[
        ("app/net/client.py", CLIENT),
        ("app/billing/ping.py", &caller),
        ("tests/client.py", DOOR),
    ]);
    let left = left_of(&files, "ignore = [\"tests/**\"]\n", &["tests/client.py"]);
    assert_eq!(
        breaks(
            &files,
            &only("http", &["app/net/client.py::request"]),
            &left
        ),
        Vec::<String>::new()
    );
}

#[test]
fn what_is_reached_only_through_what_is_left_out_is_held_with_it_and_the_break_says_why() {
    // app -> vendor/a.py -> vendor/b.py, which has the door; and
    // vendor/c.py, which nothing imports.
    let caller = "from app.vendor import a\n\n\ndef ping(host):\n    return a.go(host)\n";
    let files = folder(&[
        ("app/net/client.py", CLIENT),
        ("app/billing/ping.py", caller),
        (
            "app/vendor/a.py",
            "from app.vendor.b import fetch\n\n\ndef go(host):\n    return fetch(host)\n",
        ),
        ("app/vendor/b.py", DOOR),
        ("app/vendor/c.py", DOOR),
    ]);
    let left = left_of(&files, "", &[]);
    let requirement = only("http", &["app/net/client.py::request"]);
    let found = found(&files, &requirement, &left);
    assert_eq!(
        said(&found),
        ["app/vendor/b.py:5 http.client.HTTPSConnection blocks"]
    );
    assert_eq!(left.judged("app/vendor/b.py"), Some("app/vendor/a.py"));
    assert!(left.out("app/vendor/c.py"));
    let Breaks::Capability(carrying) = &found[0].breaks else {
        panic!("a capability's break");
    };
    assert!(
        carrying.why.ends_with(
            "; app/vendor/b.py is under vendor, which drift leaves out unless the folder's own \
             code reaches it, and app/vendor/a.py does: do it the sanctioned way, or an owner \
             lists the file under ignore in .drift/flow.toml and seals it"
        ),
        "{}",
        carrying.why
    );
}

#[test]
fn a_test_that_opens_a_door_of_its_own_is_left_out_and_one_the_app_imports_is_not() {
    let files = folder(&[
        ("app/net/client.py", CLIENT),
        (
            "app/seed.py",
            "from app.tests.factories import fetch\n\n\ndef seed(host):\n    return fetch(host)\n",
        ),
        ("app/tests/factories.py", DOOR),
        ("app/tests/test_client.py", DOOR),
        // A test that imports a test reaches nothing for the folder.
        (
            "app/tests/test_more.py",
            "from app.tests.test_client import fetch\n\n\ndef test_it():\n    fetch(\"h\")\n",
        ),
    ]);
    let tests = [
        "app/tests/factories.py",
        "app/tests/test_client.py",
        "app/tests/test_more.py",
    ];
    let left = left_of(&files, "", &tests);
    assert_eq!(
        breaks(
            &files,
            &only("http", &["app/net/client.py::request"]),
            &left
        ),
        ["app/tests/factories.py:5 http.client.HTTPSConnection blocks"]
    );
    assert!(left.out("app/tests/test_client.py"));
    assert!(left.out("app/tests/test_more.py"));
}

#[test]
fn in_javascript_a_file_asked_for_by_its_path_is_the_folders_and_a_package_by_its_name_is_not() {
    let door = "const https = require(\"node:https\");\n\nfunction fetch(url) {\n  return https.get(url);\n}\n\nmodule.exports = { fetch };\n";
    let files = folder(&[
        (
            "web/net.js",
            "const https = require(\"node:https\");\n\nfunction request(url) {\n  return https.get(url);\n}\n\nmodule.exports = { request };\n",
        ),
        (
            "web/pay.js",
            "const { fetch } = require(\"./vendor/client\");\nconst pad = require(\"left-pad\");\n\nfunction pay(url) {\n  pad(url);\n  return fetch(url);\n}\n",
        ),
        ("web/vendor/client.js", door),
        // An installed package, kept in the tree: asked for by its
        // name, it is a package, read as one and held by the lock.
        ("node_modules/left-pad/index.js", door),
        ("web/node_modules/left-pad/index.js", door),
    ]);
    let left = left_of(&files, "", &[]);
    assert_eq!(
        breaks(&files, &only("http", &["web/net.js::request"]), &left),
        ["web/vendor/client.js:4 https.get blocks"]
    );
    assert!(left.out("node_modules/left-pad/index.js"));
    assert!(left.out("web/node_modules/left-pad/index.js"));
}

const GO_DOOR: &str = "package kit\n\nimport \"net/http\"\n\nfunc Fetch(url string) (*http.Response, error) {\n\treturn http.Get(url)\n}\n";

#[test]
fn in_go_what_is_under_vendor_is_a_package_and_what_the_module_itself_names_is_the_folders() {
    let files = folder(&[
        ("go.mod", "module example.com/shop\n\ngo 1.22\n"),
        (
            "net/client.go",
            "package net\n\nimport \"net/http\"\n\nfunc Request(url string) (*http.Response, error) {\n\treturn http.Get(url)\n}\n",
        ),
        (
            "main.go",
            "package main\n\nimport (\n\t\"example.com/shop/third_party/kit\"\n\tacme \"github.com/acme/kit\"\n)\n\nfunc main() {\n\tkit.Fetch(\"https://a\")\n\tacme.Fetch(\"https://b\")\n}\n",
        ),
        // A dependency as `go mod vendor` keeps it: thousands of doors
        // in a real tree, none of them the folder's.
        ("vendor/github.com/acme/kit/kit.go", GO_DOOR),
        // A package of the folder's own module that sits under a
        // directory of such a name: named by the module's path.
        ("third_party/kit/kit.go", GO_DOOR),
        // A package is a folder: the file beside is reached with it.
        (
            "third_party/kit/more.go",
            "package kit\n\nimport \"net/http\"\n\nfunc head(url string) (*http.Response, error) {\n\treturn http.Head(url)\n}\n",
        ),
        ("third_party/other/other.go", GO_DOOR),
    ]);
    let left = left_of(&files, "", &[]);
    assert_eq!(
        breaks(&files, &only("http", &["net/client.go"]), &left),
        [
            "third_party/kit/kit.go:6 http.Get blocks",
            "third_party/kit/more.go:6 http.Head blocks",
        ]
    );
    assert!(left.out("vendor/github.com/acme/kit/kit.go"));
    assert!(left.out("third_party/other/other.go"));
}

#[test]
fn in_rust_a_crate_of_its_own_under_such_a_directory_is_a_package_and_a_module_is_the_folders() {
    let door = "pub fn save(path: &str) {\n    std::fs::write(path, b\"x\").unwrap();\n}\n";
    let files = folder(&[
        (
            "Cargo.toml",
            "[package]\nname = \"shop\"\nversion = \"0.1.0\"\n\n[dependencies]\nkit = { path = \"vendor/kit\" }\n",
        ),
        (
            "src/main.rs",
            "mod store;\nmod third_party;\n\nfn main() {\n    kit::save(\"a\");\n    third_party::save(\"b\");\n}\n",
        ),
        ("src/store.rs", door),
        ("src/third_party/mod.rs", door),
        // As `cargo vendor` keeps a crate.
        (
            "vendor/kit/Cargo.toml",
            "[package]\nname = \"kit\"\nversion = \"1.0.0\"\n",
        ),
        ("vendor/kit/src/lib.rs", door),
    ]);
    let left = left_of(&files, "", &[]);
    assert_eq!(
        breaks(&files, &only("files-write", &["src/store.rs"]), &left),
        ["src/third_party/mod.rs:2 std::fs::write blocks"]
    );
    assert!(left.out("vendor/kit/src/lib.rs"));
}

#[test]
fn in_ruby_a_constant_the_app_sends_to_is_the_folders_wherever_it_is_opened() {
    let files = folder(&[
        (
            "app/net.rb",
            "require \"net/http\"\n\nmodule Net2\n  def self.request(uri)\n    Net::HTTP.get(uri)\n  end\nend\n",
        ),
        (
            "app/pay.rb",
            "module Pay\n  def self.go(uri)\n    Kit.fetch(uri)\n  end\nend\n",
        ),
        (
            "vendor/kit.rb",
            "require \"net/http\"\n\nmodule Kit\n  def self.fetch(uri)\n    Net::HTTP.get(uri)\n  end\nend\n",
        ),
        (
            "vendor/unused.rb",
            "require \"net/http\"\n\nmodule Unused\n  def self.fetch(uri)\n    Net::HTTP.get(uri)\n  end\nend\n",
        ),
    ]);
    let left = left_of(&files, "", &[]);
    assert_eq!(
        breaks(&files, &only("http", &["app/net.rb"]), &left),
        ["vendor/kit.rb:5 get blocks"]
    );
    assert_eq!(left.judged("vendor/kit.rb"), Some("app/pay.rb"));
    // What the sealed rules list stays out.
    let left = left_of(&files, "ignore = [\"vendor/**\"]\n", &[]);
    assert_eq!(
        breaks(&files, &only("http", &["app/net.rb"]), &left),
        Vec::<String>::new()
    );
}

#[test]
fn a_bare_name_only_a_test_has_is_not_a_reach() {
    // `sign_in` is the framework's; a helper of the tests happens to
    // be called the same, and is the one function of that name.
    let files = folder(&[
        (
            "app/net.rb",
            "require \"net/http\"\n\nmodule Net2\n  def self.request(uri)\n    Net::HTTP.get(uri)\n  end\nend\n",
        ),
        (
            "app/sessions.rb",
            "class Sessions\n  def create(user)\n    sign_in(user)\n  end\nend\n",
        ),
        (
            "spec/support/login.rb",
            "require \"net/http\"\n\ndef sign_in(user)\n  Net::HTTP.get(user)\nend\n",
        ),
    ]);
    let left = left_of(&files, "", &["spec/support/login.rb"]);
    assert_eq!(
        breaks(&files, &only("http", &["app/net.rb"]), &left),
        Vec::<String>::new()
    );
    assert_eq!(left.by("spec/support/login.rb"), Some(LeftBy::Tests));
}

#[test]
fn a_directory_the_folder_says_is_its_own_is_held_whether_or_not_anything_imports_it() {
    let files = folder(&[
        ("app/net/client.py", CLIENT),
        ("app/vendor/client.py", DOOR),
    ]);
    let left = left_of(&files, "ignore = [\"!app/vendor/**\"]\n", &[]);
    assert_eq!(
        breaks(
            &files,
            &only("http", &["app/net/client.py::request"]),
            &left
        ),
        ["app/vendor/client.py:5 http.client.HTTPSConnection blocks"]
    );
    assert_eq!(left.by("app/vendor/client.py"), None);
}

#[test]
fn what_is_left_out_is_counted_by_the_rule_that_leaves_it_out() {
    let caller = ping("app.vendor.client");
    let files = folder(&[
        ("app/billing/ping.py", &caller),
        ("app/vendor/client.py", DOOR),
        ("app/vendor/unused.py", DOOR),
        ("generated/api.py", DOOR),
        ("tests/test_api.py", DOOR),
    ]);
    let left = left_of(
        &files,
        "ignore = [\"generated/**\"]\n",
        &["tests/test_api.py"],
    );
    let by: Vec<(String, Option<LeftBy>)> = files
        .iter()
        .map(|file| (file.path.clone(), left.by(&file.path)))
        .collect();
    assert_eq!(
        by,
        [
            ("app/billing/ping.py".to_string(), None),
            // Judged: the folder's code imports it.
            ("app/vendor/client.py".to_string(), None),
            ("app/vendor/unused.py".to_string(), Some(LeftBy::Name)),
            ("generated/api.py".to_string(), Some(LeftBy::Ignore)),
            ("tests/test_api.py".to_string(), Some(LeftBy::Tests)),
        ]
    );
}
