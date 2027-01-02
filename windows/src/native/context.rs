//! Right click and the keyboard menu share the native command dispatcher.
//! Popup actions run synchronously after menu tracking, so a cancelled
//! menu on an inactive tab never changes the active document.
use super::*;
use Command::*;
use drift_shell::commands::{alias_matches, context_ids};

fn mapped(id: &str) -> Option<Command> {
    Some(match id {
        "flow.ask_selection" => AskSelection,
        "flow.edit_file" => EditFiles,
        "flow.chat" => Ask,
        "find.use_selection" => UseSelection,
        "find.in_files" => Search,
        "tab.pin" => PinTab,
        "tab.list" => TabList,
        "tab.copy_path" => CopyPath,
        "tab.copy_relative" => CopyRelative,
        "tab.reveal" => ShowInFolder,
        "tab.close_saved" => CloseSaved,
        "tab.close_others" => CloseOthers,
        "tree.open_side" => OpenSide,
        "tree.copy_relative" => CopyTreeRelative,
        "tree.copy_path" => CopySelection,
        "git.file_history" => FileLog,
        "git.history" => History,
        "git.blame_line" => Blame,
        "git.stage_change" => StageChange,
        "git.commit" => Commit,
        "git.changes" => Changes,
        "go.activity" => Activity,
        "go.file" => Files,
        "go.context_menu" => Context,
        "flow.check_rules" => Rules,
        _ => return None,
    })
}

pub(super) fn file_action(cmd: Command) -> bool {
    context_ids("document")
        .chain(context_ids("selection"))
        .any(|id| mapped(id) == Some(cmd))
}

pub(super) fn alias(cmd: Command, query: &str) -> bool {
    drift_shell::commands::desktop()["aliases"]
        .as_object()
        .is_some_and(|a| {
            a.keys()
                .any(|id| mapped(id) == Some(cmd) && alias_matches(id, query))
        })
}

pub(super) fn hint(e: &mut Editor, cmd: Command) -> Option<&'static str> {
    let id = match cmd {
        AskSelection if e.workspace.is_none() || e.selected().unwrap_or_default().is_empty() => {
            "flow.ask_selection"
        }
        UseSelection if e.selected().unwrap_or_default().is_empty() => "find.use_selection",
        EditFiles if e.workspace.is_none() => "flow.edit_file",
        CopyPath | ShowInFolder if e.tab().path.is_none() => "tab.reveal",
        CopyRelative
            if !e
                .tab()
                .path
                .as_ref()
                .is_some_and(|path| e.folders.iter().any(|(_, root)| path.starts_with(root))) =>
        {
            "tab.copy_relative"
        }
        OpenSide if e.marked.len() != 1 || !e.marked.iter().all(|p| p.is_file()) => {
            "tree.open_side"
        }
        CopyTreeRelative | CopySelection if e.marked.is_empty() => "tree.copy_path",
        Commit if !e.options.git || e.workspace.is_none() => "git.commit",
        History if !e.options.git || e.workspace.is_none() => "git.history",
        Blame | FileLog if !e.options.git || e.tab().path.is_none() => "git.file_history",
        _ => return None,
    };
    drift_shell::commands::desktop()["hints"][id].as_str()
}

#[derive(Clone, Copy)]
enum Action {
    Clear,
    Message(usize),
    Run(Command),
    Visit(usize),
    CopyRow(usize),
    Location(usize),
    Hash(usize),
    Rule(usize),
    Repair(usize),
    CopyProposed(usize),
    Example(usize, bool),
    File(usize, bool),
    Patch(Command, usize, Option<usize>),
}

struct Popup(HMENU, Vec<Action>);
impl Drop for Popup {
    fn drop(&mut self) {
        // SAFETY: This owns the popup, which was never attached to a window.
        unsafe {
            let _ = DestroyMenu(self.0);
        }
    }
}
impl Popup {
    fn new() -> Answer<Self> {
        // SAFETY: CreatePopupMenu has no preconditions.
        Ok(Self(
            unsafe { CreatePopupMenu() }.map_err(|e| e.to_string())?,
            vec![],
        ))
    }
    fn add(&mut self, title: &str, action: Action) -> Answer {
        // SAFETY: Win32 copies the title. IDs are one-based, zero cancels.
        unsafe { AppendMenuW(self.0, MF_STRING, self.1.len() + 1, &HSTRING::from(title)) }
            .map_err(|e| e.to_string())?;
        self.1.push(action);
        Ok(())
    }
    fn section(&mut self, cmds: &[Command], pinned: bool) -> Answer {
        if cmds.is_empty() {
            return Ok(());
        }
        if !self.1.is_empty() {
            // SAFETY: The menu is live. A separator has no command.
            unsafe { AppendMenuW(self.0, MF_SEPARATOR, 0, None) }.map_err(|e| e.to_string())?;
        }
        for &cmd in cmds {
            let Some(&(_, _, label, _)) = COMMANDS.iter().find(|c| c.0 == cmd) else {
                continue;
            };
            self.add(
                if cmd == PinTab && pinned {
                    "Unpin Tab"
                } else {
                    label
                },
                Action::Run(cmd),
            )?;
        }
        Ok(())
    }
    fn choose(&self, hwnd: HWND, point: POINT) -> Option<Action> {
        // SAFETY: The owner and this menu stay live during tracking.
        let n = unsafe {
            TrackPopupMenu(
                self.0,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                None,
                hwnd,
                None,
            )
        }
        .0;
        self.1.get((n as usize).checked_sub(1)?).copied()
    }
}

impl Window {
    pub(super) fn show_activity(&mut self) -> Answer {
        let mut popup = Popup::new()?;
        let mut lines: Vec<_> = self.e.work.activity.entries().map(str::to_owned).collect();
        if let Some(job) = &self.e.job {
            lines.insert(0, format!("Running {}", job.name));
        }
        if let Some(panel) = self.assistant.as_ref().filter(|p| p.pending()) {
            lines.insert(0, panel.activity().to_owned());
        }
        for (i, text) in lines.iter().enumerate() {
            let label = text
                .chars()
                .take(110)
                .collect::<String>()
                .replace(['\r', '\n'], " ")
                .replace('&', "&&");
            popup.add(&label, Action::Message(i))?;
        }
        if !lines.is_empty() {
            popup.add("Clear Activity", Action::Clear)?;
        }
        popup.section(&[Changes, Rules, ShowTask], false)?;
        let mut point = POINT { x: 20, y: 80 };
        // SAFETY: the owner window and point live throughout tracking.
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut point);
        }
        match popup.choose(self.hwnd, point) {
            Some(Action::Run(cmd)) => self.command(cmd)?,
            Some(Action::Clear) => {
                self.e.work.activity.clear();
                self.e.notice.clear();
            }
            Some(Action::Message(i)) => {
                clipboard(self.hwnd, Some(&lines[i]))?;
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn close_saved(&mut self, keep: bool) -> Answer {
        let current = self.e.tab().document;
        let docs: Vec<_> = self
            .e
            .tabs
            .iter()
            .filter(|t| {
                !t.dirty
                    && !t.pinned
                    && !t.loading
                    && t.path.is_some()
                    && (!keep || current != t.document)
            })
            .map(|t| t.document)
            .collect();
        for doc in docs {
            if self.e.tabs.len() <= 1 {
                break;
            }
            if let Some(i) = self
                .e
                .tabs
                .iter()
                .position(|t| t.document == doc && !t.dirty)
            {
                self.e.activate(i);
                self.e.close_document()?;
            }
        }
        if let Some(i) = self.e.tabs.iter().position(|t| t.document == current) {
            self.e.activate(i);
        }
        Ok(())
    }

    pub(super) fn context_menu(&mut self, at: Option<POINT>) -> Answer {
        if self.prompt.kind.is_some() || self.e.work.graph.is_some() {
            return Ok(());
        }
        let Some(c) = self.canvas.as_ref() else {
            return Ok(());
        };
        let row = self
            .e
            .work
            .side_focus
            .filter(|_| at.is_none() && c.side > 0.);
        let mut client = if let Some(i) = row {
            let height = if self.e.show_results {
                paint::RESULT
            } else {
                paint::TREE
            };
            POINT {
                x: (20. * c.scale) as i32,
                y: ((paint::BAR + (i.saturating_sub(self.side_top) as f32 + 0.5) * height)
                    * c.scale) as i32,
            }
        } else {
            at.unwrap_or_else(|| c.caret_point(&self.e))
        };
        let mut screen = client;
        // SAFETY: Both POINTs are in this window's current DPI coordinates.
        unsafe {
            if at.is_some() {
                if !ScreenToClient(self.hwnd, &mut client).as_bool() {
                    return Ok(());
                }
            } else if !ClientToScreen(self.hwnd, &mut screen).as_bool() {
                return Ok(());
            }
        }
        let (x, y) = (client.x as f32 / c.scale, client.y as f32 / c.scale);
        let mut popup = Popup::new()?;
        let mut activate = None;
        if (at.is_some() || row.is_some()) && x < c.side {
            if y < paint::BAR {
                popup.section(&[Explorer, Changes, Search], false)?;
            } else if self.e.show_results {
                let i = self.side_top + ((y - paint::BAR) / paint::RESULT) as usize;
                if self.e.can_back_review() {
                    popup.add(
                        if self.e.rows.iter().any(|r| r.proposed.is_some()) {
                            "Back to Findings"
                        } else {
                            "Back to Previous Git View"
                        },
                        Action::Run(ReviewBack),
                    )?;
                }
                let Some(row) = self.e.rows.get(i) else {
                    if self.e.can_back_review() && popup.choose(self.hwnd, screen).is_some() {
                        self.e.back_review();
                    }
                    return Ok(());
                };
                if let Some((cmd, args)) = row.inspect_git() {
                    popup.add(
                        if cmd == "git.show" {
                            "Review Commit"
                        } else {
                            "Review Changes"
                        },
                        Action::Visit(i),
                    )?;
                    if args["commit"].is_string() {
                        popup.add("Copy Commit Hash", Action::Hash(i))?;
                    }
                }
                if let Some(staged) = row.staged {
                    popup.add("Review Changes", Action::File(i, true))?;
                    popup.add(
                        if staged { "Unstage File" } else { "Stage File" },
                        Action::File(i, false),
                    )?;
                }
                if let Some((hunk, line)) = row.patch
                    && let Some((path, _, staged)) = &self.e.work.diff
                    && self.e.repo_path().as_ref() == Ok(path)
                    && !self.e.tab().dirty
                {
                    let cmd = if *staged { UnstageHunk } else { StageHunk };
                    popup.add(
                        if *staged {
                            "Unstage Hunk"
                        } else {
                            "Stage Hunk"
                        },
                        Action::Patch(cmd, hunk, None),
                    )?;
                    if line.is_some() {
                        popup.add(
                            if *staged {
                                "Unstage Line"
                            } else {
                                "Stage Line"
                            },
                            Action::Patch(cmd, hunk, line),
                        )?;
                    }
                    if !staged {
                        popup.add("Discard Hunk...", Action::Patch(DiscardHunk, hunk, None))?;
                    }
                }
                if row.target.is_some() && row.effect.is_none() {
                    popup.add("Open Location", Action::Visit(i))?;
                    popup.add("Copy Location", Action::Location(i))?;
                }
                if row.repair.is_some() {
                    popup.add("Preview Fix and Check", Action::Repair(i))?;
                }
                if row.proposed.is_some() {
                    popup.add("Copy Proposed Line", Action::CopyProposed(i))?;
                }
                if let Some((_, examples)) = &row.finding {
                    popup.add("Copy Rule", Action::Rule(i))?;
                    if examples.iter().any(|s| !s.said.is_empty()) {
                        popup.add("Copy Approved Call", Action::Example(i, false))?;
                    }
                    if examples.iter().any(|s| s.location().is_some()) {
                        popup.add("Open Approved Example", Action::Example(i, true))?;
                    }
                    popup.add("Recheck Rules", Action::Run(Rules))?;
                }
                popup.add("Copy Result", Action::CopyRow(i))?;
            } else {
                let i = self.side_top + ((y - paint::BAR) / paint::TREE) as usize;
                if let Some(node) = self.e.tree.get(i).filter(|n| !n.entry.path.is_empty()) {
                    let path = self.e.folders[node.folder].1.join(&node.entry.path);
                    if !self.e.marked.contains(&path) {
                        self.e.select_tree(i, false, false)?;
                    }
                    let one = self.e.marked.len() == 1;
                    let tree: Vec<_> = context_ids("tree")
                        .filter_map(mapped)
                        .filter(|cmd| *cmd != OpenSide || one && path.is_file())
                        .collect();
                    if path.is_file() {
                        popup.section(&[OpenSelection], false)?;
                    }
                    popup.section(&tree, false)?;
                    if one {
                        popup.section(&[MoveSelection], false)?;
                    }
                    popup.section(&[RecycleSelection], false)?;
                } else {
                    popup.section(&[CreateFile, CreateFolder, Refresh], false)?;
                }
            }
        } else if let Some(frame) = c
            .frame(x, y)
            .filter(|_| at.is_some() && y < c.h - paint::STATUS)
            && y < frame.y0 + paint::BAR
        {
            let Some(&(_, _, i, pane)) = c
                .tabs
                .iter()
                .find(|(a, b, _, p)| *p == frame.id && x >= *a && x < *b)
            else {
                return Ok(());
            };
            let tab = &self.e.tabs[i];
            activate = Some((pane, tab.document));
            let actions: Vec<_> = context_ids("tab").collect();
            for ids in actions.split(|s| s.is_empty()) {
                let group = ids
                    .iter()
                    .filter_map(|s| mapped(s))
                    .filter(|cmd| match cmd {
                        CopyPath | ShowInFolder => tab.path.is_some(),
                        CopyRelative => tab.path.as_ref().is_some_and(|p| {
                            self.e.folders.iter().any(|(_, root)| p.starts_with(root))
                        }),
                        _ => true,
                    })
                    .collect::<Vec<_>>();
                popup.section(&group, tab.pinned)?;
            }
            popup.section(&[Split, MoveTab, Close], false)?;
        } else {
            if at.is_some() {
                if y >= c.h - paint::STATUS || (self.e.tab().preview && x >= c.divider) {
                    return Ok(());
                }
                let Some(f) = c.frame(x, y) else {
                    return Ok(());
                };
                let Some((line, col)) = c.hit(x, y, f.id) else {
                    return Ok(());
                };
                self.e.focus_group(f.id)?;
                let cursors = self.e.action("cursor.list", json!({}))?;
                if !drift_shell::menus::in_selection(&cursors, line, col) {
                    self.e.goto(line, col)?;
                }
            }
            let selected = !self.e.selected()?.is_empty();
            if selected {
                let actions = context_ids("selection")
                    .filter_map(mapped)
                    .filter(|c| self.e.workspace.is_some() || !matches!(c, AskSelection | Search))
                    .collect::<Vec<_>>();
                popup.section(&actions, false)?;
                popup.section(&[Cut, Copy, Paste], false)?;
            } else {
                popup.section(&[Paste, Select], false)?;
            }
            popup.section(&[Definition, Refs, Rename, Actions], false)?;
            if self.e.workspace.is_some() && self.e.tab().path.is_some() {
                let actions = context_ids("document")
                    .filter_map(mapped)
                    .collect::<Vec<_>>();
                popup.section(&actions, false)?;
                popup.section(&[Diff, Blame, Why], false)?;
                if self
                    .e
                    .work
                    .changes
                    .as_ref()
                    .is_some_and(|diff| diff.change_at(self.e.tab().line).is_some())
                {
                    popup.section(&[StageChange, DiscardChange], false)?;
                }
            }
        }
        match popup.choose(self.hwnd, screen) {
            Some(Action::Run(cmd)) => {
                if let Some((pane, doc)) = activate {
                    let Some(i) = self.e.tabs.iter().position(|t| t.document == doc) else {
                        return Ok(());
                    };
                    self.e.focus_group(pane)?;
                    self.e.activate(i);
                }
                self.command(cmd)?;
            }
            Some(Action::Repair(i)) => {
                self.e.preview_repair(i)?;
                self.side_top = 0;
                self.e.work.side_focus = Some(0);
            }
            Some(Action::CopyProposed(i)) => {
                if let Some(text) = self.e.rows.get(i).and_then(|r| r.proposed.as_deref()) {
                    clipboard(self.hwnd, Some(text))?;
                }
            }
            Some(Action::Rule(i)) => {
                if let Some((rule, _)) = self.e.rows.get(i).and_then(|row| row.finding.as_ref()) {
                    clipboard(self.hwnd, Some(rule))?;
                }
            }
            Some(Action::Example(i, open)) => {
                if let Some((_, examples)) = self.e.rows.get(i).and_then(|row| row.finding.as_ref())
                {
                    if open {
                        if let Some((file, at)) = examples.iter().find_map(|s| s.location()) {
                            self.e.jump(&self.e.root.join(file), at, 0)?;
                        }
                    } else if let Some(sample) = examples.iter().find(|s| !s.said.is_empty()) {
                        clipboard(self.hwnd, Some(&sample.said))?;
                    }
                }
            }
            Some(Action::Hash(i)) => {
                if let Some((_, args)) = self.e.rows.get(i).and_then(|r| r.inspect_git())
                    && let Some(hash) = args["commit"].as_str()
                {
                    clipboard(self.hwnd, Some(hash))?;
                }
            }
            Some(Action::File(i, review)) => {
                let Some(row) = self.e.rows.get(i) else {
                    return Ok(());
                };
                let (Some((file, _, _)), Some(staged)) = (&row.target, row.staged) else {
                    return Ok(());
                };
                let path = file
                    .strip_prefix(self.e.repo_root()?)
                    .map_err(|_| "Refresh Changes first.")?
                    .to_str()
                    .ok_or("Invalid file name")?
                    .replace('\\', "/");
                if review {
                    if file.is_file() {
                        self.e.open(&file.clone())?;
                    }
                    self.e
                        .git("git.diff", json!({"path":path,"staged":staged}))?;
                } else {
                    let (name, verb) = if staged {
                        ("git.unstage", "Unstage")
                    } else {
                        ("git.stage", "Stage")
                    };
                    if self.confirm(&format!("{verb} {path} on disk?")) {
                        self.e.git(name, json!({"paths":[path]}))?;
                    }
                }
            }
            Some(Action::Patch(cmd, hunk, line)) => {
                let mut numbers = (hunk + 1).to_string();
                if let Some(i) = line {
                    numbers.push_str(&format!(" {}", i + 1));
                }
                self.repository(cmd, &numbers)?;
            }
            Some(Action::Visit(i)) => self.visit_row(i)?,
            Some(act @ (Action::Location(i) | Action::CopyRow(i))) => {
                if let Some(row) = self.e.rows.get(i) {
                    let text = if matches!(act, Action::Location(_))
                        && let Some((path, line, col)) = &row.target
                    {
                        format!("{}:{}:{}", path.display(), line + 1, col + 1)
                    } else {
                        format!("{}  {}", row.label, row.detail)
                    };
                    clipboard(self.hwnd, Some(&text))?;
                }
            }
            Some(Action::Clear | Action::Message(_)) | None => {}
        }
        Ok(())
    }
}
#[test]
fn all_context_targets_have_native_actions() {
    for target in ["tree", "tab", "selection", "document"] {
        for id in context_ids(target).filter(|id| !id.is_empty()) {
            assert!(mapped(id).is_some(), "{id}");
        }
    }
}
