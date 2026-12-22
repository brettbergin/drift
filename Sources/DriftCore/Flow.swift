import Foundation

// Flow: the ways, by calls, from where a stranger's data comes into a
// folder's code to where it must not reach unchecked. The engine finds
// them (`flow.*`, docs/flow.md); this is what it found, as the shell
// holds it, says it, and lists it.
//
// It is reachability, not proof: a path says calls lead from a source
// to a sink, and how each step of it was worked out. Nothing here
// words one as a finding that data arrives.

/// What flow finds, and how it is said.
public enum Flow {
    /// Where something is in a file. Lines count from 0, and columns
    /// are UTF-16 units.
    public struct Place: Decodable, Equatable, Sendable {
        public var line: UInt64
        public var column: UInt64
        public var endLine: UInt64
        public var endColumn: UInt64

        /// Where it starts.
        public var start: TextPosition { TextPosition(line: line, column: column) }
    }

    /// One end of a path: its source, or its sink.
    public struct End: Decodable, Equatable, Sendable {
        /// The rule that makes the place what it is, and its kind.
        public var rule: String
        public var kind: String
        public var file: String
        /// The function it is in: empty for one with no name, nil for
        /// what is in no function.
        public var function: String?
        /// Where that function is, if it is in one.
        public var functionAt: Place?
        public var at: Place
        /// Its line, to show: without the space around it, and cut
        /// short if it is long.
        public var text: String
        /// How much space was taken from the start of its line to
        /// show it, in UTF-16 units. Nil from an engine that did not
        /// say.
        public var indent: UInt64?
    }

    /// What a hop is.
    public enum HopKind: String, Decodable, Sendable {
        /// What the caller has, the function called is handed.
        case calls
        /// What the function called has, it hands back to the caller.
        case returns
        /// What a function has, one written inside it can see.
        case encloses
    }

    /// How a hop was worked out: by `name` (the function called is one
    /// of `candidates` of that name, all in the calling file if
    /// `sameFile`), by `import` (one of `candidates` of the name in the
    /// file it is imported from), by `server` (one of `candidates` a
    /// language server named), or as `written` (one function is inside
    /// another).
    public struct Resolved: Decodable, Equatable, Sendable {
        public var how: String
        public var candidates: Int?
        public var sameFile: Bool?
    }

    /// One step of a path.
    public struct Hop: Decodable, Equatable, Sendable {
        public var kind: HopKind
        /// The file the call, or the inner function, is written in,
        /// and where.
        public var file: String
        public var at: Place
        /// Its line, to show.
        public var text: String
        /// How much space was taken from the start of its line to
        /// show it, in UTF-16 units. Nil from an engine that did not
        /// say.
        public var indent: UInt64?
        /// The functions it goes from and to: empty for one with no
        /// name, nil for the top of a file.
        public var from: String?
        public var to: String?
        /// Where the function it goes to is.
        public var toFile: String
        public var toAt: Place
        public var resolved: Resolved
        /// How far to trust it, from 0 to 1.
        public var confidence: Double
    }

    /// A way from a source to a sink.
    public struct Path: Decodable, Equatable, Sendable {
        public var source: End
        public var hops: [Hop]
        public var sink: End
        /// How far to trust the whole of it.
        public var confidence: Double
        /// What it is known by from one look to the next: the rule at
        /// each end and the functions it goes through, not where any of
        /// it is. Nil from an engine that does not say.
        public var fingerprint: String? = nil
        /// What a person has said of it, if anything.
        public var review: Review? = nil
        /// How it stands against a change, if the look was compared
        /// with what the folder was before one.
        public var changed: Changed? = nil
    }

    /// How a path stands against a change to the folder.
    public struct Changed: Decodable, Equatable, Sendable {
        /// Whether a step of it is on a line the change wrote.
        public var touched: Bool
        /// Whether no path of its fingerprint was there before.
        public var new: Bool

        public init(touched: Bool, new: Bool) {
            self.touched = touched
            self.new = new
        }
    }

    /// What a look was compared with: the name asked for (`HEAD`, or a
    /// branch) and the commit that came to.
    public struct Since: Decodable, Equatable, Sendable {
        public var name: String
        public var commit: String

        public init(name: String, commit: String) {
            self.name = name
            self.commit = commit
        }
    }

    /// What to ask of one function in place of the rules' ends: what
    /// reaches it, or where what it has goes.
    public struct Ask: Encodable, Equatable, Sendable {
        public enum What: String, Codable, Sendable {
            /// What reaches it: it is the one sink.
            case reaches
            /// Where what it has goes: it is the one source.
            case goes
        }

        public var what: What
        /// Its file, from the folder's root.
        public var file: String
        /// A place in it: the function is the innermost one this is in.
        public var line: UInt64
        public var column: UInt64
        /// Its name, if it is known: then it is the function of that
        /// name nearest the line, wherever the place now is.
        public var name: String?

        public init(what: What, file: String, line: UInt64, column: UInt64, name: String? = nil) {
            self.what = what
            self.file = file
            self.line = line
            self.column = column
            self.name = name
        }
    }

    /// The one function a look was asked about.
    public struct Asked: Decodable, Equatable, Sendable {
        public var what: Ask.What
        public var file: String
        /// Its name. Empty if it has none.
        public var function: String
        /// Where its name is.
        public var at: Place

        /// What was asked, and how many paths answer it: "What reaches
        /// run_query: 2 paths". By calls, as every path is.
        public func said(_ paths: Int) -> String {
            let name = function.isEmpty ? "this function" : function
            let count = switch paths {
            case 0: "no paths"
            case 1: "1 path"
            default: "\(paths) paths"
            }
            return switch what {
            case .reaches: "What reaches \(name): \(count)"
            case .goes: "Where \(name) goes: \(count)"
            }
        }

        /// The same asked again: of the function of its name nearest
        /// where it was, so that lines written above it do not lose it.
        public var again: Ask {
            Ask(what: what, file: file, line: at.line, column: at.column, name: function.isEmpty ? nil : function)
        }
    }

    /// Those of `paths` a change touches: a step on a line it wrote,
    /// or a path that was not there before it. None of paths that were
    /// not compared.
    public static func touchedByChange(_ paths: [Path]) -> [Path] {
        paths.filter { $0.changed?.touched == true || $0.changed?.new == true }
    }

    /// What was said of a path.
    public enum Verdict: String, Codable, Sendable {
        /// Looked at, and fine.
        case fine
        /// Looked at, and to be fixed.
        case fix

        /// As a sentence says it.
        public var said: String {
            switch self {
            case .fine: "fine"
            case .fix: "needs fixing"
            }
        }
    }

    /// A verdict on a path, and why: the note is empty if nothing was
    /// said.
    public struct Review: Decodable, Equatable, Sendable {
        public var verdict: Verdict
        public var note: String

        public init(verdict: Verdict, note: String = "") {
            self.verdict = verdict
            self.note = note
        }
    }

    /// What saying something of a path did: the file it is kept in, and
    /// whether the file changed.
    public struct Reviewed: Decodable, Equatable, Sendable {
        public var path: String
        public var changed: Bool
    }

    /// What a step of a path is.
    public enum StepKind: Equatable, Sendable {
        case source
        case hop
        case sink
    }

    /// A step of a path, as a list shows it: what it is, what is to be
    /// said of it, where it is, and its line.
    public struct Step: Equatable, Sendable {
        public var kind: StepKind
        public var title: String
        public var detail: String
        public var file: String
        public var at: Place
        public var text: String
        /// How much space was taken from the start of its line to
        /// show it as `text`, in UTF-16 units. Nil if that is not
        /// known.
        public var indent: UInt64?

        /// Where it is, as a person writes it: `app.py:7`.
        public var place: String { "\(file):\(at.line + 1)" }

        /// The part of `text` it is, in UTF-16 units of `text`: to the
        /// end of `text` if it goes on past its line, and only as much
        /// as is shown of a line cut short. Nil if that is not known,
        /// or none of it is shown.
        public var shownSpan: Range<Int>? {
            guard let indent, at.column >= indent else { return nil }
            let length = text.utf16.count
            let start = Int(clamping: at.column - indent)
            let end = at.endLine > at.line ? length : min(length, Int(clamping: at.endColumn) - Int(clamping: indent))
            return start < end ? start..<end : nil
        }
    }

    /// A function as a sentence names it: its name, or what it is if
    /// it has none.
    static func named(_ function: String?) -> String {
        switch function {
        case nil: "the top of the file"
        case "": "a function with no name"
        case let name?: name
        }
    }

    /// Where an end of a path is, as a sentence says it: "in search".
    static func placed(_ end: End) -> String {
        end.function == nil ? "at the top of the file" : "in \(named(end.function))"
    }
}

extension Flow.Hop {
    /// What the hop does, and to what: "Calls run".
    public var title: String {
        let does = switch kind {
        case .calls: "Calls"
        case .returns: "Hands back to"
        case .encloses: "Encloses"
        }
        return "\(does) \(Flow.named(to))"
    }

    /// How it was worked out, in a few words.
    public var workedOut: String {
        if resolved.how == "import" {
            let many = resolved.candidates ?? 1
            return many == 1
                ? "by import: the function of that name in the file it is imported from"
                : "by import: one of \(many) functions of that name in the file it is imported from"
        }
        if resolved.how == "server" {
            let many = resolved.candidates ?? 1
            return many == 1
                ? "by the language server: the function it says is called"
                : "by the language server: one of \(many) functions it says may be called"
        }
        guard resolved.how == "name" else { return "written inside it" }
        let here = resolved.sameFile == true
        switch (resolved.candidates ?? 1, here) {
        case (1, true): return "by name: the function of that name in this file"
        case (1, false): return "by name: the only function of that name"
        case let (many, true): return "by name: one of \(many) functions of that name in this file"
        case let (many, false): return "by name: one of \(many) functions of that name"
        }
    }
}

extension Flow.Path {
    /// What the path is called: where it starts, and where it ends.
    public var title: String { "\(source.rule) to \(sink.rule)" }

    /// What its row in a list is called, grouped `grouping`'s way: what
    /// the group's heading does not already say. Under a kind, where it
    /// starts and ends ("app.py:7 to db.py:2", or "app.py:7 to line 12"
    /// in one file); under a sink, its source's rule and then that;
    /// under the file it ends in, its kind, where it starts, and the
    /// line it ends on. Not grouped, its title.
    public func rowTitle(_ grouping: FlowGrouping) -> String {
        func name(_ file: String) -> String {
            file.split(separator: "/", omittingEmptySubsequences: false).last.map(String.init) ?? file
        }
        switch grouping {
        case .none:
            return title
        case .sink:
            return "\(source.rule): \(rowTitle(.kind))"
        case .kind:
            let from = "\(name(source.file)):\(source.at.line + 1)"
            return source.file == sink.file
                ? "\(from) to line \(sink.at.line + 1)"
                : "\(from) to \(name(sink.file)):\(sink.at.line + 1)"
        case .file:
            return "\(title): \(name(source.file)):\(source.at.line + 1) to line \(sink.at.line + 1)"
        }
    }

    /// How long it is and how far to trust it, in a few words.
    public var summary: String {
        let hopped = switch hops.count {
        case 0: "in one function"
        case 1: "1 hop"
        default: "\(hops.count) hops"
        }
        // A path all on one line is said to be: stepping through it
        // moves along the line, not from line to line.
        let long = isOnOneLine ? "\(hopped), on one line" : hopped
        // To two places, as the engine's own report says it.
        let hundredths = Int((confidence * 100).rounded())
        // A path that is listed is trusted some, however little.
        if hundredths == 0 { return "\(long), trust under 0.01" }
        let cents = hundredths % 100
        return "\(long), trust \(hundredths / 100).\(cents < 10 ? "0" : "")\(cents)"
    }

    /// Whether every step of it is on one line of one file.
    public var isOnOneLine: Bool {
        let steps = steps
        return steps.allSatisfy { $0.file == source.file && $0.at.line == source.at.line && $0.at.endLine == source.at.line }
    }

    /// What was said of it, in a few words: "fine: checked first". Nil
    /// if nothing was.
    public var reviewSaid: String? {
        guard let review else { return nil }
        let note = review.note.trimmingCharacters(in: .whitespacesAndNewlines)
        return note.isEmpty ? review.verdict.said : "\(review.verdict.said): \(note)"
    }

    /// What a list says under its title: how long it is, how far to
    /// trust it, and what was said of it.
    public var listedSummary: String {
        ([summary] + [changedSaid, reviewSaid].compactMap(\.self)).joined(separator: ", ")
    }

    /// How it stands against the change the look was compared with, in
    /// a few words. Nil if the look was not compared, or the change
    /// does not touch it.
    public var changedSaid: String? {
        guard let changed else { return nil }
        let said = [changed.new ? "new" : nil, changed.touched ? "on changed lines" : nil].compactMap(\.self)
        return said.isEmpty ? nil : said.joined(separator: ", ")
    }

    /// Whether it is the same path as `other`, whatever was said of
    /// either.
    func isSame(as other: Flow.Path) -> Bool {
        var mine = self, theirs = other
        (mine.review, mine.changed) = (nil, nil)
        (theirs.review, theirs.changed) = (nil, nil)
        return mine == theirs
    }

    /// Its source, each hop, and its sink.
    public var steps: [Flow.Step] {
        let first = Flow.Step(
            kind: .source, title: "Source: \(source.rule)", detail: Flow.placed(source), file: source.file, at: source.at,
            text: source.text, indent: source.indent
        )
        let between = hops.map { hop in
            Flow.Step(
                kind: .hop, title: hop.title, detail: hop.workedOut, file: hop.file, at: hop.at, text: hop.text,
                indent: hop.indent
            )
        }
        let last = Flow.Step(
            kind: .sink, title: "Sink: \(sink.rule)", detail: Flow.placed(sink), file: sink.file, at: sink.at,
            text: sink.text, indent: sink.indent
        )
        return [first] + between + [last]
    }
}

/// How a flow list puts its paths together under headings it can fold.
public enum FlowGrouping: String, CaseIterable, Sendable {
    /// By kind: the rule at each end, as "Command line to Code
    /// evaluation".
    case kind
    /// By the sink's rule alone: what must not be reached, as "SQL
    /// execution", whatever reaches it.
    case sink
    /// By the file the path ends in: where the data must not reach.
    case file
    /// Not at all: one path after another, as they were found.
    case none

    /// What a menu calls it.
    public var name: String {
        switch self {
        case .kind: "Kind"
        case .sink: "Sink"
        case .file: "File"
        case .none: "None"
        }
    }

    /// What a path is put under: its kind, its sink's rule, or its
    /// sink's file.
    public func key(_ path: Flow.Path) -> String {
        switch self {
        case .kind: path.title
        case .sink: path.sink.rule
        case .file: path.sink.file
        case .none: ""
        }
    }
}

/// What flow found, as a list for a panel: each path a row, and under
/// each that is open, its steps. Any number of paths may be open. One
/// row is selected.
///
/// Once anything has been said of a path, the list is in two: the new
/// paths first, under a heading, then the reviewed ones under theirs.
/// A heading is never selected.
///
/// Within each part the paths are put together in groups, by kind, by
/// sink or by file (`grouping`), if there is more than one: each under
/// a row that says how many it has and folds them away, the most
/// trusted group first and the most trusted path first in each.
public struct FlowList: Equatable, Sendable {
    /// A row: a heading, a group's row, a path, or a step of the path
    /// that is open.
    public enum Row: Equatable, Sendable {
        case heading(Section)
        /// The row of group `n`, which folds its paths away.
        case group(Int)
        case path(Int)
        case step(path: Int, step: Int)

        /// Whether it can be selected: anything but a heading.
        var isSelectable: Bool {
            if case .heading = self { false } else { true }
        }
    }

    /// The two parts of a list in which something has been said of a
    /// path.
    public enum Section: Hashable, Sendable {
        /// Paths nothing has been said of.
        case new
        /// Paths someone has said something of.
        case reviewed
    }

    /// A group: the paths of one part that share a key, which lie
    /// together from `start`, the most trusted first.
    public struct Group: Equatable, Sendable {
        public var section: Section
        /// What they share: a kind, a sink, or a file.
        public var key: String
        public var start: Int
        public var count: Int
        /// How far the most trusted of them is to be trusted.
        public var trust: Double

        /// The paths in it.
        public var paths: Range<Int> { start ..< start + count }
    }

    /// A group as it is known through a new look: by its part and key.
    private struct GroupName: Hashable, Sendable {
        var section: Section
        var key: String
    }

    /// A look of more paths than this has its groups folded when they
    /// are first seen, so a big look starts as its groups.
    public static let foldOver = 15

    /// How many paths are in each part.
    public struct Counts: Equatable, Sendable {
        public var new: Int
        public var reviewed: Int

        public init(new: Int, reviewed: Int) {
            self.new = new
            self.reviewed = reviewed
        }
    }

    /// The paths: the new ones first, then the reviewed, each in the
    /// order they were found in.
    public private(set) var paths: [Flow.Path] = []
    /// The paths whose steps are listed under them.
    public private(set) var opened: Set<Int> = []
    /// The path the selection is in, if it is open: the one whose
    /// steps are marked in the editor.
    public var open: Int? {
        current.flatMap { opened.contains($0) ? $0 : nil }
    }
    /// Which row is selected.
    public private(set) var selection = 0
    /// How the paths are put together.
    public private(set) var grouping: FlowGrouping = .kind
    /// The groups the paths are in, in order: none if they are not
    /// grouped, or would all be in one.
    public private(set) var groups: [Group] = []
    /// The groups folded away, and every group seen: a group seen
    /// before keeps how it was through a new look.
    private var folded: Set<GroupName> = []
    private var seen: Set<GroupName> = []

    /// A list that puts its paths together `grouping`'s way.
    public init(grouping: FlowGrouping = .kind) {
        self.grouping = grouping
    }

    /// How the paths are put together as the rows show it: `.none` if
    /// they make no groups.
    public var groupingShown: FlowGrouping {
        groups.isEmpty ? .none : grouping
    }

    /// Whether group `group` has its paths folded away.
    public func isFolded(_ group: Int) -> Bool {
        name(of: group).map(folded.contains) ?? false
    }

    /// The group path `path` is in, if the paths are grouped.
    public func group(of path: Int) -> Int? {
        groups.firstIndex { $0.paths.contains(path) }
    }

    private func name(of group: Int) -> GroupName? {
        groups.indices.contains(group) ? GroupName(section: groups[group].section, key: groups[group].key) : nil
    }

    /// Unfolds the group path `path` is in, so that its row is listed.
    private mutating func reveal(_ path: Int) {
        if let name = group(of: path).flatMap(name(of:)) { folded.remove(name) }
    }

    /// `paths` in the order a list shows them, by `grouping`, and the
    /// groups they make: none, if they would all have one key.
    static func arrange(_ paths: [Flow.Path], by grouping: FlowGrouping) -> ([Flow.Path], [Group]) {
        let new = paths.filter { $0.review == nil }
        let reviewed = paths.filter { $0.review != nil }
        guard grouping != .none else { return (new + reviewed, []) }
        var ordered: [Flow.Path] = []
        var groups: [Group] = []
        for (section, paths) in [(Section.new, new), (.reviewed, reviewed)] {
            // Each key's paths, in the order the first of each was found.
            var buckets: [(key: String, paths: [Flow.Path])] = []
            for path in paths {
                let key = grouping.key(path)
                if let at = buckets.firstIndex(where: { $0.key == key }) {
                    buckets[at].paths.append(path)
                } else {
                    buckets.append((key, [path]))
                }
            }
            // The most trusted path first in each; as found when even.
            for at in buckets.indices {
                buckets[at].paths = buckets[at].paths.enumerated().sorted {
                    $0.element.confidence != $1.element.confidence
                        ? $0.element.confidence > $1.element.confidence : $0.offset < $1.offset
                }.map(\.element)
            }
            // The most trusted group first; then the biggest; then as found.
            let sorted = buckets.enumerated().sorted { a, b in
                let (one, other) = (a.element.paths, b.element.paths)
                if one[0].confidence != other[0].confidence { return one[0].confidence > other[0].confidence }
                if one.count != other.count { return one.count > other.count }
                return a.offset < b.offset
            }.map(\.element)
            for bucket in sorted {
                groups.append(Group(
                    section: section, key: bucket.key, start: ordered.count, count: bucket.paths.count,
                    trust: bucket.paths[0].confidence
                ))
                ordered += bucket.paths
            }
        }
        // Groups are worth their rows only if the paths are of more
        // than one kind (or sink, or file).
        if groups.allSatisfy({ $0.key == groups[0].key }) { groups = [] }
        return (ordered, groups)
    }

    /// How many paths are new, and how many reviewed.
    public var counts: Counts {
        let reviewed = paths.count { $0.review != nil }
        return Counts(new: paths.count - reviewed, reviewed: reviewed)
    }

    /// The rows, in order.
    public var rows: [Row] {
        let split = paths.contains { $0.review != nil }
        guard groups.isEmpty else {
            var rows: [Row] = []
            var section: Section?
            for (number, group) in groups.enumerated() {
                if split, section != group.section {
                    section = group.section
                    rows.append(.heading(group.section))
                }
                rows.append(.group(number))
                guard !isFolded(number) else { continue }
                for path in group.paths {
                    rows.append(.path(path))
                    if opened.contains(path) {
                        rows += paths[path].steps.indices.map { .step(path: path, step: $0) }
                    }
                }
            }
            return rows
        }
        return paths.indices.flatMap { path -> [Row] in
            var rows: [Row] = []
            if split {
                let reviewed = paths[path].review != nil
                let first = path == 0 || (paths[path - 1].review != nil) != reviewed
                if first { rows.append(.heading(reviewed ? .reviewed : .new)) }
            }
            rows.append(.path(path))
            guard opened.contains(path) else { return rows }
            return rows + paths[path].steps.indices.map { .step(path: path, step: $0) }
        }
    }

    /// Puts the selection on the nearest row that can be selected,
    /// looking first the way of `delta`.
    private mutating func settle(toward delta: Int = 1) {
        let rows = rows
        guard rows.indices.contains(selection), !rows[selection].isSelectable else { return }
        let ahead = delta >= 0
            ? rows.indices.dropFirst(selection + 1).first { rows[$0].isSelectable }
            : rows.indices.prefix(selection).last { rows[$0].isSelectable }
        let behind = delta >= 0
            ? rows.indices.prefix(selection).last { rows[$0].isSelectable }
            : rows.indices.dropFirst(selection + 1).first { rows[$0].isSelectable }
        if let index = ahead ?? behind { selection = index }
    }

    /// The selected row. Nil if there are none.
    public var selected: Row? {
        let rows = rows
        return rows.indices.contains(selection) ? rows[selection] : nil
    }

    /// The step the selected row is, if it is one: where the editor
    /// should be.
    public var selectedStep: Flow.Step? {
        guard case let .step(path, step) = selected else { return nil }
        let steps = paths[path].steps
        return steps.indices.contains(step) ? steps[step] : nil
    }

    /// The path the selection is in: the one whose row it is on, or
    /// whose step. Nil if there are no rows.
    public var current: Int? {
        switch selected {
        case let .path(path): path
        case let .step(path, _): path
        case .heading, .group, nil: nil
        }
    }

    /// Goes straight to step `step` of path `path`, opening the path
    /// if it is closed and unfolding its group. Whether there is such a
    /// step: nothing moves if there is not.
    @discardableResult
    public mutating func select(path: Int, step: Int) -> Bool {
        guard paths.indices.contains(path), paths[path].steps.indices.contains(step) else { return false }
        reveal(path)
        opened.insert(path)
        go(to: .step(path: path, step: step))
        return true
    }

    /// Puts the selection on `row`, if it is one of the rows.
    private mutating func go(to row: Row) {
        if let index = rows.firstIndex(of: row) { selection = index }
    }

    /// Takes in what was found. The selection stays on the path and
    /// the step it was on, if that path is still there, or on the group
    /// it was on; and each path that was open and is still there stays
    /// open; otherwise the first path is open and selected.
    ///
    /// A group seen before is folded as it was; one not seen is folded
    /// if there are more than `foldOver` paths, and then nothing is
    /// opened by itself.
    ///
    /// A path is the one it was whatever is said of it now, so a path
    /// just reviewed keeps the selection, among the reviewed.
    public mutating func update(_ paths: [Flow.Path]) {
        // What the selection was on, and the paths that were open.
        enum Was {
            case path(Flow.Path, step: Int?)
            case group(GroupName)
        }
        let was: Was? = switch selected {
        case let .path(path): .path(self.paths[path], step: nil)
        case let .step(path, step): .path(self.paths[path], step: step)
        case let .group(group): name(of: group).map(Was.group)
        case .heading, nil: nil
        }
        let wasOpen = opened.sorted().map { self.paths[$0] }
        let many = paths.count > Self.foldOver
        (self.paths, groups) = Self.arrange(paths, by: grouping)
        for group in groups {
            let name = GroupName(section: group.section, key: group.key)
            if seen.insert(name).inserted, many { folded.insert(name) }
        }
        let now = self.paths
        let index = { (wanted: Flow.Path) in now.firstIndex { $0.isSame(as: wanted) } }
        opened = Set(wasOpen.compactMap(index))
        selection = 0
        switch was {
        case let .path(path, step) where index(path) != nil:
            let still = index(path)!
            reveal(still)
            go(to: step.map { .step(path: still, step: $0) } ?? .path(still))
        case let .group(name) where groups.contains(where: { $0.section == name.section && $0.key == name.key }):
            go(to: .group(groups.firstIndex { $0.section == name.section && $0.key == name.key }!))
        default:
            if !self.paths.isEmpty, !isFolded(0) {
                opened.insert(0)
                go(to: .path(0))
            }
        }
        settle()
    }

    /// Puts the paths together `grouping`'s way, keeping the selection
    /// and what is open.
    public mutating func setGrouping(_ grouping: FlowGrouping) {
        guard grouping != self.grouping else { return }
        self.grouping = grouping
        update(paths)
    }

    /// Moves the selection by `delta` rows, stopping at the ends.
    public mutating func move(by delta: Int) {
        let rows = rows
        guard !rows.isEmpty else { return }
        // Each step of the way passes over the headings in it.
        var at = selection
        for _ in 0 ..< abs(delta) {
            let step = delta > 0 ? 1 : -1
            var next = at + step
            while rows.indices.contains(next), !rows[next].isSelectable { next += step }
            guard rows.indices.contains(next) else { break }
            at = next
        }
        selection = at
    }

    /// Selects row `index`, if there is one that can be selected.
    public mutating func select(_ index: Int) {
        let rows = rows
        if rows.indices.contains(index), rows[index].isSelectable { selection = index }
    }

    /// Opens the selected path, or closes it if it is open, the others
    /// staying as they are; folds the selected group, or unfolds it.
    /// Nothing on a step's row.
    public mutating func toggle() {
        switch selected {
        case let .path(path): toggle(path: path)
        case let .group(group): toggle(group: group)
        default: break
        }
    }

    /// Opens path `path`, or closes it if it is open, and selects its
    /// row, unfolding its group. The others stay as they are.
    public mutating func toggle(path: Int) {
        guard paths.indices.contains(path) else { return }
        reveal(path)
        if opened.remove(path) == nil { opened.insert(path) }
        go(to: .path(path))
    }

    /// Folds group `group` away, or unfolds it, and selects its row.
    public mutating func toggle(group: Int) {
        guard let name = name(of: group) else { return }
        if folded.remove(name) == nil { folded.insert(name) }
        go(to: .group(group))
    }

    /// Opens or closes what the selection is on, as Right and Left ask:
    /// `open` true opens it. A group unfolds or folds. A step's row goes
    /// to its path's on close, and a closed path's row to its group's.
    public mutating func setOpen(_ open: Bool) {
        if case let .group(group) = selected {
            if let name = name(of: group) {
                if open { folded.remove(name) } else { folded.insert(name) }
            }
            return
        }
        guard let path = current else { return }
        if open {
            opened.insert(path)
        } else if opened.remove(path) == nil, case .path = selected, let group = group(of: path) {
            go(to: .group(group))
        } else {
            go(to: .path(path))
        }
    }

    /// Unfolds every group and opens every path. The selection stays on
    /// its row.
    public mutating func openAll() {
        let was = selected
        folded = []
        opened = Set(paths.indices)
        if let was { go(to: was) }
    }

    /// Closes every path and folds every group. The selection goes to
    /// the row of the group it was in, or of its path if there are no
    /// groups.
    public mutating func closeAll() {
        let was: Row? = switch selected {
        case let .step(path, _), let .path(path): group(of: path).map(Row.group) ?? .path(path)
        case let row: row
        }
        opened = []
        folded = Set(groups.map { GroupName(section: $0.section, key: $0.key) })
        if let was { go(to: was) }
    }

    /// Walks the path the selection is in by `delta` steps, opening it
    /// if it is closed: forward from a path's own row is its source,
    /// backward its sink. Whether there was a step to go to: a path is
    /// not walked off either end.
    public mutating func walk(by delta: Int) -> Bool {
        switch selected {
        case .heading, .group, nil:
            return false
        case let .path(path):
            let last = paths[path].steps.count - 1
            guard delta != 0, last >= 0 else { return false }
            opened.insert(path)
            go(to: .step(path: path, step: delta > 0 ? 0 : last))
            return true
        case let .step(path, step):
            let wanted = step + delta
            guard paths[path].steps.indices.contains(wanted), wanted != step else { return false }
            go(to: .step(path: path, step: wanted))
            return true
        }
    }
}

/// When what flow found is to be looked for again by itself, the
/// folder having changed: a moment after the last change, so that
/// however much changes together is looked for once; never while a
/// look is under way; and not put off for ever by a folder that does
/// not stop changing. It keeps no clock: it is told when things
/// happen, and asked whether it is time.
public struct FlowRefresh: Equatable, Sendable {
    /// How long the folder is to have been left alone before it is
    /// looked through again, in seconds.
    public var quiet: TimeInterval
    /// The longest a change waits to be looked for, however the folder
    /// goes on changing.
    public var longest: TimeInterval
    /// When the first change that has not been looked for came, and
    /// the last.
    private var first: Date?
    private var last: Date?

    public init(quiet: TimeInterval = 1, longest: TimeInterval = 10) {
        self.quiet = quiet
        self.longest = longest
    }

    /// Whether something has changed that has not been looked for.
    public var isWaiting: Bool { first != nil }

    /// When a look is due. Nil if nothing is waiting.
    public var due: Date? {
        guard let first, let last else { return nil }
        return min(last.addingTimeInterval(quiet), first.addingTimeInterval(longest))
    }

    /// Something under the folder changed, at `now`.
    public mutating func changed(at now: Date) {
        if first == nil { first = now }
        last = now
    }

    /// Whether to look now, `looking` being whether a look is under
    /// way: if so, what was waiting has been taken. A look that is
    /// under way may have read a file before it changed, so what is
    /// waiting stays waiting until that look is over.
    public mutating func take(at now: Date, looking: Bool) -> Bool {
        guard let due, !looking, now >= due else { return false }
        forget()
        return true
    }

    /// A look has been started some other way: it reads the folder as
    /// it is, so nothing is waiting.
    public mutating func forget() {
        first = nil
        last = nil
    }
}

// MARK: Asking the engine

extension Flow {
    /// How far to look. Nil is the engine's usual.
    public struct Bounds: Equatable, Sendable {
        /// The most hops a path may have.
        public var depth: Int?
        /// The most of them that may hand back to a caller.
        public var returns: Int?
        /// The most paths kept from one source to one sink.
        public var each: Int?
        /// The most paths kept in all.
        public var limit: Int?

        public init(depth: Int? = nil, returns: Int? = nil, each: Int? = nil, limit: Int? = nil) {
            self.depth = depth
            self.returns = returns
            self.each = each
            self.limit = limit
        }
    }

    /// How a look is getting on, and, once it is done, what it found.
    /// How a look's calls being put to the language servers stands.
    public struct Servers: Decodable, Equatable, Sendable {
        /// Whether it is still asking.
        public var asking: Bool
        /// How many calls are asked about, and how many were answered.
        public var asked: Int
        public var answered: Int

        public init(asking: Bool, asked: Int, answered: Int) {
            self.asking = asking
            self.asked = asked
            self.answered = answered
        }
    }

    public struct Progress: Decodable, Equatable, Sendable {
        public var done: Bool
        public var cancelled: Bool
        /// How many files it has to read, and how many it has.
        public var files: Int
        public var read: Int
        /// The paths, the shortest first. None until it is done.
        public var paths: [Path]
        /// Whether looking stopped at a bound, so that there may be more.
        public var truncated: Bool
        /// What was wrong with a catalog or the folder's own rules.
        public var problems: [String]
        /// How many files were left out because their language calls
        /// them tests. Nil from an engine that does not say.
        public var testsLeftOut: Int?
        /// What the look was compared with, if it was and could be.
        public var since: Since?
        /// The one function the look was asked about, if it was and
        /// there is one.
        public var asked: Asked?
        /// The look's calls put to the language servers: nil when it
        /// does not ask them.
        public var servers: Servers?

        public init(
            done: Bool, cancelled: Bool, files: Int, read: Int, paths: [Path], truncated: Bool, problems: [String],
            testsLeftOut: Int? = nil, since: Since? = nil, asked: Asked? = nil
        ) {
            self.since = since
            self.asked = asked
            self.done = done
            self.cancelled = cancelled
            self.files = files
            self.read = read
            self.paths = paths
            self.truncated = truncated
            self.problems = problems
            self.testsLeftOut = testsLeftOut
        }
    }

    /// What paths are written out as.
    public enum Format: String, Encodable, Sendable {
        case markdown
        case sarif
    }

    /// What a name is marked as.
    public enum Mark: String, Codable, Sendable {
        case source
        case sink
    }

    /// A rule that is looked for: what it is called, its kind, and the
    /// framework it is of, if it is of one.
    public struct Rule: Decodable, Equatable, Sendable {
        public var name: String
        public var kind: String
        public var framework: String?
    }

    /// What is looked for in one language.
    public struct Language: Decodable, Equatable, Sendable {
        public var pack: String
        /// The languages whose functions call each other's that it is
        /// one of.
        public var family: String
        public var sources: [Rule]
        public var sinks: [Rule]
        /// What places are for, for a folder's requirements to name.
        /// Nil from an engine that does not say.
        public var marks: [Rule]?
    }

    /// What is looked for in a folder.
    public struct Catalog: Decodable, Equatable, Sendable {
        public var languages: [Language]
        /// The rules the folder switches off, each with what it is.
        /// Nil from an engine that does not say.
        public var disabled: [Disabled]?
        public var problems: [String]
    }

    /// A rule the folder switches off: what it is called, the language
    /// it is of, its kind, and whether it is of sources or of sinks.
    public struct Disabled: Decodable, Equatable, Sendable {
        public var name: String
        public var language: String
        public var kind: String
        public var framework: String?
        public var `as`: Mark

        public init(name: String, language: String, kind: String, framework: String?, as what: Mark) {
            self.name = name
            self.language = language
            self.kind = kind
            self.framework = framework
            self.as = what
        }
    }

    /// What marking a name did: the file the rule is in, and whether
    /// the file changed.
    public struct Marked: Decodable, Equatable, Sendable {
        public var path: String
        public var changed: Bool
        /// Whether the mark is of the one definition that was asked
        /// for. An engine that marks names does not say, and its mark
        /// is of the name wherever it is defined.
        public var defined: Bool?

        /// Whether the mark is of one definition, not of a name.
        public var ofDefinition: Bool { defined == true }
    }

    /// Where the one thing of a name is defined: its file, from the
    /// folder's root, and its line, counted from 0.
    public struct Definition: Encodable, Equatable, Sendable {
        public var file: String
        public var line: UInt64

        public init(file: String, line: UInt64) {
            self.file = file
            self.line = line
        }
    }
}

/// A look through a folder for flows, under way or over.
public final class FlowLook {
    private let owner: Workspace
    public var session: EngineSession { owner.session }
    public let id: UInt64
    /// Whether the folder was still being listed when the look began:
    /// it was looked through as far as it was listed.
    public let wasListing: Bool

    private struct Asked: Encodable {
        var flow: UInt64
    }

    fileprivate init(owner: Workspace, id: UInt64, wasListing: Bool) {
        self.owner = owner
        self.id = id
        self.wasListing = wasListing
    }

    /// How it is getting on; and, once it is done, what it found.
    public func poll() throws(EngineError) -> Flow.Progress {
        try session.run(.flowPoll, Asked(flow: id))
    }

    /// Does not return until the look is over. For tests; a window
    /// asks now and then.
    public func wait() throws(EngineError) {
        let _: Nothing = try session.run(.flowWait, Asked(flow: id))
    }

    /// Calls the look off. One that is already gone stays gone.
    public func cancel() throws(EngineError) {
        do {
            let _: Nothing = try session.run(.flowCancel, Asked(flow: id))
        } catch {
            if case .command(code: "no_such_flow", _) = error { return }
            throw error
        }
    }

    /// What it found, written out.
    public func export(as format: Flow.Format) throws(EngineError) -> String {
        struct Arguments: Encodable {
            var flow: UInt64
            var format: Flow.Format
        }
        struct Written: Decodable {
            var text: String
        }
        let written: Written = try session.run(.flowExport, Arguments(flow: id, format: format))
        return written.text
    }
}

extension Workspace {
    private struct InFolder: Encodable {
        var workspace: UInt64
    }

    /// Sets a look through the folder for flows going. Whatever look
    /// the folder had is called off. Text that is open and not saved
    /// is read as it is in the editor.
    ///
    /// With `since`, the name of a commit (`HEAD`, or a branch), the
    /// look is compared with what the folder was then: each path says
    /// whether a step of it is on a line written since, and whether it
    /// was there before.
    ///
    /// With `ask`, the look is about one function in place of the
    /// rules' sinks, or of their sources, and is not compared.
    public func lookForFlows(
        _ bounds: Flow.Bounds = Flow.Bounds(), since: String? = nil, ask: Flow.Ask? = nil
    ) throws(EngineError) -> FlowLook {
        struct Start: Encodable {
            var workspace: UInt64
            var depth: Int?
            var returns: Int?
            var each: Int?
            var limit: Int?
            var since: String?
            var ask: Flow.Ask?
        }
        struct Started: Decodable {
            var flow: UInt64
            var listing: Bool
        }
        let started: Started = try session.run(
            .flowStart,
            Start(workspace: id, depth: bounds.depth, returns: bounds.returns, each: bounds.each, limit: bounds.limit, since: ask == nil ? since : nil, ask: ask)
        )
        return FlowLook(owner: self, id: started.flow, wasListing: started.listing)
    }

    /// Adds to the folder's own rules one that makes calls of `name`
    /// sources, or sinks.
    ///
    /// With `definition`, the mark asked for is of the one thing of
    /// that name that is defined there, and not of every other of its
    /// name. Whether that is what was made is in the answer
    /// (`ofDefinition`): an engine that tells calls apart by name
    /// alone marks the name, and says nothing of the definition.
    @discardableResult
    public func markForFlow(
        _ name: String, definedAt definition: Flow.Definition? = nil, as what: Flow.Mark
    ) throws(EngineError) -> Flow.Marked {
        struct Arguments: Encodable {
            var workspace: UInt64
            var name: String
            var `as`: Flow.Mark
            var defined: Flow.Definition?
        }
        return try session.run(.flowMark, Arguments(workspace: id, name: name, as: what, defined: definition))
    }

    /// The folder's own rules as they are written. Empty for a folder
    /// that has none.
    public func flowRules() -> String {
        (try? String(contentsOfFile: path(of: FlowRules.file), encoding: .utf8)) ?? ""
    }

    /// Says of `path` that it was looked at and is fine, or that it
    /// needs fixing, with why; or, given no verdict, takes back what
    /// was said. Kept in the folder's `.drift/flow-reviews.toml` by the
    /// path's fingerprint, and put on the path by every look, the one
    /// already made included.
    @discardableResult
    public func reviewFlow(_ path: Flow.Path, as verdict: Flow.Verdict?, note: String = "") throws(EngineError) -> Flow.Reviewed {
        struct Arguments: Encodable {
            var workspace: UInt64
            var fingerprint: String
            var verdict: Flow.Verdict?
            var note: String
            var title: String
        }
        return try session.run(
            .flowReview,
            Arguments(workspace: id, fingerprint: path.fingerprint ?? "", verdict: verdict, note: note, title: path.title)
        )
    }

    /// Says of the path known by `fingerprint` that it is fine, or
    /// needs fixing; or, given no verdict, takes back what was said.
    @discardableResult
    public func reviewFlow(fingerprint: String, title: String, as verdict: Flow.Verdict?, note: String = "") throws(EngineError) -> Flow.Reviewed {
        struct Arguments: Encodable {
            var workspace: UInt64
            var fingerprint: String
            var verdict: Flow.Verdict?
            var note: String
            var title: String
        }
        return try session.run(.flowReview, Arguments(workspace: id, fingerprint: fingerprint, verdict: verdict, note: note, title: title))
    }

    /// The names that are marked in the folder's own rules.
    public func flowMarks() -> [FlowRules.Mark] {
        FlowRules.marks(in: flowRules())
    }

    /// The names of the rules the folder's own rules switch off.
    public func flowRulesOff() -> [String] {
        FlowRules.disabled(in: flowRules())
    }

    /// Writes the folder's own rules, making the folder they are kept
    /// in if it is not there.
    private func writeFlowRules(_ text: String) throws {
        let url = URL(fileURLWithPath: path(of: FlowRules.file))
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(text.utf8).write(to: url, options: .atomic)
    }

    /// Takes a mark back: its rule out of the folder's own rules, the
    /// rest of the file as it is written. Whether there was such a
    /// mark.
    @discardableResult
    public func removeFlowMark(_ mark: FlowRules.Mark) throws -> Bool {
        guard let without = FlowRules.removing(mark, from: flowRules()) else { return false }
        try writeFlowRules(without)
        return true
    }

    /// Switches the rule called `rule` off, or on, in the folder's own
    /// rules: a pack's rule or one of the folder's, in every language
    /// that has one of that name. Whether the file changed.
    @discardableResult
    public func setFlowRule(_ rule: String, off: Bool) throws -> Bool {
        let before = flowRules()
        let after = try FlowRules.setting(rule, off: off, in: before)
        guard after != before else { return false }
        try writeFlowRules(after)
        return true
    }

    /// What is looked for in the folder: each language's sources and
    /// sinks, with the folder's own rules over the packs'.
    public func flowCatalog() throws(EngineError) -> Flow.Catalog {
        try session.run(.flowCatalog, InFolder(workspace: id))
    }
}
