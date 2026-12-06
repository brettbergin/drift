import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Flows in a window of several folders (docs/workspaces.md, phase 3):
/// Find Flows looks in the folder of the file in front and says which
/// that is, and what a look found stays that folder's: its marks are
/// in that folder's files only, and its steps are that folder's files,
/// whichever folder is in front.
@MainActor
@Suite("Flow in a window of several folders")
struct FlowFoldersWindowTests {
    private final class Kept {
        var folders: [FlowFolder] = []
    }

    private let kept = Kept()

    private static let app = "from flask import request\n\nimport db\n\n\ndef search():\n    q = request.args.get('q')\n    return db.run_query(q)\n\n\ndef ping():\n    return eval(request.args['x'])\n"
    private static let db = "def run_query(q):\n    cursor.execute(q)\n"

    /// A window on two folders with files of the same names: the first
    /// has two paths (one from app.py to store/db.py), the second the
    /// same app.py and no store, so one path.
    private func window() throws -> (EditorWindowController, FlowFolder, FlowFolder) {
        let a = try FlowFolder(["app.py": Self.app, "store/db.py": Self.db])
        let b = try FlowFolder(["app.py": Self.app])
        kept.folders += [a, b]
        let controller = try a.window()
        // What it would say in an alert is a failure here, not a wait.
        controller.tell = { message, detail in Issue.record("told \(message) \(detail)") }
        #expect(controller.addFolder(path: b.top.path))
        #expect(controller.folders.count == 2)
        try controller.folders[1].finishIndexing()
        return (controller, a, b)
    }

    private func open(_ path: String, in controller: EditorWindowController) throws {
        controller.openInPlaceOfBlank(try EditorDocument.open(path: path, in: controller.editorDocument.session))
    }

    private func front(_ controller: EditorWindowController) -> String? {
        (try? controller.editorDocument.info())?.path
    }

    private func label(_ index: Int, of controller: EditorWindowController) -> String {
        WindowFolders.labels(for: controller.folders.map(\.root))[index].text
    }

    private func find(_ controller: EditorWindowController) throws {
        controller.findFlows(nil)
        try controller.finishLookingForFlows()
    }

    @Test("Find Flows looks in the folder of the file in front, and the panel says which folder that is")
    func folderInFront() throws {
        let (controller, a, b) = try window()
        try open(b.top.path + "/app.py", in: controller)
        try find(controller)
        #expect(controller.flowFound?.paths.count == 1)
        #expect(controller.flowPanel.summaryLabel.stringValue.hasPrefix("In \(label(1, of: controller)): 1 path"),
                "\(controller.flowPanel.summaryLabel.stringValue)")
        try open(a.top.path + "/app.py", in: controller)
        try find(controller)
        #expect(controller.flowFound?.paths.count == 2)
        #expect(controller.flowPanel.summaryLabel.stringValue.hasPrefix("In \(label(0, of: controller)): 2 paths"),
                "\(controller.flowPanel.summaryLabel.stringValue)")
    }

    @Test("The open path is marked in its own folder's files and not in a file of the same name in another")
    func marksStayInTheirFolder() throws {
        let (controller, a, b) = try window()
        try open(a.top.path + "/app.py", in: controller)
        try find(controller)
        let list = controller.flowPanel.list
        list.select(3)
        list.toggleSelected()
        #expect(list.flows.open == 1)
        try open(a.top.path + "/app.py", in: controller)
        #expect(controller.editor.flowMarks == [6: .source, 7: .hop])
        // The other folder's app.py, the same text at the same path
        // from its folder.
        try open(b.top.path + "/app.py", in: controller)
        #expect(front(controller) == b.top.path + "/app.py")
        #expect(controller.editor.flowMarks.isEmpty, "\(controller.editor.flowMarks)")
        // And the first folder's again, with the other's in front a
        // moment ago.
        try open(a.top.path + "/app.py", in: controller)
        #expect(controller.editor.flowMarks == [6: .source, 7: .hop])
    }

    @Test("A step goes to its own folder's file, whichever folder is in front")
    func stepsInTheirFolder() throws {
        let (controller, a, b) = try window()
        try find(controller)
        #expect(controller.flowFound?.paths.count == 2, "the first folder's, in front with no file")
        let list = controller.flowPanel.list
        list.closeAll()
        list.select(1)
        list.toggleSelected()
        try open(b.top.path + "/app.py", in: controller)
        list.select(2)
        #expect(front(controller) == a.top.path + "/app.py")
        list.select(4)
        #expect(front(controller) == a.top.path + "/store/db.py")
    }

    @Test("What was found goes when its folder is taken out of the window, and stays when another is")
    func removed() throws {
        let (controller, _, _) = try window()
        try find(controller)
        #expect(controller.flowFound?.paths.count == 2)
        controller.removeFolder(at: 1)
        #expect(controller.flowFound?.paths.count == 2)
        let (other, _, b) = try window()
        try open(b.top.path + "/app.py", in: other)
        try find(other)
        #expect(other.flowFound?.paths.count == 1)
        other.removeFolder(at: 1)
        #expect(other.flowFound == nil)
        #expect(other.flowPanel.list.flows.paths.isEmpty)
    }

    @Test("In a window of one folder the panel does not name the folder")
    func oneFolder() throws {
        let a = try FlowFolder(["app.py": Self.app, "store/db.py": Self.db])
        kept.folders.append(a)
        let controller = try a.window()
        try find(controller)
        #expect(controller.flowPanel.summaryLabel.stringValue.hasPrefix("2 paths"), "\(controller.flowPanel.summaryLabel.stringValue)")
    }
}
