import AppKit
import DriftCore

// Toggle Markdown Preview: a Markdown file drawn as what it says, in a
// tab of its own (`MarkdownPreviewTab`) in the pane on the file's
// right. The tab is a window's tab like any other: what moves, shows,
// and closes tabs is in EditorWindowController.swift; what is only a
// preview's is here.

extension EditorWindowController {
    /// The Markdown previews open in this window, in the order of
    /// their tabs.
    public var markdownPreviews: [MarkdownPreviewTab] {
        strip.compactMap { $0 as? MarkdownPreviewTab }
    }

    /// The preview the pane with the keyboard shows, if it shows one.
    public var focusedPreview: MarkdownPreviewTab? {
        currentItem as? MarkdownPreviewTab
    }

    /// The preview of `tab`'s file in this window, if it has one.
    public func markdownPreview(of tab: WindowTab) -> MarkdownPreviewTab? {
        markdownPreviews.first { $0.source === tab }
    }

    /// Toggle Markdown Preview: in a preview, closes it; in a Markdown
    /// file, opens its preview in the pane on the right, or closes the
    /// one it has. Nothing for a file that is not Markdown.
    @objc public func toggleMarkdownPreview(_: Any?) {
        let tab = currentTab
        let toggle = MarkdownPreview.toggle(
            focusedPreview: focusedPreview?.id,
            language: (try? tab.document.info())?.language,
            existing: markdownPreview(of: tab)?.id
        )
        switch toggle {
        case .open: openMarkdownPreview(of: tab)
        case let .close(id): if let preview = markdownPreviews.first(where: { $0.id == id }) { close(preview) }
        case .nothing: NSSound.beep()
        }
    }

    /// Opens a preview of `tab`'s file in the pane on the right of the
    /// one that shows it, or a pane made there, and answers with it;
    /// the file keeps the keyboard. Its preview if it has one already.
    @discardableResult
    public func openMarkdownPreview(of tab: WindowTab) -> MarkdownPreviewTab? {
        guard tabs.contains(where: { $0 === tab }) else { return nil }
        if let had = markdownPreview(of: tab) { return had }
        let preview = MarkdownPreviewTab(of: tab, theme: theme)
        preview.view.onFocus = { [weak self, weak preview] in
            guard let self, let preview else { return }
            previewTookFocus(preview)
        }
        settlePaneTabs()
        // Beside the pane that shows the file: the one with the
        // keyboard if it does.
        let holders = paneTabs.panes(holding: tab.id)
        let source = shownID(in: keyPane) == tab.id ? keyPane
            : holders.first { shownID(in: $0) == tab.id } ?? holders.first ?? keyPane
        let target: PaneLayout.Pane
        switch MarkdownPreview.placement(beside: source, in: grid.arrangement) {
        case let .pane(beside):
            target = beside
        case .splitRight:
            guard let added = grid.split(source, toward: .right, adding: preview.view) else {
                NSSound.beep()
                return nil
            }
            target = added
        }
        // Its tab just after its file's, held by that pane alone.
        let after = strip.firstIndex { $0 === tab }.map { $0 + 1 } ?? strip.count
        strip.insert(preview, at: after)
        paneTabs.add(preview.id, to: target)
        show(preview, in: target)
        draw(preview)
        // At the place the file is scrolled to.
        if let view = editor.document.id == tab.id ? editor : editors.first(where: { $0.document.id == tab.id }) {
            preview.view.follow(view.topLine)
            preview.view.settle()
        }
        updateFading()
        refresh()
        onStateChange?()
        return preview
    }

    /// The pane that shows `preview`, if one does.
    func pane(showing preview: MarkdownPreviewTab) -> PaneLayout.Pane? {
        grid.pane(of: preview.view)
    }

    /// The keyboard came into `preview`: its pane is the one with it,
    /// and what acts on a document acts on the preview's file.
    func previewTookFocus(_ preview: MarkdownPreviewTab) {
        guard let pane = pane(showing: preview) else { return }
        keyPane = pane
        followSource(of: preview)
        refresh()
    }

    /// Puts `editor` on a view of `preview`'s file: one a pane shows,
    /// or else its first.
    func followSource(of preview: MarkdownPreviewTab) {
        let id = preview.source.id
        if let shown = editors.first(where: { $0.document.id == id }) {
            editor = shown
        } else if let first = preview.source.holder, paneViews.values.contains(where: { $0[id] === first }) {
            editor = first
        }
    }

    /// Draws every preview again whose file's text, or the size it is
    /// drawn at, has changed since it was last drawn.
    func updateMarkdownPreviews() {
        for preview in markdownPreviews { draw(preview) }
    }

    /// Draws `preview` again if its file's text, or the size it is
    /// drawn at, has changed since it was last drawn. Where it was
    /// scrolled to stays put.
    func draw(_ preview: MarkdownPreviewTab) {
        guard let info = try? preview.source.document.info() else { return }
        // As big as the editor's text: it grows and shrinks with it.
        let size = theme.font.pointSize
        let key = MarkdownPreviewKey(revision: info.revision, size: size)
        guard key != preview.drawn, let text = try? preview.source.document.text(in: TextRange(start: 0, end: info.length))
        else { return }
        preview.drawn = key
        let (styled, map) = MarkdownPreview.rendered(text)
        preview.view.show(TipStyle.attributed(
            styled, theme: theme, size: size, headingScale: 1.3, colors: fenceColors()
        ), map: map)
    }

    // MARK: Following the file

    /// `view` was scrolled: every preview of its file, in this window
    /// or another, puts the line at the top of `view` at its own top,
    /// at the next frame. Scrolling a preview moves no file.
    func editorScrolled(_ view: EditorView) {
        let document = view.document
        var line: Double?
        for preview in MarkdownPreviewTab.all
            where preview.source.document.id == document.id && preview.source.document.session === document.session {
            // Asked of the view only when a preview wants it.
            let top = line ?? view.topLine
            line = top
            preview.view.follow(top)
        }
    }
}
