import Foundation

/// The folders and files opened lately, the most recent first: what
/// Open Recent offers.
public struct RecentItems: Codable, Equatable, Sendable {
    /// How many of each are kept.
    public static let limit = 30

    public private(set) var folders: [String] = []
    public private(set) var files: [String] = []

    public init() {}

    /// A recent as a list shows it.
    public struct Row: Equatable, Sendable {
        /// Its own name.
        public var title: String
        /// Where it is, and for a folder that it is one.
        public var detail: String
        public var path: String
    }

    private static func note(_ path: String, in list: inout [String]) {
        list.removeAll { $0 == path }
        list.insert(path, at: 0)
        if list.count > limit { list.removeLast(list.count - limit) }
    }

    /// A folder was opened.
    public mutating func note(folder: String) {
        Self.note(folder, in: &folders)
    }

    /// A file was opened.
    public mutating func note(file: String) {
        Self.note(file, in: &files)
    }

    /// The ones that are still there: folders that are folders, files
    /// that are files.
    public func existing() -> RecentItems {
        func isThere(_ path: String, folder: Bool) -> Bool {
            var isDirectory: ObjCBool = false
            return FileManager.default.fileExists(atPath: path, isDirectory: &isDirectory) && isDirectory.boolValue == folder
        }
        var kept = RecentItems()
        kept.folders = folders.filter { isThere($0, folder: true) }
        kept.files = files.filter { isThere($0, folder: false) }
        return kept
    }

    /// The recents as rows of a list: folders first, then files. A path
    /// under `home` is written from `~`.
    public func rows(home: String = NSHomeDirectory()) -> [Row] {
        func short(_ path: String) -> String {
            if path == home { return "~" }
            let prefix = home.hasSuffix("/") ? home : home + "/"
            return path.hasPrefix(prefix) ? "~/" + path.dropFirst(prefix.count) : path
        }
        func row(_ path: String, folder: Bool) -> Row {
            let place = short((path as NSString).deletingLastPathComponent)
            return Row(
                title: (path as NSString).lastPathComponent, detail: folder ? "folder in \(place)" : place, path: path
            )
        }
        return folders.map { row($0, folder: true) } + files.map { row($0, folder: false) }
    }
}

/// Where the recents are kept between runs.
public struct RecentStore: Sendable {
    public let file: URL

    public init(file: URL) {
        self.file = file
    }

    /// `recents.json` beside the session file.
    public static func standard(environment: [String: String] = ProcessInfo.processInfo.environment) -> RecentStore {
        let session = SessionStore.standard(environment: environment).file
        return RecentStore(file: session.deletingLastPathComponent().appendingPathComponent("recents.json"))
    }

    /// The recents kept, or none if there is no file or it is not one
    /// of these.
    public func load() -> RecentItems {
        guard let data = try? Data(contentsOf: file), let kept = try? JSONDecoder().decode(RecentItems.self, from: data)
        else { return RecentItems() }
        // A file is outside input: only whole paths, and no more of
        // them than are ever kept.
        var recents = RecentItems()
        for path in kept.folders.reversed().suffix(RecentItems.limit) where path.hasPrefix("/") {
            recents.note(folder: path)
        }
        for path in kept.files.reversed().suffix(RecentItems.limit) where path.hasPrefix("/") {
            recents.note(file: path)
        }
        return recents
    }

    /// Replaces what is kept, in one step.
    public func save(_ recents: RecentItems) throws {
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        try encoder.encode(recents).write(to: file, options: .atomic)
    }
}
