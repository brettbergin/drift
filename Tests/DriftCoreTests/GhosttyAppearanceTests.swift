import Foundation
import Testing
@testable import DriftCore

/// The documented defaults, spelled out so a test of them does not just
/// compare the type with itself. They are Ghostty 1.4.0's own.
private func expectDefaults(_ appearance: GhosttyAppearance, colors: Bool = true) {
    #expect(appearance.fontFamilies == [])
    #expect(appearance.fontSize == 13)
    #expect(appearance.cellHeightAdjustment == .percent(0))
    #expect(appearance.backgroundOpacity == 1)
    #expect(appearance.backgroundBlur == .radius(0))
    #expect(appearance.windowPadding == GhosttyAppearance.WindowPadding(left: 2, right: 2, top: 2, bottom: 2))
    #expect(appearance.cursorStyle == .block)
    if colors {
        #expect(appearance.light == nil)
        #expect(appearance.dark == nil)
    }
}

@Suite("GhosttyAppearance")
struct GhosttyAppearanceTests: GhosttyTesting {
    // MARK: The whole thing

    // The shape of the owner's configuration: an entry file of includes
    // only, the last one optional and absent; a user theme for dark and a
    // bundled one for light.
    @Test("Resolves a configuration split over includes, with a light and a dark theme")
    func ownerShape() throws {
        let mochaBlack = Catppuccin.mochaTheme
            .replacingOccurrences(of: "\nbackground = #1e1e2e\n", with: "\nbackground = #000000\n")
        try withGhostty([
            "home/.config/ghostty/config.ghostty": """
            # Entry point: everything lives in the files below.
            config-file = appearance.ghostty
            config-file = window.ghostty
            config-file = effects.ghostty
            config-file = shell.ghostty
            config-file = keybinds.ghostty
            config-file = ?local.ghostty

            """,
            "home/.config/ghostty/appearance.ghostty": """
            font-family = JetBrainsMono NF
            font-family = MesloLGS Nerd Font
            font-size = 14
            adjust-cell-height = 10%
            theme = light:Catppuccin Latte,dark:Catppuccin Mocha Black
            window-padding-x = 12
            window-padding-y = 10
            cursor-style = bar
            mouse-hide-while-typing = true

            """,
            "home/.config/ghostty/window.ghostty": """
            background-opacity = 0.92
            background-blur = 20
            macos-titlebar-style = hidden

            """,
            "home/.config/ghostty/effects.ghostty": "custom-shader = shaders/cursor.glsl\n",
            "home/.config/ghostty/shell.ghostty": "shell-integration = zsh\n",
            "home/.config/ghostty/keybinds.ghostty": "keybind = global:ctrl+grave_accent=toggle_quick_terminal\n",
            "home/.config/ghostty/themes/Catppuccin Mocha Black": mochaBlack,
            "bundled/Catppuccin Latte": Catppuccin.latteTheme,
            "bundled/Catppuccin Mocha": Catppuccin.mochaTheme,
        ]) { fixture in
            let location = GhosttyConfigLocation.locate(
                environment: [:],
                homeDirectory: fixture.home,
                bundledThemesDirectory: fixture.bundledThemes
            )
            let result = GhosttyAppearance.load(from: location)
            let appearance = result.appearance

            #expect(result.diagnostics == [])
            #expect(appearance.fontFamilies == ["JetBrainsMono NF", "MesloLGS Nerd Font"])
            #expect(appearance.fontSize == 14)
            #expect(appearance.cellHeightAdjustment == .percent(10))
            #expect(appearance.backgroundOpacity == 0.92)
            #expect(appearance.backgroundBlur == .radius(20))
            #expect(appearance.windowPadding == GhosttyAppearance.WindowPadding(left: 12, right: 12, top: 10, bottom: 10))
            #expect(appearance.cursorStyle == .bar)

            #expect(appearance.light == Catppuccin.latte)
            let light = try #require(appearance.light)
            #expect(light.background == rgb(0xEFF1F5))
            #expect(light.foreground == rgb(0x4C4F69))
            #expect(light.palette == Catppuccin.latte.palette)
            #expect(light.cursor == rgb(0xDC8A78))
            #expect(light.selectionBackground == rgb(0xDC8A78))
            #expect(light.selectionForeground == rgb(0xEFF1F5))

            let dark = try #require(appearance.dark)
            #expect(dark.background == rgb(0x000000))
            #expect(dark.foreground == rgb(0xCDD6F4))
            #expect(dark.palette == Catppuccin.mocha.palette)
            #expect(dark.palette.count == 16)
            #expect(dark.cursor == rgb(0xF5E0DC))
            #expect(dark.selectionBackground == rgb(0xF5E0DC))
            #expect(dark.selectionForeground == rgb(0x1E1E2E))
        }
    }

    @Test("Bad lines and values are skipped and reported; everything else still applies")
    func survivesMistakes() throws {
        let result = try resolve("""
        font-size = huge
        font-family = Mono
        this is not a setting
        cursor-style = sideways
        background-opacity = 0.8
        theme = Missing
        window-padding-x = 6
        """)
        #expect(result.appearance.fontFamilies == ["Mono"])
        #expect(result.appearance.fontSize == 13)
        #expect(result.appearance.cursorStyle == .block)
        #expect(result.appearance.backgroundOpacity == 0.8)
        #expect(result.appearance.windowPadding == GhosttyAppearance.WindowPadding(left: 6, right: 6, top: 2, bottom: 2))
        #expect(result.appearance.light == nil)
        #expect(result.appearance.dark == nil)
        #expect(result.diagnostics == [
            diagnostic(.invalidValue(key: "font-size", value: "huge"), line: 1),
            diagnostic(.malformedLine("this is not a setting"), line: 3),
            diagnostic(.invalidValue(key: "cursor-style", value: "sideways"), line: 4),
            diagnostic(.themeNotFound("Missing"), line: 6),
        ])
    }

    @Test("Diagnostics come in reading order: file by file as loaded, then line by line")
    func diagnosticOrder() throws {
        try withGhostty([
            "ghostty/config.ghostty": """
            config-file = a.ghostty
            oops one
            font-size = 12
            cursor-style = nope
            theme = Missing

            """,
            "ghostty/a.ghostty": "font-size = huge\noops two\n",
        ]) { fixture in
            #expect(fixture.resolve().diagnostics == [
                diagnostic(.malformedLine("oops one"), line: 2),
                diagnostic(.invalidValue(key: "cursor-style", value: "nope"), line: 4),
                diagnostic(.themeNotFound("Missing"), line: 5),
                diagnostic(.invalidValue(key: "font-size", value: "huge"), line: 1, in: "ghostty/a.ghostty"),
                diagnostic(.malformedLine("oops two"), line: 2, in: "ghostty/a.ghostty"),
            ])
        }
    }

    // MARK: Defaults

    @Test("A fresh appearance holds the documented defaults")
    func defaults() {
        expectDefaults(GhosttyAppearance())
    }

    @Test("No configuration at all resolves to the defaults")
    func noConfiguration() throws {
        try withGhostty { fixture in
            let result = fixture.resolve(entries: [])
            expectDefaults(result.appearance)
            #expect(result.diagnostics == [])
        }
    }

    @Test("An entry file that cannot be read resolves to the defaults and says so")
    func unreadableEntry() throws {
        try withGhostty { fixture in
            let result = fixture.resolve(entries: ["ghostty/absent.ghostty"])
            expectDefaults(result.appearance)
            #expect(result.diagnostics == [GhosttyDiagnostic(.unreadableFile("ghostty/absent.ghostty"))])
        }
    }

    @Test("Keys drift does not read are ignored without comment")
    func unknownKeys() throws {
        let result = try resolve("""
        keybind = global:ctrl+grave_accent=toggle_quick_terminal
        macos-titlebar-style = hidden
        custom-shader = shaders/cursor.glsl
        no-such-key = 1
        bold-is-bright
        """)
        expectDefaults(result.appearance)
        #expect(result.diagnostics == [])
    }

    @Test("An empty value puts a key back to its default")
    func emptyValueResets() throws {
        let result = try resolve("""
        font-size = 17
        font-size =
        adjust-cell-height = 10%
        adjust-cell-height =
        background-opacity = 0.5
        background-opacity =
        background-blur = 20
        background-blur =
        window-padding-x = 9
        window-padding-x =
        window-padding-y = 9
        window-padding-y =
        cursor-style = bar
        cursor-style =
        font-family = Mono
        font-family =
        """)
        expectDefaults(result.appearance)
        #expect(result.diagnostics == [])
    }

    // MARK: Override order and repeated keys

    @Test("The last value of a key wins, and includes come after the file that names them")
    func lastValueWins() throws {
        try withGhostty([
            "ghostty/config.ghostty": """
            font-size = 11
            config-file = a.ghostty
            config-file = b.ghostty
            font-size = 12
            cursor-style = underline
            background-opacity = 0.5

            """,
            "ghostty/a.ghostty": "font-size = 15\ncursor-style = bar\n",
            "ghostty/b.ghostty": "font-size = 16\n",
        ]) { fixture in
            let appearance = fixture.resolve().appearance
            #expect(appearance.fontSize == 16)
            #expect(appearance.cursorStyle == .bar)
            #expect(appearance.backgroundOpacity == 0.5)
        }
    }

    @Test("font-family repeats build a list, in load order across files")
    func fontFamiliesAccumulate() throws {
        try withGhostty([
            "ghostty/config.ghostty": "font-family = Main\nconfig-file = a.ghostty\nconfig-file = b.ghostty\nfont-family = \"Main Two\"\n",
            "ghostty/a.ghostty": "font-family = From A\n",
            "ghostty/b.ghostty": "font-family = From B\n",
        ]) { fixture in
            #expect(fixture.resolve().appearance.fontFamilies == ["Main", "Main Two", "From A", "From B"])
        }
    }

    // Ghostty's documented way to replace the list instead of adding to it.
    @Test("An empty font-family starts the list over", arguments: ["font-family = \"\"", "font-family ="])
    func fontFamilyReset(reset: String) throws {
        try withGhostty([
            "ghostty/config.ghostty": "font-family = Main\nconfig-file = a.ghostty\n",
            "ghostty/a.ghostty": "font-family = Dropped\n\(reset)\nfont-family = Kept\nfont-family = Also Kept\n",
        ]) { fixture in
            let result = fixture.resolve()
            #expect(result.appearance.fontFamilies == ["Kept", "Also Kept"])
            #expect(result.diagnostics == [])
        }
    }

    @Test("palette repeats set one color each")
    func paletteRepeats() throws {
        let result = try resolve("palette = 0=#000001\npalette = 15=#00000f\npalette = 0=#000002\n")
        let dark = try #require(result.appearance.dark)
        var expected = GhosttyDefaults.palette
        expected[0] = rgb(0x000002)
        expected[15] = rgb(0x00000F)
        #expect(dark.palette == expected)
    }

    // MARK: Values, as measured against Ghostty 1.4.0

    @Test("font-size is a number of points", arguments: [
        ("14", 14.0), ("13.5", 13.5), ("1e1", 10.0), ("\"16\"", 16.0),
    ])
    func fontSize(value: String, expected: Double) throws {
        let result = try resolve("font-size = \(value)\n")
        #expect(result.appearance.fontSize == expected)
        #expect(result.diagnostics == [])
    }

    // Ghostty parses 0 and negative sizes; drift has no use for them.
    @Test("A font-size drift cannot use leaves the earlier one", arguments: [
        "abc", "14pt", "0", "-3", "nan", "inf", "1,5",
    ])
    func badFontSize(value: String) throws {
        let result = try resolve("font-size = 17\nfont-size = \(value)\n")
        #expect(result.appearance.fontSize == 17)
        #expect(result.diagnostics == [diagnostic(.invalidValue(key: "font-size", value: value), line: 2)])
    }

    @Test("adjust-cell-height is a percentage or a whole number of pixels", arguments: [
        ("10%", GhosttyAppearance.MetricAdjustment.percent(10)),
        ("-5%", .percent(-5)),
        ("10.5%", .percent(10.5)),
        ("+10%", .percent(10)),
        ("2", .pixels(2)),
        ("-2", .pixels(-2)),
        ("+3", .pixels(3)),
    ] as [(String, GhosttyAppearance.MetricAdjustment)])
    func cellHeight(value: String, expected: GhosttyAppearance.MetricAdjustment) throws {
        let result = try resolve("adjust-cell-height = \(value)\n")
        #expect(result.appearance.cellHeightAdjustment == expected)
        #expect(result.diagnostics == [])
    }

    @Test("A malformed adjust-cell-height leaves the earlier one", arguments: [
        "1.5", "%", "abc", "10 %", "10%%", "nan%",
    ])
    func badCellHeight(value: String) throws {
        let result = try resolve("adjust-cell-height = 7%\nadjust-cell-height = \(value)\n")
        #expect(result.appearance.cellHeightAdjustment == .percent(7))
        #expect(result.diagnostics == [diagnostic(.invalidValue(key: "adjust-cell-height", value: value), line: 2)])
    }

    // Ghostty documents that values outside 0...1 are clamped.
    @Test("background-opacity is a fraction, clamped to 0...1", arguments: [
        ("0.92", 0.92), (".5", 0.5), ("0", 0.0), ("1", 1.0), ("1.5", 1.0), ("-1", 0.0),
    ])
    func opacity(value: String, expected: Double) throws {
        let result = try resolve("background-opacity = \(value)\n")
        #expect(result.appearance.backgroundOpacity == expected)
        #expect(result.diagnostics == [])
    }

    @Test("A malformed background-opacity leaves the earlier one", arguments: ["abc", "92%", "nan"])
    func badOpacity(value: String) throws {
        let result = try resolve("background-opacity = 0.7\nbackground-opacity = \(value)\n")
        #expect(result.appearance.backgroundOpacity == 0.7)
        #expect(result.diagnostics == [diagnostic(.invalidValue(key: "background-opacity", value: value), line: 2)])
    }

    // `true` is Ghostty's default intensity, 20; `false` is 0.
    @Test("background-blur is an intensity, a boolean, or a macOS glass style", arguments: [
        ("20", GhosttyAppearance.BackgroundBlur.radius(20)),
        ("0", .radius(0)),
        ("7", .radius(7)),
        ("true", .radius(20)),
        ("false", .radius(0)),
        ("macos-glass-regular", .glassRegular),
        ("macos-glass-clear", .glassClear),
    ] as [(String, GhosttyAppearance.BackgroundBlur)])
    func blur(value: String, expected: GhosttyAppearance.BackgroundBlur) throws {
        let result = try resolve("background-blur = \(value)\n")
        #expect(result.appearance.backgroundBlur == expected)
        #expect(result.diagnostics == [])
    }

    @Test("background-blur alone on a line turns blur on, like a boolean flag")
    func bareBlur() throws {
        let result = try resolve("background-blur\n")
        #expect(result.appearance.backgroundBlur == .radius(20))
        #expect(result.diagnostics == [])
    }

    @Test("A malformed background-blur leaves the earlier one", arguments: ["-1", "1.5", "abc", "True", "glass"])
    func badBlur(value: String) throws {
        let result = try resolve("background-blur = 9\nbackground-blur = \(value)\n")
        #expect(result.appearance.backgroundBlur == .radius(9))
        #expect(result.diagnostics == [diagnostic(.invalidValue(key: "background-blur", value: value), line: 2)])
    }

    @Test("window-padding-x is one number for both sides, or left,right", arguments: [
        ("12", 12, 12), ("0", 0, 0), ("2,4", 2, 4), ("2, 4", 2, 4),
    ])
    func paddingX(value: String, left: Int, right: Int) throws {
        let result = try resolve("window-padding-x = \(value)\n")
        #expect(result.appearance.windowPadding == GhosttyAppearance.WindowPadding(left: left, right: right, top: 2, bottom: 2))
        #expect(result.diagnostics == [])
    }

    @Test("window-padding-y is one number for both sides, or top,bottom", arguments: [
        ("10", 10, 10), ("3,5", 3, 5),
    ])
    func paddingY(value: String, top: Int, bottom: Int) throws {
        let result = try resolve("window-padding-y = \(value)\n")
        #expect(result.appearance.windowPadding == GhosttyAppearance.WindowPadding(left: 2, right: 2, top: top, bottom: bottom))
        #expect(result.diagnostics == [])
    }

    @Test("A malformed window padding leaves the earlier one", arguments: [
        "1.5", "-1", "abc", "2,4,6", ",",
    ])
    func badPadding(value: String) throws {
        let result = try resolve("""
        window-padding-x = 8
        window-padding-y = 9
        window-padding-x = \(value)
        window-padding-y = \(value)
        """)
        #expect(result.appearance.windowPadding == GhosttyAppearance.WindowPadding(left: 8, right: 8, top: 9, bottom: 9))
        #expect(result.diagnostics == [
            diagnostic(.invalidValue(key: "window-padding-x", value: value), line: 3),
            diagnostic(.invalidValue(key: "window-padding-y", value: value), line: 4),
        ])
    }

    @Test("cursor-style is one of Ghostty's four", arguments: [
        ("block", GhosttyAppearance.CursorStyle.block),
        ("bar", .bar),
        ("underline", .underline),
        ("block_hollow", .blockHollow),
    ] as [(String, GhosttyAppearance.CursorStyle)])
    func cursorStyle(value: String, expected: GhosttyAppearance.CursorStyle) throws {
        let result = try resolve("cursor-style = underline\ncursor-style = bar\ncursor-style = \(value)\n")
        #expect(result.appearance.cursorStyle == expected)
        #expect(result.diagnostics == [])
    }

    @Test("An unknown cursor-style leaves the earlier one", arguments: ["BAR", "beam", "block-hollow", "blockHollow"])
    func badCursorStyle(value: String) throws {
        let result = try resolve("cursor-style = underline\ncursor-style = \(value)\n")
        #expect(result.appearance.cursorStyle == .underline)
        #expect(result.diagnostics == [diagnostic(.invalidValue(key: "cursor-style", value: value), line: 2)])
    }

    @Test("A key that needs a value and has none is reported", arguments: [
        "font-family", "font-size", "adjust-cell-height", "background-opacity",
        "window-padding-x", "window-padding-y", "cursor-style", "theme",
        "background", "foreground", "palette", "cursor-color",
        "selection-background", "selection-foreground",
    ])
    func missingValue(key: String) throws {
        let result = try resolve("font-size = 17\n\(key)\n")
        #expect(result.appearance.fontSize == 17)
        #expect(result.diagnostics == [diagnostic(.missingValue(key: key), line: 2)])
    }
}

@Suite("GhosttyAppearance themes")
struct GhosttyAppearanceThemeTests: GhosttyTesting {
    /// A theme of a few recognizable colors, to tell apart from defaults
    /// and from values set in the config.
    private let sample = """
    background = #aaaaaa
    foreground = #bbbbbb
    palette = 1=#cccccc
    palette = 2=#c2c2c2
    palette = 3=#c3c3c3
    cursor-color = #dddddd
    selection-background = #eeeeee
    selection-foreground = #999999

    """

    // MARK: The theme setting

    // Ghostty uses a single theme in light and dark mode alike.
    @Test("A single theme is both the light and the dark scheme")
    func singleTheme() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = Catppuccin Mocha\n",
            "bundled/Catppuccin Mocha": Catppuccin.mochaTheme,
        ]) { fixture in
            let result = fixture.resolve()
            #expect(result.appearance.light == Catppuccin.mocha)
            #expect(result.appearance.dark == Catppuccin.mocha)
            #expect(result.diagnostics == [])
        }
    }

    @Test("light: and dark: name one theme each, in either order", arguments: [
        "light:Catppuccin Latte,dark:Catppuccin Mocha",
        "dark:Catppuccin Mocha,light:Catppuccin Latte",
        "dark: Catppuccin Mocha , light: Catppuccin Latte",
        "light : Catppuccin Latte , dark : Catppuccin Mocha",
        "light:\"Catppuccin Latte\",dark:\"Catppuccin Mocha\"",
        "\"light:Catppuccin Latte,dark:Catppuccin Mocha\"",
        "light:Catppuccin Latte,dark:Catppuccin Mocha,",
    ])
    func lightAndDark(value: String) throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = \(value)\n",
            "bundled/Catppuccin Mocha": Catppuccin.mochaTheme,
            "bundled/Catppuccin Latte": Catppuccin.latteTheme,
        ]) { fixture in
            let result = fixture.resolve()
            #expect(result.appearance.light == Catppuccin.latte)
            #expect(result.appearance.dark == Catppuccin.mocha)
            #expect(result.diagnostics == [])
        }
    }

    // Ghostty: "Both light and dark must be specified in this form."
    @Test("A theme value Ghostty rejects is reported and leaves the earlier theme", arguments: [
        "light:Catppuccin Latte",
        "dark:Catppuccin Mocha",
        "light:Catppuccin Latte,dark:Catppuccin Mocha,other:X",
        "Light:Catppuccin Latte,Dark:Catppuccin Mocha",
        "light=Catppuccin Latte,dark=Catppuccin Mocha",
        "light:Catppuccin Latte,,dark:Catppuccin Mocha",
        "Catppuccin Latte,",
        "foo:bar",
    ])
    func badThemeValue(value: String) throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = Sample\ntheme = \(value)\n",
            "ghostty/themes/Sample": sample,
            "bundled/Catppuccin Mocha": Catppuccin.mochaTheme,
            "bundled/Catppuccin Latte": Catppuccin.latteTheme,
        ]) { fixture in
            let result = fixture.resolve()
            #expect(result.appearance.light?.background == rgb(0xAAAAAA))
            #expect(result.appearance.dark?.background == rgb(0xAAAAAA))
            #expect(result.diagnostics == [diagnostic(.invalidValue(key: "theme", value: value), line: 2)])
        }
    }

    @Test("The last theme line wins")
    func lastThemeWins() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = Sample\nconfig-file = more.ghostty\n",
            "ghostty/more.ghostty": "theme = Catppuccin Mocha\n",
            "ghostty/themes/Sample": sample,
            "bundled/Catppuccin Mocha": Catppuccin.mochaTheme,
        ]) { fixture in
            #expect(fixture.resolve().appearance.dark == Catppuccin.mocha)
        }
    }

    @Test("An empty theme value means no theme")
    func emptyTheme() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = Sample\ntheme =\nfont-size = 14\n",
            "ghostty/themes/Sample": sample,
        ]) { fixture in
            let result = fixture.resolve()
            #expect(result.appearance.fontSize == 14)
            #expect(result.appearance.light == nil)
            #expect(result.appearance.dark == nil)
            #expect(result.diagnostics == [])
        }
    }

    @Test("With no theme and no colors there is no scheme")
    func noTheme() throws {
        let result = try resolve("font-size = 14\n")
        #expect(result.appearance.fontSize == 14)
        #expect(result.appearance.light == nil)
        #expect(result.appearance.dark == nil)
    }

    // Neither states a color of the user's own: an empty value asks for
    // the default, and drift keeps no palette entry past 15.
    @Test("Resetting colors, or setting only entries past the 16, makes no scheme")
    func nothingSetMakesNoScheme() throws {
        let result = try resolve("""
        font-size = 14
        background =
        palette =
        cursor-color =
        selection-background =
        palette = 200=#ffffff
        """)
        #expect(result.appearance.fontSize == 14)
        #expect(result.appearance.light == nil)
        #expect(result.appearance.dark == nil)
        #expect(result.diagnostics == [])
    }

    // MARK: Where a theme is found

    // Ghostty searches the user's themes directory first, then its own.
    @Test("A user theme shadows a bundled theme of the same name")
    func userShadowsBundled() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = Catppuccin Latte\n",
            "ghostty/themes/Catppuccin Latte": "background = #010203\n",
            "bundled/Catppuccin Latte": Catppuccin.latteTheme,
        ]) { fixture in
            let dark = try #require(fixture.resolve().appearance.dark)
            #expect(dark.background == rgb(0x010203))
            // The two files are not merged: nothing comes from the bundled one.
            #expect(dark.foreground == GhosttyDefaults.foreground)
            #expect(dark.palette == GhosttyDefaults.palette)
        }
    }

    @Test("A bundled theme is found when the user has none of that name")
    func bundledTheme() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = Catppuccin Latte\n",
            "ghostty/themes/Something Else": "background = #010203\n",
            "bundled/Catppuccin Latte": Catppuccin.latteTheme,
        ]) { fixture in
            #expect(fixture.resolve().appearance.light == Catppuccin.latte)
        }
    }

    @Test("A bundled theme is found when there is no user themes directory")
    func bundledThemeWithoutUserDirectory() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = Catppuccin Latte\n",
            "bundled/Catppuccin Latte": Catppuccin.latteTheme,
        ]) { fixture in
            let location = GhosttyConfigLocation(
                entryFiles: [fixture.url("ghostty/config.ghostty")],
                userThemesDirectory: nil,
                bundledThemesDirectory: fixture.bundledThemes
            )
            #expect(GhosttyAppearance.load(from: location).appearance.light == Catppuccin.latte)
        }
    }

    @Test("A theme may be an absolute path or start with ~/", arguments: [false, true])
    func themeByPath(inHome: Bool) throws {
        try withGhostty([
            "elsewhere/My Theme": "background = #040506\n",
            "home/themes/My Theme": "background = #040506\n",
        ]) { fixture in
            let name = inHome ? "~/themes/My Theme" : fixture.path("elsewhere/My Theme")
            try fixture.write("theme = \(name)\n", to: "ghostty/config.ghostty")
            let result = fixture.resolve()
            #expect(result.appearance.dark?.background == rgb(0x040506))
            #expect(result.diagnostics == [])
        }
    }

    @Test("A missing theme is reported; there is no scheme and the rest still resolves")
    func missingTheme() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = No Such Theme\nfont-size = 15\ncursor-style = bar\n",
            "ghostty/themes/Other": "background = #010203\n",
            "bundled/Catppuccin Latte": Catppuccin.latteTheme,
        ]) { fixture in
            let result = fixture.resolve()
            #expect(result.diagnostics == [diagnostic(.themeNotFound("No Such Theme"), line: 1)])
            #expect(result.appearance.light == nil)
            #expect(result.appearance.dark == nil)
            #expect(result.appearance.fontSize == 15)
            #expect(result.appearance.cursorStyle == .bar)
            #expect(result.appearance.fontFamilies == [])
            #expect(result.appearance.backgroundOpacity == 1)
            #expect(result.appearance.windowPadding == GhosttyAppearance.WindowPadding(left: 2, right: 2, top: 2, bottom: 2))
        }
    }

    @Test("One missing theme of a pair leaves the other in place")
    func oneMissingOfPair() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = light:Nope,dark:Catppuccin Mocha\n",
            "bundled/Catppuccin Mocha": Catppuccin.mochaTheme,
        ]) { fixture in
            let result = fixture.resolve()
            #expect(result.appearance.light == nil)
            #expect(result.appearance.dark == Catppuccin.mocha)
            #expect(result.diagnostics == [diagnostic(.themeNotFound("Nope"), line: 1)])
        }
    }

    // Measured: Ghostty takes `light:,dark:Name` as a pair, then fails to
    // load the theme with no name.
    @Test("An empty name in a pair is a theme that is not found")
    func emptyNameInPair() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = light:,dark:Catppuccin Mocha\n",
            "ghostty/themes/Other": "background = #010203\n",
            "bundled/Catppuccin Mocha": Catppuccin.mochaTheme,
        ]) { fixture in
            let result = fixture.resolve()
            #expect(result.appearance.light == nil)
            #expect(result.appearance.dark == Catppuccin.mocha)
            #expect(result.diagnostics == [diagnostic(.themeNotFound(""), line: 1)])
        }
    }

    // Staged by taking away read permission, which does not stop root.
    @Test("A theme file that cannot be read is reported, and is no scheme", .enabled(if: getuid() != 0))
    func unreadableTheme() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = Locked\nfont-size = 14\n",
            "ghostty/themes/Locked": "background = #010203\n",
        ]) { fixture in
            let locked = fixture.path("ghostty/themes/Locked")
            try FileManager.default.setAttributes([.posixPermissions: 0o000], ofItemAtPath: locked)
            defer { try? FileManager.default.setAttributes([.posixPermissions: 0o644], ofItemAtPath: locked) }

            let result = fixture.resolve()
            #expect(result.appearance.fontSize == 14)
            #expect(result.appearance.dark == nil)
            #expect(result.diagnostics == [diagnostic(.unreadableFile("ghostty/themes/Locked"), line: 1)])
        }
    }

    // Ghostty: a missing absolute path is an error "and no other
    // directories will be searched".
    @Test("A missing absolute path is not looked up by name elsewhere")
    func missingAbsoluteTheme() throws {
        try withGhostty(["bundled/Catppuccin Latte": Catppuccin.latteTheme]) { fixture in
            try fixture.write("theme = \(fixture.path("nowhere/Catppuccin Latte"))\n", to: "ghostty/config.ghostty")
            let result = fixture.resolve()
            #expect(result.appearance.light == nil)
            #expect(result.diagnostics == [diagnostic(.themeNotFound("nowhere/Catppuccin Latte"), line: 1)])
        }
    }

    // Ghostty: "It is an error for a theme name to include path separators
    // unless it is an absolute pathname."
    @Test("A relative path is not a theme name")
    func relativePathTheme() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = sub/Sample\n",
            "ghostty/themes/sub/Sample": sample,
            "bundled/sub/Sample": sample,
        ]) { fixture in
            let result = fixture.resolve()
            #expect(result.appearance.dark == nil)
            #expect(result.diagnostics == [diagnostic(.invalidValue(key: "theme", value: "sub/Sample"), line: 1)])
        }
    }

    @Test("A directory is not a theme")
    func directoryTheme() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = Folder\n",
            "ghostty/themes/Folder/inside": sample,
        ]) { fixture in
            let result = fixture.resolve()
            #expect(result.appearance.dark == nil)
            #expect(result.diagnostics == [diagnostic(.themeNotFound("Folder"), line: 1)])
        }
    }

    // MARK: What a theme gives

    @Test("Colors a theme leaves out are Ghostty's defaults")
    func partialTheme() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = Partial\n",
            "ghostty/themes/Partial": "background = #101010\npalette = 1=#111111\n",
        ]) { fixture in
            let dark = try #require(fixture.resolve().appearance.dark)
            var palette = GhosttyDefaults.palette
            palette[1] = rgb(0x111111)
            #expect(dark.background == rgb(0x101010))
            #expect(dark.foreground == GhosttyDefaults.foreground)
            #expect(dark.palette == palette)
        }
    }

    // Ghostty: an unset selection is "the inverted window background and
    // foreground". For an unset cursor it only promises "a default"; drift
    // uses the foreground.
    @Test("An unset cursor is the foreground, and an unset selection the two inverted")
    func cursorAndSelectionDefaults() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = Partial\n",
            "ghostty/themes/Partial": "background = #101010\nforeground = #f0f0f0\n",
        ]) { fixture in
            let dark = try #require(fixture.resolve().appearance.dark)
            #expect(dark.cursor == rgb(0xF0F0F0))
            #expect(dark.selectionBackground == rgb(0xF0F0F0))
            #expect(dark.selectionForeground == rgb(0x101010))
        }
    }

    @Test("cell-foreground and cell-background stand for the scheme's own two colors")
    func cellColors() throws {
        try withGhostty([
            "ghostty/config.ghostty": """
            theme = Sample
            cursor-color = cell-background
            selection-background = cell-background
            selection-foreground = cell-foreground

            """,
            "ghostty/themes/Sample": sample,
        ]) { fixture in
            let result = fixture.resolve()
            let dark = try #require(result.appearance.dark)
            #expect(dark.cursor == rgb(0xAAAAAA))
            #expect(dark.selectionBackground == rgb(0xAAAAAA))
            #expect(dark.selectionForeground == rgb(0xBBBBBB))
            #expect(result.diagnostics == [])
        }
    }

    // drift's own limit: Ghostty lets a theme file set any option.
    @Test("A theme contributes colors only; it cannot set theme or config-file")
    func themeGivesColorsOnly() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = Busy\n",
            "ghostty/themes/Busy": """
            font-size = 33
            font-family = Theme Font
            cursor-style = bar
            theme = Catppuccin Mocha
            config-file = extra.ghostty
            background = #aaaaaa

            """,
            "ghostty/themes/extra.ghostty": "foreground = #123456\n",
            "ghostty/extra.ghostty": "foreground = #123456\n",
            "bundled/Catppuccin Mocha": Catppuccin.mochaTheme,
        ]) { fixture in
            let result = fixture.resolve()
            expectDefaults(result.appearance, colors: false)
            let dark = try #require(result.appearance.dark)
            #expect(dark.background == rgb(0xAAAAAA))
            #expect(dark.foreground == GhosttyDefaults.foreground)
            #expect(result.appearance.light == dark)
            #expect(result.diagnostics == [])
        }
    }

    @Test("Mistakes in a theme file are reported once, against that file")
    func themeFileMistakes() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = Sloppy\n",
            "ghostty/themes/Sloppy": "background = nope\nforeground = #bbbbbb\nwhat is this\npalette = 99\n",
        ]) { fixture in
            let result = fixture.resolve()
            let dark = try #require(result.appearance.dark)
            #expect(dark.background == GhosttyDefaults.background)
            #expect(dark.foreground == rgb(0xBBBBBB))
            #expect(result.appearance.light == dark)
            #expect(result.diagnostics == [
                diagnostic(.invalidValue(key: "background", value: "nope"), line: 1, in: "ghostty/themes/Sloppy"),
                diagnostic(.malformedLine("what is this"), line: 3, in: "ghostty/themes/Sloppy"),
                diagnostic(.invalidValue(key: "palette", value: "99"), line: 4, in: "ghostty/themes/Sloppy"),
            ])
        }
    }

    // MARK: Theme against values set directly

    // Ghostty 1.4.0, `theme`: "Any additional colors specified via
    // background, foreground, palette, etc. will override the colors
    // specified in the theme." Measured: wherever the theme line sits.
    @Test("Colors set in the config override the theme's, before or after the theme line")
    func directColorsOverrideTheme() throws {
        try withGhostty([
            "ghostty/config.ghostty": """
            background = #111111
            palette = 1=#010101
            theme = Sample
            foreground = #222222
            palette = 3=#030303
            config-file = more.ghostty

            """,
            "ghostty/more.ghostty": "selection-background = #333333\n",
            "ghostty/themes/Sample": sample,
        ]) { fixture in
            let result = fixture.resolve()
            let dark = try #require(result.appearance.dark)
            var palette = GhosttyDefaults.palette
            palette[1] = rgb(0x010101) // config
            palette[2] = rgb(0xC2C2C2) // theme
            palette[3] = rgb(0x030303) // config
            #expect(dark.background == rgb(0x111111))
            #expect(dark.foreground == rgb(0x222222))
            #expect(dark.palette == palette)
            #expect(dark.cursor == rgb(0xDDDDDD))
            #expect(dark.selectionBackground == rgb(0x333333))
            #expect(dark.selectionForeground == rgb(0x999999))
            #expect(result.appearance.light == dark)
            #expect(result.diagnostics == [])
        }
    }

    @Test("Colors set in the config apply to the light and the dark scheme alike")
    func directColorsApplyToBoth() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = light:Catppuccin Latte,dark:Catppuccin Mocha\nbackground = #000000\n",
            "bundled/Catppuccin Mocha": Catppuccin.mochaTheme,
            "bundled/Catppuccin Latte": Catppuccin.latteTheme,
        ]) { fixture in
            let appearance = fixture.resolve().appearance
            var latte = Catppuccin.latte
            latte.background = rgb(0x000000)
            var mocha = Catppuccin.mocha
            mocha.background = rgb(0x000000)
            #expect(appearance.light == latte)
            #expect(appearance.dark == mocha)
        }
    }

    // Measured: an empty value resets to Ghostty's default, not the theme's.
    @Test("An empty color in the config resets it to Ghostty's default, over the theme")
    func emptyColorResets() throws {
        try withGhostty([
            "ghostty/config.ghostty": "theme = Sample\nbackground =\npalette =\ncursor-color =\n",
            "ghostty/themes/Sample": sample,
        ]) { fixture in
            let result = fixture.resolve()
            let dark = try #require(result.appearance.dark)
            #expect(dark.background == GhosttyDefaults.background)
            #expect(dark.foreground == rgb(0xBBBBBB))
            #expect(dark.palette == GhosttyDefaults.palette)
            #expect(dark.cursor == rgb(0xBBBBBB))
            #expect(dark.selectionBackground == rgb(0xEEEEEE))
            #expect(result.diagnostics == [])
        }
    }

    @Test("Colors set without any theme sit on Ghostty's defaults, in both schemes")
    func directColorsWithoutTheme() throws {
        let result = try resolve("background = #000000\npalette = 4=#123456\ncursor-color = #abcdef\n")
        var palette = GhosttyDefaults.palette
        palette[4] = rgb(0x123456)
        let expected = ThemeColors(
            background: rgb(0x000000),
            foreground: GhosttyDefaults.foreground,
            palette: palette,
            cursor: rgb(0xABCDEF),
            selectionBackground: GhosttyDefaults.foreground,
            selectionForeground: rgb(0x000000)
        )
        #expect(result.appearance.light == expected)
        #expect(result.appearance.dark == expected)
        #expect(result.diagnostics == [])
    }

    @Test("A missing theme still leaves colors set in the config")
    func missingThemeWithDirectColors() throws {
        let result = try resolve("theme = Nope\nbackground = #000000\n")
        #expect(result.appearance.dark?.background == rgb(0x000000))
        #expect(result.appearance.dark?.foreground == GhosttyDefaults.foreground)
        #expect(result.diagnostics == [diagnostic(.themeNotFound("Nope"), line: 1)])
    }

    // MARK: Color values

    @Test("palette takes index=color, the index in any base Ghostty reads", arguments: [
        "1=#aabbcc", "1=aabbcc", "1=#abc", "01=#aabbcc", "0x1=#aabbcc", "0b1=#aabbcc", "0o1=#aabbcc",
        "1 = #aabbcc", "1 =#aabbcc", "1= #aabbcc",
    ])
    func paletteForms(value: String) throws {
        let result = try resolve("palette = \(value)\n")
        var palette = GhosttyDefaults.palette
        palette[1] = rgb(0xAABBCC)
        #expect(result.appearance.dark?.palette == palette)
        #expect(result.diagnostics == [])
    }

    @Test("palette entries past the 16 drift uses are accepted and dropped", arguments: [
        "16=#aabbcc", "255=#aabbcc", "0xff=#aabbcc",
    ])
    func extendedPalette(value: String) throws {
        let result = try resolve("background = #000000\npalette = \(value)\n")
        #expect(result.appearance.dark?.palette == GhosttyDefaults.palette)
        #expect(result.diagnostics == [])
    }

    // `1=red` is fine in Ghostty; drift does not carry the X11 color names.
    @Test("A malformed palette entry leaves the earlier color", arguments: [
        "256=#aabbcc", "-1=#aabbcc", "1", "#aabbcc", "x=#aabbcc", "1=#zzz", "1=\"#aabbcc\"", "1=red",
    ])
    func badPalette(value: String) throws {
        let result = try resolve("palette = 1=#111111\npalette = \(value)\n")
        #expect(result.appearance.dark?.palette[1] == rgb(0x111111))
        #expect(result.diagnostics == [diagnostic(.invalidValue(key: "palette", value: value), line: 2)])
    }

    @Test("A color drift cannot read leaves the earlier one", arguments: [
        "background", "foreground", "cursor-color", "selection-background", "selection-foreground",
    ], ["nope", "#abcd", "red", "rgb:aa/bb/cc"])
    func badColor(key: String, value: String) throws {
        let result = try resolve("\(key) = #123456\n\(key) = \(value)\n")
        let dark = try #require(result.appearance.dark)
        let color: RGBColor = switch key {
        case "background": dark.background
        case "foreground": dark.foreground
        case "cursor-color": dark.cursor
        case "selection-background": dark.selectionBackground
        default: dark.selectionForeground
        }
        #expect(color == rgb(0x123456))
        #expect(result.diagnostics == [diagnostic(.invalidValue(key: key, value: value), line: 2)])
    }
}
