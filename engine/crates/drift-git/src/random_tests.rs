//! What reads git's output must take anything: it is handed whatever
//! a program on the search path that is called `git` wrote.
//!
//! These tests hand each reader bytes made at random, and what git
//! really prints with some of it damaged at random, and ask that
//! nothing panics. They also make diffs at random, as git would print
//! them, and ask that each is read back as it was made, and that the
//! patches written from it are diffs that read back too.
//!
//! The randomness is seeded, so a failure is the same failure the next
//! time. It is not a fuzzer that learns from what it covers.

use crate::conflict::{self, Take};
use crate::diff::{Direction, FileDiff, Hunk, Line, LineKind};
use crate::log::{self, Commit, graph};
use crate::repo::blame_lines;
use crate::status::Status;

const SEEDS: [u64; 5] = [1, 2, 3, 0xDEAD_BEEF, 0x1234_5678_9ABC];

pub(crate) struct Random(pub(crate) u64);

impl Random {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub(crate) fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound.max(1) as u64) as usize
    }

    pub(crate) fn one_in(&mut self, chances: usize) -> bool {
        self.below(chances) == 0
    }

    pub(crate) fn pick<'a, T: ?Sized>(&mut self, from: &[&'a T]) -> &'a T {
        from[self.below(from.len())]
    }
}

/// The pieces that mean something to a reader here, and some that
/// should mean nothing: numbers too big to hold, bytes that are not
/// text, halves of characters.
const PIECES: &[&[u8]] = &[
    b"\0",
    b"\0",
    b"\n",
    b"\n",
    b" ",
    b" ",
    b"\t",
    b"\r",
    b"1 ",
    b"2 ",
    b"u ",
    b"? ",
    b"! ",
    b"# ",
    b"branch.oid ",
    b"branch.head ",
    b"branch.upstream ",
    b"branch.ab ",
    b"(initial)",
    b"(detached)",
    b"+",
    b"-",
    b"\\",
    b"@@ -",
    b" +",
    b" @@",
    b",",
    b"diff --git a/",
    b" b/",
    b"rename from ",
    b"rename to ",
    b"Binary files ",
    b"GIT binary patch",
    b"+++ b/",
    b"--- a/",
    b"\x1f",
    b"\x1f",
    b"\x1e",
    b", ",
    b"author ",
    b"author-time ",
    b"summary ",
    b"0000000000000000000000000000000000000000",
    b"0123456789abcdef0123456789abcdef01234567",
    // A blamed line's first line, numbered as no line is, and a line.
    b"0123456789abcdef0123456789abcdef01234567 0 0 1\n",
    b"0123456789abcdef0123456789abcdef01234567 7 7\n",
    b"\ta line\n",
    b"<<<<<<< ",
    b"<<<<<<<",
    b"|||||||",
    b"=======",
    b">>>>>>> ",
    b"\r\n",
    b"M.",
    b".M",
    b"UU",
    b"R.",
    b"N...",
    b"100644",
    b"R100",
    b"0",
    b"1",
    b"7",
    b"4294967295",
    b"4294967296",
    b"18446744073709551616",
    b"-1",
    b"a",
    b"x",
    b"x/y z",
    b"\xc3\xa9",
    b"\xe4\xb8\xad",
    b"\xf0\x9f\x98\x80",
    b"\xff",
    b"\xc3",
    b"\xe4\xb8",
];

fn noise(random: &mut Random, most: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    for _ in 0..random.below(most + 1) {
        bytes.extend_from_slice(random.pick(PIECES));
    }
    bytes
}

/// `real` with a few things done to it: bytes dropped, said twice,
/// changed, or pieces put in; and sometimes cut short.
fn damaged(random: &mut Random, real: &[u8]) -> Vec<u8> {
    let mut bytes = real.to_vec();
    for _ in 0..=random.below(4) {
        let at = random.below(bytes.len() + 1);
        match random.below(5) {
            0 if at < bytes.len() => {
                bytes.remove(at);
            }
            1 if at < bytes.len() => bytes.insert(at, bytes[at]),
            2 if at < bytes.len() => bytes[at] = (random.next() & 0xff) as u8,
            3 => bytes.truncate(at),
            _ => {
                let piece = random.pick(PIECES);
                bytes.splice(at..at, piece.iter().copied());
            }
        }
    }
    bytes
}

/// What `git status --porcelain=v2 --branch -z` prints: a branch, a
/// changed file, a renamed one with what it was, one in conflict, one
/// git does not know, one it ignores.
const STATUS: &[u8] = b"# branch.oid 0123456789abcdef0123456789abcdef01234567\0\
# branch.head main\0# branch.upstream origin/main\0# branch.ab +2 -1\0\
1 .M N... 100644 100644 100644 0123456789abcdef0123456789abcdef01234567 0123456789abcdef0123456789abcdef01234567 src/a b.txt\0\
2 R. N... 100644 100644 100644 0123456789abcdef0123456789abcdef01234567 0123456789abcdef0123456789abcdef01234567 R100 new name.txt\0old name.txt\0\
u UU N... 100644 100644 100644 100644 0123456789abcdef0123456789abcdef01234567 0123456789abcdef0123456789abcdef01234567 0123456789abcdef0123456789abcdef01234567 both.txt\0\
? new.txt\0! build/\0";

/// What `git diff` prints: a file with two hunks, one of them ending
/// a file that has no last line ending; a renamed file; a binary one.
const DIFF: &[u8] = b"diff --git a/a.txt b/a.txt\n\
index 0123456..89abcde 100644\n\
--- a/a.txt\n\
+++ b/a.txt\n\
@@ -1,4 +1,5 @@ fn first()\n \
one\n\
-two\n\
+2\n\
+2 and a half\n \
three\n \
four\n\
@@ -10 +11 @@\n\
-last\n\
\\ No newline at end of file\n\
+last, changed\n\
\\ No newline at end of file\n\
diff --git a/old name.txt b/new name.txt\n\
similarity index 90%\n\
rename from old name.txt\n\
rename to new name.txt\n\
index 0123456..89abcde 100644\n\
--- a/old name.txt\n\
+++ b/new name.txt\n\
@@ -1,2 +1,2 @@\n \
kept\n\
-was\n\
+is\n\
diff --git a/picture.png b/picture.png\n\
index 0123456..89abcde 100644\n\
Binary files a/picture.png and b/picture.png differ\n";

/// What a file git could not merge holds: two blocks, the second
/// with the lines both sides started from.
const CONFLICT: &[u8] = b"top\n<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> side\nmiddle\r\n\
<<<<<<< HEAD\r\na\r\n||||||| base\r\nwas\r\n=======\r\nb\r\n>>>>>>> side\r\nend";

/// What `git log` prints when told `log::FORMAT`: a merge, and one of
/// its parents.
const LOG: &[u8] = b"0123456789abcdef0123456789abcdef01234567\x1f\
89abcdef0123456789abcdef0123456789abcdef fedcba9876543210fedcba9876543210fedcba98\x1f\
Ada\x1fada@example.com\x1f1767323045\x1fHEAD -> main, origin/main\x1fMerge the side\x1e\n\
89abcdef0123456789abcdef0123456789abcdef\x1f\x1fAda\x1fada@example.com\x1f1767323045\x1f\x1ffirst\x1e\n";

/// What `git blame --porcelain` prints: two lines of one commit, then
/// one that is in no commit.
const BLAME: &[u8] = b"0123456789abcdef0123456789abcdef01234567 1 1 2\n\
author Ada\n\
author-mail <ada@example.com>\n\
author-time 1767323045\n\
author-tz +0000\n\
summary first\n\
filename a.txt\n\
\tone\n\
0123456789abcdef0123456789abcdef01234567 2 2\n\
\ttwo\n\
0000000000000000000000000000000000000000 3 3 1\n\
author Not Committed Yet\n\
author-time 1767323046\n\
summary Version of a.txt from a.txt\n\
\tthree\n";

/// Reads `bytes` as each thing git prints, and writes every patch
/// that can be written from what was read. Whatever `bytes` is, this
/// returns.
pub(crate) fn read_as_everything(random: &mut Random, bytes: &[u8]) {
    let _ = Status::parse(bytes);
    for file in FileDiff::parse(bytes) {
        // One past the last hunk too: there is none there to patch.
        for hunk in 0..=file.hunks.len() {
            let _ = file.patch(hunk);
            let lines = file.hunks.get(hunk).map_or(0, |hunk| hunk.lines.len());
            let chosen: Vec<usize> = (0..lines + 2).filter(|_| random.one_in(2)).collect();
            for direction in [Direction::Forward, Direction::Reverse] {
                let _ = file.patch_of_lines(hunk, &chosen, direction);
            }
        }
    }
    let commits = log::parse(bytes);
    assert_eq!(graph(&commits).len(), commits.len());
    let _ = blame_lines(bytes);
    let _ = FileDiff::of_new_file("a file", bytes);
    for size in [0, 1, 7, 9] {
        let blocks = conflict::blocks(bytes, size);
        assert_eq!(conflict::parse(bytes, size).regions.len(), blocks.len());
        for index in 0..=blocks.len() {
            for take in [Take::Ours, Take::Theirs, Take::Both, Take::Base] {
                let settled = conflict::settle(bytes, size, index, take);
                let Some(block) = blocks.get(index) else {
                    assert_eq!(settled, None);
                    continue;
                };
                if take == Take::Base && block.base.is_none() {
                    assert_eq!(settled, None);
                    continue;
                }
                // What is around the block is as it was.
                let settled = settled.expect("there is such a block");
                assert!(settled.starts_with(&bytes[..block.whole.start]));
                assert!(settled.ends_with(&bytes[block.whole.end..]));
            }
        }
    }
}

#[test]
fn bytes_at_random_are_read_without_a_panic() {
    for seed in SEEDS {
        let mut random = Random(seed);
        for _ in 0..4000 {
            let bytes = noise(&mut random, 40);
            read_as_everything(&mut random, &bytes);
        }
    }
}

#[test]
fn what_git_prints_with_some_of_it_damaged_is_read_without_a_panic() {
    for seed in SEEDS {
        let mut random = Random(seed);
        for _ in 0..1500 {
            for real in [STATUS, DIFF, LOG, BLAME, CONFLICT] {
                let bytes = damaged(&mut random, real);
                read_as_everything(&mut random, &bytes);
            }
        }
    }
}

#[test]
fn what_git_prints_is_read_for_what_it_says() {
    // The samples that get damaged are worth damaging only if, whole,
    // they are read as what they are.
    let status = Status::parse(STATUS).expect("a status");
    assert_eq!(status.head.branch.as_deref(), Some("main"));
    assert_eq!((status.head.ahead, status.head.behind), (2, 1));
    let paths: Vec<&str> = status
        .entries
        .iter()
        .map(|entry| entry.path.as_str())
        .collect();
    assert_eq!(
        paths,
        [
            "src/a b.txt",
            "new name.txt",
            "both.txt",
            "new.txt",
            "build/"
        ]
    );
    assert_eq!(status.entries[1].from.as_deref(), Some("old name.txt"));
    assert!(status.entries[2].conflicted);

    let files = FileDiff::parse(DIFF);
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["a.txt", "new name.txt", "picture.png"]);
    assert_eq!(files[0].hunks.len(), 2);
    assert_eq!(files[0].hunks[0].lines.len(), 6);
    assert_eq!(files[0].hunks[0].section, "fn first()");
    assert!(files[0].hunks[1].lines.iter().all(|line| line.no_newline));
    assert_eq!(files[1].from.as_deref(), Some("old name.txt"));
    assert!(files[2].binary);

    let commits = log::parse(LOG);
    let subjects: Vec<&str> = commits
        .iter()
        .map(|commit| commit.subject.as_str())
        .collect();
    assert_eq!(subjects, ["Merge the side", "first"]);
    assert_eq!(commits[0].parents.len(), 2);
    assert_eq!(commits[0].refs, ["HEAD -> main", "origin/main"]);

    let lines = blame_lines(BLAME);
    let committed: Vec<(u64, bool)> = lines
        .iter()
        .map(|line| (line.line, line.committed))
        .collect();
    assert_eq!(committed, [(0, true), (1, true), (2, false)]);
    assert_eq!(
        lines[1].summary, "first",
        "said once for the commit, and true of each of its lines"
    );

    let conflicts = conflict::parse(CONFLICT, conflict::MARKER_SIZE);
    assert_eq!(conflicts.regions.len(), 2);
    assert_eq!(conflicts.regions[1].base_label.as_deref(), Some("base"));
}

/// A log made at random, of commits that may name anything as a
/// parent: themselves, each other in a ring, a commit twice, commits
/// that are not there.
fn commits(random: &mut Random) -> Vec<Commit> {
    let names = ["a", "b", "c", "d", "e", "f", "not there"];
    (0..random.below(12))
        .map(|_| Commit {
            id: random.pick(&names[..6]).to_string(),
            parents: (0..random.below(4))
                .map(|_| random.pick(&names).to_string())
                .collect(),
            ..Commit::default()
        })
        .collect()
}

#[test]
fn a_log_that_makes_no_sense_is_laid_out_all_the_same() {
    for seed in SEEDS {
        let mut random = Random(seed);
        for _ in 0..4000 {
            let commits = commits(&mut random);
            let rows = graph(&commits);
            assert_eq!(rows.len(), commits.len());
            // No more lines than there are commits to wait for.
            let most = commits
                .iter()
                .map(|commit| commit.parents.len() + 1)
                .sum::<usize>();
            for (row, commit) in rows.iter().zip(&commits) {
                assert!(row.column <= most, "{commits:?}");
                // A line goes on down for each parent, two to the
                // same parent as one.
                assert!(row.forks.len() <= commit.parents.len(), "{commits:?}");
                assert_eq!(
                    row.forks.is_empty(),
                    commit.parents.is_empty(),
                    "{commits:?}"
                );
                assert!(
                    row.forks.windows(2).all(|pair| pair[0] < pair[1]),
                    "{commits:?}"
                );
                // It is drawn in the first of the lines that reach it,
                // and no line passes through where it is drawn.
                assert!(
                    row.joins.first().is_none_or(|first| *first == row.column),
                    "{commits:?}"
                );
                assert!(!row.through.contains(&row.column), "{commits:?}");
            }
        }
    }
}

/// A line of a file, made at random: any bytes but a line feed.
pub(crate) fn raw_line(random: &mut Random) -> Vec<u8> {
    const WORDS: &[&[u8]] = &[
        b"",
        b"a",
        b"let x = 1;",
        b"diff --git a/x b/x",
        b"@@ -1,2 +3,4 @@",
        b"-- a/x",
        b"++ b/x",
        b"\\ No newline at end of file",
        b" ",
        b"\t",
        b"+",
        b"-",
        b"\xc3\xa9t\xc3\xa9",
        b"\xff\xfe",
        b"rename from x",
    ];
    let mut line = Vec::new();
    for _ in 0..random.below(3) {
        line.extend_from_slice(random.pick(WORDS));
    }
    if random.one_in(6) {
        line.push(b'\r');
    }
    line
}

/// A hunk made at random, with the counts its lines come to.
pub(crate) fn hunk(random: &mut Random) -> Hunk {
    let lines: Vec<Line> = (0..=random.below(8))
        .map(|_| {
            let raw = raw_line(random);
            Line {
                kind: *random.pick(&[&LineKind::Context, &LineKind::Added, &LineKind::Removed]),
                text: String::from_utf8_lossy(raw.strip_suffix(b"\r").unwrap_or(&raw)).into_owned(),
                no_newline: random.one_in(8),
                within: Vec::new(),
                raw,
            }
        })
        .collect();
    let count = |not: LineKind| lines.iter().filter(|line| line.kind != not).count() as u32;
    Hunk {
        old_start: random.below(5000) as u32,
        old_count: count(LineKind::Added),
        new_start: random.below(5000) as u32,
        new_count: count(LineKind::Removed),
        section: random
            .pick(&["", "", "fn main() {", "class A:", "@@ again @@"])
            .to_string(),
        lines,
    }
}

/// A file's changes made at random.
fn file_diff(random: &mut Random) -> FileDiff {
    let path = random.pick(&["a.txt", "src/a b.txt", "d\u{e9}j\u{e0}/vu.rs", "x b/x", "a"]);
    FileDiff {
        path: path.to_string(),
        from: None,
        header: format!(
            "diff --git a/{path} b/{path}\nindex 0123456..89abcde 100644\n--- a/{path}\n+++ b/{path}\n"
        ),
        hunks: (0..=random.below(3)).map(|_| hunk(random)).collect(),
        binary: false,
        binary_review: 0,
        untracked: false,
    }
}

/// `count` lines from `start`, as git writes them at the top of a
/// hunk: one line is the line's number alone.
fn range(start: u32, count: u32) -> String {
    if count == 1 {
        start.to_string()
    } else {
        format!("{start},{count}")
    }
}

/// `file` as git would print it. Written here, apart from the code
/// that writes patches, so that one checks the other.
pub(crate) fn printed(file: &FileDiff) -> Vec<u8> {
    let mut patch = file.header.clone().into_bytes();
    for hunk in &file.hunks {
        let section = if hunk.section.is_empty() {
            String::new()
        } else {
            format!(" {}", hunk.section)
        };
        patch.extend_from_slice(
            format!(
                "@@ -{} +{} @@{section}\n",
                range(hunk.old_start, hunk.old_count),
                range(hunk.new_start, hunk.new_count)
            )
            .as_bytes(),
        );
        for line in &hunk.lines {
            patch.push(match line.kind {
                LineKind::Context => b' ',
                LineKind::Added => b'+',
                LineKind::Removed => b'-',
            });
            patch.extend_from_slice(&line.raw);
            patch.push(b'\n');
            if line.no_newline {
                patch.extend_from_slice(b"\\ No newline at end of file\n");
            }
        }
    }
    patch
}

#[test]
fn a_diff_made_at_random_is_read_back_as_it_was_made() {
    for seed in SEEDS {
        let mut random = Random(seed);
        for _ in 0..1500 {
            let files: Vec<FileDiff> = (0..=random.below(2))
                .map(|_| file_diff(&mut random))
                .collect();
            let patch: Vec<u8> = files.iter().flat_map(printed).collect();
            let read = FileDiff::parse(&patch);
            assert_eq!(read, files, "{}", String::from_utf8_lossy(&patch));
        }
    }
}

#[test]
fn what_changed_within_lines_is_marked_inside_each_line_and_leaves_the_rest_alone() {
    for seed in SEEDS {
        let mut random = Random(seed);
        for _ in 0..1500 {
            let made = file_diff(&mut random);
            let mut marked = made.clone();
            marked.mark_within();
            for (hunk, was) in marked.hunks.iter().zip(&made.hunks) {
                for (line, before) in hunk.lines.iter().zip(&was.lines) {
                    // Only the marks are new.
                    assert_eq!(
                        (line.kind, &line.text, &line.raw),
                        (before.kind, &before.text, &before.raw)
                    );
                    let mut end = 0;
                    for (start, stop) in &line.within {
                        assert!(
                            end <= *start && start < stop && *stop <= line.text.len(),
                            "{line:?}"
                        );
                        assert!(
                            line.text.is_char_boundary(*start) && line.text.is_char_boundary(*stop)
                        );
                        end = *stop;
                    }
                    assert!(
                        line.within.is_empty() || line.kind != LineKind::Context,
                        "{line:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_patch_written_for_a_hunk_is_that_hunk_and_no_other() {
    for seed in SEEDS {
        let mut random = Random(seed);
        for _ in 0..1500 {
            let file = file_diff(&mut random);
            for (index, hunk) in file.hunks.iter().enumerate() {
                let patch = file.patch(index).expect("there is such a hunk");
                let read = FileDiff::parse(&patch);
                assert_eq!(read.len(), 1);
                assert_eq!(read[0].header, file.header);
                assert_eq!(
                    read[0].hunks.as_slice(),
                    std::slice::from_ref(hunk),
                    "{}",
                    String::from_utf8_lossy(&patch)
                );
            }
        }
    }
}

#[test]
fn a_patch_written_for_some_lines_changes_those_lines_and_adds_up() {
    for seed in SEEDS {
        let mut random = Random(seed);
        for _ in 0..1500 {
            let file = file_diff(&mut random);
            for (index, hunk) in file.hunks.iter().enumerate() {
                let changes: Vec<usize> = (0..hunk.lines.len())
                    .filter(|line| hunk.lines[*line].kind != LineKind::Context)
                    .collect();
                if changes.is_empty() {
                    assert_eq!(
                        file.patch_of_lines(index, &changes, Direction::Forward),
                        None
                    );
                    continue;
                }
                // A line that is not a change, or that is not there,
                // makes no patch, whatever is chosen with it.
                let unchanged =
                    (0..hunk.lines.len()).find(|line| hunk.lines[*line].kind == LineKind::Context);
                for wrong in [unchanged, Some(hunk.lines.len())].into_iter().flatten() {
                    let mut with_it = changes.clone();
                    with_it.push(wrong);
                    for direction in [Direction::Forward, Direction::Reverse] {
                        assert_eq!(
                            file.patch_of_lines(index, &with_it, direction),
                            None,
                            "line {wrong}"
                        );
                    }
                }
                // Every change of the hunk is the hunk.
                assert_eq!(
                    file.patch_of_lines(index, &changes, Direction::Forward),
                    file.patch(index),
                    "all of its changes, going forward"
                );
                let chosen: Vec<usize> = changes
                    .iter()
                    .copied()
                    .filter(|_| random.one_in(2))
                    .collect();
                for direction in [Direction::Forward, Direction::Reverse] {
                    let Some(patch) = file.patch_of_lines(index, &chosen, direction) else {
                        assert!(chosen.is_empty(), "lines that are changes make a patch");
                        continue;
                    };
                    let read = FileDiff::parse(&patch);
                    assert_eq!(read.len(), 1);
                    let [written] = read[0].hunks.as_slice() else {
                        panic!("one hunk: {}", String::from_utf8_lossy(&patch));
                    };
                    // Its counts are what its lines come to: git
                    // refuses a patch whose counts are not.
                    let count = |not: LineKind| {
                        written.lines.iter().filter(|line| line.kind != not).count() as u32
                    };
                    assert_eq!(written.old_count, count(LineKind::Added));
                    assert_eq!(written.new_count, count(LineKind::Removed));
                    // What it changes is the lines chosen, each as it
                    // was, and in their order.
                    let made: Vec<(LineKind, &[u8])> = written
                        .lines
                        .iter()
                        .filter(|line| line.kind != LineKind::Context)
                        .map(|line| (line.kind, line.raw.as_slice()))
                        .collect();
                    let wanted: Vec<(LineKind, &[u8])> = chosen
                        .iter()
                        .map(|line| (hunk.lines[*line].kind, hunk.lines[*line].raw.as_slice()))
                        .collect();
                    // Beside those, only a line that has no line
                    // ending and is given one because lines now come
                    // after it: gone and come, the same text.
                    let unended = |raw: &[u8]| {
                        hunk.lines
                            .iter()
                            .any(|line| line.no_newline && line.raw == raw)
                    };
                    assert!(
                        is_chosen_and_endings(&made, &wanted, &unended),
                        "{direction:?}: {}",
                        String::from_utf8_lossy(&patch)
                    );
                }
            }
        }
    }
}

/// Whether the changes `made` are those `wanted`, in order, and beside
/// them only lines `unended` is true of, each gone and come again
/// with the same text.
fn is_chosen_and_endings(
    made: &[(LineKind, &[u8])],
    wanted: &[(LineKind, &[u8])],
    unended: &dyn Fn(&[u8]) -> bool,
) -> bool {
    let Some(first) = made.first() else {
        return wanted.is_empty();
    };
    if wanted.first() == Some(first) && is_chosen_and_endings(&made[1..], &wanted[1..], unended) {
        return true;
    }
    first.0 == LineKind::Removed
        && made.get(1) == Some(&(LineKind::Added, first.1))
        && unended(first.1)
        && is_chosen_and_endings(&made[2..], wanted, unended)
}
