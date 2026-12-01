import AppKit
import DriftCore

/// The search panel: down the left of a window on a folder, in the
/// tree's place. What to look for and its options, what to put in its
/// place, which files, one line on how the search went, and the list of
/// what was found.
///
/// It holds what was typed and pressed, and says so. Searching is
/// `FolderSearchController`'s business.
@MainActor
public final class SearchPanelView: NSView, NSTextFieldDelegate {
    private let findBox: BoxedField
    private let replaceBox: BoxedField
    private let filesBox: BoxedField
    /// What to look for.
    public var field: NSTextField { findBox.field }
    /// What every match would become.
    public var replaceField: NSTextField { replaceBox.field }
    /// Globs with commas between them: which files to look in, and
    /// with a ! in front, which to leave out.
    public var filesField: NSTextField { filesBox.field }
    public let caseButton: ChipButton
    public let wordButton: ChipButton
    public let regexButton: ChipButton
    public let replaceAllButton: ChipButton
    /// How the search went: "12 results in 3 files".
    public let summaryLabel = NSTextField(labelWithString: "")
    /// What was found.
    public let list: SearchResultsView
    private let scroll = NSScrollView()

    /// What to look for, where, or into what, changed.
    var onChange: (() -> Void)?
    /// Replace every match.
    var onReplaceAll: (() -> Void)?
    /// Give the editor the keyboard.
    var onLeave: (() -> Void)?

    public var theme: EditorTheme {
        didSet {
            for box in [findBox, replaceBox, filesBox] { box.theme = theme }
            for chip in chips { chip.theme = theme }
            list.theme = theme
            restyleSummary()
            needsDisplay = true
        }
    }

    /// How tall the summary is, which the look says.
    private var summaryHeight: NSLayoutConstraint?

    private func restyleSummary() {
        summaryLabel.font = theme.mono(11)
        summaryLabel.textColor = theme.statusText
        summaryHeight?.constant = theme.scaled(14)
    }

    private var chips: [ChipButton] { [caseButton, wordButton, regexButton, replaceAllButton] }

    public init(theme: EditorTheme) {
        self.theme = theme
        findBox = BoxedField(placeholder: "Search the folder", theme: theme)
        replaceBox = BoxedField(placeholder: "Replace with", theme: theme)
        filesBox = BoxedField(placeholder: "Files: *.rs, src/**, !tests/**", theme: theme)
        caseButton = ChipButton("Aa", isSwitch: true, tip: "Match Case", theme: theme)
        wordButton = ChipButton("W", isSwitch: true, tip: "Whole Word", theme: theme)
        regexButton = ChipButton(".*", isSwitch: true, tip: "Regular Expression", theme: theme)
        replaceAllButton = ChipButton("Replace All", theme: theme)
        list = SearchResultsView(theme: theme)
        super.init(frame: .zero)

        summaryLabel.lineBreakMode = .byTruncatingTail
        summaryLabel.translatesAutoresizingMaskIntoConstraints = false
        summaryLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

        list.autoresizingMask = [.width]
        scroll.documentView = list
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.scrollerStyle = .overlay
        scroll.translatesAutoresizingMaskIntoConstraints = false

        for view in [findBox, replaceBox, filesBox, summaryLabel, scroll] { addSubview(view) }
        for chip in chips {
            addSubview(chip)
            chip.target = self
        }
        for chip in [caseButton, wordButton, regexButton] { chip.action = #selector(optionPressed(_:)) }
        replaceAllButton.action = #selector(replaceAllPressed(_:))
        for field in [field, replaceField, filesField] { field.delegate = self }
        // Tab goes down the fields and round.
        field.nextKeyView = replaceField
        replaceField.nextKeyView = filesField
        filesField.nextKeyView = field

        let edge: CGFloat = 10
        let summaryHeight = summaryLabel.heightAnchor.constraint(equalToConstant: 14)
        self.summaryHeight = summaryHeight
        restyleSummary()
        NSLayoutConstraint.activate([
            findBox.topAnchor.constraint(equalTo: topAnchor, constant: 8),
            findBox.leadingAnchor.constraint(equalTo: leadingAnchor, constant: edge),
            caseButton.leadingAnchor.constraint(equalTo: findBox.trailingAnchor, constant: 6),
            wordButton.leadingAnchor.constraint(equalTo: caseButton.trailingAnchor, constant: 2),
            regexButton.leadingAnchor.constraint(equalTo: wordButton.trailingAnchor, constant: 2),
            regexButton.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -edge),
            caseButton.centerYAnchor.constraint(equalTo: findBox.centerYAnchor),
            wordButton.centerYAnchor.constraint(equalTo: findBox.centerYAnchor),
            regexButton.centerYAnchor.constraint(equalTo: findBox.centerYAnchor),

            replaceBox.topAnchor.constraint(equalTo: findBox.bottomAnchor, constant: 6),
            replaceBox.leadingAnchor.constraint(equalTo: leadingAnchor, constant: edge),
            replaceAllButton.leadingAnchor.constraint(equalTo: replaceBox.trailingAnchor, constant: 6),
            replaceAllButton.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -edge),
            replaceAllButton.centerYAnchor.constraint(equalTo: replaceBox.centerYAnchor),

            filesBox.topAnchor.constraint(equalTo: replaceBox.bottomAnchor, constant: 6),
            filesBox.leadingAnchor.constraint(equalTo: leadingAnchor, constant: edge),
            filesBox.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -edge),

            summaryLabel.topAnchor.constraint(equalTo: filesBox.bottomAnchor, constant: 8),
            summaryLabel.leadingAnchor.constraint(equalTo: leadingAnchor, constant: edge + 2),
            summaryLabel.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -edge),
            summaryHeight,

            scroll.topAnchor.constraint(equalTo: summaryLabel.bottomAnchor, constant: 4),
            scroll.leadingAnchor.constraint(equalTo: leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -1),
            scroll.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        // A panel with no width yet must not show its insides.
        clipsToBounds = true
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override public func draw(_ dirty: NSRect) {
        // The line between the panel and the panes.
        theme.divider.withAlphaComponent(0.6).setFill()
        NSRect(x: bounds.maxX - 1, y: dirty.minY, width: 1, height: dirty.height).fill()
    }

    /// Puts the keyboard in the list, on its first match.
    func enterList() {
        guard !list.results.rows.isEmpty else { return }
        window?.makeFirstResponder(list)
        if list.results.selection == nil {
            list.move(by: 1)
        } else if let selected = list.results.selectedHit {
            list.onPreview?(selected.path, selected.hit)
        }
    }

    // MARK: What was pressed and typed

    @objc private func optionPressed(_ sender: ChipButton) {
        sender.restyle()
        onChange?()
    }

    @objc private func replaceAllPressed(_: Any?) {
        onReplaceAll?()
    }

    public func controlTextDidChange(_: Notification) {
        onChange?()
    }

    /// Return and the down arrow go into the list; Escape gives the
    /// editor the keyboard.
    public func control(_: NSControl, textView _: NSTextView, doCommandBy selector: Selector) -> Bool {
        switch NSStringFromSelector(selector) {
        case "insertNewline:", "moveDown:":
            enterList()
            return true
        case "cancelOperation:":
            onLeave?()
            return true
        default:
            return false
        }
    }
}
