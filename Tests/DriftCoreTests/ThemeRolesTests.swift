import Testing
@testable import DriftCore

@Suite("Theme roles")
struct ThemeRolesTests: GhosttyTesting {
    // Every one of Mocha's 16 palette colors is distinct, so a role's color
    // also says which palette entry it was taken from.
    @Test("Syntax roles on Catppuccin Mocha", arguments: [
        (SyntaxRole.plain, 0xCDD6F4), // foreground (text)
        (.variable, 0xCDD6F4), // foreground (text)
        (.keyword, 0xF5C2E7), // 5, magenta (pink)
        (.string, 0xA6E3A1), // 2, green
        (.number, 0xFCD682), // 11, bright yellow
        (.constant, 0xFCD682), // 11, bright yellow
        (.function, 0x89B4FA), // 4, blue
        (.type, 0xF9E2AF), // 3, yellow
        (.operator, 0x94E2D5), // 6, cyan (teal)
        (.punctuation, 0x9399B2), // 3/9 from text to base: overlay2
        (.comment, 0x585B70), // 8, bright black (surface2)
        (.property, 0xAECCFC), // 12, bright blue
        (.tag, 0xF38BA8), // 1, red
        (.attribute, 0xF9E2AF), // 3, yellow
        (.escape, 0x94E2D5), // 6, cyan (teal)
        (.heading, 0x89B4FA), // 4, blue
        (.link, 0x94E2D5), // 6, cyan (teal)
        (.emphasis, 0xCDD6F4), // foreground (text)
        (.strong, 0xCDD6F4), // foreground (text)
        (.parameter, 0xCDD6F4), // foreground (text), as a variable
    ] as [(SyntaxRole, UInt32)])
    func syntaxOnMocha(role: SyntaxRole, hex: UInt32) {
        #expect(Catppuccin.mocha.color(for: role) == rgb(hex))
    }

    // focus, text, and subtext are the values DriftUI's Rice hard-codes;
    // success, failure, and overlay are ghostgrid's. bell and flash are the
    // nearest the 16 colors have to ghostgrid's peach and lavender.
    @Test("Accent roles on Catppuccin Mocha", arguments: [
        (AccentRole.focus, 0x89B4FA), // 4, blue
        (.success, 0xA6E3A1), // 2, green
        (.failure, 0xF38BA8), // 1, red
        (.bell, 0xF9E2AF), // 3, yellow
        (.flash, 0xAECCFC), // 12, bright blue
        (.text, 0xCDD6F4), // foreground
        (.subtext, 0xA6ADC8), // 2/9 from text to base: subtext0
        (.overlay, 0x6C7086), // 5/9 from text to base: overlay0
    ] as [(AccentRole, UInt32)])
    func accentsOnMocha(role: AccentRole, hex: UInt32) {
        #expect(Catppuccin.mocha.color(for: role) == rgb(hex))
    }

    // On a light theme the dimmed roles move toward a light background.
    // Each is foreground + (background - foreground) * n / 9, rounded:
    // from #4c4f69 toward #eff1f5.
    @Test("Roles on Catppuccin Latte")
    func latte() {
        let latte = Catppuccin.latte
        #expect(latte.color(for: AccentRole.text) == rgb(0x4C4F69))
        #expect(latte.color(for: AccentRole.subtext) == rgb(0x707388)) // 2/9
        #expect(latte.color(for: SyntaxRole.punctuation) == rgb(0x828598)) // 3/9
        #expect(latte.color(for: AccentRole.overlay) == rgb(0xA7A9B7)) // 5/9
        #expect(latte.color(for: AccentRole.focus) == rgb(0x1E66F5))
        #expect(latte.color(for: SyntaxRole.comment) == rgb(0xACB0BE))
        #expect(latte.color(for: SyntaxRole.string) == rgb(0x40A02B))
    }

    @Test("A source names the foreground, the background, a palette entry, or a step between the first two")
    func sources() {
        let mocha = Catppuccin.mocha
        #expect(mocha.color(.foreground) == rgb(0xCDD6F4))
        #expect(mocha.color(.background) == rgb(0x1E1E2E))
        #expect(mocha.color(.palette(0)) == rgb(0x45475A))
        #expect(mocha.color(.palette(15)) == rgb(0xA6ADC8))
        #expect(mocha.color(.dimmed(ninths: 0)) == rgb(0xCDD6F4))
        #expect(mocha.color(.dimmed(ninths: 9)) == rgb(0x1E1E2E))
        // Catppuccin's own ramp: subtext1, surface2, surface0.
        #expect(mocha.color(.dimmed(ninths: 1)) == rgb(0xBAC2DE))
        #expect(mocha.color(.dimmed(ninths: 6)) == rgb(0x585B70))
        #expect(mocha.color(.dimmed(ninths: 8)) == rgb(0x313244))
    }

    @Test("A source outside its range falls back instead of trapping")
    func sourcesOutOfRange() {
        let mocha = Catppuccin.mocha
        #expect(mocha.color(.palette(16)) == mocha.foreground)
        #expect(mocha.color(.palette(-1)) == mocha.foreground)
        #expect(mocha.color(.dimmed(ninths: -3)) == mocha.foreground)
        #expect(mocha.color(.dimmed(ninths: 12)) == mocha.background)
    }

    @Test("Every role's color is the color of its source")
    func tableIsTheMapping() {
        let mocha = Catppuccin.mocha
        for role in SyntaxRole.allCases {
            #expect(mocha.color(for: role) == mocha.color(role.source), "\(role)")
        }
        for role in AccentRole.allCases {
            #expect(mocha.color(for: role) == mocha.color(role.source), "\(role)")
        }
    }

    @Test("The roles are the ones drift's captures and chrome use")
    func roleNames() {
        #expect(SyntaxRole.allCases.map(\.rawValue) == [
            "plain", "keyword", "string", "number", "comment", "function",
            "type", "constant", "variable", "operator", "punctuation",
            "property", "tag", "attribute", "escape", "heading", "link", "emphasis", "strong",
            "parameter",
        ])
        #expect(AccentRole.allCases.map(\.rawValue) == [
            "focus", "success", "failure", "bell", "flash", "text", "subtext", "overlay",
        ])
    }

    @Test("A parameter is slanted, as prose with emphasis is, and nothing else")
    func slanted() {
        #expect(SyntaxRole.allCases.filter(\.isItalic) == [.emphasis, .parameter])
        #expect(!SyntaxRole.parameter.isBold)
    }

    @Test("Roles resolve on any scheme, including Ghostty's default colors")
    func rolesOnDefaults() {
        let scheme = ThemeColors.ghosttyDefault
        #expect(scheme.color(for: SyntaxRole.plain) == rgb(0xFFFFFF))
        #expect(scheme.color(for: SyntaxRole.comment) == rgb(0x666666))
        #expect(scheme.color(for: AccentRole.focus) == rgb(0x81A2BE))
        #expect(scheme.color(for: AccentRole.failure) == rgb(0xCC6666))
    }
}

@Suite("ThemeColors")
struct ThemeColorsTests: GhosttyTesting {
    @Test("Ghostty's default colors are the ones it reports")
    func ghosttyDefault() {
        let scheme = ThemeColors.ghosttyDefault
        #expect(scheme.background == GhosttyDefaults.background)
        #expect(scheme.foreground == GhosttyDefaults.foreground)
        #expect(scheme.palette == GhosttyDefaults.palette)
    }

    @Test("An unset cursor is the foreground, and an unset selection the two inverted")
    func fallbacks() {
        let scheme = ThemeColors(
            background: rgb(0x101010),
            foreground: rgb(0xF0F0F0),
            palette: GhosttyDefaults.palette
        )
        #expect(scheme.cursor == rgb(0xF0F0F0))
        #expect(scheme.selectionBackground == rgb(0xF0F0F0))
        #expect(scheme.selectionForeground == rgb(0x101010))
    }

    @Test("Explicit cursor and selection colors are kept")
    func explicit() {
        let scheme = ThemeColors(
            background: rgb(0x101010),
            foreground: rgb(0xF0F0F0),
            palette: GhosttyDefaults.palette,
            cursor: rgb(0x111111),
            selectionBackground: rgb(0x222222),
            selectionForeground: rgb(0x333333)
        )
        #expect(scheme.cursor == rgb(0x111111))
        #expect(scheme.selectionBackground == rgb(0x222222))
        #expect(scheme.selectionForeground == rgb(0x333333))
    }
}
