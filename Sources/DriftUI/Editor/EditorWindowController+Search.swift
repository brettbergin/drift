import AppKit
import DriftCore

// Find in Files: the search panel in the sidebar's place, what moving
// through its results shows in the panes, and what a replace across
// the folder means for the documents that are open.

extension EditorWindowController {
    /// Has the search tell this window what to show and when.
    func wireSearch() {
        search.scope = highlightScope
        search.onShow = { [weak self] path, hit, takeKeyboard in
            self?.showHit(path, hit, takeKeyboard: takeKeyboard)
        }
        search.onLeave = { [weak self] in
            guard let self else { return }
            window?.makeFirstResponder(editor)
        }
        search.onHighlightChange = { [weak self] in
            self?.redrawEditors()
            self?.onHighlightChange?()
        }
        search.onReplaced = { [weak self] outcome in
            self?.documentsWereReloaded(outcome.reloaded)
            self?.reloadFolder()
            // The search has nothing to pick out now; the find bar may.
            self?.restoreHighlight()
        }
        search.onUndone = { [weak self] reloaded in
            self?.documentsWereReloaded(reloaded)
            self?.reloadFolder()
            self?.restoreHighlight()
        }
    }

    /// What has been looked for before, by the find bars and the
    /// search panels: this window's own, until it is given the app's.
    public var histories: SearchHistories {
        get { search.histories }
        set { search.histories = newValue }
    }

    /// Undo Replace in Files: puts back what the last Replace All in
    /// this window's folder wrote.
    @objc public func undoReplaceInFiles(_: Any?) {
        search.undoReplace()
    }

    /// Puts in the search panel what a saved session says it was
    /// asking for and, if the panel is what is down the side, looks
    /// for it again. Otherwise it is looked for when the panel is next
    /// shown.
    func restoreSearch(_ saved: Session.Search?) {
        guard workspace != nil, let saved else { return }
        search.restore(saved)
        if showsSearch { search.startWhenGathered() }
    }

    /// Shows the search panel where the folder's tree was, with the
    /// keyboard in it. What is selected on one line is what it looks
    /// for.
    @objc public func showFindInFiles(_: Any?) {
        guard workspace != nil else { return }
        let panel = searchPanel
        var seed = DocumentFind()
        seed.regex = panel.regexButton.isOn
        var changed = false
        if let selected = try? editorDocument.selectedText(), seed.seed(from: selected),
           seed.pattern != panel.field.stringValue {
            panel.field.stringValue = seed.pattern
            changed = true
        }
        showSide(.search)
        window?.makeFirstResponder(panel.field)
        if changed || (search.query == nil && !panel.field.stringValue.isEmpty) {
            search.start()
        } else {
            // What it found before is still there, and is picked out
            // again.
            restoreHighlight(preferringSearch: true)
        }
    }

    /// Shows the folder's tree where the search panel was, with the
    /// keyboard in it.
    @objc public func showFiles(_: Any?) {
        guard workspace != nil else { return }
        showSide(.files)
        search.stop()
        restoreHighlight()
        window?.makeFirstResponder(fileTree)
    }

    /// Whether the search panel is what is down the side just now.
    var showsSearch: Bool { !searchPanel.isHidden }

    /// Picks out in this window's panes what is being looked for: by
    /// the find bar while that is up, else by the search panel while
    /// that is, else nothing. With `preferringSearch`, the search
    /// panel's comes first, for when it is what was used last. Other
    /// windows keep what they pick out.
    func restoreHighlight(preferringSearch: Bool = false) {
        let session = editorDocument.session
        let findHas = !findBar.isHidden && !find.pattern.isEmpty && find.problem == nil
        let searchHas = showsSearch && search.query != nil
        if searchHas, preferringSearch || !findHas {
            search.highlight()
        } else if findHas {
            find.highlight(in: editorDocument)
        } else {
            try? session.clearHighlight(slot: 0, scope: highlightScope)
        }
        redrawEditors()
        onHighlightChange?()
    }

    /// Shows a match in the pane with the keyboard: its file, with the
    /// match selected. With `takeKeyboard` the file is opened to stay
    /// and the keyboard goes to it. Without, it is only being looked
    /// at: the keyboard stays where it is, and a file that was not open
    /// gives way to the next one looked at.
    func showHit(_ path: String, _ hit: SearchHit, takeKeyboard: Bool) {
        guard let workspace, let window else { return }
        if takeKeyboard { recordJump() }
        let keyboard = window.firstResponder
        // From the folder's root, as a search names files; or whole,
        // for a place a language server named outside the folder.
        let whole = path.hasPrefix("/") ? path : workspace.path(of: path)
        let document: EditorDocument
        do {
            document = try EditorDocument.open(path: whole, in: workspace.session)
        } catch {
            if takeKeyboard { tell("Drift could not open " + (whole as NSString).lastPathComponent + ".", String(describing: error)) }
            return
        }
        if let had = tabs.first(where: { $0.id == document.id }) {
            select(had)
            if takeKeyboard { had.isPreview = false }
        } else {
            let lookedAt = tabs.first { $0.isPreview }
            let tab = openInPlaceOfBlank(document)
            tab.isPreview = !takeKeyboard
            if let lookedAt, lookedAt !== tab, tabs.contains(where: { $0 === lookedAt }) {
                lookedAt.info = (try? lookedAt.document.info()) ?? lookedAt.info
                if lookedAt.isDirty {
                    lookedAt.isPreview = false
                } else {
                    close(lookedAt)
                }
            }
        }
        _ = try? editorDocument.setCursor(TextPosition(line: hit.line, column: hit.column))
        _ = try? editorDocument.setCursor(hit.end, extend: true)
        editor.documentDidChangeElsewhere()
        if takeKeyboard {
            window.makeFirstResponder(editor)
        } else if let keyboard, keyboard !== window.firstResponder {
            window.makeFirstResponder(keyboard)
        }
        refresh()
    }
}
