import AppKit
import DriftCore

/// The find bar: under the panes, a field for what to look for, a few
/// words on how that went, the options (Find in Selection among them),
/// and buttons to step. Asked for
/// a replace as well, it has a second row: what to put in a match's
/// place, and buttons to do it once or everywhere.
///
/// It holds what was typed and pressed, and says so. What that means
/// for a document is its window's business.
@MainActor
public final class FindBarView: NSView, NSTextFieldDelegate {
    /// How tall the bar is with one row.
    public static let height: CGFloat = 32
    /// How tall it is with the replace row as well.
    public static let heightWithReplace: CGFloat = 60

    private let findBox: BoxedField
    private let replaceBox: BoxedField
    /// What to look for.
    public var field: NSTextField { findBox.field }
    /// What to put in a match's place.
    public var replaceField: NSTextField { replaceBox.field }
    /// How the find went: "3 of 17", "No matches".
    public let countLabel = NSTextField(labelWithString: "")
    public let caseButton: ChipButton
    public let wordButton: ChipButton
    public let regexButton: ChipButton
    public let selectionButton: ChipButton
    public let previousButton: ChipButton
    public let nextButton: ChipButton
    public let closeButton: ChipButton
    public let replaceButton: ChipButton
    public let replaceAllButton: ChipButton
    let moreButton: ChipButton
    private var offsets: [NSLayoutConstraint] = []
    private lazy var countRight = countLabel.trailingAnchor.constraint(equalTo: trailingAnchor)
    private lazy var replacementRight = replaceBox.trailingAnchor.constraint(equalTo: trailingAnchor)
    private lazy var minimum = findBox.widthAnchor.constraint(greaterThanOrEqualToConstant: 0)


    /// What to look for, or an option, changed.
    var onChange: (() -> Void)?
    /// Go to the next match, or with true the one before.
    var onStep: ((Bool) -> Void)?
    /// Replace the match that is selected, or with true every match.
    var onReplace: ((Bool) -> Void)?
    /// Put the bar away.
    var onClose: (() -> Void)?
    /// The up arrow in the find field, or with false the down arrow:
    /// what was looked for before this, or after. Says whether it put
    /// anything in the field.
    var onHistory: ((Bool) -> Bool)?

    var barHeight: CGFloat { theme.scaled(showsReplace ? Self.heightWithReplace : Self.height) }
    private lazy var firstRow = findBox.centerYAnchor.constraint(equalTo: topAnchor)
    private lazy var secondRow = replaceBox.centerYAnchor.constraint(equalTo: topAnchor)

    private func sizeRows() {
        firstRow.constant = theme.scaled(Self.height) / 2
        secondRow.constant = theme.scaled((Self.height + Self.heightWithReplace) / 2 - 1)
        needsLayout = true
        countLabel.font = theme.mono(11)
    }

    public var theme: EditorTheme {
        didSet {
            for chip in chips { chip.theme = theme }
            findBox.theme = theme
            replaceBox.theme = theme
            countLabel.textColor = theme.statusText
            sizeRows()
            needsDisplay = true
        }
    }

    private var chips: [ChipButton] {
        [
            caseButton, wordButton, regexButton, selectionButton, previousButton, nextButton, closeButton, replaceButton,
            replaceAllButton, moreButton,
        ]
    }

    /// Whether the replace row is there.
    public var showsReplace = false {
        didSet {
            for view in [replaceBox, replaceField, replaceButton, replaceAllButton] { view.isHidden = !showsReplace }
            // Tab goes between the two fields while there are two.
            field.nextKeyView = showsReplace ? replaceField : nil
            replaceField.nextKeyView = showsReplace ? field : nil
            needsLayout = true
        }
    }

    public init(theme: EditorTheme) {
        self.theme = theme
        findBox = BoxedField(placeholder: "Find", theme: theme)
        replaceBox = BoxedField(placeholder: "Replace", theme: theme)
        moreButton = ChipButton("More Find Actions", symbol: "ellipsis", theme: theme)
        caseButton = ChipButton("Aa", isSwitch: true, tip: "Match Case", theme: theme)
        wordButton = ChipButton("W", isSwitch: true, tip: "Whole Word", theme: theme)
        regexButton = ChipButton(".*", isSwitch: true, tip: "Regular Expression", theme: theme)
        selectionButton = ChipButton("Find in Selection", symbol: "text.alignleft", isSwitch: true, theme: theme)
        previousButton = ChipButton("Find Previous", symbol: "chevron.up", theme: theme)
        nextButton = ChipButton("Find Next", symbol: "chevron.down", theme: theme)
        closeButton = ChipButton("Close", symbol: "xmark", theme: theme)
        replaceButton = ChipButton("Replace", theme: theme)
        replaceAllButton = ChipButton("All", tip: "Replace All", theme: theme)
        super.init(frame: .zero)

        sizeRows()
        countLabel.textColor = theme.statusText
        countLabel.alignment = .right
        countLabel.translatesAutoresizingMaskIntoConstraints = false
        countLabel.setContentHuggingPriority(.required, for: .horizontal)
        countLabel.setContentCompressionResistancePriority(NSLayoutConstraint.Priority(200), for: .horizontal)
        countLabel.lineBreakMode = .byTruncatingTail

        field.delegate = self
        replaceField.delegate = self
        for view in [findBox, replaceBox, countLabel] { addSubview(view) }
        for chip in chips {
            addSubview(chip)
            chip.target = self
        }
        for chip in [caseButton, wordButton, regexButton, selectionButton] { chip.action = #selector(optionPressed(_:)) }
        previousButton.action = #selector(previousPressed(_:))
        nextButton.action = #selector(nextPressed(_:))
        closeButton.action = #selector(closePressed(_:))
        replaceButton.action = #selector(replacePressed(_:))
        replaceAllButton.action = #selector(replaceAllPressed(_:))

        moreButton.action = #selector(showMore)
        // The current toolbar must never set the window's minimum width.
        // Let a live resize win, then fit the controls to the new bounds.
        minimum.priority = NSLayoutConstraint.Priority(230)
        countRight.priority = NSLayoutConstraint.Priority(490)
        replacementRight.priority = NSLayoutConstraint.Priority(490)
        offsets = chips.map { $0.trailingAnchor.constraint(equalTo: trailingAnchor) }
        var constraints = [
            firstRow, secondRow, minimum, countRight, replacementRight,
            findBox.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 8),
            countLabel.leadingAnchor.constraint(equalTo: findBox.trailingAnchor, constant: 4),
            countLabel.widthAnchor.constraint(greaterThanOrEqualToConstant: 0),
            countLabel.centerYAnchor.constraint(equalTo: findBox.centerYAnchor),
            replaceBox.leadingAnchor.constraint(equalTo: findBox.leadingAnchor),
        ]
        for chip in chips {
            let box = chip == replaceButton || chip == replaceAllButton ? replaceBox : findBox
            constraints.append(chip.centerYAnchor.constraint(equalTo: box.centerYAnchor))
        }
        NSLayoutConstraint.activate(constraints + offsets)
        // A bar with no height yet must not fight its rows.
        clipsToBounds = true
        showsReplace = false
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    // Keep the editors in place, even while one owns the field editor.
    // Fold groups into More in order, using their actual zoomed widths.
    override public func layout() {
        let options = [caseButton, wordButton, regexButton, selectionButton]
        let steps = [previousButton, nextButton]
        let replace = [replaceButton, replaceAllButton]
        let room = bounds.width
        let reserved = min(theme.scaled(140), max(theme.scaled(96), room / 3))
        func width(_ buttons: [ChipButton]) -> CGFloat {
            buttons.reduce(8) { $0 + $1.intrinsicContentSize.width + 3 }
        }
        let full = options + steps + [closeButton]
        var first = full
        let second = showsReplace && width(replace) + reserved + 8 <= room ? replace : []
        if width(full) + reserved + theme.scaled(74) > room || (showsReplace && second.isEmpty) {
            first = [moreButton, closeButton]
            if width(steps + first) + reserved + 12 <= room { first = steps + first }
            if width(first) + 70 > room { first = [moreButton] }
        }
        let buttons = chips
        for button in buttons {
            let hidden = !first.contains(button) && !second.contains(button)
            if button.isHidden != hidden { button.isHidden = hidden }
        }
        func place(_ row: [ChipButton]) -> CGFloat {
            var inset: CGFloat = 8
            for button in row.reversed() {
                if let index = buttons.firstIndex(of: button), offsets[index].constant != -inset {
                    offsets[index].constant = -inset
                }
                inset += button.intrinsicContentSize.width + 3
            }
            return -inset
        }
        let right = place(first), other = place(second)
        if countRight.constant != right { countRight.constant = right }
        if replacementRight.constant != other { replacementRight.constant = other }
        if minimum.constant != reserved { minimum.constant = reserved }
        super.layout()
    }

    func overflowMenu() -> NSMenu {
        let menu = NSMenu()
        menu.autoenablesItems = false
        if !countLabel.stringValue.isEmpty {
            menu.addItem(withTitle: countLabel.stringValue, action: nil, keyEquivalent: "").isEnabled = false
        }
        for chip in chips where chip.isHidden && chip != moreButton {
            if !showsReplace && (chip == replaceButton || chip == replaceAllButton) { continue }
            let item = menu.addItem(withTitle: chip.toolTip ?? chip.title, action: #selector(invoke(_:)), keyEquivalent: "")
            item.target = self
            item.representedObject = chip
            item.state = chip.state
            item.isEnabled = chip.isEnabled
        }
        return menu
    }

    @objc private func showMore() {
        overflowMenu().popUp(positioning: nil, at: NSPoint(x: 0, y: moreButton.bounds.height), in: moreButton)
    }

    @objc private func invoke(_ sender: NSMenuItem) {
        (sender.representedObject as? ChipButton)?.performClick(nil)
    }

    override public func draw(_ dirty: NSRect) {
        // The line between the panes and the bar.
        theme.divider.withAlphaComponent(0.6).setFill()
        NSRect(x: dirty.minX, y: bounds.maxY - 1, width: dirty.width, height: 1).fill()
    }

    // MARK: What was pressed

    @objc private func optionPressed(_ sender: ChipButton) {
        sender.restyle()
        onChange?()
    }

    @objc private func previousPressed(_: Any?) {
        onStep?(true)
    }

    @objc private func nextPressed(_: Any?) {
        onStep?(false)
    }

    @objc private func closePressed(_: Any?) {
        onClose?()
    }

    @objc private func replacePressed(_: Any?) {
        onReplace?(false)
    }

    @objc private func replaceAllPressed(_: Any?) {
        onReplace?(true)
    }

    // MARK: What was typed

    public func controlTextDidChange(_ notification: Notification) {
        // What replaces a match is read when it is needed.
        if notification.object as? NSTextField === field { onChange?() }
    }

    /// Return finds the next match, or with Shift the one before; in
    /// the replace field it replaces the match and moves on. Escape
    /// puts the bar away.
    public func control(_ control: NSControl, textView _: NSTextView, doCommandBy selector: Selector) -> Bool {
        switch NSStringFromSelector(selector) {
        case "insertNewline:":
            if control === replaceField {
                onReplace?(false)
            } else {
                onStep?(NSApp.currentEvent?.modifierFlags.contains(.shift) == true)
            }
            return true
        case "cancelOperation:":
            onClose?()
            return true
        case "moveUp:", "moveDown:":
            // Through what was looked for before. In a field of
            // several lines the arrows go between the lines.
            guard control === field, !field.stringValue.contains(where: \.isNewline) else { return false }
            return onHistory?(NSStringFromSelector(selector) == "moveUp:") ?? false
        default:
            return false
        }
    }
}
