import Foundation
import Testing
@testable import DriftCore

/// The look, as config.toml's `[appearance]` table gives it: drift's
/// own, since it no longer reads another program's configuration.
@Suite("Settings: appearance")
struct SettingsAppearanceTests: ColorTesting {
    private func settings(_ file: String) -> Settings {
        Settings(file: TOMLDocument.parse(file))
    }

    @Test("With no file drift has its own look: its dark theme, JetBrains Mono at 14, a bar for a cursor")
    func standard() {
        let settings = Settings()
        #expect(settings.themeDark == "Drift Dark")
        #expect(settings.themeLight == "Drift Dark")
        #expect(settings.fontFamilies == ["JetBrainsMono NF"])
        #expect(settings.fontSize == 14)
        #expect(settings.lineHeight == 10)
        #expect(settings.paddingX == 12)
        #expect(settings.paddingY == 10)
        #expect(settings.backgroundOpacity == 0.92)
        #expect(settings.cursor == .bar)
        #expect(settings.unfocusedPaneOpacity == 0.7)
        #expect(settings.dividerColor == nil)
    }

    @Test("The file gives each part of the look")
    func reads() {
        let settings = settings("""
        [appearance]
        theme_dark = "Nord"
        theme_light = "GitHub Light"
        font_family = "Menlo"
        font_size = 12.5
        line_height = 20
        padding_x = 4
        padding_y = 0
        background_opacity = 1
        cursor = "block_hollow"
        unfocused_pane_opacity = 0.5
        divider_color = "#585b70"
        """)
        #expect(settings.diagnostics.isEmpty, "\(settings.diagnostics)")
        #expect(settings.themeDark == "Nord")
        #expect(settings.themeLight == "GitHub Light")
        #expect(settings.fontFamilies == ["Menlo"])
        #expect(settings.fontSize == 12.5)
        #expect(settings.lineHeight == 20)
        #expect(settings.paddingX == 4)
        #expect(settings.paddingY == 0)
        #expect(settings.backgroundOpacity == 1)
        #expect(settings.cursor == .blockHollow)
        #expect(settings.unfocusedPaneOpacity == 0.5)
        #expect(settings.dividerColor == rgb(0x585B70))
        #expect(settings != Settings())
    }

    @Test("A font is one name or a list of them, most preferred first; an empty name is the system's font")
    func fonts() {
        #expect(settings("appearance.font_family = [\"Berkeley Mono\", \"Menlo\"]").fontFamilies == ["Berkeley Mono", "Menlo"])
        #expect(settings("appearance.font_family = \"\"").fontFamilies == [])
        #expect(settings("appearance.font_family = \"\"").diagnostics.isEmpty)
        let wrong = settings("appearance.font_family = 12")
        #expect(wrong.fontFamilies == ["JetBrainsMono NF"])
        #expect(wrong.diagnostics.map(\.message) == ["appearance.font_family is a font's name in quotes, or a list of them"])
    }

    @Test("A value out of its bounds, or not the kind of thing the setting is, is said and changes nothing", arguments: [
        ("font_size = 2", "appearance.font_size is a number from 6 to 72"),
        ("font_size = \"big\"", "appearance.font_size is a number from 6 to 72"),
        ("line_height = 1000", "appearance.line_height is a number from -50 to 300"),
        ("padding_x = -1", "appearance.padding_x is a whole number from 0 to 200"),
        ("padding_y = 1.5", "appearance.padding_y is a whole number from 0 to 200"),
        ("background_opacity = 2", "appearance.background_opacity is a number from 0 to 1"),
        ("cursor = \"beam\"", "appearance.cursor is one of \"block\", \"bar\", \"underline\", \"block_hollow\""),
        ("unfocused_pane_opacity = 0.05", "appearance.unfocused_pane_opacity is a number from 0.15 to 1"),
        ("divider_color = \"blue\"", "appearance.divider_color is a color in quotes, as in \"#585b70\", or \"\""),
        ("theme_dark = 3", "appearance.theme_dark is a theme's name, in quotes"),
        ("theme_light = \"\"", "appearance.theme_light is a theme's name, in quotes"),
    ])
    func mistakes(line: String, message: String) {
        let read = settings("[appearance]\n\(line)\n")
        #expect(read.diagnostics.map(\.message) == [message])
        #expect(read.diagnostics.map(\.line) == [2])
        var silent = read
        silent = Settings()
        #expect(read.appearance { _ in nil } == silent.appearance { _ in nil })
    }

    @Test("There is no setting of another name under appearance")
    func unknown() {
        #expect(settings("appearance.blur = 20").diagnostics.map(\.message) == ["there is no setting named appearance.blur"])
    }

    @Test("The settings make the look: the font, the spacing, and each mode's theme by its name")
    func appearance() {
        let look = settings("""
        [appearance]
        theme_dark = "Catppuccin Mocha"
        theme_light = "Catppuccin Latte"
        font_family = ["Menlo", "Monaco"]
        font_size = 12
        line_height = 25
        padding_x = 6
        padding_y = 3
        background_opacity = 0.5
        cursor = "underline"
        unfocused_pane_opacity = 0.4
        divider_color = "#112233"
        """).appearance { Themes.named($0, in: nil) }
        #expect(look.fontFamilies == ["Menlo", "Monaco"])
        #expect(look.fontSize == 12)
        #expect(look.cellHeightAdjustment == .percent(25))
        #expect(look.windowPadding == Appearance.WindowPadding(left: 6, right: 6, top: 3, bottom: 3))
        #expect(look.backgroundOpacity == 0.5)
        #expect(look.cursorStyle == .underline)
        #expect(look.unfocusedSplitOpacity == 0.4)
        #expect(look.splitDividerColor == rgb(0x112233))
        #expect(look.dark == Catppuccin.mocha)
        #expect(look.light == Catppuccin.latte)
    }

    @Test("A theme there is none of leaves that mode without one")
    func missingTheme() {
        let look = settings("appearance.theme_dark = \"Gone\"").appearance { Themes.named($0, in: nil) }
        #expect(look.dark == nil)
        #expect(look.light == Themes.named("Drift Dark", in: nil))
    }
}

@Suite("Settings: how often drift asks for updates")
struct SettingsUpdateIntervalTests {
    private let now = Date(timeIntervalSince1970: 1_800_000_000)

    @Test("An hour unless the file says, in whole minutes from five to a week")
    func interval() {
        #expect(Settings().updateIntervalMinutes == 60)
        #expect(Settings(file: TOMLDocument.parse("[updates]\ninterval_minutes = 15\n")).updateIntervalMinutes == 15)
        #expect(Settings(file: TOMLDocument.parse("updates.interval_minutes = 10080")).updateIntervalMinutes == 10080)
        for wrong in ["4", "10081", "7.5", "\"daily\"", "true"] {
            let read = Settings(file: TOMLDocument.parse("[updates]\ninterval_minutes = \(wrong)\n"))
            #expect(read.updateIntervalMinutes == 60, "\(wrong)")
            #expect(read.diagnostics.map(\.message) == ["updates.interval_minutes is a whole number from 5 to 10080"], "\(wrong)")
        }
    }

    @Test("A check is due once the interval has passed since the last")
    func due() {
        let quarter: TimeInterval = 15 * 60
        #expect(!UpdateSchedule.isDue(lastChecked: now.addingTimeInterval(-14 * 60), now: now, interval: quarter))
        #expect(UpdateSchedule.isDue(lastChecked: now.addingTimeInterval(-15 * 60), now: now, interval: quarter))
        #expect(!UpdateSchedule.isDue(lastChecked: now.addingTimeInterval(-3600), now: now, interval: 24 * 3600))
        #expect(UpdateSchedule.isDue(lastChecked: nil, now: now, interval: 24 * 3600))
        #expect(UpdateSchedule.isDue(lastChecked: now.addingTimeInterval(60), now: now, interval: quarter), "the clock was set back")
    }
}
