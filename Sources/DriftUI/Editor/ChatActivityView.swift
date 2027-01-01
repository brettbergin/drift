import AppKit
import DriftCore

/// Keeps the current step visible even if the user is reading an earlier
/// message. The log scrolls independently and never takes focus on receipt.
@MainActor
final class ChatActivityView: NSView {
    private(set) var model = ChatActivity()
    let disclosure = NSButton(title: "Activity", target: nil, action: nil)
    let summary = NSTextField(labelWithString: "")
    let elapsed = NSTextField(labelWithString: "")
    let list = ActivityRows(theme: .standard)
    private let scroll = NSScrollView()
    private let spinner = NSProgressIndicator()
    private lazy var height = heightAnchor.constraint(equalToConstant: 0)
    private var timer: Task<Void, Never>?
    private var since: TimeInterval = 0
    private var preference: Bool?
    private var detailed = true
    private var reviewing = false
    var compact = false { didSet { if oldValue != compact { layoutRows() } } }
    var expanded: Bool { !isHidden && !scroll.isHidden }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        translatesAutoresizingMaskIntoConstraints = false
        isHidden = true
        disclosure.target = self
        disclosure.action = #selector(toggle)
        disclosure.isBordered = false
        disclosure.font = .systemFont(ofSize: 12, weight: .semibold)
        disclosure.imagePosition = .imageLeading
        disclosure.setContentCompressionResistancePriority(.required, for: .horizontal)
        summary.lineBreakMode = .byTruncatingMiddle
        summary.font = .systemFont(ofSize: 12)
        summary.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        summary.setContentHuggingPriority(.defaultLow, for: .horizontal)
        elapsed.font = .monospacedDigitSystemFont(ofSize: 11, weight: .medium)
        elapsed.textColor = .secondaryLabelColor
        spinner.style = .spinning
        spinner.controlSize = .small
        spinner.isDisplayedWhenStopped = false
        let header = NSStackView(views: [disclosure, spinner, summary, elapsed])
        header.spacing = 7
        header.alignment = .centerY
        header.translatesAutoresizingMaskIntoConstraints = false
        addSubview(header)
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.scrollerStyle = .overlay
        scroll.translatesAutoresizingMaskIntoConstraints = false
        scroll.wantsLayer = true
        scroll.layer?.cornerRadius = 6
        scroll.isHidden = true
        list.autoresizingMask = [.width]
        list.setAccessibilityLabel("Task activity")
        scroll.documentView = list
        addSubview(scroll)
        NSLayoutConstraint.activate([
            height,
            header.leadingAnchor.constraint(equalTo: leadingAnchor),
            header.trailingAnchor.constraint(equalTo: trailingAnchor),
            header.topAnchor.constraint(equalTo: topAnchor),
            header.heightAnchor.constraint(equalToConstant: 26),
            scroll.leadingAnchor.constraint(equalTo: leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor),
            scroll.topAnchor.constraint(equalTo: header.bottomAnchor),
            bodyHeight,
        ])
        list.onLeave = { [weak self] in self?.window?.makeFirstResponder(self?.disclosure) }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    private lazy var bodyHeight = scroll.heightAnchor.constraint(equalToConstant: 0)

    func start(theme: EditorTheme, detailed: Bool) {
        clear()
        self.detailed = detailed
        list.theme = theme
        isHidden = false
        refresh()
    }

    func clear() {
        timer?.cancel()
        timer = nil
        preference = nil
        reviewing = false
        model = ChatActivity()
        list.entries = []
        list.selection = nil
        height.constant = 0
        summary.stringValue = ""
        elapsed.stringValue = ""
        spinner.stopAnimation(nil)
        isHidden = true
    }

    func receive(_ event: [String: Any], theme: EditorTheme) {
        if isHidden { start(theme: theme, detailed: true) }
        model.receive(event)
        refresh()
    }

    func preview(_ frame: [String: Any]) {
        guard !isHidden, !model.finished else { return }
        let old = model.entries.last
        model.preview(frame)
        if old != model.entries.last { refresh() }
    }

    func proposal(_ review: ChatReview, locked: Bool) {
        guard !isHidden, !model.finished else { return }
        reviewing = !locked
        model.proposal(review, locked: locked)
    }

    func waiting(_ message: String) {
        guard !isHidden, !model.finished else { return }
        model.wait(message)
        refresh()
    }

    func readyToApply() {
        waiting(model.entries.last?.state == .passed ? "Checks passed · Ready to apply" : "Ready to apply")
    }

    func resume(_ message: String, applying: Bool = false) {
        guard !isHidden, !model.finished else { return }
        reviewing = false
        model.resume(message, applying: applying)
        refresh()
    }

    func finish(_ outcome: ChatActivity.State, _ message: String) {
        guard !isHidden, !model.finished else { return }
        model.finish(outcome, message)
        refresh()
    }

    @objc private func toggle() {
        preference = !expanded
        layoutRows()
    }

    private var followsLatest: Bool {
        !expanded || list.bounds.height - list.visibleRect.maxY < 2
    }

    private func refresh() {
        let follow = followsLatest
        let timing = model.state == .running
        let last = model.entries.last
        let changedStep = last?.kind != list.entries.last?.kind || last?.files != list.entries.last?.files
        list.entries = model.entries
        list.fit()
        summary.textColor = switch model.state {
        case .failed: .systemRed
        case .done: .secondaryLabelColor
        case .waiting: model.hasFailure ? .systemOrange : .secondaryLabelColor
        default: .labelColor
        }
        if timing {
            if changedStep || timer == nil { since = ProcessInfo.processInfo.systemUptime }
            tick()
            if timer == nil {
                spinner.startAnimation(nil)
                timer = Task { @MainActor [weak self] in
                    while !Task.isCancelled {
                        do { try await Task.sleep(for: .seconds(1)) } catch { return }
                        guard let self else { return }
                        self.tick()
                    }
                }
            }
        } else {
            timer?.cancel()
            timer = nil
            spinner.stopAnimation(nil)
            elapsed.stringValue = ""
        }
        spinner.isHidden = !timing
        elapsed.isHidden = !timing
        layoutRows(follow: follow)
    }

    private func tick() {
        let seconds = Int(ProcessInfo.processInfo.systemUptime - since)
        elapsed.stringValue = seconds < 60 ? "\(seconds)s" : "\(seconds / 60)m \(seconds % 60)s"
    }

    private func layoutRows(follow: Bool = true) {
        guard !isHidden else { return }
        let automatic = detailed && !model.finished && !reviewing
        let open = (preference ?? automatic) && !list.entries.isEmpty
        summary.stringValue = open ? model.expandedSummary : model.summary
        summary.toolTip = model.summary
        disclosure.isEnabled = !list.entries.isEmpty
        disclosure.image = NSImage(systemSymbolName: open ? "chevron.down" : "chevron.right", accessibilityDescription: nil)?
            .withSymbolConfiguration(.init(pointSize: 10, weight: .semibold))
        disclosure.toolTip = open ? "Hide task activity" : "Show task activity"
        disclosure.setAccessibilityLabel(disclosure.toolTip)
        disclosure.setAccessibilityExpanded(open)
        let count = min(list.entries.count, compact ? 2 : 4)
        let body = open ? 2 * list.top + CGFloat(count) * list.rowHeight : 0
        scroll.isHidden = !open
        bodyHeight.constant = body
        height.constant = 30 + body
        if open && follow {
            layoutSubtreeIfNeeded()
            list.fit()
            list.reveal(list.entries.count - 1)
        }
    }
}

@MainActor
final class ActivityRows: GitReviewRows {
    var entries: [ChatActivity.Entry] = []
    override var rowCount: Int { entries.count }
    override var rowHeight: CGFloat { theme.scaled(25) }

    override func describe(_ index: Int) -> (key: String, label: String) {
        ("step-\(index)", entries[index].description)
    }

    override func choose(_ index: Int) {
        guard entries.indices.contains(index) else { return }
        selection = index
        reveal(index)
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        if let index = row(at: convert(event.locationInWindow, from: nil)) { choose(index) }
    }

    override func keyDown(with event: NSEvent) {
        switch event.specialKey {
        case .upArrow: choose((selection ?? entries.count) - 1)
        case .downArrow: choose((selection ?? -1) + 1)
        case .home: choose(0)
        case .end: choose(entries.count - 1)
        default: if !tookKey(event) { super.keyDown(with: event) }
        }
    }

    override func drawRow(_ index: Int, in frame: CGRect) {
        let item = entries[index]
        let tint: NSColor = switch item.state {
        case .running: .controlAccentColor
        case .waiting, .skipped: .systemOrange
        case .passed: .systemGreen
        case .failed: .systemRed
        case .proposed: .systemPurple
        default: theme.statusText
        }
        let symbol: String = switch item.state {
        case .passed: "checkmark.circle"
        case .failed: "xmark.circle"
        case .stopped: "stop.circle"
        case .waiting: "pause.circle"
        case .skipped: "minus.circle"
        default: switch item.kind {
            case .context, .read: "doc.text"
            case .project: "folder"
            case .search: "magnifyingglass"
            case .model: "bubble.left"
            case .draft: "pencil"
            case .rules: "checkmark.shield"
            case .command: "terminal"
            case .apply: "checkmark.circle"
            }
        }
        if selection == index || item.state == .running { pill(frame) }
        let config = NSImage.SymbolConfiguration(pointSize: theme.scaled(12), weight: .medium)
            .applying(.init(paletteColors: [tint]))
        if let icon = NSImage(systemSymbolName: symbol, accessibilityDescription: nil)?.withSymbolConfiguration(config) {
            icon.draw(in: CGRect(x: theme.scaled(18) - icon.size.width / 2, y: frame.midY - icon.size.height / 2,
                                 width: icon.size.width, height: icon.size.height), from: .zero,
                      operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
        }
        let font = NSFont.systemFont(ofSize: theme.scaled(12), weight: .medium)
        let badge = item.badge
        let right = bounds.width - theme.scaled(12)
        let badgeWidth = badge.isEmpty ? 0 : ceil((badge as NSString).size(withAttributes: [.font: font]).width) + 2
        let x = theme.scaled(33)
        let labelWidth = ceil((item.label as NSString).size(withAttributes: [.font: font]).width) + 2
        func rect(_ start: CGFloat, _ width: CGFloat) -> CGRect {
            CGRect(x: start, y: frame.minY, width: max(0, width), height: frame.height)
        }
        write(item.label, in: rect(x, min(labelWidth, right - x - badgeWidth)), color: theme.text, font: font, cut: .byTruncatingTail)
        let start = x + labelWidth + theme.scaled(7)
        write(item.detail, in: rect(start, right - badgeWidth - start - 4), color: theme.statusText,
              font: theme.mono(11), cut: .byTruncatingMiddle)
        if !badge.isEmpty {
            write(badge, in: rect(right - badgeWidth, badgeWidth), color: tint, font: font)
        }
    }
}
