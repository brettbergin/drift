//! Holds the first page of the log to its limit: the 200 commits a log
//! window asks for first, and the shape of their graph, read from a
//! history of 100,000 commits, as the engine reads them (docs/PLAN.md,
//! section 8). `make bench` runs this, built for release, and it exits
//! with 1 when the limit is missed.
//!
//! The history is made up, once, by `git fast-import`, in the folder
//! named on the command line (`build/bench/log/repo` by default): a main
//! line with a short branch merged into it every 50 commits, and a few
//! branches never merged. It is timed twice: with no commit graph file,
//! which is how a clone or a history git has not tidied is, and then
//! after `git commit-graph write --reachable`.

use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use drift_git::{Git, Repo, graph};

const COMMITS: usize = 100_000;
/// What the shell asks for at first.
const PAGE: usize = 200;
const RUNS: usize = 3;
/// The first page with no commit graph file, the slower of the two: a
/// second, as for the first paint of a 1 GB file. It takes about 600 ms
/// on a 4-core Linux VM, nearly all of it git walking every commit to
/// put each before its parents; with a commit graph file, 10 ms.
const LIMIT_MS: f64 = 1000.0;

/// Commits on each branch merged back, and how often one is.
const BRANCH: usize = 10;
const EVERY: usize = 50;
/// Branches left unmerged, for the log of every branch.
const OPEN: usize = 8;

/// git is run with none of this machine's settings, as the tests run it.
const ISOLATED: [(&str, &str); 2] = [
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
];

fn git(folder: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(folder)
        .envs(ISOLATED)
        .args(args)
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?} failed");
}

/// What `git fast-import` is fed to make the history.
fn stream() -> Vec<u8> {
    let mut out = String::with_capacity(COMMITS * 200);
    let mut mark = 0usize;
    let mut time = 1_700_000_000u64;
    let mut commit = |out: &mut String, branch: &str, parents: &[usize], file: usize| {
        mark += 1;
        time += 60;
        let message = format!("change {mark}\n");
        let body = format!("{mark}\n");
        let _ = write!(
            out,
            "commit refs/heads/{branch}\nmark :{mark}\n\
             author A U Thor <author@example.com> {time} +0000\n\
             committer A U Thor <author@example.com> {time} +0000\n\
             data {}\n{message}",
            message.len()
        );
        if let Some(first) = parents.first() {
            let _ = writeln!(out, "from :{first}");
        }
        for other in parents.iter().skip(1) {
            let _ = writeln!(out, "merge :{other}");
        }
        let _ = write!(
            out,
            "M 100644 inline src/{}/f{}.txt\ndata {}\n{body}\n",
            file % 37,
            file % 1000,
            body.len()
        );
        mark
    };
    let mut main = 0usize;
    let mut made = 0usize;
    while made < COMMITS {
        if main != 0 && made.is_multiple_of(EVERY) {
            let mut side = main;
            for _ in 0..BRANCH {
                side = commit(&mut out, "topic", &[side], made);
                made += 1;
            }
            main = commit(&mut out, "main", &[main, side], made);
        } else {
            let parents: Vec<usize> = if main == 0 { Vec::new() } else { vec![main] };
            main = commit(&mut out, "main", &parents, made);
        }
        made += 1;
        if made.is_multiple_of(COMMITS / OPEN) {
            let mut open = main;
            for _ in 0..3 {
                open = commit(
                    &mut out,
                    &format!("open-{}", made / (COMMITS / OPEN)),
                    &[open],
                    made,
                );
            }
        }
    }
    out.into_bytes()
}

/// Makes the history in `folder`, unless it is there already.
fn make(folder: &Path) {
    let done = folder.join(".git/made");
    if done.is_file() {
        return;
    }
    let _ = fs::remove_dir_all(folder);
    fs::create_dir_all(folder).expect("the folder can be made");
    git(folder, &["init", "-q", "-b", "main"]);
    let mut import = Command::new("git")
        .current_dir(folder)
        .envs(ISOLATED)
        .args(["fast-import", "--quiet"])
        .stdin(Stdio::piped())
        .spawn()
        .expect("git fast-import runs");
    import
        .stdin
        .take()
        .expect("fast-import has an input")
        .write_all(&stream())
        .expect("fast-import is fed");
    assert!(import.wait().expect("fast-import ends").success());
    git(folder, &["reset", "-q", "--hard", "main"]);
    fs::write(done, b"").expect("the history is marked made");
}

fn no_commit_graph(folder: &Path) {
    let info = folder.join(".git/objects/info");
    let _ = fs::remove_file(info.join("commit-graph"));
    let _ = fs::remove_dir_all(info.join("commit-graphs"));
}

/// The slowest of [`RUNS`] first pages, as `git.log` reads one.
fn worst(repo: &Repo, all: bool) -> f64 {
    let mut worst = 0f64;
    for _ in 0..RUNS {
        let started = Instant::now();
        let commits = repo.log(PAGE, 0, all, None).expect("the log is read");
        let rows = graph(&commits);
        worst = worst.max(started.elapsed().as_secs_f64() * 1000.0);
        assert_eq!(commits.len(), PAGE);
        assert_eq!(rows.len(), PAGE);
    }
    worst
}

fn main() {
    let folder = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("build/bench/log/repo"), PathBuf::from);
    make(&folder);
    let program = ISOLATED.iter().fold(
        Git::find(&[]).expect("there is a git"),
        |git, (key, value)| git.with_env(key, value),
    );
    let repo = Repo::discover(&program, &folder).expect("the history is a repository");

    no_commit_graph(&folder);
    let branch = worst(&repo, false);
    let every = worst(&repo, true);
    git(&folder, &["commit-graph", "write", "--reachable"]);
    let graphed_branch = worst(&repo, false);
    let graphed_every = worst(&repo, true);
    no_commit_graph(&folder);

    println!(
        "first {PAGE} of {COMMITS} commits, worst of {RUNS}: \
         no commit graph {branch:.0} ms, every branch {every:.0} ms (limit {LIMIT_MS:.0} ms); \
         with one {graphed_branch:.0} ms, every branch {graphed_every:.0} ms"
    );
    if branch.max(every) > LIMIT_MS {
        eprintln!("log-budget: over the limit");
        std::process::exit(1);
    }
}
