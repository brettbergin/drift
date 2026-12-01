//! drift's own comparison of two texts: which lines of the new one are
//! new or changed, and where lines of the old one have gone; and within
//! a pair of lines, which words.
//!
//! git compares files. This compares what is in an editor, which is in
//! no file yet, against what git has, without running git on every
//! key. It finds the fewest lines that have to be called changed
//! (Myers' method), and gives up looking for the fewest when there are
//! very many: then everything between the first and last difference is
//! called changed, which is true if not as fine as it could be.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::ops::Range;

use serde::Serialize;

/// What a run of lines is, against the old text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangedKind {
    /// New lines, where there were none.
    Added,
    /// Lines in place of other lines.
    Modified,
    /// Lines that are gone, with nothing in their place.
    Removed,
}

/// A run of lines that differs between two texts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Changed {
    /// What it is.
    pub kind: ChangedKind,
    /// The first of its lines in the new text, from 0. For lines that
    /// were removed, the line they were before: one past the last line
    /// if they were at the end.
    pub line: u64,
    /// How many lines of the new text it is. None for a removal.
    pub count: u64,
    /// The first line of the old text it stands in place of, from 0.
    pub old_line: u64,
    /// How many lines of the old text it stands in place of. None for
    /// an addition.
    pub old_count: u64,
}

/// A stretch of each of two sequences that is not the same in both.
#[derive(Debug, PartialEq, Eq)]
struct Block {
    old: Range<usize>,
    new: Range<usize>,
}

/// How far apart two sequences may be before the fewest changes are no
/// longer looked for: the work, and the memory, go as its square.
const FAR: usize = 1000;

/// The stretches where `old` and `new` differ, in order, the same
/// everywhere between them.
fn blocks<T: Eq + Hash>(old: &[T], new: &[T]) -> Vec<Block> {
    // What is the same at both ends is the same.
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let end = old[start..]
        .iter()
        .rev()
        .zip(new[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (a, b) = (&old[start..old.len() - end], &new[start..new.len() - end]);
    if a.is_empty() && b.is_empty() {
        return Vec::new();
    }
    let whole = || {
        vec![Block {
            old: start..start + a.len(),
            new: start..start + b.len(),
        }]
    };
    // One side has nothing left, or the two share nothing: it is all
    // one change.
    let had: HashSet<&T> = a.iter().collect();
    if a.is_empty() || b.is_empty() || !b.iter().any(|item| had.contains(item)) {
        return whole();
    }
    let Some(same) = matches(a, b) else {
        return whole();
    };
    // Between each pair that is the same and the next is a change, if
    // anything is there.
    let mut found = Vec::new();
    let mut from = (0, 0);
    for (x, y) in same.into_iter().chain([(a.len(), b.len())]) {
        if x > from.0 || y > from.1 {
            found.push(Block {
                old: start + from.0..start + x,
                new: start + from.1..start + y,
            });
        }
        from = (x + 1, y + 1);
    }
    found
}

/// The places where `a` and `b` are the same, as pairs in order, that
/// leave the fewest items of either out. None if the two are too far
/// apart to find it.
fn matches<T: Eq>(a: &[T], b: &[T]) -> Option<Vec<(usize, usize)>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let most = (a.len() + b.len()).min(FAR) as isize;
    // v[k] is how far along `a` the furthest path on diagonal k (x - y)
    // has got; each round's is kept, to walk back through.
    let at = |k: isize| (k + most + 1) as usize;
    let mut v = vec![0_isize; 2 * most as usize + 3];
    let mut rounds: Vec<Vec<isize>> = Vec::new();
    for d in 0..=most {
        rounds.push(v.clone());
        let mut k = -d;
        while k <= d {
            let mut x = if k == -d || (k != d && v[at(k - 1)] < v[at(k + 1)]) {
                v[at(k + 1)]
            } else {
                v[at(k - 1)] + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[at(k)] = x;
            if x >= n && y >= m {
                return Some(walk_back(&rounds, d, (n, m), most));
            }
            k += 2;
        }
    }
    None
}

/// From the end of the path found in round `d` back to its start,
/// gathering the places it went along a diagonal: where the two are
/// the same.
fn walk_back(
    rounds: &[Vec<isize>],
    d: isize,
    end: (isize, isize),
    most: isize,
) -> Vec<(usize, usize)> {
    let at = |k: isize| (k + most + 1) as usize;
    let mut same = Vec::new();
    let (mut x, mut y) = end;
    for d in (0..=d).rev() {
        let v = &rounds[d as usize];
        let k = x - y;
        let before = if k == -d || (k != d && v[at(k - 1)] < v[at(k + 1)]) {
            k + 1
        } else {
            k - 1
        };
        let (from_x, from_y) = if d == 0 {
            (0, 0)
        } else {
            (v[at(before)], v[at(before)] - before)
        };
        // Along the diagonal back to where this round's step landed.
        let landed = if d == 0 {
            (0, 0)
        } else if before == k + 1 {
            (from_x, from_y + 1)
        } else {
            (from_x + 1, from_y)
        };
        while x > landed.0 && y > landed.1 {
            x -= 1;
            y -= 1;
            same.push((x as usize, y as usize));
        }
        (x, y) = (from_x, from_y);
    }
    same.reverse();
    same
}

/// `text` a line at a time, each distinct line as a number of its own,
/// so that comparing two lines is comparing two numbers.
fn numbered<'a>(text: &'a str, numbers: &mut HashMap<&'a str, u32>) -> Vec<u32> {
    text.split_inclusive('\n')
        .map(|line| {
            let next = u32::try_from(numbers.len()).unwrap_or(u32::MAX);
            *numbers.entry(line).or_insert(next)
        })
        .collect()
}

/// The runs of lines that differ between `old` and `new`, in order. A
/// line is its text and its ending, so a last line that gains or loses
/// its ending has changed.
#[must_use]
pub fn changed(old: &str, new: &str) -> Vec<Changed> {
    let mut numbers = HashMap::new();
    let (old, new) = (numbered(old, &mut numbers), numbered(new, &mut numbers));
    blocks(&old, &new)
        .into_iter()
        .map(|block| Changed {
            kind: match (block.old.is_empty(), block.new.is_empty()) {
                (true, _) => ChangedKind::Added,
                (_, true) => ChangedKind::Removed,
                _ => ChangedKind::Modified,
            },
            line: block.new.start as u64,
            count: block.new.len() as u64,
            old_line: block.old.start as u64,
            old_count: block.old.len() as u64,
        })
        .collect()
}

/// `line` as words: a run of letters, digits, and underscores is one,
/// and anything else is one by itself. Each with where it is.
fn words(line: &str) -> Vec<(Range<usize>, &str)> {
    let mut found: Vec<(Range<usize>, &str)> = Vec::new();
    let mut in_word = false;
    for (at, character) in line.char_indices() {
        let end = at + character.len_utf8();
        let part_of_word = character.is_alphanumeric() || character == '_';
        if part_of_word
            && in_word
            && let Some((range, word)) = found.last_mut()
        {
            range.end = end;
            *word = &line[range.clone()];
        } else {
            found.push((at..end, &line[at..end]));
        }
        in_word = part_of_word;
    }
    found
}

/// Which parts of `old` are not in `new`, and which of `new` are not in
/// `old`, a word at a time: the stretches of each, in bytes, in order.
#[must_use]
pub fn within(old: &str, new: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    fn texts<'a>(words: &[(Range<usize>, &'a str)]) -> Vec<&'a str> {
        words.iter().map(|(_, text)| *text).collect()
    }
    // The bytes that words `range` of `words` cover.
    fn stretch(words: &[(Range<usize>, &str)], range: &Range<usize>) -> Option<Range<usize>> {
        let first = words.get(range.start)?;
        let last = words.get(range.end.checked_sub(1)?)?;
        (range.start < range.end).then_some(first.0.start..last.0.end)
    }
    let (old_words, new_words) = (words(old), words(new));
    let (mut gone, mut come) = (Vec::new(), Vec::new());
    for block in blocks(&texts(&old_words), &texts(&new_words)) {
        gone.extend(stretch(&old_words, &block.old));
        come.extend(stretch(&new_words, &block.new));
    }
    (gone, come)
}
