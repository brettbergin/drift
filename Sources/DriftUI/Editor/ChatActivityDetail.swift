import AppKit
import DriftCore

/// Both the command log and source inspector display inert, selectable text.
/// Never interpret terminal output as a link, markup or an action.
@MainActor
final class ActivityText: NSTextView {
    var onLeave: (() -> Void)?
    var onJump: ((UUID, ChatActivity.Location) -> Void)?
    private var checkID: UUID?
    var isCheckOutput: Bool { checkID != nil }
    private var links: [ChatActivity.Location] = []

    // Only ranges supplied and validated for this exact snapshot can act.
    // Never forward an untrusted string to the system URL handler.
    override func clicked(onLink link: Any, at charIndex: Int) {
        guard let checkID, let target = links.first(where: { NSLocationInRange(charIndex, $0.link) }) else { return }
        onJump?(checkID, target)
    }

    func showOutput(_ item: ChatActivity.Entry, theme: EditorTheme, size: CGFloat) {
        show(item.checkText ?? "", theme: theme, font: theme.mono(size))
        checkID = item.id
        links = item.locations
        for place in links {
            textStorage?.addAttributes([.link: item.id.uuidString,
                                        .toolTip: "Show \(place.path) at line \(place.line)"], range: place.link)
        }
        if let first = links.first { scrollRangeToVisible(first.link) }
    }

    func reset() {
        checkID = nil
        links = []
        string = ""
    }

    func install(in scroll: NSScrollView) {
        isEditable = false
        isSelectable = true
        isRichText = false
        isAutomaticLinkDetectionEnabled = false
        isAutomaticDataDetectionEnabled = false
        isVerticallyResizable = true
        isHorizontallyResizable = false
        autoresizingMask = [.width]
        textContainer?.widthTracksTextView = true
        scroll.documentView = self
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.scrollerStyle = .overlay
    }

    override func keyDown(with event: NSEvent) {
        if event.keyCode == 53 { onLeave?() }
        else { super.keyDown(with: event) }
    }

    func show(_ value: String, theme: EditorTheme, font: NSFont, colors: [SyntaxStretch] = []) {
        checkID = nil
        links = []
        let style = NSMutableParagraphStyle()
        style.lineSpacing = 2
        let rendered = NSMutableAttributedString(string: value, attributes: [
            .font: font, .foregroundColor: theme.text, .paragraphStyle: style
        ])
        for part in colors where theme.syntax.indices.contains(part.role.number)
            && part.range.lowerBound >= 0 && part.range.upperBound <= rendered.length {
            rendered.addAttribute(.foregroundColor, value: theme.syntax[part.role.number],
                                  range: NSRange(location: part.range.lowerBound, length: part.range.count))
        }
        backgroundColor = theme.background.withAlphaComponent(1)
        textStorage?.setAttributedString(rendered)
        setSelectedRange(NSRange(location: 0, length: 0))
        scrollToBeginningOfDocument(nil)
    }
}

/// One expandable check at a time. Its identity, not its list index, selects
/// the log so an earlier failure stays readable while a retry is running.
@MainActor
final class ActivityCheckView: NSView {
    let text = ActivityText()
    private let expand = NSButton(title: "Expand Output", target: nil, action: nil)
    var onExpand: (() -> Void)?
    let copy = NSButton(title: "Copy Output", target: nil, action: nil)
    private let title = NSTextField(labelWithString: "")
    private let scroll = NSScrollView()
    private(set) var step: UUID?
    var onClose: (() -> Void)?

    override init(frame: NSRect) {
        super.init(frame: frame)
        isHidden = true
        translatesAutoresizingMaskIntoConstraints = false
        wantsLayer = true
        layer?.cornerRadius = 6
        layer?.masksToBounds = true
        title.font = .systemFont(ofSize: 12, weight: .semibold)
        title.lineBreakMode = .byTruncatingMiddle
        title.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        title.setContentHuggingPriority(.defaultLow, for: .horizontal)
        copy.target = self
        copy.action = #selector(copyOutput)
        copy.controlSize = .small
        copy.bezelStyle = .accessoryBarAction
        let close = NSButton(image: NSImage(systemSymbolName: "xmark", accessibilityDescription: "Collapse check")!,
                             target: self, action: #selector(collapse))
        close.isBordered = false
        close.controlSize = .small
        close.toolTip = "Collapse check (Esc)"
        expand.target = self
        expand.action = #selector(enlarge)
        expand.image = NSImage(systemSymbolName: "arrow.up.left.and.arrow.down.right", accessibilityDescription: nil)
        expand.imagePosition = .imageOnly
        expand.isBordered = false
        expand.controlSize = .small
        expand.toolTip = "Expand output in the editor"
        expand.setAccessibilityLabel("Expand Output")
        let header = NSStackView(views: [title, NSView(), copy, expand, close])
        let height = header.heightAnchor.constraint(equalToConstant: 26)
        headerHeight = height
        header.spacing = 6
        text.install(in: scroll)
        text.textContainerInset = NSSize(width: 6, height: 6)
        text.onLeave = { [weak self] in self?.collapse() }
        for view in [header, scroll] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            header.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 10),
            header.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -8),
            header.topAnchor.constraint(equalTo: topAnchor),
            height,
            scroll.leadingAnchor.constraint(equalTo: leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor),
            scroll.topAnchor.constraint(equalTo: header.bottomAnchor),
            scroll.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    @objc private func enlarge() { onExpand?() }

    @objc private func collapse() { onClose?() }

    @objc private func copyOutput() {
        guard let step, !text.string.isEmpty else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text.string, forType: .string)
        copy.title = "Copied"
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(1))
            if self?.step == step { self?.copy.title = "Copy Output" }
        }
    }

    private var headerHeight: NSLayoutConstraint?

    func restyle(_ theme: EditorTheme) {
        title.font = .systemFont(ofSize: 12 * theme.scale, weight: .semibold)
        headerHeight?.constant = max(26, title.intrinsicContentSize.height + 4)
        text.font = theme.mono(12)
    }

    func show(_ item: ChatActivity.Entry, theme: EditorTheme) {
        guard let output = item.checkText else { return }
        let label = "\(item.label)  ·  \(item.badge)"
        if step == item.id && label == title.stringValue && text.string == output { return }
        step = item.id
        isHidden = false
        title.stringValue = label
        title.textColor = switch item.state {
        case .failed: .systemRed
        case .skipped, .waiting: .systemOrange
        case .passed: .systemGreen
        default: theme.text
        }
        layer?.backgroundColor = (theme.background.blended(withFraction: 0.09, of: theme.text)
            ?? theme.background).withAlphaComponent(1).cgColor
        copy.title = "Copy Output"
        copy.isEnabled = item.state != .running && item.state != .waiting
        expand.isEnabled = copy.isEnabled
        text.setAccessibilityLabel(label)
        text.showOutput(item, theme: theme, size: 12)
    }

    func clear() {
        step = nil
        isHidden = true
        text.reset()
        text.setAccessibilityLabel(nil)
        title.stringValue = ""
    }
}

/// An in-place, read-only view above the editor or active proposal. Does
/// not open a document, change a buffer, or bind any Git actions.
@MainActor
final class ActivityPreview {
    let view = ChatReviewView.Preview()
    let source = ActivityText()
    let diff = DiffView(theme: .standard)
    private let scroll = NSScrollView()
    private let changes = NSScrollView()
    private let title = NSTextField(labelWithString: "")
    private let caption = NSTextField(labelWithString: "")
    private let close = NSButton(title: "Close Preview", target: nil, action: nil)
    var onDismiss: (() -> Void)?

    init() {
        view.translatesAutoresizingMaskIntoConstraints = false
        view.clipsToBounds = true
        title.font = .monospacedSystemFont(ofSize: 12, weight: .semibold)
        title.lineBreakMode = .byTruncatingMiddle
        caption.font = .systemFont(ofSize: 11)
        caption.lineBreakMode = .byTruncatingTail
        for field in [title, caption] {
            field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        }
        let labels = NSStackView(views: [title, caption])
        labels.orientation = .vertical
        labels.alignment = .leading
        labels.spacing = 2
        title.widthAnchor.constraint(equalTo: labels.widthAnchor).isActive = true
        caption.widthAnchor.constraint(equalTo: labels.widthAnchor).isActive = true
        close.target = self
        close.action = #selector(back)
        close.controlSize = .small
        close.toolTip = "Close Preview (Esc)"
        close.setContentCompressionResistancePriority(.required, for: .horizontal)
        close.setContentHuggingPriority(.required, for: .horizontal)
        let bar = NSView()
        let height = bar.heightAnchor.constraint(equalToConstant: 46)
        headerHeight = height
        for child in [labels, close] as [NSView] {
            child.translatesAutoresizingMaskIntoConstraints = false
            bar.addSubview(child)
        }
        NSLayoutConstraint.activate([
            height,
            labels.leadingAnchor.constraint(equalTo: bar.leadingAnchor, constant: 12),
            labels.trailingAnchor.constraint(equalTo: close.leadingAnchor, constant: -8),
            labels.centerYAnchor.constraint(equalTo: bar.centerYAnchor),
            close.trailingAnchor.constraint(equalTo: bar.trailingAnchor, constant: -10),
            close.centerYAnchor.constraint(equalTo: bar.centerYAnchor),
        ])
        source.install(in: scroll)
        source.textContainerInset = NSSize(width: 12, height: 12)
        source.onLeave = { [weak self] in self?.back() }
        changes.documentView = diff
        changes.hasVerticalScroller = true
        changes.hasHorizontalScroller = true
        changes.autohidesScrollers = true
        diff.onLeave = { [weak self] in self?.back() }
        for child in [bar, scroll, changes] as [NSView] {
            child.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(child)
            child.leadingAnchor.constraint(equalTo: view.leadingAnchor).isActive = true
            child.trailingAnchor.constraint(equalTo: view.trailingAnchor).isActive = true
        }
        bar.topAnchor.constraint(equalTo: view.topAnchor).isActive = true
        for body in [scroll, changes] {
            body.topAnchor.constraint(equalTo: bar.bottomAnchor).isActive = true
            body.bottomAnchor.constraint(equalTo: view.bottomAnchor).isActive = true
        }
    }

    private var headerHeight: NSLayoutConstraint?

    func restyle(_ theme: EditorTheme) {
        title.font = .monospacedSystemFont(ofSize: 12 * theme.scale, weight: .semibold)
        caption.font = .systemFont(ofSize: 11 * theme.scale)
        headerHeight?.constant = max(46, title.intrinsicContentSize.height + caption.intrinsicContentSize.height + 14)
        diff.theme = theme
        source.font = source.isCheckOutput ? theme.mono(13) : theme.font
    }

    @objc private func back() { dismiss() }

    func dismiss() {
        guard view.superview != nil else { return }
        view.removeFromSuperview()
        source.reset()
        diff.sheet = DiffSheet(path: "", note: "")
        title.stringValue = ""
        title.toolTip = nil
        caption.stringValue = ""
        source.setAccessibilityLabel(nil)
        diff.setAccessibilityLabel(nil)
        onDismiss?()
    }

    func show(_ item: ChatActivity.Entry, over grid: NSView, theme: EditorTheme, session: EngineSession?,
              location: ChatActivity.Location? = nil) {
        guard let parent = grid.superview, item.canInspect else { return }
        let path = item.files.first ?? ""
        if view.superview == nil {
            parent.addSubview(view, positioned: .above, relativeTo: nil)
            NSLayoutConstraint.activate([
                view.leadingAnchor.constraint(equalTo: grid.leadingAnchor),
                view.trailingAnchor.constraint(equalTo: grid.trailingAnchor),
                view.topAnchor.constraint(equalTo: grid.topAnchor),
                view.bottomAnchor.constraint(equalTo: grid.bottomAnchor),
            ])
        }
        title.stringValue = item.isCheck ? item.label : item.detail
        title.toolTip = title.stringValue
        title.textColor = theme.text
        caption.textColor = theme.statusText
        view.fill = (theme.background.blended(withFraction: 0.08, of: theme.text) ?? theme.background).withAlphaComponent(1)
        let sheet: DiffSheet?
        switch item.snapshot {
        case nil:
            sheet = nil
            caption.stringValue = "\(item.badge)  ·  Check output"
            source.setAccessibilityLabel(item.description)
            if let location {
                title.stringValue = "\(location.path):\(location.line)"
                title.toolTip = title.stringValue
                caption.stringValue = "Checked code  ·  Line \(location.line)  ·  Read only"
                source.setAccessibilityLabel(title.stringValue)
                let colors = (try? session?.syntaxRoles(of: location.text, like: location.path)) ?? []
                source.show(location.text, theme: theme, font: theme.font, colors: colors)
                source.textStorage?.addAttribute(.backgroundColor, value: NSColor.systemRed.withAlphaComponent(0.22),
                                                 range: location.highlight)
            } else {
                source.showOutput(item, theme: theme, size: 13)
            }
        case .source(let text):
            sheet = nil
            caption.stringValue = item.kind == .read ? "File snapshot  ·  Read only" : "\(item.label)  ·  Read only"
            source.setAccessibilityLabel(item.description)
            let colors = (try? session?.syntaxRoles(of: text, like: path)) ?? []
            source.show(text, theme: theme, font: theme.font, colors: colors)
        case .region(let excerpt):
            sheet = excerpt
            caption.stringValue = "Draft excerpt  ·  Read only"
        case .proposal(let file):
            sheet = file.sheet
            caption.stringValue = [item.label, item.badge, "Read only"].filter { !$0.isEmpty }.joined(separator: "  ·  ")
        }
        scroll.isHidden = sheet != nil
        changes.isHidden = sheet == nil
        if var sheet {
            source.reset()
            diff.theme = theme
            sheet.color { text in
                text.utf16.count > 400_000 ? [] : ((try? session?.syntaxRoles(of: text, like: path)) ?? [])
            }
            diff.sheet = sheet
            diff.setAccessibilityLabel(item.description)
            diff.scroll(.zero)
        } else {
            diff.sheet = DiffSheet(path: "", note: "")
        }
        parent.layoutSubtreeIfNeeded()
        diff.fit()
        view.window?.makeFirstResponder(sheet == nil ? source : diff)
        if let location {
            source.setSelectedRange(location.highlight)
            source.scrollRangeToVisible(location.highlight)
        }
    }
}
