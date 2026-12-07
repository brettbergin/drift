import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Architecture rules in a window: what the folder requires of its
/// paths is checked as the text is typed, what breaks a rule is a
/// problem in the file where the path's sink is, and it goes when the
/// text keeps the rule.
@MainActor
@Suite("Architecture rules in a window")
struct ArchRulesWindowTests {
    private final class Kept {
        var folders: [FlowFolder] = []
    }

    private let kept = Kept()

    private static let app = "from flask import request\n\nimport db\n\n\ndef search():\n    q = request.args.get('q')\n    return db.run_query(q)\n"
    private static let db = "def run_query(q):\n    cursor.execute(q)\n"
    private static let rules = """
    [[mark]]
    name = "Login check"
    kind = "auth"
    symbols = ["require_login"]

    [[require]]
    name = "Logins are checked"
    from = "request"
    to = "sql"
    through = "auth"

    """

    private func window(_ files: [String: String] = ["app.py": app, "store/db.py": db, ".drift/flow.toml": rules]) throws -> (EditorWindowController, FlowFolder) {
        let folder = try FlowFolder(files)
        kept.folders.append(folder)
        return (try folder.window(), folder)
    }

    /// Checks what is waiting to be checked as if the moment had
    /// passed, and waits for it.
    private func settle(_ controller: EditorWindowController) throws {
        controller.checkArchitectureIfDue(at: Date().addingTimeInterval(60))
        try controller.finishCheckingArchitecture()
    }

    private func problems(_ controller: EditorWindowController) -> [String] {
        ((try? controller.servers.diagnostics(of: controller.editorDocument)) ?? []).map(\.message)
    }

    @Test("A folder's rules are checked when it is opened, and what breaks one is a problem where the path's sink is")
    func opened() throws {
        let (controller, _) = try window()
        try settle(controller)
        #expect(controller.archFound?.broken.count == 1)
        controller.openFile("store/db.py")
        #expect(problems(controller) == ["Logins are checked: Flask request data at app.py:7 reaches here by calls, passing no auth"])
        #expect(controller.hasProblemsHere)
        #expect(controller.brokenRuleItems(try #require(controller.archFound)).map(\.title) == ["Logins are checked"])
    }

    @Test("Typing a check on the way keeps the rule, and the problem goes without saving")
    func typed() throws {
        let (controller, folder) = try window()
        try settle(controller)
        controller.openFile("app.py")
        controller.editor.selectAll(nil)
        controller.editor.insertText(
            Self.app.replacingOccurrences(of: "    q = request", with: "    require_login()\n    q = request"),
            replacementRange: NSRange(location: NSNotFound, length: 0)
        )
        try settle(controller)
        #expect(controller.archFound?.broken == [])
        controller.openFile("store/db.py")
        #expect(problems(controller) == [])
        #expect(folder.read("app.py") == Self.app, "nothing was saved")
    }

    @Test("A folder that requires nothing is not checked as it is typed in")
    func nothingRequired() throws {
        let (controller, _) = try window(["app.py": Self.app, "store/db.py": Self.db])
        controller.openFile("app.py")
        controller.editor.insertText("# a line\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        try settle(controller)
        #expect(controller.archFound == nil)
        #expect(controller.archCheck == nil)
    }

    @Test("The Settings window is answered from the window on the folder: what it can name, what a check found, and a check when it writes the rules")
    func forSettings() throws {
        let (controller, folder) = try window()
        var checks = 0
        controller.onArchitectureChecked = { checks += 1 }
        try settle(controller)
        #expect(checks == 1)
        let root = folder.top.path
        #expect(controller.architectureFound(in: root)?.requirements.map(\.broken) == [1])
        #expect(controller.architectureFound(in: root + "/elsewhere") == nil)
        let catalog = try #require(controller.flowCatalog(of: root))
        #expect(controller.flowCatalog(of: root + "/elsewhere") == nil)
        let choices = ArchRuleEdit.choices(catalog: catalog, text: folder.read(".drift/flow.toml"))
        #expect(choices.marks == .init(kinds: ["auth"], names: ["Login check"]))
        #expect(choices.sources.kinds.contains("request") && choices.sinks.kinds.contains("sql"))

        // A Settings window on the folder, asking this window.
        let config = folder.top.appendingPathComponent("config", isDirectory: true)
        let settings = SettingsWindowController(context: .init(location: DriftConfigLocation(directory: config), folders: [root]))
        settings.flowCatalog = { controller.flowCatalog(of: $0) }
        settings.architectureFound = { controller.architectureFound(in: $0) }
        settings.onApply = { written in
            for case let .projectFlow(folder) in written { controller.architectureRulesChanged(in: folder) }
        }
        controller.onArchitectureChecked = { settings.architectureChecked() }
        settings.select(.architecture)
        let standing = try #require(settings.control("architecture.standing") as? NSTextField)
        #expect(standing.stringValue == "1 of 1 rule is broken, by 1 path.")
        #expect((settings.control("architecture.require.0.standing") as? NSTextField)?.stringValue == "1 path breaks it")

        // The rule is made one about a sink nothing reaches: on Apply
        // it is checked, and holds.
        let to = try #require(settings.control("architecture.require.0.to") as? NSPopUpButton)
        to.selectItem(at: try #require(to.itemArray.firstIndex { $0.representedObject as? String == "eval" }))
        _ = to.sendAction(to.action, to: to.target)
        #expect(standing.stringValue == "1 of 1 rule is broken, by 1 path. Counted before the changes that wait for Apply.")
        settings.apply()
        #expect(folder.read(".drift/flow.toml") == Self.rules.replacingOccurrences(of: "to = \"sql\"", with: "to = \"eval\""))
        try settle(controller)
        #expect(controller.archFound?.broken == [])
        #expect((settings.control("architecture.standing") as? NSTextField)?.stringValue == "The 1 rule holds: no path breaks it.")

        // With its requirement taken out, the folder requires nothing.
        (settings.control("architecture.require.0.remove") as? NSButton)?.performClick(nil)
        settings.apply()
        try settle(controller)
        #expect(controller.architectureFound(in: root) == nil)
        #expect((settings.control("architecture.standing") as? NSTextField)?.stringValue == "This folder requires nothing yet.")
    }

    @Test("Mark as a Check... and Check Architecture Rules are on only with a folder")
    func validation() throws {
        let (controller, _) = try window()
        for action in [#selector(EditorWindowController.checkArchitectureRules(_:)), #selector(EditorWindowController.markAsArchitectureCheck(_:))] {
            #expect(controller.validateMenuItem(NSMenuItem(title: "", action: action, keyEquivalent: "")))
        }
        _ = NSApplication.shared
        let alone = EditorWindowController(
            document: try EditorDocument.untitled(in: try EngineSession()), contentSize: NSSize(width: 800, height: 500)
        )
        #expect(!alone.validateMenuItem(NSMenuItem(title: "", action: #selector(EditorWindowController.checkArchitectureRules(_:)), keyEquivalent: "")))
    }
}
