import Foundation
import Testing
@testable import DriftCore

@Suite("GhosttyConfigLocation")
struct GhosttyConfigLocationTests {
    private func locate(
        _ fixture: GhosttyFixture,
        environment: [String: String] = [:]
    ) -> GhosttyConfigLocation {
        GhosttyConfigLocation.locate(
            environment: environment,
            homeDirectory: fixture.home,
            bundledThemesDirectory: fixture.bundledThemes
        )
    }

    private func entries(_ location: GhosttyConfigLocation, in fixture: GhosttyFixture) -> [String] {
        location.entryFiles.map { fixture.relative($0.path) }
    }

    @Test("Without XDG_CONFIG_HOME the config directory is ~/.config/ghostty")
    func homeConfig() throws {
        try withGhostty(["home/.config/ghostty/config.ghostty": ""]) { fixture in
            let location = locate(fixture)
            #expect(entries(location, in: fixture) == ["home/.config/ghostty/config.ghostty"])
            #expect(location.userThemesDirectory.map { fixture.relative($0.path) } == "home/.config/ghostty/themes")
            #expect(location.bundledThemesDirectory?.path == fixture.bundledThemes.path)
            #expect(location.homeDirectory?.path == fixture.home.path)
        }
    }

    @Test("XDG_CONFIG_HOME replaces ~/.config")
    func xdgConfig() throws {
        try withGhostty([
            "xdg/ghostty/config.ghostty": "",
            "home/.config/ghostty/config.ghostty": "",
        ]) { fixture in
            let location = locate(fixture, environment: ["XDG_CONFIG_HOME": fixture.path("xdg")])
            #expect(entries(location, in: fixture) == ["xdg/ghostty/config.ghostty"])
            #expect(location.userThemesDirectory.map { fixture.relative($0.path) } == "xdg/ghostty/themes")
        }
    }

    // The XDG base directory specification: an empty value means unset, and
    // a relative one is invalid and ignored.
    @Test("An empty or relative XDG_CONFIG_HOME is ignored", arguments: ["", "relative/config", "./xdg"])
    func unusableXDG(value: String) throws {
        try withGhostty(["home/.config/ghostty/config.ghostty": ""]) { fixture in
            let location = locate(fixture, environment: ["XDG_CONFIG_HOME": value])
            #expect(entries(location, in: fixture) == ["home/.config/ghostty/config.ghostty"])
        }
    }

    @Test("The legacy file name `config` is found too")
    func legacyName() throws {
        try withGhostty(["home/.config/ghostty/config": ""]) { fixture in
            #expect(entries(locate(fixture), in: fixture) == ["home/.config/ghostty/config"])
        }
    }

    // Ghostty 1.4.0 loads both when both exist, `config` first, so that
    // `config.ghostty` wins (measured with `ghostty +show-config`).
    @Test("With both file names present, both are entries, `config` first")
    func bothNames() throws {
        try withGhostty([
            "home/.config/ghostty/config.ghostty": "",
            "home/.config/ghostty/config": "",
        ]) { fixture in
            #expect(entries(locate(fixture), in: fixture) == [
                "home/.config/ghostty/config",
                "home/.config/ghostty/config.ghostty",
            ])
        }
    }

    @Test("No config file means no entries, and the theme directories are still known")
    func nothingFound() throws {
        try withGhostty { fixture in
            let location = locate(fixture)
            #expect(location.entryFiles.isEmpty)
            #expect(location.userThemesDirectory.map { fixture.relative($0.path) } == "home/.config/ghostty/themes")
            #expect(location.bundledThemesDirectory?.path == fixture.bundledThemes.path)
        }
    }

    @Test("A directory named like the config file is not an entry")
    func directoryIsNotAnEntry() throws {
        try withGhostty([
            "home/.config/ghostty/config.ghostty/inside": "",
            "home/.config/ghostty/config": "",
        ]) { fixture in
            #expect(entries(locate(fixture), in: fixture) == ["home/.config/ghostty/config"])
        }
    }

    @Test("DRIFT_GHOSTTY_CONFIG names the entry file, whether or not it exists")
    func override() throws {
        try withGhostty(["home/.config/ghostty/config.ghostty": ""]) { fixture in
            let location = locate(fixture, environment: ["DRIFT_GHOSTTY_CONFIG": fixture.path("elsewhere/mine.ghostty")])
            #expect(entries(location, in: fixture) == ["elsewhere/mine.ghostty"])
            // Themes are still looked up where Ghostty keeps them.
            #expect(location.userThemesDirectory.map { fixture.relative($0.path) } == "home/.config/ghostty/themes")
        }
    }

    @Test("DRIFT_GHOSTTY_CONFIG may start with ~/")
    func overrideInHome() throws {
        try withGhostty { fixture in
            let location = locate(fixture, environment: ["DRIFT_GHOSTTY_CONFIG": "~/alt/config"])
            #expect(entries(location, in: fixture) == ["home/alt/config"])
        }
    }

    @Test("An empty DRIFT_GHOSTTY_CONFIG is ignored")
    func emptyOverride() throws {
        try withGhostty(["home/.config/ghostty/config.ghostty": ""]) { fixture in
            let location = locate(fixture, environment: ["DRIFT_GHOSTTY_CONFIG": ""])
            #expect(entries(location, in: fixture) == ["home/.config/ghostty/config.ghostty"])
        }
    }

    @Test("A relative DRIFT_GHOSTTY_CONFIG is relative to the current directory, like any command-line path")
    func relativeOverride() throws {
        try withGhostty { fixture in
            let location = locate(fixture, environment: ["DRIFT_GHOSTTY_CONFIG": "some/dir/mine.ghostty"])
            let expected = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
                .appendingPathComponent("some/dir/mine.ghostty").standardizedFileURL.path
            #expect(location.entryFiles.map(\.standardizedFileURL.path) == [expected])
        }
    }

    @Test("The override variable and the bundled themes default are the documented ones")
    func constants() {
        #expect(GhosttyConfigLocation.overrideVariable == "DRIFT_GHOSTTY_CONFIG")
        #expect(GhosttyConfigLocation.defaultBundledThemesDirectory.path
            == "/Applications/Ghostty.app/Contents/Resources/ghostty/themes")
    }
}

@Suite("GhosttyConfig")
struct GhosttyConfigTests: GhosttyTesting {
    /// `key = value` for each setting, `key` alone for a bare key.
    private func lines(_ config: GhosttyConfig) -> [String] {
        config.settings.map { setting in
            setting.value.map { "\(setting.key) = \($0)" } ?? setting.key
        }
    }

    private func load(_ text: String) throws -> GhosttyConfig {
        try withGhostty(["ghostty/config.ghostty": text]) { $0.load() }
    }

    // MARK: Lines

    @Test("Reads key = value lines, skipping comments and blank lines")
    func syntax() throws {
        let config = try load([
            "# a comment",
            "   # an indented comment",
            "",
            "font-size=14",
            "   cursor-style   =   bar   ",
            "\twindow-padding-x\t=\t7\t",
            "title = a = b",
            "theme = light:Catppuccin Latte,dark:Catppuccin Mocha Black",
            "palette = 4=#89b4fa",
        ].joined(separator: "\n"))
        #expect(lines(config) == [
            "font-size = 14",
            "cursor-style = bar",
            "window-padding-x = 7",
            "title = a = b",
            "theme = light:Catppuccin Latte,dark:Catppuccin Mocha Black",
            "palette = 4=#89b4fa",
        ])
        #expect(config.diagnostics.isEmpty)
    }

    @Test("Records where each setting came from")
    func origins() throws {
        let config = try load("# first\n\nfont-size = 14\ncursor-style = bar\n")
        #expect(config.settings == [
            GhosttyConfig.Setting(key: "font-size", value: "14", path: "ghostty/config.ghostty", line: 3),
            GhosttyConfig.Setting(key: "cursor-style", value: "bar", path: "ghostty/config.ghostty", line: 4),
        ])
    }

    @Test("A comment needs its own line")
    func noTrailingComments() throws {
        #expect(lines(try load("font-family = Mono # not a comment\n")) == ["font-family = Mono # not a comment"])
    }

    @Test("Double quotes around a whole value are removed, and nothing else")
    func quotes() throws {
        let config = try load([
            "font-family = \"JetBrainsMono NF\"",
            "font-family = \"  padded  \"",
            "font-family = 'single'",
            "font-family = \"unbalanced",
            "font-family = \"a\" b\"",
            "font-family = \"",
        ].joined(separator: "\n"))
        #expect(lines(config) == [
            "font-family = JetBrainsMono NF",
            "font-family =   padded  ",
            "font-family = 'single'",
            "font-family = \"unbalanced",
            "font-family = a\" b",
            "font-family = \"",
        ])
    }

    @Test("An empty value and a bare key are told apart")
    func emptyAndBare() throws {
        let config = try load("font-size =\nfont-family = \"\"\nbackground-blur\n")
        #expect(config.settings.map(\.key) == ["font-size", "font-family", "background-blur"])
        #expect(config.settings.map(\.value) == ["", "", nil])
        #expect(config.diagnostics.isEmpty)
    }

    @Test("Windows line endings and a byte order mark are tolerated")
    func lineEndingsAndBOM() throws {
        let config = try load("\u{FEFF}font-size = 18\r\ncursor-style = bar\r\n")
        #expect(lines(config) == ["font-size = 18", "cursor-style = bar"])
        #expect(config.settings.map(\.line) == [1, 2])
        #expect(config.diagnostics.isEmpty)
    }

    @Test("A line that cannot be a setting is skipped and reported; the rest still loads")
    func malformedLines() throws {
        let config = try load("font-size = 12\n= 13\nfont size = 14\nnot a setting\ncursor-style = bar\n")
        #expect(lines(config) == ["font-size = 12", "cursor-style = bar"])
        #expect(config.diagnostics == [
            diagnostic(.malformedLine("= 13"), line: 2),
            diagnostic(.malformedLine("font size = 14"), line: 3),
            diagnostic(.malformedLine("not a setting"), line: 4),
        ])
    }

    @Test("A missing entry file is reported, not thrown")
    func unreadableEntry() throws {
        try withGhostty { fixture in
            let config = fixture.load(entries: ["ghostty/absent.ghostty"])
            #expect(config.settings.isEmpty)
            #expect(config.diagnostics == [GhosttyDiagnostic(.unreadableFile("ghostty/absent.ghostty"))])
        }
    }

    @Test("No entry files is an empty configuration")
    func noEntries() throws {
        try withGhostty { fixture in
            #expect(fixture.load(entries: []) == GhosttyConfig(settings: [], diagnostics: []))
        }
    }

    // MARK: Includes

    // The semantics of ghostgrid's ConfigFlattener, which reproduce Ghostty's.
    @Test("Includes load after the whole including file, in the order listed")
    func includeOrder() throws {
        try withGhostty([
            "ghostty/config.ghostty": "font-size = 12\nconfig-file = a.ghostty\nconfig-file = b.ghostty\ncursor-style = block\n",
            "ghostty/a.ghostty": "font-size = 13\n",
            "ghostty/b.ghostty": "font-size = 14\n",
        ]) { fixture in
            let config = fixture.load()
            #expect(lines(config) == ["font-size = 12", "cursor-style = block", "font-size = 13", "font-size = 14"])
            #expect(config.settings.map(\.path) == [
                "ghostty/config.ghostty", "ghostty/config.ghostty", "ghostty/a.ghostty", "ghostty/b.ghostty",
            ])
            #expect(config.diagnostics.isEmpty)
        }
    }

    @Test("The config-file lines themselves are not settings")
    func includeLinesAreConsumed() throws {
        try withGhostty([
            "ghostty/config.ghostty": "config-file = a.ghostty\nconfig-file = ?b.ghostty\nfont-size = 1\n",
            "ghostty/a.ghostty": "font-size = 2\n",
        ]) { fixture in
            #expect(fixture.load().settings.map(\.key) == ["font-size", "font-size"])
        }
    }

    @Test("Nested includes resolve relative to the file that names them")
    func nestedRelativePaths() throws {
        try withGhostty([
            "ghostty/config": "config-file = sub/one.ghostty\n",
            "ghostty/sub/one.ghostty": "config-file = two.ghostty\nfont-size = 1\n",
            "ghostty/sub/two.ghostty": "font-size = 2\n",
        ]) { fixture in
            let config = fixture.load(entries: ["ghostty/config"])
            #expect(lines(config) == ["font-size = 1", "font-size = 2"])
            #expect(config.settings.map(\.path) == ["ghostty/sub/one.ghostty", "ghostty/sub/two.ghostty"])
        }
    }

    // Measured with Ghostty 1.4.0: includes are a queue, so a file's own
    // includes wait until every include named before them has loaded.
    @Test("An include's own includes load after its siblings")
    func nestedOrder() throws {
        try withGhostty([
            "ghostty/config.ghostty": "font-family = Main\nconfig-file = a.ghostty\nconfig-file = b.ghostty\n",
            "ghostty/a.ghostty": "config-file = a2.ghostty\nfont-family = A\n",
            "ghostty/a2.ghostty": "font-family = A2\n",
            "ghostty/b.ghostty": "font-family = B\n",
        ]) { fixture in
            #expect(lines(fixture.load()) == [
                "font-family = Main", "font-family = A", "font-family = B", "font-family = A2",
            ])
        }
    }

    @Test("A missing optional include is skipped silently")
    func optionalInclude() throws {
        try withGhostty([
            "ghostty/config.ghostty": "config-file = ?local.ghostty\nfont-size = 1\n",
        ]) { fixture in
            let config = fixture.load()
            #expect(lines(config) == ["font-size = 1"])
            #expect(config.diagnostics.isEmpty)
        }
    }

    @Test("An optional include that exists is loaded")
    func optionalIncludePresent() throws {
        try withGhostty([
            "ghostty/config.ghostty": "config-file = ?local.ghostty\nfont-size = 1\n",
            "ghostty/local.ghostty": "font-size = 2\n",
        ]) { fixture in
            #expect(lines(fixture.load()) == ["font-size = 1", "font-size = 2"])
        }
    }

    @Test("A missing required include is reported and the rest still loads")
    func missingInclude() throws {
        try withGhostty([
            "ghostty/config.ghostty": "font-size = 1\nconfig-file = missing.ghostty\nconfig-file = b.ghostty\n",
            "ghostty/b.ghostty": "font-size = 2\n",
        ]) { fixture in
            let config = fixture.load()
            #expect(lines(config) == ["font-size = 1", "font-size = 2"])
            #expect(config.diagnostics == [diagnostic(.unreadableFile("ghostty/missing.ghostty"), line: 2)])
        }
    }

    @Test("Include paths may be quoted, and the ? goes inside the quotes")
    func quotedIncludes() throws {
        try withGhostty([
            "ghostty/config.ghostty": "config-file = \"my file.ghostty\"\nconfig-file = \"?not here.ghostty\"\n",
            "ghostty/my file.ghostty": "font-size = 9\n",
        ]) { fixture in
            let config = fixture.load()
            #expect(lines(config) == ["font-size = 9"])
            #expect(config.diagnostics.isEmpty)
        }
    }

    @Test("An include cycle is broken: each file loads once, and the repeat is reported")
    func includeCycle() throws {
        try withGhostty([
            "ghostty/a": "config-file = b\nfont-size = 1\n",
            "ghostty/b": "config-file = a\nfont-size = 2\n",
        ]) { fixture in
            let config = fixture.load(entries: ["ghostty/a"])
            #expect(lines(config) == ["font-size = 1", "font-size = 2"])
            #expect(config.diagnostics == [diagnostic(.includeCycle("ghostty/a"), line: 1, in: "ghostty/b")])
        }
    }

    @Test("A file that includes itself loads once")
    func selfInclude() throws {
        try withGhostty(["ghostty/config.ghostty": "config-file = config.ghostty\nfont-size = 1\n"]) { fixture in
            let config = fixture.load()
            #expect(lines(config) == ["font-size = 1"])
            #expect(config.diagnostics == [diagnostic(.includeCycle("ghostty/config.ghostty"), line: 1)])
        }
    }

    @Test("A file included twice loads once, the first time it is named")
    func repeatedInclude() throws {
        try withGhostty([
            "ghostty/config.ghostty": "config-file = a.ghostty\nconfig-file = c.ghostty\n",
            "ghostty/a.ghostty": "config-file = c.ghostty\nfont-family = A\n",
            "ghostty/c.ghostty": "font-family = C\n",
        ]) { fixture in
            let config = fixture.load()
            #expect(lines(config) == ["font-family = A", "font-family = C"])
            #expect(config.diagnostics == [diagnostic(.includeCycle("ghostty/c.ghostty"), line: 1, in: "ghostty/a.ghostty")])
        }
    }

    @Test("The same file reached through a symlink counts as the same file")
    func symlinkedInclude() throws {
        try withGhostty([
            "ghostty/config.ghostty": "config-file = real.ghostty\nconfig-file = link.ghostty\n",
            "ghostty/real.ghostty": "font-family = Real\n",
        ]) { fixture in
            try FileManager.default.createSymbolicLink(
                at: fixture.url("ghostty/link.ghostty"),
                withDestinationURL: fixture.url("ghostty/real.ghostty")
            )
            let config = fixture.load()
            #expect(lines(config) == ["font-family = Real"])
            #expect(config.diagnostics.count == 1)
        }
    }

    @Test("Absolute and ~/ include paths are honored")
    func absoluteAndHomeIncludes() throws {
        try withGhostty([
            "elsewhere/abs.ghostty": "font-family = Absolute\n",
            "home/dot/home.ghostty": "font-family = Home\n",
        ]) { fixture in
            try fixture.write(
                "config-file = \(fixture.path("elsewhere/abs.ghostty"))\nconfig-file = ~/dot/home.ghostty\n",
                to: "ghostty/config.ghostty"
            )
            let config = fixture.load()
            #expect(lines(config) == ["font-family = Absolute", "font-family = Home"])
            #expect(config.settings.map(\.path) == ["elsewhere/abs.ghostty", "home/dot/home.ghostty"])
            #expect(config.diagnostics.isEmpty)
        }
    }

    @Test("A directory named as an include is reported")
    func directoryInclude() throws {
        try withGhostty([
            "ghostty/config.ghostty": "config-file = sub\nfont-size = 1\n",
            "ghostty/sub/inside.ghostty": "font-size = 2\n",
        ]) { fixture in
            let config = fixture.load()
            #expect(lines(config) == ["font-size = 1"])
            #expect(config.diagnostics == [diagnostic(.unreadableFile("ghostty/sub"), line: 1)])
        }
    }

    // Nothing is read from a place the caller did not pass in: without a
    // home directory, `~/` is not expanded from the environment.
    @Test("A ~/ include with no home directory given is reported, or skipped if optional")
    func homeIncludeWithoutHome() throws {
        try withGhostty([
            "ghostty/config.ghostty": "config-file = ~/x.ghostty\nconfig-file = ?~/y.ghostty\nfont-size = 1\n",
        ]) { fixture in
            let config = fixture.load(withHome: false)
            #expect(lines(config) == ["font-size = 1"])
            #expect(config.diagnostics == [diagnostic(.unreadableFile("~/x.ghostty"), line: 1)])
        }
    }

    @Test("A config-file line that names nothing is skipped; a bare one is reported")
    func emptyIncludes() throws {
        let config = try load("config-file\nconfig-file =\nconfig-file = ?\nconfig-file = \"\"\nfont-size = 1\n")
        #expect(lines(config) == ["font-size = 1"])
        #expect(config.diagnostics == [diagnostic(.missingValue(key: "config-file"), line: 1)])
    }

    @Test("Bytes that are not UTF-8 do not cost the rest of the file")
    func invalidUTF8() throws {
        try withGhostty { fixture in
            var bytes = Data("font-size = 14\n# caf".utf8)
            bytes.append(0xE9) // Latin-1, not UTF-8
            bytes.append(contentsOf: Data("\nfont-family = Mono".utf8))
            bytes.append(0xFF)
            bytes.append(contentsOf: Data("\ncursor-style = bar\n".utf8))
            let file = fixture.url("ghostty/config.ghostty")
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try bytes.write(to: file)

            let config = fixture.load()
            #expect(lines(config) == ["font-size = 14", "font-family = Mono\u{FFFD}", "cursor-style = bar"])
            #expect(config.diagnostics.isEmpty)
        }
    }

    @Test("Lists the files it read, once each, in the order they loaded")
    func filesRead() throws {
        try withGhostty([
            "ghostty/config.ghostty": """
            config-file = a.ghostty
            config-file = empty.ghostty
            config-file = ?absent.ghostty
            config-file = missing.ghostty
            config-file = a.ghostty

            """,
            "ghostty/a.ghostty": "config-file = sub/nested.ghostty\nfont-size = 1\n",
            "ghostty/empty.ghostty": "# nothing set here\n",
            "ghostty/sub/nested.ghostty": "font-size = 2\n",
        ]) { fixture in
            #expect(fixture.load().files == [
                "ghostty/config.ghostty", "ghostty/a.ghostty", "ghostty/empty.ghostty", "ghostty/sub/nested.ghostty",
            ])
            #expect(fixture.load(entries: ["ghostty/nowhere.ghostty"]).files == [])
        }
    }

    // Ghostty 1.4.0 loads `config` and then `config.ghostty`, and only then
    // their includes.
    @Test("Several entry files load in order, before any include")
    func severalEntries() throws {
        try withGhostty([
            "ghostty/config": "font-family = Legacy\nconfig-file = a.ghostty\n",
            "ghostty/config.ghostty": "font-family = Current\nconfig-file = b.ghostty\n",
            "ghostty/a.ghostty": "font-family = A\n",
            "ghostty/b.ghostty": "font-family = B\n",
        ]) { fixture in
            #expect(lines(fixture.load(entries: ["ghostty/config", "ghostty/config.ghostty"])) == [
                "font-family = Legacy", "font-family = Current", "font-family = A", "font-family = B",
            ])
        }
    }
}

@Suite("GhosttyDiagnostic")
struct GhosttyDiagnosticTests {
    @Test("Describes itself as path:line: message", arguments: [
        (GhosttyDiagnostic(.invalidValue(key: "font-size", value: "abc"), path: "/c/config.ghostty", line: 3),
         "/c/config.ghostty:3: font-size: invalid value \"abc\""),
        (GhosttyDiagnostic(.missingValue(key: "theme"), path: "/c/config.ghostty", line: 1),
         "/c/config.ghostty:1: theme: value required"),
        (GhosttyDiagnostic(.malformedLine("font size = 14"), path: "/c/config.ghostty", line: 9),
         "/c/config.ghostty:9: not a setting: \"font size = 14\""),
        (GhosttyDiagnostic(.unreadableFile("/c/missing.ghostty"), path: "/c/config.ghostty", line: 2),
         "/c/config.ghostty:2: cannot read /c/missing.ghostty"),
        (GhosttyDiagnostic(.unreadableFile("/c/config.ghostty")),
         "cannot read /c/config.ghostty"),
        (GhosttyDiagnostic(.includeCycle("/c/a.ghostty"), path: "/c/b.ghostty", line: 1),
         "/c/b.ghostty:1: /c/a.ghostty is already loaded; skipped"),
        (GhosttyDiagnostic(.themeNotFound("Nope"), path: "/c/config.ghostty", line: 4),
         "/c/config.ghostty:4: theme \"Nope\" not found"),
        (GhosttyDiagnostic(.themeNotFound("Nope"), path: "/c/config.ghostty"),
         "/c/config.ghostty: theme \"Nope\" not found"),
    ])
    func describes(diagnostic: GhosttyDiagnostic, text: String) {
        #expect(diagnostic.description == text)
    }
}
