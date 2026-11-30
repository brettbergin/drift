/// What a search has found, as a list shows it: a row for each file
/// with matches and, under it, a row for each match; which row is
/// selected; and one line saying how it went.
///
/// A search hands its results over a few at a time. `add` takes each
/// lot, and `received` is where to ask the search from next.
public struct SearchResults {
    /// One row of the list.
    public enum Row: Equatable, Sendable {
        /// A file with matches: its path, how many, and whether its
        /// matches are put away.
        case file(path: String, count: Int, isCollapsed: Bool)
        /// One match, and the file it is in.
        case hit(path: String, hit: SearchHit)
    }

    /// The files with matches, in the order they came.
    public private(set) var files: [SearchFile] = []
    /// The rows in view, top to bottom.
    public private(set) var rows: [Row] = []
    /// Which of `rows` is selected.
    public private(set) var selection: Int?
    /// Whether the search is over.
    public private(set) var isDone = false
    private var collapsed: Set<String> = []
    private var matches = 0
    private var matchedFiles = 0
    private var truncated = false
    private var started = false

    public init() {}

    /// How many files with matches have been taken in: where to ask the
    /// search from for what is new.
    public var received: Int { files.count }

    /// How many matches the search has found, and in how many files.
    public var matchCount: Int { matches }
    public var matchedFileCount: Int { matchedFiles }
    /// Whether the search stopped at its limit with more to find.
    public var isTruncated: Bool { truncated }

    /// The paths of the files with matches.
    public var paths: [String] { files.map(\.path) }

    /// The match the selection is on, and its file. Nil on a file's
    /// row, and with nothing selected.
    public var selectedHit: (path: String, hit: SearchHit)? {
        guard let selection, case let .hit(path, hit) = rows[selection] else { return nil }
        return (path, hit)
    }

    /// Forgets everything: a new search is starting.
    public mutating func reset() {
        self = SearchResults()
    }

    /// Takes in what a search has found since it was last asked.
    public mutating func add(_ progress: SearchProgress) {
        started = true
        files += progress.files
        matches = progress.matches
        matchedFiles = progress.matchedFiles
        truncated = progress.truncated
        isDone = progress.done
        rebuild()
    }

    /// What the selection is on, to find it again when the rows move:
    /// a file's row, or a match by its file and its place among that
    /// file's matches.
    private func selectedPlace() -> (path: String, hit: SearchHit?)? {
        guard let selection else { return nil }
        switch rows[selection] {
        case let .file(path, _, _): return (path, nil)
        case let .hit(path, hit): return (path, hit)
        }
    }

    private mutating func rebuild() {
        let place = selectedPlace()
        rows = []
        for file in files {
            let isCollapsed = collapsed.contains(file.path)
            rows.append(.file(path: file.path, count: file.hits.count, isCollapsed: isCollapsed))
            if !isCollapsed {
                rows += file.hits.map { .hit(path: file.path, hit: $0) }
            }
        }
        guard let place else { return }
        // On its match if that is in view, or else on its file.
        selection = rows.firstIndex { row in
            if case let .hit(path, hit) = row { return path == place.path && hit == place.hit }
            return false
        } ?? rows.firstIndex { row in
            if case let .file(path, _, _) = row { return path == place.path }
            return false
        }
    }

    /// Puts the matches of the file in row `index` away, or brings them
    /// back. Nothing for a match's row.
    public mutating func toggle(_ index: Int) {
        guard rows.indices.contains(index), case let .file(path, _, _) = rows[index] else { return }
        if collapsed.contains(path) {
            collapsed.remove(path)
        } else {
            collapsed.insert(path)
        }
        rebuild()
    }

    /// Selects row `index`.
    public mutating func select(_ index: Int) {
        if rows.indices.contains(index) { selection = index }
    }

    /// Moves the selection up or down, stopping at the ends. With
    /// nothing selected, the first match is.
    public mutating func moveSelection(by delta: Int) {
        guard !rows.isEmpty else { return }
        guard let selection else {
            self.selection = rows.firstIndex { row in
                if case .hit = row { return true }
                return false
            } ?? 0
            return
        }
        self.selection = min(max(0, selection + delta), rows.count - 1)
    }

    /// One line saying how the search went, or is going. Empty before
    /// there has been a search.
    public var summary: String {
        guard started else { return "" }
        if matches == 0 { return isDone ? "No results" : "Looking..." }
        let results = "\(matches) result\(matches == 1 ? "" : "s")"
        let inFiles = "\(matchedFiles) file\(matchedFiles == 1 ? "" : "s")"
        if truncated { return "The first \(results), in \(inFiles); there are more" }
        return "\(results) in \(inFiles)" + (isDone ? "" : ", still looking")
    }
}
