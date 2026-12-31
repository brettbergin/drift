import AppKit
import DriftCore

/// The list scrolls independently of the checkout and the commit composer.
/// A draft follows its checkout even if the user changes repositories
/// while a commit is being made.
@MainActor
public final class ChangesPanelView: NSView, NSSearchFieldDelegate {
    public let messageField = NSTextField()
    public let commitButton: ChipButton
    public let summaryLabel = NSTextField(labelWithString: "")
    public let list: ChangesListView
    let search = NSSearchField()
    let historyButton = GitWorkspaceView.icon("clock.arrow.circlepath", "Browse Git history")
    let refreshButton = GitWorkspaceView.icon("arrow.clockwise", "Refresh changes")
    let hint = NSTextField(labelWithString: "")
    let empty = NSTextField(wrappingLabelWithString: "")
    private let receipt = GitWorkspaceView.icon("arrow.up.forward.square", "View commit")
    private let branch = NSImageView()
    private let scroll = NSScrollView()
    private var box = CGRect.zero
    private var branchName: String?
    private var fullSummary = ""
    private var messageFont: NSFont { .systemFont(ofSize: 12 * theme.scale) }
    private var drafts: [String: String] = [:]
    private var target: String?
    private var front: String?
    private var committing = Set<String>()
    private var stagingRoot: String?
    private var staging: Bool { stagingRoot != nil }
    private var notice: (message: String, error: Bool, id: String?)?
    var onReviewCommit: ((String) -> Void)?
    var onCommit: (() -> Void)?
    var onLeave: (() -> Void)?
    var onRefresh: (() -> Void)?
    var onReload: (() -> Void)?

    public var theme: EditorTheme {
        didSet { list.theme = theme; style() }
    }

    public init(theme: EditorTheme) {
        self.theme = theme
        list = ChangesListView(theme: theme)
        commitButton = ChipButton("Commit", theme: theme)
        super.init(frame: .zero)
        clipsToBounds = true
        branch.image = NSImage(systemSymbolName: "arrow.triangle.branch", accessibilityDescription: "Checkout")
        summaryLabel.lineBreakMode = .byTruncatingMiddle
        search.controlSize = .small
        search.placeholderString = "Filter files"
        search.setAccessibilityLabel("Filter changed files by path")
        search.sendsSearchStringImmediately = true
        search.delegate = self
        list.autoresizingMask = [.width]
        list.onChoose = { [weak self] in self?.chooseRepository() }
        list.onMessage = { [weak self] in
            guard let self else { return }
            window?.makeFirstResponder(messageField)
        }
        scroll.documentView = list
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.scrollerStyle = .overlay
        empty.alignment = .center
        messageField.isBordered = false
        messageField.drawsBackground = false
        messageField.focusRingType = .none
        messageField.usesSingleLineMode = false
        messageField.cell?.isScrollable = false
        messageField.cell?.wraps = true
        messageField.lineBreakMode = .byWordWrapping
        messageField.setAccessibilityLabel("Commit message")
        messageField.delegate = self
        hint.lineBreakMode = .byTruncatingTail
        commitButton.translatesAutoresizingMaskIntoConstraints = true
        receipt.target = self
        receipt.action = #selector(viewCommit(_:))
        commitButton.target = self
        commitButton.action = #selector(commitPressed(_:))
        refreshButton.target = self
        refreshButton.action = #selector(refreshPressed(_:))
        for view in [branch, summaryLabel, refreshButton, historyButton, search, scroll, empty, messageField, hint, receipt, commitButton] as [NSView] {
            addSubview(view)
        }
        style()
    }

    @available(*, unavailable)
    public required init?(coder: NSCoder) { fatalError() }

    override public var isFlipped: Bool { true }

    private func style() {
        let dark = (theme.background.usingColorSpace(.sRGB)?.brightnessComponent ?? 0) < 0.5
        appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
        commitButton.theme = theme
        commitButton.layer?.cornerRadius = 7 * theme.scale
        summaryLabel.font = .systemFont(ofSize: 11 * theme.scale, weight: .semibold)
        search.font = .systemFont(ofSize: 12 * theme.scale)
        summaryLabel.textColor = theme.text
        hint.font = .systemFont(ofSize: theme.scaled(11))
        empty.font = .systemFont(ofSize: theme.scaled(12), weight: .medium)
        empty.textColor = theme.statusText
        branch.contentTintColor = theme.statusText
        for button in [historyButton, refreshButton, receipt] { button.contentTintColor = theme.statusText }
        messageField.font = messageFont
        messageField.textColor = theme.text
        messageField.placeholderAttributedString = NSAttributedString(
            string: "Commit message", attributes: [.foregroundColor: theme.statusText, .font: messageFont]
        )
        updateControls()
    }

    func show(_ status: Git.Status?) {
        branchName = status?.head.branch
        front = status?.repository == true ? status?.root : nil
        list.changes.update(status ?? Git.Status(repository: false, root: "", head: Git.Head(), entries: []))
        if let status, let summary = status.summary {
            summaryLabel.stringValue = status.entries.isEmpty ? "\(summary), nothing changed" : summary
        } else {
            summaryLabel.stringValue = "This folder is not in a git repository"
        }
        fullSummary = summaryLabel.stringValue
        chooseRepository()
        refreshed()
    }

    func show(repositories: [FolderRepository], front: String?) {
        self.front = front
        branchName = nil
        list.changes.update(repositories: repositories)
        if list.changes.chosen == nil, !repositories.isEmpty {
            list.changes.choose(repositories.firstIndex { $0.root == front } ?? 0)
        }
        chooseRepository()
        refreshed()
    }

    private func refreshed() {
        if let selected = list.changes.selection, list.outline.line(for: selected) == nil {
            list.changes.select(nil)
        }
        updateControls()
        onRefresh?()
    }

    private func chooseRepository() {
        let changes = list.changes
        var next = front
        if changes.several {
            if let chosen = changes.chosen, changes.repositories.indices.contains(chosen) {
                let repo = changes.repositories[chosen]
                next = repo.root
                summaryLabel.stringValue = "Commits go to \(repo.title)"
            } else {
                next = nil
                summaryLabel.stringValue = "No folder of this window is in a git repository"
            }
        }
        if next != target {
            if let target { drafts[target] = messageField.stringValue }
            target = next
            notice = nil
            messageField.stringValue = next.flatMap { drafts[$0] } ?? ""
        }
        summaryLabel.toolTip = target.map { summaryLabel.stringValue + "\n" + $0 } ?? summaryLabel.stringValue
        historyButton.isEnabled = target != nil && target == front
        historyButton.toolTip = target == front ? "Browse Git history" : "Open a file in this repository to browse its history"
        updateControls()
    }

    private var staged: Int { list.outline.staged[list.changes.chosen ?? 0, default: 0] }
    private var conflicts: Int { list.outline.conflicts[list.changes.chosen ?? 0, default: 0] }
    private var sending: Bool { target.map { committing.contains($0) } ?? false }
    private var hasMessage: Bool { !messageField.stringValue.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    private func updateControls() {
        let inRepo = target != nil
        let clean = list.changes.rows.isEmpty
        let ready = inRepo && !sending && !staging && conflicts == 0 && staged > 0
        let title = staged > 0 ? "Commit \(staged) \(staged == 1 ? "file" : "files")" : "Commit"
        commitButton.title = sending ? "Committing…" : title
        commitButton.setAccessibilityLabel(commitButton.title)
        commitButton.isEnabled = ready && hasMessage
        let enabled = commitButton.isEnabled
        let fill = enabled ? NSColor(srgbRed: 0.16, green: 0.41, blue: 0.84, alpha: 1) : theme.text.withAlphaComponent(0.09)
        commitButton.layer?.backgroundColor = fill.cgColor
        commitButton.contentTintColor = enabled ? .white : theme.statusText
        commitButton.attributedTitle = NSAttributedString(string: commitButton.title, attributes: [
            .foregroundColor: enabled ? NSColor.white : theme.statusText, .font: NSFont.systemFont(ofSize: 13 * theme.scale, weight: .semibold),
        ])
        messageField.isEnabled = inRepo
        list.busy = sending || staging
        search.isEnabled = inRepo
        let text: String
        if sending { text = "Committing staged changes…" }
        else if staging { text = "Updating staged files…" }
        else if let notice { text = notice.message }
        else if conflicts > 0 { text = "Resolve conflicts before committing" }
        else if staged == 0 { text = clean ? "No staged changes" : "Stage files with + or Space" }
        else if list.outline.filtered { text = "Commit includes all staged files" }
        else { text = "↩ Commit   ·   ⌥↩ New line" }
        receipt.isHidden = notice?.id == nil || front != target || sending || staging
        hint.stringValue = text
        hint.toolTip = text
        hint.textColor = notice?.error == true ? theme.problemMarks.first ?? theme.text : theme.statusText
        commitButton.toolTip = ready ? "Commit all staged files with Return. Option-Return adds a new line." : text
        empty.stringValue = !inRepo ? "Open a Git repository to review changes." :
            clean ? "Working tree clean" : "No matching files"
        empty.isHidden = !list.outline.files.isEmpty || (list.changes.several && !list.lines.isEmpty)
        needsDisplay = true
        needsLayout = true
    }

    func beginStaging(in root: String) -> Bool {
        guard !list.busy, root == target else { return false }
        stagingRoot = root
        notice = nil
        updateControls()
        return true
    }

    func endStaging(error: String? = nil) {
        if let error, stagingRoot == target { notice = (error, true, nil) }
        stagingRoot = nil
        updateControls()
    }

    func beginCommit(in root: String) -> Bool {
        guard !staging, committing.insert(root).inserted else { return false }
        notice = nil
        updateControls()
        return true
    }

    func endCommit(in root: String, draft: String, result: String, commit: String?) {
        committing.remove(root)
        if root == target {
            if commit != nil && messageField.stringValue == draft { messageField.stringValue = "" }
            notice = (result, commit == nil, commit)
        } else if commit != nil && drafts[root] == draft {
            drafts[root] = nil
        }
        updateControls()
    }

    func enterList() {
        window?.makeFirstResponder(list)
        if list.changes.selection == nil { list.move(by: 1) }
    }

    @objc private func viewCommit(_ sender: NSButton) {
        if target == front, let id = notice?.id { onReviewCommit?(id) }
    }

    @objc private func commitPressed(_: Any?) { onCommit?() }
    @objc private func refreshPressed(_: Any?) {
        notice = nil
        updateControls()
        onReload?()
    }

    func setMessage(_ message: String) {
        messageField.stringValue = message
        notice = nil
        updateControls()
    }

    public func controlTextDidChange(_ notification: Notification) {
        if notification.object as? NSControl === search {
            list.filter(search.stringValue)
        } else { notice = nil }
        updateControls()
    }

    public func controlTextDidBeginEditing(_ notification: Notification) { needsDisplay = true }
    public func controlTextDidEndEditing(_ notification: Notification) { needsDisplay = true }

    public func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        let command = NSStringFromSelector(selector)
        if control === search {
            switch command {
            case "insertNewline:", "moveDown:": enterList()
            case "cancelOperation:":
                if search.stringValue.isEmpty { window?.makeFirstResponder(list) }
                else { search.stringValue = ""; list.filter(""); updateControls() }
            default: return false
            }
            return true
        }
        switch command {
        case "insertNewline:":
            if NSApp.currentEvent?.modifierFlags.contains(.shift) == true {
                textView.insertNewlineIgnoringFieldEditor(nil)
            } else if commitButton.isEnabled { onCommit?() }
        case "moveDown:":
            let caret = textView.selectedRange().location
            let text = textView.string as NSString
            if caret < text.length {
                if text.range(of: "\n", range: NSRange(location: caret, length: text.length - caret)).location != NSNotFound {
                    return false
                }
                if let layout = textView.layoutManager, let container = textView.textContainer {
                    layout.ensureLayout(for: container)
                    let glyph = layout.glyphIndexForCharacter(at: caret)
                    let line = layout.lineFragmentRect(forGlyphAt: glyph, effectiveRange: nil)
                    if line.maxY + 1 < layout.usedRect(for: container).maxY { return false }
                }
            }
            enterList()
        case "cancelOperation:": onLeave?()
        default: return false
        }
        return true
    }

    override public func layout() {
        super.layout()
        let w = max(0, bounds.width - 1), h = bounds.height
        let small = h < theme.scaled(310)
        let inset: CGFloat = w < 205 ? 7 : 11
        let room = max(0, w - 2 * inset)
        let line = ceil(NSLayoutManager().defaultLineHeight(for: messageFont))
        let fieldWidth = max(1, room - 12)
        let measured = messageField.cell?.cellSize(forBounds: NSRect(x: 0, y: 0, width: fieldWidth, height: 10000)).height ?? line
        let fieldHeight = min(max(line, ceil(measured)), max(line, min(line * 7, floor(h * 0.28 / line) * line)))
        let pad: CGFloat = small ? 4 : 7
        let boxHeight = max(fieldHeight, small ? line : line * 3) + 2 * pad
        let top = max(small ? 32 : 39, theme.scaled(24))
        let labelHeight = max(20, theme.scaled(16))
        branch.frame = NSRect(x: inset, y: (top - 16) / 2, width: 16, height: 16)
        refreshButton.frame = NSRect(x: w - inset - 48, y: (top - 24) / 2, width: 24, height: 24)
        historyButton.frame = NSRect(x: w - inset - 22, y: (top - 24) / 2, width: 24, height: 24)
        summaryLabel.frame = NSRect(x: inset + 22, y: (top - labelHeight) / 2, width: max(0, room - 74), height: labelHeight)
        if let branchName, let font = summaryLabel.font {
            let width = (fullSummary as NSString).size(withAttributes: [.font: font]).width
            let label = width + 4 > summaryLabel.frame.width ? branchName : fullSummary
            if summaryLabel.stringValue != label { summaryLabel.stringValue = label }
        }
        search.frame = NSRect(x: inset, y: top, width: room, height: max(24, theme.scaled(20)))
        let buttonHeight = max(30, commitButton.intrinsicContentSize.height + theme.scaled(6))
        commitButton.frame = NSRect(x: inset, y: h - buttonHeight - 9, width: room, height: buttonHeight)
        hint.isHidden = small && notice == nil
        let hintHeight: CGFloat = hint.isHidden ? 0 : labelHeight
        hint.frame = NSRect(x: inset + 1, y: commitButton.frame.minY - hintHeight,
                            width: max(0, room - (receipt.isHidden ? 2 : 25)), height: hintHeight)
        receipt.frame = NSRect(x: w - inset - 22, y: hint.frame.minY, width: 22, height: hintHeight)
        box = NSRect(x: inset, y: hint.frame.minY - boxHeight - 5, width: room, height: boxHeight)
        messageField.frame = NSRect(x: inset + 6, y: box.minY + pad, width: fieldWidth, height: fieldHeight)
        let listTop = search.frame.maxY + 5
        scroll.frame = NSRect(x: 0, y: listTop, width: w, height: max(0, box.minY - listTop - 14))
        empty.frame = NSRect(x: inset, y: scroll.frame.minY + max(0, (scroll.frame.height - 38) / 2), width: room, height: min(42, scroll.frame.height))
        needsDisplay = true
    }

    override public func mouseDown(with event: NSEvent) {
        if box.contains(convert(event.locationInWindow, from: nil)) { window?.makeFirstResponder(messageField) }
        else { super.mouseDown(with: event) }
    }

    override public func draw(_ dirty: NSRect) {
        theme.background.withAlphaComponent(1).setFill()
        dirty.fill()
        theme.text.withAlphaComponent(0.055).setFill()
        dirty.fill()
        theme.divider.withAlphaComponent(0.6).setFill()
        NSRect(x: bounds.maxX - 1, y: dirty.minY, width: 1, height: dirty.height).fill()
        NSRect(x: 0, y: box.minY - 10, width: bounds.width, height: 1).fill()
        let shape = NSBezierPath(roundedRect: box, xRadius: 7, yRadius: 7)
        theme.text.withAlphaComponent(0.07).setFill()
        shape.fill()
        if messageField.currentEditor() != nil {
            NSColor.controlAccentColor.setStroke()
            shape.stroke()
        }
    }
}
