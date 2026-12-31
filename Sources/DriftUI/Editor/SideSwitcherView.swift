import AppKit
import DriftCore

/// The row at the foot of the side: a symbol for each thing that can be
/// down it, with no words but the pointer's. The row's width is shared
/// out equally among them (`SideRowLayout`), so they spread across the
/// side and follow its edge; what does not fit goes in a menu behind
/// the last symbol. The one shown is drawn in the look's accent, the
/// rest faintly.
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
    /// One button for each of `views`; those that did not fit are hidden.
    public private(set) var buttons: [NSButton] = []
    /// The button for the views that did not fit, hidden when all do.
    public let moreButton = NSButton(title: "", target: nil, action: nil)

    var theme = EditorTheme.standard {
        didSet { needsLayout = true; needsDisplay = true }
    }

    /// How the row was last fitted to its width.
    private var fitted: SideRowLayout?

    override public init(frame: NSRect) {
        super.init(frame: frame)
        moreButton.target = self
        moreButton.action = #selector(showMore(_:))
        moreButton.isBordered = false
        moreButton.imagePosition = .imageOnly
        moreButton.toolTip = "More"
        moreButton.setAccessibilityLabel("More")
        moreButton.isHidden = true
        addSubview(moreButton)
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
            buttons = views.map { view in
                let button = NSButton(title: "", target: self, action: #selector(pressed(_:)))
                button.isBordered = false
                button.imagePosition = .imageOnly
                button.imageScaling = .scaleNone
                button.toolTip = view.help
                button.setAccessibilityLabel(view.help)
                addSubview(button)
                return button
            }
        }
        if self.chosen != chosen { needsDisplay = true }
        self.chosen = chosen
        needsLayout = true
    }

    override public func draw(_ dirty: NSRect) {
        if chosen == .changes {
            theme.background.withAlphaComponent(1).setFill()
            bounds.fill()
            theme.text.withAlphaComponent(0.055).setFill()
            bounds.fill()
        }
    }

    override public func layout() {
        super.layout()
        let layout = SideRowLayout.fit(
            views.map(\.kind), chosen: chosen, width: Double(bounds.width), scale: Double(theme.scale)
        )
        fitted = layout
        let config = NSImage.SymbolConfiguration(pointSize: CGFloat(layout.symbolSize), weight: .regular)
        let faint = theme.statusText.withAlphaComponent(0.55)
        for button in buttons { button.isHidden = true }
        moreButton.isHidden = true
        for slot in layout.slots {
            let frame = NSRect(
                x: slot.button.lowerBound, y: 0,
                width: slot.button.upperBound - slot.button.lowerBound, height: Double(bounds.height)
            )
            if let kind = slot.view, let index = views.firstIndex(where: { $0.kind == kind }) {
                let button = buttons[index]
                button.frame = frame
                button.isHidden = false
                button.image = NSImage(systemSymbolName: views[index].symbol, accessibilityDescription: views[index].help)?
                    .withSymbolConfiguration(config)
                button.contentTintColor = kind == chosen ? theme.caret : faint
            } else {
                moreButton.frame = frame
                moreButton.isHidden = false
                moreButton.image = NSImage(systemSymbolName: "ellipsis", accessibilityDescription: "More")?
                    .withSymbolConfiguration(config)
                moreButton.contentTintColor = faint
            }
        }
    }

    /// The menu behind the last symbol: each view that did not fit, in order.
    func moreMenu() -> NSMenu {
        layoutSubtreeIfNeeded()
        let menu = NSMenu()
        for kind in fitted?.overflow ?? [] {
            guard let view = views.first(where: { $0.kind == kind }) else { continue }
            let item = NSMenuItem(title: view.help, action: #selector(pickedFromMenu(_:)), keyEquivalent: "")
            item.target = self
            item.image = NSImage(systemSymbolName: view.symbol, accessibilityDescription: nil)
            item.state = kind == chosen ? .on : .off
            item.representedObject = views.firstIndex(of: view)
            menu.addItem(item)
        }
        return menu
    }

    @objc private func pressed(_ sender: NSButton) {
        guard let index = buttons.firstIndex(of: sender) else { return }
        onPick?(views[index].kind)
    }

    @objc private func showMore(_ sender: NSButton) {
        moreMenu().popUp(positioning: nil, at: NSPoint(x: 0, y: sender.bounds.maxY + 4), in: sender)
    }

    @objc private func pickedFromMenu(_ sender: NSMenuItem) {
        guard let index = sender.representedObject as? Int, views.indices.contains(index) else { return }
        onPick?(views[index].kind)
    }
}
