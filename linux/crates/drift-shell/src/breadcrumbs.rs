//! The breadcrumbs: where the caret is, as the folders down to its file
//! and then the things in the file the caret is inside, outermost first
//! (the Mac's `Breadcrumbs` and `BreadcrumbBarView`,
//! Sources/DriftCore/Breadcrumbs.swift).

use crate::outline::{self, Spot, Symbol};

/// What is between two crumbs.
pub const SEPARATOR: &str = "\u{203a}";
/// What stands for the crumbs that gave way for want of room.
pub const CUT: &str = "\u{2026}";

/// What a crumb is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A folder on the way to the file.
    Folder,
    /// The file.
    File,
    /// A thing in the file the caret is inside.
    Symbol,
}

/// One step of the way to the caret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    /// What it is called.
    pub title: String,
    /// What it is.
    pub kind: Kind,
    /// A folder's or file's place from the window's folder. `None` for a
    /// thing in the file, and for a file not under the folder.
    pub path: Option<String>,
    /// A thing's place in the outline the crumbs were made from.
    pub symbol: Option<usize>,
}

/// The folder `path` is in, from the window's folder: where what is
/// beside it is listed from. The empty path is the folder itself.
#[must_use]
pub fn folder_of(path: &str) -> &str {
    path.rfind('/').map_or("", |slash| &path[..slash])
}

/// The crumbs for the caret at `caret` in the file named `name`: the
/// folders down to it from the window's folder and the file, then the
/// things in `symbols` the caret is inside. `relative` is the file's
/// place from the window's folder; a file not under it (`None`) is its
/// name alone.
#[must_use]
pub fn crumbs(name: &str, relative: Option<&str>, symbols: &[Symbol], caret: Spot) -> Vec<Crumb> {
    let mut crumbs = Vec::new();
    match relative.filter(|relative| !relative.is_empty()) {
        Some(relative) => {
            let names: Vec<&str> = relative.split('/').filter(|n| !n.is_empty()).collect();
            for (index, each) in names.iter().enumerate() {
                crumbs.push(Crumb {
                    title: (*each).to_owned(),
                    kind: if index + 1 == names.len() {
                        Kind::File
                    } else {
                        Kind::Folder
                    },
                    path: Some(names[..=index].join("/")),
                    symbol: None,
                });
            }
        }
        None => crumbs.push(Crumb {
            title: name.to_owned(),
            kind: Kind::File,
            path: None,
            symbol: None,
        }),
    }
    for index in outline::around(caret, symbols) {
        crumbs.push(Crumb {
            title: symbols[index].name.clone(),
            kind: Kind::Symbol,
            path: None,
            symbol: Some(index),
        });
    }
    crumbs
}

/// Whether a crumb is drawn in the text's own color: the things in the
/// file, and the last crumb; the way to them is quieter.
#[must_use]
pub fn is_bright(crumbs: &[Crumb], index: usize) -> bool {
    crumbs[index].kind == Kind::Symbol || index + 1 == crumbs.len()
}

/// How wide things are in the bar, to lay its crumbs out.
#[derive(Clone, Copy, Debug)]
pub struct Measures {
    /// The bar's width.
    pub width: f64,
    /// Space at each end of the bar.
    pub inset: f64,
    /// How far the mark between two crumbs, with the space around it,
    /// goes across.
    pub step: f64,
    /// How wide the mark for the crumbs that gave way is.
    pub cut: f64,
}

/// Where each crumb is across the bar, its start and width: `None` for
/// one that gave way. `widths` are the crumbs' titles' widths.
///
/// When the crumbs do not all fit, the ones at the start give way, so
/// the things the caret is inside are the last to go; the last of all
/// may be cut short when even it alone has no room.
#[must_use]
pub fn frames(widths: &[f64], measures: Measures) -> Vec<Option<(f64, f64)>> {
    if widths.is_empty() {
        return Vec::new();
    }
    let room = measures.width - 2.0 * measures.inset;
    let needed = |first: usize| {
        let shown = &widths[first..];
        let mut total: f64 =
            shown.iter().sum::<f64>() + (shown.len().saturating_sub(1)) as f64 * measures.step;
        if first > 0 {
            total += measures.cut + measures.step;
        }
        total
    };
    let mut first = 0;
    while first + 1 < widths.len() && needed(first) > room {
        first += 1;
    }
    let mut x = measures.inset;
    if first > 0 {
        x += measures.cut + measures.step;
    }
    let end = measures.width - measures.inset;
    widths
        .iter()
        .enumerate()
        .map(|(index, width)| {
            if index < first {
                return None;
            }
            if index > first {
                x += measures.step;
            }
            let width = width.min((end - x).max(0.0));
            let frame = (x, width);
            x += width;
            Some(frame)
        })
        .collect()
}

/// The crumb at `x` across the bar, if one is there.
#[must_use]
pub fn crumb_at(frames: &[Option<(f64, f64)>], x: f64) -> Option<usize> {
    frames.iter().position(|frame| {
        frame.is_some_and(|(start, width)| width > 0.0 && x >= start && x < start + width)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline::tests::sample;

    #[test]
    fn the_way_to_the_file_then_what_the_caret_is_in() {
        let crumbs = crumbs(
            "lib.rs",
            Some("src/net/lib.rs"),
            &sample(),
            Spot { line: 5, column: 0 },
        );
        let titles: Vec<&str> = crumbs.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, ["src", "net", "lib.rs", "A", "c", "d"]);
        assert_eq!(crumbs[1].path.as_deref(), Some("src/net"));
        assert_eq!(crumbs[1].kind, Kind::Folder);
        assert_eq!(crumbs[2].kind, Kind::File);
        assert_eq!(crumbs[2].path.as_deref(), Some("src/net/lib.rs"));
        assert_eq!(crumbs[5].symbol, Some(3));
        assert!(!is_bright(&crumbs, 2));
        assert!(is_bright(&crumbs, 3));
    }

    #[test]
    fn a_file_outside_the_folder_is_its_name_alone() {
        let crumbs = crumbs("x.rs", None, &[], Spot::default());
        assert_eq!(crumbs.len(), 1);
        assert_eq!(crumbs[0].title, "x.rs");
        assert_eq!(crumbs[0].path, None);
        assert!(is_bright(&crumbs, 0));
    }

    #[test]
    fn what_is_beside_a_path_is_listed_from_its_folder() {
        assert_eq!(folder_of("src/net/lib.rs"), "src/net");
        assert_eq!(folder_of("src"), "");
    }

    #[test]
    fn crumbs_that_fit_go_one_after_another() {
        let measures = Measures {
            width: 200.0,
            inset: 10.0,
            step: 10.0,
            cut: 5.0,
        };
        let frames = frames(&[30.0, 40.0], measures);
        assert_eq!(frames, vec![Some((10.0, 30.0)), Some((50.0, 40.0))]);
        assert_eq!(crumb_at(&frames, 55.0), Some(1));
        assert_eq!(crumb_at(&frames, 45.0), None);
    }

    #[test]
    fn the_first_crumbs_give_way_when_there_is_no_room() {
        let measures = Measures {
            width: 100.0,
            inset: 10.0,
            step: 10.0,
            cut: 5.0,
        };
        // 30 + 10 + 30 + 10 + 30 = 110 > 80: the first goes, and the cut
        // mark takes 15: 15 + 30 + 10 + 30 = 85 > 80: the second goes too.
        let frames = frames(&[30.0, 30.0, 30.0], measures);
        assert_eq!(frames, vec![None, None, Some((25.0, 30.0))]);
        // The last alone is cut short.
        let frames = super::frames(&[30.0, 200.0], measures);
        assert_eq!(frames, vec![None, Some((25.0, 65.0))]);
    }
}
