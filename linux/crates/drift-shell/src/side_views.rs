//! The row of buttons at the foot of a window's side, and how wide each
//! page down the side is: the Mac's `SideRowLayout` (SideViews.swift) and
//! its widths for each panel (`EditorWindowController.usualWidth`,
//! `Session.PanelWidths`).

use std::collections::BTreeMap;

/// Where each button of the row at the foot of the side goes: the row's
/// width is shared out equally among its views, each button fills its
/// share. When the views would need shares narrower than the narrowest,
/// the last share is a button for the rest, which a menu lists; the view
/// down the side always keeps a button of its own. Lengths are in pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowLayout<T> {
    /// The views with a button of their own, in the order they are drawn.
    pub shown: Vec<T>,
    /// The views only the menu lists, in order.
    pub overflow: Vec<T>,
}

/// How far in from each end of the row the shares begin.
pub const INSET: f64 = 4.0;
/// The narrowest a share may be: any narrower and the rest go in a menu.
pub const NARROWEST_SHARE: f64 = 28.0;

impl<T: Copy + Eq> RowLayout<T> {
    /// Whether the last button is for the views that did not fit.
    #[must_use]
    pub fn has_more(&self) -> bool {
        !self.overflow.is_empty()
    }

    /// `views` fitted to a row `width` wide, `chosen` being the one down
    /// the side, at the look's `scale`.
    #[must_use]
    pub fn fit(views: &[T], chosen: Option<T>, width: f64, scale: f64) -> Self {
        let scale = if scale > 0.0 { scale } else { 1.0 };
        let room = (width - 2.0 * INSET * scale).max(0.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let capacity = (room / (NARROWEST_SHARE * scale)).floor() as usize;
        if views.len() <= capacity {
            return Self {
                shown: views.to_vec(),
                overflow: Vec::new(),
            };
        }
        if capacity == 0 {
            // No room for even the menu's button.
            return Self {
                shown: Vec::new(),
                overflow: Vec::new(),
            };
        }
        // One share goes to the button for the rest.
        let keep = capacity - 1;
        let mut shown: Vec<T> = views[..keep].to_vec();
        if keep > 0
            && let Some(chosen) = chosen
            && views.contains(&chosen)
            && !shown.contains(&chosen)
        {
            shown[keep - 1] = chosen;
        }
        let overflow = views
            .iter()
            .copied()
            .filter(|view| !shown.contains(view))
            .collect();
        Self { shown, overflow }
    }
}

/// A button of the row: one of the side's own pages, or the panel a
/// feature added, by its place in the features' list of panels (the
/// Mac's `SideView.Kind.feature(id)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot<P> {
    /// A page of the side's own.
    Page(P),
    /// The feature's panel at this place in the list.
    Panel(usize),
}

/// Every view the row offers, in order, as the Mac's `SideViews.all`:
/// the side's own `pages` (all but `feature`, the one page every
/// feature's panel is shown in), then a button for each of `panels`
/// features added. With no panel listed and `feature` among `pages`
/// (a panel shown as its feature goes), that page keeps its button.
/// The view down the side is `shown`; on `feature`, the panel at
/// `panel_shown`.
#[must_use]
pub fn row<P: Copy + Eq>(
    pages: &[P],
    feature: P,
    panels: usize,
    shown: Option<P>,
    panel_shown: Option<usize>,
) -> (Vec<Slot<P>>, Option<Slot<P>>) {
    let mut views: Vec<Slot<P>> = pages
        .iter()
        .copied()
        .filter(|page| *page != feature || panels == 0)
        .map(Slot::Page)
        .collect();
    views.extend((0..panels).map(Slot::Panel));
    let chosen = match shown {
        Some(page) if page == feature && panels > 0 => {
            panel_shown.filter(|index| *index < panels).map(Slot::Panel)
        }
        Some(page) => Some(Slot::Page(page)),
        None => None,
    };
    (views, chosen)
}

/// A button of the row that opens something where it always opens,
/// in place of putting a page down the side (the Mac's
/// `SideView.Kind.opens`): it runs a command, and is never the one
/// shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opens {
    /// The command it runs: `flow.console`.
    pub command: &'static str,
    /// The symbol it is drawn with.
    pub icon: &'static str,
    /// What it says under the pointer.
    pub help: &'static str,
}

/// The buttons that open something, after the side's own pages, in a
/// window on a folder: the Flow Console and Problems.
pub const OPENS: [Opens; 2] = [
    Opens {
        command: "flow.console",
        icon: "security-high-symbolic",
        help: "Flow Console",
    },
    Opens {
        command: "problem.list",
        icon: "dialog-warning-symbolic",
        help: "Problems",
    },
];

/// How narrow and how wide a page down the side may be, in pixels.
pub const WIDTHS: (f64, f64) = (120.0, 600.0);

/// How wide a page down the side is before its edge is dragged, by its
/// name (`files`, `search`, `changes`, `flows`, `outline`, `feature`).
#[must_use]
pub fn usual_width(page: &str) -> f64 {
    match page {
        "search" => 340.0,
        "changes" | "feature" => 300.0,
        "flows" => 380.0,
        _ => 240.0,
    }
}

/// The width each page was dragged to, by its name: within [`WIDTHS`],
/// one that is not a number dropped, and so is one at its usual width.
#[must_use]
pub fn kept_widths(widths: &BTreeMap<String, f64>) -> BTreeMap<String, f64> {
    widths
        .iter()
        .filter(|(_, width)| width.is_finite())
        .map(|(page, width)| (page.clone(), width.clamp(WIDTHS.0, WIDTHS.1)))
        .filter(|(page, width)| (*width - usual_width(page)).abs() > f64::EPSILON)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_buttons_that_open_run_commands_drift_has() {
        let catalog = crate::commands::catalog();
        for opens in OPENS {
            assert!(
                catalog.iter().any(|command| command.id == opens.command),
                "{} is not a command",
                opens.command
            );
            assert!(!opens.icon.is_empty() && !opens.help.is_empty());
        }
        assert_eq!(
            OPENS.map(|opens| opens.help),
            ["Flow Console", "Problems"],
            "as the Mac's row says them"
        );
    }

    #[test]
    fn everything_fits_in_a_wide_row() {
        let layout = RowLayout::fit(&[1, 2, 3, 4], Some(1), 260.0, 1.0);
        assert_eq!(layout.shown, [1, 2, 3, 4]);
        assert!(!layout.has_more());
    }

    #[test]
    fn what_does_not_fit_goes_behind_more() {
        // Room for three shares: two views and the menu's button.
        let width = 2.0 * INSET + 3.0 * NARROWEST_SHARE + 1.0;
        let layout = RowLayout::fit(&[1, 2, 3, 4, 5], Some(1), width, 1.0);
        assert_eq!(layout.shown, [1, 2]);
        assert_eq!(layout.overflow, [3, 4, 5]);
        assert!(layout.has_more());
    }

    #[test]
    fn the_view_down_the_side_keeps_its_button() {
        let width = 2.0 * INSET + 3.0 * NARROWEST_SHARE + 1.0;
        let layout = RowLayout::fit(&[1, 2, 3, 4, 5], Some(4), width, 1.0);
        assert_eq!(layout.shown, [1, 4]);
        assert_eq!(layout.overflow, [2, 3, 5]);
    }

    #[test]
    fn a_larger_look_fits_fewer() {
        let width = 2.0 * INSET + 6.0 * NARROWEST_SHARE;
        assert_eq!(
            RowLayout::fit(&[1, 2, 3, 4], None, width, 1.0).shown.len(),
            4
        );
        let large = RowLayout::fit(&[1, 2, 3, 4], None, width, 2.0);
        assert_eq!(large.shown, [1]);
        assert_eq!(large.overflow, [2, 3, 4]);
    }

    #[test]
    fn with_no_room_there_is_nothing() {
        let layout = RowLayout::fit(&[1, 2], Some(1), 10.0, 1.0);
        assert!(layout.shown.is_empty() && layout.overflow.is_empty());
        // Room for the menu alone: everything is in it.
        let menu = RowLayout::fit(&[1, 2], Some(2), 2.0 * INSET + NARROWEST_SHARE, 1.0);
        assert!(menu.shown.is_empty());
        assert_eq!(menu.overflow, [1, 2]);
    }

    #[test]
    fn each_features_panel_has_a_button_of_its_own() {
        // Pages 1 and 2, 9 the page features' panels are shown in.
        let (views, chosen) = row(&[1, 2, 9], 9, 2, Some(9), Some(1));
        assert_eq!(
            views,
            [Slot::Page(1), Slot::Page(2), Slot::Panel(0), Slot::Panel(1)]
        );
        assert_eq!(chosen, Some(Slot::Panel(1)));
        let (views, chosen) = row(&[1, 2], 9, 1, Some(2), None);
        assert_eq!(views, [Slot::Page(1), Slot::Page(2), Slot::Panel(0)]);
        assert_eq!(chosen, Some(Slot::Page(2)));
        // A panel shown whose feature has gone keeps the page's button.
        let (views, chosen) = row(&[1, 9], 9, 0, Some(9), Some(0));
        assert_eq!(views, [Slot::Page(1), Slot::Page(9)]);
        assert_eq!(chosen, Some(Slot::Page(9)));
    }

    #[test]
    fn each_page_has_its_own_usual_width() {
        assert!((usual_width("files") - 240.0).abs() < f64::EPSILON);
        assert!((usual_width("search") - 340.0).abs() < f64::EPSILON);
        assert!((usual_width("flows") - 380.0).abs() < f64::EPSILON);
    }

    #[test]
    fn widths_kept_are_within_bounds() {
        let widths = BTreeMap::from([
            ("search".to_owned(), 5000.0),
            ("changes".to_owned(), f64::NAN),
            ("flows".to_owned(), 10.0),
            ("feature".to_owned(), 300.0),
        ]);
        let kept = kept_widths(&widths);
        assert_eq!(
            kept,
            BTreeMap::from([("flows".to_owned(), 120.0), ("search".to_owned(), 600.0)])
        );
    }
}
