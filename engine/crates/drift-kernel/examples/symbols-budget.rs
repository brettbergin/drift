//! Holds the symbol index to its limits: over a made-up checkout of
//! twenty thousand source files, the whole folder is asked what it
//! defines, a folder that has not changed is gone through again, each
//! key typed in Go to Symbol in Folder gets its list, and a name's
//! definitions are found, each inside its limit (docs/PLAN.md, section
//! 8). `make bench` runs this, built for release, and it exits with 1
//! when a limit is missed.
//!
//! The checkout is made up, once, under the folder named on the command
//! line (`build/bench/symbols` by default): files in six languages,
//! each defining a few dozen things with made-up names. It is read
//! through once before anything is timed, so what is measured is
//! parsing and asking, not the disk. The packs and their built grammars
//! are the second and third arguments (`packs` and `build/grammars`).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use drift_kernel::Engine;
use serde_json::{Value, json};

const FILES: usize = 20_000;
/// How many things each file defines, about.
const IN_EACH: usize = 40;

/// One file in this many defines the name the timed lookup finds. A
/// multiple of the number of languages, so each such file is in the
/// same one.
const NEEDLE_EVERY: usize = 1002;

/// The limits, each with room over what was measured (section 8): a
/// little over 1.3 s for the folder from nothing, 240 ms for it again
/// unchanged, 170 ms for a key at the median, and 5 ms for a name.
const FIRST_PASS_LIMIT_MS: f64 = 6000.0;
const SECOND_PASS_LIMIT_MS: f64 = 1500.0;
const KEY_LIMIT_MS: f64 = 750.0;
const DEFINITIONS_LIMIT_MS: f64 = 100.0;

/// The same text every time: a small generator with a fixed start.
struct Made(u64);

impl Made {
    fn next(&mut self) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.next() % from.len()]
    }
}

const WORDS: [&str; 24] = [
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

/// One file's text in the language its ending names: a type or two
/// for every few functions, each a few lines long.
fn source(ending: &str, made: &mut Made) -> String {
    let mut text = String::new();
    if ending == "go" {
        text.push_str("package made\n\n");
    }
    for number in 0..IN_EACH {
        let (a, b) = (made.pick(&WORDS), made.pick(&WORDS));
        let tail = made.next() % 1000;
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

/// Writes the checkout under `root`, unless it is there already.
fn make(root: &Path) {
    let marker = root.join(".made");
    if marker.exists() {
        return;
    }
    let endings = ["py", "rs", "ts", "go", "swift", "c"];
    let mut made = Made(0x9E37_79B9_7F4A_7C15);
    for number in 0..FILES {
        let folder = root.join(format!("pkg{:03}/mod{:02}", number % 200, number % 37));
        fs::create_dir_all(&folder).expect("the folder for the checkout can be made");
        let ending = endings[number % endings.len()];
        let mut text = source(ending, &mut made);
        // What the timed lookup finds: defined in one file of a
        // thousand, each of them Python.
        if number % NEEDLE_EVERY == 0 {
            text.push_str("def drift_symbol_needle():\n    return 0\n");
        }
        fs::write(folder.join(format!("file{number:05}.{ending}")), text)
            .expect("a file of the checkout can be written");
    }
    fs::write(marker, "").expect("the checkout can be marked as made");
}

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

fn millis(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    let mut args = std::env::args().skip(1);
    let root = args
        .next()
        .map_or_else(|| PathBuf::from("build/bench/symbols"), PathBuf::from);
    let packs = args.next().unwrap_or_else(|| "packs".to_owned());
    let grammars = args.next().unwrap_or_else(|| "build/grammars".to_owned());
    make(&root);
    // Through the files once, so the disk is not what is timed.
    let mut bytes = 0;
    for pkg in fs::read_dir(&root).into_iter().flatten().flatten() {
        for module in fs::read_dir(pkg.path()).into_iter().flatten().flatten() {
            for file in fs::read_dir(module.path()).into_iter().flatten().flatten() {
                bytes += fs::read(file.path()).map_or(0, |text| text.len());
            }
        }
    }

    let mut engine = Engine::new();
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": packs, "grammars": grammars}),
    );
    let folder = run(&mut engine, "workspace.open", json!({"path": root}))["id"]
        .as_u64()
        .expect("an open folder has a number");
    run(&mut engine, "workspace.wait", json!({"workspace": folder}));

    // The whole folder, from nothing.
    let started = Instant::now();
    let status = run(&mut engine, "symbols.wait", json!({"workspace": folder}));
    let first_pass = millis(started);
    let (files, symbols) = (
        status["files"].as_u64().unwrap_or(0),
        status["symbols"].as_u64().unwrap_or(0),
    );
    if (files as usize) < FILES || (symbols as usize) < FILES * IN_EACH {
        eprintln!(
            "the symbol index read {files} files and found {symbols} definitions, of {FILES} files made: are the grammars built (make grammars)?"
        );
        std::process::exit(1);
    }

    // Again, with nothing changed: the folder is listed anew, and every
    // file is as it was.
    let mut second_pass: f64 = 0.0;
    for _ in 0..3 {
        run(
            &mut engine,
            "workspace.refresh",
            json!({"workspace": folder}),
        );
        run(&mut engine, "workspace.wait", json!({"workspace": folder}));
        let started = Instant::now();
        run(&mut engine, "symbols.wait", json!({"workspace": folder}));
        second_pass = second_pass.max(millis(started));
    }

    // Each query as it is typed in Go to Symbol in Folder, a letter at
    // a time.
    let mut keys = Vec::new();
    for query in ["bufcur", "WindowSession", "handler_parser_7", "zzqx"] {
        for typed in 1..=query.len() {
            let started = Instant::now();
            let found = run(
                &mut engine,
                "symbols.find",
                json!({"workspace": folder, "query": &query[..typed], "limit": 50}),
            );
            keys.push(millis(started));
            std::hint::black_box(found);
        }
    }
    keys.sort_by(f64::total_cmp);
    let (key_middle, key_worst) = (keys[keys.len() / 2], keys[keys.len() - 1]);

    // Where a name is defined: what Go to Definition asks.
    let mut definitions: f64 = 0.0;
    let mut found = 0;
    for _ in 0..5 {
        let started = Instant::now();
        let answer = run(
            &mut engine,
            "symbols.definitions",
            json!({"workspace": folder, "name": "drift_symbol_needle"}),
        );
        definitions = definitions.max(millis(started));
        found = answer["definitions"].as_array().map_or(0, Vec::len);
    }

    println!(
        "  symbols: {files} files, {:.0} MB, {symbols} definitions: all read in {first_pass:.0} ms (limit {FIRST_PASS_LIMIT_MS:.0}), again unchanged in {second_pass:.0} ms (limit {SECOND_PASS_LIMIT_MS:.0})",
        bytes as f64 / 1e6,
    );
    println!(
        "  symbols: a key p50 {key_middle:.0} ms (limit {KEY_LIMIT_MS:.0}), worst {key_worst:.0} ms; a name's {found} definitions in {definitions:.0} ms (limit {DEFINITIONS_LIMIT_MS:.0})"
    );
    let mut missed = false;
    for (what, took, limit) in [
        ("reading the whole folder", first_pass, FIRST_PASS_LIMIT_MS),
        (
            "reading it again unchanged",
            second_pass,
            SECOND_PASS_LIMIT_MS,
        ),
        ("a key in the list of symbols", key_middle, KEY_LIMIT_MS),
        (
            "finding a name's definitions",
            definitions,
            DEFINITIONS_LIMIT_MS,
        ),
    ] {
        if took > limit {
            eprintln!("the symbol index missed its limit: {what}");
            missed = true;
        }
    }
    let defined = FILES.div_ceil(NEEDLE_EVERY);
    if found != defined {
        eprintln!("the symbol index found {found} definitions of a name defined {defined} times");
        missed = true;
    }
    if missed {
        std::process::exit(1);
    }
}
