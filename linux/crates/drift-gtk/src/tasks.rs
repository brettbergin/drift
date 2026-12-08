//! Tasks (the Mac's `TaskRun` and Run Task, Stop Task): Run Task lists what
//! the folder's projects can run (`workspace.profile`), and the one chosen
//! runs in its project's folder through the person's shell, as a login
//! shell so it finds what it would in their terminal. What it prints shows
//! in a panel under the panes, in the colors it printed it in
//! (`drift_shell::tasks::TerminalText`); a place in a file it names
//! (`src/main.rs:12:5`) is a link that opens it. A line typed in the field
//! under it goes to the task on Return; Ctrl+C interrupts it, Ctrl+D ends
//! its input. Stop Task ends it.
//!
//! The command runs as a `gio::Subprocess` in a process group of its own,
//! so Stop and Ctrl+C reach what it started too; its output is read with
//! asynchronous reads on the main context, and nothing waits on it.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use serde_json::json;

use crate::picker::{self, Found, Item, Source};
use crate::window::Window;
use drift_shell::fuzzy;
use drift_shell::tasks::{self, Joiner, Link, Style, Task, TerminalText};

unsafe extern "C" {
    /// Puts a process in a process group (POSIX).
    safe fn setpgid(pid: i32, pgid: i32) -> i32;
    /// Sends a signal to a process, or to a group given as its negative.
    safe fn kill(pid: i32, signal: i32) -> i32;
}

const SIGINT: i32 = 2;
const SIGKILL: i32 = 9;
const SIGTERM: i32 = 15;
/// How long a stopped command has to end before it is killed.
const FIRMLY: Duration = Duration::from_secs(2);
/// How long after the shell ends its output may still be on its way from
/// what it started before the group is looked at.
const SETTLE: Duration = Duration::from_millis(300);

/// Opens a place a link names: a file, a line and a column.
type Opener = Box<dyn Fn(&Path, u64, u64)>;
/// Shows the panel, or puts it away.
type Shower = Box<dyn Fn(bool)>;
/// A run of the panel, by its label, and its tab at the panel's head.
type Kept = (String, TaskRun, gtk::Box);
/// A folder's tasks, and whether more may come.
type Profiled = (Vec<Task>, bool);

/// A task that is running.
struct Running {
    command: String,
    process: gio::Subprocess,
    /// Its process group: the shell's own number.
    group: i32,
    stopped: Cell<bool>,
    /// The reading of its output, to call off once nobody is left to write.
    reader: RefCell<Option<glib::JoinHandle<()>>>,
    input: RefCell<Option<gio::OutputStream>>,
    /// What is to be written to its input, in order.
    queue: RefCell<VecDeque<String>>,
    writing: Cell<bool>,
    /// Its input is to be closed once what is queued is written.
    closing: Cell<bool>,
}

impl Running {
    /// Whether anything in the task's group is still there.
    fn group_alive(&self) -> bool {
        kill(-self.group, 0) == 0
    }

    fn signal(&self, number: i32) {
        // The group, and the shell itself in any case.
        if kill(-self.group, number) != 0 {
            self.process.send_signal(number);
        }
    }

    /// Ends the command and what it started; whatever has not ended a
    /// moment later is killed outright.
    fn stop(&self) {
        self.stopped.set(true);
        self.signal(SIGTERM);
        let group = self.group;
        glib::timeout_add_local_once(FIRMLY, move || {
            let _ = kill(-group, SIGKILL);
        });
    }
}

/// One task's run in the panel: its output, the field that types to it,
/// and the command while it runs. Cheap to clone.
#[derive(Clone)]
struct TaskRun {
    inner: Rc<Inner>,
}

struct Inner {
    /// What the panel shows of it: the output and the field.
    page: gtk::Box,
    /// How it stands (`running`, `finished`, `exit 2`, `stopped`).
    state: gtk::Label,
    view: gtk::TextView,
    scroller: gtk::ScrolledWindow,
    field: gtk::Entry,
    running: RefCell<Option<Rc<Running>>>,
    /// Counts runs, so that what an old one hands over is for nobody.
    run: Cell<u64>,
    reader: RefCell<TerminalText>,
    joiner: RefCell<Joiner>,
    /// The folder the task runs in, which its links are from.
    folder: RefCell<PathBuf>,
    /// The first line not yet looked through for links.
    scanned: Cell<i32>,
    /// The links found, by line.
    links: RefCell<HashMap<i32, Vec<Link>>>,
    /// The tags made for each style, by how they are named.
    tags: RefCell<HashMap<String, gtk::TextTag>>,
    /// Called to open a place a link names: the panel's.
    open: Rc<RefCell<Option<Opener>>>,
    /// Called when it starts or ends, for the panel to show it.
    changed: RefCell<Option<Box<dyn Fn()>>>,
}

impl TaskRun {
    /// A run with nothing in it yet; `open` opens a place a link names.
    fn new(open: Rc<RefCell<Option<Opener>>>) -> Self {
        let state = gtk::Label::new(None);
        state.add_css_class("drift-task-state");
        let view = gtk::TextView::new();
        view.set_editable(false);
        view.set_cursor_visible(false);
        view.set_monospace(true);
        view.set_wrap_mode(gtk::WrapMode::WordChar);
        view.set_left_margin(10);
        view.set_top_margin(6);
        view.set_bottom_margin(6);
        view.add_css_class("drift-task-output");
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_vexpand(true);
        scroller.set_child(Some(&view));
        let field = gtk::Entry::new();
        field.set_placeholder_text(Some(
            "Type to the task: Return sends the line, Ctrl+C interrupts, Ctrl+D ends its input",
        ));
        field.add_css_class("drift-task-field");
        let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        page.append(&scroller);
        page.append(&field);
        let task = Self {
            inner: Rc::new(Inner {
                page,
                state,
                view,
                scroller,
                field,
                running: RefCell::default(),
                run: Cell::new(0),
                reader: RefCell::default(),
                joiner: RefCell::default(),
                folder: RefCell::default(),
                scanned: Cell::new(0),
                links: RefCell::default(),
                tags: RefCell::default(),
                open,
                changed: RefCell::default(),
            }),
        };
        task.take_typing();
        task.take_clicks();
        task
    }

    /// Tells the panel it started or ended.
    fn changed(&self) {
        if let Some(changed) = self.inner.changed.borrow().as_ref() {
            changed();
        }
    }

    fn downgrade(&self) -> impl Fn() -> Option<Self> + Clone + 'static {
        let weak = Rc::downgrade(&self.inner);
        move || weak.upgrade().map(|inner| Self { inner })
    }

    /// The command of the task running, if one is.
    fn running(&self) -> Option<String> {
        self.inner
            .running
            .borrow()
            .as_ref()
            .map(|running| running.command.clone())
    }

    /// Whether a task is running in the window's folder at `root`.
    fn runs_in(&self, root: &Path) -> bool {
        self.running().is_some() && tasks::runs_in(&self.inner.folder.borrow(), root)
    }

    /// Ends the task running, if one is.
    fn stop(&self) {
        if let Some(running) = self.inner.running.borrow().as_ref() {
            running.stop();
        }
    }

    /// Runs `command` in `folder`, what it prints in place of what was
    /// there. A task still running here is stopped.
    fn run(&self, command: &str, folder: &Path) {
        let inner = &self.inner;
        if let Some(old) = inner.running.take() {
            old.stop();
        }
        if let Some(old) = inner.running.borrow().as_ref()
            && let Some(reader) = old.reader.take()
        {
            reader.abort();
        }
        let run = inner.run.get() + 1;
        inner.run.set(run);
        let buffer = inner.view.buffer();
        buffer.set_text("");
        inner.links.borrow_mut().clear();
        inner.scanned.set(0);
        inner.reader.replace(TerminalText::new());
        inner.joiner.replace(Joiner::default());
        inner.folder.replace(folder.to_path_buf());
        inner.state.set_text("running");
        let heading = format!("$ {command}\n");
        self.write_plain(&heading, Some("drift-task-heading"));
        inner.reader.borrow_mut().skip(&heading);

        let shell = std::env::var("SHELL")
            .ok()
            .filter(|shell| !shell.is_empty())
            .unwrap_or_else(|| "/bin/sh".to_owned());
        let arguments = tasks::shell_arguments(&shell, command);
        let launcher = gio::SubprocessLauncher::new(
            gio::SubprocessFlags::STDOUT_PIPE
                | gio::SubprocessFlags::STDERR_MERGE
                | gio::SubprocessFlags::STDIN_PIPE,
        );
        launcher.set_cwd(folder);
        for (name, value) in tasks::ENVIRONMENT {
            match value {
                Some(value) => launcher.setenv(name, value, true),
                None => launcher.unsetenv(name),
            }
        }
        // A group of its own, so that Stop reaches what it starts.
        launcher.set_child_setup(|| {
            let _ = setpgid(0, 0);
        });
        let argv: Vec<&OsStr> = arguments.iter().map(OsStr::new).collect();
        let process = match launcher.spawn(&argv) {
            Ok(process) => process,
            Err(error) => {
                self.write_plain(&format!("drift could not run this: {error}\n"), None);
                inner.state.set_text("");
                self.changed();
                return;
            }
        };
        let group = process
            .identifier()
            .and_then(|id| id.parse::<i32>().ok())
            .unwrap_or(0);
        let running = Rc::new(Running {
            command: command.to_owned(),
            process: process.clone(),
            group,
            stopped: Cell::new(false),
            reader: RefCell::default(),
            input: RefCell::new(process.stdin_pipe()),
            queue: RefCell::default(),
            writing: Cell::new(false),
            closing: Cell::new(false),
        });
        inner.running.replace(Some(Rc::clone(&running)));
        self.changed();

        // Read until the pipe closes, which is when the command and
        // everything it started have let go of it.
        let done = Rc::new(Cell::new(false));
        if let Some(output) = process.stdout_pipe() {
            let this = self.downgrade();
            let finished = Rc::clone(&done);
            let reader = glib::MainContext::default().spawn_local(async move {
                loop {
                    match output
                        .read_bytes_future(65536, glib::Priority::DEFAULT)
                        .await
                    {
                        Ok(bytes) if !bytes.is_empty() => match this() {
                            Some(panel) if panel.inner.run.get() == run => panel.take(&bytes),
                            _ => return,
                        },
                        _ => break,
                    }
                }
                finished.set(true);
            });
            running.reader.replace(Some(reader));
        } else {
            done.set(true);
        }
        // Then wait for the shell to end. Something it started that still
        // holds the pipe is waited for while its group is there; once
        // nobody is left who could write, what was read is all there is.
        let this = self.downgrade();
        glib::MainContext::default().spawn_local(async move {
            let _ = process.wait_future().await;
            loop {
                glib::timeout_future(SETTLE).await;
                if done.get() || !running.group_alive() {
                    break;
                }
            }
            if !done.get()
                && let Some(reader) = running.reader.take()
            {
                reader.abort();
            }
            let status = if process.has_exited() {
                process.exit_status()
            } else if process.has_signaled() {
                -process.term_sig()
            } else {
                -1
            };
            if let Some(panel) = this()
                && panel.inner.run.get() == run
            {
                panel.ended(running.stopped.get(), status);
            }
        });
    }

    /// Takes in a piece of what the task printed.
    fn take(&self, bytes: &[u8]) {
        let text = self.inner.joiner.borrow_mut().take(bytes);
        if text.is_empty() {
            return;
        }
        let shown = self.inner.reader.borrow_mut().take(&text);
        self.write(shown);
    }

    fn ended(&self, stopped: bool, status: i32) {
        let inner = &self.inner;
        let rest = inner.joiner.borrow_mut().finish();
        let mut shown = inner.reader.borrow_mut().take(&rest);
        let last = inner.reader.borrow_mut().finish();
        shown.text.push_str(&last.text);
        shown.runs.extend(last.runs);
        self.write(shown);
        // The last line, if it had no ending.
        let buffer = inner.view.buffer();
        if !buffer.end_iter().starts_line() {
            self.write_plain("\n", None);
        }
        self.scan_links(true);
        let ending = tasks::ending(stopped, status);
        self.write_plain(&format!("{ending}\n"), Some("drift-task-heading"));
        inner.running.replace(None);
        inner.state.set_text(ending.trim_matches(['[', ']']));
        self.changed();
    }

    /// Adds what the task printed to the end, in its styles, and keeps the
    /// end in sight if it was.
    fn write(&self, shown: tasks::Shown) {
        let inner = &self.inner;
        let buffer = inner.view.buffer();
        let at_end = self.at_end();
        let first_line = buffer.end_iter().line();
        let mut end = buffer.end_iter();
        buffer.insert(&mut end, &shown.text);
        for run in &shown.runs {
            let Ok(line) = i32::try_from(run.line) else {
                continue;
            };
            if line < first_line {
                continue;
            }
            let (Some(start), Some(stop)) = (
                iter_at(&buffer, line, run.start),
                iter_at(&buffer, line, run.end),
            ) else {
                continue;
            };
            let tag = self.tag(&run.style);
            buffer.apply_tag(&tag, &start, &stop);
        }
        self.scan_links(false);
        if at_end {
            self.scroll_to_end();
        }
    }

    /// Adds `text` to the end as drift's own, not the task's, in `class`'s
    /// tag if one is named.
    fn write_plain(&self, text: &str, class: Option<&str>) {
        let buffer = self.inner.view.buffer();
        let mut end = buffer.end_iter();
        match class {
            Some(class) => {
                let tag = buffer.tag_table().lookup(class).unwrap_or_else(|| {
                    let tag = gtk::TextTag::new(Some(class));
                    tag.set_weight(700);
                    tag.set_foreground_rgba(Some(&rgba(subtext(), 1.0)));
                    buffer.tag_table().add(&tag);
                    tag
                });
                buffer.insert_with_tags(&mut end, text, &[&tag]);
            }
            None => buffer.insert(&mut end, text),
        }
        self.scroll_to_end();
    }

    fn at_end(&self) -> bool {
        let adjustment = self.inner.scroller.vadjustment();
        adjustment.value() + adjustment.page_size() >= adjustment.upper() - 4.0
    }

    fn scroll_to_end(&self) {
        let view = self.inner.view.clone();
        glib::idle_add_local_once(move || {
            let buffer = view.buffer();
            let mark = buffer.create_mark(None, &buffer.end_iter(), false);
            view.scroll_mark_onscreen(&mark);
            buffer.delete_mark(&mark);
        });
    }

    /// The tag a style is drawn with, made the first time it is asked for.
    fn tag(&self, style: &Style) -> gtk::TextTag {
        let colors = crate::config::colors();
        let foreground = style.foreground.map(|color| color.rgb(&colors.palette));
        let background = style.background.map(|color| color.rgb(&colors.palette));
        let name = format!(
            "task {:?} {:?} {} {}",
            foreground.map(drift_shell::theme::Rgb::written),
            background.map(drift_shell::theme::Rgb::written),
            style.bold,
            style.underline
        );
        if let Some(tag) = self.inner.tags.borrow().get(&name) {
            return tag.clone();
        }
        let tag = gtk::TextTag::new(None);
        if let Some(color) = foreground {
            tag.set_foreground_rgba(Some(&rgba(color, 1.0)));
        }
        if let Some(color) = background {
            tag.set_background_rgba(Some(&rgba(color, 1.0)));
        }
        if style.bold {
            tag.set_weight(700);
        }
        if style.underline {
            tag.set_underline(gtk::pango::Underline::Single);
        }
        self.inner.view.buffer().tag_table().add(&tag);
        self.inner.tags.borrow_mut().insert(name, tag.clone());
        tag
    }

    /// Looks through the lines that are whole for places in files, and
    /// marks them as links; with `all`, the last line too.
    fn scan_links(&self, all: bool) {
        let inner = &self.inner;
        let buffer = inner.view.buffer();
        let last = buffer.end_iter().line();
        let upto = if all { last + 1 } else { last };
        let link_tag = buffer
            .tag_table()
            .lookup("drift-task-link")
            .unwrap_or_else(|| {
                let tag = gtk::TextTag::new(Some("drift-task-link"));
                tag.set_underline(gtk::pango::Underline::Single);
                buffer.tag_table().add(&tag);
                tag
            });
        for line in inner.scanned.get()..upto {
            let Some(start) = buffer.iter_at_line(line) else {
                continue;
            };
            let mut stop = start;
            if !stop.ends_line() {
                stop.forward_to_line_end();
            }
            let text = buffer.text(&start, &stop, false);
            let found = tasks::links(&text);
            for link in &found {
                if let (Some(from), Some(to)) = (
                    iter_at(&buffer, line, link.start),
                    iter_at(&buffer, line, link.end),
                ) {
                    buffer.apply_tag(&link_tag, &from, &to);
                }
            }
            if !found.is_empty() {
                inner.links.borrow_mut().insert(line, found);
            }
        }
        inner.scanned.set(upto.max(inner.scanned.get()));
    }

    /// The link at `x`, `y` in the view, if there is one.
    fn link_at(&self, x: f64, y: f64) -> Option<Link> {
        let view = &self.inner.view;
        let (bx, by) =
            view.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        let iter = view.iter_at_location(bx, by)?;
        let column = usize::try_from(iter.line_offset()).ok()?;
        self.inner
            .links
            .borrow()
            .get(&iter.line())?
            .iter()
            .find(|link| link.start <= column && column < link.end)
            .cloned()
    }

    /// A click on a link opens its place; the pointer is a hand over one.
    fn take_clicks(&self) {
        let click = gtk::GestureClick::new();
        let this = self.downgrade();
        click.connect_released(move |gesture, _, x, y| {
            let Some(panel) = this() else {
                return;
            };
            let Some(link) = panel.link_at(x, y) else {
                return;
            };
            // A drag that chose text is no click on a link.
            if panel.inner.view.buffer().has_selection() {
                return;
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
            let path = Path::new(&link.path);
            let path = if path.is_absolute() {
                path.to_path_buf()
            } else {
                panel.inner.folder.borrow().join(path)
            };
            if !path.is_file() {
                return;
            }
            if let Some(open) = panel.inner.open.borrow().as_ref() {
                open(&path, link.line, link.column);
            }
        });
        self.inner.view.add_controller(click);
        let motion = gtk::EventControllerMotion::new();
        let this = self.downgrade();
        motion.connect_motion(move |_, x, y| {
            if let Some(panel) = this() {
                let over = panel.link_at(x, y).is_some();
                panel
                    .inner
                    .view
                    .set_cursor_from_name(Some(if over { "pointer" } else { "text" }));
            }
        });
        self.inner.view.add_controller(motion);
    }

    /// The field under the output: Return sends its line to the task,
    /// Ctrl+C interrupts it, Ctrl+D ends its input (or, with something
    /// typed, sends that as it is).
    fn take_typing(&self) {
        let this = self.downgrade();
        self.inner.field.connect_activate(move |field| {
            let Some(panel) = this() else {
                return;
            };
            let line = format!("{}\n", field.text());
            field.set_text("");
            panel.send(&line);
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let this = self.downgrade();
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let Some(panel) = this() else {
                return glib::Propagation::Proceed;
            };
            let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK)
                && !modifiers.contains(gdk::ModifierType::SHIFT_MASK);
            if !control {
                return glib::Propagation::Proceed;
            }
            let Some(running) = panel.inner.running.borrow().clone() else {
                return glib::Propagation::Proceed;
            };
            match key {
                gdk::Key::c => {
                    // A selection in the field is copied as usual.
                    if panel.inner.field.selection_bounds().is_some() {
                        return glib::Propagation::Proceed;
                    }
                    running.signal(SIGINT);
                    glib::Propagation::Stop
                }
                gdk::Key::d => {
                    let typed = panel.inner.field.text().to_string();
                    if typed.is_empty() {
                        running.closing.set(true);
                        panel.flush(&running);
                    } else {
                        panel.inner.field.set_text("");
                        panel.send(&typed);
                    }
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        self.inner.field.add_controller(keys);
        // The window's keys come before the field's: while the field has
        // the keyboard, the commands on Ctrl+C and Ctrl+D (Copy, Split
        // Right) stand aside for the task.
        let focus = gtk::EventControllerFocus::new();
        let held: Rc<RefCell<Vec<gio::SimpleAction>>> = Rc::default();
        let hold = Rc::clone(&held);
        focus.connect_enter(move |controller| {
            let widget = controller.widget();
            let Some(window) = widget
                .and_then(|widget| widget.root())
                .and_downcast::<gtk::ApplicationWindow>()
            else {
                return;
            };
            let Some(app) = window.application() else {
                return;
            };
            let mut held = hold.borrow_mut();
            for accel in ["<Control>c", "<Control>d"] {
                for detailed in app.actions_for_accel(accel) {
                    let action = match detailed.split_once('.') {
                        Some(("win", name)) => window.lookup_action(name),
                        Some(("app", name)) => app.lookup_action(name),
                        _ => None,
                    };
                    if let Some(action) = action.and_downcast::<gio::SimpleAction>()
                        && action.is_enabled()
                    {
                        action.set_enabled(false);
                        held.push(action);
                    }
                }
            }
        });
        focus.connect_leave(move |_| {
            for action in held.borrow_mut().drain(..) {
                action.set_enabled(true);
            }
        });
        self.inner.field.add_controller(focus);
    }

    /// Sends `text` to the task, and shows it where the task's output is.
    fn send(&self, text: &str) {
        let Some(running) = self.inner.running.borrow().clone() else {
            return;
        };
        if running.closing.get() {
            return;
        }
        self.write_plain(text, Some("drift-task-typed"));
        self.inner.reader.borrow_mut().skip(text);
        running.queue.borrow_mut().push_back(text.to_owned());
        self.flush(&running);
    }

    /// Writes what is queued for the task's input in order, then closes
    /// the input if that was asked for. A command that is not reading
    /// keeps a write waiting, and nothing else with it.
    fn flush(&self, running: &Rc<Running>) {
        if running.writing.get() {
            return;
        }
        running.writing.set(true);
        let running = Rc::clone(running);
        glib::MainContext::default().spawn_local(async move {
            loop {
                let next = running.queue.borrow_mut().pop_front();
                let Some(input) = running.input.borrow().clone() else {
                    break;
                };
                match next {
                    Some(text) => {
                        if input
                            .write_all_future(text.into_bytes(), glib::Priority::DEFAULT)
                            .await
                            .is_err()
                        {
                            running.input.replace(None);
                            break;
                        }
                    }
                    None => {
                        if running.closing.get() {
                            let _ = input.close_future(glib::Priority::DEFAULT).await;
                            running.input.replace(None);
                        }
                        break;
                    }
                }
            }
            running.writing.set(false);
        });
    }
}

/// A window's task panel: several tasks at once, each run with its own
/// output and its own tab at the panel's head (the Mac gives each its own
/// tab among the documents), one shown at a time. Cheap to clone.
#[derive(Clone)]
pub(crate) struct TaskPanel {
    inner: Rc<PanelInner>,
}

struct PanelInner {
    widget: gtk::Box,
    /// The runs' tabs.
    tabs: gtk::Box,
    stack: gtk::Stack,
    stop: gtk::Button,
    /// Which runs there are, in order, and which is shown.
    order: RefCell<tasks::Runs>,
    runs: RefCell<Vec<Kept>>,
    open: Rc<RefCell<Option<Opener>>>,
    shown: RefCell<Option<Shower>>,
}

impl TaskPanel {
    /// An empty panel.
    pub(crate) fn new() -> Self {
        let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        let strip = gtk::ScrolledWindow::new();
        strip.set_policy(gtk::PolicyType::External, gtk::PolicyType::Never);
        strip.set_hexpand(true);
        strip.set_child(Some(&tabs));
        let stop = gtk::Button::from_icon_name("media-playback-stop-symbolic");
        stop.add_css_class("flat");
        stop.set_tooltip_text(Some("Stop Task"));
        stop.set_action_name(Some("win.task.stop"));
        let close = gtk::Button::from_icon_name("window-close-symbolic");
        close.add_css_class("flat");
        close.set_tooltip_text(Some("Put the Tasks Away"));
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        head.add_css_class("drift-task-head");
        head.append(&strip);
        head.append(&stop);
        head.append(&close);
        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("drift-task");
        widget.append(&head);
        widget.append(&stack);
        let panel = Self {
            inner: Rc::new(PanelInner {
                widget,
                tabs,
                stack,
                stop,
                order: RefCell::default(),
                runs: RefCell::default(),
                open: Rc::default(),
                shown: RefCell::default(),
            }),
        };
        let this = panel.downgrade();
        close.connect_clicked(move |_| {
            if let Some(panel) = this() {
                panel.put_away();
            }
        });
        panel
    }

    fn downgrade(&self) -> impl Fn() -> Option<Self> + Clone + 'static {
        let weak = Rc::downgrade(&self.inner);
        move || weak.upgrade().map(|inner| Self { inner })
    }

    /// What the window shows.
    pub(crate) fn widget(&self) -> &gtk::Box {
        &self.inner.widget
    }

    /// Has a link open its place through `open`, and the panel shown or put
    /// away through `shown`.
    pub(crate) fn connect(
        &self,
        open: impl Fn(&Path, u64, u64) + 'static,
        shown: impl Fn(bool) + 'static,
    ) {
        self.inner.open.replace(Some(Box::new(open)));
        self.inner.shown.replace(Some(Box::new(shown)));
    }

    fn show(&self, shows: bool) {
        if let Some(shown) = self.inner.shown.borrow().as_ref() {
            shown(shows);
        }
    }

    /// Every run, in order.
    fn runs(&self) -> Vec<TaskRun> {
        self.inner
            .runs
            .borrow()
            .iter()
            .map(|(_, run, _)| run.clone())
            .collect()
    }

    /// The run shown, if any.
    fn shown_run(&self) -> Option<TaskRun> {
        let label = self.inner.order.borrow().shown()?.to_owned();
        run_of(&self.inner.runs, &label)
    }

    /// The commands of the tasks running, the one shown first.
    fn running_commands(&self) -> Vec<String> {
        let shown = self.shown_run().and_then(|run| run.running());
        let mut commands: Vec<String> = shown.into_iter().collect();
        for run in self.runs() {
            if let Some(command) = run.running()
                && !commands.contains(&command)
            {
                commands.push(command);
            }
        }
        commands
    }

    /// The command of a task running, the one shown if it runs, if one is.
    pub(crate) fn running(&self) -> Option<String> {
        self.running_commands().into_iter().next()
    }

    /// Whether a task is running in the window's folder at `root`.
    pub(crate) fn runs_in(&self, root: &Path) -> bool {
        self.runs().iter().any(|run| run.runs_in(root))
    }

    /// Ends every task running.
    pub(crate) fn stop(&self) {
        for run in self.runs() {
            run.stop();
        }
    }

    /// Stop Task: ends the task shown, or if that one is not running, the
    /// one that is. False if none is.
    pub(crate) fn stop_one(&self) -> bool {
        let run = self
            .shown_run()
            .filter(|run| run.running().is_some())
            .or_else(|| self.runs().into_iter().find(|run| run.running().is_some()));
        match run {
            Some(run) => {
                run.stop();
                true
            }
            None => false,
        }
    }

    /// Puts the panel away, asking first if tasks are running there; they
    /// are stopped then, and their runs let go of.
    fn put_away(&self) {
        let running = self.running_commands();
        let this = self.clone();
        let away = move || {
            this.stop();
            let labels = this.inner.order.borrow().labels().to_vec();
            for label in labels {
                this.forget(&label);
            }
            this.show(false);
        };
        if running.is_empty() {
            away();
            return;
        }
        let (heading, body) = tasks::stop_all_question(&running);
        ask(&self.inner.widget, &heading, &body, away);
    }

    /// Runs `command` in `folder` as the run `label`, shown: in the run it
    /// has if it was run before (starting over, as on the Mac), else in a
    /// new one beside the others, which go on running.
    pub(crate) fn run(&self, label: &str, command: &str, folder: &Path) {
        let made = self.inner.order.borrow_mut().place(label);
        if made {
            let run = TaskRun::new(Rc::clone(&self.inner.open));
            let tab = self.tab(label, &run);
            self.inner.stack.add_named(&run.inner.page, Some(label));
            self.inner.tabs.append(&tab);
            let this = self.downgrade();
            run.inner.changed.replace(Some(Box::new(move || {
                if let Some(panel) = this() {
                    panel.draw_head();
                }
            })));
            self.inner
                .runs
                .borrow_mut()
                .push((label.to_owned(), run, tab));
        }
        self.show_run(label);
        self.show(true);
        if let Some(run) = self.shown_run() {
            run.run(command, folder);
        }
    }

    /// The tab of the run `label` at the panel's head: its label and how
    /// it stands, a click showing it, and its own X.
    fn tab(&self, label: &str, run: &TaskRun) -> gtk::Box {
        let name = gtk::Label::new(Some(label));
        name.add_css_class("drift-task-title");
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        name.set_max_width_chars(40);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        line.append(&name);
        line.append(&run.inner.state);
        let pick = gtk::Button::new();
        pick.set_child(Some(&line));
        pick.add_css_class("flat");
        let this = self.downgrade();
        let picked = label.to_owned();
        pick.connect_clicked(move |_| {
            if let Some(panel) = this() {
                panel.show_run(&picked);
            }
        });
        let close = gtk::Button::from_icon_name("window-close-symbolic");
        close.add_css_class("flat");
        close.add_css_class("circular");
        close.add_css_class("drift-task-close");
        close.set_tooltip_text(Some("Close Task"));
        let this = self.downgrade();
        let closing = label.to_owned();
        close.connect_clicked(move |_| {
            if let Some(panel) = this() {
                panel.close_run(&closing);
            }
        });
        let tab = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        tab.add_css_class("drift-task-tab");
        tab.append(&pick);
        tab.append(&close);
        tab
    }

    /// Shows the run `label`.
    fn show_run(&self, label: &str) {
        if self.inner.order.borrow_mut().show(label) {
            self.inner.stack.set_visible_child_name(label);
        }
        self.draw_head();
    }

    /// Closes the run `label`, asking first if its task is running; the
    /// panel goes with the last run.
    fn close_run(&self, label: &str) {
        let Some(run) = run_of(&self.inner.runs, label) else {
            return;
        };
        let running = run.running();
        let this = self.clone();
        let closing = label.to_owned();
        let close = move || {
            run.stop();
            this.forget(&closing);
            if this.inner.order.borrow().labels().is_empty() {
                this.show(false);
            }
        };
        match running {
            Some(command) => ask_to_stop(&self.inner.widget, &command, close),
            None => close(),
        }
    }

    /// Lets go of the run `label`: its page and its tab.
    fn forget(&self, label: &str) {
        let kept = {
            let mut runs = self.inner.runs.borrow_mut();
            let at = runs.iter().position(|(had, _, _)| had == label);
            at.map(|at| runs.remove(at))
        };
        let Some((_, run, tab)) = kept else { return };
        self.inner.stack.remove(&run.inner.page);
        self.inner.tabs.remove(&tab);
        self.inner.order.borrow_mut().close(label);
        let shown = self.inner.order.borrow().shown().map(str::to_owned);
        if let Some(shown) = shown {
            self.show_run(&shown);
        }
        self.draw_head();
    }

    /// The head as the runs stand: the shown run's tab picked out, Stop
    /// on while a task runs.
    fn draw_head(&self) {
        let shown = self.inner.order.borrow().shown().map(str::to_owned);
        for (label, _, tab) in self.inner.runs.borrow().iter() {
            if Some(label) == shown.as_ref() {
                tab.add_css_class("drift-task-tab-shown");
            } else {
                tab.remove_css_class("drift-task-tab-shown");
            }
        }
        self.inner
            .stop
            .set_sensitive(self.runs().iter().any(|run| run.running().is_some()));
    }
}

/// The run `label` among `runs`.
fn run_of(runs: &RefCell<Vec<Kept>>, label: &str) -> Option<TaskRun> {
    runs.borrow()
        .iter()
        .find(|(had, _, _)| had == label)
        .map(|(_, run, _)| run.clone())
}

/// Asks `heading` (saying `body`) with Stop and Cancel; `then` runs on
/// Stop.
fn ask(over: &impl IsA<gtk::Widget>, heading: &str, body: &str, then: impl Fn() + 'static) {
    let alert = adw::AlertDialog::new(Some(heading), Some(body));
    alert.add_response("cancel", "Cancel");
    alert.add_response("stop", "Stop");
    alert.set_response_appearance("stop", adw::ResponseAppearance::Destructive);
    alert.set_default_response(Some("cancel"));
    alert.set_close_response("cancel");
    alert.connect_response(None, move |_, response| {
        if response == "stop" {
            then();
        }
    });
    alert.present(Some(over));
}

/// The character at `column` of `line`, if the line is that long.
fn iter_at(buffer: &gtk::TextBuffer, line: i32, column: usize) -> Option<gtk::TextIter> {
    buffer.iter_at_line_offset(line, i32::try_from(column).ok()?)
}

fn subtext() -> drift_shell::theme::Rgb {
    let colors = crate::config::colors();
    colors.color(drift_shell::theme::Accent::Subtext.source())
}

fn rgba(color: drift_shell::theme::Rgb, alpha: f32) -> gdk::RGBA {
    let (red, green, blue) = color.fractions();
    gdk::RGBA::new(red, green, blue, alpha)
}

/// Asks whether the task running, `command`, is to be stopped; `then`
/// runs if it is.
pub(crate) fn ask_to_stop(over: &impl IsA<gtk::Widget>, command: &str, then: impl Fn() + 'static) {
    let (heading, body) = tasks::stop_question(command);
    ask(over, &heading, &body, then);
}

/// Run Task: a list of what the window's folders can run (every
/// folder's, each said by its name in a window of several, as the Mac's
/// list across folders), narrowed as you type; the one chosen runs in
/// the window's task panel, in its own folder. While a folder's files
/// are still being gathered its list is asked for again.
pub(crate) fn show_run_task(window: &Window) {
    let folders = window.finder_folders();
    if folders.is_empty() {
        window.say_briefly("Open a folder to run its tasks");
        return;
    }
    let engine = window.engine();
    let several = folders.len() > 1;
    let profile = move |workspace: u64| {
        tasks::tasks(
            &engine
                .run("workspace.profile", json!({ "workspace": workspace }))
                .unwrap_or_default(),
        )
    };
    // Each folder's tasks as last asked for, and whether more may come.
    let known: Rc<RefCell<Vec<Profiled>>> = Rc::new(RefCell::new(
        folders
            .iter()
            .map(|(workspace, _, _)| profile(*workspace))
            .collect(),
    ));
    if known
        .borrow()
        .iter()
        .all(|(tasks, indexing)| tasks.is_empty() && !indexing)
    {
        window.say_briefly("This folder has no tasks drift knows of");
        return;
    }
    let shown: Rc<RefCell<Vec<(Task, PathBuf, String)>>> = Rc::default();
    let chosen = Rc::clone(&shown);
    let this = window.clone();
    let source = Source {
        placeholder: "Run a task",
        search: Box::new(move |query| {
            let mut known = known.borrow_mut();
            for (at, (workspace, _, _)) in folders.iter().enumerate() {
                if known[at].1 {
                    known[at] = profile(*workspace);
                }
            }
            let every: Vec<(&Task, &PathBuf, String, String)> = folders
                .iter()
                .zip(known.iter())
                .flat_map(|((_, root, label), (tasks, _))| {
                    tasks.iter().map(move |task| {
                        let detail = if several {
                            task.detail_in(label)
                        } else {
                            task.detail()
                        };
                        // Its run's name: the folder said when there are
                        // several, or when it runs in one of the folder's.
                        let place = match (several, task.folder.is_empty()) {
                            (true, true) => Some(label.clone()),
                            (true, false) => Some(format!("{label}/{}", task.folder)),
                            (false, false) => Some(task.folder.clone()),
                            (false, true) => None,
                        };
                        let run = tasks::run_label(&task.command, place.as_deref());
                        (task, root, detail, run)
                    })
                })
                .collect();
            let mut ranked: Vec<(i64, usize, Item)> = every
                .iter()
                .enumerate()
                .filter_map(|(index, (task, _, detail, _))| {
                    let mut item = Item {
                        title: task.command.clone(),
                        detail: detail.clone(),
                        ..Item::default()
                    };
                    if query.is_empty() {
                        return Some((0, index, item));
                    }
                    let score = match (
                        fuzzy::matches(query, &item.title),
                        fuzzy::matches(query, &item.detail),
                    ) {
                        (Some(title), _) => {
                            item.title_marks = title.positions;
                            title.score
                        }
                        (None, Some(detail)) => {
                            item.detail_marks = detail.positions;
                            detail.score - 1
                        }
                        (None, None) => return None,
                    };
                    Some((score, index, item))
                })
                .collect();
            ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
            shown.replace(
                ranked
                    .iter()
                    .map(|(_, index, _)| {
                        let (task, root, _, run) = &every[*index];
                        ((*task).clone(), (*root).clone(), run.clone())
                    })
                    .collect(),
            );
            Found {
                items: ranked.into_iter().map(|(_, _, item)| item).collect(),
                pending: known.iter().any(|(_, indexing)| *indexing),
            }
        }),
        choose: Box::new(move |index| {
            let Some((task, root, label)) = chosen.borrow().get(index).cloned() else {
                return;
            };
            run_task(&this, &task, &root, &label);
        }),
    };
    picker::present(&window.window, source);
}

/// Runs `task` of the folder at `root` in `window`'s panel as the run
/// `label`: beside any other task running there, or, the same task again,
/// starting over, as on the Mac.
fn run_task(window: &Window, task: &Task, root: &Path, label: &str) {
    let folder = if task.folder.is_empty() {
        root.to_path_buf()
    } else {
        root.join(&task.folder)
    };
    window.task_panel().run(label, &task.command, &folder);
}

/// The panel's look.
pub(crate) fn style(rule: &str, subtext: &str) -> String {
    format!(
        "box.drift-task {{ border-top: 1px solid {rule}; }}
         box.drift-task-head {{ padding: 2px 6px 2px 12px; border-bottom: 1px solid {rule}; }}
         label.drift-task-title {{ font-family: monospace; font-size: 0.9em; font-weight: bold; }}
         label.drift-task-state {{ color: {subtext}; font-size: 0.85em; }}
         box.drift-task-tab {{ border-radius: 6px; }}
         box.drift-task-tab-shown {{ background-color: alpha({rule}, 0.6); }}
         button.drift-task-close {{ min-width: 20px; min-height: 20px; padding: 0; }}
         textview.drift-task-output, textview.drift-task-output text {{ background-color: transparent; }}
         entry.drift-task-field {{ margin: 4px 8px; font-family: monospace; font-size: 0.9em; }}"
    )
}
