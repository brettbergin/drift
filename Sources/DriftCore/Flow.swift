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
        /// Its line, to show.
        public var text: String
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

        /// Where it is, as a person writes it: `app.py:7`.
        public var place: String { "\(file):\(at.line + 1)" }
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

    /// How long it is and how far to trust it, in a few words.
    public var summary: String {
        let long = switch hops.count {
        case 0: "in one function"
        case 1: "1 hop"
        default: "\(hops.count) hops"
        }
        // To two places, as the engine's own report says it.
        let hundredths = Int((confidence * 100).rounded())
        let cents = hundredths % 100
        return "\(long), trust \(hundredths / 100).\(cents < 10 ? "0" : "")\(cents)"
    }

    /// Its source, each hop, and its sink.
    public var steps: [Flow.Step] {
        let first = Flow.Step(
            kind: .source, title: "Source: \(source.rule)", detail: Flow.placed(source), file: source.file, at: source.at,
            text: source.text
        )
        let between = hops.map { hop in
            Flow.Step(kind: .hop, title: hop.title, detail: hop.workedOut, file: hop.file, at: hop.at, text: hop.text)
        }
        let last = Flow.Step(
            kind: .sink, title: "Sink: \(sink.rule)", detail: Flow.placed(sink), file: sink.file, at: sink.at, text: sink.text
        )
        return [first] + between + [last]
    }
}

/// What flow found, as a list for a panel: each path a row, and under
/// the one that is open, its steps. One row is selected.
public struct FlowList: Equatable, Sendable {
    /// A row: a path, or a step of the path that is open.
    public enum Row: Equatable, Sendable {
        case path(Int)
        case step(path: Int, step: Int)
    }

    public private(set) var paths: [Flow.Path] = []
    /// The path whose steps are listed under it.
    public private(set) var open: Int?
    /// Which row is selected.
    public private(set) var selection = 0

    public init() {}

    /// The rows, in order.
    public var rows: [Row] {
        paths.indices.flatMap { path -> [Row] in
            guard path == open else { return [.path(path)] }
            return [.path(path)] + paths[path].steps.indices.map { .step(path: path, step: $0) }
        }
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
        case nil: nil
        }
    }

    /// Goes straight to step `step` of path `path`, opening the path
    /// if it is closed. Whether there is such a step: nothing moves
    /// if there is not.
    @discardableResult
    public mutating func select(path: Int, step: Int) -> Bool {
        guard paths.indices.contains(path), paths[path].steps.indices.contains(step) else { return false }
        open = path
        go(to: .step(path: path, step: step))
        return true
    }

    /// Puts the selection on `row`, if it is one of the rows.
    private mutating func go(to row: Row) {
        if let index = rows.firstIndex(of: row) { selection = index }
    }

    /// Takes in what was found. The selection stays on the path and
    /// the step it was on, if that path is still there; otherwise the
    /// first path is open and selected.
    public mutating func update(_ paths: [Flow.Path]) {
        // The path the selection was in, and the path that was open.
        let was: (path: Flow.Path, step: Int?)? = switch selected {
        case let .path(path): (self.paths[path], nil)
        case let .step(path, step): (self.paths[path], step)
        case nil: nil
        }
        let wasOpen = open.map { self.paths[$0] }
        self.paths = paths
        guard let was, let still = paths.firstIndex(of: was.path) else {
            open = paths.isEmpty ? nil : 0
            selection = 0
            return
        }
        open = wasOpen.flatMap { paths.firstIndex(of: $0) }
        selection = 0
        go(to: was.step.map { .step(path: still, step: $0) } ?? .path(still))
    }

    /// Moves the selection by `delta` rows, stopping at the ends.
    public mutating func move(by delta: Int) {
        let count = rows.count
        guard count > 0 else { return }
        selection = min(max(selection + delta, 0), count - 1)
    }

    /// Selects row `index`, if there is one.
    public mutating func select(_ index: Int) {
        if rows.indices.contains(index) { selection = index }
    }

    /// Opens the selected path, closing whichever was open; or closes
    /// it if it is the one open. Nothing on a step's row.
    public mutating func toggle() {
        guard case let .path(path) = selected else { return }
        open = open == path ? nil : path
        go(to: .path(path))
    }

    /// Walks the path the selection is in by `delta` steps, opening it
    /// if it is closed: forward from a path's own row is its source,
    /// backward its sink. Whether there was a step to go to: a path is
    /// not walked off either end.
    public mutating func walk(by delta: Int) -> Bool {
        switch selected {
        case nil:
            return false
        case let .path(path):
            let last = paths[path].steps.count - 1
            guard delta != 0, last >= 0 else { return false }
            open = path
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

        public init(
            done: Bool, cancelled: Bool, files: Int, read: Int, paths: [Path], truncated: Bool, problems: [String],
            testsLeftOut: Int? = nil
        ) {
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
    public let session: EngineSession
    public let id: UInt64
    /// Whether the folder was still being listed when the look began:
    /// it was looked through as far as it was listed.
    public let wasListing: Bool

    private struct Asked: Encodable {
        var flow: UInt64
    }

    fileprivate init(session: EngineSession, id: UInt64, wasListing: Bool) {
        self.session = session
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
    public func lookForFlows(_ bounds: Flow.Bounds = Flow.Bounds()) throws(EngineError) -> FlowLook {
        struct Start: Encodable {
            var workspace: UInt64
            var depth: Int?
            var returns: Int?
            var each: Int?
            var limit: Int?
        }
        struct Started: Decodable {
            var flow: UInt64
            var listing: Bool
        }
        let started: Started = try session.run(
            .flowStart,
            Start(workspace: id, depth: bounds.depth, returns: bounds.returns, each: bounds.each, limit: bounds.limit)
        )
        return FlowLook(session: session, id: started.flow, wasListing: started.listing)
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
