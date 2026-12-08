//! The editor benchmark of drift for Linux, as the Mac's
//! `EditorBenchmark` and `Scripts/bench-check.py`: what is asked for on
//! the command line, the numbers a run gathers, the report it writes (the
//! Mac's keys, so the two read alike), and the limits it is held to.
//!
//! `drift --benchmark FILE --report REPORT [--wrap] [--at LINE:COLUMN]
//! [--no-limits]` opens FILE in a window of its own, then, a frame at a
//! time: waits for the first frame, scrolls for two seconds at ten
//! screens a second (turning round at either end), jumps to 150 random
//! places, and types 150 characters in the middle of the file. The
//! report is written to REPORT and each number is said against its
//! limit; a missed limit fails the run unless `--no-limits`.
//!
//! What is timed as a draw is the editor's snapshot: the lines laid out
//! and recorded for GTK to render. GTK renders after, on its own, so the
//! frames dropped are the measure of the whole.

use serde_json::{Value, json};

/// What the command line asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// The file to open.
    pub file: String,
    /// Where the report is written.
    pub report: String,
    /// Wrapped, in a window narrow enough that most lines take two rows.
    pub wrap: bool,
    /// Where to type, for a file whose weight is not at its middle line.
    pub at: Option<(u64, u64)>,
    /// Say the numbers without failing on a miss: a slower machine.
    pub enforce: bool,
}

impl Options {
    /// Reads `--benchmark FILE --report REPORT ...` from the arguments
    /// after the program's name. None without `--benchmark`; an error to
    /// say for one that is not whole.
    ///
    /// # Errors
    /// What is wrong with the arguments.
    pub fn parse(arguments: &[String]) -> Option<Result<Self, String>> {
        let at = |flag: &str| {
            arguments
                .iter()
                .position(|word| word == flag)
                .map(|index| arguments.get(index + 1).cloned())
        };
        let file = at("--benchmark")?;
        Some((|| {
            let file = file.ok_or("--benchmark needs a file")?;
            let report = at("--report")
                .flatten()
                .ok_or("--benchmark needs --report REPORT")?;
            let at = match at("--at") {
                None => None,
                Some(place) => {
                    let place = place.ok_or("--at needs LINE:COLUMN")?;
                    let (line, column) = place.split_once(':').ok_or("--at needs LINE:COLUMN")?;
                    Some((
                        line.parse().map_err(|_| "--at needs LINE:COLUMN")?,
                        column.parse().map_err(|_| "--at needs LINE:COLUMN")?,
                    ))
                }
            };
            Ok(Self {
                file,
                report,
                wrap: arguments.iter().any(|word| word == "--wrap"),
                at,
                enforce: !arguments.iter().any(|word| word == "--no-limits"),
            })
        })())
    }
}

/// Samples, summed up as the Mac's `SampleSummary`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summary {
    /// How many samples.
    pub count: usize,
    /// The least.
    pub min: f64,
    /// The mean.
    pub mean: f64,
    /// The median.
    pub p50: f64,
    /// The 95th percentile.
    pub p95: f64,
    /// The 99th percentile.
    pub p99: f64,
    /// The most.
    pub max: f64,
}

impl Summary {
    /// None when there are no samples.
    #[must_use]
    pub fn of(samples: &[f64]) -> Option<Self> {
        if samples.is_empty() {
            return None;
        }
        let mut sorted = samples.to_vec();
        sorted.sort_by(f64::total_cmp);
        // Nearest rank: the smallest value with at least `percent` of the
        // samples at or below it.
        let percentile = |percent: f64| {
            let rank = (percent / 100.0 * sorted.len() as f64).ceil() as usize;
            sorted[rank.clamp(1, sorted.len()) - 1]
        };
        Some(Self {
            count: sorted.len(),
            min: sorted[0],
            mean: sorted.iter().sum::<f64>() / sorted.len() as f64,
            p50: percentile(50.0),
            p95: percentile(95.0),
            p99: percentile(99.0),
            max: sorted[sorted.len() - 1],
        })
    }

    fn json(&self) -> Value {
        json!({
            "count": self.count, "min": self.min, "mean": self.mean,
            "p50": self.p50, "p95": self.p95, "p99": self.p99, "max": self.max,
        })
    }
}

/// A part of the run: its frames and its draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phase {
    /// Frames it ran for.
    pub frames: usize,
    /// Frames whose interval was more than 1.5 frames.
    pub dropped_frames: usize,
    /// Draws that alone took longer than a frame.
    pub draws_over_budget: usize,
    /// How long the draws took.
    pub draw_ms: Option<Summary>,
}

impl Phase {
    /// From the intervals between frames and the draws, in ms, against
    /// a frame of `budget_ms`.
    #[must_use]
    pub fn of(intervals: &[f64], draws: &[f64], budget_ms: f64) -> Self {
        Self {
            frames: intervals.len(),
            dropped_frames: intervals.iter().filter(|ms| **ms > budget_ms * 1.5).count(),
            draws_over_budget: draws.iter().filter(|ms| **ms > budget_ms).count(),
            draw_ms: Summary::of(draws),
        }
    }

    fn json(&self) -> Value {
        json!({
            "frames": self.frames,
            "droppedFrames": self.dropped_frames,
            "drawsOverBudget": self.draws_over_budget,
            "drawMs": self.draw_ms.as_ref().map(Summary::json),
        })
    }
}

/// What a run found.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// The file's name.
    pub file: String,
    /// Its size.
    pub bytes: u64,
    /// Its lines.
    pub lines: u64,
    /// Whether it was wrapped.
    pub wrap: bool,
    /// The display's frames a second.
    pub refresh_hz: u32,
    /// A frame, in ms.
    pub frame_budget_ms: f64,
    /// Reading the file into the engine.
    pub open_ms: f64,
    /// From before the file was opened until its first frame was drawn.
    pub first_draw_ms: f64,
    /// Scrolling.
    pub scroll: Option<Phase>,
    /// Jumping to random places.
    pub jump: Option<Phase>,
    /// From before a character is typed until its frame has been drawn.
    pub key_to_draw_ms: Option<Summary>,
}

impl Report {
    /// The report as written: the Mac's keys, and `platform`.
    #[must_use]
    pub fn json(&self) -> Value {
        json!({
            "platform": "linux",
            "file": self.file,
            "bytes": self.bytes,
            "lines": self.lines,
            "wrap": self.wrap,
            "refreshHz": self.refresh_hz,
            "frameBudgetMs": self.frame_budget_ms,
            "openMs": self.open_ms,
            "firstDrawMs": self.first_draw_ms,
            "scroll": self.scroll.as_ref().map(Phase::json),
            "jump": self.jump.as_ref().map(Phase::json),
            "keyToDrawMs": self.key_to_draw_ms.as_ref().map(Summary::json),
        })
    }

    /// Each number against its limit, as lines to print, and how many
    /// limits were missed. A part that did not run is a miss.
    #[must_use]
    pub fn checked(&self) -> (Vec<String>, usize) {
        let mut lines = vec![format!(
            "{}{}: {} bytes, {} lines, {} Hz (frame {:.2} ms)",
            self.file,
            if self.wrap { ", wrapped" } else { "" },
            self.bytes,
            self.lines,
            self.refresh_hz,
            self.frame_budget_ms
        )];
        let mut missed = 0;
        let draw_p99 = |phase: &Option<Phase>| {
            phase
                .as_ref()
                .and_then(|phase| phase.draw_ms)
                .map_or(f64::INFINITY, |draws| draws.p99)
        };
        let dropped = |phase: &Option<Phase>| {
            phase
                .as_ref()
                .map_or(f64::INFINITY, |phase| phase.dropped_frames as f64)
        };
        let values = [
            self.open_ms,
            self.first_draw_ms,
            draw_p99(&self.scroll),
            dropped(&self.scroll),
            draw_p99(&self.jump),
            self.key_to_draw_ms.map_or(f64::INFINITY, |key| key.p99),
        ];
        for (limit, value) in LIMITS.iter().zip(values) {
            let over = value > limit.most;
            missed += usize::from(over);
            let unit = if limit.count { "" } else { " ms" };
            lines.push(format!(
                "  {:28} {:>8}{unit}   limit {}{unit}{}",
                limit.label,
                if limit.count {
                    format!("{value}")
                } else {
                    format!("{value:.2}")
                },
                limit.most,
                if over { "   MISSED" } else { "" }
            ));
        }
        (lines, missed)
    }
}

/// A number a run is held to.
pub struct Limit {
    /// What is measured.
    pub label: &'static str,
    /// The most it may be.
    pub most: f64,
    /// A count, not milliseconds.
    pub count: bool,
}

/// The limits, for a release build under the virtual display the checks
/// run on (Xvfb at 60 Hz, drawn by the CPU, where a release build
/// measured about half of each), in the Mac's order. Like the Mac's
/// they sit well above what is measured, so a regression trips them and
/// ordinary noise does not; they are not the product budgets of
/// docs/PLAN.md section 8.
pub const LIMITS: [Limit; 6] = [
    Limit {
        label: "open the file",
        most: 300.0,
        count: false,
    },
    Limit {
        label: "first frame after opening",
        most: 1500.0,
        count: false,
    },
    Limit {
        label: "scroll: draw p99",
        most: 16.0,
        count: false,
    },
    Limit {
        label: "scroll: frames dropped",
        most: 80.0,
        count: true,
    },
    Limit {
        label: "jump: draw p99",
        most: 40.0,
        count: false,
    },
    Limit {
        label: "typing: key to drawn p99",
        most: 80.0,
        count: false,
    },
];

/// The Mac's fixed sequence (xorshift), so every run jumps to the same
/// places.
#[derive(Clone, Debug)]
pub struct Random(u64);

impl Default for Random {
    fn default() -> Self {
        Self(0x9E37_79B9_7F4A_7C15)
    }
}

impl Random {
    /// The next number below `bound` (which is at least 1).
    pub fn below(&mut self, bound: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % bound.max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn the_command_line_is_read() {
        assert_eq!(Options::parse(&words("a.rs")), None);
        let options = Options::parse(&words("--benchmark f.py --report r.json --wrap"))
            .unwrap()
            .unwrap();
        assert_eq!(options.file, "f.py");
        assert_eq!(options.report, "r.json");
        assert!(options.wrap && options.enforce);
        assert_eq!(options.at, None);
        let options = Options::parse(&words(
            "--benchmark f.py --report r.json --at 3:40 --no-limits",
        ))
        .unwrap()
        .unwrap();
        assert_eq!(options.at, Some((3, 40)));
        assert!(!options.enforce && !options.wrap);
        assert!(Options::parse(&words("--benchmark f.py")).unwrap().is_err());
        assert!(
            Options::parse(&words("--benchmark f.py --report r --at 3"))
                .unwrap()
                .is_err()
        );
    }

    #[test]
    fn summaries_take_the_nearest_rank() {
        let samples: Vec<f64> = (1..=100).map(f64::from).collect();
        let summary = Summary::of(&samples).unwrap();
        assert_eq!(summary.count, 100);
        assert_eq!((summary.min, summary.max), (1.0, 100.0));
        assert_eq!((summary.p50, summary.p95, summary.p99), (50.0, 95.0, 99.0));
        assert!((summary.mean - 50.5).abs() < 1e-9);
        assert_eq!(Summary::of(&[]), None);
        assert_eq!(Summary::of(&[3.0]).unwrap().p99, 3.0);
    }

    #[test]
    fn frames_late_by_half_a_frame_are_dropped() {
        let phase = Phase::of(&[16.7, 16.6, 25.1, 40.0], &[1.0, 17.0], 16.67);
        assert_eq!(phase.frames, 4);
        assert_eq!(phase.dropped_frames, 2);
        assert_eq!(phase.draws_over_budget, 1);
    }

    #[test]
    fn the_report_has_the_macs_keys_and_is_held_to_the_limits() {
        let phase = Phase::of(&[16.7; 10], &[1.0; 10], 16.67);
        let report = Report {
            file: "source-100k.py".to_owned(),
            bytes: 10,
            lines: 2,
            wrap: false,
            refresh_hz: 60,
            frame_budget_ms: 16.67,
            open_ms: 10.0,
            first_draw_ms: 100.0,
            scroll: Some(phase),
            jump: Some(phase),
            key_to_draw_ms: Summary::of(&[2.0]),
        };
        let json = report.json();
        assert_eq!(json["platform"], "linux");
        assert_eq!(json["scroll"]["drawMs"]["p99"], 1.0);
        assert_eq!(json["keyToDrawMs"]["p50"], 2.0);
        let (lines, missed) = report.checked();
        assert_eq!(missed, 0);
        assert_eq!(lines.len(), 1 + LIMITS.len());
        let slow = Report {
            open_ms: 10_000.0,
            jump: None,
            ..report
        };
        let (lines, missed) = slow.checked();
        assert_eq!(missed, 2);
        assert!(lines[1].ends_with("MISSED"));
    }

    #[test]
    fn the_random_places_are_the_same_every_run() {
        let mut one = Random::default();
        let mut two = Random::default();
        let first: Vec<u64> = (0..5).map(|_| one.below(1000)).collect();
        assert_eq!(first, (0..5).map(|_| two.below(1000)).collect::<Vec<_>>());
        assert!(first.iter().all(|n| *n < 1000));
    }
}
