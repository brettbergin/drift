//! A file's changes as git shows them: read into hunks and lines, and
//! written back as a patch of one hunk, or of some of its lines.

mod common;

use common::{Fixture, twenty, with_line};
use drift_git::{Direction, FileDiff, LineKind, Side};

const PATCH: &str = "\
diff --git a/src/a.txt b/src/a.txt
index 1111111..2222222 100644
--- a/src/a.txt
+++ b/src/a.txt
@@ -1,4 +1,5 @@
 one
-two
+2
+2 and a half
 three
 four
@@ -10,3 +11,2 @@ fn section() {
 ten
-eleven
 twelve
";

fn kinds(lines: &[drift_git::Line]) -> String {
    lines
        .iter()
        .map(|line| match line.kind {
            LineKind::Context => ' ',
            LineKind::Added => '+',
            LineKind::Removed => '-',
        })
        .collect()
}

#[test]
fn a_patch_is_read_into_its_hunks_and_their_lines() {
    let files = FileDiff::parse(PATCH.as_bytes());
    assert_eq!(files.len(), 1);
    let diff = &files[0];
    assert_eq!(diff.path, "src/a.txt");
    assert_eq!(diff.from, None);
    assert!(!diff.binary && !diff.untracked);
    assert_eq!(
        diff.header,
        "diff --git a/src/a.txt b/src/a.txt\nindex 1111111..2222222 100644\n--- a/src/a.txt\n+++ b/src/a.txt\n"
    );
    assert_eq!(diff.hunks.len(), 2);
    let first = &diff.hunks[0];
    assert_eq!(
        (
            first.old_start,
            first.old_count,
            first.new_start,
            first.new_count
        ),
        (1, 4, 1, 5)
    );
    assert_eq!(first.section, "");
    assert_eq!(kinds(&first.lines), " -++  ");
    assert_eq!(first.lines[1].text, "two");
    assert_eq!(first.lines[3].text, "2 and a half");
    let second = &diff.hunks[1];
    assert_eq!(
        (
            second.old_start,
            second.old_count,
            second.new_start,
            second.new_count
        ),
        (10, 3, 11, 2)
    );
    assert_eq!(second.section, "fn section() {");
    assert_eq!(kinds(&second.lines), " - ");
}

#[test]
fn a_hunk_with_one_line_on_a_side_leaves_the_count_out_and_it_is_one() {
    let patch =
        "diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -3 +3 @@\n-old\n+new\n@@ -9,0 +10 @@\n+added\n";
    let diff = &FileDiff::parse(patch.as_bytes())[0];
    let counts: Vec<(u32, u32, u32, u32)> = diff
        .hunks
        .iter()
        .map(|hunk| {
            (
                hunk.old_start,
                hunk.old_count,
                hunk.new_start,
                hunk.new_count,
            )
        })
        .collect();
    assert_eq!(counts, vec![(3, 1, 3, 1), (9, 0, 10, 1)]);
}

#[test]
fn a_last_line_with_no_line_ending_is_marked_and_is_not_a_line_of_its_own() {
    let patch = "diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1,2 +1,2 @@\n one\n-two\n\\ No newline at end of file\n+two\n";
    let diff = &FileDiff::parse(patch.as_bytes())[0];
    let lines = &diff.hunks[0].lines;
    assert_eq!(kinds(lines), " -+");
    assert_eq!(
        lines.iter().map(|line| line.no_newline).collect::<Vec<_>>(),
        vec![false, true, false]
    );
}

#[test]
fn several_files_in_one_patch_are_each_their_own() {
    let patch = format!(
        "{PATCH}diff --git a/old name.txt b/new name.txt\nsimilarity index 90%\nrename from old name.txt\nrename to new name.txt\nindex 3333333..4444444 100644\n--- a/old name.txt\n+++ b/new name.txt\n@@ -1 +1 @@\n-x\n+y\n"
    );
    let files = FileDiff::parse(patch.as_bytes());
    assert_eq!(
        files
            .iter()
            .map(|file| file.path.as_str())
            .collect::<Vec<_>>(),
        vec!["src/a.txt", "new name.txt"]
    );
    assert_eq!(files[1].from.as_deref(), Some("old name.txt"));
    assert_eq!(files[1].hunks.len(), 1);
    assert_eq!(
        files[0].hunks.len(),
        2,
        "the first file's hunks stop where the second file starts"
    );
}

#[test]
fn a_file_that_is_not_text_has_no_hunks_and_says_so() {
    let patch = "diff --git a/pic.png b/pic.png\nindex 1111111..2222222 100644\nBinary files a/pic.png and b/pic.png differ\n";
    let diff = &FileDiff::parse(patch.as_bytes())[0];
    assert_eq!(diff.path, "pic.png");
    assert!(diff.binary);
    assert!(diff.hunks.is_empty());
}

#[test]
fn nothing_is_no_files() {
    assert!(FileDiff::parse(b"").is_empty());
}

#[test]
fn one_hunks_patch_is_the_files_header_and_that_hunk_alone() {
    let diff = &FileDiff::parse(PATCH.as_bytes())[0];
    let patch = String::from_utf8(diff.patch(1).expect("there is a second hunk")).unwrap();
    assert_eq!(
        patch,
        "diff --git a/src/a.txt b/src/a.txt\nindex 1111111..2222222 100644\n--- a/src/a.txt\n+++ b/src/a.txt\n@@ -10,3 +11,2 @@ fn section() {\n ten\n-eleven\n twelve\n"
    );
    assert_eq!(diff.patch(2), None, "there is no third");
}

#[test]
fn some_lines_of_a_hunk_make_a_patch_that_leaves_the_rest_as_it_is() {
    let diff = &FileDiff::parse(PATCH.as_bytes())[0];
    let header = "diff --git a/src/a.txt b/src/a.txt\nindex 1111111..2222222 100644\n--- a/src/a.txt\n+++ b/src/a.txt\n";
    // The first hunk is ` one`, `-two`, `+2`, `+2 and a half`, ` three`,
    // ` four`. Taking only the last added line, to be put on what has
    // none of the changes: `two` is still there, and `2` is not added.
    let forward =
        String::from_utf8(diff.patch_of_lines(0, &[3], Direction::Forward).unwrap()).unwrap();
    assert_eq!(
        forward,
        format!("{header}@@ -1,4 +1,5 @@\n one\n two\n+2 and a half\n three\n four\n")
    );
    // The same line, to be taken back off what has all of the changes:
    // `two` is already gone, and `2` is already there.
    let reverse =
        String::from_utf8(diff.patch_of_lines(0, &[3], Direction::Reverse).unwrap()).unwrap();
    assert_eq!(
        reverse,
        format!("{header}@@ -1,4 +1,5 @@\n one\n 2\n+2 and a half\n three\n four\n")
    );
    // Taking a removal and its replacement together.
    let both =
        String::from_utf8(diff.patch_of_lines(0, &[1, 2], Direction::Forward).unwrap()).unwrap();
    assert_eq!(
        both,
        format!("{header}@@ -1,4 +1,4 @@\n one\n-two\n+2\n three\n four\n")
    );
}

#[test]
fn lines_that_are_not_changes_or_not_there_make_no_patch() {
    let diff = &FileDiff::parse(PATCH.as_bytes())[0];
    assert_eq!(
        diff.patch_of_lines(0, &[0], Direction::Forward),
        None,
        "a line that did not change"
    );
    assert_eq!(
        diff.patch_of_lines(0, &[], Direction::Forward),
        None,
        "no lines"
    );
    assert_eq!(
        diff.patch_of_lines(0, &[99], Direction::Forward),
        None,
        "a line that is not there"
    );
    assert_eq!(
        diff.patch_of_lines(7, &[1], Direction::Forward),
        None,
        "a hunk that is not there"
    );
}

// Against a real repository.

fn changed_in_two_places() -> Fixture {
    let fixture = Fixture::new();
    fixture.write("f.txt", &twenty());
    fixture.commit("first");
    fixture.write(
        "f.txt",
        &with_line(&with_line(&twenty(), 2, "line two"), 18, "line eighteen"),
    );
    fixture
}

#[test]
fn what_has_changed_and_is_not_staged_is_read_from_git() {
    let fixture = changed_in_two_places();
    let diff = fixture.repo().diff("f.txt", Side::Worktree).unwrap();
    assert_eq!(diff.path, "f.txt");
    assert_eq!(diff.hunks.len(), 2);
    assert_eq!(kinds(&diff.hunks[0].lines), " -+   ");
    assert_eq!(diff.hunks[0].lines[1].text, "line 2");
    assert_eq!(diff.hunks[0].lines[2].text, "line two");
    assert_eq!((diff.hunks[0].old_start, diff.hunks[0].old_count), (1, 5));
    assert_eq!(kinds(&diff.hunks[1].lines), "   -+  ");
    assert_eq!((diff.hunks[1].old_start, diff.hunks[1].new_start), (15, 15));
    // Nothing is staged, so the other side is empty.
    let staged = fixture.repo().diff("f.txt", Side::Index).unwrap();
    assert!(staged.hunks.is_empty());
}

#[test]
fn what_is_staged_is_the_other_side() {
    let fixture = changed_in_two_places();
    fixture.git(&["add", "f.txt"]);
    fixture.write("f.txt", &with_line(&fixture.read("f.txt"), 10, "line ten"));
    let repo = fixture.repo();
    let staged = repo.diff("f.txt", Side::Index).unwrap();
    assert_eq!(staged.hunks.len(), 2);
    let left = repo.diff("f.txt", Side::Worktree).unwrap();
    assert_eq!(left.hunks.len(), 1);
    assert_eq!(
        left.hunks[0]
            .lines
            .iter()
            .find(|line| line.kind == LineKind::Added)
            .unwrap()
            .text,
        "line ten"
    );
}

#[test]
fn a_file_git_does_not_know_yet_is_all_new_lines() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "one\n");
    fixture.commit("first");
    fixture.write("new.txt", "first\nsecond\n");
    let diff = fixture.repo().diff("new.txt", Side::Worktree).unwrap();
    assert!(diff.untracked);
    assert_eq!(diff.hunks.len(), 1);
    assert_eq!(kinds(&diff.hunks[0].lines), "++");
    assert_eq!((diff.hunks[0].new_start, diff.hunks[0].new_count), (1, 2));
    assert_eq!(diff.hunks[0].lines[1].text, "second");
}

#[test]
fn a_file_with_no_changes_has_no_hunks() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "one\n");
    fixture.commit("first");
    let diff = fixture.repo().diff("a.txt", Side::Worktree).unwrap();
    assert_eq!(diff.path, "a.txt");
    assert!(diff.hunks.is_empty() && !diff.binary && !diff.untracked);
}

#[test]
fn a_blob_is_what_the_index_or_a_commit_holds_of_a_file() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "committed\n");
    fixture.commit("first");
    fixture.write("a.txt", "staged\n");
    fixture.git(&["add", "a.txt"]);
    fixture.write("a.txt", "in the folder\n");
    let repo = fixture.repo();
    assert_eq!(repo.blob(":a.txt").unwrap(), b"staged\n");
    assert_eq!(repo.blob("HEAD:a.txt").unwrap(), b"committed\n");
    assert!(repo.blob(":no-such-file.txt").is_err());
}

// The changes inside a line.

/// The stretches of each changed line of `diff`'s first hunk that are
/// marked as changed within it, as the text they cover.
fn marked(diff: &FileDiff) -> Vec<(char, Vec<String>)> {
    diff.hunks[0]
        .lines
        .iter()
        .filter(|line| line.kind != LineKind::Context)
        .map(|line| {
            let sign = if line.kind == LineKind::Added {
                '+'
            } else {
                '-'
            };
            let texts = line
                .within
                .iter()
                .map(|(start, end)| line.text[*start..*end].to_string())
                .collect();
            (sign, texts)
        })
        .collect()
}

fn changed_from(old: &str, new: &str) -> FileDiff {
    let fixture = Fixture::new();
    fixture.write("f.txt", old);
    fixture.commit("first");
    fixture.write("f.txt", new);
    fixture.repo().diff("f.txt", Side::Worktree).unwrap()
}

#[test]
fn a_changed_line_says_which_words_of_it_changed() {
    let diff = changed_from("let x = 1;\nkept\n", "let x = 2;\nkept\n");
    assert_eq!(kinds(&diff.hunks[0].lines), "-+ ");
    assert_eq!(diff.hunks[0].lines[0].within, vec![(8, 9)], "in bytes");
    assert_eq!(
        marked(&diff),
        vec![('-', vec!["1".to_string()]), ('+', vec!["2".to_string()])]
    );
}

#[test]
fn lines_gone_and_come_are_paired_in_order_and_those_left_over_are_new_or_gone_whole() {
    let diff = changed_from(
        "a one b\na two b\nkept\n",
        "a ONE b\na TWO b\na three b\nkept\n",
    );
    assert_eq!(kinds(&diff.hunks[0].lines), "--+++ ");
    assert_eq!(
        marked(&diff),
        vec![
            ('-', vec!["one".to_string()]),
            ('-', vec!["two".to_string()]),
            ('+', vec!["ONE".to_string()]),
            ('+', vec!["TWO".to_string()]),
            ('+', vec![]),
        ]
    );
}

#[test]
fn a_pair_with_nothing_in_common_has_nothing_marked_the_whole_line_is_the_change() {
    let diff = changed_from("alpha\nkept\n", "omega\nkept\n");
    assert_eq!(marked(&diff), vec![('-', vec![]), ('+', vec![])]);
}

#[test]
fn what_is_marked_is_counted_in_bytes_of_the_text_shown() {
    let diff = changed_from("café au lait\n", "café noir\n");
    assert_eq!(diff.hunks[0].lines[0].within, vec![(6, 13)]);
    assert_eq!(diff.hunks[0].lines[1].within, vec![(6, 10)]);
    assert_eq!(
        marked(&diff),
        vec![
            ('-', vec!["au lait".to_string()]),
            ('+', vec!["noir".to_string()])
        ]
    );
}

#[test]
fn what_is_staged_is_marked_within_its_lines_too() {
    let fixture = Fixture::new();
    fixture.write("f.txt", "let x = 1;\n");
    fixture.commit("first");
    fixture.write("f.txt", "let y = 1;\n");
    fixture.git(&["add", "f.txt"]);
    let staged = fixture.repo().diff("f.txt", Side::Index).unwrap();
    assert_eq!(
        marked(&staged),
        vec![('-', vec!["x".to_string()]), ('+', vec!["y".to_string()])]
    );
}

#[test]
fn lines_gone_and_come_are_paired_by_how_alike_they_are_not_by_where_they_are() {
    // The two lines changed places as well as changing a word each.
    let diff = changed_from(
        "let total = price * count;\nreturn render(view, total);\nkept\n",
        "return render(page, total);\nlet total = price * amount;\nkept\n",
    );
    assert_eq!(kinds(&diff.hunks[0].lines), "--++ ");
    assert_eq!(
        marked(&diff),
        vec![
            ('-', vec!["count".to_string()]),
            ('-', vec!["view".to_string()]),
            ('+', vec!["page".to_string()]),
            ('+', vec!["amount".to_string()]),
        ]
    );
}

#[test]
fn a_line_put_in_before_changed_lines_does_not_take_their_partner() {
    let diff = changed_from(
        "fn area(width: u32) -> u32 {\nkept\n",
        "// The area of a square.\nfn area(side: u32) -> u32 {\nkept\n",
    );
    assert_eq!(kinds(&diff.hunks[0].lines), "-++ ");
    assert_eq!(
        marked(&diff),
        vec![
            ('-', vec!["width".to_string()]),
            ('+', vec![]),
            ('+', vec!["side".to_string()]),
        ]
    );
}

#[test]
fn lines_as_alike_as_each_other_are_paired_in_order() {
    let diff = changed_from("x = 1\nx = 2\nkept\n", "x = 3\nx = 4\nkept\n");
    assert_eq!(
        marked(&diff),
        vec![
            ('-', vec!["1".to_string()]),
            ('-', vec!["2".to_string()]),
            ('+', vec!["3".to_string()]),
            ('+', vec!["4".to_string()]),
        ]
    );
}

// Windows has no file of such a name.
#[cfg(unix)]
#[test]
fn a_name_git_quotes_in_a_diff_is_read_as_the_name_it_is() {
    for name in ["say \"hi\".txt", "back\\slash.txt", "tab\there.txt"] {
        let fixture = Fixture::new();
        fixture.write(name, "one\n");
        fixture.commit("first");
        fixture.write(name, "two\n");
        let printed = fixture.git(&["diff"]);
        assert!(
            printed.contains("diff --git \"a/"),
            "git quotes it: {printed}"
        );
        let files = FileDiff::parse(printed.as_bytes());
        assert_eq!(files[0].path, name, "{printed}");
        let diff = fixture.repo().diff(name, Side::Worktree).unwrap();
        assert_eq!(diff.path, name);
        assert_eq!(diff.hunks.len(), 1);
    }
}

#[cfg(unix)]
#[test]
fn a_renamed_name_git_quotes_is_read_on_both_sides() {
    let fixture = Fixture::new();
    fixture.write("plain.txt", "one\ntwo\nthree\n");
    fixture.commit("first");
    fixture.git(&["mv", "plain.txt", "with \"quotes\".txt"]);
    let printed = fixture.git(&["diff", "--cached", "-M"]);
    let files = FileDiff::parse(printed.as_bytes());
    assert_eq!(files[0].path, "with \"quotes\".txt", "{printed}");
    assert_eq!(files[0].from.as_deref(), Some("plain.txt"));
}

#[test]
fn escapes_in_a_quoted_name_are_read_as_git_writes_them() {
    let patch = "diff --git \"a/caf\\303\\251 \\\"x\\\"\\t\\\\.txt\" \"b/caf\\303\\251 \\\"x\\\"\\t\\\\.txt\"\n\
                 new file mode 100644\n\
                 --- /dev/null\n\
                 +++ \"b/caf\\303\\251 \\\"x\\\"\\t\\\\.txt\"\n\
                 @@ -0,0 +1 @@\n\
                 +one\n";
    let files = FileDiff::parse(patch.as_bytes());
    assert_eq!(files[0].path, "caf\u{e9} \"x\"\t\\.txt");
}

/// `old.txt` committed and since staged as renamed to `new.txt`, with
/// its line 10 changed too if `edited`.
fn staged_rename(edited: bool) -> Fixture {
    let fixture = Fixture::new();
    fixture.write("old.txt", &twenty());
    fixture.commit("first");
    fixture.git(&["mv", "old.txt", "new.txt"]);
    if edited {
        fixture.write("new.txt", &with_line(&twenty(), 10, "line ten"));
        fixture.git(&["add", "new.txt"]);
    }
    fixture
}

#[test]
fn a_staged_rename_shows_where_it_came_from_and_no_lines_changed() {
    let fixture = staged_rename(false);
    let staged = fixture.repo().diff("new.txt", Side::Index).unwrap();
    assert_eq!(staged.path, "new.txt");
    assert_eq!(staged.from.as_deref(), Some("old.txt"));
    assert!(staged.hunks.is_empty(), "{:?}", staged.hunks);
}

#[test]
fn a_staged_rename_that_changed_shows_only_the_lines_that_changed() {
    let fixture = staged_rename(true);
    let staged = fixture.repo().diff("new.txt", Side::Index).unwrap();
    assert_eq!(staged.path, "new.txt");
    assert_eq!(staged.from.as_deref(), Some("old.txt"));
    assert_eq!(staged.hunks.len(), 1, "{:?}", staged.hunks);
    assert_eq!(kinds(&staged.hunks[0].lines), "   -+   ");
    assert_eq!(staged.hunks[0].lines[3].text, "line 10");
    assert_eq!(staged.hunks[0].lines[4].text, "line ten");
}
