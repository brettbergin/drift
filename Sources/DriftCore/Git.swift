import Foundation

/// git, for one engine, as the shell sees it.
///
/// The engine runs the git a person already has, on threads of its own,
/// and never waits: what is asked here answers at once with a number,
/// and what git said comes later, as an event. `pump` takes in what has
/// happened, hands each answer to whoever asked, and tells whoever is
/// observing which repositories may have changed. `listen` pumps on a
/// timer for as long as anything asked is still unanswered.
///
/// What cannot be undone is asked about first, by the engine: a command
/// that would lose work answers `.ask` with a question to put to the
/// person, having done nothing, until it is called again with
/// `confirmed: true`.
///
/// One of these belongs to a session (`EngineSession.git`).
public final class Git {
    /// The engine this is the git of. Held weakly, since it is the
    /// engine that holds this.
    private weak var owner: EngineSession?

    init(session: EngineSession) {
        owner = session
    }

    private var session: EngineSession {
        get throws(EngineError) {
            guard let owner else { throw .unavailable }
            return owner
        }
    }

    deinit {
        timer?.invalidate()
    }

    // MARK: What git says

    /// Why something was not done: a word to switch on (`no_git`,
    /// `not_a_repository`, `git_failed`, `refused`), and git's own
    /// words, or drift's, for a person.
    public struct Failure: Error, Equatable, Sendable {
        public var code: String
        public var message: String

        public init(code: String, message: String) {
            self.code = code
            self.message = message
        }
    }

    /// What to ask a person before something that cannot be undone.
    public struct Question: Decodable, Equatable, Sendable {
        /// The question.
        public var message: String
        /// What would be lost.
        public var detail: String

        public init(message: String, detail: String) {
            self.message = message
            self.detail = detail
        }
    }

    /// What a command that may have to be asked about came to.
    public enum Asked: Equatable, Sendable {
        /// It was done.
        case done
        /// Nothing was done: this is to be asked first.
        case ask(Question)
    }

    /// What has happened to a file, on one side.
    public enum Change: String, Decodable, Sendable {
        case none
        case modified
        case added
        case deleted
        case renamed
        case copied
        case typeChanged = "type_changed"
        case unmerged
        case untracked
        case ignored
    }

    /// One file that is not as the last commit has it.
    public struct Entry: Decodable, Equatable, Sendable {
        /// Where it is, from the repository's top folder.
        public var path: String
        /// What it was called, if it has been renamed.
        public var from: String?
        /// What is staged.
        public var index: Change
        /// What is not.
        public var worktree: Change
        /// Whether two branches changed it and git could not put the
        /// changes together.
        public var conflicted: Bool

        public init(path: String, from: String?, index: Change, worktree: Change, conflicted: Bool) {
            self.path = path
            self.from = from
            self.index = index
            self.worktree = worktree
            self.conflicted = conflicted
        }
    }

    /// Where a checkout is.
    public struct Head: Decodable, Equatable, Sendable {
        /// The commit checked out. Nil before the first commit.
        public var commit: String?
        /// The branch checked out. Nil when a commit is, by itself.
        public var branch: String?
        /// The branch it follows, as `origin/main`.
        public var upstream: String?
        public var ahead: UInt32
        public var behind: UInt32

        public init(commit: String? = nil, branch: String? = nil, upstream: String? = nil, ahead: UInt32 = 0, behind: UInt32 = 0) {
            self.commit = commit
            self.branch = branch
            self.upstream = upstream
            self.ahead = ahead
            self.behind = behind
        }
    }

    /// Where a checkout is and what has changed in it.
    public struct Status: Decodable, Equatable, Sendable {
        /// Whether the folder is in a repository at all. If not, the
        /// rest says nothing.
        public var repository: Bool
        /// The repository's top folder, which the paths are from.
        public var root: String
        public var head: Head
        public var entries: [Entry]

        public init(repository: Bool, root: String, head: Head, entries: [Entry]) {
            self.repository = repository
            self.root = root
            self.head = head
            self.entries = entries
        }

        private enum CodingKeys: String, CodingKey {
            case repository, root, head, entries
        }

        public init(from decoder: any Decoder) throws {
            let values = try decoder.container(keyedBy: CodingKeys.self)
            repository = try values.decode(Bool.self, forKey: .repository)
            root = try values.decodeIfPresent(String.self, forKey: .root) ?? ""
            head = try values.decodeIfPresent(Head.self, forKey: .head) ?? Head()
            entries = try values.decodeIfPresent([Entry].self, forKey: .entries) ?? []
        }
    }

    /// One line of a hunk.
    public struct Line: Decodable, Equatable, Sendable {
        public enum Kind: String, Decodable, Sendable {
            case context
            case added
            case removed
        }

        public var kind: Kind
        /// Its text, without its line ending.
        public var text: String
        /// Whether it is its file's last line and has no line ending.
        public var noNewline: Bool
        /// What changed inside it, in bytes of its text's UTF-8: on a
        /// removed line what is gone, on an added line what came.
        /// Empty for a line that stands in place of no other.
        public var within: [Range<Int>]

        public init(kind: Kind, text: String, noNewline: Bool, within: [Range<Int>] = []) {
            self.kind = kind
            self.text = text
            self.noNewline = noNewline
            self.within = within
        }

        private enum CodingKeys: String, CodingKey {
            case kind, text, noNewline, within
        }

        public init(from decoder: Decoder) throws {
            let values = try decoder.container(keyedBy: CodingKeys.self)
            kind = try values.decode(Kind.self, forKey: .kind)
            text = try values.decode(String.self, forKey: .text)
            noNewline = try values.decode(Bool.self, forKey: .noNewline)
            within = (try values.decodeIfPresent([[Int]].self, forKey: .within) ?? []).compactMap { pair in
                pair.count == 2 && pair[0] <= pair[1] ? pair[0]..<pair[1] : nil
            }
        }

        /// `within`, as places in the text that Swift's strings and
        /// AppKit count: UTF-16 units.
        public var marks: [Range<Int>] { Self.utf16(text, within) }

        /// `ranges` of `text`'s UTF-8 as the same stretches of its
        /// UTF-16. One that does not start and end between characters,
        /// or that goes past the end, is left out.
        public static func utf16(_ text: String, _ ranges: [Range<Int>]) -> [Range<Int>] {
            let utf8 = text.utf8
            // The place `offset` bytes in, if a character starts or the
            // text ends there.
            func place(_ offset: Int) -> Int? {
                guard offset >= 0, offset <= utf8.count else { return nil }
                let index = utf8.index(utf8.startIndex, offsetBy: offset)
                guard let at = index.samePosition(in: text.unicodeScalars) else { return nil }
                return text.utf16.distance(from: text.utf16.startIndex, to: at.samePosition(in: text.utf16) ?? at)
            }
            return ranges.compactMap { range in
                guard let start = place(range.lowerBound), let end = place(range.upperBound) else { return nil }
                return start..<end
            }
        }
    }

    /// A stretch of a file that changed, with the lines around it.
    public struct Hunk: Decodable, Equatable, Sendable {
        /// The first line of the old side it covers, from 1.
        public var oldStart: Int
        public var oldCount: Int
        /// The first line of the new side it covers, from 1.
        public var newStart: Int
        public var newCount: Int
        /// What git says it is inside of: a function's first line.
        public var section: String
        public var lines: [Line]

        public init(oldStart: Int, oldCount: Int, newStart: Int, newCount: Int, section: String, lines: [Line]) {
            self.oldStart = oldStart
            self.oldCount = oldCount
            self.newStart = newStart
            self.newCount = newCount
            self.section = section
            self.lines = lines
        }
    }

    /// One change within a file's changes: a run of lines put in,
    /// taken out, or both, with unchanged lines on either side. git's
    /// hunks hold several when they are near each other.
    public struct ChangeAt: Equatable, Sendable {
        /// Which hunk it is in, from 0.
        public var hunk: Int
        /// Which of the hunk's lines it is, counting every line of the
        /// hunk from 0.
        public var lines: [Int]

        public init(hunk: Int, lines: [Int]) {
            self.hunk = hunk
            self.lines = lines
        }
    }

    /// The changes to one file.
    public struct FileDiff: Decodable, Equatable, Sendable {
        public var review: String?
        public var path: String
        public var from: String?
        public var hunks: [Hunk]
        /// Whether it is not text, and so has no hunks to show.
        public var binary: Bool
        /// Whether git does not know the file yet: its one hunk is all
        /// of it.
        public var untracked: Bool

        public init(path: String, from: String?, hunks: [Hunk], binary: Bool, untracked: Bool) {
            self.path = path
            self.from = from
            self.hunks = hunks
            self.binary = binary
            self.untracked = untracked
        }

        /// The change that line `line` of the file as it is now (from
        /// 0) is in: one of its new or changed lines, or, for lines
        /// that are gone, the line they were above. Nil if the line is
        /// in no change.
        public func change(at line: Int) -> ChangeAt? {
            for (number, hunk) in hunks.enumerated() {
                // The line of the file the next line of the hunk's new
                // side is, from 0.
                var next = max(hunk.newStart, 1) - 1
                // The run being read: its lines, where it starts in the
                // file, and how many lines of the file it is.
                var run: (lines: [Int], start: Int, count: Int)?
                // Whether `line` is in a run: one of its lines, or for
                // a run of none, the line it is above.
                func holds(_ run: (lines: [Int], start: Int, count: Int)) -> Bool {
                    run.count > 0 ? (run.start..<run.start + run.count).contains(line) : line == run.start
                }
                for (index, each) in hunk.lines.enumerated() {
                    if each.kind == .context {
                        if let ended = run, holds(ended) { return ChangeAt(hunk: number, lines: ended.lines) }
                        run = nil
                        next += 1
                        continue
                    }
                    var open = run ?? ([], next, 0)
                    open.lines.append(index)
                    if each.kind == .added {
                        open.count += 1
                        next += 1
                    }
                    run = open
                }
                if let ended = run, holds(ended) { return ChangeAt(hunk: number, lines: ended.lines) }
            }
            return nil
        }
    }

    /// One commit.
    public struct Commit: Decodable, Equatable, Sendable {
        public var id: String
        public var parents: [String]
        public var author: String
        public var email: String
        /// When it was written, in seconds since 1970.
        public var time: Int64
        /// The names that point at it, as git writes them: `HEAD ->
        /// main`, `tag: v1`.
        public var refs: [String]
        /// The first line of its message.
        public var subject: String
    }

    /// Where one commit sits in a drawing of the log: its column, the
    /// columns whose lines come down into it, those that pass it by,
    /// and those lines go on down in from it.
    public struct GraphRow: Decodable, Equatable, Sendable {
        public var column: Int
        public var joins: [Int]
        public var through: [Int]
        public var forks: [Int]

        public init(column: Int, joins: [Int], through: [Int], forks: [Int]) {
            self.column = column
            self.joins = joins
            self.through = through
            self.forks = forks
        }
    }

    /// A file one commit changed.
    public struct ChangedFile: Decodable, Equatable, Sendable {
        /// Where it is after the commit, from the repository's top.
        public var path: String
        /// What it was called before, if the commit renamed it.
        public var from: String?
        public var change: Change

        public init(path: String, from: String?, change: Change) {
            self.path = path
            self.from = from
            self.change = change
        }
    }

    /// One commit, shown: itself, every line of its message, and the
    /// files it changed against its first parent, by path.
    public struct Shown: Decodable, Equatable, Sendable {
        public var commit: Commit
        public var message: String
        public var files: [ChangedFile]
    }

    /// Commits, newest first, and a row of the graph for each.
    public struct Log: Decodable, Equatable, Sendable {
        public var commits: [Commit]
        public var graph: [GraphRow]
        /// The commit each column of the graph is waiting for under
        /// the last of these, none for a column with no line in it:
        /// what the next page is asked for with, so that its lines go
        /// on from these.
        public var waiting: [String?]

        public init(commits: [Commit], graph: [GraphRow], waiting: [String?] = []) {
            self.commits = commits
            self.graph = graph
            self.waiting = waiting
        }

        private enum CodingKeys: String, CodingKey {
            case commits, graph, waiting
        }

        public init(from decoder: Decoder) throws {
            let values = try decoder.container(keyedBy: CodingKeys.self)
            commits = try values.decode([Commit].self, forKey: .commits)
            graph = try values.decode([GraphRow].self, forKey: .graph)
            waiting = try values.decodeIfPresent([String?].self, forKey: .waiting) ?? []
        }
    }

    /// A branch, here or on a remote.
    public struct Branch: Decodable, Equatable, Sendable {
        /// `main`, or for a remote's `origin/main`.
        public var name: String
        public var remote: Bool
        /// For a remote's, the remote's own name: `origin`, or
        /// `team/origin`, which has a `/` in it too.
        public var remoteName: String?
        /// Whether it is the one checked out.
        public var current: Bool
        public var commit: String
        public var upstream: String?
        public var ahead: UInt32
        public var behind: UInt32
        public var time: Int64
        public var subject: String

        /// Its name on the remote it is on, without the remote's:
        /// `main` for `origin/main`. A branch here is named as it is.
        public var nameOnRemote: String {
            guard let remoteName, name.hasPrefix(remoteName + "/") else { return name }
            return String(name.dropFirst(remoteName.count + 1))
        }
    }

    /// Changes put away.
    public struct Stash: Decodable, Equatable, Sendable {
        /// Which it is, the newest 0.
        public var index: Int
        /// git's name for it: `stash@{0}`.
        public var name: String
        public var message: String
        public var commit: String
        public var time: Int64
        /// The files it holds, by path from the repository's top, in
        /// order: those git knew that it changed, and those git did
        /// not know, if it took them.
        public var files: [String] = []
    }

    /// One of a repository's worktrees.
    public struct Worktree: Decodable, Equatable, Sendable {
        public var path: String
        public var head: String?
        public var branch: String?
        public var detached: Bool
        public var bare: Bool
        /// Why it is locked, if it is; empty if no reason was given.
        public var locked: String?
        /// Why git would prune it, if it would.
        public var prunable: String?
        /// Whether it is the one the folder asked about is in.
        public var current: Bool
        /// How many of its files are not as its last commit has them.
        public var changes: UInt32
        public var upstream: String?
        public var ahead: UInt32
        public var behind: UInt32
        public var subject: String
        public var time: Int64
    }

    /// What a new worktree is to have checked out.
    public enum NewWorktree: Equatable, Sendable {
        /// A new branch, from a commit or branch, or from where the
        /// checkout is.
        case branch(String, from: String?)
        /// A branch there already is.
        case existing(String)
        /// A commit, by itself.
        case detached(String)
    }

    /// Who last changed one line of a file.
    public struct BlameLine: Decodable, Equatable, Sendable {
        /// The line, from 0.
        public var line: UInt64
        public var commit: String
        /// Whether it is in a commit at all.
        public var committed: Bool
        public var author: String
        public var time: Int64
        public var summary: String
    }

    /// One place the checkout has been.
    public struct ReflogEntry: Decodable, Equatable, Sendable {
        public var commit: String
        /// `HEAD@{0}`.
        public var name: String
        /// What moved it there.
        public var what: String
        public var time: Int64
    }

    /// Which side of a conflict.
    public enum Side: String, Encodable, Sendable {
        case ours
        case theirs
    }

    /// A run of a document's lines that is not as the index has it.
    public struct LineChange: Decodable, Equatable, Sendable {
        public enum Kind: String, Decodable, Sendable {
            /// New lines, where there were none.
            case added
            /// Lines in place of other lines.
            case modified
            /// Lines that are gone, with nothing in their place.
            case removed
        }

        public var kind: Kind
        /// Its first line, from 0. For lines that are gone, the line
        /// they were above.
        public var line: UInt64
        /// How many lines it is. None, for lines that are gone.
        public var count: UInt64
        /// The first line of the index's text it stands in place of.
        public var oldLine: UInt64
        /// How many lines of the index's text it stands in place of.
        public var oldCount: UInt64

        public init(kind: Kind, line: UInt64, count: UInt64, oldLine: UInt64, oldCount: UInt64) {
            self.kind = kind
            self.line = line
            self.count = count
            self.oldLine = oldLine
            self.oldCount = oldCount
        }
    }

    /// How a document's lines stand against what the index holds of
    /// its file, as last compared.
    public struct LineChanges: Decodable, Equatable, Sendable {
        /// Whether the engine keeps the index's text of the file: not,
        /// until it is asked to, and not for a file the index has not.
        public var tracked: Bool
        /// Whether the comparison was of the text as it is now.
        public var current: Bool
        public var changes: [LineChange]

        public init(tracked: Bool, current: Bool, changes: [LineChange]) {
            self.tracked = tracked
            self.current = current
            self.changes = changes
        }
    }

    /// Something that happened that nobody asked for.
    public enum Event: Equatable, Sendable {
        /// The repository an open folder is in may have changed: what
        /// is shown of it is to be asked for again.
        case changed(workspace: UInt64)
        /// A document has been compared with what the index holds of
        /// its file: the marks beside its lines are to be drawn again.
        case lines(document: DocumentID)
        /// How far a fetch, a pull, or a push has got: which request,
        /// in which folder's repository, what git is doing ("Receiving
        /// objects"), and how much of that is done out of a hundred,
        /// where git knows.
        case progress(request: RequestID, workspace: UInt64, phase: String, percent: Int?)
    }

    // MARK: State

    public typealias RequestID = UInt64
    public typealias ObserverID = UUID

    /// Who is waiting for which answer.
    private var waiting: [RequestID: (Result<JSONValue, Failure>) -> Void] = [:]
    private var observers: [ObserverID: ([Event]) -> Void] = [:]
    private var timer: Timer?

    /// Whether the engine said, when last asked, that it is comparing
    /// a document with the index.
    private var isComparing = false
    /// Whether a document's text has changed since the engine was last
    /// asked what has happened: asking is what has it compared.
    private var expectsLines = false

    /// Whether there is anything to hear: something asked and not yet
    /// answered, or a document being compared, or about to be.
    public var hasWork: Bool { !waiting.isEmpty || isComparing || expectsLines }

    /// Says that the text of a document the engine compares with the
    /// index has changed, so that there is something to listen for.
    public func textChanged() {
        expectsLines = true
        if listensWhenAsked { listen() }
    }

    /// Whether the timer is running.
    public var isListening: Bool { timer != nil }

    /// Listen whenever something is asked: for an app, whose windows
    /// would otherwise each have to remember to.
    public var listensWhenAsked = false

    // MARK: Events

    /// Has `handler` told which repositories may have changed. Keep
    /// what this gives back to stop it.
    public func observe(_ handler: @escaping ([Event]) -> Void) -> ObserverID {
        let id = ObserverID()
        observers[id] = handler
        return id
    }

    public func stopObserving(_ id: ObserverID) {
        observers[id] = nil
    }

    private struct NoArguments: Encodable {}

    private struct Polled: Decodable {
        var events: [JSONValue]
        /// Whether a document is being compared with the index.
        var busy: Bool
    }

    /// Takes in what has happened since the last time: gives each
    /// answer to whoever asked, and tells the observers the rest.
    @discardableResult
    public func pump() throws(EngineError) -> [Event] {
        let polled: Polled = try session.run(.gitPoll, NoArguments())
        return took(polled)
    }

    /// Takes in what the engine handed over.
    @discardableResult
    private func took(_ polled: Polled) -> [Event] {
        // Asking is what has the engine compare whatever has changed:
        // from here on, what there is to hear is what it says it is
        // doing.
        expectsLines = false
        isComparing = polled.busy
        return dispatch(polled.events)
    }

    /// Does not return until `document` has been compared with the
    /// index, or `timeout` seconds have gone. For tests.
    public func wait(forLinesOf document: EditorDocument, timeout: TimeInterval) throws(EngineError) {
        struct Wait: Encodable {
            var lines: DocumentID
            var timeoutMs: Int
        }
        took(try session.run(.gitWait, Wait(lines: document.id, timeoutMs: Int(timeout * 1000))))
    }

    /// Pumps on a timer for as long as anything asked is unanswered.
    public func listen(every interval: TimeInterval = 0.05) {
        guard timer == nil, hasWork else { return }
        timer = EnginePoll.schedule(every: interval) { [weak self] in
            guard let self else { return }
            _ = try? pump()
            if !hasWork { stopListening() }
        }
    }

    public func stopListening() {
        timer?.invalidate()
        timer = nil
    }

    /// Does not return until `request` has been answered or `timeout`
    /// seconds have gone. For tests; an app listens.
    public func wait(for request: RequestID, timeout: TimeInterval) throws(EngineError) {
        struct Wait: Encodable {
            var request: RequestID
            var timeoutMs: Int
        }
        took(try session.run(.gitWait, Wait(request: request, timeoutMs: Int(timeout * 1000))))
    }

    /// Hands out what the engine said happened.
    @discardableResult
    private func dispatch(_ raw: [JSONValue]) -> [Event] {
        var events: [Event] = []
        for event in raw {
            switch event["type"]?.string {
            case "answer":
                guard let request = event["request"]?.unsigned, let then = waiting.removeValue(forKey: request) else {
                    continue
                }
                if let why = event["error"] {
                    then(.failure(Failure(code: why["code"]?.string ?? "", message: why["message"]?.string ?? "")))
                } else {
                    then(.success(event["result"] ?? .null))
                }
            case "changed":
                if let workspace = event["workspace"]?.unsigned { events.append(.changed(workspace: workspace)) }
            case "lines":
                if let document = event["doc"]?.unsigned { events.append(.lines(document: document)) }
            case "progress":
                if let request = event["request"]?.unsigned, let workspace = event["workspace"]?.unsigned {
                    events.append(.progress(
                        request: request, workspace: workspace, phase: event["phase"]?.string ?? "",
                        percent: event["percent"]?.number.map { Int($0) }
                    ))
                }
            default:
                continue
            }
        }
        if !events.isEmpty {
            for observer in observers.values {
                observer(events)
            }
        }
        return events
    }

    // MARK: Asking

    private struct Requested: Decodable {
        var request: RequestID
    }

    /// Asks, and has `then` called with the answer read as a `T` when
    /// it comes.
    @discardableResult
    func ask<T>(
        _ command: EngineCommand, _ arguments: some Encodable, read: @escaping (JSONValue) throws -> T,
        then: @escaping (Result<T, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        let asked: Requested = try session.run(command, arguments)
        waiting[asked.request] = { answer in
            then(answer.flatMap { value in
                do {
                    return .success(try read(value))
                } catch {
                    return .failure(Failure(code: "unreadable", message: "drift could not read what git said: \(error)"))
                }
            })
        }
        // History and staging both chain short requests (for example,
        // stage, status, diff). Check once per frame during these bursts.
        // The timer still stops when the last answer arrives.
        if listensWhenAsked {
            switch command {
            case .gitLog, .gitShow, .gitDiff, .gitReflog,
                 .gitStage, .gitUnstage, .gitStageAll, .gitUnstageAll,
                 .gitStageHunk, .gitUnstageHunk, .gitStageLines, .gitUnstageLines:
                listen(every: 1.0 / 60)
            default: listen()
            }
        }
        return asked.request
    }

    /// Asks for something done that says nothing back.
    @discardableResult
    func tell(
        _ command: EngineCommand, _ arguments: some Encodable, then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try ask(command, arguments, read: { _ in }, then: then)
    }

    /// Asks for something that may have to be asked about first.
    @discardableResult
    func askFirst(
        _ command: EngineCommand, _ arguments: some Encodable, then: @escaping (Result<Asked, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try ask(command, arguments, read: { value in
            guard let question = value["confirm"] else { return Asked.done }
            return .ask(try question.read(as: Question.self))
        }, then: then)
    }

    /// Says where git is to be looked for (the folders of a person's
    /// search path), or which program it is; and, for tests, what every
    /// run of it is also told.
    public func configure(
        path: [String]? = nil, program: String? = nil, environment: [String: String]? = nil
    ) throws(EngineError) {
        struct Configure: Encodable {
            var path: [String]?
            var program: String?
            var env: [String: String]?
        }
        let _: Nothing = try session.run(.gitConfigure, Configure(path: path, program: program, env: environment))
    }

    struct In: Encodable {
        var workspace: UInt64
    }

    /// Where the checkout `workspace` is in is, and what has changed.
    @discardableResult
    public func status(
        of workspace: Workspace, then: @escaping (Result<Status, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try ask(.gitStatus, In(workspace: workspace.id), read: { try $0.read(as: Status.self) }, then: then)
    }

    /// Has the engine keep what the index holds of `document`'s file,
    /// and from then on compare the document with it as it changes.
    /// Asked again, it looks at the index again. Answers whether the
    /// index has the file at all.
    @discardableResult
    public func track(
        _ document: EditorDocument, in workspace: Workspace, then: @escaping (Result<Bool, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Track: Encodable {
            var workspace: UInt64
            var doc: DocumentID
        }
        struct Tracked: Decodable {
            var tracked: Bool
        }
        return try ask(
            .gitTrack, Track(workspace: workspace.id, doc: document.id), read: { try $0.read(as: Tracked.self).tracked },
            then: then
        )
    }

    /// Lets go of what the index holds of `document`'s file: its lines
    /// are no longer marked, until it is tracked again. What was asked
    /// for it before is not kept when it comes. Answers at once.
    public func untrack(_ document: EditorDocument) throws(EngineError) {
        struct Doc: Encodable {
            var doc: DocumentID
        }
        let _: Nothing = try session.run(.gitUntrack, Doc(doc: document.id))
    }

    /// How `document`'s lines stand against the index, as last
    /// compared. Answers at once.
    public func lines(of document: EditorDocument) throws(EngineError) -> LineChanges {
        struct Doc: Encodable {
            var doc: DocumentID
        }
        return try session.run(.gitLines, Doc(doc: document.id))
    }

    /// The changes to the file at `path` (from the repository's top
    /// folder): what is staged of it, or what is not.
    @discardableResult
    public func diff(
        of path: String, staged: Bool, in workspace: Workspace, then: @escaping (Result<FileDiff, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Diff: Encodable {
            var workspace: UInt64
            var path: String
            var staged: Bool
        }
        return try ask(
            .gitDiff, Diff(workspace: workspace.id, path: path, staged: staged), read: { try $0.read(as: FileDiff.self) }, then: then
        )
    }

    /// What `commit` did to the file at `path`, against its first
    /// parent; `from` is what the file was called before, if the
    /// commit renamed it.
    @discardableResult
    public func diff(
        of path: String, madeBy commit: String, from: String?, in workspace: Workspace,
        then: @escaping (Result<FileDiff, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Diff: Encodable {
            var workspace: UInt64
            var path: String
            var commit: String
            var from: String?
        }
        return try ask(
            .gitDiff, Diff(workspace: workspace.id, path: path, commit: commit, from: from),
            read: { try $0.read(as: FileDiff.self) }, then: then
        )
    }

    /// A commit, with every line of its message and the files it
    /// changed.
    @discardableResult
    public func show(
        _ commit: String, in workspace: Workspace, then: @escaping (Result<Shown, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Arguments: Encodable {
            var workspace: UInt64
            var commit: String
        }
        return try ask(
            .gitShow, Arguments(workspace: workspace.id, commit: commit), read: { try $0.read(as: Shown.self) }, then: then
        )
    }

    private struct Paths: Encodable {
        var workspace: UInt64
        var paths: [String]
        var confirmed = false
        var review: String?
    }

    @discardableResult
    public func stage(
        _ paths: [String], in workspace: Workspace, review: String? = nil, then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try tell(.gitStage, Paths(workspace: workspace.id, paths: paths, review: review), then: then)
    }

    @discardableResult
    public func unstage(
        _ paths: [String], in workspace: Workspace, then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try tell(.gitUnstage, Paths(workspace: workspace.id, paths: paths), then: then)
    }

    @discardableResult
    public func stageAll(in workspace: Workspace, then: @escaping (Result<Void, Failure>) -> Void) throws(EngineError) -> RequestID {
        try tell(.gitStageAll, In(workspace: workspace.id), then: then)
    }

    @discardableResult
    public func unstageAll(in workspace: Workspace, then: @escaping (Result<Void, Failure>) -> Void) throws(EngineError) -> RequestID {
        try tell(.gitUnstageAll, In(workspace: workspace.id), then: then)
    }

    private struct InHunk: Encodable {
        var workspace: UInt64
        var path: String
        var hunk: Int
        var lines: [Int] = []
        var confirmed = false
        var review: String?
    }

    /// Stages hunk `hunk` (from 0) of what is not staged of `path`.
    @discardableResult
    public func stageHunk(
        _ hunk: Int, of path: String, in workspace: Workspace, review: String? = nil, then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try tell(.gitStageHunk, InHunk(workspace: workspace.id, path: path, hunk: hunk, review: review), then: then)
    }

    /// Unstages hunk `hunk` of what is staged of `path`.
    @discardableResult
    public func unstageHunk(
        _ hunk: Int, of path: String, in workspace: Workspace, review: String? = nil, then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try tell(.gitUnstageHunk, InHunk(workspace: workspace.id, path: path, hunk: hunk, review: review), then: then)
    }

    /// Stages some lines of a hunk: `lines` count every line of the
    /// hunk from 0, and each must be one that was added or removed.
    @discardableResult
    public func stageLines(
        _ lines: [Int], ofHunk hunk: Int, of path: String, in workspace: Workspace,
        review: String? = nil, then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try tell(.gitStageLines, InHunk(workspace: workspace.id, path: path, hunk: hunk, lines: lines, review: review), then: then)
    }

    @discardableResult
    public func unstageLines(
        _ lines: [Int], ofHunk hunk: Int, of path: String, in workspace: Workspace,
        review: String? = nil, then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try tell(.gitUnstageLines, InHunk(workspace: workspace.id, path: path, hunk: hunk, lines: lines, review: review), then: then)
    }

    /// Throws away what is not staged of `paths`. Asks first.
    @discardableResult
    public func discard(
        _ paths: [String], in workspace: Workspace, confirmed: Bool, review: String? = nil, then: @escaping (Result<Asked, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try askFirst(.gitDiscard, Paths(workspace: workspace.id, paths: paths, confirmed: confirmed, review: review), then: then)
    }

    /// Throws away one hunk of what is not staged of `path`. Asks
    /// first.
    @discardableResult
    public func discardHunk(
        _ hunk: Int, of path: String, in workspace: Workspace, confirmed: Bool,
        review: String? = nil, then: @escaping (Result<Asked, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try askFirst(
            .gitDiscardHunk, InHunk(workspace: workspace.id, path: path, hunk: hunk, confirmed: confirmed, review: review), then: then
        )
    }

    /// Throws away some lines of a hunk of what is not staged of
    /// `path`. Asks first.
    @discardableResult
    public func discardLines(
        _ lines: [Int], ofHunk hunk: Int, of path: String, in workspace: Workspace, confirmed: Bool,
        review: String? = nil, then: @escaping (Result<Asked, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try askFirst(
            .gitDiscardLines, InHunk(workspace: workspace.id, path: path, hunk: hunk, lines: lines, confirmed: confirmed, review: review),
            then: then
        )
    }

    /// Commits what is staged, or with `amend` puts it and the message
    /// in place of the last commit.
    @discardableResult
    public func commit(
        _ message: String, amend: Bool, in workspace: Workspace, then: @escaping (Result<Commit, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Arguments: Encodable {
            var workspace: UInt64
            var message: String
            var amend: Bool
        }
        return try ask(
            .gitCommit, Arguments(workspace: workspace.id, message: message, amend: amend),
            read: { try $0.read(as: Commit.self) }, then: then
        )
    }

    /// The log: `count` commits after the first `skip`, newest first,
    /// with the graph's row for each. Of every branch with `all`; only
    /// the commits that changed `path` if one is given. A page after
    /// the first is asked for with what the page before said its graph
    /// was `waiting` for, and its lines go on from there.
    @discardableResult
    public func log(
        in workspace: Workspace, count: Int = 200, skip: Int = 0, all: Bool = false, path: String? = nil,
        waiting: [String?] = [], then: @escaping (Result<Log, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Arguments: Encodable {
            var workspace: UInt64
            var count: Int
            var skip: Int
            var all: Bool
            var path: String?
            var waiting: [String?]
        }
        return try ask(
            .gitLog, Arguments(workspace: workspace.id, count: count, skip: skip, all: all, path: path, waiting: waiting),
            read: { try $0.read(as: Log.self) }, then: then
        )
    }

    /// Who last changed each line of the file at `path`: as it is on
    /// disk, or as `document` has it now, saved or not.
    @discardableResult
    public func blame(
        _ path: String, as document: EditorDocument?, in workspace: Workspace,
        then: @escaping (Result<[BlameLine], Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Arguments: Encodable {
            var workspace: UInt64
            var path: String
            var doc: DocumentID?
        }
        struct Lines: Decodable {
            var lines: [BlameLine]
        }
        return try ask(
            .gitBlame, Arguments(workspace: workspace.id, path: path, doc: document?.id),
            read: { try $0.read(as: Lines.self).lines }, then: then
        )
    }

    /// The last `count` places the checkout has been, newest first.
    @discardableResult
    public func reflog(
        in workspace: Workspace, count: Int = 100, then: @escaping (Result<[ReflogEntry], Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Arguments: Encodable {
            var workspace: UInt64
            var count: Int
        }
        struct Entries: Decodable {
            var entries: [ReflogEntry]
        }
        return try ask(
            .gitReflog, Arguments(workspace: workspace.id, count: count), read: { try $0.read(as: Entries.self).entries },
            then: then
        )
    }

    // MARK: Branches

    @discardableResult
    public func branches(
        in workspace: Workspace, then: @escaping (Result<[Branch], Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Branches: Decodable {
            var branches: [Branch]
        }
        return try ask(.gitBranches, In(workspace: workspace.id), read: { try $0.read(as: Branches.self).branches }, then: then)
    }

    private struct Named: Encodable {
        var workspace: UInt64
        var name: String
        var base: String?
        var `switch` = false
        var confirmed = false
    }

    /// Makes the branch `name` at `base`, or where the checkout is,
    /// and with `switching` checks it out.
    @discardableResult
    public func createBranch(
        _ name: String, from base: String?, switching: Bool, in workspace: Workspace,
        then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try tell(.gitBranchCreate, Named(workspace: workspace.id, name: name, base: base, switch: switching), then: then)
    }

    /// Checks out the branch `name`.
    @discardableResult
    public func switchTo(
        _ name: String, in workspace: Workspace, then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try tell(.gitSwitch, Named(workspace: workspace.id, name: name), then: then)
    }

    /// Deletes the branch `name`. Asks first if commits would be lost.
    @discardableResult
    public func deleteBranch(
        _ name: String, in workspace: Workspace, confirmed: Bool, then: @escaping (Result<Asked, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try askFirst(.gitBranchDelete, Named(workspace: workspace.id, name: name, confirmed: confirmed), then: then)
    }

    @discardableResult
    public func renameBranch(
        _ from: String, to: String, in workspace: Workspace, then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Rename: Encodable {
            var workspace: UInt64
            var from: String
            var to: String
        }
        return try tell(.gitBranchRename, Rename(workspace: workspace.id, from: from, to: to), then: then)
    }

    // MARK: Stashes

    @discardableResult
    public func stashes(
        in workspace: Workspace, then: @escaping (Result<[Stash], Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Stashes: Decodable {
            var stashes: [Stash]
        }
        return try ask(.gitStashes, In(workspace: workspace.id), read: { try $0.read(as: Stashes.self).stashes }, then: then)
    }

    /// Puts away what has changed; with `untracked`, what git does not
    /// know too. With `paths`, only what has changed in those files,
    /// by path from the repository's top, leaving the rest as it is.
    /// Whether there was anything to put away.
    @discardableResult
    public func stash(
        message: String?, untracked: Bool, paths: [String] = [], in workspace: Workspace,
        then: @escaping (Result<Bool, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Arguments: Encodable {
            var workspace: UInt64
            var message: String?
            var untracked: Bool
            var paths: [String]
        }
        struct Stashed: Decodable {
            var stashed: Bool
        }
        return try ask(
            .gitStash, Arguments(workspace: workspace.id, message: message, untracked: untracked, paths: paths),
            read: { try $0.read(as: Stashed.self).stashed }, then: then
        )
    }

    private struct Stashed: Encodable {
        var workspace: UInt64
        var index: Int
        var confirmed = false
    }

    /// Brings stash `index` back, and keeps it.
    @discardableResult
    public func applyStash(
        _ index: Int, in workspace: Workspace, then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try tell(.gitStashApply, Stashed(workspace: workspace.id, index: index), then: then)
    }

    /// Brings stash `index` back, and lets it go.
    @discardableResult
    public func popStash(
        _ index: Int, in workspace: Workspace, then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try tell(.gitStashPop, Stashed(workspace: workspace.id, index: index), then: then)
    }

    /// Lets stash `index` go without bringing it back. Asks first.
    @discardableResult
    public func dropStash(
        _ index: Int, in workspace: Workspace, confirmed: Bool, then: @escaping (Result<Asked, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try askFirst(.gitStashDrop, Stashed(workspace: workspace.id, index: index, confirmed: confirmed), then: then)
    }

    // MARK: Remotes

    @discardableResult
    public func fetch(in workspace: Workspace, then: @escaping (Result<Void, Failure>) -> Void) throws(EngineError) -> RequestID {
        try tell(.gitFetch, In(workspace: workspace.id), then: then)
    }

    @discardableResult
    public func pull(in workspace: Workspace, then: @escaping (Result<Void, Failure>) -> Void) throws(EngineError) -> RequestID {
        try tell(.gitPull, In(workspace: workspace.id), then: then)
    }

    /// Pushes the branch that is checked out. With `force` it
    /// overwrites what the remote has, if that is still what was last
    /// seen there, and asks first. With `setUpstream` it pushes to a
    /// branch of the same name, and follows it.
    @discardableResult
    public func push(
        in workspace: Workspace, force: Bool = false, setUpstream: Bool = false, confirmed: Bool = false,
        then: @escaping (Result<Asked, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Arguments: Encodable {
            var workspace: UInt64
            var force: Bool
            var setUpstream: Bool
            var confirmed: Bool
        }
        return try askFirst(
            .gitPush, Arguments(workspace: workspace.id, force: force, setUpstream: setUpstream, confirmed: confirmed),
            then: then
        )
    }

    // MARK: Worktrees

    @discardableResult
    public func worktrees(
        in workspace: Workspace, then: @escaping (Result<[Worktree], Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Worktrees: Decodable {
            var worktrees: [Worktree]
        }
        return try ask(
            .gitWorktrees, In(workspace: workspace.id), read: { try $0.read(as: Worktrees.self).worktrees }, then: then
        )
    }

    /// Makes a worktree in the folder `path`.
    @discardableResult
    public func addWorktree(
        at path: String, _ new: NewWorktree, in workspace: Workspace, then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Arguments: Encodable {
            var workspace: UInt64
            var path: String
            var branch: String?
            var base: String?
            var existing: String?
            var detached: String?
        }
        var arguments = Arguments(workspace: workspace.id, path: path)
        switch new {
        case let .branch(name, base):
            arguments.branch = name
            arguments.base = base
        case let .existing(branch):
            arguments.existing = branch
        case let .detached(commit):
            arguments.detached = commit
        }
        return try tell(.gitWorktreeAdd, arguments, then: then)
    }

    private struct AtPath: Encodable {
        var workspace: UInt64
        var path: String
        var reason: String?
        var confirmed = false
    }

    /// Removes the worktree at `path`: its folder, not its branch.
    /// Asks first if work in it would be lost.
    @discardableResult
    public func removeWorktree(
        at path: String, in workspace: Workspace, confirmed: Bool, then: @escaping (Result<Asked, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try askFirst(.gitWorktreeRemove, AtPath(workspace: workspace.id, path: path, confirmed: confirmed), then: then)
    }

    /// Forgets the worktrees whose folders are gone.
    @discardableResult
    public func pruneWorktrees(
        in workspace: Workspace, then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try tell(.gitWorktreePrune, In(workspace: workspace.id), then: then)
    }

    @discardableResult
    public func lockWorktree(
        at path: String, reason: String?, in workspace: Workspace, then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try tell(.gitWorktreeLock, AtPath(workspace: workspace.id, path: path, reason: reason), then: then)
    }

    @discardableResult
    public func unlockWorktree(
        at path: String, in workspace: Workspace, then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try tell(.gitWorktreeUnlock, AtPath(workspace: workspace.id, path: path), then: then)
    }

    // MARK: Conflicts

    /// Settles the conflict in `path` by taking one side whole. Asks
    /// first.
    @discardableResult
    public func resolve(
        _ path: String, taking side: Side, in workspace: Workspace, confirmed: Bool,
        then: @escaping (Result<Asked, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Arguments: Encodable {
            var workspace: UInt64
            var path: String
            var side: Side
            var confirmed: Bool
        }
        return try askFirst(
            .gitResolve, Arguments(workspace: workspace.id, path: path, side: side, confirmed: confirmed), then: then
        )
    }

    /// The places the file at `path` is in conflict, as it is on disk.
    @discardableResult
    public func conflicts(
        of path: String, in workspace: Workspace, then: @escaping (Result<Conflicts, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Arguments: Encodable {
            var workspace: UInt64
            var path: String
        }
        return try ask(
            .gitConflicts, Arguments(workspace: workspace.id, path: path), read: { try $0.read(as: Conflicts.self) }, then: then
        )
    }

    /// Settles place `region` (from 0, as `conflicts` listed it) of
    /// the file at `path` with the lines `take` names. `key` is the
    /// place's own, as `conflicts` gave it: if the file has changed so
    /// that it is no longer that place, nothing is done. Taking one
    /// side asks first; both does not. The file is staged once no
    /// place is left.
    @discardableResult
    public func resolveRegion(
        _ region: Int, key: String, of path: String, taking take: Take, in workspace: Workspace, confirmed: Bool,
        then: @escaping (Result<Asked, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Arguments: Encodable {
            var workspace: UInt64
            var path: String
            var region: Int
            var key: String
            var take: Take
            var confirmed: Bool
        }
        return try askFirst(
            .gitResolveRegion,
            Arguments(workspace: workspace.id, path: path, region: region, key: key, take: take, confirmed: confirmed), then: then
        )
    }

    /// Calls off the fetch, pull, or push that is `request`, running
    /// or waiting its turn. Whether there was one to call off: its own
    /// answer, when it comes, is a refusal whose code is `cancelled`.
    @discardableResult
    public func cancel(_ request: RequestID) throws(EngineError) -> Bool {
        struct Arguments: Encodable {
            var request: RequestID
        }
        struct Answer: Decodable {
            var cancelled: Bool
        }
        let answer: Answer = try session.run(.gitCancel, Arguments(request: request))
        return answer.cancelled
    }
}

extension Git {
    /// A place git marked in a file it could not merge.
    public struct ConflictRegion: Decodable, Equatable, Sendable {
        /// The lines its first mark and its last are on, from 0.
        public var startLine: Int
        public var endLine: Int
        /// What git calls each side beside its mark.
        public var oursLabel: String
        public var baseLabel: String?
        public var theirsLabel: String
        /// Each side's lines, with their line endings; what both
        /// started from only where git wrote it.
        public var ours: [String]
        public var base: [String]?
        public var theirs: [String]
        /// What the place is settled by: the engine refuses a key that
        /// is no longer this place's, the file having changed.
        public var key: String
    }

    /// The places a file is in conflict, in order.
    public struct Conflicts: Decodable, Equatable, Sendable {
        public var regions: [ConflictRegion]

        public init(regions: [ConflictRegion]) {
            self.regions = regions
        }
    }

    /// Which lines settle a place in conflict.
    public enum Take: String, Encodable, Sendable {
        case ours
        case theirs
        /// Ours and then theirs.
        case both
        /// What both sides started from.
        case base
    }
}

extension Git {
    /// The day `time` (seconds since 1970) fell on in `zone`, as
    /// `2026-01-02`: how a list says when a commit was made.
    public static func day(_ time: Int64, in zone: TimeZone = .current) -> String {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = zone
        let day = calendar.dateComponents([.year, .month, .day], from: Date(timeIntervalSince1970: TimeInterval(time)))
        func digits(_ number: Int?, _ width: Int) -> String {
            let text = String(number ?? 0)
            return String(repeating: "0", count: max(0, width - text.count)) + text
        }
        return "\(digits(day.year, 4))-\(digits(day.month, 2))-\(digits(day.day, 2))"
    }
}

extension Git.Stash {
    /// What it holds, for a list: how many files, then which.
    public var holds: String {
        switch files.count {
        case 0: "no files"
        case 1: "1 file: \(files[0])"
        default: "\(files.count) files: \(files.joined(separator: ", "))"
        }
    }
}

extension Git.Worktree {
    /// What a person calls the worktree: its folder's name.
    public var name: String {
        (path as NSString).lastPathComponent
    }

    /// How it stands, in a few words for a list: what is checked out
    /// in it, how much has changed there, how far it is from what it
    /// follows, and whether it is locked or its folder is gone.
    public var summary: String {
        var parts = [bare ? "bare" : branch ?? "at \(String((head ?? "").prefix(7)))"]
        if changes > 0 { parts.append("\(changes) changed") }
        if ahead > 0 { parts.append("\(ahead) ahead") }
        if behind > 0 { parts.append("\(behind) behind") }
        if let locked { parts.append(locked.isEmpty ? "locked" : "locked: \(locked)") }
        if prunable != nil { parts.append("its folder is gone") }
        return parts.joined(separator: ", ")
    }
}

extension Git {
    /// Where a new worktree on `branch` goes: beside `main`, the
    /// repository's own folder, in a folder named for both
    /// (`drift-fix-it` beside `drift`). Whatever the branch is called,
    /// that is one folder, beside the repository's.
    public static func worktreePlace(for branch: String, beside main: String) -> String {
        let folder = main as NSString
        // Letters, digits, and the three marks a folder's name is
        // none the worse for. Anything else, a slash above all, is a
        // dash: the name is one folder's and leads nowhere.
        let safe = String(branch.map { $0.isLetter || $0.isNumber || "._-".contains($0) ? $0 : "-" })
        return (folder.deletingLastPathComponent as NSString)
            .appendingPathComponent("\(folder.lastPathComponent)-\(safe)")
    }

    /// The folders that hold the own files (`HEAD`, the index, refs)
    /// of the repository checked out at `root`, other than any inside
    /// `folder`: what a window on `folder` has to watch besides it to
    /// see a commit made in a terminal. Read from `root/.git`, a folder
    /// or a file naming one; a worktree's names a folder inside the
    /// repository's own, whose files it shares (`commondir`), and then
    /// only that one is given.
    public static func repositoryFolders(of root: String, outside folder: String) -> [String] {
        let files = FileManager.default
        let dotGit = (root as NSString).appendingPathComponent(".git")
        var isFolder: ObjCBool = false
        guard files.fileExists(atPath: dotGit, isDirectory: &isFolder) else { return [] }
        var own = dotGit
        if !isFolder.boolValue {
            guard let said = try? String(contentsOfFile: dotGit, encoding: .utf8),
                  let line = said.split(separator: "\n").first, line.hasPrefix("gitdir: ")
            else { return [] }
            own = resolved(String(line.dropFirst("gitdir: ".count)), from: root)
        }
        var found = [own]
        if let shared = try? String(contentsOfFile: (own as NSString).appendingPathComponent("commondir"), encoding: .utf8) {
            found.append(resolved(shared.trimmingCharacters(in: .whitespacesAndNewlines), from: own))
        }
        // A folder inside another that is watched is watched already.
        let inside = { (path: String, other: String) in path == other || path.hasPrefix(other + "/") }
        var kept: [String] = []
        for path in found where !inside(path, folder) {
            if kept.contains(where: { inside(path, $0) }) { continue }
            kept.removeAll { inside($0, path) }
            kept.append(path)
        }
        return kept
    }

    /// Whether `root`, the top of a checkout, is a worktree other than
    /// the repository's own folder: its `.git` is a file naming the
    /// folder its own files are in, not that folder.
    public static func isWorktree(_ root: String) -> Bool {
        var isFolder: ObjCBool = false
        let dotGit = (root as NSString).appendingPathComponent(".git")
        return FileManager.default.fileExists(atPath: dotGit, isDirectory: &isFolder) && !isFolder.boolValue
    }

    /// `path` as a whole path: as it is if it is one, else from `base`.
    private static func resolved(_ path: String, from base: String) -> String {
        let whole = path.hasPrefix("/") ? path : (base as NSString).appendingPathComponent(path)
        // Not `standardizingPath`, which takes `/private` off a path.
        return URL(fileURLWithPath: whole).standardized.path
    }

    /// Worktrees as a list shows them: the repository's own folder,
    /// which git names first, then the rest by name.
    public static func inOrder(_ worktrees: [Worktree]) -> [Worktree] {
        guard let main = worktrees.first else { return [] }
        return [main] + worktrees.dropFirst().sorted { ($0.name, $0.path) < ($1.name, $1.path) }
    }
}

extension Git.Failure {
    /// What was said, in one line: the line of git's that says why
    /// (the first it marks `fatal:` or `error:`), or failing that the
    /// last thing it said.
    public var said: String {
        let lines = message.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        for line in lines {
            for mark in ["fatal: ", "error: "] where line.hasPrefix(mark) {
                return String(line.dropFirst(mark.count))
            }
        }
        // Advice is not the reason, unless it is all there is.
        let reasons = lines.filter { !$0.hasPrefix("hint:") }
        guard let first = reasons.first, let last = reasons.last else {
            return lines.first.map { $0.dropFirst("hint:".count).trimmingCharacters(in: .whitespaces) }
                ?? "git refused, and did not say why"
        }
        // A first line that only announces a list is said with the
        // first of what it lists.
        if first.hasSuffix(":"), reasons.count > 1 {
            let more = reasons.count > 2 ? ", and \(reasons.count - 2) more" : ""
            return "\(first) \(reasons[1])\(more)"
        }
        return last
    }
}

extension Git.Status {
    /// Where the checkout is, in a few words for a status line: the
    /// branch, how far it is from the one it follows, and how much has
    /// changed. Nil for a folder that is in no repository.
    public var summary: String? {
        guard repository else { return nil }
        var parts = [head.branch ?? "at \(String((head.commit ?? "").prefix(7)))"]
        if head.commit == nil { parts.append("no commits yet") }
        if head.ahead > 0 { parts.append("\(head.ahead) ahead") }
        if head.behind > 0 { parts.append("\(head.behind) behind") }
        let conflicts = entries.count(where: \.conflicted)
        if conflicts > 0 { parts.append(conflicts == 1 ? "1 conflict" : "\(conflicts) conflicts") }
        if !entries.isEmpty { parts.append("\(entries.count) changed") }
        return parts.joined(separator: ", ")
    }
}

/// What has changed in a checkout, as a list for a panel: the files in
/// conflict, then what is staged, then what is not, each in order of
/// path, with one of them selected. A file with some changes staged and
/// some not is in both.
public struct ChangesList: Equatable, Sendable {
    /// A part of the list.
    public enum Section: Int, CaseIterable, Sendable {
        case conflicts
        case staged
        case changes

        /// What the part is called.
        public var title: String {
            switch self {
            case .conflicts: "Conflicts"
            case .staged: "Staged"
            case .changes: "Changes"
            }
        }
    }

    /// One file in one part of the list.
    public struct Row: Equatable, Sendable {
        public var section: Section
        /// From the repository's top folder.
        public var path: String
        /// What it was called, if it has been renamed.
        public var from: String?
        /// What happened to it, as a letter: M, A, D, R, C, T, U, or ?
        /// for a file git does not know.
        public var letter: String
        /// The place of the repository it is in, in a list by
        /// repository; 0 in a list of one.
        public var repository: Int

        public init(section: Section, path: String, from: String?, letter: String, repository: Int = 0) {
            self.section = section
            self.path = path
            self.from = from
            self.letter = letter
            self.repository = repository
        }

        /// The file's own name.
        public var name: String { (path as NSString).lastPathComponent }

        /// The folder it is in, from the top; empty at the top.
        public var folder: String { (path as NSString).deletingLastPathComponent }
    }

    public private(set) var rows: [Row] = []
    /// Which row is selected, if one is.
    public private(set) var selection: Int?

    public init(_ status: Git.Status) {
        rows = Self.rows(of: status)
    }

    /// A repository's heading in a list by repository.
    public struct Repository: Equatable, Sendable {
        public var root: String
        public var title: String
        /// Where its checkout is: "main, 2 ahead, 3 changed".
        public var summary: String
    }

    /// Whether the list is of several folders, by repository: a window
    /// of several. A list of one repository's status is not.
    public private(set) var several = false
    /// The repositories, in a list by repository; none in one of one.
    public private(set) var repositories: [Repository] = []
    /// The repository chosen, in a list by repository: that of the
    /// selected row, or one whose heading was chosen. What is committed
    /// goes to it.
    public private(set) var chosen: Int?

    /// A list by repository, of `repositories`.
    public init(repositories: [FolderRepository]) {
        update(repositories: repositories)
    }

    /// Takes in how the repositories stand now.
    public mutating func update(repositories found: [FolderRepository]) {
        let was = selected.map { (root: repositories.indices.contains($0.repository) ? repositories[$0.repository].root : "", row: $0) }
        let wasChosen = chosen.flatMap { repositories.indices.contains($0) ? repositories[$0].root : nil }
        let at = selection
        several = true
        repositories = found.map { repository in
            let summary = repository.status.summary ?? ""
            return Repository(
                root: repository.root, title: repository.title,
                summary: repository.status.entries.isEmpty ? "\(summary), nothing changed" : summary
            )
        }
        rows = found.indices.flatMap { index in
            Self.rows(of: found[index].status).map { row in
                var row = row
                row.repository = index
                return row
            }
        }
        chosen = wasChosen.flatMap { root in repositories.firstIndex { $0.root == root } }
        guard let was, let at, !rows.isEmpty else {
            selection = nil
            return
        }
        guard let repository = repositories.firstIndex(where: { $0.root == was.root }) else {
            selection = nil
            return
        }
        let theirs = rows.indices.filter { rows[$0].repository == repository }
        selection = theirs.first { rows[$0].section == was.row.section && rows[$0].path == was.row.path }
            ?? theirs.first { rows[$0].path == was.row.path }
            ?? (rows.indices.contains(at) && rows[at].repository == repository ? at : theirs.first)
        if let selection { chosen = rows[selection].repository }
    }

    /// Chooses the repository at place `index`, as clicking its heading
    /// does; a row of another is no longer selected.
    public mutating func choose(_ index: Int) {
        guard repositories.indices.contains(index) else { return }
        chosen = index
        if let row = selected, row.repository != index { selection = nil }
    }

    /// The letter for a change.
    public static func letter(_ change: Git.Change) -> String {
        switch change {
        case .none: ""
        case .modified: "M"
        case .added: "A"
        case .deleted: "D"
        case .renamed: "R"
        case .copied: "C"
        case .typeChanged: "T"
        case .unmerged: "U"
        case .untracked: "?"
        case .ignored: "!"
        }
    }

    private static func rows(of status: Git.Status) -> [Row] {
        let entries = status.entries.sorted { $0.path < $1.path }
        var rows: [Row] = []
        for entry in entries where entry.conflicted {
            rows.append(Row(section: .conflicts, path: entry.path, from: entry.from, letter: "U"))
        }
        for entry in entries where !entry.conflicted && entry.index != .none && entry.index != .untracked && entry.index != .ignored {
            rows.append(Row(section: .staged, path: entry.path, from: entry.from, letter: letter(entry.index)))
        }
        for entry in entries where !entry.conflicted && entry.worktree != .none && entry.worktree != .ignored {
            rows.append(Row(section: .changes, path: entry.path, from: nil, letter: letter(entry.worktree)))
        }
        return rows
    }

    /// The row that is selected.
    public var selected: Row? {
        selection.flatMap { rows.indices.contains($0) ? rows[$0] : nil }
    }

    /// How many rows a part has.
    public func count(in section: Section) -> Int {
        rows.count { $0.section == section }
    }

    /// Selects row `index`, or nothing.
    public mutating func select(_ index: Int?) {
        selection = index.flatMap { rows.indices.contains($0) ? $0 : nil }
        if several, let row = selected { chosen = row.repository }
    }

    /// Moves the selection up or down, stopping at the ends. From
    /// nothing, down is the first row and up the last.
    public mutating func move(by delta: Int) {
        guard !rows.isEmpty else { return }
        if let selection {
            self.selection = min(max(0, selection + delta), rows.count - 1)
        } else {
            selection = delta >= 0 ? 0 : rows.count - 1
        }
        if several, let row = selected { chosen = row.repository }
    }

    /// Takes in a new status. The selection stays on its file: in the
    /// same part if it is still there, in another if it has moved (it
    /// was staged), and failing that on whatever row is where it was.
    public mutating func update(_ status: Git.Status) {
        let was = selected
        let at = selection
        rows = Self.rows(of: status)
        several = false
        repositories = []
        chosen = nil
        guard let was, let at, !rows.isEmpty else {
            selection = nil
            return
        }
        selection = rows.firstIndex { $0.section == was.section && $0.path == was.path }
            ?? rows.firstIndex { $0.path == was.path }
            ?? min(at, rows.count - 1)
    }
}
