//! drift's text storage: a persistent rope.
//!
//! A rope holds text as a balanced tree of small strings, so an edit
//! anywhere in a large file touches a handful of nodes instead of moving
//! megabytes. Nodes are shared, so a clone is a snapshot: it costs one
//! pointer copy and never sees later edits. Background work (search,
//! parsing, language servers) reads snapshots while typing goes on.
//!
//! Every node counts three things about its text, so any of them converts
//! to any other in a walk from the root:
//!
//! - bytes: offsets in this API are UTF-8 byte offsets
//! - UTF-16 code units: what AppKit and the language server protocol count
//! - newlines: what line numbers are
//!
//! Offsets are forgiving: one past the end means the end, and one inside a
//! multi-byte character means the start of that character. Nothing here
//! panics on a bad offset.
//!
//! Edits are built from two operations, [`split`] and [`concat`], rather
//! than from in-place insertion: an insert is a split and two joins. That
//! keeps the balancing rules in one place.

mod node;

use std::fmt;
use std::ops::Range;
use std::sync::Arc;

<<<<<<< HEAD
use node::{Info, Kind, Node, build, build_utf8, concat, floor_char_boundary, read_utf8, split};
=======
use node::{Info, Kind, Node, build, build_utf8, concat, floor_char_boundary, split};
>>>>>>> origin/main

/// Text, addressable by byte, UTF-16 unit, and line.
#[derive(Clone)]
pub struct Rope {
    root: Arc<Node>,
}

impl Default for Rope {
    fn default() -> Self {
        Self {
            root: Node::empty(),
        }
    }
}

impl Rope {
    /// An empty rope: no text, one (empty) line.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Length in bytes.
    #[must_use]
    pub fn len_bytes(&self) -> usize {
        self.root.info.bytes
    }

    /// Length in UTF-16 code units.
    #[must_use]
    pub fn len_utf16(&self) -> usize {
        self.root.info.utf16
    }

    /// Number of lines: one more than the number of `\n`. Text that ends in
    /// a newline has an empty last line, as an editor shows it.
    #[must_use]
    pub fn len_lines(&self) -> usize {
        self.root.info.newlines + 1
    }

    /// Whether there is no text.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.root.info.bytes == 0
    }

    /// Inserts `text` at `offset`.
    pub fn insert(&mut self, offset: usize, text: &str) {
        self.replace(offset..offset, text);
    }

    /// Removes `range`. A backwards range removes nothing.
    pub fn remove(&mut self, range: Range<usize>) {
        self.replace(range, "");
    }

    /// Replaces `range` with `text`. A backwards range is treated as empty
    /// at its start.
    pub fn replace(&mut self, range: Range<usize>, text: &str) {
        let start = self.floor_char_boundary(range.start);
        let end = self.floor_char_boundary(range.end).max(start);
        if start == end && text.is_empty() {
            return;
        }
        let (left, rest) = split(&self.root, start);
        let (_, right) = split(&rest, end - start);
        self.root = concat(concat(left, build(text)), right);
    }

    /// The text in `range` as a rope that shares storage with this one.
    #[must_use]
    pub fn slice(&self, range: Range<usize>) -> Rope {
        let start = self.floor_char_boundary(range.start);
        let end = self.floor_char_boundary(range.end).max(start);
        let (_, rest) = split(&self.root, start);
        let (middle, _) = split(&rest, end - start);
        Rope { root: middle }
    }

    /// The text in `range`, copied out.
    #[must_use]
    pub fn slice_to_string(&self, range: Range<usize>) -> String {
        let mut text =
            String::with_capacity(range.end.saturating_sub(range.start).min(self.len_bytes()));
        for chunk in self.chunks(range) {
            text.push_str(chunk);
        }
        text
    }

    /// The pieces of text that make up `range`, in order. Pieces are never
    /// empty and never split a character.
    #[must_use]
    pub fn chunks(&self, range: Range<usize>) -> Chunks<'_> {
        let start = self.floor_char_boundary(range.start);
        let end = self.floor_char_boundary(range.end).max(start);
        Chunks {
            rope: self,
            at: start,
            end,
        }
    }

    /// The leaf holding byte `offset`, and where that leaf starts. `offset`
    /// must be less than the length.
    fn leaf_at(&self, offset: usize) -> (&str, usize) {
        let mut node = &*self.root;
        let mut start = 0;
        loop {
            match &node.kind {
                Kind::Leaf(text) => return (text, start),
                Kind::Branch(children) => {
                    // The last child is the fallback, so an `offset` past
                    // the end cannot walk off the tree.
                    let last = children.len() - 1;
                    let mut chosen = last;
                    for (index, child) in children.iter().enumerate() {
                        if index == last || offset < start + child.info.bytes {
                            chosen = index;
                            break;
                        }
                        start += child.info.bytes;
                    }
                    node = &children[chosen];
                }
            }
        }
    }

    /// What the text before `offset` adds up to.
    fn prefix_info(&self, offset: usize) -> Info {
        let mut remaining = offset.min(self.len_bytes());
        let mut total = Info::default();
        let mut node = &*self.root;
        loop {
            match &node.kind {
                Kind::Leaf(text) => {
                    let cut = floor_char_boundary(text, remaining);
                    return total + Info::of(&text[..cut]);
                }
                Kind::Branch(children) => {
                    let mut next = None;
                    for child in children {
                        if remaining <= child.info.bytes {
                            next = Some(child);
                            break;
                        }
                        remaining -= child.info.bytes;
                        total = total + child.info;
                    }
                    match next {
                        Some(child) => node = child,
                        None => return total,
                    }
                }
            }
        }
    }

    /// The line that byte `offset` is on, counting from 0.
    #[must_use]
    pub fn byte_to_line(&self, offset: usize) -> usize {
        self.prefix_info(offset).newlines
    }

    /// The byte offset where `line` starts. Past the last line, the end.
    #[must_use]
    pub fn line_to_byte(&self, line: usize) -> usize {
        if line == 0 {
            return 0;
        }
        if line > self.root.info.newlines {
            return self.len_bytes();
        }
        // The line starts right after the `line`-th newline.
        let mut wanted = line;
        let mut start = 0;
        let mut node = &*self.root;
        loop {
            match &node.kind {
                Kind::Leaf(text) => {
                    let newline = memchr::memchr_iter(b'\n', text.as_bytes()).nth(wanted - 1);
                    return start + newline.map_or(text.len(), |at| at + 1);
                }
                Kind::Branch(children) => {
                    let mut next = &children[children.len() - 1];
                    for child in children {
                        if wanted <= child.info.newlines {
                            next = child;
                            break;
                        }
                        wanted -= child.info.newlines;
                        start += child.info.bytes;
                    }
                    node = next;
                }
            }
        }
    }

    /// The bytes of `line`, without its newline.
    #[must_use]
    pub fn line_range(&self, line: usize) -> Range<usize> {
        let start = self.line_to_byte(line);
        let end = if line < self.root.info.newlines {
            self.line_to_byte(line + 1) - 1
        } else {
            self.len_bytes()
        };
        start..end.max(start)
    }

    /// How many UTF-16 units come before byte `offset`.
    #[must_use]
    pub fn byte_to_utf16(&self, offset: usize) -> usize {
        self.prefix_info(offset).utf16
    }

    /// The byte offset of UTF-16 offset `units`. An offset between the two
    /// halves of a surrogate pair means the start of that character.
    #[must_use]
    pub fn utf16_to_byte(&self, units: usize) -> usize {
        if units >= self.root.info.utf16 {
            return self.len_bytes();
        }
        let mut remaining = units;
        let mut start = 0;
        let mut node = &*self.root;
        loop {
            match &node.kind {
                Kind::Leaf(text) => {
                    let mut seen = 0;
                    for (at, ch) in text.char_indices() {
                        if seen + ch.len_utf16() > remaining {
                            return start + at;
                        }
                        seen += ch.len_utf16();
                    }
                    return start + text.len();
                }
                Kind::Branch(children) => {
                    let mut next = &children[children.len() - 1];
                    for child in children {
                        if remaining < child.info.utf16 {
                            next = child;
                            break;
                        }
                        remaining -= child.info.utf16;
                        start += child.info.bytes;
                    }
                    node = next;
                }
            }
        }
    }

    /// Whether `offset` is the start of a character or the end of the text.
    #[must_use]
    pub fn is_char_boundary(&self, offset: usize) -> bool {
        if offset >= self.len_bytes() {
            return offset == self.len_bytes();
        }
        let (text, start) = self.leaf_at(offset);
        text.is_char_boundary(offset - start)
    }

    /// The nearest character start at or before `offset`.
    #[must_use]
    pub fn floor_char_boundary(&self, offset: usize) -> usize {
        if offset >= self.len_bytes() {
            return self.len_bytes();
        }
        let (text, start) = self.leaf_at(offset);
        start + floor_char_boundary(text, offset - start)
    }

    /// The character that starts at `offset`, if one does.
    #[must_use]
    pub fn char_at(&self, offset: usize) -> Option<char> {
        if offset >= self.len_bytes() {
            return None;
        }
        let (text, start) = self.leaf_at(offset);
        text.get(offset - start..)?.chars().next()
    }

    /// How many bytes this and `other` start with in common.
    ///
    /// A snapshot and the rope it was taken of share every leaf an
    /// edit did not touch, so those are passed over without being read.
    #[must_use]
    pub fn common_prefix(&self, other: &Rope) -> usize {
        if Arc::ptr_eq(&self.root, &other.root) {
            return self.len_bytes();
        }
        let most = self.len_bytes().min(other.len_bytes());
        let mut ours = self.chunks(0..self.len_bytes());
        let mut theirs = other.chunks(0..other.len_bytes());
        let (mut a, mut b): (&str, &str) = ("", "");
        let mut same = 0;
        while same < most {
            if a.is_empty() {
                a = ours.next().unwrap_or("");
            }
            if b.is_empty() {
                b = theirs.next().unwrap_or("");
            }
            let step = a.len().min(b.len());
            if step == 0 {
                break;
            }
            let (x, y) = (&a.as_bytes()[..step], &b.as_bytes()[..step]);
            if !std::ptr::eq(x, y) && x != y {
                return same + x.iter().zip(y).take_while(|(x, y)| x == y).count();
            }
            // Cut where both are whole characters: `step` is the end
            // of one of the two pieces, and the bytes before it match.
            a = a.get(step..).unwrap_or("");
            b = b.get(step..).unwrap_or("");
            same += step;
        }
        same.min(most)
    }

    /// How many bytes this and `other` end with in common, counting
    /// back no further than `most`.
    #[must_use]
    pub fn common_suffix(&self, other: &Rope, most: usize) -> usize {
        let most = most.min(self.len_bytes()).min(other.len_bytes());
        if Arc::ptr_eq(&self.root, &other.root) {
            return most;
        }
        // From the end of each, a leaf at a time.
        let (mut ours, mut theirs) = (self.len_bytes(), other.len_bytes());
        let (mut a, mut b): (&[u8], &[u8]) = (&[], &[]);
        let mut same = 0;
        while same < most {
            if a.is_empty() {
                let (text, start) = self.leaf_at(ours - 1);
                a = &text.as_bytes()[..ours - start];
            }
            if b.is_empty() {
                let (text, start) = other.leaf_at(theirs - 1);
                b = &text.as_bytes()[..theirs - start];
            }
            let step = a.len().min(b.len()).min(most - same);
            let (x, y) = (&a[a.len() - step..], &b[b.len() - step..]);
            if !std::ptr::eq(x, y) && x != y {
                return same
                    + x.iter()
                        .rev()
                        .zip(y.iter().rev())
                        .take_while(|(x, y)| x == y)
                        .count();
            }
            a = &a[..a.len() - step];
            b = &b[..b.len() - step];
            ours -= step;
            theirs -= step;
            same += step;
        }
        same
    }

    /// How many levels the tree has; a single leaf is 0. For tests and
    /// diagnostics.
    #[must_use]
    pub fn height(&self) -> usize {
        self.root.height
    }

    /// Checks the tree's structure and counts. For tests.
    pub fn check_invariants(&self) -> Result<(), String> {
        self.root.check(true)
    }
}

impl Rope {
    /// A rope holding `bytes` as text, or None if they are not UTF-8.
    ///
    /// The quick way to open a large file: the bytes are checked as they
    /// are built into the rope, on several threads, rather than checked
    /// first into a `String` and then built.
    #[must_use]
    pub fn from_utf8(bytes: &[u8]) -> Option<Rope> {
        build_utf8(bytes).map(|root| Rope { root })
    }
<<<<<<< HEAD

    /// A rope holding the `len` bytes `read_at` reads, built as they are
    /// read: the way to open a large file without first holding all of it
    /// in one piece. `read_at(offset, buffer)` is a positioned read, as on
    /// a file; it is called from several threads at once, each reading its
    /// own part. None if the bytes are not UTF-8 or `accept` refuses a
    /// piece of their text (each piece is offered to it, in no particular
    /// order). A read that fails, or reads nothing before `len`, fails the
    /// whole.
    pub fn read_utf8(
        len: u64,
        read_at: impl Fn(u64, &mut [u8]) -> std::io::Result<usize> + Sync,
        accept: impl Fn(&str) -> bool + Sync,
    ) -> std::io::Result<Option<Rope>> {
        let len = usize::try_from(len).map_err(std::io::Error::other)?;
        Ok(read_utf8(len, &read_at, &accept)?.map(|root| Rope { root }))
    }
=======
>>>>>>> origin/main
}

impl From<&str> for Rope {
    fn from(text: &str) -> Self {
        Rope { root: build(text) }
    }
}

impl fmt::Display for Rope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for chunk in self.chunks(0..self.len_bytes()) {
            f.write_str(chunk)?;
        }
        Ok(())
    }
}

impl fmt::Debug for Rope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Rope({} bytes, {} lines)",
            self.len_bytes(),
            self.len_lines()
        )
    }
}

impl PartialEq for Rope {
    /// Two ropes are equal when they hold the same text, however each
    /// tree happens to be cut.
    fn eq(&self, other: &Rope) -> bool {
        if self.len_bytes() != other.len_bytes() {
            return false;
        }
        let len = self.len_bytes();
        let mut ours = self.chunks(0..len);
        let mut theirs = other.chunks(0..len);
        let (mut a, mut b): (&[u8], &[u8]) = (&[], &[]);
        let mut compared = 0;
        while compared < len {
            if a.is_empty() {
                a = ours.next().map_or(&[][..], str::as_bytes);
            }
            if b.is_empty() {
                b = theirs.next().map_or(&[][..], str::as_bytes);
            }
            let step = a.len().min(b.len());
            if step == 0 || a[..step] != b[..step] {
                return false;
            }
            a = &a[step..];
            b = &b[step..];
            compared += step;
        }
        true
    }
}

impl Eq for Rope {}

/// Iterator over the pieces of a range of a rope. See [`Rope::chunks`].
pub struct Chunks<'a> {
    rope: &'a Rope,
    at: usize,
    end: usize,
}

impl<'a> Iterator for Chunks<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        if self.at >= self.end {
            return None;
        }
        let (text, start) = self.rope.leaf_at(self.at);
        let from = self.at - start;
        let to = text.len().min(self.end - start);
        self.at = start + to;
        text.get(from..to)
    }
}
