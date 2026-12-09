//! `drift --benchmark FILE --report REPORT [--wrap] [--at LINE:COLUMN]
//! [--no-limits]`: the editor measured on a file, as the Mac's
//! `EditorBenchmark` (drift_shell::bench says what is measured and the
//! limits). A window of its own shows the file, with no session, no
//! control socket and no other drift asked; a frame at a time it settles,
//! scrolls, jumps and types, then writes the report and says each number
//! against its limit. `make linux-bench` runs it (Scripts/linux-bench.sh).

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};

use crate::editor::EditorView;
use crate::engine::Shared;
use drift_shell::bench::{Options, Phase, Random, Report, Summary};

/// Frames of jumping, and characters typed.
const JUMPS: u32 = 150;
const KEYS: u32 = 150;

enum Step {
    Settle,
    /// Until this frame time, in microseconds.
    Scroll(i64),
    Jump(u32),
    Typing(u32),
    Done,
}

struct Run {
    step: Step,
    report: Report,
    last_frame: i64,
    intervals: Vec<f64>,
    draws: Vec<f64>,
    drawn: usize,
    keys: Vec<f64>,
    /// When the character not yet drawn was typed.
    key_typed: Option<Instant>,
    random: Random,
    direction: f64,
}

impl Run {
    fn begin(&mut self, step: Step) {
        self.intervals.clear();
        self.draws.clear();
        self.step = step;
    }

    fn phase(&self) -> Phase {
        Phase::of(&self.intervals, &self.draws, self.report.frame_budget_ms)
    }
}

/// Runs the benchmark; what to exit with.
pub fn run(options: Options) -> glib::ExitCode {
    let app = adw::Application::new(None::<&str>, gio::ApplicationFlags::NON_UNIQUE);
    let status = Rc::new(Cell::new(1u8));
    let set = Rc::clone(&status);
    app.connect_activate(move |app| {
        if let Err(why) = start(app, &options, Rc::clone(&set)) {
            eprintln!("drift: benchmark: {why}");
            app.quit();
        }
    });
    app.run_with_args::<&str>(&[]);
    glib::ExitCode::from(status.get())
}

fn start(app: &adw::Application, options: &Options, status: Rc<Cell<u8>>) -> Result<(), String> {
    let resources = drift_shell::places::find_resources(
        |name| std::env::var(name).ok(),
        std::env::current_exe().ok().as_deref(),
        &crate::source_root(),
    );
    crate::config::start(None);
    let engine = Shared::new(&resources);
    let started = Instant::now();
    let doc = engine
        .run("doc.open", json!({ "path": options.file }))
        .map_err(|failure| format!("cannot open {}: {}", options.file, failure.message))?;
    let open_ms = started.elapsed().as_secs_f64() * 1000.0;
    let (Some(id), Some(view)) = (
        doc.get("id").and_then(Value::as_u64),
        doc.get("view").and_then(Value::as_u64),
    ) else {
        return Err("the engine opened no view".to_owned());
    };
    let lines = doc.get("lines").and_then(Value::as_u64).unwrap_or(1);
    let bytes = std::fs::metadata(&options.file).map_or(0, |meta| meta.len());

    let editor = EditorView::new(engine.clone(), id, view, crate::config::colors());
    editor.set_wrap(options.wrap);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_child(Some(&editor));
    let window = adw::ApplicationWindow::new(app);
    window.set_title(Some("drift benchmark"));
    // The same size every time, so the numbers compare; wrapped, narrow
    // enough that most lines take two rows or more.
    window.set_default_size(if options.wrap { 560 } else { 1400 }, 900);
    window.set_content(Some(&scroller));
    window.present();
    editor.grab_focus();

    let hz = window
        .surface()
        .and_then(|surface| gtk::prelude::WidgetExt::display(&window).monitor_at_surface(&surface))
        .map(|monitor| monitor.refresh_rate() / 1000)
        .filter(|hz| *hz > 0)
        .and_then(|hz| u32::try_from(hz).ok())
        .unwrap_or(60);
    let run = Rc::new(RefCell::new(Run {
        step: Step::Settle,
        report: Report {
            file: Path::new(&options.file)
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
            bytes,
            lines,
            wrap: options.wrap,
            refresh_hz: hz,
            frame_budget_ms: 1000.0 / f64::from(hz),
            open_ms,
            first_draw_ms: 0.0,
            scroll: None,
            jump: None,
            key_to_draw_ms: None,
        },
        last_frame: 0,
        intervals: Vec::new(),
        draws: Vec::new(),
        drawn: 0,
        keys: Vec::new(),
        key_typed: None,
        random: Random::default(),
        direction: 1.0,
    }));
    let drawn = Rc::clone(&run);
    editor.set_on_draw(Some(Box::new(move |ms| {
        let mut run = drawn.borrow_mut();
        run.drawn += 1;
        run.draws.push(ms);
        if let Some(typed) = run.key_typed.take() {
            run.keys.push(typed.elapsed().as_secs_f64() * 1000.0);
        }
    })));
    let options = options.clone();
    let app = app.clone();
    editor.add_tick_callback(move |widget, clock| {
        let Some(editor) = widget.downcast_ref::<EditorView>() else {
            return glib::ControlFlow::Break;
        };
        if tick(editor, clock, &run, &options, started) {
            return glib::ControlFlow::Continue;
        }
        editor.set_on_draw(None);
        let report = run.borrow().report.clone();
        status.set(finish(&report, &options));
        app.quit();
        glib::ControlFlow::Break
    });
    Ok(())
}

/// One frame of the run. Whether there is more to do.
fn tick(
    editor: &EditorView,
    clock: &gtk::gdk::FrameClock,
    run: &Rc<RefCell<Run>>,
    options: &Options,
    started: Instant,
) -> bool {
    let now = clock.frame_time();
    let mut run = run.borrow_mut();
    let interval = if run.last_frame == 0 {
        0.0
    } else {
        (now - run.last_frame) as f64 / 1000.0
    };
    run.last_frame = now;
    let adjustment = editor.vadjustment();
    match run.step {
        Step::Settle => {
            if run.drawn == 0 {
                editor.queue_draw();
                return true;
            }
            run.report.first_draw_ms = started.elapsed().as_secs_f64() * 1000.0;
            run.begin(Step::Scroll(now + 2_000_000));
        }
        Step::Scroll(until) => {
            run.intervals.push(interval);
            if let Some(adjustment) = adjustment {
                // Ten screens a second, by distance on screen as the
                // wheel scrolls.
                let speed = 10.0 * adjustment.page_size();
                let before = adjustment.value();
                adjustment.set_value(before + run.direction * speed * interval / 1000.0);
                if interval > 0.0 && adjustment.value() == before {
                    // The end of the text: back the other way.
                    run.direction = -run.direction;
                }
            }
            if now >= until {
                run.report.scroll = Some(run.phase());
                run.begin(Step::Jump(JUMPS));
            }
        }
        Step::Jump(remaining) => {
            run.intervals.push(interval);
            let lines = run.report.lines.max(1);
            let place = run.random.below(lines * 1024) as f64 / (lines * 1024) as f64;
            if let Some(adjustment) = adjustment {
                let room = adjustment.upper() - adjustment.page_size();
                adjustment.set_value(place * room.max(0.0));
            }
            if remaining > 1 {
                run.step = Step::Jump(remaining - 1);
            } else {
                run.report.jump = Some(run.phase());
                run.begin(Step::Typing(KEYS));
                // Type in the middle of the file, unless told where.
                let (line, column) = options.at.unwrap_or((run.report.lines / 2, 0));
                drop(run);
                let _ = editor.command("cursor.set", json!({ "line": line, "column": column }));
            }
        }
        Step::Typing(remaining) => {
            // A character at a time, each once the last has been drawn.
            if run.key_typed.is_some() {
                return true;
            }
            if remaining == 0 {
                run.report.key_to_draw_ms = Summary::of(&run.keys);
                run.step = Step::Done;
                return false;
            }
            run.key_typed = Some(Instant::now());
            run.step = Step::Typing(remaining - 1);
            drop(run);
            // As a key press types: through the input method's path.
            let _ = editor.command("edit.insert", json!({ "text": "x" }));
        }
        Step::Done => return false,
    }
    true
}

/// Writes the report and says each number against its limit; what to
/// exit with.
fn finish(report: &Report, options: &Options) -> u8 {
    let written = serde_json::to_string_pretty(&report.json())
        .map_err(|error| error.to_string())
        .and_then(|text| std::fs::write(&options.report, text).map_err(|error| error.to_string()));
    if let Err(why) = written {
        eprintln!("drift: benchmark: cannot write {}: {why}", options.report);
        return 1;
    }
    let (lines, missed) = report.checked();
    for line in lines {
        println!("{line}");
    }
    if let (Some(scroll), Some(jump), Some(keys)) =
        (report.scroll, report.jump, report.key_to_draw_ms)
    {
        println!(
            "  (scroll {} frames, draw p50 {:.2} ms; jump p50 {:.2} ms, {} of {} draws over a frame; typing p50 {:.2} ms, max {:.2} ms)",
            scroll.frames,
            scroll.draw_ms.map_or(0.0, |draws| draws.p50),
            jump.draw_ms.map_or(0.0, |draws| draws.p50),
            jump.draws_over_budget,
            jump.frames,
            keys.p50,
            keys.max
        );
    }
    if missed > 0 && options.enforce {
        eprintln!("{missed} limit(s) missed");
        return 1;
    }
    0
}
