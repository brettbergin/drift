import AppKit
import DriftCore

/// The editor's center area can display Git without disturbing the document,
/// split arrangement, sidebars or tab strip. Pages keep their scroll positions.
@MainActor
final class GitWorkspaceView: NSView {
    enum Page { case history, changes, blame, function }

    private struct Entry {
        let page: Page
        var title: String
        let body: NSView
        let focus: NSView
    }

    private var pages: [Entry] = []
    private let heading = NSTextField(labelWithString: "")
    private let back = GitWorkspaceView.icon("chevron.backward", "Go back")
    private let close = GitWorkspaceView.icon("xmark", "Close Git and return to the editor")
    let stageFile = NSButton(title: "", target: nil, action: nil)
    private let totals = NSTextField(labelWithString: "")
    var onStageFile: (() -> Void)?
    var onBackToChanges: (() -> Void)?
    private let history = NSButton(title: "History", target: nil, action: nil)
    let reload = GitWorkspaceView.icon("arrow.clockwise", "Refresh history")
    let scope = NSSegmentedControl(labels: ["All branches", "Branch", "File"], trackingMode: .selectOne, target: nil, action: nil)
    var onLayoutChange: (() -> Void)?
    var onClose: (() -> Void)?
    var onReturn: (() -> Void)?
    var hasReturn = false { didSet { needsLayout = true } }
    var onHistory: (() -> Void)?
    var onReload: (() -> Void)?
    var onScope: ((Int) -> Void)?
    var theme: EditorTheme {
        didSet {
            if oldValue.scale != theme.scale && !totals.stringValue.isEmpty {
                let text = NSMutableAttributedString(attributedString: totals.attributedStringValue)
                ControlZoom.resizeFonts(in: text, from: oldValue.scale, to: theme.scale)
                totals.attributedStringValue = text
            }
            style()
        }
    }

    var page: Page? { pages.last?.page }
    var title: String {
        get { heading.stringValue }
        set {
            heading.stringValue = newValue
            heading.toolTip = newValue
            if !pages.isEmpty { pages[pages.count - 1].title = newValue }
        }
    }

    static func icon(_ symbol: String, _ tip: String) -> NSButton {
        let button = NSButton(image: NSImage(systemSymbolName: symbol, accessibilityDescription: tip) ?? NSImage(),
                              target: nil, action: nil)
        button.bezelStyle = .accessoryBarAction
        button.isBordered = false
        button.toolTip = tip
        button.setAccessibilityLabel(tip)
        return button
    }

    init(theme: EditorTheme) {
        self.theme = theme
        super.init(frame: .zero)
        clipsToBounds = true
        translatesAutoresizingMaskIntoConstraints = false
        heading.lineBreakMode = .byTruncatingMiddle
        scope.controlSize = .small
        scope.setAccessibilityLabel("History scope")
        history.bezelStyle = .accessoryBarAction
        history.image = NSImage(systemSymbolName: "clock.arrow.circlepath", accessibilityDescription: nil)
        history.imagePosition = .imageLeading
        stageFile.bezelStyle = .accessoryBarAction
        addSubview(totals)
        for item in [back, close, history, reload, stageFile, scope] as [NSControl] {
            addSubview(item)
            item.target = self
            item.action = #selector(pressed(_:))
        }
        addSubview(heading)
        style()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override var isFlipped: Bool { true }
    override var isOpaque: Bool { true }

    private let zoom = ControlZoom()

    private func style() {
        heading.font = .systemFont(ofSize: 13 * theme.scale, weight: .semibold)
        for control in [scope, history, stageFile] as [NSControl] {
            zoom.apply(theme.scale, to: control)
        }
        needsLayout = true
        // The editor can have a dark background even in Light Mode.
        let dark = (theme.background.usingColorSpace(.sRGB)?.brightnessComponent ?? 0) < 0.5
        appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
        heading.textColor = theme.text
        for item in [back, close, reload] { item.contentTintColor = theme.statusText }
        needsDisplay = true
    }

    @objc private func pressed(_ sender: NSControl) {
        switch sender {
        case close: onClose?()
        case back: goBack()
        case reload: onReload?()
        case stageFile: onStageFile?()
        case scope: onScope?(scope.selectedSegment)
        default: onHistory?()
        }
    }

    func show(_ page: Page, title: String, body: NSView, focus: NSView, takeFocus: Bool = true) {
        if isHidden { pages.removeAll() }
        pages.last?.body.removeFromSuperview()
        pages.removeAll { $0.page == page }
        pages.append(Entry(page: page, title: title, body: body, focus: focus))
        displayPage(takeFocus: takeFocus)
    }

    func rename(_ target: Page, title value: String) {
        if let index = pages.firstIndex(where: { $0.page == target }) { pages[index].title = value }
        if page == target { title = value }
    }

    func remove(_ page: Page, takeFocus: Bool = true) {
        if self.page == page && !takeFocus {
            if pages.count == 1 { hide() }
            else {
                pages.removeLast().body.removeFromSuperview()
                displayPage(takeFocus: false)
            }
        } else if self.page == page { goBack() }
        pages.removeAll { $0.page == page }
        needsLayout = true
    }

    func goBack() {
        if page == .history && hasReturn { onReturn?(); return }
        guard pages.count > 1 else { onClose?(); return }
        pages.removeLast().body.removeFromSuperview()
        displayPage()
        if page == .changes { onBackToChanges?() }
    }

    func hide() {
        isHidden = true
        pages.last?.body.removeFromSuperview()
        pages.removeAll()
        onLayoutChange?()
    }

    private func displayPage(takeFocus: Bool = true) {
        guard let entry = pages.last else { return }
        title = entry.title
        isHidden = false
        addSubview(entry.body)
        onLayoutChange?()
        needsLayout = true
        window?.layoutIfNeeded()
        if takeFocus { window?.makeFirstResponder(entry.focus) }
    }

    /// Reserve whole-file actions for a mutable sidebar preview.
    func review(_ row: ChangesList.Row?, sheet: DiffSheet? = nil) {
        stageFile.title = row == nil || row?.section == .conflicts ? "" :
            row?.section == .staged ? "Unstage file" : "Stage file"
        stageFile.toolTip = row.map { stageFile.title + "  ·  " + $0.path }
        totals.stringValue = ""
        if let sheet, !sheet.hunks.isEmpty, sheet.conflicts == nil {
            let counts = NSMutableAttributedString()
            for (kind, sign, index) in [(DiffSheet.Kind.added, "+", 2), (.removed, "−", 0)] {
                let number = sheet.rows.count { $0.kind == kind }
                let color = theme.problemMarks.indices.contains(index) ? theme.problemMarks[index] : theme.text
                counts.append(NSAttributedString(string: "\(sign)\(number) ", attributes: [
                    .font: theme.mono(11, weight: .semibold), .foregroundColor: color,
                ]))
            }
            totals.attributedStringValue = counts
        }
        needsLayout = true
    }

    override func cancelOperation(_ sender: Any?) { goBack() }

    private var headerHeight: CGFloat { max(42, theme.scaled(20) + 22) }

    override func layout() {
        super.layout()
        let w = bounds.width
        let h = headerHeight
        let center = (h - 28) / 2
        let buttonHeight = max(26, h - 16)
        let actionWidth = max(90, theme.scaled(90))
        let stageWidth = max(106, theme.scaled(106))
        let browsing = page == .history
        close.frame = NSRect(x: w - 34, y: center, width: 28, height: 28)
        back.isHidden = pages.count <= 1 && !(browsing && hasReturn)
        back.frame = NSRect(x: 5, y: center, width: 26, height: 28)
        let start: CGFloat = back.isHidden ? 13 : 34
        reload.isHidden = !browsing || w < 265
        reload.frame = NSRect(x: w - 64, y: center, width: 28, height: 28)
        let reviewing = page == .changes && !stageFile.title.isEmpty
        history.isHidden = browsing || w < (reviewing ? 289 + actionWidth + stageWidth : 110 + actionWidth)
        history.frame = NSRect(x: w - 38 - actionWidth, y: 8, width: actionWidth, height: buttonHeight)
        scope.isHidden = !browsing
        let end = w - (reload.isHidden ? 38 : 70)
        let size = min(max(0, end - start), max(242, theme.scaled(242)))
        scope.setLabel(size < theme.scaled(203) ? "All" : "All branches", forSegment: 0)
        scope.frame = NSRect(x: end - size, y: 8, width: size, height: buttonHeight)
        var trailing = browsing ? scope.frame.minX : (history.isHidden ? w - 34 : history.frame.minX)
        stageFile.isHidden = !reviewing || w < 129 + stageWidth
        if !stageFile.isHidden {
            stageFile.frame = NSRect(x: trailing - stageWidth - 4, y: 8, width: stageWidth, height: buttonHeight)
            trailing = stageFile.frame.minX
        }
        let width = totals.intrinsicContentSize.width + 6
        totals.isHidden = !reviewing || totals.stringValue.isEmpty || trailing - start < 160 + width
        if !totals.isHidden {
            totals.frame = NSRect(x: trailing - width, y: 12, width: width, height: h - 24)
            trailing = totals.frame.minX
        }
        let room = trailing - start - 6
        heading.isHidden = room < 50
        heading.frame = NSRect(x: start, y: 12, width: max(0, room), height: h - 23)
        pages.last?.body.frame = NSRect(x: 0, y: h, width: w, height: max(0, bounds.height - h))
    }

    override func draw(_ dirtyRect: NSRect) {
        theme.background.withAlphaComponent(1).setFill()
        dirtyRect.fill()
        theme.text.withAlphaComponent(0.045).setFill()
        NSRect(x: 0, y: 0, width: bounds.width, height: headerHeight - 1).fill()
        theme.divider.withAlphaComponent(0.55).setFill()
        NSRect(x: 0, y: headerHeight - 1, width: bounds.width, height: 1).fill()
    }
}
