//! M0 spike (docs/spikes/render.md): the smallest text store that can feed a
//! render loop, so the spike can measure the path from a file on disk,
//! through the C ABI, to pixels.
//!
//! It maps the file, indexes line starts on a background thread, serves
//! borrowed line slices, and keeps edited lines in a side table. It is not
//! the editor's buffer: there is no rope, no undo, and an edit cannot add or
//! remove a line. drift-rope and drift-buffer replace it in M1.

mod mmap;
mod store;
mod style;

pub use store::SpikeText;
pub use style::{StyleKind, StyleRun, style_runs};

#[cfg(test)]
mod tests {
    use super::*;

    fn text(bytes: &[u8]) -> SpikeText {
        let text = SpikeText::from_bytes(bytes.to_vec());
        text.wait_indexed();
        text
    }

    fn all_lines(text: &SpikeText) -> Vec<String> {
        (0..text.line_count())
            .map(|n| String::from_utf8_lossy(text.line(n).expect("line in range")).into_owned())
            .collect()
    }

    #[test]
    fn an_empty_file_has_no_lines() {
        let text = text(b"");
        assert!(text.is_indexed());
        assert_eq!(text.line_count(), 0);
        assert_eq!(text.line(0), None);
    }

    #[test]
    fn lines_end_at_newlines() {
        assert_eq!(all_lines(&text(b"a\nb\n")), ["a", "b"]);
    }

    #[test]
    fn the_last_line_needs_no_newline() {
        assert_eq!(all_lines(&text(b"a\nb")), ["a", "b"]);
        assert_eq!(all_lines(&text(b"only")), ["only"]);
    }

    #[test]
    fn blank_lines_are_lines() {
        assert_eq!(all_lines(&text(b"\n\n")), ["", ""]);
        assert_eq!(all_lines(&text(b"a\n\nb\n")), ["a", "", "b"]);
    }

    #[test]
    fn a_carriage_return_before_the_newline_is_not_part_of_the_line() {
        assert_eq!(all_lines(&text(b"a\r\nb\r\n")), ["a", "b"]);
        assert_eq!(all_lines(&text(b"a\rb\n")), ["a\rb"]);
    }

    #[test]
    fn bytes_that_are_not_utf8_are_served_unchanged() {
        let text = text(b"ok\n\xff\xfe\n");
        assert_eq!(text.line(1), Some(&b"\xff\xfe"[..]));
    }

    #[test]
    fn a_line_past_the_end_is_none() {
        let text = text(b"a\nb\n");
        assert_eq!(text.line(2), None);
        assert_eq!(text.line(u64::MAX), None);
    }

    #[test]
    fn lines_serves_a_window_and_stops_at_the_end() {
        let text = text(b"0\n1\n2\n3\n4\n");
        let mut out = Vec::new();
        assert_eq!(text.lines(1, 3, &mut out), 3);
        assert_eq!(out, [&b"1"[..], b"2", b"3"]);

        out.clear();
        assert_eq!(text.lines(3, 10, &mut out), 2);
        assert_eq!(out, [&b"3"[..], b"4"]);

        out.clear();
        assert_eq!(text.lines(5, 10, &mut out), 0);
        assert_eq!(text.lines(u64::MAX, 10, &mut out), 0);
        assert!(out.is_empty());
    }

    #[test]
    fn indexing_finds_every_line_of_a_large_text() {
        // Larger than one indexing chunk, with lines of every length up to
        // 200 so chunk edges fall inside lines and on newlines.
        let mut bytes = Vec::new();
        let mut expected = 0u64;
        while bytes.len() < 5 * 1024 * 1024 {
            bytes.extend(std::iter::repeat_n(b'x', (expected % 200) as usize));
            bytes.push(b'\n');
            expected += 1;
        }
        let text = text(&bytes);
        assert_eq!(text.line_count(), expected);
        for n in [0, 1, 199, 200, 12_345, expected - 1] {
            assert_eq!(
                text.line(n).map(<[u8]>::len),
                Some((n % 200) as usize),
                "line {n}"
            );
        }
    }

    #[test]
    fn open_reads_a_file_from_disk() {
        let path =
            std::env::temp_dir().join(format!("drift-spike-text-{}.txt", std::process::id()));
        std::fs::write(&path, b"first\nsecond\n").expect("write fixture");
        let text = SpikeText::open(&path).expect("open fixture");
        text.wait_indexed();
        let lines = all_lines(&text);
        std::fs::remove_file(&path).expect("remove fixture");
        assert_eq!(lines, ["first", "second"]);
    }

    #[test]
    fn open_reports_a_missing_file() {
        let missing = std::env::temp_dir().join("drift-spike-text-does-not-exist");
        assert!(SpikeText::open(&missing).is_err());
    }

    #[test]
    fn insert_changes_only_that_line() {
        let mut text = text(b"abc\ndef\nghi\n");
        assert_eq!(text.revision(), 0);
        assert_eq!(text.insert(1, 1, b"XY"), Some(1));
        assert_eq!(all_lines(&text), ["abc", "dXYef", "ghi"]);
        assert_eq!(text.revision(), 1);
    }

    #[test]
    fn inserts_into_the_same_line_accumulate() {
        let mut text = text(b"abc\n");
        assert_eq!(text.insert(0, 0, b"1"), Some(1));
        assert_eq!(text.insert(0, 4, b"2"), Some(2));
        assert_eq!(text.insert(0, 2, b"3"), Some(3));
        assert_eq!(all_lines(&text), ["1a3bc2"]);
    }

    #[test]
    fn insert_past_the_end_of_the_line_appends() {
        let mut text = text(b"abc\n");
        assert_eq!(text.insert(0, 99, b"!"), Some(1));
        assert_eq!(all_lines(&text), ["abc!"]);
    }

    #[test]
    fn insert_into_a_missing_line_changes_nothing() {
        let mut text = text(b"abc\n");
        assert_eq!(text.insert(1, 0, b"x"), None);
        assert_eq!(text.revision(), 0);
        assert_eq!(all_lines(&text), ["abc"]);
    }

    #[test]
    fn an_edited_line_shows_up_in_a_window() {
        let mut text = text(b"0\n1\n2\n");
        text.insert(1, 1, b"!").expect("line exists");
        let mut out = Vec::new();
        text.lines(0, 3, &mut out);
        assert_eq!(out, [&b"0"[..], b"1!", b"2"]);
    }
}
