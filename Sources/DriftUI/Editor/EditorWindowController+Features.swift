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
        if takingKeyboard { window?.makeFirstResponder(featurePanel.list) }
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

    /// What features have added has changed: a panel shows something
    /// else, or has gone with its program.
    public func featuresChanged() {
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
