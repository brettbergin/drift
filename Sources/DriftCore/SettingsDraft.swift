import Foundation

/// What the Settings window changes: drift's own settings, kept in the
/// settings database when there is one (`KeptSettings`) and otherwise
/// in files of their own, and a folder's own files.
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

    /// A change to a folder's architecture rules, which are entries
    /// of a list and not values with names.
    public struct RuleChange: Equatable, Sendable {
        public var file: SettingsFile
        public var change: ArchRuleEdit.Change
    }

    /// In the order they were made; one for each value changed.
    public private(set) var changes: [Change] = []
    /// In the order they were made, after the values.
    public private(set) var ruleChanges: [RuleChange] = []

    public init() {}

    /// Whether nothing has been changed.
    public var isEmpty: Bool { changes.isEmpty && ruleChanges.isEmpty }

    /// Makes `change` to the architecture rules of `file`. A change to
    /// the entry the change before it left is one change with it: an
    /// entry typed in a letter at a time is added once, as it ended up,
    /// and one added and taken out again was never there.
    public mutating func make(_ change: ArchRuleEdit.Change, in file: SettingsFile) {
        guard let last = ruleChanges.last, last.file == file else {
            if !Self.changesNothing(change) { ruleChanges.append(RuleChange(file: file, change: change)) }
            return
        }
        let joined: ArchRuleEdit.Change?? = switch (last.change, change) {
        case let (.addMark(added), .changeMark(was, to)) where added == was: .addMark(to)
        case let (.addMark(added), .removeMark(gone)) where added == gone: .some(nil)
        case let (.changeMark(first, between), .changeMark(was, to)) where between == was: .changeMark(was: first, to: to)
        case let (.changeMark(first, between), .removeMark(gone)) where between == gone: .removeMark(first)
        case let (.addRequirement(added), .changeRequirement(was, to)) where added == was: .addRequirement(to)
        case let (.addRequirement(added), .removeRequirement(gone)) where added == gone: .some(nil)
        case let (.changeRequirement(first, between), .changeRequirement(was, to)) where between == was:
            .changeRequirement(was: first, to: to)
        case let (.changeRequirement(first, between), .removeRequirement(gone)) where between == gone: .removeRequirement(first)
        default: nil
        }
        guard let joined else {
            if !Self.changesNothing(change) { ruleChanges.append(RuleChange(file: file, change: change)) }
            return
        }
        ruleChanges.removeLast()
        if let joined, !Self.changesNothing(joined) { ruleChanges.append(RuleChange(file: file, change: joined)) }
    }

    private static func changesNothing(_ change: ArchRuleEdit.Change) -> Bool {
        switch change {
        case let .changeMark(was, to): was == to
        case let .changeRequirement(was, to): was == to
        default: false
        }
    }

    /// Sets `path` of `file` to `value`, or takes it out. A later
    /// change to the same value takes the place of an earlier one.
    public mutating func set(_ path: String, to value: TOMLValue?, in file: SettingsFile) {
        changes.removeAll { $0.file == file && $0.path == path }
        changes.append(Change(file: file, path: path, value: value))
    }

    /// Forgets every change.
    public mutating func discard() {
        changes = []
        ruleChanges = []
    }

    /// The files with a change waiting.
    public var files: [SettingsFile] {
        var seen: [SettingsFile] = []
        for file in changes.map(\.file) + ruleChanges.map(\.file) where !seen.contains(file) { seen.append(file) }
        return seen
    }

    /// `disk`, the text of `file` as it is now, with the changes made.
    public func text(of file: SettingsFile, over disk: String) -> String {
        let set = changes.filter { $0.file == file }.reduce(disk) { TOMLEdit.set($1.path, to: $1.value, in: $0) }
        return ruleChanges.filter { $0.file == file }.reduce(set) { ArchRuleEdit.making($1.change, in: $0) }
    }

    /// Whether applying would change any file, given how to read one.
    public func changesAnything(read: (SettingsFile) -> String) -> Bool {
        files.contains { file in
            let disk = read(file)
            return text(of: file, over: disk) != disk
        }
    }
}

/// Reads and writes what a draft changes: in drift's settings database
/// when the location has one, and otherwise in the files of the
/// settings folder. A folder's own files are files either way.
public struct SettingsStore: Sendable {
    public var location: DriftConfigLocation

    public init(location: DriftConfigLocation) {
        self.location = location
    }

    /// Whether the settings are kept in a database.
    public var isKept: Bool { location.database != nil }

    /// The text of `file`: nothing if there is no such file. One kept in
    /// the database is written out as the file would be.
    public func read(_ file: SettingsFile) -> String {
        location.text(of: file) ?? ""
    }

    /// The file as it would be with `draft` applied, read.
    public func document(_ file: SettingsFile, with draft: SettingsDraft) -> TOMLDocument {
        TOMLDocument.parse(draft.text(of: file, over: read(file)))
    }

    /// Makes every change of `draft`: to the database, a value at a
    /// time, or to its file, written whole and at once. A file that
    /// would be the same is not written, and one that would be empty and
    /// is not there is not made. Returns the files changed.
    @discardableResult
    public func apply(_ draft: SettingsDraft) throws -> [SettingsFile] {
        var written: [SettingsFile] = []
        for file in draft.files {
            let disk = read(file)
            let text = draft.text(of: file, over: disk)
            guard text != disk else { continue }
            if let database = location.database, KeptSettings.holds(file) {
                for change in draft.changes where change.file == file {
                    try KeptSettings.change(change.path, to: change.value, in: file, database: database)
                }
                written.append(file)
                continue
            }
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
