//! Holds the search to its limits: over a checkout of about a gigabyte,
//! the first results of a search for plain text inside 50 ms and all of
//! them inside a second (docs/PLAN.md, section 8). `make bench` runs
//! this, built for release, and it exits with 1 when a limit is missed.
//!
//! The checkout is made up, once, under the folder named on the command
//! line (`build/bench/search` by default): sixteen thousand files of
//! text shaped like source, 64 KB each. It is read through once before
//! anything is timed, so what is measured is searching, not the disk.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use drift_workspace::{Query, Workspace};

const FILES: usize = 16_000;
const FILE_BYTES: usize = 64 * 1024;
const FIRST_LIMIT_MS: f64 = 50.0;
const WHOLE_LIMIT_MS: f64 = 1000.0;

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

/// Writes the checkout under `root`, unless it is there already.
fn make(root: &Path) {
    let marker = root.join(".made");
    if marker.exists() {
        return;
    }
    let words = [
        "buffer", "cursor", "window", "session", "request", "response", "handler", "parser",
        "token", "index", "result", "value", "config", "update", "render", "layout", "search",
        "match",
    ];
    let mut made = Made(0x9E37_79B9_7F4A_7C15);
    for number in 0..FILES {
        let folder = root.join(format!("pkg{:03}/mod{:02}", number % 200, number % 37));
        fs::create_dir_all(&folder).expect("the folder for the checkout can be made");
        let mut text = String::with_capacity(FILE_BYTES + 256);
        while text.len() < FILE_BYTES {
            let (a, b, c) = (made.pick(&words), made.pick(&words), made.pick(&words));
            text.push_str(&format!(
                "fn {a}_{b}({c}: usize) -> usize {{\n    let {b} = {c} * {};\n    return {b} + {};\n}}\n\n",
                made.next() % 1000,
                made.next() % 1000,
            ));
        }
        // What the timed searches look for: in one file of a hundred.
        if number % 100 == 7 {
            text.push_str("// drift_search_needle is here\n");
        }
        let mut file = fs::File::create(folder.join(format!("file{number:05}.rs")))
            .expect("a file of the checkout can be made");
        file.write_all(text.as_bytes())
            .expect("a file of the checkout can be written");
    }
    fs::write(marker, "").expect("the checkout can be marked as made");
}

/// Runs `query` to its end: how long until the first result, how long
/// until the last, and how many matches.
fn timed(workspace: &Workspace, query: Query) -> (f64, f64, usize) {
    let started = Instant::now();
    let search = workspace.search(query).expect("the search starts");
    let mut first = None;
    loop {
        let progress = search.poll(usize::MAX);
        if first.is_none() && progress.matches > 0 {
            first = Some(started.elapsed());
        }
        if progress.done {
            let whole = started.elapsed();
            let millis = |time: Duration| time.as_secs_f64() * 1000.0;
            return (
                millis(first.unwrap_or(whole)),
                millis(whole),
                progress.matches,
            );
        }
        std::thread::sleep(Duration::from_micros(200));
    }
}

fn main() {
    let root = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("build/bench/search"), PathBuf::from);
    make(&root);
    let workspace = Workspace::open(&root).expect("the checkout opens");
    workspace.wait_indexed();
    let files = workspace.files();
    let bytes: u64 = files
        .iter()
        .filter_map(|path| fs::read(root.join(path)).ok())
        .map(|text| text.len() as u64)
        .sum();

    let plain = |pattern: &str| Query {
        pattern: pattern.to_string(),
        case_sensitive: true,
        ..Query::default()
    };
    let mut worst_first: f64 = 0.0;
    let mut worst_whole: f64 = 0.0;
    let mut found = 0;
    for _ in 0..3 {
        let (first, whole, matches) = timed(&workspace, plain("drift_search_needle"));
        worst_first = worst_first.max(first);
        worst_whole = worst_whole.max(whole);
        found = matches;
    }
    println!(
        "  search: {} files, {:.2} GB, {found} matches: first {worst_first:.1} ms (limit {FIRST_LIMIT_MS:.0}), all {worst_whole:.0} ms (limit {WHOLE_LIMIT_MS:.0})",
        files.len(),
        bytes as f64 / 1e9,
    );
    // The others are for the record: there is no limit set for them.
    let (_, ignoring_case, _) = timed(
        &workspace,
        Query {
            pattern: "DRIFT_search_NEEDLE".to_string(),
            ..Query::default()
        },
    );
    let (_, pattern, _) = timed(
        &workspace,
        Query {
            pattern: r"drift_\w+_needle\b".to_string(),
            regex: true,
            case_sensitive: true,
            ..Query::default()
        },
    );
    let (common_first, common, _) = timed(&workspace, plain("return"));
    println!(
        "  (ignoring case {ignoring_case:.0} ms; a regular expression {pattern:.0} ms; a word on every line, to its limit: first {common_first:.1} ms, all {common:.0} ms)"
    );
    if found != FILES / 100 || worst_first > FIRST_LIMIT_MS || worst_whole > WHOLE_LIMIT_MS {
        eprintln!("the search missed its limit");
        std::process::exit(1);
    }
}
