//! The rope's contract, checked against `String`, which is the model: after
//! any sequence of edits a rope must hold the same text as a `String` given
//! the same edits, and must answer every count and conversion the way the
//! standard library does for that text.

use drift_rope::Rope;

/// Text with every UTF-8 width and plenty of newlines.
const SAMPLE: &str = "ascii line\n\u{e9}t\u{e9} caf\u{e9}\n\u{4e2d}\u{6587}\n\u{1F600} emoji \u{1F469}\u{200D}\u{1F4BB}\n\nlast";

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

fn newlines(text: &str) -> usize {
    text.matches('\n').count()
}

/// Every count and conversion, compared with the model.
fn assert_matches(rope: &Rope, model: &str) {
    rope.check_invariants().expect("rope invariants");
    assert_eq!(rope.to_string(), model);
    assert_eq!(rope.len_bytes(), model.len());
    assert_eq!(rope.len_utf16(), utf16_len(model));
    assert_eq!(rope.len_lines(), newlines(model) + 1);
    assert_eq!(rope.is_empty(), model.is_empty());
}

/// Offsets worth probing in `model`: every char boundary if it is short,
/// otherwise a spread of them.
fn boundaries(model: &str) -> Vec<usize> {
    let all: Vec<usize> = model
        .char_indices()
        .map(|(i, _)| i)
        .chain([model.len()])
        .collect();
    if all.len() <= 400 {
        return all;
    }
    let step = all.len() / 200;
    all.iter()
        .copied()
        .step_by(step)
        .chain([model.len()])
        .collect()
}

fn assert_conversions(rope: &Rope, model: &str) {
    for offset in boundaries(model) {
        let before = &model[..offset];
        assert_eq!(
            rope.byte_to_line(offset),
            newlines(before),
            "byte_to_line({offset})"
        );
        assert_eq!(
            rope.byte_to_utf16(offset),
            utf16_len(before),
            "byte_to_utf16({offset})"
        );
        assert_eq!(
            rope.utf16_to_byte(utf16_len(before)),
            offset,
            "utf16_to_byte at byte {offset}"
        );
        assert!(rope.is_char_boundary(offset), "is_char_boundary({offset})");
    }
    let mut start = 0;
    for (line, text) in model.split('\n').enumerate() {
        assert_eq!(rope.line_to_byte(line), start, "line_to_byte({line})");
        assert_eq!(
            rope.line_range(line),
            start..start + text.len(),
            "line_range({line})"
        );
        start += text.len() + 1;
    }
}

/// A small deterministic generator, so a failure reproduces.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound.max(1) as u64) as usize
    }

    /// A char boundary of `model`, anywhere from start to end.
    fn boundary(&mut self, model: &str) -> usize {
        let mut offset = self.below(model.len() + 1);
        while !model.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }

    fn text(&mut self, max_chars: usize) -> String {
        const ALPHABET: &[char] = &[
            'a',
            'b',
            'z',
            ' ',
            ' ',
            '\n',
            '\n',
            '\t',
            '\u{e9}',
            '\u{4e2d}',
            '\u{1F600}',
            '\u{200D}',
            '0',
            '(',
            ')',
            '"',
        ];
        (0..self.below(max_chars + 1))
            .map(|_| ALPHABET[self.below(ALPHABET.len())])
            .collect()
    }
}

#[test]
fn an_empty_rope_is_one_empty_line() {
    let rope = Rope::new();
    assert_matches(&rope, "");
    assert_eq!(rope.line_range(0), 0..0);
    assert_eq!(rope.line_to_byte(0), 0);
    assert_eq!(rope.byte_to_line(0), 0);
}

#[test]
fn from_str_holds_the_text() {
    let rope = Rope::from(SAMPLE);
    assert_matches(&rope, SAMPLE);
    assert_conversions(&rope, SAMPLE);
}

#[test]
fn from_str_holds_text_of_every_size_around_the_leaf_limit() {
    for len in [
        1, 2, 3, 500, 511, 512, 513, 1023, 1024, 1025, 2047, 2048, 2049, 4096, 9000, 70_000,
    ] {
        // Mixed widths so leaf cuts land inside multi-byte characters.
        let model: String = SAMPLE.chars().cycle().take(len).collect();
        let rope = Rope::from(model.as_str());
        assert_matches(&rope, &model);
        assert_conversions(&rope, &model);
    }
}

#[test]
fn insert_puts_text_at_the_offset() {
    let mut rope = Rope::from("hello world");
    rope.insert(5, ",");
    assert_matches(&rope, "hello, world");
    rope.insert(0, ">> ");
    assert_matches(&rope, ">> hello, world");
    rope.insert(rope.len_bytes(), " <<");
    assert_matches(&rope, ">> hello, world <<");
    rope.insert(3, "");
    assert_matches(&rope, ">> hello, world <<");
}

#[test]
fn insert_into_an_empty_rope() {
    let mut rope = Rope::new();
    rope.insert(0, "a\nb");
    assert_matches(&rope, "a\nb");
}

#[test]
fn insert_past_the_end_appends() {
    let mut rope = Rope::from("abc");
    rope.insert(99, "!");
    assert_matches(&rope, "abc!");
}

#[test]
fn insert_inside_a_character_lands_before_it() {
    // U+00E9 is two bytes at 1..3.
    let mut rope = Rope::from("a\u{e9}b");
    rope.insert(2, "X");
    assert_matches(&rope, "aX\u{e9}b");
}

#[test]
fn remove_takes_the_range_out() {
    let mut rope = Rope::from("hello, world");
    rope.remove(5..7);
    assert_matches(&rope, "helloworld");
    rope.remove(0..5);
    assert_matches(&rope, "world");
    rope.remove(4..5);
    assert_matches(&rope, "worl");
    rope.remove(2..2);
    assert_matches(&rope, "worl");
    rope.remove(0..4);
    assert_matches(&rope, "");
}

#[test]
fn remove_clamps_to_the_text_and_to_whole_characters() {
    let mut rope = Rope::from("a\u{e9}b");
    rope.remove(3..99);
    assert_matches(&rope, "a\u{e9}");
    // 2 is inside the two-byte character; both ends floor to 1.
    rope.remove(2..2);
    assert_matches(&rope, "a\u{e9}");
    rope.remove(0..2);
    assert_matches(&rope, "\u{e9}");
}

#[test]
#[allow(clippy::reversed_empty_ranges)]
fn remove_of_a_backwards_range_does_nothing() {
    let mut rope = Rope::from("abc");
    rope.remove(2..1);
    assert_matches(&rope, "abc");
}

#[test]
fn replace_swaps_a_range_for_text() {
    let mut rope = Rope::from("one two three");
    rope.replace(4..7, "2");
    assert_matches(&rope, "one 2 three");
    rope.replace(0..0, "> ");
    assert_matches(&rope, "> one 2 three");
    rope.replace(2..13, "");
    assert_matches(&rope, "> ");
}

#[test]
fn edits_that_cross_many_leaves() {
    let mut model: String = SAMPLE.chars().cycle().take(50_000).collect();
    let mut rope = Rope::from(model.as_str());

    let (start, end) = {
        let mut random = Random(7);
        let a = random.boundary(&model);
        let b = random.boundary(&model);
        (a.min(b), a.max(b))
    };
    model.replace_range(start..end, "");
    rope.remove(start..end);
    assert_matches(&rope, &model);

    let big: String = "line of text\n".repeat(4000);
    model.insert_str(start, &big);
    rope.insert(start, &big);
    assert_matches(&rope, &model);
    assert_conversions(&rope, &model);
}

#[test]
fn a_clone_is_a_snapshot() {
    let mut rope = Rope::from(SAMPLE.repeat(100).as_str());
    let snapshot = rope.clone();
    rope.insert(10, "changed");
    rope.remove(100..2000);
    assert_matches(&snapshot, &SAMPLE.repeat(100));
    assert_ne!(rope.to_string(), snapshot.to_string());
}

#[test]
fn slice_is_the_substring() {
    let model: String = SAMPLE.chars().cycle().take(20_000).collect();
    let rope = Rope::from(model.as_str());
    let mut random = Random(11);
    for _ in 0..200 {
        let a = random.boundary(&model);
        let b = random.boundary(&model);
        let (start, end) = (a.min(b), a.max(b));
        let slice = rope.slice(start..end);
        assert_matches(&slice, &model[start..end]);
        assert_eq!(rope.slice_to_string(start..end), &model[start..end]);
    }
    assert_matches(&rope.slice(0..rope.len_bytes()), &model);
    assert_matches(&rope.slice(5..5), "");
}

#[test]
fn chunks_cover_a_range_exactly() {
    let model: String = SAMPLE.chars().cycle().take(20_000).collect();
    let rope = Rope::from(model.as_str());
    let mut random = Random(13);
    for _ in 0..200 {
        let a = random.boundary(&model);
        let b = random.boundary(&model);
        let (start, end) = (a.min(b), a.max(b));
        let chunks: Vec<&str> = rope.chunks(start..end).collect();
        assert_eq!(chunks.concat(), &model[start..end]);
        assert!(
            chunks.iter().all(|chunk| !chunk.is_empty()),
            "no empty chunks"
        );
    }
    assert_eq!(rope.chunks(0..0).count(), 0);
}

#[test]
fn equality_is_about_the_text_not_the_tree() {
    let model: String = SAMPLE.chars().cycle().take(5_000).collect();
    let built = Rope::from(model.as_str());
    let mut grown = Rope::new();
    for ch in model.chars() {
        grown.insert(grown.len_bytes(), ch.encode_utf8(&mut [0; 4]));
    }
    assert_eq!(built, grown);
    grown.insert(0, "x");
    assert_ne!(built, grown);
}

#[test]
fn lines_past_the_end_clamp_to_the_end() {
    let rope = Rope::from("a\nbb\n");
    assert_eq!(rope.len_lines(), 3);
    assert_eq!(rope.line_range(2), 5..5);
    assert_eq!(rope.line_to_byte(3), 5);
    assert_eq!(rope.line_to_byte(99), 5);
    assert_eq!(rope.line_range(99), 5..5);
    assert_eq!(rope.byte_to_line(99), 2);
}

#[test]
fn utf16_offsets_inside_a_surrogate_pair_land_before_the_character() {
    // "a" + U+1F600 (4 bytes, 2 units) + "b"
    let rope = Rope::from("a\u{1F600}b");
    assert_eq!(rope.utf16_to_byte(0), 0);
    assert_eq!(rope.utf16_to_byte(1), 1);
    assert_eq!(rope.utf16_to_byte(2), 1);
    assert_eq!(rope.utf16_to_byte(3), 5);
    assert_eq!(rope.utf16_to_byte(4), 6);
    assert_eq!(rope.utf16_to_byte(99), 6);
    assert_eq!(rope.byte_to_utf16(99), 4);
}

#[test]
fn char_boundaries() {
    let rope = Rope::from("a\u{e9}\u{1F600}");
    let on: Vec<usize> = (0..=8)
        .filter(|&offset| rope.is_char_boundary(offset))
        .collect();
    assert_eq!(on, [0, 1, 3, 7]);
    assert_eq!(rope.floor_char_boundary(2), 1);
    assert_eq!(rope.floor_char_boundary(6), 3);
    assert_eq!(rope.floor_char_boundary(7), 7);
    assert_eq!(rope.floor_char_boundary(99), 7);
    assert_eq!(rope.char_at(1), Some('\u{e9}'));
    assert_eq!(rope.char_at(3), Some('\u{1F600}'));
    assert_eq!(rope.char_at(7), None);
}

#[test]
fn random_edits_match_a_string() {
    for seed in [1, 2, 3, 0xDEAD_BEEF, 0x1234_5678_9ABC] {
        let mut random = Random(seed);
        let mut model = String::new();
        let mut rope = Rope::new();
        for step in 0..3000 {
            match random.below(10) {
                // Mostly small inserts, as typing is.
                0..=4 => {
                    let at = random.boundary(&model);
                    let text = random.text(6);
                    model.insert_str(at, &text);
                    rope.insert(at, &text);
                }
                5 => {
                    let at = random.boundary(&model);
                    let text = random.text(3000);
                    model.insert_str(at, &text);
                    rope.insert(at, &text);
                }
                6..=7 => {
                    let a = random.boundary(&model);
                    let b = (a + random.below(40)).min(model.len());
                    let b = (b..=model.len())
                        .find(|&o| model.is_char_boundary(o))
                        .unwrap_or(model.len());
                    model.replace_range(a..b, "");
                    rope.remove(a..b);
                }
                8 => {
                    let a = random.boundary(&model);
                    let b = random.boundary(&model);
                    let (start, end) = (a.min(b), a.max(b));
                    // Keep the text from shrinking to nothing every time.
                    let end = end.min(start + 5000);
                    let end = (0..=end)
                        .rev()
                        .find(|&o| model.is_char_boundary(o))
                        .unwrap_or(start)
                        .max(start);
                    model.replace_range(start..end, "");
                    rope.remove(start..end);
                }
                _ => {
                    let a = random.boundary(&model);
                    let b = (a + random.below(20)).min(model.len());
                    let b = (0..=b)
                        .rev()
                        .find(|&o| model.is_char_boundary(o))
                        .unwrap_or(a)
                        .max(a);
                    let text = random.text(30);
                    model.replace_range(a..b, &text);
                    rope.replace(a..b, &text);
                }
            }
            if step % 97 == 0 {
                assert_matches(&rope, &model);
                assert_conversions(&rope, &model);
            }
        }
        assert_matches(&rope, &model);
        assert_conversions(&rope, &model);
    }
}

#[test]
fn the_tree_stays_shallow_under_typing() {
    // 60,000 single characters typed at random places.
    let mut random = Random(99);
    let mut rope = Rope::new();
    for len in 0..60_000 {
        rope.insert(random.below(len + 1), "x");
    }
    rope.check_invariants().expect("rope invariants");
    assert_eq!(rope.len_bytes(), 60_000);
    // 60 KB is about 120 half-full leaves; that fits in three levels.
    assert!(rope.height() <= 4, "height {}", rope.height());
}

#[test]
fn a_large_text_builds_and_edits() {
    // About 8 MB.
    let model: String = "the quick brown fox jumps over the lazy dog \u{1F600}\n".repeat(160_000);
    let mut rope = Rope::from(model.as_str());
    assert_eq!(rope.len_bytes(), model.len());
    assert_eq!(rope.len_lines(), 160_001);
    assert_eq!(rope.len_utf16(), utf16_len(&model));
    rope.check_invariants().expect("rope invariants");
    assert!(rope.height() <= 6, "height {}", rope.height());

    let middle = rope.line_to_byte(80_000);
    assert_eq!(middle, 80_000 * (model.len() / 160_000));
    rope.insert(middle, "inserted\n");
    assert_eq!(rope.len_lines(), 160_002);
    assert_eq!(rope.slice_to_string(middle..middle + 9), "inserted\n");
    assert_eq!(rope.byte_to_line(middle + 9), 80_001);
    rope.check_invariants().expect("rope invariants");
}

/// What two strings start with in common, in bytes.
fn shared_start(a: &str, b: &str) -> usize {
    a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count()
}

/// What two strings end with in common, in bytes.
fn shared_end(a: &str, b: &str) -> usize {
    a.bytes()
        .rev()
        .zip(b.bytes().rev())
        .take_while(|(x, y)| x == y)
        .count()
}

#[test]
fn what_two_ropes_have_in_common_at_each_end() {
    let rope = Rope::from(SAMPLE);
    assert_eq!(rope.common_prefix(&rope.clone()), SAMPLE.len());
    assert_eq!(rope.common_suffix(&rope.clone(), usize::MAX), SAMPLE.len());
    assert_eq!(Rope::new().common_prefix(&rope), 0);
    assert_eq!(rope.common_suffix(&Rope::new(), usize::MAX), 0);
    // No further back than asked.
    assert_eq!(rope.common_suffix(&rope.clone(), 3), 3);

    for seed in [7, 8, 9, 0xFEED, 0xC0FF_EE00] {
        let mut random = Random(seed);
        let mut model = random.text(5000);
        let mut rope = Rope::from(model.as_str());
        for _ in 0..200 {
            let (before, was) = (rope.clone(), model.clone());
            let a = random.boundary(&model);
            let b = random.boundary(&model);
            let (start, end) = (a.min(b), a.max(b).min(a.min(b) + 50));
            let end = (0..=end)
                .rev()
                .find(|&o| model.is_char_boundary(o))
                .unwrap_or(start)
                .max(start);
            let text = random.text(8);
            model.replace_range(start..end, &text);
            rope.replace(start..end, &text);
            assert_eq!(rope.common_prefix(&before), shared_start(&model, &was));
            assert_eq!(before.common_prefix(&rope), shared_start(&model, &was));
            let most = random.below(model.len() + 2);
            assert_eq!(
                rope.common_suffix(&before, most),
                shared_end(&model, &was).min(most)
            );
            // The same text, cut into leaves another way.
            let again = Rope::from(model.as_str());
            assert_eq!(rope.common_prefix(&again), model.len());
            assert_eq!(again.common_suffix(&rope, usize::MAX), model.len());
        }
    }
}

#[test]
fn a_text_large_enough_to_build_in_parallel_holds_it_exactly() {
    // Characters of every width at every offset modulo four, so the cuts
    // between leaves, and between the runs built side by side, fall beside
    // characters of every width.
    let model = large_mixed_text();
    let rope = Rope::from(model.as_str());
    assert_matches(&rope, &model);
    assert_conversions(&rope, &model);
    assert!(rope.height() <= 7, "height {}", rope.height());
}

#[test]
fn utf16_counts_are_right_for_every_length_and_width() {
    // Lengths on both sides of any block the counting is done in.
    let pieces = ["x", "\u{e9}", "\u{4e2d}", "\u{1F600}", "\n"];
    for (offset, _) in pieces.iter().enumerate() {
        let mut model = String::new();
        for step in 0..700 {
            model.push_str(pieces[(step * 3 + offset) % pieces.len()]);
            let rope = Rope::from(model.as_str());
            assert_eq!(rope.len_utf16(), utf16_len(&model), "{model:?}");
            assert_eq!(rope.len_lines(), newlines(&model) + 1);
        }
    }
}

/// About 12 MB with characters of every width, enough to be built on
/// several threads.
fn large_mixed_text() -> String {
    let pieces = ["a", "\u{e9}", "\u{4e2d}", "\u{1F600}", "\n", "bc"];
    let mut model = String::new();
    let mut step = 0usize;
    while model.len() < 12 << 20 {
        model.push_str(pieces[step % pieces.len()]);
        if step.is_multiple_of(7) {
            model.push_str(pieces[(step / 7) % pieces.len()]);
        }
        step += 1;
    }
    model
}

#[test]
fn from_utf8_holds_text_of_every_size_around_the_leaf_limit() {
    for len in [
        0, 1, 2, 1023, 1024, 1025, 1500, 2047, 2048, 2049, 4096, 9000,
    ] {
        let model: String = "ab\u{e9}\u{1F600}\n".chars().cycle().take(len).collect();
        let rope = Rope::from_utf8(model.as_bytes()).expect("valid UTF-8 builds");
        assert_matches(&rope, &model);
    }
}

#[test]
fn from_utf8_builds_a_large_text_the_same_as_from_str() {
    let model = large_mixed_text();
    let rope = Rope::from_utf8(model.as_bytes()).expect("valid UTF-8 builds");
    assert_matches(&rope, &model);
    assert_conversions(&rope, &model);
    assert_eq!(rope, Rope::from(model.as_str()));
}

#[test]
fn from_utf8_refuses_bytes_that_are_not_utf8_wherever_they_are() {
    let model = large_mixed_text();
    // At the start, in the middle (inside some thread's run), at the end.
    for at in [0, model.len() / 2, model.len() - 1] {
        let mut bytes = model.clone().into_bytes();
        bytes[at] = 0xFF;
        assert!(Rope::from_utf8(&bytes).is_none(), "0xFF at {at}");
    }
    // A character cut short at the very end, and one cut short in a small
    // text.
    let mut bytes = model.clone().into_bytes();
    bytes.extend_from_slice(&[0xF0, 0x9F]);
    assert!(Rope::from_utf8(&bytes).is_none());
    assert!(Rope::from_utf8(b"ok \xE2\x9C").is_none());
    // Lone continuation bytes, more than a character could hold.
    let mut bytes = vec![b'a'; 5000];
    bytes[2000..2010].fill(0x80);
    assert!(Rope::from_utf8(&bytes).is_none());
}

// MARK: Reading straight into a rope

/// Reads from `bytes` as a file would, giving back at most `most` bytes a
/// call, so every way a read can come up short is gone through.
fn reader(bytes: &[u8], most: usize) -> impl Fn(u64, &mut [u8]) -> std::io::Result<usize> + Sync {
    move |at, into| {
        let at = usize::try_from(at).expect("offset fits");
        let available = bytes.len().saturating_sub(at).min(into.len()).min(most);
        into[..available].copy_from_slice(&bytes[at..at + available]);
        Ok(available)
    }
}

#[test]
fn read_utf8_builds_what_from_utf8_builds() {
    let large = large_mixed_text();
    for model in [
        String::new(),
        "x".into(),
        "ab\u{1F600}\n".repeat(700),
        large,
    ] {
        for most in [usize::MAX, 4096, 777] {
            let rope =
                Rope::read_utf8(model.len() as u64, reader(model.as_bytes(), most), |_| true)
                    .expect("reads")
                    .expect("valid UTF-8 builds");
            assert_matches(&rope, &model);
        }
    }
}

#[test]
fn read_utf8_gives_none_for_bytes_that_are_not_utf8_or_text_refused() {
    let model = large_mixed_text();
    let mut bytes = model.clone().into_bytes();
    let middle = bytes.len() / 2;
    bytes[middle] = 0xFF;
    let read = Rope::read_utf8(bytes.len() as u64, reader(&bytes, usize::MAX), |_| true);
    assert!(read.expect("reads").is_none());

    // Refused wherever it is: here, any carriage return.
    let mut with_cr = model.clone();
    with_cr.insert(model.floor_char_boundary(model.len() - 10), '\r');
    let read = Rope::read_utf8(
        with_cr.len() as u64,
        reader(with_cr.as_bytes(), 9000),
        |text| !text.contains('\r'),
    );
    assert!(read.expect("reads").is_none());
}

#[test]
fn read_utf8_passes_on_a_failed_read_and_a_file_that_got_shorter() {
    let model = large_mixed_text();
    let failing = |at: u64, into: &mut [u8]| {
        if at > 5 << 20 {
            Err(std::io::Error::other("disk gone"))
        } else {
            reader(model.as_bytes(), usize::MAX)(at, into)
        }
    };
    let read = Rope::read_utf8(model.len() as u64, failing, |_| true);
    assert_eq!(read.err().map(|e| e.to_string()), Some("disk gone".into()));

    // Said to be longer than it is: the reads run out.
    let read = Rope::read_utf8(
        model.len() as u64 + 100,
        reader(model.as_bytes(), usize::MAX),
        |_| true,
    );
    assert_eq!(
        read.err().map(|e| e.kind()),
        Some(std::io::ErrorKind::UnexpectedEof)
    );
}
