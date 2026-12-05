import Foundation

// What a list of results keeps beside the results themselves: which of
// them a replace is to leave as they are, and which files have changed
// since they were searched.

extension SearchResults {
    /// Whether a replace is to leave `hit`, in the file at `path`, as
    /// it is.
    public func isLeftOut(_ hit: SearchHit, in path: String) -> Bool {
        !leftOut.isEmpty && leftOut.contains(SearchPlace(path: path, hit: hit))
    }

    /// How many of the matches listed in the file at `path` a replace
    /// would change.
    public func keptCount(in path: String) -> Int {
        guard let file = files.first(where: { $0.path == path }) else { return 0 }
        guard !leftOut.isEmpty else { return file.hits.count }
        return file.hits.count { !leftOut.contains(SearchPlace(path: path, hit: $0)) }
    }

    /// Whether a replace is to leave the whole file at `path` as it
    /// is: every match listed in it is left out.
    public func isLeftOut(file path: String) -> Bool {
        !leftOut.isEmpty && keptCount(in: path) == 0 && files.contains { $0.path == path }
    }

    /// Whether row `index` is left out: its match, or its whole file.
    public func isLeftOut(row index: Int) -> Bool {
        guard rows.indices.contains(index) else { return false }
        switch rows[index] {
        case .folder: return false
        case let .file(path, _, _): return isLeftOut(file: path)
        case let .hit(path, hit): return isLeftOut(hit, in: path)
        }
    }

    /// Leaves the match in row `index` out of a replace, or takes it
    /// back in. On a file's row, every match of the file: out, unless
    /// they all are already, and then back in.
    public mutating func toggleLeftOut(_ index: Int) {
        guard rows.indices.contains(index) else { return }
        switch rows[index] {
        case let .hit(path, hit):
            let place = SearchPlace(path: path, hit: hit)
            if leftOut.remove(place) == nil { leftOut.insert(place) }
        case .folder:
            return
        case let .file(path, _, _):
            guard let file = files.first(where: { $0.path == path }) else { return }
            let places = file.hits.map { SearchPlace(path: path, hit: $0) }
            if isLeftOut(file: path) {
                leftOut.subtract(places)
            } else {
                leftOut.formUnion(places)
            }
        }
    }

    /// How many of the matches listed a replace is to leave.
    public var leftOutCount: Int {
        guard !leftOut.isEmpty else { return 0 }
        return files.reduce(0) { count, file in
            count + file.hits.count { leftOut.contains(SearchPlace(path: file.path, hit: $0)) }
        }
    }

    /// How many matches a replace would change, and in how many files.
    public var replaceCount: Int { max(0, matchCount - leftOutCount) }
    public var replaceFileCount: Int {
        guard !leftOut.isEmpty else { return matchedFileCount }
        let whole = files.count { file in
            file.hits.allSatisfy { leftOut.contains(SearchPlace(path: file.path, hit: $0)) }
        }
        return max(0, matchedFileCount - whole)
    }

    /// What is left out, as a replace takes it: a file with every
    /// listed match left out is left whole, and any other by where its
    /// left-out matches start. In the order of the files.
    public var leaving: [SearchLeftOut] {
        guard !leftOut.isEmpty else { return [] }
        return files.compactMap { file in
            let left = file.hits.filter { leftOut.contains(SearchPlace(path: file.path, hit: $0)) }
            if left.isEmpty { return nil }
            if left.count == file.hits.count { return SearchLeftOut(path: file.path) }
            return SearchLeftOut(path: file.path, hits: left.map { SearchLeftOut.Hit(line: $0.line, column: $0.column) })
        }
    }

    /// What a replace in the folder at place `folder` among several is
    /// to leave as it is, by paths from that folder. Nothing for the
    /// results of one folder.
    public func leaving(folder: Int) -> [SearchLeftOut] {
        guard isAcrossFolders else { return [] }
        return leaving.compactMap { left in
            guard let (index, relative) = WindowFolders.split(left.path), index == folder else { return nil }
            return SearchLeftOut(path: relative, hits: left.hits)
        }
    }

    /// Leaves out what `places` name: for a search asked again for the
    /// same thing, which keeps what was left out of the one before.
    /// A place with no match at it any more counts for nothing.
    public mutating func leaveOut(_ places: Set<SearchPlace>) {
        leftOut = places
    }

    /// Takes in which files are no longer as they were when they were
    /// searched, by their paths, and with `elsewhere` that a file with
    /// no match in it has changed too. False if that is what was known.
    @discardableResult
    public mutating func markStale(_ paths: [String], elsewhere: Bool = false) -> Bool {
        let now = Set(paths)
        guard now != stale || elsewhere != changedElsewhere else { return false }
        stale = now
        changedElsewhere = elsewhere
        return true
    }

    /// Whether the list may no longer be right: a file listed has
    /// changed since it was searched, or one that had no match has.
    public var isStale: Bool { !stale.isEmpty || changedElsewhere }

    /// The words for a list that may no longer be right.
    public static let staleNotice = "Results may be out of date"
}
