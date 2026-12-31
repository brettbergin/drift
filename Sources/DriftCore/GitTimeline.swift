import Foundation

/// The order Git returned is also the paging cursor. Filtering works on
/// indices into that order, never on the graph passed to the next page.
public struct GitTimeline {
    public private(set) var log = Git.Log(commits: [], graph: [])
    public private(set) var columns = 0
    private var searchText: [String] = []
    private var dates: [String] = []
    private var terms: [String] = []
    private var matches: [Int] = []

    public init() {}

    public var filtered: Bool { !terms.isEmpty }
    public var count: Int { filtered ? matches.count : log.commits.count }

    /// Reuse the list's search, graph-free layout and selection. Each
    /// reflog row describes a checkout event. Only git.show can supply
    /// its actual commit message, parents and author.
    public static func reflog(_ entries: [Git.ReflogEntry]) -> Git.Log {
        Git.Log(commits: entries.map {
            Git.Commit(id: $0.commit, parents: [], author: "", email: "", time: $0.time, refs: [$0.name], subject: $0.what)
        }, graph: [])
    }

    public mutating func append(_ page: Git.Log) {
        let start = log.commits.count
        log.append(page)
        for row in page.graph { columns = max(columns, row.width) }
        for (offset, commit) in page.commits.enumerated() {
            let day = Git.day(commit.time)
            dates.append(day)
            let fields = [commit.subject, commit.id, commit.author, commit.email, day] + commit.refs
            let text = fields.joined(separator: "\n").lowercased()
            searchText.append(text)
            if filtered && accepts(text) { matches.append(start + offset) }
        }
    }

    public mutating func filter(_ query: String) {
        let words = query.lowercased().split(whereSeparator: \.isWhitespace).map(String.init)
        guard words != terms else { return }
        terms = words
        matches = filtered ? searchText.indices.filter { accepts(searchText[$0]) } : []
    }

    private func accepts(_ text: String) -> Bool {
        terms.allSatisfy { text.contains($0) }
    }

    private func index(_ row: Int) -> Int? {
        guard (0..<count).contains(row) else { return nil }
        return filtered ? matches[row] : row
    }

    public func commit(at row: Int) -> Git.Commit? {
        index(row).map { log.commits[$0] }
    }

    public func date(at row: Int) -> String {
        index(row).map { dates[$0] } ?? ""
    }

    public func graph(at row: Int) -> Git.GraphRow? {
        guard !filtered, log.graph.indices.contains(row) else { return nil }
        return log.graph[row]
    }

    /// The same ID may appear in the reflog several times.
    public func position(of row: Git.Commit) -> Int? {
        if filtered { return matches.firstIndex { log.commits[$0] == row } }
        return log.commits.firstIndex(of: row)
    }

    public func position(of id: String) -> Int? {
        if filtered { return matches.firstIndex { log.commits[$0].id == id } }
        return log.commits.firstIndex { $0.id == id }
    }
}
