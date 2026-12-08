//! What a panel by the caret says (a hover, a completion's docs, a
//! signature's), laid out as the Mac's `TipStyle` lays it out: a line of a
//! list wraps under its words, not under its bullet, and a table's row
//! under its last column. A GTK label sets no line in from the others, so
//! each such line is a row of its own: its mark, then the rest, which
//! wraps under itself (`drift_shell::lsp::tip_pieces`).

use gtk::prelude::*;

use drift_shell::lsp::TipPiece;

/// A column of labels for a tip's parts.
#[derive(Clone)]
pub struct TipView {
    column: gtk::Box,
    /// How many characters wide a line is at most.
    width: i32,
    /// The style classes each label takes.
    classes: Vec<&'static str>,
}

impl TipView {
    /// A tip at most `width` characters wide, each label of it in
    /// `classes`.
    pub fn new(width: i32, classes: &[&'static str]) -> Self {
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        Self {
            column,
            width,
            classes: classes.to_vec(),
        }
    }

    /// The widget to put in a popover.
    pub fn widget(&self) -> &gtk::Box {
        &self.column
    }

    /// Shows `pieces`, one under the other.
    pub fn set(&self, pieces: &[TipPiece]) {
        while let Some(child) = self.column.first_child() {
            self.column.remove(&child);
        }
        for piece in pieces {
            match piece {
                TipPiece::Text(markup) => self.column.append(&self.label(markup, self.width)),
                // A line's height, empty.
                TipPiece::Gap => self.column.append(&self.label(" ", self.width)),
                TipPiece::Hanging { mark, rest } => {
                    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                    let mark = self.label(mark, -1);
                    mark.set_wrap(false);
                    mark.set_valign(gtk::Align::Start);
                    let marked = i32::try_from(mark.text().chars().count()).unwrap_or(0);
                    let rest = self.label(rest, (self.width - marked).max(8));
                    rest.set_hexpand(true);
                    row.append(&mark);
                    row.append(&rest);
                    self.column.append(&row);
                }
            }
        }
    }

    fn label(&self, markup: &str, width: i32) -> gtk::Label {
        let label = gtk::Label::new(None);
        label.set_markup(markup);
        label.set_xalign(0.0);
        label.set_wrap(true);
        label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        label.set_max_width_chars(width);
        label.set_selectable(false);
        for class in &self.classes {
            label.add_css_class(class);
        }
        label
    }
}
