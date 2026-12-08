//! The Git menu's tags, submodules, and Stash Selected Files
//! (docs/keys.md): pickers over what git lists, each choice running one
//! git command, with the engine's question first where it asks one.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::git;
use crate::gitcmds::{repo, run_remote};
use crate::gitui::{self, Prompt, item};
use crate::window::Window;
use drift_shell::git::{self as model, Tag};

/// Asks for the tags, then has the person choose one with `placeholder`
/// over the list; `then` gets the folder and the tag chosen.
fn choose_tag(window: &Window, placeholder: &'static str, then: impl Fn(u64, Tag) + 'static) {
    let this = window.clone();
    repo(window, move |workspace, _| {
        let engine = this.engine();
        git::ask(
            &engine,
            "git.tags",
            json!({ "workspace": workspace }),
            move |answer| {
                let all = match answer {
                    Ok(answer) => model::tags(&answer),
                    Err(error) => {
                        this.say_briefly(&model::refusal(&error));
                        return;
                    }
                };
                if all.is_empty() {
                    this.say_briefly("There are no tags.");
                    return;
                }
                let now = gitui::now();
                let items = all
                    .iter()
                    .map(|tag| item(&tag.name, tag.summary(now)))
                    .collect();
                gitui::pick(&this.window, placeholder, items, move |at| {
                    then(workspace, all[at].clone());
                });
            },
        );
    });
}

/// Show Tags: choosing one says where it is.
pub fn show(window: &Window) {
    let this = window.clone();
    choose_tag(window, "Find a tag", move |_, tag| {
        let says = tag
            .message
            .as_deref()
            .filter(|says| !says.is_empty())
            .map(|says| format!(": {says}"))
            .unwrap_or_default();
        this.say_briefly(&format!(
            "{} is on {}, {}{says}",
            tag.name,
            model::short(&tag.commit),
            model::day(tag.time, gitui::now())
        ));
    });
}

/// New Tag: asks for a name, then whether the tag is to say something
/// (an annotated tag), and makes it at the commit checked out.
pub fn new(window: &Window) {
    let this = window.clone();
    repo(window, move |workspace, changes| {
        let at = changes
            .head
            .branch
            .clone()
            .or_else(|| {
                changes
                    .head
                    .commit
                    .as_deref()
                    .map(|c| model::short(c).to_owned())
            })
            .unwrap_or_else(|| "the checkout".to_owned());
        let asked = Prompt {
            heading: "New Tag",
            body: "Name the new tag. It is made at the commit checked out.",
            text: "",
            go: "Next",
            empty: false,
        };
        let parent = this.window.clone();
        gitui::prompt(&parent, &asked, move |name| {
            let items = vec![
                item(format!("Create the tag {name}"), format!("at {at}")),
                item(
                    format!("Create the tag {name}, with a message"),
                    "say what the tag is of",
                ),
            ];
            let this = this.clone();
            gitui::pick(&this.window.clone(), "Make the tag", items, move |chosen| {
                let make = {
                    let this = this.clone();
                    let name = name.clone();
                    move |message: Option<String>| {
                        let mut args = json!({ "workspace": workspace, "name": name });
                        if let Some(message) = message {
                            args["message"] = json!(message);
                        }
                        let said = this.clone();
                        let name = name.clone();
                        gitui::act(
                            &this.window,
                            &this.engine(),
                            "git.tag_create",
                            args,
                            move |_| {
                                said.say_briefly(&format!("Made the tag {name}."));
                            },
                        );
                    }
                };
                if chosen == 0 {
                    make(None);
                    return;
                }
                let heading = format!("What {name} says");
                let asked = Prompt {
                    heading: &heading,
                    body: "The tag's message, which makes it an annotated tag.",
                    text: "",
                    go: "Create",
                    empty: false,
                };
                gitui::prompt(&this.window, &asked, move |message| make(Some(message)));
            });
        });
    });
}

/// Delete Tag: deletes the tag chosen, here only, once that is agreed to.
pub fn delete(window: &Window) {
    let this = window.clone();
    choose_tag(window, "Delete a tag", move |workspace, tag| {
        let said = this.clone();
        gitui::act(
            &this.window,
            &this.engine(),
            "git.tag_delete",
            json!({ "workspace": workspace, "name": tag.name }),
            move |_| said.say_briefly(&format!("Deleted the tag {}.", tag.name)),
        );
    });
}

/// Check Out Tag: checks out the tag's commit, with no branch checked out.
pub fn check_out(window: &Window) {
    let this = window.clone();
    choose_tag(window, "Check out a tag", move |workspace, tag| {
        let said = this.clone();
        gitui::act(
            &this.window,
            &this.engine(),
            "git.switch",
            json!({ "workspace": workspace, "name": tag.name, "detach": true }),
            move |_| said.say_briefly(&format!("Checked out {}.", tag.name)),
        );
    });
}

/// Push Tag: sends the tag, alone, to the remote the branch follows.
pub fn push(window: &Window) {
    if window.git_running().get().is_some() {
        window.say_briefly("A fetch, pull, or push is running already: Stop calls it off.");
        return;
    }
    let this = window.clone();
    choose_tag(window, "Push a tag", move |workspace, tag| {
        run_remote(
            &this,
            "git.tag_push",
            json!({ "workspace": workspace, "name": tag.name }),
            format!("Pushing the tag {}", tag.name),
        );
    });
}

/// Show Submodules: lists them by path with how each stands; choosing one
/// says so.
pub fn submodules(window: &Window) {
    let this = window.clone();
    repo(window, move |workspace, _| {
        let engine = this.engine();
        git::ask(
            &engine,
            "git.submodules",
            json!({ "workspace": workspace }),
            move |answer| {
                let all = match answer {
                    Ok(answer) => model::submodules(&answer),
                    Err(error) => {
                        this.say_briefly(&model::refusal(&error));
                        return;
                    }
                };
                if all.is_empty() {
                    this.say_briefly("There are no submodules.");
                    return;
                }
                let items = all
                    .iter()
                    .map(|each| item(&each.path, each.summary()))
                    .collect();
                let said = this.clone();
                gitui::pick(&this.window, "Find a submodule", items, move |at| {
                    said.say_briefly(&format!("{}: {}", all[at].path, all[at].summary()));
                });
            },
        );
    });
}

/// Update Submodules: checks out in each the commit recorded for it,
/// cloning those not checked out yet; asks first if one has moved or has
/// changes of its own.
pub fn update_submodules(window: &Window) {
    if window.git_running().get().is_some() {
        window.say_briefly("A fetch, pull, or push is running already: Stop calls it off.");
        return;
    }
    let this = window.clone();
    repo(window, move |workspace, _| {
        run_remote(
            &this,
            "git.submodule_update",
            json!({ "workspace": workspace, "init": true }),
            "Updating submodules".to_owned(),
        );
    });
}

/// Stash Selected Files: lists the files that have changed to pick from;
/// choosing one picks it (or takes it back out) and the list comes back
/// with what would be put away at its top; choosing that asks what to
/// call it, and puts those files away and no others.
pub fn stash_files(window: &Window) {
    pick_files(window, BTreeSet::new());
}

fn pick_files(window: &Window, picked: BTreeSet<String>) {
    let this = window.clone();
    repo(window, move |workspace, changes| {
        let files = model::stashable(&changes);
        if files.is_empty() {
            this.say_briefly("There is nothing to stash.");
            return;
        }
        // What was picked and has since stopped being changed is not.
        let chosen: Vec<(String, bool)> = files
            .iter()
            .filter(|(path, _)| picked.contains(path))
            .cloned()
            .collect();
        let mut items = Vec::new();
        if !chosen.is_empty() {
            let paths: Vec<&str> = chosen.iter().map(|(path, _)| path.as_str()).collect();
            let count = if paths.len() == 1 {
                "1 file".to_owned()
            } else {
                format!("{} files", paths.len())
            };
            items.push(item(
                format!("Stash {count}: {}", paths.join(", ")),
                "and say what to call it",
            ));
        }
        let offset = items.len();
        for (path, new) in &files {
            let detail = if picked.contains(path) {
                "picked"
            } else if *new {
                "new"
            } else {
                "changed"
            };
            items.push(item(path, detail));
        }
        let parent = this.window.clone();
        gitui::pick(&parent, "Pick the files to stash", items, move |at| {
            if at < offset {
                ask_and_stash(&this, workspace, &chosen);
                return;
            }
            let path = files[at - offset].0.clone();
            let mut picked = picked.clone();
            if !picked.remove(&path) {
                picked.insert(path);
            }
            // The list comes back once this one has gone.
            let again = this.clone();
            gtk::glib::idle_add_local_once(move || pick_files(&again, picked));
        });
    });
}

fn ask_and_stash(window: &Window, workspace: u64, chosen: &[(String, bool)]) {
    let paths: Vec<String> = chosen.iter().map(|(path, _)| path.clone()).collect();
    let untracked = chosen.iter().any(|(_, new)| *new);
    let this = window.clone();
    let asked = Prompt {
        heading: "Stash Selected Files",
        body: "What to call it (nothing typed leaves that to git).",
        text: "",
        go: "Stash",
        empty: true,
    };
    gitui::prompt(&window.window, &asked, move |message| {
        let mut args = json!({ "workspace": workspace, "paths": paths, "untracked": untracked });
        if !message.is_empty() {
            args["message"] = json!(message);
        }
        let said = this.clone();
        let done = if paths.len() == 1 {
            format!("Stashed {}.", paths[0])
        } else {
            format!("Stashed {} files.", paths.len())
        };
        gitui::act(
            &this.window,
            &this.engine(),
            "git.stash",
            args,
            move |answer: Value| {
                if answer.get("stashed").and_then(Value::as_bool) == Some(false) {
                    said.say_briefly("There is nothing to stash.");
                } else {
                    said.say_briefly(&done);
                }
            },
        );
    });
}
