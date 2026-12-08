//! Keys, the input method, and the mouse: each turned into an engine
//! command, as the Mac's `EditorView` turns `NSResponder` actions into
//! them.

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use serde_json::json;

use super::EditorView;

/// Hooks the controllers onto a new editor.
pub(super) fn attach(editor: &EditorView) {
    attach_keys(editor);
    attach_mouse(editor);
    let focus = gtk::EventControllerFocus::new();
    let weak = editor.downgrade();
    focus.connect_enter(move |_| {
        if let Some(editor) = weak.upgrade() {
            if let Some(im) = editor.imp().im.borrow().as_ref() {
                im.focus_in();
            }
            editor.imp().restart_blink();
            editor.queue_draw();
        }
    });
    let weak = editor.downgrade();
    focus.connect_leave(move |_| {
        if let Some(editor) = weak.upgrade() {
            if let Some(im) = editor.imp().im.borrow().as_ref() {
                im.focus_out();
            }
            editor.imp().restart_blink();
            editor.queue_draw();
        }
    });
    editor.add_controller(focus);
}

fn attach_keys(editor: &EditorView) {
    let keys = gtk::EventControllerKey::new();
    let im = gtk::IMMulticontext::new();
    im.set_client_widget(Some(editor));
    let weak = editor.downgrade();
    im.connect_commit(move |_, text| {
        if let Some(editor) = weak.upgrade() {
            let _ = editor.command("edit.insert", json!({ "text": text }));
        }
    });
    keys.set_im_context(Some(&im));
    let weak = editor.downgrade();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        let Some(editor) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        if press(&editor, key, modifiers) {
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    editor.add_controller(keys);
    editor.imp().im.replace(Some(im));
}

/// What a page is, in lines, for the page keys.
fn page_lines(editor: &EditorView) -> u64 {
    let metrics = editor.imp().metrics();
    ((f64::from(editor.height()) / metrics.line_height).floor() as u64)
        .saturating_sub(1)
        .max(1)
}

/// Does what `key` does in the editor. False if the editor has nothing to
/// do with it, so that it goes on to the window's shortcuts.
fn press(editor: &EditorView, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
    let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
    let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
    let alt = modifiers.contains(gdk::ModifierType::ALT_MASK);
    let motion = |motion: &str| {
        let _ = editor.command("cursor.move", json!({ "motion": motion, "extend": shift }));
        true
    };
    let delete = |what: &str| {
        let _ = editor.command("edit.delete", json!({ "what": what }));
        true
    };
    match key {
        gdk::Key::Left | gdk::Key::KP_Left => motion(if control { "word_left" } else { "left" }),
        gdk::Key::Right | gdk::Key::KP_Right => {
            motion(if control { "word_right" } else { "right" })
        }
        gdk::Key::Up | gdk::Key::KP_Up if alt && shift => {
            let _ = editor.command("cursor.add_vertically", json!({ "direction": -1 }));
            true
        }
        gdk::Key::Down | gdk::Key::KP_Down if alt && shift => {
            let _ = editor.command("cursor.add_vertically", json!({ "direction": 1 }));
            true
        }
        gdk::Key::Up | gdk::Key::KP_Up => editor.imp().move_by_row(-1, shift) || motion("up"),
        gdk::Key::Down | gdk::Key::KP_Down => editor.imp().move_by_row(1, shift) || motion("down"),
        gdk::Key::Home | gdk::Key::KP_Home => motion(if control {
            "document_start"
        } else {
            "line_start"
        }),
        gdk::Key::End | gdk::Key::KP_End => {
            motion(if control { "document_end" } else { "line_end" })
        }
        gdk::Key::Page_Up | gdk::Key::KP_Page_Up => {
            let _ = editor.command(
                "cursor.move",
                json!({ "motion": "page_up", "extend": shift, "lines": page_lines(editor) }),
            );
            true
        }
        gdk::Key::Page_Down | gdk::Key::KP_Page_Down => {
            let _ = editor.command(
                "cursor.move",
                json!({ "motion": "page_down", "extend": shift, "lines": page_lines(editor) }),
            );
            true
        }
        gdk::Key::BackSpace => delete(if control { "word_backward" } else { "backward" }),
        gdk::Key::Delete | gdk::Key::KP_Delete => {
            delete(if control { "word_forward" } else { "forward" })
        }
        gdk::Key::Return | gdk::Key::KP_Enter if !control => {
            let _ = editor.command("edit.newline", json!({}));
            true
        }
        gdk::Key::Tab if !control => {
            let _ = editor.command("edit.indent", json!({}));
            true
        }
        gdk::Key::ISO_Left_Tab if !control => {
            let _ = editor.command("edit.outdent", json!({}));
            true
        }
        gdk::Key::Escape => {
            let _ = editor.command("cursor.keep_primary", json!({}));
            true
        }
        gdk::Key::bracketleft if control && alt => {
            let _ = editor.command("fold.at", json!({}));
            true
        }
        gdk::Key::bracketright if control && alt => {
            let _ = editor.command("fold.open", json!({}));
            true
        }
        _ if control && !alt => control_key(editor, key, shift),
        _ => false,
    }
}

/// The editor's own Ctrl keys. Opening, saving and closing are the
/// window's (its actions and their accelerators).
fn control_key(editor: &EditorView, key: gdk::Key, shift: bool) -> bool {
    let run = |name: &str| {
        let _ = editor.command(name, json!({}));
        true
    };
    match key.to_lower() {
        gdk::Key::z if shift => run("edit.redo"),
        gdk::Key::z => run("edit.undo"),
        gdk::Key::y => run("edit.redo"),
        gdk::Key::a => run("cursor.select_all"),
        gdk::Key::c => {
            editor.copy();
            true
        }
        gdk::Key::x => {
            editor.cut();
            true
        }
        gdk::Key::v => {
            editor.paste();
            true
        }
        gdk::Key::d => run("cursor.select_next_occurrence"),
        gdk::Key::l => {
            let (line, column) = editor.caret();
            let _ = editor.command(
                "cursor.select_line",
                json!({ "line": line, "column": column, "extend": true }),
            );
            true
        }
        gdk::Key::slash => run("edit.toggle_comment"),
        gdk::Key::bracketright => run("edit.indent"),
        gdk::Key::bracketleft => run("edit.outdent"),
        gdk::Key::equal | gdk::Key::plus | gdk::Key::KP_Add => font_size(Some(1.0)),
        gdk::Key::minus | gdk::Key::KP_Subtract => font_size(Some(-1.0)),
        gdk::Key::_0 | gdk::Key::KP_0 => font_size(None),
        _ => false,
    }
}

fn attach_mouse(editor: &EditorView) {
    // A press places the caret (or, with Shift, selects to there); two
    // select a word, three a line.
    let click = gtk::GestureClick::new();
    click.set_button(gdk::BUTTON_PRIMARY);
    let weak = editor.downgrade();
    click.connect_pressed(move |gesture, presses, x, y| {
        let Some(editor) = weak.upgrade() else { return };
        editor.grab_focus();
        if let Some(line) = editor.imp().gutter_line_at(x, y) {
            let _ = editor.command("fold.toggle", json!({ "line": line }));
            gesture.set_state(gtk::EventSequenceState::Claimed);
            return;
        }
        let Some((line, column)) = editor.imp().place_at(x, y) else {
            return;
        };
        let shift = gesture
            .current_event_state()
            .contains(gdk::ModifierType::SHIFT_MASK);
        let alt = gesture
            .current_event_state()
            .contains(gdk::ModifierType::ALT_MASK);
        match presses {
            1 if alt => {
                let _ = editor.command("cursor.add", json!({ "line": line, "column": column }));
            }
            1 => {
                let _ = editor.command(
                    "cursor.set",
                    json!({ "line": line, "column": column, "extend": shift }),
                );
            }
            2 => {
                let _ = editor.command(
                    "cursor.select_word",
                    json!({ "line": line, "column": column, "extend": shift }),
                );
            }
            _ => {
                let _ = editor.command(
                    "cursor.select_line",
                    json!({ "line": line, "column": column, "extend": shift }),
                );
            }
        }
    });
    editor.add_controller(click);

    // A drag selects from where it began.
    let drag = gtk::GestureDrag::new();
    drag.set_button(gdk::BUTTON_PRIMARY);
    let weak = editor.downgrade();
    drag.connect_drag_update(move |gesture, dx, dy| {
        let Some(editor) = weak.upgrade() else { return };
        let Some((x, y)) = gesture.start_point() else {
            return;
        };
        if dx.abs() < 2.0 && dy.abs() < 2.0 {
            return;
        }
        if let Some((line, column)) = editor.imp().place_at(x + dx, y + dy) {
            let _ = editor.command(
                "cursor.set",
                json!({ "line": line, "column": column, "extend": true }),
            );
        }
    });
    editor.add_controller(drag);

    // Over the margin, what could be folded shows its mark.
    let motion = gtk::EventControllerMotion::new();
    let weak = editor.downgrade();
    motion.connect_motion(move |_, x, y| {
        if let Some(editor) = weak.upgrade() {
            let over = editor.imp().gutter_line_at(x, y).is_some();
            editor.imp().set_hover_gutter(over);
            editor.set_cursor_from_name(Some(if over { "default" } else { "text" }));
        }
    });
    let weak = editor.downgrade();
    motion.connect_leave(move |_| {
        if let Some(editor) = weak.upgrade() {
            editor.imp().set_hover_gutter(false);
        }
    });
    editor.add_controller(motion);
}

/// Every editor in every window draws at the new size.
fn font_size(points: Option<f64>) -> bool {
    super::metrics::change_font_size(points);
    for window in gtk::Window::list_toplevels() {
        if let Ok(window) = window.downcast::<gtk::Window>() {
            window.queue_resize();
            queue_draw_all(window.upcast_ref());
        }
    }
    true
}

fn queue_draw_all(widget: &gtk::Widget) {
    widget.queue_draw();
    if let Some(editor) = widget.downcast_ref::<EditorView>() {
        let weak = editor.downgrade();
        glib::idle_add_local_once(move || {
            if let Some(editor) = weak.upgrade() {
                editor.scroll_to_caret();
            }
        });
    }
    let mut child = widget.first_child();
    while let Some(next) = child {
        queue_draw_all(&next);
        child = next.next_sibling();
    }
}
