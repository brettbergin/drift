import Foundation

/// The language servers of one engine, as the shell sees them.
///
/// The engine starts a server when a document is shown to it, keeps the
/// server's copy of the text current, and never waits: what is asked
/// here answers at once with a number, and the answer comes later, as
/// an event. `pump` takes in what has happened, hands each answer to
/// whoever asked, and tells whoever is observing the rest: what a
/// server found wrong, that one started or died, what one said. A
/// window calls `listen`, which pumps on a timer for as long as there
/// is a server to hear from.
///
/// One of these belongs to a session (`EngineSession.languageServers`),
/// so every window of the app hears the same servers.
public final class LanguageServers {
    /// The engine these are the servers of. Held weakly, since it is
    /// the engine that holds these: asked anything after the engine has
    /// gone, they say it is not there.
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

    // MARK: What the engine says

    /// How a server is doing.
    public enum State: String, Decodable, Sendable {
        case starting
        case running
        case stopped
        case failed
    }

    /// A server that has been started.
    public struct Server: Decodable, Equatable, Sendable {
        public var id: UInt64
        public var name: String
        /// The folder it serves.
        public var root: String
        public var state: State
        /// Why it failed, if it did.
        public var message: String?
        /// What it is in the middle of, if it has said.
        public var progress: String?
        /// What it can be asked. Nil until it has said what it can do.
        public var can: [String]?
        /// The keys it wants to hear of as they are typed. Nil until it
        /// has said what it can do.
        public var triggers: Triggers?

        public init(
            id: UInt64, name: String, root: String, state: State, message: String? = nil, progress: String? = nil,
            can: [String]? = nil, triggers: Triggers? = nil
        ) {
            self.id = id
            self.name = name
            self.root = root
            self.state = state
            self.message = message
            self.progress = progress
            self.can = can
            self.triggers = triggers
        }
    }

    /// The keys a server wants to hear of as they are typed, as it
    /// listed them: none, if it listed none.
    public struct Triggers: Decodable, Equatable, Sendable {
        /// Those that ask what could be typed.
        public var completion: [String]
        /// Those that ask how the function being called is called.
        public var signature: [String]
        /// Those that ask that again while it is being shown.
        public var signatureAgain: [String]

        public init(completion: [String], signature: [String], signatureAgain: [String]) {
            self.completion = completion
            self.signature = signature
            self.signatureAgain = signatureAgain
        }
    }

    /// A server a pack names whose program was not found.
    public struct Missing: Decodable, Equatable, Sendable {
        public var name: String
        /// The pack that names it.
        public var language: String
        /// The program that was looked for.
        public var program: String
        /// The command a person would run to get it.
        public var install: String?
        /// How drift gets it itself, if it can (`ServerSupply`).
        public var provide: Provide?

        public init(name: String, language: String, program: String, install: String?, provide: Provide? = nil) {
            self.name = name
            self.language = language
            self.program = program
            self.install = install
            self.provide = provide
        }

        /// What to tell a person about it, in a line.
        public static func notice(for missing: Missing) -> String {
            guard let install = missing.install else { return "\(missing.name) is not installed" }
            return "\(missing.name) is not installed. To get it: \(install)"
        }
    }

    /// How drift gets a server itself, at a version it pins, as its
    /// pack says (`provide`, docs/packs.md).
    public struct Provide: Codable, Equatable, Hashable, Sendable {
        /// `npm`, `go`, or `gem`.
        public var by: String
        /// What that tool calls it.
        public var package: String
        /// The version; none for npm, whose lockfile pins it.
        public var version: String?

        public init(by: String, package: String, version: String? = nil) {
            self.by = by
            self.package = package
            self.version = version
        }
    }

    /// A server a pack names, as `known()` lists it.
    public struct Known: Decodable, Equatable, Sendable {
        /// The pack's name and title.
        public var language: String
        public var title: String
        public var name: String
        /// How it is started: as your settings say, when `yours`.
        public var command: [String]
        public var yours: Bool
        public var install: String?
        public var provide: Provide?
        /// Its program, where it was found on the search path.
        public var found: String?

        public init(
            language: String, title: String, name: String, command: [String], yours: Bool = false,
            install: String? = nil, provide: Provide? = nil, found: String? = nil
        ) {
            self.language = language
            self.title = title
            self.name = name
            self.command = command
            self.yours = yours
            self.install = install
            self.provide = provide
            self.found = found
        }
    }

    /// What showing a document to its server came to.
    public struct Shown: Decodable, Equatable, Sendable {
        /// The server it was shown to.
        public var server: Server?
        /// The server it would have been shown to, were it installed.
        public var missing: Missing?
        /// Why a server that was found could not be started.
        public var problem: String?
    }

    /// Every server that has been started, and every one that was
    /// looked for and is missing.
    public struct Status: Decodable, Equatable, Sendable {
        public var servers: [Server]
        public var missing: [Missing]

        public init(servers: [Server], missing: [Missing]) {
            self.servers = servers
            self.missing = missing
        }
    }

    /// A stretch of text: from a line and column up to another.
    public struct Span: Codable, Equatable, Sendable {
        public var line: UInt64
        public var column: UInt64
        public var endLine: UInt64
        public var endColumn: UInt64

        public init(line: UInt64, column: UInt64, endLine: UInt64, endColumn: UInt64) {
            self.line = line
            self.column = column
            self.endLine = endLine
            self.endColumn = endColumn
        }

        public var start: TextPosition { TextPosition(line: line, column: column) }
        public var end: TextPosition { TextPosition(line: endLine, column: endColumn) }
    }

    /// A stretch of a file.
    public struct Location: Decodable, Equatable, Sendable {
        /// The file, by its whole path.
        public var path: String
        public var line: UInt64
        public var column: UInt64
        public var endLine: UInt64
        public var endColumn: UInt64
        /// The line it is on, to show; of a very long line, the part
        /// around it. Nil if the file could not be read.
        public var text: String?
        /// Where it starts in `text`, in UTF-16 units.
        public var textColumn: Int?

        public init(
            path: String, line: UInt64, column: UInt64, endLine: UInt64, endColumn: UInt64, text: String? = nil,
            textColumn: Int? = nil
        ) {
            self.path = path
            self.line = line
            self.column = column
            self.endLine = endLine
            self.endColumn = endColumn
            self.text = text
            self.textColumn = textColumn
        }

        public var position: TextPosition { TextPosition(line: line, column: column) }
    }

    /// What a server says about the thing at a place.
    public struct Hover: Decodable, Equatable, Sendable {
        public var text: String
        /// Whether `text` is Markdown, and not text to show as it is.
        public var markdown: Bool
        /// The stretch it is about, if the server said.
        public var span: Span?

        public init(text: String, markdown: Bool, span: Span?) {
            self.text = text
            self.markdown = markdown
            self.span = span
        }
    }

    public enum Severity: String, Decodable, Sendable {
        case error
        case warning
        case info
        case hint
    }

    /// Something wrong with a stretch of text.
    public struct Diagnostic: Decodable, Equatable, Sendable {
        public var line: UInt64
        public var column: UInt64
        public var endLine: UInt64
        public var endColumn: UInt64
        public var severity: Severity
        public var message: String
        /// Who says: the tool's name.
        public var source: String?
        /// The tool's name or number for this kind of thing.
        public var code: String?

        public init(
            line: UInt64, column: UInt64, endLine: UInt64, endColumn: UInt64, severity: Severity, message: String,
            source: String?, code: String?
        ) {
            self.line = line
            self.column = column
            self.endLine = endLine
            self.endColumn = endColumn
            self.severity = severity
            self.message = message
            self.source = source
            self.code = code
        }

        public var position: TextPosition { TextPosition(line: line, column: column) }
    }

    /// What is wrong with one file.
    public struct FileProblems: Decodable, Equatable, Sendable {
        public var path: String
        /// The document, if the file is open.
        public var document: DocumentID?
        public var errors: Int
        public var warnings: Int
        public var diagnostics: [Diagnostic]

        private enum CodingKeys: String, CodingKey {
            case path, errors, warnings, diagnostics
            case document = "doc"
        }
    }

    public struct ProblemCount: Equatable, Sendable {
        public var errors: Int
        public var warnings: Int

        public init(errors: Int, warnings: Int) {
            self.errors = errors
            self.warnings = warnings
        }
    }

    /// One change to a document: a stretch of it, and what goes there.
    public struct TextEdit: Codable, Equatable, Sendable {
        public var line: UInt64
        public var column: UInt64
        public var endLine: UInt64
        public var endColumn: UInt64
        public var text: String

        public init(line: UInt64, column: UInt64, endLine: UInt64, endColumn: UInt64, text: String) {
            self.line = line
            self.column = column
            self.endLine = endLine
            self.endColumn = endColumn
            self.text = text
        }
    }

    /// The changes to one file.
    public struct FileEdit: Codable, Equatable, Sendable {
        public var version: Int?
        public var path: String
        public var edits: [TextEdit]

        public init(path: String, edits: [TextEdit]) {
            self.path = path
            self.edits = edits
        }
    }

    /// Something an edit does to a file itself: makes it, renames it,
    /// or deletes it.
    public struct FileOperation: Codable, Equatable, Sendable {
        public enum Kind: String, Codable, Sendable {
            case create
            case rename
            case delete
        }

        public var kind: Kind
        /// The file made or deleted, or the name a renamed one has now.
        public var path: String
        /// The name a renamed file is to have.
        public var to: String?
        /// Making or renaming: a file already there is replaced.
        public var overwrite: Bool
        /// Making or renaming: a file already there is left, and
        /// nothing is done.
        public var ignoreIfExists: Bool
        /// Deleting: a folder goes with all that is in it.
        public var recursive: Bool
        /// Deleting: it is no failure for there to be nothing there.
        public var ignoreIfNotExists: Bool
        /// How many of the edit's `files` are changed before this is
        /// done.
        public var before: Int

        public init(
            kind: Kind, path: String, to: String? = nil, overwrite: Bool = false, ignoreIfExists: Bool = false,
            recursive: Bool = false, ignoreIfNotExists: Bool = false, before: Int = 0
        ) {
            self.kind = kind
            self.path = path
            self.to = to
            self.overwrite = overwrite
            self.ignoreIfExists = ignoreIfExists
            self.recursive = recursive
            self.ignoreIfNotExists = ignoreIfNotExists
            self.before = before
        }
    }

    /// Changes across files: a rename, a fix.
    public struct WorkspaceEdit: Codable, Equatable, Sendable {
        public var server: UInt64?
        /// The files whose text changes, in the order to change them.
        public var files: [FileEdit]
        /// What is done to files themselves, in order.
        public var operations: [FileOperation]
        /// What the server asked for that drift does not do, in words.
        public var unsupported: [String]

        public init(files: [FileEdit], operations: [FileOperation] = [], unsupported: [String] = []) {
            self.files = files
            self.operations = operations
            self.unsupported = unsupported
        }

        private enum CodingKeys: String, CodingKey {
            case server
            case files
            case operations
            case unsupported
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            server = try container.decodeIfPresent(UInt64.self, forKey: .server)
            files = try container.decode([FileEdit].self, forKey: .files)
            operations = try container.decodeIfPresent([FileOperation].self, forKey: .operations) ?? []
            unsupported = try container.decodeIfPresent([String].self, forKey: .unsupported) ?? []
        }

        /// How many changes to text there are, in all the files
        /// together.
        public var editCount: Int { files.reduce(0) { $0 + $1.edits.count } }

        /// Whether there is nothing in it to do: no text to change and
        /// no file to make, rename, or delete.
        public var isEmpty: Bool { editCount == 0 && operations.isEmpty }

        /// The files it makes: what it writes in them was not there to
        /// lose.
        public var created: Set<String> {
            Set(operations.filter { $0.kind == .create }.map(\.path))
        }

        /// How far it reaches, as a sentence ends: "in 3 places in 2
        /// files", or with one file "in 2 places".
        public var extent: String {
            let places = editCount == 1 ? "in 1 place" : "in \(editCount) places"
            return files.count > 1 ? "\(places) in \(files.count) files" : places
        }
    }

    /// A file that was renamed, and the open document that went with
    /// it, if one did.
    public struct RenamedFile: Codable, Equatable, Sendable {
        public var from: String
        public var to: String
        public var doc: DocumentID?

        public init(from: String, to: String, doc: DocumentID?) {
            self.from = from
            self.to = to
            self.doc = doc
        }

        private enum CodingKeys: String, CodingKey {
            case from
            case to
            case doc
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            from = try container.decode(String.self, forKey: .from)
            to = try container.decode(String.self, forKey: .to)
            doc = try container.decodeIfPresent(DocumentID.self, forKey: .doc)
        }
    }

    /// What to ask before an edit that would lose something for good.
    public struct Question: Codable, Equatable, Sendable {
        public var message: String
        public var detail: String

        public init(message: String, detail: String) {
            self.message = message
            self.detail = detail
        }
    }

    /// An edit a server asked for of its own accord that would lose
    /// something for good, and so was not made: it waits on an answer
    /// to `question` (see `claim` and `apply`).
    public struct AskedEdit: Equatable, Sendable {
        /// Which asking this is, of all there have been.
        public var number: UInt64
        /// What the server calls the edit, if it said.
        public var label: String?
        public var edit: WorkspaceEdit
        public var question: Question
    }

    /// What was done with an edit across files.
    public struct Applied: Decodable, Equatable, Sendable {
        public struct Failed: Decodable, Equatable, Sendable {
            public var path: String
            public var why: String
        }

        /// The open documents that were changed.
        public var changed: [DocumentID]
        /// The files that were written.
        public var written: [String]
        public var failed: [Failed]
        /// The files that were made.
        public var created: [String]
        /// What was renamed, and the open documents that went along.
        public var renamed: [RenamedFile]
        /// The files and folders that were deleted.
        public var deleted: [String]
        /// What to ask before the edit is made, it having not been:
        /// it would lose something for good.
        public var asked: Question?

        private enum CodingKeys: String, CodingKey {
            case changed
            case written
            case failed
            case created
            case renamed
            case deleted
            case asked
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            changed = try container.decode([DocumentID].self, forKey: .changed)
            written = try container.decode([String].self, forKey: .written)
            failed = try container.decode([Failed].self, forKey: .failed)
            created = try container.decodeIfPresent([String].self, forKey: .created) ?? []
            renamed = try container.decodeIfPresent([RenamedFile].self, forKey: .renamed) ?? []
            deleted = try container.decodeIfPresent([String].self, forKey: .deleted) ?? []
            asked = try container.decodeIfPresent(Question.self, forKey: .asked)
        }

        /// Whether anything was done.
        public var didSomething: Bool {
            !(changed.isEmpty && written.isEmpty && created.isEmpty && renamed.isEmpty && deleted.isEmpty)
        }
    }

    /// One thing a completion offers.
    public struct CompletionItem: Decodable, Equatable, Sendable {
        /// What the list shows.
        public var label: String
        public var kind: String?
        public var detail: String?
        public var documentation: String?
        /// Whether `documentation` is Markdown.
        public var markdown: Bool
        /// What choosing it inserts.
        public var insert: String
        /// The stretch that what is inserted replaces; where none is
        /// given, the word being typed.
        public var replace: Span?
        /// What the list is ordered by.
        public var sort: String
        /// What typing is matched against.
        public var filter: String
        /// Changes elsewhere that come with it: an import.
        public var extra: [TextEdit]
        public var preselect: Bool
        /// Where it is in the list the server gave: what it is asked
        /// about again by.
        public var index = 0

        private enum CodingKeys: String, CodingKey {
            case label, kind, detail, documentation, markdown, insert, replace, sort, filter, extra, preselect
        }

        public init(
            label: String, kind: String?, detail: String?, documentation: String?, markdown: Bool = false,
            insert: String, replace: Span?, sort: String, filter: String, extra: [TextEdit], preselect: Bool,
            index: Int = 0
        ) {
            self.label = label
            self.kind = kind
            self.detail = detail
            self.documentation = documentation
            self.markdown = markdown
            self.index = index
            self.insert = insert
            self.replace = replace
            self.sort = sort
            self.filter = filter
            self.extra = extra
            self.preselect = preselect
        }
    }

    public struct Completions: Decodable, Equatable, Sendable {
        public var items: [CompletionItem]
        /// Whether typing more should ask again.
        public var incomplete: Bool

        public init(items: [CompletionItem], incomplete: Bool) {
            self.items = items
            self.incomplete = incomplete
        }

        private enum CodingKeys: String, CodingKey {
            case items, incomplete
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            items = try container.decode([CompletionItem].self, forKey: .items)
            incomplete = try container.decode(Bool.self, forKey: .incomplete)
            // Each knows where it is in the list as the server gave it.
            for index in items.indices {
                items[index].index = index
            }
        }
    }

    /// One way a function can be called.
    public struct Signature: Decodable, Equatable, Sendable {
        public var label: String
        public var documentation: String?
        /// Where each parameter is in the label: a start and an end, in
        /// UTF-16 units.
        public var parameters: [[UInt64]]

        public init(label: String, documentation: String?, parameters: [[UInt64]]) {
            self.label = label
            self.documentation = documentation
            self.parameters = parameters
        }
    }

    public struct SignatureHelp: Decodable, Equatable, Sendable {
        public var signatures: [Signature]
        /// Which of them fits what has been typed.
        public var active: Int
        /// Which of its parameters is being typed, if that is known.
        public var activeParameter: Int?

        public init(signatures: [Signature], active: Int, activeParameter: Int?) {
            self.signatures = signatures
            self.active = active
            self.activeParameter = activeParameter
        }
    }

    /// Something a server offers to do about a stretch of text.
    public struct CodeAction: Decodable, Equatable, Sendable {
        public var title: String
        public var kind: String?
        /// Whether the server would pick this one.
        public var preferred: Bool
        /// The changes it makes, if it is changes.
        public var edit: WorkspaceEdit?
        /// What its server is to run, if it is that: kept as the server
        /// gave it.
        public var command: JSONValue?
        /// Why it cannot be done now, if it cannot.
        public var disabled: String?
        /// Whose it is.
        public var server: UInt64
    }

    /// A function, as a call hierarchy knows it.
    public struct CallItem: Decodable, Equatable, Sendable {
        public var name: String
        public var kind: String
        public var detail: String?
        public var path: String
        /// Where its name is.
        public var line: UInt64
        public var column: UInt64
        public var endLine: UInt64
        public var endColumn: UInt64
        /// The item as the server gave it, which is what it is asked
        /// about again.
        public var raw: JSONValue
        /// Whose it is.
        public var server: UInt64

        public var position: TextPosition { TextPosition(line: line, column: column) }
    }

    /// A function that calls, or is called by, another.
    public struct Call: Decodable, Equatable, Sendable {
        public var item: CallItem
        /// Where the calls are, in the caller.
        public var sites: [Span]
    }

    /// What formatting came to.
    public struct Formatted: Decodable, Equatable, Sendable {
        /// Whether the text was changed. Not if more was typed before
        /// the server answered.
        public var applied: Bool
        public var edits: Int

        public init(applied: Bool, edits: Int) {
            self.applied = applied
            self.edits = edits
        }
    }

    /// Why a request has no answer.
    public struct Failure: Error, Equatable, Sendable {
        public var message: String

        public init(message: String) {
            self.message = message
        }
    }

    public enum Level: String, Sendable {
        case error
        case warning
        case info
        case log
    }

    /// Something that happened, other than an answer.
    public enum Event: Equatable, Sendable {
        /// A server started, or died.
        case server(id: UInt64, name: String, state: State, message: String?)
        /// A server said what is wrong with a file, or that nothing is.
        case diagnostics(path: String, document: DocumentID?, errors: Int, warnings: Int)
        /// A server said something to the person.
        case message(server: UInt64, level: Level, text: String)
        /// A server said how far it has got. All nil when it is done.
        case progress(server: UInt64, title: String?, message: String?, percent: Int?)
        /// A server changed files of its own accord (a command it was
        /// asked to run does this).
        case edited(changed: [DocumentID], written: [String])
        /// Files were made, renamed, or deleted by an edit: by a
        /// server of its own accord, or by one made here.
        case files(created: [String], renamed: [RenamedFile], deleted: [String])
        /// A server asked of its own accord for an edit that would
        /// lose something for good. It was not made; whoever claims it
        /// (`claim`) asks the person, and makes it if they agree.
        case editAsked(AskedEdit)
        /// A server said what the names in a document are: its colors
        /// have changed.
        case tokens(document: DocumentID)
    }

    public typealias RequestID = UInt64
    public typealias ObserverID = UUID

    /// How many edits servers have asked for that had to be asked
    /// about, and which of them nobody has yet claimed.
    private var lastAsked: UInt64 = 0
    private var unclaimed: Set<UInt64> = []

    // MARK: What is kept here

    /// Who is waiting for each answer.
    private var waiting: [RequestID: (Result<JSONValue, Failure>) -> Void] = [:]
    private var observers: [ObserverID: ([Event]) -> Void] = [:]
    /// The documents that have been shown to a server, and which.
    private var serving: [DocumentID: UInt64] = [:]
    /// The servers that have been started and not seen to stop, with
    /// what each can be asked once that is known.
    private var live: [UInt64: Server] = [:]
    /// How much is wrong with each open document, as last heard.
    private var counts: [DocumentID: ProblemCount] = [:]
    private var timer: Timer?

    // MARK: Servers

    private struct Doc: Encodable {
        var doc: DocumentID
    }

    private struct NoArguments: Encodable {}

    /// Shows `document` to the server for its language, starting one if
    /// need be. A document no server serves is shown to none.
    @discardableResult
    public func open(_ document: EditorDocument) throws(EngineError) -> Shown {
        let shown: Shown = try session.run(.lspOpen, Doc(doc: document.id))
        if let server = shown.server, server.state != .failed, server.state != .stopped {
            serving[document.id] = server.id
            live[server.id] = server
        }
        return shown
    }

    /// Stops showing `document` to its server while it stays open:
    /// it was put in another language (Set Language), and `open` then
    /// shows it to its new language's server. The server lets go of
    /// what it found wrong in it, and keeps running for what else it
    /// has.
    public func close(_ document: EditorDocument) throws(EngineError) {
        serving[document.id] = nil
        counts[document.id] = nil
        let _: Nothing = try session.run(.lspClose, Doc(doc: document.id))
    }

    /// Whether `document` has a server to ask.
    public func isServing(_ document: EditorDocument) -> Bool {
        serving[document.id].map { live[$0] != nil } ?? false
    }

    /// The server `document` has to ask, if it has one.
    public func server(for document: EditorDocument) -> Server? {
        serving[document.id].flatMap { live[$0] }
    }

    /// Whether any server has been started and not stopped: whether
    /// there is anything to listen for.
    public var hasServers: Bool { !live.isEmpty }

    /// Whether there is anything to start again: a document that has
    /// been shown to a server, whether or not that server still runs.
    public var canRestart: Bool { !serving.isEmpty }

    public func status() throws(EngineError) -> Status {
        let status: Status = try session.run(.lspStatus, NoArguments())
        for server in status.servers where live[server.id] != nil {
            live[server.id] = server
        }
        return status
    }

    /// Every server the packs name, and where each one's program is.
    public func known() throws(EngineError) -> [Known] {
        struct Listed: Decodable {
            var servers: [Known]
        }
        let listed: Listed = try session.run(.lspServers, NoArguments())
        return listed.servers
    }

    /// Says where servers' programs are looked for after a project's
    /// own folders, and how long a server is given to answer.
    public func configure(path: [String]? = nil, timeout: TimeInterval? = nil) throws(EngineError) {
        struct Configure: Encodable {
            var path: [String]?
            var timeoutMs: Int?
        }
        let _: Nothing = try session.run(
            .lspConfigure, Configure(path: path, timeoutMs: timeout.map { Int($0 * 1000) })
        )
    }

    /// Has the engine read the settings file at `file` for what it says
    /// of servers (`[servers.<name>]`): now, and again whenever the file
    /// may have changed. A server whose settings changed is told. One
    /// the file now says to start another way is let go and started
    /// that way, so which server each document has is asked again.
    public func readSettings(at file: String) throws(EngineError) {
        try readSettings(Configure(settings: file))
    }

    /// Has the engine read your settings for servers where `location`
    /// keeps them: in the settings database (each server an entry of
    /// kind `server`) when it has one, and otherwise in its config.toml.
    /// As `readSettings(at:)` does.
    public func readSettings(in location: DriftConfigLocation) throws(EngineError) {
        if location.database != nil {
            try readSettings(Configure(database: true))
        } else {
            try readSettings(at: location.config.path)
        }
    }

    private struct Configure: Encodable {
        var settings: String?
        var database: Bool?
    }

    private func readSettings(_ configure: Configure) throws(EngineError) {
        let _: Nothing = try session.run(.lspConfigure, configure)
        let shown = Array(serving.keys)
        guard !shown.isEmpty else { return }
        live.removeAll()
        serving.removeAll()
        for id in shown {
            guard let again = try? session.run(.lspOpen, Doc(doc: id), as: Shown.self), let server = again.server else {
                continue
            }
            serving[id] = server.id
            live[server.id] = server
        }
    }

    /// Lets every server go.
    public func stop() throws(EngineError) {
        let _: Nothing = try session.run(.lspStop, NoArguments())
        live.removeAll()
        serving.removeAll()
        stopListening()
    }

    /// Lets every server go and starts them again, each with what it
    /// had been shown.
    public func restart() throws(EngineError) {
        let shown = Array(serving.keys)
        let _: Nothing = try session.run(.lspRestart, NoArguments())
        live.removeAll()
        serving.removeAll()
        for id in shown {
            // A document that has since closed is no longer anyone's.
            guard let again = try? session.run(.lspOpen, Doc(doc: id), as: Shown.self), let server = again.server else {
                continue
            }
            serving[id] = server.id
            live[server.id] = server
        }
    }

    /// Lets server `id` go and starts it again, with what it had been
    /// shown: one that has died, or gone wrong, when the others are
    /// fine.
    public func restart(_ id: UInt64) throws(EngineError) {
        struct One: Encodable {
            var server: UInt64
        }
        let shown = serving.filter { $0.value == id }.map(\.key)
        let _: Nothing = try session.run(.lspRestart, One(server: id))
        live[id] = nil
        for document in shown {
            serving[document] = nil
            // The engine has shown it to the server it started; this
            // asks which that is.
            guard let again = try? session.run(.lspOpen, Doc(doc: document), as: Shown.self), let server = again.server
            else { continue }
            serving[document] = server.id
            live[server.id] = server
        }
    }

    /// What can be asked of a server.
    public enum Capability: String, Sendable {
        case hover
        case definition
        case typeDefinition = "type_definition"
        case implementation
        case references
        case completion
        case resolveCompletion = "resolve_completion"
        case signatureHelp = "signature_help"
        case rename
        case codeActions = "code_actions"
        case format
        case callHierarchy = "call_hierarchy"
    }

    /// Whether `document`'s server can be asked `what`. A server that
    /// has not yet said what it can do is taken to be able to.
    public func can(_ what: Capability, for document: EditorDocument) -> Bool {
        guard let server = serving[document.id].flatMap({ live[$0] }) else { return false }
        return server.can?.contains(what.rawValue) ?? true
    }

    // MARK: Events

    /// Has `handler` told of everything that happens, other than
    /// answers. Keep what this gives back to stop it.
    public func observe(_ handler: @escaping ([Event]) -> Void) -> ObserverID {
        let id = ObserverID()
        observers[id] = handler
        return id
    }

    public func stopObserving(_ id: ObserverID) {
        observers[id] = nil
    }

    private struct Polled: Decodable {
        var events: [JSONValue]
    }

    /// Takes in what has happened since the last time: gives each
    /// answer to whoever asked, and tells the observers the rest.
    /// What was typed reaches the servers here too.
    @discardableResult
    public func pump() throws(EngineError) -> [Event] {
        let polled: Polled = try session.run(.lspPoll, NoArguments())
        return dispatch(polled.events)
    }

    /// Pumps on a timer for as long as there is a server to hear from.
    public func listen(every interval: TimeInterval = 0.05) {
        guard timer == nil, hasServers else { return }
        timer = Timer.scheduledTimer(withTimeInterval: interval, repeats: true) { [weak self] _ in
            guard let self else { return }
            _ = try? pump()
            if !hasServers { stopListening() }
        }
    }

    public func stopListening() {
        timer?.invalidate()
        timer = nil
    }

    /// Whether the timer is running.
    public var isListening: Bool { timer != nil }

    /// Does not return until `request` has been answered or `timeout`
    /// seconds have gone. For tests; a window listens.
    public func wait(for request: RequestID, timeout: TimeInterval) throws(EngineError) {
        struct Wait: Encodable {
            var request: RequestID
            var timeoutMs: Int
        }
        let polled: Polled = try session.run(.lspWait, Wait(request: request, timeoutMs: Int(timeout * 1000)))
        dispatch(polled.events)
    }

    /// Does not return until `done` says so of the events seen since
    /// this was called, or `timeout` seconds have gone. Whether it did.
    /// For tests.
    @discardableResult
    public func waitForEvents(timeout: TimeInterval, until done: ([Event]) -> Bool) throws(EngineError) -> Bool {
        struct Wait: Encodable {
            var timeoutMs: Int
        }
        let deadline = Date().addingTimeInterval(timeout)
        var seen: [Event] = []
        while true {
            let left = deadline.timeIntervalSinceNow
            guard left > 0 else { return false }
            let polled: Polled = try session.run(.lspWait, Wait(timeoutMs: max(1, Int(left * 1000))))
            seen.append(contentsOf: dispatch(polled.events))
            if !seen.isEmpty, done(seen) { return true }
        }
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
                if let why = event["error"]?.string {
                    then(.failure(Failure(message: why)))
                } else {
                    then(.success(event["result"] ?? .null))
                }
            case "server":
                guard let id = event["id"]?.unsigned, let state = event["state"]?.string.flatMap(State.init(rawValue:)) else {
                    continue
                }
                if state == .failed || state == .stopped {
                    live[id] = nil
                } else if live[id] != nil {
                    // Running: it has said what it can do, which asking
                    // how the servers are takes in.
                    _ = try? status()
                }
                events.append(.server(
                    id: id, name: event["name"]?.string ?? "", state: state, message: event["message"]?.string
                ))
            case "diagnostics":
                let document = event["doc"]?.unsigned
                let count = ProblemCount(
                    errors: Int(event["errors"]?.unsigned ?? 0), warnings: Int(event["warnings"]?.unsigned ?? 0)
                )
                if let document { counts[document] = count }
                events.append(.diagnostics(
                    path: event["path"]?.string ?? "", document: document, errors: count.errors, warnings: count.warnings
                ))
            case "message":
                events.append(.message(
                    server: event["server"]?.unsigned ?? 0,
                    level: event["level"]?.string.flatMap(Level.init(rawValue:)) ?? .info,
                    text: event["text"]?.string ?? ""
                ))
            case "progress":
                events.append(.progress(
                    server: event["server"]?.unsigned ?? 0, title: event["title"]?.string,
                    message: event["message"]?.string, percent: event["percent"]?.unsigned.map(Int.init)
                ))
            case "edited":
                let changed = event["changed"]?.array?.compactMap(\.unsigned) ?? []
                let written = event["written"]?.array?.compactMap(\.string) ?? []
                let created = event["created"]?.array?.compactMap(\.string) ?? []
                let renamed = (try? event["renamed"]?.read(as: [RenamedFile].self)) ?? []
                let deleted = event["deleted"]?.array?.compactMap(\.string) ?? []
                if !(created.isEmpty && renamed.isEmpty && deleted.isEmpty) {
                    events.append(.files(created: created, renamed: renamed, deleted: deleted))
                }
                if !(changed.isEmpty && written.isEmpty) || created.isEmpty && renamed.isEmpty && deleted.isEmpty {
                    events.append(.edited(changed: changed, written: written))
                }
            case "edit_asked":
                guard let edit = try? event["edit"]?.read(as: WorkspaceEdit.self) else { continue }
                lastAsked += 1
                unclaimed.insert(lastAsked)
                events.append(.editAsked(AskedEdit(
                    number: lastAsked, label: event["label"]?.string, edit: edit,
                    question: Question(message: event["message"]?.string ?? "", detail: event["detail"]?.string ?? "")
                )))
            case "tokens":
                if let document = event["doc"]?.unsigned { events.append(.tokens(document: document)) }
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

    private struct Place_: Encodable {
        var doc: DocumentID
        var view: ViewID
        var line: UInt64?
        var column: UInt64?
        var name: String?
        var trigger: String?
        var includeDeclaration: Bool?

        init(_ document: EditorDocument, _ position: TextPosition?) {
            doc = document.id
            view = document.view
            line = position?.line
            column = position?.column
        }
    }

    private struct Asked: Decodable {
        var request: RequestID
    }

    /// Asks, and has `then` called with the answer read as a `T` when
    /// it comes.
    private func ask<T>(
        _ command: EngineCommand, _ arguments: some Encodable, read: @escaping (JSONValue) throws -> T,
        then: @escaping (Result<T, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        let asked: Asked = try session.run(command, arguments)
        waiting[asked.request] = { answer in
            then(answer.flatMap { value in
                do {
                    return .success(try read(value))
                } catch {
                    return .failure(Failure(message: "drift could not read the server's answer: \(error)"))
                }
            })
        }
        return asked.request
    }

    /// Calls a request off. Whoever asked is never answered.
    public func cancel(_ request: RequestID) {
        struct Cancel: Encodable {
            var request: RequestID
        }
        waiting[request] = nil
        let _: Nothing? = try? session.run(.lspCancel, Cancel(request: request))
    }

    /// What the server says about the name at `position`, or at the
    /// caret.
    @discardableResult
    public func hover(
        in document: EditorDocument, at position: TextPosition?, then: @escaping (Result<Hover?, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try ask(.lspHover, Place_(document, position), read: { $0.isNull ? nil : try $0.read(as: Hover.self) }, then: then)
    }

    /// A kind of place a name has.
    public enum Place: Sendable {
        case definition
        case typeDefinition
        case implementation
        case references

        var command: EngineCommand {
            switch self {
            case .definition: .lspDefinition
            case .typeDefinition: .lspTypeDefinition
            case .implementation: .lspImplementation
            case .references: .lspReferences
            }
        }

        /// What a server has to be able to do to say.
        public var capability: Capability {
            switch self {
            case .definition: .definition
            case .typeDefinition: .typeDefinition
            case .implementation: .implementation
            case .references: .references
            }
        }
    }

    private struct Locations: Decodable {
        var locations: [Location]
    }

    /// Where the name at `position`, or at the caret, is defined, or
    /// used, as the server has it.
    @discardableResult
    public func places(
        _ kind: Place, in document: EditorDocument, at position: TextPosition?,
        then: @escaping (Result<[Location], Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try ask(kind.command, Place_(document, position), read: { try $0.read(as: Locations.self).locations }, then: then)
    }

    /// What could be typed at `position`, or at the caret. `trigger` is
    /// the key that asked, if a key did.
    @discardableResult
    public func completion(
        in document: EditorDocument, at position: TextPosition?, trigger: String? = nil,
        then: @escaping (Result<Completions, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        var place = Place_(document, position)
        place.trigger = trigger
        return try ask(.lspCompletion, place, read: { try $0.read(as: Completions.self) }, then: then)
    }

    private struct Resolve: Encodable {
        var request: RequestID
        var index: Int
    }

    /// More about `item` of the list of completions that answered
    /// `list`: what a server may leave out of a list, its documentation
    /// above all. Only the last list answered can be asked about.
    @discardableResult
    public func resolve(
        _ item: CompletionItem, of list: RequestID, then: @escaping (Result<CompletionItem?, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try ask(
            .lspResolveCompletion, Resolve(request: list, index: item.index),
            read: { value -> CompletionItem? in
                guard !value.isNull else { return nil }
                var said = try value.read(as: CompletionItem.self)
                said.index = item.index
                return said
            }, then: then
        )
    }

    /// How the function being called at `position`, or at the caret, is
    /// called.
    @discardableResult
    public func signatureHelp(
        in document: EditorDocument, at position: TextPosition?, then: @escaping (Result<SignatureHelp?, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try ask(
            .lspSignatureHelp, Place_(document, position),
            read: { $0.isNull ? nil : try $0.read(as: SignatureHelp.self) }, then: then
        )
    }

    private struct Renamed: Decodable {
        var edit: WorkspaceEdit
    }

    /// What calling the name at `position` `name` would change. It
    /// changes nothing: `apply` does.
    @discardableResult
    public func rename(
        in document: EditorDocument, at position: TextPosition?, to name: String,
        then: @escaping (Result<WorkspaceEdit, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        var place = Place_(document, position)
        place.name = name
        return try ask(.lspRename, place, read: { try $0.read(as: Renamed.self).edit }, then: then)
    }

    private struct Actions: Decodable {
        var actions: [CodeAction]
    }

    /// What the server offers to do about what is selected in
    /// `document`.
    @discardableResult
    public func codeActions(
        in document: EditorDocument, then: @escaping (Result<[CodeAction], Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try ask(.lspCodeActions, Place_(document, nil), read: { try $0.read(as: Actions.self).actions }, then: then)
    }

    /// Has `action`'s server run the command the action holds. An
    /// action that is changes is made with `apply`; one may be both.
    @discardableResult
    public func run(_ action: CodeAction, then: @escaping (Result<Void, Failure>) -> Void) throws(EngineError) -> RequestID {
        struct Execute: Encodable {
            var server: UInt64
            var command: String
            var arguments: JSONValue?
        }
        guard let name = action.command?["command"]?.string else {
            throw .command(code: "bad_arguments", message: "\(action.title) has no command to run")
        }
        return try ask(
            .lspExecute, Execute(server: action.server, command: name, arguments: action.command?["arguments"]),
            read: { _ in }, then: then
        )
    }

    /// Has `document` laid out as its language's formatter would. The
    /// change is made to the text when the answer comes.
    @discardableResult
    public func format(
        _ document: EditorDocument, then: @escaping (Result<Formatted, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        let id = document.id
        return try ask(.lspFormat, Place_(document, nil), read: { try $0.read(as: Formatted.self) }, then: { [weak self] answer in
            if case let .success(done) = answer, done.applied { self?.tell(.edited(changed: [id], written: [])) }
            then(answer)
        })
    }

    private struct Items: Decodable {
        var items: [CallItem]
    }

    /// The function at `position`, or at the caret, as somewhere a call
    /// hierarchy can start.
    @discardableResult
    public func callHierarchy(
        in document: EditorDocument, at position: TextPosition?, then: @escaping (Result<[CallItem], Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try ask(.lspCallHierarchy, Place_(document, position), read: { try $0.read(as: Items.self).items }, then: then)
    }

    public enum CallDirection: Sendable {
        /// Who calls it.
        case incoming
        /// Whom it calls.
        case outgoing
    }

    private struct Calls: Decodable {
        var calls: [Call]
    }

    /// Who calls `item`, or whom it calls.
    @discardableResult
    public func calls(
        _ direction: CallDirection, of item: CallItem, then: @escaping (Result<[Call], Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Of: Encodable {
            var server: UInt64
            var item: JSONValue
        }
        return try ask(
            direction == .incoming ? .lspIncomingCalls : .lspOutgoingCalls, Of(server: item.server, item: item.raw),
            read: { try $0.read(as: Calls.self).calls }, then: then
        )
    }

    // MARK: Changes and what is wrong

    /// Makes an edit across files: to what is open, in place and as one
    /// step to undo; to what is not, on disk; and what it does to
    /// files themselves. One that would lose something for good, by
    /// deleting a file or putting one over another, does nothing
    /// unless `confirmed` says the person was asked: what comes back
    /// then is the question (`asked`).
    public func apply(_ edit: WorkspaceEdit, confirmed: Bool = false) throws(EngineError) -> Applied {
        struct Apply: Encodable {
            var edit: WorkspaceEdit
            var confirmed: Bool
        }
        let applied: Applied = try session.run(.lspApply, Apply(edit: edit, confirmed: confirmed))
        // The files first: a document that has another name is known
        // by it before it is said to have changed.
        if !(applied.created.isEmpty && applied.renamed.isEmpty && applied.deleted.isEmpty) {
            tell(.files(created: applied.created, renamed: applied.renamed, deleted: applied.deleted))
        }
        tell(.edited(changed: applied.changed, written: applied.written))
        return applied
    }

    /// Whether the caller is the one to ask about `asked`: true the
    /// first time it is said of an asking and false after, so that of
    /// all the windows that hear of one, one asks.
    public func claim(_ asked: AskedEdit) -> Bool {
        unclaimed.remove(asked.number) != nil
    }

    /// Tells the observers of something that was done here and not by
    /// a server: every window showing what changed shows the change.
    private func tell(_ event: Event) {
        if case let .edited(changed, written) = event, changed.isEmpty, written.isEmpty { return }
        for observer in observers.values {
            observer([event])
        }
    }

    private struct Found: Decodable {
        var diagnostics: [Diagnostic]
    }

    /// What is wrong with `document`, where its text is now, in the
    /// order of the text.
    public func diagnostics(of document: EditorDocument) throws(EngineError) -> [Diagnostic] {
        try session.run(.lspDiagnostics, Doc(doc: document.id), as: Found.self).diagnostics
    }

    private struct Files: Decodable {
        var files: [FileProblems]
    }

    /// What is wrong, in every file a server has said anything about.
    public func problems() throws(EngineError) -> [FileProblems] {
        try session.run(.lspProblems, NoArguments(), as: Files.self).files
    }

    /// How much is wrong with `document`, as last heard.
    public func problemCount(in document: EditorDocument) -> ProblemCount {
        counts[document.id] ?? ProblemCount(errors: 0, warnings: 0)
    }
}

/// A line of the list of language servers: one that has been started,
/// with how it is doing and the folder it serves, or one a language
/// needs that is missing, with how to get it.
public struct ServerLine: Equatable, Sendable {
    /// What choosing the line does.
    public enum Choice: Equatable, Sendable {
        /// Starts the server again.
        case restart(UInt64)
        /// Says how to get it.
        case install(LanguageServers.Missing)
    }

    public var title: String
    public var detail: String
    public var choice: Choice

    /// How a server is doing, in a word or two. One that failed has
    /// crashed, and says how, in a line.
    static func state(of server: LanguageServers.Server) -> String {
        switch server.state {
        case .starting:
            // One that crashed and is being started again says why.
            let why = server.message?.split(separator: "\n", maxSplits: 1, omittingEmptySubsequences: true).first
            return why.map { "starting again after a crash: \($0)" } ?? "starting"
        case .running: return server.progress.map { "running: \($0)" } ?? "running"
        case .stopped: return "stopped"
        case .failed:
            let why = server.message?.split(separator: "\n", maxSplits: 1, omittingEmptySubsequences: true).first
            return why.map { "crashed: \($0)" } ?? "crashed"
        }
    }

    /// The lines of `status`: the servers that have been started, in
    /// the order they were, then the missing ones. A folder in `home`
    /// is written from `~`.
    public static func lines(_ status: LanguageServers.Status, home: String = NSHomeDirectory()) -> [ServerLine] {
        func shown(_ root: String) -> String {
            if root == home { return "~" }
            return root.hasPrefix(home + "/") ? "~" + root.dropFirst(home.count) : root
        }
        let started = status.servers.map { server in
            ServerLine(title: server.name, detail: "\(state(of: server))   \(shown(server.root))", choice: .restart(server.id))
        }
        let missing = status.missing.map { missing in
            let how = missing.install.map { ". To get it: \($0)" } ?? ": \(missing.program) was not found"
            return ServerLine(title: missing.name, detail: "missing, for \(missing.language)\(how)", choice: .install(missing))
        }
        return started + missing
    }
}

extension LanguageServers.Known {
    /// How it stands, in a line: where its program is, or who gets it
    /// and when. `bin` is where drift puts what it gets
    /// (`ServerSupply.bin`), and `gets` whether it may get one.
    public func standing(bin: String, gets: Bool) -> String {
        if let found {
            return URL(fileURLWithPath: found).deletingLastPathComponent().path == bin ? "Got by drift" : "Installed: \(found)"
        }
        if provide != nil, gets, !yours {
            return "drift gets it when the first \(title) file is opened"
        }
        return install.map { "Not installed. To get it: \($0)" } ?? "Not installed"
    }

    /// A command as the Settings window shows it: its words, with a
    /// space between each.
    public static func written(_ command: [String]) -> String {
        command.joined(separator: " ")
    }

    /// A command as it is typed: its words, by the spaces between.
    public static func words(_ text: String) -> [String] {
        text.split(whereSeparator: \.isWhitespace).map(String.init)
    }
}
