import AppKit
import DriftCore

/// View > Markdown Preview: a Markdown file drawn as what it says,
/// beside its text. It is read, not edited: what it shows can be
/// selected and copied, and a link in it opens in the browser.
final class MarkdownPreviewView: NSScrollView {
    private let textView: NSTextView

    /// What is shown.
    var shown: NSAttributedString {
        textView.textStorage.map { NSAttributedString(attributedString: $0) } ?? NSAttributedString()
    }

    var theme: EditorTheme {
        didSet { restyle() }
    }

    init(theme: EditorTheme) {
        self.theme = theme
        textView = NSTextView(frame: NSRect(x: 0, y: 0, width: 400, height: 400))
        super.init(frame: .zero)
        textView.isEditable = false
        textView.isSelectable = true
        textView.isRichText = true
        textView.drawsBackground = false
        textView.isVerticallyResizable = true
        textView.isHorizontallyResizable = false
        textView.autoresizingMask = [.width]
        textView.textContainer?.widthTracksTextView = true
        textView.textContainerInset = NSSize(width: 16, height: 12)
        documentView = textView
        hasVerticalScroller = true
        autohidesScrollers = true
        scrollerStyle = .overlay
        drawsBackground = true
        restyle()
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    /// Shows `text`, where the reader had scrolled to staying put.
    func show(_ text: NSAttributedString) {
        let origin = contentView.bounds.origin
        textView.textStorage?.setAttributedString(text)
        contentView.scroll(to: origin)
        reflectScrolledClipView(contentView)
    }

    private func restyle() {
        backgroundColor = theme.background
        textView.linkTextAttributes = [.underlineStyle: NSUnderlineStyle.single.rawValue, .cursor: NSCursor.pointingHand]
        textView.selectedTextAttributes = [.backgroundColor: theme.selection]
    }
}
