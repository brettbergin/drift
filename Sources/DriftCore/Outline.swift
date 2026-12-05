import Foundation

// The outline: what a document defines, as its language pack's tags
// query finds it, and how a list of it reads.

/// Something a document defines.
public struct OutlineSymbol: Decodable, Equatable, Sendable {
    /// What it is called.
    public var name: String
    /// What it is, in its language pack's word for it: `function`,
    /// `class`, `heading`.
    public var kind: String
    /// How many of the things before it in the list it is inside.
    public var depth: Int
    /// Where its name starts.
    public var line: UInt64
    public var column: UInt64
    /// Where all of it starts: its first word, which may come before
    /// its name (`pub fn`, `class`).
    public var start: TextPosition
    /// Just after the last of it. A heading's is its section's: up to
    /// the next heading as high or higher.
    public var end: TextPosition

    /// A thing given no `start` or `end` is only its name's place.
    public init(
        name: String, kind: String, depth: Int, line: UInt64, column: UInt64,
        start: TextPosition? = nil, end: TextPosition? = nil
    ) {
        self.name = name
        self.kind = kind
        self.depth = depth
        self.line = line
        self.column = column
        self.start = start ?? TextPosition(line: line, column: column)
        self.end = end ?? TextPosition(line: line, column: column)
    }

    public var position: TextPosition { TextPosition(line: line, column: column) }
}

public enum Outline {
    /// A symbol as a list shows it.
    public struct Row: Equatable, Sendable {
        /// The symbol's name: what typing narrows the list by.
        public var title: String
        /// What it is, what it is inside, and its line counted from 1.
        public var detail: String
        /// Where choosing it goes.
        public var position: TextPosition
    }

    /// `symbols`, in their order, as rows of a list.
    public static func rows(_ symbols: [OutlineSymbol]) -> [Row] {
        // The name of the last thing seen at each depth less than the
        // one being looked at: what it is inside.
        var around: [Int: String] = [:]
        return symbols.map { symbol in
            var detail = symbol.kind
            if let outer = around[symbol.depth - 1] {
                detail += " in \(outer)"
            }
            around = around.filter { $0.key < symbol.depth }
            around[symbol.depth] = symbol.name
            return Row(title: symbol.name, detail: detail + "   Ln \(symbol.line + 1)", position: symbol.position)
        }
    }
}

extension EditorDocument {
    private struct Asked: Encodable {
        var doc: DocumentID
        var view: ViewID
    }

    private struct Answer: Decodable {
        var symbols: [OutlineSymbol]
        var pending: Bool
    }

    /// What the document defines, in the order of its text. Empty for a
    /// document in no language, or in one whose pack names nothing.
    public func outline() throws(EngineError) -> [OutlineSymbol] {
        try outlineSoFar().symbols
    }

    /// What the document defines, as `outline` says, and whether a
    /// parse is still owed. While one is, what it defines may change
    /// without the text changing: asked again once the parse is done,
    /// the outline is of the text as it is.
    public func outlineSoFar() throws(EngineError) -> (symbols: [OutlineSymbol], pending: Bool) {
        let answer: Answer = try session.run(.syntaxOutline, Asked(doc: id, view: view))
        return (answer.symbols, answer.pending)
    }
}
