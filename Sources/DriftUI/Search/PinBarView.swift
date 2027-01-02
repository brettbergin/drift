import AppKit
import DriftCore

/// One pin, in the status line: what is pinned, on the color its text
/// is drawn on. Clicking it lets go of the pin.
@MainActor
public final class PinChip: NSButton {
    public let pin: Pin
    /// The color this pin's text is drawn on.
    public let color: NSColor

    /// The most of a pin a chip shows.
    static let longest = 20
    /// How tall a chip is at the config's font size.
    static let height: CGFloat = 16

    /// The look it is drawn in, which says how big.
    private let theme: EditorTheme

    init(pin: Pin, color: NSColor, theme: EditorTheme) {
        self.pin = pin
        self.color = color
        self.theme = theme
        super.init(frame: .zero)
        isBordered = false
        focusRingType = .none
        wantsLayer = true
        layer?.cornerRadius = 4 * theme.scale
        layer?.backgroundColor = color.cgColor
        setButtonType(.momentaryChange)
        let pattern = pin.query.pattern
        let shown = pattern.count > Self.longest ? String(pattern.prefix(Self.longest)) + "..." : pattern
        attributedTitle = NSAttributedString(
            string: shown, attributes: [.font: theme.mono(10.5, weight: .medium), .foregroundColor: theme.text]
        )
        toolTip = "Pinned: \(pattern)\nClick to let go of it."
        setAccessibilityLabel("Pin: \(pattern)")
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override public var intrinsicContentSize: NSSize {
        NSSize(width: ceil(attributedTitle.size().width) + theme.scaled(12), height: theme.scaled(Self.height))
    }
}

/// The pins, as chips in a row: at the left of the status line while
/// there are any, and no wider than nothing while there are none.
@MainActor
public final class PinBarView: NSView {
    private static let gap: CGFloat = 4

    public private(set) var chips: [PinChip] = []
    private let overflow = NSButton(title: "", target: nil, action: nil)
    private lazy var menuRoom = widthAnchor.constraint(greaterThanOrEqualToConstant: 0)


    /// What is pinned, by slot.
    public var pins: [Pin] = [] {
        didSet {
            if pins != oldValue { rebuild() }
        }
    }

    public var theme: EditorTheme {
        didSet { rebuild() }
    }

    /// Called with the slot of the pin whose chip was clicked.
    var onUnpin: ((Int) -> Void)?

    public init(theme: EditorTheme) {
        self.theme = theme
        super.init(frame: .zero)
        clipsToBounds = true
        overflow.image = NSImage(systemSymbolName: "pin.circle", accessibilityDescription: "More pinned searches")
        overflow.isBordered = false
        overflow.isHidden = true
        overflow.target = self
        overflow.action = #selector(showPins)
        overflow.toolTip = "More pinned searches"
        addSubview(overflow)
        menuRoom.priority = NSLayoutConstraint.Priority(400)
        menuRoom.isActive = true
        setContentHuggingPriority(.required, for: .horizontal)
        // Under the status text's, so that when both cannot fit it is
        // the pins that are cut.
        setContentCompressionResistancePriority(NSLayoutConstraint.Priority(200), for: .horizontal)
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override public var isFlipped: Bool { true }

    private func rebuild() {
        for chip in chips { chip.removeFromSuperview() }
        chips = pins.map { pin in
            // A pin's color goes by its slot, so it keeps it when
            // another pin is let go of.
            let colors = theme.pinMarks.isEmpty ? [theme.foundMark] : theme.pinMarks
            let chip = PinChip(pin: pin, color: colors[(pin.slot - 1) % colors.count], theme: theme)
            chip.target = self
            chip.action = #selector(chipPressed(_:))
            addSubview(chip)
            return chip
        }
        menuRoom.constant = min(intrinsicContentSize.width, theme.scaled(20))
        invalidateIntrinsicContentSize()
        needsLayout = true
    }

    @objc private func chipPressed(_ sender: PinChip) {
        onUnpin?(sender.pin.slot)
    }

    @objc private func showPins() {
        let menu = NSMenu()
        for chip in chips where chip.isHidden {
            let item = menu.addItem(withTitle: "Unpin " + chip.pin.query.pattern, action: #selector(unpin(_:)), keyEquivalent: "")
            item.target = self
            item.tag = chip.pin.slot
        }
        menu.popUp(positioning: nil, at: .zero, in: overflow)
    }

    @objc private func unpin(_ sender: NSMenuItem) {
        onUnpin?(sender.tag)
    }

    /// The room between two chips, at the size the look draws them.
    private var gap: CGFloat { theme.scaled(Self.gap) }

    override public var intrinsicContentSize: NSSize {
        let widths = chips.map(\.intrinsicContentSize.width).reduce(0, +)
        return NSSize(width: widths + gap * CGFloat(max(0, chips.count - 1)), height: theme.scaled(PinChip.height))
    }

    override public func layout() {
        super.layout()
        var x: CGFloat = 0
        let fits = intrinsicContentSize.width <= bounds.width
        let button = fits ? 0 : min(theme.scaled(20), bounds.width)
        var folded = false
        for chip in chips {
            let size = chip.intrinsicContentSize
            folded = folded || x + size.width > bounds.width - button
            chip.isHidden = folded
            if folded { continue }
            chip.frame = NSRect(x: x, y: (bounds.height - size.height) / 2, width: size.width, height: size.height)
            x += size.width + gap
        }
        overflow.isHidden = !folded
        overflow.frame = NSRect(x: min(x, bounds.width - button), y: 0, width: button, height: bounds.height)
    }
}
