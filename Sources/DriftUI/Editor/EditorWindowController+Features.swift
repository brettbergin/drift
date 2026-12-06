import AppKit
import DriftCore

// Features in a window: a panel that a program outside drift added,
// shown down the side in the tree's place. What features there are,
// and what their panels show, is the control channel's to know
// (`control`, which the app gives each window); this shows it.

extension EditorWindowController {
    /// Has the panel's list tell the feature what is chosen in it.
    func wireFeatures() {
        let list = featurePanel.list
        list.onChoose = { [weak self] item in
            guard let self, let panel = featurePanelShown else { return }
            control?.choose(item.id, in: panel)
        }
        list.onSubmit = { [weak self] values in
            guard let self, let panel = featurePanelShown else { return }
            control?.submit(values, in: panel)
        }
        list.onLeave = { [weak self] in
            guard let self else { return }
            window?.makeFirstResponder(editor)
        }
    }

    /// Shows the panel that `sender`, an item of the Features menu, is
    /// for.
    @objc public func showFeaturePanel(_ sender: Any?) {
        guard let id = (sender as? NSMenuItem)?.representedObject as? String else { return }
        showFeaturePanel(id: id)
    }

    /// Shows the feature's panel called `id` down the side of this
    /// window. Whether there is such a panel.
    ///
    /// A person who asks for a panel is given the keyboard in it. A
    /// program that asks for its own to be shown is not: whoever is
    /// typing goes on typing where they were.
    @discardableResult
    public func showFeaturePanel(id: String, takingKeyboard: Bool = true) -> Bool {
        guard let panel = control?.features.panel(id) else { return false }
        featurePanelShown = id
        featurePanel.show(panel)
        showSide(.feature)
        // In a form, the keyboard is in its first field.
        if takingKeyboard { window?.makeFirstResponder(featurePanel.list.controls.first?.control ?? featurePanel.list) }
        return true
    }

    /// This window, as a program outside drift is told of it.
    public func described(front: Bool) -> ControlShell.Window {
        let current = currentTab
        return ControlShell.Window(
            front: front, folder: workspace?.root, workspace: workspace?.id,
            tabs: tabs.map { tab in
                ControlShell.Tab(document: tab.id, title: tab.title, path: tab.path, current: tab === current, edited: tab.isDirty)
            }
        )
    }

    /// What features' status items say, in order of the features'
    /// names: they are at the end of the status line.
    var featureStatuses: [String] {
        control?.features.statuses.map(\.text) ?? []
    }

    /// Marks, in each pane, the lines features have marked of the
    /// document it shows. The engine keeps a revision of each
    /// document's marks, which moves when a mark is set or its line
    /// changes: a pane is asked about again only when that has moved.
    ///
    /// `info` is what the engine has just said of a document, if it
    /// has: a pane on that document whose marks are of the revision it
    /// names is left as it is, and the engine is not asked. Any other
    /// pane is asked with the revision it has, and is answered with no
    /// list when that is still the one.
    func updateFeatureMarks(knowing info: DocumentInfo? = nil) {
        for view in editors {
            guard control?.hasMarks == true else {
                if !view.featureMarks.isEmpty { view.featureMarks = [:] }
                view.featureMarksRevision = nil
                continue
            }
            if let info, info.id == view.document.id {
                // A document that has never had a mark has none.
                guard let revision = info.marks else {
                    if !view.featureMarks.isEmpty { view.featureMarks = [:] }
                    view.featureMarksRevision = nil
                    continue
                }
                if revision == view.featureMarksRevision { continue }
            }
            var asked: [String: JSONValue] = ["doc": .number(Double(view.document.id))]
            if let had = view.featureMarksRevision { asked["since"] = .number(Double(had)) }
            featureMarksListed += 1
            guard let listed: JSONValue = try? view.document.session.run(.marksList, JSONValue.object(asked)) else {
                view.featureMarks = [:]
                view.featureMarksRevision = nil
                continue
            }
            view.featureMarksRevision = listed["revision"]?.number.flatMap { UInt64(exactly: $0) }
            if listed["unchanged"]?.bool == true { continue }
            let marks = FeatureMark.byLine(listed)
            if view.featureMarks != marks { view.featureMarks = marks }
        }
    }

    /// What features have added has changed: a panel shows something
    /// else, or has gone with its program; a status item says
    /// something else.
    public func featuresChanged() {
        // A panel came or went: the row at the foot of the side has a
        // symbol for each.
        updateSideSwitcher()
        if featureStatuses != featureStatusesShown {
            featureStatusesShown = featureStatuses
            refresh()
        } else {
            // A feature that has gone has taken its marks with it.
            updateFeatureMarks()
        }
        guard let shown = featurePanelShown else { return }
        if let panel = control?.features.panel(shown) {
            featurePanel.show(panel)
            return
        }
        // Its program has gone, or drift has stopped listening: the
        // side is the folder's again, as far as it was showing.
        let hadKeyboard = (window?.firstResponder as? NSView)?.isDescendant(of: featurePanel) == true
        featurePanelShown = nil
        featurePanel.show(nil)
        leaveSide(.feature)
        if hadKeyboard { window?.makeFirstResponder(editor) }
    }
}
