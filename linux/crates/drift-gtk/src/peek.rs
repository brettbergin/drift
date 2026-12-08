//! Peek Definition (the Mac's EditorWindowController+Peek and PeekView):
//! where the name at the caret is defined, shown under the caret's line
//! without leaving the file.
//!
//! What is shown is found as Go to Definition finds it: the file's
//! language server first, and the folder's index of names if the server
//! has nothing to say or takes too long. It is laid over the lines under
//! the caret's line, which stay where they are; the keyboard stays in the
//! file. Escape puts it away, Return goes to what it shows, and so does
//! leaving the line put it away.

use std::cell::RefCell;
use std::path::Path;

use adw::prelude::*;
use gtk::{gdk, glib};
use serde_json::{Value, json};

use crate::editor::EditorView;
use crate::window::Window;
use drift_shell::navigate::{self as nav, PeekTarget};

/// A file larger than this is not peeked at when it is not open: it
/// would be read whole to show a dozen lines of it.
const MOST_PEEKED_BYTES: u64 = 2 * 1024 * 1024;

/// How what is shown is held, which is how it is let go of.
enum Hold {
    /// A view of its own on a document the window has open.
    View(u64),
    /// A copy of a file that is not open, in a document of its own.
    Copy(u64),
}

struct Peek {
    window: Window,
    host: glib::WeakRef<EditorView>,
    target: PeekTarget,
    hold: Hold,
    /// The mark that keeps the line peeked from on its text.
    mark: Option<u64>,
    /// The line peeked from, as last seen.
    line: u64,
    scrolled: Option<glib::SignalHandlerId>,
}

thread_local! {
    static PEEK: RefCell<Option<Peek>> = const { RefCell::new(None) };
}

/// Shows where the name at the caret is defined, under its line.
pub fn peek_definition(window: &Window) {
    crate::navigate::find_definition(window, |window, name, path, line, column, count| {
        show(
            window,
            PeekTarget {
                name,
                path,
                line,
                column,
                count,
            },
        );
    });
}

/// The document to show `target` through, and how it is held: a view of
/// its own on a document this window has open, or a copy of a file it
/// has not. `None`, having said why, if the file cannot be shown.
fn source(window: &Window, host: &EditorView, target: &PeekTarget) -> Option<(u64, u64, Hold)> {
    let engine = window.engine();
    let open = match &target.path {
        Some(path) => window
            .documents()
            .into_iter()
            .find(|(_, file)| file.as_deref() == Some(Path::new(path)))
            .map(|(doc, _)| doc),
        None => Some(host.doc()),
    };
    if let Some(doc) = open {
        let view = engine
            .run("view.open", json!({ "doc": doc }))
            .ok()?
            .get("view")
            .and_then(Value::as_u64)?;
        return Some((doc, view, Hold::View(view)));
    }
    let path = target.path.as_deref()?;
    let name = Path::new(path).file_name().map_or_else(
        || path.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    let size = std::fs::metadata(path).map_or(0, |meta| meta.len());
    if size > MOST_PEEKED_BYTES {
        window.say_briefly(&format!("{name} is too large to peek at"));
        return None;
    }
    let Some(text) = std::fs::read(path)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    else {
        window.say_briefly(&format!("{name} could not be read"));
        return None;
    };
    let copy = engine
        .run("doc.new", json!({ "text": text, "like": path }))
        .ok()?;
    let doc = copy.get("id").and_then(Value::as_u64)?;
    let view = copy.get("view").and_then(Value::as_u64)?;
    Some((doc, view, Hold::Copy(doc)))
}

/// Shows `target` under the caret's line, in place of whatever was being
/// peeked at.
fn show(window: &Window, target: PeekTarget) {
    close();
    let Some(host) = window.editor() else {
        return;
    };
    let Some((doc, view, hold)) = source(window, &host, &target) else {
        return;
    };
    let engine = window.engine();
    let inner = EditorView::new(engine.clone(), doc, view, crate::config::colors());
    inner.set_focusable(false);
    inner.set_can_focus(false);
    // The name, picked out.
    let length = target.name.encode_utf16().count() as u64;
    let _ = inner.command(
        "cursor.set",
        json!({ "line": target.line, "column": target.column }),
    );
    let _ = inner.command(
        "cursor.set",
        json!({ "line": target.line, "column": target.column + length, "extend": true }),
    );
    if inner.selected_text() != target.name {
        // Not where the name is, as far as this text goes: the place.
        let _ = inner.command(
            "cursor.set",
            json!({ "line": target.line, "column": target.column }),
        );
    }
    let total = engine
        .run("doc.info", json!({ "doc": doc }))
        .ok()
        .and_then(|info| info.get("lines").and_then(Value::as_u64))
        .unwrap_or(1);
    let line_height = f64::from(host.caret_rect().height().max(1));
    let bar = line_height + 8.0;
    let room = ((f64::from(host.height()) - line_height - bar) / line_height)
        .floor()
        .max(0.0) as u64;
    let lines = nav::peek_lines(total, room);
    let shown = target
        .path
        .as_deref()
        .map(|path| drift_shell::lsp::shown_path(path, window.folder().as_deref()));

    restyle();
    let title = gtk::Label::new(Some(&target.title(shown.as_deref())));
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    title.add_css_class("drift-peek-title");
    let hint = gtk::Label::new(Some("Return goes there   Esc closes"));
    hint.set_ellipsize(gtk::pango::EllipsizeMode::End);
    hint.add_css_class("drift-peek-hint");
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    head.add_css_class("drift-peek-bar");
    head.append(&title);
    head.append(&hint);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Automatic);
    scroller.set_child(Some(&inner));
    let text_height = (lines as f64 * line_height).round() as i32;
    scroller.set_min_content_height(text_height);
    scroller.set_max_content_height(text_height);
    scroller.set_vexpand(true);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.add_css_class("drift-peek");
    body.append(&head);
    body.append(&scroller);
    let tall = bar.round() as i32 + text_height + 2;

    let (line, _) = host.caret();
    let mark = engine
        .run(
            "mark.set",
            json!({ "doc": host.doc(), "line": line, "column": 0 }),
        )
        .ok()
        .and_then(|answer| answer.get("mark").and_then(Value::as_u64));
    // Room for it under the line: the text moves up if it must.
    if let Some(adjustment) = host.vadjustment() {
        let rect = host.caret_rect();
        let over = f64::from(rect.y() + rect.height() + tall - host.height());
        if over > 0.0 {
            adjustment.set_value(adjustment.value() + over);
        }
    }
    let scrolled = host.vadjustment().map(|adjustment| {
        let weak = host.downgrade();
        adjustment.connect_value_changed(move |_| {
            if let Some(host) = weak.upgrade() {
                host.queue_allocate();
            }
        })
    });
    host.set_peek(Some((body.upcast_ref(), tall)));
    // The definition's line at the top of what is shown, once it has
    // its size.
    let weak = inner.downgrade();
    let at = target.line;
    glib::idle_add_local_once(move || {
        if let Some(inner) = weak.upgrade()
            && let Some(adjustment) = inner.vadjustment()
        {
            adjustment.set_value(at as f64 * line_height);
        }
    });
    window.say("");
    PEEK.with(|peek| {
        peek.replace(Some(Peek {
            window: window.clone(),
            host: host.downgrade(),
            target,
            hold,
            mark,
            line,
            scrolled,
        }));
    });
}

/// Puts the peek away, and lets go of what it showed.
pub fn close() {
    let Some(peek) = PEEK.with(RefCell::take) else {
        return;
    };
    let engine = peek.window.engine();
    if let Some(host) = peek.host.upgrade() {
        if let (Some(id), Some(adjustment)) = (peek.scrolled, host.vadjustment()) {
            adjustment.disconnect(id);
        }
        host.set_peek(None);
        if let Some(mark) = peek.mark {
            let _ = engine.run("mark.drop", json!({ "doc": host.doc(), "marks": [mark] }));
        }
    }
    match peek.hold {
        Hold::View(view) => {
            let _ = engine.run("view.close", json!({ "view": view }));
        }
        Hold::Copy(doc) => {
            let _ = engine.run("doc.close", json!({ "doc": doc }));
        }
    }
}

/// Whether `editor` has a peek over it.
fn hosts(editor: &EditorView) -> bool {
    PEEK.with(|peek| {
        peek.borrow()
            .as_ref()
            .and_then(|peek| peek.host.upgrade())
            .is_some_and(|host| &host == editor)
    })
}

/// Goes to what the peek shows, as a jump, and puts the peek away.
fn go_to_peeked() {
    let Some((window, target)) = PEEK.with(|peek| {
        peek.borrow()
            .as_ref()
            .map(|peek| (peek.window.clone(), peek.target.clone()))
    }) else {
        return;
    };
    // Away first: a copy of the file is let go of before the file
    // itself is opened.
    close();
    match target.path {
        Some(path) => window.go_to(Path::new(&path), target.line, target.column, true),
        None => {
            crate::navigate::record(&window);
            if let Some(editor) = window.editor() {
                let _ = editor.command(
                    "cursor.set",
                    json!({ "line": target.line, "column": target.column }),
                );
                editor.scroll_to_caret();
                editor.grab_focus();
            }
        }
    }
}

/// Something changed in `editor`: the text, or where its caret is. A
/// peek from it stays under its line while the caret is on it, and is
/// put away when the caret leaves.
fn follow(editor: &EditorView) {
    let Some((mark, was)) = PEEK.with(|peek| {
        peek.borrow()
            .as_ref()
            .filter(|peek| peek.host.upgrade().as_ref() == Some(editor))
            .map(|peek| (peek.mark, peek.line))
    }) else {
        return;
    };
    let now = mark
        .and_then(|mark| {
            editor
                .engine()
                .run(
                    "mark.places",
                    json!({ "doc": editor.doc(), "marks": [mark] }),
                )
                .ok()
        })
        .and_then(|answer| {
            answer
                .get("places")?
                .as_array()?
                .first()?
                .get("line")?
                .as_u64()
        })
        .unwrap_or(was);
    PEEK.with(|peek| {
        if let Some(peek) = peek.borrow_mut().as_mut() {
            peek.line = now;
        }
    });
    if editor.caret().0 != now {
        close();
    } else {
        editor.queue_allocate();
    }
}

/// Return and Escape over a peek, and following the caret.
pub fn attach(editor: &EditorView) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = editor.downgrade();
    keys.connect_key_pressed(move |_, key, _, state| {
        let Some(editor) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        let plain = !state.intersects(
            gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SHIFT_MASK,
        );
        if !plain || !hosts(&editor) {
            return glib::Propagation::Proceed;
        }
        match key {
            gdk::Key::Return | gdk::Key::KP_Enter => {
                go_to_peeked();
                glib::Propagation::Stop
            }
            gdk::Key::Escape => {
                close();
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    });
    editor.add_controller(keys);
    editor.connect_changed(follow);
    editor.connect_unmap(|editor| {
        if hosts(editor) {
            close();
        }
    });
}

thread_local! {
    static LOOK: gtk::CssProvider = {
        let provider = gtk::CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
        provider
    };
}

/// The peek's look, in the theme's colors: its ground is drawn by the
/// editor under it (a little apart from the file's own).
fn restyle() {
    let theme = crate::config::colors();
    let hex =
        |color: drift_shell::theme::Rgb| format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
    let css = format!(
        ".drift-peek {{ border-top: 1px solid alpha({caret}, 0.7); \
           border-bottom: 1px solid alpha({caret}, 0.7); }} \
         .drift-peek-bar {{ padding: 3px 10px; }} \
         .drift-peek-title {{ color: {text}; font-family: monospace; font-size: 0.85em; font-weight: 500; }} \
         .drift-peek-hint {{ color: {text}; font-family: monospace; font-size: 0.8em; opacity: 0.6; }}",
        caret = hex(theme.cursor),
        text = hex(theme.foreground),
    );
    LOOK.with(|provider| provider.load_from_string(&css));
}
