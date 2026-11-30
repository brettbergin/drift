//! Holds the file finder to its limit: over half a million paths, each
//! key typed gets its answer inside one 60 Hz frame (docs/PLAN.md,
//! section 8). `make bench` runs this, built for release; it exits with
//! 1 when the limit is missed.
//!
//! The paths are made up, shaped like a large checkout's: a few levels
//! of folders, names of two or three words, a handful of extensions.

use std::time::Instant;

use drift_workspace::rank;

const PATHS: usize = 500_000;
const LIMIT_MS: f64 = 16.0;

/// The same paths every time: a small generator with a fixed start.
struct Made(u64);

impl Made {
    fn next(&mut self) -> usize {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.next() % from.len()]
    }
}

fn paths() -> Vec<String> {
    let folders = [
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
    let words = [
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
    ];
    let endings = [
        "rs", "swift", "py", "ts", "tsx", "go", "c", "h", "md", "json", "toml",
    ];
    let mut made = Made(0x9E37_79B9_7F4A_7C15);
    let mut all = Vec::with_capacity(PATHS);
    for number in 0..PATHS {
        let mut path = String::new();
        for _ in 0..2 + made.next() % 4 {
            path.push_str(made.pick(&folders));
            path.push('/');
        }
        path.push_str(made.pick(&words));
        path.push('_');
        path.push_str(made.pick(&words));
        if number % 3 == 0 {
            path.push('_');
            path.push_str(made.pick(&words));
        }
        path.push_str(&format!("_{}.", number % 1000));
        path.push_str(made.pick(&endings));
        all.push(path);
    }
    all
}

fn main() {
    let all = paths();
    let mut worst: f64 = 0.0;
    let mut times = Vec::new();
    // Each query as it is typed, a letter at a time.
    for query in [
        "editorwindow",
        "src/kern/buf",
        "sessrs",
        "wkspc index",
        "zzqx",
    ] {
        for typed in 1..=query.len() {
            let started = Instant::now();
            let ranked = rank(&all, &query[..typed], 50);
            let took = started.elapsed().as_secs_f64() * 1000.0;
            std::hint::black_box(ranked);
            times.push(took);
            worst = worst.max(took);
        }
    }
    times.sort_by(f64::total_cmp);
    let middle = times[times.len() / 2];
    println!(
        "  find: {PATHS} paths, a key p50 {middle:.2} ms, worst {worst:.2} ms   limit {LIMIT_MS:.1} ms"
    );
    if worst > LIMIT_MS {
        eprintln!("the file finder missed its limit");
        std::process::exit(1);
    }
}
