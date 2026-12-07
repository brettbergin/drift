import Foundation

// A function's history: each version of it, through the commits that
// changed it, a file's new name, and a move from one file to another,
// as the engine reads them from git (`git.history`); and how a window
// shows them, one at a time along a slider, oldest at its left.

extension Git {
    /// One line of a version.
    public struct VersionLine: Decodable, Equatable, Sendable {
        public var text: String
        /// Whether it came with this version: written, or written again.
        public var came: Bool

        public init(text: String, came: Bool) {
            self.text = text
            self.came = came
        }
    }

    /// Where a function was before it was moved.
    public struct Moved: Decodable, Equatable, Sendable {
        /// The file, from the repository's top folder.
        public var path: String
        /// Its first line there, from 0.
        public var line: UInt64

        public init(path: String, line: UInt64) {
            self.path = path
            self.line = line
        }
    }

    /// A function as one commit left it, or as it is now and in no
    /// commit.
    public struct Version: Decodable, Equatable, Sendable {
        /// The commit; nil for the text as it is now.
        public var commit: Commit?
        /// The file it was in, from the repository's top folder.
        public var path: String
        /// Its first line there, from 0.
        public var line: UInt64
        public var lines: [VersionLine]
        /// How many lines this version took out.
        public var gone: Int
        /// Whether this is where it was first written.
        public var born: Bool
        /// Where it was before, if this is where it was moved to.
        public var movedFrom: Moved?

        public init(
            commit: Commit?, path: String, line: UInt64, lines: [VersionLine], gone: Int = 0, born: Bool = false,
            movedFrom: Moved? = nil
        ) {
            self.commit = commit
            self.path = path
            self.line = line
            self.lines = lines
            self.gone = gone
            self.born = born
            self.movedFrom = movedFrom
        }
    }

    /// The versions of lines `lines` (from 0, both counted) of the file
    /// at `path`, newest first: as `document` has them now, saved or
    /// not, or as the file on disk does; then as each commit that
    /// changed them left them, followed through a new name and a move
    /// from another file. `name` is what they define, if it is known.
    @discardableResult
    public func history(
        of path: String, lines: ClosedRange<UInt64>, named name: String?, as document: EditorDocument?,
        in workspace: Workspace, then: @escaping (Result<[Version], Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Arguments: Encodable {
            var workspace: UInt64
            var path: String
            var start: UInt64
            var end: UInt64
            var doc: DocumentID?
            var name: String?
        }
        struct Versions: Decodable {
            var versions: [Version]
        }
        return try ask(
            .gitHistory,
            Arguments(
                workspace: workspace.id, path: path, start: lines.lowerBound, end: lines.upperBound, doc: document?.id,
                name: name
            ),
            read: { try $0.read(as: Versions.self).versions }, then: then
        )
    }
}

/// A function's versions as a window shows them: one at a time, chosen
/// along a slider whose left end is the oldest and right end the
/// newest. Which one is chosen is a position along it.
public struct FunctionHistory: Equatable, Sendable {
    /// What the function is called.
    public var name: String
    /// Its versions, oldest first: the slider's order.
    public private(set) var versions: [Git.Version]
    /// What each stretch of each line of each version is in its
    /// language, in UTF-16 places of the line, as `versions` and their
    /// lines are ordered: none until the history is colored.
    public private(set) var colors: [[[SyntaxStretch]]] = []
    /// Which is shown: an index into `versions`.
    public var position: Int {
        didSet { position = versions.isEmpty ? 0 : min(max(position, 0), versions.count - 1) }
    }

    /// `newestFirst` as the engine gives them; the newest is shown.
    public init(name: String, newestFirst: [Git.Version]) {
        self.name = name
        versions = newestFirst.reversed()
        position = max(newestFirst.count - 1, 0)
    }

    /// The version shown.
    public var shown: Git.Version? {
        versions.indices.contains(position) ? versions[position] : nil
    }

    /// What each stretch of line `line` (from 0) of the version shown
    /// is, in UTF-16 places of the line: none if it is not colored.
    public func colors(of line: Int) -> [SyntaxStretch] {
        guard colors.indices.contains(position), colors[position].indices.contains(line) else { return [] }
        return colors[position][line]
    }

    /// Colors each version the way the editor colors a file: `roles`
    /// says what each stretch of a text is (in UTF-16 places of the
    /// whole) in the language of the file at the path given, and each
    /// version is asked of it once, as a text of its own, in the file
    /// it was in then.
    public mutating func color(_ roles: (_ text: String, _ path: String) -> [SyntaxStretch]) {
        colors = versions.map { version in
            let lines = version.lines.map(\.text)
            var colored = [[SyntaxStretch]](repeating: [], count: lines.count)
            guard !lines.isEmpty else { return colored }
            // Where each line starts in the whole.
            var starts: [Int] = []
            var offset = 0
            for line in lines {
                starts.append(offset)
                offset += line.utf16.count + 1
            }
            for stretch in roles(lines.joined(separator: "\n"), version.path) {
                let at = starts.partitionPoint { $0 <= stretch.range.lowerBound } - 1
                guard at >= 0 else { continue }
                let length = lines[at].utf16.count
                let range = (stretch.range.lowerBound - starts[at])..<min(stretch.range.upperBound - starts[at], length)
                if !range.isEmpty { colored[at].append(SyntaxStretch(range: range, role: stretch.role)) }
            }
            return colored
        }
    }

    /// Moves the slider `by` versions: back is negative. Whether it
    /// moved.
    @discardableResult
    public mutating func move(by delta: Int) -> Bool {
        let before = position
        position += delta
        return position != before
    }

    /// Where the slider is, as a person counts: `3 of 7`.
    public var count: String {
        versions.isEmpty ? "No versions" : "\(position + 1) of \(versions.count)"
    }

    /// What the version shown is: its commit's short name, who made
    /// it, and the day, where the person is; and its commit's first
    /// line. The text now says it is not committed.
    public func title(in zone: TimeZone = .current) -> String {
        guard let version = shown else { return "" }
        guard let commit = version.commit else { return "Not committed yet" }
        return "\(commit.id.prefix(7))  \(commit.author)  \(Git.day(commit.time, in: zone))  \(commit.subject)"
    }

    /// What the version shown did: where it was first written, where it
    /// was moved from, that its file was named otherwise, or how many
    /// lines it wrote and took out; and where it is.
    public var detail: String {
        guard let version = shown else { return "" }
        let place = "\(version.path):\(version.line + 1)"
        if let moved = version.movedFrom {
            return "Moved here from \(moved.path):\(moved.line + 1)   \(place)"
        }
        if version.born { return "First written   \(place)" }
        var said: [String] = []
        let came = version.lines.filter(\.came).count
        if came > 0 { said.append(came == 1 ? "1 line written" : "\(came) lines written") }
        if version.gone > 0 { said.append(version.gone == 1 ? "1 taken out" : "\(version.gone) taken out") }
        if position > 0, versions[position - 1].path != version.path, version.movedFrom == nil {
            said.append("renamed from \(versions[position - 1].path)")
        }
        return (said.isEmpty ? "" : said.joined(separator: ", ") + "   ") + place
    }

    /// The innermost thing in `outline` that `position` is inside,
    /// whole: what its history is asked for. A heading is no function,
    /// and is not one.
    public static func function(around position: TextPosition, in outline: [OutlineSymbol]) -> OutlineSymbol? {
        func atOrBefore(_ one: TextPosition, _ other: TextPosition) -> Bool {
            (one.line, one.column) <= (other.line, other.column)
        }
        return outline
            .filter {
                $0.kind != "heading" && $0.start.line < $0.end.line && atOrBefore($0.start, position)
                    && !atOrBefore($0.end, position)
            }
            .max { $0.depth < $1.depth }
    }

    /// The lines `symbol` takes, from its first to its last: its end
    /// is just after it, and at the start of a line belongs to the line
    /// before.
    public static func lines(of symbol: OutlineSymbol) -> ClosedRange<UInt64> {
        let last = symbol.end.column == 0 && symbol.end.line > symbol.start.line ? symbol.end.line - 1 : symbol.end.line
        return symbol.start.line...max(last, symbol.start.line)
    }
}
