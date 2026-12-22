import Foundation

/// An open folder in an engine: its tree, a folder at a time, and its
/// files, found by typing.
///
/// The engine gathers the list of files on a thread of its own. `find`
/// answers from what has been gathered so far and says whether more may
/// be coming.
public final class Workspace {
    public let session: EngineSession
    public let id: UInt64
    /// The folder, by its real path.
    public let root: String
    /// The folder's own name.
    public let name: String

    /// One entry of a folder.
    public struct Entry: Decodable, Equatable, Sendable {
        public enum Kind: String, Decodable, Sendable {
            case folder
            case file
        }

        public var name: String
        /// Where it is from the root, with `/` between folders.
        public var path: String
        public var kind: Kind
        /// Whether git would leave it out.
        public var ignored: Bool
        /// The language a pack knows a file as, by the pack's name:
        /// from the file's name, or for a name with no extension from
        /// how it begins (a script's `#!` line). Nil for a folder and
        /// for a file no pack knows.
        public var language: String?

        public init(name: String, path: String, kind: Kind, ignored: Bool, language: String? = nil) {
            self.name = name
            self.path = path
            self.kind = kind
            self.ignored = ignored
            self.language = language
        }
    }

    /// A file that what was typed fits.
    public struct Match: Decodable, Equatable, Sendable {
        /// From the root.
        public var path: String
        /// Which of the path's letters matched, in UTF-16 units.
        public var positions: [Int]
        /// The folder it is of, by its `id`, when several were asked
        /// at once (`find(_:across:limit:)`); nil when one was.
        public var workspace: UInt64?

        public init(path: String, positions: [Int], workspace: UInt64? = nil) {
            self.path = path
            self.positions = positions
            self.workspace = workspace
        }
    }

    /// What a query found.
    public struct Found: Decodable, Equatable, Sendable {
        /// The best matches, best first.
        public var matches: [Match]
        /// How many files the query fits, listed or not.
        public var total: Int
        /// Whether the files are still being gathered.
        public var indexing: Bool
    }

    public struct Status: Decodable, Equatable, Sendable {
        public var indexing: Bool
        /// How many files have been gathered.
        public var files: Int
        /// Whether there are more files than the engine lists.
        public var truncated: Bool
    }

    private struct Opened: Decodable {
        var id: UInt64
        var root: String
        var name: String
    }

    private struct Path: Encodable {
        let lease = true
        var path: String
    }

    private struct Named: Encodable {
        var workspace: UInt64
    }

    private struct Folder: Encodable {
        var workspace: UInt64
        var folder: String
    }

    private struct Query: Encodable {
        var workspace: UInt64
        var query: String
        var limit: Int
    }

    private struct Entries: Decodable {
        var entries: [Entry]
    }

    private init(session: EngineSession, opened: Opened) {
        self.session = session
        id = opened.id
        root = opened.root
        name = opened.name
    }

    /// Opens the folder at `path`. The same folder opened again is the
    /// same workspace.
    public static func open(path: String, in session: EngineSession) throws(EngineError) -> Workspace {
        Workspace(session: session, opened: try session.run(.workspaceOpen, Path(path: path)))
    }

    // Searches and reports hold this workspace until their last use.
    private var released = false
    deinit { try? close() }

    /// Releases this folder lease explicitly, including pending work on final close.
    public func close() throws(EngineError) {
        guard !released else { return }
        released = true
        let _: Nothing = try session.run(.workspaceClose, Named(workspace: id))
    }

    /// The entries of `folder`, a path from the root: folders first,
    /// then files, each by name. The root itself by default.
    public func children(of folder: String = "") throws(EngineError) -> [Entry] {
        try session.run(.workspaceChildren, Folder(workspace: id, folder: folder), as: Entries.self).entries
    }

    /// The `limit` files that `query` fits best, best first.
    public func find(_ query: String, limit: Int = 50) throws(EngineError) -> Found {
        try session.run(.workspaceFind, Query(workspace: id, query: query, limit: limit))
    }

    private struct QueryAcross: Encodable {
        var workspaces: [UInt64]
        var query: String
        var limit: Int
    }

    /// The `limit` files of all of `folders` that `query` fits best,
    /// ranked together, best first: each says which folder it is of.
    /// The folders are open in one session.
    public static func find(_ query: String, across folders: [Workspace], limit: Int = 50) throws(EngineError) -> Found {
        guard let first = folders.first else { return Found(matches: [], total: 0, indexing: false) }
        return try first.session.run(
            .workspaceFind, QueryAcross(workspaces: folders.map(\.id), query: query, limit: limit)
        )
    }

    /// Gathers the files again: something under the root has changed.
    public func refresh() throws(EngineError) {
        let _: Nothing = try session.run(.workspaceRefresh, Named(workspace: id))
    }

    public func status() throws(EngineError) -> Status {
        try session.run(.workspaceStatus, Named(workspace: id))
    }

    /// Does not return until the files have been gathered. A window has
    /// no need of this; for tests and measurements.
    @discardableResult
    public func finishIndexing() throws(EngineError) -> Status {
        try session.run(.workspaceWait, Named(workspace: id))
    }

    public struct FileReference: Equatable, Sendable {
        public let owner: UInt64
        public let relative: String
        public let absolute: String
    }

    private static func validFileName(_ name: String) -> Bool {
        !name.isEmpty && !name.utf8.contains(0) &&
            name.split(separator: "/", omittingEmptySubsequences: false).allSatisfy { !$0.isEmpty && $0 != "." && $0 != ".." }
    }

    public func file(relative: String) -> FileReference? {
        guard Self.validFileName(relative) else { return nil }
        return FileReference(owner: id, relative: relative, absolute: path(of: relative))
    }

    public func file(absolute: String) -> FileReference? {
        relativePath(of: absolute).flatMap { file(relative: $0) }
    }

    /// The whole path of `relative`, a path from the root.
    public func path(of relative: String) -> String {
        relative.isEmpty ? root : root + (root.hasSuffix("/") ? "" : "/") + relative
    }

    /// `absolute` as a path from the root, or nil if it is not under it.
    public func relativePath(of absolute: String) -> String? {
        Self.relativePath(of: absolute, under: root)
    }

    public static func relativePath(of absolute: String, under root: String) -> String? {
        guard root.hasPrefix("/") else { return nil }
        if absolute == root { return "" }
        let prefix = root.hasSuffix("/") ? root : root + "/"
        guard absolute.hasPrefix(prefix) else { return nil }
        let name = String(absolute.dropFirst(prefix.count))
        return Self.validFileName(name) ? name : nil
    }
}
