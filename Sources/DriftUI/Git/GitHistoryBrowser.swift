import AppKit
import DriftCore

/// A single selection drives the commit header, file list and read-only patch.
@MainActor
final class GitHistoryBrowser: NSView, NSSearchFieldDelegate {
    let log: GitLogView
    let files: CommitFilesView
    let diff: DiffView
    let message = NSTextView()
    let search = NSSearchField()
    let count = NSTextField(labelWithString: "")
    let earlier = NSButton(title: "Load older", target: nil, action: nil)
    let path = NSTextField(labelWithString: "")
    let author = NSTextField(labelWithString: "")
    let fileCount = NSTextField(labelWithString: "")
    let hashButton = NSButton(title: "", target: nil, action: nil)
    let expand = GitWorkspaceView.icon("arrow.up.left.and.arrow.down.right", "Expand diff")
    let parents = GitWorkspaceView.icon("arrow.turn.up.left", "View parent commit")
    let fileHistory = GitWorkspaceView.icon("clock.arrow.circlepath", "Show history of this file")
    let openFile = GitWorkspaceView.icon("arrow.up.forward.square", "Open the current file at this change")
    let copyPath = GitWorkspaceView.icon("doc.on.doc", "Copy file path")
    let delta = NSTextField(labelWithString: "")
    private let inspect = NSButton(title: "Details", target: nil, action: nil)
    private let commits = GitWorkspaceView.icon("chevron.backward", "Return to commits")
    private var readingFiles = false
    private var displayedCommit: Git.Commit?
    private var compact: Bool { stacked && bounds.height < 375 * layoutScale }
    let empty = NSTextField(wrappingLabelWithString: "")
    private let handle = SidebarHandleView()
    private let list = NSScrollView()
    private let text = NSScrollView()
    private let changed = NSScrollView()
    private let patch = NSScrollView()
    private var split: CGFloat = 0
    private var start: CGFloat = 0
    private var divider: CGFloat = 0
    private(set) var expanded = false
    // Keep the native buttons reachable when text is small. At larger
    // sizes switch to stacked or single-column review sooner.
    private var layoutScale: CGFloat { max(1, theme.scale) }
    private var stacked: Bool { bounds.width < 635 * layoutScale }
    private var theme: EditorTheme { log.theme }

    var onFilter: ((String) -> Void)?
    var onMore: (() -> Void)?
    var onParent: ((String) -> Void)?
    var onFileHistory: (() -> Void)?
    var onOpenFile: (() -> Void)?

    init(theme: EditorTheme) {
        log = GitLogView(theme: theme)
        files = CommitFilesView(theme: theme)
        diff = DiffView(theme: theme)
        super.init(frame: .zero)
        clipsToBounds = true
        message.isEditable = false
        message.isSelectable = true
        message.isRichText = false
        message.drawsBackground = false
        message.textContainerInset = NSSize(width: 7, height: 2)
        message.isVerticallyResizable = true
        message.textContainer?.widthTracksTextView = true
        for (scroll, view) in [(list, log as NSView), (changed, files), (patch, diff), (text, message)] {
            scroll.drawsBackground = false
            scroll.hasVerticalScroller = true
            scroll.hasHorizontalScroller = scroll === patch
            scroll.autohidesScrollers = true
            scroll.scrollerStyle = .overlay
            view.autoresizingMask = [.width]
            scroll.documentView = view
            addSubview(scroll)
        }
        log.setAccessibilityLabel("Commits")
        message.setAccessibilityLabel("Commit message")
        files.setAccessibilityLabel("Changed files")
        diff.setAccessibilityLabel("Selected file diff")
        search.placeholderString = "Filter commits, people, refs or SHA"
        search.setAccessibilityLabel("Filter loaded commits")
        search.sendsSearchStringImmediately = true
        search.delegate = self
        search.controlSize = .small
        for label in [author, count, path, fileCount, delta, empty] {
            label.lineBreakMode = .byTruncatingTail
            addSubview(label)
        }
        path.lineBreakMode = .byTruncatingMiddle
        empty.alignment = .center
        empty.lineBreakMode = .byWordWrapping
        hashButton.image = NSImage(systemSymbolName: "doc.on.doc", accessibilityDescription: nil)
        hashButton.imagePosition = .imageTrailing
        hashButton.isBordered = false
        earlier.controlSize = .small
        earlier.bezelStyle = .accessoryBarAction
        inspect.controlSize = .small
        inspect.bezelStyle = .accessoryBarAction
        for button in [hashButton, earlier, expand, parents, copyPath, fileHistory, openFile, inspect, commits] {
            button.target = self
            button.action = #selector(pressed(_:))
            addSubview(button)
        }
        addSubview(search)
        handle.onBegin = { [weak self] in
            guard let self else { return }
            start = divider
        }
        handle.onDrag = { [weak self] distance in
            guard let self else { return }
            split = max(1, start + distance)
            needsLayout = true
        }
        addSubview(handle)
        restyle(theme)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override var isFlipped: Bool { true }

    private let zoom = ControlZoom()

    func restyle(_ theme: EditorTheme) {
        let old = self.theme.scale
        if !delta.stringValue.isEmpty && old != theme.scale {
            let stats = NSMutableAttributedString(attributedString: delta.attributedStringValue)
            ControlZoom.resizeFonts(in: stats, from: old, to: theme.scale)
            delta.attributedStringValue = stats
        }
        for label in [count, author, fileCount, empty] {
            label.font = .systemFont(ofSize: 11 * theme.scale, weight: .medium)
        }
        path.font = theme.mono(11)
        hashButton.font = theme.mono(11)
        for control in [search, earlier, inspect] as [NSControl] { zoom.apply(theme.scale, to: control) }
        for view in [log as GitRowsView, files, diff] { view.theme = theme }
        showMetadata(displayedCommit)
        let selection = message.selectedRange()
        let origin = text.contentView.bounds.origin
        showMessage(message.string)
        message.setSelectedRange(selection)
        text.contentView.scroll(to: origin)
        for label in [count, author, fileCount, empty] { label.textColor = theme.statusText }
        path.textColor = theme.text
        for button in [expand, parents, copyPath, fileHistory, openFile, commits] { button.contentTintColor = theme.statusText }
        needsLayout = true
        needsDisplay = true
    }

    private func copy(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }

    @objc private func pressed(_ sender: NSButton) {
        if sender === fileHistory { onFileHistory?() }
        if sender === openFile { onOpenFile?() }
        if sender === earlier { onMore?() }
        if sender === inspect { log.onOpen?() }
        if sender === commits { focusLog() }
        if sender === hashButton, let commit = log.selectedCommit { copy(commit.id) }
        if sender === copyPath { copy(path.stringValue) }
        if sender === expand { setExpanded(!expanded) }
        if sender === parents, let ids = displayedCommit?.parents, let first = ids.first {
            if ids.count == 1 { onParent?(first); return }
            let menu = NSMenu()
            for (index, id) in ids.enumerated() {
                let item = menu.addItem(withTitle: "Parent \(index + 1)   \(id.prefix(9))", action: #selector(parent(_:)), keyEquivalent: "")
                item.representedObject = id
                item.target = self
            }
            menu.popUp(positioning: nil, at: NSPoint(x: 0, y: parents.bounds.height), in: parents)
        }
    }

    @objc private func parent(_ item: NSMenuItem) {
        if let id = item.representedObject as? String { onParent?(id) }
    }

    func focusLog() {
        readingFiles = false
        needsLayout = true
        layoutSubtreeIfNeeded()
        window?.makeFirstResponder(log)
    }

    func focusFiles() {
        readingFiles = true
        needsLayout = true
        layoutSubtreeIfNeeded()
        window?.makeFirstResponder(files)
    }

    func setExpanded(_ value: Bool) {
        guard expanded != value else { return }
        if value && !expand.isEnabled { return }
        expanded = value
        readingFiles = true
        let tip = expanded ? "Return to commit" : "Expand diff"
        expand.toolTip = tip
        expand.setAccessibilityLabel(tip)
        let icon = expanded ? "arrow.down.right.and.arrow.up.left" : "arrow.up.left.and.arrow.down.right"
        expand.image = NSImage(systemSymbolName: icon, accessibilityDescription: tip)
        needsLayout = true
        layoutSubtreeIfNeeded()
        window?.makeFirstResponder(expanded ? diff : files)
    }

    func controlTextDidChange(_ notification: Notification) {
        onFilter?(search.stringValue)
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        switch NSStringFromSelector(selector) {
        case "insertNewline:", "moveDown:":
            window?.makeFirstResponder(log)
            if let selection = log.selection { log.reveal(selection) }
        case "cancelOperation:":
            if search.stringValue.isEmpty { window?.makeFirstResponder(log) }
            else { search.stringValue = ""; onFilter?("") }
        default: return false
        }
        return true
    }

    func selectCommit(_ commit: Git.Commit?, note: String = "") {
        setExpanded(false)
        files.files = []
        fileCount.stringValue = ""
        path.stringValue = ""
        path.toolTip = nil
        showMetadata(commit)
        showMessage(commit?.subject ?? "")
        showPatch(nil, note: note)
    }

    func showMetadata(_ commit: Git.Commit?) {
        displayedCommit = commit
        hashButton.attributedTitle = NSAttributedString(string: commit.map { String($0.id.prefix(8)) } ?? "",
                                                        attributes: [.font: theme.mono(11, weight: .medium),
                                                                     .foregroundColor: theme.text])
        hashButton.toolTip = commit.map { "Copy commit ID  \($0.id)" }
        parents.isEnabled = commit?.parents.isEmpty == false
        author.stringValue = commit.map { "\($0.author)  ·  \(Git.day($0.time))" } ?? ""
        author.toolTip = commit.map { "\($0.author) <\($0.email)>\n\($0.refs.joined(separator: ", "))" }
    }

    func showMessage(_ value: String) {
        let body = NSMutableAttributedString(string: value, attributes: [
            .font: NSFont.systemFont(ofSize: theme.scaled(12)), .foregroundColor: theme.statusText
        ])
        if let subject = value.split(separator: "\n", maxSplits: 1, omittingEmptySubsequences: false).first {
            body.addAttributes([.font: NSFont.systemFont(ofSize: theme.scaled(14), weight: .semibold),
                                .foregroundColor: theme.text], range: NSRange(location: 0, length: subject.utf16.count))
        }
        message.textStorage?.setAttributedString(body)
        message.scrollToBeginningOfDocument(nil)
    }

    func showPatch(_ sheet: DiffSheet?, note: String = "") {
        empty.stringValue = note
        empty.isHidden = note.isEmpty
        delta.stringValue = ""
        if let sheet {
            diff.sheet = sheet
            let plus = sheet.rows.lazy.filter { $0.kind == .added }.count
            let minus = sheet.rows.lazy.filter { $0.kind == .removed }.count
            let stats = NSMutableAttributedString()
            for (number, change) in [("+\(plus)", Git.Change.added), ("−\(minus)", Git.Change.deleted)] {
                stats.append(NSAttributedString(string: number + " ", attributes: [
                    .font: theme.mono(11, weight: .semibold), .foregroundColor: diff.color(of: change)
                ]))
            }
            delta.attributedStringValue = stats
            diff.scroll(.zero)
        }
        patch.isHidden = sheet == nil
        expand.isEnabled = sheet != nil
        openFile.isEnabled = sheet != nil
        copyPath.isEnabled = !path.stringValue.isEmpty
        needsLayout = true
        needsDisplay = true
    }

    override func layout() {
        super.layout()
        // Work in unzoomed points here. Rows, split dragging and native
        // views report screen points, so convert at their boundaries.
        let scale = layoutScale
        let w = bounds.width / scale, h = bounds.height / scale
        func place(_ view: NSView, _ x: CGFloat, _ y: CGFloat, _ width: CGFloat, _ height: CGFloat) {
            view.frame = NSRect(x: x * scale, y: y * scale, width: max(0, width * scale), height: max(0, height * scale))
        }
        let stacked = self.stacked
        // Leave room for whole commit rows in the stacked layout.
        let row = log.rowHeight / scale
        let rowsShown = max(1, min(4, floor((h * 0.42 - 72) / row)))
        let divider = stacked ? 72 + rowsShown * row : floor(min(w - 330, max(272, split > 0 ? split / scale : w * 0.41)))
        self.divider = divider * scale
        let left = stacked ? w : divider
        let bottom = compact ? h : stacked ? divider : h
        let x = expanded || stacked ? 0 : divider + 1
        let y = expanded || !stacked || compact ? 0 : divider + 1
        let right = w - x
        let area = h - y
        handle.isHidden = stacked || expanded
        place(handle, divider - 4, 0, 8, h)
        let hasCommit = log.selectedCommit != nil
        let listOnly = compact && !readingFiles && !expanded
        let hideList = expanded || (compact && readingFiles)
        let offerDetails = listOnly && hasCommit
        for view in [list, search, count] as [NSView] { view.isHidden = hideList }
        inspect.isHidden = !offerDetails
        place(inspect, left - 77, bottom - 27, 72, 24)
        commits.isHidden = !compact || !readingFiles || expanded
        place(commits, x + 3, y + 5, 24, 26)
        place(search, 10, 9, left - 20, 24)
        place(list, 0, 39, left, bottom - 68)
        let end = left - (offerDetails ? 73 : 0)
        place(count, 13, bottom - 22, end - (earlier.isEnabled ? 110 : 22), 16)
        place(earlier, end - 96, bottom - 27, 90, 24)
        earlier.isHidden = hideList || !earlier.isEnabled
        let hasFiles = !files.files.isEmpty && !listOnly
        let details = !expanded && !listOnly && hasCommit
        patch.isHidden = !expand.isEnabled || listOnly
        empty.isHidden = empty.stringValue.isEmpty || (listOnly && hasCommit)
        if listOnly && !empty.isHidden {
            place(empty, 10, max(40, h / 2 - 12), w - 20, 46)
        }
        for view in [author, hashButton, parents, text] as [NSView] { view.isHidden = !details }
        for view in [fileCount, changed] as [NSView] { view.isHidden = !details || !hasFiles }
        for view in [path, delta, copyPath, fileHistory, openFile, expand] as [NSView] { view.isHidden = !hasFiles }
        let authorStart: CGFloat = commits.isHidden ? 12 : 32
        place(author, x + authorStart, y + 11, right - authorStart - 132, 18)
        if listOnly { needsDisplay = true; return }
        place(hashButton, w - 125, y + 6, 92, 24)
        place(parents, w - 34, y + 6, 26, 24)
        let multiline = message.string.contains("\n")
        let body = min(multiline ? 77 : 42, area > 225 ? max(multiline ? 53 : 24, floor(area * 0.12)) : 24)
        place(text, x, y + 34, right, body)
        let tight = area < 240
        fileCount.isHidden = fileCount.isHidden || tight
        let fileY = y + body + 37
        place(fileCount, x + 12, fileY, right - 24, 17)
        let rows = max(1, min(6, floor((area - body - 155) * scale / files.rowHeight)))
        let filesHeight = hasFiles ? (min(CGFloat(files.rowCount), rows) * files.rowHeight + 2 * files.top) / scale : 0
        place(changed, x, fileY + (tight ? 0 : 19), right, filesHeight)
        let bar = expanded ? 0 : hasFiles ? changed.frame.maxY / scale + 4 : hasCommit ? text.frame.maxY / scale : y
        let stats = min(right * 0.24, delta.intrinsicContentSize.width / scale + 5)
        openFile.isHidden = !hasFiles || right < 305
        fileHistory.isHidden = !hasFiles || right < 275
        let actions: CGFloat = fileHistory.isHidden ? 61 : openFile.isHidden ? 89 : 117
        place(path, x + 12, bar + 8, right - stats - actions - 17, 18)
        place(delta, w - stats - actions, bar + 8, stats, 18)
        place(openFile, w - 116, bar + 3, 27, 26)
        place(fileHistory, w - 88, bar + 3, 27, 26)
        place(copyPath, w - 60, bar + 3, 27, 26)
        place(expand, w - 32, bar + 3, 27, 26)
        let patchY = bar + (hasFiles ? 34 : 0)
        place(patch, x, patchY, right, h - patchY)
        place(empty, x + 16, patchY + max(5, (h - patchY - 40) / 2), right - 32, 44)
        needsDisplay = true
    }

    override func draw(_ dirty: NSRect) {
        theme.divider.withAlphaComponent(0.55).setFill()
        if !expanded && !compact {
            let rule = stacked ? NSRect(x: 0, y: divider, width: bounds.width, height: 1)
                : NSRect(x: divider, y: 0, width: 1, height: bounds.height)
            rule.fill()
        }
        if !path.isHidden {
            theme.text.withAlphaComponent(0.055).setFill()
            NSRect(x: patch.frame.minX, y: patch.frame.minY - 34 * layoutScale, width: patch.frame.width, height: 34 * layoutScale - 1).fill()
        }
    }
}
