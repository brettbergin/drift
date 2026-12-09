//! The Mac's benchmarks other than the editor's, for drift for Linux
//! (drift_shell::bench says what is measured and the limits;
//! drift_shell::bench_fixtures writes what they run on):
//!
//! - `drift --benchmark-preview FILE --report REPORT [--no-limits]`: the
//!   Markdown preview of FILE made in a window of its own and its first
//!   frame drawn, once and then twenty times more (the Mac's
//!   `PreviewBenchmark`, which measures its space-bar preview). With no
//!   FILE there, a megabyte of made-up Markdown is written to it first.
//! - `drift --benchmark-folders DIR [--only ...] [--no-limits]`: the file
//!   finder, the search of a folder, the index of names and a look for
//!   flows, each over a made-up folder written under DIR once, through
//!   the engine's commands as the windows ask them (the Mac's
//!   `find-budget`, `search-budget`, `symbols-budget` and `flow-budget`).
//!   No window: what is measured is the engine and its answers.
//!
//! `make linux-bench` runs both after the editor's
//! (Scripts/linux-bench.sh).

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib, graphene};
use serde_json::{Value, json};

use crate::engine::Shared;
use crate::preview::Preview;
use drift_shell::bench::{
    FINDER_LIMITS, FLOW_LIMITS, Folder, FolderOptions, INDEX_LIMITS, Limit, PreviewOptions,
    PreviewReport, SEARCH_LIMITS, Summary,
};
use drift_shell::bench_fixtures as fixtures;

/// Previews after the first.
const AGAIN: usize = 20;
/// How big the Markdown written for the preview is: a megabyte, as the
/// Mac's preview is held to.
const PREVIEW_BYTES: usize = 1_000_000;

fn engine() -> Shared {
    let resources = drift_shell::places::find_resources(
        |name| std::env::var(name).ok(),
        std::env::current_exe().ok().as_deref(),
        &crate::source_root(),
    );
    let shared = Shared::new(&resources);
    // A first look is timed as one with nothing kept from another run.
    let _ = shared.run("flow.store", json!({ "off": true }));
    shared
}

fn millis(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

// MARK: The Markdown preview

/// Runs the preview's benchmark; what to exit with.
pub fn preview(options: PreviewOptions) -> glib::ExitCode {
    let app = adw::Application::new(None::<&str>, gio::ApplicationFlags::NON_UNIQUE);
    let status = Rc::new(Cell::new(1u8));
    let set = Rc::clone(&status);
    // A megabyte of made-up Markdown, written once, when FILE is not there.
    let file = Path::new(&options.file);
    if !file.exists() {
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(file, fixtures::markdown(PREVIEW_BYTES)));
        if let Err(error) = written {
            eprintln!(
                "drift: benchmark: {} could not be written: {error}",
                file.display()
            );
            return glib::ExitCode::from(1);
        }
    }
    app.connect_activate(move |app| {
        crate::config::start(None);
        let engine = engine();
        let run = Rc::new(PreviewRun {
            app: app.clone(),
            engine,
            options: options.clone(),
            samples: RefCell::new(Vec::new()),
            status: Rc::clone(&set),
        });
        run.once();
    });
    app.run_with_args::<&str>(&[]);
    glib::ExitCode::from(status.get())
}

struct PreviewRun {
    app: adw::Application,
    engine: Shared,
    options: PreviewOptions,
    samples: RefCell<Vec<f64>>,
    status: Rc<Cell<u8>>,
}

impl PreviewRun {
    /// One preview: the file read, its preview made in a window of its
    /// own, and its first frame drawn; then the next, or the report.
    fn once(self: &Rc<Self>) {
        let started = Instant::now();
        let doc = match self
            .engine
            .run("doc.open", json!({ "path": self.options.file }))
        {
            Ok(doc) => doc.get("id").and_then(Value::as_u64).unwrap_or(0),
            Err(failure) => {
                eprintln!(
                    "drift: benchmark: cannot open {}: {}",
                    self.options.file, failure.message
                );
                self.app.quit();
                return;
            }
        };
        let preview = Preview::new(&self.engine, doc);
        let view = preview.view(|| {});
        let window = gtk::Window::new();
        window.set_default_size(900, 640);
        window.set_child(Some(&view.scroller));
        window.present();
        let this = Rc::clone(self);
        let held = RefCell::new(Some(preview));
        // The frame after the one the text was laid out for is drawn.
        let rendered = Rc::new(Cell::new(false));
        let closing = window.clone();
        view.text.add_tick_callback(move |text, _| {
            if !text.is_drawable() || text.height() == 0 {
                return glib::ControlFlow::Continue;
            }
            if rendered.get() {
                return glib::ControlFlow::Break;
            }
            rendered.set(true);
            // Drawn now, as GTK would draw it to the screen.
            let (width, height) = (closing.width(), closing.height());
            let paintable = gtk::WidgetPaintable::new(Some(&closing));
            let snapshot = gtk::Snapshot::new();
            paintable.snapshot(&snapshot, f64::from(width), f64::from(height));
            if let (Some(node), Some(renderer)) = (snapshot.to_node(), closing.renderer()) {
                let bounds = graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
                let _ = renderer.render_texture(&node, Some(&bounds));
            }
            this.samples.borrow_mut().push(millis(started));
            // Let go of the document, as the next preview does.
            held.take();
            let _ = this.engine.run("doc.close", json!({ "doc": doc }));
            closing.destroy();
            let next = Rc::clone(&this);
            glib::idle_add_local_once(move || next.next());
            glib::ControlFlow::Break
        });
    }

    fn next(self: &Rc<Self>) {
        let samples = self.samples.borrow().clone();
        if samples.len() <= AGAIN {
            self.once();
            return;
        }
        let file = Path::new(&self.options.file);
        let report = PreviewReport {
            file: file
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
            bytes: std::fs::metadata(file).map_or(0, |meta| meta.len()),
            first_ms: samples[0],
            again: Summary::of(&samples[1..])
                .unwrap_or_else(|| Summary::of(&[samples[0]]).expect("one sample makes a summary")),
        };
        let written = serde_json::to_string_pretty(&report.json())
            .map_err(|error| error.to_string())
            .and_then(|text| {
                std::fs::write(&self.options.report, text).map_err(|error| error.to_string())
            });
        if let Err(why) = &written {
            eprintln!("drift: benchmark: the report could not be written: {why}");
        }
        let (lines, missed) = report.checked();
        for line in lines {
            println!("{line}");
        }
        let failed = missed > 0 && self.options.enforce;
        if failed {
            eprintln!("{missed} limit(s) missed");
        }
        self.status.set(u8::from(failed || written.is_err()));
        self.app.quit();
    }
}

// MARK: The folders

/// Runs the folders' benchmarks; what to exit with.
pub fn folders(options: &FolderOptions) -> glib::ExitCode {
    let engine = engine();
    let root = PathBuf::from(&options.root);
    let mut missed = 0;
    for folder in &options.only {
        let dir = root.join(folder.name());
        let written = match folder {
            Folder::Finder => fixtures::write_finder(&dir),
            Folder::Search => fixtures::write_search(&dir),
            Folder::Index => fixtures::write_index(&dir),
            Folder::Flow => fixtures::write_flow(&dir),
        };
        if let Err(error) = written {
            eprintln!(
                "drift: benchmark: {} could not be written: {error}",
                dir.display()
            );
            missed += 1;
            continue;
        }
        let measured = match folder {
            Folder::Finder => finder(&engine, &dir),
            Folder::Search => search(&engine, &dir),
            Folder::Index => index(&engine, &dir),
            Folder::Flow => flow(&engine, &dir),
        };
        let (said, limits, values) = match measured {
            Ok(measured) => measured,
            Err(why) => {
                eprintln!("drift: benchmark: {}: {why}", folder.name());
                missed += 1;
                continue;
            }
        };
        println!("{said}");
        for (limit, value) in limits.iter().zip(values) {
            let (line, over) = limit.said(value);
            println!("{line}");
            missed += usize::from(over);
        }
    }
    if missed > 0 && options.enforce {
        eprintln!("{missed} limit(s) missed");
        return glib::ExitCode::from(1);
    }
    glib::ExitCode::SUCCESS
}

/// What a folder's run says, its limits, and its numbers in their order.
type Measured = (String, &'static [Limit], Vec<f64>);

fn run(engine: &Shared, name: &str, args: Value) -> Result<Value, String> {
    engine
        .run(name, args)
        .map_err(|failure| format!("{name}: {}", failure.message))
}

/// Opens `dir` as a folder and waits for its files to be listed.
fn open(engine: &Shared, dir: &Path) -> Result<(u64, Value), String> {
    let opened = run(
        engine,
        "workspace.open",
        json!({ "path": dir.to_string_lossy() }),
    )?;
    let workspace = opened
        .get("id")
        .and_then(Value::as_u64)
        .ok_or("the folder has no number")?;
    let listed = run(engine, "workspace.wait", json!({ "workspace": workspace }))?;
    Ok((workspace, listed))
}

/// Reads every file under `dir` once, so the disk is not what is timed.
/// How many bytes.
fn read_through(dir: &Path) -> u64 {
    let mut bytes = 0;
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                bytes += std::fs::read(&path).map_or(0, |text| text.len() as u64);
            }
        }
    }
    bytes
}

/// Each query typed into the file finder a letter at a time, as the
/// palette asks (`workspace.find`, sixty shown).
fn finder(engine: &Shared, dir: &Path) -> Result<Measured, String> {
    let (workspace, listed) = open(engine, dir)?;
    let files = listed.get("files").and_then(Value::as_u64).unwrap_or(0);
    let mut times = Vec::new();
    for query in fixtures::FINDER_QUERIES {
        for typed in 1..=query.len() {
            let started = Instant::now();
            let found = run(
                engine,
                "workspace.find",
                json!({ "workspace": workspace, "query": &query[..typed], "limit": 60 }),
            )?;
            times.push(millis(started));
            std::hint::black_box(found);
        }
    }
    let summary = Summary::of(&times).ok_or("nothing was typed")?;
    let _ = run(engine, "workspace.close", json!({ "workspace": workspace }));
    Ok((
        format!(
            "find: {files} paths, a key p50 {:.2} ms, worst {:.2} ms",
            summary.p50, summary.max
        ),
        &FINDER_LIMITS,
        vec![summary.max],
    ))
}

/// Runs a search of `pattern` to its end, as the search panel polls it:
/// until the first result, until the last, and how many matches.
fn timed_search(
    engine: &Shared,
    workspace: u64,
    pattern: &str,
    regex: bool,
    case_sensitive: bool,
) -> Result<(f64, f64, u64), String> {
    let started = Instant::now();
    let search = run(
        engine,
        "search.start",
        json!({ "workspace": workspace, "pattern": pattern, "regex": regex,
                "case_sensitive": case_sensitive }),
    )?
    .get("search")
    .and_then(Value::as_u64)
    .ok_or("the search has no number")?;
    let mut first = None;
    let mut after = 0;
    loop {
        let found = run(
            engine,
            "search.poll",
            json!({ "search": search, "after": after }),
        )?;
        after += found
            .get("files")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        let matches = found.get("matches").and_then(Value::as_u64).unwrap_or(0);
        if first.is_none() && matches > 0 {
            first = Some(millis(started));
        }
        if found.get("done").and_then(Value::as_bool) == Some(true) {
            let whole = millis(started);
            return Ok((first.unwrap_or(whole), whole, matches));
        }
        std::thread::sleep(Duration::from_micros(200));
    }
}

fn search(engine: &Shared, dir: &Path) -> Result<Measured, String> {
    let (workspace, listed) = open(engine, dir)?;
    let files = listed.get("files").and_then(Value::as_u64).unwrap_or(0);
    let bytes = read_through(dir);
    let (mut first, mut whole, mut found) = (0.0f64, 0.0f64, 0);
    for _ in 0..3 {
        let (one, all, matches) =
            timed_search(engine, workspace, fixtures::SEARCH_NEEDLE, false, true)?;
        first = first.max(one);
        whole = whole.max(all);
        found = matches;
    }
    let expected = (fixtures::SEARCH_FILES / 100) as u64;
    if found != expected {
        return Err(format!("found {found} matches of {expected}"));
    }
    // For the record, with no limit, as the Mac's.
    let (_, ignoring_case, _) =
        timed_search(engine, workspace, "DRIFT_search_NEEDLE", false, false)?;
    let (_, pattern, _) = timed_search(engine, workspace, r"drift_\w+_needle\b", true, true)?;
    let _ = run(engine, "workspace.close", json!({ "workspace": workspace }));
    Ok((
        format!(
            "search: {files} files, {:.2} GB, {found} matches: first {first:.1} ms, all {whole:.0} ms \
             (ignoring case {ignoring_case:.0} ms; a regular expression {pattern:.0} ms)",
            bytes as f64 / 1e9
        ),
        &SEARCH_LIMITS,
        vec![first, whole],
    ))
}

fn index(engine: &Shared, dir: &Path) -> Result<Measured, String> {
    let bytes = read_through(dir);
    let (workspace, _) = open(engine, dir)?;
    let started = Instant::now();
    let status = run(engine, "symbols.wait", json!({ "workspace": workspace }))?;
    let first_pass = millis(started);
    let files = status.get("files").and_then(Value::as_u64).unwrap_or(0);
    let symbols = status.get("symbols").and_then(Value::as_u64).unwrap_or(0);
    if (files as usize) < fixtures::INDEX_FILES
        || (symbols as usize) < fixtures::INDEX_FILES * fixtures::INDEX_IN_EACH
    {
        return Err(format!(
            "read {files} files and found {symbols} definitions: are the grammars built (make grammars)?"
        ));
    }
    let mut second_pass = 0.0f64;
    for _ in 0..3 {
        run(
            engine,
            "workspace.refresh",
            json!({ "workspace": workspace }),
        )?;
        run(engine, "workspace.wait", json!({ "workspace": workspace }))?;
        let started = Instant::now();
        run(engine, "symbols.wait", json!({ "workspace": workspace }))?;
        second_pass = second_pass.max(millis(started));
    }
    let mut keys = Vec::new();
    for query in fixtures::INDEX_QUERIES {
        for typed in 1..=query.len() {
            let started = Instant::now();
            let found = run(
                engine,
                "symbols.find",
                json!({ "workspace": workspace, "query": &query[..typed], "limit": 50 }),
            )?;
            keys.push(millis(started));
            std::hint::black_box(found);
        }
    }
    let keys = Summary::of(&keys).ok_or("nothing was typed")?;
    let mut definitions = 0.0f64;
    let mut found = 0;
    for _ in 0..5 {
        let started = Instant::now();
        let answer = run(
            engine,
            "symbols.definitions",
            json!({ "workspace": workspace, "name": fixtures::INDEX_NEEDLE }),
        )?;
        definitions = definitions.max(millis(started));
        found = answer
            .get("definitions")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
    }
    let defined = fixtures::INDEX_FILES.div_ceil(fixtures::INDEX_NEEDLE_EVERY);
    if found != defined {
        return Err(format!(
            "found {found} definitions of a name defined {defined} times"
        ));
    }
    let _ = run(engine, "workspace.close", json!({ "workspace": workspace }));
    Ok((
        format!(
            "symbols: {files} files, {:.0} MB, {symbols} definitions; a key p50 {:.0} ms, worst {:.0} ms",
            bytes as f64 / 1e6,
            keys.p50,
            keys.max
        ),
        &INDEX_LIMITS,
        vec![first_pass, second_pass, keys.p50, definitions],
    ))
}

/// A look for flows over the folder, as Find Flows asks it: how long,
/// and what it found.
fn look(engine: &Shared, workspace: u64) -> Result<(f64, Value), String> {
    let started = Instant::now();
    let flow = run(engine, "flow.start", json!({ "workspace": workspace }))?
        .get("flow")
        .cloned()
        .ok_or("the look has no number")?;
    run(engine, "flow.wait", json!({ "flow": flow }))?;
    let took = millis(started);
    Ok((took, run(engine, "flow.poll", json!({ "flow": flow }))?))
}

fn flow(engine: &Shared, dir: &Path) -> Result<Measured, String> {
    let (workspace, _) = open(engine, dir)?;
    let (first, found) = look(engine, workspace)?;
    let files = found.get("files").and_then(Value::as_u64).unwrap_or(0);
    let paths = found
        .get("paths")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    if files as usize != fixtures::FLOW_PYTHON_FILES + fixtures::FLOW_JAVASCRIPT_FILES || paths == 0
    {
        return Err(format!(
            "read {files} files and found {paths} paths: are the grammars built (make grammars)?"
        ));
    }
    let mut again = f64::MAX;
    for _ in 0..3 {
        again = again.min(look(engine, workspace)?.0);
    }
    let changed = fixtures::flow_changed(dir);
    let mut one_changed = f64::MAX;
    for round in 0..3 {
        let mut text = fixtures::flow_python(0);
        text.push_str(&format!(
            "\n\ndef added_{round}(value):\n    return value\n"
        ));
        std::fs::write(&changed, text).map_err(|error| error.to_string())?;
        one_changed = one_changed.min(look(engine, workspace)?.0);
    }
    std::fs::write(&changed, fixtures::flow_python(0)).map_err(|error| error.to_string())?;
    let _ = run(engine, "workspace.close", json!({ "workspace": workspace }));
    Ok((
        format!("flow: {files} files, {paths} paths"),
        &FLOW_LIMITS,
        vec![first, again, one_changed],
    ))
}
