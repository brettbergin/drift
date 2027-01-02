use super::*;

pub(super) struct TreeDrag {
    start: (f32, f32),
    source: usize,
    original: PathBuf,
    moved: bool,
}

fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(i32::from(key.0)) < 0 }
}

fn chord(key: VIRTUAL_KEY, ctrl: bool, shift: bool, alt: bool) -> String {
    let mut s = String::new();
    if ctrl {
        s.push_str("Ctrl+")
    }
    if shift {
        s.push_str("Shift+")
    }
    if alt {
        s.push_str("Alt+")
    }
    let name = match key {
        VK_OEM_PLUS | VK_ADD => "=",
        VK_OEM_MINUS | VK_SUBTRACT => "-",
        VK_OEM_2 => "/",
        VK_OEM_4 => "[",
        VK_OEM_6 => "]",
        VK_TAB => "Tab",
        VK_OEM_COMMA => ",",
        VK_SPACE => "Space",
        VK_OEM_PERIOD => ".",
        VK_OEM_5 => "\\",
        _ if (VK_F1.0..=VK_F12.0).contains(&key.0) => {
            return format!("{s}F{}", key.0 - VK_F1.0 + 1);
        }
        VK_UP => "Up",
        VK_DOWN => "Down",
        VK_RIGHT => "Right",
        VK_LEFT => "Left",
        _ if (0x30..=0x5A).contains(&key.0) => {
            s.push(key.0 as u8 as char);
            return s;
        }
        _ => return String::new(),
    };
    s.push_str(name);
    s
}

impl Window {
    fn binding(&self, shortcut: &str) -> Option<usize> {
        if shortcut.is_empty() {
            return None;
        }
        if let Some(index) = self.keys.iter().position(|key| key == shortcut) {
            return Some(index);
        }
        // Accept a literal Ctrl++ as well as Ctrl+=, unless remapped.
        if shortcut == "Ctrl+Shift+=" {
            return self
                .keys
                .iter()
                .position(|key| key == "Ctrl+=")
                .filter(|&index| COMMANDS[index].0 == Command::ZoomIn);
        }
        None
    }

    // Only route zoom bindings through the editor while typing into another control.
    pub(super) fn zoom_command(&self, key: VIRTUAL_KEY) -> Option<usize> {
        if !held(VK_CONTROL) {
            return None;
        }
        let index = self.binding(&chord(key, true, held(VK_SHIFT), held(VK_MENU)))?;
        matches!(
            COMMANDS[index].0,
            Command::ZoomIn | Command::ZoomOut | Command::ZoomReset
        )
        .then_some(index + 1)
    }

    pub(super) fn key(&mut self, k: u16) -> Answer<bool> {
        let key = VIRTUAL_KEY(k);
        let (ctrl, shift, alt) = (held(VK_CONTROL), held(VK_SHIFT), held(VK_MENU));
        if self.prompt.kind == Some(Command::TaskLine) && ctrl && !alt {
            match key {
                VK_D => {
                    if !self.prompt.text.is_empty() {
                        self.e.task_input(Some(&self.prompt.text))?;
                    }
                    self.e.task_input(None)?;
                    self.prompt = Prompt::default();
                    return Ok(true);
                }
                VK_C => {
                    if self.confirm("Stop the selected task and its subprocesses?") {
                        self.e.stop_task();
                        self.prompt = Prompt::default();
                    }
                    return Ok(true);
                }
                _ => {}
            }
        }
        if self.prompt.kind == Some(Command::Keys)
            && let Some(name) = self.prompt.replace.clone()
        {
            if self.e.work.graph.is_some() && !ctrl && !alt {
                match key {
                    VK_ESCAPE => {
                        self.e.work.graph = None;
                        self.e.notice.clear();
                    }
                    VK_LEFT => self.e.pan_graph(-72., 0.),
                    VK_RIGHT => self.e.pan_graph(72., 0.),
                    VK_UP => self.e.pan_graph(0., -72.),
                    VK_DOWN => self.e.pan_graph(0., 72.),
                    _ => return Ok(true),
                }
                return Ok(true);
            }
            if let Some(index) = self.e.work.side_focus
                && !ctrl
                && !alt
            {
                let step = if self.e.show_results {
                    paint::RESULT
                } else {
                    paint::TREE
                };
                let capacity = self
                    .canvas
                    .as_ref()
                    .map_or(1, |c| ((c.h - paint::BAR - paint::STATUS) / step) as usize)
                    .max(1);
                let delta = match key {
                    VK_UP => -1,
                    VK_DOWN => 1,
                    VK_PRIOR => -(capacity as isize),
                    VK_NEXT => capacity as isize,
                    VK_HOME => isize::MIN,
                    VK_END => isize::MAX,
                    VK_ESCAPE => {
                        self.e.work.side_focus = None;
                        self.e.notice.clear();
                        return Ok(true);
                    }
                    VK_RETURN => {
                        self.e.notice.clear();
                        if self.e.show_results {
                            self.e.work.side_focus = None;
                            self.visit_row(index)?;
                        } else {
                            let file = self
                                .e
                                .tree
                                .get(index)
                                .is_some_and(|n| n.entry.kind == drift_shell::tree::Kind::File);
                            self.e.select_tree(index, false, false)?;
                            self.e.expand(index)?;
                            if file {
                                self.e.work.side_focus = None;
                            }
                        }
                        return Ok(true);
                    }
                    VK_SPACE if !self.e.show_results => {
                        self.e.select_tree(index, true, false)?;
                        return Ok(true);
                    }
                    VK_APPS => return Ok(false),
                    VK_F10 if shift => {
                        self.context_menu(None)?;
                        return Ok(true);
                    }
                    _ => return Ok(true),
                };
                self.e.move_sidebar(&mut self.side_top, capacity, delta);
                return Ok(true);
            }
            let shortcut = chord(key, ctrl, shift, alt);
            let value = match key {
                VK_ESCAPE => {
                    self.prompt = Prompt::default();
                    return Ok(true);
                }
                VK_BACK => Some(String::new()),
                VK_DELETE => None,
                _ if !shortcut.is_empty() && (ctrl || alt || (VK_F1.0..=VK_F12.0).contains(&k)) => {
                    Some(shortcut)
                }
                _ => return Ok(true),
            };
            self.prompt = Prompt::default();
            self.bind(name, value)?;
            return Ok(true);
        }
        if self.prompt.kind.is_some()
            && let Some(id) = self.zoom_command(key)
        {
            self.command(COMMANDS[id - 1].0)?;
            return Ok(true);
        }
        if self.prompt.kind.is_some() {
            let p = &mut self.prompt;
            let last = p.choices.len().saturating_sub(1);
            match key {
                VK_ESCAPE => self.prompt = Prompt::default(),
                VK_RETURN => self.submit()?,
                VK_UP => p.selected = p.selected.saturating_sub(1),
                VK_DOWN => p.selected = (p.selected + 1).min(last),
                VK_BACK => {
                    if p.select_all || ctrl {
                        p.text.clear();
                    } else {
                        p.text.pop();
                    }
                    p.select_all = false;
                    self.choices()?;
                }
                VK_A if ctrl => p.select_all = true,
                VK_V if ctrl => {
                    let s = clipboard(self.hwnd, None)?;
                    if p.select_all {
                        p.text.clear();
                    }
                    p.select_all = false;
                    p.text
                        .extend(s.lines().next().unwrap_or("").chars().take(4096));
                    self.choices()?;
                }
                VK_F4 if alt => self.quit()?,
                _ => return Ok(false),
            }
            return Ok(true);
        }
        if self.e.work.graph.is_some() && !ctrl && !alt {
            match key {
                VK_ESCAPE => {
                    self.e.work.graph = None;
                    self.e.notice.clear();
                }
                VK_LEFT => self.e.pan_graph(-72., 0.),
                VK_RIGHT => self.e.pan_graph(72., 0.),
                VK_UP => self.e.pan_graph(0., -72.),
                VK_DOWN => self.e.pan_graph(0., 72.),
                _ => return Ok(true),
            }
            return Ok(true);
        }
        let shortcut = chord(key, ctrl, shift, alt);
        if let Some(i) = self.binding(&shortcut) {
            self.command(COMMANDS[i].0)?;
            return Ok(true);
        }
        if !shortcut.is_empty()
            && (ctrl || alt || (VK_F1.0..=VK_F12.0).contains(&k))
            && let Some(channel) = &mut self.controller
            && self.e.options.keys.iter().any(|(name, value)| {
                *value == shortcut
                    && name
                        .strip_prefix("feature.")
                        .is_some_and(|id| channel.local.server.invoke(id))
            })
        {
            return Ok(true);
        }
        if ctrl && shift && key == VK_Z {
            self.command(Command::Redo)?;
            return Ok(true);
        }
        if alt {
            return Ok(false);
        }
        let motion = match key {
            VK_LEFT => {
                if ctrl {
                    "word_left"
                } else {
                    "left"
                }
            }
            VK_RIGHT => {
                if ctrl {
                    "word_right"
                } else {
                    "right"
                }
            }
            VK_UP => "up",
            VK_DOWN => "down",
            VK_PRIOR => "page_up",
            VK_NEXT => "page_down",
            VK_HOME => {
                if ctrl {
                    "document_start"
                } else {
                    "line_start"
                }
            }
            VK_END => {
                if ctrl {
                    "document_end"
                } else {
                    "line_end"
                }
            }
            _ => "",
        };
        if !motion.is_empty() {
            self.e.action(
                "cursor.move",
                json!({"motion":motion,"extend":shift,"lines":self.e.height}),
            )?;
            return Ok(true);
        }
        match key {
            VK_BACK | VK_DELETE => {
                let what = match (key == VK_BACK, ctrl) {
                    (true, true) => "word_backward",
                    (true, false) => "backward",
                    (false, true) => "word_forward",
                    _ => "forward",
                };
                self.e.action("edit.delete", json!({"what":what}))?;
            }
            VK_RETURN => {
                self.e.action("edit.newline", json!({}))?;
            }
            VK_TAB => {
                if shift {
                    self.command(Command::Outdent)?
                } else if !self.e.selected()?.is_empty() {
                    self.command(Command::Indent)?
                } else {
                    self.e.insert("\t")?
                }
            }
            VK_ESCAPE => {
                if !self.e.back_review() {
                    self.e.action("cursor.keep_primary", json!({}))?;
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
    pub(super) fn character(&mut self, unit: u16) -> Answer {
        if self.e.work.side_focus.is_some() && self.prompt.kind.is_none() {
            return Ok(());
        }
        if self.e.work.graph.is_some()
            || unit < 32
            || unit == 127
            || (held(VK_CONTROL) && !held(VK_MENU))
        {
            return Ok(());
        }
        if (0xd800..=0xdbff).contains(&unit) {
            self.surrogate = Some(unit);
            return Ok(());
        }
        let units = self.surrogate.take().into_iter().chain([unit]);
        let text = char::decode_utf16(units).flatten().collect::<String>();
        if text.is_empty() {
            return Ok(());
        }
        if self.prompt.kind.is_some() {
            if self.prompt.select_all {
                self.prompt.text.clear();
            }
            self.prompt.select_all = false;
            if self.prompt.text.len() < 4096 {
                self.prompt.text.push_str(&text);
                self.choices()?;
            }
        } else {
            self.e.insert(&text)?;
        }
        Ok(())
    }

    fn tree_motion(&mut self, msg: u32, l: LPARAM) -> Answer<bool> {
        let mut drag = self.tree_drag.take().unwrap();
        if msg == WM_LBUTTONUP {
            // SAFETY: release our capture before opening a confirmation dialog.
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        let Some(canvas) = &self.canvas else {
            if msg != WM_LBUTTONUP {
                self.tree_drag = Some(drag);
            }
            return Ok(true);
        };
        let x = l.0 as i16 as f32 / canvas.scale;
        let y = (l.0 >> 16) as i16 as f32 / canvas.scale;
        drag.moved |= (drag.start.0 - x).abs().max((drag.start.1 - y).abs()) >= 5.;
        if msg == WM_MOUSEMOVE {
            self.tree_drag = Some(drag);
            return Ok(false);
        }
        if self.e.show_results
            || !(0.0..canvas.side).contains(&x)
            || !(paint::BAR..canvas.h - paint::STATUS).contains(&y)
            || !self.e.marked.contains(&drag.original)
        {
            return Ok(true);
        }
        let row = self.side_top + ((y - paint::BAR) / paint::TREE) as usize;
        if !drag.moved && row == drag.source {
            if self
                .e
                .tree
                .get(row)
                .is_some_and(|n| self.e.folders[n.folder].1.join(&n.entry.path) == drag.original)
            {
                self.e.select_tree(row, false, false)?;
                self.e.expand(row)?;
            }
        } else if row != drag.source && row < self.e.tree.len() {
            let plan = self.e.drop_plan(row)?;
            let paths = plan
                .iter()
                .take(12)
                .map(|(_, name)| name.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            if self.confirm(&format!(
                "Move {} selected item(s) to these project paths?\n\n{paths}",
                plan.len()
            )) {
                self.e.move_drop(&plan)?;
                self.side_top = 0;
            }
        }
        Ok(true)
    }

    pub(super) fn mouse(&mut self, msg: u32, w: WPARAM, l: LPARAM) -> Answer<bool> {
        if matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_MOUSEWHEEL) {
            self.e.work.side_focus = None;
        }
        if let Some(handle) = self.resizing.as_ref()
            && matches!(msg, WM_MOUSEMOVE | WM_LBUTTONUP)
        {
            if let Some(c) = self.canvas.as_ref() {
                self.e.drag_split(
                    handle,
                    l.0 as i16 as f32 / c.scale,
                    (l.0 >> 16) as i16 as f32 / c.scale,
                );
            }
            if msg == WM_LBUTTONUP {
                self.resizing = None;
                unsafe {
                    let _ = ReleaseCapture();
                }
            }
            return Ok(true);
        }
        if self.tree_drag.is_some() && matches!(msg, WM_MOUSEMOVE | WM_LBUTTONUP) {
            return self.tree_motion(msg, l);
        }
        if self.tab_drag.is_some() && matches!(msg, WM_MOUSEMOVE | WM_LBUTTONUP) {
            if msg == WM_LBUTTONUP {
                let view = self.tab_drag.take();
                unsafe {
                    let _ = ReleaseCapture();
                }
                if view == Some(self.e.tab().view)
                    && let Some(canvas) = &self.canvas
                {
                    let x = l.0 as i16 as f32 / canvas.scale;
                    let y = (l.0 >> 16) as i16 as f32 / canvas.scale;
                    if let Some(frame) = canvas.frame(x, y)
                        && y < frame.y0 + paint::BAR
                    {
                        self.e.move_to_group(frame.id)?;
                        if let Some(&(_, _, index, _)) = canvas
                            .tabs
                            .iter()
                            .find(|(a, b, _, id)| *id == frame.id && x >= *a && x < *b)
                        {
                            self.e.reorder(index)?;
                        }
                    }
                }
            }
            return Ok(true);
        }
        if msg == WM_LBUTTONUP {
            if self.dragging {
                unsafe {
                    let _ = ReleaseCapture();
                }
                self.dragging = false;
            }
            return Ok(true);
        }
        if msg == WM_MOUSEMOVE && !self.dragging {
            return Ok(false);
        }
        let mut point = POINT {
            x: l.0 as i16 as i32,
            y: (l.0 >> 16) as i16 as i32,
        };
        if msg == WM_MOUSEWHEEL {
            unsafe {
                let _ = ScreenToClient(self.hwnd, &mut point);
            }
        }
        let Some(canvas) = &self.canvas else {
            return Ok(false);
        };
        let (x, y) = (point.x as f32 / canvas.scale, point.y as f32 / canvas.scale);
        let side = canvas.side;
        if self.e.work.graph.is_some() {
            if x >= side && y >= paint::BAR && y < canvas.h - paint::STATUS {
                if msg == WM_MOUSEWHEEL {
                    let delta = if (w.0 >> 16) as i16 > 0 { -65. } else { 65. };
                    if held(VK_SHIFT) {
                        self.e.pan_graph(delta, 0.);
                    } else {
                        self.e.pan_graph(0., delta);
                    }
                } else if msg == WM_LBUTTONDOWN {
                    self.e
                        .graph_click(f64::from(x - side), f64::from(y - paint::BAR))?;
                }
                return Ok(true);
            } else if msg == WM_LBUTTONDOWN {
                self.e.work.graph = None;
            }
        }
        let frame = if self.dragging {
            canvas
                .frames
                .iter()
                .copied()
                .find(|f| f.id == self.e.focused())
        } else {
            canvas.frame(x, y)
        };
        let preview = x >= canvas.divider && self.e.tab().preview;
        if msg == WM_MOUSEWHEEL {
            let direction = if (w.0 >> 16) as i16 > 0 { -1isize } else { 1 };
            if self.prompt.kind.is_some() {
                self.prompt.selected = self
                    .prompt
                    .selected
                    .saturating_add_signed(direction)
                    .min(self.prompt.choices.len().saturating_sub(1));
            } else if held(VK_CONTROL) {
                self.command(if direction > 0 {
                    Command::ZoomOut
                } else {
                    Command::ZoomIn
                })?;
            } else if x < side {
                let n = if self.e.show_results {
                    self.e.rows.len()
                } else {
                    self.e.tree.len()
                };
                self.side_top = self
                    .side_top
                    .saturating_add_signed(direction * 3)
                    .min(n.saturating_sub(1));
            } else if preview {
                let t = self.e.active();
                t.preview_scroll =
                    (t.preview_scroll + direction as f32 * 60.).clamp(0., canvas.preview_end);
            } else if let Some(f) = frame
                && f.id != self.e.focused()
            {
                self.e.scroll_pane(f.id, direction as i64 * 3);
            } else if held(VK_SHIFT) && !self.e.options.wrap {
                self.e.active().left = self
                    .e
                    .tab()
                    .left
                    .saturating_add_signed(direction as i32 * 6);
            } else {
                let t = self.e.active();
                t.top = t
                    .top
                    .saturating_add_signed(direction as i64 * 3)
                    .min(t.lines.saturating_sub(1));
            }
            return Ok(true);
        }
        if self.prompt.kind.is_some() {
            if let Some(index) = canvas.choice_at(x, y) {
                self.prompt.selected = index;
                self.submit()?;
            } else if y > 110. {
                self.prompt = Prompt::default();
            }
            return Ok(true);
        }
        if msg == WM_LBUTTONDOWN && x < 94. && y >= canvas.h - paint::STATUS {
            self.show_activity()?;
            return Ok(true);
        }
        if msg == WM_LBUTTONDOWN && x < 151. && y >= canvas.h - paint::STATUS {
            self.context_menu(None)?;
            return Ok(true);
        }
        if !self.dragging {
            if x < side {
                if y < paint::BAR {
                    self.command(if self.e.show_results {
                        Command::Explorer
                    } else {
                        Command::Folder
                    })?;
                } else if self.e.show_results {
                    self.visit_row(self.side_top + ((y - paint::BAR) / paint::RESULT) as usize)?;
                } else if self.e.workspace.is_some() {
                    let index = self.side_top + ((y - paint::BAR) / paint::TREE) as usize;
                    let add = held(VK_CONTROL);
                    let extend = held(VK_SHIFT);
                    if !add
                        && !extend
                        && msg == WM_LBUTTONDOWN
                        && let Some(node) = self.e.tree.get(index)
                        && !node.entry.path.is_empty()
                    {
                        let original = self.e.folders[node.folder].1.join(&node.entry.path);
                        if !self.e.marked.contains(&original) {
                            self.e.select_tree(index, false, false)?;
                        }
                        self.tree_drag = Some(TreeDrag {
                            start: (x, y),
                            source: index,
                            original,
                            moved: false,
                        });
                        // SAFETY: the window owns this input sequence until button up or capture loss.
                        unsafe {
                            let _ = SetCapture(self.hwnd);
                        }
                    } else {
                        self.e.select_tree(index, add, extend)?;
                        if !add && !extend {
                            self.e.expand(index)?;
                        }
                    }
                } else if y < 90. {
                    self.command(Command::Folder)?;
                } else if y < 128. {
                    self.command(Command::Open)?;
                } else {
                    self.command(Command::Palette)?;
                }
                return Ok(true);
            }
            if y > canvas.h - paint::STATUS {
                self.command(Command::Go)?;
                return Ok(true);
            }
            if preview {
                return Ok(true);
            }
            if msg == WM_LBUTTONDOWN
                && let Some(handle) = canvas.handles.iter().find(|v| v.hit(x, y))
            {
                self.resizing = Some(handle.clone());
                unsafe {
                    let _ = SetCapture(self.hwnd);
                }
                return Ok(true);
            }
            let Some(f) = frame else { return Ok(true) };
            if self.e.focused() != f.id {
                self.e.focus_group(f.id)?;
            }
            if y < f.y0 + paint::BAR {
                if let Some(&(left, right, index, _)) = canvas
                    .tabs
                    .iter()
                    .find(|(a, b, _, id)| *id == f.id && x >= *a && x < *b)
                {
                    self.e.activate(index);
                    if x >= right - 25. && x >= left {
                        self.command(Command::Close)?;
                    } else if msg == WM_LBUTTONDOWN {
                        self.tab_drag = Some(self.e.tab().view);
                        unsafe {
                            let _ = SetCapture(self.hwnd);
                        }
                    }
                } else {
                    self.command(Command::New)?;
                }
                return Ok(true);
            }
            if x > f.x1 - 12. {
                let (start, end) = (f.y0 + paint::BAR, f.y1);
                let fraction = ((y - start) / (end - start).max(1.)).clamp(0., 1.);
                self.e.active().top =
                    (fraction * self.e.tab().lines.saturating_sub(1) as f32) as u64;
                return Ok(true);
            }
        }
        let Some(f) = frame else { return Ok(true) };
        let pane_left = f.x0;
        if let Some((line, column)) = canvas.hit(x, y, f.id) {
            if x < pane_left + paint::GUTTER && !self.dragging {
                if x > pane_left + paint::GUTTER - 20. {
                    self.e.action("fold.toggle", json!({"line":line}))?;
                } else {
                    self.e
                        .action("cursor.select_line", json!({"line":line,"column":0}))?;
                }
            } else {
                let cmd = if msg == WM_LBUTTONDBLCLK {
                    "cursor.select_word"
                } else if held(VK_MENU) && !self.dragging {
                    "cursor.add"
                } else {
                    "cursor.set"
                };
                self.e.action(
                    cmd,
                    json!({"line":line,"column":column,"extend":self.dragging||held(VK_SHIFT)}),
                )?;
                if msg == WM_LBUTTONDOWN {
                    self.dragging = true;
                    unsafe {
                        let _ = SetCapture(self.hwnd);
                    }
                }
            }
        }
        Ok(true)
    }
}

#[test]
fn all_default_shortcuts_are_reachable_and_unambiguous() {
    let mut available = std::collections::HashSet::new();
    for key in 0..=255 {
        for mods in 0..8 {
            available.insert(chord(
                VIRTUAL_KEY(key),
                mods & 1 != 0,
                mods & 2 != 0,
                mods & 4 != 0,
            ));
        }
    }
    let mut used = std::collections::HashSet::new();
    for (_, _, title, key) in COMMANDS {
        if !key.is_empty() {
            assert!(
                available.contains(*key),
                "Unreachable shortcut for {title} ({key})"
            );
            assert!(used.insert(key), "Duplicate shortcut for {title} ({key})");
        }
    }
}
