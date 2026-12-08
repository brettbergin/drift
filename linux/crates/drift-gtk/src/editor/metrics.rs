//! The font and the sizes everything in the editor is laid out by.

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
}

impl Default for Look {
    fn default() -> Self {
        Self {
            font_family: "JetBrainsMono NF, JetBrains Mono, DejaVu Sans Mono, monospace".to_owned(),
            font_size: 14.0,
            line_height: 10.0,
            padding_x: 12.0,
            padding_y: 10.0,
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
    /// One character, in pixels (the font is fixed-width).
    pub char_width: f64,
    /// The look these came from.
    pub look: Look,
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
            char_width: f64::from(logical.width()) / 10.0,
            look: look.clone(),
        }
    }

    /// The width of the line numbers' column for a document of `lines`.
    pub fn gutter_width(&self, lines: u64) -> f64 {
        let digits = lines.max(1).to_string().len().max(3) as f64;
        ((digits + 3.0) * self.char_width).ceil()
    }
}
