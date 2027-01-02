//! Let GTK measure controls again when the font, labels or available
//! width change. Keep the original controls, focus order and signals.
use gtk::prelude::*;

pub fn row(gap: u32) -> gtk::FlowBox {
    let row = gtk::FlowBox::builder()
        .min_children_per_line(1)
        .max_children_per_line(16)
        .selection_mode(gtk::SelectionMode::None)
        .column_spacing(gap)
        .row_spacing(gap)
        .build();
    row.add_css_class("drift-actions");
    row
}

pub fn add(row: &gtk::FlowBox, control: &impl IsA<gtk::Widget>) {
    let child = gtk::FlowBoxChild::new();
    child.set_focusable(false);
    child.set_child(Some(control));
    // A hidden command should not reserve a cell or an extra line.
    control
        .bind_property("visible", &child, "visible")
        .sync_create()
        .build();
    row.insert(&child, -1);
}
