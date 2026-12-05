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
        if symbol != nil { imagePosition = .imageOnly }
        restyle()
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    /// How wide and tall it is: its words and a little room, as big as
    /// its look draws them.
    override public var intrinsicContentSize: NSSize {
        let height = theme.scaled(20)
        if symbol != nil { return NSSize(width: theme.scaled(22), height: height) }
        let width = (label as NSString).size(withAttributes: [.font: theme.mono(11, weight: .medium)]).width
        return NSSize(width: ceil(width) + theme.scaled(12), height: height)
    }

    /// Draws it as its state says. A press changes the state without
    /// telling the button, so whoever hears the press calls this.
    public func restyle() {
        let on = isSwitch && state == .on
        let color = on ? theme.text : (isSwitch ? theme.statusText : theme.text.withAlphaComponent(0.86))
        layer?.cornerRadius = 4 * theme.scale
        layer?.backgroundColor = theme.text.withAlphaComponent(on ? 0.2 : (isSwitch || symbol != nil ? 0 : 0.08)).cgColor
        contentTintColor = symbol == nil ? nil : theme.statusText
        if let symbol {
            let configuration = NSImage.SymbolConfiguration(pointSize: 10 * theme.scale, weight: .medium)
            image = NSImage(systemSymbolName: symbol, accessibilityDescription: label)?
                .withSymbolConfiguration(configuration)
        } else {
            attributedTitle = NSAttributedString(
                string: label, attributes: [.font: theme.mono(11, weight: .medium), .foregroundColor: color]
            )
        }
        invalidateIntrinsicContentSize()
    }
}

/// A field to type in, on a faint rounded box: what to look for, what
/// to put in its place, which files.
@MainActor
public final class BoxedField: NSView {
    public let field: NSTextField = LineField()
    private let placeholder: String
    /// How tall the box is, which its look says.
    private var height: NSLayoutConstraint?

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
        field.lineBreakMode = .byTruncatingTail
        // A line break pasted in, or typed with Option-Return, is kept:
        // it is something to look for. The field stays one line tall.
        field.usesSingleLineMode = false
        field.cell?.isScrollable = true
        field.cell?.wraps = false
        field.translatesAutoresizingMaskIntoConstraints = false
        field.setAccessibilityLabel(placeholder)
        field.setContentHuggingPriority(.defaultLow, for: .horizontal)
        field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        addSubview(field)
        let height = heightAnchor.constraint(equalToConstant: 22)
        self.height = height
        NSLayoutConstraint.activate([
            field.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 6),
            field.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -6),
            field.centerYAnchor.constraint(equalTo: centerYAnchor),
            height,
        ])
        restyle()
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    private func restyle() {
        layer?.cornerRadius = 5 * theme.scale
        layer?.backgroundColor = theme.text.withAlphaComponent(0.08).cgColor
        height?.constant = theme.scaled(22)
        field.font = theme.mono(12)
        field.textColor = theme.text
        field.placeholderAttributedString = NSAttributedString(
            string: placeholder,
            attributes: [.font: theme.mono(12), .foregroundColor: theme.statusText.withAlphaComponent(0.7)]
        )
    }

    /// A click anywhere on the box is a click in the field.
    override public func mouseDown(with _: NSEvent) {
        window?.makeFirstResponder(field)
    }
}

/// A field one line tall that keeps the line breaks put in it, which
/// a field in single-line mode turns into spaces: text that runs
/// across lines is something to look for. The line with the caret is
/// the one shown.
@MainActor
final class LineField: NSTextField {
    override var intrinsicContentSize: NSSize {
        guard let cell = cell?.copy() as? NSCell else { return super.intrinsicContentSize }
        cell.stringValue = "X"
        return NSSize(width: NSView.noIntrinsicMetric, height: cell.cellSize.height)
    }
}
