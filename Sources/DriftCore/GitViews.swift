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
        /// The places a file is in conflict.
        case conflict
    }

    /// A side of the changes: the file as it was, or as it is.
    public enum Side: Sendable {
        case old
        case new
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
        /// A line of a place in conflict: ours, what was there before
        /// either side changed it, or theirs.
        case ours
        case base
        case theirs
    }

    /// What can be done to a hunk.
    public enum Action: Equatable, Sendable {
        case stage
        case unstage
        case discard
        /// Settle a place in conflict with our lines, theirs, or ours
        /// and then theirs.
        case takeOurs
        case takeTheirs
        case takeBoth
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
        /// What each stretch of the line is in its language, in
        /// UTF-16 places of `text`: none until the sheet is colored.
        public var colors: [SyntaxStretch] = []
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
    /// The rows of the selected hunk's lines that are chosen, to do
    /// something to those and not the hunk whole. None is the hunk
    /// whole.
    public private(set) var lines: ClosedRange<Int>?
    /// The row choosing started at: the end that stays as the other
    /// is moved.
    private var anchor: Int?
    /// The places the file is in conflict, if that is what is shown.
    public private(set) var conflicts: ConflictSheet?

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

    /// The places `path` is in conflict.
    public init(path: String, conflicts: ConflictSheet) {
        self.path = path
        self.conflicts = conflicts
        lay()
        selection = hunks.isEmpty ? nil : 0
    }

    /// Shows the places in conflict as they are now. The selection
    /// stays at its place in the order, or the last.
    public mutating func update(conflicts: ConflictSheet) {
        let was = selection
        self.conflicts = conflicts
        (lines, anchor) = (nil, nil)
        lay()
        selection = hunks.isEmpty ? nil : min(was ?? 0, hunks.count - 1)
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
        case .conflict: [.takeOurs, .takeTheirs, .takeBoth]
        }
    }

    /// Whether `row` is a line of a hunk some of whose lines can be
    /// chosen: of what is staged or is not, in a file git knows. What
    /// a commit did is only looked at, and a place in conflict and a
    /// file git does not know are dealt with whole.
    private func isLine(_ row: Int) -> Bool {
        guard rows.indices.contains(row), let hunk = rows[row].hunk, hunk.part == .staged || hunk.part == .notStaged,
              diff(of: hunk)?.untracked == false
        else { return false }
        return [.context, .added, .removed].contains(rows[row].kind)
    }

    /// The rows of `hunk`'s lines.
    private func lineRows(of hunk: HunkID) -> ClosedRange<Int>? {
        guard let head = row(of: hunk) else { return nil }
        var last = head
        while last + 1 < rows.count, rows[last + 1].hunk == hunk, rows[last + 1].kind != .hunk { last += 1 }
        return last > head ? head + 1...last : nil
    }

    /// Chooses the line at `row`, and selects its hunk; with
    /// `extending`, every line from where choosing started to it, if
    /// they are of one hunk. A row that is no line chooses none, and
    /// selects its hunk if it has one.
    public mutating func selectLine(_ row: Int, extending: Bool = false) {
        guard isLine(row), let hunk = rows[row].hunk else {
            (lines, anchor) = (nil, nil)
            if rows.indices.contains(row), let hunk = rows[row].hunk { select(hunk) }
            return
        }
        if extending, let anchor, rows[anchor].hunk == hunk {
            lines = min(anchor, row)...max(anchor, row)
        } else {
            anchor = row
            lines = row...row
        }
        if let index = hunks.firstIndex(of: hunk) { selection = index }
    }

    /// Moves the line chosen `delta` lines on within the selected
    /// hunk, stopping at its ends, and with `extending` chooses every
    /// line from where choosing started. With no line chosen yet, the
    /// hunk's first change is.
    public mutating func moveLine(by delta: Int, extending: Bool = false) {
        guard let hunk = selected, let all = lineRows(of: hunk), isLine(all.lowerBound) else { return }
        guard let lines, let anchor else {
            let first = all.first { rows[$0].kind != .context } ?? all.lowerBound
            selectLine(first)
            return
        }
        // The end that moves is the one that is not where it started.
        let moving = lines.lowerBound == anchor ? lines.upperBound : lines.lowerBound
        let to = min(max(moving + delta, all.lowerBound), all.upperBound)
        selectLine(to, extending: extending)
    }

    /// Chooses no lines: the selected hunk whole.
    public mutating func clearLines() {
        (lines, anchor) = (nil, nil)
    }

    /// The chosen lines that are changes, each as which of its hunk's
    /// lines it is, from 0: what git is asked to stage, unstage, or
    /// discard. Empty for the hunk whole.
    public var chosenLines: [Int] {
        guard let lines, let hunk = selected, let all = lineRows(of: hunk) else { return [] }
        return lines.filter { rows[$0].kind != .context }.map { $0 - all.lowerBound }
    }

    /// One side of the changes as one text, to be colored as the
    /// file's language: the lines that side has, a line to each, and
    /// the row each is.
    public func text(of side: Side) -> (text: String, rows: [Int]) {
        let absent: Kind = side == .old ? .added : .removed
        let which = rows.indices.filter { [.context, .added, .removed].contains(rows[$0].kind) && rows[$0].kind != absent }
        return (which.map { rows[$0].text }.joined(separator: "\n"), which)
    }

    /// Colors the rows: `old` is what each stretch of the old side's
    /// text is, and `new` of the new side's, in UTF-16 places of
    /// those texts. A line that did not change is colored as the new
    /// side has it.
    public mutating func color(old: [SyntaxStretch], new: [SyntaxStretch]) {
        for index in rows.indices { rows[index].colors = [] }
        for (side, stretches) in [(Side.old, old), (Side.new, new)] {
            let which = text(of: side).rows
            // Where each of the side's lines starts and ends.
            var starts: [Int] = []
            var offset = 0
            for row in which {
                starts.append(offset)
                offset += rows[row].text.utf16.count + 1
            }
            for stretch in stretches.sorted(by: { $0.range.lowerBound < $1.range.lowerBound }) {
                let at = starts.partitionPoint { $0 <= stretch.range.lowerBound } - 1
                guard at >= 0 else { continue }
                let row = which[at]
                guard side == .new || rows[row].kind == .removed else { continue }
                let length = rows[row].text.utf16.count
                let range = (stretch.range.lowerBound - starts[at])..<min(stretch.range.upperBound - starts[at], length)
                if !range.isEmpty { rows[row].colors.append(SyntaxStretch(range: range, role: stretch.role)) }
            }
        }
    }

    /// Colors the rows with `roles`, which says what each stretch of
    /// a text is: asked once for the old side and once for the new.
    public mutating func color(_ roles: (String) -> [SyntaxStretch]) {
        let old = roles(text(of: .old).text)
        let new = roles(text(of: .new).text)
        color(old: old, new: new)
    }

    /// The changes `hunk` is one of.
    public func diff(of hunk: HunkID) -> Git.FileDiff? {
        switch hunk.part {
        case .staged: staged
        case .notStaged, .commit: notStaged
        case .conflict: nil
        }
    }

    /// The row that heads `hunk`.
    public func row(of hunk: HunkID) -> Int? {
        rows.firstIndex { $0.kind == .hunk && $0.hunk == hunk }
    }

    /// Moves the selection `delta` hunks on, stopping at the ends.
    public mutating func move(by delta: Int) {
        (lines, anchor) = (nil, nil)
        guard !hunks.isEmpty else { return }
        selection = min(max((selection ?? 0) + delta, 0), hunks.count - 1)
    }

    /// Selects `hunk`, if it is there.
    public mutating func select(_ hunk: HunkID) {
        if hunk != selected { (lines, anchor) = (nil, nil) }
        if let index = hunks.firstIndex(of: hunk) { selection = index }
    }

    /// Shows the changes as they are now. The selection stays on its
    /// hunk if it is still there, or the one that has its place in its
    /// part, or the last of that part; failing those, the first hunk.
    public mutating func update(notStaged: Git.FileDiff?, staged: Git.FileDiff?) {
        let was = conflicts == nil ? selected : nil
        self.notStaged = notStaged
        self.staged = staged
        conflicts = nil
        (lines, anchor) = (nil, nil)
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
        if let conflicts {
            layConflicts(conflicts)
            return
        }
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

extension DiffSheet {
    /// Makes the rows of a file in conflict: each place headed like a
    /// hunk, with our lines, what was there before if the file says,
    /// and their lines, each under whose they are.
    fileprivate mutating func layConflicts(_ conflicts: ConflictSheet) {
        rows = [Row(kind: .heading, text: "Conflicts")]
        guard !conflicts.regions.isEmpty else {
            rows.append(Row(kind: .note, text: "No conflict marks are left: stage the file to settle it"))
            return
        }
        for (index, region) in conflicts.regions.enumerated() {
            let id = HunkID(part: .conflict, index: index)
            hunks.append(id)
            rows.append(Row(
                kind: .hunk,
                text: "Conflict \(index + 1) of \(conflicts.regions.count), lines \(region.lines.lowerBound + 1) to \(region.lines.upperBound)",
                hunk: id
            ))
            // The file's line after the mark that opens the place.
            var number = region.lines.lowerBound + 2
            let part = { (rows: inout [Row], title: String, kind: Kind, lines: [String]) in
                rows.append(Row(kind: .note, text: title, hunk: id))
                for line in lines {
                    rows.append(Row(kind: kind, text: line, old: number, hunk: id))
                    number += 1
                }
                // The mark that ends the part.
                number += 1
            }
            part(&rows, region.oursName.isEmpty ? "Ours" : "Ours: \(region.oursName)", .ours, region.ours)
            if let base = region.base { part(&rows, "Before", .base, base) }
            part(&rows, region.theirsName.isEmpty ? "Theirs" : "Theirs: \(region.theirsName)", .theirs, region.theirs)
        }
    }
}

/// A file in conflict, read: the places git marked in it as changed on
/// both sides (`<<<<<<<`, `=======`, `>>>>>>>`, and `|||||||` before
/// what was there if git was told to say), each of which is settled by
/// itself, by putting our lines, theirs, or both in place of the marks
/// and all between them.
public struct ConflictSheet: Equatable, Sendable {
    /// One place in conflict.
    public struct Region: Equatable, Sendable {
        /// The file's lines it takes, from 0, marks and all.
        public var lines: Range<Int>
        public var ours: [String]
        /// What was there before either side changed it, if the file
        /// says.
        public var base: [String]?
        public var theirs: [String]
        /// What git calls each side beside its mark: `HEAD`, a branch.
        public var oursName: String
        public var theirsName: String
    }

    /// Which lines settle a place.
    public enum Take: Sendable {
        case ours
        case theirs
        /// Ours and then theirs.
        case both
    }

    /// The file's text.
    public let text: String
    public private(set) var regions: [Region] = []
    /// The file's lines, each without its line feed.
    private var all: [String] = []

    public init(_ text: String) {
        self.text = text
        all = text.components(separatedBy: "\n")
        /// What follows `mark` at the start of `line`, if it starts
        /// with it and a space or is it alone.
        func named(_ line: String, _ mark: String) -> String? {
            let line = line.hasSuffix("\r") ? String(line.dropLast()) : line
            if line == mark { return "" }
            return line.hasPrefix(mark + " ") ? String(line.dropFirst(mark.count + 1)) : nil
        }
        enum Part {
            case ours, base, theirs
        }
        var open: (start: Int, region: Region, part: Part)?
        for (number, line) in all.enumerated() {
            if let name = named(line, "<<<<<<<") {
                // A mark that opens inside another: the first was text.
                open = (number, Region(lines: number..<number, ours: [], base: nil, theirs: [], oursName: name, theirsName: ""), .ours)
                continue
            }
            guard var now = open else { continue }
            if now.part == .ours, named(line, "|||||||") != nil {
                now.region.base = []
                now.part = .base
            } else if now.part != .theirs, named(line, "=======") == "" {
                now.part = .theirs
            } else if now.part == .theirs, let name = named(line, ">>>>>>>") {
                now.region.theirsName = name
                now.region.lines = now.start..<number + 1
                regions.append(now.region)
                open = nil
                continue
            } else {
                switch now.part {
                case .ours: now.region.ours.append(line)
                case .base: now.region.base?.append(line)
                case .theirs: now.region.theirs.append(line)
                }
            }
            open = now
        }
    }

    /// The edit that settles place `region` with `take`: the stretch
    /// of the text to replace, in UTF-16 places, and what goes there.
    /// Nil if there is no such place.
    public func edit(_ region: Int, taking take: Take) -> (range: Range<Int>, text: String)? {
        guard regions.indices.contains(region) else { return nil }
        let place = regions[region]
        let start = all[..<place.lines.lowerBound].reduce(0) { $0 + $1.utf16.count + 1 }
        let length = all[place.lines].reduce(0) { $0 + $1.utf16.count + 1 }
        // The last line of the file has no line feed after it.
        let ended = place.lines.upperBound < all.count
        let kept: [String] = switch take {
        case .ours: place.ours
        case .theirs: place.theirs
        case .both: place.ours + place.theirs
        }
        var put = kept.map { $0 + "\n" }.joined()
        if !ended, put.hasSuffix("\n") { put.removeLast() }
        return (start..<start + length - (ended ? 0 : 1), put)
    }

    /// The whole text with place `region` settled with `take`.
    public func settled(_ region: Int, taking take: Take) -> String? {
        guard let edit = edit(region, taking: take) else { return nil }
        return (text as NSString).replacingCharacters(in: NSRange(edit.range), with: edit.text)
    }
}

extension Git.Log {
    /// Puts the page `next` after this one: its commits and their rows
    /// of the graph, which it was asked for with what this was
    /// `waiting` for, and what the graph is waiting for now.
    public mutating func append(_ next: Git.Log) {
        commits += next.commits
        graph += next.graph
        waiting = next.waiting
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
