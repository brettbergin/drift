//! The C ABI between the drift engine and the Swift shell.
//!
//! Every symbol here is declared in `Sources/CDrift/drift.h`; the two must
//! change together. Rules for this file:
//!
//! - Nothing unwinds across the boundary. A function that can panic catches
//!   it and returns an error value.
//! - Strings handed to C are NUL-terminated UTF-8 and say who frees them.
//! - Memory the engine lends (a response, a viewport, an estimate) stays valid until the
//!   next call of the same kind on the same engine, and is never freed by
//!   the caller.

use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;

use drift_kernel::{Engine, RowEstimate, Viewport};
pub use drift_kernel::{
    LineCaret as DriftCaret, LineMark as DriftMark, LineSpan as DriftSpan, LineStyle as DriftStyle,
};

/// The engine's version as a static NUL-terminated UTF-8 string, for example
/// `"0.0.1"`. Never null. The caller must not free it.
#[unsafe(no_mangle)]
pub extern "C" fn drift_engine_version() -> *const c_char {
    static VERSION: OnceLock<CString> = OnceLock::new();
    VERSION
        .get_or_init(|| CString::new(drift_kernel::version()).unwrap_or_default())
        .as_ptr()
}

/// The version of this C ABI. The shell compares it with the value it was
/// built against before calling anything else.
#[unsafe(no_mangle)]
pub extern "C" fn drift_abi_version() -> u32 {
    drift_kernel::ABI_VERSION
}

/// An engine, plus the memory it lends to the shell.
pub struct DriftEngine {
    engine: Engine,
    /// The last response from `drift_send`.
    response: CString,
    /// The last viewport from `drift_viewport`, and the line records that
    /// point into it.
    viewport: Viewport,
    lines: Vec<DriftLine>,
    /// The last slice from `drift_line_slice`. Its own storage, so that
    /// asking for a slice leaves the viewport being drawn as it was.
    slice: Viewport,
    /// The last estimate from `drift_row_estimate`.
    estimate: RowEstimate,
}

/// One line to draw. Every pointer is borrowed from the engine.
#[repr(C)]
pub struct DriftLine {
    /// UTF-8, not NUL-terminated, without the line ending.
    pub text: *const u8,
    /// Bytes at `text`.
    pub text_len: u32,
    /// The carets on this line, in order.
    pub carets: *const DriftCaret,
    /// Entries at `carets`.
    pub caret_count: u32,
    /// The selected stretches of this line, in order.
    pub spans: *const DriftSpan,
    /// Entries at `spans`.
    pub span_count: u32,
    /// What each colored stretch of this line is, in order. None for a
    /// long line or a slice.
    pub styles: *const DriftStyle,
    /// Entries at `styles`.
    pub style_count: u32,
    /// The stretches of this line that are picked out for a reason
    /// other than what they are (the bracket by the caret and its
    /// partner), in order. None for a long line or a slice.
    pub marks: *const DriftMark,
    /// Entries at `marks`.
    pub mark_count: u32,
    /// Whether the line is too long to hand over whole. A long line of a
    /// viewport comes without text, carets, or selections: ask for those
    /// in slices, with `drift_line_slice`.
    pub is_long: bool,
    /// The length of the whole line in UTF-16 units.
    pub length: u64,
    /// The column the text here starts at: 0 for a line of a viewport,
    /// and where a slice starts.
    pub start: u64,
    /// Which line of the document this is, from 0. A viewport leaves
    /// out the lines its view has folded, so its lines are in order but
    /// not always one after another.
    pub number: u64,
    /// Whether a fold starts on this line: 0 no, 1 one could, 2 the
    /// view has one. Always 0 for a slice.
    pub fold: u8,
    /// How the line stands against what git's index holds of the
    /// file: 0 as it is there (or nobody asked), 1 new, 2 in place of
    /// other lines, 3 the line that lines were taken from above.
    /// Always 0 for a slice.
    pub change: u8,
}

impl Default for DriftLine {
    fn default() -> Self {
        Self {
            text: std::ptr::null(),
            text_len: 0,
            carets: std::ptr::null(),
            caret_count: 0,
            spans: std::ptr::null(),
            span_count: 0,
            styles: std::ptr::null(),
            style_count: 0,
            marks: std::ptr::null(),
            mark_count: 0,
            is_long: false,
            length: 0,
            start: 0,
            number: 0,
            fold: 0,
            change: 0,
        }
    }
}

/// `line` of `viewport` as C reads it, pointing into the viewport.
fn lend(viewport: &Viewport, line: &drift_kernel::ViewLine) -> DriftLine {
    let (text, carets, spans, styles, marks) = (
        viewport.text(line),
        viewport.carets(line),
        viewport.selections(line),
        viewport.styles(line),
        viewport.marks(line),
    );
    DriftLine {
        text: text.as_ptr(),
        text_len: text.len() as u32,
        carets: carets.as_ptr(),
        caret_count: carets.len() as u32,
        spans: spans.as_ptr(),
        span_count: spans.len() as u32,
        styles: styles.as_ptr(),
        style_count: styles.len() as u32,
        marks: marks.as_ptr(),
        mark_count: marks.len() as u32,
        is_long: line.long,
        length: line.length,
        start: line.start,
        number: line.number,
        fold: line.fold,
        change: line.change,
    }
}

/// A window of consecutive lines of one document, as one view shows it.
#[repr(C)]
pub struct DriftViewport {
    /// The document's revision; unchanged means the text is unchanged.
    pub revision: u64,
    /// How many lines the document has.
    pub total_lines: u64,
    /// The number of the first line at `lines`.
    pub first_line: u64,
    /// The line the primary caret is on, wherever that is.
    pub primary_line: u64,
    /// The primary caret's column, in UTF-16 units.
    pub primary_column: u32,
    /// Entries at `lines`.
    pub line_count: u32,
    /// Borrowed from the engine until the next `drift_viewport` on it.
    pub lines: *const DriftLine,
    /// Whether the colors may change though the text has not: the
    /// document is still being parsed. Ask again shortly.
    pub pending: bool,
}

impl Default for DriftViewport {
    fn default() -> Self {
        Self {
            revision: 0,
            total_lines: 0,
            first_line: 0,
            primary_line: 0,
            primary_column: 0,
            line_count: 0,
            lines: std::ptr::null(),
            pending: false,
        }
    }
}

/// An estimate of how many rows a document takes when its lines are
/// wrapped, summed over blocks of lines.
#[repr(C)]
pub struct DriftRowEstimate {
    /// How many lines the document has.
    pub lines: u64,
    /// How many lines each entry at `rows` covers; the last may cover
    /// fewer.
    pub block: u32,
    /// Entries at `rows`.
    pub count: u32,
    /// Borrowed from the engine until the next `drift_row_estimate` on it.
    pub rows: *const u32,
}

impl Default for DriftRowEstimate {
    fn default() -> Self {
        Self {
            lines: 0,
            block: 0,
            count: 0,
            rows: std::ptr::null(),
        }
    }
}

/// A new engine with no documents. Free it with `drift_engine_free`. Call
/// it from one thread only.
#[unsafe(no_mangle)]
pub extern "C" fn drift_engine_new() -> *mut DriftEngine {
    let engine = catch_unwind(|| DriftEngine {
        engine: Engine::new(),
        response: CString::default(),
        viewport: Viewport::default(),
        lines: Vec::new(),
        slice: Viewport::default(),
        estimate: RowEstimate::default(),
    });
    match engine {
        Ok(engine) => Box::into_raw(Box::new(engine)),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Frees an engine and everything borrowed from it.
///
/// # Safety
///
/// `engine` must be null or a pointer from `drift_engine_new` not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drift_engine_free(engine: *mut DriftEngine) {
    if !engine.is_null() {
        // SAFETY: the caller promises it came from `drift_engine_new`.
        drop(unsafe { Box::from_raw(engine) });
    }
}

/// Runs one command. `request` is JSON of the form
/// `{"cmd": name, "args": {...}}`; the answer is JSON of the form
/// `{"ok": true, "result": ...}` or
/// `{"ok": false, "error": {"code": ..., "message": ...}}`.
///
/// The answer is a NUL-terminated string borrowed from the engine, valid
/// until the next `drift_send` on it. Null only if `engine` is null.
///
/// # Safety
///
/// `engine` must be null or a live pointer from `drift_engine_new`, and
/// `request` must be null or a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drift_send(
    engine: *mut DriftEngine,
    request: *const c_char,
) -> *const c_char {
    // SAFETY: the caller promises null or a live engine.
    let Some(state) = (unsafe { engine.as_mut() }) else {
        return std::ptr::null();
    };
    let request = if request.is_null() {
        ""
    } else {
        // SAFETY: the caller promises a NUL-terminated string.
        unsafe { CStr::from_ptr(request) }.to_str().unwrap_or("")
    };
    let response = catch_unwind(AssertUnwindSafe(|| state.engine.run_json(request))).unwrap_or_else(|_| {
        r#"{"ok":false,"error":{"code":"panic","message":"the engine failed while running this command"}}"#.to_owned()
    });
    // JSON never holds a raw NUL, so this cannot fail; the fallback keeps
    // the function total anyway.
    state.response = CString::new(response).unwrap_or_default();
    state.response.as_ptr()
}

/// Fills `out` with `line_count` lines from `first_line` of what the view
/// `view` shows, with that view's carets and selections. A document's id
/// may be given instead and means the document's first view. False if
/// there is no such view or document, or an argument is null.
///
/// Everything `out` points to is borrowed from the engine and valid until
/// the next `drift_viewport` on it, or any `drift_send` that changes the
/// document.
///
/// # Safety
///
/// `engine` must be null or a live pointer from `drift_engine_new`, and
/// `out` must be null or point to a `DriftViewport`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drift_viewport(
    engine: *mut DriftEngine,
    view: u64,
    first_line: u64,
    line_count: u32,
    out: *mut DriftViewport,
) -> bool {
    // SAFETY: what the caller promises is what this one asks.
    unsafe { drift_viewport_for(engine, 0, view, first_line, line_count, out) }
}

/// As `drift_viewport`, for whoever is looking as `scope`: what that
/// scope looks for (`highlight.set` with slot 0 and that scope) is
/// marked, and no other scope's. `drift_viewport` is scope 0.
///
/// # Safety
///
/// As for `drift_viewport`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drift_viewport_for(
    engine: *mut DriftEngine,
    scope: u64,
    view: u64,
    first_line: u64,
    line_count: u32,
    out: *mut DriftViewport,
) -> bool {
    // SAFETY: the caller promises null or a live engine.
    let Some(state) = (unsafe { engine.as_mut() }) else {
        return false;
    };
    if out.is_null() {
        return false;
    }
    let filled = catch_unwind(AssertUnwindSafe(|| {
        if !state
            .engine
            .fill_viewport_for(scope, view, first_line, line_count, &mut state.viewport)
        {
            return false;
        }
        let viewport = &state.viewport;
        state.lines.clear();
        state
            .lines
            .extend(viewport.lines.iter().map(|line| lend(viewport, line)));
        true
    }))
    .unwrap_or(false);
    if !filled {
        return false;
    }
    let viewport = DriftViewport {
        revision: state.viewport.revision,
        total_lines: state.viewport.total_lines,
        first_line: state.viewport.first_line,
        primary_line: state.viewport.primary_line,
        primary_column: state.viewport.primary_column,
        line_count: state.lines.len() as u32,
        lines: state.lines.as_ptr(),
        pending: state.viewport.pending,
    };
    // SAFETY: the caller promises `out` points to a `DriftViewport`.
    unsafe { out.write(viewport) };
    true
}

/// Fills `out` with an estimate of how many rows the document `view`
/// shows takes when its lines are wrapped at `columns` characters, summed
/// over blocks of `block` lines. The shell wraps with its font and only
/// measures the lines it draws; this is what its scroll bar goes by for
/// the rest. A document's id may be given instead of a view's. False if
/// there is no such view or document, `columns` or `block` is zero, an
/// argument is null, or the text is too large to count quickly.
///
/// What `out` points to is borrowed from the engine and valid until the
/// next `drift_row_estimate` on it.
///
/// # Safety
///
/// `engine` must be null or a live pointer from `drift_engine_new`, and
/// `out` must be null or point to a `DriftRowEstimate`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drift_row_estimate(
    engine: *mut DriftEngine,
    view: u64,
    columns: u32,
    block: u32,
    out: *mut DriftRowEstimate,
) -> bool {
    // SAFETY: the caller promises null or a live engine.
    let Some(state) = (unsafe { engine.as_mut() }) else {
        return false;
    };
    if out.is_null() {
        return false;
    }
    let filled = catch_unwind(AssertUnwindSafe(|| {
        state
            .engine
            .fill_row_estimate(view, columns, block, &mut state.estimate)
    }))
    .unwrap_or(false);
    if !filled {
        return false;
    }
    let estimate = DriftRowEstimate {
        lines: state.estimate.lines,
        block: state.estimate.block,
        count: state.estimate.rows.len() as u32,
        rows: state.estimate.rows.as_ptr(),
    };
    // SAFETY: the caller promises `out` points to a `DriftRowEstimate`.
    unsafe { out.write(estimate) };
    true
}

/// Fills `out` with one slice of one line of what `view` shows: the text
/// of `column_count` columns of `line` from `start_column`, with the
/// carets and the parts of selections in it, their columns counted from
/// the slice's start, which `out.start` gives. This is how a line marked
/// long is drawn, a screen's worth at a time; any line can be asked for
/// this way. A slice does not start or end inside a character: each end
/// is moved back to where a caret can be, so slices asked for end to end
/// are the whole line. A document's id may be given instead of a view's.
/// False if there is no such view, document, or line, or an argument is
/// null.
///
/// What `out` points to is borrowed from the engine and valid until the
/// next `drift_line_slice` on it, or any `drift_send` that changes the
/// document. It is not the viewport's storage: a viewport being read
/// stays as it was.
///
/// # Safety
///
/// `engine` must be null or a live pointer from `drift_engine_new`, and
/// `out` must be null or point to a `DriftLine`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drift_line_slice(
    engine: *mut DriftEngine,
    view: u64,
    line: u64,
    start_column: u64,
    column_count: u32,
    out: *mut DriftLine,
) -> bool {
    // SAFETY: the caller promises null or a live engine.
    let Some(state) = (unsafe { engine.as_mut() }) else {
        return false;
    };
    if out.is_null() {
        return false;
    }
    let filled = catch_unwind(AssertUnwindSafe(|| {
        state
            .engine
            .fill_line_slice(view, line, start_column, column_count, &mut state.slice)
    }))
    .unwrap_or(false);
    let Some(only) = state.slice.lines.first().filter(|_| filled) else {
        return false;
    };
    // SAFETY: the caller promises `out` points to a `DriftLine`.
    unsafe { out.write(lend(&state.slice, only)) };
    true
}
