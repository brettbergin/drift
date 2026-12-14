import Foundation
import Testing
@testable import DriftCore

/// What the Settings window shows and how what is changed in it reaches
/// the files: nothing until Apply, and then only the values changed.
@Suite("Settings catalog")
struct SettingsCatalogTests {
    @Test("There is a category for each id, in the order of the side, each with a title, a symbol and a line of its own")
    func categories() {
        let categories = SettingsCatalog.categories
        #expect(categories.map(\.id) == SettingsCategory.ID.allCases)
        #expect(categories.map(\.title) == [
            "General", "Editor", "Appearance", "Syntax Colors", "Keys", "Git", "AI", "Languages", "Extensions", "Updates", "Project",
            "Flow",
        ])
        #expect(Set(categories.map(\.title)).count == categories.count)
        for category in categories {
            #expect(!category.symbol.isEmpty && !category.summary.isEmpty, "\(category.id)")
            #expect(SettingsCatalog.category(category.id) == category)
        }
    }

    @Test("Every setting there is can be changed in the window, in one category, once")
    func covers() {
        let shown = SettingsCatalog.categories.flatMap(\.fields).map(\.setting)
        #expect(shown.sorted() == Settings.all.map(\.name).sorted())
        #expect(Set(shown).count == shown.count)
    }

    @Test("A setting is under the category of its table")
    func placed() {
        let home: [String: SettingsCategory.ID] = [
            "editor": .editor, "appearance": .appearance, "git": .git, "languages": .languages, "control": .extensions,
            "ai": .ai, "updates": .updates, "flow": .flow,
        ]
        for category in SettingsCatalog.categories {
            for field in category.fields {
                #expect(home[String(field.setting.prefix { $0 != "." })] == category.id, "\(field.setting)")
                #expect(!field.title.isEmpty && !field.help.isEmpty, "\(field.setting)")
            }
        }
    }

    @Test("A setting's control is one that can show its standard value, and every value it offers is one the file takes")
    func kinds() throws {
        for field in SettingsCatalog.categories.flatMap(\.fields) {
            let setting = try #require(Settings.all.first { $0.name == field.setting })
            let table = String(field.setting.prefix { $0 != "." })
            let key = String(field.setting.dropFirst(table.count + 1))
            func accepted(_ value: TOMLValue) -> Bool {
                Settings(file: TOMLDocument.parse("[\(table)]\n\(key) = \(value.written)\n")).diagnostics.isEmpty
            }
            switch (field.kind, setting.standardValue) {
            case (.toggle, .boolean):
                #expect(accepted(.boolean(true)) && accepted(.boolean(false)), "\(field.setting)")
            case let (.number(min, max, step, whole), standard):
                let value: Double = switch standard {
                case let .integer(number): Double(number)
                case let .float(number): number
                default: .nan
                }
                #expect((min...max).contains(value), "\(field.setting)")
                #expect(step > 0)
                if whole {
                    #expect(accepted(.integer(Int64(min))) && accepted(.integer(Int64(max))), "\(field.setting)")
                    if case .float = standard { Issue.record("\(field.setting) is whole and its standard value is not") }
                } else {
                    #expect(accepted(.float(min)) && accepted(.float(max)), "\(field.setting)")
                }
            case let (.choice(choices), .string(standard)):
                #expect(choices.contains { $0.value == standard }, "\(field.setting)")
                for choice in choices { #expect(accepted(.string(choice.value)), "\(field.setting) = \(choice.value)") }
            case (.font, .string), (.theme, .string):
                #expect(accepted(.string("Menlo")), "\(field.setting)")
            case (.color, .string):
                #expect(accepted(.string("")) && accepted(.string("#585b70")), "\(field.setting)")
            default:
                Issue.record("\(field.setting): \(field.kind) cannot show \(setting.standard)")
            }
        }
    }
}

@Suite("Settings draft")
struct SettingsDraftTests {
    private func scratch() throws -> SettingsStore {
        let directory = FileManager.default.temporaryDirectory
            .appendingPathComponent("drift-settings-\(UUID().uuidString)/drift", isDirectory: true)
        return SettingsStore(location: DriftConfigLocation(directory: directory))
    }

    private func remove(_ store: SettingsStore) {
        try? FileManager.default.removeItem(at: store.location.directory.deletingLastPathComponent())
    }

    @Test("The files are drift's own three, and a folder's two under its .drift")
    func files() {
        let location = DriftConfigLocation(directory: URL(fileURLWithPath: "/Users/me/.config/drift"))
        #expect(SettingsFile.config.url(in: location).path == "/Users/me/.config/drift/config.toml")
        #expect(SettingsFile.theme.url(in: location).path == "/Users/me/.config/drift/theme.toml")
        #expect(SettingsFile.keys.url(in: location).path == "/Users/me/.config/drift/keys.toml")
        #expect(SettingsFile.projectServers(folder: "/code/app").url(in: location).path == "/code/app/.drift/servers.toml")
        #expect(SettingsFile.projectFlow(folder: "/code/app").url(in: location).path == "/code/app/.drift/flow.toml")
    }

    @Test("A change waits in the draft: no file is touched or made until it is applied")
    func waits() throws {
        let store = try scratch()
        defer { remove(store) }
        var draft = SettingsDraft()
        #expect(draft.changes.isEmpty)
        #expect(!draft.changesAnything(read: store.read))
        draft.set("editor.soft_wrap", to: .boolean(true), in: .config)
        #expect(draft.changesAnything(read: store.read))
        #expect(draft.files == [.config])
        #expect(!FileManager.default.fileExists(atPath: store.location.directory.path), "nothing is written before Apply")
        #expect(store.read(.config) == "")
        #expect(store.document(.config, with: draft)["editor.soft_wrap"] == .boolean(true), "the window shows what would be")
        #expect(Settings(file: store.document(.config, with: draft)).softWrap)
    }

    @Test("Applying writes each file that changes, makes the folder if it must, and reads back as what was asked")
    func applies() throws {
        let store = try scratch()
        defer { remove(store) }
        var draft = SettingsDraft()
        draft.set("editor.soft_wrap", to: .boolean(true), in: .config)
        draft.set("appearance.font_size", to: .integer(16), in: .config)
        draft.set("syntax.keyword", to: .string("#ff79c6"), in: .theme)
        draft.set("pane.split_right", to: .string("cmd+\\"), in: .keys)
        let written = try store.apply(draft)
        #expect(written == [.config, .theme, .keys])
        let settings = Settings(file: store.location.readConfig())
        #expect(settings.softWrap && settings.fontSize == 16 && settings.diagnostics.isEmpty)
        #expect(ThemeOverrides(file: store.location.readTheme()).syntax[.keyword] == .fixed(RGBColor(red: 0xFF, green: 0x79, blue: 0xC6)))
        #expect(store.location.readKeys()?["pane.split_right"] == .string("cmd+\\"))
        #expect(!draft.changesAnything(read: store.read), "applied, there is nothing left to apply")
        #expect(try store.apply(draft).isEmpty, "and applying again writes nothing")
    }

    @Test("A later change to a value takes the place of an earlier one, and taking a value out leaves its standard")
    func lastWins() throws {
        let store = try scratch()
        defer { remove(store) }
        try FileManager.default.createDirectory(at: store.location.directory, withIntermediateDirectories: true)
        try Data("# mine\n\n[git]\nenabled = false # for now\n".utf8).write(to: store.location.config)
        var draft = SettingsDraft()
        draft.set("git.enabled", to: .boolean(true), in: .config)
        draft.set("editor.soft_wrap", to: .boolean(true), in: .config)
        draft.set("git.enabled", to: nil, in: .config)
        #expect(draft.changes.count == 2)
        try store.apply(draft)
        #expect(store.read(.config) == "# mine\n\n[editor]\nsoft_wrap = true\n")
        #expect(Settings(file: store.location.readConfig()).usesGit)
    }

    @Test("A change that leaves a file as it is writes nothing, and a file that would be empty is not made")
    func nothingToWrite() throws {
        let store = try scratch()
        defer { remove(store) }
        var draft = SettingsDraft()
        draft.set("editor.soft_wrap", to: nil, in: .config)
        #expect(!draft.changesAnything(read: store.read))
        #expect(try store.apply(draft).isEmpty)
        #expect(!FileManager.default.fileExists(atPath: store.location.config.path))
    }

    @Test("A file edited by hand while a change waited keeps the edit when the change is applied")
    func keepsHandEdits() throws {
        let store = try scratch()
        defer { remove(store) }
        try FileManager.default.createDirectory(at: store.location.directory, withIntermediateDirectories: true)
        try Data("[editor]\nsoft_wrap = false\n".utf8).write(to: store.location.config)
        var draft = SettingsDraft()
        draft.set("editor.soft_wrap", to: .boolean(true), in: .config)
        try Data("[editor]\nsoft_wrap = false\n\n[git]\nenabled = false # by hand\n".utf8).write(to: store.location.config)
        try store.apply(draft)
        #expect(store.read(.config) == "[editor]\nsoft_wrap = true\n\n[git]\nenabled = false # by hand\n")
    }

    @Test("Discarding forgets every change")
    func discards() throws {
        let store = try scratch()
        defer { remove(store) }
        var draft = SettingsDraft()
        draft.set("editor.soft_wrap", to: .boolean(true), in: .config)
        draft.discard()
        #expect(draft == SettingsDraft())
        #expect(try store.apply(draft).isEmpty)
    }

    @Test("A folder's own files are written under its .drift")
    func project() throws {
        let store = try scratch()
        defer { remove(store) }
        let folder = store.location.directory.deletingLastPathComponent().appendingPathComponent("app").path
        var draft = SettingsDraft()
        draft.set("servers.pyright.settings.python.analysis.typeCheckingMode", to: .string("strict"), in: .projectServers(folder: folder))
        draft.set("tests", to: .boolean(true), in: .projectFlow(folder: folder))
        try store.apply(draft)
        #expect(
            try String(contentsOfFile: folder + "/.drift/servers.toml", encoding: .utf8)
                == "[servers.pyright.settings.python.analysis]\ntypeCheckingMode = \"strict\"\n"
        )
        #expect(try String(contentsOfFile: folder + "/.drift/flow.toml", encoding: .utf8) == "tests = true\n")
    }

    // MARK: A folder's architecture rules

    private let login = ArchRuleEdit.Mark(name: "Login check", kind: "auth", symbols: ["require_login"])
    private let checked = ArchRuleEdit.Requirement(name: "Logins are checked", from: "request", to: "sql", through: "auth")

    @Test("A folder's marks and rules wait in the draft as its values do, and are written with them on Apply")
    func rules() throws {
        let store = try scratch()
        defer { remove(store) }
        let folder = store.location.directory.deletingLastPathComponent().appendingPathComponent("app").path
        let file = SettingsFile.projectFlow(folder: folder)
        var draft = SettingsDraft()
        #expect(draft.isEmpty)
        draft.make(.addMark(login), in: file)
        draft.make(.addRequirement(checked), in: file)
        draft.set("tests", to: .boolean(true), in: file)
        #expect(!draft.isEmpty)
        #expect(draft.files == [file])
        #expect(draft.changesAnything(read: store.read))
        #expect(store.read(file) == "", "nothing is written before Apply")
        #expect(try store.apply(draft) == [file])
        #expect(store.read(file) == """
        tests = true

        [[mark]]
        name = "Login check"
        kind = "auth"
        symbols = ["require_login"]

        [[require]]
        name = "Logins are checked"
        from = "request"
        to = "sql"
        through = "auth"

        """)
        draft.discard()
        #expect(draft.isEmpty && draft.ruleChanges.isEmpty)
    }

    @Test("A change is made to the file as it is at Apply: what was written by hand meanwhile is kept, comments and all")
    func rulesOverHandEdits() throws {
        let file = SettingsFile.projectFlow(folder: "/code/app")
        let opened = ArchRuleEdit.making(.addRequirement(checked), in: ArchRuleEdit.making(.addMark(login), in: ""))
        var draft = SettingsDraft()
        var to = checked
        to.to = "command"
        draft.make(.changeRequirement(was: checked, to: to), in: file)
        // Meanwhile, by hand: a comment, and another requirement above.
        let byHand = "# ours\n[[require]]\nname = \"No eval\"\nfrom = \"*\"\nto = \"eval\"\n\n" + opened
        #expect(draft.text(of: file, over: byHand) == byHand.replacingOccurrences(of: "to = \"sql\"", with: "to = \"command\""))
        // And one that took the requirement out leaves nothing to change.
        let without = ArchRuleEdit.making(.removeRequirement(checked), in: byHand)
        #expect(draft.text(of: file, over: without) == without)
        #expect(!draft.changesAnything { _ in without })
    }

    @Test("Changes to one entry are one change: an entry typed a field at a time is added as it ended up")
    func rulesJoined() {
        let file = SettingsFile.projectFlow(folder: "/code/app")
        var draft = SettingsDraft()
        let new = ArchRuleEdit.Mark(name: "New mark", kind: "auth", symbols: [])
        var named = new
        named.name = "Login check"
        draft.make(.addMark(new), in: file)
        draft.make(.changeMark(was: new, to: named), in: file)
        draft.make(.changeMark(was: named, to: login), in: file)
        #expect(draft.ruleChanges.map(\.change) == [.addMark(login)])
        // Added and taken out again: it was never there.
        draft.make(.removeMark(login), in: file)
        #expect(draft.isEmpty)

        var to = checked
        to.through = nil
        draft.make(.changeRequirement(was: checked, to: to), in: file)
        draft.make(.changeRequirement(was: to, to: checked), in: file)
        #expect(draft.isEmpty, "changed and changed back")
        draft.make(.changeRequirement(was: checked, to: to), in: file)
        draft.make(.removeRequirement(to), in: file)
        #expect(draft.ruleChanges.map(\.change) == [.removeRequirement(checked)])
        // A change in another folder's file is its own.
        draft.make(.addMark(login), in: .projectFlow(folder: "/code/lib"))
        draft.make(.changeMark(was: login, to: named), in: file)
        #expect(draft.ruleChanges.count == 3)
    }
}

@Suite("Giving a command a key")
struct KeyAssignmentTests {
    private let defaults = [
        Keymap.Default(command: "pane.split_right", key: "cmd+d"),
        Keymap.Default(command: "pane.split_down", key: "cmd+shift+d"),
        Keymap.Default(command: "file.open_folder", key: nil),
    ]
    private let titles = ["pane.split_right": "Split Right", "pane.split_down": "Split Down"]

    private func apply(_ changes: [(path: String, value: TOMLValue?)], to text: String) -> TOMLDocument {
        TOMLDocument.parse(changes.reduce(text) { TOMLEdit.set($1.path, to: $1.value, in: $0) })
    }

    @Test("Each command is listed in order with its title and the key it has, and whether the file says so")
    func rows() {
        let rows = KeyAssignment.rows(defaults: defaults, titles: titles, file: TOMLDocument.parse("file.open_folder = \"cmd+shift+o\""))
        #expect(rows.map(\.command) == ["pane.split_right", "pane.split_down", "file.open_folder"])
        #expect(rows.map(\.title) == ["Split Right", "Split Down", "file.open_folder"])
        #expect(rows.map { $0.key?.description } == ["cmd+d", "shift+cmd+d", "shift+cmd+o"])
        #expect(rows.map(\.changed) == [false, false, true])
    }

    @Test("A key another command has is said to be that command's")
    func holder() throws {
        let chord = try #require(KeyChord("cmd+d"))
        #expect(KeyAssignment.holder(of: chord, besides: "file.open_folder", defaults: defaults, file: nil) == "pane.split_right")
        #expect(KeyAssignment.holder(of: chord, besides: "pane.split_right", defaults: defaults, file: nil) == nil)
        #expect(KeyAssignment.holder(of: try #require(KeyChord("cmd+k")), besides: "file.open_folder", defaults: defaults, file: nil) == nil)
    }

    @Test("Giving a command a key another has by default takes it from that one, with nothing wrong in the file")
    func takesDefault() throws {
        let chord = try #require(KeyChord("cmd+d"))
        let file = apply(KeyAssignment.changes(giving: chord, to: "file.open_folder", defaults: defaults, file: nil), to: "")
        let keymap = Keymap(defaults: defaults, file: file)
        #expect(keymap.diagnostics.isEmpty)
        #expect(keymap.key(for: "file.open_folder") == chord)
        #expect(keymap.key(for: "pane.split_right") == nil)
    }

    @Test("Giving a command a key the file gave another leaves that one with none, since a file gives a key once")
    func takesFromFile() throws {
        let text = "[pane]\nsplit_down = \"cmd+k\" # mine\n"
        let chord = try #require(KeyChord("cmd+k"))
        let changes = KeyAssignment.changes(giving: chord, to: "file.open_folder", defaults: defaults, file: TOMLDocument.parse(text))
        let keymap = Keymap(defaults: defaults, file: apply(changes, to: text))
        #expect(keymap.diagnostics.isEmpty, "\(keymap.diagnostics)")
        #expect(keymap.key(for: "file.open_folder") == chord)
        #expect(keymap.key(for: "pane.split_down") == nil)
        #expect(keymap.key(for: "pane.split_right") == KeyChord("cmd+d"))
    }

    @Test("No key at all is written as an empty one")
    func none() {
        let file = apply(KeyAssignment.changes(giving: nil, to: "pane.split_right", defaults: defaults, file: nil), to: "")
        #expect(file["pane.split_right"] == .string(""))
        #expect(Keymap(defaults: defaults, file: file).key(for: "pane.split_right") == nil)
    }
}

@Suite("A key as it is pressed")
struct KeyPressTests {
    private func chord(_ code: UInt16, _ base: String, _ modifiers: String) -> KeyChord? {
        KeyChord(
            keyCode: code, base: base, control: modifiers.contains("^"), option: modifiers.contains("~"),
            shift: modifiers.contains("$"), command: modifiers.contains("@")
        )
    }

    @Test("A typed key is the chord of what it types with nothing held, and a named key the chord of its name")
    func chords() {
        #expect(chord(2, "d", "@") == KeyChord("cmd+d"))
        #expect(chord(2, "D", "@$") == KeyChord("cmd+shift+d"))
        #expect(chord(24, "=", "@$") == KeyChord("cmd+shift+="), "by the key, not by what shift makes of it")
        #expect(chord(5, "g", "^") == KeyChord("ctrl+g"))
        #expect(chord(123, "\u{F702}", "@~") == KeyChord("cmd+opt+left"))
        #expect(chord(36, "\r", "@$") == KeyChord("cmd+shift+return"))
        #expect(chord(101, "\u{F70C}", "") == KeyChord("f9"))
        #expect(chord(101, "\u{F70C}", "$") == KeyChord("shift+f9"))
        #expect(chord(49, " ", "^") == KeyChord("ctrl+space"))
    }

    @Test("A key typing needs is not a chord")
    func notChords() {
        #expect(chord(2, "d", "") == nil)
        #expect(chord(2, "d", "$") == nil)
        #expect(chord(2, "d", "~") == nil)
        #expect(chord(36, "\r", "") == nil)
        #expect(chord(0, "", "@") == nil)
    }

    @Test("A chord is shown the way a menu prints it")
    func symbols() {
        #expect(KeyChord("cmd+shift+d")?.symbols == "\u{21E7}\u{2318}D")
        #expect(KeyChord("ctrl+opt+shift+cmd+k")?.symbols == "\u{2303}\u{2325}\u{21E7}\u{2318}K")
        #expect(KeyChord("cmd+opt+left")?.symbols == "\u{2325}\u{2318}\u{2190}")
        #expect(KeyChord("shift+f9")?.symbols == "\u{21E7}F9")
        #expect(KeyChord("cmd+,")?.symbols == "\u{2318},")
    }
}
