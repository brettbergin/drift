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

use std::ops::Add;
use std::sync::Arc;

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
        // One UTF-16 unit per character (a byte that is not a continuation
        // byte starts one), plus a second unit for each character outside
        // the basic plane (its UTF-8 lead byte is 0xF0 or above).
        let utf16 = bytes
            .iter()
            .map(|&byte| usize::from(byte & 0xC0 != 0x80) + usize::from(byte >= 0xF0))
            .sum();
        Info {
            bytes: bytes.len(),
            utf16,
            newlines: memchr::memchr_iter(b'\n', bytes).count(),
        }
    }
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

/// A tree holding `text`, with full leaves.
pub fn build(text: &str) -> Arc<Node> {
    if text.len() <= MAX_LEAF {
        return Node::leaf(text.to_owned());
    }
    let mut leaves = Vec::with_capacity(text.len() / MAX_LEAF + 1);
    let mut rest = text;
    while !rest.is_empty() {
        let wanted = if rest.len() <= MAX_LEAF {
            rest.len()
        } else if rest.len() < MAX_LEAF + MIN_LEAF + 4 {
            // Too little would be left for a leaf of its own: halve.
            rest.len() / 2
        } else {
            MAX_LEAF
        };
        let (now, later) = rest.split_at(floor_char_boundary(rest, wanted));
        leaves.push(Node::leaf(now.to_owned()));
        rest = later;
    }
    join(leaves)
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
