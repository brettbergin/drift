import Foundation
import Testing
@testable import DriftCore

/// The themes drift comes with, and the ones a person keeps beside
/// config.toml.
@Suite("Themes")
struct ThemesTests: ColorTesting {
    private func scratch() throws -> DriftConfigLocation {
        let directory = FileManager.default.temporaryDirectory
            .appendingPathComponent("drift-themes-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: directory.appendingPathComponent("themes"), withIntermediateDirectories: true)
        return DriftConfigLocation(directory: directory)
    }

    @Test("drift comes with themes, each with a name of its own, light ones and dark ones")
    func builtIn() {
        let themes = Themes.builtIn
        #expect(themes.count >= 8)
        #expect(Set(themes.map(\.name)).count == themes.count)
        #expect(themes.allSatisfy { $0.builtIn })
        #expect(themes.contains { $0.isDark } && themes.contains { !$0.isDark })
        #expect(themes.first?.name == Themes.standard)
        #expect(Themes.named("Catppuccin Mocha", in: nil) == Catppuccin.mocha)
        #expect(Themes.named("Catppuccin Latte", in: nil) == Catppuccin.latte)
        #expect(Themes.named("No Such Theme", in: nil) == nil)
    }

    @Test("The standard theme is the look drift had with nothing said: Mocha's colors on near-black")
    func standard() throws {
        let colors = try #require(Themes.named(Themes.standard, in: nil))
        #expect(colors.background == rgb(0x0A0A0A))
        #expect(colors.foreground == rgb(0xCDD6F4))
        #expect(colors.palette == Catppuccin.mocha.palette)
        #expect(colors.cursor == rgb(0x89B4FA))
    }

    @Test("In every theme drift comes with, text and comments can be told from the background")
    func legible() {
        func light(_ color: RGBColor) -> Int { Int(color.red) * 3 + Int(color.green) * 6 + Int(color.blue) }
        for theme in Themes.builtIn {
            let background = light(theme.colors.background)
            #expect(abs(light(theme.colors.foreground) - background) > 800, "\(theme.name)")
            #expect(abs(light(theme.colors.color(for: SyntaxRole.comment)) - background) > 200, "\(theme.name)")
        }
    }

    @Test("A theme file gives its colors, and what it leaves out is a plain scheme's")
    func reads() {
        let palette = (0..<16).map { String(format: "\"#%02x%02x%02x\"", $0, $0 * 2, $0 * 3) }.joined(separator: ", ")
        let read = Themes.read(TOMLDocument.parse("""
        background = "#101014"
        foreground = "e0e0e8"
        cursor = "#ffcc66"
        selection_background = "#33334a"
        selection_foreground = "#ffffff"
        palette = [\(palette)]
        """))
        #expect(read.diagnostics.isEmpty)
        #expect(read.colors.background == rgb(0x101014))
        #expect(read.colors.foreground == rgb(0xE0E0E8))
        #expect(read.colors.cursor == rgb(0xFFCC66))
        #expect(read.colors.selectionBackground == rgb(0x33334A))
        #expect(read.colors.selectionForeground == rgb(0xFFFFFF))
        #expect(read.colors.palette[5] == rgb(0x050A0F))

        let bare = Themes.read(TOMLDocument.parse("background = \"#000000\"\n"))
        #expect(bare.colors.foreground == ThemeColors.plain.foreground)
        #expect(bare.colors.palette == ThemeColors.plain.palette)
        #expect(bare.colors.cursor == ThemeColors.plain.foreground, "an unset cursor is the text's color")
    }

    @Test("A mistake in a theme file is said with its line and changes nothing else")
    func mistakes() {
        let read = Themes.read(TOMLDocument.parse("""
        background = "#101014"
        foreground = 12
        palette = ["#000000"]
        glow = true
        """))
        #expect(read.colors.background == rgb(0x101014))
        #expect(read.colors.foreground == ThemeColors.plain.foreground)
        #expect(read.diagnostics.map(\.line) == [2, 3, 4])
        #expect(read.diagnostics.map(\.message) == [
            "foreground is a color in quotes, as in \"#1e1e2e\"",
            "palette is a list of the sixteen colors, each in quotes",
            "a theme has no glow",
        ])
    }

    @Test("A theme of your own is listed after drift's, by its file's name, and one named as drift's takes its place")
    func yours() throws {
        let location = try scratch()
        defer { try? FileManager.default.removeItem(at: location.directory) }
        try Data("background = \"#010203\"\n".utf8).write(to: location.themes.appendingPathComponent("Mine.toml"))
        try Data("background = \"#040506\"\n".utf8).write(to: location.themes.appendingPathComponent("Dracula.toml"))
        try Data("not a theme".utf8).write(to: location.themes.appendingPathComponent("notes.txt"))

        let themes = Themes.all(in: location)
        #expect(themes.count == Themes.builtIn.count + 1)
        #expect(themes.last?.name == "Mine")
        #expect(themes.last?.builtIn == false)
        #expect(Themes.named("Mine", in: location)?.background == rgb(0x010203))
        #expect(Themes.named("Dracula", in: location)?.background == rgb(0x040506))
        #expect(Themes.named("Dracula", in: nil)?.background == rgb(0x282A36))
        #expect(themes.map(\.name).prefix(Themes.builtIn.count) == Themes.builtIn.map(\.name)[...])
    }

    @Test("With no themes folder there are drift's own")
    func noFolder() {
        let location = DriftConfigLocation(directory: URL(fileURLWithPath: "/nonexistent/drift-\(UUID().uuidString)"))
        #expect(Themes.all(in: location) == Themes.builtIn)
    }
}
