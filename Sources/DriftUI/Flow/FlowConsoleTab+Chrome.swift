import AppKit
import DriftCore

// What the Flow Console's pages are put together from, so that what
// matters most on a page is seen first: cards that hold what belongs
// together, a mark for how a thing stands, a row with what it is on the
// left and what can be done about it on the right, one button made the
// one to press, and what was just done said in a banner.

/// A box with rounded corners around views that belong together.
final class ConsoleCard: NSView {
    let stack = NSStackView()

    init(_ views: [NSView], width: CGFloat, padding: CGFloat) {
        super.init(frame: .zero)
        wantsLayer = true
        translatesAutoresizingMaskIntoConstraints = false
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 8
        stack.translatesAutoresizingMaskIntoConstraints = false
        for view in views { stack.addArrangedSubview(view) }
        addSubview(stack)
        NSLayoutConstraint.activate([
            widthAnchor.constraint(equalToConstant: width),
            stack.leadingAnchor.constraint(equalTo: leadingAnchor, constant: padding),
            stack.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -padding),
            stack.topAnchor.constraint(equalTo: topAnchor, constant: padding - 2),
            stack.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -(padding - 2)),
        ])
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not used")
    }

    override var wantsUpdateLayer: Bool { true }

    override func updateLayer() {
        effectiveAppearance.performAsCurrentDrawingAppearance {
            layer?.backgroundColor = NSColor.labelColor.withAlphaComponent(0.045).cgColor
            layer?.borderColor = NSColor.labelColor.withAlphaComponent(0.10).cgColor
        }
        layer?.borderWidth = 1
        layer?.cornerRadius = 8
    }
}

extension FlowConsoleTab {
    /// How far a card's text is in from its edge.
    static let cardPadding: CGFloat = 14

    /// What a section is for, in a line under its title; nil where the
    /// section says it itself.
    static func about(_ section: FlowConsole.Section) -> String? {
        switch section {
        case .overview: "How this folder's sources and sinks, rules and commit check stand."
        case .requirements:
            "What must stay true of this folder, checked as you type and at every commit. The commit check refuses a commit that newly violates one."
        default: nil
        }
    }

    /// A card around what `build` makes. Text made inside wraps at the
    /// card's width, not the page's.
    func card(_ build: () -> [NSView]) -> NSView {
        let width = contentWidth
        cardInset += Self.cardPadding * 2
        defer { cardInset -= Self.cardPadding * 2 }
        return ConsoleCard(build(), width: width, padding: Self.cardPadding)
    }

    /// The mark for how a thing stands.
    func icon(_ tone: Assertions.Tone) -> NSImageView {
        let (name, color, said): (String, NSColor, String) = switch tone {
        case .good: ("checkmark.circle.fill", .systemGreen, "as it should be")
        case .attention: ("exclamationmark.triangle.fill", .systemOrange, "wants attention")
        case .info: ("info.circle", .secondaryLabelColor, "for your information")
        case .unknown: ("circle.dotted", .tertiaryLabelColor, "not known yet")
        }
        let image = NSImage(systemSymbolName: name, accessibilityDescription: said) ?? NSImage()
        let view = NSImageView(image: image)
        view.contentTintColor = color
        view.symbolConfiguration = NSImage.SymbolConfiguration(pointSize: 14, weight: .semibold)
        view.setContentHuggingPriority(.required, for: .horizontal)
        view.setContentCompressionResistancePriority(.required, for: .horizontal)
        return view
    }

    /// A row as wide as the text there is room for: `left` at its start,
    /// `right` at its end.
    func spread(_ left: [NSView], _ right: [NSView], alignment: NSLayoutConstraint.Attribute = .centerY) -> NSStackView {
        let space = NSView()
        space.setContentHuggingPriority(.init(1), for: .horizontal)
        space.setContentCompressionResistancePriority(.init(1), for: .horizontal)
        let row = NSStackView(views: left + [space] + right)
        row.orientation = .horizontal
        row.alignment = alignment
        row.spacing = 8
        row.widthAnchor.constraint(equalToConstant: contentWidth).isActive = true
        return row
    }

    /// Makes `button` the one to press on its page.
    func primary(_ button: NSButton) {
        button.bezelColor = .controlAccentColor
    }

    /// A line across a card, between its rows.
    func separator() -> NSView {
        let line = NSBox()
        line.boxType = .separator
        line.widthAnchor.constraint(equalToConstant: contentWidth).isActive = true
        return line
    }

    /// What was just done, or went wrong, said at the top of the page.
    func banner(_ text: String) -> NSView {
        card {
            let said = wrapping(text)
            said.preferredMaxLayoutWidth = contentWidth - 30
            register(said, "message")
            return [row([icon(.info), said])]
        }
    }

    /// A small button without a border that shows or hides what is
    /// under it: "Details", with which way it points.
    func disclosure(_ title: String, open: Bool, _ name: String, _ toggle: @escaping () -> Void) -> NSButton {
        let button = button("\(open ? "\u{25BE}" : "\u{25B8}") \(title)", name) { [weak self] in
            toggle()
            self?.rebuild(keepScroll: true)
        }
        button.isBordered = false
        button.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        button.contentTintColor = .secondaryLabelColor
        return button
    }

    /// A label at the start of a form's row, all of one width so that
    /// the fields line up.
    func formLabel(_ text: String) -> NSTextField {
        let label = NSTextField(labelWithString: text)
        label.alignment = .right
        label.textColor = .secondaryLabelColor
        label.widthAnchor.constraint(equalToConstant: 170).isActive = true
        return label
    }
}
