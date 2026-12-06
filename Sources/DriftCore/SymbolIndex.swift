import Foundation

// The symbol index, as the shell sees it: what a folder's files define,
// asked for by name. The engine keeps it (`symbols.*`); this is the
// asking, how an answer reads in a list, and which of several
// definitions to go to.

/// Something a file of a folder defines.
public struct FolderSymbol: Decodable, Equatable, Sendable {
    /// What it is called.
    public var name: String
    /// What it is, in its language pack's word for it: `function`,
    /// `class`.
    public var kind: String
    /// The file it is in, from the folder's root.
    public var path: String
    /// Where its name starts.
    public var line: UInt64
    public var column: UInt64
    /// Which of the name's letters matched what was typed, in UTF-16
    /// units. Empty when it was not found by typing.
    public var positions: [Int]
    /// The folder it is of, by its `id`, when several were asked at
    /// once (`Workspace.symbols(matching:across:limit:)`); nil when one
    /// was.
    public var workspace: UInt64?

    public init(
        name: String, kind: String, path: String, line: UInt64, column: UInt64, positions: [Int] = [],
        workspace: UInt64? = nil
    ) {
        self.name = name
        self.kind = kind
        self.path = path
        self.line = line
        self.column = column
        self.positions = positions
        self.workspace = workspace
    }

    private enum CodingKeys: String, CodingKey {
        case name, kind, path, line, column, positions, workspace
    }

    public init(from decoder: any Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        name = try values.decode(String.self, forKey: .name)
        kind = try values.decode(String.self, forKey: .kind)
        path = try values.decode(String.self, forKey: .path)
        line = try values.decode(UInt64.self, forKey: .line)
        column = try values.decode(UInt64.self, forKey: .column)
        positions = try values.decodeIfPresent([Int].self, forKey: .positions) ?? []
        workspace = try values.decodeIfPresent(UInt64.self, forKey: .workspace)
    }

    public var position: TextPosition { TextPosition(line: line, column: column) }
}

extension Workspace {
    /// How far the folder's index has got.
    public struct SymbolStatus: Decodable, Equatable, Sendable {
        /// Whether files are still being asked what they define.
        public var indexing: Bool
        /// How many files have said what they define.
        public var files: Int
        /// How many things they define between them.
        public var symbols: Int

        public init(indexing: Bool, files: Int, symbols: Int) {
            self.indexing = indexing
            self.files = files
            self.symbols = symbols
        }
    }

    /// Where a name is defined.
    public struct Definitions: Decodable, Equatable, Sendable {
        /// Nearest first: the file it was asked from, then files of
        /// that file's kind, then the rest by path.
        public var definitions: [FolderSymbol]
        /// Whether more may be found: files are still being asked.
        public var indexing: Bool
    }

    /// The names that what was typed fits.
    public struct FoundSymbols: Decodable, Equatable, Sendable {
        /// The best matches, best first.
        public var symbols: [FolderSymbol]
        /// How many names it fits, listed or not.
        public var total: Int
        public var indexing: Bool
    }

    private struct Folder: Encodable {
        var workspace: UInt64
    }

    private struct Name: Encodable {
        var workspace: UInt64
        var name: String
        var near: String?
    }

    private struct Typed: Encodable {
        var workspace: UInt64
        var query: String
        var limit: Int
    }

    public func symbolStatus() throws(EngineError) -> SymbolStatus {
        try session.run(.symbolsStatus, Folder(workspace: id))
    }

    /// Does not return until every file has been asked what it
    /// defines. A window has no need of this; for tests and
    /// measurements.
    @discardableResult
    public func finishIndexingSymbols() throws(EngineError) -> SymbolStatus {
        try session.run(.symbolsWait, Folder(workspace: id))
    }

    /// Where `name`, whole and as it is written, is defined. `near` is
    /// the file it is asked from, from the folder's root.
    public func definitions(of name: String, near: String? = nil) throws(EngineError) -> Definitions {
        try session.run(.symbolsDefinitions, Name(workspace: id, name: name, near: near))
    }

    /// The `limit` names that `query` fits best, best first; with
    /// nothing typed, the first `limit` names in order.
    public func symbols(matching query: String, limit: Int = 50) throws(EngineError) -> FoundSymbols {
        try session.run(.symbolsFind, Typed(workspace: id, query: query, limit: limit))
    }

    private struct TypedAcross: Encodable {
        var workspaces: [UInt64]
        var query: String
        var limit: Int
    }

    /// The `limit` names all of `folders` define that `query` fits
    /// best, ranked together, best first: each says which folder it is
    /// of. The folders are open in one session.
    public static func symbols(
        matching query: String, across folders: [Workspace], limit: Int = 50
    ) throws(EngineError) -> FoundSymbols {
        guard let first = folders.first else { return FoundSymbols(symbols: [], total: 0, indexing: false) }
        return try first.session.run(
            .symbolsFind, TypedAcross(workspaces: folders.map(\.id), query: query, limit: limit)
        )
    }
}

extension EditorDocument {
    /// The name under the caret: the word it is in or just after, or
    /// what is selected if that is on one line. Nil where there is no
    /// word.
    public func wordAtCaret() throws(EngineError) -> String? {
        struct Asked: Encodable {
            var doc: DocumentID
            var view: ViewID
        }
        struct Answer: Decodable {
            var word: String?
        }
        return try session.run(.symbolsWord, Asked(doc: id, view: view), as: Answer.self).word
    }

    /// The name the character at `position` is in, and where it starts
    /// and ends: what a pointer there is over. Nil where there is none.
    /// The caret is not moved.
    public func word(at position: TextPosition) throws(EngineError) -> WordAt? {
        struct Asked: Encodable {
            var doc: DocumentID
            var view: ViewID
            var line: UInt64
            var column: UInt64
        }
        struct Answer: Decodable {
            var word: String?
            var start: TextPosition?
            var end: TextPosition?
        }
        let answer = try session.run(
            .symbolsWord, Asked(doc: id, view: view, line: position.line, column: position.column), as: Answer.self
        )
        guard let word = answer.word, let start = answer.start, let end = answer.end else { return nil }
        return WordAt(word: word, start: start, end: end)
    }
}

/// A name in a document, and where it starts and ends.
public struct WordAt: Equatable, Sendable {
    public var word: String
    public var start: TextPosition
    public var end: TextPosition

    public init(word: String, start: TextPosition, end: TextPosition) {
        self.word = word
        self.start = start
        self.end = end
    }
}

/// How something a folder defines reads in a list.
public enum SymbolRows {
    /// What it is and where: its file and its line, counted from 1.
    public static func detail(_ symbol: FolderSymbol) -> String {
        "\(symbol.kind)   \(symbol.path):\(symbol.line + 1)"
    }
}

/// Which of a name's definitions to go to.
///
/// The index knows names, not meanings: two things called the same are
/// two definitions of one name. So one definition is gone to, the one
/// in the file being read is taken for the one meant, and anything
/// less certain is a list to choose from.
public enum DefinitionChoice: Equatable, Sendable {
    /// Nothing in the folder defines it.
    case none
    /// The caret is on its only definition.
    case here
    case go(FolderSymbol)
    case choose([FolderSymbol])

    /// What to do about `definitions`, asked for from `position` in the
    /// file at `path` (from the folder's root; nil for a document that
    /// is not one of the folder's files).
    public static func among(_ definitions: [FolderSymbol], from path: String?, at position: TextPosition?) -> DefinitionChoice {
        guard !definitions.isEmpty else { return .none }
        // Asked from a definition, it is not that one that is wanted.
        let others = definitions.filter { definition in
            guard let path, let position, definition.path == path, definition.line == position.line else { return true }
            let end = definition.column + UInt64(definition.name.utf16.count)
            return !(definition.column...end).contains(position.column)
        }
        if others.isEmpty { return .here }
        if others.count == 1 { return .go(others[0]) }
        let local = others.filter { $0.path == path }
        if local.count == 1 { return .go(local[0]) }
        return .choose(others)
    }
}
