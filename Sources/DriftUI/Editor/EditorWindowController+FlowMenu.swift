import AppKit
import DriftCore

// The flow list's right click: what is offered is `FlowMenu`'s, and this
// does what an item says, through the same doing as the menu bar's.

extension EditorWindowController {
    /// The menu for row `row` of the flow list. Nil if it offers
    /// nothing.
    func flowMenu(for row: Int) -> NSMenu? {
        let items = FlowMenu.items(for: flowPanel.list.flows, row: row)
        guard !items.isEmpty else { return nil }
        let menu = NSMenu(title: "Flow")
        menu.autoenablesItems = false
        for item in items {
            guard let item else {
                menu.addItem(.separator())
                continue
            }
            let shown = NSMenuItem(title: item.title, action: #selector(chooseFlowMenuItem(_:)), keyEquivalent: "")
            shown.target = self
            shown.representedObject = FlowMenuChoice(item.action)
            shown.isEnabled = item.enabled && canDo(item.action)
            menu.addItem(shown)
        }
        return menu
    }

    /// Whether the window can do `action` now: what needs what was
    /// found, a look that is done.
    private func canDo(_ action: FlowMenu.Action) -> Bool {
        switch action {
        case .showGraph, .exportReport, .exportSARIF: flowFound.map { !$0.paths.isEmpty } ?? false
        case .review: flowFolder != nil
        default: true
        }
    }

    @objc private func chooseFlowMenuItem(_ sender: NSMenuItem) {
        guard let choice = sender.representedObject as? FlowMenuChoice else { return }
        doFlowMenuAction(choice.action)
    }

    /// Does what a flow list menu item says.
    func doFlowMenuAction(_ action: FlowMenu.Action) {
        let list = flowPanel.list
        switch action {
        case let .toggle(path):
            list.toggle(path: path)
        case .openAll:
            list.openAll()
        case .closeAll:
            list.closeAll()
        case let .goTo(path, step):
            goToFlowStep(path: path, step: step)
        case .showGraph:
            showFlowGraph(nil)
        case let .review(path, verdict):
            // The path's own row, so that what is said is of it.
            guard let row = list.flows.rows.firstIndex(of: .path(path)) else { return }
            list.select(row)
            switch verdict {
            case .fine: reviewFlowAsFine(nil)
            case .fix: reviewFlowAsNeedingFix(nil)
            case nil: clearFlowReview(nil)
            }
        case let .ask(asked):
            askAboutFlows(asked)
        case let .mark(path, step, what):
            guard goToFlowStep(path: path, step: step) else { return }
            switch what {
            case .source: markAsFlowSource(nil)
            case .sink: markAsFlowSink(nil)
            }
        case let .copy(text):
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(text, forType: .string)
            say("Copied")
        case .exportReport:
            exportFlowsAsReport(nil)
        case .exportSARIF:
            exportFlowsAsSARIF(nil)
        }
    }

    /// Goes to step `step` of path `path`, the editor taking the
    /// keyboard there. Whether there is such a step.
    @discardableResult
    private func goToFlowStep(path: Int, step: Int) -> Bool {
        let list = flowPanel.list
        guard list.go(path: path, step: step), let shown = list.flows.selectedStep else { return false }
        show(shown, takingTheKeyboard: true)
        return true
    }
}

/// A menu item's action, as an object a menu item can hold.
private final class FlowMenuChoice: NSObject {
    let action: FlowMenu.Action

    init(_ action: FlowMenu.Action) {
        self.action = action
    }
}
