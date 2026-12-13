/// The folders of one window, as far as that is a matter of their
/// paths: what the tree calls each, whether a folder chosen is new to
/// the window, how they are put in another order, and where each row
/// of a tree of several folders comes from (docs/workspaces.md).
///
/// Paths are whole paths, from the root, as the engine gives a
/// folder's: the window compares them as they are, with no slash at
/// the end.
public enum WindowFolders {
    /// What a folder's top row in the tree says.
    public struct Label: Equatable, Sendable {
        /// The folder's own name.
        public var name: String
        /// The name of the folder it is in, when another of the
        /// window's folders has the same name; shown after it, in grey.
        public var parent: String?

        public init(name: String, parent: String?) {
            self.name = name
            self.parent = parent
        }

        /// The two together, as plain text: `api - work`.
        public var text: String {
            parent.map { "\(name) - \($0)" } ?? name
        }
    }

    /// What adding a folder to a window would be.
    public enum Placement: Equatable, Sendable {
        /// A folder of its own: it is added.
        case new
        /// The window has it already, at this place.
        case already(Int)
        /// It is inside the window's folder at this place, at this
        /// path from it.
        case inside(Int, String)
        /// It holds the window's folders at these places.
        case holds([Int])
    }

    /// The labels of the folders at `roots`, in their order.
    public static func labels(for roots: [String]) -> [Label] {
        let names = roots.map(name(of:))
        let parents = roots.map { parent(of: $0).split(separator: "/") }
        return roots.indices.map { index in
            let peers = names.indices.filter { $0 != index && names[$0] == names[index] }
            guard !peers.isEmpty else { return Label(name: names[index], parent: nil) }
            let parts = parents[index]
            var depth = 1
            while depth <= parts.count && peers.contains(where: { parents[$0].suffix(depth) == parts.suffix(depth) }) {
                depth += 1
            }
            let parent = depth > parts.count ? Self.parent(of: roots[index]) : parts.suffix(depth).joined(separator: "/")
            return Label(name: names[index], parent: parent)
        }
    }

    /// What adding the folder at `path` to a window on `roots` would be.
    public static func placement(of path: String, among roots: [String]) -> Placement {
        let path = trimmed(path)
        let roots = roots.map(trimmed)
        if let index = roots.firstIndex(of: path) { return .already(index) }
        for (index, root) in roots.enumerated() {
            if let relative = relativePath(of: path, under: root) { return .inside(index, relative) }
        }
        let held = roots.indices.filter { relativePath(of: roots[$0], under: path) != nil }
        return held.isEmpty ? .new : .holds(held)
    }

    /// `items` with the one at `from` moved to `to`: what is between
    /// moves up or down one to make room. Past the end is the end;
    /// nothing at `from`, nothing moves.
    public static func moving<T>(_ items: [T], from: Int, to: Int) -> [T] {
        guard items.indices.contains(from) else { return items }
        var moved = items
        let item = moved.remove(at: from)
        moved.insert(item, at: min(max(0, to), moved.count))
        return moved
    }

    // MARK: A tree of several folders

    // Each folder's top row has the path of its place among the
    // window's folders, and what is under it that number, a slash, and
    // its path from the folder. A tree of one folder has no top row,
    // and its paths are from the folder, as they have always been.

    /// The path in a tree of several folders of `relative`, a path from
    /// the folder at place `folder`; the empty path is its top row.
    public static func treePath(folder: Int, _ relative: String) -> String {
        relative.isEmpty ? String(folder) : "\(folder)/\(relative)"
    }

    /// Which folder the row at `treePath`, in a tree of several folders,
    /// is of, and its path from that folder. Nil for a path that is no
    /// row's.
    public static func split(_ treePath: String) -> (folder: Int, relative: String)? {
        let head = treePath.prefix { $0 != "/" }
        guard !head.isEmpty, head.allSatisfy(\.isASCII), head.allSatisfy(\.isNumber), let folder = Int(head) else {
            return nil
        }
        return (folder, String(treePath.dropFirst(head.count + 1)))
    }

    // MARK: Paths

    private static func trimmed(_ path: String) -> String {
        var path = path
        while path.count > 1, path.hasSuffix("/") { path.removeLast() }
        return path
    }

    private static func name(of path: String) -> String {
        let name = path.split(separator: "/").last.map(String.init) ?? ""
        return name.isEmpty ? "/" : name
    }

    private static func parent(of path: String) -> String {
        let trimmed = trimmed(path)
        guard let slash = trimmed.lastIndex(of: "/"), slash != trimmed.startIndex else { return "/" }
        return String(trimmed[..<slash])
    }

    /// `path` as a path from `folder`, if it is under it and not it.
    private static func relativePath(of path: String, under folder: String) -> String? {
        let prefix = folder.hasSuffix("/") ? folder : folder + "/"
        guard path.hasPrefix(prefix), path.count > prefix.count else { return nil }
        return String(path.dropFirst(prefix.count))
    }
}

extension TreeMarks {
    /// These marks, for the tree of one folder, as they are in a tree
    /// of several, where that folder's rows are under its top row at
    /// `key` (`WindowFolders.treePath`). The top row is marked as any
    /// folder that holds a change is.
    public func under(_ key: String) -> TreeMarks {
        var moved = TreeMarks()
        for (path, mark) in files {
            moved.files[key + "/" + path] = mark
        }
        for (path, mark) in folders {
            moved.folders[key + "/" + path] = mark
        }
        for mark in Array(files.values) + Array(folders.values) {
            moved.folders[key] = mark.with(moved.folders[key])
        }
        return moved
    }
}
