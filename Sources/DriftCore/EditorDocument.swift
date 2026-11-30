import Foundation

/// What Backspace, Delete, and their relatives remove at a caret.
public enum Deletion: String, Encodable, Sendable, CaseIterable {
    case backward
    case forward
    case wordBackward = "word_backward"
    case wordForward = "word_forward"
    case toLineStart = "to_line_start"
    case toLineEnd = "to_line_end"
}

/// Where a cursor goes.
public enum Motion: String, Encodable, Sendable, CaseIterable {
    case left
    case right
    case wordLeft = "word_left"
    case wordRight = "word_right"
    case lineStart = "line_start"
    case lineEnd = "line_end"
    case up
    case down
    case pageUp = "page_up"
    case pageDown = "page_down"
    case documentStart = "document_start"
    case documentEnd = "document_end"
}

/// One open document in an engine: the typed way to run its commands.
///
/// Each method is one engine command. Editing and cursor methods answer
/// with a `DocumentChange`, which is also kept in `state`, so a view can
/// follow the caret without asking again.
public final class EditorDocument {
    public let session: EngineSession
    public let id: DocumentID
    /// What the last command reported.
    public private(set) var state: DocumentChange?

    private init(session: EngineSession, id: DocumentID) {
        self.session = session
        self.id = id
    }

    /// A new, empty, unsaved document.
    public static func untitled(in session: EngineSession) throws(EngineError) -> EditorDocument {
        let info: DocumentInfo = try session.run(.docNew)
        return EditorDocument(session: session, id: info.id)
    }

    /// The document for the file at `path`. Opening a file that is already
    /// open gives the same document.
    public static func open(path: String, in session: EngineSession) throws(EngineError) -> EditorDocument {
        let info: DocumentInfo = try session.run(.docOpen, ["path": path])
        return EditorDocument(session: session, id: info.id)
    }

    // MARK: Arguments

    private struct Target: Encodable {
        let doc: DocumentID
    }

    private struct Text: Encodable {
        let doc: DocumentID
        let text: String
    }

    private struct Delete: Encodable {
        let doc: DocumentID
        let what: Deletion
    }

    private struct Move: Encodable {
        let doc: DocumentID
        let motion: Motion
        let extend: Bool
        let lines: Int?
    }

    private struct Place: Encodable {
        let doc: DocumentID
        let line: UInt64
        let column: UInt64
        let extend: Bool
    }

    private struct Span: Encodable {
        let doc: DocumentID
        let start: UInt64
        let end: UInt64
    }

    private struct Replace: Encodable {
        let doc: DocumentID
        let start: UInt64
        let end: UInt64
        let text: String
    }

    private struct Direction: Encodable {
        let doc: DocumentID
        let direction: Int
    }

    private struct Save: Encodable {
        let doc: DocumentID
        let path: String?
    }

    @discardableResult
    private func change(_ command: EngineCommand, _ arguments: some Encodable) throws(EngineError) -> DocumentChange {
        let change: DocumentChange = try session.run(command, arguments)
        state = change
        return change
    }

    private var target: Target { Target(doc: id) }

    // MARK: The document

    /// Everything about the document, read fresh (it checks the disk).
    public func info() throws(EngineError) -> DocumentInfo {
        try session.run(.docInfo, target)
    }

    /// Writes the document to `path`, or to its own file when nil.
    @discardableResult
    public func save(to path: String? = nil) throws(EngineError) -> DocumentInfo {
        try session.run(.docSave, Save(doc: id, path: path))
    }

    /// Reads the file again, dropping unsaved changes and undo history.
    @discardableResult
    public func reload() throws(EngineError) -> DocumentInfo {
        try session.run(.docReload, target)
    }

    public func close() throws(EngineError) {
        let _: Nothing = try session.run(.docClose, target)
    }

    /// The text in a UTF-16 range.
    public func text(in range: TextRange) throws(EngineError) -> String {
        try session.run(.docText, Span(doc: id, start: range.start, end: range.end))
    }

    /// The text each cursor has selected, in order.
    public func selectedText() throws(EngineError) -> [String] {
        try session.run(.docSelectedText, target)
    }

    // MARK: Editing

    @discardableResult
    public func insert(_ text: String) throws(EngineError) -> DocumentChange {
        try change(.editInsert, Text(doc: id, text: text))
    }

    @discardableResult
    public func paste(_ text: String) throws(EngineError) -> DocumentChange {
        try change(.editPaste, Text(doc: id, text: text))
    }

    @discardableResult
    public func newline() throws(EngineError) -> DocumentChange {
        try change(.editNewline, target)
    }

    @discardableResult
    public func delete(_ what: Deletion) throws(EngineError) -> DocumentChange {
        try change(.editDelete, Delete(doc: id, what: what))
    }

    @discardableResult
    public func indent() throws(EngineError) -> DocumentChange {
        try change(.editIndent, target)
    }

    @discardableResult
    public func outdent() throws(EngineError) -> DocumentChange {
        try change(.editOutdent, target)
    }

    @discardableResult
    public func undo() throws(EngineError) -> DocumentChange {
        try change(.editUndo, target)
    }

    @discardableResult
    public func redo() throws(EngineError) -> DocumentChange {
        try change(.editRedo, target)
    }

    /// Replaces a UTF-16 range and leaves one caret after it. For input
    /// methods and other edits that do not come from a cursor.
    @discardableResult
    public func replace(_ range: TextRange, with text: String) throws(EngineError) -> DocumentChange {
        try change(.editReplace, Replace(doc: id, start: range.start, end: range.end, text: text))
    }

    /// Everything until `endUndoGroup` undoes as one step.
    public func beginUndoGroup() throws(EngineError) {
        try change(.editBeginGroup, target)
    }

    public func endUndoGroup() throws(EngineError) {
        try change(.editEndGroup, target)
    }

    // MARK: Cursors

    /// Moves every cursor. `pageLines` is how many lines a page is, for
    /// the page motions.
    @discardableResult
    public func move(_ motion: Motion, extend: Bool = false, pageLines: Int? = nil) throws(EngineError) -> DocumentChange {
        try change(.cursorMove, Move(doc: id, motion: motion, extend: extend, lines: pageLines))
    }

    /// Puts the cursor at a position, as a click does; with `extend`, drags
    /// the selection to it.
    @discardableResult
    public func setCursor(_ position: TextPosition, extend: Bool = false) throws(EngineError) -> DocumentChange {
        try change(.cursorSet, Place(doc: id, line: position.line, column: position.column, extend: extend))
    }

    @discardableResult
    public func setSelection(_ range: TextRange) throws(EngineError) -> DocumentChange {
        try change(.cursorSetRange, Span(doc: id, start: range.start, end: range.end))
    }

    /// Adds a cursor at a position, or removes the one already there.
    @discardableResult
    public func addCursor(_ position: TextPosition) throws(EngineError) -> DocumentChange {
        try change(.cursorAdd, Place(doc: id, line: position.line, column: position.column, extend: false))
    }

    /// Adds a cursor on the line below (1) or above (-1).
    @discardableResult
    public func addCursorVertically(_ direction: Int) throws(EngineError) -> DocumentChange {
        try change(.cursorAddVertically, Direction(doc: id, direction: direction))
    }

    @discardableResult
    public func selectAll() throws(EngineError) -> DocumentChange {
        try change(.cursorSelectAll, target)
    }

    @discardableResult
    public func selectWord(at position: TextPosition) throws(EngineError) -> DocumentChange {
        try change(.cursorSelectWord, Place(doc: id, line: position.line, column: position.column, extend: false))
    }

    @discardableResult
    public func selectLine(at position: TextPosition) throws(EngineError) -> DocumentChange {
        try change(.cursorSelectLine, Place(doc: id, line: position.line, column: position.column, extend: false))
    }

    @discardableResult
    public func keepPrimaryCursor() throws(EngineError) -> DocumentChange {
        try change(.cursorKeepPrimary, target)
    }

    @discardableResult
    public func selectNextOccurrence() throws(EngineError) -> DocumentChange {
        try change(.cursorSelectNextOccurrence, target)
    }
}
