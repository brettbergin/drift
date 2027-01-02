//! The font of drift's chrome: the side, the tabs, the panels, the
//! status line and the pickers are drawn in the font the settings name
//! (`appearance.font_family`), as the editor's text is, and grow and
//! shrink with it when the font size keys change it. The Mac's
//! `EditorTheme.mono` and `scale` (PR 100, `ScaledChromeTests`).
//!
//! Window controls inherit the zoom once. The editor and monospaced panels
//! use absolute pixel sizes with the same factor, even inside another panel.

/// How big the chrome's text is, in pixels, while the editor's is at the
/// size the settings give.
pub const SIZE: f64 = 13.0;

/// The CSS class of what is drawn in drift's font.
pub const CLASS: &str = "drift-chrome";

/// How much bigger the chrome is drawn than at the settings' size: the
/// editor's size now over that one. A size is from the settings', however
/// big the text was before.
#[must_use]
pub fn scale(size_now: f64, settled: f64) -> f64 {
    if settled > 0.0 && size_now > 0.0 {
        size_now / settled
    } else {
        1.0
    }
}

/// A length of the chrome at `scale`, to a whole pixel.
#[must_use]
pub fn scaled(length: f64, scale: f64) -> f64 {
    (length * scale).round()
}

/// `name` as a CSS string.
fn quoted(name: &str) -> String {
    let mut out = String::from("\"");
    for character in name.chars() {
        if matches!(character, '"' | '\\') {
            out.push('\\');
        }
        if !character.is_control() {
            out.push(character);
        }
    }
    out.push('"');
    out
}

/// The CSS font-family list for `families`: each named, in order, then
/// the system's monospaced font, used when none of them is installed.
#[must_use]
pub fn font_family(families: &[String]) -> String {
    families
        .iter()
        .map(|family| family.trim())
        .filter(|family| !family.is_empty())
        .map(quoted)
        .chain(std::iter::once("monospace".to_owned()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The CSS that draws the chrome in `families` at `scale`. Everything in
/// it takes the font, even what asks for the system's monospaced one;
/// sizes inside it are relative to its size.
#[must_use]
pub fn css(families: &[String], scale: f64) -> String {
    let family = font_family(families);
    // Inherit the system face for native controls and prose.
    let percent = (scale * 10000.).round() / 100.;
    let size = (SIZE * scale * 100.0).round() / 100.0;
    format!(
        ".{CLASS} {{ font-size: {size}px; }}\n\
         .{CLASS}, .{CLASS} * {{ font-family: {family}; }}\n\
         window {{ font-size: {percent}%; }}\n\
         textview.monospace {{ font-size: 100%; }}\n\
         .caption {{ font-size: 0.82em; }}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chrome_grows_with_the_text() {
        assert_eq!(scale(14.0, 14.0), 1.0);
        assert_eq!(scale(21.0, 14.0), 1.5);
        assert_eq!(scale(7.0, 14.0), 0.5);
        assert_eq!(scale(28.0, 14.0), 2.0, "a size is from the settings'");
        assert_eq!(scale(14.0, 0.0), 1.0);
        assert_eq!(scaled(22.0, 1.5), 33.0);
        assert_eq!(scaled(15.0, 1.5), 23.0, "22.5 is drawn as 23");
    }

    #[test]
    fn the_chrome_is_in_the_font_the_settings_name() {
        let families = vec!["No Such Font 123".to_owned(), "Menlo".to_owned()];
        assert_eq!(
            font_family(&families),
            "\"No Such Font 123\", \"Menlo\", monospace"
        );
        assert_eq!(font_family(&[]), "monospace", "the system's");
        assert_eq!(
            font_family(&["A \"B\"".to_owned(), " ".to_owned()]),
            "\"A \\\"B\\\"\", monospace"
        );
        let css = css(&["Menlo".to_owned()], 1.5);
        assert!(css.contains("window { font-size: 150%; }"));
        assert!(
            css.contains(".drift-chrome { font-size: 19.5px; }"),
            "{css}"
        );
        assert!(
            css.contains(".drift-chrome, .drift-chrome * { font-family: \"Menlo\", monospace; }"),
            "{css}"
        );
    }
}
