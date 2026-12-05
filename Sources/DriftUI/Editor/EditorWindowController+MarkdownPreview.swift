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
    /// The least of the room the preview, or the panes beside it, is
    /// left with by a drag of its edge.
    static let markdownPreviewLeast: CGFloat = 0.15

    /// Gives the preview's tab and edge what they do.
    func setUpMarkdownPreview() {
        markdownPreviewHalf = markdownPreviewWidth(share: markdownPreviewShare)
        markdownPreview.onClose = { [weak self] in self?.toggleMarkdownPreview(nil) }
        markdownPreviewHandle.onBegin = { [weak self] in
            guard let self else { return }
            markdownPreviewWidthAtDrag = markdownPreview.frame.width
        }
        markdownPreviewHandle.onDrag = { [weak self] distance in
            guard let self else { return }
            // Dragged left, the preview is wider by as much.
            let room = grid.frame.width + markdownPreview.frame.width
            guard room > 0 else { return }
            let least = Self.markdownPreviewLeast
            setMarkdownPreviewShare(min(1 - least, max(least, (markdownPreviewWidthAtDrag - distance) / room)))
        }
    }

    /// The preview as `share` of the room beside the side, the panes
    /// having the rest.
    func markdownPreviewWidth(share: CGFloat) -> NSLayoutConstraint {
        markdownPreview.widthAnchor.constraint(equalTo: grid.widthAnchor, multiplier: share / (1 - share))
    }

    private func setMarkdownPreviewShare(_ share: CGFloat) {
        markdownPreviewShare = share
        let showing = markdownPreviewHalf?.isActive == true
        markdownPreviewHalf?.isActive = false
        markdownPreviewHalf = markdownPreviewWidth(share: share)
        markdownPreviewHalf?.isActive = showing
    }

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
            markdownPreviewHandle.isHidden = !show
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
        if markdownPreview.document != info.id {
            // Another file starts at its top.
            markdownPreview.document = info.id
            markdownPreview.scrollToTop()
        }
        markdownPreview.title = info.name
        markdownPreviewDrawn = key
        markdownPreview.show(TipStyle.attributed(
            MarkdownPreview.styled(text), theme: theme, size: size, headingScale: 1.3, colors: fenceColors()
        ))
    }
}
