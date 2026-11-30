# Spike 2: the render loop

Run 2026-11-29 on macOS 27.2.1, Apple M5 Max, built-in 120 Hz display,
release build. Code: `engine/crates/drift-spike-text`,
`engine/crates/drift-ffi/src/spike.rs`, `Sources/DriftUI/Spike`,
`Scripts/spike-render.sh`.

The spike's code was removed in M1, when the real editor replaced it. It
is in the history at commit `48a01da`.

## Answer

CoreText is fast enough. The simplest possible version, which redraws every
visible line on every frame with no tiling and no GPU text, uses about an
eighth of a 120 Hz frame while scrolling, and a keystroke is drawn in under
2 ms. drift does not need a Metal renderer for M1.

## Numbers

Window of 1400 x 900 points (48 or 49 lines). Two runs; the worse figure of
the two is shown. The frame budget at 120 Hz is 8.33 ms.

| Measure                                   | Budget  | 100k-line source (5.5 MB) | 1 GB log (9.8M lines) |
|-------------------------------------------|---------|---------------------------|-----------------------|
| First frame drawn after opening           | 1 s     | 48 ms                     | 55 ms                 |
| Every line indexed                        | -       | 48 ms                     | 127 ms                |
| Scroll, 100 lines/s: draw time p99        | 8.33 ms | 1.01 ms                   | 1.19 ms               |
| Scroll, 490 lines/s: draw time p99        | 8.33 ms | 1.16 ms                   | 1.29 ms               |
| Frames dropped while scrolling            | 0       | 1 of 1,916                | 0 of 1,920            |
| New place every frame: draw p50 / p99 / max | -     | 0.73 / 7.0 / 12.4 ms      | 1.03 / 9.0 / 11.8 ms  |
| New place every frame: draws over budget  | -       | 3 of 300                  | 4 of 300              |
| Keystroke to drawn: p50 / p99 / max       | 8 ms    | 0.63 / 1.63 / 1.75 ms     | 0.83 / 1.60 / 1.79 ms |

The one dropped frame was a single 24.7 ms gap in the first run's first
scroll phase; the second run had none.

## What was measured

The path under test, once per frame: display link tick, one call into Rust
for the visible lines (borrowed slices of the mapped file, no copy), shape
any line not seen before with CoreText (decode UTF-8, ask Rust for style
runs, build an attributed string, make a CTLine), then draw every visible
line, its line number, and the caret into one layer-backed NSView.

- **Scroll** phases move the viewport at a fixed speed for 4 seconds each.
- **New place every frame** jumps to a random line 300 times, so all 49
  lines are shaped from nothing each frame. It is the worst case, not a
  real workload: a real jump is one frame.
- **Keystroke to drawn** inserts one character through the C ABI (a
  synchronous call), reshapes that line, and draws at once, 300 times.
- "Draw time" is CPU time inside the draw. "Dropped" comes from gaps in the
  display link's timestamps. "Over budget" counts draws longer than one
  refresh, which reach the screen a refresh late.

## Findings

1. **The cost is shaping, not drawing.** A frame of cached lines draws in
   0.3 to 0.6 ms. Shaping a screenful from nothing typically takes about
   1 ms; the tail (up to 12 ms) is the first time CoreText meets unusual
   glyphs such as emoji and accented text.
2. **The seam costs nothing measurable.** The per-frame engine call is
   inside the 0.3 ms figure. Borrowed slices across the C ABI work as the
   plan assumed.
3. **Mapping plus a background index makes file size nearly irrelevant.**
   The 1 GB file showed its first frame at 55 ms and had all 9.8 million
   lines indexed at 127 ms.
4. **The line index is too big as written.** One 8-byte entry per line is
   78 MB for the 1 GB log. The M1 rope should keep sampled line offsets.
5. **Two hazards for M1.** A mapped file that another process truncates
   raises SIGBUS on access. And the spike cuts lines at 4096 bytes; a
   minified one-line file needs a real plan.

## Not measured

- A slower Mac. This is an M5 Max; the margin is about 7x on scrolling,
  which leaves room, but it is not evidence.
- A larger or external display. Filling the background scales with pixels.
- Real highlighting. The stand-in tokenizer is trivial; tree-sitter will
  run off the main thread, but its per-frame query cost is unknown.
- Soft wrap, which changes how lines map to rows.
- The input-method path, event delivery, and the wait for the next
  refresh. "Keystroke to drawn" starts at the insert and ends when the
  frame is drawn, not when it is on the glass.
- Compositing cost directly (only through dropped frames), and memory.

## Decision

- **CoreText for M1, no Metal.** Keep the renderer behind a protocol so
  Metal can be revisited if a slower Mac or a 6K display misses the budget.
- **Cache shaped lines by line and revision**, as the spike does; it is
  what makes scrolling cheap.
- **Turn these phases into gates.** M1 should run scroll, jump, and typing
  as benchmarks in `make check`. Suggested limits on this Mac, leaving
  slower machines headroom: scroll draw p99 2 ms, keystroke to drawn p99
  3 ms, first frame of a 1 GB file 150 ms.
