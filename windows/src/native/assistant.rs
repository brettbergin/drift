//! Assistant dock in the editor window. Only the main thread touches these handles.
//! The helper never sees a key until Save key is explicitly selected.
use super::*;
use crate::assistant::{self, Pipe, Review, Service, Step};
use serde_json::Value;
use windows::Win32::UI::Controls::{
    EM_SCROLLCARET, EM_SETLIMITTEXT, EM_SETREADONLY, EM_SETSEL, SetScrollInfo,
};

mod actions;
mod reply;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Id {
    Mode,
    Provider,
    Model,
    Load,
    Port,
    Key,
    FilesLabel,
    Files,
    Attach,
    Suggest,
    Source,
    Selection,
    Save,
    Recall,
    Access,
    Task,
    Repair,
    UndoTask,
    Status,
    Output,
    Hint,
    Prompt,
    Choice,
    Secret,
    Details,
    New,
    Stop,
    Go,
    Query,
    Search,
    Archived,
    Previous,
    Next,
    Chat,
    Open,
    Archive,
    Delete,
    Refresh,
    Retry,
    CopyReply,
    Excerpts,
    Remove,
    PortLabel,
    Hide,
    AnswerView,
    SendNow,
    Matches,
    AddMatch,
    Latest,
    Login,
    ProjectContext,
    FilePreview,
    Parts,
    AcceptHunk,
    RejectHunk,
    AcceptFile,
    RejectFile,
    BackEditor,
    SizeDock,
    ContextOptions,
    ScopeLine,
}
use Id::*;
const MODES: &[&str] = &[
    "Ask",
    "Plan",
    "Edit",
    "Agent · Tabs",
    "Agent · Project",
    "Rules",
    "History",
    "API key",
];
const SERVICES: &[&str] = &["local", "copilot", "anthropic", "openai"];
const PROVIDERS: &[&str] = &["Local", "GitHub Copilot", "Anthropic", "OpenAI"];
const HINTS: &[&str] = &[
    "Enter sends  ·  Shift+Enter for a new line  ·  Ctrl+Enter previews",
    "Describe a goal for the listed files. Planning runs locally.",
    "Describe the edit. Open all listed files and include committed source.",
    "Describe a goal. Review the agent’s edits in your open files.",
    "Describe a project task. You review each request and disk write.",
    "Leave blank to explore locally or describe a rule to request a recommendation.",
    "Select a chat above. Archived chats can be deleted after seven days.",
    "Enter an OpenAI or Anthropic key for Windows Credential Manager.",
];
pub(super) struct Assistant {
    hwnd: HWND,
    controls: Vec<HWND>,
    font: HFONT,
    text_font: HFONT,
    controls_font: HFONT,
    controls_dpi: i32,
    text_size: f32,
    pub(super) folder: PathBuf,
    review: Review,
    pipe: Option<Pipe>,
    offset: usize,
    inspecting: Option<Id>,
    service_settings: Service,
    polled: std::time::Instant,
    drafts: [(String, String); 8],
    last_mode: usize,
    attachments: Vec<Value>,
    last_request: String,
    direct: bool,
    signing_in: bool,
    rich: bool,
    started: std::time::Instant,
    elapsed: u64,
    conversation: bool,
    dock_rect: (i32, i32, i32),
    expanded: bool,
    scale: i32,
}

impl Drop for Assistant {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(Some(self.hwnd)).as_bool() {
                let _ = DestroyWindow(self.hwnd);
            }
            let _ = DeleteObject(self.font.into());
            let _ = DeleteObject(self.text_font.into());
            let _ = DeleteObject(self.controls_font.into());
        }
    }
}

pub(super) fn register(class: &WNDCLASSW) -> WinResult<()> {
    let panel = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        lpszClassName: w!("DriftAssistant"),
        hbrBackground: unsafe { GetSysColorBrush(COLOR_BTNFACE) },
        ..*class
    };
    if unsafe { RegisterClassW(&panel) } == 0 {
        return Err(windows::core::Error::from_thread());
    }
    Ok(())
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if matches!(
        msg,
        WM_COMMAND | WM_SIZE | WM_DPICHANGED | WM_CLOSE | WM_VSCROLL | WM_MOUSEWHEEL
    ) {
        let handled = HOST.with(|cell| {
            let Ok(mut guard) = cell.try_borrow_mut() else {
                return false;
            };
            let Some(window) = guard.as_mut() else {
                return false;
            };
            if msg == WM_COMMAND && window.signing.is_some() {
                return true;
            }
            let Some(panel) = window.assistant.as_mut().filter(|p| p.hwnd == hwnd) else {
                return false;
            };
            match msg {
                WM_CLOSE => {
                    panel.hide();
                    window.invalidate();
                }
                WM_SIZE => panel.resize(),
                WM_VSCROLL => panel.scroll(SCROLLBAR_COMMAND((w.0 & 0xffff) as i32)),
                WM_MOUSEWHEEL => panel.scroll(if (w.0 >> 16) as i16 > 0 {
                    SB_LINEUP
                } else {
                    SB_LINEDOWN
                }),
                WM_DPICHANGED => {
                    panel.fonts();
                    panel.resize();
                }
                _ => {
                    if let Some(index) = panel.controls.iter().position(|h| h.0 as isize == l.0) {
                        if let Err(error) = panel.click(&mut window.e, index, (w.0 >> 16) as u32) {
                            panel.error(&error);
                        }
                        window.invalidate();
                    }
                }
            }
            true
        });
        if handled || msg == WM_CLOSE {
            return LRESULT(0);
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

pub(super) fn keyboard(msg: &MSG) -> bool {
    if msg.message != WM_KEYDOWN {
        return false;
    }
    let info = HOST.with(|host| {
        let guard = host.try_borrow().ok()?;
        let window = guard.as_ref()?;
        let panel = window.assistant.as_ref()?;
        Some((
            window.hwnd,
            window.zoom_command(VIRTUAL_KEY(msg.wParam.0 as u16)),
            panel.hwnd,
            panel.get(Go),
            panel.get(SendNow),
            panel.index(Mode),
            panel.get(Prompt),
            panel.get(Query),
            panel.get(Search),
            panel.review.step,
        ))
    });
    let Some((owner, zoom, hwnd, go, send, mode, prompt, query, search, step)) = info else {
        return false;
    };
    unsafe {
        if !IsChild(hwnd, msg.hwnd).as_bool() && msg.hwnd != hwnd {
            return false;
        }
        if let Some(id) = zoom {
            let _ = SendMessageW(owner, WM_COMMAND, Some(WPARAM(id)), None);
            return true;
        }
        let ctrl = GetKeyState(VK_CONTROL.0.into()) < 0;
        match VIRTUAL_KEY(msg.wParam.0 as u16) {
            VK_TAB => {
                let moved = IsDialogMessageW(hwnd, msg).as_bool();
                if moved {
                    HOST.with(|cell| {
                        if let Some(panel) =
                            cell.borrow().as_ref().and_then(|w| w.assistant.as_ref())
                        {
                            panel.reveal_focus();
                        }
                    });
                }
                return moved;
            }
            VK_RETURN if msg.hwnd == query && step == Step::Idle => {
                let _ = SendMessageW(search, BM_CLICK, None, None);
            }
            VK_RETURN if ctrl && msg.hwnd == prompt && step == Step::Idle => {
                let _ = SendMessageW(go, BM_CLICK, None, None);
            }
            VK_RETURN
                if msg.hwnd == prompt
                    && step == Step::Idle
                    && mode == 0
                    && GetKeyState(VK_SHIFT.0.into()) >= 0 =>
            {
                let _ = SendMessageW(send, BM_CLICK, None, None);
            }
            VK_ESCAPE => {
                let _ = SendMessageW(hwnd, WM_CLOSE, None, None);
            }
            VK_A if ctrl => {
                let _ = SendMessageW(msg.hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            }
            _ => return false,
        }
    }
    true
}

impl Window {
    pub(super) fn assistant(&mut self, command: Command) -> Answer {
        if self.e.workspace.is_none() {
            let Some(path) = file_dialog(self.hwnd, Command::Folder)? else {
                return Ok(());
            };
            self.e.folder(&path)?;
        }
        if self
            .assistant
            .as_ref()
            .is_some_and(|p| p.folder != self.e.root)
        {
            self.assistant = None;
        }
        if self.assistant.is_none() {
            self.assistant =
                Some(Assistant::create(self.hwnd, &mut self.e).map_err(|e| e.to_string())?);
        }
        let panel = self.assistant.as_mut().unwrap();
        unsafe {
            let _ = ShowWindow(panel.hwnd, SW_SHOWNA);
        }
        panel.dock(self.hwnd, self.e.assistant_width);
        if panel.review.step == Step::Idle {
            let mode = match command {
                Command::Plan => 1,
                Command::EditFiles => 2,
                Command::AgentTabs => 3,
                Command::Agent | Command::UndoTask => 4,
                Command::RuleAdvice => 5,
                Command::Chats => 6,
                Command::ApiKey => 7,
                _ => 0,
            };
            panel.select(Mode, mode);
            panel.mode_changed(&mut self.e)?;
            if command == Command::UndoTask {
                panel.begin(&mut self.e, UndoTask)?;
            }
            if command == Command::AskSelection {
                panel.attach(&mut self.e)?;
            }
            if command == Command::EditFiles
                && panel.review.handoff.is_null()
                && assistant::current(&self.e).is_ok()
            {
                panel.click(&mut self.e, Attach as usize, BN_CLICKED)?;
            }
        }
        panel.focus();
        Ok(())
    }
}

impl Assistant {
    pub(super) fn dock(&mut self, owner: HWND, preferred: i32) -> i32 {
        // SAFETY: both HWNDs are live on this thread. A child uses client
        // coordinates and follows the parent's per-monitor DPI.
        unsafe {
            let mut rect = RECT::default();
            if GetWindowLongW(self.hwnd, GWL_STYLE) as u32 & WS_VISIBLE.0 == 0
                || GetClientRect(owner, &mut rect).is_err()
                || rect.right <= 0
                || rect.bottom <= 0
            {
                return 0;
            }
            let dpi = GetDpiForWindow(owner).max(96) as i32;
            let width = assistant::dock_width(rect.right, dpi, preferred);
            let dimensions = (rect.right - width, width, rect.bottom);
            if self.dock_rect != dimensions || self.scale != dpi {
                self.dock_rect = dimensions;
                let _ = MoveWindow(self.hwnd, dimensions.0, 0, width, rect.bottom, true);
                if self.scale != dpi {
                    self.fonts();
                }
                self.resize();
            }
            if width == rect.right { 0 } else { width }
        }
    }
    pub(super) fn activity(&self) -> &str {
        &self.review.title
    }
    pub(super) fn pending(&self) -> bool {
        self.review.step != Step::Idle
    }
    fn create(owner: HWND, e: &mut Editor) -> WinResult<Self> {
        let instance = HINSTANCE(unsafe { GetModuleHandleW(None)? }.0);
        let title = HSTRING::from(format!(
            "Drift Assistant   —   {}",
            e.root.file_name().unwrap_or_default().to_string_lossy()
        ));
        let scale = unsafe { GetDpiForWindow(owner) } as i32;
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_CONTROLPARENT,
                w!("DriftAssistant"),
                &title,
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | WS_VSCROLL,
                0,
                0,
                1,
                1,
                Some(owner),
                None,
                Some(instance),
                None,
            )?
        };
        let rich = reply::load();
        let mut panel = Self {
            hwnd,
            controls: vec![],
            dock_rect: (0, 0, 0),
            expanded: false,
            font: HFONT::default(),
            text_font: HFONT::default(),
            controls_font: HFONT::default(),
            controls_dpi: 0,
            text_size: e.size,
            folder: e.root.clone(),
            review: Review::default(),
            pipe: None,
            offset: 0,
            inspecting: None,
            service_settings: Service::read(e).unwrap_or_else(|_| Service {
                provider: "local".into(),
                port: "1234".into(),
            }),
            polled: std::time::Instant::now(),
            drafts: Default::default(),
            last_mode: 0,
            attachments: vec![],
            last_request: String::new(),
            direct: false,
            signing_in: false,
            rich,
            started: std::time::Instant::now(),
            elapsed: 0,
            conversation: false,
            scale,
        };
        let button = w!("BUTTON");
        let list = w!("COMBOBOX");
        let label = w!("STATIC");
        let edit = w!("EDIT");
        let multi = ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | WS_VSCROLL.0 as i32;
        let dropdown = CBS_DROPDOWNLIST | WS_VSCROLL.0 as i32;
        for (id, class, text, style) in [
            (Mode, list, "", dropdown),
            (Provider, list, "", dropdown),
            (
                Model,
                list,
                "",
                CBS_DROPDOWN | CBS_AUTOHSCROLL | WS_VSCROLL.0 as i32,
            ),
            (Load, button, "Load models", 0),
            (Port, edit, "1234", ES_NUMBER),
            (Key, button, "API key…", 0),
            (FilesLabel, label, "Files", 0x80),
            (Files, edit, "", ES_AUTOHSCROLL),
            (Attach, button, "Add active file", 0),
            (Suggest, button, "Suggest", 0),
            (Source, button, "Committed source", BS_AUTOCHECKBOX),
            (Selection, button, "+ Selection", 0),
            (Save, button, "Save chat", BS_AUTOCHECKBOX),
            (Recall, button, "Search history", BS_AUTOCHECKBOX),
            (Access, list, "", dropdown),
            (Task, list, "", dropdown),
            (Repair, button, "Retry failed checks", BS_AUTOCHECKBOX),
            (UndoTask, button, "Undo task…", 0),
            (Status, label, "", 0x80),
            (Output, edit, "", multi | ES_READONLY),
            (Hint, label, "", 0x80),
            (Prompt, edit, "", multi),
            (Choice, edit, "", ES_AUTOHSCROLL),
            (Secret, edit, "", ES_AUTOHSCROLL | ES_PASSWORD),
            (Details, button, "Full request", 0),
            (New, button, "New chat", 0),
            (Stop, button, "Stop", 0),
            (Go, button, "Preview", BS_DEFPUSHBUTTON),
            (Query, edit, "", ES_AUTOHSCROLL),
            (Search, button, "Search", 0),
            (Archived, button, "Archived", BS_AUTOCHECKBOX),
            (Previous, button, "Previous", 0),
            (Next, button, "Next", 0),
            (Chat, list, "", dropdown),
            (Open, button, "Open", 0),
            (Archive, button, "Archive", 0),
            (Delete, button, "Delete…", 0),
            (Refresh, button, "Refresh Git", 0),
            (Retry, button, "Retry", 0),
            (CopyReply, button, "Copy reply", 0),
            (Excerpts, list, "", dropdown),
            (Remove, button, "Remove", 0),
            (PortLabel, label, "Port", 0),
            (Hide, button, "Hide", 0),
            (
                AnswerView,
                if rich {
                    windows::Win32::UI::Controls::RichEdit::MSFTEDIT_CLASS
                } else {
                    edit
                },
                "",
                multi | ES_READONLY,
            ),
            (SendNow, button, "Send", 0),
            (Matches, list, "", dropdown),
            (AddMatch, button, "Add file", 0),
            (Latest, button, "Latest", 0),
            (Login, button, "Sign in with GitHub", 0),
            (ProjectContext, button, "Project context", BS_AUTOCHECKBOX),
            (FilePreview, button, "View file", 0),
            (Parts, list, "", dropdown),
            (AcceptHunk, button, "Accept Hunk", 0),
            (RejectHunk, button, "Reject Hunk", 0),
            (AcceptFile, button, "Accept File", 0),
            (RejectFile, button, "Reject File", 0),
            (BackEditor, button, "Back to Editor", 0),
            (SizeDock, button, "Width", 0),
            (ContextOptions, button, "Context", 0),
            (ScopeLine, label, "", 0x4000 /* SS_ENDELLIPSIS */),
        ] {
            let mut flags = WS_CHILD | WINDOW_STYLE(style as u32);
            if class != label {
                flags |= WS_TABSTOP;
            }
            let ex = if class == edit {
                flags |= WINDOW_STYLE(ES_NOHIDESEL as u32);
                WS_EX_CLIENTEDGE
            } else {
                WINDOW_EX_STYLE::default()
            };
            let h = unsafe {
                CreateWindowExW(
                    ex,
                    class,
                    &HSTRING::from(text),
                    flags,
                    0,
                    0,
                    1,
                    1,
                    Some(hwnd),
                    Some(HMENU((100 + id as usize) as _)),
                    Some(instance),
                    None,
                )?
            };
            debug_assert_eq!(panel.controls.len(), id as usize);
            panel.controls.push(h);
        }
        panel.fonts();
        panel.resize();
        panel.check(ProjectContext, true);
        panel.fill(Mode, MODES);
        panel.fill(Provider, PROVIDERS);
        panel.fill(Access, &["Read only", "Edit & create", "Manage files"]);
        panel.fill(
            Task,
            &["No command", "make build", "make test", "make lint"],
        );
        for id in [Output, Prompt, Choice, Secret, Files, Port] {
            panel.send(
                id,
                EM_SETLIMITTEXT,
                match id {
                    Port => 5,
                    Secret => 4096,
                    Output => 16 * 1024 * 1024,
                    _ => 131072,
                },
                0,
            );
        }
        panel.show_service();
        panel.review.title = "Choose a provider and load models, or enter a model name.".into();
        panel.review.page="Ask Drift\n\nProject context includes relevant excerpts from the last commit. Preview shows the exact request.\n\nPlan works offline. Edit and Agent · Tabs prepare changes for your open files. Agent · Project can write reviewed changes to disk.".into();
        panel.render();
        Ok(panel)
    }
    fn get(&self, id: Id) -> HWND {
        self.controls[id as usize]
    }
    fn send(&self, id: Id, msg: u32, w: usize, l: isize) -> isize {
        unsafe { SendMessageW(self.get(id), msg, Some(WPARAM(w)), Some(LPARAM(l))).0 }
    }
    fn set(&self, id: Id, text: &str) {
        let text = text
            .replace('\0', "�")
            .replace("\r\n", "\n")
            .replace('\n', "\r\n");
        unsafe {
            let _ = SetWindowTextW(self.get(id), &HSTRING::from(text));
        }
    }
    fn text(&self, id: Id) -> String {
        unsafe {
            let hwnd = self.get(id);
            let mut buf = vec![0; GetWindowTextLengthW(hwnd) as usize + 1];
            let len = GetWindowTextW(hwnd, &mut buf) as usize;
            String::from_utf16_lossy(&buf[..len]).replace("\r\n", "\n")
        }
    }
    fn fill(&self, id: Id, labels: &[&str]) {
        self.send(id, CB_RESETCONTENT, 0, 0);
        for s in labels {
            self.send(id, CB_ADDSTRING, 0, HSTRING::from(*s).as_ptr() as isize);
        }
        self.select(id, 0);
    }
    fn index(&self, id: Id) -> usize {
        self.send(id, CB_GETCURSEL, 0, 0).max(0) as usize
    }
    fn select(&self, id: Id, n: usize) {
        self.send(id, CB_SETCURSEL, n, 0);
    }
    fn checked(&self, id: Id) -> bool {
        self.send(id, BM_GETCHECK, 0, 0) == 1
    }
    fn check(&self, id: Id, set: bool) {
        self.send(id, BM_SETCHECK, usize::from(set), 0);
    }
    fn enable(&self, id: Id, yes: bool) {
        unsafe {
            let _ = EnableWindow(self.get(id), yes);
        }
    }
    fn face(height: i32) -> HFONT {
        unsafe {
            CreateFontW(
                -height,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                w!("Segoe UI"),
            )
        }
    }
    pub(super) fn zoom(&mut self, size: f32) {
        if self.text_size != size {
            self.text_size = size;
            self.apply_text_size();
            self.resize();
        }
    }
    fn apply_text_size(&mut self) {
        let font = Self::face(assistant::chat_font_height(self.text_size, self.scale));
        if font.is_invalid() {
            return;
        }
        for id in [Prompt, Output] {
            self.send(id, WM_SETFONT, font.0 as usize, 1);
        }
        if self.rich {
            // Zoom the rich view in place, including its mixed-size Markdown runs.
            use windows::Win32::UI::Controls::RichEdit::EM_SETZOOM;
            self.send(
                AnswerView,
                EM_SETZOOM,
                (self.text_size * 100.).round() as usize,
                1400,
            );
        }
        if !self.text_font.is_invalid() {
            unsafe {
                let _ = DeleteObject(self.text_font.into());
            }
        }
        self.text_font = font;
    }
    fn fonts(&mut self) {
        unsafe {
            self.scale = GetDpiForWindow(self.hwnd).max(96) as i32;
            let font = Self::face(15 * self.scale / 96);
            self.send(AnswerView, WM_SETFONT, font.0 as usize, 1);
            if !self.font.is_invalid() {
                let _ = DeleteObject(self.font.into());
            }
            self.font = font;
        }
        self.apply_text_size();
    }
    fn focus(&self) {
        if !unsafe { IsWindowVisible(self.hwnd) }.as_bool() {
            return;
        }
        let id = match (self.review.step, self.index(Mode)) {
            (Step::Plan, _) => Output,
            (Step::Review, _) if !self.review.proposal.parts.is_empty() => Parts,
            (Step::Review | Step::Choice, _) => Choice,
            (Step::Idle, 6) => Query,
            (Step::Idle, 7) => Secret,
            (Step::Idle, _) => Prompt,
            _ => Output,
        };
        unsafe {
            let _ = SetFocus(Some(self.get(id)));
        }
        self.reveal_focus();
    }
    /// Two narrow toolbars keep approvals, drafts and a route back to
    /// the editor visible. The context drawer uses the reading area.
    fn compact(
        &self,
        width: i32,
        height: i32,
        put: &mut impl FnMut(Id, i32, i32, i32, i32),
    ) -> i32 {
        let mode = self.index(Mode);
        let step = self.review.step;
        let right = width - 10;
        let full = width - 20;
        let half = (full - 6) / 2;
        let third = (full - 12) / 3;
        let stacked = width < 410;
        let toolbar = if stacked { 42 } else { 8 };
        put(Mode, 10, 9, if stacked { full } else { right - 300 }, 260);
        put(ContextOptions, right - 284, toolbar, 87, 28);
        put(SizeDock, right - 192, toolbar, 62, 28);
        put(BackEditor, right - 125, toolbar, 125, 28);
        put(ScopeLine, 10, toolbar + 34, full, 22);
        let mut top = toolbar + 60;
        if mode == 6 {
            put(Query, 10, top, half, 28);
            put(Search, half + 16, top, 90, 28);
            put(Archived, half + 112, top, half - 96, 26);
            top += 34;
            put(Chat, 10, top, full, 240);
            top += 34;
            for (i, id) in [Open, Archive, Delete].into_iter().enumerate() {
                put(id, 10 + i as i32 * (third + 6), top, third, 28);
            }
            top += 34;
            put(Previous, 10, top, 100, 28);
            put(Next, 116, top, 90, 28);
            top += 34;
        } else if self.expanded || mode == 7 {
            put(Provider, 10, top, half, 220);
            if mode != 7 {
                match self.index(Provider) {
                    0 => {
                        put(PortLabel, half + 16, top + 4, 45, 22);
                        put(Port, half + 60, top, half - 44, 26);
                    }
                    1 => put(Login, half + 16, top, half, 28),
                    _ => put(Key, half + 16, top, half, 28),
                }
                top += 34;
                put(Model, 10, top, full - 120, 280);
                put(Load, right - 114, top, 114, 28);
                top += 34;
                put(FilesLabel, 10, top + 4, 54, 22);
                put(Files, 68, top, full - 58, 27);
                top += 34;
                put(Attach, 10, top, third, 28);
                put(Suggest, 16 + third, top, third, 28);
                put(ProjectContext, 22 + third * 2, top, third, 26);
                top += 34;
                if mode == 4 {
                    put(Access, 10, top, half, 180);
                    put(Task, 16 + half, top, half, 180);
                    top += 34;
                    put(Repair, 10, top, half, 26);
                    put(UndoTask, 16 + half, top, half, 28);
                    top += 34;
                } else if matches!(mode, 0 | 2 | 3) {
                    put(Source, 10, top, half, 26);
                    if mode == 0 {
                        put(Selection, 16 + half, top, half - 84, 28);
                        put(Hide, right - 80, top, 80, 28);
                        top += 34;
                        put(Save, 10, top, half, 26);
                        put(Recall, 16 + half, top, half, 26);
                        if !self.attachments.is_empty() {
                            top += 34;
                            put(Excerpts, 10, top, full - 96, 200);
                            put(Remove, right - 90, top, 90, 28);
                        }
                    }
                    top += 34;
                }
            } else {
                top += 34;
            }
        }
        if !self.review.suggestions.is_empty() && mode < 6 {
            put(Matches, 10, top, full - 100, 220);
            put(AddMatch, right - 94, top, 94, 28);
            top += 34;
        }
        put(Status, 10, top, full, 38);
        top += 40;
        let reviewing = step == Step::Review && !self.review.proposal.parts.is_empty();
        let input = if reviewing {
            102
        } else if mode == 6 {
            0
        } else if mode == 7 || matches!(step, Step::Choice | Step::Review) {
            34
        } else {
            80
        };
        let prompt = assistant::prompt_top(height, top, input);
        let tools = prompt + input;
        let bottom = tools + 34;
        put(
            if self.formatted() { AnswerView } else { Output },
            10,
            top,
            full,
            prompt - top - 26,
        );
        put(Hint, 10, prompt - 24, full, 21);
        if reviewing {
            put(Parts, 10, prompt, full, 260);
            for (i, id) in [AcceptHunk, RejectHunk, AcceptFile, RejectFile]
                .into_iter()
                .enumerate()
            {
                put(
                    id,
                    10 + i as i32 % 2 * (half + 6),
                    prompt + 34 + (i as i32 / 2) * 32,
                    half,
                    28,
                );
            }
        } else if mode != 6 {
            put(
                if mode == 7 {
                    Secret
                } else if matches!(step, Step::Choice | Step::Review) {
                    Choice
                } else {
                    Prompt
                },
                10,
                prompt,
                full,
                input - 5,
            );
        }
        if mode == 0 && step == Step::Idle {
            put(Retry, 10, tools, third, 28);
            put(CopyReply, 16 + third, tools, third, 28);
            put(Go, 22 + third * 2, tools, third, 28);
        } else if step == Step::Send && !self.review.reference.is_empty() {
            put(FilePreview, 10, tools, third, 28);
        } else if self.review.streaming() {
            put(Latest, 10, tools, third, 28);
        }
        if mode != 6 {
            put(New, 10, bottom, third, 30);
            if !self.review.details.is_empty()
                || (!self.last_request.is_empty() && mode == 0 && step == Step::Idle)
            {
                put(Details, 16 + third, bottom, third, 30);
            } else if mode != 7 {
                put(Refresh, 16 + third, bottom, third, 30);
            }
            if mode == 0 && step == Step::Idle {
                put(SendNow, 22 + third * 2, bottom, third, 30);
            } else {
                if step != Step::Idle {
                    put(Stop, 16 + third, tools, third, 28);
                }
                put(Go, 22 + third * 2, bottom, third, 30);
            }
        }
        bottom + 40
    }

    fn scroll_info(&self) -> SCROLLINFO {
        let mut info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_ALL,
            ..Default::default()
        };
        unsafe {
            let _ = GetScrollInfo(self.hwnd, SB_VERT, &mut info);
        }
        info
    }

    fn scroll_to(&self, position: i32) {
        let mut info = self.scroll_info();
        if position != info.nPos {
            info.fMask = SIF_POS;
            info.nPos = position;
            unsafe {
                SetScrollInfo(self.hwnd, SB_VERT, &info, true);
            }
            self.layout();
        }
    }

    fn scroll(&self, command: SCROLLBAR_COMMAND) {
        let info = self.scroll_info();
        self.scroll_to(match command {
            SB_LINEUP => info.nPos - 34,
            SB_LINEDOWN => info.nPos + 34,
            SB_PAGEUP => info.nPos - info.nPage as i32,
            SB_PAGEDOWN => info.nPos + info.nPage as i32,
            SB_TOP => 0,
            SB_BOTTOM => info.nMax,
            SB_THUMBTRACK | SB_THUMBPOSITION => info.nTrackPos,
            _ => return,
        });
    }

    fn reveal_focus(&self) {
        let mut rect = RECT::default();
        let mut panel = RECT::default();
        unsafe {
            let focus = GetFocus();
            if !IsChild(self.hwnd, focus).as_bool()
                || GetWindowRect(focus, &mut rect).is_err()
                || GetWindowRect(self.hwnd, &mut panel).is_err()
            {
                return;
            }
        }
        let delta = if rect.top < panel.top {
            rect.top - panel.top - 4
        } else if rect.bottom > panel.bottom {
            rect.bottom - panel.bottom + 4
        } else {
            return;
        };
        self.scroll_to(self.scroll_info().nPos + delta * 96 / self.controls_dpi.max(1));
    }

    fn resize(&mut self) {
        let mut area = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut area);
        }
        // Keep compact actions reachable in a narrow dock. Prose remains at
        // the requested zoom even when the surrounding controls hit this limit.
        let room = (self.dock_rect.1 * 96 / 400).min(area.bottom * 96 / 440);
        let dpi = ((96. * ui_scale(self.text_size, self.scale as f32)).round() as i32)
            .min(room.max(self.scale));
        if self.controls_dpi != dpi {
            let font = Self::face((15 * dpi + 48) / 96);
            if !font.is_invalid() {
                for (index, ctrl) in self.controls.iter().enumerate() {
                    if [AnswerView, Prompt, Output]
                        .iter()
                        .any(|id| *id as usize == index)
                    {
                        continue;
                    }
                    unsafe {
                        let _ = SendMessageW(
                            *ctrl,
                            WM_SETFONT,
                            Some(WPARAM(font.0 as usize)),
                            Some(LPARAM(1)),
                        );
                    }
                }
                if !self.controls_font.is_invalid() {
                    unsafe {
                        let _ = DeleteObject(self.controls_font.into());
                    }
                }
                self.controls_font = font;
                self.controls_dpi = dpi;
            }
        }
        self.layout();
        self.reveal_focus();
    }

    fn layout(&self) {
        let mut area = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut area);
        }
        let dpi = self.controls_dpi.max(1);
        let height = area.bottom * 96 / dpi;
        // Measure with the whole dock so the scrollbar can go away again.
        let outer = self.dock_rect.1 * 96 / dpi;
        let compact = outer < 674 || height < 560;
        let mut info = self.scroll_info();
        let mut width = area.right * 96 / dpi;
        // A new scrollbar takes some of the width and may wrap the header.
        for _ in 0..2 {
            let content = if compact {
                self.compact(width, height, &mut |_, _, _, _, _| {})
            } else {
                height
            };
            info.fMask = SIF_RANGE | SIF_PAGE;
            info.nMax = (content - 1).max(0);
            info.nPage = height.max(1) as u32;
            unsafe {
                info.nPos = SetScrollInfo(self.hwnd, SB_VERT, &info, true);
                let _ = GetClientRect(self.hwnd, &mut area);
            }
            let new_width = area.right * 96 / dpi;
            if new_width == width {
                break;
            }
            width = new_width;
        }
        let right = width - 16;
        let mode = self.index(Mode);
        let step = self.review.step;
        let mut visible = vec![false; self.controls.len()];
        let mut place = |id: Id, x: i32, y: i32, w: i32, h: i32| {
            let s = |v: i32| v * dpi / 96;
            visible[id as usize] = true;
            unsafe {
                let _ = MoveWindow(
                    self.get(id),
                    s(x),
                    s(y - info.nPos),
                    s(w.max(1)),
                    s(h.max(1)),
                    true,
                );
            }
        };
        if compact {
            self.compact(width, height, &mut place);
        } else {
            place(Mode, 16, 16, 149, 280);
            if mode != 6 {
                place(Provider, 174, 16, 137, 230);
                if mode != 7 {
                    place(Model, 320, 16, right - 441, 320);
                    place(Load, right - 112, 14, 112, 29);
                    if self.index(Provider) == 0 {
                        place(PortLabel, right - 96, 59, 32, 21);
                        place(Port, right - 62, 55, 62, 26);
                    } else if self.index(Provider) == 1 {
                        place(Login, right - 155, 53, 155, 29);
                    } else if self.index(Provider) > 1 {
                        place(Key, right - 84, 54, 84, 28);
                    }
                    place(FilesLabel, 16, 59, 53, 22);
                    let shift = if self.index(Provider) == 1 { 58 } else { 0 };
                    place(Files, 70, 54, right - 401 - shift, 27);
                    place(Attach, right - 322 - shift, 53, 119, 29);
                    place(Suggest, right - 195 - shift, 53, 87, 29);
                    if mode == 4 {
                        place(Access, 16, 95, 143, 190);
                        place(Task, 167, 95, 135, 190);
                        place(Repair, 313, 95, 164, 25);
                        place(UndoTask, right - 117, 92, 117, 29);
                    } else if matches!(mode, 0 | 2 | 3) {
                        place(Source, 16, 94, 158, 24);
                        if mode == 0 {
                            place(Selection, 175, 92, 103, 29);
                            place(Save, 290, 94, 105, 24);
                            place(Recall, 405, 94, 140, 24);
                            place(Hide, right - 76, 92, 76, 29);
                            if !self.attachments.is_empty() {
                                place(Excerpts, 16, 132, right - 117, 200);
                                place(Remove, right - 94, 130, 94, 29);
                            }
                        }
                    }
                }
            } else {
                place(Query, 176, 16, right - 380, 26);
                place(Search, right - 195, 14, 84, 29);
                place(Archived, right - 102, 16, 102, 25);
                place(Chat, 16, 55, right - 307, 260);
                place(Open, right - 281, 53, 78, 29);
                place(Archive, right - 195, 53, 90, 29);
                place(Delete, right - 97, 53, 97, 29);
                place(Previous, 16, 92, 97, 29);
                place(Next, 121, 92, 82, 29);
            }
            let mut top = match mode {
                0 if !self.attachments.is_empty() => 171,
                7 => 64,
                1 | 5 => 97,
                _ => 135,
            };
            place(BackEditor, right - 126, top, 126, 28);
            place(SizeDock, right - 198, top, 66, 28);
            place(ScopeLine, 16, top + 4, right - 220, 24);
            top += 33;
            if !self.review.suggestions.is_empty() && mode < 6 {
                place(Matches, 16, top, right - 117, 250);
                place(AddMatch, right - 94, top - 2, 94, 29);
                top += 36;
            }
            if mode <= 4 {
                place(ProjectContext, right - 152, top, 152, 25);
                place(Status, 16, top, right - 176, 40);
            } else {
                place(Status, 16, top, right - 16, 40);
            }
            let bottom = height - 50;
            let prompt = if mode == 6 {
                bottom - 42
            } else if step == Step::Review && !self.review.proposal.parts.is_empty() {
                bottom - 106
            } else if mode == 7 || matches!(step, Step::Review | Step::Choice) {
                bottom - 77
            } else {
                bottom - 122
            };
            place(
                if self.formatted() { AnswerView } else { Output },
                16,
                top + 42,
                right - 16,
                prompt - top - 53,
            );
            place(Hint, 16, prompt, right - 16, 26);
            match (step, mode) {
                (Step::Review, _) if !self.review.proposal.parts.is_empty() => {
                    place(Parts, 16, prompt + 27, right - 16, 280);
                    let quarter = (right - 16) / 4;
                    for (i, id) in [AcceptHunk, RejectHunk, AcceptFile, RejectFile]
                        .into_iter()
                        .enumerate()
                    {
                        place(id, 16 + i as i32 * quarter, prompt + 62, quarter - 4, 29);
                    }
                }
                (Step::Review | Step::Choice, _) => place(Choice, 16, prompt + 28, right - 16, 29),
                (_, 7) => place(Secret, 16, prompt + 28, right - 16, 29),
                (_, 6) => (),
                _ => place(Prompt, 16, prompt + 27, right - 16, 78),
            }
            place(New, 16, bottom, 94, 33);
            if !self.review.details.is_empty()
                || (!self.last_request.is_empty() && mode == 0 && step == Step::Idle)
            {
                place(Details, 117, bottom, 104, 33);
            } else if mode != 7 {
                place(Refresh, 117, bottom, 104, 33);
            }
            if mode == 0 && step == Step::Idle {
                place(Retry, 228, bottom, 67, 33);
                place(CopyReply, 302, bottom, 103, 33);
                place(Go, right - 210, bottom, 102, 33);
                place(SendNow, right - 101, bottom, 101, 33);
            } else {
                if step == Step::Send && !self.review.reference.is_empty() {
                    place(FilePreview, 228, bottom, 96, 33);
                }
                if self.review.streaming() {
                    place(Latest, 228, bottom, 84, 33);
                }
                place(Stop, right - 240, bottom, 90, 33);
                if mode != 6 {
                    place(Go, right - 142, bottom, 142, 33);
                }
            }
        }
        for (&control, show) in self.controls.iter().zip(visible) {
            unsafe {
                if (GetWindowLongW(control, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0) != show {
                    let _ = ShowWindow(control, if show { SW_SHOWNA } else { SW_HIDE });
                }
            }
        }
    }
}
