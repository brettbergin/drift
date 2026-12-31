import AppKit
import DriftCore

// Find in a document: the bar under the panes, and the menu's commands
// that drive it. The finding itself is `DocumentFind`'s and the
// engine's; this says which document, and shows what came of it.

extension EditorWindowController {
    /// Whose search this window's panes draw: this window's own, so
    /// that what one window looks for is not picked out in another.
    /// The find bar and the search panel both look as this scope; the
    /// one used last has it (`restoreHighlight`). It is never 0, which
    /// is what everything else draws.
    public var highlightScope: UInt64 {
        UInt64(UInt(bitPattern: Unmanaged.passUnretained(self).toOpaque()))
    }

    /// Has the bar tell this window what was typed and pressed in it.
    func wireFindBar() {
        find.scope = highlightScope
        findBar.onChange = { [weak self] in self?.findChanged() }
        findBar.onStep = { [weak self] backward in self?.stepFind(backward: backward) }
        findBar.onReplace = { [weak self] all in self?.replaceFound(all: all) }
        findBar.onClose = { [weak self] in self?.hideFind(nil) }
        findBar.onHistory = { [weak self] older in self?.stepFindHistory(older: older) ?? false }
    }

    /// The up arrow in the find field, or with false the down arrow:
    /// puts what was looked for before, or after, in the field and
    /// looks for it. False with nothing to put there.
    private func stepFindHistory(older: Bool) -> Bool {
        let shown = findBar.field.stringValue
        guard let text = older ? histories.find.older(than: shown) : histories.find.newer(than: shown) else {
            return false
        }
        findBar.field.stringValue = text
        findChanged()
        return true
    }

    /// Lets go of what Find in Selection kept to, in the document it
    /// was turned on in, and turns its switch off.
    private func letGoOfFindSelection() {
        guard find.inSelection else { return }
        // In the document it was kept in, if that is still open here.
        let kept = tabs.first { $0.id == findKeptIn }?.document ?? editorDocument
        find.letGoOfSelection(in: kept)
        findKeptIn = nil
        findBar.selectionButton.isOn = false
    }

    /// Find in Selection is about one document: when another is what
    /// the pane with the keyboard shows, it is turned off, and what it
    /// kept to is let go of and no longer shaded. The bar then looks
    /// through all of whatever is showing.
    func findFollowsDocument() {
        guard find.inSelection, let keptIn = findKeptIn, keptIn != editorDocument.id else { return }
        letGoOfFindSelection()
        // What the bar looks for is picked out everywhere again.
        if !findBar.isHidden, !find.pattern.isEmpty, find.problem == nil {
            find.highlight(in: editorDocument)
            redrawEditors()
            onHighlightChange?()
        }
    }

    /// Shows the find bar, with the keyboard in it. What is selected on
    /// one line is what it looks for.
    @objc public func showFind(_: Any?) {
        if keyboardIsInChanges || (gitViews.surface?.page == .changes && !changesPanel.isHidden) {
            window?.makeFirstResponder(changesPanel.search)
            changesPanel.search.selectText(nil)
            return
        }
        if gitViews.surface?.page == .history, let browser = gitViews.history?.browser {
            browser.setExpanded(false)
            browser.focusLog()
            window?.makeFirstResponder(browser.search)
            browser.search.selectText(nil)
            return
        }
        showFindBar(replacing: false)
    }

    /// Shows the find bar with its replace row.
    @objc public func showReplace(_: Any?) {
        showFindBar(replacing: true)
    }

    private func showFindBar(replacing: Bool) {
        // Kept to the selection, the selection is where to look, not
        // what to look for.
        if !find.inSelection, let selected = try? editorDocument.selectedText(), find.seed(from: selected) {
            findBar.field.stringValue = find.pattern
        }
        findBar.showsReplace = replacing
        findBar.isHidden = false
        findBarHeight?.constant = replacing ? FindBarView.heightWithReplace : FindBarView.height
        window?.makeFirstResponder(findBar.field)
        findChanged()
    }

    /// Puts the find bar away and gives the editor the keyboard. What
    /// was found stays selected; nothing is picked out any more.
    @objc public func hideFind(_: Any?) {
        guard !findBar.isHidden else { return }
        histories.foundInDocument(find.pattern)
        // The shade goes with the bar: Find Next, with the bar away,
        // looks through all of the document.
        letGoOfFindSelection()
        findBar.isHidden = true
        findBarHeight?.constant = 0
        window?.makeFirstResponder(editor)
        // Nothing is picked out any more, unless the search panel has
        // something of its own to pick out.
        restoreHighlight()
    }

    /// What the bar is looking for changed, or one of its options did.
    private func findChanged() {
        if findBar.selectionButton.isOn != find.inSelection {
            // Turned on, it keeps to what is selected now, before a
            // match is selected in its place; with nothing selected
            // there is nothing to keep to, and it stays off.
            if findBar.selectionButton.isOn {
                findBar.selectionButton.isOn = find.keepToSelection(in: editorDocument)
                findKeptIn = find.inSelection ? editorDocument.id : nil
            } else {
                letGoOfFindSelection()
            }
        }
        find.pattern = findBar.field.stringValue
        find.regex = findBar.regexButton.isOn
        find.caseSensitive = findBar.caseButton.isOn
        find.wholeWord = findBar.wordButton.isOn
        find.update(in: editorDocument)
        // Nothing to look for in the bar: the search panel's is picked
        // out again, if it has one.
        if find.pattern.isEmpty { restoreHighlight() }
        showFound()
    }

    /// Goes to the next match of what was last looked for, bar or no
    /// bar; with nothing to look for, asks.
    @objc public func findNext(_: Any?) {
        stepFind(backward: false)
    }

    @objc public func findPrevious(_: Any?) {
        stepFind(backward: true)
    }

    private func stepFind(backward: Bool) {
        guard !find.pattern.isEmpty else {
            if findBar.isHidden { showFind(nil) }
            return
        }
        find.next(in: editorDocument, backward: backward)
        histories.foundInDocument(find.pattern)
        // Stepping through the bar's matches is using the bar: what it
        // looks for is what is picked out, over the search panel's.
        if !findBar.isHidden, find.problem == nil {
            find.highlight(in: editorDocument)
        }
        showFound()
    }

    /// Find in Selection: keeps the find bar to what is selected, or
    /// lets go of that, and shows the bar.
    @objc public func findInSelection(_: Any?) {
        findBar.selectionButton.isOn = !find.inSelection
        if findBar.isHidden {
            showFindBar(replacing: false)
        } else {
            findChanged()
        }
    }

    /// Takes what is selected as what to look for, without showing the
    /// bar: Find Next then goes to the next of it.
    @objc public func useSelectionForFind(_: Any?) {
        guard let selected = try? editorDocument.selectedText(), find.seed(from: selected) else { return }
        findBar.field.stringValue = find.pattern
        if !findBar.isHidden { findChanged() }
    }

    private func replaceFound(all: Bool) {
        find.replacement = findBar.replaceField.stringValue
        histories.foundInDocument(find.pattern)
        if all {
            find.replaceAll(in: editorDocument)
        } else {
            find.replace(in: editorDocument)
        }
        showFound()
    }

    /// After a find or a replace: the pane with the keyboard follows
    /// its selection, every pane is drawn again, and the bar says how
    /// it went.
    private func showFound() {
        foundIn = editorDocument.id
        // Tells the window too, which brings the other panes and the
        // title up to date.
        editor.documentDidChangeElsewhere()
        redrawEditors()
        onHighlightChange?()
        updateFindLabel()
    }

    /// The few words on the bar: about the document that was asked,
    /// and nothing while another one is showing.
    func updateFindLabel() {
        findBar.countLabel.stringValue = foundIn == editorDocument.id ? find.label : ""
        findBar.countLabel.toolTip = find.problem
    }
}
