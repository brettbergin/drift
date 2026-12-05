//! Holds a look for flows to its limits, over a made-up folder of a
//! dozen thousand files: the first look, which reads every file; a look
//! again with nothing changed, which reads none of them again; and a
//! look after one file changed. `make bench` runs this, built for
//! release; it exits with 1 when a limit is missed.
//!
//! The folder is written once, under `build/bench/flow`: Python and
//! JavaScript, each file a handful of functions that call each other
//! and their neighbours' by what they import, with a request read here
//! and there and a query run here and there. It needs the packs'
//! grammars built (`make grammars`).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use drift_kernel::Engine;
use serde_json::{Value, json};

const PYTHON_FILES: usize = 9000;
const JAVASCRIPT_FILES: usize = 3000;
/// How many files a folder of the fixture holds.
const IN_A_FOLDER: usize = 50;

/// The limits, in milliseconds: the first look, a look again with
/// nothing changed, and a look after one file changed.
const FIRST_LIMIT_MS: f64 = 4000.0;
const AGAIN_LIMIT_MS: f64 = 1200.0;
const CHANGED_LIMIT_MS: f64 = 1200.0;

/// Says which version of the fixture is on disk: changed whenever what
/// is written changes, so that an old one is written again.
const STAMP: &str = "flow fixture 2";

fn python(number: usize) -> String {
    let near = (number + 1) % PYTHON_FILES;
    let far = (number * 7 + 13) % PYTHON_FILES;
    let folder = |of: usize| of / IN_A_FOLDER;
    let mut text = format!(
        "\
import os
import subprocess

from flask import request

from pkg{}.mod_{near} import handle_{near} as onward
import pkg{}.mod_{far}


def handle_{number}(value):
    checked = clean_{number}(value)
    if not checked:
        return None
    return store_{number}(checked)


def clean_{number}(value):
    text = str(value).strip()
    return text.replace(';', '')


def store_{number}(value):
    rows = []
    for part in value.split(','):
        rows.append(part)
    return pkg{}.mod_{far}.keep_{far}(rows)


def keep_{number}(rows):
    kept = [row for row in rows if row]
    return run(kept)


def run(rows):
    return len(rows)
",
        folder(near),
        folder(far),
        folder(far),
    );
    if number.is_multiple_of(120) {
        text.push_str(&format!(
            "\n\ndef route_{number}():\n    q = request.args.get('q')\n    onward(q)\n    return handle_{number}(q)\n"
        ));
    }
    // Where the routes' calls come to: the first by a name that only
    // one function has, the second by what `onward` was imported as.
    if number % 40 == 13 || number % 40 == 20 {
        text = text.replace(
            "    return run(kept)\n",
            "    cursor.execute('insert ' + kept[0])\n    subprocess.run(kept)\n    return run(kept)\n",
        );
    }
    text
}

fn javascript(number: usize) -> String {
    let near = (number + 1) % JAVASCRIPT_FILES;
    let far = (number * 11 + 5) % JAVASCRIPT_FILES;
    let folder = |of: usize| of / IN_A_FOLDER;
    let from = folder(number);
    let to = |of: usize| {
        if folder(of) == from {
            format!("./part_{of}")
        } else {
            format!("../web{}/part_{of}", folder(of))
        }
    };
    let mut text = format!(
        "\
const path = require('path');
const {{ handle_{near}: onward }} = require('{}');
const other = require('{}');

function handle_{number}(value) {{
  const checked = clean_{number}(value);
  if (!checked) {{
    return null;
  }}
  return store_{number}(checked);
}}

const clean_{number} = (value) => String(value).trim();

function store_{number}(value) {{
  const rows = value.split(',').map((part) => part.trim());
  return other.keep_{far}(rows);
}}

function keep_{number}(rows) {{
  return rows.filter((row) => row.length > 0);
}}

module.exports = {{ handle_{number}, keep_{number} }};
",
        to(near),
        to(far),
    );
    if number.is_multiple_of(120) {
        text.push_str(&format!(
            "\nfunction route_{number}(req, res) {{\n  onward(req.query.q);\n  res.send(handle_{number}(req.query.q));\n}}\n"
        ));
    }
    if number % 40 == 5 || number % 40 == 16 {
        text = text.replace(
            "  return rows.filter((row) => row.length > 0);\n",
            "  db.query('insert ' + rows[0]);\n  return rows.filter((row) => row.length > 0);\n",
        );
    }
    text
}

/// Writes the fixture under `root`, unless it is there already.
fn write(root: &Path) {
    let stamp = root.join("STAMP");
    if fs::read_to_string(&stamp).is_ok_and(|had| had == STAMP) {
        return;
    }
    let _ = fs::remove_dir_all(root);
    for number in 0..PYTHON_FILES {
        let folder = root.join(format!("pkg{}", number / IN_A_FOLDER));
        fs::create_dir_all(&folder).expect("a folder for the fixture");
        fs::write(folder.join(format!("mod_{number}.py")), python(number)).expect("a file");
    }
    for number in 0..JAVASCRIPT_FILES {
        let folder = root.join(format!("web{}", number / IN_A_FOLDER));
        fs::create_dir_all(&folder).expect("a folder for the fixture");
        fs::write(folder.join(format!("part_{number}.js")), javascript(number)).expect("a file");
    }
    fs::write(stamp, STAMP).expect("the fixture's stamp");
}

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine.run(name, args).unwrap_or_else(|error| {
        eprintln!("{name} failed: {error:?}");
        std::process::exit(1);
    })
}

/// Looks through the folder, and says how long it took in
/// milliseconds and what was found.
fn look(engine: &mut Engine, workspace: u64) -> (f64, Value) {
    let started = Instant::now();
    let flow = run(engine, "flow.start", json!({"workspace": workspace}))["flow"].clone();
    run(engine, "flow.wait", json!({"flow": flow}));
    let took = started.elapsed().as_secs_f64() * 1000.0;
    (took, run(engine, "flow.poll", json!({"flow": flow})))
}

fn main() {
    let top = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let root = top.join("build/bench/flow");
    write(&root);
    let changed = root.join("pkg0/mod_0.py");
    // As it was written, whatever a run that was stopped left.
    fs::write(&changed, python(0)).expect("a file");

    let mut engine = Engine::new();
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": top.join("packs"), "grammars": top.join("build/grammars")}),
    );
    let workspace = run(&mut engine, "workspace.open", json!({"path": root}))["id"].clone();
    run(
        &mut engine,
        "workspace.wait",
        json!({"workspace": workspace}),
    );
    let workspace = workspace.as_u64().expect("a number for the folder");

    let (first, found) = look(&mut engine, workspace);
    let files = found["files"].as_u64().unwrap_or(0);
    let paths = found["paths"].as_array().map_or(0, Vec::len);
    if files as usize != PYTHON_FILES + JAVASCRIPT_FILES || paths == 0 {
        eprintln!(
            "the look read {files} files and found {paths} paths: are the grammars built (make grammars)? {}",
            found["problems"]
        );
        std::process::exit(1);
    }
    // The best of three, as the search's budget takes its own: what
    // else this Mac is doing is not what is being measured.
    let mut again = f64::MAX;
    for _ in 0..3 {
        again = again.min(look(&mut engine, workspace).0);
    }
    let mut one_changed = f64::MAX;
    for round in 0..3 {
        let mut text = python(0);
        text.push_str(&format!(
            "\n\ndef added_{round}(value):\n    return value\n"
        ));
        fs::write(&changed, text).expect("a file");
        one_changed = one_changed.min(look(&mut engine, workspace).0);
    }
    fs::write(&changed, python(0)).expect("a file");

    println!(
        "  flow: {files} files, {paths} paths, first look {first:.0} ms, again {again:.0} ms, one file changed {one_changed:.0} ms   limits {FIRST_LIMIT_MS:.0}, {AGAIN_LIMIT_MS:.0}, {CHANGED_LIMIT_MS:.0} ms"
    );
    if first > FIRST_LIMIT_MS || again > AGAIN_LIMIT_MS || one_changed > CHANGED_LIMIT_MS {
        eprintln!("a look for flows missed its limit");
        std::process::exit(1);
    }
}
