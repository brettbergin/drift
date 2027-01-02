//! The Git menu's commands (docs/keys.md), each the window's action named
//! after it, so the palette offers them and `keys.toml` gives them keys:
//! the changes panel and what it does to a file, commit and amend, the
//! branch, stash and worktree pickers, blame and history, and fetch, pull
//! and push with how far they have got in the status line.
//!
//! A command acts in the repository of the window's folder (or of the file
//! in front, with no folder), on the file selected in the changes panel
//! when the list has the keyboard, else the file in front.

use std::path::{Path, PathBuf};

use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};

use crate::gitui::{self, Prompt, item};
use crate::window::Window;
use crate::{git, log};
use drift_shell::commands;
use drift_shell::git::{self as model, Changes};

/// How many commits Show Log lists.
const LOG_COUNT: u64 = 300;

/// Gives `window` the git commands.
pub fn add_actions(window: &Window) {
    let add = |command: &str, run: fn(&Window)| {
        let action = gio::SimpleAction::new(&commands::action_name(command), None);
        let this = window.clone();
        action.connect_activate(move |_, _| run(&this));
        window.window.add_action(&action);
    };
    add("git.changes", Window::show_changes);
    add("git.stage", |w| on_file(w, "git.stage"));
    add("git.unstage", |w| on_file(w, "git.unstage"));
    add("git.discard", |w| on_file(w, "git.discard"));
    add("git.take_ours", |w| resolve(w, "ours"));
    add("git.take_theirs", |w| resolve(w, "theirs"));
    add("git.stage_all", |w| on_repo(w, "git.stage_all"));
    add("git.unstage_all", |w| on_repo(w, "git.unstage_all"));
    add("git.file_changes", file_changes);
    add("git.commit", |w| commit(w, false));
    add("git.amend", |w| commit(w, true));
    add("git.switch_branch", switch_branch);
    add("git.new_branch", new_branch);
    add("git.rename_branch", rename_branch);
    add("git.delete_branch", delete_branch);
    add("git.stash", |w| stash(w, false));
    add("git.stash_all", |w| stash(w, true));
    add("git.stash_pop", |w| stashed(w, "git.stash_pop"));
    add("git.stash_apply", |w| stashed(w, "git.stash_apply"));
    add("git.stash_drop", |w| stashed(w, "git.stash_drop"));
    add("git.fetch", |w| remote(w, "git.fetch", json!({})));
    add("git.pull", |w| remote(w, "git.pull", json!({})));
    add("git.push", |w| remote(w, "git.push", json!({})));
    add("git.push_force", |w| {
        remote(w, "git.push", json!({ "force": true }));
    });
    add("git.stop", stop);
    add("git.log", show_log);
    add("git.history", |w| history(w, false));
    add("git.file_history", |w| history(w, true));
    add("git.blame", blame);
    add("git.blame_line", blame_line);
    add("git.reflog", reflog);
    add("git.worktrees", |w| worktrees(w, Worktrees::Open));
    add("git.worktree_new", worktree_new);
    add("git.worktree_remove", |w| worktrees(w, Worktrees::Remove));
    add("git.worktree_lock", |w| worktrees(w, Worktrees::Lock));
    add("git.worktree_unlock", |w| worktrees(w, Worktrees::Unlock));
    add("git.worktree_prune", |w| on_repo(w, "git.worktree_prune"));
    add("git.stash_files", crate::gittags::stash_files);
    add("git.tags", crate::gittags::show);
    add("git.tag_new", crate::gittags::new);
    add("git.tag_delete", crate::gittags::delete);
    add("git.tag_checkout", crate::gittags::check_out);
    add("git.tag_push", crate::gittags::push);
    add("git.submodules", crate::gittags::submodules);
    add("git.submodule_update", crate::gittags::update_submodules);
    add("git.next_change", |w| {
        crate::gitmarks::go_to_change(w, false)
    });
    add("git.previous_change", |w| {
        crate::gitmarks::go_to_change(w, true)
    });
    add("git.stage_change", crate::gitmarks::stage_change);
    add("git.discard_change", crate::gitmarks::discard_change);
    if !git::enabled() {
        enable(window);
    }
}

/// Turns the commands that need git off while `git.enabled` is false,
/// and on again (`drift_shell::git::needs_git`).
pub(crate) fn enable(window: &Window) {
    let on = git::enabled();
    for command in commands::catalog() {
        if !model::needs_git(&command.id) || command.id.starts_with("flow.") {
            continue;
        }
        if let Some(action) = window
            .window
            .lookup_action(&commands::action_name(&command.id))
            .and_downcast::<gio::SimpleAction>()
        {
            action.set_enabled(on);
        }
    }
    crate::flow::enable(window);
}

// MARK: Where a command acts

/// Asks how the repository of the window stands, and runs `then` with the
/// folder's number and that; says so if there is none.
pub(crate) fn repo(window: &Window, then: impl FnOnce(u64, Changes) + 'static) {
    let Some((workspace, _)) = window.workspace() else {
        window.say_briefly("Open a folder or a file in a git repository first.");
        return;
    };
    let this = window.clone();
    git::ask(
        &window.engine(),
        "git.status",
        json!({ "workspace": workspace }),
        move |answer| {
            let changes = Changes::new(&answer.unwrap_or(Value::Null));
            if changes.repository {
                then(workspace, changes);
            } else {
                this.say_briefly("Not in a git repository.");
            }
        },
    );
}

/// The file in front, by its path from the top of the repository at
/// `root`, if it is in it.
pub(crate) fn front_file(window: &Window, root: &str) -> Option<String> {
    let path = window.front_path()?;
    let root = Path::new(root);
    let inside = path
        .strip_prefix(root)
        .ok()
        .map(Path::to_path_buf)
        .or_else(|| {
            let real = path.canonicalize().ok()?;
            let root = root.canonicalize().ok()?;
            real.strip_prefix(root).ok().map(Path::to_path_buf)
        })?;
    Some(inside.to_string_lossy().into_owned())
}

/// The file a command acts on: the one selected in the changes panel, if
/// its list has the keyboard, in its repository; else the one in front,
/// in the repository of the folder in front. With the folder git is asked
/// through, the repository's top, and the file's path from there.
fn target(window: &Window, then: impl FnOnce(u64, String, String) + 'static) {
    if let Some(selected) = window.changes_panel().and_then(|panel| panel.selected()) {
        then(selected.workspace, selected.root, selected.file.path);
        return;
    }
    let this = window.clone();
    repo(window, move |workspace, changes| {
        match front_file(&this, &changes.root) {
            Some(path) => then(workspace, changes.root, path),
            None => this.say_briefly("The file in front is not in the repository."),
        }
    });
}

/// Saves the file in front first if it has unsaved text: git acts on
/// what is on disk.
pub(crate) fn saved_first(window: &Window) {
    if let Some(editor) = window.front_editor()
        && let Ok(info) = window
            .engine()
            .run("doc.info", json!({ "doc": editor.doc() }))
        && info.get("dirty").and_then(Value::as_bool) == Some(true)
    {
        let _ = WidgetExt::activate_action(&window.window, "win.file.save", None);
    }
}

fn on_file(window: &Window, name: &'static str) {
    let this = window.clone();
    if window
        .changes_panel()
        .and_then(|panel| panel.selected())
        .is_none()
    {
        saved_first(window);
    }
    target(window, move |workspace, _, path| {
        gitui::act(
            &this.window,
            &this.engine(),
            name,
            json!({ "workspace": workspace, "paths": [path] }),
            |_| {},
        );
    });
}

fn on_repo(window: &Window, name: &'static str) {
    let this = window.clone();
    repo(window, move |workspace, _| {
        gitui::act(
            &this.window,
            &this.engine(),
            name,
            json!({ "workspace": workspace }),
            |_| {},
        );
    });
}

fn resolve(window: &Window, side: &'static str) {
    let this = window.clone();
    target(window, move |workspace, _, path| {
        gitui::act(
            &this.window,
            &this.engine(),
            "git.resolve",
            json!({ "workspace": workspace, "path": path, "side": side }),
            |_| {},
        );
    });
}

fn file_changes(window: &Window) {
    let this = window.clone();
    target(window, move |workspace, root, path| {
        this.git_view()
            .show_changes(workspace, PathBuf::from(root), path);
    });
}

// MARK: Committing

fn commit(window: &Window, amend: bool) {
    if let Some(panel) = window.changes_panel() {
        if !amend && panel.changes().staged.is_empty() {
            window.show_changes();
            window.say("Nothing staged. Choose a file and press Space to stage it.");
            return;
        }
        panel.commit(amend);
        return;
    }
    // No folder, so no panel to hold the message: it is asked for.
    let this = window.clone();
    repo(window, move |workspace, _| {
        let asked = Prompt {
            heading: if amend { "Amend Last Commit" } else { "Commit" },
            body: if amend {
                "The message, or nothing to keep the one it has."
            } else {
                "The commit's message."
            },
            text: "",
            go: if amend { "Amend" } else { "Commit" },
            empty: amend,
        };
        let parent = this.window.clone();
        gitui::prompt(&parent, &asked, move |message| {
            gitui::act(
                &this.window,
                &this.engine(),
                "git.commit",
                json!({ "workspace": workspace, "message": message, "amend": amend }),
                |_| {},
            );
        });
    });
}

// MARK: Branches

/// Asks for the branches, then runs `then` with them.
fn with_branches(window: &Window, then: impl FnOnce(u64, Changes, Vec<model::Branch>) + 'static) {
    let this = window.clone();
    repo(window, move |workspace, changes| {
        git::ask(
            &this.engine(),
            "git.branches",
            json!({ "workspace": workspace }),
            move |answer| {
                then(
                    workspace,
                    changes,
                    model::branches(&answer.unwrap_or(Value::Null)),
                );
            },
        );
    });
}

fn branch_items(branches: &[model::Branch]) -> Vec<crate::picker::Item> {
    let now = gitui::now();
    branches
        .iter()
        .map(|branch| item(&branch.name, branch.detail(now)))
        .collect()
}

fn switch_branch(window: &Window) {
    let this = window.clone();
    with_branches(window, move |workspace, _, branches| {
        let others: Vec<model::Branch> = branches.into_iter().filter(|b| !b.current).collect();
        if others.is_empty() {
            this.say_briefly("There is no other branch.");
            return;
        }
        let parent = this.window.clone();
        gitui::pick(
            &parent,
            "Switch to a branch",
            branch_items(&others),
            move |at| {
                let name = others[at].checkout_name().to_owned();
                let said = this.clone();
                let switched = name.clone();
                gitui::act(
                    &this.window,
                    &this.engine(),
                    "git.switch",
                    json!({ "workspace": workspace, "name": name }),
                    move |_| said.say_briefly(&format!("Switched to {switched}.")),
                );
            },
        );
    });
}

fn new_branch(window: &Window) {
    let this = window.clone();
    with_branches(window, move |workspace, changes, branches| {
        let at = changes.head.summary();
        let asked = Prompt {
            heading: "New Branch",
            body: "Name the new branch. It is checked out once it is made.",
            text: "",
            go: "Next",
            empty: false,
        };
        let parent = this.window.clone();
        gitui::prompt(&parent, &asked, move |name| {
            let make = {
                let this = this.clone();
                let name = name.clone();
                move |base: Option<String>| {
                    let mut args = json!({ "workspace": workspace, "name": name, "switch": true });
                    if let Some(base) = &base {
                        args["base"] = json!(base);
                    }
                    let said = this.clone();
                    let made = name.clone();
                    gitui::act(
                        &this.window,
                        &this.engine(),
                        "git.branch_create",
                        args,
                        move |_| said.say_briefly(&format!("Switched to a new branch, {made}.")),
                    );
                }
            };
            // The second row starts the branch elsewhere.
            let items = vec![
                item(
                    format!("Create {name}"),
                    format!("where the checkout is: {at}"),
                ),
                item(
                    format!("Create {name} from another branch..."),
                    "here or on a remote",
                ),
            ];
            let others: Vec<model::Branch> = branches
                .iter()
                .filter(|branch| !branch.current)
                .cloned()
                .collect();
            let window = this.clone();
            gitui::pick(&this.window, "Where it starts", items, move |chosen| {
                if chosen == 0 {
                    make(None);
                    return;
                }
                let others = others.clone();
                let make = make.clone();
                let window = window.clone();
                glib::idle_add_local_once(move || {
                    let items = branch_items(&others);
                    gitui::pick(&window.window, "Start it from", items, move |at| {
                        make(Some(others[at].name.clone()));
                    });
                });
            });
        });
    });
}

fn rename_branch(window: &Window) {
    let this = window.clone();
    with_branches(window, move |workspace, _, branches| {
        let here: Vec<model::Branch> = branches.into_iter().filter(|b| !b.remote).collect();
        let parent = this.window.clone();
        gitui::pick(&parent, "Rename a branch", branch_items(&here), move |at| {
            let from = here[at].name.clone();
            let body = format!("What is {from} to be called?");
            let asked = Prompt {
                heading: "Rename Branch",
                body: &body,
                text: &here[at].name,
                go: "Rename",
                empty: false,
            };
            let this = this.clone();
            let parent = this.window.clone();
            gitui::prompt(&parent, &asked, move |to| {
                gitui::act(
                    &this.window,
                    &this.engine(),
                    "git.branch_rename",
                    json!({ "workspace": workspace, "from": from, "to": to }),
                    |_| {},
                );
            });
        });
    });
}

fn delete_branch(window: &Window) {
    let this = window.clone();
    with_branches(window, move |workspace, _, branches| {
        let here: Vec<model::Branch> = branches
            .into_iter()
            .filter(|b| !b.remote && !b.current)
            .collect();
        if here.is_empty() {
            this.say_briefly("There is no branch to delete but the one checked out.");
            return;
        }
        let parent = this.window.clone();
        gitui::pick(&parent, "Delete a branch", branch_items(&here), move |at| {
            let name = here[at].name.clone();
            let said = this.clone();
            let gone = name.clone();
            gitui::act(
                &this.window,
                &this.engine(),
                "git.branch_delete",
                json!({ "workspace": workspace, "name": name }),
                move |_| said.say_briefly(&format!("Deleted {gone}.")),
            );
        });
    });
}

// MARK: Stashes

fn stash(window: &Window, untracked: bool) {
    let this = window.clone();
    repo(window, move |workspace, _| {
        let asked = Prompt {
            heading: if untracked {
                "Stash Changes and New Files"
            } else {
                "Stash Changes"
            },
            body: "What to call it (nothing typed leaves that to git).",
            text: "",
            go: "Stash",
            empty: true,
        };
        let parent = this.window.clone();
        gitui::prompt(&parent, &asked, move |message| {
            let mut args = json!({ "workspace": workspace, "untracked": untracked });
            if !message.is_empty() {
                args["message"] = json!(message);
            }
            let said = this.clone();
            gitui::act(
                &this.window,
                &this.engine(),
                "git.stash",
                args,
                move |answer| {
                    if answer.get("stashed").and_then(Value::as_bool) == Some(false) {
                        said.say_briefly("Nothing had changed: nothing was stashed.");
                    } else {
                        said.say_briefly("Stashed.");
                    }
                },
            );
        });
    });
}

fn stashed(window: &Window, name: &'static str) {
    let this = window.clone();
    repo(window, move |workspace, _| {
        let engine = this.engine();
        git::ask(
            &engine,
            "git.stashes",
            json!({ "workspace": workspace }),
            move |answer| {
                let all = model::stashes(&answer.unwrap_or(Value::Null));
                if all.is_empty() {
                    this.say_briefly("Nothing is stashed.");
                    return;
                }
                let items = all
                    .iter()
                    .map(|stash| item(&stash.message, stash.detail()))
                    .collect();
                let placeholder = match name {
                    "git.stash_pop" => "Pop a stash",
                    "git.stash_apply" => "Apply a stash",
                    _ => "Drop a stash",
                };
                let parent = this.window.clone();
                gitui::pick(&parent, placeholder, items, move |at| {
                    gitui::act(
                        &this.window,
                        &this.engine(),
                        name,
                        json!({ "workspace": workspace, "index": all[at].index }),
                        |_| {},
                    );
                });
            },
        );
    });
}

// MARK: Remotes

/// Runs a fetch, a pull, or a push, saying in the status line how far it
/// has got, and when it is done.
fn remote(window: &Window, name: &'static str, extra: Value) {
    if window.git_running().get().is_some() {
        window.say_briefly("A fetch, pull, or push is running already: Stop calls it off.");
        return;
    }
    let this = window.clone();
    repo(window, move |workspace, changes| {
        let mut args = extra;
        args["workspace"] = json!(workspace);
        let doing = match name {
            "git.fetch" => "Fetching".to_owned(),
            "git.pull" => "Pulling".to_owned(),
            _ => {
                if changes.head.upstream.is_none() {
                    args["set_upstream"] = json!(true);
                }
                match &changes.head.branch {
                    Some(branch) => format!("Pushing {branch}"),
                    None => "Pushing".to_owned(),
                }
            }
        };
        run_remote(&this, name, args, doing);
    });
}

pub(crate) fn run_remote(window: &Window, name: &'static str, args: Value, doing: String) {
    window.say(&model::progress(&doing, None));
    let (said, answered) = (window.clone(), window.clone());
    let doing_now = doing.clone();
    let again = args.clone();
    let request = git::ask_watching(
        &window.engine(),
        name,
        args,
        move |event| said.say(&model::progress(&doing_now, Some(event))),
        move |answer| {
            let window = answered;
            window.git_running().set(None);
            match answer {
                Ok(answer) => {
                    if let Some((message, detail)) = model::confirm(&answer) {
                        window.say("");
                        let question = adw::AlertDialog::new(Some(&message), Some(&detail));
                        question.add_response("cancel", "Cancel");
                        question.add_response(
                            "go",
                            if name == "git.push" {
                                "Overwrite"
                            } else {
                                "Go Ahead"
                            },
                        );
                        question
                            .set_response_appearance("go", adw::ResponseAppearance::Destructive);
                        question.set_default_response(Some("cancel"));
                        question.set_close_response("cancel");
                        let this = window.clone();
                        question.connect_response(None, move |_, response| {
                            if response == "go" {
                                let mut args = again.clone();
                                args["confirmed"] = json!(true);
                                run_remote(&this, name, args, doing.clone());
                            }
                        });
                        question.present(Some(&window.window));
                        return;
                    }
                    window.say_briefly(match name {
                        "git.fetch" => "Fetched.",
                        "git.pull" => "Pulled.",
                        "git.tag_push" => "Pushed the tag.",
                        "git.submodule_update" => "Updated the submodules.",
                        _ => "Pushed.",
                    });
                }
                Err(error) => {
                    if error.get("code").and_then(Value::as_str) == Some("cancelled") {
                        window.say_briefly(&format!("{doing}: called off."));
                    } else {
                        let reason = model::refusal(&error);
                        window.say_briefly(&format!("{doing}: git refused."));
                        gitui::alert(&window.window, "git refused", &reason);
                    }
                }
            }
        },
    );
    // A request's answer comes later, from git.poll: until then it runs.
    window.git_running().set(request);
}

fn stop(window: &Window) {
    let Some(request) = window.git_running().get() else {
        window.say_briefly("No fetch, pull, or push is running.");
        return;
    };
    if let Err(failure) = window
        .engine()
        .run("git.cancel", json!({ "request": request }))
    {
        log::problem(
            "a fetch, pull, or push could not be called off",
            &failure.message,
        );
    }
}

// MARK: Log, history, blame

fn show_log(window: &Window) {
    let this = window.clone();
    repo(window, move |workspace, changes| {
        let engine = this.engine();
        git::ask(
            &engine,
            "git.log",
            json!({ "workspace": workspace, "count": LOG_COUNT }),
            move |answer| {
                let commits = model::commits(&answer.unwrap_or(Value::Null));
                let now = gitui::now();
                let items = commits
                    .iter()
                    .map(|commit| {
                        let mut detail = format!(
                            "{}  {}  {}",
                            model::short(&commit.id),
                            commit.author,
                            model::day(commit.time, now)
                        );
                        if !commit.refs.is_empty() {
                            detail.push_str(&format!("  ({})", commit.refs.join(", ")));
                        }
                        item(&commit.subject, detail)
                    })
                    .collect();
                let parent = this.window.clone();
                let root = PathBuf::from(changes.root);
                gitui::pick(&parent, "Show a commit", items, move |at| {
                    this.git_view()
                        .show_commit(workspace, root.clone(), commits[at].id.clone());
                });
            },
        );
    });
}

fn history(window: &Window, file: bool) {
    let this = window.clone();
    repo(window, move |workspace, changes| {
        let path = if file {
            match front_file(&this, &changes.root) {
                Some(path) => Some(path),
                None => {
                    this.say_briefly("The file in front is not in the repository.");
                    return;
                }
            }
        } else {
            None
        };
        this.git_view()
            .show_history(workspace, PathBuf::from(changes.root), path);
    });
}

fn reflog(window: &Window) {
    let this = window.clone();
    repo(window, move |workspace, changes| {
        let engine = this.engine();
        git::ask(
            &engine,
            "git.reflog",
            json!({ "workspace": workspace, "count": LOG_COUNT }),
            move |answer| {
                let answer = answer.unwrap_or(Value::Null);
                let entries: Vec<(String, String, String)> = answer
                    .get("entries")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|entry| {
                        let text = |key: &str| {
                            entry
                                .get(key)
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_owned()
                        };
                        (text("commit"), text("name"), text("what"))
                    })
                    .collect();
                let items = entries
                    .iter()
                    .map(|(commit, name, what)| {
                        item(what, format!("{name}  {}", model::short(commit)))
                    })
                    .collect();
                let root = PathBuf::from(changes.root);
                let parent = this.window.clone();
                gitui::pick(&parent, "Where the checkout has been", items, move |at| {
                    this.git_view()
                        .show_commit(workspace, root.clone(), entries[at].0.clone());
                });
            },
        );
    });
}

/// The text of `doc`, a line to an entry.
fn lines_of(window: &Window, doc: u64) -> Vec<String> {
    window
        .engine()
        .run(
            "doc.text",
            json!({ "doc": doc, "start": 0, "end": u64::from(u32::MAX) }),
        )
        .ok()
        .and_then(|text| text.as_str().map(str::to_owned))
        .map(|text| {
            text.split('\n')
                .map(|line| line.trim_end_matches('\r').to_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn blame(window: &Window) {
    let Some(editor) = window.front_editor() else {
        return;
    };
    // Again puts it away.
    if window.git_view().shows_blame_of(editor.doc()) {
        window.git_view().close();
        return;
    }
    let this = window.clone();
    repo(window, move |workspace, changes| {
        let Some(path) = front_file(&this, &changes.root) else {
            this.say_briefly("The file in front is not in the repository.");
            return;
        };
        let doc = editor.doc();
        let (line, _) = editor.caret();
        let weak = this.downgrade();
        let lines = std::rc::Rc::new(move || {
            weak.upgrade()
                .map(|window| lines_of(&window, doc))
                .unwrap_or_default()
        });
        this.git_view().show_blame(
            workspace,
            PathBuf::from(changes.root),
            path,
            doc,
            line,
            lines,
        );
    });
}

fn blame_line(window: &Window) {
    let Some(editor) = window.front_editor() else {
        return;
    };
    let this = window.clone();
    repo(window, move |workspace, changes| {
        let Some(path) = front_file(&this, &changes.root) else {
            this.say_briefly("The file in front is not in the repository.");
            return;
        };
        let (line, _) = editor.caret();
        let engine = this.engine();
        git::ask(
            &engine,
            "git.blame",
            json!({ "workspace": workspace, "path": path, "doc": editor.doc() }),
            move |answer| {
                let runs = model::blame_runs(&answer.unwrap_or(Value::Null));
                let run = runs
                    .iter()
                    .find(|run| line >= run.first && line < run.first + run.count);
                match run {
                    Some(run) => this.say_briefly(&format!(
                        "Line {}: {}",
                        line + 1,
                        run.heading(gitui::now())
                    )),
                    None => this.say_briefly("git has nothing to say of this line."),
                }
            },
        );
    });
}

// MARK: Worktrees

#[derive(Clone, Copy, PartialEq, Eq)]
enum Worktrees {
    Open,
    Remove,
    Lock,
    Unlock,
}

fn open_folder(window: &Window, path: &str) {
    let _ = WidgetExt::activate_action(
        &window.window,
        "app.open-folder-path",
        Some(&path.to_variant()),
    );
}

fn worktrees(window: &Window, doing: Worktrees) {
    let this = window.clone();
    repo(window, move |workspace, _| {
        let engine = this.engine();
        git::ask(
            &engine,
            "git.worktrees",
            json!({ "workspace": workspace }),
            move |answer| {
                let all = model::worktrees(&answer.unwrap_or(Value::Null));
                let listed: Vec<model::Worktree> = all
                    .into_iter()
                    .enumerate()
                    .filter(|(at, tree)| match doing {
                        Worktrees::Open => true,
                        // Not the repository's own, nor this window's.
                        Worktrees::Remove => *at > 0 && !tree.current,
                        Worktrees::Lock => *at > 0 && tree.locked.is_none(),
                        Worktrees::Unlock => tree.locked.is_some(),
                    })
                    .map(|(_, tree)| tree)
                    .collect();
                if listed.is_empty() {
                    this.say_briefly(match doing {
                        Worktrees::Unlock => "No worktree is locked.",
                        _ => "There is no other worktree.",
                    });
                    return;
                }
                let items = listed
                    .iter()
                    .map(|tree| item(tree.title(), tree.detail()))
                    .collect();
                let placeholder = match doing {
                    Worktrees::Open => "Open a worktree",
                    Worktrees::Remove => "Remove a worktree",
                    Worktrees::Lock => "Lock a worktree",
                    Worktrees::Unlock => "Unlock a worktree",
                };
                let parent = this.window.clone();
                gitui::pick(&parent, placeholder, items, move |at| {
                    let path = listed[at].path.clone();
                    let args = json!({ "workspace": workspace, "path": path });
                    match doing {
                        Worktrees::Open => open_folder(&this, &path),
                        Worktrees::Remove => gitui::act(
                            &this.window,
                            &this.engine(),
                            "git.worktree_remove",
                            args,
                            |_| {},
                        ),
                        Worktrees::Unlock => gitui::act(
                            &this.window,
                            &this.engine(),
                            "git.worktree_unlock",
                            args,
                            |_| {},
                        ),
                        Worktrees::Lock => {
                            let asked = Prompt {
                                heading: "Lock Worktree",
                                body: "Why? (Nothing need be said.) A locked worktree is \
                                       neither removed nor forgotten.",
                                text: "",
                                go: "Lock",
                                empty: true,
                            };
                            let this = this.clone();
                            let parent = this.window.clone();
                            gitui::prompt(&parent, &asked, move |reason| {
                                let mut args = args.clone();
                                if !reason.is_empty() {
                                    args["reason"] = json!(reason);
                                }
                                gitui::act(
                                    &this.window,
                                    &this.engine(),
                                    "git.worktree_lock",
                                    args,
                                    |_| {},
                                );
                            });
                        }
                    }
                });
            },
        );
    });
}

fn worktree_new(window: &Window) {
    let this = window.clone();
    with_branches(window, move |workspace, changes, branches| {
        let asked = Prompt {
            heading: "New Worktree",
            body: "A branch to check out in a folder beside the repository's, named for \
                   both. A branch there is not yet is made where the checkout is.",
            text: "",
            go: "Next",
            empty: false,
        };
        let parent = this.window.clone();
        gitui::prompt(&parent, &asked, move |branch| {
            let exists = branches
                .iter()
                .any(|known| !known.remote && known.name == branch);
            let beside = model::worktree_folder(&changes.root, &branch);
            let make = {
                let this = this.clone();
                let branch = branch.clone();
                move |base: Option<String>, path: String| {
                    let mut args = json!({ "workspace": workspace, "path": path });
                    if exists {
                        args["existing"] = json!(branch);
                    } else {
                        args["branch"] = json!(branch);
                        if let Some(base) = base {
                            args["base"] = json!(base);
                        }
                    }
                    let opener = this.clone();
                    gitui::act(
                        &this.window,
                        &this.engine(),
                        "git.worktree_add",
                        args,
                        move |_| open_folder(&opener, &path),
                    );
                }
            };
            let mut items = vec![item(
                format!("Create the worktree for {branch}"),
                beside.clone(),
            )];
            items.push(item(
                if exists {
                    format!("Create the worktree for {branch} somewhere else...")
                } else {
                    format!("Start {branch} elsewhere, or put it somewhere else...")
                },
                "choose where the branch starts and where the folder goes",
            ));
            let others: Vec<model::Branch> = branches
                .iter()
                .filter(|known| !known.current)
                .cloned()
                .collect();
            let window = this.clone();
            gitui::pick(&this.window, "New worktree", items, move |chosen| {
                if chosen == 0 {
                    make(None, beside.clone());
                    return;
                }
                let (window, make, beside, others) =
                    (window.clone(), make.clone(), beside.clone(), others.clone());
                glib::idle_add_local_once(move || {
                    let parent = window.window.clone();
                    let place = move |base: Option<String>| {
                        let (window, make, beside) = (window.clone(), make.clone(), beside.clone());
                        glib::idle_add_local_once(move || {
                            let items = vec![
                                item("Put the folder beside the repository's", beside.clone()),
                                item("Put the folder somewhere else...", "chosen in a panel"),
                            ];
                            let parent = window.window.clone();
                            gitui::pick(&parent, "Where the folder goes", items, move |at| {
                                if at == 0 {
                                    make(base.clone(), beside.clone());
                                    return;
                                }
                                let dialog = gtk::FileDialog::new();
                                dialog.set_title("Where the worktree's folder goes");
                                let (make, base) = (make.clone(), base.clone());
                                dialog.select_folder(
                                    Some(&window.window),
                                    gio::Cancellable::NONE,
                                    move |chosen| {
                                        if let Ok(folder) = chosen
                                            && let Some(path) = folder.path()
                                        {
                                            make(base.clone(), path.to_string_lossy().into_owned());
                                        }
                                    },
                                );
                            });
                        });
                    };
                    if exists {
                        place(None);
                        return;
                    }
                    let mut items = vec![item("Start it where the checkout is", "")];
                    items.extend(branch_items(&others));
                    gitui::pick(&parent, "Where the branch starts", items, move |at| {
                        place(at.checked_sub(1).map(|at| others[at].name.clone()));
                    });
                });
            });
        });
    });
}
