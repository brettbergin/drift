//! Median scaling check for one long line and equal-sized short lines.
//! Run with cargo run --release -p drift-workspace --example long-line.
use drift_workspace::{Query, Workspace};
use std::{fs, time::Instant};

fn median(ws: &Workspace, n: usize) -> f64 {
    let mut runs = Vec::new();
    for i in 0..6 {
        let query = Query {
            pattern: "x".into(),
            case_sensitive: true,
            ..Query::default()
        };
        let start = Instant::now();
        let s = ws.search(query).unwrap();
        s.wait();
        let elapsed = start.elapsed();
        let result = s.poll(0);
        assert_eq!(result.matches, n);
        assert!(!result.truncated);
        if i > 0 {
            runs.push(elapsed);
        }
    }
    runs.sort_unstable();
    runs[2].as_secs_f64() * 1000.0
}

fn main() {
    let root = std::env::temp_dir().join(format!("drift-lines-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let file = root.join("a.txt");
    fs::write(&file, "x").unwrap();
    let ws = Workspace::open(&root).unwrap();
    ws.wait_indexed();
    let mut times = Vec::new();
    for n in [2000, 4000, 8000, 16000] {
        fs::write(&file, "x..........".repeat(n)).unwrap();
        let long = median(&ws, n);
        fs::write(&file, "x.........\n".repeat(n)).unwrap();
        println!(
            "{n:5} matches: long {long:.2} ms, short {:.2} ms",
            median(&ws, n)
        );
        times.push(long);
    }
    drop(ws);
    fs::remove_file(file).unwrap();
    fs::remove_dir(root).unwrap();
    // Eight times the data. Allow 3x overhead above linear growth.
    assert!(
        times[3] < times[0] * 24.0 + 2.0,
        "long-line scaling regression"
    );
}
