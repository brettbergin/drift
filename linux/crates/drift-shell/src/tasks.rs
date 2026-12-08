//! Tasks: what a folder's projects can run, as the engine's
//! `workspace.profile` finds them, and what one prints, read as a
//! terminal would show it (the Mac's `ProjectProfile`, `TaskRun` and
//! `TerminalText`, Sources/DriftCore).
//!
//! Columns here count characters, as GTK's text buffers do, not UTF-16
//! units as the Mac's editor does.

use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

use crate::theme::Rgb;

/// Something a project can run, as a list offers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    /// The command line: what is shown, and what typing narrows by.
    pub command: String,
    /// What it is called: `test`, or a script's own name.
    pub name: String,
    /// The project's folder, from the workspace's root; empty for the root.
    pub folder: String,
}

impl Task {
    /// The task's name, and where it runs when that is not the root.
    #[must_use]
    pub fn detail(&self) -> String {
        if self.folder.is_empty() {
            self.name.clone()
        } else {
            format!("{} in {}", self.name, self.folder)
        }
    }

    /// The same in a window of several folders, where the task is of
    /// the folder the tree names `label`: `test in drift/web`, as the
    /// Mac's list across folders says it.
    #[must_use]
    pub fn detail_in(&self, label: &str) -> String {
        if self.folder.is_empty() {
            format!("{} in {label}", self.name)
        } else {
            format!("{} in {label}/{}", self.name, self.folder)
        }
    }
}

/// Whether a task running in `folder` is one of the window's folder at
/// `root`: so that taking that folder out of the window asks first.
#[must_use]
pub fn runs_in(folder: &Path, root: &Path) -> bool {
    folder.starts_with(root)
}

#[derive(Deserialize)]
struct ProfileTask {
    name: String,
    command: String,
}

#[derive(Deserialize)]
struct Project {
    #[serde(default)]
    path: String,
    #[serde(default)]
    tasks: Vec<ProfileTask>,
}

/// Every task of every project in `workspace.profile`'s answer, in the
/// projects' order, with the folder to run it in; and whether the
/// folder's files were still being gathered, so more may come shortly.
#[must_use]
pub fn tasks(profile: &Value) -> (Vec<Task>, bool) {
    let projects: Vec<Project> = profile
        .get("projects")
        .and_then(Value::as_array)
        .map(|projects| {
            projects
                .iter()
                .filter_map(|project| Project::deserialize(project).ok())
                .collect()
        })
        .unwrap_or_default();
    let tasks = projects
        .into_iter()
        .flat_map(|project| {
            let folder = project.path;
            project.tasks.into_iter().map(move |task| Task {
                command: task.command,
                name: task.name,
                folder: folder.clone(),
            })
        })
        .collect();
    let indexing = profile
        .get("indexing")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    (tasks, indexing)
}

/// The arguments a task's command is run with through `shell`: a login
/// shell, so that it finds what it would in the person's terminal, but
/// for `sh`, which has no such thing.
#[must_use]
pub fn shell_arguments(shell: &str, command: &str) -> Vec<String> {
    let mut arguments = vec![shell.to_owned()];
    if !shell.ends_with("/sh") {
        arguments.push("-l".to_owned());
    }
    arguments.push("-c".to_owned());
    arguments.push(command.to_owned());
    arguments
}

/// What a task's environment adds to the person's: there is no terminal,
/// but colors are shown, so tools that ask are told one that has them,
/// and those that would leave them out of a pipe are asked not to.
pub const ENVIRONMENT: &[(&str, Option<&str>)] = &[
    ("TERM", Some("xterm-256color")),
    ("NO_COLOR", None),
    ("CLICOLOR_FORCE", Some("1")),
    ("FORCE_COLOR", Some("1")),
];

/// The line put under what a task printed when it ends: whether it was
/// stopped, finished, or ended with a status. A status below 0 is the
/// signal that ended it.
#[must_use]
pub fn ending(stopped: bool, status: i32) -> String {
    let said = if stopped {
        "stopped".to_owned()
    } else if status == 0 {
        "finished".to_owned()
    } else {
        format!("exit {status}")
    };
    format!("[{said}]")
}

/// What is asked before a running task is stopped to run another, or
/// when its window closes: a heading and what it says.
#[must_use]
pub fn stop_question(command: &str) -> (String, String) {
    (
        "Stop the task?".to_owned(),
        format!("\u{201c}{command}\u{201d} is still running. It is stopped if you go on."),
    )
}

/// What is asked before several tasks still running are stopped, as when
/// the task panel is put away: `stop_question` for one.
#[must_use]
pub fn stop_all_question(commands: &[String]) -> (String, String) {
    if let [command] = commands {
        return stop_question(command);
    }
    (
        "Stop the tasks?".to_owned(),
        format!(
            "{} tasks are still running. They are stopped if you go on.",
            commands.len()
        ),
    )
}

/// What a task's run is called, which tells it from the window's other
/// runs: its command, and in a window of several folders the folder's
/// name as well (`make test - web`), as the Mac names a task's tab.
#[must_use]
pub fn run_label(command: &str, folder: Option<&str>) -> String {
    match folder {
        Some(folder) => format!("{command} - {folder}"),
        None => command.to_owned(),
    }
}

/// A window's task runs, each by its label, in the order they were first
/// run, and the one shown: several tasks run at once, each with its own
/// output, as each has its own tab on the Mac. A task run again starts
/// over in the run it has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Runs {
    labels: Vec<String>,
    shown: Option<usize>,
}

impl Runs {
    /// Every run's label, in order.
    #[must_use]
    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    /// The label of the run shown, if any.
    #[must_use]
    pub fn shown(&self) -> Option<&str> {
        self.shown
            .and_then(|at| self.labels.get(at))
            .map(String::as_str)
    }

    /// Where the task `label` runs now, shown: the run it has, or a new
    /// one at the end. Whether that run is new.
    pub fn place(&mut self, label: &str) -> bool {
        if let Some(at) = self.labels.iter().position(|had| had == label) {
            self.shown = Some(at);
            return false;
        }
        self.labels.push(label.to_owned());
        self.shown = Some(self.labels.len() - 1);
        true
    }

    /// Shows the run `label`. False if there is none.
    pub fn show(&mut self, label: &str) -> bool {
        match self.labels.iter().position(|had| had == label) {
            Some(at) => {
                self.shown = Some(at);
                true
            }
            None => false,
        }
    }

    /// Lets go of the run `label`. The one shown, if that was it, is the
    /// one after it, or else the one before.
    pub fn close(&mut self, label: &str) {
        let Some(at) = self.labels.iter().position(|had| had == label) else {
            return;
        };
        self.labels.remove(at);
        self.shown = match self.shown {
            _ if self.labels.is_empty() => None,
            Some(shown) if shown == at => Some(at.min(self.labels.len() - 1)),
            Some(shown) if shown > at => Some(shown - 1),
            other => other,
        };
    }
}

/// Puts the pieces a pipe delivers back together as text, without
/// breaking a character that arrived in two pieces.
#[derive(Debug, Default)]
pub struct Joiner {
    held: Vec<u8>,
}

impl Joiner {
    /// The text that `piece` completes, as far as it goes.
    pub fn take(&mut self, piece: &[u8]) -> String {
        self.held.extend_from_slice(piece);
        // A character is four bytes at most, so the last three are all
        // that can be the start of one that is not all here.
        for trailing in 0..=self.held.len().min(3) {
            let whole = self.held.len() - trailing;
            if let Ok(text) = std::str::from_utf8(&self.held[..whole]) {
                let text = text.to_owned();
                self.held.drain(..whole);
                return text;
            }
        }
        // Not text at all: said as best it can be, and not held on to.
        let text = String::from_utf8_lossy(&self.held).into_owned();
        self.held.clear();
        text
    }

    /// Whatever is left when there are no more pieces.
    pub fn finish(&mut self) -> String {
        let text = String::from_utf8_lossy(&self.held).into_owned();
        self.held.clear();
        text
    }
}

/// A color as a program asks for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    /// One of the 256: the sixteen of the theme, then a cube of colors,
    /// then grays.
    Palette(u8),
    /// One exactly, from true color.
    Rgb(Rgb),
}

impl Color {
    /// The color itself, the sixteen being `sixteen`, the theme's.
    #[must_use]
    pub fn rgb(self, sixteen: &[Rgb; 16]) -> Rgb {
        match self {
            Self::Rgb(color) => color,
            Self::Palette(index) if index < 16 => sixteen[usize::from(index)],
            Self::Palette(index) if index < 232 => {
                // Six levels each of red, green and blue.
                const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
                let cube = usize::from(index - 16);
                Rgb {
                    r: LEVELS[cube / 36],
                    g: LEVELS[cube / 6 % 6],
                    b: LEVELS[cube % 6],
                }
            }
            Self::Palette(index) => {
                let gray = 8 + 10 * (index - 232);
                Rgb {
                    r: gray,
                    g: gray,
                    b: gray,
                }
            }
        }
    }
}

/// How a stretch of text is drawn. `None` colors are the text's own and
/// no background.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    /// The text's color.
    pub foreground: Option<Color>,
    /// The color behind it.
    pub background: Option<Color>,
    /// Bold.
    pub bold: bool,
    /// Underlined.
    pub underline: bool,
}

impl Style {
    /// Whether nothing has been asked for.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}

/// A stretch of one line in a style that is not plain: from column
/// `start` up to `end`, in characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    /// The line, counted from the first text read.
    pub line: usize,
    /// Where it starts on the line.
    pub start: usize,
    /// Where it ends.
    pub end: usize,
    /// How it is drawn.
    pub style: Style,
}

/// What a terminal would show of what a program printed: the text, and
/// the stretches of it in a color, bold, or underlined.
///
/// A program colors what it prints with SGR escapes ("ESC [ 31 m"): the
/// sixteen colors, the 256, true color, bold and underline, each until
/// it is turned off or everything is reset. Those are read into runs;
/// everything else a terminal would act on and not show (cursor moves, a
/// window title) is left out. A line ending is one line feed, and a line
/// drawn over itself is a line for each time it was drawn.
///
/// What a program prints comes in pieces, and a piece may end in the
/// middle of an escape or between a carriage return and its line feed:
/// such an end is held until the next piece. A style goes on from one
/// piece to the next.
#[derive(Debug, Default)]
pub struct TerminalText {
    style: Style,
    line: usize,
    column: usize,
    held: Vec<char>,
}

/// What one piece came to: the text to show, and its runs.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// The text.
    pub text: String,
    /// The stretches of it not plain.
    pub runs: Vec<Run>,
}

impl TerminalText {
    /// A reader at the start of the text.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The line the next text goes on.
    #[must_use]
    pub fn line(&self) -> usize {
        self.line
    }

    /// The text to show of `piece`, and the runs of it that are not plain.
    pub fn take(&mut self, piece: &str) -> Shown {
        let mut scalars = std::mem::take(&mut self.held);
        scalars.extend(piece.chars());
        let mut out = String::new();
        let mut runs = Vec::new();
        // Where on this line the stretch in the current style began.
        let mut stretch = self.column;
        let mut index = 0;
        while index < scalars.len() {
            match scalars[index] {
                '\u{1b}' => {
                    let Some(&kind) = scalars.get(index + 1) else {
                        self.held = scalars[index..].to_vec();
                        break;
                    };
                    if kind == '[' {
                        // A control sequence: parameters, then one letter.
                        let Some(last) = scalars[index + 2..]
                            .iter()
                            .position(|c| ('\u{40}'..='\u{7e}').contains(c))
                            .map(|at| at + index + 2)
                        else {
                            self.held = scalars[index..].to_vec();
                            break;
                        };
                        if scalars[last] == 'm' {
                            self.end_stretch(&mut runs, &mut stretch);
                            let parameters: String = scalars[index + 2..last].iter().collect();
                            self.select(&parameters);
                        }
                        index = last + 1;
                    } else if kind == ']' {
                        // An operating system command: to a bell, or to
                        // escape and backslash.
                        let mut end = None;
                        let mut at = index + 2;
                        let mut cut = false;
                        while at < scalars.len() {
                            if scalars[at] == '\u{7}' {
                                end = Some(at + 1);
                                break;
                            }
                            if scalars[at] == '\u{1b}' {
                                if at + 1 < scalars.len() {
                                    end = Some(at + 2);
                                } else {
                                    cut = true;
                                }
                                break;
                            }
                            at += 1;
                        }
                        match end {
                            Some(end) if !cut => index = end,
                            _ => {
                                self.held = scalars[index..].to_vec();
                                break;
                            }
                        }
                    } else {
                        // Any other escape is two characters, both gone.
                        index += 2;
                    }
                }
                '\r' => {
                    // With a line feed, a line ending; alone, the line is
                    // about to be drawn again. Which, the next piece may say.
                    let Some(&next) = scalars.get(index + 1) else {
                        self.held = vec!['\r'];
                        break;
                    };
                    self.new_line(&mut out, &mut runs, &mut stretch);
                    index += if next == '\n' { 2 } else { 1 };
                }
                '\n' => {
                    self.new_line(&mut out, &mut runs, &mut stretch);
                    index += 1;
                }
                other => {
                    out.push(other);
                    self.column += 1;
                    index += 1;
                }
            }
        }
        self.end_stretch(&mut runs, &mut stretch);
        Shown { text: out, runs }
    }

    /// What is left when there are no more pieces: a carriage return is a
    /// line ending, and an escape cut off is nothing.
    pub fn finish(&mut self) -> Shown {
        let ending = self.held == ['\r'];
        self.held.clear();
        if ending {
            self.take("\n")
        } else {
            Shown::default()
        }
    }

    /// Counts `text`, put in after what has been read so far by someone
    /// else (a heading, what was typed), so that the runs after it are on
    /// the lines and columns they are.
    pub fn skip(&mut self, text: &str) {
        for character in text.chars() {
            if character == '\n' {
                self.line += 1;
                self.column = 0;
            } else {
                self.column += 1;
            }
        }
    }

    fn end_stretch(&self, runs: &mut Vec<Run>, stretch: &mut usize) {
        if !self.style.is_plain() && self.column > *stretch {
            runs.push(Run {
                line: self.line,
                start: *stretch,
                end: self.column,
                style: self.style,
            });
        }
        *stretch = self.column;
    }

    fn new_line(&mut self, out: &mut String, runs: &mut Vec<Run>, stretch: &mut usize) {
        self.end_stretch(runs, stretch);
        out.push('\n');
        self.line += 1;
        self.column = 0;
        *stretch = 0;
    }

    /// Applies the parameters of an SGR escape: what is between "ESC ["
    /// and "m".
    fn select(&mut self, parameters: &str) {
        let parts: Vec<&str> = if parameters.is_empty() {
            vec!["0"]
        } else {
            parameters.split(';').collect()
        };
        let mut index = 0;
        while index < parts.len() {
            let part = parts[index];
            index += 1;
            if part.contains(':') {
                // The colon form keeps a code's own parameters together:
                // 38:2::r:g:b, 38:5:n, 4:3.
                let values: Vec<Option<i64>> = part.split(':').map(|v| v.parse().ok()).collect();
                let Some(Some(code)) = values.first().copied() else {
                    continue;
                };
                if code == 38 || code == 48 {
                    let color = color(&values[1..]);
                    if code == 38 {
                        self.style.foreground = color;
                    } else {
                        self.style.background = color;
                    }
                } else if code == 4 {
                    self.style.underline = values.get(1).copied().flatten().unwrap_or(1) != 0;
                } else {
                    self.apply(code);
                }
                continue;
            }
            let code: i64 = part.parse().unwrap_or(0);
            if code != 38 && code != 48 {
                self.apply(code);
                continue;
            }
            // 38;5;n and 38;2;r;g;b take the parameters after them.
            let mode: Option<i64> = parts.get(index).and_then(|p| p.parse().ok());
            let count = match mode {
                Some(5) => 2,
                Some(2) => 4,
                _ => 1,
            };
            let end = (index + count).min(parts.len());
            let values: Vec<Option<i64>> = parts[index.min(parts.len())..end]
                .iter()
                .map(|v| v.parse().ok())
                .collect();
            index += count;
            let color = color(&values);
            if code == 38 {
                self.style.foreground = color;
            } else {
                self.style.background = color;
            }
        }
    }

    /// Applies one SGR code that stands alone.
    fn apply(&mut self, code: i64) {
        let style = &mut self.style;
        match code {
            0 => *style = Style::default(),
            1 => style.bold = true,
            22 => style.bold = false,
            4 | 21 => style.underline = true,
            24 => style.underline = false,
            30..=37 => style.foreground = Some(Color::Palette((code - 30) as u8)),
            39 => style.foreground = None,
            40..=47 => style.background = Some(Color::Palette((code - 40) as u8)),
            49 => style.background = None,
            90..=97 => style.foreground = Some(Color::Palette((code - 90 + 8) as u8)),
            100..=107 => style.background = Some(Color::Palette((code - 100 + 8) as u8)),
            _ => {}
        }
    }
}

/// A color from what follows 38 or 48: 5 and an index, or 2 and red,
/// green and blue (with, in the colon form, perhaps a color space before
/// them). `None` if it is neither.
fn color(values: &[Option<i64>]) -> Option<Color> {
    let mode = values.first().copied().flatten()?;
    let channel = |value: Option<i64>| value.unwrap_or(0).clamp(0, 255) as u8;
    if mode == 5 && values.len() >= 2 {
        return Some(Color::Palette(values[1]?.clamp(0, 255) as u8));
    }
    if mode == 2 && values.len() >= 4 {
        let rgb = &values[values.len() - 3..];
        return Some(Color::Rgb(Rgb {
            r: channel(rgb[0]),
            g: channel(rgb[1]),
            b: channel(rgb[2]),
        }));
    }
    None
}

/// A place in a file a task's output names: `src/main.rs:12:5`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// Where on the line it is, in characters, from its start up to its
    /// end.
    pub start: usize,
    /// Where it ends.
    pub end: usize,
    /// The file, as written: from the task's folder unless it starts at
    /// the root.
    pub path: String,
    /// The line, from 0.
    pub line: u64,
    /// The column, from 0; 0 when none is written.
    pub column: u64,
}

/// The places in files that `line` names as `path:line` or
/// `path:line:column` (what compilers, linters and test runners print).
/// A path has a `.` or a `/` in it, so that a time (`12:30`) is no link.
#[must_use]
pub fn links(line: &str) -> Vec<Link> {
    let characters: Vec<char> = line.chars().collect();
    let is_path = |c: char| c.is_alphanumeric() || "._-/+@~".contains(c);
    let number_at = |at: usize| -> Option<(u64, usize)> {
        let digits = characters[at..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        if digits == 0 {
            return None;
        }
        let text: String = characters[at..at + digits].iter().collect();
        Some((text.parse().ok()?, at + digits))
    };
    let mut found = Vec::new();
    let mut index = 0;
    while index < characters.len() {
        // A path starts after something that is not one, nor the colon
        // of a scheme (`http://`).
        if !is_path(characters[index])
            || (index > 0 && (is_path(characters[index - 1]) || characters[index - 1] == ':'))
        {
            index += 1;
            continue;
        }
        let start = index;
        let mut end = index;
        while end < characters.len() && is_path(characters[end]) {
            end += 1;
        }
        let path: String = characters[start..end].iter().collect();
        // A path ends at the colon before the line; a sentence's full
        // stop is not part of it.
        let looks_like_path = (path.contains('.') || path.contains('/'))
            && path.chars().any(char::is_alphabetic)
            && !path.ends_with('.')
            && !path.contains("://");
        if looks_like_path
            && characters.get(end) == Some(&':')
            && let Some((line_number, after)) = number_at(end + 1)
            && line_number > 0
        {
            let (column, after) = match characters.get(after) {
                Some(':') => match number_at(after + 1) {
                    Some((column, past)) if column > 0 => (column - 1, past),
                    _ => (0, after),
                },
                _ => (0, after),
            };
            found.push(Link {
                start,
                end: after,
                path,
                line: line_number - 1,
                column,
            });
            index = after;
            continue;
        }
        index = end.max(index + 1);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_project_s_tasks_in_order_with_their_folder() {
        let profile = json!({
            "projects": [
                {"path": "", "kind": "make", "tasks": [{"name": "build", "command": "make build"}]},
                {"path": "web", "kind": "node", "tasks": [{"name": "test", "command": "npm run test"}]}
            ],
            "languages": [],
            "indexing": true
        });
        let (tasks, indexing) = tasks(&profile);
        assert!(indexing);
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].command, "make build");
        assert_eq!(tasks[0].detail(), "build");
        assert_eq!(tasks[1].folder, "web");
        assert_eq!(tasks[1].detail(), "test in web");
        assert_eq!(super::tasks(&json!({})), (Vec::new(), false));
    }

    #[test]
    fn in_a_window_of_several_folders_a_task_says_which_it_is_of() {
        let root = Task {
            command: "make".to_owned(),
            name: "build".to_owned(),
            folder: String::new(),
        };
        assert_eq!(root.detail_in("drift"), "build in drift");
        let inner = Task {
            folder: "web".to_owned(),
            ..root
        };
        assert_eq!(inner.detail_in("drift"), "build in drift/web");
    }

    #[test]
    fn a_task_runs_in_a_folder_only_at_or_under_its_root() {
        let root = Path::new("/work/drift");
        assert!(runs_in(Path::new("/work/drift"), root));
        assert!(runs_in(Path::new("/work/drift/web"), root));
        assert!(!runs_in(Path::new("/work/drift-fix"), root));
        assert!(!runs_in(Path::new("/work"), root));
    }

    #[test]
    fn a_task_runs_through_a_login_shell_but_sh() {
        assert_eq!(
            shell_arguments("/bin/bash", "make"),
            ["/bin/bash", "-l", "-c", "make"]
        );
        assert_eq!(
            shell_arguments("/bin/sh", "make"),
            ["/bin/sh", "-c", "make"]
        );
    }

    #[test]
    fn how_a_task_ended_is_said() {
        assert_eq!(ending(false, 0), "[finished]");
        assert_eq!(ending(false, 2), "[exit 2]");
        assert_eq!(ending(true, -15), "[stopped]");
        assert!(stop_question("make").1.contains("make"));
    }

    #[test]
    fn a_character_split_between_pieces_is_put_back_together() {
        let mut joiner = Joiner::default();
        let bytes = "é😀".as_bytes();
        assert_eq!(joiner.take(&bytes[..1]), "");
        assert_eq!(joiner.take(&bytes[1..4]), "é");
        assert_eq!(joiner.take(&bytes[4..]), "😀");
        assert_eq!(
            joiner.take(&[0xff, 0xfe, 0xfd, 0xfc]),
            "\u{fffd}\u{fffd}\u{fffd}\u{fffd}"
        );
        assert_eq!(joiner.take(&[0xc3]), "");
        assert_eq!(joiner.finish(), "\u{fffd}");
    }

    #[test]
    fn colors_are_runs_and_escapes_are_left_out() {
        let mut reader = TerminalText::new();
        let shown = reader.take("a\u{1b}[31mred\u{1b}[0m b\u{1b}[2K\u{1b}]0;title\u{7}c\n");
        assert_eq!(shown.text, "ared bc\n");
        assert_eq!(
            shown.runs,
            vec![Run {
                line: 0,
                start: 1,
                end: 4,
                style: Style {
                    foreground: Some(Color::Palette(1)),
                    ..Style::default()
                }
            }]
        );
    }

    #[test]
    fn a_style_and_an_escape_go_on_across_pieces() {
        let mut reader = TerminalText::new();
        let first = reader.take("x\u{1b}[1;9");
        assert_eq!(first.text, "x");
        let second = reader.take("4mé\r");
        assert_eq!(second.text, "é");
        assert_eq!(
            second.runs[0].style,
            Style {
                foreground: Some(Color::Palette(12)),
                bold: true,
                ..Style::default()
            }
        );
        assert_eq!((second.runs[0].start, second.runs[0].end), (1, 2));
        // The carriage return is held: with a line feed it is one ending.
        let third = reader.take("\nz");
        assert_eq!(third.text, "\nz");
        assert_eq!(third.runs[0].line, 1);
        assert_eq!(reader.take("\rw").text, "\nw");
        assert_eq!(reader.line(), 2);
    }

    #[test]
    fn the_256_and_true_color() {
        let mut reader = TerminalText::new();
        let shown = reader.take("\u{1b}[38;5;196;48;2;1;2;3mx\u{1b}[38:2::9:8:7;4:0my");
        let first = shown.runs[0].style;
        assert_eq!(first.foreground, Some(Color::Palette(196)));
        assert_eq!(first.background, Some(Color::Rgb(Rgb { r: 1, g: 2, b: 3 })));
        assert_eq!(
            shown.runs[1].style.foreground,
            Some(Color::Rgb(Rgb { r: 9, g: 8, b: 7 }))
        );
        let sixteen = [Rgb { r: 0, g: 0, b: 0 }; 16];
        assert_eq!(
            Color::Palette(196).rgb(&sixteen),
            Rgb { r: 255, g: 0, b: 0 }
        );
        assert_eq!(Color::Palette(232).rgb(&sixteen), Rgb { r: 8, g: 8, b: 8 });
    }

    #[test]
    fn skipped_text_moves_the_runs_after_it() {
        let mut reader = TerminalText::new();
        reader.skip("$ make\n");
        let shown = reader.take("ab\u{1b}[4mc");
        assert_eq!(shown.runs[0].line, 1);
        assert_eq!((shown.runs[0].start, shown.runs[0].end), (2, 3));
        assert!(shown.runs[0].style.underline);
        let mut reader = TerminalText::new();
        reader.take("a\r");
        assert_eq!(reader.finish().text, "\n");
    }

    #[test]
    fn places_in_files_are_links() {
        let found = links("error: src/main.rs:12:5: expected `;`");
        assert_eq!(
            found,
            vec![Link {
                start: 7,
                end: 23,
                path: "src/main.rs".to_owned(),
                line: 11,
                column: 4
            }]
        );
        let found = links("  --> /tmp/a.py:3 and lib/b.go:7:");
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].path, "/tmp/a.py");
        assert_eq!((found[0].line, found[0].column), (2, 0));
        assert_eq!(found[1].path, "lib/b.go");
        assert_eq!(found[1].end, 32);
        assert!(links("at 12:30 it ran; see http://x.org:80/").is_empty());
        assert!(links("Makefile:0: nothing").is_empty());
    }

    #[test]
    fn runs_are_kept_by_label() {
        let mut runs = Runs::default();
        assert_eq!(runs.shown(), None);
        assert!(runs.place("make"));
        assert!(runs.place("make test"));
        assert_eq!(runs.shown(), Some("make test"));
        // Run again: the run it has, shown.
        assert!(!runs.place("make"));
        assert_eq!(runs.shown(), Some("make"));
        assert_eq!(runs.labels(), ["make", "make test"]);
        assert!(runs.show("make test"));
        assert!(!runs.show("gone"));
    }

    #[test]
    fn closing_shows_a_neighbor() {
        let mut runs = Runs::default();
        for label in ["a", "b", "c"] {
            runs.place(label);
        }
        runs.show("b");
        runs.close("b");
        assert_eq!(runs.shown(), Some("c"));
        runs.close("c");
        assert_eq!(runs.shown(), Some("a"));
        runs.place("d");
        runs.show("d");
        runs.close("a");
        assert_eq!(runs.shown(), Some("d"));
        runs.close("d");
        assert_eq!(runs.shown(), None);
        assert!(runs.labels().is_empty());
    }

    #[test]
    fn a_run_is_named_for_its_folder_among_several() {
        assert_eq!(run_label("make", None), "make");
        assert_eq!(run_label("make", Some("web")), "make - web");
    }

    #[test]
    fn stopping_several_is_asked_once() {
        assert_eq!(
            stop_all_question(&["make".to_owned()]),
            stop_question("make")
        );
        let (heading, body) = stop_all_question(&["a".to_owned(), "b".to_owned()]);
        assert_eq!(heading, "Stop the tasks?");
        assert_eq!(
            body,
            "2 tasks are still running. They are stopped if you go on."
        );
    }
}
