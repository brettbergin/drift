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

/// One open document in an engine, seen through one view: the typed way
/// to run its commands.
///
/// A view is a set of cursors. A window split into panes has one of these
/// for each pane, all on the same document (`id`) and each with its own
/// `view`; what one types, the others see, and each keeps its own place.
///
/// Each method is one engine command. Editing and cursor methods answer
/// with a `DocumentChange`, which is also kept in `state`, so a pane can
/// follow its caret without asking again.
public final class EditorDocument {
    public let session: EngineSession
    public let id: DocumentID
    /// The view whose cursors this object's commands move.
    public let view: ViewID
    /// What the last command through this view reported. A change made
    /// through another view is not in it until `refresh`.
    public private(set) var state: DocumentChange?

    private init(session: EngineSession, id: DocumentID, view: ViewID) {
        self.session = session
        self.id = id
        self.view = view
    }

    /// A new, empty, unsaved document, through its first view.
    ///
    /// Given `text`, the document starts with it. That text counts as
    /// unsaved and is not a change undo takes back: how a document that
    /// never had a file comes back from a saved session.
    ///
    /// Given `like`, the name of a file or a path to one, the document
    /// is in the language such a file would be, and is still no file:
    /// how a preview shows a file it has read the text of.
    public static func untitled(
        in session: EngineSession, text: String = "", like: String? = nil
    ) throws(EngineError) -> EditorDocument {
        var arguments: [String: String] = [:]
        if !text.isEmpty { arguments["text"] = text }
        if let like { arguments["like"] = like }
        let info: DocumentInfo = try session.run(.docNew, arguments)
        return EditorDocument(session: session, id: info.id, view: info.view)
    }

    /// The document for the file at `path`, through its first view.
    /// Opening a file that is already open gives the same document.
    ///
    /// A large file (32 MB or more) is opened behind its window: the
    /// document is there at once with the file's first lines, takes no
    /// typing or saving, and says so in its info's `loading`; the rest
    /// is read on a thread of the engine's. Ask after it with
    /// `loadProgress`, which is also what takes the whole text in.
    /// `behindFrom` puts another size in place of the 32 MB, for tests.
    public static func open(
        path: String, in session: EngineSession, behindFrom: UInt64? = nil
    ) throws(EngineError) -> EditorDocument {
        let info: DocumentInfo = try session.run(.docOpen, Open(path: path, behindFrom: behindFrom))
        return EditorDocument(session: session, id: info.id, view: info.view)
    }

    /// How the reading of a file opened behind its window is getting
    /// on. The asking that finds it read takes the whole text in and
    /// says `done`: every view of the document then needs to look
    /// again (`refresh`). A document that was never loading says it is
    /// not.
    public func loadProgress() throws(EngineError) -> DocumentLoad {
        try session.run(.docLoading, target)
    }

    // MARK: Views

    /// Another view of this document, with its cursors where this view's
    /// are: what a split shows at first.
    public func openView() throws(EngineError) -> EditorDocument {
        let opened: DocumentChange = try session.run(.viewOpen, target)
        let other = EditorDocument(session: session, id: id, view: opened.view)
        other.state = opened
        return other
    }

    /// Closes this view and leaves the document open in its others. The
    /// engine refuses to close a document's last view (`last_view`):
    /// close the document instead.
    public func closeView() throws(EngineError) {
        let _: Nothing = try session.run(.viewClose, ["view": view])
    }

    /// Reads where this view's cursors are now. For after a change made
    /// through another view, which carries these cursors along.
    @discardableResult
    public func refresh() throws(EngineError) -> DocumentChange {
        try change(.viewState, target)
    }

    // MARK: Arguments

    private struct Target: Encodable {
        let doc: DocumentID
        let view: ViewID
    }

    private struct Open: Encodable {
        let path: String
        /// Left out, the engine's own limit decides.
        let behindFrom: UInt64?
    }

    public struct LineBounds: Decodable {
        public let line: Int
        public let start: Int
        public let end: Int
    }

    public func lineBounds(line: Int? = nil, index: Int? = nil) throws(EngineError) -> LineBounds {
        struct Query: Encodable {
            let doc: DocumentID
            let view: ViewID
            let line: Int?
            let index: Int?
        }
        return try session.run(.docLineRange, Query(doc: id, view: view, line: line, index: index))
    }

    private struct AtLine: Encodable {
        let doc: DocumentID
        let view: ViewID
        /// Left out, the command goes by where the cursors are.
        let line: UInt64?
    }

    private struct Text: Encodable {
        let doc: DocumentID
        let view: ViewID
        let text: String
    }

    private struct Delete: Encodable {
        let doc: DocumentID
        let view: ViewID
        let what: Deletion
    }

    private struct Move: Encodable {
        let doc: DocumentID
        let view: ViewID
        let motion: Motion
        let extend: Bool
        let lines: Int?
    }

    private struct Place: Encodable {
        let doc: DocumentID
        let view: ViewID
        let line: UInt64
        let column: UInt64
        let extend: Bool
    }

    private struct Span: Encodable {
        let doc: DocumentID
        let view: ViewID
        let start: UInt64
        let end: UInt64
    }

    private struct Replace: Encodable {
        let doc: DocumentID
        let view: ViewID
        let start: UInt64
        let end: UInt64
        let text: String
    }

    private struct Cursors: Encodable {
        let doc: DocumentID
        let view: ViewID
        let cursors: [TextCursor]
        let primary: Int
    }

    private struct DeleteTo: Encodable {
        let doc: DocumentID
        let view: ViewID
        let to: [TextPosition]
        let direction: String
    }

    private struct Direction: Encodable {
        let doc: DocumentID
        let view: ViewID
        let direction: Int
    }

    private struct Save: Encodable {
        let doc: DocumentID
        let view: ViewID
        let path: String?
    }

    @discardableResult
    private func change(_ command: EngineCommand, _ arguments: some Encodable) throws(EngineError) -> DocumentChange {
        let change: DocumentChange = try session.run(command, arguments)
        state = change
        return change
    }

    private var target: Target { Target(doc: id, view: view) }

    // MARK: The document

    /// Everything about the document, read fresh (it checks the disk).
    public func info() throws(EngineError) -> DocumentInfo {
        try session.run(.docInfo, target)
    }

    /// Writes the document to `path`, or to its own file when nil.
    @discardableResult
    public func save(to path: String? = nil) throws(EngineError) -> DocumentInfo {
        try session.run(.docSave, Save(doc: id, view: view, path: path))
    }

    /// Reads the file again, dropping unsaved changes and undo history.
    @discardableResult
    public func reload() throws(EngineError) -> DocumentInfo {
        try session.run(.docReload, target)
    }

    /// Closes the document, and with it every view of it.
    public func close() throws(EngineError) {
        let _: Nothing = try session.run(.docClose, target)
    }

    /// The text in a UTF-16 range.
    public func text(in range: TextRange) throws(EngineError) -> String {
        try session.run(.docText, Span(doc: id, view: view, start: range.start, end: range.end))
    }

    /// The text each cursor has selected, in order.
    public func selectedText() throws(EngineError) -> [String] {
        try session.run(.docSelectedText, target)
    }

    // MARK: Marks

    /// Sets a mark at `position`: a place that stays on its text
    /// through every edit, until it is dropped or the file is read
    /// again. Its number is its own, whatever document it is in.
    public func setMark(at position: TextPosition) throws(EngineError) -> UInt64 {
        struct Asked: Encodable {
            var doc: DocumentID
            var line: UInt64
            var column: UInt64
        }
        struct Answer: Decodable {
            var mark: UInt64
        }
        return try session.run(.markSet, Asked(doc: id, line: position.line, column: position.column), as: Answer.self).mark
    }

    /// Where each of `marks` is now. One that is gone, or was never
    /// this document's, is left out.
    public func places(of marks: [UInt64]) throws(EngineError) -> [UInt64: TextPosition] {
        struct Answer: Decodable {
            struct Place: Decodable {
                var mark: UInt64
                var line: UInt64
                var column: UInt64
            }

            var places: [Place]
        }
        let answer: Answer = try session.run(.markPlaces, Marks(doc: id, marks: marks))
        var places: [UInt64: TextPosition] = [:]
        for place in answer.places {
            places[place.mark] = TextPosition(line: place.line, column: place.column)
        }
        return places
    }

    /// Forgets `marks`.
    public func dropMarks(_ marks: [UInt64]) throws(EngineError) {
        let _: Nothing = try session.run(.markDrop, Marks(doc: id, marks: marks))
    }

    private struct Marks: Encodable {
        var doc: DocumentID
        var marks: [UInt64]
    }

    // MARK: Editing

    @discardableResult
    public func insert(_ text: String) throws(EngineError) -> DocumentChange {
        try change(.editInsert, Text(doc: id, view: view, text: text))
    }

    @discardableResult
    public func paste(_ text: String) throws(EngineError) -> DocumentChange {
        try change(.editPaste, Text(doc: id, view: view, text: text))
    }

    @discardableResult
    public func newline() throws(EngineError) -> DocumentChange {
        try change(.editNewline, target)
    }

    @discardableResult
    public func delete(_ what: Deletion) throws(EngineError) -> DocumentChange {
        try change(.editDelete, Delete(doc: id, view: view, what: what))
    }

    /// Deletes from each caret to the place given for it: one for each
    /// cursor, in the order `cursors()` lists them. A cursor with a
    /// selection deletes that instead, and a caret already at its place
    /// deletes one character, backward or forward. How the editor
    /// deletes to the start or end of a row of a wrapped line, which
    /// only it can measure.
    @discardableResult
    public func delete(to places: [TextPosition], backward: Bool) throws(EngineError) -> DocumentChange {
        try change(
            .editDeleteTo,
            DeleteTo(doc: id, view: view, to: places, direction: backward ? "backward" : "forward")
        )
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
        try change(.editReplace, Replace(doc: id, view: view, start: range.start, end: range.end, text: text))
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
        try change(.cursorMove, Move(doc: id, view: view, motion: motion, extend: extend, lines: pageLines))
    }

    /// Puts the cursor at a position, as a click does; with `extend`, drags
    /// the selection to it.
    @discardableResult
    public func setCursor(_ position: TextPosition, extend: Bool = false) throws(EngineError) -> DocumentChange {
        try change(.cursorSet, Place(doc: id, view: view, line: position.line, column: position.column, extend: extend))
    }

    @discardableResult
    public func setSelection(_ range: TextRange) throws(EngineError) -> DocumentChange {
        try change(.cursorSetRange, Span(doc: id, view: view, start: range.start, end: range.end))
    }

    /// Adds a cursor at a position, or removes the one already there.
    @discardableResult
    public func addCursor(_ position: TextPosition) throws(EngineError) -> DocumentChange {
        try change(.cursorAdd, Place(doc: id, view: view, line: position.line, column: position.column, extend: false))
    }

    /// Every cursor of this view, in the order of the text.
    public func cursors() throws(EngineError) -> CursorList {
        try session.run(.cursorList, target)
    }

    /// Puts this view's cursors where `cursors` says, in place of the
    /// ones it had. `primary` is which of them the view follows. They may
    /// be in any order, and ones that overlap become one.
    ///
    /// With `cursors()` this is how the editor moves cursors by what only
    /// it can measure, such as a row of a wrapped line.
    @discardableResult
    public func setCursors(_ cursors: [TextCursor], primary: Int = 0) throws(EngineError) -> DocumentChange {
        try change(.cursorSetAll, Cursors(doc: id, view: view, cursors: cursors, primary: primary))
    }

    /// Adds a cursor on the line below (1) or above (-1).
    @discardableResult
    public func addCursorVertically(_ direction: Int) throws(EngineError) -> DocumentChange {
        try change(.cursorAddVertically, Direction(doc: id, view: view, direction: direction))
    }

    @discardableResult
    public func selectAll() throws(EngineError) -> DocumentChange {
        try change(.cursorSelectAll, target)
    }

    @discardableResult
    public func selectWord(at position: TextPosition) throws(EngineError) -> DocumentChange {
        try change(.cursorSelectWord, Place(doc: id, view: view, line: position.line, column: position.column, extend: false))
    }

    @discardableResult
    public func selectLine(at position: TextPosition) throws(EngineError) -> DocumentChange {
        try change(.cursorSelectLine, Place(doc: id, view: view, line: position.line, column: position.column, extend: false))
    }

    @discardableResult
    public func keepPrimaryCursor() throws(EngineError) -> DocumentChange {
        try change(.cursorKeepPrimary, target)
    }

    @discardableResult
    public func selectNextOccurrence() throws(EngineError) -> DocumentChange {
        try change(.cursorSelectNextOccurrence, target)
    }

    // MARK: Folding

    // Folds are this view's: another pane on the same document folds
    // for itself. What every command answers says which lines this view
    // has folded away (`DocumentChange.folds`).

    /// Puts away, under the line it starts on, what `line` starts or
    /// the innermost thing `line` is in: by indentation, or as the
    /// language's pack names things; or, if that is folded already,
    /// the innermost thing around it that is not. With no line, where
    /// each cursor is. A cursor in what goes is moved to the end of the
    /// line it is folded under.
    @discardableResult
    public func fold(at line: UInt64? = nil) throws(EngineError) -> DocumentChange {
        try change(.foldAt, AtLine(doc: id, view: view, line: line))
    }

    /// Shows what is folded under `line`; or, if `line` is itself
    /// folded away, shows it. With no line, where each cursor is.
    @discardableResult
    public func unfold(at line: UInt64? = nil) throws(EngineError) -> DocumentChange {
        try change(.foldOpen, AtLine(doc: id, view: view, line: line))
    }

    /// What a click in a line's margin does: shows what is folded
    /// under `line`, or else puts away what `line` starts. Nothing for
    /// a line that starts nothing.
    @discardableResult
    public func toggleFold(at line: UInt64) throws(EngineError) -> DocumentChange {
        try change(.foldToggle, AtLine(doc: id, view: view, line: line))
    }

    /// Folds everything that can be, at every depth.
    @discardableResult
    public func foldAll() throws(EngineError) -> DocumentChange {
        try change(.foldAll, target)
    }

    /// Shows every line.
    @discardableResult
    public func unfoldAll() throws(EngineError) -> DocumentChange {
        try change(.foldNone, target)
    }

    /// The lines this view has something folded under, first to last:
    /// what a session keeps of its folds.
    public func foldedLines() throws(EngineError) -> [UInt64] {
        // A fold is under the line before its first hidden one.
        try refresh().folds.hidden.compactMap { $0.lowerBound > 0 ? $0.lowerBound - 1 : nil }
    }

    /// Folds again what each of `lines` starts, as a session kept them.
    /// The file may have changed since: a line past its end, or with
    /// nothing under it to fold, or already folded away, is passed over.
    public func refold(_ lines: [UInt64]) throws(EngineError) {
        for line in lines.sorted() {
            let state = try refresh()
            guard line + 1 < state.lines, !state.folds.isHidden(line), !state.folds.isHidden(line + 1) else { continue }
            try toggleFold(at: line)
        }
    }

    /// Puts every cursor that is by a bracket just before that
    /// bracket's partner.
    @discardableResult
    public func goToMatchingBracket() throws(EngineError) -> DocumentChange {
        try change(.cursorMatchingBracket, target)
    }

    /// Comments out the lines the cursors are on, or brings them back,
    /// the way the document's language writes a comment.
    @discardableResult
    public func toggleComment() throws(EngineError) -> DocumentChange {
        try change(.editToggleComment, target)
    }

    /// Grows every selection to the next larger thing the language sees
    /// around it.
    @discardableResult
    public func expandSelection() throws(EngineError) -> DocumentChange {
        try change(.selectionExpand, target)
    }

    /// Goes back to what the selections were before the last
    /// `expandSelection`, if they have not been moved since.
    @discardableResult
    public func shrinkSelection() throws(EngineError) -> DocumentChange {
        try change(.selectionShrink, target)
    }
}
