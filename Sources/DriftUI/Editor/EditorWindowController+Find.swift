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
    }

    /// Shows the find bar, with the keyboard in it. What is selected on
    /// one line is what it looks for.
    @objc public func showFind(_: Any?) {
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
            } else {
                find.letGoOfSelection(in: editorDocument)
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
