//! Render only the kernel's visible rows. DirectWrite shapes the whole
//! line and supplies the same cluster boundaries for drawing and clicks.
use super::*;
use drift_kernel::{self as kernel, ViewLine, Viewport};
use theme::{Rgb, ThemeColors};
use windows::Win32::Foundation::D2DERR_RECREATE_TARGET;
use windows::Win32::Graphics::{
    Direct2D::{Common::*, *},
    DirectWrite::*,
    Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
};
use windows::core::{BOOL, PCWSTR};
use windows_numerics::Vector2;

pub const BAR: f32 = 40.;
pub const TREE: f32 = 26.;
pub const RESULT: f32 = 44.;
pub const STATUS: f32 = 28.;
pub const GUTTER: f32 = 76.;
const CHOICE: f32 = 34.;
const LIST_TOP: f32 = 116.;

struct Preview {
    key: (u64, u64, u32, bool),
    layout: IDWriteTextLayout,
    height: f32,
}

struct Line {
    group: usize,
    layout: IDWriteTextLayout,
    number: u64,
    first: u64,
    clusters: Vec<DWRITE_CLUSTER_METRICS>,
    x: f32,
}
pub(super) struct Canvas {
    target: ID2D1HwndRenderTarget,
    write: IDWriteFactory,
    normal: IDWriteTextFormat,
    small: IDWriteTextFormat,
    bold: IDWriteTextFormat,
    code: IDWriteTextFormat,
    mono: HSTRING,
    cursor: String,
    editor_size: f32,
    size: f32,
    step: f32,
    cell: f32,
    pad_x: f32,
    pad_y: f32,
    pub scale: f32,
    pub w: f32,
    pub h: f32,
    pub side: f32,
    pub divider: f32,
    pub frames: Vec<Frame>,
    pub handles: Vec<Handle>,
    group: usize,
    limits: (f32, f32),
    pending: bool,
    pub preview_end: f32,
    preview: Option<Preview>,
    area: (f32, f32),
    pub tabs: Vec<(f32, f32, usize, usize)>,
    lines: Vec<Line>,
    choices: Vec<(D2D_RECT_F, usize)>,
}
fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}
fn color(c: Rgb) -> D2D1_COLOR_F {
    let (r, g, b) = c.fractions();
    D2D1_COLOR_F { r, g, b, a: 1. }
}

impl Window {
    pub(super) fn draw(&mut self) -> WinResult<()> {
        let mut r = RECT::default();
        unsafe {
            GetClientRect(self.hwnd, &mut r)?;
        }
        if r.right <= 0 || r.bottom <= 0 {
            return Ok(());
        }
        let dock = self
            .assistant
            .as_mut()
            .map_or(0, |p| p.dock(self.hwnd, self.e.assistant_width));
        if self
            .canvas
            .as_mut()
            .is_none_or(|c| c.editor_size != self.e.size || !c.fits(self.hwnd, r, dock))
        {
            self.canvas = Some(Canvas::new(self.hwnd, &self.e, r, dock)?);
        }
        let c = self.canvas.as_mut().unwrap();
        c.w = (r.right - dock) as f32 / c.scale;
        let e = &mut self.e;
        c.side = if e.sidebar {
            crate::editor::panel_width(c.w, e.show_results)
        } else {
            0.
        };
        if c.side == 0. {
            e.work.side_focus = None;
        }
        if e.work.side_focus.is_some() {
            let step = if e.show_results { RESULT } else { TREE };
            e.move_sidebar(
                &mut self.side_top,
                ((c.h - BAR - STATUS) / step) as usize,
                0,
            );
        } else if e.show_results {
            self.side_top = self.side_top.min(e.rows.len().saturating_sub(1));
        }
        let two = e.tab().preview && c.w - c.side >= 460.;
        c.divider = if two { (c.side + c.w) * 0.5 } else { c.w };
        (c.frames, c.handles) = e.pane_rects(c.side, c.divider, c.h - STATUS);
        let active = c
            .frames
            .iter()
            .find(|r| r.id == e.focused())
            .unwrap_or(&c.frames[0]);
        let (width, height) = (active.x1 - active.x0, active.y1 - active.y0 - BAR);
        let narrow = c.frames.iter().map(|f| f.x1 - f.x0).fold(width, f32::min);
        let short = c
            .frames
            .iter()
            .map(|f| f.y1 - f.y0 - BAR)
            .fold(height, f32::min);
        c.pad_x = (e.options.padding_x as f32).min(((narrow - GUTTER - 80.) / 2.).max(0.));
        c.pad_y = (e.options.padding_y as f32).min(((short - c.step * 2.) / 2.).max(0.));
        e.height = ((height - 2. * c.pad_y) / c.step).floor().max(1.) as u64;
        e.width = ((width - GUTTER - 20. - 2. * c.pad_x) / c.cell)
            .floor()
            .max(5.) as u64;
        if two && e.tab().preview {
            if let Err(err) = c.prepare_preview(e) {
                e.active().preview = false;
                c.preview = None;
                c.divider = c.w;
                e.notice = format!("Could not render preview · {err}");
            }
        } else {
            c.preview = None;
        }
        let view = e.viewport(e.height as u32 + 1);
        c.pending = view.pending;
        unsafe {
            c.target.BeginDraw();
        }
        let result = c.paint(e, &view, &self.prompt, self.side_top);
        self.pending = c.pending;
        let end = unsafe { c.target.EndDraw(None, None) };
        // The graphics device was reset, as when its driver is updated:
        // nothing is wrong, and the next frame is drawn on a new target.
        if end
            .as_ref()
            .is_err_and(|why| why.code() == D2DERR_RECREATE_TARGET)
        {
            self.canvas = None;
            self.pending = true;
            return Ok(());
        }
        result.and(end)
    }
}
/// Loads the graphics driver, most of what the first frame waits for,
/// while the editor is being made ready. It stays loaded for as long as
/// something uses it: until what is given back is dropped.
pub(super) fn warm() -> std::sync::mpsc::Sender<()> {
    let (until, drawn) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // SAFETY: the factory and its target never leave this thread.
        // Failing costs only the time that would have been saved.
        let _held = unsafe {
            D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).and_then(
                |factory| {
                    factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                        r#type: D2D1_RENDER_TARGET_TYPE_HARDWARE,
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_IGNORE,
                        },
                        ..Default::default()
                    })
                },
            )
        };
        let _ = drawn.recv();
    });
    until
}

impl Canvas {
    /// Whether it can draw a window of `r`, made that size if it is not.
    /// A new target for each step of a window being resized is slow.
    fn fits(&mut self, hwnd: HWND, r: RECT, dock: i32) -> bool {
        if self.scale != Self::screen_scale(hwnd, self.editor_size, r, dock) {
            return false;
        }
        let (w, h) = (r.right as f32 / self.scale, r.bottom as f32 / self.scale);
        // The editor's logical width excludes the dock. The render target
        // always covers the full client area and clips child controls.
        let actual = unsafe { self.target.GetPixelSize() };
        if actual.width == r.right as u32 && actual.height == r.bottom as u32 {
            return true;
        }
        let pixels = D2D_SIZE_U {
            width: r.right as u32,
            height: r.bottom as u32,
        };
        (self.w, self.h) = (w, h);
        // SAFETY: the target is used on this thread only.
        unsafe { self.target.Resize(&pixels) }.is_ok()
    }
    fn screen_scale(hwnd: HWND, size: f32, r: RECT, dock: i32) -> f32 {
        // At large zoom a small window still needs space for the prompt
        // and one result. Keep scaling the document beyond that point.
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
        let room = (r.bottom as f32 / 164.).min((r.right - dock) as f32 / 260.);
        ui_scale(size, dpi).min(room.max(dpi / 96.))
    }
    fn new(hwnd: HWND, editor: &Editor, r: RECT, dock: i32) -> WinResult<Self> {
        let scale = Self::screen_scale(hwnd, editor.size, r, dock);
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
        let size = editor.size * (dpi / 96.) / scale;
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let dpi = 96. * scale;
            let target = factory.CreateHwndRenderTarget(
                &D2D1_RENDER_TARGET_PROPERTIES {
                    dpiX: dpi,
                    dpiY: dpi,
                    ..Default::default()
                },
                &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd,
                    pixelSize: D2D_SIZE_U {
                        width: r.right as u32,
                        height: r.bottom as u32,
                    },
                    ..Default::default()
                },
            )?;
            let mut collection = None;
            write.GetSystemFontCollection(&mut collection, false)?;
            let pick = |fonts: &[PCWSTR]| {
                for &font in fonts {
                    let mut index = 0;
                    let mut found = BOOL(0);
                    if let Some(fc) = &collection
                        && fc.FindFamilyName(font, &mut index, &mut found).is_ok()
                        && found.as_bool()
                    {
                        return font;
                    }
                }
                fonts[0]
            };
            let requested = HSTRING::from(if editor.options.family.is_empty() {
                "Consolas"
            } else {
                &editor.options.family
            });
            let mono = pick(&[
                PCWSTR(requested.as_ptr()),
                w!("Consolas"),
                w!("Cascadia Mono"),
                w!("Liberation Mono"),
                w!("DejaVu Sans Mono"),
                w!("Courier New"),
            ]);
            let ui = pick(&[w!("Segoe UI"), w!("DejaVu Sans"), w!("Arial")]);
            let format = |font: PCWSTR,
                          px: f32,
                          weight: DWRITE_FONT_WEIGHT|
             -> WinResult<IDWriteTextFormat> {
                let f = write.CreateTextFormat(
                    font,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    px,
                    w!("en-US"),
                )?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                Ok(f)
            };
            let code = format(mono, size, DWRITE_FONT_WEIGHT_NORMAL)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            write
                .CreateTextLayout(&[77], &code, 200., 80.)?
                .GetMetrics(&mut metrics)?;
            let cell = metrics.width.max(4.);
            code.SetIncrementalTabStop(cell * 4.)?;
            let normal = format(ui, 13., DWRITE_FONT_WEIGHT_NORMAL)?;
            let small = format(ui, 11.5, DWRITE_FONT_WEIGHT_NORMAL)?;
            let bold = format(ui, 12., DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
            Ok(Self {
                target,
                write,
                code,
                mono: mono.to_hstring(),
                cursor: editor.options.cursor.clone(),
                normal,
                small,
                bold,
                editor_size: editor.size,
                size,
                scale,
                step: (size * (1.42 + editor.options.line_height as f32 / 100.)).round(),
                cell,
                pad_x: 0.,
                pad_y: 0.,
                w: r.right as f32 / scale,
                h: r.bottom as f32 / scale,
                side: 0.,
                divider: 0.,
                frames: vec![],
                handles: vec![],
                group: 0,
                limits: (0., 0.),
                pending: false,
                preview_end: 0.,
                preview: None,
                area: (0., 0.),
                tabs: vec![],
                lines: vec![],
                choices: vec![],
            })
        }
    }
    fn brush(&self, c: Rgb) -> WinResult<ID2D1SolidColorBrush> {
        unsafe { self.target.CreateSolidColorBrush(&color(c), None) }
    }
    fn fill(&self, area: D2D_RECT_F, c: Rgb) -> WinResult<()> {
        if area.left < area.right && area.top < area.bottom {
            unsafe {
                self.target.FillRectangle(&area, &self.brush(c)?);
            }
        }
        Ok(())
    }
    fn label(
        &self,
        text: &str,
        r: D2D_RECT_F,
        format: &IDWriteTextFormat,
        c: Rgb,
    ) -> WinResult<()> {
        if r.right <= r.left || text.is_empty() {
            return Ok(());
        }
        let wide: Vec<_> = text.encode_utf16().take(2048).collect();
        unsafe {
            self.target.DrawText(
                &wide,
                format,
                &r,
                &self.brush(c)?,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
        Ok(())
    }
    pub fn caret_point(&self, e: &Editor) -> POINT {
        let id = e.focused();
        let Some(f) = self.frames.iter().find(|f| f.id == id) else {
            return POINT::default();
        };
        let t = e.tab();
        let x = f.x0
            + GUTTER
            + self.pad_x
            + t.column.saturating_sub(u64::from(t.left)) as f32 * self.cell;
        let y = f.y0 + BAR + self.pad_y + (t.line.saturating_sub(t.top) as f32 + 1.) * self.step;
        POINT {
            x: (x.min(f.x1) * self.scale) as i32,
            y: (y.min(f.y1) * self.scale) as i32,
        }
    }
    pub fn frame(&self, x: f32, y: f32) -> Option<Frame> {
        self.frames.iter().copied().find(|f| f.contains(x, y))
    }
    pub fn hit(&self, x: f32, y: f32, id: usize) -> Option<(u64, u64)> {
        let start = self.frames.iter().find(|r| r.id == id)?.y0 + BAR;
        let i = (((y - start - self.pad_y) / self.step).max(0.) as usize)
            .min(self.lines.len().saturating_sub(1));
        let mut pane = self.lines.iter().filter(|l| l.group == id);
        let row = pane
            .nth(i)
            .or_else(|| self.lines.iter().rev().find(|l| l.group == id))?;
        if !row.clusters.is_empty() {
            let mut edge = row.x;
            let mut col = row.first;
            for cluster in &row.clusters {
                if x < edge + cluster.width / 2. {
                    break;
                }
                col += u64::from(cluster.length);
                edge += cluster.width;
            }
            return Some((row.number, col));
        }
        let mut metrics = DWRITE_HIT_TEST_METRICS::default();
        let (mut trailing, mut inside) = (BOOL(0), BOOL(0));
        unsafe {
            row.layout
                .HitTestPoint(
                    x - row.x,
                    self.step / 2.,
                    &mut trailing,
                    &mut inside,
                    &mut metrics,
                )
                .ok()?;
        }
        let col = metrics.textPosition
            + if trailing.as_bool() {
                metrics.length
            } else {
                0
            };
        Some((row.number, row.first + u64::from(col)))
    }
    pub fn choice_at(&self, x: f32, y: f32) -> Option<usize> {
        self.choices
            .iter()
            .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            .map(|(_, i)| *i)
    }
    fn paint(&mut self, e: &Editor, v: &Viewport, p: &Prompt, top: usize) -> WinResult<()> {
        let t = &e.theme;
        let (bg, fg, accent) = (t.background, t.foreground, t.cursor);
        let muted = fg.mixed(bg, 0.31);
        let surface = bg.mixed(fg, 0.045);
        let border = bg.mixed(fg, 0.15);
        let (w, h, s) = (self.w, self.h, self.side);
        self.lines.clear();
        self.tabs.clear();
        self.choices.clear();
        unsafe {
            self.target.Clear(Some(&color(bg)));
        }
        self.fill(rect(0., 0., w, BAR), surface)?;
        self.fill(rect(0., BAR - 1., w, BAR), border)?;
        for frame in self.frames.clone() {
            let Frame { id, x0, x1, y0, y1 } = frame;
            if x1 - x0 < 2. || y1 - y0 < 2. {
                continue;
            }
            let Some((shown, _)) = e.visible(id) else {
                continue;
            };
            let y = (y0 + BAR).min(y1);
            self.fill(rect(x0, y0, x1, y), surface)?;
            self.fill(rect(x0, y - 1., x1, y), border)?;
            let indices = e.tabs_in(id);
            let tab_width = crate::editor::tab_width(x1 - x0, indices.len());
            let capacity = (((x1 - x0 - 32.) / tab_width).floor() as usize).max(1);
            let at = indices.iter().position(|&i| i == shown).unwrap_or(0);
            let first = (at + 1).saturating_sub(capacity);
            let mut x = x0;
            for &i in indices.iter().skip(first).take(capacity) {
                let tab = &e.tabs[i];
                let right = (x + tab_width).min(x1 - 28.);
                if right <= x + 22. {
                    break;
                }
                let selected = i == shown;
                if selected {
                    self.fill(rect(x, y0, right, y), bg)?;
                    self.fill(
                        rect(x, y0, right, (y0 + 2.).min(y)),
                        if id == e.focused() { accent } else { border },
                    )?;
                }
                self.label(
                    &if tab.pinned {
                        format!("◆ {}", tab.name)
                    } else {
                        tab.name.clone()
                    },
                    rect(x + 14., y0, right - 28., y),
                    &self.normal,
                    if selected { fg } else { muted },
                )?;
                self.label(
                    if tab.dirty { "●" } else { "×" },
                    rect(right - 20., y0, right, y),
                    &self.normal,
                    if tab.dirty { accent } else { muted },
                )?;
                self.fill(rect(right - 1., y0, right, y), border)?;
                self.tabs.push((x, right, i, id));
                x = right;
            }
            self.label("+", rect(x + 9., y0, x1, y), &self.normal, muted)?;
        }
        if s > 0. {
            self.fill(rect(0., 0., s, h), surface)?;
            self.fill(rect(s - 1., 0., s, h), border)?;
            let root = e
                .root
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("EXPLORER");
            self.label(
                if e.show_results { &e.heading } else { root },
                rect(16., 0., s - 30., BAR),
                &self.bold,
                fg,
            )?;
            self.label(
                if e.show_results { "×" } else { "+" },
                rect(s - 24., 0., s, BAR),
                &self.normal,
                muted,
            )?;
            self.fill(rect(0., BAR - 1., s, BAR), border)?;
            if e.show_results {
                if e.rows.is_empty() && e.job.is_none() {
                    self.label(
                        "No results",
                        rect(16., BAR, s, BAR + RESULT),
                        &self.normal,
                        muted,
                    )?;
                }
                for (i, row) in e
                    .rows
                    .iter()
                    .skip(top)
                    .take((h / RESULT) as usize + 1)
                    .enumerate()
                {
                    let y = BAR + i as f32 * RESULT;
                    if e.work.side_focus == Some(top + i) {
                        self.fill(rect(3., y, s - 4., y + RESULT), bg.mixed(accent, 0.26))?;
                        self.fill(rect(3., y, 6., y + RESULT), accent)?;
                    }
                    self.label(
                        &row.label,
                        rect(15., y + 2., s - 10., y + 24.),
                        &self.normal,
                        if row.proposed.is_some()
                            || row.patch.is_some() && row.label.starts_with('+')
                        {
                            t.palette[2].mixed(fg, 0.3)
                        } else if row.target.is_some() && row.label.starts_with("− ")
                            || row.patch.is_some() && row.label.starts_with('-')
                        {
                            t.palette[1].mixed(fg, 0.3)
                        } else {
                            fg
                        },
                    )?;
                    self.label(
                        &row.detail,
                        rect(15., y + 22., s - 10., y + 40.),
                        &self.small,
                        muted,
                    )?;
                    self.fill(rect(13., y + RESULT - 1., s - 12., y + RESULT), border)?;
                }
            } else if e.workspace.is_none() {
                for (i, (name, key)) in [
                    ("Open folder", "Ctrl+Shift+O"),
                    ("Open file", "Ctrl+O"),
                    ("Commands", "Ctrl+Shift+P"),
                ]
                .iter()
                .enumerate()
                {
                    let y = BAR + 10. + i as f32 * 40.;
                    self.fill(rect(10., y, s - 11., y + 34.), bg.mixed(fg, 0.08))?;
                    self.label(name, rect(20., y, s - 98., y + 34.), &self.normal, fg)?;
                    self.label(key, rect(s - 92., y, s - 13., y + 34.), &self.small, muted)?;
                }
            } else {
                for (i, n) in e
                    .tree
                    .iter()
                    .skip(top)
                    .take((h / TREE) as usize + 1)
                    .enumerate()
                {
                    let y = BAR + i as f32 * TREE;
                    if e.work.side_focus == Some(top + i) {
                        self.fill(rect(3., y, s - 4., y + TREE), bg.mixed(accent, 0.26))?;
                        self.fill(rect(3., y, 6., y + TREE), accent)?;
                    }
                    let left = 15. + n.depth as f32 * 15.;
                    let dir = n.entry.kind == drift_shell::tree::Kind::Folder;
                    let file = e.folders[n.folder].1.join(&n.entry.path);
                    if e.marked.contains(&file)
                        || (e.marked.is_empty() && e.tab().path.as_ref() == Some(&file))
                    {
                        self.fill(rect(5., y, s - 6., y + TREE), bg.mixed(accent, 0.18))?;
                    }
                    let icon = if dir {
                        if n.expanded { "⌄" } else { "›" }
                    } else {
                        "·"
                    };
                    self.label(
                        icon,
                        rect(left, y, left + 14., y + TREE),
                        &self.bold,
                        if dir { accent } else { muted },
                    )?;
                    self.label(
                        &n.entry.name,
                        rect(left + 16., y, s - 8., y + TREE),
                        &self.normal,
                        if n.entry.ignored { muted } else { fg },
                    )?;
                }
            }
        }
        if let Some(graph) = &e.work.graph {
            unsafe {
                self.target
                    .PushAxisAlignedClip(&rect(s, BAR, w, h - STATUS), D2D1_ANTIALIAS_MODE_ALIASED);
            }
            let result = self.draw_graph(graph, e);
            unsafe {
                self.target.PopAxisAlignedClip();
            }
            result?;
        } else {
            for Frame { id, x0, x1, y0, y1 } in self.frames.clone() {
                let focused = id == e.focused();
                let border = e.options.divider.unwrap_or(border);
                if x0 > s {
                    self.fill(rect(x0 - 1., y0, x0 + 1., y1), border)?;
                }
                if y0 > 0. {
                    self.fill(rect(x0, y0 - 1., x1, y0 + 1.), border)?;
                }
                if x1 <= x0 || y1 <= y0 + BAR {
                    continue;
                }
                let Some((_, pane)) = e.visible(id) else {
                    continue;
                };
                let other;
                let viewport = if focused {
                    v
                } else {
                    other = e
                        .engine
                        .viewport(
                            pane.view,
                            pane.top,
                            ((y1 - y0 - BAR) / self.step) as u32 + 1,
                        )
                        .unwrap_or_default();
                    self.pending |= other.pending;
                    &other
                };
                self.group = id;
                self.area = (x0, x1);
                self.limits = (y0 + BAR, y1);
                unsafe {
                    self.target.PushAxisAlignedClip(
                        &rect(x0, y0 + BAR, x1, y1),
                        D2D1_ANTIALIAS_MODE_ALIASED,
                    );
                }
                let result = self.draw_pane(e, pane, viewport, focused);
                unsafe {
                    self.target.PopAxisAlignedClip();
                }
                result?;
                if !focused && e.options.inactive < 1. {
                    let brush = self.brush(bg)?;
                    unsafe {
                        brush.SetOpacity(1. - e.options.inactive);
                        self.target
                            .FillRectangle(&rect(x0 + 1., y0 + BAR, x1 - 1., y1), &brush);
                    }
                }
            }
            if let Some(preview) = &self.preview {
                let clip = rect(self.divider, BAR, w, h - STATUS);
                let brush = self.brush(fg)?;
                let offset = e.tab().preview_scroll.min(self.preview_end);
                unsafe {
                    self.target
                        .PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
                    self.target.DrawTextLayout(
                        Vector2 {
                            X: self.divider + 20.,
                            Y: BAR + 17. - offset,
                        },
                        &preview.layout,
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                    self.target.PopAxisAlignedClip();
                }
            }
        }
        if self.divider < w {
            self.fill(
                rect(self.divider - 1., BAR, self.divider + 1., h - STATUS),
                border,
            )?;
            self.fill(rect(s, BAR, self.divider, BAR + 1.), accent)?;
        }
        self.fill(rect(0., h - STATUS, w, h), surface)?;
        self.fill(rect(0., h - STATUS, w, h - STATUS + 1.), border)?;
        let tab = e.tab();
        let right = crate::editor::status_start(w);
        let line = v.primary_line + 1;
        let column = v.primary_column + 1;
        let status = if w - right < 240. {
            format!("{line}:{column}")
        } else {
            format!(
                "Ln {line}, Col {column}    ·    {}    ·    {}    ·    {}",
                tab.newline, tab.encoding, tab.language
            )
        };
        self.label(
            if e.work.activity.failed() {
                "Activity !"
            } else {
                "Activity"
            },
            rect(8., h - STATUS, 93., h),
            &self.small,
            accent,
        )?;
        let hint = if tab.loading {
            "Loading file…"
        } else if !e.notice.is_empty() {
            &e.notice
        } else if !e.feature_status.is_empty() {
            &e.feature_status
        } else {
            "Drift     /     Ctrl+Shift+P   Commands"
        };
        self.label("More…", rect(94., h - STATUS, 150., h), &self.small, accent)?;
        if right > 184. {
            self.label(
                hint,
                rect(151., h - STATUS, right - 8., h),
                &self.small,
                if e.notice.is_empty() { muted } else { accent },
            )?;
        }
        self.label(&status, rect(right, h - STATUS, w - 7., h), &self.small, fg)?;
        if p.kind.is_some() {
            let left = ((w - 620.) / 2.).max(12.);
            let right = w - left;
            let capacity = ((h - LIST_TOP - 7.) / CHOICE).floor().clamp(1., 8.) as usize;
            let offset = p.selected.saturating_sub(capacity - 1);
            let count = p.choices.len().min(capacity) as f32;
            let bottom = LIST_TOP + count * CHOICE + 7.;
            self.fill(rect(left - 1., 47., right + 1., bottom + 1.), border)?;
            self.fill(rect(left, 48., right, bottom), surface)?;
            self.label(
                p.title(),
                rect(left + 15., 50., right - 20., 78.),
                &self.bold,
                accent,
            )?;
            self.fill(
                rect(left + 9., 78., right - 9., 110.),
                if p.select_all && !p.text.is_empty() {
                    t.selection_background
                } else {
                    bg
                },
            )?;
            self.label(
                &format!("{}│", p.text),
                rect(left + 16., 78., right - 13., 110.),
                &self.normal,
                fg,
            )?;
            for (j, (name, key, _)) in p.choices.iter().skip(offset).take(capacity).enumerate() {
                let y = LIST_TOP + CHOICE * j as f32;
                let area = rect(left + 8., y, right - 8., y + CHOICE);
                let index = offset + j;
                if index == p.selected {
                    self.fill(area, bg.mixed(accent, 0.215))?;
                }
                let split = left + (right - left) * 0.65;
                self.label(
                    name,
                    rect(left + 16., y, split - 5., y + CHOICE),
                    &self.normal,
                    fg,
                )?;
                self.label(
                    key,
                    rect(split, y, right - 12., y + CHOICE),
                    &self.small,
                    muted,
                )?;
                self.choices.push((area, index));
            }
        }
        Ok(())
    }
    fn prepare_preview(&mut self, e: &mut Editor) -> WinResult<()> {
        use drift_shell::markdown::{Style, Styled};
        let width = (self.w - self.divider - 40.).max(20.);
        let tab = e.tab();
        let key = (tab.view, tab.revision, width as u32, tab.loading);
        if self.preview.as_ref().is_some_and(|p| p.key == key) {
            return Ok(());
        }
        let styled = e
            .markdown()
            .unwrap_or_else(|text| Styled { text, runs: vec![] });
        // The shared parser counts characters, DirectWrite uses UTF-16.
        let mut offsets = Vec::with_capacity(styled.text.len() + 1);
        let mut wide = Vec::with_capacity(styled.text.len());
        for c in styled.text.chars() {
            offsets.push(wide.len() as u32);
            wide.extend_from_slice(c.encode_utf16(&mut [0; 2]));
        }
        offsets.push(wide.len() as u32);
        unsafe {
            let layout = self
                .write
                .CreateTextLayout(&wide, &self.normal, width, 10_000_000.)?;
            layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            layout.SetFontSize(
                self.size,
                DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: wide.len() as u32,
                },
            )?;
            for run in styled.runs {
                let (Some(&start), Some(&end)) = (offsets.get(run.start), offsets.get(run.end))
                else {
                    continue;
                };
                let range = DWRITE_TEXT_RANGE {
                    startPosition: start,
                    length: end.saturating_sub(start),
                };
                match run.style {
                    Style::Heading => {
                        layout.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, range)?;
                        layout.SetFontSize(self.size * 1.42, range)?;
                    }
                    Style::Strong => layout.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, range)?,
                    Style::Emphasis => layout.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range)?,
                    Style::Code | Style::Table | Style::Block(_) => {
                        layout.SetFontFamilyName(&self.mono, range)?;
                        layout.SetFontSize(self.size * 0.94, range)?;
                    }
                    Style::Link(_) => layout.SetUnderline(true, range)?,
                    _ => {}
                }
            }
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            self.preview = Some(Preview {
                key,
                layout,
                height: metrics.height,
            });
        }
        self.preview_end =
            (self.preview.as_ref().unwrap().height + BAR + STATUS + 34. - self.h).max(0.);
        e.active().preview_scroll = e.tab().preview_scroll.min(self.preview_end);
        Ok(())
    }
    fn draw_pane(&mut self, e: &Editor, pane: Pane, v: &Viewport, active: bool) -> WinResult<()> {
        let t = &e.theme;
        let (bg, fg) = (t.background, t.foreground);
        let muted = fg.mixed(bg, 0.31);
        let (s, w) = self.area;
        let (top, bottom) = self.limits;
        let (top, bottom) = (top + self.pad_y, bottom - self.pad_y);
        let height = ((bottom - top) / self.step).floor().max(1.) as u64;
        let width = ((w - s - GUTTER - 20. - 2. * self.pad_x) / self.cell)
            .floor()
            .max(5.) as u64;
        let shown = e.visible(self.group).map_or(e.tab(), |(i, _)| &e.tabs[i]);
        let path = shown.path.as_ref();
        let roles = kernel::roles();
        let mut idx = 0usize;
        for line in &v.lines {
            let y = top + idx as f32 * self.step;
            if y >= bottom {
                break;
            }
            if active && line.number == v.primary_line {
                self.fill(rect(s, y, w, y + self.step), bg.mixed(fg, 0.05))?;
            }
            let number = (line.number + 1).to_string();
            self.label(
                &number,
                rect(
                    s + 52. - 7. * number.len() as f32,
                    y,
                    s + 56.,
                    y + self.step,
                ),
                &self.small,
                if active && line.number == v.primary_line {
                    fg
                } else {
                    muted
                },
            )?;
            if line.fold != kernel::FOLD_NONE {
                self.label(
                    if line.fold == kernel::FOLD_CAN {
                        "⌄"
                    } else {
                        "›"
                    },
                    rect(s + 57., y, s + 74., y + self.step),
                    &self.normal,
                    muted,
                )?;
            }
            if e.work
                .marks
                .iter()
                .any(|(saved, n, _)| Some(saved) == path && *n == line.number)
            {
                self.fill(
                    rect(s + 4., y + 3., s + 8., y + self.step - 3.),
                    t.palette[4],
                )?;
            }
            if let Some(mark) = shown.annotations.get(&line.number)
                && let Some(c) = Rgb::parse(mark.drawn())
            {
                self.fill(rect(s + 15., y + 4., s + 20., y + self.step - 4.), c)?;
            }
            if line.change != kernel::CHANGE_NONE {
                let index = match line.change {
                    kernel::CHANGE_ADDED => 2,
                    kernel::CHANGE_REMOVED => 1,
                    _ => 4,
                };
                self.fill(rect(s + 10., y, s + 13., y + self.step), t.palette[index])?;
            }
            if e.options.wrap && (line.length > width || v.text(line).contains('\t')) {
                let start = if active && line.number == pane.top && line.number == v.primary_line {
                    e.options.wrap_start
                } else {
                    0
                };
                for part in e.wrapped(
                    pane.view,
                    line.number,
                    start,
                    width as u32,
                    (height as usize + 1).saturating_sub(idx),
                ) {
                    let row = &part.lines[0];
                    self.line(
                        &part,
                        row,
                        top + idx as f32 * self.step,
                        row.start as u32,
                        &roles,
                        t,
                    )?;
                    idx += 1;
                }
                continue;
            }
            idx += 1;
            let slice = if line.long {
                e.engine
                    .line_slice(pane.view, line.number, pane.left.into(), width as u32 + 60)
            } else {
                None
            };
            let (viewport, shown) = match &slice {
                Some(inner) if !inner.lines.is_empty() => (inner, &inner.lines[0]),
                _ => (v, line),
            };
            self.line(
                viewport,
                shown,
                y,
                if e.options.wrap { 0 } else { pane.left },
                &roles,
                t,
            )?;
        }
        if v.total_lines > height {
            let rail = (bottom - top).max(1.);
            let thumb = (rail * height as f32 / v.total_lines as f32).max(20.);
            let y = top + (rail - thumb) * pane.top as f32 / v.total_lines as f32;
            self.fill(rect(w - 10., y, w - 3., y + thumb), bg.mixed(fg, 0.32))?;
        }
        Ok(())
    }
    fn line(
        &mut self,
        v: &Viewport,
        line: &ViewLine,
        y: f32,
        left: u32,
        roles: &[&str],
        t: &ThemeColors,
    ) -> WinResult<()> {
        let wide: Vec<_> = v.text(line).encode_utf16().collect();
        let layout = unsafe {
            self.write
                .CreateTextLayout(&wide, &self.code, 1_000_000., self.step)?
        };
        let x = self.area.0 + GUTTER + self.pad_x
            - (i64::from(left) - line.start as i64) as f32 * self.cell;
        let mut clusters = vec![];
        let mut m = DWRITE_HIT_TEST_METRICS::default();
        // Some DirectWrite implementations expose cluster metrics but no
        // hit tests. Always use the measured advances, including tabs.
        if !wide.is_empty()
            && unsafe { layout.HitTestTextPosition(0, false, &mut 0., &mut 0., &mut m) }.is_err()
        {
            let mut n = 0;
            clusters.resize(wide.len(), DWRITE_CLUSTER_METRICS::default());
            unsafe {
                layout.GetClusterMetrics(Some(&mut clusters), &mut n)?;
            }
            clusters.truncate(n as usize);
        }
        let pos = |col: u32| {
            if !clusters.is_empty() {
                let mut offset = 0;
                let mut px = x;
                for cluster in &clusters {
                    if offset >= col {
                        break;
                    }
                    offset += u32::from(cluster.length);
                    px += cluster.width;
                }
                return px;
            }
            let (mut px, mut py) = (0., 0.);
            let mut metrics = DWRITE_HIT_TEST_METRICS::default();
            unsafe {
                let _ = layout.HitTestTextPosition(col, false, &mut px, &mut py, &mut metrics);
            }
            x + px
        };
        for style in v.styles(line) {
            let role = roles.get(style.role as usize).copied().unwrap_or("");
            let range = DWRITE_TEXT_RANGE {
                startPosition: style.start,
                length: style.end.saturating_sub(style.start),
            };
            let brush = self.brush(t.role_color(role))?;
            unsafe {
                layout.SetDrawingEffect(&brush, range)?;
                if theme::role_is_bold(role) {
                    layout.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, range)?;
                }
                if t.role_is_italic(role) {
                    layout.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range)?;
                }
            }
        }
        let brush = self.brush(t.foreground)?;
        let clip = rect(
            self.area.0 + GUTTER + self.pad_x - 1.,
            y,
            self.area.1 - 12. - self.pad_x,
            y + self.step,
        );
        unsafe {
            self.target
                .PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let result = (|| -> WinResult<()> {
            for m in v.marks(line) {
                let c = match m.kind {
                    kernel::MARK_ERROR => t.palette[1],
                    kernel::MARK_WARNING => t.palette[3],
                    kernel::MARK_BRACKET => t.cursor,
                    _ => t.palette[5],
                };
                let error = m.kind >= kernel::MARK_ERROR;
                self.fill(
                    rect(
                        pos(m.start),
                        if error { y + self.step - 2. } else { y },
                        pos(m.end).max(pos(m.start) + 2.),
                        y + self.step,
                    ),
                    if error {
                        c
                    } else {
                        t.background.mixed(c, 0.32)
                    },
                )?;
            }
            for sel in v.selections(line) {
                self.fill(
                    rect(
                        pos(sel.start),
                        y,
                        pos(sel.end) + if sel.through_line_end { self.cell } else { 0. },
                        y + self.step,
                    ),
                    t.selection_background,
                )?;
            }
            unsafe {
                self.target.DrawTextLayout(
                    Vector2 { X: x, Y: y },
                    &layout,
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            for caret in v.carets(line) {
                let cx = pos(caret.column);
                let bottom = y + self.step - 2.;
                let right = cx + self.cell;
                match self.cursor.as_str() {
                    "underline" => self.fill(rect(cx, bottom - 2., right, bottom), t.cursor)?,
                    "block_hollow" => {
                        for r in [
                            rect(cx, y + 2., right, y + 3.),
                            rect(cx, bottom - 1., right, bottom),
                            rect(cx, y + 2., cx + 1., bottom),
                            rect(right - 1., y + 2., right, bottom),
                        ] {
                            self.fill(r, t.cursor)?;
                        }
                    }
                    "block" => {
                        let mut c = color(t.cursor);
                        c.a = 0.55;
                        unsafe {
                            let brush = self.target.CreateSolidColorBrush(&c, None)?;
                            self.target
                                .FillRectangle(&rect(cx, y + 2., right, bottom), &brush);
                        }
                    }
                    _ => self.fill(rect(cx, y + 2., cx + 1.65, bottom), t.cursor)?,
                }
            }
            Ok(())
        })();
        unsafe {
            self.target.PopAxisAlignedClip();
        }
        result?;
        self.lines.push(Line {
            group: self.group,
            layout,
            x,
            number: line.number,
            first: line.start,
            clusters,
        });
        Ok(())
    }
}

impl Canvas {
    fn draw_graph(&self, graph: &drift_shell::flow_graph::FlowGraph, e: &Editor) -> WinResult<()> {
        use drift_shell::flow_graph::Layout;
        let theme = &e.theme;
        let fg = theme.foreground;
        let bg = theme.background;
        let accent = theme.cursor;
        let selected = graph.trail(e.work.path);
        let (px, py) = e.work.pan;
        let point = |(x, y): (f64, f64)| Vector2 {
            X: self.side + (x - px) as f32,
            Y: BAR + (y - py) as f32,
        };
        let dim = self.brush(fg.mixed(bg, 0.56))?;
        let active = self.brush(accent)?;
        for i in 0..graph.edges.len() {
            let Some(curve) = Layout::curve(graph, i) else {
                continue;
            };
            let lit = selected.is_some_and(|path| path.edges.contains(&i));
            let brush = if lit { &active } else { &dim };
            let mut from = point(curve.start);
            for part in 1..=24 {
                let to = point(curve.point(f64::from(part) / 24.0));
                unsafe {
                    self.target
                        .DrawLine(from, to, brush, if lit { 2.5 } else { 1.5 }, None);
                }
                from = to;
            }
            for offset in [-4., 4.] {
                let back = if curve.down {
                    Vector2 {
                        X: from.X + offset,
                        Y: from.Y - 7.,
                    }
                } else {
                    Vector2 {
                        X: from.X + 7.,
                        Y: from.Y + offset,
                    }
                };
                unsafe {
                    self.target.DrawLine(back, from, brush, 2., None);
                }
            }
        }
        for (i, node) in graph.nodes.iter().enumerate() {
            let bounds = Layout::node(graph, i);
            let origin = point((bounds.x, bounds.y));
            let (x, y) = (origin.X, origin.Y);
            let (end, bottom) = (x + bounds.width as f32, y + bounds.height as f32);
            if end < self.side || x > self.w || bottom < BAR || y > self.h - STATUS {
                continue;
            }
            let lit = selected.is_some_and(|t| t.nodes.contains(&i));
            let border = if lit { accent } else { bg.mixed(fg, 0.35) };
            self.fill(rect(x, y, end, bottom), border)?;
            self.fill(
                rect(x + 1., y + 1., end - 1., bottom - 1.),
                bg.mixed(border, 0.10),
            )?;
            self.label(
                &node.title(),
                rect(x + 10., y + 1., end - 6., y + 24.),
                &self.bold,
                fg,
            )?;
            let kind = match (node.has_source, node.has_sink) {
                (true, true) => "Source & sink · ",
                (true, false) => "Source · ",
                (false, true) => "Sink · ",
                _ => "",
            };
            self.label(
                &format!("{kind}{}", node.place()),
                rect(x + 10., y + 22., end - 6., bottom - 2.),
                &self.small,
                fg.mixed(bg, 0.2),
            )?;
        }
        Ok(())
    }
}
