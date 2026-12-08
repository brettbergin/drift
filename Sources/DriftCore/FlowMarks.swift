/// The lines the open flow path passes through, marked in each file it
/// touches: every step's line, in its own file, with what the step is;
/// and the step the list is on, which is drawn stronger than the rest.
///
/// The engine keeps where each line is, as it keeps a feature's marks
/// (`marks.set`), under a name of flow's own that no feature can have:
/// a mark stays on its text through edits, and is listed back where it
/// is now with what it is and the line it was found on, so that the
/// step the list is on can be found among them however the text has
/// moved.
public enum FlowMarks {
    /// Whose marks they are, to the engine. A feature's name has no
    /// dot in it.
    public static let owner = "drift.flow"

    /// A line of a step, in its file, as the look found it.
    public struct Line: Equatable, Sendable {
        /// The line, counted from 0.
        public var line: UInt64
        /// What the first step on it is.
        public var kind: Flow.StepKind
        /// Whether the step the list is on is on it.
        public var selected: Bool

        public init(line: UInt64, kind: Flow.StepKind, selected: Bool) {
            self.line = line
            self.kind = kind
            self.selected = selected
        }
    }

    /// A mark the engine keeps for a step: the line it is on now, the
    /// line it was set on, and what the step is.
    public struct Placed: Equatable, Sendable {
        public var line: UInt64
        public var was: UInt64
        public var kind: Flow.StepKind

        public init(line: UInt64, was: UInt64, kind: Flow.StepKind) {
            self.line = line
            self.was = was
            self.kind = kind
        }
    }

    /// The steps that are marked: the open path's. None if no path is
    /// open.
    private static func steps(of list: FlowList) -> [Flow.Step] {
        list.open.map { list.paths[$0].steps } ?? []
    }

    /// The files the open path touches, in the order it comes to them,
    /// each once.
    public static func files(of list: FlowList) -> [String] {
        var seen = Set<String>()
        return steps(of: list).map(\.file).filter { seen.insert($0).inserted }
    }

    /// The lines of the open path's steps that are in `file`, a path
    /// from the folder's root, in the order of the steps. A line two
    /// steps are on is marked once, as the first of them, and is
    /// selected if the list is on either.
    public static func lines(of list: FlowList, in file: String) -> [Line] {
        let chosen: (path: Int, step: Int)? = if case let .step(path, step) = list.selected, path == list.open {
            (path, step)
        } else {
            nil
        }
        var lines: [Line] = []
        for (index, step) in steps(of: list).enumerated() where step.file == file {
            let selected = chosen?.step == index
            if let at = lines.firstIndex(where: { $0.line == step.at.line }) {
                if selected { lines[at].selected = true }
            } else {
                lines.append(Line(line: step.at.line, kind: step.kind, selected: selected))
            }
        }
        return lines
    }

    /// The text of a step, in its file: where on its line it starts,
    /// and where it ends, nil if it goes on past the line; what the
    /// step is; and whether it is the step the list is on.
    public struct Span: Equatable, Sendable {
        /// The line, counted from 0.
        public var line: UInt64
        /// Where it starts and ends on the line, in UTF-16 units.
        public var column: UInt64
        public var endColumn: UInt64?
        public var kind: Flow.StepKind
        public var selected: Bool

        public init(line: UInt64, column: UInt64, endColumn: UInt64?, kind: Flow.StepKind, selected: Bool) {
            self.line = line
            self.column = column
            self.endColumn = endColumn
            self.kind = kind
            self.selected = selected
        }

        /// The columns it covers on a line `length` UTF-16 units long.
        /// Nil if it does not fit there: an edit has made the line
        /// shorter than where it was.
        public func columns(on length: UInt64) -> Range<UInt64>? {
            let end = endColumn ?? length
            guard column < end, end <= length else { return nil }
            return column..<end
        }
    }

    /// The text of each of the open path's steps that is in `file`, in
    /// the order of the steps. Two steps on the same text are one
    /// span, what the first is, selected if the list is on either.
    public static func spans(of list: FlowList, in file: String) -> [Span] {
        let chosen: Int? = if case let .step(path, step) = list.selected, path == list.open { step } else { nil }
        var spans: [Span] = []
        for (index, step) in steps(of: list).enumerated() where step.file == file {
            let selected = chosen == index
            let end = step.at.endLine > step.at.line ? nil : step.at.endColumn
            if let at = spans.firstIndex(where: { $0.line == step.at.line && $0.column == step.at.column && $0.endColumn == end }) {
                if selected { spans[at].selected = true }
            } else {
                spans.append(Span(line: step.at.line, column: step.at.column, endColumn: end, kind: step.kind, selected: selected))
            }
        }
        return spans
    }

    /// `spans` where the engine's marks say their lines are now: each
    /// on the line its line's mark has moved to, with its columns as
    /// they were. A span whose line has no mark is left out. The one
    /// the list is on is last, to be drawn over the rest.
    public static func shown(_ spans: [Span], placed: [Placed]) -> [Span] {
        let moved = spans.compactMap { span -> Span? in
            guard let mark = placed.first(where: { $0.was == span.line }) else { return nil }
            var span = span
            span.line = mark.line
            return span
        }
        return moved.filter { !$0.selected } + moved.filter(\.selected)
    }

    /// The marks to ask the engine to keep for `lines` (`marks.set`'s
    /// `marks`): each on its line, its note saying what it is and the
    /// line it was set on.
    public static func marks(_ lines: [Line]) -> JSONValue {
        .array(lines.map { line in
            .object(["line": .number(Double(line.line)), "note": .string("\(name(of: line.kind)) \(line.line)")])
        })
    }

    /// Flow's own marks among those the engine lists for a document
    /// (`marks.list`), where each is now.
    public static func placed(_ listed: JSONValue) -> [Placed] {
        (listed["marks"]?.array ?? []).compactMap { mark in
            guard mark["owner"]?.string == owner, let number = mark["line"]?.number, let line = UInt64(exactly: number),
                  let note = mark["note"]?.string else { return nil }
            let words = note.split(separator: " ")
            guard words.count == 2, let kind = kind(named: words[0]), let was = UInt64(words[1]) else { return nil }
            return Placed(line: line, was: was, kind: kind)
        }
    }

    /// What a file's margin shows of `placed`: what each line is, by
    /// the line it is on now, the first of two an edit has put on one
    /// line; and the line the step the list is on is on now, if it is
    /// in the file. `wanted` is what was asked for the file.
    public static func shown(_ placed: [Placed], wanted: [Line]) -> (kinds: [UInt64: Flow.StepKind], selected: UInt64?) {
        var kinds: [UInt64: Flow.StepKind] = [:]
        for mark in placed where kinds[mark.line] == nil {
            kinds[mark.line] = mark.kind
        }
        let chosen = wanted.first(where: \.selected)?.line
        let selected = chosen.flatMap { chosen in placed.first { $0.was == chosen }?.line }
        return (kinds, selected)
    }

    private static func name(of kind: Flow.StepKind) -> String {
        switch kind {
        case .source: "source"
        case .hop: "hop"
        case .sink: "sink"
        }
    }

    private static func kind(named name: Substring) -> Flow.StepKind? {
        switch name {
        case "source": .source
        case "hop": .hop
        case "sink": .sink
        default: nil
        }
    }
}
