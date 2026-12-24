import Foundation

// Search: across a folder's files, in one document, and picked out in
// every document's text.

/// What to look for.
public struct SearchQuery: Equatable, Sendable {
    /// The text, or the regular expression.
    public var pattern: String
    /// Whether `pattern` is a regular expression.
    public var regex: Bool
    /// Whether a capital is different from its small letter.
    public var caseSensitive: Bool
    /// Whether a match must not be part of a longer word.
    public var wholeWord: Bool
    /// Across a folder: only files these globs fit are searched.
    public var include: [String]
    /// Across a folder: files these globs fit are not searched.
    public var exclude: [String]
    /// What each match would become. In a regular expression's
    /// replacement `$1` is its first group.
    public var replacement: String?

    public init(
        pattern: String, regex: Bool = false, caseSensitive: Bool = false, wholeWord: Bool = false,
        include: [String] = [], exclude: [String] = [], replacement: String? = nil
    ) {
        self.pattern = pattern
        self.regex = regex
        self.caseSensitive = caseSensitive
        self.wholeWord = wholeWord
        self.include = include
        self.exclude = exclude
        self.replacement = replacement
    }

    /// Globs as a person types them in one field.
    public struct Globs: Equatable, Sendable {
        public var include: [String]
        public var exclude: [String]

        public init(include: [String], exclude: [String]) {
            self.include = include
            self.exclude = exclude
        }
    }

    /// Reads globs typed with commas between them: `*.rs, src/**`. A
    /// `!` in front of one leaves the files it fits out.
    public static func globs(_ typed: String) -> Globs {
        var globs = Globs(include: [], exclude: [])
        for part in typed.split(separator: ",") {
            let glob = part.trimmingCharacters(in: .whitespaces)
            if glob.hasPrefix("!") {
                let left = glob.dropFirst().trimmingCharacters(in: .whitespaces)
                if !left.isEmpty { globs.exclude.append(left) }
            } else if !glob.isEmpty {
                globs.include.append(glob)
            }
        }
        return globs
    }

    /// The part that says what to look for, as the engine's commands
    /// take it.
    fileprivate struct Wanted: Encodable {
        var pattern: String
        var regex: Bool
        var caseSensitive: Bool
        var wholeWord: Bool

        init(_ query: SearchQuery) {
            pattern = query.pattern
            regex = query.regex
            caseSensitive = query.caseSensitive
            wholeWord = query.wholeWord
        }
    }
}

/// One match in a file.
public struct SearchHit: Decodable, Equatable, Sendable {
    /// Its line, counted from 0.
    public var line: UInt64
    /// Where on the line it starts, in UTF-16 units.
    public var column: UInt64
    /// How long it is, in UTF-16 units.
    public var length: Int
    /// The line, to show; of a very long line, the part around the match.
    public var text: String
    /// Where the match starts in `text`, in UTF-16 units.
    public var textColumn: Int
    /// What the match would become, if a replacement was asked for.
    public var replaced: String?

    /// Where a match that runs on past its line ends; nil for one on
    /// one line, which ends `length` after `column`.
    public var endLine: UInt64?
    public var endColumn: UInt64?

    /// Where the match ends: on a later line for one that runs across
    /// lines, which `length` says only the first line's part of.
    public var end: TextPosition {
        if let endLine, let endColumn { return TextPosition(line: endLine, column: endColumn) }
        return TextPosition(line: line, column: column + UInt64(length))
    }

    public init(
        line: UInt64, column: UInt64, length: Int, text: String, textColumn: Int, replaced: String?,
        end: TextPosition? = nil
    ) {
        self.line = line
        self.column = column
        self.length = length
        self.text = text
        self.textColumn = textColumn
        self.replaced = replaced
        endLine = end?.line
        endColumn = end?.column
    }
}

/// The matches in one file.
public struct SearchFile: Decodable, Equatable, Sendable {
    /// The file, by its path from the folder's root.
    public var path: String
    public var hits: [SearchHit]

    public init(path: String, hits: [SearchHit]) {
        self.path = path
        self.hits = hits
    }
}

/// How far a search has got.
public struct SearchProgress: Decodable, Equatable, Sendable {
    /// The files with matches found since the place asked from, in the
    /// order of the folder's files.
    public var files: [SearchFile]
    public var done: Bool
    public var cancelled: Bool
    /// Whether it stopped at its limit with more to find.
    public var truncated: Bool
    public var searchedFiles: Int
    public var matchedFiles: Int
    public var matches: Int
}

/// What a replace across files did.
public struct ReplaceOutcome: Decodable, Equatable, Sendable {
    public struct Failure: Decodable, Equatable, Sendable {
        public var path: String
        public var why: String
    }

    /// The files that were changed, by their paths from the root.
    public var files: [String]
    /// How many matches were replaced.
    public var replacements: Int
    /// Files with matches that were left alone: they are open with
    /// unsaved changes.
    public var skipped: [String]
    /// Files with matches that could not be written.
    public var failed: [Failure]
    /// The open documents that were read again from their files.
    public var reloaded: [DocumentID]
    /// What to hand `Workspace.undoReplace` to put the files back as
    /// they were. Nil when nothing was written.
    public var undo: UInt64?
}

/// What undoing a replace across files did.
public struct UndoOutcome: Decodable, Equatable, Sendable {
    /// The files that were put back, by their paths from the root.
    public var files: [String]
    /// Files left alone: they are open with unsaved changes.
    public var skipped: [String]
    /// Files left alone: they have changed since the replace, or gone.
    public var changed: [String]
    /// Files that could not be written.
    public var failed: [ReplaceOutcome.Failure]
    /// The open documents that were read again from their files.
    public var reloaded: [DocumentID]
}

/// Where a match a search found is: its file, by its path from the
/// folder's root, its line counted from 0, and where on the line it
/// starts in UTF-16 units.
public struct SearchPlace: Hashable, Sendable {
    public var path: String
    public var line: UInt64
    public var column: UInt64

    public init(path: String, line: UInt64, column: UInt64) {
        self.path = path
        self.line = line
        self.column = column
    }

    public init(path: String, hit: SearchHit) {
        self.init(path: path, line: hit.line, column: hit.column)
    }
}

/// What a replace across files is to leave as it is in one file: all
/// of it, or some of its matches.
public struct SearchLeftOut: Encodable, Equatable, Sendable {
    /// Where a match starts.
    public struct Hit: Encodable, Equatable, Sendable {
        public var line: UInt64
        public var column: UInt64

        public init(line: UInt64, column: UInt64) {
            self.line = line
            self.column = column
        }
    }

    /// The file, by its path from the folder's root.
    public var path: String
    /// The matches to leave, by where a search said each starts. Nil
    /// for the whole file.
    public var hits: [Hit]?

    public init(path: String, hits: [Hit]? = nil) {
        self.path = path
        self.hits = hits
    }
}

/// A search of a folder that is running, or has run.
public final class FolderSearch {
    private let owner: Workspace
    public var session: EngineSession { owner.session }
    public let id: UInt64

    private struct Asked: Encodable {
        var search: UInt64
        var after: Int
    }

    fileprivate init(owner: Workspace, id: UInt64) {
        self.owner = owner
        self.id = id
    }

    /// What has been found: the files with matches after the first
    /// `after` of them, and how far the search has got.
    public func poll(after: Int = 0) throws(EngineError) -> SearchProgress {
        try session.run(.searchPoll, Asked(search: id, after: after))
    }

    /// Does not return until the search is over. For tests and
    /// measurements; a window asks now and then for what is new.
    public func wait() throws(EngineError) {
        let _: Nothing = try session.run(.searchWait, Asked(search: id, after: 0))
    }

    /// What has changed since a search looked: the files it found
    /// matches in, and the files it found nothing in, each by its path
    /// from the folder's root.
    public struct Stale: Decodable, Equatable, Sendable {
        public var files: [String]
        /// Nil from an engine that does not say.
        public var unmatchedChanged: [String]?
    }

    /// The files this search looked through that are no longer as they
    /// were: those it listed, and apart from them those it found
    /// nothing in, any of which may match now.
    public func staleness() throws(EngineError) -> Stale {
        try session.run(.searchStale, Asked(search: id, after: 0))
    }

    /// The files this search found matches in that are no longer as
    /// they were when it searched them: changed on disk or in the
    /// editor, or gone. By their paths from the folder's root.
    public func stale() throws(EngineError) -> [String] {
        try staleness().files
    }

    /// Calls the search off. One that is already gone stays gone.
    public func cancel() throws(EngineError) {
        do {
            let _: Nothing = try session.run(.searchCancel, Asked(search: id, after: 0))
        } catch {
            if case .command(code: "no_such_search", _) = error { return }
            throw error
        }
    }
}

/// A search of several folders at once, as a window of several runs
/// one: each folder's is reported on its own, in the folders' order.
public final class FoldersSearch {
    private let owners: [Workspace]
    public var session: EngineSession { owners[0].session }
    public let id: UInt64
    /// The folders searched, by their `id`s, in order.
    public let folders: [UInt64]

    private struct Asked: Encodable {
        var search: UInt64
        var after: [Int]
    }

    private struct Progress: Decodable {
        var folders: [SearchProgress]
    }

    private struct Staleness: Decodable {
        var folders: [FolderSearch.Stale]
    }

    fileprivate init(owners: [Workspace], id: UInt64) {
        self.owners = owners
        self.id = id
        self.folders = owners.map(\.id)
    }

    /// What each folder's search has found: the files with matches
    /// after the first of `after` of that folder's, and how far it has
    /// got. In the folders' order.
    public func poll(after: [Int]) throws(EngineError) -> [SearchProgress] {
        try session.run(.searchPoll, Asked(search: id, after: after), as: Progress.self).folders
    }

    /// Does not return until every folder's search is over.
    public func wait() throws(EngineError) {
        let _: Nothing = try session.run(.searchWait, Asked(search: id, after: []))
    }

    /// What has changed in each folder since it was searched, in the
    /// folders' order, by paths from each folder's root.
    public func staleness() throws(EngineError) -> [FolderSearch.Stale] {
        try session.run(.searchStale, Asked(search: id, after: []), as: Staleness.self).folders
    }

    /// Calls every folder's search off. One that is already gone stays
    /// gone.
    public func cancel() throws(EngineError) {
        do {
            let _: Nothing = try session.run(.searchCancel, Asked(search: id, after: []))
        } catch {
            if case .command(code: "no_such_search", _) = error { return }
            throw error
        }
    }
}

extension Workspace {
    private struct StartAcross: Encodable {
        var workspaces: [UInt64]
        var pattern: String
        var regex: Bool
        var caseSensitive: Bool
        var wholeWord: Bool
        var include: [String]
        var exclude: [String]
        var replacement: String?
        var limit: Int
    }

    /// Sets a search of each of `folders` going at once; whatever
    /// search each had is called off. `limit` is the most matches to
    /// find in each; 0 is the engine's usual limit. The folders are
    /// open in one session, and there is at least one.
    public static func search(
        _ query: SearchQuery, across folders: [Workspace], limit: Int = 0
    ) throws(EngineError) -> FoldersSearch {
        let session = folders[0].session
        let started: Started = try session.run(.searchStart, StartAcross(
            workspaces: folders.map(\.id), pattern: query.pattern, regex: query.regex,
            caseSensitive: query.caseSensitive, wholeWord: query.wholeWord, include: query.include,
            exclude: query.exclude, replacement: query.replacement, limit: limit
        ))
        return FoldersSearch(owners: folders, id: started.search)
    }

    private struct Start: Encodable {
        var workspace: UInt64
        var pattern: String
        var regex: Bool
        var caseSensitive: Bool
        var wholeWord: Bool
        var include: [String]
        var exclude: [String]
        var replacement: String?
        var limit: Int
        var files: [String]?
        var leaveOut: [SearchLeftOut]?
        var search: UInt64?
    }

    private struct Undo: Encodable {
        var undo: UInt64
    }

    fileprivate struct Started: Decodable {
        var search: UInt64
    }

    private func arguments(
        _ query: SearchQuery, limit: Int = 0, files: [String]? = nil, leaving: [SearchLeftOut] = []
    ) -> Start {
        Start(
            workspace: id, pattern: query.pattern, regex: query.regex, caseSensitive: query.caseSensitive,
            wholeWord: query.wholeWord, include: query.include, exclude: query.exclude, replacement: query.replacement,
            limit: limit, files: files, leaveOut: leaving.isEmpty ? nil : leaving
        )
    }

    /// Sets a search of the folder going. Whatever search the folder
    /// had is called off. `limit` is the most matches to find; 0 is the
    /// engine's usual limit.
    public func search(_ query: SearchQuery, limit: Int = 0) throws(EngineError) -> FolderSearch {
        let started: Started = try session.run(.searchStart, arguments(query, limit: limit))
        return FolderSearch(owner: self, id: started.search)
    }

    /// Replaces every match of `query` with its replacement, in the
    /// files themselves; in `files` only, if any are named, and but
    /// for what `leaving` says to leave as it is.
    public func replace(
        _ query: SearchQuery, files: [String]? = nil, leaving: [SearchLeftOut] = [], search: UInt64? = nil
    ) throws(EngineError) -> ReplaceOutcome {
        var args = arguments(query, files: files, leaving: leaving)
        args.search = search
        return try session.run(.searchReplace, args)
    }

    /// Puts back the files a replace wrote, as they were before it:
    /// Pass the handle from the replace outcome. Retrying it only revisits
    /// files skipped because of unsaved edits. Changed files are left alone.
    public func undoReplace(_ undo: UInt64) throws(EngineError) -> UndoOutcome {
        try session.run(.searchUndo, Undo(undo: undo))
    }
}

extension EngineSession {
    private struct Slot: Encodable {
        var slot: Int
        var scope: UInt64
    }

    private struct Set: Encodable {
        var slot: Int
        var scope: UInt64
        var within: DocumentID?
        var pattern: String
        var regex: Bool
        var caseSensitive: Bool
        var wholeWord: Bool
    }

    private struct Scope: Encodable {
        var scope: UInt64
    }

    private struct Listed: Decodable {
        struct Entry: Decodable {
            var slot: Int
            var pattern: String
            var regex: Bool
            var caseSensitive: Bool
            var wholeWord: Bool
        }

        var highlights: [Entry]
    }

    /// The most pins there can be: slots 1 to this.
    public static let pinSlots = 8

    /// Picks what `query` matches out in every document's text. Slot 0
    /// is what is being looked for, by `scope`, and is drawn only for
    /// that scope (`withViewport(view:scope:)`): each window has one of
    /// its own. Slots 1 to `pinSlots` are pins, each drawn in a color
    /// of its own for every scope; a pin has no scope.
    ///
    /// With `within`, it is picked out in that document only, and
    /// there only in what its find is kept to (`keepFind(toSelection:)`).
    public func setHighlight(
        _ query: SearchQuery, slot: Int, scope: UInt64 = 0, within: DocumentID? = nil
    ) throws(EngineError) {
        let _: Nothing = try run(
            .highlightSet,
            Set(
                slot: slot, scope: scope, within: within, pattern: query.pattern, regex: query.regex,
                caseSensitive: query.caseSensitive, wholeWord: query.wholeWord
            )
        )
    }

    public func clearHighlight(slot: Int, scope: UInt64 = 0) throws(EngineError) {
        let _: Nothing = try run(.highlightClear, Slot(slot: slot, scope: scope))
    }

    /// What is picked out for `scope`, by slot: what it is looking
    /// for, and the pins.
    public func highlights(scope: UInt64 = 0) throws(EngineError) -> [Int: SearchQuery] {
        let listed: Listed = try run(.highlightList, Scope(scope: scope))
        return Dictionary(uniqueKeysWithValues: listed.highlights.map { entry in
            (
                entry.slot,
                SearchQuery(
                    pattern: entry.pattern, regex: entry.regex, caseSensitive: entry.caseSensitive,
                    wholeWord: entry.wholeWord
                )
            )
        })
    }
}

/// What a find in a document found.
public struct FindResult: Decodable, Equatable, Sendable {
    /// Whether there is a match at all.
    public var found: Bool
    /// Whether finding it meant going round the end of the text.
    public var wrapped: Bool
    /// How many matches the document has.
    public var count: Int
    /// Which of them is selected, counted from 1; 0 with none.
    public var index: Int
    /// The selection afterwards: the match, if one was found.
    public var selection: TextRange
    /// For a replace: how many matches were replaced.
    public var replaced: Int?
}

extension EditorDocument {
    private struct Find: Encodable {
        var doc: DocumentID
        var view: ViewID
        var pattern: String
        var regex: Bool
        var caseSensitive: Bool
        var wholeWord: Bool
        var backward: Bool
        var incremental: Bool
        var within: Bool
    }

    private struct Replace: Encodable {
        var doc: DocumentID
        var view: ViewID
        var pattern: String
        var regex: Bool
        var caseSensitive: Bool
        var wholeWord: Bool
        var replacement: String
        var all: Bool
        var within: Bool
    }

    private struct Within: Encodable {
        var doc: DocumentID
        var view: ViewID
        var keep: Bool
    }

    private struct Stretches: Decodable {
        var stretches: Int
    }

    /// Keeps finds in this document (those asked `within`) to what is
    /// selected through this view now, every selection with something
    /// in it, as it moves with the edits to come; or, with false, lets
    /// go of that. Says how many stretches finds are kept to: none,
    /// with nothing selected.
    @discardableResult
    public func keepFind(toSelection keep: Bool) throws(EngineError) -> Int {
        let kept: Stretches = try session.run(.findWithin, Within(doc: id, view: view, keep: keep))
        return kept.stretches
    }

    /// Selects the next match of `query` after the selection, or with
    /// `backward` the one before it, going round at the ends. With
    /// `incremental` the match is looked for from where the selection
    /// starts: for a pattern that is still being typed. With `within`,
    /// only what finds are kept to is looked in (`keepFind(toSelection:)`).
    @discardableResult
    public func find(
        _ query: SearchQuery, backward: Bool = false, incremental: Bool = false, within: Bool = false
    ) throws(EngineError) -> FindResult {
        let result: FindResult = try session.run(
            .findNext,
            Find(
                doc: id, view: view, pattern: query.pattern, regex: query.regex, caseSensitive: query.caseSensitive,
                wholeWord: query.wholeWord, backward: backward, incremental: incremental, within: within
            )
        )
        try refresh()
        return result
    }

    /// Replaces the selected match of `query` with `replacement` and
    /// selects the next; or, with `all`, every match in the document in
    /// one step to undo. With no match selected it only finds the next.
    /// With `within`, only what finds are kept to is looked in.
    @discardableResult
    public func replace(
        _ query: SearchQuery, with replacement: String, all: Bool = false, within: Bool = false
    ) throws(EngineError) -> FindResult {
        let result: FindResult = try session.run(
            .findReplace,
            Replace(
                doc: id, view: view, pattern: query.pattern, regex: query.regex, caseSensitive: query.caseSensitive,
                wholeWord: query.wholeWord, replacement: replacement, all: all, within: within
            )
        )
        try refresh()
        return result
    }
}
