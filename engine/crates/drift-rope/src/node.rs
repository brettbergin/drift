//! The tree under a rope: nodes, and the two operations every edit is made
//! of, [`split`] and [`concat`].
//!
//! Shape rules, which [`Node::check`] verifies:
//!
//! - Every leaf is at the same depth.
//! - A leaf holds at most [`MAX_LEAF`] bytes; a branch has at most
//!   [`MAX_CHILDREN`] children and never exactly one.
//! - Every node except the root is at least half full, which is what keeps
//!   the tree shallow. The root may hold less.
//!
//! `split` returns two trees whose roots may be under-full. `concat` takes
//! such trees and repairs the join, so a split followed by concats always
//! ends in a valid tree.

use std::io;
use std::ops::{Add, Range};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

/// Most bytes in a leaf.
pub const MAX_LEAF: usize = 1024;
/// Fewest bytes in a leaf that is not the root. A little under half, since
/// a leaf can only be cut between characters.
pub const MIN_LEAF: usize = MAX_LEAF / 2 - 4;
/// Most children of a branch.
pub const MAX_CHILDREN: usize = 8;
/// Fewest children of a branch that is not the root.
pub const MIN_CHILDREN: usize = MAX_CHILDREN / 2;

/// What a stretch of text adds up to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Info {
    pub bytes: usize,
    pub utf16: usize,
    pub newlines: usize,
}

impl Info {
    pub fn of(text: &str) -> Info {
        let bytes = text.as_bytes();
        Info {
            bytes: bytes.len(),
            utf16: utf16_len(bytes),
            newlines: memchr::memchr_iter(b'\n', bytes).count(),
        }
    }
}

/// UTF-16 units in UTF-8 `bytes`: one per character (a byte that is not a
/// continuation byte starts one), plus a second for each character outside
/// the basic plane (its lead byte is 0xF0 or above).
///
/// Counted in blocks small enough for a byte to hold a block's total, which
/// lets the compiler count many bytes at once; building a rope for a large
/// file spends much of its time here.
fn utf16_len(bytes: &[u8]) -> usize {
    const BLOCK: usize = 64;
    let units = |byte: &u8| u8::from(byte & 0xC0 != 0x80) + u8::from(*byte >= 0xF0);
    let (blocks, tail) = bytes.as_chunks::<BLOCK>();
    let mut total = 0usize;
    for block in blocks {
        // At most 2 a byte, 128 a block: a u8 holds it.
        total += usize::from(block.iter().map(units).fold(0u8, u8::wrapping_add));
    }
    total
        + tail
            .iter()
            .map(|byte| usize::from(units(byte)))
            .sum::<usize>()
}

impl Add for Info {
    type Output = Info;

    fn add(self, other: Info) -> Info {
        Info {
            bytes: self.bytes + other.bytes,
            utf16: self.utf16 + other.utf16,
            newlines: self.newlines + other.newlines,
        }
    }
}

pub enum Kind {
    Leaf(String),
    Branch(Vec<Arc<Node>>),
}

pub struct Node {
    pub info: Info,
    /// 0 for a leaf; one more than its children for a branch.
    pub height: usize,
    pub kind: Kind,
}

impl Node {
    pub fn empty() -> Arc<Node> {
        Node::leaf(String::new())
    }

    fn leaf(text: String) -> Arc<Node> {
        Arc::new(Node {
            info: Info::of(&text),
            height: 0,
            kind: Kind::Leaf(text),
        })
    }

    /// A branch over `children`, which must be two or more nodes of one
    /// height.
    fn branch(children: Vec<Arc<Node>>) -> Arc<Node> {
        debug_assert!(children.len() >= 2 && children.len() <= MAX_CHILDREN);
        let info = children
            .iter()
            .fold(Info::default(), |total, child| total + child.info);
        let height = children[0].height + 1;
        Arc::new(Node {
            info,
            height,
            kind: Kind::Branch(children),
        })
    }

    fn children(&self) -> &[Arc<Node>] {
        match &self.kind {
            Kind::Branch(children) => children,
            Kind::Leaf(_) => &[],
        }
    }

    /// Verifies the shape rules and that every count is right.
    pub fn check(&self, is_root: bool) -> Result<(), String> {
        match &self.kind {
            Kind::Leaf(text) => {
                if self.height != 0 {
                    return Err(format!("leaf at height {}", self.height));
                }
                if text.len() > MAX_LEAF {
                    return Err(format!("leaf of {} bytes", text.len()));
                }
                if !is_root && text.len() < MIN_LEAF {
                    return Err(format!("leaf of only {} bytes below the root", text.len()));
                }
                if self.info != Info::of(text) {
                    return Err(format!(
                        "leaf counts {:?}, text is {:?}",
                        self.info,
                        Info::of(text)
                    ));
                }
            }
            Kind::Branch(children) => {
                if children.len() > MAX_CHILDREN || children.len() < 2 {
                    return Err(format!("branch with {} children", children.len()));
                }
                if !is_root && children.len() < MIN_CHILDREN {
                    return Err(format!(
                        "branch with only {} children below the root",
                        children.len()
                    ));
                }
                let mut total = Info::default();
                for child in children {
                    if child.height + 1 != self.height {
                        return Err(format!(
                            "child of height {} under height {}",
                            child.height, self.height
                        ));
                    }
                    child.check(false)?;
                    total = total + child.info;
                }
                if total != self.info {
                    return Err(format!(
                        "branch counts {:?}, children add to {total:?}",
                        self.info
                    ));
                }
            }
        }
        Ok(())
    }
}

/// The nearest character start in `text` at or before `at`.
pub fn floor_char_boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// Nodes of one height as a single tree: the node itself, a branch, or two
/// levels of branches when there are too many for one.
fn join(nodes: Vec<Arc<Node>>) -> Arc<Node> {
    match nodes.len() {
        0 => Node::empty(),
        1 => nodes.into_iter().next().unwrap_or_else(Node::empty),
        len if len <= MAX_CHILDREN => Node::branch(nodes),
        _ => {
            let mut level = nodes;
            while level.len() > MAX_CHILDREN {
                level = group(level);
            }
            join(level)
        }
    }
}

/// Packs nodes into branches, as full as possible, with the last two sized
/// so neither is under-full.
fn group(nodes: Vec<Arc<Node>>) -> Vec<Arc<Node>> {
    let mut branches = Vec::with_capacity(nodes.len() / MAX_CHILDREN + 1);
    let mut rest = nodes.as_slice();
    while !rest.is_empty() {
        let take = if rest.len() <= MAX_CHILDREN {
            rest.len()
        } else if rest.len() < MAX_CHILDREN + MIN_CHILDREN {
            rest.len() / 2
        } else {
            MAX_CHILDREN
        };
        let (now, later) = rest.split_at(take);
        branches.push(Node::branch(now.to_vec()));
        rest = later;
    }
    branches
}

/// Text from this size up is built into leaves on several threads.
const PARALLEL_FROM: usize = 4 << 20;

/// A tree holding `text`, with full leaves.
pub fn build(text: &str) -> Arc<Node> {
    // Text that is already a `str` needs no checking.
    build_from(text.as_bytes(), |range| Some(text[range].to_owned())).unwrap_or_else(Node::empty)
}

/// A tree holding `bytes`, with full leaves, or None if they are not UTF-8.
/// Each leaf is checked as it is made, so a large file is checked on as
/// many threads as it is built on, not once more beforehand.
pub fn build_utf8(bytes: &[u8]) -> Option<Arc<Node>> {
    build_from(bytes, |range| String::from_utf8(bytes[range].to_vec()).ok())
}

fn build_from(
    bytes: &[u8],
    to_text: impl Fn(Range<usize>) -> Option<String> + Sync,
) -> Option<Arc<Node>> {
    if bytes.len() <= MAX_LEAF {
        return to_text(0..bytes.len()).map(Node::leaf);
    }
    let ends = leaf_ends(bytes);
    let threads = if bytes.len() < PARALLEL_FROM {
        1
    } else {
        std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(8)
    };
    leaves(&ends, threads, &to_text).map(join)
}

/// How much of a file each thread reads at a time when building a tree
/// straight from it.
const READ_CHUNK: usize = 1 << 20;

/// A tree holding the `len` bytes that `read_at` reads, or None if they are
/// not UTF-8 or `accept` refuses a piece of their text.
///
/// The bytes are never all in memory at once outside the tree: from 4 MB
/// up the file is shared out in runs, one to a thread, and each thread
/// reads its run a chunk at a time, checks each leaf's worth, and builds
/// it. `read_at(offset, buffer)` reads at `offset` into `buffer` and says
/// how many bytes it read, as a positioned read on a file does; reading
/// none before `len` is reached is an `UnexpectedEof` error. Any error
/// stops every thread and is passed on.
pub fn read_utf8(
    len: usize,
    read_at: &(impl Fn(u64, &mut [u8]) -> io::Result<usize> + Sync),
    accept: &(impl Fn(&str) -> bool + Sync),
) -> io::Result<Option<Arc<Node>>> {
    if len == 0 {
        return Ok(Some(Node::empty()));
    }
    let threads = if len < PARALLEL_FROM {
        1
    } else {
        std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(8)
    };
    // Where each run starts: evenly spaced, then moved back to the start of
    // a character, which takes the few bytes before the spot.
    let mut starts = vec![0];
    for run in 1..threads {
        let at = len * run / threads;
        let mut probe = [0u8; 4];
        read_fully(read_at, at - 3, &mut probe)?;
        starts.push(at - 3 + floor_utf8_boundary(&probe, 3));
    }
    starts.push(len);
    let stop = AtomicBool::new(false);
    let runs: Vec<io::Result<Option<Vec<Arc<Node>>>>> = std::thread::scope(|scope| {
        let handles: Vec<_> = starts
            .windows(2)
            .map(|run| {
                let (start, end, stop) = (run[0], run[1], &stop);
                scope.spawn(move || {
                    let read = read_run(read_at, start..end, accept, stop);
                    if !matches!(read, Ok(Some(_))) {
                        stop.store(true, AtomicOrdering::Relaxed);
                    }
                    read
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| match handle.join() {
                Ok(read) => read,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });
    let mut all = Vec::with_capacity(len / MAX_LEAF + 1);
    let mut refused = false;
    for run in runs {
        match run? {
            Some(leaves) => all.extend(leaves),
            None => refused = true,
        }
    }
    Ok((!refused).then(|| join(all)))
}

/// The leaves of the bytes in `run`, read a chunk at a time and cut as
/// [`leaf_ends`] cuts, so every leaf is a whole one, the run's last
/// included. None if a leaf is not UTF-8, `accept` refuses it, or another
/// run has stopped.
fn read_run(
    read_at: &impl Fn(u64, &mut [u8]) -> io::Result<usize>,
    run: Range<usize>,
    accept: &impl Fn(&str) -> bool,
    stop: &AtomicBool,
) -> io::Result<Option<Vec<Arc<Node>>>> {
    let mut leaves = Vec::with_capacity((run.end - run.start) / MAX_LEAF + 1);
    // The bytes from `held_from` on that have been read and not yet built.
    let mut held: Vec<u8> = Vec::with_capacity(READ_CHUNK + 2 * MAX_LEAF);
    let mut held_from = run.start;
    let mut start = run.start;
    while start < run.end {
        if stop.load(AtomicOrdering::Relaxed) {
            return Ok(None);
        }
        let left = run.end - start;
        let wanted = if left <= MAX_LEAF {
            left
        } else if left < MAX_LEAF + MIN_LEAF + 4 {
            left / 2
        } else {
            MAX_LEAF
        };
        // The cut, and the byte at it, which says whether it is between
        // characters. The run's own end always is.
        let needed = (start + wanted + 1).min(run.end);
        if held_from + held.len() < needed {
            held.drain(..start - held_from);
            held_from = start;
            let target = (start + READ_CHUNK).max(needed).min(run.end);
            while held_from + held.len() < target {
                let filled = held.len();
                held.resize(target - held_from, 0);
                let read = read_at((held_from + filled) as u64, &mut held[filled..])?;
                held.truncate(filled + read);
                if read == 0 {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
            }
        }
        let end = if start + wanted == run.end {
            run.end
        } else {
            held_from + floor_utf8_boundary(&held[..needed - held_from], start + wanted - held_from)
        };
        let Ok(text) = String::from_utf8(held[start - held_from..end - held_from].to_vec()) else {
            return Ok(None);
        };
        if !accept(&text) {
            return Ok(None);
        }
        leaves.push(Node::leaf(text));
        start = end;
    }
    Ok(Some(leaves))
}

/// Fills `into` from `offset`, or fails.
fn read_fully(
    read_at: &impl Fn(u64, &mut [u8]) -> io::Result<usize>,
    offset: usize,
    into: &mut [u8],
) -> io::Result<()> {
    let mut filled = 0;
    while filled < into.len() {
        match read_at((offset + filled) as u64, &mut into[filled..])? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            read => filled += read,
        }
    }
    Ok(())
}

/// Where each leaf of `bytes` ends: as full as possible, with the last two
/// sized so neither is under-full, and every cut between characters.
fn leaf_ends(bytes: &[u8]) -> Vec<usize> {
    let mut ends = Vec::with_capacity(bytes.len() / MAX_LEAF + 1);
    let mut start = 0;
    while start < bytes.len() {
        let left = bytes.len() - start;
        let wanted = if left <= MAX_LEAF {
            left
        } else if left < MAX_LEAF + MIN_LEAF + 4 {
            // Too little would be left for a leaf of its own: halve.
            left / 2
        } else {
            MAX_LEAF
        };
        start = floor_utf8_boundary(bytes, start + wanted);
        ends.push(start);
    }
    ends
}

/// The nearest character start in UTF-8 `bytes` at or before `at`: back
/// over at most three continuation bytes, which is as many as a character
/// has. Bytes that are not UTF-8 may be cut anywhere; they fail their
/// check later.
fn floor_utf8_boundary(bytes: &[u8], at: usize) -> usize {
    let at = at.min(bytes.len());
    (at.saturating_sub(3)..=at)
        .rev()
        .find(|&cut| bytes.get(cut).is_none_or(|&byte| byte & 0xC0 != 0x80))
        .unwrap_or(at)
}

/// The leaves that end at `ends`, made on up to `threads`
/// threads, or None if `to_text` refuses any of them. Copying the text and
/// counting it is most of the work of opening a large file, and each leaf
/// is made on its own, so the leaves are shared out in runs and put back in
/// order.
fn leaves(
    ends: &[usize],
    threads: usize,
    to_text: &(impl Fn(Range<usize>) -> Option<String> + Sync),
) -> Option<Vec<Arc<Node>>> {
    // The leaves ending at `ends`, the first of them starting at `start`.
    let make = |mut start: usize, ends: &[usize]| -> Option<Vec<Arc<Node>>> {
        ends.iter()
            .map(|&end| {
                let leaf = to_text(start..end).map(Node::leaf);
                start = end;
                leaf
            })
            .collect()
    };
    if threads <= 1 {
        return make(0, ends);
    }
    let per_thread = ends.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let runs: Vec<_> = ends
            .chunks(per_thread)
            .enumerate()
            .map(|(run, run_ends)| {
                let start = if run == 0 {
                    0
                } else {
                    ends[run * per_thread - 1]
                };
                scope.spawn(move || make(start, run_ends))
            })
            .collect();
        let mut all = Vec::with_capacity(ends.len());
        for run in runs {
            // A thread that panicked has nothing to give; its panic is
            // passed on, as it would be had the work been done here.
            match run.join() {
                Ok(leaves) => all.extend(leaves?),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        Some(all)
    })
}

/// Cuts a tree in two at byte `at`, which must be a character boundary.
/// Either side may be empty, and either root may be under-full.
pub fn split(node: &Arc<Node>, at: usize) -> (Arc<Node>, Arc<Node>) {
    if at == 0 {
        return (Node::empty(), Arc::clone(node));
    }
    if at >= node.info.bytes {
        return (Arc::clone(node), Node::empty());
    }
    match &node.kind {
        Kind::Leaf(text) => {
            let at = floor_char_boundary(text, at);
            (
                Node::leaf(text[..at].to_owned()),
                Node::leaf(text[at..].to_owned()),
            )
        }
        Kind::Branch(children) => {
            let mut start = 0;
            for (index, child) in children.iter().enumerate() {
                let end = start + child.info.bytes;
                if at < end {
                    let (child_left, child_right) = split(child, at - start);
                    let left = concat(join(children[..index].to_vec()), child_left);
                    let right = concat(child_right, join(children[index + 1..].to_vec()));
                    return (left, right);
                }
                start = end;
            }
            (Arc::clone(node), Node::empty())
        }
    }
}

/// Joins two trees into one valid tree. Either root may be under-full.
pub fn concat(left: Arc<Node>, right: Arc<Node>) -> Arc<Node> {
    if left.info.bytes == 0 {
        return right;
    }
    if right.info.bytes == 0 {
        return left;
    }
    if left.height == right.height {
        return concat_level(left, right);
    }
    if left.height > right.height {
        // Push `right` down the right edge of `left`.
        let children = left.children();
        let Some((last, before)) = children.split_last() else {
            return concat_level(left, right);
        };
        let joined = concat(Arc::clone(last), right);
        let mut merged = before.to_vec();
        if joined.height == left.height {
            merged.extend(joined.children().iter().cloned());
        } else {
            merged.push(joined);
        }
        join(merged)
    } else {
        // Push `left` down the left edge of `right`.
        let children = right.children();
        let Some((first, after)) = children.split_first() else {
            return concat_level(left, right);
        };
        let joined = concat(left, Arc::clone(first));
        let mut merged = if joined.height == right.height {
            joined.children().to_vec()
        } else {
            vec![joined]
        };
        merged.extend(after.iter().cloned());
        join(merged)
    }
}

/// Joins two trees of the same height: into one node if they fit, into two
/// evenly filled ones if either is under-full, else side by side.
fn concat_level(left: Arc<Node>, right: Arc<Node>) -> Arc<Node> {
    match (&left.kind, &right.kind) {
        (Kind::Leaf(a), Kind::Leaf(b)) => {
            if a.len() + b.len() <= MAX_LEAF {
                let mut text = String::with_capacity(a.len() + b.len());
                text.push_str(a);
                text.push_str(b);
                Node::leaf(text)
            } else if a.len() < MIN_LEAF || b.len() < MIN_LEAF {
                let mut text = String::with_capacity(a.len() + b.len());
                text.push_str(a);
                text.push_str(b);
                let second = text.split_off(floor_char_boundary(&text, text.len() / 2));
                Node::branch(vec![Node::leaf(text), Node::leaf(second)])
            } else {
                Node::branch(vec![left, right])
            }
        }
        (Kind::Branch(a), Kind::Branch(b)) => {
            if a.len() + b.len() <= MAX_CHILDREN {
                Node::branch(a.iter().chain(b).cloned().collect())
            } else if a.len() < MIN_CHILDREN || b.len() < MIN_CHILDREN {
                let all: Vec<Arc<Node>> = a.iter().chain(b).cloned().collect();
                let (first, second) = all.split_at(all.len() / 2);
                Node::branch(vec![
                    Node::branch(first.to_vec()),
                    Node::branch(second.to_vec()),
                ])
            } else {
                Node::branch(vec![left, right])
            }
        }
        // Heights are equal, so the kinds are too; this keeps the match total.
        _ => Node::branch(vec![left, right]),
    }
}
