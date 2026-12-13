//! Effect summaries in each language that has a boundary table, by
//! the packs' own catalogs: a function that calls a function that
//! reaches a door has the door's effect, surely where that language's
//! calls are worked out surely. Python's are held in `summary.rs`.

mod common;

use common::real;
use drift_flow::{Bounds, File, Resolved, Summaries, summaries};

/// Every effect of every function, one a line: the place, the effect,
/// whether it is sure, how many calls away its door is, and how the
/// first call of its chain was worked out.
fn told(files: &[File], all: &Summaries) -> Vec<String> {
    let mut lines = Vec::new();
    for scope in all.scopes() {
        let summary = all.summary(files, scope);
        for reached in &summary.effects {
            let how = match reached.chain.first().map(|link| link.resolved) {
                None => "",
                Some(Resolved::Import { .. }) => " by import",
                Some(Resolved::Server { .. }) => " by server",
                Some(Resolved::Name {
                    same_file: true, ..
                }) => " in this file",
                Some(Resolved::Name { .. }) => " by name",
                Some(Resolved::Written) => " written",
            };
            lines.push(format!(
                "{} {} {} {}{how}",
                summary.place,
                reached.effect,
                if reached.sure { "sure" } else { "unsure" },
                reached.depth,
            ));
        }
    }
    lines
}

fn summed(sources: &[(&str, &str)]) -> Vec<String> {
    let files = real(sources);
    let all = summaries(&files, &[], &Bounds::default());
    assert!(!all.truncated);
    told(&files, &all)
}

#[test]
fn a_wrapper_in_javascript_is_sure_in_its_file_and_by_an_import() {
    let lines = summed(&[
        (
            "src/doors.js",
            "const fs = require(\"fs\");\n\nfunction load(path) {\n  return fs.readFileSync(path, \"utf8\");\n}\n\nfunction settings() {\n  return JSON.parse(load(\"settings.json\"));\n}\n\nmodule.exports = { load, settings };\n",
        ),
        (
            "src/app.js",
            "const { load } = require(\"./doors\");\n\nfunction start() {\n  return load(\"start.txt\");\n}\n\nfunction later(store) {\n  return store.load(\"later.txt\");\n}\n",
        ),
    ]);
    assert_eq!(
        lines,
        [
            "src/doors.js::load fs.read sure 0",
            "src/doors.js::settings fs.read sure 1 in this file",
            "src/app.js::start fs.read sure 1 by import",
            "src/app.js::later fs.read unsure 1 by name",
        ]
    );
}

#[test]
fn a_wrapper_in_typescript_is_sure_by_an_import() {
    let lines = summed(&[
        (
            "src/doors.ts",
            "import { readFileSync } from \"node:fs\";\n\nexport function load(path: string): string {\n  return readFileSync(path, \"utf8\");\n}\n",
        ),
        (
            "src/app.ts",
            "import { load } from \"./doors\";\n\nexport function start(): string {\n  return load(\"start.txt\");\n}\n",
        ),
    ]);
    assert_eq!(
        lines,
        [
            "src/doors.ts::load fs.read sure 0",
            "src/app.ts::start fs.read sure 1 by import",
        ]
    );
}

#[test]
fn a_wrapper_in_go_is_sure_in_its_file_and_by_an_import_from_another() {
    let lines = summed(&[
        (
            "store/store.go",
            "package store\n\nimport \"os\"\n\nfunc Load(path string) ([]byte, error) {\n\treturn os.ReadFile(path)\n}\n\nfunc Settings() ([]byte, error) {\n\treturn Load(\"settings.json\")\n}\n",
        ),
        (
            "main.go",
            "package main\n\nimport \"example.com/app/store\"\n\nfunc start() ([]byte, error) {\n\treturn store.Load(\"start.txt\")\n}\n",
        ),
    ]);
    assert_eq!(
        lines,
        [
            "store/store.go::Load fs.read sure 0",
            "store/store.go::Settings fs.read sure 1 in this file",
            "main.go::start fs.read sure 1 by import",
        ]
    );
}

#[test]
fn a_wrapper_in_rust_is_sure_in_its_file_and_by_import_from_another_and_a_macro_is_a_door() {
    let lines = summed(&[
        (
            "src/store.rs",
            "use std::fs;\n\npub fn load(path: &str) -> std::io::Result<String> {\n    fs::read_to_string(path)\n}\n\npub fn settings() -> std::io::Result<String> {\n    load(\"settings.json\")\n}\n\npub fn say(line: &str) {\n    println!(\"{line}\");\n}\n\npub fn shout(line: &str) {\n    say(line)\n}\n",
        ),
        (
            "src/main.rs",
            "mod store;\n\nuse crate::store::load;\n\nfn start() -> std::io::Result<String> {\n    load(\"start.txt\")\n}\n\nfn other() -> std::io::Result<String> {\n    store::settings()\n}\n",
        ),
    ]);
    assert_eq!(
        lines,
        [
            "src/store.rs::load fs.read sure 0",
            "src/store.rs::settings fs.read sure 1 in this file",
            "src/store.rs::say stream sure 0",
            "src/store.rs::shout stream sure 1 in this file",
            "src/main.rs::start fs.read sure 1 by import",
            "src/main.rs::other fs.read sure 2 by import",
        ]
    );
}

#[test]
fn a_wrapper_in_ruby_is_sure_where_it_is_sent_to_nothing_or_to_its_own() {
    let lines = summed(&[
        (
            "lib/store.rb",
            "class Store\n  def load(path)\n    File.read(path)\n  end\n\n  def settings\n    load(\"settings.json\")\n  end\n\n  def own\n    self.load(\"own.txt\")\n  end\nend\n",
        ),
        (
            "lib/app.rb",
            "require_relative \"store\"\n\ndef start(store)\n  store.load(\"start.txt\")\nend\n\ndef read_it(path)\n  File.read(path)\nend\n\ndef wrapper\n  read_it(\"a\")\nend\n\ndef other(thing)\n  thing.read_it(\"a\")\nend\n",
        ),
    ]);
    assert_eq!(
        lines,
        [
            "lib/store.rb::Store.load fs.read sure 0",
            "lib/store.rb::Store.settings fs.read sure 1 in this file",
            "lib/store.rb::Store.own fs.read sure 1 in this file",
            "lib/app.rb::start fs.read unsure 1 by name",
            "lib/app.rb::read_it fs.read sure 0",
            "lib/app.rb::wrapper fs.read sure 1 in this file",
            "lib/app.rb::other fs.read unsure 1 in this file",
        ]
    );
}

#[test]
fn named_exports_and_import_aliases_work_in_js_ts_and_tsx() {
    for ext in ["js", "ts", "tsx"] {
        let source = format!("src/settings.{ext}");
        let caller = format!("src/view.{ext}");
        let lines = summed(&[
            (
                &source,
                "function load(key) { return process.env[key]; }\nexport { load as read };\n",
            ),
            (
                &caller,
                "import { read as setting } from './settings';\nexport function show() { return setting('MODE'); }\nexport function local(process) { return process.env.MODE; }\n",
            ),
        ]);
        assert_eq!(
            lines,
            [
                format!("{source}::load env sure 0"),
                format!("{caller}::show env sure 1 by import")
            ]
        );
    }
}

#[test]
fn a_receiver_with_an_imported_methods_name_is_only_possible() {
    let lines = summed(&[
        (
            "src/settings.ts",
            "export function read(key: string) { return process.env[key]; }\n",
        ),
        (
            "src/view.tsx",
            "import { read as setting } from './settings';\nexport function Title() { return <h1>{setting('TITLE')}</h1>; }\nexport function Other(source: any) { return source.read('TITLE'); }\n",
        ),
    ]);
    assert_eq!(
        lines,
        [
            "src/settings.ts::read env sure 0",
            "src/view.tsx::Title env sure 1 by import",
            "src/view.tsx::Other env unsure 1 by name"
        ]
    );
}

#[test]
fn a_reexport_does_not_authorize_an_unrelated_local_function() {
    let lines = summed(&[
        (
            "src/settings.ts",
            "function hidden(key) { return process.env[key]; }\nexport { hidden as read } from './other';\n",
        ),
        (
            "src/other.ts",
            "export function hidden(key) { return key; }\n",
        ),
        (
            "src/view.ts",
            "import { read } from './settings';\nexport function show() { return read('MODE'); }\n",
        ),
    ]);
    assert_eq!(lines, ["src/settings.ts::hidden env sure 0"]);
}

#[test]
fn conflicting_exports_never_prove_a_unique_binding() {
    let lines = summed(&[
        (
            "src/settings.js",
            "function first(key) { return process.env[key]; }\nfunction second(key) { return key; }\nexport { first as read, second as read };\n",
        ),
        (
            "src/view.js",
            "import { read } from './settings';\nfunction show() { return read('MODE'); }\n",
        ),
    ]);
    assert_eq!(
        lines,
        [
            "src/settings.js::first env sure 0",
            "src/view.js::show env unsure 1 by import"
        ]
    );
}
