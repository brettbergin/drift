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
        didSet { style() }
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
        heading.font = .systemFont(ofSize: 13, weight: .semibold)
        scope.controlSize = .small
        scope.setAccessibilityLabel("History scope")
        history.bezelStyle = .accessoryBarAction
        history.image = NSImage(systemSymbolName: "clock.arrow.circlepath", accessibilityDescription: nil)
        history.imagePosition = .imageLeading
        for item in [back, close, history, reload, scope] as [NSControl] {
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

    private func style() {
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

    func remove(_ page: Page) {
        if self.page == page { goBack() }
        pages.removeAll { $0.page == page }
        needsLayout = true
    }

    func goBack() {
        if page == .history && hasReturn { onReturn?(); return }
        guard pages.count > 1 else { onClose?(); return }
        pages.removeLast().body.removeFromSuperview()
        displayPage()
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

    override func cancelOperation(_ sender: Any?) { goBack() }

    override func layout() {
        super.layout()
        let w = bounds.width
        let h: CGFloat = 42
        let browsing = page == .history
        close.frame = NSRect(x: w - 34, y: 7, width: 28, height: 28)
        back.isHidden = pages.count <= 1 && !(browsing && hasReturn)
        back.frame = NSRect(x: 5, y: 7, width: 26, height: 28)
        let start: CGFloat = back.isHidden ? 13 : 34
        reload.isHidden = !browsing || w < 265
        reload.frame = NSRect(x: w - 64, y: 7, width: 28, height: 28)
        history.isHidden = browsing || w < 200
        history.frame = NSRect(x: w - 128, y: 8, width: 90, height: 26)
        scope.isHidden = !browsing
        let end = w - (reload.isHidden ? 38 : 70)
        let size = min(max(0, end - start), 242)
        scope.setLabel(size < 203 ? "All" : "All branches", forSegment: 0)
        scope.frame = NSRect(x: end - size, y: 8, width: size, height: 26)
        let room = (browsing ? scope.frame.minX : (history.isHidden ? w - 34 : history.frame.minX)) - start - 6
        heading.isHidden = room < 50
        heading.frame = NSRect(x: start, y: 12, width: max(0, room), height: 19)
        pages.last?.body.frame = NSRect(x: 0, y: h, width: w, height: max(0, bounds.height - h))
    }

    override func draw(_ dirtyRect: NSRect) {
        theme.background.withAlphaComponent(1).setFill()
        dirtyRect.fill()
        theme.text.withAlphaComponent(0.045).setFill()
        NSRect(x: 0, y: 0, width: bounds.width, height: 41).fill()
        theme.divider.withAlphaComponent(0.55).setFill()
        NSRect(x: 0, y: 41, width: bounds.width, height: 1).fill()
    }
}
