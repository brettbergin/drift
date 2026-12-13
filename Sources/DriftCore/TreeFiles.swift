import Foundation

/// What a folder's tree does to the folder's files: a new file, a new
/// folder, a new name, a move, a copy beside itself, and the Trash.
///
/// Paths are from the folder's root, with `/` between folders, as the
/// tree has them; the root itself is the empty path. Before anything
/// is touched the name is checked, and so is where it would go:
/// nothing is made, moved, or renamed outside the folder, and nothing
/// that is there already is written over. Where something is in the
/// way the answer is `Problem.exists`, which is a question to ask;
/// asked again with `replacing`, what was in the way goes to the Trash
/// first. Nothing is ever simply removed.
public struct TreeFiles {
    /// Why something was not done. Nothing was changed.
    public enum Problem: Error, Equatable, Sendable {
        /// The name is empty, or all spaces.
        case emptyName
        /// The name cannot be one: it has a slash in it, or is `.` or
        /// `..`.
        case badName(String)
        /// Something is there already, at this path from the root.
        /// Asking again with `replacing` moves it to the Trash first.
        case exists(String)
        /// It is, or would be, outside the folder.
        case outside
        /// The folder at this path was to go into itself.
        case intoItself(String)
        /// There is nothing at this path, or what is there is not a
        /// folder to put something in.
        case missing(String)
        /// The system would not: what it said.
        case failed(String)

        /// What is wrong, for a person to read.
        public var message: String {
            switch self {
            case .emptyName:
                "A name cannot be empty."
            case let .badName(name):
                "\"\(name)\" cannot be a name: a name has no slash in it, and is not \".\" or \"..\"."
            case let .exists(path):
                "There is already something named \"\(TreeFiles.name(of: path))\" there."
            case .outside:
                "That is outside the folder this window is on."
            case let .intoItself(path):
                "\"\(TreeFiles.name(of: path))\" cannot be moved into itself."
            case let .missing(path):
                "\"\(TreeFiles.name(of: path))\" is not there any more."
            case let .failed(said):
                said
            }
        }
    }

    /// Something that is now somewhere else: where it was and where it
    /// is, from the root. A folder's change is everything in it.
    public struct Change: Equatable, Sendable {
        public var from: String
        public var to: String

        public init(from: String, to: String) {
            self.from = from
            self.to = to
        }
    }

    /// The folder, by its real path.
    public let root: String
    private let trash: (URL) throws -> Void

    /// The files of the folder at `root`. `trash` moves what is at a
    /// URL to the Trash: the system's, unless a test gives another.
    public init(
        root: String,
        trash: @escaping (URL) throws -> Void = { try FileManager.default.trashItem(at: $0, resultingItemURL: nil) }
    ) {
        self.root = root
        self.trash = trash
    }

    // MARK: Names and paths, which touch nothing

    /// What is wrong with `name` as the name of a file or a folder, if
    /// anything is.
    public static func problem(withName name: String) -> Problem? {
        if name.allSatisfy(\.isWhitespace) { return .emptyName }
        let bad = name == "." || name == ".." || name.unicodeScalars.contains { scalar in
            scalar == "/" || scalar.value == 0 || scalar == "\n" || scalar == "\r"
        }
        return bad ? .badName(name) : nil
    }

    /// The folder `path` is in: the empty path for what is in the root.
    public static func folder(of path: String) -> String {
        path.lastIndex(of: "/").map { String(path[..<$0]) } ?? ""
    }

    /// The last name of `path`.
    public static func name(of path: String) -> String {
        path.lastIndex(of: "/").map { String(path[path.index(after: $0)...]) } ?? path
    }

    /// The path of `name` in `folder`.
    public static func path(in folder: String, named name: String) -> String {
        folder.isEmpty ? name : folder + "/" + name
    }

    /// Whether `path` is `folder` or something in it. By whole names:
    /// `srcs/a` is not in `src`.
    public static func isInside(_ path: String, _ folder: String) -> Bool {
        folder.isEmpty || path == folder || path.hasPrefix(folder + "/")
    }

    /// Those of `paths` that are in none of the others, each once, in
    /// the order they came: what to move or trash when a folder was
    /// picked along with things in it.
    public static func outermost(_ paths: [String]) -> [String] {
        var kept: [String] = []
        for path in paths where !kept.contains(path) {
            let inAnother = paths.contains { $0 != path && !$0.isEmpty && isInside(path, $0) }
            if !inAnother { kept.append(path) }
        }
        return kept
    }

    /// Where `path` is now that what was at `from` is at `to`: nil if
    /// it was neither `from` nor in it. For whole paths and paths from
    /// the root alike.
    public static func path(_ path: String, afterMoving from: String, to: String) -> String? {
        if path == from { return to }
        guard !from.isEmpty, path.hasPrefix(from + "/") else { return nil }
        return to + path.dropFirst(from.count)
    }

    /// `name`, or if `taken` says that is in use, the first of `name 2`,
    /// `name 3`, and so on that is not. The number goes before the
    /// extension: `notes 2.txt`.
    public static func freeName(like name: String, taken: (String) -> Bool) -> String {
        guard taken(name) else { return name }
        let whole = name as NSString
        // A name that starts with its only dot has no extension.
        let stem = whole.deletingPathExtension
        let (base, ending) = stem.isEmpty || whole.pathExtension.isEmpty ? (name, "") : (stem, "." + whole.pathExtension)
        var number = 2
        while taken("\(base) \(number)\(ending)") { number += 1 }
        return "\(base) \(number)\(ending)"
    }

    // MARK: Where things are on disk

    private func whole(_ path: String) -> String {
        path.isEmpty ? root : root + "/" + path
    }

    /// Whether something is at `path`, and whether it is a folder. A
    /// link counts as what it is, not as what it leads to, unless
    /// `followingLinks`.
    private func kind(of path: String, followingLinks: Bool = false) -> (exists: Bool, isFolder: Bool) {
        var info = stat()
        let found = followingLinks ? stat(whole(path), &info) : lstat(whole(path), &info)
        guard found == 0 else { return (false, false) }
        return (true, info.st_mode & S_IFMT == S_IFDIR)
    }

    /// Whether the two paths are one file: a name that differs from
    /// another only in its capitals, where the disk does not tell
    /// those apart.
    private func isSameFile(_ one: String, _ other: String) -> Bool {
        var (first, second) = (stat(), stat())
        guard lstat(whole(one), &first) == 0, lstat(whole(other), &second) == 0 else { return false }
        return first.st_dev == second.st_dev && first.st_ino == second.st_ino
    }

    /// Checks that `path` is written as a path from the root to
    /// something under it: not the root, not a whole path, and with no
    /// step back up.
    private func checkWritten(_ path: String, allowingRoot: Bool = false) throws(Problem) {
        if path.isEmpty {
            if allowingRoot { return }
            throw .outside
        }
        let steps = path.split(separator: "/", omittingEmptySubsequences: false)
        if path.hasPrefix("/") || steps.contains(where: { $0.isEmpty || $0 == "." || $0 == ".." }) {
            throw .outside
        }
    }

    /// Checks that `folder` is a folder there is, and that it really
    /// is in the root: a link in the tree may lead anywhere.
    private func checkFolder(_ folder: String) throws(Problem) {
        try checkWritten(folder, allowingRoot: true)
        guard kind(of: folder, followingLinks: true).isFolder else { throw .missing(folder) }
        guard let real = realpath(whole(folder), nil) else { throw .missing(folder) }
        defer { free(real) }
        let resolved = String(cString: real)
        guard let home = realpath(root, nil) else { throw .missing("") }
        defer { free(home) }
        let rootResolved = String(cString: home)
        guard resolved == rootResolved || resolved.hasPrefix(rootResolved + "/") else { throw .outside }
    }

    /// Checks that something is at `path`, under the root.
    private func checkThere(_ path: String) throws(Problem) {
        try checkWritten(path)
        guard kind(of: path).exists else { throw .missing(path) }
        // What it is in must really be in the root too.
        try checkFolder(Self.folder(of: path))
    }

    private func attempt(_ body: () throws -> Void) throws(Problem) {
        do {
            try body()
        } catch {
            throw .failed(error.localizedDescription)
        }
    }

    /// Makes way at `path` for something to go there: nothing to do if
    /// nothing is there; if something is, a question to ask, or with
    /// `replacing` its move to the Trash.
    private func clear(_ path: String, replacing: Bool) throws(Problem) {
        guard kind(of: path).exists else { return }
        guard replacing else { throw .exists(path) }
        try attempt { try trash(URL(fileURLWithPath: whole(path))) }
        // If the Trash did not take it, it is not to be written over.
        if kind(of: path).exists { throw .exists(path) }
    }

    // MARK: Making

    /// Where something new goes in `folder`: under `name` if that is
    /// given and free, or under the first free name like `fallback`.
    private func place(in folder: String, named name: String?, fallback: String) throws(Problem) -> String {
        if let name, let problem = Self.problem(withName: name) { throw problem }
        try checkFolder(folder)
        guard let name else {
            let free = Self.freeName(like: fallback) { kind(of: Self.path(in: folder, named: $0)).exists }
            return Self.path(in: folder, named: free)
        }
        let path = Self.path(in: folder, named: name)
        if kind(of: path).exists { throw .exists(path) }
        return path
    }

    /// Makes an empty file in `folder`, and answers with its path.
    /// With no name it is `untitled`, or `untitled 2` and so on. A
    /// name that is taken is `Problem.exists`: a new file never takes
    /// the place of one that is there.
    @discardableResult
    public func newFile(in folder: String, named name: String? = nil) throws(Problem) -> String {
        let path = try place(in: folder, named: name, fallback: "untitled")
        try attempt {
            // Fails, rather than writing over, if one appeared since.
            try Data().write(to: URL(fileURLWithPath: whole(path)), options: .withoutOverwriting)
        }
        return path
    }

    /// Makes a folder in `folder`, as `newFile` makes a file: `untitled
    /// folder` with no name.
    @discardableResult
    public func newFolder(in folder: String, named name: String? = nil) throws(Problem) -> String {
        let path = try place(in: folder, named: name, fallback: "untitled folder")
        try attempt {
            try FileManager.default.createDirectory(atPath: whole(path), withIntermediateDirectories: false)
        }
        return path
    }

    // MARK: Renaming and moving

    /// Puts what is at `from` at `to`, both checked already.
    private func relocate(_ from: String, to: String, replacing: Bool) throws(Problem) -> Change? {
        if from == to { return nil }
        // Reject this before even offering Replace. Clearing an ancestor
        // would take the source and its siblings to the Trash with it.
        if Self.isInside(from, to) { throw .intoItself(from) }
        if kind(of: to, followingLinks: true).isFolder {
            guard let parent = realpath(whole(Self.folder(of: from)), nil) else { throw .missing(from) }
            defer { free(parent) }
            guard let target = realpath(whole(to), nil) else { throw .missing(to) }
            defer { free(target) }
            if Self.isInside(String(cString: parent), String(cString: target)) { throw .intoItself(from) }
        }
        if isSameFile(from, to) {
            // POSIX rename succeeds without moving either name when
            // they are distinct hard links. Only allow a spelling change
            // of one directory entry, including a case-only rename.
            let parent = Self.folder(of: from)
            guard parent == Self.folder(of: to),
                  let names = try? FileManager.default.contentsOfDirectory(atPath: whole(parent)),
                  names.contains(Self.name(of: from)), !names.contains(Self.name(of: to))
            else { throw .exists(to) }
        } else {
            try clear(to, replacing: replacing)
        }
        guard Darwin.rename(whole(from), whole(to)) == 0 else {
            throw .failed(String(cString: strerror(errno)))
        }
        return Change(from: from, to: to)
    }

    /// Gives what is at `path` the name `name`, where it is. Nil if
    /// that is its name already. If something else has the name, that
    /// is `Problem.exists`, and with `replacing` it goes to the Trash
    /// first.
    @discardableResult
    public func rename(_ path: String, to name: String, replacing: Bool = false) throws(Problem) -> Change? {
        if let problem = Self.problem(withName: name) { throw problem }
        try checkThere(path)
        return try relocate(path, to: Self.path(in: Self.folder(of: path), named: name), replacing: replacing)
    }

    /// Moves what is at `path` into `folder`, under the name it has.
    /// Nil if that is where it is. If something of that name is there,
    /// that is `Problem.exists`, and with `replacing` it goes to the
    /// Trash first.
    @discardableResult
    public func move(_ path: String, into folder: String, replacing: Bool = false) throws(Problem) -> Change? {
        try checkThere(path)
        try checkWritten(folder, allowingRoot: true)
        if kind(of: path).isFolder, Self.isInside(folder, path) { throw .intoItself(path) }
        try checkFolder(folder)
        return try relocate(path, to: Self.path(in: folder, named: Self.name(of: path)), replacing: replacing)
    }

    // MARK: The Trash

    /// Moves what is at `path` to the Trash, from where it can be put
    /// back. Whoever calls this has asked first.
    public func moveToTrash(_ path: String) throws(Problem) {
        try checkThere(path)
        try attempt { try trash(URL(fileURLWithPath: whole(path))) }
    }

    // MARK: Duplicating

    /// The name of a copy of `name`: `name copy`, or if `taken` says
    /// that is in use, the first of `name copy 2`, `name copy 3`, and
    /// so on that is not. It goes before a file's extension (`notes
    /// copy.txt`); a folder has none.
    public static func copyName(of name: String, isFolder: Bool, taken: (String) -> Bool) -> String {
        let whole = name as NSString
        let stem = whole.deletingPathExtension
        let plain = isFolder || stem.isEmpty || whole.pathExtension.isEmpty
        let (base, ending) = plain ? (name, "") : (stem, "." + whole.pathExtension)
        var copy = "\(base) copy\(ending)"
        var number = 2
        while taken(copy) {
            copy = "\(base) copy \(number)\(ending)"
            number += 1
        }
        return copy
    }

    /// Copies what is at `path`, a file or a folder with everything in
    /// it, beside itself under a copy's name (`copyName`), and answers
    /// with where the copy is. Nothing is written over: the name is
    /// one that is free.
    @discardableResult
    public func duplicate(_ path: String) throws(Problem) -> String {
        try checkThere(path)
        let folder = Self.folder(of: path)
        let name = Self.copyName(of: Self.name(of: path), isFolder: kind(of: path).isFolder) { name in
            kind(of: Self.path(in: folder, named: name)).exists
        }
        let copy = Self.path(in: folder, named: name)
        // Fails, rather than writing over, if one appeared since.
        try attempt { try FileManager.default.copyItem(atPath: whole(path), toPath: whole(copy)) }
        return copy
    }

    // MARK: Files from somewhere else

    /// Copies the file or folder at `source`, a whole path that may be
    /// anywhere, into `folder` under the name it has, and answers with
    /// where the copy is. What it was copied from stays. Something of
    /// that name there already is `Problem.exists`, and with
    /// `replacing` goes to the Trash first.
    @discardableResult
    public func copyIn(_ source: String, into folder: String, replacing: Bool = false) throws(Problem) -> String {
        var info = stat()
        guard lstat(source, &info) == 0 else { throw .missing(source) }
        let name = (source as NSString).lastPathComponent
        if let problem = Self.problem(withName: name) { throw problem }
        try checkFolder(folder)
        let path = Self.path(in: folder, named: name)
        try clear(path, replacing: replacing)
        try attempt { try FileManager.default.copyItem(atPath: source, toPath: whole(path)) }
        return path
    }
}

extension EngineSession {
    private struct Moved: Encodable {
        let from: String
        let to: String
    }

    private struct Followed: Decodable {
        let documents: [DocumentID]
    }

    /// Tells the engine that the file or folder that was at `from` is
    /// now at `to`, both whole paths: every document open on it, or on
    /// something in it, is from here on open on where that went, with
    /// its unsaved text, its undo history, and its cursors. Answers
    /// with the documents that followed.
    @discardableResult
    public func filesMoved(from: String, to: String) throws(EngineError) -> [DocumentID] {
        try run(.docMoved, Moved(from: from, to: to), as: Followed.self).documents
    }
}
