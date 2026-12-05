import Foundation
import Testing
@testable import DriftCore

/// A key and the modifiers held with it, written the way Ghostty writes
/// one: `cmd+shift+d`.
@Suite("KeyChord")
struct KeyChordTests {
    @Test("Reads modifiers and a key, in any order and case", arguments: [
        ("cmd+d", "cmd+d"),
        ("CMD+SHIFT+D", "shift+cmd+d"),
        ("shift+cmd+d", "shift+cmd+d"),
        ("command+option+left", "opt+cmd+left"),
        ("super+alt+Left", "opt+cmd+left"),
        ("ctrl+g", "ctrl+g"),
        ("control+shift+up", "ctrl+shift+up"),
        ("cmd+ctrl+=", "ctrl+cmd+="),
        ("cmd+shift+return", "shift+cmd+return"),
        ("cmd+enter", "cmd+return"),
        ("cmd+esc", "cmd+escape"),
        ("cmd+backspace", "cmd+delete"),
        ("cmd+forward_delete", "cmd+forward_delete"),
        ("cmd+page_up", "cmd+page_up"),
        ("cmd+space", "cmd+space"),
        ("cmd+tab", "cmd+tab"),
        ("cmd+1", "cmd+1"),
        ("cmd+,", "cmd+,"),
        ("cmd+[", "cmd+["),
        ("cmd+\\", "cmd+\\"),
        ("cmd+plus", "cmd++"),
        ("cmd++", "cmd++"),
        ("f5", "f5"),
        ("shift+f12", "shift+f12"),
        (" cmd + d ", "cmd+d"),
    ])
    func reads(text: String, canonical: String) throws {
        let chord = try #require(KeyChord(text))
        #expect(chord.description == canonical)
        #expect(KeyChord(canonical) == chord, "what it prints, it reads back")
    }

    @Test("The parts are what was written")
    func parts() throws {
        let chord = try #require(KeyChord("ctrl+shift+up"))
        #expect(chord.modifiers == [.control, .shift])
        #expect(chord.key == .named(.up))
        let letter = try #require(KeyChord("cmd+D"))
        #expect(letter.key == .character("d"))
        #expect(letter.modifiers == [.command])
    }

    // A chord becomes a menu shortcut. One with neither Command nor
    // Control would take a key you type with.
    @Test("Refuses what is not a chord, and what would take a typing key", arguments: [
        "", "+", "cmd", "cmd+", "cmd+shift", "d", "shift+d", "opt+e", "cmd+dd", "cmd+nosuchkey",
        "hyper+d", "cmd+d+e", "cmd+cmd+d", "cmd++d", "left", "shift+left", "return", "cmd+f99",
    ])
    func refuses(text: String) {
        #expect(KeyChord(text) == nil)
    }
}

/// Which key each command has: drift's defaults, with a keys file on top.
@Suite("Keymap")
struct KeymapTests {
    private let defaults: [Keymap.Default] = [
        Keymap.Default(command: "file.save", key: "cmd+s"),
        Keymap.Default(command: "pane.split_right", key: "cmd+d"),
        Keymap.Default(command: "pane.split_down", key: "cmd+shift+d"),
        Keymap.Default(command: "selection.select_next_occurrence", key: "cmd+opt+e"),
        Keymap.Default(command: "file.revert", key: nil),
    ]

    private func keymap(_ file: String) -> Keymap {
        Keymap(defaults: defaults, file: TOMLDocument.parse(file))
    }

    private func key(_ keymap: Keymap, _ command: String) -> String? {
        keymap.key(for: command)?.description
    }

    @Test("With no file, every command has its default key")
    func defaultsOnly() {
        let keymap = Keymap(defaults: defaults, file: nil)
        #expect(key(keymap, "file.save") == "cmd+s")
        #expect(key(keymap, "pane.split_right") == "cmd+d")
        #expect(key(keymap, "file.revert") == nil)
        #expect(key(keymap, "no.such.command") == nil)
        #expect(keymap.diagnostics.isEmpty)
    }

    @Test("The file gives a command a key, as a dotted key or under a table")
    func overrides() {
        let keymap = keymap("""
        file.revert = "cmd+shift+r"

        [pane]
        split_right = "cmd+\\\\"
        """)
        #expect(key(keymap, "file.revert") == "shift+cmd+r")
        #expect(key(keymap, "pane.split_right") == "cmd+\\")
        #expect(key(keymap, "pane.split_down") == "shift+cmd+d", "untouched")
        #expect(keymap.diagnostics.isEmpty)
    }

    @Test("A key given to one command is taken from the command that had it")
    func takesAKey() {
        let keymap = keymap(#"selection.select_next_occurrence = "cmd+d""#)
        #expect(key(keymap, "selection.select_next_occurrence") == "cmd+d")
        #expect(key(keymap, "pane.split_right") == nil)
        #expect(keymap.diagnostics.isEmpty, "that is what was asked for")
    }

    @Test("Two commands can swap keys")
    func swap() {
        let keymap = keymap("""
        pane.split_right = "cmd+shift+d"
        pane.split_down = "cmd+d"
        """)
        #expect(key(keymap, "pane.split_right") == "shift+cmd+d")
        #expect(key(keymap, "pane.split_down") == "cmd+d")
        #expect(keymap.diagnostics.isEmpty)
    }

    @Test("An empty key leaves a command with none")
    func unbind() {
        let keymap = keymap(#"pane.split_right = """#)
        #expect(key(keymap, "pane.split_right") == nil)
        #expect(keymap.diagnostics.isEmpty)
    }

    @Test("Mistakes are reported with their line and leave the default")
    func mistakes() throws {
        let keymap = keymap("""
        no.such.command = "cmd+k"
        file.save = "shift+s"
        pane.split_right = 4
        pane.split_down = ["cmd+d"]
        this line is not toml
        """)
        #expect(key(keymap, "file.save") == "cmd+s")
        #expect(key(keymap, "pane.split_right") == "cmd+d")
        #expect(key(keymap, "pane.split_down") == "shift+cmd+d")
        #expect(keymap.diagnostics.map(\.line) == [1, 2, 3, 4, 5])
        try #require(keymap.diagnostics.count == 5)
        #expect(keymap.diagnostics[0].message.contains("no.such.command"))
        #expect(keymap.diagnostics[1].message.contains("shift+s"))
    }

    @Test("A feature's command is given a key by its id, though no feature has said it yet; a name that is drift's is still a mistake")
    func featureCommands() throws {
        let keymap = keymap("""
        todo.add = "ctrl+t"
        file.sav = "cmd+k"

        [notes]
        new-note = "cmd+s"
        """)
        #expect(key(keymap, "todo.add") == "ctrl+t")
        #expect(key(keymap, "notes.new-note") == "cmd+s")
        #expect(key(keymap, "file.save") == nil, "the key was given to the feature's command")
        #expect(keymap.bindings["todo.add"]?.description == "ctrl+t")
        // file is drift's: file.sav is a mistake, not a feature's.
        try #require(keymap.diagnostics.count == 1)
        #expect(keymap.diagnostics[0].line == 2)
        #expect(keymap.diagnostics[0].message.contains("file.sav"))
    }

    @Test("The same key for two commands goes to the first, and the second says so")
    func conflict() {
        let keymap = keymap("""
        file.revert = "cmd+k"
        pane.split_down = "cmd+k"
        """)
        #expect(key(keymap, "file.revert") == "cmd+k")
        #expect(key(keymap, "pane.split_down") == "shift+cmd+d", "it keeps the key it had")
        #expect(keymap.diagnostics.map(\.line) == [2])
    }

    @Test("Every command and its key, for a menu to be built from")
    func bindings() {
        let keymap = keymap(#"pane.split_right = """#)
        #expect(keymap.bindings.keys.sorted() == [
            "file.save", "pane.split_down", "selection.select_next_occurrence",
        ])
    }

    @Test("A default that is not a chord is a mistake in drift, and is reported")
    func badDefault() throws {
        let keymap = Keymap(defaults: [Keymap.Default(command: "file.save", key: "shift+s")], file: nil)
        #expect(key(keymap, "file.save") == nil)
        try #require(keymap.diagnostics.count == 1)
        #expect(keymap.diagnostics[0].line == nil)
    }
}

/// Where drift's own config files are.
@Suite("DriftConfigLocation")
struct DriftConfigLocationTests {
    private let home = URL(fileURLWithPath: "/Users/me", isDirectory: true)

    @Test("~/.config/drift by default")
    func standard() {
        let location = DriftConfigLocation.locate(environment: [:], homeDirectory: home)
        #expect(location.directory.path == "/Users/me/.config/drift")
        #expect(location.keys.path == "/Users/me/.config/drift/keys.toml")
    }

    @Test("XDG_CONFIG_HOME moves it, as it moves Ghostty's")
    func xdg() {
        let location = DriftConfigLocation.locate(environment: ["XDG_CONFIG_HOME": "/Users/me/dotfiles"], homeDirectory: home)
        #expect(location.directory.path == "/Users/me/dotfiles/drift")
        // Not a relative one, which the XDG rules say to ignore.
        let relative = DriftConfigLocation.locate(environment: ["XDG_CONFIG_HOME": "dotfiles"], homeDirectory: home)
        #expect(relative.directory.path == "/Users/me/.config/drift")
    }

    @Test("DRIFT_CONFIG_DIR names the folder outright")
    func override() {
        let location = DriftConfigLocation.locate(
            environment: ["DRIFT_CONFIG_DIR": "/tmp/drift-config", "XDG_CONFIG_HOME": "/elsewhere"], homeDirectory: home
        )
        #expect(location.directory.path == "/tmp/drift-config")
        #expect(location.keys.path == "/tmp/drift-config/keys.toml")
    }

    @Test("Reading a keys file that is not there is no file, not an error")
    func missingFile() {
        let location = DriftConfigLocation.locate(
            environment: ["DRIFT_CONFIG_DIR": "/nonexistent/drift-\(UUID().uuidString)"], homeDirectory: home
        )
        #expect(location.readKeys() == nil)
    }

    @Test("Reading a keys file that is there parses it")
    func readsFile() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("drift-config-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }
        try Data("pane.split_right = \"cmd+k\"\n".utf8).write(to: directory.appendingPathComponent("keys.toml"))
        let location = DriftConfigLocation.locate(environment: ["DRIFT_CONFIG_DIR": directory.path], homeDirectory: home)
        #expect(location.readKeys()?["pane.split_right"] == .string("cmd+k"))
    }
}
