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
    /// What there is to say under the summary, and to do about it.
    public let noticeLabel = NSTextField(labelWithString: "")
    /// Looks again: beside the words that the results may be out of
    /// date.
    public let searchAgainButton: ChipButton
    /// Puts back what the last Replace All wrote.
    public let undoButton: ChipButton

    /// What the row under the summary is for.
    public enum Notice: Equatable, Sendable {
        case none
        /// Some file listed has changed since it was searched.
        case stale
        /// A replace has just been written, and can be put back.
        case undo
    }

    /// What the row under the summary says and offers. With nothing
    /// to say it takes no room.
    public var notice: Notice = .none {
        didSet {
            guard notice != oldValue else { return }
            layOutNotice()
        }
    }

    private var noticeHeight: NSLayoutConstraint?
    private var noticeGap: NSLayoutConstraint?
    private var inline: [NSLayoutConstraint] = []
    private var stacked: [NSLayoutConstraint] = []


    private func layOutNotice() {
        noticeLabel.stringValue = notice == .stale ? SearchResults.staleNotice : ""
        noticeLabel.isHidden = notice != .stale
        searchAgainButton.isHidden = notice != .stale
        undoButton.isHidden = notice != .undo
        noticeHeight?.constant = notice == .none ? 0 : theme.scaled(20)
        noticeGap?.constant = notice == .none ? 0 : 4
    }
    /// What was found.
    public let list: SearchResultsView
    private let scroll = NSScrollView()

    /// What to look for, where, or into what, changed.
    var onChange: (() -> Void)?
    /// Replace every match.
    var onReplaceAll: (() -> Void)?
    /// Look again for what the list's results are for.
    var onSearchAgain: (() -> Void)?
    /// Put back what the last Replace All wrote.
    var onUndo: (() -> Void)?
    /// The up arrow in the search field, or with false the down arrow:
    /// what was looked for before this, or after. Says whether it put
    /// anything in the field.
    var onHistory: ((Bool) -> Bool)?
    /// The keyboard is going into the list: what is in the field has
    /// been looked for in earnest.
    var onCommit: (() -> Void)?
    /// Give the editor the keyboard.
    var onLeave: (() -> Void)?

    public var theme: EditorTheme {
        didSet {
            for box in [findBox, replaceBox, filesBox] { box.theme = theme }
            for chip in chips { chip.theme = theme }
            list.theme = theme
            restyleSummary()
            needsLayout = true
            needsDisplay = true
        }
    }

    /// How tall the summary is, which the look says.
    private var summaryHeight: NSLayoutConstraint?

    private func restyleSummary() {
        summaryLabel.font = theme.mono(11)
        summaryLabel.textColor = theme.statusText
        summaryHeight?.constant = theme.scaled(14)
        noticeLabel.font = theme.mono(11)
        noticeLabel.textColor = theme.text.withAlphaComponent(0.86)
        layOutNotice()
    }

    private var chips: [ChipButton] {
        [caseButton, wordButton, regexButton, replaceAllButton, searchAgainButton, undoButton]
    }

    public init(theme: EditorTheme) {
        self.theme = theme
        findBox = BoxedField(placeholder: "Search the folder", theme: theme)
        replaceBox = BoxedField(placeholder: "Replace with", theme: theme)
        filesBox = BoxedField(placeholder: "Files: *.rs, src/**, !tests/**", theme: theme)
        caseButton = ChipButton("Aa", isSwitch: true, tip: "Match Case", theme: theme)
        wordButton = ChipButton("W", isSwitch: true, tip: "Whole Word", theme: theme)
        regexButton = ChipButton(".*", isSwitch: true, tip: "Regular Expression", theme: theme)
        replaceAllButton = ChipButton("Replace All", theme: theme)
        searchAgainButton = ChipButton("Search Again", theme: theme)
        undoButton = ChipButton("Undo Replace", tip: "Undo Replace in Files", theme: theme)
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

        noticeLabel.lineBreakMode = .byTruncatingTail
        noticeLabel.translatesAutoresizingMaskIntoConstraints = false
        noticeLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

        for view in [findBox, replaceBox, filesBox, summaryLabel, noticeLabel, scroll] { addSubview(view) }
        for chip in chips {
            addSubview(chip)
            chip.target = self
        }
        for chip in [caseButton, wordButton, regexButton] { chip.action = #selector(optionPressed(_:)) }
        replaceAllButton.action = #selector(replaceAllPressed(_:))
        searchAgainButton.action = #selector(searchAgainPressed(_:))
        undoButton.action = #selector(undoPressed(_:))
        for field in [field, replaceField, filesField] { field.delegate = self }
        // Tab goes down the fields and round.
        field.nextKeyView = replaceField
        replaceField.nextKeyView = filesField
        filesField.nextKeyView = field

        let edge: CGFloat = 10
        let summaryHeight = summaryLabel.heightAnchor.constraint(equalToConstant: 14)
        self.summaryHeight = summaryHeight
        // The row under the summary: words on the left, what to do
        // about them on the right. No room while there is nothing.
        let noticeHeight = noticeLabel.heightAnchor.constraint(equalToConstant: 0)
        let noticeGap = noticeLabel.topAnchor.constraint(equalTo: summaryLabel.bottomAnchor, constant: 0)
        self.noticeHeight = noticeHeight
        self.noticeGap = noticeGap
        restyleSummary()
        NSLayoutConstraint.activate([
            scroll.heightAnchor.constraint(greaterThanOrEqualToConstant: 50),
            findBox.topAnchor.constraint(equalTo: topAnchor, constant: 8),
            findBox.leadingAnchor.constraint(equalTo: leadingAnchor, constant: edge),
            wordButton.leadingAnchor.constraint(equalTo: caseButton.trailingAnchor, constant: 2),
            regexButton.leadingAnchor.constraint(equalTo: wordButton.trailingAnchor, constant: 2),
            regexButton.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -edge),
            wordButton.centerYAnchor.constraint(equalTo: caseButton.centerYAnchor),
            regexButton.centerYAnchor.constraint(equalTo: caseButton.centerYAnchor),

            replaceBox.leadingAnchor.constraint(equalTo: leadingAnchor, constant: edge),
            replaceAllButton.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -edge),

            filesBox.leadingAnchor.constraint(equalTo: leadingAnchor, constant: edge),
            filesBox.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -edge),

            summaryLabel.topAnchor.constraint(equalTo: filesBox.bottomAnchor, constant: 8),
            summaryLabel.leadingAnchor.constraint(equalTo: leadingAnchor, constant: edge + 2),
            summaryLabel.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -edge),
            summaryHeight,

            noticeGap,
            noticeHeight,
            noticeLabel.leadingAnchor.constraint(equalTo: summaryLabel.leadingAnchor),
            searchAgainButton.leadingAnchor.constraint(greaterThanOrEqualTo: noticeLabel.trailingAnchor, constant: 6),
            searchAgainButton.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -edge),
            searchAgainButton.centerYAnchor.constraint(equalTo: noticeLabel.centerYAnchor),
            undoButton.leadingAnchor.constraint(equalTo: summaryLabel.leadingAnchor),
            undoButton.centerYAnchor.constraint(equalTo: noticeLabel.centerYAnchor),

            scroll.topAnchor.constraint(equalTo: noticeLabel.bottomAnchor, constant: 4),
            scroll.leadingAnchor.constraint(equalTo: leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -1),
            scroll.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        inline = [
            caseButton.leadingAnchor.constraint(equalTo: findBox.trailingAnchor, constant: 6),
            caseButton.centerYAnchor.constraint(equalTo: findBox.centerYAnchor),
            replaceBox.topAnchor.constraint(equalTo: findBox.bottomAnchor, constant: 6),
            replaceAllButton.leadingAnchor.constraint(equalTo: replaceBox.trailingAnchor, constant: 6),
            replaceAllButton.centerYAnchor.constraint(equalTo: replaceBox.centerYAnchor),
            filesBox.topAnchor.constraint(equalTo: replaceBox.bottomAnchor, constant: 6),
        ]
        stacked = [
            findBox.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -edge),
            caseButton.topAnchor.constraint(equalTo: findBox.bottomAnchor, constant: 4),
            replaceBox.topAnchor.constraint(equalTo: caseButton.bottomAnchor, constant: 6),
            replaceBox.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -edge),
            replaceAllButton.topAnchor.constraint(equalTo: replaceBox.bottomAnchor, constant: 4),
            filesBox.topAnchor.constraint(equalTo: replaceAllButton.bottomAnchor, constant: 6),
        ]
        NSLayoutConstraint.activate(stacked)
        // A panel with no width yet must not show its insides.
        clipsToBounds = true
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override public func layout() {
        let options = [caseButton, wordButton, regexButton].reduce(CGFloat(4)) { $0 + $1.intrinsicContentSize.width }
        let wide = bounds.width >= 26 + max(96, theme.scaled(90)) + max(options, replaceAllButton.intrinsicContentSize.width)
        if inline.first?.isActive != wide {
            NSLayoutConstraint.deactivate(wide ? stacked : inline)
            NSLayoutConstraint.activate(wide ? inline : stacked)
        }
        super.layout()
    }

    override public func draw(_ dirty: NSRect) {
        // The line between the panel and the panes.
        theme.divider.withAlphaComponent(0.6).setFill()
        NSRect(x: bounds.maxX - 1, y: dirty.minY, width: 1, height: dirty.height).fill()
    }

    /// Puts the keyboard in the list, on its first match.
    func enterList() {
        onCommit?()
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

    @objc private func searchAgainPressed(_: Any?) {
        onSearchAgain?()
    }

    @objc private func undoPressed(_: Any?) {
        onUndo?()
    }

    public func controlTextDidChange(_: Notification) {
        onChange?()
    }

    /// Return and the down arrow go into the list; Escape gives the
    /// editor the keyboard. In the search field the up arrow steps
    /// back through what was looked for before, and the down arrow
    /// comes forward again before it goes into the list.
    public func control(_ control: NSControl, textView _: NSTextView, doCommandBy selector: Selector) -> Bool {
        let name = NSStringFromSelector(selector)
        if name == "moveUp:" || name == "moveDown:", control === field,
           !field.stringValue.contains(where: \.isNewline), onHistory?(name == "moveUp:") == true {
            return true
        }
        switch name {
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
