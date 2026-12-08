//! The made-up folders and files the Mac's other benchmarks run on, as
//! its `make bench` writes them (the engine's `find-budget`,
//! `search-budget`, `symbols-budget` and `flow-budget` examples), for
//! `drift --benchmark-folders` and `drift --benchmark-preview`
//! (`drift_shell::bench`). The same text every run: a small generator
//! with a fixed start. The search's, the index's and the flow's are the
//! Mac's byte for byte, under the same names, so either platform's
//! benchmark can use what the other wrote. The finder's are the Mac's
//! paths with their folders cut to two or three levels: the Mac ranks
//! them in memory, and here they are files on disk, where half a million
//! paths five folders deep would be as many folders.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

/// The same numbers every time: the Mac examples' `Made` (xorshift64*).
pub struct Made(u64);

impl Default for Made {
    fn default() -> Self {
        Self(0x9E37_79B9_7F4A_7C15)
    }
}

impl Made {
    /// The next number.
    pub fn number(&mut self) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize
    }

    /// One of `from`.
    pub fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.number() % from.len()]
    }
}

// MARK: The file finder

/// How many paths the finder looks through.
pub const FINDER_PATHS: usize = 500_000;

/// What is typed into the finder, a letter at a time (`find-budget`).
pub const FINDER_QUERIES: [&str; 5] = [
    "editorwindow",
    "src/kern/buf",
    "sessrs",
    "wkspc index",
    "zzqx",
];

const FINDER_FOLDERS: [&str; 28] = [
    "src",
    "lib",
    "app",
    "core",
    "engine",
    "tests",
    "docs",
    "internal",
    "pkg",
    "cmd",
    "api",
    "models",
    "views",
    "controllers",
    "services",
    "utils",
    "vendor",
    "components",
    "editor",
    "kernel",
    "buffer",
    "syntax",
    "workspace",
    "search",
    "git",
    "flow",
    "window",
    "session",
];

const FINDER_WORDS: [&str; 38] = [
    "editor",
    "window",
    "controller",
    "view",
    "model",
    "buffer",
    "rope",
    "cursor",
    "syntax",
    "theme",
    "palette",
    "session",
    "update",
    "config",
    "parser",
    "index",
    "search",
    "match",
    "layout",
    "pane",
    "split",
    "tree",
    "node",
    "token",
    "query",
    "result",
    "server",
    "client",
    "request",
    "response",
    "handler",
    "router",
    "store",
    "cache",
    "queue",
    "worker",
    "task",
    "index",
];

const FINDER_ENDINGS: [&str; 11] = [
    "rs", "swift", "py", "ts", "tsx", "go", "c", "h", "md", "json", "toml",
];

/// The `count` paths the finder looks through: two or three folders,
/// then names of two or three words, as a large checkout's.
#[must_use]
pub fn finder_paths(count: usize) -> Vec<String> {
    let mut made = Made::default();
    let mut all = Vec::with_capacity(count);
    for number in 0..count {
        let mut path = String::new();
        for _ in 0..2 + made.number() % 2 {
            path.push_str(made.pick(&FINDER_FOLDERS));
            path.push('/');
        }
        path.push_str(made.pick(&FINDER_WORDS));
        path.push('_');
        path.push_str(made.pick(&FINDER_WORDS));
        if number % 3 == 0 {
            path.push('_');
            path.push_str(made.pick(&FINDER_WORDS));
        }
        let _ = write!(path, "_{}.{}", number % 1000, made.pick(&FINDER_ENDINGS));
        all.push(path);
    }
    all
}

/// Writes the finder's paths under `root` as empty files, unless they
/// are there already.
///
/// # Errors
/// What the disk said.
pub fn write_finder(root: &Path) -> io::Result<()> {
    let marker = root.join(".made");
    if marker.exists() {
        return Ok(());
    }
    for path in finder_paths(FINDER_PATHS) {
        let path = root.join(path);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::File::create(path)?;
    }
    fs::write(marker, "")
}

// MARK: The search of a folder

/// How many files the search goes through, and how big each is.
pub const SEARCH_FILES: usize = 16_000;
const SEARCH_FILE_BYTES: usize = 64 * 1024;
/// What the timed searches look for: in one file of a hundred.
pub const SEARCH_NEEDLE: &str = "drift_search_needle";

/// One file of the search's checkout, the `number`th, as `search-budget`
/// writes it.
fn search_file(number: usize, made: &mut Made) -> String {
    let words = [
        "buffer", "cursor", "window", "session", "request", "response", "handler", "parser",
        "token", "index", "result", "value", "config", "update", "render", "layout", "search",
        "match",
    ];
    let mut text = String::with_capacity(SEARCH_FILE_BYTES + 256);
    while text.len() < SEARCH_FILE_BYTES {
        let (a, b, c) = (made.pick(&words), made.pick(&words), made.pick(&words));
        let one = made.number() % 1000;
        let two = made.number() % 1000;
        let _ = write!(
            text,
            "fn {a}_{b}({c}: usize) -> usize {{\n    let {b} = {c} * {one};\n    return {b} + {two};\n}}\n\n",
        );
    }
    if number % 100 == 7 {
        text.push_str("// drift_search_needle is here\n");
    }
    text
}

/// Writes the search's checkout of about a gigabyte under `root`, unless
/// it is there already (`search-budget`'s `make`).
///
/// # Errors
/// What the disk said.
pub fn write_search(root: &Path) -> io::Result<()> {
    write_search_files(root, SEARCH_FILES)
}

fn write_search_files(root: &Path, files: usize) -> io::Result<()> {
    let marker = root.join(".made");
    if marker.exists() {
        return Ok(());
    }
    let mut made = Made::default();
    for number in 0..files {
        let folder = root.join(format!("pkg{:03}/mod{:02}", number % 200, number % 37));
        fs::create_dir_all(&folder)?;
        fs::write(
            folder.join(format!("file{number:05}.rs")),
            search_file(number, &mut made),
        )?;
    }
    fs::write(marker, "")
}

// MARK: The index of names

/// How many files the index reads.
pub const INDEX_FILES: usize = 20_000;
/// How many things each file defines, about.
pub const INDEX_IN_EACH: usize = 40;
/// One file in this many defines the name the timed lookup finds.
pub const INDEX_NEEDLE_EVERY: usize = 1002;
/// What is typed into Go to Symbol in Folder, a letter at a time.
pub const INDEX_QUERIES: [&str; 4] = ["bufcur", "WindowSession", "handler_parser_7", "zzqx"];
/// The name whose definitions are looked for.
pub const INDEX_NEEDLE: &str = "drift_symbol_needle";

const INDEX_WORDS: [&str; 24] = [
    "buffer", "cursor", "window", "session", "request", "response", "handler", "parser", "token",
    "index", "result", "value", "config", "update", "render", "layout", "search", "match",
    "editor", "palette", "server", "client", "worker", "queue",
];

fn capital(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + letters.as_str()
    })
}

/// One file's text in the language its ending names (`symbols-budget`'s
/// `source`).
fn index_source(ending: &str, made: &mut Made) -> String {
    let mut text = String::new();
    if ending == "go" {
        text.push_str("package made\n\n");
    }
    for number in 0..INDEX_IN_EACH {
        let (a, b) = (made.pick(&INDEX_WORDS), made.pick(&INDEX_WORDS));
        let tail = made.number() % 1000;
        let kind = capital(a) + &capital(b) + &tail.to_string();
        let name = format!("{a}_{b}_{tail}");
        let is_type = number % 5 == 0;
        let part = match (ending, is_type) {
            ("py", true) => format!(
                "class {kind}:\n    def {name}(self, value):\n        return value + {tail}\n\n"
            ),
            ("py", false) => format!(
                "def {name}(left, right):\n    total = left * {tail}\n    return total + right\n\n"
            ),
            ("rs", true) => format!(
                "pub struct {kind} {{\n    value: usize,\n}}\n\nimpl {kind} {{\n    pub fn {name}(&self) -> usize {{\n        self.value + {tail}\n    }}\n}}\n\n"
            ),
            ("rs", false) => format!(
                "pub fn {name}(left: usize, right: usize) -> usize {{\n    let total = left * {tail};\n    total + right\n}}\n\n"
            ),
            ("ts", true) => format!(
                "export class {kind} {{\n    {name}(value: number): number {{\n        return value + {tail};\n    }}\n}}\n\n"
            ),
            ("ts", false) => format!(
                "export function {name}(left: number, right: number): number {{\n    const total = left * {tail};\n    return total + right;\n}}\n\n"
            ),
            ("go", true) => format!(
                "type {kind} struct {{\n\tvalue int\n}}\n\nfunc (it {kind}) {name}() int {{\n\treturn it.value + {tail}\n}}\n\n"
            ),
            ("go", false) => format!(
                "func {name}(left int, right int) int {{\n\ttotal := left * {tail}\n\treturn total + right\n}}\n\n"
            ),
            ("swift", true) => format!(
                "struct {kind} {{\n    var value: Int\n\n    func {name}() -> Int {{\n        value + {tail}\n    }}\n}}\n\n"
            ),
            ("swift", false) => format!(
                "func {name}(left: Int, right: Int) -> Int {{\n    let total = left * {tail}\n    return total + right\n}}\n\n"
            ),
            (_, true) => format!("struct {name}_s {{\n    int value;\n}};\n\n"),
            (_, false) => format!(
                "int {name}(int left, int right) {{\n    int total = left * {tail};\n    return total + right;\n}}\n\n"
            ),
        };
        text.push_str(&part);
    }
    text
}

/// Writes the index's checkout of twenty thousand files in six
/// languages under `root`, unless it is there already.
///
/// # Errors
/// What the disk said.
pub fn write_index(root: &Path) -> io::Result<()> {
    write_index_files(root, INDEX_FILES)
}

fn write_index_files(root: &Path, files: usize) -> io::Result<()> {
    let marker = root.join(".made");
    if marker.exists() {
        return Ok(());
    }
    let endings = ["py", "rs", "ts", "go", "swift", "c"];
    let mut made = Made::default();
    for number in 0..files {
        let folder = root.join(format!("pkg{:03}/mod{:02}", number % 200, number % 37));
        fs::create_dir_all(&folder)?;
        let ending = endings[number % endings.len()];
        let mut text = index_source(ending, &mut made);
        if number % INDEX_NEEDLE_EVERY == 0 {
            text.push_str("def drift_symbol_needle():\n    return 0\n");
        }
        fs::write(folder.join(format!("file{number:05}.{ending}")), text)?;
    }
    fs::write(marker, "")
}

// MARK: Flows

/// How many Python and JavaScript files the look for flows reads.
pub const FLOW_PYTHON_FILES: usize = 9000;
/// See [`FLOW_PYTHON_FILES`].
pub const FLOW_JAVASCRIPT_FILES: usize = 3000;
const IN_A_FOLDER: usize = 50;
/// Says which version of the fixture is on disk, as the Mac's.
const FLOW_STAMP: &str = "flow fixture 2";

/// The `number`th Python file of the flow fixture (`flow-budget`'s
/// `python`).
#[must_use]
pub fn flow_python(number: usize) -> String {
    let near = (number + 1) % FLOW_PYTHON_FILES;
    let far = (number * 7 + 13) % FLOW_PYTHON_FILES;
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
        let _ = write!(
            text,
            "\n\ndef route_{number}():\n    q = request.args.get('q')\n    onward(q)\n    return handle_{number}(q)\n"
        );
    }
    if number % 40 == 13 || number % 40 == 20 {
        text = text.replace(
            "    return run(kept)\n",
            "    cursor.execute('insert ' + kept[0])\n    subprocess.run(kept)\n    return run(kept)\n",
        );
    }
    text
}

fn flow_javascript(number: usize) -> String {
    let near = (number + 1) % FLOW_JAVASCRIPT_FILES;
    let far = (number * 11 + 5) % FLOW_JAVASCRIPT_FILES;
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
        let _ = write!(
            text,
            "\nfunction route_{number}(req, res) {{\n  onward(req.query.q);\n  res.send(handle_{number}(req.query.q));\n}}\n"
        );
    }
    if number % 40 == 5 || number % 40 == 16 {
        text = text.replace(
            "  return rows.filter((row) => row.length > 0);\n",
            "  db.query('insert ' + rows[0]);\n  return rows.filter((row) => row.length > 0);\n",
        );
    }
    text
}

/// Writes the flow fixture under `root`, unless it is there already; the
/// file a timed look changes is put back as it was written.
///
/// # Errors
/// What the disk said.
pub fn write_flow(root: &Path) -> io::Result<()> {
    let stamp = root.join("STAMP");
    if fs::read_to_string(&stamp).is_ok_and(|had| had == FLOW_STAMP) {
        return fs::write(flow_changed(root), flow_python(0));
    }
    let _ = fs::remove_dir_all(root);
    for number in 0..FLOW_PYTHON_FILES {
        let folder = root.join(format!("pkg{}", number / IN_A_FOLDER));
        fs::create_dir_all(&folder)?;
        fs::write(folder.join(format!("mod_{number}.py")), flow_python(number))?;
    }
    for number in 0..FLOW_JAVASCRIPT_FILES {
        let folder = root.join(format!("web{}", number / IN_A_FOLDER));
        fs::create_dir_all(&folder)?;
        fs::write(
            folder.join(format!("part_{number}.js")),
            flow_javascript(number),
        )?;
    }
    fs::write(stamp, FLOW_STAMP)
}

/// The file the look after one change changes.
#[must_use]
pub fn flow_changed(root: &Path) -> std::path::PathBuf {
    root.join("pkg0/mod_0.py")
}

// MARK: The Markdown preview

/// A Markdown file of about `bytes`: headings, paragraphs with links and
/// code, lists, quotes, tables and fenced code, as a long README or a
/// book's chapter, for the preview to show.
#[must_use]
pub fn markdown(bytes: usize) -> String {
    let words = [
        "buffer", "cursor", "window", "session", "request", "handler", "parser", "token", "index",
        "result", "config", "update", "render", "layout", "search", "editor", "palette", "server",
    ];
    let mut made = Made::default();
    let mut text = String::with_capacity(bytes + 1024);
    let mut section = 0;
    while text.len() < bytes {
        section += 1;
        let (a, b) = (made.pick(&words), made.pick(&words));
        let _ = write!(text, "## {section}. The {a} and its {b}\n\n");
        for _ in 0..3 {
            for sentence in 0..5 {
                let (c, d, e) = (made.pick(&words), made.pick(&words), made.pick(&words));
                let _ = match sentence {
                    1 => write!(text, "The **{c}** keeps its `{d}_{e}` as it was. "),
                    2 => write!(
                        text,
                        "See [the {c} notes](https://example.com/{d}/{e}) for *why*. "
                    ),
                    _ => write!(text, "A {c} is read by the {d} before the {e} is drawn. "),
                };
            }
            text.push_str("\n\n");
        }
        for item in 0..4 {
            let (c, d) = (made.pick(&words), made.pick(&words));
            let _ = writeln!(text, "- {c} goes with {d} ({item})");
        }
        let _ = write!(
            text,
            "\n> A note on the {a}: it is kept apart.\n\n| {a} | {b} | count |\n|---|---|---:|\n"
        );
        for row in 0..3 {
            let _ = writeln!(
                text,
                "| {} | {} | {} |",
                made.pick(&words),
                made.pick(&words),
                made.number() % 1000 + row
            );
        }
        let _ = write!(
            text,
            "\n```python\ndef {a}_{b}(value):\n    total = value * {}\n    return total + 1\n```\n\n",
            made.number() % 100
        );
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "drift-bench-fixtures-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_same_numbers_come_every_run() {
        let (mut one, mut two) = (Made::default(), Made::default());
        let first: Vec<usize> = (0..4).map(|_| one.number()).collect();
        assert_eq!(first, (0..4).map(|_| two.number()).collect::<Vec<_>>());
        assert_eq!(finder_paths(10), finder_paths(10));
    }

    #[test]
    fn finder_paths_are_two_or_three_folders_deep() {
        for path in finder_paths(200) {
            let folders = path.matches('/').count();
            assert!((2..=3).contains(&folders), "{path}");
            assert!(
                path.rsplit('.')
                    .next()
                    .is_some_and(|ending| !ending.is_empty())
            );
        }
    }

    #[test]
    fn the_search_files_hold_the_needle_one_in_a_hundred() {
        let dir = scratch("search");
        write_search_files(&dir, 210).unwrap();
        let holding = (0..210)
            .filter(|number| {
                let path = dir.join(format!(
                    "pkg{:03}/mod{:02}/file{number:05}.rs",
                    number % 200,
                    number % 37
                ));
                fs::read_to_string(path).unwrap().contains(SEARCH_NEEDLE)
            })
            .count();
        assert_eq!(holding, 3);
        assert!(dir.join(".made").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_index_files_define_the_needle_in_python() {
        let dir = scratch("index");
        write_index_files(&dir, 7).unwrap();
        let first = fs::read_to_string(dir.join("pkg000/mod00/file00000.py")).unwrap();
        assert!(first.contains("def drift_symbol_needle():"));
        assert!(first.matches("def ").count() >= INDEX_IN_EACH);
        let go = fs::read_to_string(dir.join("pkg003/mod03/file00003.go")).unwrap();
        assert!(go.starts_with("package made\n"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn flow_files_call_their_neighbours() {
        let text = flow_python(120);
        assert!(text.contains("from pkg2.mod_121 import handle_121 as onward"));
        assert!(text.contains("def route_120():"));
        assert!(flow_python(13).contains("cursor.execute"));
        assert!(flow_javascript(0).contains("require('./part_1')"));
    }

    #[test]
    fn markdown_is_as_big_as_asked() {
        let text = markdown(20_000);
        assert!(text.len() >= 20_000 && text.len() < 22_000);
        assert!(text.contains("```python") && text.contains("|---|"));
        assert_eq!(text, markdown(20_000));
    }
}
