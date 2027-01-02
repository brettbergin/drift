import AppKit

/// drift > Third-Party Notices: the licenses of what drift is built
/// from (THIRD_PARTY_NOTICES.txt, which the bundle carries), in a
/// window that only shows them. The file is the app's own and signed
/// with it, so it is never opened in an editor, where it could be
/// changed.
@MainActor
public final class NoticesWindowController: NSWindowController {
    public init(text: String) {
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 720, height: 640),
            styleMask: [.titled, .closable, .resizable, .miniaturizable],
            backing: .buffered,
            defer: true
        )
        window.title = "Third-Party Notices"
        window.isReleasedWhenClosed = false
        window.minSize = NSSize(width: 420, height: 300)

        let scroll = NSTextView.scrollableTextView()
        scroll.hasVerticalScroller = true
        if let view = scroll.documentView as? NSTextView {
            view.isEditable = false
            view.isSelectable = true
            view.isRichText = false
            view.textContainerInset = NSSize(width: 12, height: 12)
            view.font = Rice.mono(NSFont.smallSystemFontSize)
            view.string = text
        }
        window.contentView = scroll
        window.center()
        super.init(window: window)
    }

    public func restyle(_ theme: EditorTheme) {
        let scroll = window?.contentView as? NSScrollView
        (scroll?.documentView as? NSTextView)?.font = theme.mono(NSFont.smallSystemFontSize)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }
}
