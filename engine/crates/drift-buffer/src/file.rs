//! Reading and writing files.
//!
//! Three promises:
//!
//! - **Opening and saving without editing changes nothing.** The encoding,
//!   byte order mark, and line endings found on disk are recorded in a
//!   [`FileFormat`] and written back the same way. Bytes that are not valid
//!   UTF-8 are read as Latin-1, where every byte is a character, so even
//!   those survive.
//! - **A save never leaves half a file.** The new contents go to a
//!   temporary file beside the target, which then replaces it in one
//!   rename.
//! - **A file changed by something else is noticed**, by comparing its
//!   size and modification time with a [`FileStamp`] taken when drift last
//!   read or wrote it.
//!
//! Inside drift, text always uses `\n`. A file that uses CR LF throughout
//! is converted on the way in and back on the way out. A file that mixes
//! the two is left exactly as it is.

use std::fs::{self, Metadata, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use drift_rope::Rope;

/// How a file's text is stored as bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    /// UTF-8.
    Utf8,
    /// UTF-8 starting with a byte order mark.
    Utf8Bom,
    /// UTF-16, little-endian, starting with a byte order mark.
    Utf16Le,
    /// UTF-16, big-endian, starting with a byte order mark.
    Utf16Be,
    /// ISO 8859-1: one byte per character, U+0000 to U+00FF. What bytes
    /// that are not valid UTF-8 are read as.
    Latin1,
}

/// How a file ends its lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    /// `\n`. Also used for a file with no line breaks.
    Lf,
    /// `\r\n` throughout. Held as `\n` in memory.
    Crlf,
    /// Both kinds. Held in memory exactly as on disk.
    Mixed,
}

/// Everything needed to write text back the way it was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileFormat {
    /// The encoding.
    pub encoding: Encoding,
    /// The line ending.
    pub line_ending: LineEnding,
}

/// The result of [`decode`].
pub struct Decoded {
    /// The text, with line endings normalized as [`LineEnding`] describes.
    pub text: String,
    /// How to write it back.
    pub format: FileFormat,
    /// Whether this looks like something other than text.
    pub is_binary: bool,
}

/// A file's size and modification time at one moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStamp {
    len: u64,
    modified: Option<SystemTime>,
}

impl FileStamp {
    fn of(metadata: &Metadata) -> Self {
        Self {
            len: metadata.len(),
            modified: metadata.modified().ok(),
        }
    }
}

/// What has happened to a file since a [`FileStamp`] was taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskState {
    /// Same size and modification time.
    Unchanged,
    /// Something wrote to it.
    Changed,
    /// It is gone, or can no longer be read.
    Missing,
}

/// The result of [`load`].
pub struct Loaded {
    /// The file's text.
    pub text: Rope,
    /// How to write it back.
    pub format: FileFormat,
    /// Whether this looks like something other than text.
    pub is_binary: bool,
    /// The file as it was when read.
    pub stamp: FileStamp,
}

/// The result of [`save`].
pub struct Saved {
    /// The format actually written. It differs from the one asked for only
    /// when the text could not be written in that encoding.
    pub format: FileFormat,
    /// The file as it is now.
    pub stamp: FileStamp,
}

const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];
const UTF16_LE_BOM: &[u8] = &[0xFF, 0xFE];
const UTF16_BE_BOM: &[u8] = &[0xFE, 0xFF];

/// Turns a file's bytes into text, noting how to turn it back.
#[must_use]
pub fn decode(bytes: &[u8]) -> Decoded {
    decode_owned(bytes.to_vec())
}

/// As [`decode`], taking the bytes: text that is already UTF-8, which
/// most is, becomes the document's text without being copied.
#[must_use]
pub fn decode_owned(bytes: Vec<u8>) -> Decoded {
    let starts_with_nul = bytes.iter().take(8192).any(|&byte| byte == 0);
    let (text, encoding) = decode_text(bytes);
    let is_binary = match encoding {
        Encoding::Utf16Le | Encoding::Utf16Be => text.contains('\0'),
        _ => starts_with_nul,
    };
    let (text, line_ending) = normalize_line_endings(text);
    Decoded {
        text,
        format: FileFormat {
            encoding,
            line_ending,
        },
        is_binary,
    }
}

fn decode_text(mut bytes: Vec<u8>) -> (String, Encoding) {
    if let Some(rest) = bytes.strip_prefix(UTF8_BOM) {
        if std::str::from_utf8(rest).is_ok() {
            bytes.drain(..UTF8_BOM.len());
            // Checked just above; the fallback keeps this total.
            let text = String::from_utf8(bytes).unwrap_or_default();
            return (text, Encoding::Utf8Bom);
        }
    } else if let Some(text) = bytes
        .strip_prefix(UTF16_LE_BOM)
        .and_then(|rest| decode_utf16(rest, u16::from_le_bytes))
    {
        return (text, Encoding::Utf16Le);
    } else if let Some(text) = bytes
        .strip_prefix(UTF16_BE_BOM)
        .and_then(|rest| decode_utf16(rest, u16::from_be_bytes))
    {
        return (text, Encoding::Utf16Be);
    } else {
        // The common case: the bytes are the text, as they are.
        match String::from_utf8(bytes) {
            Ok(text) => return (text, Encoding::Utf8),
            Err(not_utf8) => bytes = not_utf8.into_bytes(),
        }
    }
    // Every byte is a Latin-1 character, so nothing is lost.
    (
        bytes.iter().map(|&byte| char::from(byte)).collect(),
        Encoding::Latin1,
    )
}

/// UTF-16 text, or None if it is not well formed (which would not survive
/// being written back).
fn decode_utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> Option<String> {
    let (pairs, odd) = bytes.as_chunks::<2>();
    if !odd.is_empty() {
        return None;
    }
    let units = pairs.iter().map(|&pair| unit(pair));
    char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .ok()
}

fn normalize_line_endings(text: String) -> (String, LineEnding) {
    let bytes = text.as_bytes();
    let (mut crlf, mut lf) = (0usize, 0usize);
    // From line break to line break, not byte by byte: a large file is
    // mostly not line breaks.
    for index in memchr::memchr_iter(b'\n', bytes) {
        if index > 0 && bytes[index - 1] == b'\r' {
            crlf += 1;
        } else {
            lf += 1;
        }
    }
    match (crlf, lf) {
        (0, _) => (text, LineEnding::Lf),
        (_, 0) => (text.replace("\r\n", "\n"), LineEnding::Crlf),
        _ => (text, LineEnding::Mixed),
    }
}

/// Turns text into a file's bytes. None if the encoding cannot hold the
/// text, which only Latin-1 can fail at.
#[must_use]
pub fn encode(text: &Rope, format: FileFormat) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len_bytes() + 3);
    match format.encoding {
        Encoding::Utf8Bom => bytes.extend_from_slice(UTF8_BOM),
        Encoding::Utf16Le => bytes.extend_from_slice(UTF16_LE_BOM),
        Encoding::Utf16Be => bytes.extend_from_slice(UTF16_BE_BOM),
        Encoding::Utf8 | Encoding::Latin1 => {}
    }
    let crlf = format.line_ending == LineEnding::Crlf;
    for chunk in text.chunks(0..text.len_bytes()) {
        let converted;
        let chunk = if crlf && chunk.contains('\n') {
            converted = chunk.replace('\n', "\r\n");
            converted.as_str()
        } else {
            chunk
        };
        match format.encoding {
            Encoding::Utf8 | Encoding::Utf8Bom => bytes.extend_from_slice(chunk.as_bytes()),
            Encoding::Utf16Le => chunk
                .encode_utf16()
                .for_each(|unit| bytes.extend(unit.to_le_bytes())),
            Encoding::Utf16Be => chunk
                .encode_utf16()
                .for_each(|unit| bytes.extend(unit.to_be_bytes())),
            Encoding::Latin1 => {
                for ch in chunk.chars() {
                    bytes.push(u8::try_from(u32::from(ch)).ok()?);
                }
            }
        }
    }
    Some(bytes)
}

/// Reads a file.
pub fn load(path: &Path) -> io::Result<Loaded> {
    // Stamp first: if the file changes while it is being read, the stamp
    // is the older one and the change is still noticed.
    let stamp = FileStamp::of(&fs::metadata(path)?);
    let bytes = fs::read(path)?;
    if let Some(loaded) = load_plain_utf8(&bytes, stamp) {
        return Ok(loaded);
    }
    let decoded = decode_owned(bytes);
    Ok(Loaded {
        text: Rope::from(decoded.text.as_str()),
        format: decoded.format,
        is_binary: decoded.is_binary,
        stamp,
    })
}

/// The quick way through [`load`] for what most files are: UTF-8 with no
/// byte order mark and no carriage returns, which [`decode_owned`] would
/// leave as it is. The bytes are checked as they are built into the rope,
/// on several threads, instead of checked into a `String` first and then
/// built; for a large file that is most of the time it takes to open.
/// None for anything else, which takes the usual way.
fn load_plain_utf8(bytes: &[u8], stamp: FileStamp) -> Option<Loaded> {
    let marked = [UTF8_BOM, UTF16_LE_BOM, UTF16_BE_BOM]
        .iter()
        .any(|mark| bytes.starts_with(mark));
    if marked || memchr::memchr(b'\r', bytes).is_some() {
        return None;
    }
    let text = Rope::from_utf8(bytes)?;
    Some(Loaded {
        text,
        format: FileFormat {
            encoding: Encoding::Utf8,
            line_ending: LineEnding::Lf,
        },
        is_binary: bytes.iter().take(8192).any(|&byte| byte == 0),
        stamp,
    })
}

/// Writes `text` to `path` in `format`, replacing the file in one step.
///
/// If the text cannot be written in the format's encoding it is written as
/// UTF-8 instead, and the returned format says so.
pub fn save(path: &Path, text: &Rope, format: FileFormat) -> io::Result<Saved> {
    let utf8 = FileFormat {
        encoding: Encoding::Utf8,
        ..format
    };
    let (bytes, format) = match encode(text, format) {
        Some(bytes) => (bytes, format),
        None => (encode(text, utf8).unwrap_or_default(), utf8),
    };
    // Save through a symbolic link to the file it names, keeping the link.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    replace_file(&target, &bytes)?;
    Ok(Saved {
        format,
        stamp: FileStamp::of(&fs::metadata(&target)?),
    })
}

/// Puts `bytes` at `target` by writing a temporary file beside it and
/// renaming that over it. An existing file keeps its permissions.
fn replace_file(target: &Path, bytes: &[u8]) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = target
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a file path"))?;
    let directory = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let existing = fs::metadata(target).ok();
    if existing.as_ref().is_some_and(Metadata::is_dir) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "is a directory",
        ));
    }
    let temporary = directory.join(format!(
        ".{}.drift-{}-{}.tmp",
        name.to_string_lossy(),
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let written = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(bytes)?;
        if let Some(existing) = &existing {
            file.set_permissions(existing.permissions())?;
        }
        // On disk before it takes the old file's place.
        file.sync_all()?;
        fs::rename(&temporary, target)
    })();
    let Err(error) = written else {
        return Ok(());
    };
    let _ = fs::remove_file(&temporary);
    if error.kind() == io::ErrorKind::PermissionDenied && existing.is_some() {
        // A file we may write in a directory we may not: write in place.
        // Not atomic, but the alternative is not saving at all.
        return fs::write(target, bytes);
    }
    Err(error)
}

/// What has happened to the file at `path` since `stamp` was taken.
#[must_use]
pub fn disk_state(path: &Path, stamp: &FileStamp) -> DiskState {
    match fs::metadata(path) {
        Ok(metadata) if FileStamp::of(&metadata) == *stamp => DiskState::Unchanged,
        Ok(_) => DiskState::Changed,
        Err(_) => DiskState::Missing,
    }
}
