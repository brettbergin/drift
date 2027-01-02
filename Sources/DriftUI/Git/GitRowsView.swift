import AppKit
import DriftCore

/// Rows of text, drawn one under another, as tall as they are and as
/// wide as their widest: what the views of git in a window are made
/// of. Each kind says how many rows it has and draws one; this keeps
/// them in a scroll view, finds the row under a point, and keeps a row
/// in view.
@MainActor
public class GitRowsView: NSView {
    public var theme: EditorTheme {
        didSet { fit() }
    }

    /// Give the window the keyboard back.
    var onLeave: (() -> Void)?

    public init(theme: EditorTheme) {
        self.theme = theme
        super.init(frame: .zero)
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override public var isFlipped: Bool { true }
    override public var acceptsFirstResponder: Bool { true }
    override public func acceptsFirstMouse(for _: NSEvent?) -> Bool { true }

    /// How many rows there are.
    var rowCount: Int { 0 }

    /// How wide the widest row wants to be.
    var wantedWidth: CGFloat { 0 }

    /// How tall a row is, at the look's size.
    var rowHeight: CGFloat { theme.scaled(19) }

    /// The space above the first row.
    var top: CGFloat { theme.scaled(4) }

    /// The font rows are written in.
    var font: NSFont { theme.mono(12) }

    /// How wide `count` characters of `font` are.
    func width(of count: Int) -> CGFloat {
        CGFloat(count) * ("M" as NSString).size(withAttributes: [.font: font]).width
    }

    /// Where row `index` is.
    func rowFrame(_ index: Int) -> CGRect {
        CGRect(x: 0, y: top + CGFloat(index) * rowHeight, width: bounds.width, height: rowHeight)
    }

    /// The row at `point`, if there is one there.
    func row(at point: CGPoint) -> Int? {
        let index = Int(((point.y - top) / rowHeight).rounded(.down))
        return point.y >= top && index >= 0 && index < rowCount ? index : nil
    }

    /// Makes the view as large as its rows, and at least as large as
    /// the scroll view it is in.
    func fit() {
        let least = enclosingScrollView?.contentSize ?? .zero
        let size = NSSize(
            width: max(wantedWidth, least.width), height: max(CGFloat(rowCount) * rowHeight + 2 * top, least.height)
        )
        if frame.size != size { setFrameSize(size) }
        needsDisplay = true
    }

    override public func viewDidMoveToSuperview() {
        super.viewDidMoveToSuperview()
        fit()
    }

    override public func resize(withOldSuperviewSize oldSize: NSSize) {
        super.resize(withOldSuperviewSize: oldSize)
        fit()
    }

    override public func becomeFirstResponder() -> Bool {
        needsDisplay = true
        return true
    }

    override public func resignFirstResponder() -> Bool {
        needsDisplay = true
        return true
    }

    /// Brings row `index` into view.
    func reveal(_ index: Int) {
        scrollToVisible(rowFrame(index).insetBy(dx: 0, dy: -rowHeight))
    }

    /// Whether the keyboard is here: a selection is drawn stronger.
    var isFocused: Bool { window?.firstResponder === self }

    /// Draws row `index` in `frame`.
    func drawRow(_: Int, in _: CGRect) {}

    override public func draw(_ dirty: NSRect) {
        theme.background.withAlphaComponent(1).setFill()
        dirty.fill()
        guard rowCount > 0 else { return }
        let first = max(0, Int(((dirty.minY - top) / rowHeight).rounded(.down)))
        let last = min(rowCount - 1, Int(((dirty.maxY - top) / rowHeight).rounded(.up)))
        guard first <= last else { return }
        for index in first...last { drawRow(index, in: rowFrame(index)) }
    }

    /// Writes `text` in `frame`, from its left, on one line.
    func write(
        _ text: String, in frame: CGRect, color: NSColor, font: NSFont? = nil, cut: NSLineBreakMode = .byClipping
    ) {
        let style = NSMutableParagraphStyle()
        style.lineBreakMode = cut
        let written = NSAttributedString(string: text, attributes: [
            .font: font ?? self.font, .foregroundColor: color, .paragraphStyle: style,
        ])
        let height = written.size().height
        written.draw(in: CGRect(x: frame.minX, y: frame.midY - height / 2, width: frame.width, height: height))
    }

    /// A rounded mark across `frame`, for what is selected.
    func pill(_ frame: CGRect) {
        let scale = theme.scale
        let shape = NSBezierPath(roundedRect: frame.insetBy(dx: 4 * scale, dy: 1), xRadius: 4 * scale, yRadius: 4 * scale)
        theme.text.withAlphaComponent(isFocused ? 0.16 : 0.09).setFill()
        shape.fill()
    }

    /// The keys every view of git takes: Escape gives the keyboard
    /// back. Whether it was one of them.
    func tookKey(_ event: NSEvent) -> Bool {
        if event.keyCode == 53 {
            onLeave?()
            return true
        }
        return false
    }

    /// The color of a file's letter, as the list of changes has it.
    func color(of change: Git.Change) -> NSColor {
        let marks = theme.problemMarks
        switch change {
        case .added, .untracked: return marks.indices.contains(2) ? marks[2] : theme.text
        case .deleted, .unmerged: return marks.first ?? theme.text
        default: return marks.indices.contains(1) ? marks[1] : theme.text
        }
    }
}

// MARK: A file's changes

/// A file's changes, drawn: what is staged and what is not, a hunk at a
/// time, each line with its numbers on the old side and the new, and
/// what changed inside a line drawn stronger. A hunk's first row has a
/// button for each thing that can be done to it.
///
/// With the keyboard the arrows go from hunk to hunk, Space stages the
/// selected hunk or unstages it, Delete discards it, and Return opens
/// the file at it. The right arrow goes into the hunk, to its first
/// change: then the arrows go from line to line, with Shift choosing
/// every line passed, and Space and Delete do to the chosen lines what
/// they did to the hunk; the left arrow, or Escape, comes back out.
/// Lines are chosen with the mouse too, by a click, a click with Shift,
/// or a drag.
///
/// A file in conflict is shown a place at a time, each with a button
/// for our lines, theirs, and both: O, T, and B on the keyboard.
@MainActor
public final class DiffView: GitRowsView {
    /// What is shown, and which hunk is selected.
    public var sheet = DiffSheet(path: "", notStaged: nil, staged: nil) {
        didSet { fit() }
    }

    /// Do something to a hunk, or to those of its lines given (each as
    /// which of the hunk's lines it is, from 0): none is the hunk
    /// whole.
    var onAction: ((DiffSheet.Action, DiffSheet.HunkID, [Int]) -> Void)?
    /// Open the file at a hunk.
    var onOpen: ((DiffSheet.HunkID) -> Void)?

    // Proposal review shares the patch surface but only acts on whole
    // hunks. Never route a proposal key or mouse action to Git.
    var reviewDecision: ((Int) -> ChatReview.Decision)?
    var onReviewKey: ((NSEvent) -> Bool)?
    var onReviewSelection: (() -> Void)?
    var chooseProposal: ((Bool) -> Void)?
    var proposalLocked: (() -> Bool)?

    override var rowCount: Int { sheet.rows.count }

    override var wantedWidth: CGFloat {
        textStart + width(of: sheet.longestLine) + theme.scaled(24)
    }

    /// Where a line's number on each side goes, and where its text
    /// starts.
    private var oldNumberEnd: CGFloat { theme.scaled(8) + width(of: 5) }
    private var newNumberEnd: CGFloat { oldNumberEnd + theme.scaled(6) + width(of: 5) }
    private var textStart: CGFloat { newNumberEnd + theme.scaled(10) + width(of: 2) }

    /// A button on a hunk's first row.
    struct Button {
        var action: DiffSheet.Action
        var frame: CGRect
    }

    /// What a button for `action` says: with lines chosen, that it is
    /// those it does it to.
    func title(of action: DiffSheet.Action) -> String {
        let lines = sheet.chosenLines.isEmpty ? "" : " Lines"
        return switch action {
        case .stage: "Stage" + lines
        case .unstage: "Unstage" + lines
        case .discard: "Discard" + lines
        case .takeOurs: "Ours"
        case .takeTheirs: "Theirs"
        case .takeBoth: "Both"
        }
    }

    /// The lines chosen in `hunk`: none unless it is the one selected.
    private func chosen(in hunk: DiffSheet.HunkID) -> [Int] {
        hunk == sheet.selected ? sheet.chosenLines : []
    }

    /// The buttons on `hunk`'s first row, right to left from the row's
    /// right edge: one for each thing that can be done to it.
    func buttons(of hunk: DiffSheet.HunkID) -> [Button] {
        guard let index = sheet.row(of: hunk) else { return [] }
        let frame = rowFrame(index)
        // The right edge of what is in view, not of the whole width.
        var right = min(frame.maxX, visibleRect.maxX > 0 ? visibleRect.maxX : frame.maxX) - theme.scaled(8)
        var found: [Button] = []
        for action in sheet.actions(for: hunk).reversed() {
            let said = hunk == sheet.selected ? title(of: action) : title(of: action).replacingOccurrences(of: " Lines", with: "")
            let width = (said as NSString).size(withAttributes: [.font: theme.mono(11)]).width + theme.scaled(14)
            found.insert(Button(action: action, frame: CGRect(x: right - width, y: frame.minY + 1, width: width, height: frame.height - 2)), at: 0)
            right -= width + theme.scaled(6)
        }
        return found
    }

    func hunkLabel(in frame: CGRect, before actions: [Button]) -> CGRect {
        var label = frame.insetBy(dx: theme.scaled(10), dy: 0)
        if let first = actions.first {
            label.size.width = max(0, first.frame.minX - theme.scaled(8) - label.minX)
        }
        return label
    }

    /// What a click at `point` does: on a button, what it says, to
    /// the lines chosen in its hunk or the hunk whole; on a hunk's
    /// first row, selects the hunk whole; on a line, chooses it, or
    /// with `extending` every line from the one chosen first to it.
    func click(at point: CGPoint, extending: Bool = false) {
        guard let index = row(at: point), let hunk = sheet.rows[index].hunk else { return }
        if reviewDecision != nil {
            sheet.select(hunk)
            onReviewSelection?()
            return
        }
        if sheet.rows[index].kind == .hunk {
            if let button = buttons(of: hunk).first(where: { $0.frame.contains(point) }) {
                sheet.select(hunk)
                onAction?(button.action, hunk, chosen(in: hunk))
                return
            }
            sheet.select(hunk)
            sheet.clearLines()
            return
        }
        sheet.selectLine(index, extending: extending)
    }

    /// Moves the selection a hunk on or back, and keeps its first row
    /// in view.
    func move(by delta: Int) {
        sheet.move(by: delta)
        if let hunk = sheet.selected, let index = sheet.row(of: hunk) { reveal(index) }
    }

    /// Moves the line chosen in the selected hunk, or goes into the
    /// hunk if none is, and keeps it in view.
    private func moveLine(by delta: Int, extending: Bool) {
        let before = sheet.lines
        sheet.moveLine(by: delta, extending: extending)
        guard let lines = sheet.lines else { return }
        reveal(before.map { $0.lowerBound != lines.lowerBound } == true ? lines.lowerBound : lines.upperBound)
    }

    /// Does `action` to the selected hunk, or the lines chosen in it,
    /// if it can be done to it.
    private func perform(_ wanted: [DiffSheet.Action]) {
        guard let hunk = sheet.selected, let action = sheet.actions(for: hunk).first(where: wanted.contains) else { return }
        onAction?(action, hunk, chosen(in: hunk))
    }

    override public func menu(for event: NSEvent) -> NSMenu? {
        guard let index = row(at: convert(event.locationInWindow, from: nil)) else { return nil }
        return actions(at: index)
    }

    func actions(at index: Int) -> NSMenu? {
        guard sheet.rows.indices.contains(index), let hunk = sheet.rows[index].hunk else { return nil }
        if reviewDecision != nil || sheet.lines?.contains(index) != true {
            sheet.select(hunk)
            onReviewSelection?()
        }
        let snapshot = sheet
        let menu = NSMenu()
        func add(_ title: String, _ perform: @escaping (DiffView) -> Void) {
            menu.addItem(DesktopMenuItem(title) { [weak self] in
                guard let self, sheet == snapshot else { return }
                perform(self)
            })
        }
        if reviewDecision != nil {
            if chooseProposal != nil && proposalLocked?() != true {
                add("Accept Hunk") { $0.chooseProposal?(true) }
                add("Reject Hunk") { $0.chooseProposal?(false) }
            }
        } else if onAction != nil {
            let lines = chosen(in: hunk)
            for action in sheet.actions(for: hunk) {
                let label = title(of: action) + (lines.isEmpty && [.stage, .unstage, .discard].contains(action) ? " Hunk" : "")
                if action == .discard && menu.numberOfItems > 0 { menu.addItem(.separator()) }
                add(action == .discard ? label + "..." : label) { $0.onAction?(action, hunk, lines) }
            }
        }
        if onOpen != nil { add("Open Source") { $0.onOpen?(hunk) } }
        return menu.numberOfItems > 0 ? menu : nil
    }

    override public func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        let point = convert(event.locationInWindow, from: nil)
        click(at: point, extending: event.modifierFlags.contains(.shift))
        if event.clickCount == 2, let hunk = sheet.selected { onOpen?(hunk) }
    }

    override public func mouseDragged(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        guard let index = row(at: point), sheet.lines != nil, sheet.rows[index].kind != .hunk else { return }
        sheet.selectLine(index, extending: true)
        autoscroll(with: event)
    }

    override func tookKey(_ event: NSEvent) -> Bool {
        // Escape comes out of a hunk's lines before it leaves the view.
        if event.keyCode == 53, sheet.lines != nil {
            sheet.clearLines()
            return true
        }
        return super.tookKey(event)
    }

    override public func keyDown(with event: NSEvent) {
        if let onReviewKey {
            if !onReviewKey(event) { super.keyDown(with: event) }
            return
        }
        let shift = event.modifierFlags.contains(.shift)
        switch event.specialKey {
        case .upArrow: if sheet.lines != nil || shift { moveLine(by: -1, extending: shift) } else { move(by: -1) }
        case .downArrow: if sheet.lines != nil || shift { moveLine(by: 1, extending: shift) } else { move(by: 1) }
        case .rightArrow: if sheet.lines == nil { moveLine(by: 1, extending: false) }
        case .leftArrow: sheet.clearLines()
        case .carriageReturn, .enter: if let hunk = sheet.selected { onOpen?(hunk) }
        case .delete, .backspace, .deleteForward: perform([.discard])
        default:
            switch event.charactersIgnoringModifiers {
            case " ": perform([.stage, .unstage])
            case "o": perform([.takeOurs])
            case "t": perform([.takeTheirs])
            case "b": perform([.takeBoth])
            default: if !tookKey(event) { super.keyDown(with: event) }
            }
        }
    }

    override func drawRow(_ index: Int, in frame: CGRect) {
        let row = sheet.rows[index]
        let scale = theme.scale
        let marks = theme.changeMarks
        let added = marks.first ?? theme.text
        let removed = marks.count > 2 ? marks[2] : theme.text
        let selected = row.hunk != nil && row.hunk == sheet.selected
        switch row.kind {
        case .heading:
            write(row.text, in: frame.insetBy(dx: 10 * scale, dy: 0), color: theme.statusText, font: theme.mono(11, weight: .semibold))
        case .note:
            write(row.text, in: frame.insetBy(dx: 10 * scale, dy: 0), color: theme.statusText,
                  font: row.hunk == nil ? nil : theme.mono(11, weight: .semibold))
        case .hunk:
            if selected { pill(frame) } else {
                theme.text.withAlphaComponent(0.05).setFill()
                frame.insetBy(dx: 0, dy: 1).fill()
            }
            let actions = row.hunk.map { buttons(of: $0) } ?? []
            var room = hunkLabel(in: frame, before: actions)
            if let id = row.hunk, let decision = reviewDecision?(id.index) {
                let color = switch decision {
                case .accepted: added
                case .rejected: removed
                case .pending: theme.statusText
                }
                let statusWidth = width(of: 10)
                let badge = CGRect(x: visibleRect.maxX - statusWidth, y: frame.minY,
                                   width: statusWidth, height: frame.height)
                room.size.width = max(0, badge.minX - room.minX)
                write(decision.rawValue, in: badge, color: color, font: theme.mono(11, weight: .semibold))
            }
            write(row.text, in: room, color: theme.statusText, cut: .byTruncatingTail)
            if let hunk = row.hunk {
                for button in actions {
                    let shape = NSBezierPath(roundedRect: button.frame, xRadius: 4 * scale, yRadius: 4 * scale)
                    theme.background.withAlphaComponent(1).setFill()
                    shape.fill()
                    theme.text.withAlphaComponent(0.25).setStroke()
                    shape.stroke()
                    let said = hunk == sheet.selected ? title(of: button.action) : title(of: button.action).replacingOccurrences(of: " Lines", with: "")
                    let title = NSAttributedString(string: said, attributes: [
                        .font: theme.mono(11), .foregroundColor: theme.text,
                    ])
                    let size = title.size()
                    title.draw(at: CGPoint(x: button.frame.midX - size.width / 2, y: button.frame.midY - size.height / 2))
                }
            }
        case .context, .added, .removed, .ours, .base, .theirs:
            // Our lines are drawn as what is there, theirs as what is
            // coming, and what was there before as neither.
            let tint: NSColor? = switch row.kind {
            case .added, .ours: added
            case .removed, .theirs: removed
            default: nil
            }
            if let tint {
                tint.withAlphaComponent(0.13).setFill()
                frame.fill()
            }
            if selected, sheet.lines?.contains(index) == true {
                theme.text.withAlphaComponent(isFocused ? 0.16 : 0.09).setFill()
                frame.fill()
            }
            if selected {
                (tint ?? theme.text).withAlphaComponent(0.8).setFill()
                CGRect(x: 0, y: frame.minY, width: 3 * scale, height: frame.height).fill()
            }
            let number = { (value: Int?, end: CGFloat) in
                guard let value else { return }
                let text = NSAttributedString(string: "\(value)", attributes: [.font: self.font, .foregroundColor: self.theme.lineNumber])
                let size = text.size()
                text.draw(at: CGPoint(x: end - size.width, y: frame.midY - size.height / 2))
            }
            number(row.old, oldNumberEnd)
            number(row.new, newNumberEnd)
            let sign = row.kind == .added ? "+" : row.kind == .removed ? "-" : " "
            let dim = row.kind == .base
            write(sign, in: CGRect(x: newNumberEnd + 6 * scale, y: frame.minY, width: width(of: 2), height: frame.height),
                  color: tint ?? theme.statusText)
            let text = NSMutableAttributedString(string: row.text, attributes: [
                .font: font, .foregroundColor: dim ? theme.statusText : theme.text,
            ])
            for stretch in row.colors where stretch.range.upperBound <= text.length && theme.syntax.indices.contains(stretch.role.number) {
                text.addAttribute(.foregroundColor, value: theme.syntax[stretch.role.number], range: NSRange(stretch.range))
            }
            for mark in row.marks where mark.upperBound <= text.length {
                text.addAttribute(.backgroundColor, value: (tint ?? theme.text).withAlphaComponent(0.4), range: NSRange(mark))
            }
            let height = text.size().height
            text.draw(at: CGPoint(x: textStart, y: frame.midY - height / 2))
        }
    }
}

/// Commit and path lists share keyboard focus, tooltips and actionable
/// accessibility rows. Only build the row elements on an accessibility query.
@MainActor
public class GitReviewRows: GitRowsView {
    private var items: [String: AccessibleItem] = [:]
    private var tracking: NSTrackingArea?
    var onExpand: (() -> Void)?
    public var selection: Int? {
        didSet {
            needsDisplay = true
            if oldValue != selection && !items.isEmpty {
                NSAccessibility.post(element: self, notification: .selectedRowsChanged)
            }
        }
    }

    func choose(_ index: Int) {}
    func describe(_ index: Int) -> (key: String, label: String) { ("", "") }

    override public func isAccessibilityElement() -> Bool { true }
    override public func accessibilityRole() -> NSAccessibility.Role? { .table }
    override public func accessibilityRowCount() -> Int { rowCount }
    override public func accessibilityRows() -> [Any]? { accessibilityChildren() }

    override public func accessibilitySelectedRows() -> [Any]? {
        guard let selection, let rows = accessibilityChildren(), rows.indices.contains(selection) else { return [] }
        return [rows[selection]]
    }

    override public func accessibilityChildren() -> [Any]? {
        var updated: [String: AccessibleItem] = [:]
        let rows = (0..<rowCount).map { index in
            let (key, label) = describe(index)
            let item = items[key] ?? AccessibleItem()
            item.configure(in: self, frame: rowFrame(index), label: label, role: .row, selected: selection == index)
            item.setAccessibilityIndex(index)
            item.press = { [weak self] in
                guard let self, index < rowCount, describe(index).key == key else { return false }
                window?.makeFirstResponder(self)
                choose(index)
                return true
            }
            updated[key] = item
            return item
        }
        items = updated
        return rows
    }

    override public func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let area = NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .inVisibleRect, .activeInKeyWindow],
                                  owner: self, userInfo: nil)
        tracking = area
        addTrackingArea(area)
    }

    override public func mouseMoved(with event: NSEvent) {
        let label = row(at: convert(event.locationInWindow, from: nil)).map { describe($0).label }
        if toolTip != label { toolTip = label }
    }

    override public func mouseExited(with event: NSEvent) { toolTip = nil }
}

// MARK: The log

/// The log, drawn: a row to a commit, newest first, with the lines of
/// the graph beside it (a dot for the commit, its lines of history
/// coming down into it and going on from it) and the branches at it,
/// its first line, and who made it and when. The arrows choose a
/// commit; Return goes to its files.
@MainActor
public final class GitLogView: GitReviewRows {
    private(set) var timeline = GitTimeline()
    public var log: Git.Log {
        get { timeline.log }
        set {
            timeline = GitTimeline()
            append(newValue)
            selection = rowCount > 0 ? 0 : nil
        }
    }

    func append(_ page: Git.Log) {
        timeline.append(page)
        fit()
    }

    func filter(_ query: String) {
        let previous = selectedCommit
        timeline.filter(query)
        selection = previous.flatMap(timeline.position) ?? (rowCount > 0 ? 0 : nil)
        fit()
        if let selection { reveal(selection) }
    }

    /// Whether the graph is drawn: not for a file's history, whose
    /// commits leave out the ones between.
    public var showsGraph = true {
        didSet { fit() }
    }

    public var selectedCommit: Git.Commit? {
        selection.flatMap { timeline.commit(at: $0) }
    }

    /// A commit was chosen.
    var onSelect: ((Git.Commit) -> Void)?
    /// The end of the log is near: read its next page, if it has one.
    var onNeedMore: (() -> Void)?

    /// How many rows from the end is near it.
    private static let near = 40

    /// The log was scrolled: asks for more if its end is near what is
    /// in view.
    func scrolled() {
        guard !timeline.filtered, rowCount > 0 else { return }
        if visibleRect.maxY >= rowFrame(rowCount - 1).minY - CGFloat(Self.near) * rowHeight { onNeedMore?() }
    }

    override public func viewDidMoveToSuperview() {
        super.viewDidMoveToSuperview()
        NotificationCenter.default.removeObserver(self, name: NSView.boundsDidChangeNotification, object: nil)
        guard let clip = superview as? NSClipView else { return }
        clip.postsBoundsChangedNotifications = true
        NotificationCenter.default.addObserver(
            self, selector: #selector(clipMoved(_:)), name: NSView.boundsDidChangeNotification, object: clip
        )
    }

    /// How far down the log was last seen scrolled.
    private var scrolledTo: CGFloat = 0

    @objc private func clipMoved(_: Notification) {
        // Only for being scrolled, not for being laid out.
        let now = visibleRect.minY
        guard now != scrolledTo else { return }
        scrolledTo = now
        scrolled()
    }
    /// Go to the chosen commit's files.
    var onOpen: (() -> Void)?

    override var rowCount: Int { timeline.count }
    override var rowHeight: CGFloat { theme.scaled(48) }
    public var columns: Int { showsGraph && !timeline.filtered ? timeline.columns : 0 }

    // Keep subjects legible even with many parallel branches.
    private var lane: CGFloat { theme.scaled(13) }
    private var textStart: CGFloat { min(bounds.width * 0.32, theme.scaled(14) + CGFloat(columns) * lane) }

    /// Chooses commit `index`, keeps it in view, and says so.
    override func choose(_ index: Int) {
        guard let commit = timeline.commit(at: index) else { return }
        selection = index
        reveal(index)
        onSelect?(commit)
        // At the last commit there is nothing to scroll to.
        if index == rowCount - 1 && !timeline.filtered { onNeedMore?() }
    }

    override public func menu(for event: NSEvent) -> NSMenu? {
        guard let index = row(at: convert(event.locationInWindow, from: nil)) else { return nil }
        return actions(at: index)
    }

    func actions(at index: Int) -> NSMenu? {
        guard let commit = timeline.commit(at: index) else { return nil }
        let menu = NSMenu()
        menu.addItem(DesktopMenuItem("Review Commit") { [weak self] in
            guard let self, timeline.commit(at: index)?.id == commit.id else { return }
            choose(index)
            onOpen?()
        })
        menu.addItem(DesktopMenuItem("Copy Commit Hash") { DesktopMenuItem.copyText(commit.id) })
        return menu
    }

    override public func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        if let index = row(at: convert(event.locationInWindow, from: nil)) { choose(index) }
        if event.clickCount == 2 { onOpen?() }
    }

    override public func keyDown(with event: NSEvent) {
        switch event.specialKey {
        case .upArrow: choose(max(0, (selection ?? 0) - 1))
        case .downArrow: choose(min(rowCount - 1, (selection ?? -1) + 1))
        case .home: choose(0)
        case .end: choose(rowCount - 1)
        case .pageUp: choose(max(0, (selection ?? 0) - max(1, Int(visibleRect.height / rowHeight) - 1)))
        case .pageDown: choose(min(rowCount - 1, (selection ?? 0) + max(1, Int(visibleRect.height / rowHeight) - 1)))
        case .carriageReturn, .enter, .tab, .rightArrow: onOpen?()
        default:
            if event.charactersIgnoringModifiers == " " { onExpand?() }
            else if !tookKey(event) { super.keyDown(with: event) }
        }
    }

    @objc public func copy(_ sender: Any?) {
        guard let commit = selectedCommit else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(commit.id, forType: .string)
    }

    override func describe(_ index: Int) -> (key: String, label: String) {
        guard let commit = timeline.commit(at: index) else { return ("", "") }
        let refs = commit.refs.joined(separator: ", ")
        let parts = [commit.subject, commit.author, timeline.date(at: index), refs, String(commit.id.prefix(9))]
        return (commit.id + refs, parts.filter { !$0.isEmpty }.joined(separator: "  ·  "))
    }

    /// The color of the lines in column `column`.
    private func color(ofColumn column: Int) -> NSColor {
        let colors = theme.pinMarks.isEmpty ? [theme.text] : theme.pinMarks
        return colors[column % colors.count].withAlphaComponent(1)
    }

    override func drawRow(_ index: Int, in frame: CGRect) {
        guard let commit = timeline.commit(at: index) else { return }
        let scale = theme.scale
        let selected = index == selection
        if selected {
            let shape = NSBezierPath(roundedRect: frame.insetBy(dx: 5, dy: 1), xRadius: 7, yRadius: 7)
            NSColor.controlAccentColor.withAlphaComponent(isFocused ? 0.24 : 0.14).setFill()
            shape.fill()
            NSColor.controlAccentColor.setFill()
            NSBezierPath(roundedRect: CGRect(x: 5, y: frame.minY + 10, width: 3, height: frame.height - 20), xRadius: 1.5, yRadius: 1.5).fill()
        }
        let start = textStart
        if showsGraph, let row = timeline.graph(at: index) {
            let step = max(0, start - 14 * scale) / CGFloat(max(1, columns))
            let x = { (column: Int) in 10 * scale + (CGFloat(column) + 0.5) * step }
            let y = { (level: Git.GraphRow.Level) -> CGFloat in
                switch level {
                case .top: frame.minY
                case .middle: frame.midY
                case .bottom: frame.maxY
                }
            }
            for stroke in row.strokes {
                let path = NSBezierPath()
                let from = CGPoint(x: x(stroke.fromColumn), y: y(stroke.fromLevel))
                let to = CGPoint(x: x(stroke.toColumn), y: y(stroke.toLevel))
                path.move(to: from)
                if from.x == to.x {
                    path.line(to: to)
                } else {
                    let half = (to.y - from.y) / 2
                    path.curve(to: to, controlPoint1: CGPoint(x: from.x, y: from.y + half), controlPoint2: CGPoint(x: to.x, y: to.y - half))
                }
                path.lineWidth = 1.5 * scale
                // A line is the color of the column it goes down in.
                color(ofColumn: stroke.fromLevel == .middle ? stroke.toColumn : stroke.fromColumn).setStroke()
                path.stroke()
            }
            let radius = 3.5 * scale
            let dot = NSBezierPath(ovalIn: CGRect(x: x(row.column) - radius, y: frame.midY - radius, width: 2 * radius, height: 2 * radius))
            color(ofColumn: row.column).setFill()
            dot.fill()
        }
        let room = max(0, frame.width - start - 14 * scale)
        let top = CGRect(x: start, y: frame.minY + scale * 5, width: room, height: scale * 18)
        let bottom = top.offsetBy(dx: 0, dy: 19 * scale)
        let meta = theme.mono(10)
        let hashWidth = min(room, 51 * scale)
        let ref = commit.refs.first?.replacingOccurrences(of: "HEAD -> ", with: "")
        var title = top
        if let ref, room > 170 * scale {
            let size = min((ref as NSString).size(withAttributes: [.font: meta]).width + 12 * scale, room * 0.39)
            let tag = CGRect(x: top.maxX - size, y: top.minY, width: size, height: top.height)
            let accent = color(ofColumn: timeline.graph(at: index)?.column ?? 0)
            accent.withAlphaComponent(0.15).setFill()
            NSBezierPath(roundedRect: tag, xRadius: 5, yRadius: 5).fill()
            write(ref, in: tag.insetBy(dx: 5 * scale, dy: 0), color: accent, font: meta, cut: .byTruncatingTail)
            title.size.width -= size + 6 * scale
        }
        write(commit.subject, in: title, color: theme.text, font: .systemFont(ofSize: 13 * scale, weight: .medium), cut: .byTruncatingTail)
        let author = commit.author.isEmpty ? timeline.date(at: index) : room >= 190 * scale ? "\(commit.author)  ·  \(timeline.date(at: index))" : commit.author
        write(author, in: bottom.divided(atDistance: max(0, room - hashWidth - 4), from: .minXEdge).slice,
              color: theme.statusText, font: .systemFont(ofSize: 11 * scale), cut: .byTruncatingTail)
        write(String(commit.id.prefix(7)), in: bottom.divided(atDistance: hashWidth, from: .maxXEdge).slice,
              color: theme.statusText, font: meta)
    }
}

/// The files a commit changed, a row to each with a letter for what it
/// did. Return, or a double click, opens what it did to one.
@MainActor
public final class CommitFilesView: GitReviewRows {
    public var files: [Git.ChangedFile] = [] {
        didSet {
            selection = files.isEmpty ? nil : 0
            fit()
        }
    }

    var onSelect: ((Git.ChangedFile) -> Void)?

    override func choose(_ index: Int) {
        guard files.indices.contains(index) else { return }
        selection = index
        reveal(index)
        onSelect?(files[index])
    }

    /// Open what the commit did to a file.
    var onOpen: ((Git.ChangedFile) -> Void)?

    override func describe(_ index: Int) -> (key: String, label: String) {
        let file = files[index]
        let path = file.from.map { "\($0) → \(file.path)" } ?? file.path
        return (file.path, "\(file.change)  \(path)")
    }

    override var rowCount: Int { files.count }
    override var rowHeight: CGFloat { theme.scaled(23) }

    @objc public func copy(_ sender: Any?) {
        guard let selection, files.indices.contains(selection) else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(files[selection].path, forType: .string)
    }

    override public func menu(for event: NSEvent) -> NSMenu? {
        guard let index = row(at: convert(event.locationInWindow, from: nil)) else { return nil }
        return actions(at: index)
    }

    func actions(at index: Int) -> NSMenu? {
        guard files.indices.contains(index) else { return nil }
        let file = files[index]
        let menu = NSMenu()
        menu.addItem(DesktopMenuItem("Review Changes") { [weak self] in
            guard let self, files.indices.contains(index), files[index] == file else { return }
            choose(index)
        })
        if onOpen != nil {
            menu.addItem(DesktopMenuItem("Open File") { [weak self] in
                guard let self, files.indices.contains(index), files[index] == file else { return }
                onOpen?(file)
            })
        }
        menu.addItem(DesktopMenuItem("Copy Relative Path") { DesktopMenuItem.copyText(file.path) })
        return menu
    }

    private func open() {
        if let selection, files.indices.contains(selection) { onOpen?(files[selection]) }
    }

    override public func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        if let index = row(at: convert(event.locationInWindow, from: nil)) { choose(index) }
        if event.clickCount == 2 { open() }
    }

    override public func keyDown(with event: NSEvent) {
        switch event.specialKey {
        case .upArrow: if let selection { choose(selection - 1) }
        case .downArrow: if let selection { choose(selection + 1) }
        case .leftArrow: onLeave?()
        case .carriageReturn, .enter, .rightArrow: open()
        default:
            if event.charactersIgnoringModifiers == " " { onExpand?() }
            else if !tookKey(event) { super.keyDown(with: event) }
        }
    }

    override func drawRow(_ index: Int, in frame: CGRect) {
        let file = files[index]
        let scale = theme.scale
        if index == selection { pill(frame) }
        let letter = ChangesList.letter(file.change)
        write(letter, in: CGRect(x: 12 * scale, y: frame.minY, width: 16 * scale, height: frame.height), color: color(of: file.change))
        let name = file.from.map { "\($0) -> \(file.path)" } ?? file.path
        write(name, in: CGRect(x: 30 * scale, y: frame.minY, width: frame.width - 40 * scale, height: frame.height),
              color: theme.text, cut: .byTruncatingHead)
    }
}

// MARK: Blame

/// A file's lines, each beside who last changed it: the lines one
/// commit last changed, next to each other, are a run, shaded as one
/// and named at its top. Return goes to the selected line in the
/// editor, and Space shows its commit.
@MainActor
public final class BlameView: GitRowsView {
    public var sheet = BlameSheet([]) {
        didSet { fit() }
    }

    /// The file's lines, as the window has them.
    public var lines: [String] = [] {
        didSet { fit() }
    }

    /// Which line is selected, from 0.
    public var selection: Int? {
        didSet { needsDisplay = true }
    }

    /// Go to a line in the editor.
    var onGo: ((Int) -> Void)?
    /// Show a commit.
    var onShowCommit: ((String) -> Void)?

    override var rowCount: Int { lines.count }

    private var gutterWidth: CGFloat { theme.scaled(16) + width(of: 34) }
    private var numberEnd: CGFloat { gutterWidth + theme.scaled(8) + width(of: 5) }
    private var textStart: CGFloat { numberEnd + theme.scaled(14) }

    override var wantedWidth: CGFloat {
        textStart + width(of: lines.map(\.utf16.count).max() ?? 0) + theme.scaled(24)
    }

    private func showCommit() {
        guard let selection, let run = sheet.run(at: selection), run.committed else { return }
        onShowCommit?(run.commit)
    }

    override public func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        let point = convert(event.locationInWindow, from: nil)
        guard let index = row(at: point) else { return }
        selection = index
        if event.clickCount == 2 {
            if point.x < gutterWidth { showCommit() } else { onGo?(index) }
        }
    }

    override public func keyDown(with event: NSEvent) {
        switch event.specialKey {
        case .upArrow: if let selection, selection > 0 { self.selection = selection - 1; reveal(selection - 1) }
        case .downArrow:
            let next = (selection ?? -1) + 1
            if next < lines.count { selection = next; reveal(next) }
        case .carriageReturn, .enter: if let selection { onGo?(selection) }
        default:
            if event.charactersIgnoringModifiers == " " {
                showCommit()
            } else if !tookKey(event) {
                super.keyDown(with: event)
            }
        }
    }

    override func drawRow(_ index: Int, in frame: CGRect) {
        let scale = theme.scale
        // Every other run is shaded, so that one is told from the next.
        if let run = sheet.run(at: index), let number = sheet.runs.firstIndex(of: run), number % 2 == 1 {
            theme.text.withAlphaComponent(0.04).setFill()
            frame.fill()
        }
        if sheet.startsRun(index), index > 0 {
            theme.divider.withAlphaComponent(0.6).setFill()
            CGRect(x: 0, y: frame.minY, width: frame.width, height: 1).fill()
        }
        if index == selection { pill(frame) }
        let gutter = sheet.gutter(at: index)
        let first = sheet.startsRun(index)
        write(gutter, in: CGRect(x: 10 * scale, y: frame.minY, width: gutterWidth - 14 * scale, height: frame.height),
              color: first ? theme.text.withAlphaComponent(0.85) : theme.statusText, font: theme.mono(11), cut: .byTruncatingTail)
        let number = NSAttributedString(string: "\(index + 1)", attributes: [.font: font, .foregroundColor: theme.lineNumber])
        let size = number.size()
        number.draw(at: CGPoint(x: numberEnd - size.width, y: frame.midY - size.height / 2))
        write(lines[index], in: CGRect(x: textStart, y: frame.minY, width: frame.width - textStart, height: frame.height), color: theme.text)
    }
}
