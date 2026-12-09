import Foundation

/// Which key each command has: drift's defaults, with your keys file on
/// top.
///
/// The file names a command and gives it a key, as a dotted key or under
/// a table:
///
///     pane.split_right = "cmd+\\"
///
///     [selection]
///     select_next_occurrence = "cmd+d"
///
/// A key you give to a command is taken from the command that had it by
/// default. An empty key (`""`) leaves a command with none. A mistake is
/// reported with its line and changes nothing else.
///
/// A command a feature adds is named the same way, by its id
/// (`todo.add`). drift cannot know of it until the feature says it, so a
/// name of a feature's command's shape (two names joined by a dot) that
/// starts with none of drift's own is kept for whichever feature adds it.
public struct Keymap: Equatable, Sendable {
    /// A command and the key it has when the file says nothing about it.
    public struct Default: Equatable, Sendable {
        public var command: String
        /// A chord as `KeyChord` reads it, or nil for a command with no
        /// key of its own.
        public var key: String?

        public init(command: String, key: String?) {
            self.command = command
            self.key = key
        }
    }

    public struct Diagnostic: Equatable, Sendable {
        /// The line of the keys file; nil when it is not about a line
        /// (a mistake in drift's own defaults).
        public var line: Int?
        public var message: String
    }

    /// Every command that has a key, and the key.
    public private(set) var bindings: [String: KeyChord] = [:]
    /// In the order of their lines.
    public private(set) var diagnostics: [Diagnostic] = []

    public init(defaults: [Default], file: TOMLDocument?) {
        var defaultKeys: [String: KeyChord] = [:]
        for entry in defaults {
            guard let text = entry.key else { continue }
            if let chord = KeyChord(text) {
                defaultKeys[entry.command] = chord
            } else {
                diagnostics.append(Diagnostic(line: nil, message: "the default key for \(entry.command), \(text), is not a key drift can use"))
            }
        }
        let commands = Set(defaults.map(\.command))
        let groups = Set(commands.map { $0.prefix { $0 != "." } })

        // What the file asks for: a key, or none, for each command it names.
        var asked: [String: KeyChord?] = [:]
        var takenBy: [KeyChord: String] = [:]
        var problems: [Diagnostic] = (file?.diagnostics ?? []).map { Diagnostic(line: $0.line, message: $0.message) }
        for entry in file?.entries ?? [] {
            func problem(_ message: String) {
                problems.append(Diagnostic(line: entry.line, message: message))
            }
            guard commands.contains(entry.path) || Self.isFeatures(entry.path, besides: groups) else {
                problem("there is no command named \(entry.path)")
                continue
            }
            guard case let .string(text) = entry.value else {
                problem("the key for \(entry.path) goes in quotes, as in \"cmd+shift+d\"")
                continue
            }
            if text.isEmpty {
                asked[entry.path] = .some(nil)
                continue
            }
            guard let chord = KeyChord(text) else {
                problem("\(text) is not a key drift can use for \(entry.path): it needs cmd or ctrl, and one key")
                continue
            }
            if let other = takenBy[chord], other != entry.path {
                problem("\(chord) is already given to \(other) above; \(entry.path) keeps the key it had")
                continue
            }
            takenBy[chord] = entry.path
            asked[entry.path] = .some(chord)
        }
        diagnostics += problems.sorted { ($0.line ?? 0) < ($1.line ?? 0) }

        for command in commands {
            if let answer = asked[command] {
                bindings[command] = answer
            } else if let chord = defaultKeys[command], takenBy[chord] == nil {
                // Its default, unless the file gave that key away.
                bindings[command] = chord
            }
        }
        // Features' commands have what the file gave them, and nothing
        // by default.
        for (command, answer) in asked where !commands.contains(command) {
            bindings[command] = answer
        }
    }

    /// Whether `command` could be a feature's: a feature's name and a
    /// name of its own, each small letters, digits, `-` and `_` starting
    /// with a letter, where the first is not one of drift's `groups`.
    private static func isFeatures(_ command: String, besides groups: Set<Substring>) -> Bool {
        let parts = command.split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count == 2, !groups.contains(parts[0]) else { return false }
        return parts.allSatisfy { part in
            guard let first = part.unicodeScalars.first, ("a"..."z").contains(first) else { return false }
            return part.unicodeScalars.allSatisfy { ("a"..."z").contains($0) || ("0"..."9").contains($0) || $0 == "-" || $0 == "_" }
        }
    }

    /// The key for `command`, if it has one.
    public func key(for command: String) -> KeyChord? {
        bindings[command]
    }
}

/// Where what a person has set is: in drift's settings database when
/// there is one (`database`), and otherwise in the files of drift's
/// settings folder. The folder is where those files are taken in from
/// when there is a database (`KeptSettings`).
public struct DriftConfigLocation: Equatable, Sendable {
    /// Names the folder outright, for tests and for trying a config out.
    public static let overrideVariable = "DRIFT_CONFIG_DIR"

    public var directory: URL
    /// The settings database the settings are kept in, if they are.
    public var database: (any SettingsDatabase)?
    /// The keys file: which key each command has.
    public var keys: URL { directory.appendingPathComponent("keys.toml") }

    public init(directory: URL, database: (any SettingsDatabase)? = nil) {
        self.directory = directory
        self.database = database
    }

    public static func == (one: Self, other: Self) -> Bool {
        one.directory == other.directory && one.database === other.database
    }

    /// The text of `file`, which is `config.toml`, `keys.toml` or
    /// `theme.toml`: from the database when there is one, written out
    /// as the file would be; otherwise the file's, if it can be read.
    func text(of file: SettingsFile) -> String? {
        if let database, KeptSettings.holds(file) { return KeptSettings.text(of: file, in: database) }
        guard let data = try? Data(contentsOf: file.url(in: self)) else { return nil }
        return String(data: data, encoding: .utf8)
    }

    /// Where a problem of `file` is, to be said: the file and its line,
    /// or with a database, the part of the settings it is in.
    public func place(of file: SettingsFile, line: Int?) -> String {
        if database != nil, KeptSettings.holds(file) {
            return file.url(in: self).deletingPathExtension().lastPathComponent
        }
        return file.url(in: self).path + (line.map { ":\($0)" } ?? "")
    }

    /// `$DRIFT_CONFIG_DIR`, else `$XDG_CONFIG_HOME/drift` when that is an
    /// absolute path, else `~/.config/drift`: beside Ghostty's.
    public static func locate(
        environment: [String: String] = ProcessInfo.processInfo.environment,
        homeDirectory: URL = FileManager.default.homeDirectoryForCurrentUser
    ) -> DriftConfigLocation {
        if let override = environment[overrideVariable], !override.isEmpty {
            return DriftConfigLocation(directory: URL(fileURLWithPath: override, isDirectory: true))
        }
        let base: URL = if let xdg = environment["XDG_CONFIG_HOME"], xdg.hasPrefix("/") {
            URL(fileURLWithPath: xdg, isDirectory: true)
        } else {
            homeDirectory.appendingPathComponent(".config", isDirectory: true)
        }
        return DriftConfigLocation(directory: base.appendingPathComponent("drift", isDirectory: true))
    }

    /// The keys file, read: from the database when there is one. Nil
    /// if there is no file or it cannot be read as text.
    public func readKeys() -> TOMLDocument? {
        text(of: .keys).map(TOMLDocument.parse)
    }
}
