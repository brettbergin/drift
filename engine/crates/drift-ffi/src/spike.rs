//! M0 spike (docs/spikes/render.md): C entry points for the render spike,
//! declared in `Sources/CDrift/drift_spike.h`.
//!
//! These are not part of the ABI that `ABI_VERSION` counts. They show the
//! shape the real hot path will have (borrowed line slices, style runs in
//! UTF-16 units) and go away with drift-spike-text in M1.

use std::ffi::{CStr, c_char};
use std::path::Path;

use drift_spike_text::{SpikeText, StyleRun, style_runs};

/// One line of text, borrowed from the store.
#[repr(C)]
pub struct DriftSpikeLine {
    /// UTF-8 bytes, not NUL-terminated, without the line ending.
    pub text: *const u8,
    /// Number of bytes at `text`.
    pub len: u32,
}

/// Opens `path` for reading. Returns null if it cannot be opened or mapped.
/// The caller owns the result and frees it with `drift_spike_close`.
///
/// # Safety
///
/// `path` must be a valid NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drift_spike_open(path: *const c_char) -> *mut SpikeText {
    if path.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: the caller promises a NUL-terminated string.
    let path = unsafe { CStr::from_ptr(path) };
    let Ok(path) = path.to_str() else {
        return std::ptr::null_mut();
    };
    match SpikeText::open(Path::new(path)) {
        Ok(text) => Box::into_raw(Box::new(text)),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Frees a store. Every line slice borrowed from it becomes invalid.
///
/// # Safety
///
/// `text` must be null or a pointer from `drift_spike_open` not yet closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drift_spike_close(text: *mut SpikeText) {
    if !text.is_null() {
        // SAFETY: the caller promises it came from `drift_spike_open`.
        drop(unsafe { Box::from_raw(text) });
    }
}

/// Lines that can be served now; grows until indexing finishes.
///
/// # Safety
///
/// `text` must be a live pointer from `drift_spike_open`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drift_spike_line_count(text: *const SpikeText) -> u64 {
    // SAFETY: the caller promises a live store.
    unsafe { &*text }.line_count()
}

/// Whether every line has been indexed.
///
/// # Safety
///
/// `text` must be a live pointer from `drift_spike_open`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drift_spike_is_indexed(text: *const SpikeText) -> bool {
    // SAFETY: the caller promises a live store.
    unsafe { &*text }.is_indexed()
}

/// Writes up to `count` lines starting at `first` into `out` and returns how
/// many it wrote. The slices stay valid until the next `drift_spike_insert`
/// or `drift_spike_close` on this store.
///
/// # Safety
///
/// `text` must be a live pointer from `drift_spike_open`, and `out` must
/// have room for `count` entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drift_spike_lines(
    text: *const SpikeText,
    first: u64,
    count: u32,
    out: *mut DriftSpikeLine,
) -> u32 {
    // SAFETY: the caller promises a live store.
    let text = unsafe { &*text };
    let mut lines = Vec::with_capacity(count as usize);
    text.lines(first, count as usize, &mut lines);
    for (slot, line) in lines.iter().enumerate() {
        let entry = DriftSpikeLine {
            text: line.as_ptr(),
            len: u32::try_from(line.len()).unwrap_or(u32::MAX),
        };
        // SAFETY: `slot` is below `count`, which `out` has room for.
        unsafe { out.add(slot).write(entry) };
    }
    lines.len() as u32
}

/// Writes the style runs of one line into `out` (at most `cap`) and returns
/// how many it wrote. Offsets are UTF-16 units from the start of the line.
///
/// # Safety
///
/// `line` must point to `len` readable bytes and `out` must have room for
/// `cap` entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drift_spike_style_runs(
    line: *const u8,
    len: u32,
    out: *mut StyleRun,
    cap: u32,
) -> u32 {
    if len == 0 || cap == 0 {
        return 0;
    }
    // SAFETY: the caller promises `len` readable bytes.
    let line = unsafe { std::slice::from_raw_parts(line, len as usize) };
    let mut runs = Vec::new();
    style_runs(line, &mut runs);
    runs.truncate(cap as usize);
    for (slot, run) in runs.iter().enumerate() {
        // SAFETY: `slot` is below `cap`, which `out` has room for.
        unsafe { out.add(slot).write(*run) };
    }
    runs.len() as u32
}

/// Inserts `len` bytes into line `line` at byte offset `col`. Returns the
/// store's new revision, or 0 if there is no such line.
///
/// # Safety
///
/// `text` must be a live pointer from `drift_spike_open` with no borrowed
/// line slices still in use, and `bytes` must point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drift_spike_insert(
    text: *mut SpikeText,
    line: u64,
    col: u32,
    bytes: *const u8,
    len: u32,
) -> u64 {
    // SAFETY: the caller promises a live store and exclusive use of it.
    let text = unsafe { &mut *text };
    // SAFETY: the caller promises `len` readable bytes.
    let bytes = unsafe { std::slice::from_raw_parts(bytes, len as usize) };
    text.insert(line, col as usize, bytes).unwrap_or(0)
}
