//! Show Function History: the function the caret is in, a version at a
//! time, in a window beside this one, with a slider across its top, the
//! oldest version at its left and the newest at its right. Under the
//! slider are the version's commit, who made it and when, and what it
//! did; the lines it wrote are marked, and each version is colored as the
//! editor colors the language of the file it was in then. Left and Right
//! move a version, Space shows the version's commit, and Return goes to
//! the function. The engine reads the versions from git,
//! following the function through its file's new names and through a move
//! from another file (`git.history`); the model is
//! `drift_shell::history`.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib};
use serde_json::{Value, json};

use crate::window::Window;
use drift_shell::history::{self, FunctionHistory, Spot, Symbol, Version};
use drift_shell::theme::Accent;

/// Asks git for the history of the function the caret is in, as the text
/// is in the window, saved or not, and shows it.
pub fn show(window: &Window) {
    let Some(editor) = window.editor() else {
        return;
    };
    let doc = editor.doc();
    let Some(path) = window
        .documents()
        .into_iter()
        .find(|(each, _)| *each == doc)
        .and_then(|(_, path)| path)
    else {
        window.say("There is no file here to show a function's history in");
        return;
    };
    let Some((workspace, root)) = window.workspace() else {
        window.say("A function's history is git's: open a folder git knows");
        return;
    };
    let Ok(file) = path
        .strip_prefix(&root)
        .map(|file| file.to_string_lossy().into_owned())
    else {
        window.say("The file in front is outside the window's folder");
        return;
    };
    let outline: Vec<Symbol> = editor
        .command("syntax.outline", json!({}))
        .ok()
        .and_then(|answer| answer.get("symbols").cloned())
        .and_then(|symbols| serde_json::from_value(symbols).ok())
        .unwrap_or_default();
    let (line, column) = editor.caret();
    let at = Spot {
        line,
        column: u64::from(column),
    };
    let Some(symbol) = history::function_around(at, &outline).cloned() else {
        window.say("The caret is in no function to show the history of");
        return;
    };
    let (start, end) = history::lines_of(&symbol);
    window.say(&format!("Reading the history of {}", symbol.name));
    let this = window.clone();
    crate::git::ask(
        &window.engine(),
        "git.history",
        json!({
            "workspace": workspace, "path": file, "start": start, "end": end,
            "doc": doc, "name": symbol.name,
        }),
        move |answer| {
            let versions: Option<Vec<Version>> = answer
                .ok()
                .and_then(|result| result.get("versions").cloned())
                .and_then(|versions| serde_json::from_value(versions).ok());
            let Some(versions) = versions else {
                this.say("The function's history could not be read from git");
                return;
            };
            let history = FunctionHistory::new(&symbol.name, versions);
            let count = history.versions().len();
            this.say(&if count == 1 {
                format!("{} has one version", history.name)
            } else {
                format!("{} has {count} versions", history.name)
            });
            present(&this, history, path, symbol.start);
        },
    );
}

struct Shown {
    history: RefCell<FunctionHistory>,
    scale: gtk::Scale,
    count: gtk::Label,
    title: gtk::Label,
    detail: gtk::Label,
    text: gtk::Label,
    /// Each version's colors, oldest first: for each line, the stretches
    /// that are not plain, by characters, with their role.
    colors: Vec<Vec<Vec<Stretch>>>,
}

/// A stretch of a line, from character to character, and its role.
pub(crate) type Stretch = (usize, usize, &'static str);

/// Past this much text a version is not colored: not worth the wait.
const MOST_COLORED: usize = 400_000;

/// Colors each version as the language of the file it was in then: the
/// text is put in a document of no file, as a file of that name would be,
/// and read back once parsed.
fn colors(window: &Window, history: &FunctionHistory) -> Vec<Vec<Vec<Stretch>>> {
    history
        .versions()
        .iter()
        .map(|version| {
            let text: Vec<&str> = version
                .lines
                .iter()
                .map(|line| line.text.as_str())
                .collect();
            let text = text.join("\n");
            if text.is_empty() || text.len() > MOST_COLORED {
                return Vec::new();
            }
            colored(&window.engine(), &text, &version.path).unwrap_or_default()
        })
        .collect()
}

/// What each stretch of `text` is in the language a file called `like`
/// would be in, a list for each of its lines: the text is put in a
/// document of no file and read back once parsed (the Mac's
/// `syntaxRoles(of:like:)`). Also how the git views color a diff.
pub(crate) fn colored(
    engine: &crate::engine::Shared,
    text: &str,
    like: &str,
) -> Option<Vec<Vec<Stretch>>> {
    let made = engine
        .run("doc.new", json!({ "text": text, "like": like }))
        .ok()?;
    let doc = made.get("id").and_then(Value::as_u64)?;
    let view = made.get("view").and_then(Value::as_u64)?;
    let colored = (|| {
        engine.run("syntax.wait", json!({ "doc": doc })).ok()?;
        let lines = text.split('\n').count();
        let mut colored = vec![Vec::new(); lines];
        let kernel = engine.borrow();
        let viewport = kernel.viewport(view, 0, u32::try_from(lines).unwrap_or(u32::MAX))?;
        for line in &viewport.lines {
            let Some(row) = usize::try_from(line.number).ok().filter(|row| *row < lines) else {
                continue;
            };
            let text = viewport.text(line);
            // UTF-16 columns to characters.
            let at = |units: u32| {
                let mut seen = 0u32;
                text.chars()
                    .take_while(|c| {
                        seen += c.len_utf16() as u32;
                        seen <= units
                    })
                    .count()
            };
            for style in viewport.styles(line) {
                let role = engine.role(style.role);
                if role != "plain" && style.end > style.start {
                    colored[row].push((at(style.start), at(style.end), role));
                }
            }
        }
        Some(colored)
    })();
    let _ = engine.run("doc.close", json!({ "doc": doc }));
    colored
}

/// `text` in Pango markup, each stretch in its role's color, slanted where
/// the look slants the role.
fn markup_of(text: &str, stretches: &[Stretch]) -> String {
    let theme = crate::config::colors();
    let chars: Vec<char> = text.chars().collect();
    let mut markup = String::new();
    let mut at = 0;
    let piece = |from: usize, to: usize| -> String {
        let piece: String = chars[from.min(chars.len())..to.min(chars.len())]
            .iter()
            .collect();
        glib::markup_escape_text(&piece).to_string()
    };
    for &(start, end, role) in stretches {
        if start < at || start >= chars.len() {
            continue;
        }
        markup.push_str(&piece(at, start));
        let color = super::hex(theme.role_color(role));
        let style = if theme.role_is_italic(role) {
            " style=\"italic\""
        } else {
            ""
        };
        markup.push_str(&format!(
            "<span foreground=\"{color}\"{style}>{}</span>",
            piece(start, end)
        ));
        at = end.min(chars.len());
    }
    markup.push_str(&piece(at, chars.len()));
    markup
}

impl Shown {
    /// Shows the version the slider is on.
    fn show(&self) {
        let history = self.history.borrow();
        self.count.set_text(&history.count());
        self.title.set_text(&history.title(super::day));
        self.detail.set_text(&history.detail());
        let Some(version) = history.shown() else {
            self.text.set_text("");
            return;
        };
        let theme = crate::config::colors();
        let came = super::hex(theme.palette[2].mixed(theme.background, 0.75));
        let mark = super::hex(theme.palette[2]);
        let dim = super::hex(theme.color(Accent::Subtext.source()));
        let colored = self.colors.get(history.position());
        let mut markup = String::new();
        for (index, line) in version.lines.iter().enumerate() {
            let number = version.line + index as u64 + 1;
            let stretches = colored
                .and_then(|lines| lines.get(index))
                .map_or(&[][..], Vec::as_slice);
            let text = markup_of(&line.text, stretches);
            if line.came {
                markup.push_str(&format!(
                    "<span foreground=\"{dim}\">{number:>5} </span><span foreground=\"{mark}\">+</span> <span background=\"{came}\">{text}</span>\n"
                ));
            } else {
                markup.push_str(&format!(
                    "<span foreground=\"{dim}\">{number:>5}   </span>{text}\n"
                ));
            }
        }
        self.text.set_markup(markup.trim_end());
    }
}

fn present(window: &Window, history: FunctionHistory, path: PathBuf, at: Spot) {
    let colors = colors(window, &history);
    let versions = history.versions().len();
    let name = history.name.clone();
    let adjustment = gtk::Adjustment::new(
        history.position() as f64,
        0.0,
        versions.saturating_sub(1).max(1) as f64,
        1.0,
        1.0,
        0.0,
    );
    let scale = gtk::Scale::new(gtk::Orientation::Horizontal, Some(&adjustment));
    scale.set_digits(0);
    scale.set_draw_value(false);
    scale.set_hexpand(true);
    scale.set_sensitive(versions > 1);
    for index in 0..versions {
        scale.add_mark(index as f64, gtk::PositionType::Bottom, None);
    }
    let oldest = gtk::Label::new(Some("oldest"));
    oldest.add_css_class("dim-label");
    oldest.add_css_class("caption");
    let newest = gtk::Label::new(Some("newest"));
    newest.add_css_class("dim-label");
    newest.add_css_class("caption");
    let count = gtk::Label::new(None);
    count.add_css_class("caption");
    count.set_width_chars(9);
    let slider = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    slider.set_margin_start(14);
    slider.set_margin_end(14);
    slider.set_margin_top(10);
    slider.append(&oldest);
    slider.append(&scale);
    slider.append(&newest);
    slider.append(&count);
    let title = gtk::Label::new(None);
    title.set_xalign(0.0);
    title.add_css_class("heading");
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let detail = gtk::Label::new(None);
    detail.set_xalign(0.0);
    detail.add_css_class("dim-label");
    detail.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    let about = gtk::Box::new(gtk::Orientation::Vertical, 2);
    about.set_margin_start(14);
    about.set_margin_end(14);
    about.set_margin_bottom(8);
    about.append(&title);
    about.append(&detail);
    let text = gtk::Label::new(None);
    text.set_xalign(0.0);
    text.set_yalign(0.0);
    text.set_selectable(true);
    text.add_css_class("drift-history-text");
    text.set_margin_start(8);
    text.set_margin_top(8);
    text.set_margin_bottom(8);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_child(Some(&text));
    scroller.set_vexpand(true);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 4);
    column.append(&slider);
    column.append(&about);
    column.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    column.append(&scroller);
    let go = gtk::Button::with_label("Go to Function");
    go.set_tooltip_text(Some("Return"));
    let header = adw::HeaderBar::new();
    header.pack_end(&go);
    let body = adw::ToolbarView::new();
    body.add_top_bar(&header);
    body.set_content(Some(&column));
    let shown_window = adw::Window::new();
    shown_window.set_title(Some(&format!("History: {name}")));
    shown_window.set_transient_for(Some(&window.window));
    shown_window.set_default_size(780, 540);
    shown_window.set_content(Some(&body));
    shown_window.add_css_class("drift-window");

    let shown = Rc::new(Shown {
        history: RefCell::new(history),
        scale: scale.clone(),
        count,
        title,
        detail,
        text,
        colors,
    });
    shown.show();
    let moved = Rc::clone(&shown);
    adjustment.connect_value_changed(move |adjustment| {
        let position = adjustment.value().round().max(0.0) as usize;
        if moved.history.borrow().position() != position {
            moved.history.borrow_mut().set_position(position);
            moved.show();
        }
    });
    let goes = {
        let this = window.clone();
        let parent = window.window.clone();
        Rc::new(move || {
            parent.present();
            this.go_to(&path, at.line, at.column, true);
        })
    };
    let go_click = Rc::clone(&goes);
    go.connect_clicked(move |_| go_click());
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let stepped = Rc::clone(&shown);
    let closing = shown_window.clone();
    let commit_of = {
        let this = window.clone();
        let shown = Rc::clone(&shown);
        move || {
            let id = shown
                .history
                .borrow()
                .shown()
                .and_then(|version| version.commit.as_ref().map(|commit| commit.id.clone()));
            match (id, this.workspace()) {
                (Some(id), Some((workspace, root))) => {
                    this.git_view().show_commit(workspace, root, id);
                }
                _ => this.say_briefly("This version is the text now, in no commit."),
            }
        }
    };
    keys.connect_key_pressed(move |_, key, _, _| {
        let delta = match key {
            gdk::Key::Left => -1,
            gdk::Key::Right => 1,
            gdk::Key::Return | gdk::Key::KP_Enter => {
                goes();
                return glib::Propagation::Stop;
            }
            gdk::Key::Escape => {
                closing.close();
                return glib::Propagation::Stop;
            }
            // Space shows the version's commit.
            gdk::Key::space => {
                commit_of();
                return glib::Propagation::Stop;
            }
            _ => return glib::Propagation::Proceed,
        };
        if stepped.history.borrow_mut().move_by(delta) {
            let position = stepped.history.borrow().position();
            stepped.scale.set_value(position as f64);
            stepped.show();
        }
        glib::Propagation::Stop
    });
    shown_window.add_controller(keys);
    shown_window.present();
    shown.scale.grab_focus();
}
