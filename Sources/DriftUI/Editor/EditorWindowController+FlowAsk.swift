import AppKit
import DriftCore

// Asking about one function without writing a rule: what reaches the
// function the caret is in, or where what it has goes. The engine makes
// the function the one sink of the look, or the one source (`flow.start`'s
// `ask`, docs/flow.md), so what comes back is paths like any others: the
// same list, the same steps, the same graph. It is reachability by calls,
// as every path is, and nothing here words it as more.

extension EditorWindowController {
    /// The file in front, from the root of the folder in front: nil if
    /// it is not one of that folder's files.
    var flowAskFile: String? {
        guard let info = try? editorDocument.info() else { return nil }
        return info.path.flatMap { workspace?.relativePath(of: $0) }
    }

    /// Looks through the folder about the function the caret is in.
    /// Looks made after, by hand or by themselves, are about that
    /// function too, until Find Flows or Show All Flows.
    private func ask(_ what: Flow.Ask.What) {
        guard workspace != nil else { return }
        guard let info = try? editorDocument.info(), let file = flowAskFile else {
            say("This is not a file of the folder")
            return
        }
        flowAskReplaced = (flowAsk, flowSince, flowPanel.onlyChanged)
        flowAsk = Flow.Ask(what: what, file: file, line: info.caret.line, column: info.caret.column)
        flowSince = nil
        flowPanel.onlyChanged = false
        findFlowsAsAsked()
    }

    /// Looks through the folder the flows were found in about the
    /// function `asked` names: from the flow list's menu, whose paths
    /// are that folder's.
    func askAboutFlows(_ asked: Flow.Ask) {
        guard let folder = flowFolder ?? workspace else { return }
        flowAskReplaced = (flowAsk, flowSince, flowPanel.onlyChanged)
        flowAsk = asked
        flowSince = nil
        flowPanel.onlyChanged = false
        findFlowsAsAsked(in: folder)
    }

    /// Lists the paths, by calls, from the rules' sources to the
    /// function the caret is in.
    @objc public func showWhatReachesHere(_: Any?) {
        ask(.reaches)
    }

    /// Lists the paths, by calls, from the function the caret is in to
    /// the rules' sinks.
    @objc public func showWhereThisGoes(_: Any?) {
        ask(.goes)
    }
}
