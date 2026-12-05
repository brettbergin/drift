import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// What the flow panel says when a look left a folder's test files out.
@MainActor
@Suite("Flow in a window leaves tests out")
struct FlowTestFilesWindowTests {
    private final class Kept {
        var folders: [FlowFolder] = []
    }

    private let kept = Kept()

    private static let files = [
        "app.py": "from flask import request\n\nimport db\n\n\ndef search():\n    q = request.args.get('q')\n    return db.run_query(q)\n",
        "store/db.py": "def run_query(q):\n    cursor.execute(q)\n",
        "test_app.py": "from flask import request\n\n\ndef test_search():\n    eval(request.args['x'])\n",
    ]

    @Test("The summary says that test files were left out, and says nothing of them when they were looked through")
    func summary() throws {
        let folder = try FlowFolder(Self.files)
        kept.folders.append(folder)
        let controller = try folder.window()
        controller.findFlows(nil)
        try controller.finishLookingForFlows()
        #expect(controller.flowPanel.summaryLabel.stringValue == "1 path, in 2 files, 1 test file left out")
        try folder.write(".drift/flow.toml", "tests = true\n")
        controller.findFlows(nil)
        try controller.finishLookingForFlows()
        #expect(controller.flowPanel.summaryLabel.stringValue == "2 paths, in 3 files")
    }

    @Test("How many were left out is counted, and goes with what else is said")
    func counted() throws {
        let folder = try FlowFolder(Self.files)
        kept.folders.append(folder)
        let panel = try folder.window().flowPanel
        func said(testsLeftOut: Int?, truncated: Bool = false, problems: [String] = []) -> String {
            panel.show(Flow.Progress(
                done: true, cancelled: false, files: 40, read: 40, paths: [], truncated: truncated, problems: problems,
                testsLeftOut: testsLeftOut
            ))
            return panel.summaryLabel.stringValue
        }
        #expect(said(testsLeftOut: 3) == "No paths, in 40 files, 3 test files left out")
        #expect(said(testsLeftOut: 0) == "No paths, in 40 files")
        #expect(said(testsLeftOut: nil) == "No paths, in 40 files", "an engine that does not say")
        #expect(said(testsLeftOut: 1, truncated: true, problems: ["x"]) == "No paths, in 40 files, 1 test file left out, and there may be more; 1 problem with the rules")
    }
}
