import AppKit
import CDrift
import CoreText
import DriftCore

/// The editor: one view of a document, drawn and edited. A window split
/// into panes has one of these for each pane, all on the same document,
/// each with its own cursors and scroll position.
///
/// The view holds no text. Every frame it asks the engine for the lines on
/// screen, with their carets and selections, and draws them with CoreText.
/// Every key press, input-method call, and mouse event becomes an engine
/// command, and the command's answer says where the caret went.
///
/// Text arrives through NSTextInputClient, so input methods, dead keys,
/// and the system's key bindings (including your own
/// DefaultKeyBinding.dict) work as they do in any Mac text view.
///
/// With `wrapsLines` a line too long for the view is drawn over several
/// rows. The engine knows nothing of rows: they are measured here, with
/// the font, and the caret moves by them.
@MainActor
public final class EditorView: NSView, @preconcurrency NSTextInputClient, NSMenuItemValidation {
    public let document: EditorDocument
    public let pasteboard: NSPasteboard
    /// Whose search this pane draws: what is being looked for in this
    /// scope is picked out, and no other's (the pins are everyone's).
    /// A window gives each of its panes its own.
    public var highlightScope: UInt64 = 0 {
        didSet { if highlightScope != oldValue { needsDisplay = true } }
    }
    public var theme: EditorTheme {
        didSet { themeDidChange() }
    }

    /// Called after anything that changed the document or its cursors.
    public var onChange: ((EditorView) -> Void)?
    /// Called when this view takes the keyboard.
    public var onFocus: ((EditorView) -> Void)?
    /// Called when Escape is pressed with only one cursor. True if
    /// whoever listens used the key.
    public var onEscape: ((EditorView) -> Bool)?
    /// Called after a click with Command held has put the caret where
    /// it was made.
    public var onCommandClick: ((EditorView) -> Void)?
    /// Called after something is typed: a key, or what an input method
    /// made of several. Not for a paste.
    public var onType: ((EditorView, String) -> Void)?
    /// Asked before a key that moves the caret, breaks the line,
    /// indents, or cancels does so, with the command's name
    /// (`moveDown:`): true if whoever listens used the key, as a list
    /// of completions under the caret does.
    public var onAssistKey: ((EditorView, String) -> Bool)?
    /// Asked first about each key pressed in the view: true if whoever
    /// listens used it, as a running task's tab does.
    public var onKey: ((EditorView, NSEvent) -> Bool)?
    /// Called after the text has been scrolled: what is laid over the
    /// text at a line goes with it.
    public var onScroll: ((EditorView) -> Void)?
    /// Called after the text has been scrolled too, for what follows
    /// where the view is from outside it: a Markdown preview of its
    /// file. `onScroll` is taken and given back by what lies over the
    /// text; this stays.
    public var onScrollFollowed: ((EditorView) -> Void)?
    /// Called when the pointer has rested over the text for a moment,
    /// with where in the text it is.
    public var onPointerRest: ((EditorView, TextPosition) -> Void)?
    /// Makes the menu a right click in the text shows, once the caret
    /// is where was clicked. No menu without it.
    public var onMenu: ((EditorView) -> NSMenu?)?
    private var restTimer: Timer?
    /// How long the pointer rests before that is said, in seconds.
    static let restDelay: TimeInterval = 0.6
    /// Styles of their own for stretches of lines, by line number: a
    /// task's output, in the colors the program printed it in. Drawn
    /// over the syntax colors.
    public var lineStyles: ((UInt64) -> [TerminalText.Run]?)? {
        didSet {
            shaped.removeAll()
            wrapped.removeAll()
            needsDisplay = true
        }
    }
    /// Whether the view only shows its text: a preview. It moves,
    /// selects, copies, folds, and scrolls as ever; it takes no typing,
    /// deleting, pasting, or undoing, and draws no caret.
    public var isReadOnly = false {
        didSet { needsDisplay = true }
    }
    /// How far the reading of the document's file has got, from 0 to
    /// 1, while the view shows only the file's first lines; nil
    /// otherwise. While it is set a thin bar along the top says how
    /// far, and the view takes no typing, deleting, pasting, or
    /// undoing, though its caret is drawn and moves.
    public var loadProgress: Double? {
        didSet { if loadProgress != oldValue { needsDisplay = true } }
    }
    /// How thick the bar that says how far a load has got is.
    public static let loadBarHeight: CGFloat = 2

    /// Where the bar that says how far the load has got is drawn: along
    /// the top, from the left, as much of the width as has been read.
    /// Nil when nothing is loading.
    public func loadBarRect() -> CGRect? {
        guard let loadProgress else { return nil }
        let fraction = CGFloat(min(1, max(0, loadProgress)))
        return CGRect(x: 0, y: 0, width: bounds.width * fraction, height: Self.loadBarHeight)
    }

    /// Whether the text is not to be changed from here: a preview, or
    /// a file still being read.
    private var takesNoEdits: Bool { isReadOnly || loadProgress != nil }
    /// Whether to fade this view while it does not have the keyboard, as
    /// Ghostty fades an unfocused split. For one pane among several.
    public var fadesWhenUnfocused = false {
        didSet { if fadesWhenUnfocused != oldValue { needsDisplay = true } }
    }
    /// For benchmarks: called after each draw with how long it took, in
    /// milliseconds.
    public var onDraw: ((Double) -> Void)?
    /// Whether the last draw was of a document still being parsed, so
    /// that the view will draw again by itself when more colors are in.
    public private(set) var isWaitingForColors = false
    /// Draws again shortly, while a document is still being parsed.
    private var colorTimer: Timer?
    /// The font for bold roles and for slanted ones. The font itself
    /// when it has no such face.
    private var boldFont: CTFont
    private var italicFont: CTFont

    /// Whether a line too long for the view goes on over more rows
    /// instead of running off the side. Nothing in the file changes: rows
    /// are only how its lines are shown.
    /// Whether the caret was to be revealed while there was no room
    /// to: it is, once there is.
    private var revealsCaretWhenSized = false

    public var wrapsLines = false {
        didSet { if wrapsLines != oldValue { wrappingDidChange() } }
    }

    /// How wide a row of wrapped text may be: the view, less the line
    /// numbers, the padding, and the scroll bar's strip.
    public var wrapWidth: CGFloat {
        max(0, bounds.width - textOrigin.x - max(padding.x, Self.scrollBarWidth))
    }

    // MARK: Metrics

    private var font: CTFont
    public private(set) var lineHeight: CGFloat = 0
    public private(set) var characterWidth: CGFloat = 0
    private var ascent: CGFloat = 0
    private var padding: CGPoint { theme.padding }

    /// Where the marks at the margin's outer edge end: the bar that
    /// says how a line stands against git, the dot of a step of a flow
    /// path beside it, and a little clear of them.
    private static let marksEnd: CGFloat = 14

    /// Room at the margin's outer edge that the marks there need and
    /// the padding and the space before the numbers do not already
    /// give them. With it the marks have a column of their own however
    /// many figures the line numbers have: without it, in a file of
    /// thousands of lines in a window with little padding, a dot was
    /// drawn over a number's first figure.
    private var marksRoom: CGFloat {
        max(0, Self.marksEnd - padding.x - characterWidth).rounded(.up)
    }

    /// Width of the line-number column, for the current number of lines.
    private var gutterWidth: CGFloat {
        let digits = max(3, String(lines).count)
        return marksRoom + (CGFloat(digits) * characterWidth).rounded(.up) + characterWidth * 2
    }

    /// Where the widest line number starts: the last line's, which has
    /// the most figures.
    var lineNumberLeft: CGFloat {
        let digits = max(3, String(lines).count)
        return textOrigin.x - characterWidth - CGFloat(digits) * characterWidth
    }

    /// Where the first character of the first line is drawn when nothing is
    /// scrolled.
    public var textOrigin: CGPoint {
        CGPoint(x: padding.x + gutterWidth, y: padding.y)
    }

    // MARK: State mirrored from the engine

    /// Where the primary caret is.
    public private(set) var caret = TextPosition(line: 0, column: 0)
    private var selection = DriftCore.TextRange(start: 0, end: 0)
    private(set) var lines: UInt64 = 1
    /// Which lines this view shows: all but the ones it has folded
    /// away. The view scrolls, draws, and takes clicks by rows, counting
    /// only the lines in view; this turns a line into its row and back.
    private var folds = FoldMap.none
    /// How many lines are in view: what there is to scroll through.
    private var shownLines: UInt64 { folds.shown(of: lines) }
    /// Whether the pointer is over the margin, where the fold marks
    /// are: every line that could fold shows its mark while it is.
    var isPointerInMargin = false {
        didSet { if isPointerInMargin != oldValue { needsDisplay = true } }
    }

    /// Where the dots after each folded line were last drawn, by the
    /// line's number: a click on them unfolds it.
    private var dotsFrames: [UInt64: CGRect] = [:]

    /// Text an input method is composing, as a UTF-16 range of the
    /// document, and where it is on its line for drawing.
    private var marked: NSRange?
    private var markedOnLine: (line: UInt64, start: UInt64, end: UInt64)?

    // MARK: Scrolling

    /// How far unwrapped text is scrolled.
    private var scroll = CGPoint.zero
    private var widestLine: CGFloat = 0
    /// Where wrapped text is scrolled to: the line at the top edge and
    /// how many of its rows are above it.
    private var anchor = RowAnchor(line: 0, rows: 0)

    /// How far the text is scrolled, in points. Setting it clamps it to
    /// the text.
    ///
    /// Wrapped text counts every line as one line high however many rows
    /// it takes, so that a position means the same line at any width, and
    /// the same line wrapped or not. Wrapped text has nothing to the
    /// side, and its x is always zero.
    public var scrollOffset: CGPoint {
        get {
            guard wrapsLines else { return scroll }
            return CGPoint(x: 0, y: CGFloat(rowScroll.offset(of: anchor)) * lineHeight)
        }
        set {
            // A place scrolled to is where to be, not the caret.
            revealsCaretWhenSized = false
            if wrapsLines {
                scroll(to: rowScroll.anchor(atOffset: Double(newValue.y / lineHeight)))
                return
            }
            let clamped = CGPoint(x: min(max(0, newValue.x), maxScroll.x), y: min(max(0, newValue.y), maxScroll.y))
            guard clamped != scroll else { return }
            scroll = clamped
            commandHover = nil
            needsDisplay = true
            scrolled()
        }
    }

    private var contentHeight: CGFloat { 2 * padding.y + CGFloat(shownLines) * lineHeight }
    private var visibleTextWidth: CGFloat { max(0, bounds.width - textOrigin.x - padding.x) }

    private var maxScroll: CGPoint {
        CGPoint(x: max(0, widestLine - visibleTextWidth + characterWidth), y: max(0, contentHeight - bounds.height))
    }

    /// Scrolls by a distance on screen, as the wheel does. Wrapped text
    /// moves by that much of its rows, and not sideways.
    public func scroll(by distance: CGPoint) {
        if wrapsLines {
            scroll(to: rowScroll.moved(anchor, by: Double(distance.y / lineHeight)))
        } else {
            scrollOffset = CGPoint(x: scroll.x + distance.x, y: scroll.y + distance.y)
        }
    }

    private func scroll(to place: RowAnchor) {
        guard place != anchor else { return }
        anchor = place
        commandHover = nil
        needsDisplay = true
        scrolled()
    }

    private func scrolled() {
        onScroll?(self)
        onScrollFollowed?(self)
    }

    /// The line at the top edge of the view, counted from zero, and how
    /// much of it is above the edge: 12.5 is halfway down line 12's
    /// rows. Folded lines count, as the file has them.
    public var topLine: Double {
        guard lineHeight > 0 else { return 0 }
        if wrapsLines {
            let line = folds.line(atRow: anchor.line)
            let rows = Double(wrappedLine(line)?.rows.count ?? 1)
            return Double(line) + min(max(0, anchor.rows), rows) / rows
        }
        return max(0, folds.line(atRowOffset: Double((scroll.y - padding.y) / lineHeight)))
    }

    // MARK: Wrapping

    /// Wrapped lines by a hash of their text, for the width in
    /// `wrappedWidth`. A change of width starts over.
    private var wrapped: [UInt64: WrappedLine] = [:]
    /// The same lines in the selection's text color.
    private var wrappedSelected: [UInt64: WrappedLine] = [:]
    private var wrappedWidth: CGFloat = -1
    /// How far across each cursor is aiming to be while it moves up and
    /// down by rows, in the order of the cursors. Any other change
    /// forgets it.
    private var rowGoals: [Double]?

    /// The arithmetic of scrolling wrapped text, over this view's rows.
    private var rowScroll: RowScroll {
        // Over the lines in view: line `row` of those is whichever
        // line of the document is on that row.
        RowScroll(
            lines: shownLines, viewRows: Double(bounds.height / lineHeight), margin: Double(padding.y / lineHeight)
        ) { [unowned self] row in
            self.wrappedLine(self.folds.line(atRow: row))?.rows.count ?? 1
        }
    }

    /// Takes in which lines are folded away now. Whatever line was at
    /// the top edge stays there, with more rows above it or fewer.
    private func setFolds(_ new: FoldMap) {
        guard new != folds else { return }
        if wrapsLines {
            let top = folds.line(atRow: anchor.line)
            let wasHidden = new.isHidden(top)
            folds = new
            // A top line that has itself been folded away gives its
            // place to the line it is folded under.
            anchor = rowScroll.clamped(RowAnchor(line: new.row(of: top), rows: wasHidden ? 0 : anchor.rows))
        } else {
            let top = folds.line(atRowOffset: Double((scroll.y - padding.y) / lineHeight))
            folds = new
            let limit = maxScroll
            scroll.y = min(max(0, padding.y + CGFloat(new.rowOffset(ofLine: top)) * lineHeight), limit.y)
        }
        needsDisplay = true
    }

    /// `position` with its line counted among the lines in view, which
    /// is how `rowGeometry` counts them.
    private func inView(_ position: TextPosition) -> TextPosition {
        TextPosition(line: folds.row(of: position.line), column: position.column)
    }

    /// The other way: a place among the lines in view, as a place in
    /// the document.
    private func inDocument(_ position: TextPosition) -> TextPosition {
        TextPosition(line: folds.line(atRow: position.line), column: position.column)
    }

    private func wrappingDidChange() {
        rowGoals = nil
        if wrapsLines {
            // The same line at the top, and nothing off to the side.
            let top = Double(scroll.y / lineHeight)
            scroll.x = 0
            anchor = rowScroll.anchor(atOffset: top)
        } else {
            scroll = CGPoint(x: 0, y: CGFloat(rowScroll.offset(of: anchor)) * lineHeight)
            wrapped.removeAll()
            wrappedSelected.removeAll()
            forgetRowEstimate()
            // Back inside the unwrapped text.
            let limit = maxScroll
            scroll = CGPoint(x: 0, y: min(max(0, scroll.y), limit.y))
        }
        needsDisplay = true
    }

    private func textAttributes(_ color: NSColor) -> [NSAttributedString.Key: Any] {
        [
            NSAttributedString.Key(kCTFontAttributeName as String): font,
            NSAttributedString.Key(kCTForegroundColorAttributeName as String): color.cgColor,
        ]
    }

    /// `line`, which is line `number`, broken into rows for this view's
    /// width. A line too long to typeset has rows on the grid instead.
    private func wrap(_ line: DriftLine, number: UInt64) -> WrappedLine {
        if line.is_long {
            return gridLine(number, length: Int(clamping: line.length))
        }
        let width = wrapWidth
        if width != wrappedWidth {
            wrapped.removeAll(keepingCapacity: true)
            wrappedSelected.removeAll(keepingCapacity: true)
            wrappedWidth = width
        }
        let key = hash(line)
        if let cached = wrapped[key] { return cached }
        if wrapped.count > Self.cacheLimit { wrapped.removeAll(keepingCapacity: true) }
        let made = WrappedLine(attributed: colored(line), width: width)
        wrapped[key] = made
        return made
    }

    /// `line` in rows again, in the selection's text color. Call after
    /// `wrap`, which settles the width.
    private func wrapSelected(_ line: DriftLine, color: NSColor) -> WrappedLine {
        let bytes = UnsafeBufferPointer(start: line.text, count: Int(line.text_len))
        let key = Self.hash(bytes)
        if let cached = wrappedSelected[key] { return cached }
        if wrappedSelected.count > Self.cacheLimit { wrappedSelected.removeAll(keepingCapacity: true) }
        let made = WrappedLine(
            text: String(decoding: bytes, as: UTF8.self), attributes: textAttributes(color), width: wrappedWidth
        )
        wrappedSelected[key] = made
        return made
    }

    /// The line `number` in rows, fetched from the engine. Nil past the
    /// end. Not for use while a viewport is borrowed: this borrows one.
    private func wrappedLine(_ number: UInt64) -> WrappedLine? {
        document.session.withViewport(view: document.view, scope: highlightScope, firstLine: number, count: 1) { viewport -> WrappedLine? in
            viewport.line_count > 0 ? self.wrap(viewport.lines[0], number: number) : nil
        } ?? nil
    }

    // MARK: The rows of the whole document, for the scroll bar

    /// The engine's estimate of how many rows the document takes at this
    /// view's width, and what it was made for. The view measures only
    /// the lines it shows; the scroll bar needs all of them, roughly.
    private var rowEstimate: RowEstimate?
    private var rowEstimateFor: RowEstimateKey?
    private var rowEstimateTimer: Timer?
    /// When a stale estimate is to be made again: a moment after the
    /// last time it was wanted, so that it waits for typing to pause.
    private var rowEstimateDue = Date.distantPast

    private struct RowEstimateKey: Equatable {
        var revision: UInt64
        var columns: Int
        /// Folded lines take no rows.
        var folds: FoldMap
    }

    /// How long after the text or the width last changed the estimate is
    /// made again. Making it reads the whole text, which for a large
    /// file is long enough to keep off the path of a key press.
    private static let rowEstimateDelay: TimeInterval = 0.15
    /// The most blocks an estimate comes in. A document with no more
    /// lines than this is estimated line by line.
    private static let rowEstimateBlocks: UInt64 = 65536

    /// How many characters a row holds, as the estimate counts.
    private var wrapColumns: Int {
        max(1, Int(wrapWidth / max(characterWidth, 1)))
    }

    /// The estimate to place the scroll thumb by. The first is made on
    /// the spot. One that the text or the width has since moved on from
    /// is still used, being close, and made again a moment later. Nil
    /// when the engine gives none: the document is too large.
    private func estimateForScrollBar() -> RowEstimate? {
        let wanted = RowEstimateKey(revision: document.state?.revision ?? 0, columns: wrapColumns, folds: folds)
        guard rowEstimateFor != wanted else { return rowEstimate }
        guard rowEstimateFor != nil else {
            refreshRowEstimate()
            return rowEstimate
        }
        rowEstimateDue = Date().addingTimeInterval(Self.rowEstimateDelay)
        if rowEstimateTimer == nil { awaitRowEstimate() }
        return rowEstimate
    }

    private func awaitRowEstimate() {
        let wait = max(rowEstimateDue.timeIntervalSinceNow, 0.01)
        rowEstimateTimer = Timer.scheduledTimer(withTimeInterval: wait, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.rowEstimateTimer = nil
                // Wanted again since: not yet.
                if self.rowEstimateDue.timeIntervalSinceNow > 0.005 {
                    self.awaitRowEstimate()
                } else {
                    self.refreshRowEstimate()
                    self.needsDisplay = true
                }
            }
        }
    }

    /// Makes the estimate for the text and the width as they are now.
    func refreshRowEstimate() {
        rowEstimateTimer?.invalidate()
        rowEstimateTimer = nil
        let columns = wrapColumns
        let block = max(1, (lines + Self.rowEstimateBlocks - 1) / Self.rowEstimateBlocks)
        rowEstimate = document.session.rowEstimate(view: document.view, columns: columns, block: Int(block))
        rowEstimateFor = RowEstimateKey(revision: document.state?.revision ?? 0, columns: columns, folds: folds)
    }

    private func forgetRowEstimate() {
        rowEstimateTimer?.invalidate()
        rowEstimateTimer = nil
        rowEstimate = nil
        rowEstimateFor = nil
    }

    /// How many rows are above the top edge when the view is scrolled to
    /// `anchor`, by `estimate`, with the space above the text counted as
    /// rows too: what the scroll bar measures in.
    private func rowsAbove(_ anchor: RowAnchor, in rows: RowScroll, by estimate: RowEstimate) -> Double {
        let place = rows.offset(of: anchor)
        // The view counts the lines in view; the estimate, the lines of
        // the document, with none of its rows in a folded one.
        return place < rows.margin
            ? place : rows.margin + estimate.rows(before: folds.line(atRowOffset: place - rows.margin))
    }

    /// Scrolls to where the thumb's `offset` says, as `scrollThumb`
    /// counts offsets.
    private func scroll(toThumbOffset offset: CGFloat) {
        guard wrapsLines, let estimate = estimateForScrollBar() else {
            scrollOffset.y = offset
            return
        }
        let rows = rowScroll
        let above = Double(offset / lineHeight)
        let place = above < rows.margin
            ? above : rows.margin + folds.rowOffset(ofLine: estimate.line(at: above - rows.margin))
        scroll(to: rows.anchor(atOffset: place))
    }

    /// The row the primary caret is on, in its line.
    private var caretRow: Int {
        wrappedLine(caret.line)?.rows.row(of: Int(clamping: caret.column)) ?? 0
    }

    /// What `RowMotion` asks of a view, answered from this one.
    private struct Rows: RowGeometry {
        let lineCount: UInt64
        let line: (UInt64) -> WrappedLine?

        func rows(of line: UInt64) -> LineRows {
            self.line(line)?.rows ?? LineRows(length: 0)
        }

        func x(of column: Int, on line: UInt64) -> Double {
            Double(self.line(line)?.x(of: column) ?? 0)
        }

        func column(nearest x: Double, on line: UInt64, row: Int) -> Int {
            self.line(line)?.column(nearest: CGFloat(x), row: row) ?? 0
        }

        func leadingBlank(of line: UInt64) -> Int {
            self.line(line)?.leadingBlank ?? 0
        }
    }

    /// The moves that go by rows when the text is wrapped. The paragraph
    /// commands are not here: a paragraph is the whole line.
    private enum RowMove {
        case rows(Int)
        case pages(Int)
        case rowStart
        case rowEnd
    }

    private static let rowMoves: [String: RowMove] = [
        "moveUp": .rows(-1), "moveDown": .rows(1), "pageUp": .pages(-1), "pageDown": .pages(1),
        "moveToBeginningOfLine": .rowStart, "moveToLeftEndOfLine": .rowStart,
        "moveToEndOfLine": .rowEnd, "moveToRightEndOfLine": .rowEnd,
    ]

    /// Moves every cursor by rows: reads where they are, works out where
    /// each goes on this view's rows, and puts them there.
    private func move(_ move: RowMove, extend: Bool) {
        guard let list = try? document.cursors() else { return }
        let geometry = rowGeometry
        let aims = rowGoals?.count == list.cursors.count ? rowGoals : nil
        var goals: [Double] = []
        let moved = list.cursors.enumerated().map { index, cursor -> TextCursor in
            let head: TextPosition
            switch move {
            case let .rows(count):
                let step = RowMotion.vertical(from: inView(cursor.head), by: count, goal: aims?[index], in: geometry)
                goals.append(step.goal)
                head = inDocument(step.position)
            case let .pages(count):
                let page = max(1, Int((bounds.height / lineHeight).rounded(.down)) - 1)
                let step = RowMotion.vertical(
                    from: inView(cursor.head), by: count * page, goal: aims?[index], in: geometry
                )
                goals.append(step.goal)
                head = inDocument(step.position)
            case .rowStart:
                head = inDocument(RowMotion.rowStart(of: inView(cursor.head), in: geometry))
            case .rowEnd:
                head = inDocument(RowMotion.rowEnd(of: inView(cursor.head), in: geometry))
            }
            return TextCursor(anchor: extend ? cursor.anchor : head, head: head)
        }
        guard let change = perform({ try document.setCursors(moved, primary: list.primary) }) else { return }
        // Cursors that met became one, and then nobody knows whose aim is
        // whose.
        rowGoals = goals.count == change.cursors ? goals : nil
    }

    /// What `RowMotion` asks about this view's rows: of the lines in
    /// view, so that moving by rows steps over what is folded. A place
    /// goes in through `inView` and comes back through `inDocument`.
    private var rowGeometry: Rows {
        Rows(lineCount: shownLines) { [unowned self] row in self.wrappedLine(self.folds.line(atRow: row)) }
    }

    /// Adds a caret on the row below the last cursor (`direction` 1) or
    /// above the first (-1), as far across as that cursor is aiming: the
    /// engine's rule for lines, by rows. With no such row, nothing.
    private func addCursor(rows direction: Int) {
        guard let list = try? document.cursors(), !list.cursors.isEmpty else { return }
        let geometry = rowGeometry
        let index = direction < 0 ? 0 : list.cursors.count - 1
        let aims = rowGoals?.count == list.cursors.count ? rowGoals : nil
        guard let step = RowMotion.step(
            from: inView(list.cursors[index].head), by: direction < 0 ? -1 : 1, goal: aims?[index], in: geometry
        ) else { return }
        // Every cursor's aim, with the new one's where the new one goes.
        var goals = aims ?? list.cursors.map {
            geometry.x(of: Int(clamping: $0.head.column), on: folds.row(of: $0.head.line))
        }
        goals.insert(step.goal, at: direction < 0 ? 0 : goals.count)
        let cursors = list.cursors + [TextCursor(at: inDocument(step.position))]
        guard let change = perform({ try document.setCursors(cursors, primary: cursors.count - 1) }) else { return }
        rowGoals = goals.count == change.cursors ? goals : nil
    }

    /// Deletes from every caret to the start (`backward`) or end of the
    /// row it is on. The engine does the deleting, by its own rules; the
    /// view says where each row starts and ends.
    private func deleteToRowEdge(backward: Bool) {
        guard let list = try? document.cursors() else { return }
        let geometry = rowGeometry
        let places = list.cursors.map { cursor -> TextPosition in
            let row = RowMotion.rowColumns(at: inView(cursor.head), in: geometry)
            return TextPosition(
                line: folds.line(atRow: row.line),
                column: UInt64(backward ? row.columns.lowerBound : row.columns.upperBound)
            )
        }
        perform { try document.delete(to: places, backward: backward) }
    }

    // MARK: Drawing state

    /// Shaped lines by a hash of their text, so an edit reshapes only the
    /// lines it touched.
    private var shaped: [UInt64: CTLine] = [:]
    /// The same lines in the selection's text color, for the selected
    /// stretches. Only lines that have had a selection are in here.
    private var shapedSelected: [UInt64: CTLine] = [:]
    private var numbers: [UInt64: CTLine] = [:]
    private static let cacheLimit = 6000
    private var caretOn = true
    private var blink: Timer?

    public init(document: EditorDocument, theme: EditorTheme = .standard, pasteboard: NSPasteboard = .general) {
        self.document = document
        self.theme = theme
        self.pasteboard = pasteboard
        font = theme.font as CTFont
        boldFont = Self.variant(of: theme.font as CTFont, .traitBold)
        italicFont = EditorTheme.slanted(theme.font as CTFont)
        super.init(frame: .zero)
        wantsLayer = true
        // Lines are drawn a little past the bottom edge; without this they
        // show through whatever is below the editor.
        clipsToBounds = true
        themeDidChange()
        if let info = try? document.info() {
            caret = info.caret
            selection = info.selection
            lines = info.lines
        }
        // A view opened on one that has folds starts with them.
        folds = (try? document.refresh())?.folds ?? .none
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    /// `font` with `trait`, or `font` if it has no such face.
    private static func variant(of font: CTFont, _ trait: CTFontSymbolicTraits) -> CTFont {
        CTFontCreateCopyWithSymbolicTraits(font, 0, nil, trait, trait) ?? font
    }

    private func themeDidChange() {
        font = theme.font as CTFont
        boldFont = Self.variant(of: font, .traitBold)
        italicFont = EditorTheme.slanted(font)
        let natural = CTFontGetAscent(font) + CTFontGetDescent(font) + CTFontGetLeading(font)
        lineHeight = (natural * (1 + theme.lineSpacing)).rounded() + theme.lineExtra.rounded()
        ascent = (CTFontGetAscent(font) + (lineHeight - natural) / 2).rounded()
        characterWidth = NSAttributedString(string: "0", attributes: [.font: theme.font]).size().width
        shaped.removeAll()
        shapedSelected.removeAll()
        numbers.removeAll()
        wrapped.removeAll()
        wrappedSelected.removeAll()
        if wrapsLines {
            // A new font means new rows, and new padding a new start.
            anchor = anchor.line == 0 && anchor.rows <= 0 ? rowScroll.start : rowScroll.clamped(anchor)
        }
        needsDisplay = true
    }

    override public var isFlipped: Bool { true }
    override public var acceptsFirstResponder: Bool { true }
    override public var isOpaque: Bool { false }

    // MARK: Running commands

    /// Runs an engine command and takes in its answer. A failure is
    /// reported and otherwise ignored: a refused command must not take the
    /// editor down.
    @discardableResult
    private func perform(_ command: () throws -> DocumentChange) -> DocumentChange? {
        do {
            let change = try command()
            adopt(change)
            return change
        } catch {
            // What the engine says of a refusal can quote what it was
            // sent, which may be text from the document: that part is
            // for standard error only.
            let code = (error as? EngineError)?.code ?? "error"
            DriftLog.problem("editor command failed: \(code)", detail: "\(error)", category: "editor")
            return nil
        }
    }

    /// Takes in what a command answered. With `revealing`, the usual
    /// case, the view scrolls to the caret; a fold made with the mouse
    /// leaves the view where the mouse is.
    private func adopt(_ change: DocumentChange, revealing: Bool = true) {
        defer { notifyAccessibility(change) }
        commandHover = nil
        caret = change.caret
        selection = change.selection
        lines = change.lines
        setFolds(change.folds)
        caretOn = true
        rowGoals = nil
        if revealing { revealCaret() }
        needsDisplay = true
        onChange?(self)
    }

    /// Call after running commands on `document` directly, so the view
    /// catches up with where its caret now is and scrolls to it.
    public func documentDidChangeElsewhere() {
        // Asked fresh, not taken from the last answer: a reload changes
        // the text without answering as an edit does.
        if let state = try? document.refresh() {
            adopt(state)
        }
    }

    /// Call when the text changed through another view of the document
    /// (another pane). The engine has carried this view's cursors along;
    /// this takes in where they are now and redraws. It does not scroll
    /// to the caret, because this is not the pane being used, and it does
    /// not report a change, because this view made none.
    public func documentChangedInAnotherView() {
        let caretTop = wrapsLines ? rowTop(line: caret.line, row: caretRow) ?? -.infinity : top(of: caret.line)
        let caretWasOnScreen = caretTop + lineHeight > 0 && caretTop < bounds.height
        guard let state = try? document.refresh() else { return }
        defer { notifyAccessibility(state) }
        let lineBefore = caret.line
        caret = state.caret
        selection = state.selection
        lines = state.lines
        // Keeps the line at the top where it is, whatever was folded.
        setFolds(state.folds)
        // How many rows the caret's line has moved by, counted the way
        // the view counts now.
        let movedBy = CGFloat(folds.row(of: caret.line)) - CGFloat(folds.row(of: lineBefore))
        rowGoals = nil
        if wrapsLines {
            // The same, in lines: the line at the top moves with the
            // caret's, and its rows stay where they were.
            let line = max(0, Double(anchor.line) + (caretWasOnScreen ? Double(movedBy) : 0))
            anchor = rowScroll.clamped(RowAnchor(line: UInt64(line), rows: anchor.rows))
            needsDisplay = true
            return
        }
        // Lines added or removed above move the text this pane shows.
        // Keep the caret where it is on screen, so the text around it
        // stays put; setting the offset also keeps it inside the text.
        scrollOffset = CGPoint(x: scroll.x, y: scroll.y + (caretWasOnScreen ? movedBy * lineHeight : 0))
        needsDisplay = true
    }

    // MARK: Shaping

    private static func hash(_ bytes: UnsafeBufferPointer<UInt8>) -> UInt64 {
        // FNV-1a.
        var hash: UInt64 = 0xCBF2_9CE4_8422_2325
        for byte in bytes {
            hash = (hash ^ UInt64(byte)) &* 0x0000_0100_0000_01B3
        }
        return hash
    }

    /// A line's text and its colors, as one number: what a shaped line
    /// is kept under. The same text in other colors is another line.
    private func hash(_ line: DriftLine) -> UInt64 {
        var hash = Self.hash(UnsafeBufferPointer(start: line.text, count: Int(line.text_len)))
        for style in UnsafeBufferPointer(start: line.styles, count: Int(line.style_count)) {
            hash = (hash ^ UInt64(style.start)) &* 0x0000_0100_0000_01B3
            hash = (hash ^ UInt64(style.end)) &* 0x0000_0100_0000_01B3
            hash = (hash ^ UInt64(style.role)) &* 0x0000_0100_0000_01B3
        }
        for run in lineStyles?(line.number) ?? [] {
            hash = (hash ^ UInt64(run.start)) &* 0x0000_0100_0000_01B3
            hash = (hash ^ UInt64(run.end)) &* 0x0000_0100_0000_01B3
            hash = (hash ^ UInt64(bitPattern: Int64(run.style.hashValue))) &* 0x0000_0100_0000_01B3
        }
        return hash
    }

    /// Line `number`'s text with the colors and fonts it is drawn in.
    /// Nil past the end.
    func shownLine(_ number: UInt64) -> NSAttributedString? {
        document.session.withViewport(view: document.view, scope: highlightScope, firstLine: number, count: 1) { viewport -> NSAttributedString? in
            viewport.line_count > 0 ? self.colored(viewport.lines[0]) : nil
        } ?? nil
    }

    /// `line`'s text in the theme's font, each stretch of it in its
    /// role's color, then in the styles `lineStyles` gives it. A role
    /// the theme has no color for is plain.
    private func colored(_ line: DriftLine) -> NSAttributedString {
        let text = String(decoding: UnsafeBufferPointer(start: line.text, count: Int(line.text_len)), as: UTF8.self)
        let styles = UnsafeBufferPointer(start: line.styles, count: Int(line.style_count))
        let runs = lineStyles?(line.number) ?? []
        guard (!styles.isEmpty && !theme.syntax.isEmpty) || !runs.isEmpty else {
            return NSAttributedString(string: text, attributes: textAttributes(theme.text))
        }
        let attributed = NSMutableAttributedString(string: text, attributes: textAttributes(theme.text))
        let length = attributed.length
        let colorKey = NSAttributedString.Key(kCTForegroundColorAttributeName as String)
        let fontKey = NSAttributedString.Key(kCTFontAttributeName as String)
        // A theme with no syntax colors leaves every role plain.
        for style in styles where !theme.syntax.isEmpty {
            let start = min(Int(style.start), length)
            let range = NSRange(location: start, length: min(Int(style.end), length) - start)
            guard range.length > 0, let role = SyntaxRole(number: Int(style.role)) else { continue }
            if theme.syntax.indices.contains(role.number) {
                attributed.addAttribute(colorKey, value: theme.syntax[role.number].cgColor, range: range)
            }
            if role.isBold {
                attributed.addAttribute(fontKey, value: boldFont, range: range)
            } else if theme.slanted.contains(role) {
                attributed.addAttribute(fontKey, value: italicFont, range: range)
            }
        }
        addStyles(runs, to: attributed)
        return attributed
    }

    /// Draws stretches of `attributed` in `runs`' styles: a color from
    /// the theme's sixteen, the 256, or exactly; bold; underlined. A
    /// background is not drawn.
    private func addStyles(_ runs: [TerminalText.Run], to attributed: NSMutableAttributedString) {
        let length = attributed.length
        for run in runs {
            let start = min(run.start, length)
            let range = NSRange(location: start, length: min(run.end, length) - start)
            guard range.length > 0 else { continue }
            if let color = run.style.foreground {
                attributed.addAttribute(
                    NSAttributedString.Key(kCTForegroundColorAttributeName as String),
                    value: NSColor(color.rgb(theme.ansi)).cgColor, range: range
                )
            }
            if run.style.bold {
                attributed.addAttribute(NSAttributedString.Key(kCTFontAttributeName as String), value: boldFont, range: range)
            }
            if run.style.underline {
                attributed.addAttribute(
                    NSAttributedString.Key(kCTUnderlineStyleAttributeName as String),
                    value: CTUnderlineStyle.single.rawValue, range: range
                )
            }
        }
    }

    private func shape(_ line: DriftLine) -> CTLine {
        let key = hash(line)
        if let cached = shaped[key] { return cached }
        if shaped.count > Self.cacheLimit { shaped.removeAll(keepingCapacity: true) }
        let shapedLine = CTLineCreateWithAttributedString(colored(line))
        shaped[key] = shapedLine
        widestLine = max(widestLine, CGFloat(CTLineGetTypographicBounds(shapedLine, nil, nil, nil)))
        return shapedLine
    }

    /// `line` shaped in the selection's text color.
    private func shapeSelected(_ line: DriftLine, color: NSColor) -> CTLine {
        let bytes = UnsafeBufferPointer(start: line.text, count: Int(line.text_len))
        let key = Self.hash(bytes)
        if let cached = shapedSelected[key] { return cached }
        if shapedSelected.count > Self.cacheLimit { shapedSelected.removeAll(keepingCapacity: true) }
        let shapedLine = makeLine(bytes, color: color)
        shapedSelected[key] = shapedLine
        return shapedLine
    }

    private func makeLine(_ bytes: UnsafeBufferPointer<UInt8>, color: NSColor) -> CTLine {
        makeLine(String(decoding: bytes, as: UTF8.self), color: color)
    }

    private func makeLine(_ text: String, color: NSColor) -> CTLine {
        CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: textAttributes(color)))
    }

    private func numberLine(_ number: UInt64, current: Bool) -> CTLine {
        let key = number << 1 | (current ? 1 : 0)
        if let cached = numbers[key] { return cached }
        if numbers.count > Self.cacheLimit { numbers.removeAll(keepingCapacity: true) }
        let color = current ? theme.currentLineNumber : theme.lineNumber
        let attributes: [NSAttributedString.Key: Any] = [
            NSAttributedString.Key(kCTFontAttributeName as String): font,
            NSAttributedString.Key(kCTForegroundColorAttributeName as String): color.cgColor,
        ]
        let line = CTLineCreateWithAttributedString(NSAttributedString(string: String(number + 1), attributes: attributes))
        numbers[key] = line
        return line
    }

    // MARK: Long lines

    /// How many columns a slice of a long line holds when the line is
    /// drawn on one row. A screen is a few hundred columns wide, so one
    /// or two slices cover it.
    private static let sliceColumns = 1024

    /// Calls `body` with a stretch of line `number`, `count` columns from
    /// `start`: shaped and on the grid, and as the engine gave it, with
    /// its carets and selections in columns of the slice. Nil if there is
    /// no such line. This may be called while a viewport is being read.
    private func withSlice<Result>(
        of number: UInt64, from start: Int, count: Int, _ body: (GridSlice, DriftLine) -> Result
    ) -> Result? {
        document.session.withLineSlice(
            view: document.view, line: number, start: UInt64(max(start, 0)), count: UInt32(clamping: count)
        ) { record in
            body(GridSlice(start: Int(clamping: record.start), line: shape(record), cell: characterWidth), record)
        }
    }

    /// A long line in rows for this view's width: as many columns to a
    /// row as fit, each row fetched when it is asked about.
    private func gridLine(_ number: UInt64, length: Int) -> WrappedLine {
        // With no room to wrap in, one row, as for any other line.
        let columns = wrapWidth > 0 ? wrapColumns : max(length, 1)
        return WrappedLine(length: length, columns: columns) { [unowned self] row in
            self.withSlice(of: number, from: row * columns, count: columns) { slice, record in
                let bytes = UnsafeBufferPointer(start: record.text, count: Int(record.text_len))
                return (slice, String(decoding: bytes, as: UTF8.self) as NSString)
            }
        }
    }

    /// What an unwrapped line is drawn from: its text shaped as one
    /// line, or for a long line nothing but its length.
    private enum LineShape {
        case whole(CTLine)
        case long(length: Int)
    }

    /// Line `number` as it is drawn unwrapped. Nil past the end.
    private func lineShape(_ number: UInt64) -> LineShape? {
        document.session.withViewport(view: document.view, scope: highlightScope, firstLine: number, count: 1) { viewport -> LineShape? in
            guard viewport.line_count > 0 else { return nil }
            let line = viewport.lines[0]
            guard line.is_long else { return .whole(self.shape(line)) }
            let length = Int(clamping: line.length)
            // Known now, so the view can scroll sideways as far as it goes.
            self.widestLine = max(self.widestLine, CGFloat(length) * self.characterWidth)
            return .long(length: length)
        } ?? nil
    }

    /// How far along its row `column` of unwrapped line `number` is drawn.
    private func lineOffset(of column: UInt64, onLine number: UInt64) -> CGFloat {
        switch lineShape(number) {
        case nil:
            return 0
        case let .whole(shaped):
            return offset(of: column, on: shaped)
        case let .long(length):
            let column = min(Int(clamping: column), length)
            let first = min(column, max(length - 1, 0)) / Self.sliceColumns * Self.sliceColumns
            let onGrid = CGFloat(column) * characterWidth
            return withSlice(of: number, from: first, count: Self.sliceColumns) { slice, _ in
                // Where the next slice starts is that slice's place, on
                // the grid, not the end of this one's text.
                column >= slice.end && column < length ? onGrid : CGFloat(slice.start) * characterWidth + slice.offset(of: column)
            } ?? onGrid
        }
    }

    /// The column of unwrapped line `number` nearest to `x` points along
    /// its row.
    private func lineColumn(at x: CGFloat, onLine number: UInt64) -> UInt64 {
        guard x > 0 else { return 0 }
        switch lineShape(number) {
        case nil:
            return 0
        case let .whole(shaped):
            return UInt64(max(0, CTLineGetStringIndexForPosition(shaped, CGPoint(x: x, y: 0))))
        case let .long(length):
            guard length > 0, characterWidth > 0 else { return 0 }
            let last = (length - 1) / Self.sliceColumns
            let index = min(Int(min(x / (CGFloat(Self.sliceColumns) * characterWidth), CGFloat(last))), last)
            let found = withSlice(of: number, from: index * Self.sliceColumns, count: Self.sliceColumns) { slice, _ in
                slice.column(at: x - CGFloat(slice.start) * characterWidth)
            }
            return UInt64(found ?? 0)
        }
    }

    /// Draws `line` at `point`, narrowed by `scale` when it is a slice
    /// whose text is wider than its cells.
    private func draw(_ line: CTLine, scale: CGFloat = 1, at point: CGPoint, in context: CGContext) {
        guard scale != 1 else {
            context.textPosition = point
            CTLineDraw(line, context)
            return
        }
        context.saveGState()
        context.translateBy(x: point.x, y: 0)
        context.scaleBy(x: scale, y: 1)
        context.textPosition = CGPoint(x: 0, y: point.y)
        CTLineDraw(line, context)
        context.restoreGState()
    }

    /// Draws one slice of a long line at `origin`, with the selections,
    /// composed text, and carets in it. `isLast` is whether the line ends
    /// with this slice: a caret at the end of any other is the next
    /// slice's first, and is drawn with that one.
    private func drawSlice(
        _ slice: GridSlice, _ record: DriftLine, at origin: CGPoint, isLast: Bool, line number: UInt64, focused: Bool,
        in context: CGContext
    ) {
        let baseline = origin.y + ascent
        context.setFillColor(theme.selection.cgColor)
        var selectedRects: [CGRect] = []
        for span in UnsafeBufferPointer(start: record.spans, count: Int(record.span_count)) {
            let start = slice.offset(ofLocal: Int(span.start))
            var end = slice.offset(ofLocal: Int(span.end))
            if span.through_line_end { end += characterWidth * 0.6 }
            let rect = CGRect(x: origin.x + start, y: origin.y, width: end - start, height: lineHeight)
            context.fill(rect)
            selectedRects.append(rect)
        }

        draw(slice.line, scale: slice.scale, at: CGPoint(x: origin.x, y: baseline), in: context)

        if let selectionText = theme.selectionText, !selectedRects.isEmpty {
            let recolored = shapeSelected(record, color: selectionText)
            for rect in selectedRects {
                context.saveGState()
                context.clip(to: rect)
                context.setFillColor(theme.selection.cgColor)
                context.fill(rect)
                draw(recolored, scale: slice.scale, at: CGPoint(x: origin.x, y: baseline), in: context)
                context.restoreGState()
            }
        }

        if let markedOnLine, markedOnLine.line == number {
            let from = max(Int(clamping: markedOnLine.start), slice.start)
            let to = min(Int(clamping: markedOnLine.end), slice.end)
            if from < to {
                let (start, end) = (slice.offset(of: from), slice.offset(of: to))
                context.setFillColor(theme.marked.cgColor)
                context.fill(CGRect(x: origin.x + start, y: origin.y + lineHeight - 2, width: end - start, height: 1))
            }
        }

        if caretOn || !focused {
            for caret in UnsafeBufferPointer(start: record.carets, count: Int(record.caret_count))
                where isLast || Int(caret.column) < slice.units {
                drawCaret(
                    at: UInt64(caret.column), of: record, shaped: slice.line, origin: origin, baseline: baseline,
                    focused: focused, scale: slice.scale, in: context
                )
            }
        }
    }

    /// Draws the part of an unwrapped long line that is in view: the
    /// slices of it that cross the text area, each at its place on the
    /// grid.
    private func drawLongLine(
        _ number: UInt64, length: Int, top lineTop: CGFloat, textArea: CGRect, focused: Bool, in context: CGContext
    ) {
        widestLine = max(widestLine, CGFloat(length) * characterWidth)
        let sliceWidth = CGFloat(Self.sliceColumns) * characterWidth
        guard sliceWidth > 0 else { return }
        let last = max(length - 1, 0) / Self.sliceColumns
        let first = min(Int(scroll.x / sliceWidth), last)
        let final = min(Int((scroll.x + textArea.width) / sliceWidth), last)
        let lineX = textOrigin.x - scroll.x
        context.saveGState()
        context.clip(to: textArea)
        for index in first...max(first, final) {
            withSlice(of: number, from: index * Self.sliceColumns, count: Self.sliceColumns) { slice, record in
                drawSlice(
                    slice, record, at: CGPoint(x: lineX + CGFloat(slice.start) * characterWidth, y: lineTop),
                    isLast: index == last, line: number, focused: focused, in: context
                )
            }
        }
        context.restoreGState()
    }

    /// The x of UTF-16 column `column` on `line`, from where `line` starts.
    /// `line` is a whole line or one row of a wrapped line; a column
    /// outside it is its nearest end.
    private func offset(of column: UInt64, on line: CTLine) -> CGFloat {
        let range = CTLineGetStringRange(line)
        let index = min(max(Int(clamping: column), range.location), range.location + range.length)
        return CTLineGetOffsetForStringIndex(line, index, nil)
    }

    // MARK: Geometry

    /// The first row in view, counting the rows of the lines in view.
    private var firstVisibleRow: UInt64 {
        UInt64(max(0, ((scroll.y - padding.y) / lineHeight).rounded(.down)))
    }

    private var visibleLineCount: Int {
        Int((bounds.height / lineHeight).rounded(.up)) + 1
    }

    /// Where the top of unwrapped line `line` is: on its row among the
    /// lines in view.
    private func top(of line: UInt64) -> CGFloat {
        padding.y + CGFloat(folds.row(of: line)) * lineHeight - scroll.y
    }

    /// Where the top of row `row` of `line` is in a wrapping view, or nil
    /// when it is more than a view away.
    private func rowTop(line: UInt64, row: Int) -> CGFloat? {
        rowScroll.distance(to: folds.row(of: line), row: row, from: anchor).map { CGFloat($0) * lineHeight }
    }

    /// The line and column nearest to a point in the view.
    public func position(at point: NSPoint) -> TextPosition {
        if wrapsLines {
            let found = rowScroll.row(at: Double(point.y / lineHeight), from: anchor)
            let line = folds.line(atRow: found.line)
            let column = wrappedLine(line)?.column(nearest: point.x - textOrigin.x, row: found.row) ?? 0
            return TextPosition(line: line, column: UInt64(column))
        }
        let row = ((point.y + scroll.y - padding.y) / lineHeight).rounded(.down)
        let line = folds.line(atRow: UInt64(min(max(0, row), CGFloat(max(shownLines, 1) - 1))))
        let x = point.x - textOrigin.x + scroll.x
        return TextPosition(line: line, column: lineColumn(at: x, onLine: line))
    }

    /// Where the primary caret is drawn, in view coordinates.
    public func caretRect() -> NSRect {
        rect(at: caret)
    }

    /// Where a caret at `position` would be drawn, in view coordinates:
    /// where something about that place goes.
    public func rect(of position: TextPosition) -> NSRect {
        rect(at: position)
    }

    /// Where a caret at `position` is drawn, in view coordinates.
    private func rect(at position: TextPosition) -> NSRect {
        if wrapsLines {
            let column = Int(clamping: position.column)
            let wrapped = wrappedLine(position.line)
            let x = wrapped?.x(of: column) ?? 0
            // Out of sight is just past the edge it is beyond.
            let y = rowTop(line: position.line, row: wrapped?.rows.row(of: column) ?? 0)
                ?? (folds.row(of: position.line) < anchor.line ? -2 * lineHeight : bounds.height + lineHeight)
            return NSRect(x: textOrigin.x + x, y: y, width: 2, height: lineHeight)
        }
        let x = lineOffset(of: position.column, onLine: position.line)
        return NSRect(x: textOrigin.x + x - scroll.x, y: top(of: position.line), width: 2, height: lineHeight)
    }

    /// Scrolls just far enough that the primary caret is on screen.
    private func revealCaret() {
        guard bounds.height > 0 else {
            revealsCaretWhenSized = true
            return
        }
        if wrapsLines {
            // With no room to wrap in there are no rows to go by: it is
            // revealed once there are.
            guard wrapWidth > 0 else {
                revealsCaretWhenSized = true
                return
            }
            revealsCaretWhenSized = false
            scroll(to: rowScroll.revealing(line: folds.row(of: caret.line), row: caretRow, from: anchor))
            return
        }
        var target = scroll
        let lineTop = padding.y + CGFloat(folds.row(of: caret.line)) * lineHeight
        if lineTop - padding.y < target.y {
            target.y = lineTop - padding.y
        } else if lineTop + lineHeight + padding.y > target.y + bounds.height {
            target.y = lineTop + lineHeight + padding.y - bounds.height
        }
        let x = lineOffset(of: caret.column, onLine: caret.line)
        widestLine = max(widestLine, x)
        let margin = characterWidth * 4
        if x - margin < target.x {
            target.x = max(0, x - margin)
        } else if x + margin > target.x + visibleTextWidth {
            target.x = x + margin - visibleTextWidth
        }
        scrollOffset = target
    }

    override public func setFrameSize(_ newSize: NSSize) {
        // A caret in sight stays in sight: a pane split, or a file
        // opened at a line before the pane had its width.
        let caretInSight = wrapsLines && wrapWidth > 0 && bounds.height > 0 && {
            let caretRect = rect(at: caret)
            return caretRect.minY >= 0 && caretRect.maxY <= bounds.height
        }()
        super.setFrameSize(newSize)
        if wrapsLines {
            // A new width is new rows; the line at the top stays, unless
            // the caret was in sight. A view with no room for text (a
            // pane sliding open from nothing) has no rows to go by, and
            // keeps its place until it has.
            if wrapWidth > 0, bounds.height > 0 {
                anchor = rowScroll.clamped(anchor)
                if caretInSight || revealsCaretWhenSized { revealCaret() }
            }
        } else {
            scrollOffset = scroll
        }
        needsDisplay = true
    }

    // MARK: Drawing

    override public func draw(_: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        let started = onDraw == nil ? 0 : DispatchTime.now().uptimeNanoseconds
        defer {
            onDraw?(Double(DispatchTime.now().uptimeNanoseconds - started) / 1_000_000)
        }
        context.setBlendMode(.copy)
        context.setFillColor(theme.background.cgColor)
        context.fill(bounds)
        context.setBlendMode(.normal)

        let origin = textOrigin
        let textArea = CGRect(x: origin.x, y: 0, width: bounds.width - origin.x, height: bounds.height)
        let focused = window?.firstResponder === self
        let plainCaret = selection.start == selection.end
        // CoreText draws y-up; the view is flipped.
        context.textMatrix = CGAffineTransform(scaleX: 1, y: -1)

        isWaitingForColors = false
        if wrapsLines {
            drawRows(in: context, textArea: textArea, focused: focused, plainCaret: plainCaret)
        } else {
            drawLines(in: context, textArea: textArea, focused: focused, plainCaret: plainCaret)
        }
        // The document is still being parsed: what was drawn may gain
        // colors without the text changing, so look again shortly.
        if isWaitingForColors, colorTimer == nil {
            colorTimer = Timer.scheduledTimer(withTimeInterval: 0.05, repeats: false) { [weak self] _ in
                MainActor.assumeIsolated {
                    self?.colorTimer = nil
                    self?.needsDisplay = true
                }
            }
        }

        drawCommandHover(in: context, textArea: textArea)
        drawScrollBar(in: context)
        if let bar = loadBarRect() {
            context.setFillColor(theme.caret.cgColor)
            context.fill(bar)
        }

        // Ghostty dims an unfocused split by drawing its background color
        // over it, as strong as unfocused-split-opacity leaves room for.
        if fadesWhenUnfocused, !focused, theme.unfocusedOpacity < 1 {
            context.setFillColor(theme.background.withAlphaComponent(1 - theme.unfocusedOpacity).cgColor)
            context.fill(bounds)
        }
    }

    /// Unwrapped: one line to a row, scrolled both ways.
    private func drawLines(in context: CGContext, textArea: CGRect, focused: Bool, plainCaret: Bool) {
        let origin = textOrigin
        dotsFrames.removeAll(keepingCapacity: true)
        // From the line on the first row in view: the engine hands over
        // the lines in view from there, leaving out what is folded.
        let first = folds.line(atRow: firstVisibleRow)
        _ = document.session.withViewport(view: document.view, scope: highlightScope, firstLine: first, count: UInt32(visibleLineCount)) { viewport in
            if viewport.pending { isWaitingForColors = true }
            for index in 0..<Int(viewport.line_count) {
                let line = viewport.lines[index]
                let number = line.number
                let lineTop = top(of: number)
                let baseline = lineTop + ascent
                let isCurrent = number == viewport.primary_line

                if isCurrent, plainCaret {
                    context.setFillColor(theme.currentLine.cgColor)
                    context.fill(CGRect(x: 0, y: lineTop, width: bounds.width, height: lineHeight))
                }
                drawFlowLine(number, top: lineTop, height: lineHeight, in: context)

                let label = numberLine(number, current: isCurrent)
                let labelWidth = CGFloat(CTLineGetTypographicBounds(label, nil, nil, nil))
                context.textPosition = CGPoint(x: origin.x - characterWidth - labelWidth, y: baseline)
                CTLineDraw(label, context)
                drawFoldMark(line.fold, top: lineTop, in: context)
                drawChangeMark(line.change, top: lineTop, height: lineHeight, in: context)
                drawFlowMark(number, top: lineTop, in: context)
                drawFeatureMark(number, top: lineTop, in: context)

                if line.is_long {
                    drawLongLine(
                        number, length: Int(clamping: line.length), top: lineTop, textArea: textArea, focused: focused,
                        in: context
                    )
                    continue
                }
                let shapedLine = shape(line)
                context.saveGState()
                context.clip(to: textArea)
                let lineX = origin.x - scroll.x

                context.setFillColor(theme.selection.cgColor)
                var selectedRects: [CGRect] = []
                for span in UnsafeBufferPointer(start: line.spans, count: Int(line.span_count)) {
                    let start = offset(of: UInt64(span.start), on: shapedLine)
                    var end = offset(of: UInt64(span.end), on: shapedLine)
                    // A selected line break shows as a little extra width.
                    if span.through_line_end { end += characterWidth * 0.6 }
                    let rect = CGRect(x: lineX + start, y: lineTop, width: end - start, height: lineHeight)
                    context.fill(rect)
                    selectedRects.append(rect)
                }

                // What a find is kept to first: it lies under the rest.
                let marks = UnsafeBufferPointer(start: line.marks, count: Int(line.mark_count))
                for kept in [true, false] {
                    for mark in marks where (Int32(mark.kind) == DRIFT_MARK_KEPT) == kept {
                        let start = offset(of: UInt64(mark.start), on: shapedLine)
                        let end = offset(of: UInt64(mark.end), on: shapedLine)
                        draw(mark, in: CGRect(x: lineX + start, y: lineTop, width: end - start, height: lineHeight), context)
                    }
                }

                for (span, columns) in flowSpans(on: number, length: line.length) {
                    let start = offset(of: columns.lowerBound, on: shapedLine)
                    let end = offset(of: columns.upperBound, on: shapedLine)
                    drawFlowSpan(span, in: CGRect(x: lineX + start, y: lineTop, width: end - start, height: lineHeight), context)
                }

                context.textPosition = CGPoint(x: lineX, y: baseline)
                CTLineDraw(shapedLine, context)

                // Selected text again, in the selection's own text color,
                // clipped to the selection. The first pass is covered: the
                // selection's background is drawn over where it will be.
                if let selectionText = theme.selectionText, !selectedRects.isEmpty {
                    let recolored = shapeSelected(line, color: selectionText)
                    for rect in selectedRects {
                        context.saveGState()
                        context.clip(to: rect)
                        context.setFillColor(theme.selection.cgColor)
                        context.fill(rect)
                        context.textPosition = CGPoint(x: lineX, y: baseline)
                        CTLineDraw(recolored, context)
                        context.restoreGState()
                    }
                }

                if let markedOnLine, markedOnLine.line == number {
                    let start = offset(of: markedOnLine.start, on: shapedLine)
                    let end = offset(of: markedOnLine.end, on: shapedLine)
                    context.setFillColor(theme.marked.cgColor)
                    context.fill(CGRect(x: lineX + start, y: lineTop + lineHeight - 2, width: end - start, height: 1))
                }

                if caretOn || !focused {
                    for caret in UnsafeBufferPointer(start: line.carets, count: Int(line.caret_count)) {
                        drawCaret(
                            at: UInt64(caret.column), of: line, shaped: shapedLine,
                            origin: CGPoint(x: lineX, y: lineTop), baseline: baseline, focused: focused, in: context
                        )
                    }
                }
                if Int32(line.fold) == DRIFT_FOLD_FOLDED {
                    let end = lineX + CGFloat(CTLineGetTypographicBounds(shapedLine, nil, nil, nil))
                    drawFoldDots(after: end, top: lineTop, line: number, in: context)
                }
                context.restoreGState()
            }
        }
    }

    /// Wrapped: each line over as many rows as it needs, from the line at
    /// the top edge down. A line has one number, beside its first row,
    /// and the caret's line is lit across all of its rows.
    private func drawRows(in context: CGContext, textArea: CGRect, focused: Bool, plainCaret: Bool) {
        let origin = textOrigin
        dotsFrames.removeAll(keepingCapacity: true)
        var top = CGFloat(-anchor.rows) * lineHeight
        // Every line takes at least a row, so this many lines fill the
        // view. The anchor counts the lines in view; the engine is asked
        // from the line that is, and leaves out what is folded.
        let first = folds.line(atRow: anchor.line)
        _ = document.session.withViewport(view: document.view, scope: highlightScope, firstLine: first, count: UInt32(visibleLineCount)) { viewport in
            if viewport.pending { isWaitingForColors = true }
            for index in 0..<Int(viewport.line_count) {
                guard top < bounds.height else { break }
                let line = viewport.lines[index]
                let number = line.number
                let layout = wrap(line, number: number)
                let rows = layout.rows.count
                let lineTop = top
                top += CGFloat(rows) * lineHeight
                guard top > 0 else { continue }
                let isCurrent = number == viewport.primary_line

                if isCurrent, plainCaret {
                    context.setFillColor(theme.currentLine.cgColor)
                    context.fill(CGRect(x: 0, y: lineTop, width: bounds.width, height: CGFloat(rows) * lineHeight))
                }
                drawFlowLine(number, top: lineTop, height: CGFloat(rows) * lineHeight, in: context)

                let label = numberLine(number, current: isCurrent)
                let labelWidth = CGFloat(CTLineGetTypographicBounds(label, nil, nil, nil))
                context.textPosition = CGPoint(x: origin.x - characterWidth - labelWidth, y: lineTop + ascent)
                CTLineDraw(label, context)
                drawFoldMark(line.fold, top: lineTop, in: context)
                drawChangeMark(line.change, top: lineTop, height: CGFloat(rows) * lineHeight, in: context)
                drawFlowMark(number, top: lineTop, in: context)
                drawFeatureMark(number, top: lineTop, in: context)

                let spans = UnsafeBufferPointer(start: line.spans, count: Int(line.span_count))
                let carets = UnsafeBufferPointer(start: line.carets, count: Int(line.caret_count))
                let marks = UnsafeBufferPointer(start: line.marks, count: Int(line.mark_count))
                context.saveGState()
                context.clip(to: textArea)
                // Only the rows in view: a long line can have thousands.
                let firstRow = max(0, Int((-lineTop / lineHeight).rounded(.down)))
                let lastRow = min(rows - 1, Int(((bounds.height - lineTop) / lineHeight).rounded(.down)))
                for row in stride(from: firstRow, through: lastRow, by: 1) {
                    let rowTop = lineTop + CGFloat(row) * lineHeight
                    if line.is_long {
                        let columns = layout.rows.columns(of: row)
                        withSlice(of: number, from: columns.lowerBound, count: max(columns.count, 1)) { slice, record in
                            drawSlice(
                                slice, record, at: CGPoint(x: origin.x, y: rowTop), isLast: row == rows - 1,
                                line: number, focused: focused, in: context
                            )
                        }
                        continue
                    }
                    let baseline = rowTop + ascent
                    let columns = layout.rows.columns(of: row)
                    let isLastRow = row == rows - 1
                    let shapedRow = layout.lines[row]
                    let rowX = origin.x + layout.left(of: row)

                    context.setFillColor(theme.selection.cgColor)
                    var selectedRects: [CGRect] = []
                    for span in spans {
                        // The part of the selection on this row.
                        let from = max(Int(span.start), columns.lowerBound)
                        let to = min(Int(span.end), columns.upperBound)
                        // A selected line break shows as a little extra
                        // width, after the line's last row.
                        let breakToo = isLastRow && span.through_line_end
                        guard from < to || (breakToo && from == to) else { continue }
                        let start = layout.x(of: from, row: row)
                        var end = layout.x(of: to, row: row)
                        if breakToo { end += characterWidth * 0.6 }
                        let rect = CGRect(x: origin.x + start, y: rowTop, width: end - start, height: lineHeight)
                        context.fill(rect)
                        selectedRects.append(rect)
                    }

                    // What a find is kept to first, under the rest.
                    let layered = marks.filter { Int32($0.kind) == DRIFT_MARK_KEPT }
                        + marks.filter { Int32($0.kind) != DRIFT_MARK_KEPT }
                    for mark in layered {
                        // The part of the mark on this row.
                        let from = max(Int(mark.start), columns.lowerBound)
                        let to = min(Int(mark.end), columns.upperBound)
                        guard from < to else { continue }
                        let start = layout.x(of: from, row: row)
                        let end = layout.x(of: to, row: row)
                        draw(mark, in: CGRect(x: origin.x + start, y: rowTop, width: end - start, height: lineHeight), context)
                    }
                    for (span, spanned) in flowSpans(on: number, length: line.length) {
                        // The part of the step's text on this row.
                        let from = max(Int(clamping: spanned.lowerBound), columns.lowerBound)
                        let to = min(Int(clamping: spanned.upperBound), columns.upperBound)
                        guard from < to else { continue }
                        let start = layout.x(of: from, row: row)
                        let end = layout.x(of: to, row: row)
                        drawFlowSpan(span, in: CGRect(x: origin.x + start, y: rowTop, width: end - start, height: lineHeight), context)
                    }

                    context.textPosition = CGPoint(x: rowX, y: baseline)
                    CTLineDraw(shapedRow, context)

                    if let selectionText = theme.selectionText, !selectedRects.isEmpty {
                        let recolored = wrapSelected(line, color: selectionText)
                        if row < recolored.lines.count {
                            for rect in selectedRects {
                                context.saveGState()
                                context.clip(to: rect)
                                context.setFillColor(theme.selection.cgColor)
                                context.fill(rect)
                                context.textPosition = CGPoint(x: rowX, y: baseline)
                                CTLineDraw(recolored.lines[row], context)
                                context.restoreGState()
                            }
                        }
                    }

                    if let markedOnLine, markedOnLine.line == number {
                        let from = max(Int(clamping: markedOnLine.start), columns.lowerBound)
                        let to = min(Int(clamping: markedOnLine.end), columns.upperBound)
                        if from < to {
                            let start = layout.x(of: from, row: row)
                            let end = layout.x(of: to, row: row)
                            context.setFillColor(theme.marked.cgColor)
                            context.fill(CGRect(x: origin.x + start, y: rowTop + lineHeight - 2, width: end - start, height: 1))
                        }
                    }

                    if caretOn || !focused {
                        for caret in carets where layout.rows.row(of: Int(caret.column)) == row {
                            drawCaret(
                                at: UInt64(caret.column), of: line, shaped: shapedRow,
                                origin: CGPoint(x: rowX, y: rowTop), baseline: baseline, focused: focused, in: context
                            )
                        }
                    }
                    if isLastRow, Int32(line.fold) == DRIFT_FOLD_FOLDED {
                        let end = rowX + CGFloat(CTLineGetTypographicBounds(shapedRow, nil, nil, nil))
                        drawFoldDots(after: end, top: rowTop, line: number, in: context)
                    }
                }
                context.restoreGState()
            }
        }
    }

    // MARK: Folds

    /// Where the fold mark of the line on row `row` is, counting the
    /// lines in view from 0: in the margin, between the line's number
    /// and its text, beside its first row.
    func foldMarkFrame(row: Int) -> CGRect {
        let line = folds.line(atRow: UInt64(max(0, row)))
        let y = wrapsLines ? rowTop(line: line, row: 0) ?? -lineHeight : top(of: line)
        return CGRect(x: textOrigin.x - characterWidth, y: y, width: characterWidth, height: lineHeight)
    }

    /// Where the dots after the folded line on row `row` were last
    /// drawn. Nil if nothing is folded under that line.
    func foldDotsFrame(row: Int) -> CGRect? {
        let line = folds.line(atRow: UInt64(max(0, row)))
        return isFolded(line) ? dotsFrames[line] : nil
    }

    /// Whether this view has something folded under `line`.
    private func isFolded(_ line: UInt64) -> Bool {
        folds.hidden.contains { $0.lowerBound == line + 1 }
    }

    /// The lines that are steps of the flow path that is open, and
    /// what each is: marked in the margin. By line, counted from 0.
    public var flowMarks: [UInt64: Flow.StepKind] = [:] {
        didSet { if flowMarks != oldValue { needsDisplay = true } }
    }

    /// Which of `flowMarks` is the line of the step the flow list is
    /// on: drawn more strongly than the rest. Nil if none in this file.
    public var flowSelectedLine: UInt64? {
        didSet { if flowSelectedLine != oldValue { needsDisplay = true } }
    }

    /// The text of each step of the flow path that is open that is in
    /// this file: boxed in the color of what it is, the step the flow
    /// list is on filled, so that walking a path that stays on one line
    /// is seen to move along it. Drawn in this order.
    public var flowSpans: [FlowMarks.Span] = [] {
        didSet { if flowSpans != oldValue { needsDisplay = true } }
    }

    /// How strongly a step's text is boxed: the fill and the edge of the
    /// step the flow list is on, and the edge of any other.
    static let flowSpanStrength: (fill: CGFloat, edge: CGFloat, other: CGFloat) = (0.5, 1, 0.6)

    /// The spans of `flowSpans` on line `line`, `length` UTF-16 units
    /// long, and the columns of each: what no longer fits the line is
    /// left out.
    private func flowSpans(on line: UInt64, length: UInt64) -> [(span: FlowMarks.Span, columns: Range<UInt64>)] {
        guard !flowSpans.isEmpty, flowMarks[line] != nil else { return [] }
        return flowSpans.compactMap { span in
            guard span.line == line, let columns = span.columns(on: length) else { return nil }
            return (span, columns)
        }
    }

    /// Boxes the text of a step, `rect` across it: filled if it is the
    /// step the flow list is on, edged if it is another.
    private func drawFlowSpan(_ span: FlowMarks.Span, in rect: CGRect, _ context: CGContext) {
        let color = FlowListView.color(for: span.kind, in: theme)
        let box = rect.insetBy(dx: -1, dy: 0.5)
        let path = CGPath(roundedRect: box, cornerWidth: 3, cornerHeight: 3, transform: nil)
        if span.selected {
            context.setFillColor(color.withAlphaComponent(Self.flowSpanStrength.fill).cgColor)
            context.addPath(path)
            context.fillPath()
        }
        context.setStrokeColor(color.withAlphaComponent(span.selected ? Self.flowSpanStrength.edge : Self.flowSpanStrength.other).cgColor)
        context.setLineWidth(span.selected ? 1.5 : 1)
        context.addPath(CGPath(roundedRect: box.insetBy(dx: 0.5, dy: 0.5), cornerWidth: 3, cornerHeight: 3, transform: nil))
        context.strokePath()
    }

    /// The lines features have marked (`marks.set`), and what each
    /// mark is: a dot in the margin, with a note for the pointer. By
    /// line, counted from 0.
    public var featureMarks: [UInt64: FeatureMark] = [:] {
        didSet { if featureMarks != oldValue { needsDisplay = true } }
    }

    /// The revision of the document's marks that `featureMarks` is, as
    /// the engine numbers them. Nil when it has not been asked.
    var featureMarksRevision: UInt64?

    /// Draws a feature's mark of a line, where a flow's step is marked:
    /// a line that is a step of the open path shows that and not this.
    private func drawFeatureMark(_ line: UInt64, top lineTop: CGFloat, in context: CGContext) {
        guard let mark = featureMarks[line], flowMarks[line] == nil else { return }
        context.setFillColor(mark.drawn.cgColor)
        context.fillEllipse(in: flowMarkFrame(top: lineTop))
    }

    /// What features' marks say of the line at `point`, if the point
    /// is in the margin and the line is marked.
    func markNote(at point: NSPoint) -> String? {
        guard point.x < textOrigin.x, bounds.contains(point), let mark = featureMarks[position(at: point).line] else { return nil }
        return mark.note.isEmpty ? nil : mark.note
    }

    /// Where a line's flow mark is drawn: a dot in the margin, inside
    /// the bar that says how the line stands against git and outside
    /// the line's number, in room that is its own (`marksRoom`), on
    /// the line's first row.
    func flowMarkFrame(top lineTop: CGFloat) -> CGRect {
        let side = min(6, (lineHeight * 0.42).rounded())
        return CGRect(x: 6, y: lineTop + ((lineHeight - side) / 2).rounded(), width: side, height: side)
    }

    /// Draws the mark of a line that is a step of the flow path that
    /// is open: a dot in the color of what the step is.
    private func drawFlowMark(_ line: UInt64, top lineTop: CGFloat, in context: CGContext) {
        guard let kind = flowMarks[line] else { return }
        context.setFillColor(FlowListView.color(for: kind, in: theme).cgColor)
        context.fillEllipse(in: flowMarkFrame(top: lineTop))
    }

    /// How strongly a step's line is tinted, across: the line of the
    /// step the flow list is on, and any other.
    static let flowLineTint: (selected: CGFloat, other: CGFloat) = (0.28, 0.1)

    /// Tints the whole of a line that is a step of the flow path that
    /// is open, in the color of what the step is: the step the list is
    /// on more strongly, so that it stands out from the rest of the
    /// path.
    private func drawFlowLine(_ line: UInt64, top lineTop: CGFloat, height: CGFloat, in context: CGContext) {
        guard let kind = flowMarks[line] else { return }
        let strength = line == flowSelectedLine ? Self.flowLineTint.selected : Self.flowLineTint.other
        context.setFillColor(FlowListView.color(for: kind, in: theme).withAlphaComponent(strength).cgColor)
        context.fill(CGRect(x: 0, y: lineTop, width: bounds.width, height: height))
    }

    /// Draws, at the margin's outer edge, how a line stands against
    /// what git's index holds: a bar down the side of a new or changed
    /// line, as tall as the line is drawn, and a short stroke across
    /// the top of a line that lines are gone from above.
    private func drawChangeMark(_ change: UInt8, top lineTop: CGFloat, height: CGFloat, in context: CGContext) {
        let kind = Int32(change)
        guard kind != DRIFT_CHANGE_NONE, theme.changeMarks.count >= 3 else { return }
        if kind == DRIFT_CHANGE_REMOVED {
            context.setFillColor(theme.changeMarks[2].cgColor)
            context.fill(CGRect(x: 1.5, y: lineTop, width: 7, height: 2))
        } else {
            context.setFillColor(theme.changeMarks[kind == DRIFT_CHANGE_ADDED ? 0 : 1].cgColor)
            context.fill(CGRect(x: 1.5, y: lineTop, width: 2.5, height: height))
        }
    }

    /// Draws a line's mark in the margin: an arrow across for a line
    /// with something folded under it, always; and one down for a line
    /// that could be folded, while the pointer is in the margin.
    private func drawFoldMark(_ fold: UInt8, top lineTop: CGFloat, in context: CGContext) {
        let folded = Int32(fold) == DRIFT_FOLD_FOLDED
        guard folded || (Int32(fold) == DRIFT_FOLD_CAN && isPointerInMargin) else { return }
        let center = CGPoint(x: textOrigin.x - characterWidth / 2, y: lineTop + lineHeight / 2)
        let reach = min(3.5, characterWidth * 0.42)
        let mark = CGMutablePath()
        if folded {
            mark.move(to: CGPoint(x: center.x - reach * 0.55, y: center.y - reach))
            mark.addLine(to: CGPoint(x: center.x + reach * 0.55, y: center.y))
            mark.addLine(to: CGPoint(x: center.x - reach * 0.55, y: center.y + reach))
        } else {
            mark.move(to: CGPoint(x: center.x - reach, y: center.y - reach * 0.55))
            mark.addLine(to: CGPoint(x: center.x, y: center.y + reach * 0.55))
            mark.addLine(to: CGPoint(x: center.x + reach, y: center.y - reach * 0.55))
        }
        context.saveGState()
        context.setStrokeColor(theme.text.withAlphaComponent(folded ? 0.8 : 0.5).cgColor)
        context.setLineWidth(1.3)
        context.setLineCap(.round)
        context.setLineJoin(.round)
        context.addPath(mark)
        context.strokePath()
        context.restoreGState()
    }

    /// Draws the dots that stand for what is folded under `line`, after
    /// the end of its text at `end`, and remembers where: a click on
    /// them unfolds it.
    private func drawFoldDots(after end: CGFloat, top rowTop: CGFloat, line: UInt64, in context: CGContext) {
        let box = CGRect(
            x: end + characterWidth * 0.75, y: rowTop + lineHeight * 0.2, width: characterWidth * 2.6,
            height: lineHeight * 0.6
        )
        dotsFrames[line] = box
        context.setFillColor(theme.text.withAlphaComponent(0.14).cgColor)
        context.addPath(CGPath(roundedRect: box, cornerWidth: 3, cornerHeight: 3, transform: nil))
        context.fillPath()
        context.setFillColor(theme.text.withAlphaComponent(0.75).cgColor)
        let size = max(1.6, characterWidth * 0.2)
        for index in -1...1 {
            let x = box.midX + CGFloat(index) * characterWidth * 0.6
            context.fillEllipse(in: CGRect(x: x - size / 2, y: box.midY - size / 2, width: size, height: size))
        }
    }

    /// What a click at `point` does to a fold, if it is on a fold's
    /// dots or on the mark of a line that folds. False if it is an
    /// ordinary click.
    private func foldClick(at point: NSPoint) -> Bool {
        if let (line, _) = dotsFrames.first(where: { $0.value.insetBy(dx: -2, dy: -2).contains(point) }), isFolded(line) {
            toggleFold(at: line)
            return true
        }
        guard point.x >= textOrigin.x - characterWidth * 1.5, point.x < textOrigin.x else { return false }
        let line = position(at: point).line
        let state = document.session.withViewport(view: document.view, scope: highlightScope, firstLine: line, count: 1) { viewport -> UInt8 in
            viewport.line_count > 0 && viewport.lines[0].number == line ? viewport.lines[0].fold : 0
        } ?? 0
        guard Int32(state) != DRIFT_FOLD_NONE else { return false }
        toggleFold(at: line)
        return true
    }

    /// Folds what `line` starts, or unfolds it, and stays where it is:
    /// the mouse is where the person is looking, wherever the caret is.
    private func toggleFold(at line: UInt64) {
        do {
            adopt(try document.toggleFold(at: line), revealing: false)
        } catch {
            DriftLog.problem("editor command failed: \(error.code)", detail: "\(error)", category: "editor")
        }
    }

    /// Puts away what each cursor is in, under the line it starts on.
    @objc public func fold(_: Any?) {
        perform { try document.fold() }
    }

    /// Shows what is folded under each cursor's line.
    @objc public func unfold(_: Any?) {
        perform { try document.unfold() }
    }

    /// Folds everything that can be.
    @objc public func foldAll(_: Any?) {
        perform { try document.foldAll() }
    }

    /// Shows every line.
    @objc public func unfoldAll(_: Any?) {
        perform { try document.unfoldAll() }
    }

    /// Picks out a bracket: a rounded box behind the cell it is in.
    private func drawBracketMark(_ cell: CGRect, in context: CGContext) {
        let box = cell.insetBy(dx: 0, dy: 1)
        context.setFillColor(theme.bracketMark.cgColor)
        context.addPath(CGPath(roundedRect: box, cornerWidth: 2, cornerHeight: 2, transform: nil))
        context.fillPath()
    }

    /// Draws what a language server found wrong as a line under the
    /// text in `cells`: wavy for an error or a warning, dotted for what
    /// is less than that, in the theme's color for how bad it is
    /// (`rank`: 0 for an error, up to 3 for a hint).
    private func drawProblemMark(_ rank: Int, under cells: CGRect, in context: CGContext) {
        guard theme.problemMarks.indices.contains(rank), cells.width > 0 else { return }
        context.saveGState()
        defer { context.restoreGState() }
        context.setStrokeColor(theme.problemMarks[rank].cgColor)
        context.setLineWidth(1)
        // The view is flipped: the bottom of the line is its largest y.
        let base = cells.maxY - 2
        let path = CGMutablePath()
        if rank < 2 {
            // Up and down, two points to a stroke.
            let (step, rise): (CGFloat, CGFloat) = (2, 1.5)
            var x = cells.minX
            var up = false
            path.move(to: CGPoint(x: x, y: base + rise))
            while x < cells.maxX {
                x = min(x + step, cells.maxX)
                path.addLine(to: CGPoint(x: x, y: up ? base + rise : base - rise))
                up.toggle()
            }
        } else {
            context.setLineDash(phase: 0, lengths: [1.5, 2])
            path.move(to: CGPoint(x: cells.minX, y: base))
            path.addLine(to: CGPoint(x: cells.maxX, y: base))
        }
        context.addPath(path)
        context.strokePath()
    }

    /// Draws one mark behind the text it is on, which is in `cells`: a
    /// bracket and its partner in a box, what is being looked for and
    /// what is pinned each on a color of its own.
    private func draw(_ mark: DriftMark, in cells: CGRect, _ context: CGContext) {
        let kind = Int32(mark.kind)
        if kind == DRIFT_MARK_BRACKET {
            drawBracketMark(cells, in: context)
            return
        }
        if kind == DRIFT_MARK_KEPT {
            // What a find is kept to: shaded the whole height of its
            // line, so that lines of it one under another are one block.
            context.setFillColor(theme.keptMark.cgColor)
            context.fill(cells)
            return
        }
        if kind >= DRIFT_MARK_ERROR {
            drawProblemMark(Int(kind - DRIFT_MARK_ERROR), under: cells, in: context)
            return
        }
        let color: NSColor
        if kind == DRIFT_MARK_FOUND {
            color = theme.foundMark
        } else if kind > DRIFT_MARK_FOUND, !theme.pinMarks.isEmpty {
            // The pins after the first, each the next color, and round
            // again past the last.
            color = theme.pinMarks[Int(kind - DRIFT_MARK_FOUND - 1) % theme.pinMarks.count]
        } else {
            return
        }
        context.setFillColor(color.cgColor)
        context.addPath(CGPath(roundedRect: cells.insetBy(dx: 0, dy: 1), cornerWidth: 2, cornerHeight: 2, transform: nil))
        context.fillPath()
    }

    /// The character a block or underline cursor at `column` sits on:
    /// where it starts on the line, how wide it is, and its text. At the
    /// end of a line it is one character wide and has no text.
    private func cell(
        at column: UInt64, of line: DriftLine, shaped: CTLine, scale: CGFloat
    ) -> (x: CGFloat, width: CGFloat, text: String?) {
        let start = offset(of: column, on: shaped) * scale
        let text = String(decoding: UnsafeBufferPointer(start: line.text, count: Int(line.text_len)), as: UTF8.self) as NSString
        let index = Int(clamping: column)
        guard index < text.length else { return (start, characterWidth, nil) }
        let range = text.rangeOfComposedCharacterSequence(at: index)
        let width = offset(of: UInt64(range.upperBound), on: shaped) * scale - start
        // Nothing to stand on (a zero-width mark): one character's worth.
        return (start, width > 0.5 ? width : characterWidth, text.substring(with: range))
    }

    /// Draws one cursor in the theme's style. `origin` is where the line
    /// starts. Without the keyboard a block is drawn hollow, as Ghostty
    /// draws it, and the other shapes are drawn fainter. `scale` is how
    /// much the line is narrowed, when it is a slice of a long one.
    private func drawCaret(
        at column: UInt64, of line: DriftLine, shaped: CTLine, origin: CGPoint, baseline: CGFloat, focused: Bool,
        scale: CGFloat = 1, in context: CGContext
    ) {
        // What only shows has nowhere to type.
        guard !isReadOnly else { return }
        let faint = theme.caret.withAlphaComponent(focused ? 1 : 0.5).cgColor
        switch theme.cursorStyle {
        case .bar:
            context.setFillColor(faint)
            let x = offset(of: column, on: shaped) * scale
            context.fill(CGRect(x: origin.x + x, y: origin.y, width: 2, height: lineHeight))

        case .underline:
            context.setFillColor(faint)
            let cell = cell(at: column, of: line, shaped: shaped, scale: scale)
            context.fill(CGRect(x: origin.x + cell.x, y: origin.y + lineHeight - 2, width: cell.width, height: 2))

        case .block where focused:
            let cell = cell(at: column, of: line, shaped: shaped, scale: scale)
            let rect = CGRect(x: origin.x + cell.x, y: origin.y, width: cell.width, height: lineHeight)
            context.setFillColor(theme.caret.cgColor)
            context.fill(rect)
            // The character under the block again, in the background's
            // color, so it stays readable whatever the cursor's color.
            if let text = cell.text {
                context.saveGState()
                context.clip(to: rect)
                context.textPosition = CGPoint(x: rect.minX, y: baseline)
                CTLineDraw(makeLine(text, color: theme.background.withAlphaComponent(1)), context)
                context.restoreGState()
            }

        case .block, .blockHollow:
            let cell = cell(at: column, of: line, shaped: shaped, scale: scale)
            let rect = CGRect(x: origin.x + cell.x, y: origin.y, width: cell.width, height: lineHeight)
            context.setFillColor(theme.caret.cgColor)
            // Four edges, one point thick, inside the cell.
            context.fill(CGRect(x: rect.minX, y: rect.minY, width: rect.width, height: 1))
            context.fill(CGRect(x: rect.minX, y: rect.maxY - 1, width: rect.width, height: 1))
            context.fill(CGRect(x: rect.minX, y: rect.minY, width: 1, height: rect.height))
            context.fill(CGRect(x: rect.maxX - 1, y: rect.minY, width: 1, height: rect.height))
        }
    }

    // MARK: The scroll bar

    /// The strip at the right edge that belongs to the scroll bar: a
    /// click there scrolls instead of placing the caret.
    public static let scrollBarWidth: CGFloat = 12
    /// Space left above and below the thumb's track.
    private static let scrollTrackInset: CGFloat = 2

    /// While the thumb is being dragged: how far below the thumb's top
    /// the pointer took hold.
    private var thumbGrab: CGFloat?

    private func scrollThumb() -> ScrollThumb? {
        if wrapsLines, let estimate = estimateForScrollBar() {
            // In rows: the rows above the top edge, of the rows there
            // are to scroll through, by the engine's estimate of them.
            // The ends are exact whatever the estimate says.
            let rows = rowScroll
            let farthest = rowsAbove(rows.end, in: rows, by: estimate)
            return ScrollThumb(
                content: (farthest + rows.viewRows) * lineHeight, visible: rows.viewRows * lineHeight,
                offset: rowsAbove(anchor, in: rows, by: estimate) * lineHeight,
                track: bounds.height - 2 * Self.scrollTrackInset
            )
        }
        if wrapsLines {
            // No estimate (the document is too large for one): in lines,
            // as `scrollOffset` counts. The thumb is as long as the last
            // view of the text is of the whole.
            let rows = rowScroll
            let farthest = rows.offset(of: rows.end)
            return ScrollThumb(
                content: rows.extent * lineHeight, visible: (rows.extent - farthest) * lineHeight,
                offset: rows.offset(of: anchor) * lineHeight, track: bounds.height - 2 * Self.scrollTrackInset
            )
        }
        return ScrollThumb(
            content: contentHeight, visible: bounds.height, offset: scroll.y,
            track: bounds.height - 2 * Self.scrollTrackInset
        )
    }

    /// Where the scroll bar's thumb is drawn, or nil when the whole text
    /// fits in the view.
    public func scrollThumbRect() -> NSRect? {
        guard let thumb = scrollThumb() else { return nil }
        // A little wider while it is held.
        let width: CGFloat = thumbGrab == nil ? 5 : 7
        return NSRect(
            x: bounds.maxX - width - 3, y: Self.scrollTrackInset + thumb.start, width: width, height: thumb.length
        )
    }

    private func drawScrollBar(in context: CGContext) {
        guard let rect = scrollThumbRect() else { return }
        context.setFillColor(theme.text.withAlphaComponent(thumbGrab == nil ? 0.25 : 0.45).cgColor)
        context.addPath(CGPath(roundedRect: rect, cornerWidth: rect.width / 2, cornerHeight: rect.width / 2, transform: nil))
        context.fillPath()
    }

    /// Takes a mouse-down in the scroll bar's strip. A press on the
    /// thumb takes hold of it; a press elsewhere in the track brings the
    /// thumb to the pointer first. False if the press is not the bar's.
    private func scrollBarMouseDown(at point: NSPoint) -> Bool {
        guard point.x >= bounds.maxX - Self.scrollBarWidth, let thumb = scrollThumb() else { return false }
        let along = point.y - Self.scrollTrackInset
        if along < thumb.start || along > thumb.start + thumb.length {
            scroll(toThumbOffset: thumb.offset(forStart: along - thumb.length / 2))
        }
        thumbGrab = along - (scrollThumb() ?? thumb).start
        needsDisplay = true
        return true
    }

    // MARK: Focus and the blinking caret

    override public func becomeFirstResponder() -> Bool {
        startBlinking()
        needsDisplay = true
        onFocus?(self)
        return true
    }

    override public func resignFirstResponder() -> Bool {
        if marked != nil { unmarkText() }
        blink?.invalidate()
        blink = nil
        needsDisplay = true
        return true
    }

    override public func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window == nil {
            blink?.invalidate()
            blink = nil
            rowEstimateTimer?.invalidate()
            rowEstimateTimer = nil
        }
    }

    private func startBlinking() {
        blink?.invalidate()
        caretOn = true
        blink = Timer.scheduledTimer(withTimeInterval: 0.53, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.caretOn.toggle()
                self.needsDisplay = true
            }
        }
    }

    // MARK: Keys

    override public func keyDown(with event: NSEvent) {
        commandHover = nil
        // A task's tab sends keys to the task.
        if let onKey, onKey(self, event) { return }
        // Through the input context: input methods and the system's key
        // bindings turn the event into insertText or a command selector.
        interpretKeyEvents([event])
    }

    private static let motions: [String: Motion] = [
        "moveLeft": .left, "moveBackward": .left, "moveRight": .right, "moveForward": .right,
        "moveUp": .up, "moveDown": .down,
        "moveWordLeft": .wordLeft, "moveWordBackward": .wordLeft,
        "moveWordRight": .wordRight, "moveWordForward": .wordRight,
        "moveToBeginningOfLine": .lineStart, "moveToLeftEndOfLine": .lineStart,
        "moveToBeginningOfParagraph": .lineStart, "moveParagraphBackward": .lineStart,
        "moveToEndOfLine": .lineEnd, "moveToRightEndOfLine": .lineEnd,
        "moveToEndOfParagraph": .lineEnd, "moveParagraphForward": .lineEnd,
        "moveToBeginningOfDocument": .documentStart, "moveToEndOfDocument": .documentEnd,
        "pageUp": .pageUp, "pageDown": .pageDown,
    ]

    private static let deletions: [String: Deletion] = [
        "deleteBackward:": .backward, "deleteBackwardByDecomposingPreviousCharacter:": .backward,
        "deleteForward:": .forward,
        "deleteWordBackward:": .wordBackward, "deleteWordForward:": .wordForward,
        "deleteToBeginningOfLine:": .toLineStart, "deleteToBeginningOfParagraph:": .toLineStart,
        "deleteToEndOfLine:": .toLineEnd, "deleteToEndOfParagraph:": .toLineEnd,
    ]

    /// The key commands, other than the deletions, that change the
    /// text: what a read-only view does not do.
    private static let edits: Set<String> = [
        "insertNewline:", "insertLineBreak:", "insertNewlineIgnoringFieldEditor:", "insertParagraphSeparator:",
        "insertTab:", "insertTabIgnoringFieldEditor:", "insertBacktab:",
    ]

    /// The deletions that go to the ends of a row when the text is
    /// wrapped, and whether they delete backward. The paragraph ones are
    /// not here: a paragraph is the whole line.
    private static let rowDeletions: [String: Bool] = [
        "deleteToBeginningOfLine:": true, "deleteToEndOfLine:": false,
    ]

    /// The standard key-binding commands (`moveLeft:`, `deleteBackward:`,
    /// `insertNewline:`, and the rest), mapped onto engine commands. One
    /// that has no meaning here is ignored.
    override public func doCommand(by selector: Selector) {
        let name = NSStringFromSelector(selector)
        if let onAssistKey, onAssistKey(self, name) { return }
        if takesNoEdits, Self.deletions[name] != nil || Self.edits.contains(name) {
            return
        }
        if wrapsLines, let backward = Self.rowDeletions[name] {
            deleteToRowEdge(backward: backward)
            return
        }
        if let deletion = Self.deletions[name] {
            perform { try document.delete(deletion) }
            return
        }
        let extendSuffix = "AndModifySelection:"
        let extend = name.hasSuffix(extendSuffix)
        let base = extend ? String(name.dropLast(extendSuffix.count)) : String(name.dropLast(name.hasSuffix(":") ? 1 : 0))
        if wrapsLines, let rowMove = Self.rowMoves[base] {
            move(rowMove, extend: extend)
            return
        }
        if let motion = Self.motions[base] {
            let page = max(1, Int((bounds.height / lineHeight).rounded(.down)) - 1)
            perform { try document.move(motion, extend: extend, pageLines: page) }
            return
        }
        switch name {
        case "insertNewline:", "insertLineBreak:", "insertNewlineIgnoringFieldEditor:", "insertParagraphSeparator:":
            perform { try document.newline() }
        case "insertTab:", "insertTabIgnoringFieldEditor:":
            perform { try document.indent() }
        case "insertBacktab:":
            perform { try document.outdent() }
        case "cancelOperation:":
            // With several cursors, Escape goes back to one. With one,
            // it is the window's to use first: to put a bar away.
            if (document.state?.cursors ?? 1) <= 1, onEscape?(self) == true { break }
            perform { try document.keepPrimaryCursor() }
        case "selectAll:":
            perform { try document.selectAll() }
        case "scrollPageUp:":
            scroll(by: CGPoint(x: 0, y: lineHeight - bounds.height))
        case "scrollPageDown:":
            scroll(by: CGPoint(x: 0, y: bounds.height - lineHeight))
        case "scrollToBeginningOfDocument:":
            scrollOffset.y = 0
        case "scrollToEndOfDocument:":
            scrollOffset.y = .greatestFiniteMagnitude
        default:
            break
        }
    }

    // MARK: Menu actions

    override public func selectAll(_: Any?) {
        perform { try document.selectAll() }
    }

    /// Whether a menu's command applies: a read-only view has nothing
    /// to undo, paste into, or comment out.
    public func validateMenuItem(_ item: NSMenuItem) -> Bool {
        switch item.action {
        case #selector(undo(_:)), #selector(redo(_:)), #selector(cut(_:)), #selector(paste(_:)),
             #selector(toggleComment(_:)):
            return !takesNoEdits
        default:
            return true
        }
    }

    @objc public func undo(_: Any?) {
        guard !takesNoEdits else { return }
        perform { try document.undo() }
    }

    @objc public func redo(_: Any?) {
        guard !takesNoEdits else { return }
        perform { try document.redo() }
    }

    @objc public func copy(_: Any?) {
        guard let texts = try? document.selectedText(), texts.contains(where: { !$0.isEmpty }) else { return }
        pasteboard.clearContents()
        pasteboard.setString(texts.filter { !$0.isEmpty }.joined(separator: "\n"), forType: .string)
    }

    @objc public func cut(_: Any?) {
        guard let texts = try? document.selectedText(), texts.contains(where: { !$0.isEmpty }) else { return }
        copy(nil)
        // From a view that only shows, cutting is copying.
        guard !takesNoEdits else { return }
        // Replacing every selection with nothing removes the selections
        // and leaves bare carets alone.
        perform { try document.insert("") }
    }

    @objc public func paste(_: Any?) {
        guard !takesNoEdits else { return }
        guard let text = pasteboard.string(forType: .string), !text.isEmpty else { return }
        perform { try document.paste(text.replacingOccurrences(of: "\r\n", with: "\n")) }
    }

    @objc public func toggleComment(_: Any?) {
        guard !takesNoEdits else { return }
        perform { try document.toggleComment() }
    }

    @objc public func expandSelection(_: Any?) {
        perform { try document.expandSelection() }
    }

    @objc public func shrinkSelection(_: Any?) {
        perform { try document.shrinkSelection() }
    }

    @objc public func goToMatchingBracket(_: Any?) {
        perform { try document.goToMatchingBracket() }
    }

    @objc public func selectNextOccurrence(_: Any?) {
        perform { try document.selectNextOccurrence() }
    }

    @objc public func addCursorAbove(_: Any?) {
        if wrapsLines {
            addCursor(rows: -1)
        } else {
            perform { try document.addCursorVertically(-1) }
        }
    }

    @objc public func addCursorBelow(_: Any?) {
        if wrapsLines {
            addCursor(rows: 1)
        } else {
            perform { try document.addCursorVertically(1) }
        }
    }

    // MARK: NSTextInputClient

    private static func string(_ value: Any) -> String {
        (value as? String) ?? (value as? NSAttributedString)?.string ?? ""
    }

    private static func range(_ range: NSRange) -> DriftCore.TextRange {
        DriftCore.TextRange(start: UInt64(range.location), end: UInt64(range.location + range.length))
    }

    public func insertText(_ string: Any, replacementRange: NSRange) {
        guard !takesNoEdits else { return }
        let text = Self.string(string)
        if let composing = marked {
            // The input method is done: what it composed becomes this.
            perform { try document.replace(Self.range(composing), with: text) }
            endComposition()
        } else if replacementRange.location != NSNotFound {
            perform { try document.replace(Self.range(replacementRange), with: text) }
        } else {
            perform { try document.insert(text) }
        }
        onType?(self, text)
    }

    public func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
        guard !takesNoEdits else { return }
        let text = Self.string(string)
        let target = marked ?? (replacementRange.location != NSNotFound ? replacementRange : self.selectedRange())
        if marked == nil {
            // Everything until the composition ends is one undo step.
            try? document.beginUndoGroup()
        }
        guard let change = perform({ try document.replace(Self.range(target), with: text) }) else {
            endComposition()
            return
        }
        guard !text.isEmpty else {
            // Composing down to nothing cancels.
            endComposition()
            return
        }
        let length = text.utf16.count
        marked = NSRange(location: target.location, length: length)
        // Composed text has no line break, so it ends at the caret on the
        // caret's line.
        let end = change.caret.column
        markedOnLine = (change.caret.line, end >= UInt64(length) ? end - UInt64(length) : 0, end)
        let inside = NSRange(location: target.location + min(selectedRange.location, length), length: 0)
        let extent = min(selectedRange.length, length - (inside.location - target.location))
        perform { try document.setSelection(Self.range(NSRange(location: inside.location, length: extent))) }
    }

    public func unmarkText() {
        guard marked != nil else { return }
        endComposition()
        inputContext?.discardMarkedText()
    }

    private func endComposition() {
        guard marked != nil || markedOnLine != nil else {
            try? document.endUndoGroup()
            return
        }
        marked = nil
        markedOnLine = nil
        try? document.endUndoGroup()
        needsDisplay = true
    }

    // MARK: Accessible text

    private var announcedRevision: UInt64?
    private var announcedSelection: DriftCore.TextRange?

    private func notifyAccessibility(_ state: DocumentChange) {
        guard window != nil else { return }
        if announcedRevision != state.revision {
            announcedRevision = state.revision
            NSAccessibility.post(element: self, notification: .valueChanged)
        }
        if announcedSelection != state.selection {
            announcedSelection = state.selection
            NSAccessibility.post(element: self, notification: .selectedTextChanged)
        }
    }

    public override func isAccessibilityElement() -> Bool { true }
    public override func accessibilityRole() -> NSAccessibility.Role? { .textArea }
    public override func accessibilityLabel() -> String? { (try? document.info().name) ?? "Editor" }
    public override func accessibilityNumberOfCharacters() -> Int { Int((try? document.info().length) ?? 0) }
    public override func accessibilitySelectedTextRange() -> NSRange { selectedRange() }
    public override func accessibilityInsertionPointLineNumber() -> Int { Int(caret.line) }

    public override func accessibilityValue() -> Any? {
        accessibilityString(for: NSRange(location: 0, length: accessibilityNumberOfCharacters()))
    }

    public override func accessibilitySelectedText() -> String? {
        accessibilityString(for: selectedRange())
    }

    // Clients can request successive ranges in large documents. Never flatten
    // an entire large buffer in response to a single accessibility query.
    public override func accessibilityString(for range: NSRange) -> String? {
        guard range.location >= 0, range.location != NSNotFound,
              (0...1_048_576).contains(range.length), range.location <= Int.max - range.length else { return nil }
        return try? document.text(in: Self.range(range))
    }

    public override func accessibilityAttributedString(for range: NSRange) -> NSAttributedString? {
        accessibilityString(for: range).map { NSAttributedString(string: $0) }
    }

    public override func setAccessibilitySelectedTextRange(_ range: NSRange) {
        let count = accessibilityNumberOfCharacters()
        guard (0...count).contains(range.location), (0...(count - range.location)).contains(range.length) else { return }
        perform { try document.setSelection(Self.range(range)) }
    }

    public override func setAccessibilitySelectedText(_ text: String?) {
        guard let text, !takesNoEdits else { return }
        insertText(text, replacementRange: selectedRange())
    }

    public override func accessibilityLine(for index: Int) -> Int {
        (try? document.lineBounds(index: index).line) ?? NSNotFound
    }

    public override func accessibilityRange(forLine line: Int) -> NSRange {
        guard line >= 0, let span = try? document.lineBounds(line: line), span.line == line else {
            return NSRange(location: NSNotFound, length: 0)
        }
        return NSRange(location: span.start, length: span.end - span.start)
    }

    public override func accessibilityVisibleCharacterRange() -> NSRange {
        let top = position(at: .zero)
        let bottom = position(at: NSPoint(x: bounds.maxX, y: max(0, bounds.maxY - 1)))
        let start = accessibilityRange(forLine: Int(top.line))
        let end = accessibilityRange(forLine: Int(bottom.line))
        guard start.location != NSNotFound, end.location != NSNotFound else { return selectedRange() }
        return NSRange(location: start.location, length: max(0, NSMaxRange(end) - start.location))
    }

    public override func accessibilityFrame(for range: NSRange) -> NSRect {
        guard let window, let span = try? document.lineBounds(index: range.location),
              range.location >= span.start, range.location <= span.end else { return .zero }
        let line = UInt64(span.line)
        let start = rect(at: TextPosition(line: line, column: UInt64(range.location - span.start)))
        let length = max(0, min(range.length, span.end - range.location))
        let end = rect(at: TextPosition(line: line, column: UInt64(range.location + length - span.start)))
        return window.convertToScreen(convert(start.union(end), to: nil))
    }

    public func selectedRange() -> NSRange {
        NSRange(location: Int(selection.start), length: Int(selection.end - selection.start))
    }

    public func markedRange() -> NSRange {
        marked ?? NSRange(location: NSNotFound, length: 0)
    }

    public func hasMarkedText() -> Bool {
        marked != nil
    }

    public func attributedSubstring(forProposedRange range: NSRange, actualRange: NSRangePointer?) -> NSAttributedString? {
        guard range.location != NSNotFound, let text = try? document.text(in: Self.range(range)) else { return nil }
        actualRange?.pointee = NSRange(location: range.location, length: text.utf16.count)
        return NSAttributedString(string: text)
    }

    public func validAttributesForMarkedText() -> [NSAttributedString.Key] {
        []
    }

    /// Where the text an input method asks about is drawn, on screen. It
    /// puts its candidates there.
    ///
    /// It asks about what it is composing, which is on one line, and the
    /// answer is that text's place: its start, as wide as the part of it
    /// on the same row. Asked about anything else, the answer is the
    /// caret.
    public func firstRect(forCharacterRange range: NSRange, actualRange: NSRangePointer?) -> NSRect {
        var rect = caretRect()
        var answered = range
        if let marked, let markedOnLine, range.location != NSNotFound,
           range.location >= marked.location, range.location <= marked.location + marked.length {
            let start = markedOnLine.start + UInt64(range.location - marked.location)
            let end = min(start + UInt64(range.length), markedOnLine.end)
            rect = self.rect(at: TextPosition(line: markedOnLine.line, column: start))
            let far = self.rect(at: TextPosition(line: markedOnLine.line, column: end))
            if far.minY == rect.minY, far.minX > rect.minX {
                rect.size.width = far.minX - rect.minX
            }
            answered = NSRange(location: range.location, length: Int(end - start))
        }
        actualRange?.pointee = answered
        let inWindow = convert(rect, to: nil)
        return window?.convertToScreen(inWindow) ?? inWindow
    }

    public func characterIndex(for _: NSPoint) -> Int {
        NSNotFound
    }

    // MARK: The mouse

    override public func mouseDown(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        // A real click is always inside the view. Synthetic ones (UI
        // automation parking its pointer) are not, and must not move the
        // caret.
        guard bounds.contains(point) else { return }
        if scrollBarMouseDown(at: point) { return }
        window?.makeFirstResponder(self)
        if marked != nil { unmarkText() }
        if event.clickCount == 1, foldClick(at: point) { return }
        let position = self.position(at: point)
        if event.modifierFlags.contains(.option) {
            perform { try document.addCursor(position) }
            return
        }
        if event.modifierFlags.contains(.command), event.clickCount == 1 {
            perform { try document.setCursor(position) }
            onCommandClick?(self)
            return
        }
        switch event.clickCount {
        case 2:
            perform { try document.selectWord(at: position) }
        case 3...:
            perform { try document.selectLine(at: position) }
        default:
            perform { try document.setCursor(position, extend: event.modifierFlags.contains(.shift)) }
        }
    }

    override public func menu(for event: NSEvent) -> NSMenu? {
        contextMenu(at: convert(event.locationInWindow, from: nil))
    }

    /// The menu a right click at `point` shows, which `onMenu` makes.
    /// The caret goes to where was clicked first, so what the menu does
    /// is done there, unless that is in what is selected, which stays.
    func contextMenu(at point: NSPoint) -> NSMenu? {
        // Not on the scroll bar, while there is one.
        let onScrollBar = point.x >= bounds.maxX - Self.scrollBarWidth && scrollThumb() != nil
        guard let onMenu, bounds.contains(point), !onScrollBar else { return nil }
        window?.makeFirstResponder(self)
        if marked != nil { unmarkText() }
        let position = self.position(at: point)
        let selected = (try? document.cursors().cursors)?.contains { cursor in
            let (start, end) = Self.ordered(cursor.anchor, cursor.head)
            return Self.precedes(start, position) && Self.precedes(position, end) && start != end
        } ?? false
        if !selected { perform { try document.setCursor(position) } }
        return onMenu(self)
    }

    /// Whether `one` is at or before `other`.
    private static func precedes(_ one: TextPosition, _ other: TextPosition) -> Bool {
        (one.line, one.column) <= (other.line, other.column)
    }

    private static func ordered(_ one: TextPosition, _ other: TextPosition) -> (TextPosition, TextPosition) {
        precedes(one, other) ? (one, other) : (other, one)
    }

    override public func mouseDragged(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        if let thumbGrab {
            // The thumb follows the pointer up and down, wherever the
            // pointer wanders sideways.
            if let thumb = scrollThumb() {
                scroll(toThumbOffset: thumb.offset(forStart: point.y - Self.scrollTrackInset - thumbGrab))
            }
            return
        }
        let position = self.position(at: point)
        guard position != caret else { return }
        perform { try document.setCursor(position, extend: true) }
    }

    override public func mouseUp(with event: NSEvent) {
        guard thumbGrab != nil else {
            super.mouseUp(with: event)
            return
        }
        thumbGrab = nil
        needsDisplay = true
    }

    // The margin's fold marks show while the pointer is over it.

    private var marginTracking: NSTrackingArea?

    override public func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let marginTracking { removeTrackingArea(marginTracking) }
        let area = NSTrackingArea(
            rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self
        )
        addTrackingArea(area)
        marginTracking = area
    }

    override public func mouseMoved(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        pointer = point
        lookForCommandHover(command: event.modifierFlags.contains(.command))
        isPointerInMargin = point.x < textOrigin.x
        // Over a line a feature marked, the pointer is told its note.
        let note = markNote(at: point)
        if toolTip != note { toolTip = note }
        // Resting on the text for a moment asks about what is there.
        restTimer?.invalidate()
        restTimer = nil
        guard onPointerRest != nil, !isPointerInMargin, bounds.contains(point) else { return }
        restTimer = Timer.scheduledTimer(withTimeInterval: Self.restDelay, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.pointerRested(at: point) }
        }
    }

    /// The pointer has been at `point` for a moment.
    private func pointerRested(at point: NSPoint) {
        guard window?.isKeyWindow == true else { return }
        onPointerRest?(self, position(at: point))
    }

    override public func mouseExited(with _: NSEvent) {
        pointer = nil
        commandHover = nil
        isPointerInMargin = false
        restTimer?.invalidate()
        restTimer = nil
    }

    override public func scrollWheel(with event: NSEvent) {
        let scale: CGFloat = event.hasPreciseScrollingDeltas ? 1 : lineHeight
        scroll(by: CGPoint(x: -event.scrollingDeltaX * scale, y: -event.scrollingDeltaY * scale))
    }

    override public func resetCursorRects() {
        // The scroll bar's strip is for pointing, the rest for text,
        // and a name Cmd+click would follow for pointing at.
        let parts = bounds.divided(atDistance: Self.scrollBarWidth, from: .maxXEdge)
        addCursorRect(parts.remainder, cursor: .iBeam)
        addCursorRect(parts.slice, cursor: .arrow)
        if let link = commandHoverRect() {
            addCursorRect(link, cursor: .pointingHand)
        }
    }

    // MARK: Cmd over a name

    // While Cmd is held, the name under the pointer is underlined in
    // the link color and the pointer is a hand: Cmd+click goes to where
    // it is defined. It goes when Cmd is let go, the pointer leaves or
    // moves off it, the view scrolls, or anything is typed or done.

    /// Where the pointer was last seen over the view.
    private var pointer: NSPoint?

    /// The name Cmd+click would go to the definition of, while Cmd is
    /// held over it.
    public private(set) var commandHover: WordAt? {
        didSet {
            guard commandHover != oldValue else { return }
            needsDisplay = true
            window?.invalidateCursorRects(for: self)
            if commandHover != nil {
                NSCursor.pointingHand.set()
            } else if let pointer, bounds.contains(pointer) {
                (pointer.x > bounds.maxX - Self.scrollBarWidth ? NSCursor.arrow : NSCursor.iBeam).set()
            }
        }
    }

    override public func flagsChanged(with event: NSEvent) {
        super.flagsChanged(with: event)
        lookForCommandHover(command: event.modifierFlags.contains(.command))
    }

    /// Finds the name under the pointer, if Cmd is held and Cmd+click
    /// goes anywhere.
    private func lookForCommandHover(command: Bool) {
        guard command, onCommandClick != nil, marked == nil, let pointer, bounds.contains(pointer),
              pointer.x >= textOrigin.x, pointer.x < bounds.maxX - Self.scrollBarWidth
        else {
            commandHover = nil
            return
        }
        // The character under the pointer: the boundary nearest to a
        // point half a character to its left is that character's start.
        let place = position(at: NSPoint(x: pointer.x - characterWidth / 2, y: pointer.y))
        let row = rect(at: place)
        guard pointer.y >= row.minY, pointer.y < row.maxY else {
            commandHover = nil
            return
        }
        commandHover = try? document.word(at: place)
    }

    /// Where the underline of the name Cmd is held over goes, when it is
    /// on one row in view.
    private func commandHoverRect() -> NSRect? {
        guard let hover = commandHover else { return nil }
        let start = rect(at: hover.start)
        let end = rect(at: hover.end)
        guard start.minY == end.minY, end.minX > start.minX else { return nil }
        return NSRect(x: start.minX, y: start.minY, width: end.minX - start.minX, height: lineHeight)
    }

    private func drawCommandHover(in context: CGContext, textArea: CGRect) {
        guard let word = commandHoverRect() else { return }
        let link = theme.syntax.indices.contains(SyntaxRole.link.number) ? theme.syntax[SyntaxRole.link.number] : NSColor.linkColor
        context.saveGState()
        context.clip(to: textArea)
        context.setFillColor(link.cgColor)
        let thickness = max(1, (lineHeight / 16).rounded())
        context.fill(CGRect(x: word.minX, y: word.minY + ascent + thickness + 1, width: word.width, height: thickness))
        context.restoreGState()
    }
}
