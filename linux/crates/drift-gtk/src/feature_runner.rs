//! The features drift starts by itself (docs/extending.md): each folder of
//! the features folder with a `feature.toml`, run from its folder with
//! `DRIFT_SOCKET` and a token of its own (`DRIFT_TOKEN`) in its
//! environment, once drift listens. One that stops is started again, a
//! little later each time it stops at once; that it did not start is said
//! once; and every one is stopped when drift stops listening. The folder
//! is watched and read again when it changes. A port of the Mac's
//! `FeatureRunner`, with GIO's subprocesses on the main context in place
//! of threads.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gio, glib};
use serde_json::{Map, Value};

use drift_shell::control;
use drift_shell::feature_programs::{self, Backoff, Program};
use drift_shell::settings::SettingsFile;
use drift_shell::toml::Document;

struct Running {
    program: Program,
    process: Option<gio::Subprocess>,
    /// Which start this is: an ending heard of a start before is not.
    start: u64,
    started: Instant,
    /// What it waits before it is next started, if it stops at once.
    wait: f64,
    /// Whether its not starting has been said.
    said: bool,
    /// The end of what it has written to its standard error.
    complaint: Rc<RefCell<Vec<u8>>>,
    token: Option<String>,
}

struct Runner {
    folder: PathBuf,
    features: RefCell<BTreeMap<String, Running>>,
    stopped: Cell<bool>,
    starts: Cell<u64>,
    backoff: Backoff,
    monitor: RefCell<Option<gio::FileMonitor>>,
    booked: Cell<bool>,
    /// The problems last said, so a reading says only what is new.
    said: RefCell<Vec<String>>,
}

thread_local! {
    static RUNNER: RefCell<Option<Rc<Runner>>> = const { RefCell::new(None) };
}

fn runner() -> Option<Rc<Runner>> {
    RUNNER.with(|runner| runner.borrow().clone())
}

/// Starts every feature in the features folder, and watches it.
pub fn start() {
    let Some(folder) = feature_programs::folder(|name| std::env::var(name).ok()) else {
        return;
    };
    let runner = Rc::new(Runner {
        folder,
        features: RefCell::new(BTreeMap::new()),
        stopped: Cell::new(false),
        starts: Cell::new(0),
        backoff: Backoff::default(),
        monitor: RefCell::new(None),
        booked: Cell::new(false),
        said: RefCell::new(Vec::new()),
    });
    RUNNER.with(|kept| kept.replace(Some(Rc::clone(&runner))));
    runner.read();
    runner.watch();
}

/// Stops every feature, and starts none again.
pub fn stop() {
    let Some(runner) = RUNNER.with(|kept| kept.borrow_mut().take()) else {
        return;
    };
    runner.stopped.set(true);
    if let Some(monitor) = runner.monitor.take() {
        monitor.cancel();
    }
    for (_, running) in std::mem::take(&mut *runner.features.borrow_mut()) {
        if let Some(process) = running.process {
            process.send_signal(15);
        }
    }
}

/// Each feature's settings, by its id: what each feature drift starts
/// declares, with what config.toml gives in its place.
pub fn feature_settings() -> BTreeMap<String, Map<String, Value>> {
    let programs: Vec<Program> = runner()
        .map(|runner| {
            runner
                .features
                .borrow()
                .values()
                .map(|running| running.program.clone())
                .collect()
        })
        .unwrap_or_default();
    let file =
        crate::config::store().map(|store| Document::parse(&store.read(&SettingsFile::Config)));
    let (settings, problems) = feature_programs::settings(&programs, file.as_ref());
    for problem in problems {
        crate::log::problem(
            &format!("config.toml, line {}: {}", problem.line, problem.message),
            "",
        );
    }
    settings
}

impl Runner {
    /// Reads the folder and takes what it holds as the features there are
    /// now: one that is new is started, one that is gone is stopped, one
    /// to be run another way is stopped and run that way.
    fn read(self: &Rc<Self>) {
        let (programs, problems) = feature_programs::programs(&self.folder);
        let mut said = Vec::new();
        for problem in problems {
            let line = format!(
                "the feature {} cannot be started: {}",
                problem.name, problem.message
            );
            if !self.said.borrow().contains(&line) {
                tell(&line);
            }
            said.push(line);
        }
        self.said.replace(said);
        let wanted: BTreeMap<String, Program> = programs
            .into_iter()
            .map(|program| (program.name.clone(), program))
            .collect();
        let mut gone = Vec::new();
        for (name, running) in self.features.borrow().iter() {
            let same = wanted.get(name).is_some_and(|program| {
                program.run == running.program.run && program.folder == running.program.folder
            });
            if !same {
                gone.push(name.clone());
            }
        }
        for name in gone {
            if let Some(running) = self.features.borrow_mut().remove(&name) {
                if let Some(process) = running.process {
                    process.send_signal(15);
                }
                if let Some(token) = running.token {
                    crate::control::forget(&token);
                }
            }
        }
        for (name, program) in wanted {
            let had = self.features.borrow().contains_key(&name);
            if had {
                if let Some(running) = self.features.borrow_mut().get_mut(&name) {
                    running.program = program;
                }
                continue;
            }
            self.features.borrow_mut().insert(
                name.clone(),
                Running {
                    program,
                    process: None,
                    start: 0,
                    started: Instant::now(),
                    wait: self.backoff.first,
                    said: false,
                    complaint: Rc::default(),
                    token: None,
                },
            );
            self.launch(&name);
        }
        crate::control::settings_changed();
    }

    /// Watches the folder, or the nearest folder above it that is there.
    fn watch(self: &Rc<Self>) {
        let watched = self
            .folder
            .ancestors()
            .find(|folder| folder.is_dir())
            .map(PathBuf::from);
        let Some(watched) = watched else { return };
        let monitor = match gio::File::for_path(&watched)
            .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        {
            Ok(monitor) => monitor,
            Err(error) => {
                crate::log::problem("the features folder cannot be watched", &error.to_string());
                return;
            }
        };
        let weak = Rc::downgrade(self);
        monitor.connect_changed(move |_, _, _, _| {
            let Some(runner) = weak.upgrade() else { return };
            if runner.booked.replace(true) {
                return;
            }
            let again = Rc::downgrade(&runner);
            glib::timeout_add_local_once(Duration::from_millis(300), move || {
                let Some(runner) = again.upgrade() else {
                    return;
                };
                runner.booked.set(false);
                if runner.stopped.get() {
                    return;
                }
                runner.read();
                // The folder may have been made since: watch it now.
                let was = runner.monitor.take();
                runner.watch();
                if let Some(was) = was {
                    was.cancel();
                }
            });
        });
        self.monitor.replace(Some(monitor));
    }

    /// Says, once, that `name` did not start.
    fn failed(&self, name: &str, why: &str) {
        let mut features = self.features.borrow_mut();
        let Some(running) = features.get_mut(name) else {
            return;
        };
        if running.said {
            return;
        }
        running.said = true;
        drop(features);
        tell(&format!("the feature {name} did not start: {why}"));
    }

    /// Starts the feature `name`.
    fn launch(self: &Rc<Self>, name: &str) {
        if self.stopped.get() {
            return;
        }
        let Some(socket) = crate::control::socket_path() else {
            return;
        };
        let (program, old_token) = {
            let features = self.features.borrow();
            let Some(running) = features.get(name) else {
                return;
            };
            if running.process.is_some() {
                return;
            }
            (running.program.clone(), running.token.clone())
        };
        // A token of its own, each time it starts, and never one drift
        // itself was started with.
        if let Some(old) = old_token {
            crate::control::forget(&old);
        }
        let token = control::new_token();
        crate::control::admit(&token, &program.name, program.permissions.clone());
        let launcher = gio::SubprocessLauncher::new(
            gio::SubprocessFlags::STDIN_INHERIT
                | gio::SubprocessFlags::STDOUT_SILENCE
                | gio::SubprocessFlags::STDERR_PIPE,
        );
        launcher.set_cwd(&program.folder);
        launcher.setenv(control::SOCKET_VARIABLE, &socket, true);
        launcher.setenv(control::TOKEN_VARIABLE, &token, true);
        let argv: Vec<&std::ffi::OsStr> = program.run.iter().map(std::ffi::OsStr::new).collect();
        let start = self.starts.get() + 1;
        self.starts.set(start);
        let spawned = launcher.spawn(&argv);
        let complaint: Rc<RefCell<Vec<u8>>> = Rc::default();
        {
            let mut features = self.features.borrow_mut();
            let Some(running) = features.get_mut(name) else {
                return;
            };
            running.start = start;
            running.started = Instant::now();
            running.complaint = Rc::clone(&complaint);
            running.token = Some(token);
            running.process = spawned.as_ref().ok().cloned();
        }
        let process = match spawned {
            Ok(process) => process,
            Err(error) => {
                self.failed(
                    name,
                    &format!(
                        "{} could not be run: {}",
                        program.run.join(" "),
                        error.message()
                    ),
                );
                self.again(name);
                return;
            }
        };
        let weak = Rc::downgrade(self);
        let name = name.to_owned();
        glib::MainContext::default().spawn_local(async move {
            // What it writes to its standard error is read as it comes, so
            // that it never waits on drift to read more.
            if let Some(errors) = process.stderr_pipe() {
                while let Ok(bytes) = errors
                    .read_bytes_future(4096, glib::Priority::DEFAULT)
                    .await
                {
                    if bytes.is_empty() {
                        break;
                    }
                    let mut kept = complaint.borrow_mut();
                    kept.extend_from_slice(&bytes);
                    let over = kept.len().saturating_sub(4096);
                    kept.drain(..over);
                }
            }
            let _ = process.wait_future().await;
            if let Some(runner) = weak.upgrade() {
                runner.ended(&name, start, &process);
            }
        });
    }

    /// `name` has stopped: it is started again, unless drift stopped it.
    fn ended(self: &Rc<Self>, name: &str, start: u64, process: &gio::Subprocess) {
        let (ran, wait, complaint) = {
            let mut features = self.features.borrow_mut();
            let Some(running) = features.get_mut(name) else {
                return;
            };
            if running.start != start {
                return;
            }
            running.process = None;
            (
                running.started.elapsed().as_secs_f64(),
                running.wait,
                running.complaint.borrow().clone(),
            )
        };
        if self.stopped.get() {
            return;
        }
        let (now, next, at_once) = self.backoff.after(wait, ran);
        if let Some(running) = self.features.borrow_mut().get_mut(name) {
            running.wait = next;
        }
        if at_once {
            let said = String::from_utf8_lossy(&complaint)
                .lines()
                .rfind(|line| !line.trim().is_empty())
                .map(|line| format!(": {line}"))
                .unwrap_or_default();
            let status = if process.has_exited() {
                process.exit_status()
            } else {
                process.term_sig()
            };
            self.failed(
                name,
                &format!("it stopped at once, with status {status}{said}"),
            );
        }
        self.schedule(name, now);
    }

    /// Starts `name` again after its wait, and makes its next longer.
    fn again(self: &Rc<Self>, name: &str) {
        let Some(wait) = self.features.borrow().get(name).map(|running| running.wait) else {
            return;
        };
        if let Some(running) = self.features.borrow_mut().get_mut(name) {
            running.wait = (wait * 2.0).min(self.backoff.longest);
        }
        self.schedule(name, wait);
    }

    /// Starts `name` in `wait` seconds.
    fn schedule(self: &Rc<Self>, name: &str, wait: f64) {
        let weak = Rc::downgrade(self);
        let name = name.to_owned();
        glib::timeout_add_local_once(Duration::from_secs_f64(wait), move || {
            if let Some(runner) = weak.upgrade() {
                runner.launch(&name);
            }
        });
    }
}

/// Says `line` in the log and, briefly, in the window in front.
fn tell(line: &str) {
    crate::log::problem(line, "");
    if let Some(window) = crate::window::all().last() {
        window.say_briefly(line);
    }
}
