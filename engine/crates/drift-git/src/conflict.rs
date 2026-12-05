//! The conflicts git wrote into a file it could not merge: the blocks
//! between its markers, read back out of the file.
//!
//! git marks each block with a line of `<<<<<<<` and what our side is
//! called, our lines, (with `merge.conflictStyle` `diff3` or `zdiff3`)
//! a line of `|||||||` and the lines both sides started from, a line
//! of `=======`, their lines, and a line of `>>>>>>>` and what their
//! side is called. A marker is that many of its character, seven
//! unless the file's `conflict-marker-size` attribute says otherwise,
//! and no more, then a space or the line's end.
//!
//! Lines are kept as they are in the file, line endings and all, so
//! that a block can be put back byte for byte. A block that is not
//! closed, or whose markers come in an order git does not write, is
//! not a conflict: it is left as text.

use std::ops::Range;

use serde::Serialize;

/// The markers' length git writes when nothing says otherwise.
pub const MARKER_SIZE: usize = 7;

/// The conflicts in one file, in the order they are in it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Conflicts {
    /// The blocks, first to last. Region `n` is the `n`th, from 0.
    pub regions: Vec<Region>,
}

/// One block git marked, as it is in the file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Region {
    /// What names this block and no other: made from its bytes, markers
    /// and all, and the line it starts on. Read again, the same block
    /// in the same place has the same key; if the file has changed so
    /// that a block is not what it was or not where it was, its key is
    /// another. [`crate::Repo::resolve_region`] refuses a key that no
    /// longer matches, so a block is never settled by a number that has
    /// come to mean another.
    pub key: String,
    /// The line its `<<<<<<<` is on, from 0.
    pub start_line: usize,
    /// The line its `>>>>>>>` is on, from 0: the block is every line
    /// from `start_line` to this one, both in.
    pub end_line: usize,
    /// What our side is called: what follows `<<<<<<< `.
    pub ours_label: String,
    /// What the common ancestor is called, if it is shown.
    pub base_label: Option<String>,
    /// What their side is called: what follows `>>>>>>> `.
    pub theirs_label: String,
    /// Our lines, each with its line ending.
    pub ours: Vec<String>,
    /// The lines both sides started from, if git wrote them (`diff3`
    /// and `zdiff3`).
    pub base: Option<Vec<String>>,
    /// Their lines, each with its line ending.
    pub theirs: Vec<String>,
}

/// Which lines a block is to be settled with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Take {
    /// Our lines.
    Ours,
    /// Their lines.
    Theirs,
    /// Our lines, then theirs.
    Both,
    /// The lines both sides started from, where git wrote them.
    Base,
}

/// Where one block's parts are in the file, in bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Block {
    /// The whole block, markers and all.
    pub whole: Range<usize>,
    pub ours: Range<usize>,
    pub base: Option<Range<usize>>,
    pub theirs: Range<usize>,
    pub region: Region,
}

/// The file's lines, each with its line ending, and where each starts.
fn lines(text: &[u8]) -> Vec<(usize, &[u8])> {
    let mut lines = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let end = text[start..]
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(text.len(), |at| start + at + 1);
        lines.push((start, &text[start..end]));
        start = end;
    }
    lines
}

/// `line` without its line ending.
fn bare(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}

/// If `line` is a marker of `size` `mark`s, what follows it: the
/// side's name, or nothing.
fn marker(line: &[u8], mark: u8, size: usize) -> Option<String> {
    let line = bare(line);
    if size == 0 || line.len() < size || line[..size].iter().any(|byte| *byte != mark) {
        return None;
    }
    match line.get(size) {
        None => Some(String::new()),
        Some(b' ' | b'\t') => Some(String::from_utf8_lossy(&line[size + 1..]).into_owned()),
        Some(_) => None,
    }
}

fn texts(lines: &[(usize, &[u8])]) -> Vec<String> {
    lines
        .iter()
        .map(|(_, line)| String::from_utf8_lossy(line).into_owned())
        .collect()
}

/// Where in the file `lines[from..to]` is.
fn span(all: &[(usize, &[u8])], from: usize, to: usize, end: usize) -> Range<usize> {
    let start = all.get(from).map_or(end, |(at, _)| *at);
    let stop = all.get(to).map_or(end, |(at, _)| *at);
    start..stop
}

/// A block's key: FNV-1a, 64 bits, of the line it starts on and its
/// bytes, as sixteen hex digits. Not to keep anything secret; only to
/// tell one block from another, and the same block from a changed one.
fn key(start_line: usize, block: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in (start_line as u64).to_le_bytes().iter().chain(block) {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Every block in `text` whose markers are `size` long.
pub(crate) fn blocks(text: &[u8], size: usize) -> Vec<Block> {
    #[derive(Clone, Copy)]
    enum In {
        Text,
        Ours,
        Base,
        Theirs,
    }
    let all = lines(text);
    let mut found = Vec::new();
    let mut state = In::Text;
    // Where the open block's parts start: its first line, then the
    // first line after each marker met so far.
    let (mut open, mut base_at, mut theirs_at) = (0, None, 0);
    let (mut ours_label, mut base_label) = (String::new(), None);
    for (number, (_, line)) in all.iter().enumerate() {
        // A `<<<<<<<` anywhere starts a block: one left open before it
        // was no block.
        if let Some(label) = marker(line, b'<', size) {
            state = In::Ours;
            open = number;
            base_at = None;
            base_label = None;
            ours_label = label;
            continue;
        }
        match state {
            In::Text => {}
            In::Ours => {
                if let Some(label) = marker(line, b'|', size) {
                    state = In::Base;
                    base_at = Some(number);
                    base_label = Some(label);
                } else if marker(line, b'=', size).is_some() {
                    state = In::Theirs;
                    theirs_at = number;
                } else if marker(line, b'>', size).is_some() {
                    state = In::Text;
                }
            }
            In::Base => {
                if marker(line, b'=', size).is_some() {
                    state = In::Theirs;
                    theirs_at = number;
                } else if marker(line, b'|', size).is_some() || marker(line, b'>', size).is_some() {
                    state = In::Text;
                }
            }
            In::Theirs => {
                if let Some(theirs_label) = marker(line, b'>', size) {
                    let ours_end = base_at.unwrap_or(theirs_at);
                    let end = text.len();
                    let whole = span(&all, open, number + 1, end);
                    found.push(Block {
                        ours: span(&all, open + 1, ours_end, end),
                        base: base_at.map(|at| span(&all, at + 1, theirs_at, end)),
                        theirs: span(&all, theirs_at + 1, number, end),
                        region: Region {
                            key: key(open, &text[whole.clone()]),
                            start_line: open,
                            end_line: number,
                            ours_label: ours_label.clone(),
                            base_label: base_label.clone(),
                            theirs_label,
                            ours: texts(&all[open + 1..ours_end]),
                            base: base_at.map(|at| texts(&all[at + 1..theirs_at])),
                            theirs: texts(&all[theirs_at + 1..number]),
                        },
                        whole,
                    });
                    state = In::Text;
                } else if marker(line, b'=', size).is_some() || marker(line, b'|', size).is_some() {
                    state = In::Text;
                }
            }
        }
    }
    found
}

/// The conflicts in `text`, whose markers are `size` long.
#[must_use]
pub fn parse(text: &[u8], size: usize) -> Conflicts {
    Conflicts {
        regions: blocks(text, size)
            .into_iter()
            .map(|block| block.region)
            .collect(),
    }
}

/// `text` with its block `index` settled with `take`, and every other
/// byte as it was. None if there is no such block, or `take` is the
/// base and the block does not show it.
#[must_use]
pub fn settle(text: &[u8], size: usize, index: usize, take: Take) -> Option<Vec<u8>> {
    let block = blocks(text, size).into_iter().nth(index)?;
    let mut settled = text[..block.whole.start].to_vec();
    match take {
        Take::Ours => settled.extend_from_slice(&text[block.ours]),
        Take::Theirs => settled.extend_from_slice(&text[block.theirs]),
        Take::Both => {
            settled.extend_from_slice(&text[block.ours]);
            settled.extend_from_slice(&text[block.theirs]);
        }
        Take::Base => settled.extend_from_slice(&text[block.base?]),
    }
    settled.extend_from_slice(&text[block.whole.end..]);
    Some(settled)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: &str = "top\n\
<<<<<<< HEAD\n\
ours 1\n\
ours 2\n\
=======\n\
theirs 1\n\
>>>>>>> side\n\
middle\n\
<<<<<<< HEAD\n\
=======\n\
theirs only\n\
>>>>>>> side\n\
bottom\n";

    #[test]
    fn two_blocks_are_read_with_their_lines_and_names() {
        let found = parse(TWO.as_bytes(), MARKER_SIZE);
        assert_eq!(
            found.regions,
            vec![
                Region {
                    key: found.regions[0].key.clone(),
                    start_line: 1,
                    end_line: 6,
                    ours_label: "HEAD".into(),
                    base_label: None,
                    theirs_label: "side".into(),
                    ours: vec!["ours 1\n".into(), "ours 2\n".into()],
                    base: None,
                    theirs: vec!["theirs 1\n".into()],
                },
                Region {
                    key: found.regions[1].key.clone(),
                    start_line: 8,
                    end_line: 11,
                    ours_label: "HEAD".into(),
                    base_label: None,
                    theirs_label: "side".into(),
                    ours: vec![],
                    base: None,
                    theirs: vec!["theirs only\n".into()],
                },
            ]
        );
    }

    #[test]
    fn each_block_is_settled_alone_and_the_rest_is_left_byte_for_byte() {
        let text = TWO.as_bytes();
        let settled = |index, take| {
            String::from_utf8(settle(text, MARKER_SIZE, index, take).unwrap()).unwrap()
        };
        let second = TWO.split_once("middle\n").unwrap().1;
        assert_eq!(
            settled(0, Take::Ours),
            format!("top\nours 1\nours 2\nmiddle\n{second}")
        );
        assert_eq!(
            settled(0, Take::Theirs),
            format!("top\ntheirs 1\nmiddle\n{second}")
        );
        assert_eq!(
            settled(0, Take::Both),
            format!("top\nours 1\nours 2\ntheirs 1\nmiddle\n{second}")
        );
        assert_eq!(settle(text, MARKER_SIZE, 0, Take::Base), None, "no base");
        let first = TWO.split_once("middle\n").unwrap().0;
        assert_eq!(settled(1, Take::Ours), format!("{first}middle\nbottom\n"));
        assert_eq!(settle(text, MARKER_SIZE, 2, Take::Ours), None, "no third");
    }

    #[test]
    fn a_base_is_read_and_can_be_taken() {
        let text =
            "<<<<<<< ours\r\na\r\n||||||| base\r\nwas\r\n=======\r\nb\r\n>>>>>>> theirs\r\nend";
        let found = parse(text.as_bytes(), MARKER_SIZE);
        let region = &found.regions[0];
        assert_eq!(region.ours, ["a\r\n"]);
        assert_eq!(region.base.as_deref(), Some(&["was\r\n".to_string()][..]));
        assert_eq!(region.base_label.as_deref(), Some("base"));
        assert_eq!(region.theirs, ["b\r\n"]);
        assert_eq!(region.theirs_label, "theirs", "without its line ending");
        assert_eq!(
            settle(text.as_bytes(), MARKER_SIZE, 0, Take::Base).unwrap(),
            b"was\r\nend"
        );
        assert_eq!(
            settle(text.as_bytes(), MARKER_SIZE, 0, Take::Both).unwrap(),
            b"a\r\nb\r\nend"
        );
    }

    #[test]
    fn a_key_changes_with_the_block_and_where_it_is_and_with_nothing_else() {
        let keys = |text: &str| -> Vec<String> {
            parse(text.as_bytes(), MARKER_SIZE)
                .regions
                .into_iter()
                .map(|region| region.key)
                .collect()
        };
        let two = keys(TWO);
        assert_eq!(two.len(), 2);
        assert_ne!(two[0], two[1]);
        assert_eq!(keys(TWO), two, "the same text, the same keys");
        // Text after a block leaves its key alone.
        assert_eq!(keys(&format!("{TWO}more\n"))[1], two[1]);
        // A line in it changed, or a line put above it, changes it.
        assert_ne!(keys(&TWO.replace("ours 1", "ours one"))[0], two[0]);
        assert_ne!(keys(&format!("new\n{TWO}"))[0], two[0]);
        // So does a change outside a block that moves the next one.
        assert_ne!(keys(&TWO.replace("middle\n", "middle\nmore\n"))[1], two[1]);
    }

    #[test]
    fn markers_of_another_size_are_text() {
        let text =
            "<<<<<<<<< ours\n<<<<<<< inner\n=======\n>>>>>>> x\n=========\nb\n>>>>>>>>> theirs\n";
        let nine = parse(text.as_bytes(), 9);
        assert_eq!(nine.regions.len(), 1);
        assert_eq!(
            nine.regions[0].ours,
            ["<<<<<<< inner\n", "=======\n", ">>>>>>> x\n"]
        );
        // Read with seven, only the inner block is one.
        let seven = parse(text.as_bytes(), MARKER_SIZE);
        assert_eq!(seven.regions.len(), 1);
        assert_eq!(seven.regions[0].start_line, 1);
        // A line that only starts like a marker is not one.
        assert!(
            parse(b"<<<<<<<x\n=======\n>>>>>>> y\n", 7)
                .regions
                .is_empty()
        );
        assert!(
            parse(b"<<<<<<< a\n========\n>>>>>>> y\n", 7)
                .regions
                .is_empty()
        );
    }

    #[test]
    fn blocks_that_are_not_closed_or_out_of_order_are_no_conflict() {
        for text in [
            "<<<<<<< a\nx\n",
            "<<<<<<< a\nx\n=======\ny\n",
            "<<<<<<< a\nx\n>>>>>>> b\n",
            "=======\n>>>>>>> b\n",
            ">>>>>>> b\n",
            "<<<<<<< a\n=======\n=======\n>>>>>>> b\n",
            "<<<<<<< a\n||||||| o\n||||||| o\n=======\n>>>>>>> b\n",
            "<<<<<<< a\n=======\n||||||| o\n>>>>>>> b\n",
            "",
            "\n",
        ] {
            assert!(
                parse(text.as_bytes(), MARKER_SIZE).regions.is_empty(),
                "{text:?}"
            );
            assert_eq!(settle(text.as_bytes(), MARKER_SIZE, 0, Take::Ours), None);
        }
        // One left open before another is opened is no block; the
        // other is.
        let text = "<<<<<<< a\nx\n<<<<<<< c\ny\n=======\nz\n>>>>>>> d\n";
        let found = parse(text.as_bytes(), MARKER_SIZE);
        assert_eq!(found.regions.len(), 1);
        assert_eq!(found.regions[0].start_line, 2);
        assert_eq!(
            settle(text.as_bytes(), MARKER_SIZE, 0, Take::Theirs).unwrap(),
            b"<<<<<<< a\nx\nz\n"
        );
        // A size of nothing finds nothing.
        assert!(parse(TWO.as_bytes(), 0).regions.is_empty());
    }

    #[test]
    fn a_last_marker_with_no_line_ending_still_closes_its_block() {
        let text = b"<<<<<<< a\nx\n=======\ny\n>>>>>>> b";
        assert_eq!(settle(text, MARKER_SIZE, 0, Take::Ours).unwrap(), b"x\n");
        assert_eq!(parse(text, MARKER_SIZE).regions[0].theirs_label, "b");
    }
}
