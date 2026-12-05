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
    /// The matches a replace is to leave as they are, by where each
    /// is (`toggleLeftOut`).
    public internal(set) var leftOut: Set<SearchPlace> = []
    /// The files that are no longer as they were when they were
    /// searched, by their paths (`markStale`).
    public internal(set) var stale: Set<String> = []
    /// Whether a file the search found nothing in has changed since:
    /// it may match now, and is not in the list to say so.
    public internal(set) var changedElsewhere = false
    private var collapsed: Set<String> = []
    private var matches = 0
    private var matchedFiles = 0
    private var truncated = false
    private var started = false

    public init() {}

    /// Places a language server gave, as the results of a search: by
    /// file in the order the files first came, each file's places in
    /// the order of its text. A file under `root` is named from there,
    /// as a search names it; one outside it by its whole path.
    public init(places: [LanguageServers.Location], under root: String?) {
        let prefix = root.map { $0.hasSuffix("/") ? $0 : $0 + "/" }
        func named(_ path: String) -> String {
            guard let prefix, path.hasPrefix(prefix) else { return path }
            return String(path.dropFirst(prefix.count))
        }
        var order: [String] = []
        var byFile: [String: [SearchHit]] = [:]
        for place in places {
            let path = named(place.path)
            if byFile[path] == nil { order.append(path) }
            // What is on one line is that long; what runs on is taken
            // to the end of the line it starts on.
            let text = place.text ?? ""
            let length = place.endLine == place.line
                ? Int(place.endColumn) - Int(place.column)
                : text.utf16.count - (place.textColumn ?? 0)
            byFile[path, default: []].append(SearchHit(
                line: place.line, column: place.column, length: max(0, length), text: text,
                textColumn: place.textColumn ?? 0, replaced: nil
            ))
        }
        let files = order.map { path in
            SearchFile(path: path, hits: (byFile[path] ?? []).sorted { ($0.line, $0.column) < ($1.line, $1.column) })
        }
        add(SearchProgress(
            files: files, done: true, cancelled: false, truncated: false, searchedFiles: files.count,
            matchedFiles: files.count, matches: places.count
        ))
    }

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
        // What a replace would leave, when it would leave any.
        let left = leftOutCount
        let leaving = left == 0 ? "" : ", \(left) left out"
        if truncated { return "The first \(results), in \(inFiles); there are more\(leaving)" }
        return "\(results) in \(inFiles)" + leaving + (isDone ? "" : ", still looking")
    }
}
