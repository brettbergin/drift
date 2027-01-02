import AppKit
import DriftCore

/// A file as the space bar shows it in Finder: its name, its text in
/// drift's own colors, and a button that hands it to Quick Edit.
///
/// The text is in a read-only editor view, so it scrolls, selects,
/// copies, and folds like any other; nothing here can change the file.
/// The Quick Look extension is this view and little else, and so is
/// tested here, where a test can reach it.
@MainActor
public final class FilePreviewView: NSView {
    /// How tall the bar across the top is.
    public static let barHeight: CGFloat = 30

    private let session: EngineSession
    /// The file's name.
    public let title = NSTextField(labelWithString: "")
    /// What to know about what is shown, when it is not simply the
    /// file: that it is only the start of it, or that it is not text.
    public let note = NSTextField(labelWithString: "")
    /// Hands the file to Quick Edit.
    public let editButton = NSButton(title: "Edit in drift", target: nil, action: nil)
    /// The file's text. Nil before a file is shown, and for one that is
    /// not text.
    public private(set) var editor: EditorView?
    /// The file being shown.
    public private(set) var url: URL?
    private var editorTop: NSLayoutConstraint?

    /// Called with the file when the Edit button is pressed.
    public var onEdit: ((URL) -> Void)?

    /// Whether drift is there to take the file: the Edit button shows
    /// only while it is. A preview cannot start the app (its sandbox
    /// refuses), so a button nothing would answer is not shown.
    public var canEdit = false {
        didSet { showButton() }
    }

    public var theme: EditorTheme {
        didSet { restyle() }
    }

    /// A preview whose files are shown through `session`, which knows
    /// the language packs.
    public init(session: EngineSession, theme: EditorTheme = .standard) {
        self.session = session
        self.theme = theme
        super.init(frame: .zero)

        title.lineBreakMode = .byTruncatingMiddle
        title.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        note.lineBreakMode = .byTruncatingTail
        note.setContentCompressionResistancePriority(.defaultLow - 1, for: .horizontal)
        editButton.isBordered = false
        editButton.target = self
        editButton.action = #selector(editPressed(_:))
        editButton.isHidden = true
        editButton.setContentHuggingPriority(.required, for: .horizontal)
        editButton.setContentCompressionResistancePriority(.required, for: .horizontal)
        for view in [title, note, editButton] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        let middle = title.centerYAnchor.constraint(equalTo: topAnchor)
        titleCenter = middle
        NSLayoutConstraint.activate([
            title.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 14),
            middle,
            note.leadingAnchor.constraint(equalTo: title.trailingAnchor, constant: 12),
            note.centerYAnchor.constraint(equalTo: title.centerYAnchor),
            editButton.leadingAnchor.constraint(greaterThanOrEqualTo: note.trailingAnchor, constant: 12),
            editButton.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -14),
            editButton.centerYAnchor.constraint(equalTo: title.centerYAnchor),
        ])
        restyle()
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    private var titleCenter: NSLayoutConstraint?
    private var contentTop: NSLayoutConstraint?
    private var toolbarHeight: CGFloat { theme.scaled(Self.barHeight) }

    private func restyle() {
        title.font = theme.mono(12, weight: .medium)
        note.font = theme.mono(11)
        titleCenter?.constant = toolbarHeight / 2
        contentTop?.constant = toolbarHeight
        title.textColor = theme.text
        note.textColor = theme.statusText
        editButton.attributedTitle = NSAttributedString(
            string: "Edit in drift",
            attributes: [.font: theme.mono(11, weight: .medium), .foregroundColor: theme.caret]
        )
        editor?.theme = theme
        needsDisplay = true
    }

    override public func draw(_ dirty: NSRect) {
        theme.background.setFill()
        dirty.fill()
    }

    override public var isFlipped: Bool { true }

    /// The button is there when there is text to edit and drift to
    /// edit it in.
    private func showButton() {
        editButton.isHidden = !(canEdit && editor != nil && url != nil)
    }

    @objc private func editPressed(_: Any?) {
        if let url { onEdit?(url) }
    }

    /// Shows `preview`, which is what was read of the file at `url`, in
    /// the language a file of that name is in. Whatever was shown
    /// before is let go of.
    public func show(_ preview: FilePreview, of url: URL) throws(EngineError) {
        if let old = editor {
            old.removeFromSuperview()
            try? old.document.close()
            editor = nil
        }
        self.url = url
        title.stringValue = url.lastPathComponent
        note.stringValue = preview.note ?? ""
        defer { showButton() }
        guard !preview.isBinary else { return }

        // The engine is handed the text and reads no file: a preview's
        // sandbox lets it read the one file it was given, and nothing
        // around it.
        let document = try EditorDocument.untitled(in: session, text: preview.text, like: url.path)
        let view = EditorView(document: document, theme: theme)
        view.isReadOnly = true
        view.translatesAutoresizingMaskIntoConstraints = false
        addSubview(view)
        let top = view.topAnchor.constraint(equalTo: topAnchor, constant: toolbarHeight)
        contentTop = top
        NSLayoutConstraint.activate([
            top,
            view.leadingAnchor.constraint(equalTo: leadingAnchor),
            view.trailingAnchor.constraint(equalTo: trailingAnchor),
            view.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        editor = view
        layoutSubtreeIfNeeded()
        view.documentDidChangeElsewhere()
    }
}
