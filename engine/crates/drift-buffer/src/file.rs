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
//!   identity, size and modification time with a [`FileStamp`] taken when drift last
//!   read or wrote it.
//!
//! Inside drift, text always uses `\n`. A file that uses CR LF throughout
//! is converted on the way in and back on the way out. A file that mixes
//! the two is left exactly as it is.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::fs::{FileExt, MetadataExt};

#[cfg(windows)]
trait ReadAt {
    fn read_at(&self, bytes: &mut [u8], offset: u64) -> io::Result<usize>;
}
#[cfg(windows)]
impl ReadAt for File {
    fn read_at(&self, bytes: &mut [u8], offset: u64) -> io::Result<usize> {
        std::os::windows::fs::FileExt::seek_read(self, bytes, offset)
    }
}
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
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

/// A file's identity, size and modification time at one moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStamp {
    // The kernel updates change time even when another writer restores mtime.
    changed: (i64, i64),
    contents: Option<u64>,
    device: u64,
    inode: u64,
    len: u64,
    modified: Option<SystemTime>,
}

fn fingerprint<'a>(parts: impl Iterator<Item = &'a [u8]>) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut hash = DefaultHasher::new();
    for part in parts {
        hash.write(part);
    }
    hash.finish()
}

impl FileStamp {
    fn with_bytes(mut self, bytes: &[u8]) -> Self {
        self.contents = Some(fingerprint(std::iter::once(bytes)));
        self
    }

    fn of(_path: &Path, metadata: &Metadata) -> io::Result<Self> {
        #[cfg(unix)]
        let (device, inode) = (metadata.dev(), metadata.ino());
        #[cfg(windows)]
        let (device, inode, _, changed, written) = crate::win_file::review_identity(_path, true)?;
        Ok(Self {
            #[cfg(unix)]
            changed: (metadata.ctime(), metadata.ctime_nsec()),
            #[cfg(windows)]
            changed: (changed, written),
            contents: None,
            device,
            inode,
            len: metadata.len(),
            modified: metadata.modified().ok(),
        })
    }
}

/// What has happened to a file since a [`FileStamp`] was taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskState {
    /// Same identity, size and modification time.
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

/// The file at `path` as it is now, to tell later whether it has changed.
pub fn stamp(path: &Path) -> io::Result<FileStamp> {
    FileStamp::of(path, &fs::metadata(path)?)
}

/// Reads a file.
pub fn load(path: &Path) -> io::Result<Loaded> {
    load_counted(path, &AtomicU64::new(0), &AtomicBool::new(false))
}

/// [`load`], adding each byte read to `read` and stopping, as
/// `Interrupted`, once `cancelled` is set.
fn load_counted(path: &Path, read: &AtomicU64, cancelled: &AtomicBool) -> io::Result<Loaded> {
    // Stamp first: if the file changes while it is being read, the stamp
    // is the older one and the change is still noticed.
    let metadata = fs::metadata(path)?;
    if metadata.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::IsADirectory,
            "is a directory",
        ));
    }
    let stamp = FileStamp::of(path, &metadata)?;
    let file = File::open(path)?;
    if let Some(loaded) = load_plain_utf8(&file, metadata.len(), stamp, read, cancelled)? {
        return Ok(loaded);
    }
    if cancelled.load(Ordering::Relaxed) {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let bytes = fs::read(path)?;
    read.store(bytes.len() as u64, Ordering::Relaxed);
    let stamp = stamp.with_bytes(&bytes);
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
/// leave as it is. The file is read straight into the rope, on several
/// threads, each reading its own part a chunk at a time and checking it as
/// it goes: it is never held whole in one piece, nor checked as a whole
/// first. None for anything else, which takes the usual way.
fn load_plain_utf8(
    file: &File,
    len: u64,
    stamp: FileStamp,
    read: &AtomicU64,
    cancelled: &AtomicBool,
) -> io::Result<Option<Loaded>> {
    let mut head = vec![0; usize::try_from(len.min(8192)).unwrap_or(8192)];
    let mut filled = 0;
    while filled < head.len() {
        match file.read_at(&mut head[filled..], filled as u64)? {
            0 => break,
            more => filled += more,
        }
    }
    head.truncate(filled);
    let marked = [UTF8_BOM, UTF16_LE_BOM, UTF16_BE_BOM]
        .iter()
        .any(|mark| head.starts_with(mark));
    if marked {
        return Ok(None);
    }
    let text = Rope::read_utf8(
        len,
        |at, into| {
            if cancelled.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let more = file.read_at(into, at)?;
            read.fetch_add(more as u64, Ordering::Relaxed);
            Ok(more)
        },
        |text| memchr::memchr(b'\r', text.as_bytes()).is_none(),
    )?;
    Ok(text.map(|text| Loaded {
        stamp: FileStamp {
            contents: Some(fingerprint(
                text.chunks(0..text.len_bytes()).map(str::as_bytes),
            )),
            ..stamp
        },
        text,
        format: FileFormat {
            encoding: Encoding::Utf8,
            line_ending: LineEnding::Lf,
        },
        is_binary: head.contains(&0),
    }))
}

/// A [`load`] on a thread of its own, so a window can be up, and show the
/// file's start ([`peek`]) and how far the load has got, before the file
/// is all there.
///
/// Dropping it cancels the load.
pub struct Loading {
    total: Option<u64>,
    read: Arc<AtomicU64>,
    cancelled: Arc<AtomicBool>,
    state: State,
}

enum State {
    Running(JoinHandle<io::Result<Loaded>>),
    /// The thread could not be started.
    Failed(io::Error),
    Given,
}

impl Loading {
    /// Starts loading the file at `path`.
    #[must_use]
    pub fn start(path: &Path) -> Loading {
        let read = Arc::new(AtomicU64::new(0));
        let cancelled = Arc::new(AtomicBool::new(false));
        let thread = {
            let (path, read, cancelled) = (
                path.to_path_buf(),
                Arc::clone(&read),
                Arc::clone(&cancelled),
            );
            std::thread::Builder::new()
                .name("drift-load".into())
                .spawn(move || load_counted(&path, &read, &cancelled))
        };
        Loading {
            total: fs::metadata(path).ok().map(|metadata| metadata.len()),
            read,
            cancelled,
            state: thread.map_or_else(State::Failed, State::Running),
        }
    }

    /// The file's size in bytes when the load started, if it could be read.
    #[must_use]
    pub fn total(&self) -> Option<u64> {
        self.total
    }

    /// How many bytes have been read so far. A file that is not plain
    /// UTF-8 (see [`load`]) is read in one go and counts nothing until it
    /// has been.
    #[must_use]
    pub fn read(&self) -> u64 {
        self.read.load(Ordering::Relaxed)
    }

    /// Asks the load to stop. It then ends as an `Interrupted` error,
    /// unless it was already done.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    /// The load's result if it has ended, without waiting. It is given
    /// once; after that this is always None.
    pub fn try_finish(&mut self) -> Option<io::Result<Loaded>> {
        if matches!(&self.state, State::Running(thread) if !thread.is_finished()) {
            return None;
        }
        self.take()
    }

    /// Waits for the load to end.
    pub fn wait(mut self) -> io::Result<Loaded> {
        self.take()
            .unwrap_or_else(|| Err(io::ErrorKind::Interrupted.into()))
    }

    fn take(&mut self) -> Option<io::Result<Loaded>> {
        match std::mem::replace(&mut self.state, State::Given) {
            State::Running(thread) => Some(
                thread
                    .join()
                    .unwrap_or_else(|_| Err(io::Error::other("the load failed"))),
            ),
            State::Failed(error) => Some(Err(error)),
            State::Given => None,
        }
    }
}

impl Drop for Loading {
    fn drop(&mut self) {
        if matches!(self.state, State::Running(_)) {
            self.cancel();
        }
    }
}

/// The start of the file at `path`, at most `max_bytes` of it read, as
/// whole lines when there is a line break in that much: something to show
/// while the rest loads. Decoded as [`decode`] would, so line endings are
/// `\n`.
pub fn peek(path: &Path, max_bytes: usize) -> io::Result<String> {
    let file = File::open(path)?;
    let mut bytes = vec![0; max_bytes];
    let mut filled = 0;
    while filled < bytes.len() {
        match file.read_at(&mut bytes[filled..], filled as u64)? {
            0 => break,
            more => filled += more,
        }
    }
    bytes.truncate(filled);
    let utf16 = [UTF16_LE_BOM, UTF16_BE_BOM]
        .iter()
        .any(|mark| bytes.starts_with(mark));
    if utf16 {
        let little = bytes.starts_with(UTF16_LE_BOM);
        let (pairs, _) = bytes[2..].as_chunks::<2>();
        let units: Vec<u16> = pairs
            .iter()
            .map(|&pair| {
                if little {
                    u16::from_le_bytes(pair)
                } else {
                    u16::from_be_bytes(pair)
                }
            })
            .collect();
        let end = units
            .iter()
            .rposition(|&unit| unit == 0x0A)
            .map_or(units.len(), |at| at + 1);
        return Ok(String::from_utf16_lossy(&units[..end]).replace("\r\n", "\n"));
    }
    match memchr::memrchr(b'\n', &bytes) {
        Some(at) => bytes.truncate(at + 1),
        // One long line: as much of it as is whole characters.
        None => {
            let whole =
                std::str::from_utf8(&bytes).map_or_else(|error| error.valid_up_to(), str::len);
            if whole > 0 {
                bytes.truncate(whole);
            }
        }
    }
    let text = decode_owned(bytes).text;
    Ok(text)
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
    let target = real_path(path).unwrap_or_else(|_| path.to_path_buf());
    let existing = match fs::metadata(&target) {
        Ok(metadata) => Some(metadata),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    #[cfg(windows)]
    replace_file(&target, &bytes, existing.as_ref())?;
    #[cfg(unix)]
    match replace_file(&target, &bytes, existing.as_ref()) {
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied && existing.is_some() => {
            // A file we may write in a directory we may not: write in place.
            fs::write(&target, &bytes)?;
        }
        result => result?,
    }
    Ok(Saved {
        format,
        stamp: stamp(&target)?.with_bytes(&bytes),
    })
}

/// Where `path` really is, links followed, written the way git, a
/// language server and a person write it. Windows answers with its long
/// form (`\\?\C:\work`), which is equal to no path any of them gives:
/// two names for one file that would not be found to be the same.
///
/// # Errors
/// If there is nothing at `path`, or it cannot be looked at.
pub fn real_path(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    let real = fs::canonicalize(path)?;
    #[cfg(windows)]
    if let Some(short) = real.to_str().and_then(short_form) {
        return Ok(short.into());
    }
    Ok(real)
}

/// `long` without its `\\?\`, or none where only the long form names the
/// file: a volume with no letter, and a name Windows reads as something
/// else (a device, or one ending in a dot or space). A path past the 260
/// characters the short form once held is shortened as well, so that it is
/// still found under its folder: `std::fs` lengthens it again itself.
#[cfg(any(windows, test))]
fn short_form(long: &str) -> Option<String> {
    let rest = long.strip_prefix(r"\\?\")?;
    let (short, names) = if let Some(share) = rest.strip_prefix(r"UNC\") {
        (format!(r"\\{share}"), share)
    } else {
        let (drive, names) = rest.split_at_checked(3)?;
        if !drive.as_bytes()[0].is_ascii_alphabetic() || !drive.ends_with(r":\") {
            return None;
        }
        (rest.to_owned(), names)
    };
    let device = |name: &str| {
        let stem = name.split('.').next().unwrap_or(name).trim_end();
        let stem = stem.to_ascii_uppercase();
        matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ["COM", "LPT"].iter().any(|port| {
                stem.strip_prefix(port)
                    .is_some_and(|number| number.chars().count() == 1)
            })
    };
    let odd = names
        .split('\\')
        .any(|name| name.ends_with(['.', ' ']) || device(name));
    (!odd).then_some(short)
}

/// Atomically updates an existing file at its resolved path.
///
/// # Errors
/// If the target is absent or cannot be replaced.
pub fn replace_existing(target: &Path, bytes: &[u8]) -> io::Result<()> {
    replace_file(target, bytes, Some(&fs::metadata(target)?))
}

/// Copy the extended attributes macOS supports, including Finder tags,
/// to the open sibling. Copy neither data nor unrelated file flags.
#[cfg(target_os = "macos")]
fn copy_attributes(target: &Path, sibling: &File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    // macOS <copyfile.h>. The optional state is opaque and unused.
    const COPYFILE_XATTR: u32 = 1 << 2;
    unsafe extern "C" {
        fn fcopyfile(from: i32, to: i32, state: *mut std::ffi::c_void, flags: u32) -> i32;
    }
    let source = File::open(target)?;
    // SAFETY: both descriptors stay open throughout the synchronous call.
    // A null state requests the system's default copy behavior.
    let result = unsafe {
        fcopyfile(
            source.as_raw_fd(),
            sibling.as_raw_fd(),
            std::ptr::null_mut(),
            COPYFILE_XATTR,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Write beside the target and rename. Only clean up a name we created.
fn replace_file(target: &Path, bytes: &[u8], existing: Option<&Metadata>) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    // Atomic replacement would split the names. The permission-denied
    // fallback would instead change all of them. Refuse both outcomes.
    #[cfg(unix)]
    let linked = existing.is_some_and(|meta| meta.is_file() && meta.nlink() > 1);
    #[cfg(windows)]
    let linked =
        existing.is_some_and(Metadata::is_file) && crate::win_file::identity(target)?.2 > 1;
    if linked {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "This file has multiple hard links. Save As a new file or separate the links before replacing it.",
        ));
    }
    if target.file_name().is_none() || existing.is_some_and(Metadata::is_dir) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a file path",
        ));
    }
    for _ in 0..128 {
        let temporary = target.with_file_name(format!(
            ".drift-{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if temporary == target {
            continue;
        }
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            result => result?,
        };
        let written = (|| {
            file.write_all(bytes)?;
            if let Some(metadata) = existing {
                // A metadata copy error must abort before rename, even
                // for permission failures. The in-place fallback in save
                // is only for a directory that prevents creating a sibling.
                #[cfg(target_os = "macos")]
                copy_attributes(target, &file).map_err(|error| {
                    io::Error::other(format!("could not preserve extended attributes: {error}"))
                })?;
                file.set_permissions(metadata.permissions())?;
            }
            file.sync_all()?;
            drop(file);
            #[cfg(windows)]
            if existing.is_some() {
                return crate::win_file::replace(target, &temporary);
            }
            fs::rename(&temporary, target)
        })();
        if written.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        return written;
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free temporary name",
    ))
}

/// What has happened to the file at `path` since `stamp` was taken.
#[must_use]
pub fn disk_state(path: &Path, stamp: &FileStamp) -> DiskState {
    compare_disk(path, stamp, false)
}

/// Recheck actual file bytes before replacing a document, including on
/// filesystems with timestamps too coarse to distinguish adjacent writes.
#[must_use]
pub fn before_save(path: &Path, stamp: &FileStamp) -> DiskState {
    compare_disk(path, stamp, true)
}

fn compare_disk(path: &Path, stamp: &FileStamp, writing: bool) -> DiskState {
    use std::hash::{DefaultHasher, Hasher};
    use std::io::Read as _;
    let Ok(metadata) = fs::metadata(path) else {
        return DiskState::Missing;
    };
    let Ok(current) = FileStamp::of(path, &metadata) else {
        return DiskState::Changed;
    };
    if !writing
        && current
            == (FileStamp {
                contents: None,
                ..*stamp
            })
    {
        return DiskState::Unchanged;
    }
    if current.inode != stamp.inode
        || current.device != stamp.device
        || current.len != stamp.len
        || current.modified != stamp.modified
    {
        return DiskState::Changed;
    }
    let Some(expected) = stamp.contents else {
        return DiskState::Changed;
    };
    let Ok(mut file) = File::open(path) else {
        return DiskState::Changed;
    };
    let mut hash = DefaultHasher::new();
    let mut buf = vec![0; 65536];
    loop {
        match file.read(&mut buf) {
            Ok(0) if hash.finish() == expected => return DiskState::Unchanged,
            Ok(0) | Err(_) => return DiskState::Changed,
            Ok(n) => hash.write(&buf[..n]),
        }
    }
}

#[cfg(test)]
mod short_forms {
    use super::short_form;

    #[test]
    fn a_path_is_shortened_only_where_the_short_one_names_the_same_file() {
        assert_eq!(
            short_form(r"\\?\C:\work\a.rs").as_deref(),
            Some(r"C:\work\a.rs")
        );
        assert_eq!(short_form(r"\\?\C:\").as_deref(), Some(r"C:\"));
        assert_eq!(
            short_form(r"\\?\C:\work\console.rs").as_deref(),
            Some(r"C:\work\console.rs")
        );
        for only_long in [
            r"\\?\Volume{0}\a.rs",
            r"\\?\C:\work\nul.txt",
            r"\\?\C:\work\COM1",
            r"\\?\C:\work\dot.",
            r"\\?\C:\work \a.rs",
            r"C:\work\a.rs",
            "/work/a.rs",
        ] {
            assert_eq!(short_form(only_long), None, "{only_long}");
        }
        let long = format!(r"\\?\C:\{}", "a".repeat(300));
        assert_eq!(short_form(&long).as_deref(), long.strip_prefix(r"\\?\"));
        assert_eq!(
            short_form(r"\\?\UNC\host\share\a.rs").as_deref(),
            Some(r"\\host\share\a.rs")
        );
    }
}
