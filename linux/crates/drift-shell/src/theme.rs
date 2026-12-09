//! Themes and the roles that paint with them: the Linux twin of the Mac's
//! `Themes.swift`, `ThemeColors.swift` and `ThemeRoles.swift`
//! (docs/theme.md). A theme is a foreground, a background, the sixteen
//! colors of a terminal palette, a cursor and a selection; each role takes
//! one of those. `theme.toml` may give a role a color of its own
//! (`RoleOverrides`), and `themes/` holds themes of the person's own.

use std::path::Path;

use crate::toml::{Diagnostic, Document, Value};

/// A color, eight bits a channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
}

impl Rgb {
    /// The color written `0xRRGGBB`.
    #[must_use]
    pub const fn hex(value: u32) -> Self {
        Self {
            r: ((value >> 16) & 0xFF) as u8,
            g: ((value >> 8) & 0xFF) as u8,
            b: (value & 0xFF) as u8,
        }
    }

    /// The color written `"#rrggbb"`, or `"#rgb"` with each digit
    /// doubled (the `#` may be left out), as the Mac's `RGBColor` reads.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#').unwrap_or(text);
        if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        match digits.len() {
            6 => u32::from_str_radix(digits, 16).ok().map(Self::hex),
            3 => {
                let nibble = |at: usize| u8::from_str_radix(&digits[at..=at], 16).ok();
                Some(Self {
                    r: nibble(0)? * 17,
                    g: nibble(1)? * 17,
                    b: nibble(2)? * 17,
                })
            }
            _ => None,
        }
    }

    /// The color as a file writes it: `#rrggbb`.
    #[must_use]
    pub fn written(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// This color moved `amount` (0 to 1) of the way to `other`, rounded as
    /// the Mac rounds.
    #[must_use]
    pub fn mixed(self, other: Self, amount: f64) -> Self {
        let fraction = if amount.is_nan() {
            0.0
        } else {
            amount.clamp(0.0, 1.0)
        };
        let channel = |from: u8, to: u8| -> u8 {
            (f64::from(from) + (f64::from(to) - f64::from(from)) * fraction).round() as u8
        };
        Self {
            r: channel(self.r, other.r),
            g: channel(self.g, other.g),
            b: channel(self.b, other.b),
        }
    }

    /// The channels as fractions, for drawing.
    #[must_use]
    pub fn fractions(self) -> (f32, f32, f32) {
        (
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
        )
    }
}

/// The colors of one theme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeColors {
    /// What text is drawn on.
    pub background: Rgb,
    /// Text nothing else claims.
    pub foreground: Rgb,
    /// The sixteen ANSI colors: black, red, green, yellow, blue, magenta,
    /// cyan, white, then their bright forms.
    pub palette: [Rgb; 16],
    /// The caret.
    pub cursor: Rgb,
    /// Behind selected text.
    pub selection_background: Rgb,
    /// Selected text.
    pub selection_foreground: Rgb,
    /// What `theme.toml` says of roles, over what the theme gives them.
    pub roles: RoleOverrides,
}

/// A theme by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    /// The name settings call it by.
    pub name: String,
    /// Its colors.
    pub colors: ThemeColors,
    /// Whether drift comes with it.
    pub built_in: bool,
}

impl Theme {
    fn ours(name: &str, colors: ThemeColors) -> Self {
        Self {
            name: name.to_owned(),
            colors,
            built_in: true,
        }
    }
}

/// The theme drift has until the settings name another.
pub const STANDARD: &str = "Drift Dark";

const MOCHA: [u32; 16] = [
    0x45475A, 0xF38BA8, 0xA6E3A1, 0xF9E2AF, 0x89B4FA, 0xF5C2E7, 0x94E2D5, 0xBAC2DE, 0x585B70,
    0xF7AEC2, 0xC2ECBF, 0xFCD682, 0xAECCFC, 0xF398DA, 0xB1EAE1, 0xA6ADC8,
];
const LATTE: [u32; 16] = [
    0xBCC0CC, 0xD20F39, 0x40A02B, 0xDF8E1D, 0x1E66F5, 0xEA76CB, 0x179299, 0x5C5F77, 0xACB0BE,
    0xE7103F, 0x46B02F, 0xE49931, 0x3878F6, 0xEF95D7, 0x19A1A8, 0x6C6F85,
];

fn scheme(
    background: u32,
    foreground: u32,
    palette: [u32; 16],
    cursor: u32,
    selection: (u32, u32),
) -> ThemeColors {
    ThemeColors {
        background: Rgb::hex(background),
        foreground: Rgb::hex(foreground),
        palette: palette.map(Rgb::hex),
        cursor: Rgb::hex(cursor),
        selection_background: Rgb::hex(selection.0),
        selection_foreground: Rgb::hex(selection.1),
        roles: RoleOverrides::default(),
    }
}

/// The themes drift comes with, in the order the Mac lists them.
#[must_use]
pub fn built_in() -> Vec<Theme> {
    vec![
        Theme::ours(
            "Drift Dark",
            scheme(0x0A0A0A, 0xCDD6F4, MOCHA, 0x89B4FA, (0x334057, 0xCDD6F4)),
        ),
        Theme::ours(
            "Drift Light",
            scheme(0xFBFBFD, 0x4C4F69, LATTE, 0x1E66F5, (0xC9D8F8, 0x4C4F69)),
        ),
        Theme::ours(
            "Catppuccin Mocha",
            scheme(0x1E1E2E, 0xCDD6F4, MOCHA, 0xF5E0DC, (0xF5E0DC, 0x1E1E2E)),
        ),
        Theme::ours(
            "Catppuccin Latte",
            scheme(0xEFF1F5, 0x4C4F69, LATTE, 0xDC8A78, (0xDC8A78, 0xEFF1F5)),
        ),
        Theme::ours(
            "Dracula",
            scheme(
                0x282A36,
                0xF8F8F2,
                [
                    0x21222C, 0xFF5555, 0x50FA7B, 0xF1FA8C, 0xBD93F9, 0xFF79C6, 0x8BE9FD, 0xF8F8F2,
                    0x6272A4, 0xFF6E6E, 0x69FF94, 0xFFFFA5, 0xD6ACFF, 0xFF92DF, 0xA4FFFF, 0xFFFFFF,
                ],
                0xF8F8F2,
                (0x44475A, 0xFFFFFF),
            ),
        ),
        Theme::ours(
            "Gruvbox Dark",
            scheme(
                0x282828,
                0xEBDBB2,
                [
                    0x282828, 0xCC241D, 0x98971A, 0xD79921, 0x458588, 0xB16286, 0x689D6A, 0xA89984,
                    0x928374, 0xFB4934, 0xB8BB26, 0xFABD2F, 0x83A598, 0xD3869B, 0x8EC07C, 0xEBDBB2,
                ],
                0xEBDBB2,
                (0x665C54, 0xEBDBB2),
            ),
        ),
        Theme::ours(
            "Gruvbox Light",
            scheme(
                0xFBF1C7,
                0x3C3836,
                [
                    0xFBF1C7, 0xCC241D, 0x98971A, 0xD79921, 0x458588, 0xB16286, 0x689D6A, 0x7C6F64,
                    0x928374, 0x9D0006, 0x79740E, 0xB57614, 0x076678, 0x8F3F71, 0x427B58, 0x3C3836,
                ],
                0x3C3836,
                (0xD5C4A1, 0x3C3836),
            ),
        ),
        Theme::ours(
            "Nord",
            scheme(
                0x2E3440,
                0xD8DEE9,
                [
                    0x3B4252, 0xBF616A, 0xA3BE8C, 0xEBCB8B, 0x81A1C1, 0xB48EAD, 0x88C0D0, 0xE5E9F0,
                    0x596377, 0xBF616A, 0xA3BE8C, 0xEBCB8B, 0x81A1C1, 0xB48EAD, 0x8FBCBB, 0xECEFF4,
                ],
                0xECEFF4,
                (0x434C5E, 0xECEFF4),
            ),
        ),
        Theme::ours(
            "One Dark",
            scheme(
                0x282C34,
                0xABB2BF,
                [
                    0x3F4451, 0xE06C75, 0x98C379, 0xE5C07B, 0x61AFEF, 0xC678DD, 0x56B6C2, 0xABB2BF,
                    0x5C6370, 0xE06C75, 0x98C379, 0xD19A66, 0x61AFEF, 0xC678DD, 0x56B6C2, 0xFFFFFF,
                ],
                0x528BFF,
                (0x3E4451, 0xABB2BF),
            ),
        ),
        Theme::ours(
            "Tokyo Night",
            scheme(
                0x1A1B26,
                0xC0CAF5,
                [
                    0x15161E, 0xF7768E, 0x9ECE6A, 0xE0AF68, 0x7AA2F7, 0xBB9AF7, 0x7DCFFF, 0xA9B1D6,
                    0x414868, 0xF7768E, 0x9ECE6A, 0xFF9E64, 0x7AA2F7, 0xBB9AF7, 0x7DCFFF, 0xC0CAF5,
                ],
                0xC0CAF5,
                (0x283457, 0xC0CAF5),
            ),
        ),
        Theme::ours(
            "GitHub Light",
            scheme(
                0xFFFFFF,
                0x24292F,
                [
                    0x24292F, 0xCF222E, 0x116329, 0x4D2D00, 0x0969DA, 0x8250DF, 0x1B7C83, 0x6E7781,
                    0x57606A, 0xA40E26, 0x1A7F37, 0x953800, 0x218BFF, 0xA475F9, 0x3192AA, 0x8C959F,
                ],
                0x0969DA,
                (0xB6E3FF, 0x24292F),
            ),
        ),
    ]
}

/// The built-in theme called `name`.
#[must_use]
pub fn named(name: &str) -> Option<ThemeColors> {
    built_in()
        .into_iter()
        .find(|theme| theme.name == name)
        .map(|theme| theme.colors)
}

/// Where a role takes its color from in a theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The theme's foreground.
    Foreground,
    /// The theme's background.
    Background,
    /// One of the sixteen, by index.
    Palette(usize),
    /// The foreground moved this many ninths of the way to the background.
    Dimmed(u8),
    /// This color, whatever the theme is. Only `theme.toml` says this.
    Fixed(Rgb),
}

impl ThemeColors {
    /// The color `source` names in this theme.
    #[must_use]
    pub fn color(&self, source: Source) -> Rgb {
        match source {
            Source::Foreground => self.foreground,
            Source::Background => self.background,
            Source::Palette(index) => self.palette.get(index).copied().unwrap_or(self.foreground),
            Source::Dimmed(ninths) => self
                .foreground
                .mixed(self.background, f64::from(ninths) / 9.0),
            Source::Fixed(color) => color,
        }
    }

    /// The color source text of the role the engine calls `role` is
    /// painted in (`syntax.roles`, docs/theme.md): what `theme.toml`
    /// gives it, or failing that what the theme does. A parameter given no
    /// color of its own has the one a variable was given.
    #[must_use]
    pub fn role_color(&self, role: &str) -> Rgb {
        if role == "parameter" && !self.roles.syntax.contains_key("parameter") {
            return self.role_color("variable");
        }
        self.color(
            self.roles
                .syntax
                .get(role)
                .copied()
                .unwrap_or_else(|| role_source(role)),
        )
    }

    /// Whether the role is drawn slanted: what `theme.toml` says under
    /// `[italic]`, or failing that what the role is by itself.
    #[must_use]
    pub fn role_is_italic(&self, role: &str) -> bool {
        self.roles
            .italic
            .get(role)
            .copied()
            .unwrap_or_else(|| role_is_italic(role))
    }

    /// Whether its background is darker than its text, as the Mac weighs
    /// them.
    #[must_use]
    pub fn is_dark(&self) -> bool {
        let light =
            |color: Rgb| u32::from(color.r) * 3 + u32::from(color.g) * 6 + u32::from(color.b);
        light(self.background) < light(self.foreground)
    }

    /// A plain scheme: the usual sixteen colors of a terminal. A theme file
    /// that leaves a color out gets the one here.
    #[must_use]
    pub fn plain() -> Self {
        let mut colors = scheme(
            0x282C34,
            0xFFFFFF,
            [
                0x1D1F21, 0xCC6666, 0xB5BD68, 0xF0C674, 0x81A2BE, 0xB294BB, 0x8ABEB7, 0xC5C8C6,
                0x666666, 0xD54E53, 0xB9CA4A, 0xE7C547, 0x7AA6DA, 0xC397D8, 0x70C0B1, 0xEAEAEA,
            ],
            0xFFFFFF,
            (0xFFFFFF, 0x282C34),
        );
        colors.cursor = colors.foreground;
        colors
    }
}

/// What `theme.toml` says (docs/theme.md): a color for a role, and whether
/// a role is slanted, over what the theme and the role give.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoleOverrides {
    /// Where each role named under `[syntax]` takes its color from.
    pub syntax: std::collections::BTreeMap<String, Source>,
    /// Whether each role named under `[italic]` is slanted.
    pub italic: std::collections::BTreeMap<String, bool>,
}

impl RoleOverrides {
    /// What `file` says, and what is wrong with it.
    #[must_use]
    pub fn read(file: &Document) -> (Self, Vec<Diagnostic>) {
        let mut overrides = Self::default();
        let mut problems = file.diagnostics.clone();
        for entry in &file.entries {
            let (slant, name) = if let Some(name) = entry.path.strip_prefix("italic.") {
                (true, name)
            } else if let Some(name) = entry.path.strip_prefix("syntax.") {
                (false, name)
            } else {
                problems.push(Diagnostic::new(
                    entry.line,
                    format!("there is nothing named {} to set", entry.path),
                ));
                continue;
            };
            if !ROLES.contains(&name) {
                problems.push(Diagnostic::new(
                    entry.line,
                    format!("there is no role named {name}"),
                ));
                continue;
            }
            if slant {
                if let Value::Boolean(whether) = entry.value {
                    overrides.italic.insert(name.to_owned(), whether);
                } else {
                    problems.push(Diagnostic::new(
                        entry.line,
                        format!("{} is true or false", entry.path),
                    ));
                }
                continue;
            }
            match source_of(&entry.value) {
                Some(source) => {
                    overrides.syntax.insert(name.to_owned(), source);
                }
                None => problems.push(Diagnostic::new(
                    entry.line,
                    format!(
                        "{} is a color (\"#rrggbb\"), a number from 0 to 15, \"foreground\", or \"background\"",
                        entry.path
                    ),
                )),
            }
        }
        problems.sort_by_key(|problem| problem.line);
        (overrides, problems)
    }
}

/// A role's color as `theme.toml` writes it.
fn source_of(value: &Value) -> Option<Source> {
    match value {
        Value::Integer(index) if (0..=15).contains(index) => Some(Source::Palette(*index as usize)),
        Value::String(text) if text == "foreground" => Some(Source::Foreground),
        Value::String(text) if text == "background" => Some(Source::Background),
        Value::String(text) if text.starts_with('#') => Rgb::parse(text).map(Source::Fixed),
        _ => None,
    }
}

impl Source {
    /// How `theme.toml` writes this; `None` for what a file cannot say.
    #[must_use]
    pub fn written(self) -> Option<Value> {
        match self {
            Self::Foreground => Some(Value::String("foreground".to_owned())),
            Self::Background => Some(Value::String("background".to_owned())),
            Self::Palette(index) => Some(Value::Integer(index as i64)),
            Self::Fixed(color) => Some(Value::String(color.written())),
            Self::Dimmed(_) => None,
        }
    }
}

/// The colors a theme file gives (`themes/<name>.toml`, docs/config.md),
/// and what is wrong with it. A color it leaves out is the one a plain
/// scheme has, and the cursor and the selection are made from the text and
/// the background.
#[must_use]
pub fn read_theme_file(file: &Document) -> (ThemeColors, Vec<Diagnostic>) {
    let plain = ThemeColors::plain();
    let mut problems = file.diagnostics.clone();
    let mut background = plain.background;
    let mut foreground = plain.foreground;
    let mut palette = plain.palette;
    let mut cursor = None;
    let mut selection_background = None;
    let mut selection_foreground = None;
    for entry in &file.entries {
        let mut color = || match &entry.value {
            Value::String(text) if Rgb::parse(text).is_some() => Rgb::parse(text),
            _ => {
                problems.push(Diagnostic::new(
                    entry.line,
                    format!("{} is a color in quotes, as in \"#1e1e2e\"", entry.path),
                ));
                None
            }
        };
        match entry.path.as_str() {
            "background" => background = color().unwrap_or(background),
            "foreground" => foreground = color().unwrap_or(foreground),
            "cursor" => cursor = color(),
            "selection_background" => selection_background = color(),
            "selection_foreground" => selection_foreground = color(),
            "palette" => {
                let read: Vec<Rgb> = match &entry.value {
                    Value::Array(values) => values
                        .iter()
                        .filter_map(|value| match value {
                            Value::String(text) => Rgb::parse(text),
                            _ => None,
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                match <[Rgb; 16]>::try_from(read) {
                    Ok(read) => palette = read,
                    Err(_) => problems.push(Diagnostic::new(
                        entry.line,
                        "palette is a list of the sixteen colors, each in quotes",
                    )),
                }
            }
            other => problems.push(Diagnostic::new(
                entry.line,
                format!("a theme has no {other}"),
            )),
        }
    }
    problems.sort_by_key(|problem| problem.line);
    let colors = ThemeColors {
        background,
        foreground,
        palette,
        cursor: cursor.unwrap_or(foreground),
        selection_background: selection_background.unwrap_or(foreground),
        selection_foreground: selection_foreground.unwrap_or(background),
        roles: RoleOverrides::default(),
    };
    (colors, problems)
}

/// Every theme there is: drift's, then the ones in `themes` (the folder
/// beside config.toml) by name, one of yours in the place of one of drift's
/// of the same name. A file that cannot be read is said in `problems`, by
/// its name, with what is wrong in it.
#[must_use]
pub fn all(themes: Option<&Path>) -> (Vec<Theme>, Vec<(String, Diagnostic)>) {
    let mut found = built_in();
    let mut problems = Vec::new();
    let Some(folder) = themes else {
        return (found, problems);
    };
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| {
                    path.extension()
                        .is_some_and(|extension| extension == "toml")
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut texts = Vec::new();
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let Some(name) = file
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
        else {
            continue;
        };
        texts.push((name, text));
    }
    lay_over(&mut found, &mut problems, texts);
    (found, problems)
}

/// Every theme there is: drift's, then each of `yours`, a name and what
/// a theme's file would say, as `all` has them from a folder.
#[must_use]
pub fn all_of(yours: Vec<(String, String)>) -> (Vec<Theme>, Vec<(String, Diagnostic)>) {
    let mut found = built_in();
    let mut problems = Vec::new();
    lay_over(&mut found, &mut problems, yours);
    (found, problems)
}

/// Reads each of `texts`, a theme's name and its file's text, into
/// `found`: one of yours in the place of one of drift's of its name.
fn lay_over(
    found: &mut Vec<Theme>,
    problems: &mut Vec<(String, Diagnostic)>,
    texts: Vec<(String, String)>,
) {
    for (name, text) in texts {
        let (colors, diagnostics) = read_theme_file(&Document::parse(&text));
        problems.extend(
            diagnostics
                .into_iter()
                .map(|problem| (format!("themes/{name}.toml"), problem)),
        );
        let theme = Theme {
            name,
            colors,
            built_in: false,
        };
        match found.iter_mut().find(|known| known.name == theme.name) {
            Some(known) => *known = theme,
            None => found.push(theme),
        }
    }
}

/// Every role this shell knows, in the engine's order (`syntax.roles`).
/// A test in drift-gtk holds it to the engine's own list.
pub const ROLES: &[&str] = &[
    "plain",
    "keyword",
    "string",
    "number",
    "comment",
    "function",
    "type",
    "constant",
    "variable",
    "operator",
    "punctuation",
    "property",
    "tag",
    "attribute",
    "escape",
    "heading",
    "link",
    "emphasis",
    "strong",
    "parameter",
];

/// Where the role the engine calls `role` takes its color from: the table
/// in docs/theme.md. A role this shell does not know is the foreground.
#[must_use]
pub fn role_source(role: &str) -> Source {
    match role {
        "keyword" => Source::Palette(5),
        "string" => Source::Palette(2),
        "number" | "constant" => Source::Palette(11),
        "comment" => Source::Palette(8),
        "function" | "heading" => Source::Palette(4),
        "type" | "attribute" => Source::Palette(3),
        "operator" | "escape" | "link" => Source::Palette(6),
        "punctuation" => Source::Dimmed(3),
        "property" => Source::Palette(12),
        "tag" => Source::Palette(1),
        _ => Source::Foreground,
    }
}

/// Whether the role is drawn bold.
#[must_use]
pub fn role_is_bold(role: &str) -> bool {
    matches!(role, "heading" | "strong")
}

/// Whether the role is drawn slanted.
#[must_use]
pub fn role_is_italic(role: &str) -> bool {
    matches!(role, "emphasis" | "parameter")
}

/// The colors of the chrome, by what they are for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accent {
    /// What has the focus.
    Focus,
    /// Went well.
    Success,
    /// Went wrong.
    Failure,
    /// Wants attention.
    Bell,
    /// Text.
    Text,
    /// Text that matters less: line numbers, say.
    Subtext,
    /// Lines and rules.
    Overlay,
}

impl Accent {
    /// Where the accent takes its color from.
    #[must_use]
    pub fn source(self) -> Source {
        match self {
            Self::Focus => Source::Palette(4),
            Self::Success => Source::Palette(2),
            Self::Failure => Source::Palette(1),
            Self::Bell => Source::Palette(3),
            Self::Text => Source::Foreground,
            Self::Subtext => Source::Dimmed(2),
            Self::Overlay => Source::Dimmed(5),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_standard_theme_is_built_in() {
        let colors = named(STANDARD).expect("Drift Dark");
        assert_eq!(colors.background, Rgb::hex(0x0A0A0A));
        assert_eq!(colors.role_color("keyword"), Rgb::hex(0xF5C2E7));
    }

    #[test]
    fn dimmed_ninths_land_on_catppuccins_grays() {
        // On Mocha, punctuation (3/9) is overlay2 and subtext (2/9) subtext0.
        let mocha = named("Catppuccin Mocha").expect("Mocha");
        assert_eq!(mocha.role_color("punctuation"), Rgb::hex(0x9399B2));
        assert_eq!(mocha.color(Accent::Subtext.source()), Rgb::hex(0xA6ADC8));
        assert_eq!(mocha.color(Accent::Overlay.source()), Rgb::hex(0x6C7086));
    }

    #[test]
    fn every_engine_role_has_a_known_source() {
        // Roles the engine names that are not listed take the foreground
        // on purpose: plain, variable, emphasis, strong, parameter.
        for role in ["plain", "variable", "emphasis", "strong", "parameter"] {
            assert_eq!(role_source(role), Source::Foreground);
        }
        assert!(role_is_italic("parameter"));
        assert!(role_is_bold("heading"));
    }

    #[test]
    fn colors_parse_with_or_without_a_hash() {
        assert_eq!(Rgb::parse("#ff79c6"), Some(Rgb::hex(0xFF79C6)));
        assert_eq!(Rgb::parse("FF79C6"), Some(Rgb::hex(0xFF79C6)));
        assert_eq!(Rgb::parse("#ff79c"), None);
        assert_eq!(Rgb::parse("#gg79c6"), None);
    }

    #[test]
    fn there_are_eleven_built_in_themes_with_unique_names() {
        let themes = built_in();
        assert_eq!(themes.len(), 11);
        let mut names: Vec<_> = themes.iter().map(|theme| theme.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 11);
    }

    #[test]
    fn three_digit_colors_double_each_digit() {
        assert_eq!(Rgb::parse("#abc"), Some(Rgb::hex(0xAABBCC)));
        assert_eq!(Rgb::hex(0xFF79C6).written(), "#ff79c6");
    }

    #[test]
    fn theme_toml_gives_roles_colors_and_slants() {
        let file = Document::parse(
            "[syntax]\nkeyword = \"#ff79c6\"\ncomment = 8\nstring = \"foreground\"\nnope = 3\nnumber = 16\n[italic]\nparameter = false\ncomment = true\n",
        );
        let (roles, problems) = RoleOverrides::read(&file);
        let lines: Vec<usize> = problems.iter().map(|problem| problem.line).collect();
        assert_eq!(lines, vec![5, 6]);
        let mut colors = named("Catppuccin Mocha").expect("Mocha");
        colors.roles = roles;
        assert_eq!(colors.role_color("keyword"), Rgb::hex(0xFF79C6));
        assert_eq!(colors.role_color("comment"), colors.palette[8]);
        assert_eq!(colors.role_color("string"), colors.foreground);
        assert!(!colors.role_is_italic("parameter"));
        assert!(colors.role_is_italic("comment"));
        assert!(colors.role_is_italic("emphasis"));
    }

    #[test]
    fn a_parameter_follows_the_variable_until_it_has_its_own() {
        let mut colors = named(STANDARD).expect("Drift Dark");
        colors
            .roles
            .syntax
            .insert("variable".into(), Source::Palette(1));
        assert_eq!(colors.role_color("parameter"), colors.palette[1]);
        colors
            .roles
            .syntax
            .insert("parameter".into(), Source::Palette(2));
        assert_eq!(colors.role_color("parameter"), colors.palette[2]);
    }

    #[test]
    fn a_theme_file_fills_what_it_leaves_out_from_a_plain_scheme() {
        let (colors, problems) = read_theme_file(&Document::parse(
            "background = \"#101418\"\nforeground = \"#d0d6de\"\ncursor = 3\npalette = [\"#000000\"]\nshade = \"#fff\"\n",
        ));
        assert_eq!(colors.background, Rgb::hex(0x101418));
        assert_eq!(colors.cursor, Rgb::hex(0xD0D6DE));
        assert_eq!(colors.selection_foreground, Rgb::hex(0x101418));
        assert_eq!(colors.palette, ThemeColors::plain().palette);
        assert_eq!(problems.len(), 3);
        assert!(colors.is_dark());
        assert!(!named("GitHub Light").expect("GitHub Light").is_dark());
    }

    #[test]
    fn a_theme_of_your_own_joins_the_list_or_takes_a_place() {
        let folder = std::env::temp_dir().join(format!("drift-themes-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        std::fs::write(folder.join("Mine.toml"), "background = \"#123456\"\n").expect("write");
        std::fs::write(
            folder.join("Nord.toml"),
            "background = \"#000000\"\nx = 1\n",
        )
        .expect("write");
        std::fs::write(folder.join("notes.txt"), "not a theme").expect("write");
        let (themes, problems) = all(Some(&folder));
        std::fs::remove_dir_all(&folder).expect("clean up");
        assert_eq!(themes.len(), 12);
        let nord = themes
            .iter()
            .find(|theme| theme.name == "Nord")
            .expect("Nord");
        assert!(!nord.built_in);
        assert_eq!(nord.colors.background, Rgb::hex(0));
        assert_eq!(themes.last().map(|theme| theme.name.as_str()), Some("Mine"));
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].0, "themes/Nord.toml");
    }
}
