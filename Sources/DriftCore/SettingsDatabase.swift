import Foundation

/// What a person has set, kept in drift's settings database
/// (`config.open` in docs/commands.md) and not in files of its own.
///
/// The rest of the shell reads settings as the text of `config.toml`,
/// `theme.toml` and `keys.toml` (`Settings`, `ThemeOverrides`,
/// `Keymap`). With a database there are no such files: `text(of:in:)`
/// writes out what the database holds as that text, and
/// `change(_:to:in:database:)` makes one change of a draft to the
/// database. Only what the person set is here; what drift comes with is
/// `Settings`' own and the commands' own keys, which the engine's seed
/// is held to (`SettingsDatabaseTests`).
///
/// A folder's own files (`.drift/servers.toml`, `.drift/flow.toml`) are
/// the repository's and stay files.
///
/// This is drift for Linux's `kept.rs`, in Swift.
public protocol SettingsDatabase: AnyObject, Sendable {
    /// What the person set of `kind`, by name, in order of name.
    func entries(_ kind: String) -> [(name: String, value: JSONValue)]

    /// Makes `value` the person's entry `name` of `kind`.
    func set(_ kind: String, _ name: String, to value: JSONValue) throws

    /// Takes the person's entry `name` of `kind` away.
    func reset(_ kind: String, _ name: String) throws
}

/// Reading and changing the files that are kept in a settings database.
public enum KeptSettings {
    /// The kinds `file` is kept as, each with what its names are under
    /// in the file: a role's color is `syntax.<role>` in `theme.toml`.
    static func kinds(of file: SettingsFile) -> [(kind: String, under: String)] {
        switch file {
        case .config: [("setting", ""), ("server", "servers."), ("feature", "features.")]
        case .theme: [("syntax_color", "syntax."), ("italic", "italic.")]
        case .keys: [("key", "")]
        case .projectServers, .projectFlow: []
        }
    }

    /// Whether `file` is kept in the database and not as a file.
    public static func holds(_ file: SettingsFile) -> Bool {
        !kinds(of: file).isEmpty
    }

    /// `json` as a value a settings file can hold: not a table, and not
    /// nothing. A whole number is a whole number of the file; the
    /// settings that take a number take either.
    public static func toml(_ json: JSONValue) -> TOMLValue? {
        switch json {
        case let .string(text): return .string(text)
        case let .bool(flag): return .boolean(flag)
        case let .number(number):
            if number == number.rounded(), let whole = Int64(exactly: number) { return .integer(whole) }
            return .float(number)
        case let .array(values):
            let read = values.compactMap(toml)
            return read.count == values.count ? .array(read) : nil
        case .null, .object: return nil
        }
    }

    /// `value` as the database keeps it.
    public static func json(_ value: TOMLValue) -> JSONValue {
        switch value {
        case let .string(text): .string(text)
        case let .integer(number): .number(Double(number))
        case let .float(number): .number(number)
        case let .boolean(flag): .bool(flag)
        case let .array(values): .array(values.map(json))
        }
    }

    /// Each value under `json` that is not a table, by its dotted path.
    private static func leaves(_ prefix: String, _ json: JSONValue, into: inout [(String, TOMLValue)]) {
        if case let .object(table) = json {
            for key in table.keys.sorted() {
                leaves(prefix.isEmpty ? key : "\(prefix).\(key)", table[key] ?? .null, into: &into)
            }
        } else if let value = toml(json) {
            into.append((prefix, value))
        }
    }

    private static func written(_ values: [(String, TOMLValue)]) -> String {
        values.reduce("") { TOMLEdit.set($1.0, to: $1.1, in: $0) }
    }

    /// What `database` holds of `file`, written as the file would be.
    public static func text(of file: SettingsFile, in database: any SettingsDatabase) -> String {
        var values: [(String, TOMLValue)] = []
        for (kind, under) in kinds(of: file) {
            for entry in database.entries(kind) {
                leaves(under + entry.name, entry.value, into: &values)
            }
        }
        return written(values)
    }

    /// A theme of the person's, as its file would say it.
    public static func themeText(_ colors: JSONValue) -> String {
        var values: [(String, TOMLValue)] = []
        leaves("", colors, into: &values)
        return written(values)
    }

    /// Sets what is at `path` inside the table `json` to `value`, or
    /// takes it out, and with it each table that is left empty.
    private static func setInside(_ json: inout JSONValue, _ path: ArraySlice<String>, _ value: TOMLValue?) {
        guard let first = path.first else { return }
        var table: [String: JSONValue] = if case let .object(table) = json { table } else { [:] }
        let rest = path.dropFirst()
        if rest.isEmpty {
            table[first] = value.map(Self.json)
        } else if value != nil || table[first] != nil {
            var inner = table[first] ?? .object([:])
            setInside(&inner, rest, value)
            if case let .object(left) = inner, left.isEmpty { table[first] = nil } else { table[first] = inner }
        }
        json = .object(table)
    }

    /// Makes one change to `database`: `path` of `file` is to be
    /// `value`, or with nil is no longer the person's.
    public static func change(
        _ path: String, to value: TOMLValue?, in file: SettingsFile, database: any SettingsDatabase
    ) throws {
        func one(_ kind: String, _ name: String) throws {
            if let value {
                try database.set(kind, name, to: json(value))
            } else {
                try database.reset(kind, name)
            }
        }
        switch file {
        case .keys:
            try one("key", path)
        case .theme:
            if path.hasPrefix("syntax.") {
                try one("syntax_color", String(path.dropFirst("syntax.".count)))
            } else if path.hasPrefix("italic.") {
                try one("italic", String(path.dropFirst("italic.".count)))
            }
        case .config:
            if path.hasPrefix("features.") {
                try one("feature", String(path.dropFirst("features.".count)))
                return
            }
            guard path.hasPrefix("servers.") else {
                try one("setting", path)
                return
            }
            // One value inside a server's table: the table is kept whole.
            let parts = path.dropFirst("servers.".count).split(separator: ".", omittingEmptySubsequences: false).map(String.init)
            guard let name = parts.first, parts.count > 1 else { return }
            var table = database.entries("server").first { $0.name == name }?.value ?? .object([:])
            setInside(&table, parts.dropFirst(), value)
            if case let .object(left) = table, left.isEmpty {
                try database.reset("server", name)
            } else {
                try database.set("server", name, to: table)
            }
        case .projectServers, .projectFlow:
            break
        }
    }

    /// What the commands of `defaults` come with, as `config.seed`
    /// takes it for kind `key`: each command's default key as keys.toml
    /// writes a key, and "" for one with none.
    public static func keyEntries(_ defaults: [Keymap.Default]) -> [String: JSONValue] {
        var entries: [String: JSONValue] = [:]
        for entry in defaults {
            let key = entry.key.map { KeyChord($0)?.description ?? $0 } ?? ""
            entries[entry.command] = .string(key)
        }
        return entries
    }

    /// Whether a file drift read before there was a database, or a
    /// theme's file, is in `folder`, waiting to be taken in.
    public static func filesWaiting(in folder: URL) -> Bool {
        let manager = FileManager.default
        for name in ["config.toml", "keys.toml", "theme.toml"]
            where manager.fileExists(atPath: folder.appendingPathComponent(name).path) {
            return true
        }
        let themes = (try? manager.contentsOfDirectory(atPath: folder.appendingPathComponent("themes").path)) ?? []
        return themes.contains { $0.hasSuffix(".toml") }
    }
}

/// A settings database for tests and for nothing else: in memory.
public final class InMemorySettingsDatabase: SettingsDatabase, @unchecked Sendable {
    private let lock = NSLock()
    private var held: [String: [String: JSONValue]] = [:]

    public init() {}

    public func entries(_ kind: String) -> [(name: String, value: JSONValue)] {
        lock.withLock {
            (held[kind] ?? [:]).sorted { $0.key < $1.key }.map { (name: $0.key, value: $0.value) }
        }
    }

    public func set(_ kind: String, _ name: String, to value: JSONValue) throws {
        lock.withLock { held[kind, default: [:]][name] = value }
    }

    public func reset(_ kind: String, _ name: String) throws {
        lock.withLock { _ = held[kind]?.removeValue(forKey: name) }
    }
}

/// The settings database, through an engine's `config.*` commands.
///
/// Used from the thread its session is used from (the main thread), as
/// the session is.
public final class EngineSettingsDatabase: SettingsDatabase, @unchecked Sendable {
    public let session: EngineSession
    /// Where the database is, as the engine said when it opened it.
    public let path: String

    private struct Open: Encodable {
        var path: String?
    }

    private struct Opened: Decodable {
        var path: String
        var revision: Int64
    }

    /// Opens the database at `path` for `session`; nil is where drift
    /// keeps it (`~/Library/Application Support/drift/drift.sqlite`).
    public init(session: EngineSession, path: String?) throws {
        self.session = session
        let opened = try session.run(.configOpen, Open(path: path), as: Opened.self)
        self.path = opened.path
        revision = opened.revision
    }

    /// Where a drift whose settings folder is `location` keeps its
    /// database: in that folder when `DRIFT_CONFIG_DIR` names it
    /// outright, so that a drift given a folder of its own (a test, a
    /// smoke run) keeps everything there; and otherwise (nil) where
    /// drift keeps it.
    public static func path(
        for location: DriftConfigLocation, environment: [String: String] = ProcessInfo.processInfo.environment
    ) -> String? {
        guard let named = environment[DriftConfigLocation.overrideVariable], !named.isEmpty else { return nil }
        return location.directory.appendingPathComponent("drift.sqlite").path
    }

    private struct Kind: Encodable {
        var kind: String
    }

    private struct Listed: Decodable {
        struct Entry: Decodable {
            var name: String
            var value: JSONValue?
            var origin: String?
        }

        var entries: [Entry]
    }

    public func entries(_ kind: String) -> [(name: String, value: JSONValue)] {
        guard let listed = try? session.run(.configList, Kind(kind: kind), as: Listed.self) else { return [] }
        return listed.entries.compactMap { entry in
            guard entry.origin == "user", let value = entry.value, value != .null else { return nil }
            return (name: entry.name, value: value)
        }
    }

    private struct Assign: Encodable {
        var kind: String
        var name: String
        var value: JSONValue
    }

    private struct Named: Encodable {
        var kind: String
        var name: String
    }

    public func set(_ kind: String, _ name: String, to value: JSONValue) throws {
        let _: JSONValue = try session.run(.configSet, Assign(kind: kind, name: name, value: value))
    }

    public func reset(_ kind: String, _ name: String) throws {
        let _: JSONValue = try session.run(.configReset, Named(kind: kind, name: name))
    }

    private struct Seed: Encodable {
        var kind: String
        var entries: [String: JSONValue]
    }

    /// Keeps what the commands of `defaults` come with beside the
    /// person's keys, as drift's (`config.seed`): a key the person sets
    /// to its command's default is then drift's again, and not kept as
    /// theirs. Reading keys is unchanged: only the person's are read.
    public func seedKeys(_ defaults: [Keymap.Default]) throws {
        let _: JSONValue = try session.run(.configSeed, Seed(kind: "key", entries: KeptSettings.keyEntries(defaults)))
    }

    /// A file that could not be taken in, and why.
    public struct ImportProblem: Equatable, Sendable, Decodable {
        public var file: String
        public var message: String
    }

    private struct Import: Encodable {
        var folder: String
    }

    private struct Imported: Decodable {
        var files: [String]
        var problems: [ImportProblem]
    }

    /// Takes the files drift read before (`config.toml`, `keys.toml`,
    /// `theme.toml`, `themes/`) that are in `folder` into the database,
    /// and renames each `<name>.imported`. Says the files taken in and
    /// what could not be.
    public func importFiles(from folder: URL) throws -> (files: [String], problems: [ImportProblem]) {
        let imported = try session.run(.configImport, Import(folder: folder.path), as: Imported.self)
        return (imported.files, imported.problems)
    }

    /// The revision the database was at when `changedElsewhere()` last
    /// looked.
    public private(set) var revision: Int64

    private struct Since: Encodable {
        var since: Int64
    }

    private struct Changed: Decodable {
        var revision: Int64
        var kinds: [String]
    }

    /// The kinds that changed since this last looked, whoever changed
    /// them (this drift, another, `drift ctl`); empty when none did.
    @discardableResult
    public func changedElsewhere() -> [String] {
        guard let changed = try? session.run(.configChanged, Since(since: revision), as: Changed.self) else { return [] }
        defer { revision = changed.revision }
        return changed.revision == revision ? [] : changed.kinds
    }
}
