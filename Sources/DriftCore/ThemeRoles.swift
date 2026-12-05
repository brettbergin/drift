// What each color of a theme is used for in drift (docs/PLAN.md, section
// 7.2): one table from the theme's 16 colors plus its foreground and
// background to the roles syntax highlighting and the chrome paint with.
//
//     Role          Source                Catppuccin Mocha
//     ------------  --------------------  -----------------------------
//     Syntax
//     plain         foreground            #cdd6f4 text
//     variable      foreground            #cdd6f4 text
//     keyword       5   magenta           #f5c2e7 pink
//     string        2   green             #a6e3a1 green
//     number        11  bright yellow     #fcd682
//     constant      11  bright yellow     #fcd682
//     function      4   blue              #89b4fa blue
//     type          3   yellow            #f9e2af yellow
//     operator      6   cyan              #94e2d5 teal
//     punctuation   dimmed 3/9            #9399b2 overlay2
//     comment       8   bright black      #585b70 surface2
//     property      12  bright blue       #aeccfc
//     tag           1   red               #f38ba8 red
//     attribute     3   yellow            #f9e2af yellow
//     escape        6   cyan              #94e2d5 teal
//     heading       4   blue              #89b4fa blue      bold
//     link          6   cyan              #94e2d5 teal
//     emphasis      foreground            #cdd6f4 text      italic
//     strong        foreground            #cdd6f4 text      bold
//     parameter     as variable           #cdd6f4 text      italic
//     Accents
//     focus         4   blue              #89b4fa blue
//     success       2   green             #a6e3a1 green
//     failure       1   red               #f38ba8 red
//     bell          3   yellow            #f9e2af yellow
//     flash         12  bright blue       #aeccfc
//     text          foreground            #cdd6f4 text
//     subtext       dimmed 2/9            #a6adc8 subtext0
//     overlay       dimmed 5/9            #6c7086 overlay0
//
// The hues are the usual base16 pairing for a 16-color terminal: keywords
// magenta, strings green, functions blue, types yellow, comments bright
// black. base16 puts numbers and constants on orange, which the 16 colors
// do not have; bright yellow stands in.
//
// "Dimmed n/9" is the foreground moved n ninths of the way to the
// background. Ninths are how Catppuccin spaces its own grays between text
// and base, so on Mocha these land exactly on its named colors; on any
// other theme they are still that theme's foreground, faded, on light and
// dark alike. That is why subtext is not palette 15, though on Mocha the
// two are the same color: in 68 of the 181 light themes Ghostty 1.4.0
// ships, bright white is within 1.5:1 of the background. The dimmed
// subtext is under 3:1 in 20 of all 819.
//
// The Mocha column is the palette of the theme Ghostty 1.4.0 ships. It
// gives the values DriftUI's Rice hard-coded for focus, text, and subtext,
// and ghostgrid's for success, failure, and overlay. ghostgrid's bell
// (peach, #fab387) and flash (lavender, #b4befe) are not among Mocha's 16;
// yellow and bright blue are the nearest that are.

/// Where a role takes its color from in a theme.
public enum ColorSource: Equatable, Sendable {
    case foreground
    case background
    /// One of the 16 ANSI colors, by index.
    case palette(Int)
    /// This color, whatever the theme is. Only a theme file says this.
    case fixed(RGBColor)
    /// The foreground moved this many ninths of the way to the
    /// background: 0 is the foreground, 9 the background.
    case dimmed(ninths: Int)
}

/// What a span of source text is, for coloring. Tree-sitter capture names
/// map onto these in the engine, which hands the shell a role's number
/// with each colored stretch of a line. The order here is the engine's
/// (`Role` in drift-syntax); a test on each side holds the two lists
/// together. Add a role at the end, on both sides.
public enum SyntaxRole: String, CaseIterable, Sendable {
    /// Text no capture claims.
    case plain
    case keyword
    case string
    case number
    case comment
    case function
    case type
    case constant
    case variable
    case `operator`
    case punctuation
    /// A field of something: `point.x`, a key in JSON.
    case property
    /// A tag in markup.
    case tag
    /// An attribute in markup, a decorator.
    case attribute
    /// An escape in a string.
    case escape
    /// A heading in prose.
    case heading
    /// An address.
    case link
    /// Prose with emphasis.
    case emphasis
    /// Prose with strong emphasis.
    case strong
    /// A parameter, where it is declared and where it is used.
    case parameter

    /// The number the engine knows this role by.
    public var number: Int {
        Self.allCases.firstIndex(of: self) ?? 0
    }

    /// The role the engine calls `number`. Nil for a number past the
    /// roles this shell knows.
    public init?(number: Int) {
        guard Self.allCases.indices.contains(number) else { return nil }
        self = Self.allCases[number]
    }

    /// Whether text in this role is drawn bold.
    public var isBold: Bool { self == .heading || self == .strong }

    /// Whether text in this role is drawn slanted, unless theme.toml
    /// says otherwise (`ThemeOverrides.isItalic`). A parameter is: it
    /// has a variable's color, and the slant is what sets it apart.
    public var isItalic: Bool { self == .emphasis || self == .parameter }

    /// This role's row of the table at the top of this file.
    public var source: ColorSource {
        switch self {
        case .plain, .variable, .emphasis, .strong, .parameter: .foreground
        case .property: .palette(12)
        case .tag: .palette(1)
        case .attribute: .palette(3)
        case .escape, .link: .palette(6)
        case .heading: .palette(4)
        case .keyword: .palette(5)
        case .string: .palette(2)
        case .number, .constant: .palette(11)
        case .function: .palette(4)
        case .type: .palette(3)
        case .operator: .palette(6)
        case .punctuation: .dimmed(ninths: 3)
        case .comment: .palette(8)
        }
    }
}

/// What a piece of drift's chrome is, for coloring. The first five are
/// ghostgrid's accents.
public enum AccentRole: String, CaseIterable, Sendable {
    /// The focused pane, the selected item.
    case focus
    case success
    case failure
    /// Something wants attention; also the color for warnings.
    case bell
    /// The brief highlight where something just landed.
    case flash
    /// Chrome text at full strength.
    case text
    /// Secondary text: labels, counts.
    case subtext
    /// Quieter still: separators, disabled items.
    case overlay

    /// This role's row of the table at the top of this file.
    public var source: ColorSource {
        switch self {
        case .focus: .palette(4)
        case .success: .palette(2)
        case .failure: .palette(1)
        case .bell: .palette(3)
        case .flash: .palette(12)
        case .text: .foreground
        case .subtext: .dimmed(ninths: 2)
        case .overlay: .dimmed(ninths: 5)
        }
    }
}

extension ThemeColors {
    /// The color `source` names. A palette index outside the 16 is the
    /// foreground, so a bad index shows as plain text and not a crash.
    public func color(_ source: ColorSource) -> RGBColor {
        switch source {
        case .foreground: foreground
        case .background: background
        case let .palette(index): palette.indices.contains(index) ? palette[index] : foreground
        case let .fixed(color): color
        case let .dimmed(ninths): foreground.mixed(with: background, by: Double(ninths) / 9)
        }
    }

    public func color(for role: SyntaxRole) -> RGBColor {
        color(role.source)
    }

    public func color(for role: AccentRole) -> RGBColor {
        color(role.source)
    }
}
