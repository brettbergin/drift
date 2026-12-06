import Foundation

/// The files the Settings window changes.
public enum SettingsFile: Hashable, Sendable {
    /// config.toml: drift's settings.
    case config
    /// theme.toml: the colors of syntax roles.
    case theme
    /// keys.toml: which key each command has.
    case keys
    /// A folder's own `.drift/servers.toml`: what its language servers
    /// are told.
    case projectServers(folder: String)
    /// A folder's own `.drift/flow.toml`: its flow rules.
    case projectFlow(folder: String)

    /// Where the file is.
    public func url(in location: DriftConfigLocation) -> URL {
        switch self {
        case .config: location.config
        case .theme: location.theme
        case .keys: location.keys
        case let .projectServers(folder): URL(fileURLWithPath: folder, isDirectory: true).appendingPathComponent(".drift/servers.toml")
        case let .projectFlow(folder): URL(fileURLWithPath: folder, isDirectory: true).appendingPathComponent(".drift/flow.toml")
        }
    }
}

/// What has been changed in the Settings window and not yet applied.
///
/// Nothing reaches a file until Apply. Until then a change is kept here,
/// as the value a setting is to have, and the window shows each file as
/// it would be with the changes made (`text`). Apply makes them to the
/// files as they are at that moment, so a file edited by hand while the
/// window was open keeps that edit too.
public struct SettingsDraft: Equatable, Sendable {
    public struct Change: Equatable, Sendable {
        public var file: SettingsFile
        /// The value's whole name in its file: `editor.soft_wrap`.
        public var path: String
        /// What it is to be; nil takes it out of the file, which leaves
        /// the setting at its standard value.
        public var value: TOMLValue?
    }

    /// In the order they were made; one for each value changed.
    public private(set) var changes: [Change] = []

    public init() {}

    /// Sets `path` of `file` to `value`, or takes it out. A later
    /// change to the same value takes the place of an earlier one.
    public mutating func set(_ path: String, to value: TOMLValue?, in file: SettingsFile) {
        changes.removeAll { $0.file == file && $0.path == path }
        changes.append(Change(file: file, path: path, value: value))
    }

    /// Forgets every change.
    public mutating func discard() {
        changes = []
    }

    /// The files with a change waiting.
    public var files: [SettingsFile] {
        var seen: [SettingsFile] = []
        for change in changes where !seen.contains(change.file) { seen.append(change.file) }
        return seen
    }

    /// `disk`, the text of `file` as it is now, with the changes made.
    public func text(of file: SettingsFile, over disk: String) -> String {
        changes.filter { $0.file == file }.reduce(disk) { TOMLEdit.set($1.path, to: $1.value, in: $0) }
    }

    /// Whether applying would change any file, given how to read one.
    public func changesAnything(read: (SettingsFile) -> String) -> Bool {
        files.contains { file in
            let disk = read(file)
            return text(of: file, over: disk) != disk
        }
    }
}

/// Reads and writes the files of a draft.
public struct SettingsStore: Sendable {
    public var location: DriftConfigLocation

    public init(location: DriftConfigLocation) {
        self.location = location
    }

    /// The text of `file`; nothing if there is no such file.
    public func read(_ file: SettingsFile) -> String {
        guard let data = try? Data(contentsOf: file.url(in: location)) else { return "" }
        return String(data: data, encoding: .utf8) ?? ""
    }

    /// The file as it would be with `draft` applied, read.
    public func document(_ file: SettingsFile, with draft: SettingsDraft) -> TOMLDocument {
        TOMLDocument.parse(draft.text(of: file, over: read(file)))
    }

    /// Makes every change of `draft` to its file, each file written
    /// whole and at once. A file that would be the same is not written,
    /// and one that would be empty and is not there is not made.
    /// Returns the files written.
    @discardableResult
    public func apply(_ draft: SettingsDraft) throws -> [SettingsFile] {
        var written: [SettingsFile] = []
        for file in draft.files {
            let disk = read(file)
            let text = draft.text(of: file, over: disk)
            guard text != disk else { continue }
            let url = file.url(in: location)
            try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data(text.utf8).write(to: url, options: .atomic)
            written.append(file)
        }
        return written
    }
}

/// Giving a command a key from the Settings window.
public enum KeyAssignment {
    /// A command as the list of keys shows it.
    public struct Row: Equatable, Sendable {
        public var command: String
        public var title: String
        /// The key it has now, if any.
        public var key: KeyChord?
        /// Whether the keys file says something of it.
        public var changed: Bool
    }

    /// Every command of `defaults` in order, with its title from
    /// `titles` and the key `file` leaves it with.
    public static func rows(defaults: [Keymap.Default], titles: [String: String], file: TOMLDocument?) -> [Row] {
        let keymap = Keymap(defaults: defaults, file: file)
        let named = Set((file?.entries ?? []).map(\.path))
        return defaults.map { entry in
            Row(
                command: entry.command, title: titles[entry.command] ?? entry.command, key: keymap.key(for: entry.command),
                changed: named.contains(entry.command)
            )
        }
    }

    /// The command that has `chord` now and is not `command`, if one
    /// does: the one that would lose it.
    public static func holder(of chord: KeyChord, besides command: String, defaults: [Keymap.Default], file: TOMLDocument?) -> String? {
        Keymap(defaults: defaults, file: file).bindings.first { $0.value == chord && $0.key != command }?.key
    }

    /// What to write in the keys file so that `command` has `chord`
    /// (nil is no key at all): its own line, and for a command the
    /// file had given that key, a line that leaves it with none, since
    /// the file may give a key once.
    public static func changes(
        giving chord: KeyChord?, to command: String, defaults: [Keymap.Default], file: TOMLDocument?
    ) -> [(path: String, value: TOMLValue?)] {
        var changes: [(path: String, value: TOMLValue?)] = []
        if let chord {
            for entry in file?.entries ?? [] where entry.path != command {
                if case let .string(text) = entry.value, KeyChord(text) == chord {
                    changes.append((entry.path, .string("")))
                }
            }
        }
        changes.append((command, .string(chord?.description ?? "")))
        return changes
    }
}
