//! Render plain text first, then format character ranges from the shared
//! Markdown parser. Untrusted content never becomes RTF or active links.
use super::*;
use drift_shell::markdown::{Style, styled};
use windows::Win32::{
    System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    UI::Controls::RichEdit::{
        CFE_BOLD, CFE_ITALIC, CFM_BOLD, CFM_COLOR, CFM_FACE, CFM_ITALIC, CFM_SIZE, CHARFORMATW,
        EM_EXLIMITTEXT, EM_SETCHARFORMAT, SCF_SELECTION,
    },
};
pub(super) fn load() -> bool {
    static LOADED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // SAFETY: fixed system module. Keep it loaded for the control's lifetime.
    *LOADED.get_or_init(|| unsafe {
        LoadLibraryExW(w!("Msftedit.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).is_ok()
    })
}
impl Assistant {
    pub(super) fn formatted(&self) -> bool {
        self.rich
            && self.conversation
            && self.review.step == Step::Idle
            && self.index(Mode) == 0
            && self.inspecting.is_none()
            && !self.review.turns.is_empty()
    }
    pub(super) fn markdown(&self) {
        let mut text = String::new();
        let mut styles = Vec::new();
        let mut offset = 0usize;
        let mut colors = vec![];
        for (index, turn) in self.review.turns.iter().enumerate() {
            let question = turn["user"].as_str().unwrap_or("");
            let model = turn["model"].as_str().unwrap_or("");
            styles.push((offset, offset + 3, Style::Strong));
            let head = format!("You\n{question}\n\n");
            text.push_str(&head);
            offset += head.encode_utf16().count();
            let head = format!("Drift   ·   {model}\n");
            styles.push((
                offset,
                offset + head.encode_utf16().count() - 1,
                Style::Strong,
            ));
            offset += head.encode_utf16().count();
            text.push_str(&head);
            if let Some(spans) = self.review.colors.get(index) {
                colors.extend(
                    spans
                        .iter()
                        .map(|&(a, b, role)| (offset + a, offset + b, role)),
                );
            }
            let body = styled(turn["assistant"].as_str().unwrap_or(""));
            let mut indices = vec![offset];
            for c in body.text.chars() {
                offset += c.len_utf16();
                indices.push(offset);
            }
            for run in body.runs {
                if let (Some(&a), Some(&b)) = (indices.get(run.start), indices.get(run.end)) {
                    styles.push((a, b, run.style));
                }
            }
            text.push_str(&body.text);
            text.push_str("\n\n");
            offset += 2;
        }
        self.send(AnswerView, WM_SETREDRAW, 0, 0);
        self.send(AnswerView, EM_EXLIMITTEXT, 0, 16 * 1024 * 1024);
        self.set(AnswerView, &text);
        for (start, end, style) in styles.into_iter().take(8192) {
            let mut format = CHARFORMATW {
                cbSize: size_of::<CHARFORMATW>() as u32,
                ..Default::default()
            };
            match style {
                Style::Strong | Style::Heading => {
                    format.dwMask = CFM_BOLD;
                    format.dwEffects = CFE_BOLD;
                    if style == Style::Heading {
                        format.dwMask |= CFM_SIZE;
                        format.yHeight = 300;
                    }
                }
                Style::Emphasis => {
                    format.dwMask = CFM_ITALIC;
                    format.dwEffects = CFE_ITALIC;
                }
                Style::Block(_) | Style::Table | Style::Code => {
                    format.dwMask = CFM_FACE;
                    let face: Vec<_> = "Consolas".encode_utf16().collect();
                    format.szFaceName[..face.len()].copy_from_slice(&face);
                }
                _ => continue,
            }
            self.send(AnswerView, EM_SETSEL, start, end as isize);
            self.send(
                AnswerView,
                EM_SETCHARFORMAT,
                SCF_SELECTION as usize,
                std::ptr::from_ref(&format) as isize,
            );
        }
        if let Some(theme) = theme::named("Drift Light") {
            for (a, b, role) in colors.into_iter().take(8192) {
                let c = theme.role_color(role);
                let format = CHARFORMATW {
                    cbSize: size_of::<CHARFORMATW>() as u32,
                    dwMask: CFM_COLOR,
                    crTextColor: COLORREF(u32::from_le_bytes([c.r, c.g, c.b, 0])),
                    ..Default::default()
                };
                self.send(AnswerView, EM_SETSEL, a, b as isize);
                self.send(
                    AnswerView,
                    EM_SETCHARFORMAT,
                    SCF_SELECTION as usize,
                    std::ptr::from_ref(&format) as isize,
                );
            }
        }
        self.send(AnswerView, EM_SETSEL, offset, offset as isize);
        self.send(AnswerView, EM_SCROLLCARET, 0, 0);
        self.send(AnswerView, WM_SETREDRAW, 1, 0);
        unsafe {
            let _ = InvalidateRect(Some(self.get(AnswerView)), None, true);
        }
    }
}
