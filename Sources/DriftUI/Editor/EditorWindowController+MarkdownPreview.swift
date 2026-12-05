import AppKit
import DriftCore

/// What the Markdown preview last drew: the document, its revision, and
/// the size it was drawn at. Any of them changing draws it again.
struct MarkdownPreviewKey: Equatable {
    var document: DocumentID
    var revision: UInt64
    var size: CGFloat
}

extension EditorWindowController {
    /// Whether the preview is up: wanted, and the file shown is Markdown.
    public var isShowingMarkdownPreview: Bool {
        !markdownPreview.isHidden
    }

    /// View > Markdown Preview: the file drawn as what it says, beside
    /// its text, or not. Only a Markdown file has one; turned on, it
    /// stays on for the window, and shows whenever a Markdown file is.
    @objc public func toggleMarkdownPreview(_: Any?) {
        if !wantsMarkdownPreview {
            guard MarkdownPreview.previews(language: (try? editorDocument.info())?.language) else { return }
        }
        wantsMarkdownPreview.toggle()
        updateMarkdownPreview()
    }

    /// Shows or hides the preview for the file the pane with the
    /// keyboard shows, and draws it again if the file, its text, or the
    /// font size has changed since it was last drawn.
    func updateMarkdownPreview() {
        let info = try? editorDocument.info()
        let show = wantsMarkdownPreview && MarkdownPreview.previews(language: info?.language)
        if show != isShowingMarkdownPreview {
            markdownPreview.isHidden = !show
            markdownPreviewNone?.isActive = !show
            markdownPreviewHalf?.isActive = show
            if !show { markdownPreviewDrawn = nil }
        }
        guard show, let info else { return }
        // As big as the editor's text: it grows and shrinks with it.
        let size = theme.font.pointSize
        let key = MarkdownPreviewKey(document: info.id, revision: info.revision, size: size)
        guard key != markdownPreviewDrawn,
              let text = try? editorDocument.text(in: TextRange(start: 0, end: info.length))
        else { return }
        markdownPreviewDrawn = key
        markdownPreview.show(TipStyle.attributed(
            MarkdownPreview.styled(text), theme: theme, size: size, headingScale: 1.3, colors: fenceColors()
        ))
    }
}
