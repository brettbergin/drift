//! The store itself: a mapped (or in-memory) file, a line index built on a
//! background thread, and a side table of edited lines.

use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard};
use std::thread;

use crate::mmap::Mmap;

/// Bytes scanned for newlines between two publications of the index.
const INDEX_CHUNK: usize = 1 << 20;

enum Backing {
    Mapped(Mmap),
    Owned(Vec<u8>),
}

impl Backing {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Mapped(map) => map.bytes(),
            Self::Owned(bytes) => bytes,
        }
    }
}

/// Where each line starts, filled in by the indexing thread.
struct Index {
    starts: RwLock<Vec<usize>>,
    done: Mutex<bool>,
    finished: Condvar,
}

impl Index {
    fn starts(&self) -> RwLockReadGuard<'_, Vec<usize>> {
        self.starts.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn done(&self) -> MutexGuard<'_, bool> {
        self.done.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Finds every line start in `bytes`, publishing a chunk at a time so the
/// first screen can be drawn long before a large file is fully indexed.
fn index_lines(bytes: &[u8], index: &Index) {
    let mut found = Vec::new();
    if !bytes.is_empty() {
        found.push(0);
    }
    let mut offset = 0;
    while offset < bytes.len() {
        let end = (offset + INDEX_CHUNK).min(bytes.len());
        for newline in memchr::memchr_iter(b'\n', &bytes[offset..end]) {
            let next = offset + newline + 1;
            // A newline that ends the file starts no further line.
            if next < bytes.len() {
                found.push(next);
            }
        }
        index
            .starts
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .append(&mut found);
        offset = end;
    }
    *index.done() = true;
    index.finished.notify_all();
}

/// A file's text, addressable by line.
pub struct SpikeText {
    backing: Arc<Backing>,
    index: Arc<Index>,
    /// Lines that have been edited, in full, by line number.
    edited: HashMap<u64, Vec<u8>>,
    revision: u64,
}

impl SpikeText {
    /// Maps `path` and starts indexing its lines in the background.
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        Ok(Self::start(Backing::Mapped(Mmap::map(&file)?)))
    }

    /// Text held in memory, for tests. Indexing still runs in the background.
    #[must_use]
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self::start(Backing::Owned(bytes))
    }

    fn start(backing: Backing) -> Self {
        let backing = Arc::new(backing);
        let index = Arc::new(Index {
            starts: RwLock::new(Vec::new()),
            done: Mutex::new(false),
            finished: Condvar::new(),
        });
        let (bytes, shared) = (Arc::clone(&backing), Arc::clone(&index));
        thread::spawn(move || index_lines(bytes.bytes(), &shared));
        Self {
            backing,
            index,
            edited: HashMap::new(),
            revision: 0,
        }
    }

    /// Blocks until every line is indexed.
    pub fn wait_indexed(&self) {
        let mut done = self.index.done();
        while !*done {
            done = self
                .index
                .finished
                .wait(done)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Whether every line is indexed yet.
    #[must_use]
    pub fn is_indexed(&self) -> bool {
        *self.index.done()
    }

    /// Lines that can be served now. It grows until indexing is done.
    ///
    /// A line ends at `\n`; the final line need not have one. An empty file
    /// has no lines.
    #[must_use]
    pub fn line_count(&self) -> u64 {
        // Read `done` first: if indexing finishes in between, the count is
        // one short for a moment rather than one too many.
        let done = self.is_indexed();
        let starts = self.index.starts();
        Self::servable(&starts, done) as u64
    }

    /// While indexing, the last start found has no known end yet.
    fn servable(starts: &[usize], done: bool) -> usize {
        if done {
            starts.len()
        } else {
            starts.len().saturating_sub(1)
        }
    }

    /// Line `n` as it is on disk.
    fn stored_line(&self, starts: &[usize], done: bool, n: usize) -> Option<&[u8]> {
        if n >= Self::servable(starts, done) {
            return None;
        }
        let bytes = self.backing.bytes();
        let start = starts[n];
        let end = match starts.get(n + 1) {
            Some(next) => next - 1,
            None => bytes.len() - usize::from(bytes.ends_with(b"\n")),
        };
        let line = &bytes[start..end];
        Some(line.strip_suffix(b"\r").unwrap_or(line))
    }

    /// The bytes of line `n`, without its `\n` or a `\r` before it. None if
    /// `n` is past the lines indexed so far.
    #[must_use]
    pub fn line(&self, n: u64) -> Option<&[u8]> {
        if let Some(edited) = self.edited.get(&n) {
            return Some(edited);
        }
        let done = self.is_indexed();
        let starts = self.index.starts();
        self.stored_line(&starts, done, usize::try_from(n).ok()?)
    }

    /// Up to `count` lines starting at `first`, appended to `out`. Returns
    /// how many it appended, which is fewer than `count` at the end.
    pub fn lines<'a>(&'a self, first: u64, count: usize, out: &mut Vec<&'a [u8]>) -> usize {
        let Ok(first) = usize::try_from(first) else {
            return 0;
        };
        let done = self.is_indexed();
        let starts = self.index.starts();
        let mut appended = 0;
        for n in first..first.saturating_add(count) {
            let line = match self.edited.get(&(n as u64)) {
                Some(edited) => edited.as_slice(),
                None => match self.stored_line(&starts, done, n) {
                    Some(line) => line,
                    None => break,
                },
            };
            out.push(line);
            appended += 1;
        }
        appended
    }

    /// Inserts `bytes` into line `line` at byte offset `col` (clamped to the
    /// line's length). Returns the new revision, or None if there is no such
    /// line. The inserted bytes must not contain a newline: the spike cannot
    /// add lines.
    pub fn insert(&mut self, line: u64, col: usize, bytes: &[u8]) -> Option<u64> {
        debug_assert!(!bytes.contains(&b'\n'), "the spike store cannot add lines");
        let mut text = self.line(line)?.to_vec();
        let at = col.min(text.len());
        text.splice(at..at, bytes.iter().copied());
        self.edited.insert(line, text);
        self.revision += 1;
        Some(self.revision)
    }

    /// Starts at 0 and goes up by one on every edit.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }
}
