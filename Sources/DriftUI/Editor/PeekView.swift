import AppKit
import DriftCore

/// A definition looked at without going to it: a bar that says what is
/// shown and where it is, over a few lines of that file in a read-only
/// editor view. A window lays it over the lines under the caret's line
/// (EditorWindowController+Peek.swift); nothing in the file being read
/// is moved or changed by it.
@MainActor
final class PeekView: NSView {
    /// How what is shown is held, which is how it is let go of.
    enum Hold {
        /// A view of a document the window has open: what is typed
        /// there shows here. The view is closed and the document left.
        case view
        /// A copy of a file that is not open, in a document of its
        /// own, which is closed.
        case copy
    }

    /// What is shown, and where it is.
    let title = NSTextField(labelWithString: "")
    /// What Return and Escape do, for whoever has not been told.
    let hint = NSTextField(labelWithString: "Return goes there   Esc closes")
    /// The definition's file, at the definition.
    let editor: EditorView
    /// How many lines of it are shown.
    let lines: Int
    private let hold: Hold
    /// A rule over it and one under, in the caret's color: where what
    /// is laid over the file starts and ends.
    private let rules = [NSView(), NSView()]

    var theme: EditorTheme {
        didSet { restyle() }
    }

    /// How tall the bar across the top is.
    var barHeight: CGFloat { (editor.lineHeight + 8).rounded() }

    /// How tall the whole of it is: the bar, and whole lines.
    var height: CGFloat { barHeight + CGFloat(lines) * editor.lineHeight }

    /// A peek at `document`, `lines` lines of it, held as `hold` says.
    init(document: EditorDocument, hold: Hold, lines: Int, theme: EditorTheme) {
        self.hold = hold
        self.lines = lines
        self.theme = theme
        editor = EditorView(document: document, theme: Self.inner(theme))
        editor.isReadOnly = true
        super.init(frame: .zero)
        title.lineBreakMode = .byTruncatingMiddle
        title.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        hint.setContentCompressionResistancePriority(.defaultLow - 1, for: .horizontal)
        hint.lineBreakMode = .byTruncatingTail
        for view in [title, hint, editor] + rules { addSubview(view) }
        for rule in rules { rule.wantsLayer = true }
        restyle()
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    /// The theme what is shown is drawn in: the window's, on a ground
    /// a little apart from the file's own, so that it reads as laid
    /// over it, and with no space over the first line or under the
    /// last, so that what shows is whole lines.
    private static func inner(_ theme: EditorTheme) -> EditorTheme {
        var inner = theme
        inner.background = ground(theme)
        inner.padding.y = 0
        return inner
    }

    private static func ground(_ theme: EditorTheme) -> NSColor {
        theme.background.withAlphaComponent(1).blended(withFraction: 0.07, of: theme.text) ?? theme.background
    }

    private func restyle() {
        editor.theme = Self.inner(theme)
        title.font = theme.mono(11, weight: .medium)
        title.textColor = theme.text
        hint.font = theme.mono(10)
        hint.textColor = theme.statusText
        for rule in rules { rule.layer?.backgroundColor = theme.caret.withAlphaComponent(0.7).cgColor }
        needsLayout = true
        needsDisplay = true
    }

    override var isFlipped: Bool { true }

    override func layout() {
        super.layout()
        let bar = barHeight
        // What each needs to be read whole, as its cell measures it.
        let size = { (label: NSTextField) -> NSSize in
            let needed = label.cell?.cellSize ?? label.intrinsicContentSize
            return NSSize(width: needed.width.rounded(.up), height: needed.height.rounded(.up))
        }
        let (hintSize, titleSize) = (size(hint), size(title))
        let inset: CGFloat = 12
        // The hint is there only if both can be read whole.
        hint.isHidden = titleSize.width + hintSize.width + 3 * inset > bounds.width
        hint.frame = NSRect(
            x: bounds.width - inset - hintSize.width, y: ((bar - hintSize.height) / 2).rounded(), width: hintSize.width,
            height: hintSize.height
        )
        let room = (hint.isHidden ? bounds.width : hint.frame.minX) - 2 * inset
        title.frame = NSRect(
            x: inset, y: ((bar - titleSize.height) / 2).rounded(), width: max(0, min(titleSize.width, room)),
            height: titleSize.height
        )
        editor.frame = NSRect(x: 0, y: bar, width: bounds.width, height: max(0, bounds.height - bar))
        rules[0].frame = NSRect(x: 0, y: 0, width: bounds.width, height: 1)
        rules[1].frame = NSRect(x: 0, y: bounds.height - 1, width: bounds.width, height: 1)
    }

    override func draw(_: NSRect) {
        Self.ground(theme).setFill()
        bounds.fill()
    }

    /// Lets go of what is shown: the view of a document that is open,
    /// or the copy made of a file that is not.
    func letGo() {
        switch hold {
        case .view: try? editor.document.closeView()
        case .copy: try? editor.document.close()
        }
    }
}
