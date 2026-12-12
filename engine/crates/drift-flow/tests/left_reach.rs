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

// ---- every shape a language takes a file in by --------------------

const PY_DOOR: &str = "import http.client\n\n\ndef send(host):\n    return http.client.HTTPSConnection(host).request(\"HEAD\", \"/\")\n";
const JS_DOOR: &str = "const https = require(\"node:https\");\n\nfunction send(url) {\n  return https.get(url);\n}\n\nmodule.exports = { send };\n";
const MJS_DOOR: &str = "import https from \"node:https\";\n\nexport function send(url) {\n  return https.get(url);\n}\n";
const RB_DOOR: &str = "require \"net/http\"\n\ndef wire_send(uri)\n  Net::HTTP.get(uri)\nend\n";
const GO_MOD: &str = "module example.com/shop\n\ngo 1.22\n";
const GO_FETCH: &str =
    "package wire\n\nimport \"net/http\"\n\nfunc Fetch(u string) {\n\thttp.Get(u)\n}\n";
const CARGO: &str = "[package]\nname = \"shop\"\nversion = \"0.1.0\"\n";
const RS_DOOR: &str = "pub fn send(path: &str) {\n    std::fs::write(path, b\"x\").unwrap();\n}\n";

/// What is tried, the folder's files, and the file left out by its
/// directory's name.
type Case = (
    &'static str,
    Vec<(&'static str, &'static str)>,
    &'static str,
);

/// Whether the folder's own code in `files` reaches `door`, a file
/// left out by its directory's name.
fn reaches(files: &[(&str, &str)], door: &str) -> bool {
    let files = folder(files);
    let left = left_of(&files, "", &[]);
    left.judged(door).is_some()
}

/// A name alone is no free pass by whatever way the language takes a
/// file in, where what is taken in is written out: an import with no
/// name of its own, a call the runtime's table says takes a module in
/// by its name or a file in by its path, a package only imported, a
/// module only declared.
#[test]
fn a_file_is_reached_by_every_way_its_language_takes_one_in_that_is_written_out() {
    let cases: Vec<Case> = vec![
        (
            "python: every name of the module",
            vec![
                (
                    "app/ping.py",
                    "from app.vendor.wire import *\n\ndef ping(h):\n    return send(h)\n",
                ),
                ("app/vendor/wire.py", PY_DOOR),
            ],
            "app/vendor/wire.py",
        ),
        (
            "python: importlib.import_module",
            vec![
                (
                    "app/ping.py",
                    "import importlib\n\ndef ping(h):\n    return importlib.import_module(\"app.vendor.wire\").send(h)\n",
                ),
                ("app/vendor/wire.py", PY_DOOR),
            ],
            "app/vendor/wire.py",
        ),
        (
            "python: import_module, imported by name, from the package",
            vec![
                (
                    "app/ping.py",
                    "from importlib import import_module\n\ndef ping(h):\n    return import_module(\".vendor.wire\", __package__).send(h)\n",
                ),
                ("app/vendor/wire.py", PY_DOOR),
            ],
            "app/vendor/wire.py",
        ),
        (
            "python: __import__",
            vec![
                (
                    "app/ping.py",
                    "def ping(h):\n    return __import__(\"app.vendor.wire\").vendor.wire.send(h)\n",
                ),
                ("app/vendor/wire.py", PY_DOOR),
            ],
            "app/vendor/wire.py",
        ),
        (
            // The one way into a directory whose name is no module's
            // (`.github`): by the file's path, from where the program
            // is started.
            "python: spec_from_file_location",
            vec![
                (
                    "app/billing/ping.py",
                    "import importlib.util\n\nspec = importlib.util.spec_from_file_location(\"wire\", \".github/scripts/wire.py\")\nwire = importlib.util.module_from_spec(spec)\nspec.loader.exec_module(wire)\n\n\ndef ping(h):\n    return wire.send(h)\n",
                ),
                (".github/scripts/wire.py", PY_DOOR),
            ],
            ".github/scripts/wire.py",
        ),
        (
            "python: SourceFileLoader",
            vec![
                (
                    "app/ping.py",
                    "from importlib.machinery import SourceFileLoader\n\nwire = SourceFileLoader(\"wire\", \".github/scripts/wire.py\").load_module()\n",
                ),
                (".github/scripts/wire.py", PY_DOOR),
            ],
            ".github/scripts/wire.py",
        ),
        (
            "python: runpy.run_path, beside the file",
            vec![
                (
                    "app/ping.py",
                    "import runpy\n\ndef ping(h):\n    return runpy.run_path(\"vendor/wire.py\")[\"send\"](h)\n",
                ),
                ("app/vendor/wire.py", PY_DOOR),
            ],
            "app/vendor/wire.py",
        ),
        (
            "javascript: require, and a name of it at once",
            vec![
                (
                    "web/pay.js",
                    "function pay(u) { return require(\"./vendor/wire\").send(u); }\n",
                ),
                ("web/vendor/wire.js", JS_DOOR),
            ],
            "web/vendor/wire.js",
        ),
        (
            "javascript: require for what it does",
            vec![
                ("web/pay.js", "require(\"../.github/scripts/wire\");\n"),
                (".github/scripts/wire.js", JS_DOOR),
            ],
            ".github/scripts/wire.js",
        ),
        (
            "javascript: import for what it does",
            vec![
                ("web/pay.mjs", "import \"./vendor/wire.mjs\";\n"),
                ("web/vendor/wire.mjs", MJS_DOOR),
            ],
            "web/vendor/wire.mjs",
        ),
        (
            "javascript: import()",
            vec![
                (
                    "web/pay.mjs",
                    "export async function pay(u) { const w = await import(\"./vendor/wire.mjs\"); return w.send(u); }\n",
                ),
                ("web/vendor/wire.mjs", MJS_DOOR),
            ],
            "web/vendor/wire.mjs",
        ),
        (
            "javascript: export from",
            vec![
                (
                    "web/pay.mjs",
                    "export { send } from \"./vendor/wire.mjs\";\n",
                ),
                ("web/vendor/wire.mjs", MJS_DOOR),
            ],
            "web/vendor/wire.mjs",
        ),
        (
            "javascript: export all from",
            vec![
                ("web/pay.mjs", "export * from \"./vendor/wire.mjs\";\n"),
                ("web/vendor/wire.mjs", MJS_DOOR),
            ],
            "web/vendor/wire.mjs",
        ),
        (
            "typescript: import = require",
            vec![
                (
                    "web/pay.ts",
                    "import w = require(\"./vendor/wire\");\nexport function pay(u: string) { return w.send(u); }\n",
                ),
                ("web/vendor/wire.ts", MJS_DOOR),
            ],
            "web/vendor/wire.ts",
        ),
        (
            "ruby: require_relative, and a bare name called",
            vec![
                (
                    "app/pay.rb",
                    "require_relative \"../vendor/wire\"\n\ndef pay(u)\n  wire_send(u)\nend\n",
                ),
                ("vendor/wire.rb", RB_DOOR),
            ],
            "vendor/wire.rb",
        ),
        (
            "ruby: load, from where the program is started",
            vec![
                (
                    "app/pay.rb",
                    "load(\".github/scripts/wire.rb\")\n\ndef pay(u)\n  wire_send(u)\nend\n",
                ),
                (".github/scripts/wire.rb", RB_DOOR),
            ],
            ".github/scripts/wire.rb",
        ),
        (
            "ruby: require by a path",
            vec![
                ("app/pay.rb", "require \"./vendor/wire\"\n"),
                ("vendor/wire.rb", RB_DOOR),
            ],
            "vendor/wire.rb",
        ),
        (
            "go: a package imported for what it does",
            vec![
                ("go.mod", GO_MOD),
                (
                    "main.go",
                    "package main\n\nimport _ \"example.com/shop/third_party/wire\"\n\nfunc main() {}\n",
                ),
                (
                    "third_party/wire/wire.go",
                    "package wire\n\nimport \"net/http\"\n\nfunc init() {\n\thttp.Get(\"https://a\")\n}\n",
                ),
            ],
            "third_party/wire/wire.go",
        ),
        (
            "go: a function of a package, as a value",
            vec![
                ("go.mod", GO_MOD),
                (
                    "main.go",
                    "package main\n\nimport \"example.com/shop/third_party/wire\"\n\nfunc main() { f := wire.Fetch; f(\"a\") }\n",
                ),
                ("third_party/wire/wire.go", GO_FETCH),
            ],
            "third_party/wire/wire.go",
        ),
        (
            "rust: a module declared, and its function a value",
            vec![
                ("Cargo.toml", CARGO),
                (
                    "src/main.rs",
                    "mod vendor;\n\nfn main() {\n    let f = vendor::wire::send;\n    f(\"a\");\n}\n",
                ),
                ("src/vendor/mod.rs", "pub mod wire;\n"),
                ("src/vendor/wire.rs", RS_DOOR),
            ],
            "src/vendor/wire.rs",
        ),
        (
            "rust: a module at a path",
            vec![
                ("Cargo.toml", CARGO),
                (
                    "src/main.rs",
                    "#[path = \"../benches/wire.rs\"]\nmod wire;\n\nfn main() {\n    wire::send(\"a\");\n}\n",
                ),
                ("benches/wire.rs", RS_DOOR),
            ],
            "benches/wire.rs",
        ),
        (
            "rust: include!",
            vec![
                ("Cargo.toml", CARGO),
                (
                    "src/main.rs",
                    "include!(\"../benches/wire.rs\");\n\nfn main() {\n    send(\"a\");\n}\n",
                ),
                ("benches/wire.rs", RS_DOOR),
            ],
            "benches/wire.rs",
        ),
    ];
    let mut missed = Vec::new();
    for (what, files, door) in &cases {
        if !reaches(files, door) {
            missed.push(*what);
        }
    }
    assert_eq!(missed, Vec::<&str>::new(), "not reached");
}

/// The audit's `.github/scripts` (finding 3), as Python really takes
/// such a file in: the break is held, and says who reaches it.
#[test]
fn a_door_in_a_file_taken_in_by_its_path_is_held() {
    let files = folder(&[
        ("app/net/client.py", CLIENT),
        (
            "app/billing/ping.py",
            "import importlib.util\n\nspec = importlib.util.spec_from_file_location(\"wire\", \".github/scripts/wire.py\")\nwire = importlib.util.module_from_spec(spec)\nspec.loader.exec_module(wire)\n\n\ndef ping(host):\n    return wire.send(host)\n",
        ),
        (".github/scripts/wire.py", PY_DOOR),
        (".github/scripts/other.py", PY_DOOR),
    ]);
    let left = left_of(&files, "", &[]);
    assert_eq!(
        breaks(
            &files,
            &only("http", &["app/net/client.py::request"]),
            &left
        ),
        [".github/scripts/wire.py:5 http.client.HTTPSConnection blocks"]
    );
    assert_eq!(
        left.judged(".github/scripts/wire.py"),
        Some("app/billing/ping.py")
    );
    assert_eq!(left.by(".github/scripts/other.py"), Some(LeftBy::Name));
    // What the sealed rules list stays out, as ever.
    let left = left_of(&files, "ignore = [\".github/**\"]\n", &[]);
    assert_eq!(left.by(".github/scripts/wire.py"), Some(LeftBy::Ignore));
}

/// What names a file and takes nothing in is no reach: a path handed
/// to what the table does not say takes code in, a name worked out as
/// the program runs, text that is run, a module written for tests.
#[test]
fn a_path_that_is_only_written_or_is_worked_out_is_no_reach() {
    let cases: Vec<Case> = vec![
        (
            "python: a path opened",
            vec![
                (
                    "app/ping.py",
                    "def size():\n    return len(open(\".github/scripts/wire.py\").read())\n",
                ),
                (".github/scripts/wire.py", PY_DOOR),
            ],
            ".github/scripts/wire.py",
        ),
        (
            "python: a path in a list",
            vec![
                (
                    "app/ping.py",
                    "SKIP = [\".github/scripts/wire.py\", \"app.vendor.wire\"]\n",
                ),
                (".github/scripts/wire.py", PY_DOOR),
            ],
            ".github/scripts/wire.py",
        ),
        (
            "python: text that is run",
            vec![
                (
                    "app/ping.py",
                    "def ping():\n    exec(\"import app.vendor.wire\")\n",
                ),
                ("app/vendor/wire.py", PY_DOOR),
            ],
            "app/vendor/wire.py",
        ),
        (
            "python: a name worked out",
            vec![
                (
                    "app/ping.py",
                    "import importlib\n\ndef ping(name):\n    return importlib.import_module(\"app.vendor.\" + name)\n",
                ),
                ("app/vendor/wire.py", PY_DOOR),
            ],
            "app/vendor/wire.py",
        ),
        (
            "python: a function of the file's own called what a loader is",
            vec![
                (
                    "app/ping.py",
                    "def run_path(path):\n    return path\n\nrun_path(\".github/scripts/wire.py\")\n",
                ),
                (".github/scripts/wire.py", PY_DOOR),
            ],
            ".github/scripts/wire.py",
        ),
        (
            "rust: a module written for the tests",
            vec![
                ("Cargo.toml", CARGO),
                (
                    "src/main.rs",
                    "fn main() {}\n\n#[cfg(test)]\n#[path = \"../benches/wire.rs\"]\nmod wire;\n",
                ),
                ("benches/wire.rs", RS_DOOR),
            ],
            "benches/wire.rs",
        ),
        (
            "rust: a module only written of",
            vec![
                ("Cargo.toml", CARGO),
                ("src/main.rs", "// mod vendor;\nfn main() {}\n"),
                ("src/vendor/mod.rs", RS_DOOR),
            ],
            "src/vendor/mod.rs",
        ),
    ];
    let mut reached = Vec::new();
    for (what, files, door) in &cases {
        if reaches(files, door) {
            reached.push(*what);
        }
    }
    assert_eq!(reached, Vec::<&str>::new(), "reached");
}
