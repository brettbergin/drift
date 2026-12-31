import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Path archaeology in a window: a function's history a version at a
/// time along a slider, and the commit that brought a flow's path in.
///
/// These need the packs' grammars built: `make grammars`.
@MainActor
@Suite("Path archaeology in a window")
struct ArchaeologyWindowTests {
    private final class Kept {
        var folders: [RepoFolder] = []
        var controllers: [EditorWindowController] = []
    }

    private let kept = Kept()

    /// A window on a repository made by `prepare`, in a session that
    /// knows the packs.
    private func window(_ prepare: (RepoFolder) throws -> Void) throws -> (EditorWindowController, RepoFolder) {
        let folder = try RepoFolder()
        try prepare(folder)
        kept.folders.append(folder)
        let controller = try folder.window()
        kept.controllers.append(controller)
        let root = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        try controller.editorDocument.session.configureSyntax(
            packs: root.appendingPathComponent("packs"), grammars: root.appendingPathComponent("build/grammars")
        )
        try controller.workspace?.finishIndexing()
        try settle(controller)
        return (controller, folder)
    }

    private func settle(_ controller: EditorWindowController) throws {
        let deadline = Date().addingTimeInterval(30)
        while let asked = controller.gitAsked.first, Date() < deadline {
            try controller.git.wait(for: asked, timeout: 30)
        }
        #expect(controller.gitAsked.isEmpty, "git never answered")
    }

    private func key(_ characters: String, code: UInt16 = 0) throws -> NSEvent {
        try #require(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil,
            characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code
        ))
    }

    private static let one = "import os\n\n\ndef handle(x):\n    y = x\n    return y\n\n\ndef other():\n    pass\n"

    @Test("Show Function History shows the function the caret is in a version at a time, along a slider")
    func functionHistory() throws {
        var commits: [String] = []
        let (controller, _) = try window { folder in
            try folder.write("app.py", Self.one)
            commits.append(try folder.commit("handle"))
            try folder.write("app.py", Self.one.replacingOccurrences(of: "y = x\n", with: "y = x + 1\n"))
            commits.append(try folder.commit("one more"))
            try folder.git("mv", "app.py", "web.py")
            try folder.write("web.py", Self.one.replacingOccurrences(of: "y = x\n", with: "y = x + 2\n"))
            commits.append(try folder.commit("renamed, and two more"))
        }
        controller.openFile("web.py")
        try controller.editorDocument.finishParsing()
        try settle(controller)
        let item = NSMenuItem(title: "", action: #selector(EditorWindowController.showFunctionHistory(_:)), keyEquivalent: "")
        #expect(controller.validateMenuItem(item))

        // Not in a function: nothing to show.
        controller.goTo(TextPosition(line: 0, column: 0))
        controller.showFunctionHistory(nil)
        try settle(controller)
        #expect(controller.gitViews.historyPane == nil)
        #expect(controller.notice == "The caret is in no function to show the history of")

        controller.goTo(TextPosition(line: 4, column: 6))
        controller.showFunctionHistory(nil)
        try settle(controller)
        let views = controller.gitViews
        #expect(views.historyPane?.window === controller.window)
        #expect(views.surface?.title == "History: handle")
        #expect(controller.notice == "handle has 3 versions")
        let pane = try #require(views.historyPane)
        #expect(pane.history.versions.map { $0.commit?.subject } == ["handle", "one more", "renamed, and two more"])
        #expect(pane.history.versions.map(\.path) == ["app.py", "app.py", "web.py"])
        // The newest is shown, at the slider's right.
        #expect(pane.slider.integerValue == 2 && pane.slider.maxValue == 2 && pane.slider.numberOfTickMarks == 3)
        #expect(pane.countLabel.stringValue == "3 of 3")
        #expect(pane.titleLabel.stringValue == "\(commits[2].prefix(7))  Ada  \(Git.day(1_767_323_045))  renamed, and two more")
        #expect(pane.detailLabel.stringValue == "1 line written, 1 taken out, renamed from app.py   web.py:4")
        #expect(pane.rows.history.shown?.lines.map(\.text) == ["def handle(x):", "    y = x + 2", "    return y"])
        #expect(controller.window?.firstResponder === pane.rows, "the keyboard is in the lines")
        // Colored as the editor colors Python, in its look's font.
        let keyword = try #require(controller.theme.syntax.indices.contains(SyntaxRole.keyword.number)
            ? controller.theme.syntax[SyntaxRole.keyword.number] : nil)
        let first = pane.rows.styled(0)
        #expect(first.string == "def handle(x):")
        #expect(first.attribute(.foregroundColor, at: 0, effectiveRange: nil) as? NSColor == keyword)
        #expect(first.attribute(.foregroundColor, at: 3, effectiveRange: nil) as? NSColor != keyword)
        #expect((first.attribute(.font, at: 0, effectiveRange: nil) as? NSFont)?.familyName == pane.rows.font.familyName)
        #expect(pane.rows.styled(2).attribute(.foregroundColor, at: 4, effectiveRange: nil) as? NSColor == keyword,
                "return, on the third line")

        // The left arrow goes a version back, and the slider with it.
        pane.rows.keyDown(with: try key("\u{F702}", code: 123))
        #expect(pane.slider.integerValue == 1)
        #expect(pane.countLabel.stringValue == "2 of 3")
        #expect(pane.rows.history.shown?.lines.map(\.came) == [false, true, false])
        // The slider, dragged to its left end, shows the first.
        pane.slider.integerValue = 0
        _ = pane.slider.sendAction(pane.slider.action, to: pane.slider.target)
        #expect(pane.detailLabel.stringValue == "First written   app.py:4")
        // Space shows the version's commit.
        pane.rows.keyDown(with: try key(" "))
        try settle(controller)
        #expect(views.shown?.commit.id == commits[0])
        // Return goes to the function as it is now.
        controller.goTo(TextPosition(line: 0, column: 0))
        pane.rows.keyDown(with: try key("\r"))
        #expect(try controller.editorDocument.info().caret.line == 3)
    }

    @Test("Text that is in no commit is the newest version")
    func notCommitted() throws {
        let (controller, _) = try window { folder in
            try folder.write("app.py", Self.one)
            try folder.commit("handle")
        }
        controller.openFile("app.py")
        try controller.editorDocument.finishParsing()
        controller.goTo(TextPosition(line: 5, column: 4))
        try controller.editorDocument.insert("# soon\n    ")
        try controller.editorDocument.finishParsing()
        controller.showFunctionHistory(nil)
        try settle(controller)
        let pane = try #require(controller.gitViews.historyPane)
        #expect(pane.history.versions.map { $0.commit?.subject } == ["handle", nil])
        #expect(pane.titleLabel.stringValue == "Not committed yet")
        #expect(pane.history.shown?.lines.filter(\.came).map(\.text) == ["    # soon"])
    }

    @Test("When Did This Path Come In? says the commit that brought the path in, and shows it")
    func origin() throws {
        let safe = "from flask import request\n\nimport db\n\n\ndef search():\n    q = request.args.get('q')\n    return q\n"
        var risky = ""
        let (controller, _) = try window { folder in
            try folder.write("app.py", safe)
            try folder.write("store/db.py", "def run_query(q):\n    cursor.execute(q)\n")
            try folder.commit("the store")
            try folder.write("app.py", safe.replacingOccurrences(of: "return q", with: "return db.run_query(q)"))
            risky = try folder.commit("search the store")
            try folder.write("notes.txt", "more\n")
            try folder.commit("notes")
        }
        let item = NSMenuItem(title: "", action: #selector(EditorWindowController.showFlowOrigin(_:)), keyEquivalent: "")
        #expect(!controller.validateMenuItem(item), "no path yet")
        controller.findFlows(nil)
        try controller.finishLookingForFlows()
        #expect(controller.flowPanel.list.flows.paths.count == 1)
        #expect(controller.validateMenuItem(item))
        controller.showFlowOrigin(nil)
        try controller.finishFindingFlowOrigin()
        #expect(controller.notice == "This path came in with \(risky.prefix(7)) by Ada on \(Git.day(1_767_323_045)): search the store")
        #expect(controller.gitViews.origin?.commit?.id == risky)
        #expect(controller.gitViews.originLook == nil, "the look is let go of")
        try settle(controller)
        #expect(controller.gitViews.shown?.commit.id == risky, "the commit is shown")
    }
}
