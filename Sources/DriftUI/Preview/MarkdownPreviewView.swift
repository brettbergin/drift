import AppKit
import DriftCore

/// View > Markdown Preview: a Markdown file drawn as what it says,
/// beside its text, under a tab of its own that names the file and
/// closes the preview. It is read, not edited: what it shows can be
/// selected and copied, and a link in it opens in the browser.
final class MarkdownPreviewView: NSView {
    /// The preview's tab: what it shows, and a close mark.
    let header: TabBarView
    private let scroll = NSScrollView()
    private let textView = NSTextView(frame: .zero)
    private var headerHeight: NSLayoutConstraint?

    /// What is shown.
    var shown: NSAttributedString {
        textView.textStorage.map { NSAttributedString(attributedString: $0) } ?? NSAttributedString()
    }

    /// How wide the text is laid out, and how wide the room it is
    /// scrolled in: the first is never more than the second.
    var textWidth: CGFloat { textView.frame.width }
    var scrollWidth: CGFloat { scroll.contentSize.width }

    /// The document shown.
    var document: DocumentID?

    /// The name of the file shown, on its tab.
    var title: String = "" {
        didSet { if title != oldValue { header.items = [TabBarView.Item(title: "Preview: \(title)", isDirty: false, isCurrent: true)] } }
    }

    /// The tab's close mark was clicked.
    var onClose: (() -> Void)? {
        didSet { header.onClose = { [weak self] _ in self?.onClose?() } }
    }

    var theme: EditorTheme {
        didSet { restyle() }
    }

    init(theme: EditorTheme) {
        self.theme = theme
        header = TabBarView(theme: theme)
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
        for view in [header, scroll] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        let headerHeight = header.heightAnchor.constraint(equalToConstant: header.barHeight)
        self.headerHeight = headerHeight
        NSLayoutConstraint.activate([
            header.topAnchor.constraint(equalTo: topAnchor),
            header.leadingAnchor.constraint(equalTo: leadingAnchor),
            header.trailingAnchor.constraint(equalTo: trailingAnchor),
            headerHeight,
            scroll.topAnchor.constraint(equalTo: header.bottomAnchor),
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

    /// Scrolls to the top.
    func scrollToTop() {
        scroll.contentView.scroll(to: .zero)
        scroll.reflectScrolledClipView(scroll.contentView)
    }

    private func restyle() {
        header.theme = theme
        headerHeight?.constant = header.barHeight
        layer?.backgroundColor = theme.background.cgColor
        textView.linkTextAttributes = [.underlineStyle: NSUnderlineStyle.single.rawValue, .cursor: NSCursor.pointingHand]
        textView.selectedTextAttributes = [.backgroundColor: theme.selection]
    }

    /// A line down its left edge, between it and the panes.
    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        theme.divider.setFill()
        NSRect(x: 0, y: 0, width: 1, height: bounds.height).fill()
    }
}
