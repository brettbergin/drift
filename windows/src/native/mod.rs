//! Win32 owns the message pump, menus, clipboard and file dialogs. A
//! reentrant message from a modal dialog never borrows the editor twice.
mod assistant;
mod commands;
mod context;
mod control;
mod input;
mod paint;
mod system;
use crate::editor::*;
use commands::{COMMANDS, Command, Prompt};
use drift_shell::theme;
use paint::Canvas;
use serde_json::json;
use std::{cell::RefCell, path::PathBuf};
use system::{clipboard, file_dialog};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, Result as WinResult, w},
};

#[cfg(test)]
pub(crate) use assistant::Id as Control;
#[cfg(test)]
pub fn assistant_command(agent: bool) -> usize {
    let cmd = if agent { Command::Agent } else { Command::Ask };
    COMMANDS.iter().position(|c| c.0 == cmd).unwrap() + 1
}

#[cfg(test)]
pub fn zoom_commands() -> [usize; 3] {
    [Command::ZoomIn, Command::ZoomOut, Command::ZoomReset]
        .map(|c| COMMANDS.iter().position(|x| x.0 == c).unwrap() + 1)
}

#[cfg(test)]
pub fn split_commands() -> [usize; 2] {
    [Command::Split, Command::SplitDown]
        .map(|c| COMMANDS.iter().position(|x| x.0 == c).unwrap() + 1)
}
#[cfg(test)]
pub fn feature_menus() -> [usize; 2] {
    [Command::Palette, Command::Settings]
        .map(|cmd| COMMANDS.iter().position(|entry| entry.0 == cmd).unwrap() + 1)
}

#[cfg(test)]
pub fn save_command_id() -> usize {
    COMMANDS
        .iter()
        .position(|entry| entry.0 == Command::Save)
        .unwrap()
        + 1
}

struct Window {
    hwnd: HWND,
    e: Editor,
    canvas: Option<Canvas>,
    assistant: Option<assistant::Assistant>,
    prompt: Prompt,
    recent: Vec<drift_shell::recent::Row>,
    marks: (String, Vec<Marked>),
    rules: Option<RulesConsole>,
    flow_choices: FlowChoices,
    signing: Option<std::sync::mpsc::Receiver<Answer<String>>>,
    controller: Option<control::Channel>,
    primary: bool,
    piped: bool,
    recovery: crate::session::Recovery,
    checkpoint: std::time::Instant,
    settings_poll: std::time::Instant,
    tasks: Vec<drift_shell::tasks::Task>,
    keys: Vec<String>,
    side_top: usize,
    surrogate: Option<u16>,
    dragging: bool,
    resizing: Option<Handle>,
    tab_drag: Option<u64>,
    tree_drag: Option<input::TreeDrag>,
    pending: bool,
    title: String,
}

thread_local! {
    static HOST:RefCell<Option<Window>>=const {RefCell::new(None)};
}
pub fn run() {
    if std::env::args_os().nth(1).is_some_and(|arg| arg == "ctl") {
        return control::cli();
    }
    // SAFETY: the creating thread is the only thread accessing the HWND
    // and its single-threaded Direct2D and COM objects.
    unsafe {
        if let Err(e) = CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() {
            MessageBoxW(
                None,
                &HSTRING::from(e.to_string()),
                w!("Drift"),
                MB_ICONERROR,
            );
            return;
        }
        if let Err(e) = application() {
            MessageBoxW(
                None,
                &HSTRING::from(e.to_string()),
                w!("Drift"),
                MB_ICONERROR,
            );
        }
        HOST.with(|host| host.take());
        CoUninitialize();
    }
}
fn application() -> WinResult<()> {
    let mut warm = Some(paint::warm());
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let class = WNDCLASSW {
            style: CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: LoadIconW(Some(instance), windows::core::PCWSTR(1 as _))
                .or_else(|_| LoadIconW(None, IDI_APPLICATION))?,
            lpszClassName: w!("DriftEditor"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        assistant::register(&class)?;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.lpszClassName,
            w!("Drift"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1180,
            800,
            None,
            None,
            Some(instance),
            None,
        )?;
        let mut e = Editor::new();
        let mut problems = vec![];
        let base = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(PathBuf::from));
        if let Some(folder) = base
            && let Err(err) = e.resources(&folder)
        {
            problems.push(err);
        }
        if let Err(err) = e.configure() {
            problems.push(err);
        }
        let mut args = std::env::args_os().skip(1).peekable();
        let piped = args.peek().is_some_and(|arg| arg == "--control-stdio");
        if piped {
            args.next();
        }
        // Git and other launchers can wait on this process. A temporary
        // editing window must never replace the main recovery session.
        let separate = args
            .peek()
            .is_some_and(|arg| arg == "--new-window" || arg == "--wait");
        if separate {
            args.next();
        }
        let primary = !piped && !separate;
        if primary
            && args.peek().is_none()
            && let Some(path) = crate::session::path()
            && path.metadata().is_ok_and(|m| m.len() < 1024 * 1024)
            && let Ok(saved) = std::fs::read_to_string(&path)
            && let Err(err) = e.restore_at(&path, &saved)
        {
            problems.push(err);
        }
        for arg in args {
            if arg == "--add" {
                continue;
            }
            let path = PathBuf::from(arg);
            let result = if path.is_dir() {
                e.add_folder(&path)
            } else {
                e.open(&path)
            };
            if let Err(err) = result {
                problems.push(err);
            }
        }
        if e.tabs.is_empty() {
            e.blank().expect("kernel can open a blank document");
        }
        let controller = if piped {
            match control::Channel::start(&mut e) {
                Ok(channel) => Some(channel),
                Err(why) => {
                    problems.push(why);
                    None
                }
            }
        } else if e.options.control {
            match control::Channel::listen(&mut e) {
                Ok(c) => Some(c),
                Err(why) => {
                    problems.push(why);
                    None
                }
            }
        } else {
            None
        };
        e.notice = problems.join(" · ");
        let keys = commands::shortcuts(&e);
        SetMenu(hwnd, Some(commands::menu(&keys)?))?;
        let mut window = Window {
            recent: vec![],
            marks: Default::default(),
            rules: None,
            flow_choices: Default::default(),
            signing: None,
            primary,
            piped,
            controller,
            recovery: Default::default(),
            checkpoint: std::time::Instant::now(),
            settings_poll: std::time::Instant::now(),
            tasks: vec![],
            keys,
            hwnd,
            e,
            canvas: None,
            assistant: None,
            prompt: Prompt::default(),
            side_top: 0,
            surrogate: None,
            dragging: false,
            resizing: None,
            tab_drag: None,
            tree_drag: None,
            pending: false,
            title: String::new(),
        };
        if primary
            && window.e.options.recovery
            && let Err(error) = window.recover()
        {
            window.e.notice = error;
        }
        window.e.choose_theme(system::light_mode());
        system::opacity(hwnd, window.e.options.opacity);
        window.invalidate();
        HOST.with(|v| v.replace(Some(window)));
        DragAcceptFiles(hwnd, true);
        SetTimer(Some(hwnd), 1, 65, None);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let mut msg = MSG::default();
        loop {
            match GetMessageW(&mut msg, None, 0, 0).0 {
                -1 => return Err(windows::core::Error::from_thread()),
                0 => break,
                _ => {
                    if assistant::keyboard(&msg) {
                        continue;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                    if msg.message == WM_PAINT {
                        drop(warm.take());
                    }
                }
            }
        }
        Ok(())
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_GETMINMAXINFO {
        // SAFETY: the system supplies a writable MINMAXINFO for this message.
        unsafe {
            let size = &mut (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize;
            let dpi = GetDpiForWindow(hwnd).max(96) as i32;
            size.x = size.x.max(420 * dpi / 96);
            size.y = size.y.max(240 * dpi / 96);
        }
        return LRESULT(0);
    }
    if msg == WM_DESTROY {
        unsafe {
            PostQuitMessage(0);
        }
        return LRESULT(0);
    }
    let handled = HOST.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else {
            return false;
        };
        let Some(window) = guard.as_mut() else {
            return false;
        };
        match window.handle(msg, w, l) {
            Ok(false) => return false,
            Ok(true) => {}
            Err(problem) => {
                window.e.work.activity.record(&format!("Error: {problem}"));
                if msg == WM_TIMER && window.e.show_results {
                    window
                        .e
                        .panel("Request failed", vec![Row::new(&problem, "")]);
                }
                window.e.notice = problem;
                window.pending = false;
            }
        }
        if msg != WM_PAINT {
            window.invalidate();
        }
        true
    });
    if handled {
        LRESULT(0)
    } else {
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }
}

impl Window {
    fn invalidate(&mut self) {
        if let Some(panel) = &mut self.assistant {
            panel.zoom(self.e.size);
        }
        self.e.work.activity.record(&self.e.notice);
        let t = self.e.tab();
        let mut title = format!("{}{}", if t.dirty { "●  " } else { "" }, t.name);
        if let Some(root) = self.e.root.file_name() {
            title.push_str(&format!("  —  {}", root.to_string_lossy()));
        }
        title.push_str("  —  Drift");
        unsafe {
            if title != self.title {
                self.title = title;
                let _ = SetWindowTextW(self.hwnd, &HSTRING::from(&self.title));
            }
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }
    fn apply_preferences(&mut self) -> Answer {
        if !self.piped {
            if self.e.options.control && self.controller.is_none() {
                self.controller = Some(control::Channel::listen(&mut self.e)?);
            }
            if !self.e.options.control
                && let Some(mut c) = self.controller.take()
            {
                c.local.close(&mut self.e);
            }
        }
        self.canvas = None;
        self.pending = true;
        self.update_menu()?;
        system::opacity(self.hwnd, self.e.options.opacity);
        if !self.e.language_servers || !self.e.options.get_servers {
            self.e.supply = None;
        }
        if !self.e.language_servers && self.e.lsp {
            self.e.run("lsp.stop", json!({}))?;
        }
        if !self.e.options.recovery {
            self.recovery.clear()?;
        }
        Ok(())
    }
    fn handle(&mut self, msg: u32, w: WPARAM, l: LPARAM) -> Answer<bool> {
        if msg == WM_TIMER
            && let Some(channel) = self.signing.as_ref()
        {
            match channel.try_recv() {
                Ok(result) => {
                    self.signing = None;
                    self.message(&result.unwrap_or_else(|why| format!("Signing failed.\n{why}")));
                    self.e.gate_status()?;
                    return Ok(true);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return Ok(false),
                Err(_) => {
                    self.signing = None;
                    return Err("Signing interrupted.".into());
                }
            }
        }
        if (self.signing.is_some()
            || self
                .assistant
                .as_ref()
                .is_some_and(assistant::Assistant::applying))
            && matches!(
                msg,
                WM_COMMAND
                    | WM_CONTEXTMENU
                    | WM_CLOSE
                    | WM_DROPFILES
                    | WM_KEYDOWN
                    | WM_SYSKEYDOWN
                    | WM_CHAR
                    | WM_LBUTTONDOWN
                    | WM_LBUTTONDBLCLK
            )
        {
            if msg == WM_DROPFILES {
                unsafe {
                    DragFinish(HDROP(w.0 as _));
                }
            }
            self.e.notice = "Finishing approved changes…".into();
            return Ok(true);
        }
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                unsafe {
                    let _ = BeginPaint(self.hwnd, &mut ps);
                }
                let result = self.draw();
                unsafe {
                    let _ = EndPaint(self.hwnd, &ps);
                }
                if let Err(problem) = result {
                    self.canvas = None;
                    self.message(&format!("Cannot draw the editor.\n{problem}"));
                    return Ok(true);
                }
            }
            WM_SIZE | WM_DPICHANGED => {
                if msg == WM_DPICHANGED {
                    // SAFETY: WM_DPICHANGED supplies the recommended RECT.
                    unsafe {
                        let r = *(l.0 as *const RECT);
                        let _ = SetWindowPos(
                            self.hwnd,
                            None,
                            r.left,
                            r.top,
                            r.right - r.left,
                            r.bottom - r.top,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                    self.canvas = None;
                }
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED => {
                self.e.choose_theme(system::light_mode());
                self.canvas = None;
            }
            WM_TIMER => {
                if self.settings_poll.elapsed().as_millis() >= 700 {
                    self.settings_poll = std::time::Instant::now();
                    if self.e.poll_preferences()? {
                        self.apply_preferences()?;
                    }
                }
                if let Some(channel) = self.controller.as_mut()
                    && !self
                        .assistant
                        .as_ref()
                        .is_some_and(assistant::Assistant::applying)
                {
                    match channel.poll(&mut self.e) {
                        Some(true) => self.pending = true,
                        None => {
                            self.controller = None;
                            self.pending = true;
                        }
                        _ => (),
                    }
                }
                if self.e.options.recovery
                    && self.checkpoint.elapsed().as_secs() >= 15
                    && let Some(file) = crate::session::path()
                {
                    self.checkpoint = std::time::Instant::now();
                    if let Err(reason) = self.recovery.checkpoint(&file, &mut self.e) {
                        self.e.notice = format!("Could not update recovery copies · {reason}");
                        self.pending = true;
                    }
                }
                if self
                    .assistant
                    .as_ref()
                    .is_some_and(|a| a.folder != self.e.root)
                {
                    self.assistant = None;
                }
                let chat = self.assistant.as_mut().is_some_and(|p| p.poll(&mut self.e));
                let updated = self.e.poll()?;
                if self.prompt.kind == Some(Command::TaskLine)
                    && (!self.e.show_results
                        || !self.e.heading.starts_with("Task output · Running"))
                {
                    self.prompt = Prompt::default();
                }
                if let Some(decision) = self.e.work.confirm.take() {
                    match decision {
                        Decision::Git(cmd, args, text) if self.confirm(&text) => {
                            self.e.git(cmd, args)?
                        }
                        Decision::Server(edit, text, destructive) if self.confirm(&text) => {
                            self.e.server_edit(edit, destructive)?
                        }
                        _ => {
                            self.e.notice = "Cancelled".into();
                            self.e.show_results = false;
                        }
                    }
                } else if !updated && !self.pending && !chat {
                    return Ok(false);
                }
            }
            WM_CONTEXTMENU if w.0 == self.hwnd.0 as usize => {
                let point = (l.0 != -1).then_some(POINT {
                    x: l.0 as i16 as i32,
                    y: (l.0 >> 16) as i16 as i32,
                });
                self.context_menu(point)?;
            }
            WM_COMMAND => {
                if let Some((cmd, ..)) = COMMANDS.get((w.0 & 0xffff).wrapping_sub(1)) {
                    self.command(*cmd)?
                }
            }
            WM_CLOSE => self.quit()?,
            WM_DROPFILES => {
                let drop = HDROP(w.0 as _);
                let mut paths = vec![];
                unsafe {
                    for i in 0..DragQueryFileW(drop, u32::MAX, None) {
                        let mut buf = vec![0; DragQueryFileW(drop, i, None) as usize + 1];
                        let n = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
                        paths.push(PathBuf::from(String::from_utf16_lossy(&buf[..n])));
                    }
                    DragFinish(drop);
                }
                for p in paths {
                    self.e.open(&p)?;
                }
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => return self.key(w.0 as u16),
            WM_CHAR => self.character(w.0 as u16)?,
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_MOUSEMOVE | WM_LBUTTONUP | WM_MOUSEWHEEL => {
                return self.mouse(msg, w, l);
            }
            WM_CAPTURECHANGED | WM_KILLFOCUS => {
                self.dragging = false;
                self.resizing = None;
                self.tab_drag = None;
                self.tree_drag = None;
                self.surrogate = None;
            }
            WM_ERASEBKGND => {}
            _ => return Ok(false),
        }
        Ok(true)
    }
    fn message(&self, text: &str) {
        unsafe {
            MessageBoxW(Some(self.hwnd), &HSTRING::from(text), w!("Drift"), MB_OK);
        }
    }
    fn confirm(&self, text: &str) -> bool {
        unsafe {
            MessageBoxW(
                Some(self.hwnd),
                &HSTRING::from(text),
                w!("Drift"),
                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
            ) == IDYES
        }
    }
    fn save(hwnd: HWND, e: &mut Editor, ask: bool) -> Answer<bool> {
        if ask || e.tab().path.is_none() {
            let Some(path) = file_dialog(hwnd, Command::SaveAs)? else {
                return Ok(false);
            };
            e.save(Some(&path))?;
        } else {
            e.save(None)?;
        }
        Ok(true)
    }
    fn can_close(hwnd: HWND, e: &mut Editor) -> Answer<bool> {
        if !e.tab().dirty {
            return Ok(true);
        }
        let text = format!("Save changes to {} before closing?", e.tab().name);
        match unsafe {
            MessageBoxW(
                Some(hwnd),
                &HSTRING::from(text),
                w!("Drift"),
                MB_YESNOCANCEL | MB_ICONWARNING,
            )
        } {
            IDYES => Self::save(hwnd, e, false),
            IDNO => Ok(true),
            _ => Ok(false),
        }
    }
    fn recover(&mut self) -> Answer {
        let file = crate::session::path().ok_or("Missing local data folder.")?;
        let count = self.recovery.restore(&file, &mut self.e)?;
        if count > 0 {
            self.message(&format!("Recovered {count} unsaved documents as untitled copies. Use Save As to keep them. The original files are unchanged."));
        } else {
            self.e.notice = "No interrupted sessions found.".into();
        }
        Ok(())
    }
    fn quit(&mut self) -> Answer {
        if self.e.task_running() && !self.confirm("Stop all running project tasks and exit?") {
            return Ok(());
        }
        let session = crate::session::path().filter(|_| self.primary);
        let keep=session.is_some()&&self.e.tabs.iter().any(|t|t.dirty&&t.path.is_none())&&self.confirm("Keep untitled documents as private drafts for the next launch? Choose No to review them separately.");
        let hwnd = self.hwnd;
        if !self.e.with_selections(|e| {
            for index in 0..e.tabs.len() {
                if e.tabs[index].dirty && (!keep || e.tabs[index].path.is_some()) {
                    e.activate(index);
                    if !Self::can_close(hwnd, e)? {
                        return Ok(false);
                    }
                }
            }
            Ok(true)
        })? {
            return Ok(());
        }
        if let Some(path) = session
            && let Err(err) = self.e.keep_session(&path, keep)
        {
            self.message(&format!("Could not save the session.\n{err}"));
            if keep {
                return Ok(());
            }
        }
        if let Err(error) = self.recovery.clear() {
            self.message(&format!(
                "Could not remove recovery copies. They may appear again next time.\n{error}"
            ));
        }
        unsafe {
            DestroyWindow(self.hwnd).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
