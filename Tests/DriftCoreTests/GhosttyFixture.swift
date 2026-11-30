import Foundation
@testable import DriftCore

/// A Ghostty installation laid out in a temporary directory, so no test
/// reads the real home directory:
///
///     <root>/ghostty/           the config directory (entry file, includes)
///     <root>/ghostty/themes/    user themes
///     <root>/bundled/           the themes Ghostty ships
///     <root>/home/              the home directory, for `~/` paths
///
/// File names passed in are relative to the root. Paths coming back out
/// (in settings and diagnostics) are made relative to it again, so a test
/// can name them without knowing where the directory landed.
struct GhosttyFixture {
    let root: URL

    var configDirectory: URL { root.appendingPathComponent("ghostty", isDirectory: true) }
    var userThemes: URL { configDirectory.appendingPathComponent("themes", isDirectory: true) }
    var bundledThemes: URL { root.appendingPathComponent("bundled", isDirectory: true) }
    var home: URL { root.appendingPathComponent("home", isDirectory: true) }

    /// The absolute path of a file named relative to the root.
    func path(_ name: String) -> String {
        root.appendingPathComponent(name).path
    }

    func url(_ name: String) -> URL {
        root.appendingPathComponent(name)
    }

    func write(_ contents: String, to name: String) throws {
        let file = url(name)
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try contents.write(to: file, atomically: true, encoding: .utf8)
    }

    /// The location a test passes to the code under test: explicit paths
    /// only, all inside the temporary directory.
    func location(entries: [String] = ["ghostty/config.ghostty"]) -> GhosttyConfigLocation {
        GhosttyConfigLocation(
            entryFiles: entries.map(url),
            userThemesDirectory: userThemes,
            bundledThemesDirectory: bundledThemes,
            homeDirectory: home
        )
    }

    func load(entries: [String] = ["ghostty/config.ghostty"], withHome: Bool = true) -> GhosttyConfig {
        let config = GhosttyConfig.load(entryFiles: entries.map(url), homeDirectory: withHome ? home : nil)
        return GhosttyConfig(
            settings: config.settings.map { setting in
                var setting = setting
                setting.path = relative(setting.path)
                return setting
            },
            diagnostics: config.diagnostics.map(relative),
            files: config.files.map(relative)
        )
    }

    func resolve(entries: [String] = ["ghostty/config.ghostty"]) -> GhosttyAppearance.Resolution {
        let resolution = GhosttyAppearance.load(from: location(entries: entries))
        return GhosttyAppearance.Resolution(
            appearance: resolution.appearance,
            diagnostics: resolution.diagnostics.map(relative),
            files: resolution.files.map(relative)
        )
    }

    /// `path` relative to the root when it lies inside it, unchanged otherwise.
    func relative(_ path: String) -> String {
        for candidate in [path, URL(fileURLWithPath: path).resolvingSymlinksInPath().path] {
            for base in [root.path, root.resolvingSymlinksInPath().path] where candidate.hasPrefix(base + "/") {
                return String(candidate.dropFirst(base.count + 1))
            }
        }
        return path
    }

    private func relative(_ diagnostic: GhosttyDiagnostic) -> GhosttyDiagnostic {
        var diagnostic = diagnostic
        diagnostic.path = diagnostic.path.map(relative)
        switch diagnostic.problem {
        case let .unreadableFile(path): diagnostic.problem = .unreadableFile(relative(path))
        case let .includeCycle(path): diagnostic.problem = .includeCycle(relative(path))
        // A theme may be named by absolute path.
        case let .themeNotFound(name): diagnostic.problem = .themeNotFound(relative(name))
        default: break
        }
        return diagnostic
    }
}

/// Runs `body` against a fixture holding `files` (named relative to the
/// root, see `GhosttyFixture`), then removes the directory.
func withGhostty<T>(_ files: [String: String] = [:], _ body: (GhosttyFixture) throws -> T) throws -> T {
    let manager = FileManager.default
    let created = manager.temporaryDirectory
        .appendingPathComponent("drift-tests-\(UUID().uuidString)", isDirectory: true)
    try manager.createDirectory(at: created, withIntermediateDirectories: true)
    defer { try? manager.removeItem(at: created) }

    let fixture = GhosttyFixture(root: created.resolvingSymlinksInPath())
    for (name, contents) in files {
        try fixture.write(contents, to: name)
    }
    return try body(fixture)
}

/// Shorthands for the Ghostty suites. They hang off a protocol the suites
/// adopt so that names this short stay out of the test target's global
/// scope.
protocol GhosttyTesting {}

extension GhosttyTesting {
    /// Resolves a configuration that is one file, `ghostty/config.ghostty`.
    func resolve(_ config: String) throws -> GhosttyAppearance.Resolution {
        try withGhostty(["ghostty/config.ghostty": config]) { $0.resolve() }
    }

    /// A diagnostic, in `ghostty/config.ghostty` unless told otherwise.
    func diagnostic(
        _ problem: GhosttyDiagnostic.Problem,
        line: Int?,
        in path: String? = "ghostty/config.ghostty"
    ) -> GhosttyDiagnostic {
        GhosttyDiagnostic(problem, path: path, line: line)
    }

    /// 0xRRGGBB as a color.
    func rgb(_ hex: UInt32) -> RGBColor {
        color(hex)
    }
}

private func color(_ hex: UInt32) -> RGBColor {
    RGBColor(red: UInt8((hex >> 16) & 0xFF), green: UInt8((hex >> 8) & 0xFF), blue: UInt8(hex & 0xFF))
}

/// Catppuccin Mocha and Latte as Ghostty 1.4.0 ships them
/// (`Ghostty.app/Contents/Resources/ghostty/themes`), for tests that need a
/// known palette.
enum Catppuccin {
    static let mochaTheme = """
    palette = 0=#45475a
    palette = 1=#f38ba8
    palette = 2=#a6e3a1
    palette = 3=#f9e2af
    palette = 4=#89b4fa
    palette = 5=#f5c2e7
    palette = 6=#94e2d5
    palette = 7=#bac2de
    palette = 8=#585b70
    palette = 9=#f7aec2
    palette = 10=#c2ecbf
    palette = 11=#fcd682
    palette = 12=#aeccfc
    palette = 13=#f398da
    palette = 14=#b1eae1
    palette = 15=#a6adc8
    background = #1e1e2e
    foreground = #cdd6f4
    cursor-color = #f5e0dc
    cursor-text = #1e1e2e
    selection-background = #f5e0dc
    selection-foreground = #1e1e2e

    """

    static let latteTheme = """
    palette = 0=#bcc0cc
    palette = 1=#d20f39
    palette = 2=#40a02b
    palette = 3=#df8e1d
    palette = 4=#1e66f5
    palette = 5=#ea76cb
    palette = 6=#179299
    palette = 7=#5c5f77
    palette = 8=#acb0be
    palette = 9=#e7103f
    palette = 10=#46b02f
    palette = 11=#e49931
    palette = 12=#3878f6
    palette = 13=#ef95d7
    palette = 14=#19a1a8
    palette = 15=#6c6f85
    background = #eff1f5
    foreground = #4c4f69
    cursor-color = #dc8a78
    cursor-text = #eff1f5
    selection-background = #dc8a78
    selection-foreground = #eff1f5

    """

    static let mocha = ThemeColors(
        background: color(0x1E1E2E),
        foreground: color(0xCDD6F4),
        palette: [
            0x45475A, 0xF38BA8, 0xA6E3A1, 0xF9E2AF, 0x89B4FA, 0xF5C2E7, 0x94E2D5, 0xBAC2DE,
            0x585B70, 0xF7AEC2, 0xC2ECBF, 0xFCD682, 0xAECCFC, 0xF398DA, 0xB1EAE1, 0xA6ADC8,
        ].map(color),
        cursor: color(0xF5E0DC),
        selectionBackground: color(0xF5E0DC),
        selectionForeground: color(0x1E1E2E)
    )

    static let latte = ThemeColors(
        background: color(0xEFF1F5),
        foreground: color(0x4C4F69),
        palette: [
            0xBCC0CC, 0xD20F39, 0x40A02B, 0xDF8E1D, 0x1E66F5, 0xEA76CB, 0x179299, 0x5C5F77,
            0xACB0BE, 0xE7103F, 0x46B02F, 0xE49931, 0x3878F6, 0xEF95D7, 0x19A1A8, 0x6C6F85,
        ].map(color),
        cursor: color(0xDC8A78),
        selectionBackground: color(0xDC8A78),
        selectionForeground: color(0xEFF1F5)
    )
}

/// The colors Ghostty 1.4.0 uses when nothing sets them
/// (`ghostty +show-config --default`).
enum GhosttyDefaults {
    static let background = color(0x282C34)
    static let foreground = color(0xFFFFFF)
    static let palette: [RGBColor] = [
        0x1D1F21, 0xCC6666, 0xB5BD68, 0xF0C674, 0x81A2BE, 0xB294BB, 0x8ABEB7, 0xC5C8C6,
        0x666666, 0xD54E53, 0xB9CA4A, 0xE7C547, 0x7AA6DA, 0xC397D8, 0x70C0B1, 0xEAEAEA,
    ].map(color)
}
