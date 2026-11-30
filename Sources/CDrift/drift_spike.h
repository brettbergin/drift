// M0 spike (docs/spikes/render.md): C entry points for the render spike,
// implemented in engine/crates/drift-ffi/src/spike.rs.
//
// Not part of the ABI that drift_abi_version() counts. It shows the shape
// the real hot path will have (borrowed line slices, style runs in UTF-16
// units) and is removed in M1.

#ifndef DRIFT_SPIKE_H
#define DRIFT_SPIKE_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// A file's text, addressable by line. Lines are indexed in the background.
typedef struct DriftSpikeText DriftSpikeText;

// One line: UTF-8 bytes, not NUL-terminated, without the line ending.
// Borrowed: valid until the next drift_spike_insert or drift_spike_close.
typedef struct {
    const uint8_t *text;
    uint32_t len;
} DriftSpikeLine;

// 1 keyword, 2 string, 3 number, 4 comment.
typedef struct {
    uint32_t start; // UTF-16 units from the start of the line
    uint32_t len;   // UTF-16 units
    uint32_t kind;
} DriftSpikeRun;

// NULL if the file cannot be opened. Free with drift_spike_close.
DriftSpikeText *drift_spike_open(const char *path);
void drift_spike_close(DriftSpikeText *text);

// Lines that can be served now; grows until drift_spike_is_indexed.
uint64_t drift_spike_line_count(const DriftSpikeText *text);
bool drift_spike_is_indexed(const DriftSpikeText *text);

// Writes up to `count` lines from `first` into `out`; returns how many.
uint32_t drift_spike_lines(const DriftSpikeText *text, uint64_t first, uint32_t count, DriftSpikeLine *out);

// Writes at most `cap` style runs of one line into `out`; returns how many.
uint32_t drift_spike_style_runs(const uint8_t *line, uint32_t len, DriftSpikeRun *out, uint32_t cap);

// Inserts bytes into a line at a byte offset. Returns the new revision, or
// 0 if there is no such line. Invalidates borrowed lines.
uint64_t drift_spike_insert(DriftSpikeText *text, uint64_t line, uint32_t col, const uint8_t *bytes, uint32_t len);

#ifdef __cplusplus
}
#endif

#endif // DRIFT_SPIKE_H
