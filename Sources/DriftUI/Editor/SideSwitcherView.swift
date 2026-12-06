import AppKit
import DriftCore

/// The row at the foot of the side: a small symbol for each thing that
/// can be down it, with no words but the pointer's. The one shown is
/// drawn in the look's accent, the rest faintly.
@MainActor
public final class SideSwitcherView: NSView {
    /// How tall it is at the usual size.
    static let height: CGFloat = 26

    /// Called with the view whose button was pressed.
    var onPick: ((SideView.Kind) -> Void)?

    /// What it offers, in order.
    public private(set) var views: [SideView] = []
    /// The one shown just now, drawn as chosen.
    public private(set) var chosen: SideView.Kind?
    /// One button for each of `views`.
    public private(set) var buttons: [NSButton] = []

    var theme = EditorTheme.standard {
        didSet { restyle() }
    }

    private let stack = NSStackView()
    /// How wide and tall each button is, as the look sizes it.
    private var sizes: [NSLayoutConstraint] = []

    override public init(frame: NSRect) {
        super.init(frame: frame)
        stack.orientation = .horizontal
        stack.alignment = .centerY
        stack.distribution = .fill
        stack.spacing = 2
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 8),
            stack.centerYAnchor.constraint(equalTo: centerYAnchor),
            stack.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -8),
        ])
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    /// Shows `views`, with `chosen` as the one down the side.
    func show(_ views: [SideView], chosen: SideView.Kind?) {
        if views != self.views {
            self.views = views
            for button in buttons { button.removeFromSuperview() }
            sizes = []
            buttons = views.map { view in
                let button = NSButton(title: "", target: self, action: #selector(pressed(_:)))
                button.isBordered = false
                button.imagePosition = .imageOnly
                button.toolTip = view.help
                button.setAccessibilityLabel(view.help)
                button.translatesAutoresizingMaskIntoConstraints = false
                stack.addArrangedSubview(button)
                sizes += [button.widthAnchor.constraint(equalToConstant: 22), button.heightAnchor.constraint(equalToConstant: 22)]
                return button
            }
        }
        self.chosen = chosen
        restyle()
    }

    private func restyle() {
        let size = theme.scaled(13)
        let config = NSImage.SymbolConfiguration(pointSize: size, weight: .regular)
        for (view, button) in zip(views, buttons) {
            button.image = NSImage(systemSymbolName: view.symbol, accessibilityDescription: view.help)?
                .withSymbolConfiguration(config)
            button.contentTintColor = view.kind == chosen ? theme.caret : theme.statusText.withAlphaComponent(0.55)
        }
        for size in sizes {
            size.constant = theme.scaled(22)
            size.isActive = true
        }
    }

    @objc private func pressed(_ sender: NSButton) {
        guard let index = buttons.firstIndex(of: sender) else { return }
        onPick?(views[index].kind)
    }
}
