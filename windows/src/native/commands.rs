use super::*;
use drift_shell::features::FieldKind;
use drift_shell::panes::Direction;

// The menu, keyboard dispatcher and fuzzy picker share a command list.
macro_rules! commands {
    ($( $group:literal => [$( $id:ident, $title:literal, $key:literal; )*] )*) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq)]
        pub enum Command { $($( $id, )*)* }
        pub const COMMANDS:&[(Command,&str,&str,&str)]=&[$($( (Command::$id,$group,$title,$key), )*)*];
    };
}
commands! {
    "File" => [
        OpenSide,"Open to Side",""; CopyTreeRelative,"Copy Relative Paths","";
        PinTab,"Pin Tab",""; TabList,"Show Open Tabs…",""; CloseOthers,"Close Other Saved Tabs",""; CloseSaved,"Close Saved Tabs","";
        Recent,"Open Recent…","Ctrl+R";
        AddFolder,"Add Folder to Window…",""; RemoveFolder,"Remove Active Folder…",""; CloseFolders,"Close Folders…","";
        MoveSelection,"Rename or Move Explorer Item…",""; RecycleSelection,"Recycle Explorer Selection…","";
        CopySelection,"Copy Selected Paths",""; OpenSelection,"Open Selected Files","";
        MoveLeft,"Move Tab Left",""; MoveRight,"Move Tab Right","";
        Recycle,"Move File to Recycle Bin…",""; Duplicate,"Duplicate File",""; NewWindow,"New Window","Ctrl+Shift+N"; MoveTab,"Move Tab to New Window","";
        CreateFile,"New File in Project…",""; CreateFolder,"New Folder in Project…",""; MoveFile,"Rename or Move File…","";
        CopyPath,"Copy File Path",""; CopyRelative,"Copy Relative Path",""; ShowInFolder,"Show in File Explorer","";
        New,"New File","Ctrl+N"; Open,"Open File…","Ctrl+O"; Folder,"Open Folder…","Ctrl+Shift+O";
        Save,"Save","Ctrl+S"; SaveAs,"Save As…","Ctrl+Shift+S"; SaveAll,"Save All","";
        Settings,"Settings…","Ctrl+,"; Keys,"Keyboard Shortcuts…","Ctrl+Alt+K";
        Recovery,"Toggle Crash Recovery…",""; Recover,"Recover Unsaved Documents","";
        ExportPrefs,"Export Windows Preferences…",""; ImportPrefs,"Import Windows Preferences…","";
        Reload,"Revert to Saved",""; Close,"Close Tab","Ctrl+W"; Quit,"Exit","Alt+F4";
    ]
    "Edit" => [
        Undo,"Undo","Ctrl+Z"; Redo,"Redo","Ctrl+Y"; Cut,"Cut","Ctrl+X"; Copy,"Copy","Ctrl+C";
        Paste,"Paste","Ctrl+V"; Select,"Select All","Ctrl+A"; Occurrence,"Select Next Occurrence","Ctrl+D";
        Above,"Add Cursor Above","Ctrl+Alt+Up"; Below,"Add Cursor Below","Ctrl+Alt+Down";
        Expand,"Expand Selection","Shift+Alt+Right"; Shrink,"Shrink Selection","Shift+Alt+Left";
        Comment,"Toggle Line Comment","Ctrl+/"; Indent,"Indent","Ctrl+]"; Outdent,"Outdent","Ctrl+[";
    ]
    "Search" => [
        Find,"Find…","Ctrl+F"; NextMatch,"Find Next","F3"; PrevMatch,"Find Previous","Shift+F3";
        UseSelection,"Use Selection for Find","Ctrl+F3"; Within,"Toggle Find in Selection","Alt+L";
        ReplaceOne,"Replace Next…",""; Replace,"Replace All in File…","Ctrl+H"; Regex,"Toggle Regular Expressions","";
        Case,"Toggle Match Case",""; Search,"Find in Folder…","Ctrl+Shift+F";
        Whole,"Toggle Whole Words",""; Include,"Include File Patterns…",""; Exclude,"Exclude File Patterns…","";
        FolderReplace,"Preview Replace in Folder…","Ctrl+Shift+H"; ApplyReplace,"Apply Folder Replacements…","";
        UndoReplace,"Undo Folder Replacement…","";
        Pin,"Highlight Selection","Ctrl+K"; Unpin,"Clear Highlight","";
    ]
    "Go" => [
        Activity,"Show Activity","";
        Context,"Show Context Menu","Shift+F10"; FocusSidebar,"Focus Sidebar","Ctrl+F6";
        Palette,"Command Palette…","Ctrl+Shift+P"; Files,"Go to File…","Ctrl+P"; Go,"Go to Line…","Ctrl+G";
        Outline,"Document Outline","Ctrl+Shift+L"; Symbols,"Go to Symbol…","Ctrl+T";
        Match,"Go to Matching Bracket","Ctrl+Shift+["; NextTab,"Next Tab","Ctrl+Tab";
        PrevTab,"Previous Tab","Ctrl+Shift+Tab"; Back,"Go Back","Alt+Left"; ReviewBack,"Back to Previous Git View","Alt+Up"; Forward,"Go Forward","Alt+Right";
        Bookmark,"Toggle Bookmark","Ctrl+F2"; Bookmarks,"Bookmarks","Ctrl+Shift+F2";
    ]
    "View" => [
        Sidebar,"Toggle Sidebar","Ctrl+B"; Explorer,"Explorer","Ctrl+Shift+E"; Refresh,"Refresh Folder","F5";
        Wrap,"Toggle Word Wrap","Alt+Z"; Font,"Font Family…",""; LineHeight,"Line Height…",""; Cursor,"Cursor Shape…","";
        PadX,"Horizontal Padding…",""; PadY,"Vertical Padding…","";
        GitToggle,"Enable or Disable Git","";
        Theme,"Color Theme…",""; ZoomIn,"Zoom In","Ctrl+="; ZoomOut,"Zoom Out","Ctrl+-"; ZoomReset,"Reset Zoom","Ctrl+0";
        Split,"Split Editor Right","Ctrl+\\"; SwitchPane,"Focus Next Pane","F6";
        PairRight,"Show Another Tab on Right…",""; PairDown,"Show Another Tab Below…","";
        SplitLeft,"Split Editor Left",""; SplitUp,"Split Editor Up","";
        JoinPane,"Close Pane and Keep Tabs",""; MergePanes,"Merge All Panes","";
        FocusLeft,"Focus Pane Left",""; SendLeft,"Move Tab to Pane Left","";
        FocusRight,"Focus Pane Right",""; SendRight,"Move Tab to Pane Right","";
        FocusUp,"Focus Pane Up",""; SendUp,"Move Tab to Pane Up","";
        FocusDown,"Focus Pane Down",""; SendDown,"Move Tab to Pane Down","";
        SplitDown,"Split Editor Down","Ctrl+Alt+\\"; FirstPane,"Focus First Pane",""; LastPane,"Focus Last Pane","";
        ShrinkPane,"Move Divider Left or Up",""; GrowPane,"Move Divider Right or Down","";
        Equalize,"Equalize Panes",""; ZoomPane,"Toggle Pane Zoom","Shift+F6";
        Preview,"Toggle Markdown Preview","Ctrl+Shift+V";
        Fold,"Toggle Fold","Ctrl+Shift+]"; FoldAll,"Fold All",""; Unfold,"Unfold All","";
    ]
    "Code" => [
        Language,"Set Document Language…",""; Server,"Start Language Server for File",""; Definition,"Go to Definition","F12";
        Refs,"Find References","Shift+F12"; Hover,"Show Hover","Ctrl+F1";
        Complete,"Show Completions","Ctrl+Space"; Signature,"Signature Help","Ctrl+Shift+Space";
        Implementations,"Go to Implementation","Ctrl+F12"; Types,"Go to Type Definition","";
        Calls,"Call Hierarchy",""; Format,"Format Document","Shift+Alt+F"; Rename,"Rename Symbol…","F2";
        Actions,"Code Actions","Ctrl+."; LanguageToggle,"Enable or Disable Language Servers","";
        GetServers,"Get Missing Language Servers",""; StopServers,"Stop Language Servers",""; RestartServers,"Restart Language Servers","";
        Servers,"Show Language Servers",""; NextProblem,"Next Problem","F8"; PrevProblem,"Previous Problem","Shift+F8";
        Problems,"Problems","Ctrl+Shift+M";
        RunTask,"Run Project Task…","Ctrl+Shift+B"; ShowTask,"Show Task Output",""; StopTask,"Stop Project Task","";
        Installed,"Installed Features",""; FeatureToggle,"Toggle Installed Features…",""; RestartFeatures,"Restart Features",""; Features,"Feature Commands and Panels…","";
        TaskLine,"Send Line to Current Task…","Ctrl+Shift+J"; TaskEof,"Close Current Task Input","";
    ]
    "Flow" => [
        Flow,"Trace Call Paths","Ctrl+Shift+T";
        Point,"Inspect Function Capabilities",""; Why,"Explain Capabilities at Caret",""; Sanction,"Make Inspected Function a Standard Way…","";
        TraceFrom,"Trace Changes Since Revision…",""; TraceSince,"Trace Changes Since HEAD",""; Reaches,"What Reaches This Function?",""; Goes,"Where Can This Function Go?","";
        NextStep,"Next Path Step","Alt+F8"; PreviousStep,"Previous Path Step","Shift+Alt+F8";
        FlowGraph,"Show Possible Calls",""; Origin,"Find Path Origin","";
        Fine,"Mark Path Fine…",""; Fix,"Mark Path to Fix…",""; ClearReview,"Clear Path Review","";
        FindWays,"Find the Ways",""; AdoptWay,"Adopt a Way…",""; Exceptions,"Review Rule Exceptions…","";
        Console,"Flow Console…","Ctrl+Shift+Alt+C";
        FlowSettings,"Configure Rules and Scan Limits…","";
        GateStatus,"Commit Check and Seal Status",""; Sign,"Review and Sign Project Rules…","";
        GateInstall,"Install Commit Check…",""; GateRemove,"Remove Commit Check…","";
        Catalog,"What Flow Looks For",""; FlowConfig,"Project Rules and Reviews","";
        DefinitionSource,"Mark This Definition as Source…",""; DefinitionSink,"Mark This Definition as Sink…","";
        MarkCheck,"Mark as a Check…",""; RemoveMark,"Remove a Project Rule…","";
        Source,"Mark Source…",""; Sink,"Mark Sink…","";
        Markdown,"Export Flow as Markdown…",""; Sarif,"Export Flow as SARIF…","";
        Capabilities,"Explore Capabilities",""; Rules,"Check Architecture Rules","Ctrl+Shift+R"; Cancel,"Cancel Analysis","";
    ]
    "Assistant" => [
        Ask,"Ask Drift…","Ctrl+Shift+I"; AskSelection,"Ask About Selection…","Ctrl+Alt+I";
        Plan,"Plan Changes…",""; EditFiles,"Edit Open Files…",""; AgentTabs,"Agent for Open Files…","";
        Agent,"Project Agent…","Ctrl+Shift+A"; UndoTask,"Undo Agent Task…","";
        RuleAdvice,"Explore Rule Proposals…",""; Chats,"Chat History…",""; ApiKey,"Save API Key…","";
    ]
    "Git" => [
        NextChange,"Next Change","Alt+F5"; PrevChange,"Previous Change","Shift+Alt+F5";
        StageChange,"Stage Reviewed Change at Caret…",""; DiscardChange,"Discard Reviewed Change at Caret…","";
        Amend,"Amend Last Commit…",""; ForceLease,"Push with Lease…",""; GitStop,"Stop Git Request","";
        Changes,"Source Control","Ctrl+Shift+G"; Diff,"Show File Changes",""; Stage,"Stage File","";
        Unstage,"Unstage File",""; Commit,"Commit Staged Changes…",""; History,"Commit History","";
        StagedDiff,"Show Staged Changes",""; StageAll,"Stage All…",""; UnstageAll,"Unstage All…","";
        StageHunk,"Stage Hunk or Lines…",""; UnstageHunk,"Unstage Hunk or Lines…","";
        DiscardHunk,"Discard Hunk or Lines…",""; Discard,"Discard File Changes…","";
        Blame,"Blame",""; FileLog,"File History",""; LineHistory,"Selection History",""; Reflog,"Reflog","";
        Fetch,"Fetch…",""; Pull,"Pull…",""; Push,"Push…",""; Publish,"Publish Branch…","";
        Conflicts,"File Conflicts",""; Ours,"Resolve File Using Ours…",""; Theirs,"Resolve File Using Theirs…","";
    ]
    "Repository" => [
        Branches,"Branches",""; CreateBranch,"New Branch…",""; Switch,"Switch Branch…","";
        RenameBranch,"Rename Branch…",""; DeleteBranch,"Delete Branch…","";
        StashAll,"Stash Including Untracked…",""; StashFile,"Stash Current File…",""; CheckoutTag,"Check Out Tag…","";
        Stashes,"Stashes",""; Stash,"Stash Changes…",""; ApplyStash,"Apply Stash…","";
        PopStash,"Pop Stash…",""; DropStash,"Delete Stash…","";
        Tags,"Tags",""; Tag,"New Tag…",""; DeleteTag,"Delete Tag…",""; PushTag,"Push Tag…","";
        Worktrees,"Worktrees",""; AddTree,"Add Worktree…",""; RemoveTree,"Remove Worktree…","";
        LockTree,"Lock Worktree…",""; UnlockTree,"Unlock Worktree…",""; PruneTrees,"Prune Worktrees…","";
        Submodules,"Submodules",""; UpdateModules,"Update Submodules…","";
    ]
    "Help" => [About,"About Drift","";]
}

pub fn menu(keys: &[String]) -> windows::core::Result<HMENU> {
    unsafe {
        let menu = CreateMenu()?;
        let mut last = "";
        let mut popup = HMENU::default();
        for (i, (_, group, title, _)) in COMMANDS.iter().enumerate() {
            let key = &keys[i];
            if last != *group {
                popup = CreatePopupMenu()?;
                AppendMenuW(menu, MF_POPUP, popup.0 as usize, &HSTRING::from(*group))?;
                last = group;
            }
            AppendMenuW(
                popup,
                MF_STRING,
                i + 1,
                &HSTRING::from(format!("{title}\t{key}")),
            )?;
        }
        Ok(menu)
    }
}

#[derive(Default)]
pub struct Prompt {
    // Hold stable ids while the palette is open, even if a feature restarts.
    features: Vec<(String, bool)>,
    feature_options: Vec<FeatureSetting>,
    feature_option: Option<FeatureSetting>,
    field: Option<EditField>,
    preference: Option<&'static drift_shell::settings::Field>,
    pub kind: Option<Command>,
    pub text: String,
    pub choices: Vec<(String, String, usize)>,
    pub selected: usize,
    pub replace: Option<String>,
    pub select_all: bool,
}
impl Prompt {
    pub fn title(&self) -> &str {
        use Command::*;
        if let Some(edit) = &self.field {
            return &edit.field.label;
        }
        if self.preference.is_some() || self.feature_option.is_some() {
            return self.replace.as_deref().unwrap_or("Settings");
        }
        match self.kind {
            Some(Console) if self.replace.is_some() => self.replace.as_deref().unwrap(),
            Some(TaskLine) => {
                "Task input · Enter sends · Ctrl+D ends input · Ctrl+C stops · Esc returns to editor"
            }
            Some(Keys) if self.replace.is_some() => {
                "Press the new shortcut · Backspace clears · Delete restores the default"
            }
            Some(CreateFile | CreateFolder | MoveFile) => {
                "Project-relative path · Use an existing parent folder"
            }
            Some(Fine | Fix) => "Add a review note (optional)",
            Some(MarkCheck) => "Function name and check kind separated by a space",
            Some(Source | Sink | DefinitionSource | DefinitionSink) => "Function name to mark",
            Some(PadX | PadY) => "Editor padding · 0 to 200",
            Some(LineHeight) => "Additional line spacing · -50 to 300 percent",
            Some(Palette) => "Run a command",
            Some(TabList) => "Search open tabs",
            Some(Files) => "Go to file",
            Some(Symbols) => "Workspace symbols",
            Some(Find) => "Find in document",
            Some(Replace | ReplaceOne) if self.replace.is_none() => "Find text to replace",
            Some(ReplaceOne) => "Replace next match with",
            Some(Replace) => "Replace all matches with",
            Some(Search) => "Search project",
            Some(Go) => "Go to line  ·  line:column",
            Some(Amend) => "Amend commit message · Leave empty to keep it",
            Some(Sanction) => "Capability name for the inspected function",
            Some(Commit) => "Commit staged changes",
            Some(FolderReplace) if self.replace.is_none() => "Find text in folder",
            Some(FolderReplace) => "Preview replacing matches with",
            Some(Include | Exclude) => "Comma-separated patterns · Leave blank to clear",
            Some(StageHunk | UnstageHunk | DiscardHunk) => {
                "Hunk number, optionally followed by line numbers"
            }
            Some(ApplyStash | PopStash | DropStash) => "Stash index · 0 is the latest",
            Some(RenameBranch) => "Current branch name and new name separated by a space",
            Some(AddTree | RemoveTree | LockTree | UnlockTree) => "Absolute worktree folder path",
            Some(Theme) => "Color theme",
            Some(Language) => "Document language",
            Some(c) => COMMANDS
                .iter()
                .find(|entry| entry.0 == c)
                .map_or("", |entry| entry.2),
            None => "",
        }
    }
}

impl Window {
    pub(super) fn visit_row(&mut self, index: usize) -> Answer {
        let Some(channel) = self.controller.as_mut() else {
            return self.e.visit(index);
        };
        let Some(len) = channel.local.form_len(&self.e) else {
            return self.e.visit(index);
        };
        if index > len {
            return Ok(());
        }
        if index == len {
            return channel.local.send_form(&mut self.e);
        }
        let edit = channel.local.form_field(&self.e, index)?;
        let value = edit.field.value.as_str().unwrap_or_default();
        match edit.field.kind {
            FieldKind::Check => {
                channel
                    .local
                    .fill(&mut self.e, &edit, json!(edit.field.value != true))
            }
            FieldKind::Choice | FieldKind::Text => {
                let selected = edit
                    .field
                    .options
                    .iter()
                    .position(|v| v == value)
                    .unwrap_or_default();
                self.prompt = Prompt {
                    kind: Some(Command::Features),
                    text: if edit.field.kind == FieldKind::Text {
                        value.into()
                    } else {
                        String::new()
                    },
                    field: Some(edit),
                    select_all: true,
                    ..Default::default()
                };
                self.choices()?;
                self.prompt.selected = selected;
                Ok(())
            }
        }
    }
    fn ask(&mut self, cmd: Command) -> Answer {
        use Command::*;
        let text = if cmd == Sanction {
            let offer = self
                .e
                .work
                .pointed
                .as_ref()
                .ok_or("Inspect a function's capabilities first.")?
                .offer();
            offer.fit.map_or(offer.name, |fit| fit.name)
        } else if cmd == MoveSelection {
            self.e.selected_name()?
        } else if cmd == MoveFile {
            crate::assistant::current(&self.e)?
        } else if cmd == Font {
            self.e.options.family.clone()
        } else if cmd == PadX {
            self.e.options.padding_x.to_string()
        } else if cmd == PadY {
            self.e.options.padding_y.to_string()
        } else if cmd == LineHeight {
            self.e.options.line_height.to_string()
        } else if cmd == Include {
            self.e.work.include.clone()
        } else if cmd == Exclude {
            self.e.work.exclude.clone()
        } else if matches!(cmd, Find | Replace | ReplaceOne | Search | FolderReplace) {
            let selection = self.e.selected()?;
            if selection.is_empty() || selection.contains('\n') {
                self.e.find.clone()
            } else {
                selection
            }
        } else {
            String::new()
        };
        self.prompt = Prompt {
            kind: Some(cmd),
            text,
            select_all: true,
            ..Default::default()
        };
        self.choices()
    }
    pub fn choices(&mut self) -> Answer {
        let p = &mut self.prompt;
        p.selected = 0;
        p.choices.clear();
        p.features.clear();
        p.feature_options.clear();
        match p.kind {
            Some(Command::PairRight | Command::PairDown | Command::TabList) => {
                for i in ranked(&p.text, self.e.tabs.iter().map(|t| t.name.as_str())) {
                    if i == self.e.current && p.kind != Some(Command::TabList) {
                        continue;
                    }
                    let tab = &self.e.tabs[i];
                    p.choices.push((
                        format!(
                            "{}{}{}",
                            if tab.pinned { "◆ " } else { "" },
                            tab.name,
                            if tab.dirty { " •" } else { "" }
                        ),
                        tab.path
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default(),
                        i,
                    ));
                }
            }
            Some(Command::Recent) => {
                for i in ranked(&p.text, self.recent.iter().map(|item| item.title.as_str())) {
                    let item = &self.recent[i];
                    p.choices.push((item.title.clone(), item.detail.clone(), i));
                }
            }
            Some(Command::Features) if p.field.is_some() => {
                let field = &p.field.as_ref().unwrap().field;
                for i in ranked(&p.text, field.options.iter().map(String::as_str)) {
                    p.choices.push((field.options[i].clone(), String::new(), i));
                }
            }
            Some(Command::Features) => {
                if let Some(channel) = self.controller.as_ref() {
                    let features = &channel.local.server.features;
                    for cmd in features.commands() {
                        if !ranked(&p.text, [cmd.title.as_str()]).is_empty() {
                            p.choices.push((cmd.title, cmd.id, 0));
                        }
                    }
                    for panel in features.panels() {
                        if !ranked(&p.text, [panel.title.as_str()]).is_empty() {
                            p.choices.push((panel.title, panel.id, 1));
                        }
                    }
                }
            }
            Some(Command::Console) if p.replace.is_none() => {
                if let Some(console) = &self.rules {
                    for i in ranked(&p.text, console.actions.iter().map(|a| a.0.as_str())) {
                        let (label, detail, _) = &console.actions[i];
                        p.choices.push((label.clone(), detail.clone(), i));
                    }
                }
            }
            Some(Command::FlowSettings) => {
                for i in ranked(&p.text, self.flow_choices.1.iter().map(|v| v.0.as_str())) {
                    p.choices
                        .push((self.flow_choices.1[i].0.clone(), "Project rules".into(), i));
                }
            }
            Some(Command::RemoveMark) => {
                for i in ranked(&p.text, self.marks.1.iter().map(|item| item.name.as_str())) {
                    let mark = &self.marks.1[i];
                    p.choices.push((
                        mark.name.clone(),
                        format!("{} · {}", mark.rule.what, mark.rule.detail()),
                        i,
                    ));
                }
            }
            Some(cmd @ (Command::ShowTask | Command::StopTask)) => {
                let choices = self.e.task_choices(cmd == Command::StopTask);
                for i in ranked(&p.text, choices.iter().map(|c| c.0.as_str())) {
                    p.choices.push(choices[i].clone());
                }
            }
            Some(Command::RunTask) => {
                for i in ranked(&p.text, self.tasks.iter().map(|task| task.name.as_str())) {
                    let task = &self.tasks[i];
                    p.choices.push((task.name.clone(), task.detail(), i));
                }
            }
            Some(Command::Cursor) => {
                for (i, (_, name)) in drift_shell::settings::Cursor::ALL.iter().enumerate() {
                    if name.contains(&p.text) {
                        p.choices.push((name.to_string(), String::new(), i));
                    }
                }
            }
            Some(Command::Settings) => {
                use drift_shell::settings::FieldKind as Kind;
                if let Some(f) = &p.feature_option {
                    if f.base.is_boolean() {
                        for (i, (label, value)) in
                            [("On", "true"), ("Off", "false")].into_iter().enumerate()
                        {
                            if !ranked(&p.text, [label]).is_empty() {
                                p.choices.push((label.into(), value.into(), i));
                            }
                        }
                    } else {
                        p.choices.push(("Apply value".into(), p.text.clone(), 0));
                    }
                    p.choices.push((
                        "Restore default".into(),
                        FeatureSetting::text(&f.base),
                        usize::MAX,
                    ));
                } else if let Some(f) = p.preference {
                    let values: Vec<(String, String)> = match f.kind {
                        Kind::Toggle => {
                            vec![("On".into(), "true".into()), ("Off".into(), "false".into())]
                        }
                        Kind::Theme => self
                            .e
                            .options
                            .themes
                            .iter()
                            .map(|t| (t.name.clone(), t.name.clone()))
                            .collect(),
                        Kind::Choice(list) => list
                            .iter()
                            .map(|(value, name)| (name.to_string(), value.to_string()))
                            .collect(),
                        _ => vec![],
                    };
                    for i in ranked(&p.text, values.iter().map(|v| v.0.as_str())) {
                        p.choices
                            .push((values[i].0.clone(), values[i].1.clone(), i));
                    }
                    if values.is_empty() {
                        p.choices.push(("Apply value".into(), p.text.clone(), 0));
                    }
                    p.choices.push((
                        "Restore default".into(),
                        drift_shell::settings::named(f.setting)
                            .map_or(String::new(), |s| s.standard.into()),
                        usize::MAX,
                    ));
                } else {
                    let mut all = vec![];
                    for (i, f) in catalog().enumerate() {
                        let group = f.setting.split('.').next().unwrap_or_default();
                        let title = if f.setting == "control.socket" {
                            "Local control and features"
                        } else if f.setting == "appearance.background_opacity" {
                            "Window opacity"
                        } else {
                            f.title
                        };
                        all.push((
                            format!("{group} · {title}"),
                            self.e.preference_text(f.setting),
                            COMMANDS.len() + i,
                        ));
                    }
                    if self.e.options.features
                        && let Some(channel) = &self.controller
                    {
                        let offset = COMMANDS.len() + catalog().count();
                        p.feature_options = channel.local.settings.clone();
                        for (i, f) in p.feature_options.iter().enumerate() {
                            all.push((
                                format!("Feature · {}", f.name),
                                FeatureSetting::text(&f.value),
                                offset + i,
                            ));
                        }
                    }
                    for cmd in [
                        Command::Installed,
                        Command::FeatureToggle,
                        Command::Recovery,
                        Command::ExportPrefs,
                        Command::ImportPrefs,
                        Command::Ask,
                        Command::ApiKey,
                        Command::Keys,
                    ] {
                        if let Some(i) = COMMANDS.iter().position(|entry| entry.0 == cmd) {
                            let detail = if cmd == Command::FeatureToggle {
                                if self.e.options.features { "On" } else { "Off" }
                            } else if cmd == Command::Recovery {
                                if self.e.options.recovery { "On" } else { "Off" }
                            } else {
                                ""
                            };
                            all.push((COMMANDS[i].2.to_string(), detail.to_string(), i));
                        }
                    }
                    for i in ranked(&p.text, all.iter().map(|item| item.0.as_str())) {
                        p.choices.push(all[i].clone());
                    }
                }
            }
            Some(Command::Palette | Command::Keys) => {
                let mut all: Vec<_> = COMMANDS
                    .iter()
                    .enumerate()
                    .map(|(i, &(_, group, label, _))| {
                        (label.to_string(), group.to_string(), self.keys[i].clone())
                    })
                    .collect();
                if let Some(channel) = &self.controller {
                    let features = &channel.local.server.features;
                    for cmd in features.commands() {
                        let key = self
                            .e
                            .options
                            .keys
                            .get(&format!("feature.{}", cmd.id))
                            .cloned()
                            .unwrap_or_default();
                        all.push((cmd.title, format!("Feature · {}", cmd.feature), key));
                        p.features.push((cmd.id, false));
                    }
                    if p.kind == Some(Command::Palette) {
                        for panel in features.panels() {
                            all.push((
                                format!("Show {}", panel.title),
                                format!("Panel · {}", panel.feature),
                                String::new(),
                            ));
                            p.features.push((panel.id, true));
                        }
                    }
                }
                let mut hits = ranked(&p.text, all.iter().map(|c| c.0.as_str()));
                if !p.text.is_empty() {
                    for (i, (cmd, ..)) in COMMANDS.iter().enumerate() {
                        if super::context::alias(*cmd, &p.text) && !hits.contains(&i) {
                            hits.push(i);
                        }
                    }
                }
                for i in hits {
                    if p.kind == Some(Command::Palette)
                        && let Some(cmd) = COMMANDS.get(i)
                        && let Some(reason) = super::context::hint(&mut self.e, cmd.0)
                    {
                        if !p.text.is_empty() {
                            p.choices.push((all[i].0.clone(), reason.into(), i));
                        }
                        continue;
                    }
                    let (label, group, key) = &all[i];
                    if p.kind == Some(Command::Palette)
                        && self.e.show_results
                        && self.e.work.empty_index_visible
                        && COMMANDS.get(i).is_some_and(|c| c.0 == Command::Commit)
                    {
                        p.choices
                            .push((label.clone(), "Nothing staged · Open Changes".into(), i));
                        continue;
                    }
                    let detail = if p.kind == Some(Command::Palette)
                        && COMMANDS
                            .get(i)
                            .is_some_and(|c| super::context::file_action(c.0))
                    {
                        format!("{}  {}", self.e.tab().name, key)
                    } else {
                        key.clone()
                    };
                    p.choices
                        .push((format!("{group}   /   {label}"), detail, i));
                }
            }
            Some(Command::Language) => {
                let data = self.e.run("syntax.languages", json!({}))?;
                let mut languages = vec![("Detect from file", "")];
                for lang in data["languages"].as_array().into_iter().flatten() {
                    if let (Some(title), Some(name)) =
                        (lang["title"].as_str(), lang["name"].as_str())
                    {
                        languages.push((title, name));
                    }
                }
                for i in ranked(&p.text, languages.iter().map(|l| l.0)) {
                    p.choices
                        .push((languages[i].0.into(), languages[i].1.into(), i));
                }
            }
            Some(Command::Theme) => {
                let list = &self.e.options.themes;
                for i in ranked(&p.text, list.iter().map(|t| t.name.as_str())) {
                    p.choices.push((list[i].name.clone(), String::new(), i));
                }
            }
            Some(cmd @ (Command::Files | Command::Symbols)) => {
                self.e.find_files(&p.text, cmd == Command::Symbols)?;
                p.choices = self
                    .e
                    .rows
                    .iter()
                    .enumerate()
                    .map(|(i, r)| (r.label.clone(), r.detail.clone(), i))
                    .collect()
            }
            _ => {}
        }
        Ok(())
    }
    pub fn submit(&mut self) -> Answer {
        use Command::*;
        let p = std::mem::take(&mut self.prompt);
        let cmd = p.kind.unwrap();
        let chosen = p.choices.get(p.selected);
        let s = p.text;
        match cmd {
            PadX | PadY => {
                let n = s
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n <= 200)
                    .ok_or("Enter a padding value from 0 to 200.")?;
                if cmd == PadX {
                    self.e.setting("appearance.padding_x", json!(n))?;
                    self.e.options.padding_x = n;
                } else {
                    self.e.setting("appearance.padding_y", json!(n))?;
                    self.e.options.padding_y = n;
                }
                self.canvas = None;
            }
            TabList => {
                if let Some((_, _, index)) = chosen {
                    self.e.activate(*index);
                }
            }
            PairRight | PairDown => {
                if let Some((_, _, index)) = chosen {
                    self.e.pair(*index, cmd == PairDown)?;
                }
            }
            Recent => {
                if let Some((_, _, index)) = chosen {
                    let item = &self.recent[*index];
                    let path = PathBuf::from(&item.path);
                    if item.folder {
                        self.e.add_folder(&path)?;
                    } else {
                        self.e.open(&path)?;
                    }
                }
            }
            RemoveMark => {
                if let Some((_, _, index)) = chosen {
                    let mark = &self.marks.1[*index];
                    if self.confirm(&format!(
                        "Remove the {} rule {} from this project?",
                        mark.rule.what, mark.rule.name
                    )) {
                        self.e.remove_mark(mark, &self.marks.0)?;
                    }
                }
            }
            DefinitionSource | DefinitionSink | MarkCheck => {
                let (name, what, kind) = if cmd == MarkCheck {
                    let (name, kind) = s
                        .trim()
                        .split_once(' ')
                        .ok_or("Enter a function and a check kind.")?;
                    (name, "mark", Some(kind.trim()))
                } else {
                    (
                        s.trim(),
                        if cmd == DefinitionSource {
                            "source"
                        } else {
                            "sink"
                        },
                        None,
                    )
                };
                if self.confirm(&format!(
                    "Add {name} as a {what} to the Flow rules in {}?",
                    self.e.root.display()
                )) {
                    self.e.mark_here(name, what, kind)?;
                }
            }
            Features if p.field.is_some() => {
                let field = p.field.unwrap();
                let value = if field.field.kind == FieldKind::Choice {
                    json!(&chosen.ok_or("Choose a listed option.")?.0)
                } else {
                    json!(s)
                };
                self.controller
                    .as_mut()
                    .ok_or("Feature disconnected.")?
                    .local
                    .fill(&mut self.e, &field, value)?;
            }
            Features => {
                if let Some(channel) = self.controller.as_mut()
                    && let Some((_, id, kind)) = chosen
                {
                    if *kind == 0 {
                        channel.local.server.invoke(id);
                    } else {
                        channel.local.show(&mut self.e, id);
                    }
                }
            }
            Console => {
                let index = chosen.map(|row| row.2);
                self.console_action(index, p.replace.as_deref(), &s)?;
            }
            FlowSettings => {
                if let Some((name, _, i)) = chosen
                    && self.confirm(&format!(
                        "Change the project rules in {}?\n\n{name}",
                        self.e.root.display()
                    ))
                {
                    self.e
                        .flow_change(&self.flow_choices.0, &self.flow_choices.1[*i].1)?;
                }
            }
            TaskLine => {
                self.e.task_input(Some(&s))?;
                self.ask(TaskLine)?;
            }
            ShowTask | StopTask => {
                if let Some((label, _, index)) = chosen {
                    self.e.choose_task(*index)?;
                    if cmd == StopTask
                        && self.confirm(&format!("Stop this task and its subprocesses?\n\n{label}"))
                    {
                        self.e.stop_task();
                    }
                }
            }
            RunTask => {
                if let Some((_, _, index)) = chosen {
                    let task = &self.tasks[*index];
                    if self.confirm(&format!("Run this command with your account's permissions? Only approve a trusted project.\n\n{}\n\n{}",self.e.root.join(&task.folder).display(),task.command)){
                        self.e.start_task(task)?;
                    }
                }
            }
            Fine | Fix => {
                let verdict = if cmd == Fine { "fine" } else { "fix" };
                if self.confirm(&format!(
                    "Record this path as {verdict}?\n\n{}\n{s}",
                    self.e.review_title()?
                )) {
                    self.e.review_flow(Some(verdict), &s, false)?;
                }
            }
            Source | Sink => {
                let what = if cmd == Source { "source" } else { "sink" };
                if self.confirm(&format!(
                    "Mark calls to {} as a {what} in this project's Flow rules?",
                    s.trim()
                )) {
                    self.e.mark_flow(s.trim(), what)?;
                }
            }
            Keys => {
                if let Some((title, _, index)) = chosen {
                    self.prompt = Prompt {
                        kind: Some(Keys),
                        text: title.clone(),
                        replace: Some(if let Some(cmd) = COMMANDS.get(*index) {
                            format!("{:?}", cmd.0)
                        } else {
                            format!("feature.{}", p.features[*index - COMMANDS.len()].0)
                        }),
                        ..Default::default()
                    };
                }
            }
            CreateFile | CreateFolder => self.e.create_item(s.trim(), cmd == CreateFolder)?,
            MoveSelection => self.e.move_selected(s.trim())?,
            MoveFile => self.e.rename_item(s.trim())?,
            Font => {
                self.e.setting("appearance.font_family", json!(s.trim()))?;
                self.e.options.family = s.trim().to_string();
                self.canvas = None;
            }
            LineHeight => {
                let number = s
                    .parse::<i32>()
                    .ok()
                    .filter(|n| (-50..=300).contains(n))
                    .ok_or("Enter a number from -50 to 300.")?;
                self.e.setting("appearance.line_height", json!(number))?;
                self.e.options.line_height = number;
                self.canvas = None;
            }
            Cursor => {
                if let Some((name, _, _)) = chosen {
                    self.e.setting("appearance.cursor", json!(name))?;
                    self.e.options.cursor = name.clone();
                    self.canvas = None;
                }
            }
            Settings => {
                use drift_shell::settings::FieldKind as Kind;
                if let Some(f) = p.feature_option {
                    let (_, value, which) = chosen.ok_or("Choose a value.")?;
                    let reset = *which == usize::MAX;
                    if reset && !s.is_empty() && p.selected == 0 {
                        return Err("No matching choice.".into());
                    }
                    let channel = self.controller.as_ref().ok_or("Feature disconnected.")?;
                    channel.local.configure_feature(
                        &mut self.e,
                        &f,
                        (!reset).then_some(value.as_str()),
                    )?;
                    self.e.notice = format!("Updated {}", f.name);
                } else if let Some(f) = p.preference {
                    let (_, value, which) = chosen.ok_or("Choose a setting value.")?;
                    let reset = *which == usize::MAX;
                    if reset && !s.is_empty() && p.selected == 0 {
                        return Err("No matching choice.".into());
                    }
                    if f.setting.starts_with("ai.") && !self.confirm("Changing the provider or active local port resets current chat drafts across windows. Continue?"){return Ok(());}
                    if f.setting=="control.socket" && (value=="true" || reset) && !self.confirm("Enable authenticated local connections and installed features for this user?"){return Ok(());}
                    if let Err(err) = self
                        .e
                        .set_preference(f.setting, (!reset).then_some(value.as_str()))
                    {
                        self.prompt = Prompt {
                            kind: Some(Settings),
                            preference: Some(f),
                            text: s,
                            replace: p.replace,
                            select_all: true,
                            ..Default::default()
                        };
                        self.choices()?;
                        return Err(err);
                    }
                    self.apply_preferences()?;
                    self.e.notice = format!("{} · {}", f.title, self.e.preference_text(f.setting));
                } else if let Some((_, _, i)) = chosen {
                    if *i < COMMANDS.len() {
                        return self.command(COMMANDS[*i].0);
                    }
                    let offset = COMMANDS.len() + catalog().count();
                    if *i >= offset {
                        let f = p
                            .feature_options
                            .get(*i - offset)
                            .ok_or("Feature settings changed.")?
                            .clone();
                        let kind = if f.base.is_array() {
                            "JSON list"
                        } else if f.base.is_number() {
                            "Number"
                        } else if f.base.is_boolean() {
                            "Choose a value"
                        } else {
                            "Text"
                        };
                        self.prompt = Prompt {
                            kind: Some(Settings),
                            text: if f.base.is_boolean() {
                                String::new()
                            } else {
                                FeatureSetting::text(&f.value)
                            },
                            select_all: true,
                            replace: Some(format!("{} · {kind}", f.name)),
                            feature_option: Some(f),
                            ..Default::default()
                        };
                        return self.choices();
                    }
                    let f = catalog()
                        .nth(*i - COMMANDS.len())
                        .ok_or("Unknown preference.")?;
                    let current = self.e.preference_text(f.setting);
                    let hint = match f.kind {
                        Kind::Number { min, max, .. } => format!("{min} to {max}"),
                        Kind::Color => "Use #RRGGBB or leave blank".into(),
                        _ => format!("Current · {current}"),
                    };
                    let text = if matches!(f.kind, Kind::Number { .. } | Kind::Font | Kind::Color) {
                        current.clone()
                    } else {
                        String::new()
                    };
                    self.prompt = Prompt {
                        kind: Some(Settings),
                        preference: Some(f),
                        text,
                        select_all: true,
                        replace: Some(format!("{} · {hint}", f.title)),
                        ..Default::default()
                    };
                    self.choices()?;
                    self.prompt.selected = self
                        .prompt
                        .choices
                        .iter()
                        .position(|(_, v, _)| v == &current)
                        .unwrap_or_default();
                }
            }
            Palette => {
                if let Some((_, _, i)) = chosen {
                    if let Some(cmd) = COMMANDS.get(*i) {
                        if let Some(reason) = super::context::hint(&mut self.e, cmd.0) {
                            return Err(reason.into());
                        }
                        if cmd.0 == Command::Commit
                            && self.e.show_results
                            && self.e.work.empty_index_visible
                        {
                            self.e.notice =
                                "Nothing staged. Right-click a changed file to stage it.".into();
                            return self.command(Command::Changes);
                        }
                        return self.command(cmd.0);
                    }
                    let (id, panel) = &p.features[*i - COMMANDS.len()];
                    let channel = self.controller.as_mut().ok_or("Feature disconnected.")?;
                    if *panel {
                        channel
                            .local
                            .server
                            .features
                            .panel(id)
                            .ok_or("Feature panel closed.")?;
                        channel.local.show(&mut self.e, id);
                    } else if !channel.local.server.invoke(id) {
                        return Err("Feature command disconnected.".into());
                    }
                }
            }
            Language => {
                if let Some((_, name, _)) = chosen {
                    self.e
                        .change_language((!name.is_empty()).then_some(name.as_str()))?;
                }
            }
            Theme => {
                if let Some((name, _, i)) = chosen {
                    self.e.theme = self.e.options.themes[*i].colors.clone();
                    let key = if self.e.options.light {
                        "appearance.theme_light"
                    } else {
                        "appearance.theme_dark"
                    };
                    self.e.set_preference(key, Some(name))?;
                }
            }
            Files | Symbols => {
                if let Some((_, _, i)) = chosen {
                    self.e.visit(*i)?;
                }
            }
            Find => {
                self.e.find = s;
                self.e.find_next(false)?;
            }
            Go => {
                let mut pair = s.split(':');
                let line = pair
                    .next()
                    .and_then(|n| n.parse::<u64>().ok())
                    .ok_or("Enter a line number")?;
                let col = pair.next().and_then(|n| n.parse::<u64>().ok()).unwrap_or(1);
                self.e.goto(line.saturating_sub(1), col.saturating_sub(1))?;
            }
            Search => self.e.search(&s)?,
            Include => self.e.work.include = s,
            Exclude => self.e.work.exclude = s,
            FolderReplace => {
                if let Some(pattern) = p.replace {
                    self.e.preview_replace(&pattern, &s)?;
                } else if !s.is_empty() {
                    self.prompt = Prompt {
                        kind: Some(FolderReplace),
                        replace: Some(s),
                        ..Default::default()
                    };
                }
            }
            Rename if !s.trim().is_empty() => {
                if self.server_consent("Request a rename from this project’s language server?") {
                    self.e.language_args("lsp.rename", json!({"name":s}))?;
                }
            }
            TraceFrom if !s.trim().is_empty() => {
                self.e.analyze_since(s.trim())?;
            }
            Sanction if !s.trim().is_empty() => {
                let pointed = self
                    .e
                    .work
                    .pointed
                    .as_ref()
                    .ok_or("Inspect capabilities first.")?;
                if self.confirm(&format!(
                    "Change this project's Flow rules to make {} a standard way for {}?",
                    pointed.function.place,
                    s.trim()
                )) {
                    self.e.sanction(s.trim())?;
                }
            }
            Amend => {
                if self.confirm(
                    "Replace the last commit with the staged changes? This rewrites local history.",
                ) {
                    self.e
                        .git("git.commit", json!({"message":s,"amend":true}))?;
                }
            }
            StashFile | StashAll | CheckoutTag | StageHunk | UnstageHunk | DiscardHunk
            | CreateBranch | Switch | RenameBranch | DeleteBranch | Stash | ApplyStash
            | PopStash | DropStash | Tag | DeleteTag | PushTag | AddTree | RemoveTree
            | LockTree | UnlockTree => self.repository(cmd, &s)?,
            Replace | ReplaceOne => {
                if let Some(pattern) = p.replace {
                    if cmd == ReplaceOne
                        || self.confirm(&format!(
                            "Replace all matches of “{pattern}” in {}?",
                            if self.e.tab().within {
                                "the selection"
                            } else {
                                &self.e.tab().name
                            }
                        ))
                    {
                        self.e.replace_in_doc(&pattern, &s, cmd == Replace)?;
                    }
                } else if !s.is_empty() {
                    self.prompt = Prompt {
                        kind: Some(cmd),
                        replace: Some(s),
                        ..Default::default()
                    };
                }
            }
            Commit
                if !s.trim().is_empty()
                    && self.confirm(&format!("Commit the staged changes?\n\n{s}")) =>
            {
                self.e.git("git.commit", json!({"message":s}))?;
            }
            _ => {}
        }
        Ok(())
    }
    fn server_consent(&self, action: &str) -> bool {
        let detail = if self.e.options.get_servers {
            " If missing, Drift may download and run a pinned server and its dependencies in your local application data folder."
        } else {
            ""
        };
        self.confirm(&format!(
            "{action}{detail} Only continue if you trust this project and its tools."
        ))
    }
    pub fn command(&mut self, c: Command) -> Answer {
        use Command::*;
        // Zoom is a presentation change. Leave any prompt, graph, sidebar
        // selection and scroll position in place while the canvas reflows.
        if matches!(c, ZoomIn | ZoomOut | ZoomReset) {
            self.e.size = match c {
                ZoomIn => self.e.size + 1.,
                ZoomOut => self.e.size - 1.,
                _ => 14.,
            }
            .clamp(6., 72.);
            self.e
                .setting("appearance.font_size", json!(self.e.size as u32))?;
            return Ok(());
        }
        if c == Activity {
            return self.show_activity();
        }
        if c == Context {
            return self.context_menu(None);
        }
        self.prompt = Prompt::default();
        self.e.work.graph = None;
        self.e.notice.clear();
        if c == FocusSidebar {
            self.e.sidebar = true;
            if self.e.work.side_focus.take().is_none() {
                self.e.move_sidebar(&mut self.side_top, 1, 0);
                self.e.notice = if self.e.work.side_focus.is_some() {
                    "Sidebar   ·   Arrows to move   ·   Enter to open   ·   Shift+F10 for actions   ·   Esc to return".into()
                } else {
                    "Sidebar is empty.".into()
                };
            }
            return Ok(());
        }
        self.e.work.side_focus = None;
        self.side_top = 0;
        let simple = match c {
            Undo => "edit.undo",
            Redo => "edit.redo",
            Select => "cursor.select_all",
            Occurrence => "cursor.select_next_occurrence",
            Expand => "selection.expand",
            Shrink => "selection.shrink",
            Comment => "edit.toggle_comment",
            Indent => "edit.indent",
            Outdent => "edit.outdent",
            Match => "cursor.matching_bracket",
            FoldAll => "fold.all",
            Unfold => "fold.none",
            _ => "",
        };
        if !simple.is_empty() {
            self.e.action(simple, json!({}))?;
            return Ok(());
        }
        match c {
            New => self.e.blank()?,
            PadX|PadY=>self.ask(c)?,
            Recover=>self.recover()?,
            Recovery=>{
                let enabled=!self.e.options.recovery;
                let message=if enabled{"Keep unsaved text in a private folder on this PC for crash recovery? This includes edited files and untitled documents. Copies are updated every 15 seconds and removed on normal exit."}else{"Turn off crash recovery and remove recovery copies for this window?"};
                if self.confirm(message){
                    if enabled{
                        let path=crate::session::path().ok_or("Missing local data folder.")?;
                        self.recovery.checkpoint(&path,&mut self.e)?;
                    }else{
                        self.recovery.clear()?;
                    }
                    self.e.setting("windows.recovery",json!(enabled))?;
                    self.e.options.recovery=enabled;
                    self.e.notice=format!("Crash recovery · {}",if enabled{"On"}else{"Off"});
                }
            }
            ImportPrefs=>{
                if let Some(path)=file_dialog(self.hwnd,Open)?{
                    if !path.metadata().is_ok_and(|m|m.is_file()&&m.len()<1024*1024){
                        return Err("Choose a Windows preferences file under 1 MiB.".into());
                    }
                    let data=std::fs::read_to_string(path).map_err(|e|e.to_string())?;
                    if self.confirm("Merge appearance, editor settings and keyboard shortcuts into your Windows preferences?"){
                        self.e.restore_preferences(&data)?;
                        self.apply_preferences()?;
                    }
                }
            }
            Recent=>{self.recent=self.e.recent();self.ask(c)?;}
            DefinitionSource|DefinitionSink|MarkCheck=>self.ask(c)?,
            RemoveMark=>{self.marks=self.e.user_marks()?;self.ask(c)?;}
            CreateFolder|CreateFile|MoveFile|Settings|Keys|Cursor|Font|LineHeight=>self.ask(c)?,
            Wrap=>{
                let wrap=!self.e.options.wrap;
                self.e.setting("editor.soft_wrap",json!(wrap))?;
                self.e.options.wrap=wrap;self.e.reveal();
                self.e.notice=format!("Word wrap · {}",if wrap{"On"}else{"Off"});
            }
            GitToggle=>{
                let enabled=!self.e.options.git;self.e.setting("git.enabled",json!(enabled))?;
                self.e.options.git=enabled;
                self.e.notice=format!("Git · {}",if enabled{"On"}else{"Off"});
            }
            Context|FocusSidebar|Activity=>return Ok(()),
            TabList=>self.ask(c)?,
            PinTab=>self.e.active().pinned = !self.e.tab().pinned,
            CloseSaved|CloseOthers=>self.close_saved(c==CloseOthers)?,
            CopyTreeRelative=>{
                let paths=self.e.marked.iter().filter_map(|p|self.e.folders.iter().find_map(|(_,root)|p.strip_prefix(root).ok()))
                    .map(|p|p.display().to_string()).collect::<Vec<_>>();
                if paths.is_empty(){return Err("Select files or folders in Explorer first.".into());}
                clipboard(self.hwnd,Some(&paths.join("\n")))?;
            }
            OpenSide=>{
                let path=self.e.marked.iter().next().filter(|p|self.e.marked.len()==1 && p.is_file()).ok_or("Choose one file in Explorer.")?.clone();
                self.e.divide(Direction::Right)?;
                self.e.open(&path)?;
            }
            CopyPath|CopyRelative=>{
                let path=if c==CopyRelative{crate::assistant::current(&self.e)?}else{self.e.tab().path.as_ref().ok_or("Save the file first.")?.display().to_string()};
                clipboard(self.hwnd,Some(&path))?;
            }
            ShowInFolder=>{
                let path=self.e.tab().path.as_ref().ok_or("Save the file first.")?;
                let parent=path.parent().ok_or("Missing folder.")?;
                unsafe{
                    if ShellExecuteW(Some(self.hwnd),w!("open"),&HSTRING::from(parent.as_os_str()),None,None,SW_SHOWNORMAL).0 as usize<=32{
                        return Err("Cannot open the folder.".into());
                    }
                }
            }
            NewWindow|MoveTab=>{
                let path=if c==MoveTab{
                    if self.e.tab().dirty{return Err("Save this document before moving it.".into());}
                    Some(self.e.tab().path.as_ref().ok_or("Save the file first.")?)
                }else{None};
                let exe=std::env::current_exe().map_err(|e|e.to_string())?;
                let args=path.map_or_else(||"--new-window".to_string(),|p|format!("--new-window \"{}\"",p.display()));
                // SAFETY: the executable comes from this process. The optional
                // argument is a file path and is never passed to a shell.
                if unsafe{ShellExecuteW(Some(self.hwnd),w!("open"),&HSTRING::from(exe.as_os_str()),&HSTRING::from(args),None,SW_SHOWNORMAL)}.0 as usize<=32{
                    return Err("Could not open a new window.".into());
                }
                if c==MoveTab{self.e.close()?;}
            }
            MoveSelection=>self.ask(c)?,
            OpenSelection=>{
                for path in self.e.marked.clone(){
                    if path.is_file(){self.e.open(&path)?;}
                }
            }
            CopySelection=>{
                if self.e.marked.is_empty(){return Err("Select files or folders in Explorer first.".into());}
                let text=self.e.marked.iter().map(|p|p.display().to_string()).collect::<Vec<_>>().join("\n");
                clipboard(self.hwnd,Some(&text))?;
            }
            RecycleSelection=>{
                let selected=self.e.selected_for_recycle()?;
                let labels=selected.iter().map(|p|p.display().to_string()).collect::<Vec<_>>().join("\n");
                if self.confirm(&format!("Move {} selected items, including all folder contents, to the Recycle Bin and close affected tabs?\n\n{labels}",selected.len())){
                    if selected!=self.e.selected_for_recycle()?{return Err("Selection changed. Review it again.".into());}
                    for path in selected{
                        if !system::recycle(self.hwnd,&path).map_err(|e|e.to_string())?{break;}
                        while let Some(index)=self.e.tabs.iter().position(|t|t.path.as_ref().is_some_and(|p|p.starts_with(&path))){
                            self.e.activate(index);self.e.close()?;
                        }
                        self.e.refresh()?;
                    }
                }
            }
            Recycle=>{
                let path=self.e.recyclable()?;
                if self.confirm(&format!("Move this file to the Recycle Bin and close all its views?\n\n{}",path.display())){
                    if path!=self.e.recyclable()?{return Err("File changed. Review it again.".into());}
                    if system::recycle(self.hwnd,&path).map_err(|e|e.to_string())?{
                        self.e.close_document()?;
                        self.e.refresh()?;
                    }
                }
            }
            Duplicate=>self.e.duplicate()?,
            AddFolder=>{if let Some(path)=file_dialog(self.hwnd,Folder)?{self.e.add_folder(&path)?;}}
            RemoveFolder|CloseFolders=>{
                let name=if c==RemoveFolder{self.e.root.display().to_string()}else{"all folders".into()};
                if self.e.workspace.is_some()&&self.confirm(&format!("Close {name}? Open documents will stay in their tabs.")){
                    self.e.remove_folder()?;
                    while c==CloseFolders&&self.e.workspace.is_some(){self.e.remove_folder()?;}
                }
            }
            Open | Folder => {
                if c==Folder&&self.e.folders.len()>1&&!self.confirm("Replace all folders in this window? Open documents will stay in their tabs."){return Ok(());}
                if let Some(path) = file_dialog(self.hwnd, c)? {
                    self.e.open(&path)?
                }
            }
            Save | SaveAs => {
                Self::save(self.hwnd,&mut self.e,c == SaveAs)?;
            }
            SaveAll => {
                let hwnd=self.hwnd;
                self.e.with_selections(|e| {
                    for i in 0..e.tabs.len() {
                        if e.tabs[i].dirty {
                            e.activate(i);
                            if !Self::save(hwnd,e,false)? {break;}
                        }
                    }
                    Ok(())
                })?;
            }
            Reload => {
                if !self.e.tab().dirty || self.confirm("Discard unsaved changes and reload this file?") {
                    self.e.action("doc.reload", json!({}))?;
                }
            }
            Close => {
                if self.e.repeated() || Self::can_close(self.hwnd,&mut self.e)? {
                    self.e.close()?;
                }
            }
            Quit => self.quit()?,
            Cut | Copy => {
                let text = self.e.selected()?;
                if !text.is_empty() {
                    clipboard(self.hwnd, Some(&text))?;
                    if c == Cut {
                        self.e.action("edit.delete", json!({"what":"backward"}))?;
                    }
                }
            }
            Paste => {
                let text = clipboard(self.hwnd, None)?.replace("\r\n", "\n");
                self.e.action("edit.paste", json!({"text":text}))?;
            }
            Above | Below => {
                self.e.action("cursor.add_vertically", json!({"direction":if c==Above{-1}else{1}}))?;
            }
            Within=>self.e.scope_find()?,
            UseSelection=>{
                let text=self.e.selected()?;
                if text.is_empty(){return Err("Select something to find.".into());}
                self.e.find=text;self.e.find_next(false)?;
            }
            ReplaceOne=>self.ask(c)?,
            NextMatch | PrevMatch => self.e.find_next(c == PrevMatch)?,
            Regex => {
                self.e.regex = !self.e.regex;
                self.e.notice = format!("Regular expressions · {}", self.e.regex);
            }
            Case => {
                self.e.case_sensitive = !self.e.case_sensitive;
                self.e.notice = format!("Match case · {}", self.e.case_sensitive);
            }
            Palette | Find | Replace | Search | Commit | Theme | Language | Files | Symbols | Go => self.ask(c)?,
            Pin => {
                let text = self.e.selected()?;
                if text.is_empty() {
                    return Err("Select text to highlight".into());
                }
                self.e.run("highlight.set", json!({"slot":0,"pattern":text}))?;
            }
            Unpin => {
                self.e.run("highlight.clear", json!({"slot":0}))?;
            }
            NextTab|PrevTab=>self.e.cycle_tab(c==PrevTab),
            Outline => self.e.outline()?,
            PairRight|PairDown=>{
                if self.e.tabs.len()<2{return Err("Open a second document first.".into());}
                self.ask(c)?;
            }
            SplitLeft=>self.e.divide(Direction::Left)?,
            FocusLeft=>self.e.neighbor(Direction::Left)?,
            SendLeft=>self.e.transfer(Direction::Left)?,
            Split=>self.e.divide(Direction::Right)?,
            FocusRight=>self.e.neighbor(Direction::Right)?,
            SendRight=>self.e.transfer(Direction::Right)?,
            SplitUp=>self.e.divide(Direction::Up)?,
            FocusUp=>self.e.neighbor(Direction::Up)?,
            SendUp=>self.e.transfer(Direction::Up)?,
            SplitDown=>self.e.divide(Direction::Down)?,
            FocusDown=>self.e.neighbor(Direction::Down)?,
            SendDown=>self.e.transfer(Direction::Down)?,
            JoinPane=>self.e.join_group()?,
            MergePanes=>self.e.merge_panes()?,
            ShrinkPane|GrowPane|Equalize=>self.e.adjust(match c{ShrinkPane=>-5,GrowPane=>5,_=>0}),
            ZoomPane=>self.e.zoom_pane()?,
            FirstPane|LastPane=>{let ids=self.e.pane_ids();self.e.focus_group(ids[if c==LastPane{ids.len()-1}else{0}])?;}
            SwitchPane=>self.e.cycle_pane()?,
            Preview => self.e.preview()?,
            Sidebar => self.e.sidebar = !self.e.sidebar,
            ReviewBack => {
                if !self.e.back_review() { return Err("Open a commit or patch from History first.".into()); }
            }
            Explorer => {
                self.e.sidebar = true;
                self.e.show_results = false;
                self.e.cancel();
            }
            Refresh => self.e.refresh()?,
            Fold => {
                self.e.action("fold.toggle", json!({"line":self.e.tab().line}))?;
            }
            Back|Forward=>self.e.navigate(c==Forward)?,
            Bookmark|Bookmarks=>self.e.bookmark(c==Bookmarks)?,
            Whole=>{self.e.work.whole = !self.e.work.whole;self.e.notice=format!("Whole words · {}",self.e.work.whole);}
            ApplyReplace=>{if self.confirm(&self.e.replace_question()?){self.e.apply_replace()?;}}
            UndoReplace=>{if self.confirm("Undo the most recent folder replacement?"){self.e.undo_replace()?;}}
            FolderReplace|Include|Exclude|Rename|StageHunk|UnstageHunk|DiscardHunk|CreateBranch|Switch|RenameBranch|
            DeleteBranch|Stash|ApplyStash|PopStash|DropStash|Tag|DeleteTag|PushTag|AddTree|RemoveTree|LockTree|UnlockTree=>self.ask(c)?,
            StagedDiff|StageAll|UnstageAll|Discard|Blame|FileLog|LineHistory|Reflog|Fetch|Pull|Push|Publish|Conflicts|Ours|Theirs|
            Stashes|Tags|PruneTrees|Submodules|UpdateModules=>self.repository(c,"")?,
            Point|Why=>self.e.inspect_capability(c==Why)?,
            TraceFrom|Sanction|Amend|StashAll|StashFile|CheckoutTag=>self.ask(c)?,
            Servers=>self.e.servers()?,
            NextProblem|PrevProblem=>self.e.problem(c==PrevProblem)?,
            NextChange|PrevChange=>self.e.change(c==PrevChange)?,
            StageChange|DiscardChange=>{
                if self.e.tab().dirty{return Err("Save the file and show its changes first.".into());}
                let diff=self.e.work.changes.as_ref().ok_or("Show File Changes first.")?;
                let (hunk,lines)=diff.change_at(self.e.tab().line).ok_or("No change here in the reviewed diff.")?;
                let numbers=std::iter::once(hunk).chain(lines).map(|i|(i+1).to_string()).collect::<Vec<_>>().join(" ");
                self.repository(if c==StageChange{StageHunk}else{DiscardHunk},&numbers)?;
            }
            GitStop=>{if self.e.job.as_ref().is_some_and(|j|j.name.starts_with("git.")){self.e.cancel();}}
            ForceLease=>self.repository(c,"")?,
            GetServers=>{
                let enabled=!self.e.options.get_servers;
                self.e.setting("languages.get_servers",json!(enabled))?;
                self.e.options.get_servers=enabled;
                if !enabled {self.e.supply=None;}
                self.e.notice=format!("Get missing language servers · {}",if enabled{"On"}else{"Off"});
            }
            LanguageToggle=>{
                let enabled=!self.e.language_servers;
                self.e.setting("languages.servers",json!(enabled))?;
                self.e.language_servers=enabled;
                if !enabled{self.e.supply=None;self.e.run("lsp.stop",json!({}))?;}
                self.e.notice=format!("Language servers · {}",if enabled{"On"}else{"Off"});
            }
            StopServers|RestartServers=>{
                if c==StopServers {self.e.supply=None;}
                if c==StopServers||self.confirm("Restart language servers for trusted projects?"){
                    self.e.run(if c==StopServers{"lsp.stop"}else{"lsp.restart"},json!({}))?;
                }
            }
            Server | Definition | Refs | Hover | Types|Implementations|Complete|Signature|Calls|Format|Actions => {
                if !self.server_consent("Start the configured language server?") {
                    return Ok(());
                }
                self.e.language(match c {
                    Definition => "lsp.definition",
                    Refs => "lsp.references",
                    Hover => "lsp.hover",
                    Types=>"lsp.type_definition",Implementations=>"lsp.implementation",Complete=>"lsp.completion",
                    Signature=>"lsp.signature_help",Calls=>"lsp.call_hierarchy",Format=>"lsp.format",Actions=>"lsp.code_actions",
                    _ => "lsp.open",
                })?;
            }
            MoveLeft=>self.e.shift_tab(true)?,
            MoveRight=>self.e.shift_tab(false)?,
            TaskLine|TaskEof=>{
                if !self.e.show_results || !self.e.sidebar || !self.e.heading.starts_with("Task output · Running"){
                    return Err("Use Show Task Output to choose a running task first.".into());
                }
                if c==TaskEof {self.e.task_input(None)?;}else{self.ask(c)?;}
            }
            RunTask=>{self.tasks=self.e.tasks()?;self.ask(c)?;}
            ShowTask|StopTask=>{
                if self.e.task_choices(c==StopTask).is_empty(){return Err("No matching project tasks.".into());}
                self.ask(c)?;
            }
            GateStatus=>self.e.gate_status()?,
            Installed|RestartFeatures=>{
                let channel=self.controller.as_mut().filter(|c|!c.inherited()).ok_or("Enable local control in Settings first.")?;
                if c==RestartFeatures{channel.restart();self.e.notice="Restarting features".into();}
                else{self.e.panel("Installed features",channel.inventory());}
            }
            FeatureToggle=>{
                let enabled=!self.e.options.features;
                let text=if enabled{"Run installed feature programs as your Windows user? Install only trusted programs."}else{"Stop installed feature programs in all windows?"};
                if self.confirm(text){
                    self.e.setting("windows.features",json!(enabled))?;
                    self.e.options.features=enabled;
                }
            }
            Features=>{
                if self.controller.as_ref().is_none_or(|c|c.local.server.features.is_empty()){
                    return Err("No features connected to this window.".into());
                }
                self.ask(c)?;
            }
            FindWays=>self.e.find_ways()?,
            AdoptWay|Exceptions=>{
                let mut console=RulesConsole::open(&mut self.e)?;
                if c==AdoptWay{console.ways(&self.e)?;}else{console.findings(&self.e)?;}
                self.rules=Some(console);
                self.ask(Console)?;
            }
            Console=>{
                let mut console=RulesConsole::open(&mut self.e)?;
                console.list(drift_shell::flow_console::Section::Overview);
                self.rules=Some(console);
                self.ask(Console)?;
            }
            FlowSettings=>{self.flow_choices=self.e.flow_choices()?;self.ask(c)?;}
            Sign=>self.review_seal()?,
            GateInstall|GateRemove=>{
                let folder=self.e.gate_folder()?;
                let exe=std::env::current_exe().map_err(|e|e.to_string())?.with_file_name("drift-check.exe");
                let install=c==GateInstall;
                let message=if install{format!("Install Drift hooks for commits, branch updates and pushes? Existing hooks will run first. If Drift is missing, the check blocks changes. All worktrees share these hooks.\n\n{}\n\n{}",folder.display(),exe.display())}
                    else{format!("Remove Drift hooks and restore previous hooks for all worktrees?\n\n{}",folder.display())};
                if self.confirm(&message) && folder==self.e.gate_folder()?{
                    self.e.change_gate(&exe,install)?;
                }
            }
            Catalog=>self.e.catalog()?,
            FlowConfig=>self.e.flow_config()?,
            FlowGraph=>self.e.flow_graph()?,
            TraceSince|Reaches|Goes=>self.e.trace(match c{TraceSince=>"since",Reaches=>"reaches",_=>"goes"})?,
            NextStep|PreviousStep=>self.e.advance(c==PreviousStep)?,
            Source|Sink=>self.ask(c)?,
            Fine|Fix=>{self.e.review_title()?;self.ask(c)?;}
            ClearReview=>{if self.confirm(&format!("Clear the review of {}?",self.e.review_title()?)){self.e.review_flow(None,"",false)?;}}
            Origin=>self.e.review_flow(None,"",true)?,
            Markdown|Sarif|ExportPrefs=>{
                let report=if c==ExportPrefs{self.e.preferences()?}else{self.e.flow_export(if c==Sarif{"sarif"}else{"markdown"})?};
                if let Some(path)=file_dialog(self.hwnd,SaveAs)?{
                    if self.e.tabs.iter().filter_map(|t|t.path.as_ref()).any(|p|p==&path||drift_kernel::real_path(&path).is_ok_and(|target|drift_kernel::real_path(p).ok()==Some(target))){
                        return Err("Choose a different file from the open documents.".into());
                    }
                    std::fs::write(&path,report).map_err(|e|e.to_string())?;
                    self.e.notice=format!("Exported {}",path.display());
                }
            }
            Problems => self.e.problems()?,
            Capabilities => self.e.capabilities()?,
            Flow | Rules => self.e.analyze(c == Rules)?,
            Cancel => {
                self.e.cancel();
                self.e.notice = "Stopped following analysis".into();
            }
            Changes | Diff | Stage | Unstage | History | Branches | Worktrees => {
                if c == Stage && self.e.tab().dirty {
                    return Err("Save your changes before staging this file".into());
                }
                let cmd = match c {
                    Diff => "git.diff",
                    Stage => "git.stage",
                    Unstage => "git.unstage",
                    History => "git.log",
                    Branches => "git.branches",
                    Worktrees => "git.worktrees",
                    _ => "git.status",
                };
                self.e.git(cmd, json!({}))?;
            }
            Ask|AskSelection|Plan|EditFiles|AgentTabs|Agent|UndoTask|RuleAdvice|Chats|ApiKey=>self.assistant(c)?,
            About => self.message(&format!(
                "Drift {}  ·  Windows x64\n\nRust engine  /  DirectWrite\nCtrl+Shift+P opens the command palette.",
                drift_kernel::version()
            )),
            _ => unreachable!(),
        }
        Ok(())
    }
}

impl Window {
    pub(super) fn repository(&mut self, c: Command, s: &str) -> Answer {
        use Command::*;
        let text = s.trim();
        let (name, args) = match c {
            Blame => ("git.blame", json!({})),
            LineHistory => ("git.history", json!({})),
            FileLog => ("git.log", json!({"path":self.e.repo_path()?})),
            Reflog => ("git.reflog", json!({})),
            StagedDiff => ("git.diff", json!({"staged":true})),
            Conflicts => ("git.conflicts", json!({})),
            Stashes => ("git.stashes", json!({})),
            Submodules => ("git.submodules", json!({})),
            Tags => ("git.tags", json!({})),
            StageAll => ("git.stage_all", json!({})),
            UnstageAll => ("git.unstage_all", json!({})),
            Discard => ("git.discard", json!({"paths":[self.e.repo_path()?]})),
            Ours | Theirs => (
                "git.resolve",
                json!({"path":self.e.repo_path()?,"side":if c==Ours{"ours"}else{"theirs"}}),
            ),
            UpdateModules => ("git.submodule_update", json!({"init":true})),
            PruneTrees => ("git.worktree_prune", json!({})),
            Fetch => ("git.fetch", json!({})),
            Pull => ("git.pull", json!({})),
            ForceLease => ("git.push", json!({"force":true})),
            Push | Publish => ("git.push", json!({"set_upstream":c==Publish})),
            StageHunk | UnstageHunk | DiscardHunk => {
                let args = self.e.diff_args(text)?;
                let (_, _, staged) = self.e.work.diff.as_ref().unwrap();
                if *staged != (c == UnstageHunk) || args["path"] != self.e.repo_path()? {
                    return Err(
                        "Show the matching staged or working diff for this file first.".into(),
                    );
                }
                let cmd = match (c, args["lines"].is_array()) {
                    (StageHunk, true) => "git.stage_lines",
                    (StageHunk, false) => "git.stage_hunk",
                    (UnstageHunk, true) => "git.unstage_lines",
                    (UnstageHunk, false) => "git.unstage_hunk",
                    (_, true) => "git.discard_lines",
                    (_, false) => "git.discard_hunk",
                };
                (cmd, args)
            }
            Stash | StashAll => ("git.stash", json!({"message":text,"untracked":c==StashAll})),
            StashFile => (
                "git.stash",
                json!({"message":text,"paths":[self.e.repo_path()?]}),
            ),
            ApplyStash | PopStash | DropStash => {
                let index = text.parse::<u64>().map_err(|_| "Enter a stash index.")?;
                (
                    match c {
                        ApplyStash => "git.stash_apply",
                        PopStash => "git.stash_pop",
                        _ => "git.stash_drop",
                    },
                    json!({"index":index}),
                )
            }
            _ if text.is_empty() => return Err("Enter a value.".into()),
            CheckoutTag => ("git.switch", json!({"name":text,"detach":true})),
            Switch => ("git.switch", json!({"name":text})),
            CreateBranch => ("git.branch_create", json!({"name":text})),
            DeleteBranch => ("git.branch_delete", json!({"name":text})),
            RenameBranch => {
                let (from, to) = text.split_once(' ').ok_or("Enter the old and new names.")?;
                ("git.branch_rename", json!({"from":from,"to":to.trim()}))
            }
            Tag | DeleteTag | PushTag => (
                match c {
                    Tag => "git.tag_create",
                    DeleteTag => "git.tag_delete",
                    _ => "git.tag_push",
                },
                json!({"name":text}),
            ),
            AddTree | LockTree | UnlockTree | RemoveTree => {
                if !std::path::Path::new(text).is_absolute() {
                    return Err("Enter an absolute path.".into());
                }
                (
                    match c {
                        AddTree => "git.worktree_add",
                        LockTree => "git.worktree_lock",
                        UnlockTree => "git.worktree_unlock",
                        _ => "git.worktree_remove",
                    },
                    json!({"path":text}),
                )
            }
            _ => return Err("Choose a repository action.".into()),
        };
        let read = matches!(
            c,
            Blame
                | LineHistory
                | FileLog
                | Reflog
                | StagedDiff
                | Conflicts
                | Stashes
                | Tags
                | Submodules
        );
        if !read {
            let title = COMMANDS
                .iter()
                .find(|entry| entry.0 == c)
                .unwrap()
                .2
                .trim_end_matches('…');
            let scope = if matches!(
                c,
                StageHunk | UnstageHunk | DiscardHunk | Ours | Theirs | Discard
            ) {
                format!("{}\n{text}", self.e.repo_path()?)
            } else {
                text.into()
            };
            if !self.confirm(&format!("{title}?\n\n{}\n{scope}", self.e.root.display())) {
                return Ok(());
            }
        }
        self.e.git(name, args)
    }
}

pub fn shortcuts(e: &Editor) -> Vec<String> {
    COMMANDS
        .iter()
        .map(|(cmd, _, _, default)| {
            e.options
                .keys
                .get(&format!("{cmd:?}"))
                .cloned()
                .unwrap_or_else(|| default.to_string())
        })
        .collect()
}
impl Window {
    pub(super) fn bind(&mut self, name: String, key: Option<String>) -> Answer {
        let builtin = COMMANDS
            .iter()
            .position(|(id, _, _, _)| format!("{id:?}") == name);
        let value = key
            .as_deref()
            .unwrap_or_else(|| builtin.map_or("", |i| COMMANDS[i].3));
        if !value.is_empty() {
            if let Some(holder) = self.keys.iter().position(|s| s == value)
                && Some(holder) != builtin
            {
                return Err(format!("{value} already belongs to {}", COMMANDS[holder].2));
            }
            if let Some((id, _)) = self
                .e
                .options
                .keys
                .iter()
                .find(|(id, k)| id.starts_with("feature.") && **id != name && *k == value)
            {
                return Err(format!("{value} already belongs to {id}"));
            }
        }
        if let Some(value) = key {
            self.e.run(
                "config.set",
                json!({"kind":"windows_key","name":name,"value":value}),
            )?;
            self.e.options.keys.insert(name, value);
        } else {
            self.e
                .run("config.reset", json!({"kind":"windows_key","name":name}))?;
            self.e.options.keys.remove(&name);
        }
        self.update_menu()?;
        self.e.notice = "Keyboard shortcut updated".into();
        Ok(())
    }
    pub(super) fn update_menu(&mut self) -> Answer {
        self.keys = shortcuts(&self.e);
        unsafe {
            let old = GetMenu(self.hwnd);
            SetMenu(
                self.hwnd,
                Some(menu(&self.keys).map_err(|e| e.to_string())?),
            )
            .map_err(|e| e.to_string())?;
            let _ = DrawMenuBar(self.hwnd);
            if !old.is_invalid() {
                let _ = DestroyMenu(old);
            }
        }
        Ok(())
    }
}

impl Window {
    fn review_seal(&mut self) -> Answer {
        use drift_gate::{seal::Files, sealing};
        use drift_shell::assertions::Seal;
        if self
            .assistant
            .as_ref()
            .is_some_and(assistant::Assistant::pending)
            || self.e.task_running()
        {
            return Err("Finish the assistant request and project tasks before signing.".into());
        }
        self.e.workspace.ok_or("Open a project first.")?;
        let root = self.e.root.clone();
        let snapshot = Files::in_folder(&root)?;
        self.e.check_seal(&snapshot)?;
        let status = sealing::status_of(&root)?;
        let strip =
            Seal::Status(serde_json::from_value(status.json()).map_err(|e| e.to_string())?).strip();
        let mut text = format!("{}\n\n{}", root.display(), strip.title);
        for line in strip.lines {
            text.push_str(if line.weaker {
                "\nWeakens a check · "
            } else {
                "\n"
            });
            text.push_str(&line.text);
        }
        let init = strip.start;
        if !strip.approve && !init {
            self.message(&text);
            return Ok(());
        }
        text.push_str(if init{"\n\nStart signing these rules with your configured SSH key? This writes .drift/owners and .drift/seal."}
            else{"\n\nApprove these changes with your configured SSH key and write .drift/seal?"});
        if !self.confirm(&text) {
            return Ok(());
        }
        self.e.check_seal(&snapshot)?;
        self.e.cancel();
        let (sender, channel) = std::sync::mpsc::channel();
        self.signing = Some(channel);
        self.e.notice = "Signing project rules · Your key may ask for confirmation".into();
        std::thread::spawn(move || {
            let result = (|| {
                if Files::in_folder(&root)? != snapshot {
                    return Err("Rules changed. Review them again.".into());
                }
                match sealing::seal_folder(
                    &root,
                    &sealing::Sealing {
                        init,
                        ..Default::default()
                    },
                )? {
                    sealing::Sealed::Already { signer, at } => {
                        Ok(format!("Already signed by {signer} at {at}."))
                    }
                    sealing::Sealed::Made(made) => Ok(format!(
                        "Signed by {} · Seal {}\nCommit .drift/seal{} with the changes.\n{}",
                        made.signer,
                        made.serial,
                        if made.owners_written {
                            " and .drift/owners"
                        } else {
                            ""
                        },
                        made.warning.unwrap_or_default()
                    )),
                }
            })();
            let _ = sender.send(result);
        });
        Ok(())
    }
}

impl Window {
    fn console_action(&mut self, index: Option<usize>, field: Option<&str>, text: &str) -> Answer {
        use drift_shell::flow_console::Section;
        let mut console = self.rules.take().ok_or("Reopen Flow Console.")?;
        let mut save = false;
        let mut previous = None;
        if let Some(key) = field {
            let key = key.split(" · ").next().unwrap_or_default();
            if let Err(err) = console.field(key, text) {
                self.rules = Some(console);
                self.prompt = Prompt {
                    kind: Some(Command::Console),
                    replace: field.map(String::from),
                    text: text.into(),
                    select_all: true,
                    ..Default::default()
                };
                return Err(err);
            }
            save = console.section == Section::Look && !matches!(key, "path" | "hold");
        } else if let Some(i) = index {
            let (_, value, action) = console.actions[i].clone();
            match action {
                OptionRow::Section(section) => {
                    console.list(section);
                }
                OptionRow::Rule(what, idx) => {
                    console.edit_rule(&what, idx)?;
                }
                OptionRow::Assertion(idx, calls) => console.assertion(idx, calls),
                OptionRow::Hold(name) => console.new_hold(&name),
                OptionRow::Definition(idx) => console.definition(idx)?,
                OptionRow::Scan => return self.command(Command::FindWays),
                OptionRow::Ways => return self.command(Command::AdoptWay),
                OptionRow::Findings => return self.command(Command::Exceptions),
                OptionRow::Adopt(kind, place) => console.choose_way(&kind, &place),
                OptionRow::Exception(b, revoke) => console.exception(b, revoke),
                OptionRow::Policy(op) => console.policy(op),
                OptionRow::Places(idx) => console.places(idx),
                OptionRow::Explain(content) => self.message(&content),
                OptionRow::Field(key) => {
                    let hint = match key {
                        "symbols" | "effects" | "except" | "claims" | "packages" | "words"
                        | "dismissed" | "dismissed_packages" => "Separate entries with commas",
                        "places" | "chosen" | "only_in" | "functions" | "sanctioned" => {
                            "Files, globs or file::function, separated by commas"
                        }
                        "scope" => "organization, repository, module or directory",
                        "root" => "Relative directory for module or directory scope",
                        "mode" => "mandatory, overridable or delegable",
                        "approvals" => "1 to 32 distinct approvals",
                        "defined_file" => "Project-relative helper file",
                        "defined_line" => "Zero-based line number",
                        "delegates" => "Comma-separated identity and Ed25519 public key pairs",
                        "hold" => "allow, recorded or places",
                        "path" => "Project glob, or !glob to include",
                        "why" => "Reason for allowing this finding",
                        "by_user" => "Reviewer",

                        "argument" => "Zero-based argument index",
                        "secure" | "separate" | "builds" | "quiet" | "no_unrecorded" => {
                            "true or false"
                        }
                        "language" => "Pack name, for example python",
                        "by" => "call or value",
                        _ => "Enter to accept",
                    };
                    self.rules = Some(console);
                    self.prompt = Prompt {
                        kind: Some(Command::Console),
                        replace: Some(format!("{key} · {hint}")),
                        text: value,
                        select_all: true,
                        ..Default::default()
                    };
                    return Ok(());
                }
                OptionRow::Preview => match console.preview(&mut self.e) {
                    Ok(total) => {
                        self.side_top = 0;
                        let lines = self
                            .e
                            .rows
                            .iter()
                            .take(10)
                            .map(|row| {
                                format!(
                                    "{}  {}",
                                    row.detail,
                                    row.label.chars().take(90).collect::<String>()
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n");
                        self.message(&format!("{}\n\n{lines}\n\n{total} matches in the sidebar. Escape closes the console.",self.e.heading));
                    }
                    Err(why) => self.message(&why),
                },
                OptionRow::Save => save = true,
                OptionRow::Change(change) => {
                    previous = Some(console.select_change(change));
                    save = true;
                }
                OptionRow::Refresh => return self.command(Command::Console),
                OptionRow::Check => return self.command(Command::Rules),
                OptionRow::Trace => return self.command(Command::Flow),
            }
        }
        if save {
            if previous.is_none() {
                previous = console.pending_choice();
            }
            if let Err(err) = console.prepare(&mut self.e) {
                self.message(&err);
                self.rules = Some(console);
                return self.ask(Command::Console);
            }
            let proposal = console.proposal()?;
            if self.confirm(&format!(
                "Apply these changes to {} in {}?\n\n{proposal}",
                console.target(),
                self.e.root.display()
            )) {
                match console.apply(&mut self.e) {
                    Ok(()) => {
                        previous = None;
                        let section = console.section;
                        console = RulesConsole::open(&mut self.e)?;
                        console.list(section);
                        self.e.notice = "Project rules updated".into();
                    }
                    Err(reason) => self.message(&reason),
                }
            }
        }
        if let Some(old) = previous {
            console.select_change(old);
        }
        self.rules = Some(console);
        self.ask(Command::Console)
    }
}
