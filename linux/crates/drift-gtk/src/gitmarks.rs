//! git's marks beside an editor's lines, and the commands that act on
//! them (docs/keys.md): Next Change and Previous Change, Stage Change and
//! Discard Change.
//!
//! Every document of a window that is a file is tracked (`git.track`):
//! the engine keeps what the index holds of it and compares the text with
//! that whenever it changes, and the viewport's lines say how each stands
//! (drawn by the editor's margin). It is tracked again whenever the
//! repository may have changed, since its index may have.

use gtk::prelude::*;
use serde_json::{Value, json};

use crate::gitcmds::{front_file, repo, saved_first};
use crate::window::Window;
use crate::{git, gitui};
use drift_shell::git::{self as model, Diff};

/// Has the engine mark the lines of `doc` with how they stand against
/// the index, if it is a file in a folder; again if it is already. The
/// first time a window does so, it listens for its repository changing,
/// and for marks being made again.
pub fn track(window: &Window, doc: u64) {
    // A window with no folder opens one for a file in a repository only:
    // one opened early would not have files made since in its finder.
    let Some(path) = window.path(doc) else {
        return;
    };
    if !window.has_folder() && !path.ancestors().any(|above| above.join(".git").exists()) {
        return;
    }
    // In a window of several folders, through the folder the file is in.
    let folders = window.git_folders();
    let roots: Vec<_> = folders.iter().map(|(_, root)| root.clone()).collect();
    let Some(workspace) = drift_shell::window_folders::holding(&path, &roots)
        .map(|at| folders[at].0)
        .or_else(|| window.workspace().map(|(workspace, _)| workspace))
    else {
        return;
    };
    window.tracked().borrow_mut().insert(doc);
    listen(window, workspace);
    git::ask(
        &window.engine(),
        "git.track",
        json!({ "workspace": workspace, "doc": doc }),
        |_| {},
    );
}

/// Tracks every document of `window` again: the index may have changed.
pub fn track_all(window: &Window) {
    let docs: Vec<u64> = window
        .documents()
        .into_iter()
        .filter(|(_, path)| path.is_some())
        .map(|(doc, _)| doc)
        .collect();
    for doc in docs {
        track(window, doc);
    }
}

/// Says that the text of `doc` has changed: it is compared again.
pub fn edited(window: &Window, doc: u64) {
    if window.tracked().borrow().contains(&doc) {
        git::text_changed(&window.engine());
    }
}

/// Listens, once a folder of a window, for its repository changing (to
/// track the window's documents again) and for lines being marked (to draw
/// them).
fn listen(window: &Window, workspace: u64) {
    let first = window.git_listening().borrow().is_empty();
    if !window.git_listening().borrow_mut().insert(workspace) {
        return;
    }
    let weak = window.downgrade();
    git::listen(workspace, move || {
        let Some(window) = weak.upgrade() else {
            return false;
        };
        track_all(&window);
        true
    });
    if !first {
        return;
    }
    let weak = window.downgrade();
    git::listen_lines(move |doc| {
        let Some(window) = weak.upgrade() else {
            return false;
        };
        if window.tracked().borrow().contains(&doc) {
            window.redraw();
        }
        true
    });
}

/// The runs of the front document's lines that are not as the index has
/// them, as last compared.
fn changes_in_front(
    window: &Window,
) -> Option<(crate::editor::EditorView, Vec<model::LineChange>)> {
    let editor = window.front_editor()?;
    let answer = window
        .engine()
        .run("git.lines", json!({ "doc": editor.doc() }))
        .ok()?;
    Some((editor, model::line_changes(&answer)))
}

/// Next Change (or Previous Change, `back`): the caret to the next run of
/// changed lines, round to the first after the last.
pub fn go_to_change(window: &Window, back: bool) {
    let Some((editor, changes)) = changes_in_front(window) else {
        return;
    };
    let (caret, _) = editor.caret();
    let Some(line) = model::next_change(&changes, caret, back) else {
        window.say_briefly("Nothing in this file is changed from what git has.");
        return;
    };
    let _ = editor.command("cursor.set", json!({ "line": line, "column": 0 }));
    editor.scroll_to_caret();
    editor.grab_focus();
}

/// Finds the change the caret is in, in what git says has changed of the
/// file on disk, and runs `then` with the folder, the file's path, the
/// change's hunk and lines, and the caret's line. Says why not, if there
/// is none.
fn with_change_at_caret(
    window: &Window,
    verb: &'static str,
    then: impl FnOnce(u64, String, usize, Vec<usize>, u64, Value) + 'static,
) {
    let Some(editor) = window.front_editor() else {
        return;
    };
    // git acts on what is on disk.
    saved_first(window);
    let this = window.clone();
    repo(window, move |workspace, changes| {
        let Some(path) = front_file(&this, &changes.root) else {
            this.say_briefly(&format!("There is no file here to {verb} a change of."));
            return;
        };
        let (line, _) = editor.caret();
        let engine = this.engine();
        git::ask(
            &engine,
            "git.diff",
            json!({ "workspace": workspace, "path": path, "staged": false }),
            move |answer| match answer {
                Err(error) => this.say_briefly(&model::refusal(&error)),
                Ok(diff) => match Diff::new(&diff).change_at(line) {
                    Some((hunk, lines)) => {
                        then(workspace, path, hunk, lines, line, diff["review"].clone())
                    }
                    None => {
                        this.say_briefly(&format!("There is no change at the caret to {verb}."));
                    }
                },
            },
        );
    });
}

/// Stage Change: stages the run of lines the caret is in, and no other.
pub fn stage_change(window: &Window) {
    let this = window.clone();
    with_change_at_caret(
        window,
        "stage",
        move |workspace, path, hunk, lines, line, review| {
            let said = this.clone();
            gitui::act(
                &this.window,
                &this.engine(),
                "git.stage_lines",
                json!({ "workspace": workspace, "path": path, "hunk": hunk, "lines": lines,"review":review }),
                move |_: Value| {
                    said.say_briefly(&format!("Staged the change at line {}.", line + 1))
                },
            );
        },
    );
}

/// Discard Change: puts the run of lines the caret is in back as the
/// index has them, once that is agreed to.
pub fn discard_change(window: &Window) {
    let this = window.clone();
    with_change_at_caret(
        window,
        "discard",
        move |workspace, path, hunk, lines, line, review| {
            let said = this.clone();
            gitui::act(
                &this.window,
                &this.engine(),
                "git.discard_lines",
                json!({ "workspace": workspace, "path": path, "hunk": hunk, "lines": lines,"review":review }),
                move |_: Value| {
                    said.say_briefly(&format!("Discarded the change at line {}.", line + 1));
                },
            );
        },
    );
}
