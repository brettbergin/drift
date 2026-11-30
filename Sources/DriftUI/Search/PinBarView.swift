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

    init(pin: Pin, color: NSColor, textColor: NSColor) {
        self.pin = pin
        self.color = color
        super.init(frame: .zero)
        isBordered = false
        focusRingType = .none
        wantsLayer = true
        layer?.cornerRadius = 4
        layer?.backgroundColor = color.cgColor
        setButtonType(.momentaryChange)
        let pattern = pin.query.pattern
        let shown = pattern.count > Self.longest ? String(pattern.prefix(Self.longest)) + "..." : pattern
        attributedTitle = NSAttributedString(
            string: shown, attributes: [.font: Rice.mono(10.5, weight: .medium), .foregroundColor: textColor]
        )
        toolTip = "Pinned: \(pattern)\nClick to let go of it."
        setAccessibilityLabel("Pin: \(pattern)")
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override public var intrinsicContentSize: NSSize {
        NSSize(width: ceil(attributedTitle.size().width) + 12, height: 16)
    }
}

/// The pins, as chips in a row: at the left of the status line while
/// there are any, and no wider than nothing while there are none.
@MainActor
public final class PinBarView: NSView {
    private static let gap: CGFloat = 4

    public private(set) var chips: [PinChip] = []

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
            let chip = PinChip(pin: pin, color: colors[(pin.slot - 1) % colors.count], textColor: theme.text)
            chip.target = self
            chip.action = #selector(chipPressed(_:))
            addSubview(chip)
            return chip
        }
        invalidateIntrinsicContentSize()
        needsLayout = true
    }

    @objc private func chipPressed(_ sender: PinChip) {
        onUnpin?(sender.pin.slot)
    }

    override public var intrinsicContentSize: NSSize {
        let widths = chips.map(\.intrinsicContentSize.width).reduce(0, +)
        return NSSize(width: widths + Self.gap * CGFloat(max(0, chips.count - 1)), height: 16)
    }

    override public func layout() {
        super.layout()
        var x: CGFloat = 0
        for chip in chips {
            let size = chip.intrinsicContentSize
            chip.frame = NSRect(x: x, y: (bounds.height - size.height) / 2, width: size.width, height: size.height)
            x += size.width + Self.gap
        }
    }
}
