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
            replaceAllButton,
        ]
    }

    /// Whether the replace row is there.
    public var showsReplace = false {
        didSet {
            for view in [replaceBox, replaceField, replaceButton, replaceAllButton] { view.isHidden = !showsReplace }
            // Tab goes between the two fields while there are two.
            field.nextKeyView = showsReplace ? replaceField : nil
            replaceField.nextKeyView = showsReplace ? field : nil
        }
    }

    public init(theme: EditorTheme) {
        self.theme = theme
        findBox = BoxedField(placeholder: "Find", theme: theme)
        replaceBox = BoxedField(placeholder: "Replace", theme: theme)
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
        countLabel.setContentCompressionResistancePriority(.required, for: .horizontal)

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

        var constraints = [
            firstRow, secondRow,
            findBox.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 10),
            countLabel.leadingAnchor.constraint(equalTo: findBox.trailingAnchor, constant: 8),
            caseButton.leadingAnchor.constraint(equalTo: countLabel.trailingAnchor, constant: 8),
            wordButton.leadingAnchor.constraint(equalTo: caseButton.trailingAnchor, constant: 2),
            regexButton.leadingAnchor.constraint(equalTo: wordButton.trailingAnchor, constant: 2),
            selectionButton.leadingAnchor.constraint(equalTo: regexButton.trailingAnchor, constant: 2),
            previousButton.leadingAnchor.constraint(equalTo: selectionButton.trailingAnchor, constant: 8),
            nextButton.leadingAnchor.constraint(equalTo: previousButton.trailingAnchor),
            closeButton.leadingAnchor.constraint(equalTo: nextButton.trailingAnchor, constant: 4),
            closeButton.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -8),
            // The second row: its field under the first, as wide.
            replaceBox.leadingAnchor.constraint(equalTo: findBox.leadingAnchor),
            replaceBox.trailingAnchor.constraint(equalTo: findBox.trailingAnchor),
            replaceButton.leadingAnchor.constraint(equalTo: replaceBox.trailingAnchor, constant: 8),
            replaceAllButton.leadingAnchor.constraint(equalTo: replaceButton.trailingAnchor, constant: 4),
            replaceButton.centerYAnchor.constraint(equalTo: replaceBox.centerYAnchor),
            replaceAllButton.centerYAnchor.constraint(equalTo: replaceBox.centerYAnchor),
        ]
        for view in [countLabel, caseButton, wordButton, regexButton, selectionButton, previousButton, nextButton, closeButton]
            as [NSView] {
            constraints.append(view.centerYAnchor.constraint(equalTo: findBox.centerYAnchor))
        }
        NSLayoutConstraint.activate(constraints)
        // A bar with no height yet must not fight its rows.
        clipsToBounds = true
        showsReplace = false
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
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
