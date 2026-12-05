/// How a row of a folder's tree has changed, as git sees it.
public enum TreeMark: Sendable {
    /// New to the repository: git does not know it, or it is only
    /// staged so far.
    case added
    /// Changed, renamed, or in a conflict; and a folder that holds
    /// changes of more than one kind.
    case modified
    /// Gone, or going from the next commit.
    case deleted

    /// Which of the look's change marks it is drawn in: they are for
    /// a new line, a changed one, and where lines are gone.
    public var changeMark: Int {
        switch self {
        case .added: 0
        case .modified: 1
        case .deleted: 2
        }
    }

    /// What two changes in one row come to: the same if they are, and
    /// changed if not.
    func with(_ other: TreeMark?) -> TreeMark {
        other == nil || other == self ? self : .modified
    }
}

/// Which rows of a folder's tree have changed, and how, from how git
/// says the repository the folder is in stands.
///
/// A file is marked as it has changed. A folder is marked if anything
/// in it, however deep, has: as what is in it has, all one way, or as
/// changed if not. A file that is gone has no row, so only its folders
/// say so. What git ignores is not marked.
public struct TreeMarks: Sendable {
    /// The files that have changed, by their path in the tree.
    var files: [String: TreeMark] = [:]
    /// The folders that hold changes, by their path in the tree.
    var folders: [String: TreeMark] = [:]

    /// No marks.
    public init() {}

    /// The marks for the tree of `folder`, a full path, from `status`,
    /// whose paths are from the repository's top folder. Nothing is
    /// marked for a status of no repository, or a folder outside it.
    public init(_ status: Git.Status?, folder: String) {
        guard let status, status.repository else { return }
        // The tree's own paths are from `folder`, which may be inside
        // the repository rather than its top.
        let prefix: String
        if folder == status.root {
            prefix = ""
        } else if folder.hasPrefix(status.root + "/") {
            prefix = String(folder.dropFirst(status.root.count + 1)) + "/"
        } else {
            return
        }
        for entry in status.entries {
            guard let mark = Self.mark(of: entry) else { continue }
            add(mark, at: entry.path, prefix: prefix, file: true)
            // What was renamed is gone from where it was.
            if let from = entry.from { add(.deleted, at: from, prefix: prefix, file: false) }
        }
    }

    /// These marks and `other`'s together: a row both mark is marked
    /// as the two come to.
    public func merged(with other: TreeMarks) -> TreeMarks {
        var both = self
        both.files.merge(other.files) { $0.with($1) }
        both.folders.merge(other.folders) { $0.with($1) }
        return both
    }

    /// Whether nothing is marked.
    public var isEmpty: Bool {
        files.isEmpty && folders.isEmpty
    }

    /// The mark of the row at `path`, a folder or a file; nil if it
    /// has not changed.
    public func mark(of path: String, folder: Bool) -> TreeMark? {
        folder ? folders[path] : files[path]
    }

    /// How one file of git's status has changed, staged and not.
    private static func mark(of entry: Git.Entry) -> TreeMark? {
        let sides = [entry.index, entry.worktree]
        if entry.conflicted { return .modified }
        if sides.contains(.deleted) { return .deleted }
        if sides.contains(.added) || sides.contains(.untracked) { return .added }
        if sides.allSatisfy({ $0 == .none || $0 == .ignored }) { return nil }
        return .modified
    }

    /// Marks the file at `path`, from the repository's top, and the
    /// folders it is in, if it is in the tree; with `file` false, only
    /// its folders, the file itself having no row.
    private mutating func add(_ mark: TreeMark, at path: String, prefix: String, file: Bool) {
        guard path.hasPrefix(prefix) else { return }
        let inTree = String(path.dropFirst(prefix.count))
        if file { files[inTree] = mark.with(files[inTree]) }
        var folder = inTree
        while let slash = folder.lastIndex(of: "/") {
            folder = String(folder[..<slash])
            folders[folder] = mark.with(folders[folder])
        }
    }
}
