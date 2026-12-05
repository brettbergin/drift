//! Holds opening a large file to its limit: a 1 GB file read, checked,
//! and built into a rope inside its share of the second that section 8 of
//! docs/PLAN.md allows for a first paint, leaving the rest for the window. `make bench` runs this, built for release, and it exits with 1
//! when the limit is missed.
//!
//! The file is made up, once, at the path named on the command line
//! (`build/bench/load/large.log` by default): lines shaped like a log,
//! with a little text that is not ASCII. It is read through once before
//! anything is timed, so what is measured is loading, not the disk.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use drift_buffer::file;

const FILE_BYTES: usize = 1 << 30;
const RUNS: usize = 3;
/// The load's share of the 1 s first-paint budget: what it took before
/// it was built on several threads (docs/PLAN.md section 8), so it can
/// only get better.
const LIMIT_MS: f64 = 600.0;

/// Writes the file at `path`, unless it is there already.
fn make(path: &Path) {
    if fs::metadata(path).is_ok_and(|metadata| metadata.len() >= FILE_BYTES as u64) {
        return;
    }
    fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))
        .expect("the folder for the file can be made");
    let mut out = std::io::BufWriter::new(fs::File::create(path).expect("the file can be made"));
    let mut written = 0usize;
    let mut number = 0u64;
    while written < FILE_BYTES {
        let line = format!(
            "2026-12-05T05:{:02}:{:02}.{:03}Z INFO request {number} served in {} ms caf\u{e9} \u{2713}\n",
            number / 60 % 60,
            number % 60,
            number % 1000,
            number * 7 % 997,
        );
        out.write_all(line.as_bytes())
            .expect("the file can be written");
        written += line.len();
        number += 1;
    }
    out.flush().expect("the file can be written");
}

fn main() {
    let path = std::env::args().nth(1).map_or_else(
        || PathBuf::from("build/bench/load/large.log"),
        PathBuf::from,
    );
    make(&path);
    // Into the page cache before anything is timed.
    drop(fs::read(&path).expect("the file can be read"));

    let mut times = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        let started = Instant::now();
        let loaded = file::load(&path).expect("the file loads");
        times.push(started.elapsed().as_secs_f64() * 1000.0);
        assert!(loaded.text.len_bytes() >= FILE_BYTES);
        // Freed outside the timing, as a window closing would.
        drop(loaded);
    }
    times.sort_by(f64::total_cmp);
    let best = times[0];
    let worst = times[times.len() - 1];
    println!("load a 1 GB file: best {best:.0} ms, worst {worst:.0} ms (limit {LIMIT_MS:.0} ms)");
    if worst > LIMIT_MS {
        eprintln!("load-budget: over the limit");
        std::process::exit(1);
    }
}
