//! Themes and the roles that paint with them: the Linux twin of the Mac's
//! `Themes.swift`, `ThemeColors.swift` and `ThemeRoles.swift`
//! (docs/theme.md). A theme is a foreground, a background, the sixteen
//! colors of a terminal palette, a cursor and a selection; each role takes
//! one of those.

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

    /// The color written `"#rrggbb"` (the `#` may be left out).
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#').unwrap_or(text);
        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(digits, 16).ok().map(Self::hex)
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
}

/// A theme by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    /// The name settings call it by.
    pub name: &'static str,
    /// Its colors.
    pub colors: ThemeColors,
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
    }
}

/// The themes drift comes with, in the order the Mac lists them.
#[must_use]
pub fn built_in() -> Vec<Theme> {
    vec![
        Theme {
            name: "Drift Dark",
            colors: scheme(0x0A0A0A, 0xCDD6F4, MOCHA, 0x89B4FA, (0x334057, 0xCDD6F4)),
        },
        Theme {
            name: "Drift Light",
            colors: scheme(0xFBFBFD, 0x4C4F69, LATTE, 0x1E66F5, (0xC9D8F8, 0x4C4F69)),
        },
        Theme {
            name: "Catppuccin Mocha",
            colors: scheme(0x1E1E2E, 0xCDD6F4, MOCHA, 0xF5E0DC, (0xF5E0DC, 0x1E1E2E)),
        },
        Theme {
            name: "Catppuccin Latte",
            colors: scheme(0xEFF1F5, 0x4C4F69, LATTE, 0xDC8A78, (0xDC8A78, 0xEFF1F5)),
        },
        Theme {
            name: "Dracula",
            colors: scheme(
                0x282A36,
                0xF8F8F2,
                [
                    0x21222C, 0xFF5555, 0x50FA7B, 0xF1FA8C, 0xBD93F9, 0xFF79C6, 0x8BE9FD, 0xF8F8F2,
                    0x6272A4, 0xFF6E6E, 0x69FF94, 0xFFFFA5, 0xD6ACFF, 0xFF92DF, 0xA4FFFF, 0xFFFFFF,
                ],
                0xF8F8F2,
                (0x44475A, 0xFFFFFF),
            ),
        },
        Theme {
            name: "Gruvbox Dark",
            colors: scheme(
                0x282828,
                0xEBDBB2,
                [
                    0x282828, 0xCC241D, 0x98971A, 0xD79921, 0x458588, 0xB16286, 0x689D6A, 0xA89984,
                    0x928374, 0xFB4934, 0xB8BB26, 0xFABD2F, 0x83A598, 0xD3869B, 0x8EC07C, 0xEBDBB2,
                ],
                0xEBDBB2,
                (0x665C54, 0xEBDBB2),
            ),
        },
        Theme {
            name: "Gruvbox Light",
            colors: scheme(
                0xFBF1C7,
                0x3C3836,
                [
                    0xFBF1C7, 0xCC241D, 0x98971A, 0xD79921, 0x458588, 0xB16286, 0x689D6A, 0x7C6F64,
                    0x928374, 0x9D0006, 0x79740E, 0xB57614, 0x076678, 0x8F3F71, 0x427B58, 0x3C3836,
                ],
                0x3C3836,
                (0xD5C4A1, 0x3C3836),
            ),
        },
        Theme {
            name: "Nord",
            colors: scheme(
                0x2E3440,
                0xD8DEE9,
                [
                    0x3B4252, 0xBF616A, 0xA3BE8C, 0xEBCB8B, 0x81A1C1, 0xB48EAD, 0x88C0D0, 0xE5E9F0,
                    0x596377, 0xBF616A, 0xA3BE8C, 0xEBCB8B, 0x81A1C1, 0xB48EAD, 0x8FBCBB, 0xECEFF4,
                ],
                0xECEFF4,
                (0x434C5E, 0xECEFF4),
            ),
        },
        Theme {
            name: "One Dark",
            colors: scheme(
                0x282C34,
                0xABB2BF,
                [
                    0x3F4451, 0xE06C75, 0x98C379, 0xE5C07B, 0x61AFEF, 0xC678DD, 0x56B6C2, 0xABB2BF,
                    0x5C6370, 0xE06C75, 0x98C379, 0xD19A66, 0x61AFEF, 0xC678DD, 0x56B6C2, 0xFFFFFF,
                ],
                0x528BFF,
                (0x3E4451, 0xABB2BF),
            ),
        },
        Theme {
            name: "Tokyo Night",
            colors: scheme(
                0x1A1B26,
                0xC0CAF5,
                [
                    0x15161E, 0xF7768E, 0x9ECE6A, 0xE0AF68, 0x7AA2F7, 0xBB9AF7, 0x7DCFFF, 0xA9B1D6,
                    0x414868, 0xF7768E, 0x9ECE6A, 0xFF9E64, 0x7AA2F7, 0xBB9AF7, 0x7DCFFF, 0xC0CAF5,
                ],
                0xC0CAF5,
                (0x283457, 0xC0CAF5),
            ),
        },
        Theme {
            name: "GitHub Light",
            colors: scheme(
                0xFFFFFF,
                0x24292F,
                [
                    0x24292F, 0xCF222E, 0x116329, 0x4D2D00, 0x0969DA, 0x8250DF, 0x1B7C83, 0x6E7781,
                    0x57606A, 0xA40E26, 0x1A7F37, 0x953800, 0x218BFF, 0xA475F9, 0x3192AA, 0x8C959F,
                ],
                0x0969DA,
                (0xB6E3FF, 0x24292F),
            ),
        },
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
        }
    }

    /// The color source text of the role the engine calls `role` is
    /// painted in (`syntax.roles`, docs/theme.md).
    #[must_use]
    pub fn role_color(&self, role: &str) -> Rgb {
        self.color(role_source(role))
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
        let mut names: Vec<_> = themes.iter().map(|theme| theme.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 11);
    }
}
