import Foundation

// What the views of git show, worked out with no window: a file's
// changes a row at a time (`DiffSheet`), a file's lines in runs by who
// last changed them (`BlameSheet`), and the lines of the log's graph
// (`Git.GraphRow.strokes`).

/// A file's changes as the diff view shows them, a row at a time: what
/// is staged, then what is not, each under a heading, with a row for
/// each hunk and one for each of its lines; or what one commit did to
/// the file. Which hunk is selected is kept here too, so that it stays
/// near where it was when the changes are read again.
public struct DiffSheet: Equatable, Sendable {
    /// Which changes a hunk is one of.
    public enum Part: Hashable, Sendable {
        /// The index against the last commit.
        case staged
        /// The folder against the index.
        case notStaged
        /// What a commit did: only looked at.
        case commit
    }

    /// What a row is.
    public enum Kind: String, Equatable, Sendable {
        /// The name of a part.
        case heading
        /// The first line of a hunk, as git writes it.
        case hunk
        case context
        case added
        case removed
        /// Something said in place of lines: that there are none.
        case note
    }

    /// What can be done to a hunk.
    public enum Action: Equatable, Sendable {
        case stage
        case unstage
        case discard
    }

    /// A hunk: its part, and which of the part's hunks it is, from 0.
    public struct HunkID: Hashable, Sendable {
        public var part: Part
        public var index: Int

        public init(part: Part, index: Int) {
            self.part = part
            self.index = index
        }
    }

    /// One row.
    public struct Row: Equatable, Sendable {
        public var kind: Kind
        public var text: String
        /// The line's number on the old side and on the new, from 1:
        /// a removed line has only the first, an added line only the
        /// second.
        public var old: Int?
        public var new: Int?
        /// What changed inside the line, in UTF-16 places of `text`.
        public var marks: [Range<Int>] = []
        /// The hunk the row is in, or heads. None for a heading.
        public var hunk: HunkID?
    }

    /// The file, from the repository's top.
    public var path: String
    /// The changes shown: what is not staged and what is, or what a
    /// commit did, as `notStaged`.
    public private(set) var notStaged: Git.FileDiff?
    public private(set) var staged: Git.FileDiff?
    /// The commit whose changes these are, if they are a commit's.
    public private(set) var commit: String?
    public private(set) var rows: [Row] = []
    /// Every hunk, in the order shown.
    public private(set) var hunks: [HunkID] = []
    /// Which of `hunks` is selected. None only while there is none.
    public private(set) var selection: Int?

    /// What is not staged of `path`, and what is.
    public init(path: String, notStaged: Git.FileDiff?, staged: Git.FileDiff?) {
        self.path = path
        update(notStaged: notStaged, staged: staged)
    }

    /// What `commit` did to `path`.
    public init(path: String, commit: String, diff: Git.FileDiff) {
        self.path = path
        self.commit = commit
        notStaged = diff
        lay()
        selection = hunks.isEmpty ? nil : 0
    }

    /// The selected hunk.
    public var selected: HunkID? {
        selection.map { hunks[$0] }
    }

    /// What can be done to `hunk`: what is not staged is staged or
    /// thrown away, what is staged is unstaged, and what a commit did
    /// is only looked at.
    public func actions(for hunk: HunkID) -> [Action] {
        switch hunk.part {
        case .notStaged: [.stage, .discard]
        case .staged: [.unstage]
        case .commit: []
        }
    }

    /// The changes `hunk` is one of.
    public func diff(of hunk: HunkID) -> Git.FileDiff? {
        hunk.part == .staged ? staged : notStaged
    }

    /// The row that heads `hunk`.
    public func row(of hunk: HunkID) -> Int? {
        rows.firstIndex { $0.kind == .hunk && $0.hunk == hunk }
    }

    /// Moves the selection `delta` hunks on, stopping at the ends.
    public mutating func move(by delta: Int) {
        guard !hunks.isEmpty else { return }
        selection = min(max((selection ?? 0) + delta, 0), hunks.count - 1)
    }

    /// Selects `hunk`, if it is there.
    public mutating func select(_ hunk: HunkID) {
        if let index = hunks.firstIndex(of: hunk) { selection = index }
    }

    /// Shows the changes as they are now. The selection stays on its
    /// hunk if it is still there, or the one that has its place in its
    /// part, or the last of that part; failing those, the first hunk.
    public mutating func update(notStaged: Git.FileDiff?, staged: Git.FileDiff?) {
        let was = selected
        self.notStaged = notStaged
        self.staged = staged
        lay()
        guard !hunks.isEmpty else {
            selection = nil
            return
        }
        guard let was else {
            selection = 0
            return
        }
        let inPart = hunks.indices.filter { hunks[$0].part == was.part }
        selection = hunks.firstIndex(of: was) ?? inPart.last { hunks[$0].index <= was.index } ?? inPart.first ?? 0
    }

    /// A hunk's first line as git writes it: a count of one is left
    /// out.
    static func header(_ hunk: Git.Hunk) -> String {
        func side(_ start: Int, _ count: Int) -> String { count == 1 ? "\(start)" : "\(start),\(count)" }
        let section = hunk.section.isEmpty ? "" : " \(hunk.section)"
        return "@@ -\(side(hunk.oldStart, hunk.oldCount)) +\(side(hunk.newStart, hunk.newCount)) @@\(section)"
    }

    /// Makes the rows and the list of hunks from the changes.
    private mutating func lay() {
        rows = []
        hunks = []
        var parts: [(Part, String, Git.FileDiff)] = []
        if let commit, let notStaged {
            parts = [(.commit, commit, notStaged)]
        } else {
            if let staged, !staged.hunks.isEmpty || staged.binary { parts.append((.staged, "Staged", staged)) }
            if let notStaged, !notStaged.hunks.isEmpty || notStaged.binary { parts.append((.notStaged, "Changes", notStaged)) }
        }
        guard !parts.isEmpty else {
            rows = [Row(kind: .note, text: "No changes")]
            return
        }
        for (part, title, diff) in parts {
            rows.append(Row(kind: .heading, text: title))
            if diff.binary {
                rows.append(Row(kind: .note, text: "Not text: there are no lines to show"))
                continue
            }
            if diff.hunks.isEmpty { rows.append(Row(kind: .note, text: "No changes")) }
            for (index, hunk) in diff.hunks.enumerated() {
                let id = HunkID(part: part, index: index)
                hunks.append(id)
                rows.append(Row(kind: .hunk, text: Self.header(hunk), hunk: id))
                var (old, new) = (hunk.oldStart, hunk.newStart)
                for line in hunk.lines {
                    var row = Row(kind: .context, text: line.text, marks: line.marks, hunk: id)
                    switch line.kind {
                    case .context:
                        (row.old, row.new) = (old, new)
                        old += 1
                        new += 1
                    case .removed:
                        row.kind = .removed
                        row.old = old
                        old += 1
                    case .added:
                        row.kind = .added
                        row.new = new
                        new += 1
                    }
                    rows.append(row)
                }
            }
        }
    }
}

/// A run of a file's lines that one commit last changed.
public struct BlameRun: Equatable, Sendable {
    /// Its lines, from 0.
    public var lines: Range<Int>
    public var commit: String
    /// Whether it is in a commit at all: not, for what has not been
    /// committed.
    public var committed: Bool
    public var author: String
    /// When the commit was made, in seconds since 1970.
    public var time: Int64
    /// The first line of the commit's message.
    public var summary: String
}

/// A file's lines in runs, each run the lines one commit last changed
/// that are next to each other. What is written beside a run says
/// whose it is on its first line, and what the commit was on its
/// second.
public struct BlameSheet: Equatable, Sendable {
    public private(set) var runs: [BlameRun] = []

    /// What git said of each line, in order.
    public init(_ lines: [Git.BlameLine]) {
        for line in lines.sorted(by: { $0.line < $1.line }) {
            let number = Int(line.line)
            if var last = runs.last, last.commit == line.commit, last.committed == line.committed, last.lines.upperBound == number {
                last.lines = last.lines.lowerBound..<number + 1
                runs[runs.count - 1] = last
            } else {
                runs.append(BlameRun(
                    lines: number..<number + 1, commit: line.commit, committed: line.committed, author: line.author,
                    time: line.time, summary: line.summary
                ))
            }
        }
    }

    /// The run line `line` (from 0) is in.
    public func run(at line: Int) -> BlameRun? {
        let at = runs.partitionPoint { $0.lines.upperBound <= line }
        return at < runs.count && runs[at].lines.contains(line) ? runs[at] : nil
    }

    /// Whether line `line` is the first of its run.
    public func startsRun(_ line: Int) -> Bool {
        run(at: line)?.lines.lowerBound == line
    }

    /// What is written beside line `line`: on a run's first line its
    /// commit's short name, who made it, and the day, where the
    /// person is; on its second, the commit's first line. Lines in no
    /// commit say so on their first.
    public func gutter(at line: Int, in zone: TimeZone = .current) -> String {
        guard let run = run(at: line) else { return "" }
        switch line - run.lines.lowerBound {
        case 0 where !run.committed: return "Not committed yet"
        case 0: return "\(run.commit.prefix(7))  \(run.author)  \(Git.day(run.time, in: zone))"
        case 1 where run.committed: return run.summary
        default: return ""
        }
    }
}

private extension Array {
    /// The index of the first element that `before` is false of, all
    /// those before it being true of it.
    func partitionPoint(_ before: (Element) -> Bool) -> Int {
        var (low, high) = (0, count)
        while low < high {
            let middle = (low + high) / 2
            if before(self[middle]) { low = middle + 1 } else { high = middle }
        }
        return low
    }
}

extension Git.GraphRow {
    /// Where a stroke of the graph starts or ends, down a row: its top,
    /// the commit's dot, or its bottom.
    public enum Level: Sendable {
        case top
        case middle
        case bottom
    }

    /// A line of the graph inside one row, from a column at one level
    /// to a column at another.
    public struct Stroke: Equatable, Sendable {
        public var fromColumn: Int
        public var fromLevel: Level
        public var toColumn: Int
        public var toLevel: Level

        public init(from fromColumn: Int, _ fromLevel: Level, to toColumn: Int, _ toLevel: Level) {
            self.fromColumn = fromColumn
            self.fromLevel = fromLevel
            self.toColumn = toColumn
            self.toLevel = toLevel
        }
    }

    /// The row's strokes: each line passing straight down, each line
    /// coming into the commit from the top, and each line going on
    /// from it to the bottom. A line keeps its column, so a line that
    /// passes is straight.
    public var strokes: [Stroke] {
        through.map { Stroke(from: $0, .top, to: $0, .bottom) }
            + joins.map { Stroke(from: $0, .top, to: column, .middle) }
            + forks.map { Stroke(from: column, .middle, to: $0, .bottom) }
    }

    /// How many columns the row needs.
    public var width: Int {
        ([column] + joins + through + forks).max().map { $0 + 1 } ?? 1
    }
}
