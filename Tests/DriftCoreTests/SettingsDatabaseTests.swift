import Foundation
import Testing
@testable import DriftCore

/// What a person sets, kept in drift's settings database and read as
/// the files it took the place of. Every database a test opens is in a
/// temporary folder of its own: never the person's.
@Suite("Settings database")
struct SettingsDatabaseTests: ColorTesting {
    private func get(_ database: InMemorySettingsDatabase, _ kind: String, _ name: String) -> JSONValue? {
        database.entries(kind).first { $0.name == name }?.value
    }

    private func scratch(_ name: String) throws -> URL {
        let folder = FileManager.default.temporaryDirectory
            .appendingPathComponent("drift-\(name)-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder
    }

    @Test("What is kept reads as the file it took the place of")
    func readsAsTheFile() throws {
        let database = InMemorySettingsDatabase()
        try database.set("setting", "editor.soft_wrap", to: .bool(true))
        try database.set("setting", "appearance.font_family", to: .array([.string("Iosevka"), .string("Menlo")]))
        try database.set("setting", "appearance.font_size", to: .number(15.5))
        try database.set("setting", "appearance.padding_x", to: .number(20))
        try database.set("server", "pyright", to: .object([
            "command": .array([.string("pyright-langserver"), .string("--stdio")]),
            "settings": .object(["python": .object(["analysis": .object(["typeCheckingMode": .string("strict")])])]),
        ]))
        try database.set("feature", "todo.item", to: .string("Task"))
        let config = TOMLDocument.parse(KeptSettings.text(of: .config, in: database))
        #expect(config.diagnostics.isEmpty)
        #expect(config["editor.soft_wrap"] == .boolean(true))
        #expect(config["appearance.font_family"] == .array([.string("Iosevka"), .string("Menlo")]))
        #expect(config["appearance.font_size"] == .float(15.5))
        #expect(config["appearance.padding_x"] == .integer(20))
        #expect(config["servers.pyright.settings.python.analysis.typeCheckingMode"] == .string("strict"))
        #expect(config["servers.pyright.command"] == .array([.string("pyright-langserver"), .string("--stdio")]))
        #expect(config["features.todo.item"] == .string("Task"))

        let settings = Settings(file: config)
        #expect(settings.diagnostics.isEmpty)
        #expect(settings.softWrap && settings.fontSize == 15.5 && settings.paddingX == 20)
        #expect(settings.fontFamilies == ["Iosevka", "Menlo"])

        try database.set("syntax_color", "keyword", to: .string("#ff79c6"))
        try database.set("syntax_color", "comment", to: .number(8))
        try database.set("italic", "parameter", to: .bool(false))
        let theme = TOMLDocument.parse(KeptSettings.text(of: .theme, in: database))
        #expect(theme["syntax.keyword"] == .string("#ff79c6"))
        #expect(theme["syntax.comment"] == .integer(8))
        #expect(theme["italic.parameter"] == .boolean(false))
        #expect(ThemeOverrides(file: theme).diagnostics.isEmpty)

        try database.set("key", "pane.zoom", to: .string("f6"))
        try database.set("key", "selection.add_cursor_above", to: .string(""))
        let keys = TOMLDocument.parse(KeptSettings.text(of: .keys, in: database))
        #expect(keys["pane.zoom"] == .string("f6"))
        #expect(keys["selection.add_cursor_above"] == .string(""))
    }

    @Test("Nothing kept is an empty file, and a folder's own files are never kept")
    func nothingKept() {
        let database = InMemorySettingsDatabase()
        for file in [SettingsFile.config, .theme, .keys] {
            #expect(KeptSettings.text(of: file, in: database) == "")
            #expect(KeptSettings.holds(file))
        }
        #expect(!KeptSettings.holds(.projectFlow(folder: "/f")))
        #expect(!KeptSettings.holds(.projectServers(folder: "/f")))
    }

    @Test("A change goes to the entry of its kind")
    func changeByKind() throws {
        let database = InMemorySettingsDatabase()
        try KeptSettings.change("editor.soft_wrap", to: .boolean(true), in: .config, database: database)
        #expect(get(database, "setting", "editor.soft_wrap") == .bool(true))
        try KeptSettings.change("editor.soft_wrap", to: nil, in: .config, database: database)
        #expect(get(database, "setting", "editor.soft_wrap") == nil)

        try KeptSettings.change("features.todo.item", to: .string("Task"), in: .config, database: database)
        #expect(get(database, "feature", "todo.item") == .string("Task"))

        try KeptSettings.change("syntax.keyword", to: .integer(5), in: .theme, database: database)
        try KeptSettings.change("italic.comment", to: .boolean(true), in: .theme, database: database)
        #expect(get(database, "syntax_color", "keyword") == .number(5))
        #expect(get(database, "italic", "comment") == .bool(true))

        try KeptSettings.change("pane.zoom", to: .string("f6"), in: .keys, database: database)
        #expect(get(database, "key", "pane.zoom") == .string("f6"))
    }

    @Test("A value inside a server's table changes that value alone, and a table left empty goes")
    func serverTable() throws {
        let database = InMemorySettingsDatabase()
        let path = "servers.pyright.settings.python.analysis.typeCheckingMode"
        try KeptSettings.change(path, to: .string("strict"), in: .config, database: database)
        try KeptSettings.change("servers.pyright.command", to: .array([.string("pyright")]), in: .config, database: database)
        #expect(get(database, "server", "pyright") == .object([
            "command": .array([.string("pyright")]),
            "settings": .object(["python": .object(["analysis": .object(["typeCheckingMode": .string("strict")])])]),
        ]))
        try KeptSettings.change(path, to: nil, in: .config, database: database)
        #expect(get(database, "server", "pyright") == .object(["command": .array([.string("pyright")])]))
        try KeptSettings.change("servers.pyright.command", to: nil, in: .config, database: database)
        #expect(get(database, "server", "pyright") == nil)
    }

    @Test("With a database, what is applied is kept there, no file is written, and what is read is the database's")
    func applyKeeps() throws {
        let folder = FileManager.default.temporaryDirectory
            .appendingPathComponent("drift-kept-\(UUID().uuidString)", isDirectory: true)
        let database = InMemorySettingsDatabase()
        let location = DriftConfigLocation(directory: folder, database: database)
        let store = SettingsStore(location: location)
        #expect(store.isKept)
        var draft = SettingsDraft()
        draft.set("appearance.font_size", to: .integer(17), in: .config)
        draft.set("appearance.theme_dark", to: .string("Mine"), in: .config)
        draft.set("syntax.keyword", to: .string("#ff79c6"), in: .theme)
        draft.set("pane.zoom", to: .string("cmd+shift+z"), in: .keys)
        // Shown as it would be before anything is kept.
        #expect(store.document(.config, with: draft)["appearance.font_size"] == .integer(17))
        #expect(database.entries("setting").isEmpty)
        #expect(try store.apply(draft) == [.config, .theme, .keys])
        #expect(!FileManager.default.fileExists(atPath: folder.path), "nothing is written beside the database")
        #expect(get(database, "setting", "appearance.font_size") == .number(17))
        #expect(get(database, "syntax_color", "keyword") == .string("#ff79c6"))

        #expect(Settings(file: location.readConfig()).fontSize == 17)
        #expect(ThemeOverrides(file: location.readTheme()).syntax[.keyword] != nil)
        #expect(location.readKeys()?["pane.zoom"] == .string("cmd+shift+z"))

        // A theme of the person's is an entry too.
        try database.set("theme", "Mine", to: .object(["background": .string("#101418"), "foreground": .string("#d0d6de")]))
        let mine = try #require(Themes.all(in: location).first { $0.name == "Mine" })
        #expect(!mine.builtIn)
        #expect(mine.colors.background == rgb(0x101418))
        #expect(Themes.named("Mine", in: location)?.foreground == rgb(0xD0D6DE))

        // Taken out again, it is drift's own, and nothing is left to do.
        var undo = SettingsDraft()
        undo.set("appearance.font_size", to: nil, in: .config)
        try store.apply(undo)
        #expect(Settings(file: location.readConfig()).fontSize == 14)
        #expect(try store.apply(undo).isEmpty)
    }

    @Test("A problem is placed by the part of the settings it is in, not a line of a file there is none of")
    func place() {
        let folder = URL(fileURLWithPath: "/tmp/drift-place", isDirectory: true)
        #expect(DriftConfigLocation(directory: folder).place(of: .config, line: 3) == "/tmp/drift-place/config.toml:3")
        let kept = DriftConfigLocation(directory: folder, database: InMemorySettingsDatabase())
        #expect(kept.place(of: .keys, line: 3) == "keys")
        #expect(kept.place(of: .config, line: nil) == "config")
    }

    @Test("The database sits in the settings folder only when DRIFT_CONFIG_DIR names the folder outright")
    func databasePath() {
        let location = DriftConfigLocation(directory: URL(fileURLWithPath: "/tmp/drift-own", isDirectory: true))
        #expect(EngineSettingsDatabase.path(for: location, environment: [:]) == nil)
        #expect(EngineSettingsDatabase.path(for: location, environment: ["DRIFT_CONFIG_DIR": "/tmp/drift-own"])
            == "/tmp/drift-own/drift.sqlite")
    }

    @Test("Through the engine: the old files are taken in once and set aside, read back, changed, and seen to change")
    func throughTheEngine() throws {
        let folder = try scratch("settings-engine")
        defer { try? FileManager.default.removeItem(at: folder) }
        try FileManager.default.createDirectory(at: folder.appendingPathComponent("themes"), withIntermediateDirectories: true)
        try Data("[editor]\nsoft_wrap = true\n\n[servers.pyright]\ncommand = [\"pyright\"]\n".utf8)
            .write(to: folder.appendingPathComponent("config.toml"))
        try Data("pane.zoom = \"f6\"\n".utf8).write(to: folder.appendingPathComponent("keys.toml"))
        try Data("[syntax]\nkeyword = \"#ff79c6\"\n".utf8).write(to: folder.appendingPathComponent("theme.toml"))
        try Data("background = \"#101418\"\n".utf8).write(to: folder.appendingPathComponent("themes/Mine.toml"))
        #expect(KeptSettings.filesWaiting(in: folder))

        let session = try EngineSession()
        let database = try EngineSettingsDatabase(session: session, path: folder.appendingPathComponent("drift.sqlite").path)
        #expect(database.path.hasPrefix(folder.path))
        let taken = try database.importFiles(from: folder)
        #expect(taken.files.count == 4)
        #expect(taken.problems.isEmpty)
        #expect(!KeptSettings.filesWaiting(in: folder))
        #expect(FileManager.default.fileExists(atPath: folder.appendingPathComponent("config.toml.imported").path))

        let location = DriftConfigLocation(directory: folder, database: database)
        #expect(Settings(file: location.readConfig()).softWrap)
        #expect(Settings(file: location.readConfig()).servers["servers.pyright.command"] == .array([.string("pyright")]))
        #expect(location.readKeys()?["pane.zoom"] == .string("f6"))
        #expect(location.readTheme()?["syntax.keyword"] == .string("#ff79c6"))
        #expect(Themes.named("Mine", in: location)?.background == rgb(0x101418))
        // The engine reads what is kept of servers itself.
        try session.languageServers.readSettings(in: location)
        // What drift comes with is not the person's: it is not written out.
        #expect(location.readConfig()?["appearance.font_size"] == nil)

        database.changedElsewhere()
        #expect(database.changedElsewhere().isEmpty)
        var draft = SettingsDraft()
        draft.set("editor.soft_wrap", to: nil, in: .config)
        draft.set("appearance.font_size", to: .float(16.5), in: .config)
        try SettingsStore(location: location).apply(draft)
        #expect(database.changedElsewhere() == ["setting"])
        #expect(database.changedElsewhere().isEmpty)
        let now = Settings(file: location.readConfig())
        #expect(!now.softWrap && now.fontSize == 16.5)
        // Set to what drift comes with, it is drift's again.
        var back = SettingsDraft()
        back.set("appearance.font_size", to: .integer(14), in: .config)
        try SettingsStore(location: location).apply(back)
        #expect(location.readConfig()?["appearance.font_size"] == nil)
        // Nothing of it was written as a file.
        #expect(!FileManager.default.fileExists(atPath: folder.appendingPathComponent("config.toml").path))
    }

    @Test("The commands' default keys are seeded as drift's, not the person's, and a key set to its default is not kept as theirs")
    func seededKeys() throws {
        let folder = try scratch("settings-keys")
        defer { try? FileManager.default.removeItem(at: folder) }
        let defaults = [
            Keymap.Default(command: "pane.zoom", key: "Shift+Cmd+Return"),
            Keymap.Default(command: "file.revert", key: nil),
        ]
        #expect(KeptSettings.keyEntries(defaults) == [
            "pane.zoom": .string(KeyChord("Shift+Cmd+Return")?.description ?? ""), "file.revert": .string(""),
        ])
        let session = try EngineSession()
        let database = try EngineSettingsDatabase(session: session, path: folder.appendingPathComponent("drift.sqlite").path)
        try database.seedKeys(defaults)

        struct Got: Decodable {
            var origin: String?
            var value: JSONValue?
        }
        struct Name: Encodable {
            var kind = "key"
            var name: String
        }
        let zoom = try session.run(.configGet, Name(name: "pane.zoom"), as: Got.self)
        #expect(zoom.origin == "seed")
        #expect(zoom.value == .string(KeyChord("Shift+Cmd+Return")?.description ?? ""))
        // Nothing is the person's: the keys read as before.
        let location = DriftConfigLocation(directory: folder, database: database)
        #expect(database.entries("key").isEmpty)
        #expect(location.readKeys() == nil || location.readKeys()?.entries.isEmpty == true)

        // A key set to what the command comes with is drift's again.
        var draft = SettingsDraft()
        draft.set("pane.zoom", to: .string(KeyChord("Shift+Cmd+Return")?.description ?? ""), in: .keys)
        try SettingsStore(location: location).apply(draft)
        let exported = try session.run(.configExport, JSONValue.object([:]), as: JSONValue.self)
        #expect(exported["kinds"]?["key"] == nil)
        // One set to another key is theirs.
        draft.set("pane.zoom", to: .string("f6"), in: .keys)
        try SettingsStore(location: location).apply(draft)
        #expect(database.entries("key").map(\.name) == ["pane.zoom"])
    }

    @Test("What the engine seeds is what the shell comes with: every setting's standard value, and every theme")
    func seed() throws {
        let file = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("engine/crates/drift-kernel/seed/defaults.json")
        let seed = try JSONDecoder().decode(JSONValue.self, from: Data(contentsOf: file))
        guard case let .object(settings) = seed["setting"], case let .object(themes) = seed["theme"] else {
            Issue.record("the seed has no settings or no themes")
            return
        }
        #expect(settings.count == Settings.all.count)
        for setting in Settings.all {
            let seeded = settings[setting.name].flatMap(KeptSettings.toml)
            let ours = setting.standardValue
            func number(_ value: TOMLValue?) -> Double? {
                switch value {
                case let .integer(whole): Double(whole)
                case let .float(number): number
                default: nil
                }
            }
            #expect(seeded == ours || number(seeded) != nil && number(seeded) == number(ours), "\(setting.name)")
        }
        #expect(themes.count == Themes.builtIn.count)
        for theme in Themes.builtIn {
            let colors = try #require(themes[theme.name], "\(theme.name) is not seeded")
            let read = Themes.read(TOMLDocument.parse(KeptSettings.themeText(colors)))
            #expect(read.diagnostics.isEmpty, "\(theme.name)")
            #expect(read.colors == theme.colors, "\(theme.name)")
        }
    }
}
