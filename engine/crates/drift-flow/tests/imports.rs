//! A call is to what the calling file imports, where that can be
//! told: `db.run(q)` is to the `run` of the module this file calls
//! `db`, whatever else is called `run`. Where it cannot be told, the
//! call is matched by name as before, and the hop says which it was.
//!
//! The fixture apps under `tests/apps/imports` are written so that
//! names alone say the wrong thing: several functions share a name,
//! and only the imports say which a route calls. Every path there is
//! listed here, worked out by reading them.

mod common;

use common::{app_told, real, really_told};
use drift_flow::{Bounds, Imported, paths};

#[test]
fn every_way_through_the_python_app_is_the_one_its_imports_name() {
    assert_eq!(
        app_told("imports/python"),
        [
            // `from web import page`, which `web/__init__.py` has from
            // `.render`.
            vec![
                "source cli.py:8 Command line in main",
                "calls page at cli.py:8 (imported)",
                "sink web/render.py:6 Template rendering in page",
            ],
            // `import store.notes`
            vec![
                "source web/routes.py:19 Flask request data in add_note",
                "calls save at web/routes.py:20 (imported)",
                "sink store/notes.py:8 SQL execution in save",
            ],
            // `import store.users as users`
            vec![
                "source web/routes.py:24 Flask request data in add_user",
                "calls save at web/routes.py:25 (imported)",
                "sink store/users.py:6 SQL execution in save",
            ],
            // `from store import archive`, a module
            vec![
                "source web/routes.py:29 Flask request data in keep",
                "calls save at web/routes.py:30 (imported)",
                "sink store/archive.py:5 File path in save",
            ],
            // `import audit`, from the top of the folder
            vec![
                "source web/routes.py:34 Flask request data in log",
                "calls save at web/routes.py:34 (imported)",
                "sink audit.py:6 Command execution in save",
            ],
            // `from .render import page as show`
            vec![
                "source web/routes.py:38 Flask request data in search",
                "calls page at web/routes.py:39 (imported)",
                "sink web/render.py:6 Template rendering in page",
            ],
            // `from store.notes import find as find_note`
            vec![
                "source web/routes.py:38 Flask request data in search",
                "calls find at web/routes.py:39 (imported)",
                "sink store/notes.py:12 SQL execution in find",
            ],
            // `from . import render`
            vec![
                "source web/routes.py:43 Flask request data in preview",
                "calls page at web/routes.py:43 (imported)",
                "sink web/render.py:6 Template rendering in page",
            ],
        ]
    );
}

#[test]
fn every_way_through_the_node_app_is_the_one_its_imports_name() {
    assert_eq!(
        app_told("imports/node"),
        [
            // `const notes = require('./lib/notes')`
            vec![
                "source server.js:16 Express request data in a function",
                "calls save at server.js:16 (imported)",
                "sink lib/notes.js:7 SQL execution in save",
            ],
            // `const { save: saveUser } = require('./lib/users')`,
            // where `save` is what `add` is exported as.
            vec![
                "source server.js:21 Express request data in a function",
                "calls add at server.js:21 (imported)",
                "sink lib/users.js:8 SQL execution in add",
            ],
            // `const { find } = require('./lib/notes')`
            vec![
                "source server.js:26 Express request data in a function",
                "calls find at server.js:26 (imported)",
                "sink lib/notes.js:11 SQL execution in find",
            ],
            // `const audit = require('./lib/audit')`, which is one
            // function: `module.exports = function ...`.
            vec![
                "source server.js:30 Express request data in a function",
                "calls exports at server.js:30 (imported)",
                "sink lib/audit.js:5 Command execution in exports",
            ],
            // `import archive from './lib/archive.js'`: its default.
            vec![
                "source worker.ts:7 Command line in main",
                "calls archive at worker.ts:8 (imported)",
                "sink lib/archive.js:5 File path in archive",
            ],
            // `import { save as drop } from './lib/archive.js'`
            vec![
                "source worker.ts:7 Command line in main",
                "calls save at worker.ts:9 (imported)",
                "sink lib/archive.js:9 File path in save",
            ],
            // `import * as notes from './lib/notes'`
            vec![
                "source worker.ts:7 Command line in main",
                "calls save at worker.ts:10 (imported)",
                "sink lib/notes.js:7 SQL execution in save",
            ],
            // `import { show } from './lib/render'`, a `.ts`, where
            // `show` is what `page` is exported as.
            vec![
                "source worker.ts:7 Command line in main",
                "calls page at worker.ts:11 (imported)",
                "sink lib/render.ts:5 Template rendering in page",
            ],
        ]
    );
}

const SINK: &str = "def run(q):\n    cursor.execute(q)\n";

#[test]
fn a_module_that_is_not_where_its_name_says_is_still_matched_by_name() {
    // `import db` from the top of the folder does not name
    // `store/db.py`. The call is followed all the same, by name, and
    // says so.
    let app = "import db\n\n\ndef search():\n    q = request.args\n    db.run(q)\n";
    assert_eq!(
        really_told(&[("app.py", app), ("store/db.py", SINK)]),
        [[
            "source app.py:5 Flask request data in search",
            "calls run at app.py:6 (the only one)",
            "sink store/db.py:2 SQL execution in run",
        ]]
    );
    // And a call on what is not imported at all is matched by name.
    let app = "def search(self):\n    q = request.args\n    self.db.run(q)\n";
    assert_eq!(
        really_told(&[("app.py", app), ("db.py", SINK)])[0][1],
        "calls run at app.py:3 (the only one)"
    );
}

#[test]
fn what_is_imported_is_meant_even_with_one_of_the_name_in_the_calling_file() {
    let app = "\
import db


def run(q):
    return q


def search():
    q = request.args
    db.run(q)
    run(q)
";
    assert_eq!(
        really_told(&[("app.py", app), ("db.py", SINK)]),
        [[
            "source app.py:9 Flask request data in search",
            "calls run at app.py:10 (imported)",
            "sink db.py:2 SQL execution in run",
        ]],
        "`db.run` is db's, and `run` is this file's, which has no sink"
    );
}

#[test]
fn a_relative_import_is_from_the_package_the_file_is_in() {
    let app = "\
from ..store.db import run
from .. import store


def search():
    q = request.args
    run(q)
    store.db.run(q)
";
    let other = "def run(q):\n    eval(q)\n";
    assert_eq!(
        really_told(&[
            ("app/web/routes.py", app),
            ("app/store/__init__.py", ""),
            ("app/store/db.py", SINK),
            ("store/db.py", other),
            ("web/store/db.py", other),
        ]),
        [
            [
                "source app/web/routes.py:6 Flask request data in search",
                "calls run at app/web/routes.py:7 (imported)",
                "sink app/store/db.py:2 SQL execution in run",
            ],
            [
                "source app/web/routes.py:6 Flask request data in search",
                "calls run at app/web/routes.py:8 (imported)",
                "sink app/store/db.py:2 SQL execution in run",
            ],
        ]
    );
}

#[test]
fn several_of_the_name_in_the_module_imported_are_each_a_candidate() {
    let db = "\
class Fast:
    def run(self, q):
        cursor.execute(q)


class Slow:
    def run(self, q):
        cursor.execute(q)
";
    let app = "import db\n\n\ndef search():\n    q = request.args\n    db.run(q)\n";
    let found = paths(
        &real(&[("app.py", app), ("db.py", db), ("other.py", SINK)]),
        &Bounds::default(),
    );
    let told: Vec<Vec<String>> = found.paths.iter().map(common::lines).collect();
    assert_eq!(
        told,
        [
            [
                "source app.py:5 Flask request data in search",
                "calls run at app.py:6 (one of 2 imported)",
                "sink db.py:3 SQL execution in run",
            ],
            [
                "source app.py:5 Flask request data in search",
                "calls run at app.py:6 (one of 2 imported)",
                "sink db.py:8 SQL execution in run",
            ],
        ]
    );
    // What an import names is trusted more than a name alone, and
    // less the more it could be.
    let trust = found.paths[0].confidence;
    assert!((trust - 0.45).abs() < 0.001, "{trust}");
}

#[test]
fn an_import_is_trusted_more_than_a_name() {
    let app = "import db\n\n\ndef search():\n    q = request.args\n    db.run(q)\n";
    let found = paths(
        &real(&[("app.py", app), ("db.py", SINK)]),
        &Bounds::default(),
    );
    let hop = &found.paths[0].hops[0];
    assert_eq!(
        serde_json::to_value(hop.resolved).expect("JSON"),
        serde_json::json!({"how": "import", "candidates": 1})
    );
    assert!((hop.confidence - 0.9).abs() < 0.001, "{}", hop.confidence);
}

const QUERY: &str = "export function run(q) {\n  pool.query(q);\n}\n";

/// The paths from a handler in `routes/notes.js` that reads a request
/// and then does `call`, having imported by `import`.
fn javascript(import: &str, call: &str, others: &[(&str, &str)]) -> Vec<Vec<String>> {
    let app =
        format!("{import}\n\nfunction handle(req) {{\n  const q = req.query;\n  {call};\n}}\n");
    let mut sources = vec![("routes/notes.js", app.as_str())];
    sources.extend_from_slice(others);
    really_told(&sources)
}

#[test]
fn javascript_imports_say_which_function_is_called() {
    // Two modules have a `run`: by name it would be "one of 2".
    let other = ("routes/db.js", "export function run(q) {\n  eval(q);\n}\n");
    let sql = [
        "source routes/notes.js:4 Express request data in handle",
        "calls run at routes/notes.js:5 (imported)",
        "sink lib/db.js:2 SQL execution in run",
    ];
    for (import, call) in [
        ("import { run } from '../lib/db';", "run(q)"),
        ("import { run as go } from '../lib/db.js';", "go(q)"),
        ("import * as db from '../lib/db';", "db.run(q)"),
        ("const db = require('../lib/db');", "db.run(q)"),
        ("const { run } = require('../lib/db');", "run(q)"),
        ("const { run: go } = require('../lib/db.js');", "go(q)"),
        ("var db = require('../lib/db'), x = 1;", "db.run(q)"),
    ] {
        assert_eq!(
            javascript(import, call, &[("lib/db.js", QUERY), other]),
            [sql],
            "{import}"
        );
    }
}

#[test]
fn a_default_import_is_what_the_module_exports_as_its_default() {
    let sql = [
        "source routes/notes.js:4 Express request data in handle",
        "calls run at routes/notes.js:5 (imported)",
        "sink lib/db.js:2 SQL execution in run",
    ];
    let other = ("lib/other.js", QUERY);
    for module in [
        "export default function run(q) {\n  pool.query(q);\n}\n",
        "function run(q) {\n  pool.query(q);\n}\nexport default run;\n",
        "function run(q) {\n  pool.query(q);\n}\nmodule.exports = run;\n",
        "const run = (q) => {\n  pool.query(q);\n};\nexport { run as default };\n",
    ] {
        assert_eq!(
            javascript(
                "import go from '../lib/db';",
                "go(q)",
                &[("lib/db.js", module), other]
            ),
            [sql],
            "{module}"
        );
    }
    // A module that says no default: the call is matched by name, and
    // `go` is nobody's name.
    assert_eq!(
        javascript(
            "import go from '../lib/db';",
            "go(q)",
            &[("lib/db.js", QUERY)]
        ),
        Vec::<Vec<String>>::new()
    );
}

#[test]
fn a_folder_is_its_index_and_typescript_is_found_by_a_javascript_name() {
    let sql = |file: &str| {
        vec![
            "source routes/notes.js:4 Express request data in handle".to_string(),
            "calls run at routes/notes.js:5 (imported)".to_string(),
            format!("sink {file}:2 SQL execution in run"),
        ]
    };
    let other = ("routes/db.js", QUERY);
    assert_eq!(
        javascript(
            "import { run } from '../lib';",
            "run(q)",
            &[("lib/index.js", QUERY), other]
        ),
        [sql("lib/index.js")]
    );
    // TypeScript is written `./db.js` for what is `db.ts` until it is
    // built.
    assert_eq!(
        javascript(
            "import { run } from '../lib/db.js';",
            "run(q)",
            &[("lib/db.ts", QUERY), other]
        ),
        [sql("lib/db.ts")]
    );
    // A package is not in the folder: by name, as before.
    assert_eq!(
        javascript(
            "import { run } from 'db';",
            "run(q)",
            &[("lib/db.js", QUERY)]
        ),
        [[
            "source routes/notes.js:4 Express request data in handle",
            "calls run at routes/notes.js:5 (the only one)",
            "sink lib/db.js:2 SQL execution in run",
        ]]
    );
}

/// What `source`, at `path`, imports: what the file calls each, its
/// module, and what of the module it is (`*` all of it, `default`,
/// or a name).
fn imports(path: &str, source: &str) -> Vec<(String, String, String)> {
    real(&[(path, source)])[0]
        .facts
        .imports
        .iter()
        .map(|import| {
            let what = match &import.what {
                Imported::Module => "*".to_string(),
                Imported::Default => "default".to_string(),
                Imported::Name(name) => name.clone(),
            };
            (import.local.clone(), import.module.clone(), what)
        })
        .collect()
}

fn each(imports: &[(&str, &str, &str)]) -> Vec<(String, String, String)> {
    imports
        .iter()
        .map(|(local, module, what)| (local.to_string(), module.to_string(), what.to_string()))
        .collect()
}

#[test]
fn what_a_python_file_imports_is_read() {
    let source = "\
import os
import store.db
import store.users as users, audit
from store import archive, drafts as d
from .render import (page, form as f)
from .. import shared
from . import *
";
    assert_eq!(
        imports("web/routes.py", source),
        each(&[
            ("os", "os", "*"),
            ("store.db", "store.db", "*"),
            ("users", "store.users", "*"),
            ("audit", "audit", "*"),
            ("archive", "store", "archive"),
            ("d", "store", "drafts"),
            ("page", ".render", "page"),
            ("f", ".render", "form"),
            ("shared", "..", "shared"),
        ])
    );
}

#[test]
fn what_a_javascript_or_typescript_file_imports_is_read() {
    let source = "\
import React from 'react';
import archive, { save as drop, find } from './lib/archive.js';
import * as notes from \"./lib/notes\";
import { default as audit } from './lib/audit';
import './polyfill';
const db = require('./db');
const { run, find: look } = require('./db');
const text = read('./db');
";
    let read = each(&[
        ("React", "react", "default"),
        ("archive", "./lib/archive.js", "default"),
        ("drop", "./lib/archive.js", "save"),
        ("find", "./lib/archive.js", "find"),
        ("notes", "./lib/notes", "*"),
        ("audit", "./lib/audit", "default"),
        ("db", "./db", "*"),
        ("run", "./db", "run"),
        ("look", "./db", "find"),
    ]);
    assert_eq!(imports("app.js", source), read);
    assert_eq!(imports("app.ts", source), read);
    assert_eq!(imports("app.tsx", source), read);
    // And what TypeScript imports only to name a type.
    assert_eq!(
        imports("app.ts", "import type { Row } from './db';\n"),
        each(&[("Row", "./db", "Row")])
    );
}

#[test]
fn a_catalog_with_no_word_on_imports_matches_by_name_alone() {
    // The test catalog says what a function and a call are and no
    // more: every hop is by name, as it was.
    let app = "import db\n\n\ndef search():\n    q = request.args\n    db.run(q)\n";
    assert_eq!(
        common::told(&[("app.py", app), ("db.py", SINK), ("other.py", SINK)])[0][1],
        "calls run at app.py:6 (one of 2)"
    );
}

#[test]
fn what_is_wrong_with_a_catalogs_imports_is_said_and_the_rest_still_reads() {
    let catalog = format!(
        "{}\nimports = \"(import_statement) @namespace\"\nexports = \"(nothing_of_the_kind) @default\"\nmodules = \"python\"\n",
        "functions = \"(function_definition name: (identifier) @name) @function\""
    );
    let (reader, problems) = common::reader_with_problems("python", &catalog);
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems[0].starts_with("imports: nothing is captured as @module"),
        "{problems:?}"
    );
    assert!(problems[1].starts_with("exports: "), "{problems:?}");
    let facts = common::read_with(&reader, "python", "import db\n\n\ndef run():\n    pass\n");
    assert_eq!(facts.functions.len(), 1);
    assert!(facts.imports.is_empty());
    // And a way of finding modules that is not one is refused.
    let wrong = drift_flow::Catalog::parse("modules = \"ruby\"\n").expect_err("no such way");
    assert!(wrong.contains("\"python\" or \"node\""), "{wrong}");
}
