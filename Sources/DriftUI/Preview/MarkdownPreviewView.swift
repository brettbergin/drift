import AppKit
import DriftCore

/// What a Markdown preview's tab shows in its pane: the file drawn as
/// what it says. It is read, not edited: what it shows can be selected
/// and copied, and a link in it opens in the browser.
final class MarkdownPreviewView: NSView {
    private let scroll = NSScrollView()
    /// Where the drawn file is: what takes the keyboard when the pane
    /// does.
    let textView = PreviewTextView(frame: .zero)

    /// What is shown.
    var shown: NSAttributedString {
        textView.textStorage.map { NSAttributedString(attributedString: $0) } ?? NSAttributedString()
    }

    /// How wide the text is laid out, and how wide the room it is
    /// scrolled in: the first is never more than the second.
    var textWidth: CGFloat { textView.frame.width }
    var scrollWidth: CGFloat { scroll.contentSize.width }

    /// How far down it is scrolled.
    var scrollOffset: CGPoint { scroll.contentView.bounds.origin }

    /// The keyboard came into it: a click, or the window gave it.
    var onFocus: (() -> Void)? {
        get { textView.onFocus }
        set { textView.onFocus = newValue }
    }

    var theme: EditorTheme {
        didSet { restyle() }
    }

    init(theme: EditorTheme) {
        self.theme = theme
        super.init(frame: .zero)
        textView.isEditable = false
        textView.isSelectable = true
        textView.isRichText = true
        textView.drawsBackground = false
        textView.isVerticallyResizable = true
        textView.isHorizontallyResizable = false
        textView.autoresizingMask = [.width]
        textView.minSize = .zero
        textView.maxSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude)
        textView.textContainer?.widthTracksTextView = true
        textView.textContainerInset = NSSize(width: 16, height: 12)
        scroll.documentView = textView
        scroll.hasVerticalScroller = true
        scroll.hasHorizontalScroller = false
        scroll.autohidesScrollers = true
        scroll.scrollerStyle = .overlay
        scroll.drawsBackground = false
        scroll.translatesAutoresizingMaskIntoConstraints = false
        addSubview(scroll)
        NSLayoutConstraint.activate([
            scroll.topAnchor.constraint(equalTo: topAnchor),
            scroll.leadingAnchor.constraint(equalTo: leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor),
            scroll.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        wantsLayer = true
        restyle()
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override func layout() {
        super.layout()
        // The text is laid out in the room the scroller leaves it, so
        // that it wraps there and never runs past the right edge.
        let width = scroll.contentSize.width
        if textView.frame.width != width {
            textView.setFrameSize(NSSize(width: width, height: textView.frame.height))
        }
    }

    /// Shows `text`, where the reader had scrolled to staying put.
    func show(_ text: NSAttributedString) {
        let origin = scroll.contentView.bounds.origin
        textView.textStorage?.setAttributedString(text)
        scroll.contentView.scroll(to: origin)
        scroll.reflectScrolledClipView(scroll.contentView)
    }

    /// Scrolls to `point`, as far as there is to scroll.
    func scroll(to point: CGPoint) {
        scroll.contentView.scroll(to: point)
        scroll.reflectScrolledClipView(scroll.contentView)
    }

    private func restyle() {
        layer?.backgroundColor = theme.background.cgColor
        textView.linkTextAttributes = [.underlineStyle: NSUnderlineStyle.single.rawValue, .cursor: NSCursor.pointingHand]
        textView.selectedTextAttributes = [.backgroundColor: theme.selection]
    }
}

/// The text of a preview, which says when it takes the keyboard: the
/// pane it is in is then the one with the keyboard.
final class PreviewTextView: NSTextView {
    var onFocus: (() -> Void)?

    override func becomeFirstResponder() -> Bool {
        let took = super.becomeFirstResponder()
        if took { onFocus?() }
        return took
    }
}
