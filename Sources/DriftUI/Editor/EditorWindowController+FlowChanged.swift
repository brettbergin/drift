import AppKit
import DriftCore

// Flows against a change: the look is compared with what the folder was
// at a commit (the last one, or where the checkout left a branch), and
// only the paths the change touches are listed: those with a step on a
// line written since, and those that were not there before. The engine
// compares (`flow.start`'s `since`, docs/flow.md); this says what to
// compare with and lists what comes back.

extension EditorWindowController {
    /// Looks through the folder compared with the commit `name` names,
    /// and lists only the flows that change touches.
    func findFlowsChanged(since name: String) {
        guard workspace != nil else { return }
        flowSince = name
        flowPanel.onlyChanged = true
        findFlows(nil)
    }

    /// Lists only the flows that what is not committed touches.
    @objc public func showFlowsTouchedByChange(_: Any?) {
        findFlowsChanged(since: "HEAD")
    }

    /// What Flows Changed Since a Branch lists: each branch but the one
    /// checked out. Choosing one compares the folder with where the
    /// checkout left it.
    func flowBranchItems(_ branches: [Git.Branch]) -> [PaletteItem] {
        branches.filter { !$0.current }.map { branch in
            PaletteItem(title: branch.name, detail: branch.remote ? "remote   \(branch.subject)" : branch.subject) { [weak self] in
                self?.findFlowsChanged(since: branch.name)
            }
        }
    }

    /// Lists the branches; choosing one lists only the flows touched by
    /// what has changed since the checkout left it.
    @objc public func showFlowsChangedSinceBranch(_: Any?) {
        guard let workspace else { return }
        askGit({ git, done in try git.branches(in: workspace, then: done) }) { [weak self] answer in
            guard let self else { return }
            switch answer {
            case let .failure(why):
                say(why.said)
            case let .success(branches):
                choose(flowBranchItems(branches), placeholder: "Flows changed since the branch", none: "There is no other branch")
            }
        }
    }

    /// Lists every flow again: of what was found already, without
    /// looking again. Looks after this are not compared. After one
    /// function was asked about, the folder is looked through again.
    @objc public func showAllFlows(_: Any?) {
        if flowAsk != nil {
            // What was found was about one function: every flow is
            // looked for.
            flowSince = nil
            flowPanel.onlyChanged = false
            findFlows(nil)
            return
        }
        guard flowSince != nil else { return }
        flowSince = nil
        flowPanel.onlyChanged = false
        guard let found = flowFound else { return }
        flowPanel.show(found)
        flowCanvas?.graph = FlowGraph(flowPanel.list.flows.paths)
        updateFlowMarks()
    }
}
