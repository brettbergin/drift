//! What reads git's output, tried on output made from a model of what
//! git would print.
//!
//! Each property here makes a model at random (the records of a
//! status, the commits of a log, the files of a diff, the lines of a
//! blame, the blocks of a conflict), prints it as git would, and asks
//! that the reader gives back the model and nothing else. Then it
//! damages what it printed where one field meets the next: cut short
//! at every byte, a field dropped or said twice, one separator put
//! where another was; and asks that the reader does not panic.
//!
//! A failure says its seed and the bytes that were read, after making
//! the case smaller: fewer records, or fewer bytes. To run that case
//! alone, set `DRIFT_GIT_SEED` to the seed it gives.

use std::fmt::Debug;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::conflict::{self, Take};
use crate::diff::{FileDiff, Hunk, Line, LineKind};
use crate::lines::{ChangedKind, changed, within};
use crate::log::{self, Commit};
use crate::random_tests::{Random, hunk, printed, raw_line};
use crate::repo::{BlameLine, blame_lines};
use crate::status::{Change, Entry, Status, SubmoduleChanges};

/// How many models each property is tried on.
const CASES: usize = 2000;
/// How many printed models are damaged, every way, for each reader.
const DAMAGED: usize = 150;

// What runs a property.

fn seed_from_env() -> Option<u64> {
    let said = std::env::var("DRIFT_GIT_SEED").ok()?;
    let said = said.trim();
    match said.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => said.parse().ok(),
    }
}

/// A seed for each case of the property `name`: the same each run,
/// and another for each property. Or only the one `DRIFT_GIT_SEED`
/// says.
fn seeds(name: &str, cases: usize) -> Vec<u64> {
    if let Some(seed) = seed_from_env() {
        return vec![seed];
    }
    let named = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    (0..cases as u64)
        .map(|case| {
            let mut seed = named ^ case.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            seed ^= seed >> 31;
            seed = seed.wrapping_mul(0xBF58_476D_1CE4_E5B9);
            seed ^= seed >> 29;
            // The generator is stuck at 0.
            seed | 1
        })
        .collect()
}

fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|text| (*text).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_default()
}

fn shown(bytes: &[u8]) -> String {
    format!("\"{}\"", bytes.escape_ascii())
}

/// What `check` says of `model` printed, a panic counted as a no.
fn outcome<M>(
    model: &[M],
    print: &impl Fn(&[M]) -> Vec<u8>,
    check: &impl Fn(&[M], &[u8]) -> Result<(), String>,
) -> Result<(), String> {
    let bytes = print(model);
    match catch_unwind(AssertUnwindSafe(|| check(model, &bytes))) {
        Ok(said) => said,
        Err(payload) => Err(format!("panicked: {}", panic_text(&*payload))),
    }
}

/// That `check` holds of every model `make` makes, as `print` prints
/// it. A model is records; one that fails is made smaller, a record
/// taken out at a time while it still fails, before it is reported.
fn holds<M: Clone + Debug>(
    name: &str,
    make: impl Fn(&mut Random) -> Vec<M>,
    print: impl Fn(&[M]) -> Vec<u8>,
    check: impl Fn(&[M], &[u8]) -> Result<(), String>,
) {
    for seed in seeds(name, CASES) {
        let mut model = make(&mut Random(seed));
        let Err(mut why) = outcome(&model, &print, &check) else {
            continue;
        };
        'smaller: loop {
            for at in 0..model.len() {
                let mut fewer = model.clone();
                fewer.remove(at);
                if let Err(still) = outcome(&fewer, &print, &check) {
                    (model, why) = (fewer, still);
                    continue 'smaller;
                }
            }
            break;
        }
        panic!(
            "{name} fails with seed {seed:#x} (DRIFT_GIT_SEED={seed:#x} runs it alone)\n\
             {why}\nmodel, made smaller: {model:#?}\nread: {}",
            shown(&print(&model))
        );
    }
}

fn panics(read: &impl Fn(&[u8]), bytes: &[u8]) -> bool {
    catch_unwind(AssertUnwindSafe(|| read(bytes))).is_err()
}

/// `real` damaged where fields meet: cut short at every byte; each
/// field (up to and with the separator after it) dropped or said
/// twice; each separator taken out, or another put in its place.
fn damages(real: &[u8], separators: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut all: Vec<(String, Vec<u8>)> = (0..real.len())
        .map(|at| (format!("cut at {at}"), real[..at].to_vec()))
        .collect();
    let ends: Vec<usize> = (0..real.len())
        .filter(|at| separators.contains(&real[*at]))
        .collect();
    let mut start = 0;
    for &end in &ends {
        let field = start..end + 1;
        let mut dropped = real.to_vec();
        dropped.drain(field.clone());
        all.push((format!("field {field:?} dropped"), dropped));
        let mut twice = real.to_vec();
        twice.splice(
            field.start..field.start,
            real[field.clone()].iter().copied(),
        );
        all.push((format!("field {field:?} said twice"), twice));
        let mut gone = real.to_vec();
        gone.remove(end);
        all.push((format!("separator at {end} taken out"), gone));
        for other in separators.iter().chain(b"x") {
            if *other != real[end] {
                let mut swapped = real.to_vec();
                swapped[end] = *other;
                all.push((format!("separator at {end} made {other:#x}"), swapped));
            }
        }
        start = end + 1;
    }
    all
}

/// That `read` does not panic on what `make` makes, damaged every way
/// [`damages`] knows. Bytes that make it panic are made fewer, the
/// shortest start of them that still does, then a byte taken out at a
/// time, before they are reported.
fn survives(
    name: &str,
    make: impl Fn(&mut Random) -> Vec<u8>,
    separators: &[u8],
    read: impl Fn(&[u8]),
) {
    for seed in seeds(name, DAMAGED) {
        let real = make(&mut Random(seed));
        for (how, bytes) in damages(&real, separators) {
            if !panics(&read, &bytes) {
                continue;
            }
            let mut fewest = (0..=bytes.len())
                .map(|at| bytes[..at].to_vec())
                .find(|start| panics(&read, start))
                .unwrap_or(bytes);
            'smaller: loop {
                for at in 0..fewest.len() {
                    let mut fewer = fewest.clone();
                    fewer.remove(at);
                    if panics(&read, &fewer) {
                        fewest = fewer;
                        continue 'smaller;
                    }
                }
                break;
            }
            panic!(
                "{name} panics with seed {seed:#x} (DRIFT_GIT_SEED={seed:#x} runs it alone), \
                 on {} ({how}), made smaller: {}",
                shown(&real),
                shown(&fewest)
            );
        }
    }
}

fn same<T: PartialEq + Debug>(read: &T, wanted: &T) -> Result<(), String> {
    if read == wanted {
        Ok(())
    } else {
        Err(format!("read: {read:#?}\nwanted: {wanted:#?}"))
    }
}

fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Up to `most` of `pieces` one after another, and at least one.
fn joined(random: &mut Random, pieces: &[&[u8]], most: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    for _ in 0..=random.below(most) {
        bytes.extend_from_slice(random.pick(pieces));
    }
    bytes
}

fn id(random: &mut Random) -> String {
    let length = if random.one_in(5) { 64 } else { 40 };
    (0..length)
        .map(|_| char::from(b"0123456789abcdef"[random.below(16)]))
        .collect()
}

// `git status --porcelain=v2 --branch -z`

/// What a path can be made of: spaces anywhere, characters that are
/// not ASCII, bytes that are not UTF-8, a line feed, quotes, and
/// things that look like other parts of the format. With `-z`, git
/// writes a path as it is.
const PATH: &[&[u8]] = &[
    b"a",
    b"src/",
    b"x y",
    b" ",
    b"\xc3\xa9",
    b"\xe4\xb8\xad",
    b"\xff",
    b"\xc3",
    b"\n",
    b"\t",
    b"\"",
    b"\\",
    b"-",
    b"# ",
    b"R100 ",
    b"b/",
    b"1 .M",
];

#[derive(Clone, Debug)]
enum StatusRecord {
    Oid(Option<String>),
    Branch(Option<String>),
    Upstream(String, u32, u32),
    Stash(u32),
    Ordinary([u8; 2], Option<SubmoduleChanges>, Vec<u8>),
    Moved([u8; 2], Option<SubmoduleChanges>, u8, Vec<u8>, Vec<u8>),
    Unmerged([u8; 2], Option<SubmoduleChanges>, Vec<u8>),
    Untracked(Vec<u8>),
    Ignored(Vec<u8>),
}

/// What a letter of `XY` means, said apart from the reader.
fn change_of(letter: u8) -> Change {
    match letter {
        b'M' => Change::Modified,
        b'A' => Change::Added,
        b'D' => Change::Deleted,
        b'R' => Change::Renamed,
        b'C' => Change::Copied,
        b'T' => Change::TypeChanged,
        b'U' => Change::Unmerged,
        _ => Change::None,
    }
}

fn letter(random: &mut Random, from: &[u8]) -> u8 {
    from[random.below(from.len())]
}

fn status_records(random: &mut Random) -> Vec<StatusRecord> {
    let mut records = Vec::new();
    if !random.one_in(4) {
        records.push(StatusRecord::Oid((!random.one_in(4)).then(|| id(random))));
    }
    if !random.one_in(4) {
        let branch = random.pick(&["main", "feature/x", "a-b.c", "\u{e9}t\u{e9}", "x#y"]);
        records.push(StatusRecord::Branch(
            (!random.one_in(4)).then(|| branch.to_string()),
        ));
    }
    if random.one_in(2) {
        let upstream = random.pick(&["origin/main", "up/stream/x", "o/\u{e9}"]);
        let count = |random: &mut Random| {
            if random.one_in(8) {
                u32::MAX
            } else {
                random.below(100) as u32
            }
        };
        let (ahead, behind) = (count(random), count(random));
        records.push(StatusRecord::Upstream(upstream.to_string(), ahead, behind));
    }
    if random.one_in(4) {
        records.push(StatusRecord::Stash(random.below(10) as u32));
    }
    for _ in 0..random.below(8) {
        let sub = (random.one_in(4)).then(|| SubmoduleChanges {
            commit_changed: random.one_in(2),
            modified: random.one_in(2),
            untracked: random.one_in(2),
        });
        let path = joined(random, PATH, 4);
        let record = match random.below(5) {
            0 => StatusRecord::Ordinary(
                [letter(random, b".MTAD"), letter(random, b".MTAD")],
                sub,
                path,
            ),
            1 => StatusRecord::Moved(
                [letter(random, b"RC"), letter(random, b".MTD")],
                sub,
                random.below(101) as u8,
                path,
                joined(random, PATH, 4),
            ),
            2 => {
                let xy = random.pick(&["DD", "AU", "UD", "UA", "DU", "AA", "UU"]);
                StatusRecord::Unmerged([xy.as_bytes()[0], xy.as_bytes()[1]], sub, path)
            }
            3 => StatusRecord::Untracked(path),
            _ => StatusRecord::Ignored(path),
        };
        records.push(record);
    }
    records
}

fn print_status(records: &[StatusRecord]) -> Vec<u8> {
    fn sub_field(sub: Option<SubmoduleChanges>) -> String {
        let Some(sub) = sub else {
            return "N...".to_string();
        };
        let mark = |on: bool, letter: char| if on { letter } else { '.' };
        format!(
            "S{}{}{}",
            mark(sub.commit_changed, 'C'),
            mark(sub.modified, 'M'),
            mark(sub.untracked, 'U')
        )
    }
    const OID: &str = "0123456789abcdef0123456789abcdef01234567";
    let mut out = Vec::new();
    for record in records {
        let (line, paths): (String, Vec<&[u8]>) = match record {
            StatusRecord::Oid(oid) => (
                format!("# branch.oid {}", oid.as_deref().unwrap_or("(initial)")),
                vec![],
            ),
            StatusRecord::Branch(branch) => (
                format!(
                    "# branch.head {}",
                    branch.as_deref().unwrap_or("(detached)")
                ),
                vec![],
            ),
            StatusRecord::Upstream(name, ahead, behind) => (
                format!("# branch.upstream {name}\0# branch.ab +{ahead} -{behind}"),
                vec![],
            ),
            StatusRecord::Stash(count) => (format!("# stash {count}"), vec![]),
            StatusRecord::Ordinary(xy, sub, path) => (
                format!(
                    "1 {}{} {} 100644 100644 100644 {OID} {OID} ",
                    char::from(xy[0]),
                    char::from(xy[1]),
                    sub_field(*sub)
                ),
                vec![path],
            ),
            StatusRecord::Moved(xy, sub, score, path, from) => (
                format!(
                    "2 {}{} {} 100644 100644 100644 {OID} {OID} {}{score} ",
                    char::from(xy[0]),
                    char::from(xy[1]),
                    sub_field(*sub),
                    char::from(xy[0]),
                ),
                vec![path, b"\0", from],
            ),
            StatusRecord::Unmerged(xy, sub, path) => (
                format!(
                    "u {}{} {} 100644 100644 100644 100644 {OID} {OID} {OID} ",
                    char::from(xy[0]),
                    char::from(xy[1]),
                    sub_field(*sub)
                ),
                vec![path],
            ),
            StatusRecord::Untracked(path) => ("? ".to_string(), vec![path]),
            StatusRecord::Ignored(path) => ("! ".to_string(), vec![path]),
        };
        out.extend_from_slice(line.as_bytes());
        for path in paths {
            out.extend_from_slice(path);
        }
        out.push(0);
    }
    out
}

/// The status the records say, worked out apart from the reader.
fn status_of(records: &[StatusRecord]) -> Status {
    let mut status = Status::default();
    let entry = |xy: &[u8; 2], sub: &Option<SubmoduleChanges>, path: &[u8]| Entry {
        path: lossy(path),
        from: None,
        index: change_of(xy[0]),
        worktree: change_of(xy[1]),
        conflicted: false,
        submodule: *sub,
    };
    for record in records {
        match record {
            StatusRecord::Oid(oid) => status.head.commit = oid.clone(),
            StatusRecord::Branch(branch) => status.head.branch = branch.clone(),
            StatusRecord::Upstream(name, ahead, behind) => {
                status.head.upstream = Some(name.clone());
                (status.head.ahead, status.head.behind) = (*ahead, *behind);
            }
            StatusRecord::Stash(_) => {}
            StatusRecord::Ordinary(xy, sub, path) => status.entries.push(entry(xy, sub, path)),
            StatusRecord::Moved(xy, sub, _, path, from) => status.entries.push(Entry {
                from: Some(lossy(from)),
                ..entry(xy, sub, path)
            }),
            StatusRecord::Unmerged(xy, sub, path) => status.entries.push(Entry {
                conflicted: true,
                ..entry(xy, sub, path)
            }),
            StatusRecord::Untracked(path) | StatusRecord::Ignored(path) => {
                let change = if matches!(record, StatusRecord::Untracked(_)) {
                    Change::Untracked
                } else {
                    Change::Ignored
                };
                status.entries.push(Entry {
                    path: lossy(path),
                    index: change,
                    worktree: change,
                    ..Entry::default()
                });
            }
        }
    }
    status
}

#[test]
fn a_status_made_from_a_model_is_read_as_the_model() {
    holds(
        "status",
        status_records,
        print_status,
        |records, bytes| match Status::parse(bytes) {
            Ok(read) => same(&read, &status_of(records)),
            Err(error) => Err(format!("not read: {error:?}")),
        },
    );
}

#[test]
fn a_status_damaged_where_fields_meet_is_read_without_a_panic() {
    survives(
        "status damaged",
        |random| {
            let mut records = status_records(random);
            records.truncate(4);
            print_status(&records)
        },
        b"\0 ",
        |bytes| {
            let _ = Status::parse(bytes);
        },
    );
}

// `git log`, told `log::FORMAT`

#[derive(Clone, Debug)]
struct LogRecord {
    id: String,
    parents: Vec<String>,
    author: Vec<u8>,
    email: Vec<u8>,
    time: i64,
    refs: Vec<String>,
    subject: Vec<u8>,
}

/// What a name or a subject can be made of: anything but the two
/// separators and a line feed, which `%s` never holds.
const WORDS: &[&[u8]] = &[
    b"Ada",
    b" ",
    b"Lovelace",
    b"\xc3\xa9",
    b"\xff",
    b"\xe4\xb8",
    b",",
    b", ",
    b"<",
    b"@",
    b"\t",
    b"\r",
    b"0123456789abcdef0123456789abcdef01234567",
    b"HEAD -> main",
];

fn log_records(random: &mut Random) -> Vec<LogRecord> {
    let text = |random: &mut Random| {
        if random.one_in(6) {
            Vec::new()
        } else {
            joined(random, WORDS, 5)
        }
    };
    (0..random.below(6))
        .map(|_| LogRecord {
            id: id(random),
            parents: (0..random.below(4)).map(|_| id(random)).collect(),
            author: text(random),
            email: text(random),
            time: if random.one_in(10) {
                i64::MAX
            } else {
                random.below(2_000_000_000) as i64
            },
            refs: (0..random.below(4))
                .map(|_| {
                    random
                        .pick(&[
                            "HEAD -> main",
                            "HEAD",
                            "tag: v1.0",
                            "origin/main",
                            "origin/HEAD",
                            "a,b",
                            "a,",
                            ",b",
                            "refs/stash",
                            "\u{e9}t\u{e9}",
                        ])
                        .to_string()
                })
                .collect(),
            subject: text(random),
        })
        .collect()
}

fn print_log(records: &[LogRecord]) -> Vec<u8> {
    let mut out = Vec::new();
    for record in records {
        out.extend_from_slice(record.id.as_bytes());
        out.push(0x1f);
        out.extend_from_slice(record.parents.join(" ").as_bytes());
        out.push(0x1f);
        out.extend_from_slice(&record.author);
        out.push(0x1f);
        out.extend_from_slice(&record.email);
        out.push(0x1f);
        out.extend_from_slice(record.time.to_string().as_bytes());
        out.push(0x1f);
        out.extend_from_slice(record.refs.join(", ").as_bytes());
        out.push(0x1f);
        out.extend_from_slice(&record.subject);
        out.extend_from_slice(b"\x1e\n");
    }
    out
}

#[test]
fn a_log_made_from_a_model_is_read_as_the_model() {
    holds("log", log_records, print_log, |records, bytes| {
        let wanted: Vec<Commit> = records
            .iter()
            .map(|record| Commit {
                id: record.id.clone(),
                parents: record.parents.clone(),
                author: lossy(&record.author),
                email: lossy(&record.email),
                time: record.time,
                refs: record.refs.clone(),
                subject: lossy(&record.subject),
            })
            .collect();
        same(&log::parse(bytes), &wanted)
    });
}

#[test]
fn a_log_damaged_where_fields_meet_is_read_without_a_panic() {
    survives(
        "log damaged",
        |random| {
            let mut records = log_records(random);
            records.truncate(3);
            print_log(&records)
        },
        b"\x1f\x1e\n ,",
        |bytes| {
            let commits = log::parse(bytes);
            assert_eq!(log::graph(&commits).len(), commits.len());
        },
    );
}

// `git diff`

#[derive(Clone, Debug)]
enum FileKind {
    /// Its text changed, and maybe its mode.
    Changed {
        mode: bool,
    },
    New,
    Deleted,
    Renamed(String, u8),
    Copied(String, u8),
    Binary,
}

#[derive(Clone, Debug)]
struct DiffFile {
    kind: FileKind,
    path: String,
    hunks: Vec<Hunk>,
}

/// Names git writes without quotes when `core.quotePath` is off: all
/// but control characters, `"` and `\`.
const DIFF_PATHS: &[&str] = &[
    "a.txt",
    "src/a b.txt",
    "d\u{e9}j\u{e0}/vu.rs",
    "x b/x",
    "a",
    "\u{4e2d}",
    "-x",
    "trailing ",
    "rename to y",
];

fn line(kind: LineKind, raw: Vec<u8>, no_newline: bool) -> Line {
    Line {
        kind,
        text: lossy(raw.strip_suffix(b"\r").unwrap_or(&raw)),
        no_newline,
        within: Vec::new(),
        raw,
    }
}

/// The one hunk of a file that is all new, or all gone.
fn whole_hunk(random: &mut Random, kind: LineKind) -> Hunk {
    let count = random.below(6) as u32 + 1;
    let last_without_ending = random.one_in(4);
    let lines = (0..count)
        .map(|at| {
            line(
                kind,
                raw_line(random),
                last_without_ending && at + 1 == count,
            )
        })
        .collect();
    let (old, new) = if kind == LineKind::Added {
        ((0, 0), (1, count))
    } else {
        ((1, count), (0, 0))
    };
    Hunk {
        old_start: old.0,
        old_count: old.1,
        new_start: new.0,
        new_count: new.1,
        section: String::new(),
        lines,
    }
}

fn diff_files(random: &mut Random) -> Vec<DiffFile> {
    (0..=random.below(3))
        .map(|_| {
            let path = random.pick(DIFF_PATHS).to_string();
            let some_hunks = |random: &mut Random, least: usize| {
                (0..least + random.below(3)).map(|_| hunk(random)).collect()
            };
            let other = |random: &mut Random| loop {
                let other = random.pick(DIFF_PATHS);
                if *other != path {
                    break other.to_string();
                }
            };
            let (kind, hunks) = match random.below(6) {
                0 => {
                    let mode = random.one_in(3);
                    (
                        FileKind::Changed { mode },
                        some_hunks(random, usize::from(!mode)),
                    )
                }
                1 => (
                    FileKind::New,
                    if random.one_in(5) {
                        vec![]
                    } else {
                        vec![whole_hunk(random, LineKind::Added)]
                    },
                ),
                2 => (
                    FileKind::Deleted,
                    vec![whole_hunk(random, LineKind::Removed)],
                ),
                3 => (
                    FileKind::Renamed(other(random), random.below(101) as u8),
                    some_hunks(random, 0),
                ),
                4 => (
                    FileKind::Copied(other(random), random.below(101) as u8),
                    some_hunks(random, 0),
                ),
                _ => (FileKind::Binary, vec![]),
            };
            DiffFile { kind, path, hunks }
        })
        .collect()
}

/// `file` as the reader should read it, its header as git writes it.
fn file_diff_of(file: &DiffFile) -> FileDiff {
    let path = &file.path;
    // git puts a tab after a name with a space in it, on the lines
    // that start `---` and `+++`.
    let named = |side: &str, name: &str| {
        let tab = if name.contains(' ') { "\t" } else { "" };
        format!("{side}{name}{tab}")
    };
    let has_hunks = !file.hunks.is_empty();
    let mut from = None;
    let mut binary = false;
    let header = match &file.kind {
        FileKind::Changed { mode } => {
            let mut header = format!("diff --git a/{path} b/{path}\n");
            if *mode {
                header.push_str("old mode 100644\nnew mode 100755\n");
            }
            if has_hunks {
                let mode = if *mode { "" } else { " 100644" };
                header.push_str(&format!(
                    "index 0123456..89abcde{mode}\n--- {}\n+++ {}\n",
                    named("a/", path),
                    named("b/", path)
                ));
            }
            header
        }
        FileKind::New => {
            let mut header = format!(
                "diff --git a/{path} b/{path}\nnew file mode 100644\nindex 0000000..89abcde\n"
            );
            if has_hunks {
                header.push_str(&format!("--- /dev/null\n+++ {}\n", named("b/", path)));
            }
            header
        }
        FileKind::Deleted => format!(
            "diff --git a/{path} b/{path}\ndeleted file mode 100644\nindex 0123456..0000000\n--- {}\n+++ /dev/null\n",
            named("a/", path)
        ),
        FileKind::Renamed(was, score) | FileKind::Copied(was, score) => {
            let how = if matches!(file.kind, FileKind::Renamed(..)) {
                "rename"
            } else {
                "copy"
            };
            from = Some(was.clone());
            let mut header = format!(
                "diff --git a/{was} b/{path}\nsimilarity index {score}%\n{how} from {was}\n{how} to {path}\n"
            );
            if has_hunks {
                header.push_str(&format!(
                    "index 0123456..89abcde 100644\n--- {}\n+++ {}\n",
                    named("a/", was),
                    named("b/", path)
                ));
            }
            header
        }
        FileKind::Binary => {
            binary = true;
            format!(
                "diff --git a/{path} b/{path}\nindex 0123456..89abcde 100644\nBinary files a/{path} and b/{path} differ\n"
            )
        }
    };
    FileDiff {
        path: path.clone(),
        from,
        header,
        hunks: file.hunks.clone(),
        binary,
        binary_review: 0,
        untracked: false,
    }
}

fn print_diff(files: &[DiffFile]) -> Vec<u8> {
    files
        .iter()
        .flat_map(|file| printed(&file_diff_of(file)))
        .collect()
}

#[test]
fn a_diff_made_from_a_model_is_read_as_the_model() {
    holds("diff", diff_files, print_diff, |files, bytes| {
        let wanted: Vec<FileDiff> = files.iter().map(file_diff_of).collect();
        same(&FileDiff::parse(bytes), &wanted)
    });
}

#[test]
fn a_diff_damaged_where_fields_meet_is_read_without_a_panic() {
    survives(
        "diff damaged",
        |random| {
            let mut files = diff_files(random);
            files.truncate(2);
            print_diff(&files)
        },
        b"\n ,",
        |bytes| {
            for file in FileDiff::parse(bytes) {
                for hunk in 0..=file.hunks.len() {
                    let _ = file.patch(hunk);
                    let lines = file.hunks.get(hunk).map_or(0, |hunk| hunk.lines.len());
                    let all: Vec<usize> = (0..lines).collect();
                    let _ = file.patch_of_lines(hunk, &all, crate::diff::Direction::Reverse);
                }
            }
        },
    );
}

// `git blame --porcelain`

#[derive(Clone, Debug)]
struct BlamedCommit {
    id: String,
    author: Vec<u8>,
    time: i64,
    summary: Vec<u8>,
    /// What else git says of it: a `previous`, or `boundary`.
    previous: Option<String>,
}

#[derive(Clone, Debug)]
struct BlameRecord {
    commit: BlamedCommit,
    was: u32,
    text: Vec<u8>,
    group: Option<u32>,
}

fn blame_records(random: &mut Random) -> Vec<BlameRecord> {
    let commits: Vec<BlamedCommit> = (0..=random.below(3))
        .map(|at| {
            // Only one can be the text not yet committed.
            let commit = if at == 0 && random.one_in(4) {
                "0".repeat(40)
            } else {
                id(random)
            };
            BlamedCommit {
                id: commit,
                author: joined(random, WORDS, 3),
                time: random.below(2_000_000_000) as i64,
                summary: if random.one_in(5) {
                    Vec::new()
                } else {
                    joined(random, WORDS, 4)
                },
                previous: random.one_in(3).then(|| id(random)),
            }
        })
        .collect();
    (0..random.below(8))
        .map(|_| BlameRecord {
            commit: commits[random.below(commits.len())].clone(),
            was: random.below(500) as u32 + 1,
            text: raw_line(random),
            group: random.one_in(2).then(|| random.below(4) as u32 + 1),
        })
        .collect()
}

fn print_blame(records: &[BlameRecord]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut said: Vec<&str> = Vec::new();
    for (at, record) in records.iter().enumerate() {
        let commit = &record.commit;
        let group = record
            .group
            .map(|count| format!(" {count}"))
            .unwrap_or_default();
        out.extend_from_slice(
            format!("{} {} {}{group}\n", commit.id, record.was, at + 1).as_bytes(),
        );
        if !said.contains(&commit.id.as_str()) {
            said.push(&commit.id);
            for (key, value) in [
                ("author", commit.author.as_slice()),
                ("author-mail", b"<ada@example.com>"),
                ("author-time", commit.time.to_string().as_bytes()),
                ("author-tz", b"+0100"),
                ("committer", b"Someone Else"),
                ("committer-time", b"1"),
                ("committer-tz", b"-0000"),
                ("summary", commit.summary.as_slice()),
            ] {
                out.extend_from_slice(key.as_bytes());
                out.push(b' ');
                out.extend_from_slice(value);
                out.push(b'\n');
            }
            match &commit.previous {
                Some(previous) => {
                    out.extend_from_slice(format!("previous {previous} old name.txt\n").as_bytes())
                }
                None => out.extend_from_slice(b"boundary\n"),
            }
        }
        out.extend_from_slice(b"filename a b.txt\n\t");
        out.extend_from_slice(&record.text);
        out.push(b'\n');
    }
    out
}

#[test]
fn a_blame_made_from_a_model_is_read_as_the_model() {
    holds("blame", blame_records, print_blame, |records, bytes| {
        let wanted: Vec<BlameLine> = records
            .iter()
            .enumerate()
            .map(|(at, record)| BlameLine {
                line: at as u64,
                commit: record.commit.id.clone(),
                committed: record.commit.id.bytes().any(|digit| digit != b'0'),
                author: lossy(&record.commit.author),
                time: record.commit.time,
                summary: lossy(&record.commit.summary),
            })
            .collect();
        same(&blame_lines(bytes), &wanted)
    });
}

#[test]
fn a_blame_damaged_where_fields_meet_is_read_without_a_panic() {
    survives(
        "blame damaged",
        |random| {
            let mut records = blame_records(random);
            records.truncate(3);
            print_blame(&records)
        },
        b"\n \t",
        |bytes| {
            let _ = blame_lines(bytes);
        },
    );
}

// A file git could not merge.

#[derive(Clone, Debug)]
enum Piece {
    /// A line that is not in a block, with its ending; or without one
    /// if it is the last.
    Text(Vec<u8>),
    Block {
        ours_label: String,
        ours: Vec<Vec<u8>>,
        base: Option<(String, Vec<Vec<u8>>)>,
        theirs: Vec<Vec<u8>>,
        theirs_label: String,
        ending: &'static str,
    },
}

/// Lines that look a little like markers and are not.
const CONFLICT_LINES: &[&[u8]] = &[
    b"a",
    b"",
    b"fn x() {",
    b"<<<<<<<<",
    b"=======x",
    b">>>>>>",
    b"|||||| x",
    b" <<<<<<< x",
    b"\t=======",
    b"\xc3\xa9",
    b"\xff",
];

fn conflict_lines(random: &mut Random, ending: &str) -> Vec<Vec<u8>> {
    (0..random.below(4))
        .map(|_| {
            let mut line = random.pick(CONFLICT_LINES).to_vec();
            line.extend_from_slice(ending.as_bytes());
            line
        })
        .collect()
}

fn pieces(random: &mut Random) -> Vec<Piece> {
    let labels = ["HEAD", "side", "", "feature/x y", "\u{e9}", " two", "a\tb"];
    (0..random.below(7))
        .map(|_| {
            let ending = if random.one_in(3) { "\r\n" } else { "\n" };
            if random.one_in(2) {
                return Piece::Text(conflict_lines(random, ending).concat());
            }
            let label = |random: &mut Random| labels[random.below(labels.len())].to_string();
            Piece::Block {
                ours_label: label(random),
                ours: conflict_lines(random, ending),
                base: random
                    .one_in(2)
                    .then(|| (label(random), conflict_lines(random, ending))),
                theirs: conflict_lines(random, ending),
                theirs_label: label(random),
                ending,
            }
        })
        .collect()
}

fn marker_line(mark: char, label: &str, ending: &str) -> String {
    let marks = mark.to_string().repeat(conflict::MARKER_SIZE);
    if label.is_empty() {
        format!("{marks}{ending}")
    } else {
        format!("{marks} {label}{ending}")
    }
}

/// The file, with block `settle` (if any) settled with `take`.
fn print_conflict(pieces: &[Piece], settle: Option<(usize, Take)>) -> Vec<u8> {
    let mut out = Vec::new();
    let mut index = 0;
    for piece in pieces {
        match piece {
            Piece::Text(text) => out.extend_from_slice(text),
            Piece::Block {
                ours_label,
                ours,
                base,
                theirs,
                theirs_label,
                ending,
            } => {
                match settle {
                    Some((at, take)) if at == index => {
                        let chosen: Vec<&Vec<u8>> = match take {
                            Take::Ours => ours.iter().collect(),
                            Take::Theirs => theirs.iter().collect(),
                            Take::Both => ours.iter().chain(theirs).collect(),
                            Take::Base => base.iter().flat_map(|(_, lines)| lines).collect(),
                        };
                        chosen
                            .into_iter()
                            .for_each(|line| out.extend_from_slice(line));
                    }
                    _ => {
                        out.extend_from_slice(marker_line('<', ours_label, ending).as_bytes());
                        ours.iter().for_each(|line| out.extend_from_slice(line));
                        if let Some((label, lines)) = base {
                            out.extend_from_slice(marker_line('|', label, ending).as_bytes());
                            lines.iter().for_each(|line| out.extend_from_slice(line));
                        }
                        out.extend_from_slice(marker_line('=', "", ending).as_bytes());
                        theirs.iter().for_each(|line| out.extend_from_slice(line));
                        out.extend_from_slice(marker_line('>', theirs_label, ending).as_bytes());
                    }
                }
                index += 1;
            }
        }
    }
    out
}

fn check_conflict(pieces: &[Piece], bytes: &[u8]) -> Result<(), String> {
    let texts = |lines: &[Vec<u8>]| lines.iter().map(|line| lossy(line)).collect::<Vec<_>>();
    let mut line = 0;
    let mut wanted = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Text(text) => line += text.iter().filter(|byte| **byte == b'\n').count(),
            Piece::Block {
                ours_label,
                ours,
                base,
                theirs,
                theirs_label,
                ..
            } => {
                let base_lines = base.as_ref().map_or(0, |(_, lines)| lines.len() + 1);
                let end_line = line + ours.len() + base_lines + theirs.len() + 2;
                wanted.push(conflict::Region {
                    key: String::new(),
                    start_line: line,
                    end_line,
                    ours_label: ours_label.clone(),
                    base_label: base.as_ref().map(|(label, _)| label.clone()),
                    theirs_label: theirs_label.clone(),
                    ours: texts(ours),
                    base: base.as_ref().map(|(_, lines)| texts(lines)),
                    theirs: texts(theirs),
                });
                line = end_line + 1;
            }
        }
    }
    let mut read = conflict::parse(bytes, conflict::MARKER_SIZE).regions;
    read.iter_mut().for_each(|region| region.key.clear());
    same(&read, &wanted)?;
    for index in 0..=wanted.len() {
        for take in [Take::Ours, Take::Theirs, Take::Both, Take::Base] {
            let settled = conflict::settle(bytes, conflict::MARKER_SIZE, index, take);
            let want = (index < wanted.len()
                && (take != Take::Base || wanted[index].base.is_some()))
            .then(|| print_conflict(pieces, Some((index, take))));
            if settled != want {
                return Err(format!(
                    "block {index} settled with {take:?}: {:?}, wanted {:?}",
                    settled.as_deref().map(shown),
                    want.as_deref().map(shown)
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn a_conflict_made_from_a_model_is_read_as_the_model() {
    holds(
        "conflict",
        pieces,
        |pieces| print_conflict(pieces, None),
        check_conflict,
    );
}

#[test]
fn a_conflict_damaged_where_lines_meet_is_read_without_a_panic() {
    survives(
        "conflict damaged",
        |random| {
            let mut made = pieces(random);
            made.truncate(3);
            print_conflict(&made, None)
        },
        b"\n\r ",
        |bytes| {
            let blocks = conflict::blocks(bytes, conflict::MARKER_SIZE);
            for index in 0..=blocks.len() {
                for take in [Take::Ours, Take::Theirs, Take::Both, Take::Base] {
                    let _ = conflict::settle(bytes, conflict::MARKER_SIZE, index, take);
                }
            }
        },
    );
}

// drift's own comparison of two texts.

const TEXT_LINES: &[&str] = &[
    "a\n",
    "b\n",
    "c\n",
    "a",
    "\n",
    "\u{e9}t\u{e9}\n",
    "fn x() {\n",
];

fn text(random: &mut Random) -> String {
    (0..random.below(8))
        .map(|_| TEXT_LINES[random.below(TEXT_LINES.len())])
        .collect()
}

#[test]
fn the_lines_that_changed_leave_the_same_lines_in_both_texts() {
    holds(
        "changed",
        |random| vec![text(random), text(random)],
        |texts| texts.join("\0").into_bytes(),
        |texts, _| {
            let (old, new) = match texts {
                [old, new] => (old.as_str(), new.as_str()),
                _ => return Ok(()),
            };
            let old_lines: Vec<&str> = old.split_inclusive('\n').collect();
            let new_lines: Vec<&str> = new.split_inclusive('\n').collect();
            let runs = changed(old, new);
            let (mut old_kept, mut new_kept): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
            let (mut old_at, mut new_at) = (0, 0);
            for run in &runs {
                let (line, old_line) = (run.line as usize, run.old_line as usize);
                let (count, old_count) = (run.count as usize, run.old_count as usize);
                if line < new_at || old_line < old_at {
                    return Err(format!("runs out of order: {runs:?}"));
                }
                let kind = match (old_count, count) {
                    (0, 0) => return Err(format!("an empty run: {runs:?}")),
                    (0, _) => ChangedKind::Added,
                    (_, 0) => ChangedKind::Removed,
                    _ => ChangedKind::Modified,
                };
                if kind != run.kind {
                    return Err(format!("{run:?} is not {kind:?}"));
                }
                old_kept.extend(old_lines.get(old_at..old_line).ok_or("past the old text")?);
                new_kept.extend(new_lines.get(new_at..line).ok_or("past the new text")?);
                (old_at, new_at) = (old_line + old_count, line + count);
            }
            old_kept.extend(old_lines.get(old_at..).ok_or("past the old text")?);
            new_kept.extend(new_lines.get(new_at..).ok_or("past the new text")?);
            if old_kept != new_kept {
                return Err(format!("{runs:?} leaves {old_kept:?} and {new_kept:?}"));
            }
            // And within one line, a word at a time.
            let (old, new) = (old.replace('\n', " "), new.replace('\n', " "));
            let (gone, come) = within(&old, &new);
            let kept = |text: &str, ranges: &[std::ops::Range<usize>]| -> Result<String, String> {
                let mut kept = String::new();
                let mut at = 0;
                for range in ranges {
                    if range.start < at || range.end <= range.start {
                        return Err(format!("{ranges:?} out of order"));
                    }
                    kept.push_str(text.get(at..range.start).ok_or("not on a character")?);
                    at = range.end;
                }
                kept.push_str(text.get(at..).ok_or("not on a character")?);
                Ok(kept)
            };
            let (old_kept, new_kept) = (kept(&old, &gone)?, kept(&new, &come)?);
            if old_kept != new_kept {
                return Err(format!("within leaves {old_kept:?} and {new_kept:?}"));
            }
            Ok(())
        },
    );
}
