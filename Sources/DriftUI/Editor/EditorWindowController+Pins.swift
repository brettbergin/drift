import AppKit
import DriftCore

// Pins: text that stays picked out in every document, each pin in a
// color of its own. The engine keeps them; this pins and lets go, and
// keeps the chips in the status line in step.

extension EditorWindowController {
    /// Has the chips tell this window when one is clicked.
    func wirePins() {
        pinBar.onUnpin = { [weak self] slot in
            guard let self else { return }
            try? editorDocument.session.unpin(slot)
            pinsChanged()
        }
        reloadPins()
    }

    /// What Pin Selection would pin. Where the keyboard is says what is
    /// meant: in the find bar or the search panel, what that is looking
    /// for, with its options; in the text, what is selected on one
    /// line, as it is written. With nothing selected, whichever of the
    /// two is up.
    private func pinCandidate() -> SearchQuery? {
        let keyboard = window?.firstResponder as? NSView
        let findQuery = !findBar.isHidden && !find.pattern.isEmpty ? find.query : nil
        let searchQuery = showsSearch ? search.highlighted : nil
        if let keyboard, keyboard.isDescendant(of: findBar), let findQuery { return findQuery }
        if let keyboard, keyboard.isDescendant(of: searchPanel), let searchQuery { return searchQuery }
        var selected = DocumentFind()
        if let texts = try? editorDocument.selectedText(), selected.seed(from: texts) {
            return SearchQuery(pattern: selected.pattern, caseSensitive: true)
        }
        return findQuery ?? searchQuery
    }

    /// Pins what is selected, or what is being looked for, in the first
    /// free color. Nothing happens with nothing to pin, and when all
    /// eight are taken.
    @objc public func pinSelection(_: Any?) {
        guard let query = pinCandidate() else { return }
        // A pattern that is not one is not pinned.
        _ = try? editorDocument.session.pin(query)
        pinsChanged()
    }

    /// Lets go of every pin.
    @objc public func clearPins(_: Any?) {
        try? editorDocument.session.clearPins()
        pinsChanged()
    }

    private func pinsChanged() {
        reloadPins()
        redrawEditors()
        onHighlightChange?()
    }

    /// Brings the chips up to date with what the engine has pinned.
    func reloadPins() {
        pinBar.pins = (try? editorDocument.session.pins()) ?? []
    }

    /// Call when what is picked out in every document's text was
    /// changed from another window: the panes are drawn again and the
    /// chips brought up to date.
    public func highlightsChangedElsewhere() {
        reloadPins()
        redrawEditors()
    }
}
