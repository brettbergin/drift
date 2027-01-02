import AppKit
import DriftCore

/// The header across the top of a window, in the title bar's room: the
/// gate's light, the folders and the branch, and in the middle a field
/// that opens the palette and says what is in front. What each says is
/// `WindowHeader`'s (DriftCore); what clicking does is the window's.
@MainActor
public final class HeaderBarView: NSView {
    /// Room left for the window's own buttons at the left.
    public static let buttonsRoom: CGFloat = 78

    /// The gate's light, and the words beside it.
    public let gateButton = HeaderBarView.button("header.gate")
    /// The folder in front, and how many more.
    public let folderButton = HeaderBarView.button("header.folders")
    /// The branch, and how far it is from what it follows.
    public let branchButton = HeaderBarView.button("header.branch")
    /// The field in the middle.
    public let paletteField = HeaderFieldView()
    let chatButton = HeaderBarView.button("header.chat")

    public var onGate: ((NSView) -> Void)?
    public var onFolders: ((NSView) -> Void)?
    public var onBranch: ((NSView) -> Void)?
    public var onPalette: (() -> Void)? {
        get { paletteField.onClick }
        set { paletteField.onClick = newValue }
    }

    private lazy var paletteHeight = paletteField.heightAnchor.constraint(equalToConstant: 22)
    /// The font its words are in.
    public var font: NSFont = Rice.mono(11) {
        didSet {
            paletteField.font = font
            paletteHeight.constant = max(22, ceil(font.ascender - font.descender) + 4)
            restyle()
        }
    }

    /// What the light shows now; nil hides it.
    public private(set) var light: WindowHeader.Light?

    override public init(frame: NSRect) {
        super.init(frame: frame)
        gateButton.target = self
        gateButton.action = #selector(gateClicked)
        folderButton.target = self
        folderButton.action = #selector(foldersClicked)
        branchButton.target = self
        branchButton.action = #selector(branchClicked)
        folderButton.image = Self.symbol("folder")
        branchButton.image = Self.symbol("arrow.triangle.branch")
        gateButton.image = Self.symbol("circle.fill", size: 8)
        for view in [gateButton, folderButton, branchButton] { view.isHidden = true }
        paletteField.setAccessibilityIdentifier("header.palette")
        let row = NSStackView(views: [gateButton, folderButton, branchButton])
        row.orientation = .horizontal
        row.spacing = 10
        row.translatesAutoresizingMaskIntoConstraints = false
        paletteField.translatesAutoresizingMaskIntoConstraints = false
        chatButton.image = Self.symbol("bubble.left.and.bubble.right", size: 14)
        chatButton.setAccessibilityLabel("Toggle Ask Drift")
        chatButton.toolTip = "Toggle Ask Drift (Command-Option-Shift-A)"
        chatButton.translatesAutoresizingMaskIntoConstraints = false
        addSubview(chatButton)
        addSubview(row)
        addSubview(paletteField)
        let centered = paletteField.centerXAnchor.constraint(equalTo: centerXAnchor)
        centered.priority = NSLayoutConstraint.Priority(470)
        let wide = paletteField.widthAnchor.constraint(equalToConstant: 420)
        wide.priority = NSLayoutConstraint.Priority(480)
        // Nothing here holds the window wider than it is (each wish is
        // under the window's own size, 500): in a narrow window the
        // field gives way, and then the row.
        let clear = paletteField.leadingAnchor.constraint(greaterThanOrEqualTo: row.trailingAnchor, constant: 16)
        clear.priority = NSLayoutConstraint.Priority(499)
        let least = paletteField.widthAnchor.constraint(greaterThanOrEqualToConstant: 120)
        least.priority = NSLayoutConstraint.Priority(495)
        let rowFits = row.trailingAnchor.constraint(lessThanOrEqualTo: chatButton.leadingAnchor, constant: -8)
        rowFits.priority = NSLayoutConstraint.Priority(460)
        row.clipsToBounds = true
        row.setClippingResistancePriority(NSLayoutConstraint.Priority(490), for: .horizontal)
        row.setHuggingPriority(.defaultLow, for: .horizontal)
        NSLayoutConstraint.activate([
            row.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Self.buttonsRoom),
            row.centerYAnchor.constraint(equalTo: centerYAnchor),
            paletteField.centerYAnchor.constraint(equalTo: centerYAnchor),
            paletteHeight,
            chatButton.widthAnchor.constraint(equalToConstant: 28),
            chatButton.centerYAnchor.constraint(equalTo: centerYAnchor),
            chatButton.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -8),
            paletteField.trailingAnchor.constraint(lessThanOrEqualTo: chatButton.leadingAnchor, constant: -8),
            paletteField.widthAnchor.constraint(greaterThanOrEqualToConstant: 0),
            clear,
            least,
            rowFits,
            centered,
            wide,
        ])
        restyle()
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    /// The title bar's room drags the window, between the controls.
    override public var mouseDownCanMoveWindow: Bool { true }

    // MARK: What it shows

    /// Shows the gate's light; nil hides it.
    public func show(light: WindowHeader.Light?) {
        self.light = light
        gateButton.isHidden = light == nil || light?.label.isEmpty == true
        gateButton.toolTip = light?.tip
        restyle()
    }

    /// Shows the folders; nil hides them.
    public func show(folders: String?, tip: String?) {
        folderButton.isHidden = folders == nil
        folderButton.toolTip = tip
        set(folderButton, folders ?? "")
    }

    /// Shows the branch; nil hides it.
    public func show(branch: String?, tip: String?) {
        branchButton.isHidden = branch == nil
        branchButton.toolTip = tip
        set(branchButton, branch ?? "")
    }

    /// What the field in the middle says: what is in front.
    public func show(title: String) {
        paletteField.title = title
    }

    /// The color of a tone of the light.
    public static func color(_ tone: WindowHeader.Light.Tone) -> NSColor {
        switch tone {
        case .good: NSColor(srgbRed: 0.45, green: 0.80, blue: 0.48, alpha: 1)
        case .bad: NSColor(srgbRed: 0.95, green: 0.33, blue: 0.36, alpha: 1)
        case .warn: NSColor(srgbRed: 0.93, green: 0.76, blue: 0.30, alpha: 1)
        case .quiet: Rice.subtext
        }
    }

    private func restyle() {
        gateButton.contentTintColor = Self.color(light?.tone ?? .quiet)
        set(gateButton, light?.label ?? "", color: light?.tone == .bad ? Self.color(.bad) : Rice.text)
        set(folderButton, folderButton.attributedTitle.string)
        set(branchButton, branchButton.attributedTitle.string)
    }

    private func set(_ button: NSButton, _ text: String, color: NSColor = Rice.text) {
        button.attributedTitle = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: color])
        if button !== gateButton { button.contentTintColor = Rice.subtext }
    }

    private static func button(_ identifier: String) -> NSButton {
        let button = NSButton(title: "", target: nil, action: nil)
        button.isBordered = false
        button.imagePosition = .imageLeading
        button.imageHugsTitle = true
        button.setAccessibilityIdentifier(identifier)
        button.setContentHuggingPriority(.required, for: .horizontal)
        button.setContentCompressionResistancePriority(NSLayoutConstraint.Priority(490), for: .horizontal)
        button.lineBreakMode = .byTruncatingTail
        return button
    }

    static func symbol(_ name: String, size: CGFloat = 11) -> NSImage? {
        NSImage(systemSymbolName: name, accessibilityDescription: nil)?
            .withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: size, weight: .regular))
    }

    @objc private func gateClicked() { onGate?(gateButton) }
    @objc private func foldersClicked() { onFolders?(folderButton) }
    @objc private func branchClicked() { onBranch?(branchButton) }
}

/// The field in the middle of the header: looks like a place to type,
/// and opens the palette when clicked.
@MainActor
public final class HeaderFieldView: NSView {
    public var title = "" {
        didSet {
            if title != oldValue {
                needsDisplay = true
                setAccessibilityLabel(title)
            }
        }
    }

    public var font: NSFont = Rice.mono(11) {
        didSet { needsDisplay = true }
    }

    /// The palette's keys, at the right.
    public var keys = "\u{21E7}\u{2318}P" {
        didSet { needsDisplay = true }
    }

    public var onClick: (() -> Void)?

    private var hovered = false {
        didSet { if hovered != oldValue { needsDisplay = true } }
    }

    private var tracking: NSTrackingArea?

    override public init(frame: NSRect) {
        super.init(frame: frame)
        setAccessibilityRole(.button)
        toolTip = "Command Palette: find a command, a file, or a symbol"
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override public var mouseDownCanMoveWindow: Bool { false }

    override public func accessibilityPerformPress() -> Bool {
        onClick?()
        return true
    }

    override public func mouseDown(with _: NSEvent) {}

    override public func mouseUp(with event: NSEvent) {
        if bounds.contains(convert(event.locationInWindow, from: nil)) { onClick?() }
    }

    override public func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let area = NSTrackingArea(rect: bounds, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self)
        addTrackingArea(area)
        tracking = area
    }

    override public func mouseEntered(with _: NSEvent) { hovered = true }
    override public func mouseExited(with _: NSEvent) { hovered = false }

    override public func draw(_: NSRect) {
        let box = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: 6, yRadius: 6)
        NSColor.white.withAlphaComponent(hovered ? 0.10 : 0.06).setFill()
        box.fill()
        NSColor.white.withAlphaComponent(0.10).setStroke()
        box.lineWidth = 1
        box.stroke()
        let inset: CGFloat = 8
        var left = inset
        if let glass = HeaderBarView.symbol("magnifyingglass", size: 10) {
            let tinted = glass.tinted(Rice.subtext)
            let size = tinted.size
            tinted.draw(in: NSRect(x: left, y: (bounds.height - size.height) / 2, width: size.width, height: size.height))
            left += size.width + 6
        }
        let keyAttributes: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: Rice.subtext.withAlphaComponent(0.7)]
        let keyWidth = ceil((keys as NSString).size(withAttributes: keyAttributes).width)
        let keyRect = NSRect(x: bounds.width - inset - keyWidth, y: 0, width: keyWidth, height: bounds.height)
        draw(keys, in: keyRect, attributes: keyAttributes)
        let text = title.isEmpty ? "Search or run a command" : title
        let paragraph = NSMutableParagraphStyle()
        paragraph.lineBreakMode = .byTruncatingMiddle
        paragraph.alignment = .center
        let attributes: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: Rice.subtext, .paragraphStyle: paragraph]
        draw(text, in: NSRect(x: left, y: 0, width: max(0, keyRect.minX - 6 - left), height: bounds.height), attributes: attributes)
    }

    private func draw(_ text: String, in rect: NSRect, attributes: [NSAttributedString.Key: Any]) {
        let height = ceil((text as NSString).size(withAttributes: attributes).height)
        (text as NSString).draw(
            with: NSRect(x: rect.minX, y: (bounds.height - height) / 2, width: rect.width, height: height),
            options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine],
            attributes: attributes
        )
    }
}

private extension NSImage {
    /// The symbol in `color`, to be drawn.
    func tinted(_ color: NSColor) -> NSImage {
        let image = NSImage(size: size, flipped: false) { rect in
            self.draw(in: rect)
            color.set()
            rect.fill(using: .sourceAtop)
            return true
        }
        return image
    }
}
