//! drift's own comparison of two texts: which lines of the new one are
//! new or changed, and where lines of the old one have gone. It is what
//! the marks beside a file's lines are made from, for text that is in
//! no file yet.

// A list of one stretch is what is meant here, not a list of its
// numbers.
#![allow(clippy::single_range_in_vec_init)]

use drift_git::{Changed, ChangedKind, changed, within};

fn text(lines: &[&str]) -> String {
    lines.iter().map(|line| format!("{line}\n")).collect()
}

fn block(kind: ChangedKind, line: u64, count: u64, old_line: u64, old_count: u64) -> Changed {
    Changed {
        kind,
        line,
        count,
        old_line,
        old_count,
    }
}

#[test]
fn the_same_text_has_no_changes() {
    assert_eq!(changed("", ""), vec![]);
    assert_eq!(changed("one\ntwo\n", "one\ntwo\n"), vec![]);
}

#[test]
fn lines_put_in_are_added_where_they_are() {
    let old = text(&["one", "two", "three"]);
    let new = text(&["one", "a", "b", "two", "three"]);
    assert_eq!(
        changed(&old, &new),
        vec![block(ChangedKind::Added, 1, 2, 1, 0)]
    );
    // At the start, and at the end.
    assert_eq!(
        changed(&old, &text(&["zero", "one", "two", "three"])),
        vec![block(ChangedKind::Added, 0, 1, 0, 0)]
    );
    assert_eq!(
        changed(&old, &text(&["one", "two", "three", "four"])),
        vec![block(ChangedKind::Added, 3, 1, 3, 0)]
    );
}

#[test]
fn lines_taken_out_are_removed_before_the_line_that_follows_them() {
    let old = text(&["one", "two", "three", "four"]);
    assert_eq!(
        changed(&old, &text(&["one", "four"])),
        vec![block(ChangedKind::Removed, 1, 0, 1, 2)]
    );
    // The last lines of all: before the line after the last.
    assert_eq!(
        changed(&old, &text(&["one", "two"])),
        vec![block(ChangedKind::Removed, 2, 0, 2, 2)]
    );
    // Everything.
    assert_eq!(
        changed(&old, ""),
        vec![block(ChangedKind::Removed, 0, 0, 0, 4)]
    );
}

#[test]
fn lines_put_in_where_others_were_taken_out_are_modified() {
    let old = text(&["one", "two", "three"]);
    assert_eq!(
        changed(&old, &text(&["one", "2", "three"])),
        vec![block(ChangedKind::Modified, 1, 1, 1, 1)]
    );
    // More lines than there were, and fewer.
    assert_eq!(
        changed(&old, &text(&["one", "2", "2b", "three"])),
        vec![block(ChangedKind::Modified, 1, 2, 1, 1)]
    );
    assert_eq!(
        changed(&old, &text(&["1+2", "three"])),
        vec![block(ChangedKind::Modified, 0, 1, 0, 2)]
    );
}

#[test]
fn changes_apart_from_each_other_are_each_their_own() {
    let old = text(&["a", "b", "c", "d", "e", "f"]);
    let new = text(&["a", "B", "c", "d", "f", "g"]);
    assert_eq!(
        changed(&old, &new),
        vec![
            block(ChangedKind::Modified, 1, 1, 1, 1),
            block(ChangedKind::Removed, 4, 0, 4, 1),
            block(ChangedKind::Added, 5, 1, 6, 0),
        ]
    );
}

#[test]
fn a_last_line_that_gains_or_loses_its_ending_has_changed() {
    assert_eq!(
        changed("one\ntwo", "one\ntwo\n"),
        vec![block(ChangedKind::Modified, 1, 1, 1, 1)]
    );
    assert_eq!(
        changed("one\ntwo\n", "one\ntwo"),
        vec![block(ChangedKind::Modified, 1, 1, 1, 1)]
    );
}

/// A sequence of numbers that looks random and is the same every time.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self, below: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % below
    }
}

#[test]
fn what_is_not_marked_changed_is_the_same_in_both_in_the_same_order() {
    let mut numbers = Numbers(7);
    for round in 0..300 {
        // Few distinct lines, so that the same line turns up in many
        // places, which is what makes comparing hard.
        let make = |numbers: &mut Numbers| -> Vec<String> {
            (0..numbers.next(14))
                .map(|_| format!("line {}", numbers.next(5)))
                .collect()
        };
        let (old, new) = (make(&mut numbers), make(&mut numbers));
        let blocks = changed(
            &old.iter()
                .map(|line| format!("{line}\n"))
                .collect::<String>(),
            &new.iter()
                .map(|line| format!("{line}\n"))
                .collect::<String>(),
        );
        let mut kept_old = vec![true; old.len()];
        let mut kept_new = vec![true; new.len()];
        let mut last = (0, 0);
        for block in &blocks {
            assert!(
                block.line >= last.0 && block.old_line >= last.1,
                "round {round}: blocks in order: {blocks:?}"
            );
            last = (block.line + block.count, block.old_line + block.old_count);
            for line in block.line..block.line + block.count {
                kept_new[usize::try_from(line).unwrap()] = false;
            }
            for line in block.old_line..block.old_line + block.old_count {
                kept_old[usize::try_from(line).unwrap()] = false;
            }
            match block.kind {
                ChangedKind::Added => assert!(block.count > 0 && block.old_count == 0, "{block:?}"),
                ChangedKind::Removed => {
                    assert!(block.count == 0 && block.old_count > 0, "{block:?}")
                }
                ChangedKind::Modified => {
                    assert!(block.count > 0 && block.old_count > 0, "{block:?}")
                }
            }
        }
        let same_old: Vec<&String> = old
            .iter()
            .zip(&kept_old)
            .filter(|(_, kept)| **kept)
            .map(|(line, _)| line)
            .collect();
        let same_new: Vec<&String> = new
            .iter()
            .zip(&kept_new)
            .filter(|(_, kept)| **kept)
            .map(|(line, _)| line)
            .collect();
        assert_eq!(
            same_old, same_new,
            "round {round}: {old:?} -> {new:?} gave {blocks:?}"
        );
    }
}

#[test]
fn no_more_is_marked_than_has_to_be() {
    // One line put into a text full of lines like it.
    let old = text(&["x", "x", "x", "y", "x", "x"]);
    let new = text(&["x", "x", "x", "y", "x", "z", "x"]);
    let blocks = changed(&old, &new);
    assert_eq!(
        blocks
            .iter()
            .map(|block| block.count + block.old_count)
            .sum::<u64>(),
        1,
        "{blocks:?}"
    );
}

#[test]
fn two_large_texts_with_nothing_in_common_are_compared_at_once() {
    let old: String = (0..40_000).map(|n| format!("old line {n}\n")).collect();
    let new: String = (0..40_000).map(|n| format!("new line {n}\n")).collect();
    let began = std::time::Instant::now();
    let blocks = changed(&old, &new);
    assert!(began.elapsed().as_secs() < 5, "took {:?}", began.elapsed());
    assert_eq!(
        blocks,
        vec![block(ChangedKind::Modified, 0, 40_000, 0, 40_000)]
    );
}

#[test]
fn texts_with_very_many_changes_are_one_change_from_the_first_difference_to_the_last() {
    // Six thousand lines of which every other one differs, between
    // ten lines at each end that do not: too far apart to be worth
    // finding the fewest changes for.
    let ends: String = (0..10).map(|n| format!("the same {n}\n")).collect();
    let middle = |word: &str| -> String {
        (0..6000)
            .map(|n| {
                if n % 2 == 0 {
                    format!("shared {n}\n")
                } else {
                    format!("{word} {n}\n")
                }
            })
            .collect()
    };
    let old = format!("{ends}{}{ends}", middle("old"));
    let new = format!("{ends}{}{ends}", middle("new"));
    let began = std::time::Instant::now();
    let blocks = changed(&old, &new);
    assert!(began.elapsed().as_secs() < 5, "took {:?}", began.elapsed());
    // From the first line that differs to the last, and not the ends
    // that are the same.
    assert_eq!(
        blocks,
        vec![block(ChangedKind::Modified, 11, 5999, 11, 5999)]
    );
}

#[test]
fn a_large_text_with_one_line_changed_marks_that_line() {
    let old: String = (0..200_000).map(|n| format!("line {n}\n")).collect();
    let new = old.replacen("line 150000\n", "line one hundred and fifty thousand\n", 1);
    let began = std::time::Instant::now();
    assert_eq!(
        changed(&old, &new),
        vec![block(ChangedKind::Modified, 150_000, 1, 150_000, 1)]
    );
    assert!(began.elapsed().as_secs() < 5, "took {:?}", began.elapsed());
}

// Within a line.

#[test]
fn within_a_line_the_words_that_differ_are_picked_out() {
    let (old, new) = within("let total = 1", "let sum = 1");
    assert_eq!(old, vec![4..9]);
    assert_eq!(new, vec![4..7]);
    // A word put in: nothing of the old line is picked out.
    let (old, new) = within("print(a)", "print(a, b)");
    assert_eq!(old, vec![]);
    assert_eq!(new, vec![7..10]);
}

#[test]
fn a_name_with_underscores_in_it_is_one_word() {
    let (old, new) = within("let total_count = 1", "let total_sum = 1");
    assert_eq!(old, vec![4..15]);
    assert_eq!(new, vec![4..13]);
}

#[test]
fn lines_that_are_the_same_or_share_nothing_have_nothing_or_everything_picked_out() {
    assert_eq!(within("same", "same"), (vec![], vec![]));
    assert_eq!(within("alpha", "beta"), (vec![0..5], vec![0..4]));
    assert_eq!(within("", "new"), (vec![], vec![0..3]));
}

#[test]
fn what_is_picked_out_never_splits_a_character() {
    let (old, new) = within("caf\u{e9} one", "caf\u{e8} one");
    assert_eq!(old, vec![0..5]);
    assert_eq!(new, vec![0..5]);
    assert!("caf\u{e9} one".is_char_boundary(old[0].end));
}
