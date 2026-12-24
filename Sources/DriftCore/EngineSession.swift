import CDrift
import Foundation

/// One engine: its open documents and the commands that act on them.
///
/// Everything goes through `run`, by command name, as it does for the
/// menus, the keys, the palette, and the tests. `EngineCommand` lists the
/// names this shell uses, and a test checks that list against the engine,
/// so the two cannot drift apart.
///
/// Not thread-safe: use a session from one thread (the main thread).
public final class EngineSession {
    private nonisolated(unsafe) let handle: OpaquePointer
    private let encoder = JSONEncoder()
    private let decoder = JSONDecoder()

    public init() throws(EngineError) {
        try Engine.requireCompatibleABI()
        guard let handle = drift_engine_new() else { throw .unavailable }
        self.handle = handle
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        encoder.keyEncodingStrategy = .convertToSnakeCase
    }

    deinit {
        drift_engine_free(handle)
    }

    /// The session's language servers: the one set every window of the
    /// session hears.
    public private(set) lazy var languageServers = LanguageServers(session: self)

    /// The session's git: what every window of the session asks.
    public private(set) lazy var git = Git(session: self)

    // MARK: Commands

    private struct Request<Arguments: Encodable>: Encodable {
        let cmd: String
        let args: Arguments
    }

    private struct Response<Result: Decodable>: Decodable {
        struct Failure: Decodable {
            let code: String
            let message: String
        }

        let ok: Bool
        let result: Result?
        let error: Failure?
    }

    private struct NoArguments: Encodable {}

    /// Runs `command` with `arguments` and decodes its result.
    public func run<Result: Decodable>(
        _ command: EngineCommand, _ arguments: some Encodable, as _: Result.Type = Result.self
    ) throws(EngineError) -> Result {
        try run(named: command.rawValue, arguments)
    }

    /// Runs a command by name. For commands this shell has no case for,
    /// such as one a feature registered.
    public func run<Result: Decodable>(
        named name: String, _ arguments: some Encodable, as _: Result.Type = Result.self
    ) throws(EngineError) -> Result {
        let request: Data
        do {
            request = try encoder.encode(Request(cmd: name, args: arguments))
        } catch {
            throw .malformed("cannot encode \(name): \(error)")
        }
        // The answer is borrowed from the engine until the next call, so it
        // is decoded before returning.
        let answer: Data? = request.withUnsafeBytes { bytes -> Data? in
            var text = Array(bytes.bindMemory(to: CChar.self))
            text.append(0)
            guard let response = drift_send(handle, text) else { return nil }
            return Data(bytes: response, count: strlen(response))
        }
        guard let answer else { throw .unavailable }
        let response: Response<Result>
        do {
            response = try decoder.decode(Response<Result>.self, from: answer)
        } catch {
            throw .malformed("cannot decode the answer to \(name): \(error)")
        }
        if let failure = response.error, !response.ok {
            throw .command(code: failure.code, message: failure.message)
        }
        guard let result = response.result else {
            // A command with nothing to say answers null.
            if let nothing = Nothing() as? Result { return nothing }
            // And to whoever takes any JSON, null is an answer: a
            // program outside drift is told the command was done.
            if let null = JSONValue.null as? Result { return null }
            throw .malformed("\(name) answered without a result")
        }
        return result
    }

    /// Runs a command that takes no arguments.
    public func run<Result: Decodable>(_ command: EngineCommand, as _: Result.Type = Result.self) throws(EngineError) -> Result {
        try run(command, NoArguments())
    }

    // MARK: Drawing

    /// Calls `body` with `count` lines from `firstLine` of what `view`
    /// shows, with that view's carets and selections. Returns nil if there
    /// is no such view.
    ///
    /// What `body` receives is borrowed from the engine: it must not be
    /// kept, and the engine must not be called from inside `body`, except
    /// for `withLineSlice`, which leaves a viewport as it is.
    ///
    /// A line too long to hand over whole comes marked `is_long`, with
    /// its `length` and no text, carets, or selections: those are asked
    /// for a stretch at a time with `withLineSlice`.
    ///
    /// What is being looked for is marked as `scope` looks for it
    /// (`setHighlight(_:slot:scope:)`); the pins are marked for every
    /// scope.
    public func withViewport<Result>(
        view: ViewID, scope: UInt64 = 0, firstLine: UInt64, count: UInt32, _ body: (DriftViewport) -> Result
    ) -> Result? {
        var viewport = DriftViewport()
        guard drift_viewport_for(handle, scope, view, firstLine, count, &viewport) else { return nil }
        return body(viewport)
    }

    /// As `withViewport(view:)`, through the document's first view.
    public func withViewport<Result>(
        document: DocumentID, firstLine: UInt64, count: UInt32, _ body: (DriftViewport) -> Result
    ) -> Result? {
        // The engine takes a document's id to mean its first view.
        withViewport(view: document, firstLine: firstLine, count: count, body)
    }

    /// Calls `body` with one slice of one line of what `view` shows: the
    /// text of `count` columns of `line` from `start`, with the carets and
    /// the parts of selections in it, their columns counted from the
    /// slice's own `start` (which is at or before the one asked for: a
    /// slice does not begin inside a character). This is how a line
    /// marked `is_long` is read, a screen's worth at a time. Nil if there
    /// is no such view or line.
    ///
    /// What `body` receives is borrowed until the next slice is asked
    /// for: it must not be kept. It may be called while a viewport is
    /// being read.
    public func withLineSlice<Result>(
        view: ViewID, line: UInt64, start: UInt64, count: UInt32, _ body: (DriftLine) -> Result
    ) -> Result? {
        var slice = DriftLine()
        guard drift_line_slice(handle, view, line, start, count, &slice) else { return nil }
        return body(slice)
    }

    /// The engine's estimate of the rows of the document `view` shows,
    /// wrapped at `columns` characters, in blocks of `block` lines. A
    /// document's id may be given instead of a view's. Nil if there is no
    /// such view, there are no columns or no block to count in, or the
    /// document is too large to count quickly.
    public func rowEstimate(view: ViewID, columns: Int, block: Int) -> RowEstimate? {
        guard let columns = UInt32(exactly: columns), let size = UInt32(exactly: block) else { return nil }
        var estimate = DriftRowEstimate()
        guard drift_row_estimate(handle, view, columns, size, &estimate) else { return nil }
        // Copied: what the engine lends is only good until the next call.
        let rows = Array(UnsafeBufferPointer(start: estimate.rows, count: Int(estimate.count)))
        return RowEstimate(lines: estimate.lines, block: Int(estimate.block), rows: rows)
    }
}

/// The result of a command that answers nothing.
public struct Nothing: Decodable, Equatable, Sendable {
    public init() {}

    public init(from _: any Decoder) throws {}
}

public typealias DocumentID = UInt64

/// A view of a document: one pane's cursors. Documents and views take
/// their ids from one sequence, so no view has the id of a document.
public typealias ViewID = UInt64

/// Every engine command this shell calls. `EngineSessionTests` checks the
/// list against what the engine registers, in both directions.
public enum EngineCommand: String, CaseIterable, Sendable {
    case archCancel = "arch.cancel"
    case archPoll = "arch.poll"
    case archStart = "arch.start"
    case archWait = "arch.wait"
    case commandsDescribe = "commands.describe"
    case commandsList = "commands.list"
    case configChanged = "config.changed"
    case configExport = "config.export"
    case configGet = "config.get"
    case configImport = "config.import"
    case configList = "config.list"
    case configLoad = "config.load"
    case configOpen = "config.open"
    case configReset = "config.reset"
    case configSeed = "config.seed"
    case configSet = "config.set"
    case cursorAdd = "cursor.add"
    case cursorAddVertically = "cursor.add_vertically"
    case cursorKeepPrimary = "cursor.keep_primary"
    case cursorList = "cursor.list"
    case cursorMatchingBracket = "cursor.matching_bracket"
    case cursorMove = "cursor.move"
    case cursorSelectAll = "cursor.select_all"
    case cursorSelectLine = "cursor.select_line"
    case cursorSelectNextOccurrence = "cursor.select_next_occurrence"
    case cursorSelectWord = "cursor.select_word"
    case cursorSet = "cursor.set"
    case cursorSetAll = "cursor.set_all"
    case cursorSetRange = "cursor.set_range"
    case docClose = "doc.close"
    case docInfo = "doc.info"
    case docLoading = "doc.loading"
    case docMoved = "doc.moved"
    case docNew = "doc.new"
    case docOpen = "doc.open"
    case docReload = "doc.reload"
    case docSave = "doc.save"
    case docSelectedText = "doc.selected_text"
    case docSetLanguage = "doc.set_language"
    case docLineRange = "doc.line_range"
    case docText = "doc.text"
    case editBeginGroup = "edit.begin_group"
    case editDelete = "edit.delete"
    case editDeleteTo = "edit.delete_to"
    case editEndGroup = "edit.end_group"
    case editIndent = "edit.indent"
    case editInsert = "edit.insert"
    case editNewline = "edit.newline"
    case editOutdent = "edit.outdent"
    case editPaste = "edit.paste"
    case editRedo = "edit.redo"
    case editToggleComment = "edit.toggle_comment"
    case editReplace = "edit.replace"
    case editReviewed = "edit.reviewed"
    case editSnapshot = "edit.snapshot"
    case editUndo = "edit.undo"
    case findNext = "find.next"
    case findReplace = "find.replace"
    case findWithin = "find.within"
    case flowAccept = "flow.accept"
    case flowCancel = "flow.cancel"
    case flowCapabilitiesCancel = "flow.capabilities_cancel"
    case flowCapabilitiesClaim = "flow.capabilities_claim"
    case flowCapabilitiesConfirm = "flow.capabilities_confirm"
    case flowCapabilitiesDemote = "flow.capabilities_demote"
    case flowCapabilitiesPoll = "flow.capabilities_poll"
    case flowCapabilitiesPromote = "flow.capabilities_promote"
    case flowCapabilitiesPropose = "flow.capabilities_propose"
    case flowCapabilitiesRecord = "flow.capabilities_record"
    case flowCapabilitiesReview = "flow.capabilities_review"
    case flowCapabilitiesStart = "flow.capabilities_start"
    case flowCapabilitiesUnclaimed = "flow.capabilities_unclaimed"
    case flowCapabilitiesUnconfirm = "flow.capabilities_unconfirm"
    case flowCapabilitiesWait = "flow.capabilities_wait"
    case flowCapabilityDefine = "flow.capability_define"
    case flowCapabilityLookalikes = "flow.capability_lookalikes"
    case flowCapabilityPoint = "flow.capability_point"
    case flowCatalog = "flow.catalog"
    case flowCensusCancel = "flow.census_cancel"
    case flowCensusPoll = "flow.census_poll"
    case flowCensusPropose = "flow.census_propose"
    case flowCensusStart = "flow.census_start"
    case flowCensusWait = "flow.census_wait"
    case flowConfig = "flow.config"
    case flowConfigEdit = "flow.config_edit"
    case flowConfigTry = "flow.config_try"
    case flowEffects = "flow.effects"
    case flowExport = "flow.export"
    case flowLockRead = "flow.lock_read"
    case flowLockWrite = "flow.lock_write"
    case flowMark = "flow.mark"
    case flowOrigin = "flow.origin"
    case flowOriginCancel = "flow.origin_cancel"
    case flowOriginPoll = "flow.origin_poll"
    case flowOriginWait = "flow.origin_wait"
    case flowPackagesCancel = "flow.packages_cancel"
    case flowPackagesPoll = "flow.packages_poll"
    case flowPackagesStart = "flow.packages_start"
    case flowPackagesWait = "flow.packages_wait"
    case flowReview = "flow.review"
    case flowPoll = "flow.poll"
    case flowStart = "flow.start"
    case flowStore = "flow.store"
    case flowStoreClear = "flow.store_clear"
    case flowSummaryCancel = "flow.summary_cancel"
    case flowSummaryPoll = "flow.summary_poll"
    case flowSummaryStart = "flow.summary_start"
    case flowSummaryWait = "flow.summary_wait"
    case flowUnaccept = "flow.unaccept"
    case flowWait = "flow.wait"
    case flowWhy = "flow.why"
    case foldAll = "fold.all"
    case foldAt = "fold.at"
    case foldNone = "fold.none"
    case foldOpen = "fold.open"
    case foldToggle = "fold.toggle"
    case gitBlame = "git.blame"
    case gitBranchCreate = "git.branch_create"
    case gitBranchDelete = "git.branch_delete"
    case gitBranchRename = "git.branch_rename"
    case gitBranches = "git.branches"
    case gitCancel = "git.cancel"
    case gitCommit = "git.commit"
    case gitConfigure = "git.configure"
    case gitConflicts = "git.conflicts"
    case gitDiff = "git.diff"
    case gitDiscard = "git.discard"
    case gitDiscardHunk = "git.discard_hunk"
    case gitDiscardLines = "git.discard_lines"
    case gitFetch = "git.fetch"
    case gitHistory = "git.history"
    case gitLines = "git.lines"
    case gitLog = "git.log"
    case gitPoll = "git.poll"
    case gitPull = "git.pull"
    case gitPush = "git.push"
    case gitReflog = "git.reflog"
    case gitResolve = "git.resolve"
    case gitResolveRegion = "git.resolve_region"
    case gitShow = "git.show"
    case gitStage = "git.stage"
    case gitStageAll = "git.stage_all"
    case gitStageHunk = "git.stage_hunk"
    case gitStageLines = "git.stage_lines"
    case gitStash = "git.stash"
    case gitStashApply = "git.stash_apply"
    case gitStashDrop = "git.stash_drop"
    case gitStashPop = "git.stash_pop"
    case gitStashes = "git.stashes"
    case gitStatus = "git.status"
    case gitSubmoduleUpdate = "git.submodule_update"
    case gitSubmodules = "git.submodules"
    case gitSwitch = "git.switch"
    case gitTagCreate = "git.tag_create"
    case gitTagDelete = "git.tag_delete"
    case gitTagPush = "git.tag_push"
    case gitTags = "git.tags"
    case gitTrack = "git.track"
    case gitUnstage = "git.unstage"
    case gitUnstageAll = "git.unstage_all"
    case gitUnstageHunk = "git.unstage_hunk"
    case gitUnstageLines = "git.unstage_lines"
    case gitUntrack = "git.untrack"
    case gitWait = "git.wait"
    case gitWorktreeAdd = "git.worktree_add"
    case gitWorktreeLock = "git.worktree_lock"
    case gitWorktreePrune = "git.worktree_prune"
    case gitWorktreeRemove = "git.worktree_remove"
    case gitWorktreeUnlock = "git.worktree_unlock"
    case gitWorktrees = "git.worktrees"
    case highlightClear = "highlight.clear"
    case highlightList = "highlight.list"
    case highlightSet = "highlight.set"
    case lspApply = "lsp.apply"
    case lspCallHierarchy = "lsp.call_hierarchy"
    case lspCancel = "lsp.cancel"
    case lspClose = "lsp.close"
    case lspCodeActions = "lsp.code_actions"
    case lspCompletion = "lsp.completion"
    case lspConfigure = "lsp.configure"
    case lspDefinition = "lsp.definition"
    case lspDiagnostics = "lsp.diagnostics"
    case lspExecute = "lsp.execute"
    case lspFormat = "lsp.format"
    case lspHover = "lsp.hover"
    case lspImplementation = "lsp.implementation"
    case lspIncomingCalls = "lsp.incoming_calls"
    case lspOpen = "lsp.open"
    case lspOutgoingCalls = "lsp.outgoing_calls"
    case lspPoll = "lsp.poll"
    case lspProblems = "lsp.problems"
    case lspReferences = "lsp.references"
    case lspRename = "lsp.rename"
    case lspResolveCompletion = "lsp.resolve_completion"
    case lspRestart = "lsp.restart"
    case lspServers = "lsp.servers"
    case lspSignatureHelp = "lsp.signature_help"
    case lspStatus = "lsp.status"
    case lspStop = "lsp.stop"
    case lspTypeDefinition = "lsp.type_definition"
    case lspWait = "lsp.wait"
    case markDrop = "mark.drop"
    case markPlaces = "mark.places"
    case markSet = "mark.set"
    case marksList = "marks.list"
    case marksSet = "marks.set"
    case searchCancel = "search.cancel"
    case searchPoll = "search.poll"
    case searchReplace = "search.replace"
    case searchStale = "search.stale"
    case searchStart = "search.start"
    case searchUndo = "search.undo"
    case searchWait = "search.wait"
    case selectionExpand = "selection.expand"
    case selectionShrink = "selection.shrink"
    case symbolsDefinitions = "symbols.definitions"
    case symbolsFind = "symbols.find"
    case symbolsStatus = "symbols.status"
    case symbolsWait = "symbols.wait"
    case symbolsWord = "symbols.word"
    case syntaxConfigure = "syntax.configure"
    case syntaxLanguages = "syntax.languages"
    case syntaxOutline = "syntax.outline"
    case syntaxProblems = "syntax.problems"
    case syntaxRoles = "syntax.roles"
    case syntaxWait = "syntax.wait"
    case viewClose = "view.close"
    case viewOpen = "view.open"
    case viewState = "view.state"
    case workspaceChildren = "workspace.children"
    case workspaceClose = "workspace.close"
    case workspaceFind = "workspace.find"
    case workspaceOpen = "workspace.open"
    case workspaceProfile = "workspace.profile"
    case workspaceRefresh = "workspace.refresh"
    case workspaceStatus = "workspace.status"
    case workspaceWait = "workspace.wait"
}

// MARK: What commands answer with

/// A place in a document: a line, and a column in UTF-16 units.
public struct TextPosition: Codable, Equatable, Sendable {
    public var line: UInt64
    public var column: UInt64

    public init(line: UInt64, column: UInt64) {
        self.line = line
        self.column = column
    }
}

/// A range of a document in UTF-16 units from its start, as NSRange counts.
public struct TextRange: Codable, Equatable, Sendable {
    public var start: UInt64
    public var end: UInt64

    public init(start: UInt64, end: UInt64) {
        self.start = start
        self.end = end
    }
}

/// One cursor: where its selection is anchored and where its caret is.
/// The two are the same place for a caret with nothing selected.
public struct TextCursor: Codable, Equatable, Sendable {
    public var anchor: TextPosition
    public var head: TextPosition

    public init(anchor: TextPosition, head: TextPosition) {
        self.anchor = anchor
        self.head = head
    }

    /// A caret with nothing selected.
    public init(at position: TextPosition) {
        self.init(anchor: position, head: position)
    }
}

/// Every cursor of a view, in the order of the text.
public struct CursorList: Decodable, Equatable, Sendable {
    /// Which of `cursors` the view follows.
    public let primary: Int
    public let cursors: [TextCursor]

    public init(primary: Int, cursors: [TextCursor]) {
        self.primary = primary
        self.cursors = cursors
    }
}

/// What every editing and cursor command answers with.
public struct DocumentChange: Decodable, Equatable, Sendable {
    /// The view whose cursors these are.
    public let view: ViewID
    /// Whether the text changed.
    public let changed: Bool
    public let revision: UInt64
    public let lines: UInt64
    public let dirty: Bool
    public let cursors: Int
    /// Where the primary caret is.
    public let caret: TextPosition
    /// The primary selection.
    public let selection: TextRange
    /// The lines the view has folded away, as stretches of them: each
    /// its first line and its last.
    private let hidden: [[UInt64]]

    /// Which of the document's lines the view shows: all of them less
    /// the ones it has folded away.
    public var folds: FoldMap {
        FoldMap(hidden: hidden.compactMap { stretch in
            stretch.count == 2 && stretch[0] <= stretch[1] ? stretch[0]...stretch[1] : nil
        })
    }
}

/// Everything about a document the shell shows around its text.
public struct DocumentInfo: Decodable, Equatable, Sendable {
    public let id: DocumentID
    /// The view whose cursors are reported.
    public let view: ViewID
    public let path: String?
    public let name: String
    public let dirty: Bool
    /// The language pack the document is in, and what a person calls
    /// it. Nil for text no pack knows.
    public let language: String?
    public let languageTitle: String?
    public let revision: UInt64
    public let lines: UInt64
    /// Length in UTF-16 units.
    public let length: UInt64
    public let encoding: String
    public let lineEnding: String
    public let indentTabs: Bool
    public let indentWidth: Int
    public let binary: Bool
    /// "none", "unchanged", "changed", or "missing".
    public let disk: String
    public let cursors: Int
    public let caret: TextPosition
    public let selection: TextRange
    /// How far the reading of the file has got, while the document
    /// holds only the file's first lines. Nil for a document that holds
    /// all of its text, as most always do.
    public let loading: LoadCount?
    /// Why the file could not be read past its first lines, if it
    /// could not.
    public let loadFailed: String?
    /// The revision of the marks features have set in the document:
    /// it moves when what `marks.list` would answer does. Nil for a
    /// document that has never had a mark.
    public var marks: UInt64? = nil
}

/// How much of a file has been read, of how much.
public struct LoadCount: Decodable, Equatable, Sendable {
    /// Bytes read so far. A file that is not plain UTF-8 is read in one
    /// go and counts nothing until it has been.
    public let read: UInt64
    /// The file's size in bytes when the reading started, if it could
    /// be told.
    public let total: UInt64?

    public init(read: UInt64, total: UInt64?) {
        self.read = read
        self.total = total
    }

    /// How far it has got, from 0 to 1.
    public var fraction: Double {
        guard let total, total > 0 else { return 0 }
        return min(1, Double(read) / Double(total))
    }
}

/// What the engine says when asked after a document's load
/// (`EditorDocument.loadProgress`).
public struct DocumentLoad: Decodable, Equatable, Sendable {
    /// Whether the file is still being read.
    public let loading: Bool
    public let read: UInt64?
    public let total: UInt64?
    /// True the once: this asking took the whole text in. The cursors
    /// are where they were, and everything known of the text's lines
    /// is out of date.
    public let done: Bool
    /// Why the file could not be read, if it could not. The document
    /// keeps its first lines and takes no typing until it is reloaded.
    public let failed: String?
    /// The document as it is now.
    public let info: DocumentInfo

    /// How far the reading has got, from 0 to 1: 1 once it is done.
    public var fraction: Double {
        if done { return 1 }
        return LoadCount(read: read ?? 0, total: total).fraction
    }
}

/// A command as the palette lists it.
public struct CommandInfo: Decodable, Equatable, Sendable {
    public let name: String
    public let title: String
}


/// Confine each timer to its caller's run loop (the main loop in the app,
/// a test thread for standalone sessions). The target captures the client
/// weakly and goes away when the client invalidates the timer.
final class EnginePoll: NSObject {
    private let owner = Thread.current
    private let pump: () -> Void

    private init(pump: @escaping () -> Void) {
        self.pump = pump
    }

    @objc private func tick(_ timer: Timer) {
        precondition(Thread.current === owner)
        pump()
    }

    static func schedule(every interval: TimeInterval, pump: @escaping () -> Void) -> Timer {
        let timer = Timer(timeInterval: interval, target: EnginePoll(pump: pump),
                          selector: #selector(tick(_:)), userInfo: nil, repeats: true)
        RunLoop.current.add(timer, forMode: .default)
        return timer
    }
}
