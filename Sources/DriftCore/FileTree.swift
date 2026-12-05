/// A folder's tree as a sidebar shows it: the rows that are in view,
/// which folders are open, and which rows are selected.
///
/// Several rows can be selected at once. One of them is the row the
/// keys go from (`selection`): the one selected last.
///
/// A folder is read when it is first opened, through the closure the
/// tree was made with, and what it held is kept until `reload`. So a
/// large checkout costs nothing until it is looked at.
public struct FileTree {
    /// One row in view.
    public struct Row: Equatable, Sendable {
        public var entry: Workspace.Entry
        /// How many folders it is inside, counted from the root's own
        /// entries at 0.
        public var depth: Int
        /// For a folder, whether what is in it is in view.
        public var isExpanded: Bool
    }

    /// The rows in view, top to bottom.
    public private(set) var rows: [Row] = []
    /// Which of `rows` is selected: with several selected, the one
    /// the keys go from.
    public private(set) var selection: Int?
    /// Every selected entry, by its path. `selection`'s is one.
    private var picked: Set<String> = []
    /// Where extending the selection starts from, by its path.
    private var anchor: String?

    private let load: (String) -> [Workspace.Entry]
    /// What each folder read so far holds, by its path.
    private var read: [String: [Workspace.Entry]] = [:]
    /// The folders that are open, in view or under one that is closed.
    private var open: Set<String> = []

    /// A tree of the root's entries, every folder closed. `load` answers
    /// with the entries of a folder, by its path from the root; the
    /// root itself is the empty path.
    public init(load: @escaping (String) -> [Workspace.Entry]) {
        self.load = load
        rebuild(keeping: nil)
    }

    /// The selected row's entry.
    public var selected: Workspace.Entry? {
        selection.map { rows[$0].entry }
    }

    /// Every selected row, top to bottom.
    public var selectedRows: [Int] {
        rows.indices.filter { picked.contains(rows[$0].entry.path) }
    }

    /// The entries of the selected rows, top to bottom.
    public var selectedEntries: [Workspace.Entry] {
        rows.filter { picked.contains($0.entry.path) }.map(\.entry)
    }

    /// Leaves `selection` the only row selected.
    private mutating func selectAlone() {
        let path = selected?.path
        picked = path.map { [$0] } ?? []
        anchor = path
    }

    /// The paths of the folders that are open, in the order of the rows.
    public var expandedPaths: [String] {
        rows.filter(\.isExpanded).map(\.entry.path)
    }

    /// What `folder` holds, read now if it has not been.
    private mutating func entries(of folder: String) -> [Workspace.Entry] {
        if let known = read[folder] { return known }
        let found = load(folder)
        read[folder] = found
        return found
    }

    /// The entry at `path`, if every folder on the way to it is there.
    private mutating func entry(at path: String) -> Workspace.Entry? {
        var folder = ""
        var found: Workspace.Entry?
        for name in path.split(separator: "/") {
            // Only a folder has anything in it.
            if let found, found.kind != .folder { return nil }
            let wanted = folder.isEmpty ? String(name) : folder + "/" + name
            guard let next = entries(of: folder).first(where: { $0.path == wanted }) else { return nil }
            found = next
            folder = wanted
        }
        return found
    }

    /// Works the rows out again from what is open, and puts the
    /// selection on the entry at `path`: on its row if it is in view,
    /// or else on the nearest folder above it that is. The other
    /// selected rows stay selected if they are still in view, unless
    /// `alone`.
    private mutating func rebuild(keeping path: String?, alone: Bool = false) {
        var built: [Row] = []
        add(folder: "", depth: 0, to: &built)
        rows = built
        var wanted = path
        selection = nil
        while let candidate = wanted, !candidate.isEmpty {
            if let row = rows.firstIndex(where: { $0.entry.path == candidate }) {
                selection = row
                break
            }
            wanted = candidate.lastIndex(of: "/").map { String(candidate[..<$0]) }
        }
        if alone {
            selectAlone()
            return
        }
        picked.formIntersection(rows.map(\.entry.path))
        if let lead = selected?.path {
            picked.insert(lead)
        } else {
            // The row the keys went from is gone: they go from the
            // first that is still selected.
            selection = rows.firstIndex { picked.contains($0.entry.path) }
        }
        if anchor.map({ !picked.contains($0) }) ?? true { anchor = selected?.path }
    }

    private mutating func add(folder: String, depth: Int, to built: inout [Row]) {
        for entry in entries(of: folder) {
            let isOpen = entry.kind == .folder && open.contains(entry.path)
            built.append(Row(entry: entry, depth: depth, isExpanded: isOpen))
            if isOpen { add(folder: entry.path, depth: depth + 1, to: &built) }
        }
    }

    /// Opens the folder in row `index`, or closes it. Nothing for a
    /// file, or for a row that is not there.
    public mutating func toggle(_ index: Int) {
        guard rows.indices.contains(index), rows[index].entry.kind == .folder else { return }
        let path = rows[index].entry.path
        if open.contains(path) {
            open.remove(path)
        } else {
            open.insert(path)
        }
        rebuild(keeping: selected?.path)
    }

    /// Opens the folders at `paths`, as far as each is there.
    public mutating func expand(_ paths: [String]) {
        for path in paths where entry(at: path)?.kind == .folder {
            open.insert(path)
        }
        rebuild(keeping: selected?.path)
    }

    /// Selects row `index`, and no other.
    public mutating func select(_ index: Int) {
        guard rows.indices.contains(index) else { return }
        selection = index
        selectAlone()
    }

    /// Adds row `index` to the selected rows, or takes it out if it
    /// is one of them. An added row is the one the keys then go from;
    /// when that row is taken out, they go from the nearest row still
    /// selected.
    public mutating func toggleSelected(_ index: Int) {
        guard rows.indices.contains(index) else { return }
        let path = rows[index].entry.path
        if picked.contains(path) {
            picked.remove(path)
            if selection == index {
                selection = selectedRows.min { abs($0 - index) < abs($1 - index) }
            }
            anchor = selected?.path
        } else {
            picked.insert(path)
            selection = index
            anchor = path
        }
    }

    /// Selects every row from where the selection started to row
    /// `index`, and no other: from the row selected on its own, or
    /// added last. Extending again, to another row, is from the same
    /// start.
    public mutating func extendSelection(to index: Int) {
        guard rows.indices.contains(index) else { return }
        let start = anchor.flatMap { path in rows.firstIndex { $0.entry.path == path } } ?? selection ?? index
        picked = Set(rows[min(start, index) ... max(start, index)].map(\.entry.path))
        anchor = rows[start].entry.path
        selection = index
    }

    /// Extends the selection up or down by rows, as Shift and an arrow
    /// do, stopping at the ends. With nothing selected, the first row
    /// is.
    public mutating func extendSelection(by delta: Int) {
        guard !rows.isEmpty else { return }
        guard let selection else {
            select(0)
            return
        }
        extendSelection(to: min(max(0, selection + delta), rows.count - 1))
    }

    /// Opens the folders each of `paths` is in and selects them all,
    /// as far as each is there.
    public mutating func select(paths: [String]) {
        let found = paths.filter { entry(at: $0) != nil }
        guard let last = found.last else { return }
        for path in found {
            var above = path
            while let slash = above.lastIndex(of: "/") {
                above = String(above[..<slash])
                open.insert(above)
            }
        }
        rebuild(keeping: last, alone: true)
        picked = Set(found)
    }

    /// Moves the selection up or down, stopping at the ends, and
    /// leaves that one row selected. With nothing selected, the first
    /// row is.
    public mutating func moveSelection(by delta: Int) {
        guard !rows.isEmpty else { return }
        select(selection.map { min(max(0, $0 + delta), rows.count - 1) } ?? 0)
    }

    /// Opens the folders `path` is in, selects it, and answers with its
    /// row. Nil, and nothing changes, if there is no such entry.
    @discardableResult
    public mutating func reveal(_ path: String) -> Int? {
        guard entry(at: path) != nil else { return nil }
        var above = path
        while let slash = above.lastIndex(of: "/") {
            above = String(above[..<slash])
            open.insert(above)
        }
        rebuild(keeping: path, alone: true)
        return selection
    }

    /// The folder something new made at row `index` goes in, and
    /// something dropped there: the row's own folder if it is one, the
    /// folder a file's row is in, and the root (the empty path) for no
    /// row.
    public func folder(forRow index: Int?) -> String {
        guard let index, rows.indices.contains(index) else { return "" }
        let entry = rows[index].entry
        return entry.kind == .folder ? entry.path : TreeFiles.folder(of: entry.path)
    }

    /// Reads the folders again after what was at `from` went to `to`,
    /// on disk: a folder that was open is open where it is now, with
    /// what was open in it, and the selection is on what moved, or on
    /// what it was on if that was in it.
    public mutating func moved(from: String, to: String) {
        let kept = selected?.path
        open = Set(open.map { TreeFiles.path($0, afterMoving: from, to: to) ?? $0 })
        read = [:]
        for path in open where entry(at: path)?.kind != .folder {
            open.remove(path)
        }
        let wanted = kept.flatMap { TreeFiles.path($0, afterMoving: from, to: to) } ?? to
        if entry(at: wanted) != nil {
            // Shown, whatever it is now in.
            var above = wanted
            while let slash = above.lastIndex(of: "/") {
                above = String(above[..<slash])
                open.insert(above)
            }
            rebuild(keeping: wanted, alone: true)
        } else {
            rebuild(keeping: kept.flatMap { entry(at: $0) == nil ? nil : $0 }, alone: true)
        }
    }

    /// Reads every folder in view again. Folders that are still there
    /// stay open, and the selection stays on its entry if that is.
    public mutating func reload() {
        let kept = selected?.path
        read = [:]
        // A folder that is gone is no longer open if it comes back.
        for path in open where entry(at: path)?.kind != .folder {
            open.remove(path)
        }
        rebuild(keeping: kept.flatMap { entry(at: $0) == nil ? nil : $0 })
    }
}
