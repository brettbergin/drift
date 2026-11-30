import AppKit

/// A small button of the find bar and the search panel: a few letters
/// or a symbol, on a faint pill while it is on.
///
/// As a switch it stays on until pressed again (Match Case); otherwise
/// it does its one thing (Replace).
@MainActor
public final class ChipButton: NSButton {
    private let label: String
    private let symbol: String?
    private let isSwitch: Bool

    public var theme: EditorTheme {
        didSet { restyle() }
    }

    /// Whether a switch is on.
    public var isOn: Bool {
        get { state == .on }
        set {
            state = newValue ? .on : .off
            restyle()
        }
    }

    /// `label` is what it says, and what it is called to someone who
    /// cannot see it; with `symbol`, an SF Symbol stands in for the
    /// words.
    public init(_ label: String, symbol: String? = nil, isSwitch: Bool = false, tip: String? = nil, theme: EditorTheme) {
        self.label = label
        self.symbol = symbol
        self.isSwitch = isSwitch
        self.theme = theme
        super.init(frame: .zero)
        setButtonType(isSwitch ? .pushOnPushOff : .momentaryChange)
        isBordered = false
        focusRingType = .none
        wantsLayer = true
        layer?.cornerRadius = 4
        toolTip = tip ?? label
        setAccessibilityLabel(tip ?? label)
        translatesAutoresizingMaskIntoConstraints = false
        setContentHuggingPriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .horizontal)
        if let symbol {
            let configuration = NSImage.SymbolConfiguration(pointSize: 10, weight: .medium)
            image = NSImage(systemSymbolName: symbol, accessibilityDescription: label)?
                .withSymbolConfiguration(configuration)
            imagePosition = .imageOnly
        }
        restyle()
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    /// How wide and tall it is: its words and a little room.
    override public var intrinsicContentSize: NSSize {
        if symbol != nil { return NSSize(width: 22, height: 20) }
        let width = (label as NSString).size(withAttributes: [.font: Rice.mono(11, weight: .medium)]).width
        return NSSize(width: ceil(width) + 12, height: 20)
    }

    /// Draws it as its state says. A press changes the state without
    /// telling the button, so whoever hears the press calls this.
    public func restyle() {
        let on = isSwitch && state == .on
        let color = on ? theme.text : (isSwitch ? theme.statusText : theme.text.withAlphaComponent(0.86))
        layer?.backgroundColor = theme.text.withAlphaComponent(on ? 0.2 : (isSwitch || symbol != nil ? 0 : 0.08)).cgColor
        contentTintColor = symbol == nil ? nil : theme.statusText
        if symbol == nil {
            attributedTitle = NSAttributedString(
                string: label, attributes: [.font: Rice.mono(11, weight: .medium), .foregroundColor: color]
            )
        }
    }
}

/// A field to type in, on a faint rounded box: what to look for, what
/// to put in its place, which files.
@MainActor
public final class BoxedField: NSView {
    public let field = NSTextField()
    private let placeholder: String

    public var theme: EditorTheme {
        didSet { restyle() }
    }

    public init(placeholder: String, theme: EditorTheme) {
        self.placeholder = placeholder
        self.theme = theme
        super.init(frame: .zero)
        wantsLayer = true
        layer?.cornerRadius = 5
        translatesAutoresizingMaskIntoConstraints = false
        field.isBordered = false
        field.drawsBackground = false
        field.focusRingType = .none
        field.font = Rice.mono(12)
        field.lineBreakMode = .byTruncatingTail
        field.usesSingleLineMode = true
        field.cell?.isScrollable = true
        field.cell?.wraps = false
        field.translatesAutoresizingMaskIntoConstraints = false
        field.setAccessibilityLabel(placeholder)
        field.setContentHuggingPriority(.defaultLow, for: .horizontal)
        field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        addSubview(field)
        NSLayoutConstraint.activate([
            field.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 6),
            field.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -6),
            field.centerYAnchor.constraint(equalTo: centerYAnchor),
            heightAnchor.constraint(equalToConstant: 22),
        ])
        restyle()
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    private func restyle() {
        layer?.backgroundColor = theme.text.withAlphaComponent(0.08).cgColor
        field.textColor = theme.text
        field.placeholderAttributedString = NSAttributedString(
            string: placeholder,
            attributes: [.font: Rice.mono(12), .foregroundColor: theme.statusText.withAlphaComponent(0.7)]
        )
    }

    /// A click anywhere on the box is a click in the field.
    override public func mouseDown(with _: NSEvent) {
        window?.makeFirstResponder(field)
    }
}
