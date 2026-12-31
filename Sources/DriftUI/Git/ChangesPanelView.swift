import AppKit
import DriftCore

/// What has changed in a checkout, drawn: a heading for each part
/// (conflicts, staged, changes) and a line for each file under it, with
/// a letter for what happened to it. Clicking a file selects it and a
/// double click opens it. With the keyboard, the up and down arrows
/// move, the right arrow shows the file's changes, Return opens, Space
/// stages or unstages, and Delete discards.
///
/// It is as tall as its lines, and is meant to sit in a scroll view.
@MainActor
public final class ChangesListView: NSView {
    /// A line of the list as it is drawn.
    enum DisplayLine: Equatable {
        /// A part's name, and how many files are in it.
        case heading(String, Int)
        /// The row of `changes` with this number.
        case file(Int)
        /// The heading of the repository at this place, in a list by
        /// repository.
        case repository(Int)
    }

    static let rowHeight: CGFloat = 22
    /// Space above the first line.
    private static let top: CGFloat = 4

    /// The files, and which is selected.
    public var changes = ChangesList(Git.Status(repository: false, root: "", head: Git.Head(), entries: [])) {
        didSet {
            fit()
            if changes.chosen != oldValue.chosen { onChoose?() }
        }
    }

    public var theme: EditorTheme {
        // Its lines are as tall as the look's size makes them.
        didSet { fit() }
    }

    /// How tall a line is, and the space above the first, at the look's
    /// size.
    private var rowHeight: CGFloat { theme.scaled(Self.rowHeight) }
    private var top: CGFloat { theme.scaled(Self.top) }

    /// Open the file.
    var onOpen: ((ChangesList.Row) -> Void)?
    /// Stage it if it is not staged, unstage it if it is.
    var onToggle: ((ChangesList.Row) -> Void)?
    /// Throw its changes away.
    var onDiscard: ((ChangesList.Row) -> Void)?
    /// Show its changes.
    var onShowChanges: ((ChangesList.Row) -> Void)?
    /// Give the editor the keyboard.
    var onLeave: (() -> Void)?
    /// Another repository has been chosen, in a list by repository.
    var onChoose: (() -> Void)?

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

    /// What is drawn, a line at a time: each part that has files, under
    /// its heading.
    /// In a list by repository, each repository's heading is over its
    /// own parts.
    var lines: [DisplayLine] {
        guard changes.several else { return lines(of: changes.rows.indices) }
        var lines: [DisplayLine] = []
        for repository in changes.repositories.indices {
            lines.append(.repository(repository))
            lines.append(contentsOf: self.lines(of: changes.rows.indices.filter { changes.rows[$0].repository == repository }))
        }
        return lines
    }

    private func lines(of rows: some Sequence<Int>) -> [DisplayLine] {
        var lines: [DisplayLine] = []
        let rows = Array(rows)
        for section in ChangesList.Section.allCases {
            let these = rows.filter { changes.rows[$0].section == section }
            guard !these.isEmpty else { continue }
            lines.append(.heading(section.title, these.count))
            lines.append(contentsOf: these.map(DisplayLine.file))
        }
        return lines
    }

    /// Makes the view as tall as its lines, and at least as tall as the
    /// scroll view it is in.
    private func fit() {
        let wanted = CGFloat(lines.count) * rowHeight + 2 * top
        let height = max(wanted, enclosingScrollView?.contentSize.height ?? 0)
        if frame.height != height { setFrameSize(NSSize(width: frame.width, height: height)) }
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

    // MARK: Where things are

    /// Where line number `index` is, in this view.
    func lineFrame(_ index: Int) -> CGRect {
        CGRect(x: 0, y: top + CGFloat(index) * rowHeight, width: bounds.width, height: rowHeight)
    }

    private func line(at point: CGPoint) -> DisplayLine? {
        let index = Int(((point.y - top) / rowHeight).rounded(.down))
        let lines = lines
        return point.y >= top && lines.indices.contains(index) ? lines[index] : nil
    }

    // MARK: Acting

    /// What a click at `point` does: on a file's line, selects it; on
    /// a repository's heading, chooses that repository.
    func click(at point: CGPoint) {
        switch line(at: point) {
        case let .file(row): changes.select(row)
        case let .repository(repository): changes.choose(repository)
        default: break
        }
    }

    /// Moves the selection as an arrow key would, and keeps it in view.
    func move(by delta: Int) {
        changes.move(by: delta)
        if let selection = changes.selection, let line = lines.firstIndex(of: .file(selection)) {
            scrollToVisible(lineFrame(line))
        }
    }

    /// Opens the selected file.
    func openSelected() {
        if let row = changes.selected { onOpen?(row) }
    }

    /// Stages the selected file, or unstages it if it is staged.
    func toggleSelected() {
        if let row = changes.selected { onToggle?(row) }
    }

    /// Throws away the selected file's changes: whoever does it asks
    /// first.
    func discardSelected() {
        if let row = changes.selected { onDiscard?(row) }
    }

    override public func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        click(at: convert(event.locationInWindow, from: nil))
        if event.clickCount == 2 { openSelected() }
    }

    override public func acceptsFirstMouse(for _: NSEvent?) -> Bool { true }

    override public func keyDown(with event: NSEvent) {
        switch event.specialKey {
        case .upArrow: move(by: -1)
        case .downArrow: move(by: 1)
        case .rightArrow: if let row = changes.selected { onShowChanges?(row) }
        case .carriageReturn, .enter: openSelected()
        case .delete, .backspace, .deleteForward: discardSelected()
        default:
            if event.charactersIgnoringModifiers == " " {
                toggleSelected()
            } else if event.keyCode == 53 {
                onLeave?()
            } else {
                super.keyDown(with: event)
            }
        }
    }

    // MARK: Drawing

    /// How the room on a file's line is shared between its name and
    /// the folder written after it. The name has what it needs, since
    /// it is the name that tells one file from another; the folder has
    /// what is left, or nothing if that is too little to read.
    static func share(name: CGFloat, folder: CGFloat, of room: CGFloat) -> (name: CGFloat, folder: CGFloat) {
        let named = min(name, room)
        let left = room - named - nameToFolder
        return (named, left >= leastFolder ? min(folder, left) : 0)
    }

    /// The space between a name and its folder, and the least room a
    /// folder is worth writing in.
    private static let nameToFolder: CGFloat = 8
    private static let leastFolder: CGFloat = 28

    /// The color a file's letter is drawn in: added and unknown as
    /// what is new, deleted and in conflict as what is wrong, the rest
    /// as what has changed.
    private func color(for letter: String) -> NSColor {
        switch letter {
        case "A", "?": theme.problemMarks.indices.contains(2) ? theme.problemMarks[2] : theme.text
        case "D", "U": theme.problemMarks.first ?? theme.text
        default: theme.problemMarks.indices.contains(1) ? theme.problemMarks[1] : theme.text
        }
    }

    override public func draw(_ dirty: NSRect) {
        let focused = window?.firstResponder === self
        let style = NSMutableParagraphStyle()
        style.lineBreakMode = .byTruncatingMiddle
        let fromTheFront = NSMutableParagraphStyle()
        fromTheFront.lineBreakMode = .byTruncatingHead
        // Everything across a line is as much bigger as its height.
        let scale = theme.scale
        for (index, line) in lines.enumerated() {
            let frame = lineFrame(index)
            guard frame.intersects(dirty) else { continue }
            switch line {
            case let .heading(title, count):
                let text = NSAttributedString(string: "\(title)  \(count)", attributes: [
                    .font: theme.mono(11), .foregroundColor: theme.statusText,
                ])
                text.draw(at: CGPoint(x: 12 * scale, y: frame.midY - text.size().height / 2 + scale))
            case let .repository(number):
                // Its name, and where its checkout is; the one chosen,
                // which a commit goes to, in the text's own color.
                let repository = changes.repositories[number]
                let chosen = number == changes.chosen
                let text = NSMutableAttributedString(string: repository.title, attributes: [
                    .font: theme.mono(11), .foregroundColor: chosen ? theme.text : theme.text.withAlphaComponent(0.75),
                ])
                text.append(NSAttributedString(string: "  \(repository.summary)", attributes: [
                    .font: theme.mono(11), .foregroundColor: theme.statusText,
                ]))
                let room = CGRect(x: 8 * scale, y: frame.midY - text.size().height / 2, width: max(0, frame.width - 16 * scale), height: text.size().height)
                text.draw(with: room, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine])
            case let .file(number):
                let row = changes.rows[number]
                if number == changes.selection {
                    let pill = NSBezierPath(
                        roundedRect: frame.insetBy(dx: 5 * scale, dy: 1), xRadius: 5 * scale, yRadius: 5 * scale
                    )
                    theme.text.withAlphaComponent(focused ? 0.16 : 0.09).setFill()
                    pill.fill()
                }
                let letter = NSAttributedString(string: row.letter, attributes: [
                    .font: theme.mono(12), .foregroundColor: color(for: row.letter),
                ])
                let height = letter.size().height
                letter.draw(at: CGPoint(x: 14 * scale, y: frame.midY - height / 2))
                // The name, and fainter after it the folder it is in:
                // cut at its front, where folders are most alike.
                let name = NSAttributedString(string: row.name, attributes: [
                    .font: theme.mono(12), .foregroundColor: theme.text.withAlphaComponent(0.9), .paragraphStyle: style,
                ])
                let folder = NSAttributedString(string: row.folder, attributes: [
                    .font: theme.mono(11), .foregroundColor: theme.statusText, .paragraphStyle: fromTheFront,
                ])
                let start = 32 * scale
                let room = Self.share(
                    name: ceil(name.size().width), folder: ceil(folder.size().width), of: max(0, frame.maxX - start - 10 * scale)
                )
                name.draw(in: CGRect(x: start, y: frame.midY - height / 2, width: room.name, height: height))
                if room.folder > 0 {
                    folder.draw(in: CGRect(
                        x: start + room.name + Self.nameToFolder, y: frame.midY - height / 2 + scale, width: room.folder,
                        height: height
                    ))
                }
            }
        }
    }
}

/// The changes panel: down the left of a window on a folder, in the
/// tree's place. A line for a commit's message with the button that
/// commits, one line on where the checkout is, and the list of what has
/// changed.
///
/// It holds what was typed and says what was pressed. Asking git is the
/// window's business.
@MainActor
public final class ChangesPanelView: NSView, NSTextFieldDelegate {
    private let messageBox: BoxedField
    /// What to say of the commit.
    public var messageField: NSTextField { messageBox.field }
    public let commitButton: ChipButton
    let historyButton = GitWorkspaceView.icon("clock.arrow.circlepath", "Browse Git history")
    /// Where the checkout is: "main, 2 ahead, 3 changed".
    public let summaryLabel = NSTextField(labelWithString: "")
    /// What has changed.
    public let list: ChangesListView
    private let scroll = NSScrollView()

    /// Commit what is staged with the message.
    var onCommit: (() -> Void)?
    /// Give the editor the keyboard.
    var onLeave: (() -> Void)?

    public var theme: EditorTheme {
        didSet {
            messageBox.theme = theme
            commitButton.theme = theme
            list.theme = theme
            restyleSummary()
            needsDisplay = true
        }
    }

    /// How tall the summary is, which the look says.
    private var summaryHeight: NSLayoutConstraint?

    private func restyleSummary() {
        summaryLabel.font = theme.mono(11)
        summaryLabel.textColor = theme.statusText
        summaryHeight?.constant = theme.scaled(14)
    }

    public init(theme: EditorTheme) {
        self.theme = theme
        messageBox = BoxedField(placeholder: "Message for a commit", theme: theme)
        messageBox.takesLines = true
        commitButton = ChipButton("Commit", tip: "Commit what is staged", theme: theme)
        list = ChangesListView(theme: theme)
        super.init(frame: .zero)

        summaryLabel.lineBreakMode = .byTruncatingTail
        summaryLabel.translatesAutoresizingMaskIntoConstraints = false
        summaryLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

        list.autoresizingMask = [.width]
        scroll.documentView = list
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.scrollerStyle = .overlay
        scroll.translatesAutoresizingMaskIntoConstraints = false

        historyButton.translatesAutoresizingMaskIntoConstraints = false
        for view in [messageBox, commitButton, summaryLabel, historyButton, scroll] { addSubview(view) }
        commitButton.target = self
        commitButton.action = #selector(commitPressed(_:))
        messageField.delegate = self

        let edge: CGFloat = 10
        let summaryHeight = summaryLabel.heightAnchor.constraint(equalToConstant: 14)
        self.summaryHeight = summaryHeight
        restyleSummary()
        NSLayoutConstraint.activate([
            messageBox.topAnchor.constraint(equalTo: topAnchor, constant: 8),
            messageBox.leadingAnchor.constraint(equalTo: leadingAnchor, constant: edge),
            commitButton.leadingAnchor.constraint(equalTo: messageBox.trailingAnchor, constant: 6),
            commitButton.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -edge),
            commitButton.centerYAnchor.constraint(equalTo: messageBox.centerYAnchor),

            summaryLabel.topAnchor.constraint(equalTo: messageBox.bottomAnchor, constant: 8),
            summaryLabel.leadingAnchor.constraint(equalTo: leadingAnchor, constant: edge + 2),
            summaryLabel.trailingAnchor.constraint(equalTo: historyButton.leadingAnchor, constant: -4),
            historyButton.centerYAnchor.constraint(equalTo: summaryLabel.centerYAnchor),
            historyButton.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -6),
            historyButton.widthAnchor.constraint(equalToConstant: 24),
            historyButton.heightAnchor.constraint(equalToConstant: 20),
            summaryHeight,

            scroll.topAnchor.constraint(equalTo: summaryLabel.bottomAnchor, constant: 4),
            scroll.leadingAnchor.constraint(equalTo: leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -1),
            scroll.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        // A panel with no width yet must not show its insides.
        clipsToBounds = true
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override public func draw(_ dirty: NSRect) {
        // The line between the panel and the panes.
        theme.divider.withAlphaComponent(0.6).setFill()
        NSRect(x: bounds.maxX - 1, y: dirty.minY, width: 1, height: dirty.height).fill()
    }

    /// Shows how the repository stands: what has changed, and where
    /// the checkout is. Nil, or a status of no repository, is a folder
    /// that is in none.
    func show(_ status: Git.Status?) {
        historyButton.isEnabled = status?.repository == true
        list.onChoose = nil
        guard let status, status.repository, let summary = status.summary else {
            list.changes.update(Git.Status(repository: false, root: "", head: Git.Head(), entries: []))
            summaryLabel.stringValue = "This folder is not in a git repository"
            return
        }
        list.changes.update(status)
        summaryLabel.stringValue = status.entries.isEmpty ? "\(summary), nothing changed" : summary
    }

    /// Shows how the repositories of a window of several folders
    /// stand, a section to each. While none is chosen, the one at
    /// `front` (the folder in front's) is, or else the first.
    func show(repositories: [FolderRepository], front: String?) {
        historyButton.isEnabled = front != nil
        list.changes.update(repositories: repositories)
        if list.changes.chosen == nil, !repositories.isEmpty {
            list.changes.choose(repositories.firstIndex { $0.root == front } ?? 0)
        }
        list.onChoose = { [weak self] in self?.sayWhereCommitsGo() }
        sayWhereCommitsGo()
    }

    /// In a window of several folders, the line over the list says
    /// which repository a commit goes to.
    private func sayWhereCommitsGo() {
        let changes = list.changes
        guard changes.several else { return }
        if let chosen = changes.chosen, changes.repositories.indices.contains(chosen) {
            summaryLabel.stringValue = "Commits go to \(changes.repositories[chosen].title)"
        } else {
            summaryLabel.stringValue = "No folder of this window is in a git repository"
        }
    }

    /// Puts the keyboard in the list, on a file.
    func enterList() {
        window?.makeFirstResponder(list)
        if list.changes.selection == nil { list.move(by: 1) }
    }

    @objc private func commitPressed(_: Any?) {
        onCommit?()
    }

    /// Sets what the message says, and fits the field to its lines.
    func setMessage(_ message: String) {
        messageField.stringValue = message
        messageBox.fitLines()
    }

    /// The field grows and shrinks with the lines typed.
    public func controlTextDidChange(_: Notification) {
        messageBox.fitLines()
    }

    /// Return commits, and Option-Return starts the message's next
    /// line; the down arrow goes into the list from its last line;
    /// Escape gives the editor the keyboard.
    public func control(_: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        switch NSStringFromSelector(selector) {
        case "insertNewline:":
            onCommit?()
            return true
        case "moveDown:":
            let text = textView.string as NSString
            let caret = textView.selectedRange().location
            guard text.range(of: "\n", range: NSRange(location: caret, length: text.length - caret)).location == NSNotFound
            else { return false }
            enterList()
            return true
        case "cancelOperation:":
            onLeave?()
            return true
        default:
            return false
        }
    }
}
