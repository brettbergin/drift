//! Reading and writing files: a file opened and saved without edits must
//! come back byte for byte, whatever its encoding and line endings; a save
//! must never leave a half-written file; and drift must notice when the
//! file changed underneath it.

use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use drift_buffer::file::{
    DiskState, Encoding, FileFormat, LineEnding, Loading, decode, disk_state, encode, load, save,
};
use drift_rope::Rope;

/// A fresh empty directory, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "drift-buffer-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create scratch directory");
        Self(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.0)
            .expect("list scratch directory")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const UTF8: FileFormat = FileFormat {
    encoding: Encoding::Utf8,
    line_ending: LineEnding::Lf,
};

fn utf16(text: &str, little_endian: bool) -> Vec<u8> {
    let mut bytes = if little_endian {
        vec![0xFF, 0xFE]
    } else {
        vec![0xFE, 0xFF]
    };
    for unit in text.encode_utf16() {
        bytes.extend(if little_endian {
            unit.to_le_bytes()
        } else {
            unit.to_be_bytes()
        });
    }
    bytes
}

// MARK: Decoding

#[test]
fn utf8_is_read_as_utf8() {
    let decoded = decode("h\u{e9}llo \u{1F600}\n".as_bytes());
    assert_eq!(decoded.text, "h\u{e9}llo \u{1F600}\n");
    assert_eq!(decoded.format, UTF8);
    assert!(!decoded.is_binary);
}

#[test]
fn an_empty_file_is_empty_utf8() {
    let decoded = decode(b"");
    assert_eq!(decoded.text, "");
    assert_eq!(decoded.format, UTF8);
    assert!(!decoded.is_binary);
}

#[test]
fn a_byte_order_mark_is_noted_and_not_part_of_the_text() {
    let decoded = decode(b"\xEF\xBB\xBFhi\n");
    assert_eq!(decoded.text, "hi\n");
    assert_eq!(decoded.format.encoding, Encoding::Utf8Bom);
}

#[test]
fn utf16_with_a_byte_order_mark_is_read() {
    let text = "h\u{e9}llo \u{1F600}\n";
    let little = decode(&utf16(text, true));
    assert_eq!(little.text, text);
    assert_eq!(little.format.encoding, Encoding::Utf16Le);
    assert!(
        !little.is_binary,
        "the zero bytes of UTF-16 do not make it binary"
    );
    let big = decode(&utf16(text, false));
    assert_eq!(big.text, text);
    assert_eq!(big.format.encoding, Encoding::Utf16Be);
}

#[test]
fn bytes_that_are_not_utf8_are_read_as_latin1() {
    let decoded = decode(b"caf\xE9\n");
    assert_eq!(decoded.text, "caf\u{e9}\n");
    assert_eq!(decoded.format.encoding, Encoding::Latin1);
}

#[test]
fn a_file_with_zero_bytes_is_flagged_binary() {
    assert!(decode(b"\x7FELF\x00\x01\x02").is_binary);
    assert!(decode(b"text\x00more").is_binary);
    assert!(!decode(b"plain text\n").is_binary);
}

// MARK: Line endings

#[test]
fn windows_line_endings_are_noted_and_normalized() {
    let decoded = decode(b"a\r\nb\r\n");
    assert_eq!(decoded.text, "a\nb\n");
    assert_eq!(decoded.format.line_ending, LineEnding::Crlf);
}

#[test]
fn mixed_line_endings_are_left_exactly_as_they_are() {
    let decoded = decode(b"a\nb\r\nc");
    assert_eq!(decoded.text, "a\nb\r\nc");
    assert_eq!(decoded.format.line_ending, LineEnding::Mixed);
}

#[test]
fn a_lone_carriage_return_is_just_a_character() {
    let decoded = decode(b"a\rb\n");
    assert_eq!(decoded.text, "a\rb\n");
    assert_eq!(decoded.format.line_ending, LineEnding::Lf);
    // And it does not stop a file from being CR LF.
    let decoded = decode(b"a\rb\r\n");
    assert_eq!(decoded.text, "a\rb\n");
    assert_eq!(decoded.format.line_ending, LineEnding::Crlf);
}

// MARK: Encoding

#[test]
fn encoding_writes_the_noted_format() {
    let rope = Rope::from("a\n\u{e9}\n");
    let crlf = FileFormat {
        encoding: Encoding::Utf8,
        line_ending: LineEnding::Crlf,
    };
    assert_eq!(
        encode(&rope, crlf).expect("utf8"),
        "a\r\n\u{e9}\r\n".as_bytes()
    );
    let bom = FileFormat {
        encoding: Encoding::Utf8Bom,
        line_ending: LineEnding::Lf,
    };
    assert_eq!(
        encode(&rope, bom).expect("utf8 bom"),
        b"\xEF\xBB\xBFa\n\xC3\xA9\n"
    );
    let latin = FileFormat {
        encoding: Encoding::Latin1,
        line_ending: LineEnding::Lf,
    };
    assert_eq!(encode(&rope, latin).expect("latin1"), b"a\n\xE9\n");
    let wide = FileFormat {
        encoding: Encoding::Utf16Le,
        line_ending: LineEnding::Crlf,
    };
    assert_eq!(
        encode(&rope, wide).expect("utf16"),
        utf16("a\r\n\u{e9}\r\n", true)
    );
}

#[test]
fn latin1_cannot_encode_text_outside_it() {
    let latin = FileFormat {
        encoding: Encoding::Latin1,
        line_ending: LineEnding::Lf,
    };
    assert!(encode(&Rope::from("price: 5\u{20AC}"), latin).is_none());
    assert!(encode(&Rope::from("\u{ff}"), latin).is_some());
    assert!(encode(&Rope::from("\u{100}"), latin).is_none());
}

#[test]
fn a_file_decoded_and_encoded_again_is_byte_identical() {
    let cases: Vec<Vec<u8>> = vec![
        b"".to_vec(),
        b"no newline".to_vec(),
        "unix\nlines \u{1F600}\n".as_bytes().to_vec(),
        b"windows\r\nlines\r\n".to_vec(),
        b"windows\r\nno final newline".to_vec(),
        b"mixed\nlines\r\nhere\n".to_vec(),
        b"lone\rreturn\n".to_vec(),
        b"lone\rreturn\r\n".to_vec(),
        b"\xEF\xBB\xBFwith bom\r\n".to_vec(),
        utf16("wide \u{1F600}\r\ntext\r\n", true),
        utf16("wide\ntext", false),
        b"latin1 caf\xE9\r\n".to_vec(),
        (0u8..=255).collect(),
        b"\xff\xfe".to_vec(),
        b"\xef\xbb".to_vec(),
    ];
    for bytes in cases {
        let decoded = decode(&bytes);
        let again = encode(&Rope::from(decoded.text.as_str()), decoded.format)
            .expect("what was decoded can be encoded");
        assert_eq!(
            again,
            bytes,
            "round trip of {:?} via {:?}",
            String::from_utf8_lossy(&bytes),
            decoded.format
        );
    }
}

// MARK: Loading and saving

#[test]
fn load_reads_text_format_and_stamp() {
    let scratch = Scratch::new();
    let path = scratch.path("a.txt");
    fs::write(&path, b"one\r\ntwo\r\n").expect("write fixture");
    let loaded = load(&path).expect("load");
    assert_eq!(loaded.text.to_string(), "one\ntwo\n");
    assert_eq!(
        loaded.format,
        FileFormat {
            encoding: Encoding::Utf8,
            line_ending: LineEnding::Crlf
        }
    );
    assert!(!loaded.is_binary);
    assert_eq!(disk_state(&path, &loaded.stamp), DiskState::Unchanged);
}

#[test]
fn load_reports_what_cannot_be_read() {
    let scratch = Scratch::new();
    assert_eq!(
        load(&scratch.path("missing.txt")).err().map(|e| e.kind()),
        Some(std::io::ErrorKind::NotFound)
    );
    assert!(load(&scratch.0).is_err(), "a directory is not a file");
}

#[test]
fn save_writes_a_new_file() {
    let scratch = Scratch::new();
    let path = scratch.path("new.txt");
    let saved = save(&path, &Rope::from("hello\n"), UTF8).expect("save");
    assert_eq!(fs::read(&path).expect("read back"), b"hello\n");
    assert_eq!(saved.format, UTF8);
    assert_eq!(disk_state(&path, &saved.stamp), DiskState::Unchanged);
    assert_eq!(scratch.names(), ["new.txt"], "nothing else left behind");
}

#[cfg(unix)]
#[test]
fn save_replaces_an_existing_file_and_keeps_its_permissions() {
    let scratch = Scratch::new();
    let path = scratch.path("script.sh");
    fs::write(&path, b"old contents that are longer than the new ones\n").expect("write fixture");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o750)).expect("chmod");
    save(&path, &Rope::from("new\n"), UTF8).expect("save");
    assert_eq!(fs::read(&path).expect("read back"), b"new\n");
    assert_eq!(
        fs::metadata(&path).expect("stat").permissions().mode() & 0o777,
        0o750
    );
    assert_eq!(
        scratch.names(),
        ["script.sh"],
        "no temporary file left behind"
    );
}

#[cfg(unix)]
#[test]
fn save_writes_through_a_symlink_and_leaves_the_link() {
    let scratch = Scratch::new();
    let target = scratch.path("real.txt");
    let link = scratch.path("link.txt");
    fs::write(&target, b"old\n").expect("write fixture");
    std::os::unix::fs::symlink(&target, &link).expect("symlink");
    save(&link, &Rope::from("new\n"), UTF8).expect("save");
    assert_eq!(fs::read(&target).expect("read target"), b"new\n");
    assert!(
        fs::symlink_metadata(&link)
            .expect("lstat")
            .file_type()
            .is_symlink()
    );
    assert_eq!(scratch.names(), ["link.txt", "real.txt"]);
}

#[test]
fn save_into_a_missing_directory_fails_and_creates_nothing() {
    let scratch = Scratch::new();
    let path = scratch.path("no-such-dir/file.txt");
    assert!(save(&path, &Rope::from("x"), UTF8).is_err());
    assert!(scratch.names().is_empty());
}

#[test]
fn save_keeps_the_format() {
    let scratch = Scratch::new();
    let path = scratch.path("win.txt");
    let format = FileFormat {
        encoding: Encoding::Utf8Bom,
        line_ending: LineEnding::Crlf,
    };
    let saved = save(&path, &Rope::from("a\nb\n"), format).expect("save");
    assert_eq!(
        fs::read(&path).expect("read back"),
        b"\xEF\xBB\xBFa\r\nb\r\n"
    );
    assert_eq!(saved.format, format);
}

#[test]
fn save_as_latin1_falls_back_to_utf8_when_the_text_does_not_fit() {
    let scratch = Scratch::new();
    let path = scratch.path("legacy.txt");
    let latin = FileFormat {
        encoding: Encoding::Latin1,
        line_ending: LineEnding::Lf,
    };
    let saved = save(&path, &Rope::from("5\u{20AC}\n"), latin).expect("save");
    assert_eq!(
        fs::read(&path).expect("read back"),
        "5\u{20AC}\n".as_bytes()
    );
    assert_eq!(
        saved.format.encoding,
        Encoding::Utf8,
        "the caller is told the encoding changed"
    );
}

#[test]
fn a_large_file_survives_load_and_save() {
    let scratch = Scratch::new();
    let path = scratch.path("big.log");
    let bytes: Vec<u8> = "2026-11-29 worker \u{1F600} request ok\r\n"
        .repeat(120_000)
        .into_bytes();
    fs::write(&path, &bytes).expect("write fixture");
    let loaded = load(&path).expect("load");
    assert_eq!(loaded.text.len_lines(), 120_001);
    let copy = scratch.path("copy.log");
    save(&copy, &loaded.text, loaded.format).expect("save");
    assert!(
        fs::read(&copy).expect("read back") == bytes,
        "the copy differs from the original"
    );
}

#[test]
fn load_reads_every_kind_of_file_as_decode_does() {
    // Large enough to be built on several threads, so whichever way load
    // takes, it must land where decode does.
    let line = "2026-12-05 worker caf\u{e9} \u{1F600} request ok\n";
    let large = line.repeat(120_000);
    let mut not_utf8 = large.clone().into_bytes();
    let middle = not_utf8.len() / 2;
    not_utf8[middle] = 0xE9;
    let mut nul_at_start = large.clone().into_bytes();
    nul_at_start[10] = 0;
    let mut with_bom = b"\xEF\xBB\xBF".to_vec();
    with_bom.extend_from_slice(large.as_bytes());
    let mut mixed = large.replace('\n', "\r\n").into_bytes();
    mixed.extend_from_slice(b"last\n");
    let mut lone_cr = large.clone().into_bytes();
    lone_cr[middle] = b'\r';
    let fixtures: Vec<(&str, Vec<u8>)> = vec![
        ("utf8", large.clone().into_bytes()),
        ("not utf8 halfway", not_utf8),
        ("nul near the start", nul_at_start),
        ("byte order mark", with_bom),
        ("crlf", large.replace('\n', "\r\n").into_bytes()),
        ("mixed", mixed),
        ("lone cr", lone_cr),
        ("utf16", utf16(&line.repeat(1000), true)),
        ("small", b"one\ntwo".to_vec()),
        ("empty", Vec::new()),
    ];
    let scratch = Scratch::new();
    for (name, bytes) in fixtures {
        let path = scratch.path("fixture.txt");
        fs::write(&path, &bytes).expect("write fixture");
        let loaded = load(&path).expect("load");
        let decoded = decode(&bytes);
        loaded.text.check_invariants().expect("rope invariants");
        assert!(
            loaded.text.to_string() == decoded.text,
            "{name}: text differs"
        );
        assert_eq!(loaded.format, decoded.format, "{name}");
        assert_eq!(loaded.is_binary, decoded.is_binary, "{name}");
    }
}

#[test]
fn a_load_in_the_background_ends_as_load_does_and_counts_its_way_there() {
    let scratch = Scratch::new();
    let path = scratch.path("big.log");
    let text = "2026-12-05 worker caf\u{e9} \u{1F600} request ok\n".repeat(200_000);
    fs::write(&path, &text).expect("write fixture");
    let loading = Loading::start(&path);
    assert_eq!(loading.total(), Some(text.len() as u64));
    let loaded = loading.wait().expect("load");
    assert!(loaded.text.to_string() == text, "the text differs");
    assert_eq!(loaded.format.line_ending, LineEnding::Lf);
    assert_eq!(disk_state(&path, &loaded.stamp), DiskState::Unchanged);
}

#[test]
fn a_load_in_the_background_can_be_asked_whether_it_is_done() {
    let scratch = Scratch::new();
    let path = scratch.path("small.txt");
    fs::write(&path, b"one\r\ntwo\r\n").expect("write fixture");
    let mut loading = Loading::start(&path);
    let loaded = loop {
        if let Some(done) = loading.try_finish() {
            break done.expect("load");
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(loaded.text.to_string(), "one\ntwo\n");
    assert_eq!(loaded.format.line_ending, LineEnding::Crlf);
    assert_eq!(loading.read(), 10, "all of it was read");
}

#[test]
fn a_cancelled_load_ends_as_interrupted() {
    let scratch = Scratch::new();
    let path = scratch.path("big.log");
    fs::write(&path, "x".repeat(64 << 20)).expect("write fixture");
    let loading = Loading::start(&path);
    loading.cancel();
    // Cancelled before it ended, or it was quicker than the cancel.
    match loading.wait() {
        Err(error) => assert_eq!(error.kind(), std::io::ErrorKind::Interrupted),
        Ok(loaded) => assert_eq!(loaded.text.len_bytes(), 64 << 20),
    }
}

#[test]
fn a_background_load_of_what_cannot_be_read_says_so() {
    let scratch = Scratch::new();
    let loading = Loading::start(&scratch.path("missing.txt"));
    assert_eq!(loading.total(), None);
    assert_eq!(
        loading.wait().err().map(|e| e.kind()),
        Some(std::io::ErrorKind::NotFound)
    );
}

#[test]
fn the_start_of_a_file_can_be_shown_before_it_has_loaded() {
    let scratch = Scratch::new();
    let path = scratch.path("big.log");
    let line = "caf\u{e9} \u{1F600} line\r\n";
    fs::write(&path, line.repeat(100_000)).expect("write fixture");
    let head = drift_buffer::file::peek(&path, 1000).expect("peek");
    // Whole lines only, CR LF as \n, and no more than asked.
    assert!(head.len() <= 1000);
    assert!(head.ends_with('\n'));
    assert_eq!(
        head,
        "caf\u{e9} \u{1F600} line\n".repeat(head.lines().count())
    );
}

// MARK: Changes on disk

#[test]
fn a_file_changed_by_someone_else_is_noticed() {
    let scratch = Scratch::new();
    let path = scratch.path("a.txt");
    fs::write(&path, b"one\n").expect("write fixture");
    let loaded = load(&path).expect("load");

    // Same size, later modification time.
    let later = SystemTime::now() + Duration::from_secs(60);
    fs::File::options()
        .write(true)
        .open(&path)
        .expect("open")
        .set_modified(later)
        .expect("set mtime");
    assert_eq!(disk_state(&path, &loaded.stamp), DiskState::Changed);

    // Different size.
    let loaded = load(&path).expect("load again");
    assert_eq!(disk_state(&path, &loaded.stamp), DiskState::Unchanged);
    fs::write(&path, b"one\ntwo\n").expect("rewrite");
    assert_eq!(disk_state(&path, &loaded.stamp), DiskState::Changed);
}

#[test]
fn a_deleted_file_is_noticed() {
    let scratch = Scratch::new();
    let path = scratch.path("a.txt");
    fs::write(&path, b"one\n").expect("write fixture");
    let loaded = load(&path).expect("load");
    fs::remove_file(&path).expect("delete");
    assert_eq!(disk_state(&path, &loaded.stamp), DiskState::Missing);
}

#[test]
fn saving_refreshes_the_stamp() {
    let scratch = Scratch::new();
    let path = scratch.path("a.txt");
    fs::write(&path, b"one\n").expect("write fixture");
    let loaded = load(&path).expect("load");
    let saved = save(&path, &Rope::from("one\ntwo\n"), loaded.format).expect("save");
    assert_eq!(
        disk_state(&path, &loaded.stamp),
        DiskState::Changed,
        "the old stamp is stale"
    );
    assert_eq!(disk_state(&path, &saved.stamp), DiskState::Unchanged);
}

#[test]
fn save_rechecks_bytes_even_when_the_file_identity_size_and_mtime_match() {
    let scratch = Scratch::new();
    let path = scratch.path("in-place.txt");
    let mut bytes = vec![b'a'; 256 * 1024];
    fs::write(&path, &bytes).unwrap();
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    let stamp = load(&path).unwrap().stamp;
    use drift_buffer::file::before_save;
    assert_eq!(before_save(&path, &stamp), DiskState::Unchanged);
    bytes[200_000] = b'x';
    fs::write(&path, &bytes).unwrap();
    // Windows changes a time only through a file opened to write.
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    assert_eq!(before_save(&path, &stamp), DiskState::Changed);
}
