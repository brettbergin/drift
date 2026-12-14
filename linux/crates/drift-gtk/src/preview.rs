//! Toggle Markdown Preview: a tab that draws one Markdown file as what it
//! says (`drift_shell::markdown`), the Mac's `MarkdownPreviewTab` and
//! `MarkdownPreviewView`. It is of that one file, follows what is typed in
//! it, saved or not, and scrolls to the part of it at the top of the
//! file's editor. Scrolled by hand, it stays where it is put until its file
//! scrolls again; scrolling it moves no file.
//!
//! A preview's text is one `gtk::TextBuffer`, read-only; each pane that
//! holds the tab shows it through a `gtk::TextView` of its own. This is not
//! the editor (which is drift's own widget, docs/PLAN.md section 5): it is
//! read, not edited, and a text view wraps, selects and copies it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use gtk::prelude::*;
use gtk::{gdk, gio, glib, pango};
use serde_json::{Value, json};

use crate::editor::metrics;
use crate::engine::Shared;
use drift_shell::markdown::{self, LanguageNames, SourceMap, Style};
use drift_shell::theme::{Rgb, ThemeColors, role_is_bold};

/// Room left and right of the text, and above and below it.
const MARGIN_X: i32 = 16;
const MARGIN_Y: i32 = 12;
/// How much bigger a heading is than the text.
const HEADING_SCALE: f64 = 1.3;

thread_local! {
    /// Every preview there is, in any window: what a change of font size
    /// or theme draws again.
    static ALL: RefCell<Vec<Weak<Preview>>> = const { RefCell::new(Vec::new()) };
    static GIVEN: Cell<u64> = const { Cell::new(0) };
    /// The packs there are, asked of the engine once.
    static PACKS: RefCell<Option<Vec<LanguageNames>>> = const { RefCell::new(None) };
    /// What each stretch of a fenced block is, by its pack and its code:
    /// a block is colored again only when it changes.
    static FENCES: RefCell<HashMap<(String, String), FenceColors>> = RefCell::new(HashMap::new());
}

/// A stretch of a fenced block, in characters from its start, and its
/// role's name.
pub(crate) type Colored = (usize, usize, &'static str);

/// What each stretch of one fenced block is.
type FenceColors = Rc<Vec<Colored>>;

/// What a preview last drew: its file's revision, the look's generation,
/// and the colors.
#[derive(Clone, PartialEq)]
struct Drawn {
    revision: u64,
    generation: u64,
    colors: ThemeColors,
}

/// One pane's view of a preview.
#[derive(Clone)]
pub struct PreviewView {
    pub text: gtk::TextView,
    pub scroller: gtk::ScrolledWindow,
    /// Where following the file last put it: it is following still while
    /// it is there.
    placed: Rc<Cell<Option<f64>>>,
}

/// A Markdown preview: its tab's number, the document it is of, and what
/// it shows.
pub struct Preview {
    pub id: u64,
    pub source: u64,
    engine: Shared,
    buffer: gtk::TextBuffer,
    map: RefCell<SourceMap>,
    drawn: RefCell<Option<Drawn>>,
    /// The web page each link's tag opens.
    links: RefCell<HashMap<String, String>>,
    views: RefCell<Vec<PreviewView>>,
    /// The line of the file it follows, and whether it is to go there at
    /// the next frame.
    followed: Cell<Option<f64>>,
    pending: Cell<bool>,
    /// Measures what a hanging indent is set in by.
    measure: gtk::Label,
}

impl Preview {
    /// A preview of the document `source`, numbered from
    /// `markdown::FIRST_NUMBER`.
    pub fn new(engine: &Shared, source: u64) -> Rc<Self> {
        let id = markdown::FIRST_NUMBER
            + GIVEN.with(|given| {
                given.set(given.get() + 1);
                given.get()
            });
        let preview = Rc::new(Self {
            id,
            source,
            engine: engine.clone(),
            buffer: gtk::TextBuffer::new(None),
            map: RefCell::new(SourceMap::default()),
            drawn: RefCell::new(None),
            links: RefCell::new(HashMap::new()),
            views: RefCell::new(Vec::new()),
            followed: Cell::new(None),
            pending: Cell::new(false),
            measure: gtk::Label::new(None),
        });
        ALL.with(|all| {
            let mut all = all.borrow_mut();
            all.retain(|kept| kept.strong_count() > 0);
            all.push(Rc::downgrade(&preview));
        });
        preview.draw();
        preview
    }

    /// A view of it for a pane. `on_focus` is called when it takes the
    /// keyboard.
    pub fn view(self: &Rc<Self>, on_focus: impl Fn() + 'static) -> PreviewView {
        let text = gtk::TextView::with_buffer(&self.buffer);
        text.set_editable(false);
        text.set_cursor_visible(false);
        text.set_wrap_mode(gtk::WrapMode::WordChar);
        text.set_left_margin(MARGIN_X);
        text.set_right_margin(MARGIN_X);
        text.set_top_margin(MARGIN_Y);
        text.set_bottom_margin(MARGIN_Y);
        text.add_css_class("drift-preview");
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_hexpand(true);
        scroller.set_vexpand(true);
        scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroller.set_child(Some(&text));
        let view = PreviewView {
            text: text.clone(),
            scroller: scroller.clone(),
            placed: Rc::new(Cell::new(None)),
        };

        let focus = gtk::EventControllerFocus::new();
        focus.connect_enter(move |_| on_focus());
        text.add_controller(focus);

        // A link opens in the browser when it is clicked, not dragged over.
        let click = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        click.connect_released(move |gesture, _, x, y| {
            let (Some(preview), Some(text)) = (
                weak.upgrade(),
                gesture.widget().and_downcast::<gtk::TextView>(),
            ) else {
                return;
            };
            if preview.buffer.has_selection() {
                return;
            }
            if let Some(url) = preview.link_at(&text, x, y) {
                let root = text.root().and_downcast::<gtk::Window>();
                gtk::UriLauncher::new(&url).launch(
                    root.as_ref(),
                    None::<&gio::Cancellable>,
                    |_| {},
                );
            }
        });
        text.add_controller(click);
        let motion = gtk::EventControllerMotion::new();
        let weak = Rc::downgrade(self);
        motion.connect_motion(move |motion, x, y| {
            let (Some(preview), Some(text)) = (
                weak.upgrade(),
                motion.widget().and_downcast::<gtk::TextView>(),
            ) else {
                return;
            };
            let over = preview.link_at(&text, x, y).is_some();
            text.set_cursor_from_name(Some(if over { "pointer" } else { "text" }));
        });
        text.add_controller(motion);

        // The text is laid out a piece at a time after it changes, and
        // where a line is moves as it is: while following, go there again.
        let weak = Rc::downgrade(self);
        let placed = Rc::clone(&view.placed);
        scroller.vadjustment().connect_changed(move |adjustment| {
            if let Some(preview) = weak.upgrade()
                && let Some(line) = preview.followed.get()
                && following(adjustment, &placed)
            {
                preview.queue_follow(line);
            }
        });
        self.views.borrow_mut().push(view.clone());
        if let Some(line) = self.followed.get() {
            self.queue_follow(line);
        }
        view
    }

    /// Forgets `view`, whose pane let go of the tab.
    pub fn drop_view(&self, view: &PreviewView) {
        self.views
            .borrow_mut()
            .retain(|kept| kept.text != view.text);
    }

    fn link_at(&self, text: &gtk::TextView, x: f64, y: f64) -> Option<String> {
        let (bx, by) =
            text.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        let iter = text.iter_at_location(bx, by)?;
        let links = self.links.borrow();
        iter.tags()
            .iter()
            .find_map(|tag| links.get(tag.name()?.as_str()).cloned())
    }

    /// Draws it again if its file's text, the font, or the colors have
    /// changed since it was last drawn. Where it was scrolled to stays put,
    /// or it goes on following its file.
    pub fn draw(&self) {
        let Ok(info) = self.engine.run("doc.info", json!({ "doc": self.source })) else {
            return;
        };
        let revision = info.get("revision").and_then(Value::as_u64).unwrap_or(0);
        let key = Drawn {
            revision,
            generation: metrics::generation(),
            colors: crate::config::colors(),
        };
        if self.drawn.borrow().as_ref() == Some(&key) {
            return;
        }
        let length = info.get("length").and_then(Value::as_u64).unwrap_or(0);
        let Ok(text) = self.engine.run(
            "doc.text",
            json!({ "doc": self.source, "start": 0, "end": length }),
        ) else {
            return;
        };
        let text = text.as_str().unwrap_or_default();
        let (styled, map) = markdown::render(text);
        // Where each view was, to put it back where it is not following.
        let kept: Vec<(PreviewView, f64, bool)> = self
            .views
            .borrow()
            .iter()
            .map(|view| {
                let adjustment = view.scroller.vadjustment();
                (
                    view.clone(),
                    adjustment.value(),
                    following(&adjustment, &view.placed),
                )
            })
            .collect();
        self.style(&styled, &key.colors);
        self.map.replace(map);
        self.drawn.replace(Some(key));
        for (view, value, follows) in kept {
            if !follows {
                // Laid out again first: then it can go back.
                let adjustment = view.scroller.vadjustment();
                glib::idle_add_local_once(move || adjustment.set_value(value));
            }
        }
        if let Some(line) = self.followed.get() {
            self.queue_follow(line);
        }
    }

    /// Puts `styled` in the buffer, each stretch tagged as what it is.
    fn style(&self, styled: &markdown::Styled, colors: &ThemeColors) {
        let buffer = &self.buffer;
        let table = buffer.tag_table();
        let mut old = Vec::new();
        table.foreach(|tag| old.push(tag.clone()));
        for tag in old {
            table.remove(&tag);
        }
        self.links.borrow_mut().clear();
        buffer.set_text(&styled.text);

        let look = metrics::look();
        let size = look.font_size * f64::from(pango::SCALE);
        let mut prose = gtk::Settings::default()
            .and_then(|settings| settings.gtk_font_name())
            .map_or_else(
                || pango::FontDescription::from_string("Sans"),
                |name| pango::FontDescription::from_string(&name),
            );
        prose.set_absolute_size(size);
        let mut code = pango::FontDescription::from_string(&look.font_family);
        code.set_absolute_size(size);
        let rgba = |color: Rgb| gdk::RGBA::parse(color.written()).unwrap_or(gdk::RGBA::BLACK);
        let shade = rgba(colors.foreground.mixed(colors.background, 0.93));

        // Later tags win: the text, then code, then what is made bold,
        // slanted, bigger, or a link in it.
        let base = buffer
            .create_tag(Some("text"), &[("font-desc", &prose)])
            .expect("a new tag table");
        base.set_foreground_rgba(Some(&rgba(colors.foreground)));
        let code_tag = buffer
            .create_tag(Some("code"), &[("font-desc", &code)])
            .expect("a new tag table");
        code_tag.set_background_rgba(Some(&shade));
        let block_tag = buffer
            .create_tag(Some("block"), &[("font-desc", &code)])
            .expect("a new tag table");
        block_tag.set_paragraph_background_rgba(Some(&shade));
        let table_tag = buffer
            .create_tag(Some("table"), &[("font-desc", &code)])
            .expect("a new tag table");
        let heading = buffer
            .create_tag(
                Some("heading"),
                &[
                    ("weight", &700i32),
                    ("scale", &HEADING_SCALE),
                    ("pixels-above-lines", &6i32),
                ],
            )
            .expect("a new tag table");
        let strong = buffer
            .create_tag(Some("strong"), &[("weight", &700i32)])
            .expect("a new tag table");
        let emphasis = buffer
            .create_tag(Some("emphasis"), &[("style", &pango::Style::Italic)])
            .expect("a new tag table");
        let link_color = rgba(colors.role_color("link"));

        let mut roles: HashMap<&'static str, gtk::TextTag> = HashMap::new();
        let mut role_tag = |role: &'static str| {
            roles
                .entry(role)
                .or_insert_with(|| {
                    let tag = buffer.create_tag(None, &[]).expect("an unnamed tag");
                    tag.set_foreground_rgba(Some(&rgba(colors.role_color(role))));
                    if colors.role_is_italic(role) {
                        tag.set_style(pango::Style::Italic);
                    }
                    if role_is_bold(role) {
                        tag.set_weight(700);
                    }
                    tag
                })
                .clone()
        };
        let iter = |offset: usize| buffer.iter_at_offset(i32::try_from(offset).unwrap_or(i32::MAX));
        let mut hangs: HashMap<i32, gtk::TextTag> = HashMap::new();
        let mut hang = |pixels: i32| {
            hangs
                .entry(pixels)
                .or_insert_with(|| {
                    buffer
                        .create_tag(
                            None,
                            // Pango's hanging indent: the first line where
                            // the others would be, the rest `pixels` in.
                            &[("indent", &(-pixels))],
                        )
                        .expect("an unnamed tag")
                })
                .clone()
        };
        buffer.apply_tag(&base, &buffer.start_iter(), &buffer.end_iter());
        let characters: Vec<char> = styled.text.chars().collect();
        let mut link_count = 0;
        for run in &styled.runs {
            let (start, end) = (iter(run.start), iter(run.end));
            let tag = match &run.style {
                Style::Strong => strong.clone(),
                Style::Emphasis => emphasis.clone(),
                Style::Code => code_tag.clone(),
                Style::Heading => heading.clone(),
                Style::Block(language) => {
                    // Colored as its language, where a pack is that.
                    let code: String = characters[run.start..run.end].iter().collect();
                    for (start, end, role) in
                        fence_colors(&self.engine, language.as_deref(), &code).iter()
                    {
                        buffer.apply_tag(
                            &role_tag(role),
                            &iter(run.start + start),
                            &iter(run.start + end),
                        );
                    }
                    block_tag.clone()
                }
                Style::Table => table_tag.clone(),
                Style::Link(url) => {
                    link_count += 1;
                    let name = format!("link {link_count}");
                    let tag = buffer
                        .create_tag(Some(&name), &[("underline", &pango::Underline::Single)])
                        .expect("a link's own name");
                    tag.set_foreground_rgba(Some(&link_color));
                    self.links.borrow_mut().insert(name, url.clone());
                    tag
                }
                Style::Item { mark } => {
                    // What wraps of an item starts under its words.
                    let said: String = characters[run.start..(run.start + mark).min(run.end)]
                        .iter()
                        .collect();
                    hang(self.width(&said, &prose))
                }
                Style::WrapsUnder(at) => {
                    let said: String = characters[run.start..(run.start + at).min(run.end)]
                        .iter()
                        .collect();
                    hang(self.width(&said, &code))
                }
            };
            buffer.apply_tag(&tag, &start, &end);
        }
    }

    /// How wide `text` is in `font`, in pixels.
    fn width(&self, text: &str, font: &pango::FontDescription) -> i32 {
        let layout = self.measure.create_pango_layout(Some(text));
        layout.set_font_description(Some(font));
        layout.pixel_size().0
    }

    /// Puts what line `line` of the file starts (a fraction is part of the
    /// way through it) at the top of every view, at the next frame: the
    /// last line asked for in a frame is the one it goes to.
    pub fn follow(self: &Rc<Self>, line: f64) {
        self.followed.set(Some(line));
        self.queue_follow(line);
    }

    fn queue_follow(&self, line: f64) {
        self.followed.set(Some(line));
        if self.pending.replace(true) {
            return;
        }
        let Some(me) = self.myself() else {
            return;
        };
        glib::idle_add_local_once(move || {
            me.pending.set(false);
            if let Some(line) = me.followed.get() {
                me.place(line);
            }
        });
    }

    /// This preview, as the list of them holds it.
    fn myself(&self) -> Option<Rc<Self>> {
        ALL.with(|all| {
            all.borrow()
                .iter()
                .filter_map(Weak::upgrade)
                .find(|preview| preview.id == self.id)
        })
    }

    /// Scrolls every view so that the place of `line` in the file is at
    /// the top, as far as there is to scroll.
    fn place(&self, line: f64) {
        let Some((from, to, fraction)) = self.map.borrow().place(line) else {
            return;
        };
        for view in self.views.borrow().iter() {
            let top = self.y(&view.text, from.offset);
            let below = if to.offset == from.offset {
                top
            } else {
                self.y(&view.text, to.offset)
            };
            let adjustment = view.scroller.vadjustment();
            let y = top + fraction * (below - top);
            let most = (adjustment.upper() - adjustment.page_size()).max(0.0);
            let value = y.clamp(0.0, most);
            view.placed.set(Some(value));
            adjustment.set_value(value);
        }
    }

    /// How far down the text the line that holds the character at
    /// `offset` starts: its end for the end.
    fn y(&self, text: &gtk::TextView, offset: usize) -> f64 {
        let length = usize::try_from(self.buffer.char_count()).unwrap_or(0);
        if offset >= length {
            let end = self.buffer.end_iter();
            let (y, height) = text.line_yrange(&end);
            return f64::from(y + height);
        }
        let iter = self
            .buffer
            .iter_at_offset(i32::try_from(offset).unwrap_or(i32::MAX));
        f64::from(text.iter_location(&iter).y())
    }
}

/// Whether a view is where following its file last put it.
fn following(adjustment: &gtk::Adjustment, placed: &Cell<Option<f64>>) -> bool {
    placed
        .get()
        .is_some_and(|value| (adjustment.value() - value).abs() < 0.5)
}

/// What each stretch of `code`, a fenced block that names `language`,
/// is: the engine's colors for it, from a document of its own in the
/// pack the fence names. Nothing where no pack is that language.
pub(crate) fn fence_colors(
    engine: &Shared,
    language: Option<&str>,
    code: &str,
) -> Rc<Vec<Colored>> {
    let Some(pack) = fence_pack(engine, language) else {
        return Rc::new(Vec::new());
    };
    let key = (pack, code.to_owned());
    if let Some(known) = FENCES.with(|fences| fences.borrow().get(&key).cloned()) {
        return known;
    }
    let colored = Rc::new(color(engine, &key.0, code).unwrap_or_default());
    FENCES.with(|fences| {
        let mut fences = fences.borrow_mut();
        // Kept for what is being typed now, not for ever.
        if fences.len() > 512 {
            fences.clear();
        }
        fences.insert(key, Rc::clone(&colored));
    });
    colored
}

fn fence_pack(engine: &Shared, language: Option<&str>) -> Option<String> {
    PACKS.with(|packs| {
        let mut packs = packs.borrow_mut();
        markdown::pack_for_fence(language, packs.get_or_insert_with(|| known_packs(engine)))
    })
}

/// Keep chat replies out of the document preview cache.
pub(crate) fn chat_colors(engine: &Shared, language: Option<&str>, code: &str) -> Vec<Colored> {
    fence_pack(engine, language)
        .and_then(|pack| color(engine, &pack, code))
        .unwrap_or_default()
}

fn known_packs(engine: &Shared) -> Vec<LanguageNames> {
    let Ok(answer) = engine.run("syntax.languages", json!({})) else {
        return Vec::new();
    };
    let text = |value: &Value| value.as_str().map(str::to_owned);
    answer
        .get("languages")
        .and_then(Value::as_array)
        .map(|languages| {
            languages
                .iter()
                .filter_map(|language| {
                    Some(LanguageNames {
                        name: text(language.get("name")?)?,
                        names: language
                            .get("names")
                            .and_then(Value::as_array)
                            .map(|names| names.iter().filter_map(text).collect())
                            .unwrap_or_default(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn color(engine: &Shared, pack: &str, code: &str) -> Option<Vec<Colored>> {
    let made = engine.run("doc.new", json!({ "text": code })).ok()?;
    let doc = made.get("id").and_then(Value::as_u64)?;
    let view = made.get("view").and_then(Value::as_u64)?;
    let colored = (|| {
        engine
            .run("doc.set_language", json!({ "doc": doc, "language": pack }))
            .ok()?;
        engine.run("syntax.wait", json!({ "doc": doc })).ok()?;
        let lines = code.split('\n').count();
        let borrowed = engine.borrow();
        let viewport = borrowed.viewport(view, 0, u32::try_from(lines).unwrap_or(u32::MAX))?;
        let mut colored = Vec::new();
        let mut line_start = 0;
        for line in &viewport.lines {
            let text = viewport.text(line);
            // UTF-16 columns to characters from the block's start.
            let at = |units: u32| {
                let mut seen = 0u32;
                line_start
                    + text
                        .chars()
                        .take_while(|c| {
                            seen += c.len_utf16() as u32;
                            seen <= units
                        })
                        .count()
            };
            for style in viewport.styles(line) {
                let role = engine.role(style.role);
                if role != "plain" {
                    colored.push((at(style.start), at(style.end), role));
                }
            }
            line_start += text.chars().count() + 1;
        }
        Some(colored)
    })();
    let _ = engine.run("doc.close", json!({ "doc": doc }));
    colored
}

/// Draws every preview again whose file, font, or colors have changed:
/// after a font size key, or settings read again.
pub fn redraw_all() {
    let all: Vec<Rc<Preview>> =
        ALL.with(|all| all.borrow().iter().filter_map(Weak::upgrade).collect());
    for preview in all {
        preview.draw();
    }
}
