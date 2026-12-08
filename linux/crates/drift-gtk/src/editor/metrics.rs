//! The font and the sizes everything in the editor is laid out by.

use std::cell::{Cell, RefCell};

use drift_shell::settings::Cursor;
use gtk::pango;

/// The look settings the editor uses (docs/config.md, `appearance.*`).
#[derive(Clone, Debug)]
pub struct Look {
    /// A list of families: the first installed is used.
    pub font_family: String,
    /// In pixels, as the Mac's points are.
    pub font_size: f64,
    /// How much taller than the font's own a line is, in percent.
    pub line_height: f64,
    /// Left and right of the text.
    pub padding_x: f64,
    /// Above and below the text.
    pub padding_y: f64,
    /// The caret's shape.
    pub cursor: Cursor,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            font_family: "JetBrainsMono NF, JetBrains Mono, DejaVu Sans Mono, monospace".to_owned(),
            font_size: 14.0,
            line_height: 10.0,
            padding_x: 12.0,
            padding_y: 10.0,
            cursor: Cursor::Bar,
        }
    }
}

/// Sizes measured from the font.
#[derive(Clone, Debug)]
pub struct Metrics {
    /// The font.
    pub font: pango::FontDescription,
    /// One row, in pixels.
    pub line_height: f64,
    /// How far below a row's top the text's top is.
    pub text_offset: f64,
    /// The font's own line height, which a row is taller than.
    pub natural: f64,
    /// One character, in pixels (the font is fixed-width).
    pub char_width: f64,
    /// The look these came from.
    pub look: Look,
    /// Room for the line numbers: set by `for_lines`.
    pub digits_width: f64,
}

impl Metrics {
    /// Measures `look`'s font in `context`.
    pub fn measure(context: &pango::Context, look: &Look) -> Self {
        let mut font = pango::FontDescription::from_string(&look.font_family);
        font.set_absolute_size(look.font_size * f64::from(pango::SCALE));
        let layout = pango::Layout::new(context);
        layout.set_font_description(Some(&font));
        layout.set_text("MMMMMMMMMM");
        let (_, logical) = layout.pixel_extents();
        let natural = f64::from(logical.height()).max(1.0);
        let line_height = (natural * (1.0 + look.line_height / 100.0))
            .round()
            .max(1.0);
        Self {
            font,
            line_height,
            text_offset: ((line_height - natural) / 2.0).floor(),
            natural,
            char_width: f64::from(logical.width()) / 10.0,
            look: look.clone(),
            digits_width: 0.0,
        }
    }

    /// These sizes, laid out for a document of `lines`.
    #[must_use]
    pub fn for_lines(mut self, lines: u64) -> Self {
        let digits = lines.max(1).to_string().len().max(3) as f64;
        self.digits_width = digits * self.char_width;
        self
    }

    /// The width of the margin for a document of `lines`: a character's
    /// space, the line numbers, the fold marks, and git's marks.
    pub fn gutter_width(&self, lines: u64) -> f64 {
        let digits = lines.max(1).to_string().len().max(3) as f64;
        ((digits + 4.0) * self.char_width).ceil()
    }

    /// Where the line numbers end, across.
    pub fn numbers_right(&self) -> f64 {
        // The margin's width less the fold marks' column and git's.
        // Numbers start a character in, whatever their width.
        self.char_width * 0.5 + self.digits_width
    }

    /// The middle of the fold marks' column.
    pub fn fold_center(&self) -> f64 {
        self.numbers_right() + self.char_width * 1.4
    }
}

/// The smallest and largest text, as on the Mac (docs/keys.md).
const SMALLEST: f64 = 6.0;
const LARGEST: f64 = 72.0;

thread_local! {
    static LOOK: RefCell<Look> = RefCell::new(Look::default());
    /// The size the settings give, which Reset Font Size goes back to.
    static SETTLED_SIZE: Cell<f64> = const { Cell::new(14.0) };
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

/// The look every editor draws with now.
pub fn look() -> Look {
    LOOK.with(|look| look.borrow().clone())
}

/// The size the settings give, which the font size keys start from.
pub fn settled_size() -> f64 {
    SETTLED_SIZE.with(Cell::get)
}

/// Bumped each time the look changes: an editor measures again when the
/// one it measured for is older.
pub fn generation() -> u64 {
    GENERATION.with(Cell::get)
}

/// Sets the look from the settings: the size they give is the one Reset
/// Font Size goes back to.
pub fn set_look(new: Look) {
    SETTLED_SIZE.with(|size| size.set(new.font_size));
    LOOK.with(|look| *look.borrow_mut() = new);
    GENERATION.with(|generation| generation.set(generation.get() + 1));
}

/// Makes the text `points` bigger (or smaller, below 0) in every editor,
/// until drift quits; with `None`, back to the settings' size.
pub fn change_font_size(points: Option<f64>) {
    let settled = SETTLED_SIZE.with(Cell::get);
    LOOK.with(|look| {
        let mut look = look.borrow_mut();
        look.font_size = match points {
            Some(points) => (look.font_size + points).clamp(SMALLEST, LARGEST),
            None => settled,
        };
    });
    GENERATION.with(|generation| generation.set(generation.get() + 1));
}
