// The C ABI of the drift engine (libdrift.a, built from engine/crates/drift-ffi).
//
// This header and engine/crates/drift-ffi/src/lib.rs change together. Bump
// ABI_VERSION in engine/crates/drift-kernel/src/lib.rs, and Engine.expectedABI
// in Sources/DriftCore/Engine.swift, on any change an older shell could not
// call safely.
//
// The engine is not thread-safe: call it from one thread. Memory it lends (a
// response, a viewport) is valid until the next call of the same kind on the
// same engine and is never freed by the caller.

#ifndef DRIFT_H
#define DRIFT_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// The engine's version as a static NUL-terminated UTF-8 string, for example
// "0.0.1". Never NULL. Do not free.
const char *drift_engine_version(void);

// The version of this C ABI. Compare it with the value the shell was built
// against before calling anything else.
uint32_t drift_abi_version(void);

// An engine: open documents and the commands that act on them. A document is
// seen through one or more views (one for each pane showing it), each with
// cursors of its own; documents and views have ids from one sequence.
typedef struct DriftEngine DriftEngine;

// A new engine with no documents, or NULL if it cannot be made. Free it with
// drift_engine_free.
DriftEngine *drift_engine_new(void);
void drift_engine_free(DriftEngine *engine);

// Runs one command. `request` is JSON: {"cmd": name, "args": {...}}. The
// answer is JSON: {"ok": true, "result": ...} or
// {"ok": false, "error": {"code": ..., "message": ...}}.
//
// The answer is borrowed: valid until the next drift_send on this engine.
// NULL only if `engine` is NULL.
const char *drift_send(DriftEngine *engine, const char *request);

// A caret on a line.
typedef struct {
    uint32_t column; // UTF-16 units from the start of the line, or of the slice
    bool primary;    // the cursor the view follows
} DriftCaret;

// The part of a selection that lies on one line.
typedef struct {
    uint32_t start;        // UTF-16 units from the start of the line
    uint32_t end;          // UTF-16 units from the start of the line
    bool through_line_end; // the selection continues past this line
} DriftSpan;

// What a stretch of a line is, for coloring.
typedef struct {
    uint32_t start; // UTF-16 units from the start of the line
    uint32_t end;   // UTF-16 units from the start of the line
    uint8_t role;   // which role: the command syntax.roles names them in order
} DriftStyle;

// A stretch of a line that is picked out for a reason other than what it is.
typedef struct {
    uint32_t start; // UTF-16 units from the start of the line
    uint32_t end;   // UTF-16 units from the start of the line
    uint8_t kind;   // why: DRIFT_MARK_BRACKET, DRIFT_MARK_FOUND, a pin,
                    // one of the kinds from DRIFT_MARK_ERROR, or
                    // DRIFT_MARK_KEPT
} DriftMark;

// The bracket by the caret, or its partner.
#define DRIFT_MARK_BRACKET 0
// Text that is being looked for (highlight.set, slot 0). The kinds after
// it, up to DRIFT_MARK_FOUND + 8, are the pins: slot n is kind
// DRIFT_MARK_FOUND + n.
#define DRIFT_MARK_FOUND 1
// What a language server found wrong, by how bad it is: an error, a
// warning, something to know, a hint. These can lie over one another
// and over the other kinds, and one can run over several lines.
#define DRIFT_MARK_ERROR 10
#define DRIFT_MARK_WARNING 11
#define DRIFT_MARK_INFO 12
#define DRIFT_MARK_HINT 13
// What a find is kept to (find.within): what was selected when Find in
// Selection was turned on. It lies under the other kinds.
#define DRIFT_MARK_KEPT 14

// One line to draw, or one slice of a line.
typedef struct {
    const uint8_t *text; // UTF-8, not NUL-terminated, no line ending
    uint32_t text_len;
    const DriftCaret *carets;
    uint32_t caret_count;
    const DriftSpan *spans;
    uint32_t span_count;
    const DriftStyle *styles; // what each colored stretch is, in order; none
                              // for a long line or a slice
    uint32_t style_count;
    const DriftMark *marks; // what is picked out on the line, in order; none
                            // for a long line or a slice
    uint32_t mark_count;
    bool is_long;    // too long to hand over whole: a long line of a viewport has no
                     // text, carets or spans; ask for them with drift_line_slice
    uint64_t length; // UTF-16 units in the whole line
    uint64_t start;  // the column this text starts at: 0 for a line, a slice's start
    uint64_t number; // which line of the document this is, from 0
    uint8_t fold;    // whether a fold starts here: DRIFT_FOLD_NONE, _CAN or _FOLDED;
                     // always DRIFT_FOLD_NONE for a slice
    uint8_t change;  // how the line stands against what git's index holds of the
                     // file: DRIFT_CHANGE_NONE, _ADDED, _MODIFIED or _REMOVED;
                     // always DRIFT_CHANGE_NONE for a slice
} DriftLine;

// The line is as the index has it, or nobody has asked (git.track).
#define DRIFT_CHANGE_NONE 0
// The index has no such line.
#define DRIFT_CHANGE_ADDED 1
// The line is in place of one or more the index has.
#define DRIFT_CHANGE_MODIFIED 2
// Lines the index has are gone from just above this one.
#define DRIFT_CHANGE_REMOVED 3

// No fold starts on the line.
#define DRIFT_FOLD_NONE 0
// Something could be folded under the line.
#define DRIFT_FOLD_CAN 1
// The view has something folded under the line.
#define DRIFT_FOLD_FOLDED 2

// A window of the lines one view shows of one document: consecutive, but for
// the lines the view has folded, which are left out. Each line says which
// line of the document it is.
typedef struct {
    uint64_t revision;       // unchanged means the text is unchanged
    uint64_t total_lines;    // lines in the whole document, folded or not
    uint64_t first_line;     // number of the first line at `lines`
    uint64_t primary_line;   // where the primary caret is, in or out of view
    uint32_t primary_column; // in UTF-16 units
    uint32_t line_count;
    const DriftLine *lines;
    bool pending; // the colors may change though the text has not: the
                  // document is still being parsed, ask again shortly
} DriftViewport;

// Fills `out` with `line_count` lines of what the view `view` shows, with
// that view's carets and selections, from the first line in view at or after
// `first_line`: lines the view has folded are stepped over. A document's id
// may be given instead and means the document's first view. False if there is
// no such view or document, or an argument is NULL.
//
// Everything `out` points to is borrowed: valid until the next
// drift_viewport on this engine, or a drift_send that changes the document.
bool drift_viewport(DriftEngine *engine, uint64_t view, uint64_t first_line, uint32_t line_count, DriftViewport *out);

// As drift_viewport, for whoever is looking as `scope` (a window, say): what
// that scope looks for (`highlight.set` with slot 0 and that scope) is marked,
// and no other scope's. The pins are marked for every scope. drift_viewport is
// scope 0. Borrowed the same way, until the next drift_viewport or
// drift_viewport_for.
bool drift_viewport_for(DriftEngine *engine, uint64_t scope, uint64_t view, uint64_t first_line, uint32_t line_count, DriftViewport *out);

// Fills `out` with one slice of one line of what `view` shows: the text of
// `column_count` columns of `line` from `start_column`, with the carets and
// the parts of selections in it. Their columns count from the slice's start,
// which is `out->start`. This is how a line marked `is_long` is drawn, a
// screen's worth at a time; any line can be asked for this way.
//
// A slice does not start or end inside a character: each end is moved back to
// where a caret can be, so slices asked for end to end are the whole line and
// a slice may start a little before `start_column`. A caret exactly where a
// slice ends is in that slice and in the next. A slice from past the end of
// the line is empty. False if there is no such view, document or line, or an
// argument is NULL.
//
// What `out` points to is borrowed: valid until the next drift_line_slice on
// this engine, or a drift_send that changes the document. It does not disturb
// a viewport being read.
bool drift_line_slice(DriftEngine *engine, uint64_t view, uint64_t line, uint64_t start_column, uint32_t column_count, DriftLine *out);

// An estimate of how many rows a document takes when its lines are wrapped,
// summed over blocks of lines.
typedef struct {
    uint64_t lines;       // lines in the whole document
    uint32_t block;       // lines each entry at `rows` covers; the last may cover fewer
    uint32_t count;
    const uint32_t *rows; // estimated rows of each block, in order
} DriftRowEstimate;

// Fills `out` with an estimate of how many rows the document `view` shows
// takes when its lines are wrapped at `columns` characters, in blocks of
// `block` lines. The shell wraps with its font and only measures the lines it
// draws; this is what its scroll bar goes by for the rest. A line counts by
// its length in UTF-16 units, and a line the view has folded takes no rows.
// A document's id may be given instead of a
// view's. False if there is no such view or document, `columns` or `block` is
// zero, an argument is NULL, or the text is too large to count quickly.
//
// What `out` points to is borrowed: valid until the next drift_row_estimate
// on this engine.
bool drift_row_estimate(DriftEngine *engine, uint64_t view, uint32_t columns, uint32_t block, DriftRowEstimate *out);

#ifdef __cplusplus
}
#endif

#endif // DRIFT_H
