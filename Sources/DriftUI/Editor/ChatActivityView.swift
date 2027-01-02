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
    let request = NSButton(title: "View request", target: nil, action: nil)
    let list = ActivityRows(theme: .standard)
    let check = ActivityCheckView()
    var onPreview: ((ChatActivity.Entry, Bool) -> Void)?
    var onDismiss: (() -> Void)?
    enum Decision: Equatable {
        case fix, rerun, check, run(String)
        var title: String {
            switch self {
            case .fix: "Fix with Agent"
            case .rerun, .check: "Rerun"
            case .run(let name): name
            }
        }
    }
    var onDecision: ((Decision) -> Void)?
    var onActionsChanged: (() -> Void)?
    var showingActions: Bool { !actions.isHidden }
    var previewID: UUID? {
        didSet { if oldValue != previewID { layoutRows(follow: false) } }
    }
    private var offer: (id: UUID, choices: [Decision])?
    private let actions = NSStackView()
    private let explanation = NSTextField(labelWithString: "")
    private let primary = NSButton()
    private let secondary = NSButton()
    private var proposalIDs: Set<UUID> = []
    private lazy var checkHeight = check.heightAnchor.constraint(equalToConstant: 80)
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
        request.controlSize = .small
        request.bezelStyle = .accessoryBarAction
        request.isHidden = true
        request.toolTip = "Inspect the full request locally"
        request.setContentCompressionResistancePriority(.required, for: .horizontal)
        for view in [disclosure, spinner, elapsed, request] {
            view.setContentHuggingPriority(.required, for: .horizontal)
        }
        header.distribution = .fill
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
        addSubview(check)
        explanation.font = .systemFont(ofSize: 11)
        explanation.textColor = .secondaryLabelColor
        explanation.lineBreakMode = .byTruncatingTail
        explanation.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        for button in [primary, secondary] {
            button.controlSize = .small
            button.bezelStyle = .accessoryBarAction
            button.target = self
            button.action = #selector(decide(_:))
        }
        primary.bezelStyle = .rounded
        primary.bezelColor = .controlAccentColor
        actions.orientation = .vertical
        actions.alignment = .leading
        actions.spacing = 2
        actions.translatesAutoresizingMaskIntoConstraints = false
        actions.addArrangedSubview(explanation)
        actions.addArrangedSubview(NSStackView(views: [primary, secondary]))
        actions.isHidden = true
        addSubview(actions)
        NSLayoutConstraint.activate([
            actions.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 4),
            actions.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -4),
            actions.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -2),
            explanation.widthAnchor.constraint(lessThanOrEqualTo: actions.widthAnchor),
            checkHeight,
            check.leadingAnchor.constraint(equalTo: leadingAnchor),
            check.trailingAnchor.constraint(equalTo: trailingAnchor),
            check.topAnchor.constraint(equalTo: scroll.bottomAnchor, constant: 3),
            height,
            header.leadingAnchor.constraint(equalTo: leadingAnchor),
            header.trailingAnchor.constraint(equalTo: trailingAnchor),
            header.topAnchor.constraint(equalTo: topAnchor),
            headerHeight,
            scroll.leadingAnchor.constraint(equalTo: leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor),
            scroll.topAnchor.constraint(equalTo: header.bottomAnchor),
            bodyHeight,
        ])
        list.onOpen = { [weak self] entry in self?.inspect(entry) }
        list.addDecisions = { [weak self] entry, menu in
            guard let self, let offer, offer.id == entry.id, showingActions, !model.finished else { return }
            for (index, choice) in offer.choices.prefix(2).enumerated() {
                menu.addItem(DesktopMenuItem(choice.title) { [weak self] in
                    guard let self, self.offer?.id == entry.id, self.offer?.choices == offer.choices else { return }
                    decide(index == 0 ? primary : secondary)
                })
            }
        }
        list.onLeave = { [weak self] in
            guard let self else { return }
            if check.step != nil { closeCheck() }
            else { onDismiss?(); window?.makeFirstResponder(disclosure) }
        }
        list.onFocusOutput = { [weak self] in
            guard let self, !check.isHidden else { return }
            window?.makeFirstResponder(check.text)
        }
        check.onClose = { [weak self] in self?.closeCheck() }
        check.onExpand = { [weak self] in
            guard let self, let entry = model.entries.first(where: { $0.id == check.step }) else { return }
            onPreview?(entry, false)
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    // Bind buttons to the exact decision being offered by the helper.
    // Opening a different attempt can only inspect its recorded output.
    func offer(_ choices: [Decision], note: String = "") {
        guard !model.finished, let step = model.entries.last, !choices.isEmpty else { return }
        offer = (step.id, choices)
        explanation.stringValue = note
        explanation.toolTip = note
        explanation.isHidden = note.isEmpty
        primary.title = choices[0].title
        primary.toolTip = note.isEmpty ? primary.title : note
        secondary.isHidden = choices.count < 2
        secondary.title = choices.count > 1 ? choices[1].title : ""
        secondary.toolTip = "Recheck the same accepted changes without sending a model request."
        preference = true
        if step.isCheck {
            list.selection = model.entries.count - 1
            list.expandedID = step.id
            check.show(step, theme: list.theme)
        } else {
            check.clear()
            list.expandedID = nil
        }
        layoutRows()
    }

    @objc private func decide(_ sender: NSButton) {
        let index = sender === primary ? 0 : 1
        guard let offer, !actions.isHidden, offer.id == model.entries.last?.id,
              offer.choices.indices.contains(index), !model.finished else { return }
        onDecision?(offer.choices[index])
    }

    func resetOffer() {
        offer = nil
        layoutRows(follow: false)
    }

    private lazy var header = NSStackView(views: [disclosure, spinner, summary, elapsed, request])
    private lazy var headerHeight = header.heightAnchor.constraint(equalToConstant: 26)
    private lazy var bodyHeight = scroll.heightAnchor.constraint(equalToConstant: 0)

    func restyle(_ theme: EditorTheme) {
        list.theme = theme
        summary.font = .systemFont(ofSize: 12 * theme.scale)
        elapsed.font = .monospacedDigitSystemFont(ofSize: 11 * theme.scale, weight: .medium)
        explanation.font = .systemFont(ofSize: 11 * theme.scale)
        headerHeight.constant = max(26, summary.intrinsicContentSize.height + 4)
        check.restyle(theme)
        layoutRows(follow: false)
    }

    func start(theme: EditorTheme, detailed: Bool) {
        clear()
        self.detailed = detailed
        list.theme = theme
        isHidden = false
        refresh()
    }

    func clear() {
        offer = nil
        actions.isHidden = true
        request.isHidden = true
        onDismiss?()
        check.clear()
        list.expandedID = nil
        proposalIDs.removeAll()
        timer?.cancel()
        timer = nil
        preference = nil
        reviewing = false
        model = ChatActivity()
        list.entries = []
        list.toolTip = nil
        list.selection = nil
        height.constant = 0
        summary.stringValue = ""
        summary.toolTip = nil
        elapsed.stringValue = ""
        spinner.stopAnimation(nil)
        isHidden = true
    }

    func receive(_ event: [String: Any], theme: EditorTheme, detail: String? = nil, locations: [[String: Any]] = []) {
        if isHidden { start(theme: theme, detailed: true) }
        model.receive(event, detail: detail, locations: locations)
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
        proposalIDs = Set(model.entries.suffix(review.files.count).map(\.id))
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
        offer = nil
        model.resume(message, applying: applying)
        refresh()
    }

    func finish(_ outcome: ChatActivity.State, _ message: String, error: String? = nil) {
        guard !isHidden, !model.finished else { return }
        offer = nil
        model.finish(outcome, message, error: error)
        refresh()
    }

    @objc private func toggle() {
        preference = !expanded
        if expanded {
            onDismiss?()
            check.clear()
            list.expandedID = nil
        }
        layoutRows()
    }

    private func inspect(_ entry: ChatActivity.Entry) {
        guard entry.canInspect else { return }
        if check.step == entry.id { closeCheck(); return }
        if entry.isCheck {
            preference = true
            onDismiss?()
            check.show(entry, theme: list.theme)
            list.expandedID = entry.id
        } else {
            check.clear()
            list.expandedID = nil
            onPreview?(entry, proposalIDs.contains(entry.id))
        }
        layoutRows(follow: false)
        layoutSubtreeIfNeeded()
        if let row = list.selection { list.reveal(row) }
    }

    private func closeCheck() {
        onDismiss?()
        list.expandedID = nil
        check.clear()
        layoutRows(follow: false)
        window?.makeFirstResponder(list)
    }

    private var followsLatest: Bool {
        !expanded || list.bounds.height - list.visibleRect.maxY < 2
    }

    private func refresh() {
        let follow = followsLatest && check.step == nil
        let timing = model.state == .running
        let last = model.entries.last
        let changedStep = last?.kind != list.entries.last?.kind || last?.files != list.entries.last?.files
        if let row = list.selection, list.entries.indices.contains(row) {
            let id = list.entries[row].id
            list.selection = model.entries.firstIndex { $0.id == id }
        }
        list.entries = model.entries
        if let id = check.step {
            if let item = model.entries.first(where: { $0.id == id }) {
                check.show(item, theme: list.theme)
            } else {
                check.clear()
                list.expandedID = nil
            }
        }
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
        let failedCheck = model.state == .failed && list.entries.contains { $0.isCheck && ($0.state == .failed || $0.state == .skipped) }
        let automatic = detailed && (!model.finished || failedCheck) && !reviewing
        let open = (preference ?? automatic) && !list.entries.isEmpty
        summary.stringValue = open ? model.expandedSummary : model.summary
        summary.toolTip = model.summary
        disclosure.isEnabled = !list.entries.isEmpty
        disclosure.image = NSImage(systemSymbolName: open ? "chevron.down" : "chevron.right", accessibilityDescription: nil)?
            .withSymbolConfiguration(.init(pointSize: 10, weight: .semibold))
        disclosure.toolTip = open ? "Hide task activity" : "Show task activity"
        disclosure.setAccessibilityLabel(disclosure.toolTip)
        disclosure.setAccessibilityExpanded(open)
        let inspecting = open && check.step != nil
        let actionable = open && offer != nil && offer?.id == model.entries.last?.id
            && (previewID == nil || previewID == offer?.id)
            && (inspecting ? check.step == offer?.id : model.entries.last?.isCheck != true)
        if showingActions != actionable {
            actions.isHidden = !actionable
            onActionsChanged?()
        }
        let actionHeight: CGFloat = actionable ? (explanation.isHidden ? 26 : 42) : 0
        let count = min(list.entries.count, (inspecting || actionable) ? (compact ? 1 : 2) : (compact ? 2 : 4))
        let body = open ? 2 * list.top + CGFloat(count) * list.rowHeight : 0
        scroll.isHidden = !open
        bodyHeight.constant = body
        checkHeight.constant = max(compact ? 72 : 110, list.theme.scaled(compact ? 64 : 88))
        height.constant = headerHeight.constant + 4 + body + (inspecting ? 3 + checkHeight.constant : 0) + actionHeight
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
    var expandedID: UUID? { didSet { needsDisplay = true } }
    var onOpen: ((ChatActivity.Entry) -> Void)?
    var addDecisions: ((ChatActivity.Entry, NSMenu) -> Void)?

    override func menu(for event: NSEvent) -> NSMenu? {
        guard let index = row(at: convert(event.locationInWindow, from: nil)) else { return nil }
        return actions(at: index)
    }

    func actions(at index: Int) -> NSMenu? {
        guard entries.indices.contains(index) else { return nil }
        let entry = entries[index]
        let menu = NSMenu()
        if entry.canInspect {
            let title = entry.isCheck ? (entry.id == expandedID ? "Collapse Output" : "Show Output") : "View Snapshot"
            menu.addItem(DesktopMenuItem(title) { [weak self] in
                guard let self, let row = entries.firstIndex(where: { $0.id == entry.id }) else { return }
                choose(row)
            })
        }
        if let text = entry.checkText {
            menu.addItem(DesktopMenuItem("Copy Output") { DesktopMenuItem.copyText(text) })
        } else if let path = entry.files.first {
            menu.addItem(DesktopMenuItem("Copy Relative Path") { DesktopMenuItem.copyText(path) })
        } else {
            menu.addItem(DesktopMenuItem("Copy Activity") { DesktopMenuItem.copyText(entry.description) })
        }
        addDecisions?(entry, menu)
        return menu
    }

    var onFocusOutput: (() -> Void)?
    override var rowCount: Int { entries.count }
    override var rowHeight: CGFloat { theme.scaled(25) }

    override func describe(_ index: Int) -> (key: String, label: String) {
        let entry = entries[index]
        let hint = entry.isCheck ? (entry.id == expandedID ? "Collapse output" : "Expand output")
            : entry.canInspect ? "View snapshot" : ""
        return (entry.id.uuidString, [entry.description, hint].filter { !$0.isEmpty }.joined(separator: " · "))
    }

    override func choose(_ index: Int) {
        guard entries.indices.contains(index) else { return }
        highlight(index)
        onOpen?(entries[index])
    }

    private func highlight(_ index: Int) {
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
        case .upArrow: highlight((selection ?? entries.count) - 1)
        case .downArrow: highlight((selection ?? -1) + 1)
        case .home: highlight(0)
        case .end: highlight(entries.count - 1)
        case .leftArrow: onLeave?()
        case .rightArrow, .enter, .carriageReturn:
            if let selection, entries.indices.contains(selection) {
                if event.specialKey == .rightArrow && entries[selection].id == expandedID { onFocusOutput?() }
                else { choose(selection) }
            }
        default:
            if event.charactersIgnoringModifiers == " ", let selection { choose(selection) }
            else if !tookKey(event) { super.keyDown(with: event) }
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
        var right = bounds.width - theme.scaled(12)
        if item.canInspect {
            let glyph = item.isCheck ? (expandedID == item.id ? "chevron.down" : "chevron.right") : "arrow.up.left.square"
            let config = NSImage.SymbolConfiguration(pointSize: theme.scaled(11), weight: .medium)
                .applying(.init(paletteColors: [item.id == expandedID ? tint : theme.statusText]))
            if let icon = NSImage(systemSymbolName: glyph, accessibilityDescription: nil)?.withSymbolConfiguration(config) {
                icon.draw(in: CGRect(x: right - icon.size.width, y: frame.midY - icon.size.height / 2,
                                     width: icon.size.width, height: icon.size.height), from: .zero,
                          operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
            }
            right -= theme.scaled(22)
        }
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
