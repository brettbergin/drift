import AppKit
import DriftCore

/// File choices stay beside the approval controls. The shared Git patch
/// renderer occupies the editor until the user hides chat or ends review.
@MainActor
final class ChatReviewView: NSStackView {
    let files = ReviewFiles(theme: .standard)
    let diff = DiffView(theme: .standard)
    final class Preview: NSView {
        var fill = NSColor.windowBackgroundColor { didSet { needsDisplay = true } }
        override var isOpaque: Bool { true }
        override func draw(_ dirtyRect: NSRect) {
            fill.setFill()
            dirtyRect.fill()
        }
    }

    let preview = Preview()
    private let list = NSScrollView()
    private let patch = NSScrollView()
    private let summary = NSTextField(labelWithString: "")
    private let position = NSTextField(labelWithString: "")
    private let title = NSTextField(labelWithString: "")
    private let acceptAll = NSButton(title: "Accept All", target: nil, action: nil)
    private let fileActions = NSStackView()
    private let rejectAll = NSButton(title: "Reject All", target: nil, action: nil)
    let acceptFile = NSButton(title: "Accept File", target: nil, action: nil)
    let rejectFile = NSButton(title: "Reject File", target: nil, action: nil)
    let accept = NSButton(title: "Accept", target: nil, action: nil)
    let reject = NSButton(title: "Reject", target: nil, action: nil)
    private let previous = NSButton(title: "↑", target: nil, action: nil)
    let next = NSButton(title: "↓", target: nil, action: nil)
    private lazy var listHeight = list.heightAnchor.constraint(equalToConstant: 80)
    private var color: (DiffSheet) -> DiffSheet = { $0 }
    private(set) var locked = false
    var onChange: ((Bool) -> Void)?
    var approval: String { files.review?.approval ?? "" }
    var active: Bool { files.review != nil }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        orientation = .vertical
        alignment = .leading
        spacing = 6
        for (button, action, help) in [
            (acceptAll, #selector(all(_:)), "Accept all proposed changes"),
            (rejectAll, #selector(all(_:)), "Reject all proposed changes"),
            (acceptFile, #selector(file(_:)), "Accept all changes in this file"),
            (rejectFile, #selector(file(_:)), "Reject all changes in this file"),
            (accept, #selector(hunk(_:)), "Accept this change"),
            (reject, #selector(hunk(_:)), "Reject this change"),
            (previous, #selector(move(_:)), "Previous change"),
            (next, #selector(move(_:)), "Next change")
        ] {
            button.controlSize = .small
            button.target = self
            button.action = action
            button.toolTip = help
            button.setAccessibilityLabel(help)
        }
        for label in [summary, position, title] {
            label.lineBreakMode = .byTruncatingMiddle
            label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            label.font = .systemFont(ofSize: 12, weight: .medium)
        }
        for (scroll, view) in [(list, files as GitRowsView), (patch, diff)] {
            scroll.hasVerticalScroller = true
            scroll.hasHorizontalScroller = scroll === patch
            scroll.scrollerStyle = .overlay
            scroll.autohidesScrollers = true
            scroll.drawsBackground = false
            view.autoresizingMask = [.width]
            scroll.documentView = view
        }
        files.setAccessibilityLabel("Proposed files. Space toggles a file, Right reviews its changes.")
        files.onSelect = { [weak self] in self?.selectFile() }
        files.onToggle = { [weak self] in self?.toggleFile() }
        files.chooseProposal = { [weak self] accept in
            guard let self, !locked else { return }
            file(accept ? acceptFile : rejectFile)
        }
        files.isLocked = { [weak self] in self?.locked ?? true }
        diff.proposalLocked = { [weak self] in self?.locked ?? true }
        files.onOpen = { [weak self] in
            guard let self else { return }
            window?.makeFirstResponder(diff)
        }
        diff.reviewDecision = { [weak self] in self?.decision($0) ?? .pending }
        diff.chooseProposal = { [weak self] accept in
            guard let self, !locked else { return }
            hunk(accept ? self.accept : reject)
        }
        diff.onReviewKey = { [weak self] in self?.key($0) ?? false }
        diff.onReviewSelection = { [weak self] in self?.refresh() }
        let heading = NSStackView(views: [summary, NSView(), acceptAll, rejectAll])
        let headerHeight = heading.heightAnchor.constraint(lessThanOrEqualToConstant: 22)
        headerHeight.isActive = true
        self.headerHeight = headerHeight
        for item in [acceptFile, rejectFile, NSView()] { fileActions.addArrangedSubview(item) }
        fileActions.heightAnchor.constraint(lessThanOrEqualToConstant: 22).isActive = true
        for row in [heading, list, fileActions] {
            addArrangedSubview(row)
            row.widthAnchor.constraint(equalTo: widthAnchor).isActive = true
        }
        setHuggingPriority(.required, for: .vertical)
        listHeight.isActive = true
        let bar = NSStackView(views: [title, NSView(), position, previous, next, accept, reject])
        bar.setVisibilityPriority(.detachOnlyIfNecessary, for: title)
        bar.setVisibilityPriority(.detachOnlyIfNecessary, for: position)
        bar.setVisibilityPriority(.detachOnlyIfNecessary, for: previous)
        bar.setVisibilityPriority(.detachOnlyIfNecessary, for: next)
        bar.spacing = 5
        bar.edgeInsets = NSEdgeInsets(top: 7, left: 10, bottom: 7, right: 10)
        preview.clipsToBounds = true
        for child in [bar, patch] {
            child.translatesAutoresizingMaskIntoConstraints = false
            preview.addSubview(child)
        }
        preview.translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([
            bar.topAnchor.constraint(equalTo: preview.topAnchor),
            bar.leadingAnchor.constraint(equalTo: preview.leadingAnchor),
            bar.trailingAnchor.constraint(equalTo: preview.trailingAnchor),
            patch.topAnchor.constraint(equalTo: bar.bottomAnchor),
            patch.leadingAnchor.constraint(equalTo: preview.leadingAnchor),
            patch.trailingAnchor.constraint(equalTo: preview.trailingAnchor),
            patch.bottomAnchor.constraint(equalTo: preview.bottomAnchor),
        ])
        isHidden = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func start(_ review: ChatReview, theme: EditorTheme, color: @escaping (DiffSheet) -> DiffSheet) {
        self.color = color
        locked = false
        files.review = review
        restyle(theme)
        isHidden = false
        files.choose(0)
    }

    private var headerHeight: NSLayoutConstraint?

    func restyle(_ theme: EditorTheme) {
        headerHeight?.constant = max(22, theme.scaled(22))
        for label in [summary, position, title] {
            label.font = .systemFont(ofSize: 12 * theme.scale, weight: .medium)
        }
        guard let review = files.review else { return }
        files.theme = theme
        diff.theme = theme
        title.textColor = theme.text
        position.textColor = theme.statusText
        preview.fill = (theme.background.blended(withFraction: 0.08, of: theme.text) ?? theme.background).withAlphaComponent(1)
        listHeight.constant = 2 * files.top + CGFloat(min(4, review.files.count)) * files.rowHeight
    }

    func attach(to grid: NSView?) {
        guard active, preview.superview == nil, let grid, let parent = grid.superview else { return }
        parent.addSubview(preview, positioned: .above, relativeTo: grid)
        NSLayoutConstraint.activate([
            preview.leadingAnchor.constraint(equalTo: grid.leadingAnchor),
            preview.trailingAnchor.constraint(equalTo: grid.trailingAnchor),
            preview.topAnchor.constraint(equalTo: grid.topAnchor),
            preview.bottomAnchor.constraint(equalTo: grid.bottomAnchor),
        ])
        parent.layoutSubtreeIfNeeded()
        diff.fit()
        files.fit()
    }

    func clear() {
        preview.removeFromSuperview()
        files.review = nil
        files.selection = nil
        diff.sheet = DiffSheet(path: "", note: "")
        color = { $0 }
        locked = false
        isHidden = true
    }

    func lock() {
        guard let review = files.review else { return }
        let path = current?.path
        locked = true
        files.review = review.acceptedOnly
        listHeight.constant = 2 * files.top + CGFloat(min(4, files.rowCount)) * files.rowHeight
        files.choose(files.review?.files.firstIndex { $0.path == path } ?? 0)
    }

    private var current: ChatReview.File? {
        guard let row = files.selection, let review = files.review, review.files.indices.contains(row) else { return nil }
        return review.files[row]
    }

    private func decision(_ index: Int) -> ChatReview.Decision {
        guard let file = current, file.ids.indices.contains(index) else { return .pending }
        return files.review?.decisions[file.ids[index]] ?? .pending
    }

    private func selectFile() {
        guard let current else { return }
        diff.sheet = color(current.sheet)
        diff.scroll(.zero)
        title.stringValue = locked ? "Accepted changes" : "Review changes"
        title.toolTip = current.label
        refresh()
    }

    private func refresh() {
        guard let model = files.review, let current, let index = diff.sheet.selection else { return }
        let count = model.accepted.count
        summary.stringValue = "\(count) of \(model.decisions.count) accepted"
        if locked { summary.stringValue = "\(count) accepted" }
        summary.toolTip = summary.stringValue
        position.stringValue = current.kind == "edit" ? "Hunk \(index + 1) of \(current.ids.count)" : current.kind.capitalized
        previous.isHidden = current.ids.count == 1
        next.isHidden = previous.isHidden
        previous.isEnabled = index > 0
        next.isEnabled = index + 1 < current.ids.count
        accept.contentTintColor = decision(index) == .accepted ? .systemGreen : nil
        reject.contentTintColor = decision(index) == .rejected ? .systemRed : nil
        diff.setAccessibilityLabel("\(current.label), change \(position.stringValue), \(decision(index).rawValue)")
        for button in [acceptAll, rejectAll, acceptFile, rejectFile, accept, reject] {
            button.isEnabled = !locked
            button.isHidden = locked
        }
        acceptAll.isHidden = locked || model.files.count == 1
        rejectAll.isHidden = acceptAll.isHidden
        fileActions.isHidden = locked || model.decisions.count == 1
        files.needsDisplay = true
        diff.needsDisplay = true
        if !locked { onChange?(count > 0) }
    }

    private func decide(_ decision: ChatReview.Decision, _ ids: [Int]) {
        guard !locked else { return }
        files.review?.decide(decision, ids: ids)
        refresh()
    }

    @objc private func all(_ sender: NSButton) {
        guard let review = files.review else { return }
        decide(sender === acceptAll ? .accepted : .rejected, Array(review.decisions.keys))
    }

    @objc private func file(_ sender: NSButton) {
        guard let current else { return }
        decide(sender === acceptFile ? .accepted : .rejected, current.ids)
    }

    @objc private func hunk(_ sender: NSButton) {
        guard let current, let index = diff.sheet.selection else { return }
        decide(sender === accept ? .accepted : .rejected, [current.ids[index]])
    }

    private func toggleFile() {
        guard let current else { return }
        file(current.ids.allSatisfy { files.review?.decisions[$0] == .accepted } ? rejectFile : acceptFile)
    }

    @objc private func move(_ sender: NSButton) {
        diff.move(by: sender === previous ? -1 : 1)
        refresh()
    }

    private func key(_ event: NSEvent) -> Bool {
        switch event.specialKey {
        case .upArrow: move(previous)
        case .downArrow: move(next)
        case .leftArrow: window?.makeFirstResponder(files)
        case .delete, .backspace, .deleteForward: hunk(reject)
        default:
            if event.keyCode == 53 { window?.makeFirstResponder(files) }
            else if event.charactersIgnoringModifiers == " ", let index = diff.sheet.selection {
                hunk(decision(index) == .accepted ? reject : accept)
            } else { return false }
        }
        return true
    }
}

@MainActor
final class ReviewFiles: GitReviewRows {
    var review: ChatReview? { didSet { fit() } }
    var chooseProposal: ((Bool) -> Void)?
    var isLocked: (() -> Bool)?

    override func menu(for event: NSEvent) -> NSMenu? {
        guard let index = row(at: convert(event.locationInWindow, from: nil)) else { return nil }
        return actions(at: index)
    }

    func actions(at index: Int) -> NSMenu? {
        guard let model = review, model.files.indices.contains(index) else { return nil }
        let file = model.files[index]
        let menu = NSMenu()
        if isLocked?() == false {
            for accept in [true, false] {
                menu.addItem(DesktopMenuItem(accept ? "Accept File" : "Reject File") { [weak self] in
                    guard let self, isLocked?() == false, let review, review.files == model.files else { return }
                    choose(index)
                    chooseProposal?(accept)
                })
            }
        }
        menu.addItem(DesktopMenuItem("Copy Relative Path") { DesktopMenuItem.copyText(file.path) })
        return menu
    }

    var onSelect: (() -> Void)?
    var onToggle: (() -> Void)?
    var onOpen: (() -> Void)?
    override var rowCount: Int { review?.files.count ?? 0 }
    override var rowHeight: CGFloat { theme.scaled(37) }

    override func choose(_ index: Int) {
        guard (0..<rowCount).contains(index) else { return }
        selection = index
        reveal(index)
        onSelect?()
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        let point = convert(event.locationInWindow, from: nil)
        guard let index = row(at: point) else { return }
        choose(index)
        if point.x < theme.scaled(30) { onToggle?() }
        else if event.clickCount == 2 { onOpen?() }
    }

    override func keyDown(with event: NSEvent) {
        switch event.specialKey {
        case .upArrow: choose((selection ?? 0) - 1)
        case .downArrow: choose((selection ?? 0) + 1)
        case .carriageReturn, .enter, .rightArrow: onOpen?()
        default:
            if event.charactersIgnoringModifiers == " " { onToggle?() }
            else if !tookKey(event) { super.keyDown(with: event) }
        }
    }

    private func status(_ file: ChatReview.File) -> (String, String, NSColor) {
        let count = file.ids.filter { review?.decisions[$0] == .accepted }.count
        let rejected = file.ids.filter { review?.decisions[$0] == .rejected }.count
        let all = file.ids.count
        if count == all { return ("✓", "Accepted", .systemGreen) }
        if rejected == all { return ("×", "Rejected", .systemRed) }
        if count + rejected > 0 { return ("−", "\(count) of \(all) accepted", theme.text) }
        return ("○", "\(all) pending", theme.statusText)
    }

    override func describe(_ index: Int) -> (key: String, label: String) {
        guard let file = review?.files[index] else { return ("", "") }
        return (file.path, "\(file.kind.capitalized) \(file.label), \(status(file).1), \(file.added) added, \(file.removed) removed")
    }

    override func drawRow(_ index: Int, in frame: CGRect) {
        guard let file = review?.files[index] else { return }
        if index == selection { pill(frame) }
        let (mark, label, tint) = status(file)
        let x = theme.scaled(30)
        var icon = frame
        icon.origin.x = theme.scaled(12)
        write(mark, in: icon, color: tint, font: theme.mono(15, weight: .semibold))
        let top = CGRect(x: x, y: frame.minY, width: max(0, bounds.width - x - 10), height: frame.height * 0.56)
        write(file.label, in: top, color: theme.text, font: theme.mono(12, weight: .semibold), cut: .byTruncatingMiddle)
        var bottom = CGRect(x: x, y: top.maxY - 1, width: top.width, height: frame.height * 0.44)
        let counts = "\(file.kind.capitalized)  ·  \(label)"
        let showCounts = bottom.width >= theme.scaled(235) && file.kind != "move"
        if showCounts { bottom.size.width -= theme.scaled(83) }
        write(counts, in: bottom, color: theme.statusText, font: theme.mono(10), cut: .byTruncatingTail)
        if showCounts {
            bottom.origin.x = bounds.width - theme.scaled(87)
            write("+\(file.added)", in: bottom, color: .systemGreen, font: theme.mono(10))
            bottom.origin.x += theme.scaled(42)
            write("−\(file.removed)", in: bottom, color: .systemRed, font: theme.mono(10))
        }
    }
}
