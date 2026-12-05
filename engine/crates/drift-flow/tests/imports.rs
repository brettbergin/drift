//! A call to a name a file imports goes to the function of that name
//! in the file the import names, and only there; a call to a name
//! imported from outside the folder goes nowhere in it.

mod common;

use common::{JAVASCRIPT, PYTHON, read_with, reader, reader_with_problems, told};
use drift_flow::{Catalog, Import};

/// Two files with a function `run` that reaches a sink.
const RUN: &str = "\
def run(q):
    cursor.execute(q)
";

#[test]
fn a_catalog_may_say_what_an_import_is() {
    let catalog = Catalog::parse(PYTHON).expect("it reads");
    assert!(catalog.imports.is_some());
    let without = Catalog::parse("functions = \"(function_definition) @function\"\n")
        .expect("a catalog without imports still reads");
    assert_eq!(without.imports, None);
    let (_, problems) = reader_with_problems("python", "imports = \"(import_statement) @name\"\n");
    assert!(
        problems.len() == 1 && problems[0].contains("imports") && problems[0].contains("@module"),
        "{problems:?}"
    );
}

#[test]
fn what_a_python_file_imports_is_read() {
    let source = "\
import os
import pkg.db as store
from .db import run, query as ask
from . import views
";
    let facts = read_with(&reader("python", PYTHON), "python", source);
    let import = |local: &str, module: &str, name: Option<&str>| Import {
        local: local.to_string(),
        module: module.to_string(),
        name: name.map(str::to_string),
    };
    assert_eq!(
        facts.imports,
        [
            import("os", "os", None),
            import("store", "pkg.db", None),
            import("run", ".db", Some("run")),
            import("ask", ".db", Some("query")),
            import("views", ".", Some("views")),
        ]
    );
}

#[test]
fn what_a_javascript_file_imports_is_read() {
    let source = "\
import def from './a';
import { run, query as ask } from './b';
import * as all from './c';
const lib = require('lib');
const { one, two: three } = require('./d');
";
    let facts = read_with(&reader("javascript", JAVASCRIPT), "javascript", source);
    let import = |local: &str, module: &str, name: Option<&str>| Import {
        local: local.to_string(),
        module: module.to_string(),
        name: name.map(str::to_string),
    };
    assert_eq!(
        facts.imports,
        [
            import("def", "./a", None),
            import("run", "./b", Some("run")),
            import("ask", "./b", Some("query")),
            import("all", "./c", None),
            import("lib", "lib", None),
            import("one", "./d", Some("one")),
            import("three", "./d", Some("two")),
        ]
    );
}

#[test]
fn without_imports_a_name_two_files_have_is_one_of_two() {
    let app = "\
def search():
    q = request.args.get('q')
    run(q)
";
    let found = told(&[("app.py", app), ("a.py", RUN), ("b.py", RUN)]);
    assert_eq!(found.len(), 2);
    assert!(found[0][1].ends_with("(one of 2)"), "{found:?}");
}

#[test]
fn a_name_imported_from_a_file_is_that_files_function_only() {
    let app = "\
from b import run

def search():
    q = request.args.get('q')
    run(q)
";
    assert_eq!(
        told(&[("app.py", app), ("a.py", RUN), ("b.py", RUN)]),
        [[
            "source app.py:4 Request in search",
            "calls run at app.py:5 (imported)",
            "sink b.py:2 SQL in run",
        ]]
    );
}

#[test]
fn an_import_may_give_what_it_imports_another_name() {
    let aliased = "\
from b import run as go

def search():
    go(request.args.get('q'))
";
    let module = "\
import b as m

def search():
    m.run(request.args.get('q'))
";
    let dotted = "\
import lib.b

def search():
    lib.b.run(request.args.get('q'))
";
    for (app, file) in [(aliased, "b.py"), (module, "b.py"), (dotted, "lib/b.py")] {
        assert_eq!(
            told(&[("app.py", app), ("a.py", RUN), (file, RUN)]),
            [[
                "source app.py:4 Request in search",
                "calls run at app.py:4 (imported)",
                &format!("sink {file}:2 SQL in run"),
            ]]
        );
    }
}

#[test]
fn a_relative_python_import_is_from_the_importing_files_package() {
    let from_module = "\
from .b import run

def search():
    run(request.args.get('q'))
";
    let from_package = "\
from . import b

def search():
    b.run(request.args.get('q'))
";
    let from_above = "\
from ..b import run

def search():
    run(request.args.get('q'))
";
    for (app, file) in [
        (from_module, "pkg/b.py"),
        (from_package, "pkg/b.py"),
        (from_above, "b.py"),
    ] {
        let found = told(&[
            ("pkg/views.py", app),
            ("pkg/b.py", RUN),
            ("b.py", RUN),
            ("other/b.py", RUN),
        ]);
        assert_eq!(found.len(), 1, "{app}: {found:?}");
        assert!(found[0][1].ends_with("(imported)"), "{found:?}");
        assert_eq!(found[0][2], format!("sink {file}:2 SQL in run"));
    }
}

#[test]
fn a_package_is_its_init_file() {
    let app = "\
from store import run

def search():
    run(request.args.get('q'))
";
    let found = told(&[("app.py", app), ("store/__init__.py", RUN), ("a.py", RUN)]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0][2], "sink store/__init__.py:2 SQL in run");
}

const RUN_JS: &str = "\
function run(q) {
  db.query(q);
}
module.exports = { run };
";

#[test]
fn a_javascript_require_or_import_is_of_the_file_it_names() {
    let destructured = "\
const { run } = require('./b');
function search(req) {
  run(req.query.q);
}
";
    let whole = "\
const m = require('./b.js');
function search(req) {
  m.run(req.query.q);
}
";
    let named = "\
import { run as go } from './lib/b';
function search(req) {
  go(req.query.q);
}
";
    let index = "\
import * as m from './lib';
function search(req) {
  m.run(req.query.q);
}
";
    for (app, file) in [
        (destructured, "b.js"),
        (whole, "b.js"),
        (named, "lib/b.js"),
        (index, "lib/index.js"),
    ] {
        let found = told(&[
            ("app.js", app),
            ("a.js", RUN_JS),
            ("b.js", RUN_JS),
            ("lib/b.js", RUN_JS),
            ("lib/index.js", RUN_JS),
        ]);
        assert_eq!(found.len(), 1, "{app}: {found:?}");
        assert!(found[0][1].ends_with("(imported)"), "{found:?}");
        assert_eq!(found[0][2], format!("sink {file}:2 SQL in run"));
    }
}

#[test]
fn a_name_imported_from_outside_the_folder_is_not_followed_by_name() {
    let python = "\
from shell import run

def search():
    run(request.args.get('q'))
";
    assert!(told(&[("app.py", python), ("a.py", RUN)]).is_empty());
    let module = "\
import shell

def search():
    shell.run(request.args.get('q'))
";
    assert!(told(&[("app.py", module), ("a.py", RUN)]).is_empty());
    let javascript = "\
const { run } = require('shell');
function search(req) {
  run(req.query.q);
}
";
    assert!(told(&[("app.js", javascript), ("a.js", RUN_JS)]).is_empty());
}

#[test]
fn a_name_imported_from_a_file_without_it_is_looked_for_by_name() {
    // What a file hands on from another, it does not itself define.
    let app = "\
from pkg import run

def search():
    run(request.args.get('q'))
";
    let found = told(&[
        ("app.py", app),
        ("pkg/__init__.py", "from .core import run\n"),
        ("pkg/core.py", RUN),
    ]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0][2], "sink pkg/core.py:2 SQL in run");
}
