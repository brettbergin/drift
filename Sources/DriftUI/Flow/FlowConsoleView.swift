import AppKit
import DriftCore

/// What a Flow Console shows: its sections down the side, each with a
/// count, and the section chosen on the right. What is in a section is
/// the tab's to make (`FlowConsoleTab`); this lays it out.
@MainActor
final class FlowConsoleView: NSView, NSTableViewDataSource, NSTableViewDelegate {
    /// A section as the side lists it.
    struct Row: Equatable {
        var section: FlowConsole.Section
        var count: String?
    }

    let sidebar = NSTableView()
    private let sideScroll = NSScrollView()
    let detail = NSScrollView()
    private let holder = FlippedView()
    let stack = NSStackView()
    private(set) var rows: [Row] = []
    /// A section was chosen at the side.
    var onPick: ((FlowConsole.Section) -> Void)?
    /// The keyboard came in.
    var onFocus: (() -> Void)?
    /// The width there is for the section changed: what wraps is drawn
    /// again.
    var onWidth: (() -> Void)?
    private var lastWidth: CGFloat = 0
    private var picking = false

    var theme: EditorTheme {
        didSet { restyle() }
    }

    init(theme: EditorTheme) {
        self.theme = theme
        super.init(frame: .zero)
        let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("section"))
        sidebar.addTableColumn(column)
        sidebar.headerView = nil
        sidebar.rowHeight = 24
        sidebar.style = .sourceList
        sidebar.dataSource = self
        sidebar.delegate = self
        sidebar.setAccessibilityLabel("Flow Console sections")
        sideScroll.documentView = sidebar
        sideScroll.hasVerticalScroller = true
        sideScroll.drawsBackground = false
        sideScroll.translatesAutoresizingMaskIntoConstraints = false

        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 10
        stack.edgeInsets = NSEdgeInsets(top: 16, left: 20, bottom: 24, right: 20)
        stack.translatesAutoresizingMaskIntoConstraints = false
        holder.addSubview(stack)
        holder.translatesAutoresizingMaskIntoConstraints = false
        detail.documentView = holder
        detail.hasVerticalScroller = true
        // Keep the same room for narrow cards when a mouse is connected.
        detail.scrollerStyle = .overlay
        detail.drawsBackground = false
        detail.translatesAutoresizingMaskIntoConstraints = false

        addSubview(sideScroll)
        addSubview(detail)
        NSLayoutConstraint.activate([
            sideScroll.leadingAnchor.constraint(equalTo: leadingAnchor),
            sideScroll.topAnchor.constraint(equalTo: topAnchor),
            sideScroll.bottomAnchor.constraint(equalTo: bottomAnchor),
            sidebarWidth,
            detail.leadingAnchor.constraint(equalTo: sideScroll.trailingAnchor),
            detail.trailingAnchor.constraint(equalTo: trailingAnchor),
            detail.topAnchor.constraint(equalTo: topAnchor),
            detail.bottomAnchor.constraint(equalTo: bottomAnchor),
            holder.leadingAnchor.constraint(equalTo: detail.contentView.leadingAnchor),
            holder.trailingAnchor.constraint(equalTo: detail.contentView.trailingAnchor),
            holder.topAnchor.constraint(equalTo: detail.contentView.topAnchor),
            stack.leadingAnchor.constraint(equalTo: holder.leadingAnchor),
            stack.trailingAnchor.constraint(lessThanOrEqualTo: holder.trailingAnchor),
            stack.topAnchor.constraint(equalTo: holder.topAnchor),
            stack.bottomAnchor.constraint(equalTo: holder.bottomAnchor),
        ])
        restyle()
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not used")
    }

    private let zoom = ControlZoom()
    private lazy var sidebarWidth = sideScroll.widthAnchor.constraint(equalToConstant: 200)

    private func restyle() {
        sidebar.rowHeight = theme.scaled(24)
        sidebarWidth.constant = min(270, max(150, theme.scaled(200)))
        zoom.apply(theme.scale, to: stack)
        wantsLayer = true
        layer?.backgroundColor = theme.background.cgColor
        // The controls are drawn for a light or a dark background, as
        // the theme's is.
        let dark = (theme.background.usingColorSpace(.sRGB)?.brightnessComponent ?? 0) < 0.5
        appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
        sidebar.enumerateAvailableRowViews { row, _ in self.zoom.apply(self.theme.scale, to: row) }
    }

    /// Lists `rows` at the side, `selected` chosen.
    func show(_ rows: [Row], selected: FlowConsole.Section) {
        self.rows = rows
        picking = true
        sidebar.reloadData()
        if let index = rows.firstIndex(where: { $0.section == selected }) {
            sidebar.selectRowIndexes([index], byExtendingSelection: false)
        }
        picking = false
    }

    /// Puts `views` on the right, one under another, in place of what
    /// was there. Where it was scrolled to stays if `keepScroll`.
    func show(_ views: [NSView], keepScroll: Bool) {
        let scroll = detail.contentView.bounds.origin
        for view in stack.arrangedSubviews {
            stack.removeArrangedSubview(view)
            view.removeFromSuperview()
        }
        for view in views { stack.addArrangedSubview(view) }
        zoom.apply(theme.scale, to: stack)
        layoutSubtreeIfNeeded()
        detail.contentView.scroll(to: keepScroll ? scroll : .zero)
        detail.reflectScrolledClipView(detail.contentView)
    }

    override func layout() {
        super.layout()
        widthMayHaveChanged()
    }

    override func viewDidEndLiveResize() {
        super.viewDidEndLiveResize()
        widthMayHaveChanged()
    }

    /// Says a change of width, by steps of 40 points, once a resize is over.
    private func widthMayHaveChanged() {
        let width = (detail.contentSize.width / 40).rounded(.down) * 40
        guard width != lastWidth, !inLiveResize else { return }
        let first = lastWidth == 0
        lastWidth = width
        if !first {
            DispatchQueue.main.async { [weak self] in self?.onWidth?() }
        }
    }

    override func becomeFirstResponder() -> Bool {
        window?.makeFirstResponder(sidebar) ?? false
    }

    override func mouseDown(with event: NSEvent) {
        onFocus?()
        super.mouseDown(with: event)
    }

    // MARK: The side

    func numberOfRows(in _: NSTableView) -> Int {
        rows.count
    }

    func tableView(_ tableView: NSTableView, viewFor _: NSTableColumn?, row: Int) -> NSView? {
        let item = rows[row]
        let cell = NSTableCellView()
        let image = NSImageView(image: NSImage(systemSymbolName: item.section.symbol, accessibilityDescription: nil) ?? NSImage())
        let title = NSTextField(labelWithString: item.section.title)
        let count = NSTextField(labelWithString: item.count ?? "")
        count.textColor = .secondaryLabelColor
        count.font = .monospacedDigitSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
        count.alignment = .right
        let line = NSStackView(views: [image, title, count])
        line.spacing = 6
        line.translatesAutoresizingMaskIntoConstraints = false
        title.setContentHuggingPriority(.defaultLow, for: .horizontal)
        zoom.apply(theme.scale, to: line)
        cell.addSubview(line)
        cell.textField = title
        NSLayoutConstraint.activate([
            line.leadingAnchor.constraint(equalTo: cell.leadingAnchor, constant: 4),
            line.trailingAnchor.constraint(equalTo: cell.trailingAnchor, constant: -8),
            line.centerYAnchor.constraint(equalTo: cell.centerYAnchor),
        ])
        cell.setAccessibilityLabel([item.section.title, item.count].compactMap(\.self).joined(separator: ", "))
        return cell
    }

    func tableViewSelectionDidChange(_: Notification) {
        guard !picking, rows.indices.contains(sidebar.selectedRow) else { return }
        onFocus?()
        onPick?(rows[sidebar.selectedRow].section)
    }
}
