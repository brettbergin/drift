import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Changes a language server makes when asked: a rename, a fix, a
/// reformat. Each is one step to undo in a file that is open; a change
/// to a file that is not open is asked about first.
///
/// These need the scripted server built: `make engine`.
@MainActor
@Suite("Edits by language server")
struct ServerEditTests {
    /// Lines: 0 `let total = 1`, 1 `print(total)`.
    private let text = "let total = 1\nprint(total)\n"

    private func range(_ line: Int, _ column: Int, _ endLine: Int, _ endColumn: Int) -> String {
        "{\"start\": {\"line\": \(line), \"character\": \(column)}, \"end\": {\"line\": \(endLine), \"character\": \(endColumn)}}"
    }

    private final class Kept {
        var folders: [ServedFolder] = []
        var questions: [EditorWindowController.EditQuestion] = []
    }

    private let kept = Kept()

    /// A window on a folder whose server can do `capabilities` and
    /// answers as `replies` says, with `a.demo` open and the server
    /// known to be running. What it asks before writing files is
    /// answered with `agree`, and kept.
    private func window(
        capabilities: String, replies: String, after: String = "{}", agree: Bool = true
    ) throws -> (EditorWindowController, ServedFolder) {
        let folder = try ServedFolder(
            script: "{\"capabilities\": \(capabilities), \"replies\": \(replies), \"after\": \(after)}",
            files: ["a.demo": text, "src/b.demo": "total here\n"]
        )
        kept.folders.append(folder)
        let controller = try folder.window()
        let kept = kept
        controller.confirmEdit = { question in
            kept.questions.append(question)
            return agree
        }
        controller.openFile("a.demo")
        #expect(try controller.servers.waitForEvents(timeout: 10) { events in
            events.contains { if case .server(_, _, .running, _) = $0 { true } else { false } }
        })
        return (controller, folder)
    }

    private func shown(_ controller: EditorWindowController) throws -> String {
        try controller.editorDocument.text(in: TextRange(start: 0, end: 1_000_000))
    }

    /// Lets the server answer whatever the window last asked it for a
    /// change.
    private func answered(_ controller: EditorWindowController) throws {
        let request = try #require(controller.pendingEdit, "nothing was asked")
        try controller.servers.wait(for: request, timeout: 10)
    }

    private func renaming(_ changes: String) -> String {
        "{\"textDocument/rename\": {\"result\": {\"changes\": {\(changes)}}}}"
    }

    private var inThisFile: String {
        "\"$uri\": [{\"range\": \(range(0, 4, 0, 9)), \"newText\": \"sum\"}, {\"range\": \(range(1, 6, 1, 11)), \"newText\": \"sum\"}]"
    }

    private var inAnotherFile: String {
        "\"$root/src/b.demo\": [{\"range\": \(range(0, 0, 0, 5)), \"newText\": \"sum\"}]"
    }

    // MARK: Rename

    @Test("Rename asks for the new name, starting from the old one")
    func renamePrompt() throws {
        let (controller, _) = try window(capabilities: "{\"renameProvider\": true}", replies: renaming(inThisFile))
        controller.goTo(TextPosition(line: 1, column: 8))
        let model = try #require(controller.renameModel())
        #expect(controller.renameStart == "total")
        model.query = "sum"
        #expect(model.results.map(\.item.title) == ["Rename total to sum"])
        // Nothing, and the name it has, are not names to change it to.
        model.query = ""
        #expect(model.results.isEmpty)
        model.query = "total"
        #expect(model.results.isEmpty)
        model.query = "two words"
        #expect(model.results.map(\.item.title) == ["Rename total to two words"], "what is a name is the server's to say")
    }

    @Test("A rename within the file is made at once, as one step to undo")
    func renameHere() throws {
        let (controller, _) = try window(capabilities: "{\"renameProvider\": true}", replies: renaming(inThisFile))
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.rename(to: "sum")
        #expect(try shown(controller) == text, "nothing, until the server has answered")
        try answered(controller)
        #expect(try shown(controller) == "let sum = 1\nprint(sum)\n")
        #expect(kept.questions.isEmpty, "nothing is written, so nothing is asked")
        #expect(controller.statusText.hasPrefix("Renamed total to sum in 2 places   "), "\(controller.statusText)")
        #expect(controller.editor.document.state?.dirty == true, "and the pane knows")
        controller.editor.undo(nil)
        #expect(try shown(controller) == text)
    }

    @Test("A rename that reaches a file that is not open asks first, saying how much it changes")
    func renameElsewhere() throws {
        let (controller, folder) = try window(
            capabilities: "{\"renameProvider\": true}", replies: renaming(inThisFile + ", " + inAnotherFile)
        )
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.rename(to: "sum")
        try answered(controller)
        #expect(kept.questions.map(\.message) == ["Rename total to sum in 3 places in 2 files?"])
        #expect(kept.questions.first?.detail == "1 file that is not open will be changed on disk: src/b.demo")
        #expect(try shown(controller) == "let sum = 1\nprint(sum)\n")
        #expect(try String(contentsOfFile: folder.path("src/b.demo"), encoding: .utf8) == "sum here\n")
        #expect(controller.statusText.hasPrefix("Renamed total to sum in 3 places in 2 files   "), "\(controller.statusText)")
    }

    @Test("Refused, such a rename changes nothing anywhere")
    func renameRefused() throws {
        let (controller, folder) = try window(
            capabilities: "{\"renameProvider\": true}", replies: renaming(inThisFile + ", " + inAnotherFile), agree: false
        )
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.rename(to: "sum")
        try answered(controller)
        #expect(kept.questions.count == 1)
        #expect(try shown(controller) == text)
        #expect(try String(contentsOfFile: folder.path("src/b.demo"), encoding: .utf8) == "total here\n")
    }

    @Test("A server that will not rename says why, and one that cannot is not asked")
    func renameRefusedByTheServer() throws {
        let (controller, _) = try window(
            capabilities: "{\"renameProvider\": true}",
            replies: "{\"textDocument/rename\": {\"error\": {\"code\": -32602, \"message\": \"not a name that can be changed\"}}}"
        )
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.rename(to: "sum")
        try answered(controller)
        #expect(controller.statusText.hasPrefix("not a name that can be changed   "), "\(controller.statusText)")
        #expect(try shown(controller) == text)

        let (unable, _) = try window(capabilities: "{}", replies: "{}")
        unable.goTo(TextPosition(line: 1, column: 8))
        #expect(unable.renameModel() == nil)
        unable.renameSymbol(nil)
        #expect(!unable.isShowingPalette)
        #expect(unable.statusText.hasPrefix("fake cannot rename   "), "\(unable.statusText)")
    }

    // MARK: Quick Fix

    private var fixes: String {
        """
        {"textDocument/codeAction": {"result": [
            {"title": "Run a thing", "command": "demo.run", "arguments": [1]},
            {"title": "Not now", "disabled": {"reason": "nothing selected"},
             "edit": {"changes": {"$uri": [{"range": \(range(0, 0, 0, 0)), "newText": "never\\n"}]}}},
            {"title": "Define it", "kind": "quickfix", "isPreferred": true,
             "edit": {"changes": {"$uri": [{"range": \(range(0, 0, 0, 0)), "newText": "x = 0\\n"}]}}},
            {"title": "Fix and tell", "edit": {"changes": {"$uri": [{"range": \(range(0, 0, 0, 3)), "newText": "const"}]}},
             "command": {"title": "Tell", "command": "demo.tell"}}
        ]}, "workspace/executeCommand": {"result": null}}
        """
    }

    @Test("Quick Fix lists what the server offers, the one it would pick first, and says why one cannot be done")
    func quickFixList() throws {
        let (controller, _) = try window(
            capabilities: "{\"codeActionProvider\": true, \"executeCommandProvider\": {}}", replies: fixes
        )
        controller.quickFix(nil)
        try answered(controller)
        #expect(controller.isShowingPalette)
        controller.dismissPalette()
        let items = controller.actionItems(try #require(controller.lastActions))
        #expect(items.map(\.title) == ["Define it", "Run a thing", "Fix and tell", "Not now"])
        #expect(items.map(\.detail) == ["quickfix", "", "", "cannot be done: nothing selected"])
    }

    @Test("A fix that is changes is made, one that is a command is run by the server, and one may be both")
    func quickFixTaken() throws {
        let (controller, folder) = try window(
            capabilities: "{\"codeActionProvider\": true, \"executeCommandProvider\": {}}", replies: fixes
        )
        controller.quickFix(nil)
        try answered(controller)
        controller.dismissPalette()
        let actions = try #require(controller.lastActions)
        let items = controller.actionItems(actions)
        try #require(items.count == 4)
        items[0].run()
        #expect(try shown(controller) == "x = 0\n" + text)
        items[1].run()
        try answered(controller)
        let ran = folder.sent(until: "workspace/executeCommand").last { $0["method"] as? String == "workspace/executeCommand" }
        #expect((ran?["params"] as? [String: Any])?["command"] as? String == "demo.run")
        // Both: the change, then the command.
        controller.editor.undo(nil)
        items[2].run()
        #expect(try shown(controller) == "const total = 1\nprint(total)\n")
        try answered(controller)
        let told = folder.sent(until: "workspace/executeCommand").last { $0["method"] as? String == "workspace/executeCommand" }
        #expect((told?["params"] as? [String: Any])?["command"] as? String == "demo.tell")
        // And what cannot be done is not.
        items[3].run()
        #expect(try shown(controller) == "const total = 1\nprint(total)\n")
    }

    @Test("With nothing on offer, Quick Fix says so")
    func noFixes() throws {
        let (controller, _) = try window(
            capabilities: "{\"codeActionProvider\": true}", replies: "{\"textDocument/codeAction\": {\"result\": []}}"
        )
        controller.quickFix(nil)
        try answered(controller)
        #expect(!controller.isShowingPalette)
        #expect(controller.statusText.hasPrefix("fake has nothing to offer here   "), "\(controller.statusText)")
    }

    // MARK: Files made, renamed, and deleted

    private let canFix = "{\"codeActionProvider\": true, \"executeCommandProvider\": {}}"

    /// A script whose server offers one fix, which is `changes`: the
    /// list an edit's `documentChanges` is.
    private func fix(_ changes: String) -> String {
        """
        {"textDocument/codeAction": {"result": [{"title": "Tidy", "edit": {"documentChanges": [\(changes)]}}]},
         "workspace/executeCommand": {"result": null}}
        """
    }

    /// Asks for the fixes and takes the only one.
    private func takeTheFix(_ controller: EditorWindowController) throws {
        controller.quickFix(nil)
        try answered(controller)
        controller.dismissPalette()
        let items = controller.actionItems(try #require(controller.lastActions))
        try #require(items.count == 1)
        items[0].run()
    }

    private func exists(_ path: String) -> Bool { FileManager.default.fileExists(atPath: path) }

    @Test("A fix that makes a file makes it and writes in it, asking nothing: nothing that was there changes")
    func makesAFile() throws {
        let (controller, folder) = try window(capabilities: canFix, replies: fix("""
        {"kind": "create", "uri": "$root/made/new.demo"},
        {"textDocument": {"uri": "$root/made/new.demo"}, "edits": [{"range": \(range(0, 0, 0, 0)), "newText": "fresh\\n"}]},
        {"textDocument": {"uri": "$uri"}, "edits": [{"range": \(range(0, 0, 0, 3)), "newText": "const"}]}
        """))
        try takeTheFix(controller)
        #expect(try String(contentsOfFile: folder.path("made/new.demo"), encoding: .utf8) == "fresh\n")
        #expect(try shown(controller) == "const total = 1\nprint(total)\n")
        #expect(kept.questions.isEmpty)
    }

    @Test("A fix that renames the file in front takes its tab with it: its name, its text, and where Back goes")
    func renamesTheFileInFront() throws {
        let (controller, folder) = try window(capabilities: canFix, replies: fix("""
        {"kind": "rename", "oldUri": "$uri", "newUri": "$root/src/moved.demo"},
        {"textDocument": {"uri": "$root/src/moved.demo"}, "edits": [{"range": \(range(1, 0, 1, 3)), "newText": "const"}]}
        """))
        // Typed and not saved, and somewhere to go back to.
        controller.editor.insertText("// mine\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        controller.jump(toLine: 2)
        controller.openFile("src/b.demo")
        controller.select(try #require(controller.tabs.first { $0.title == "a.demo" }))
        let document = controller.editorDocument.id
        try takeTheFix(controller)
        #expect(kept.questions.isEmpty, "nothing is lost")
        #expect(!exists(folder.path("a.demo")))
        #expect(exists(folder.path("src/moved.demo")))
        #expect(controller.editorDocument.id == document, "the same document")
        #expect(controller.currentTab.title == "moved.demo")
        #expect(controller.currentTab.path == folder.path("src/moved.demo"))
        #expect(controller.window?.title == "moved.demo")
        #expect(try shown(controller) == "// mine\nconst total = 1\nprint(total)\n")
        #expect(controller.tabs.count == 2, "no second tab for the new name")
        // Back from elsewhere returns to it, under its new name.
        controller.select(try #require(controller.tabs.first { $0.title == "b.demo" }))
        controller.jump(toLine: 0)
        controller.goBack(nil)
        controller.goBack(nil)
        #expect(controller.currentTab.title == "moved.demo")
        #expect(try controller.editorDocument.info().caret.line == 1)
        #expect(controller.tabs.count == 2)
        // And saving writes the file it is now.
        #expect(controller.save())
        #expect(try String(contentsOfFile: folder.path("src/moved.demo"), encoding: .utf8) == "// mine\nconst total = 1\nprint(total)\n")
        #expect(!exists(folder.path("a.demo")))
    }

    private var deleting: String {
        """
        {"textDocument": {"uri": "$root/a.demo"}, "edits": [{"range": \(range(0, 0, 0, 3)), "newText": "const"}]},
        {"kind": "delete", "uri": "$root/src/b.demo"}
        """
    }

    @Test("A fix that deletes a file asks first, naming it; agreed to, it is made")
    func deletesAFile() throws {
        let (controller, folder) = try window(capabilities: canFix, replies: fix(deleting))
        try takeTheFix(controller)
        #expect(kept.questions.map(\.message) == ["Delete b.demo?"])
        let detail = try #require(kept.questions.first?.detail)
        #expect(detail.contains(folder.path("src/b.demo")), "\(detail)")
        #expect(detail.hasSuffix("This cannot be undone."), "\(detail)")
        #expect(!exists(folder.path("src/b.demo")))
        #expect(try shown(controller) == "const total = 1\nprint(total)\n")
    }

    @Test("Refused, a fix that deletes a file changes nothing anywhere")
    func deletionRefused() throws {
        let (controller, folder) = try window(capabilities: canFix, replies: fix(deleting), agree: false)
        try takeTheFix(controller)
        #expect(kept.questions.count == 1)
        #expect(exists(folder.path("src/b.demo")))
        #expect(try shown(controller) == text)
    }

    @Test("A fix that puts a file over another asks first")
    func overwritesAFile() throws {
        let (controller, folder) = try window(capabilities: canFix, replies: fix("""
        {"kind": "rename", "oldUri": "$uri", "newUri": "$root/src/b.demo", "options": {"overwrite": true}}
        """), agree: false)
        try takeTheFix(controller)
        #expect(kept.questions.map(\.message) == ["Overwrite b.demo?"])
        #expect(exists(folder.path("a.demo")))
        #expect(try String(contentsOfFile: folder.path("src/b.demo"), encoding: .utf8) == "total here\n")
    }

    @Test("What a fix could not do to a file is said")
    func failureIsSaid() throws {
        // Renamed onto a file that is there, with no word on what to
        // do about that.
        let (controller, folder) = try window(capabilities: canFix, replies: fix("""
        {"kind": "rename", "oldUri": "$uri", "newUri": "$root/src/b.demo"}
        """))
        var told: [(String, String)] = []
        controller.tell = { message, detail in told.append((message, detail)) }
        try takeTheFix(controller)
        #expect(told.map(\.0) == ["drift could not make every change."])
        #expect(told.first?.1.contains("a.demo") == true, "\(told)")
        #expect(exists(folder.path("a.demo")))
    }

    /// A server that, told to run a command, asks for `changes` to be
    /// made of its own accord.
    private func asking(_ changes: String) -> String {
        """
        {"workspace/executeCommand": [{"request": "workspace/applyEdit",
            "params": {"label": "Tidy up", "edit": {"documentChanges": [\(changes)]}}}]}
        """
    }

    private let commandFix = """
    {"textDocument/codeAction": {"result": [{"title": "Tidy", "command": "demo.tidy"}]},
     "workspace/executeCommand": {"result": null}}
    """

    private func heard(_ controller: EditorWindowController, _ wanted: @escaping (LanguageServers.Event) -> Bool) throws {
        #expect(try controller.servers.waitForEvents(timeout: 30) { $0.contains(where: wanted) }, "what was waited for never came")
    }

    @Test("A server that deletes a file of its own accord is asked about too, and it is done if agreed to")
    func serverDeletesOfItsOwnAccord() throws {
        let (controller, folder) = try window(capabilities: canFix, replies: commandFix, after: asking(deleting))
        try takeTheFix(controller)
        try heard(controller) { if case .editAsked = $0 { true } else { false } }
        #expect(kept.questions.map(\.message) == ["Delete b.demo?"])
        #expect(!exists(folder.path("src/b.demo")))
        #expect(try shown(controller) == "const total = 1\nprint(total)\n")
    }

    @Test("Refused, what a server asked for of its own accord is not done")
    func serverRefused() throws {
        let (controller, folder) = try window(
            capabilities: canFix, replies: commandFix, after: asking(deleting), agree: false
        )
        try takeTheFix(controller)
        try heard(controller) { if case .editAsked = $0 { true } else { false } }
        #expect(kept.questions.count == 1)
        #expect(exists(folder.path("src/b.demo")))
        #expect(try shown(controller) == text)
    }

    @Test("A server that renames a file of its own accord takes its tab with it")
    func serverRenamesOfItsOwnAccord() throws {
        let (controller, folder) = try window(capabilities: canFix, replies: commandFix, after: asking("""
        {"kind": "rename", "oldUri": "$root/a.demo", "newUri": "$root/moved.demo"}
        """))
        try takeTheFix(controller)
        try heard(controller) { if case .files = $0 { true } else { false } }
        #expect(kept.questions.isEmpty)
        #expect(controller.currentTab.title == "moved.demo")
        #expect(controller.currentTab.path == folder.path("moved.demo"))
        #expect(try shown(controller) == text)
    }

    @Test("Of two windows that hear a server ask, one asks the person")
    func oneWindowAsks() throws {
        let (controller, folder) = try window(capabilities: canFix, replies: commandFix, after: asking(deleting))
        let other = EditorWindowController(
            document: try EditorDocument.untitled(in: controller.editorDocument.session), contentSize: NSSize(width: 600, height: 300)
        )
        let kept = kept
        other.confirmEdit = { question in
            kept.questions.append(question)
            return true
        }
        other.openFolder(try #require(controller.workspace))
        other.openFile("a.demo")
        try takeTheFix(controller)
        try heard(controller) { if case .editAsked = $0 { true } else { false } }
        #expect(kept.questions.count == 1)
        #expect(!exists(folder.path("src/b.demo")))
    }

    // MARK: Format

    @Test("Format Document lays the file out as the server says, as one step to undo")
    func format() throws {
        let (controller, _) = try window(
            capabilities: "{\"documentFormattingProvider\": true}",
            replies: "{\"textDocument/formatting\": {\"result\": [{\"range\": \(range(1, 0, 1, 0)), \"newText\": \"    \"}]}}"
        )
        controller.formatDocument(nil)
        try answered(controller)
        #expect(try shown(controller) == "let total = 1\n    print(total)\n")
        #expect(controller.editor.document.state?.dirty == true, "the pane knows")
        #expect(controller.statusText.hasPrefix("Formatted by fake   "), "\(controller.statusText)")
        controller.editor.undo(nil)
        #expect(try shown(controller) == text)
    }

    @Test("A file already laid out, and one typed in while the server worked, say so")
    func formatWithNothingToDo() throws {
        let (controller, _) = try window(
            capabilities: "{\"documentFormattingProvider\": true}", replies: "{\"textDocument/formatting\": {\"result\": []}}"
        )
        controller.formatDocument(nil)
        try answered(controller)
        #expect(controller.statusText.hasPrefix("Already as fake would lay it out   "), "\(controller.statusText)")

        let (typing, _) = try window(
            capabilities: "{\"documentFormattingProvider\": true}",
            replies: "{\"textDocument/formatting\": {\"delay_ms\": 80, \"result\": [{\"range\": \(range(1, 0, 1, 0)), \"newText\": \"    \"}]}}"
        )
        typing.formatDocument(nil)
        typing.editor.insertText("x", replacementRange: NSRange(location: NSNotFound, length: 0))
        try answered(typing)
        #expect(try shown(typing) == "x" + text)
        #expect(typing.statusText.hasPrefix("Not formatted: the text changed while fake was working   "), "\(typing.statusText)")
    }

    // MARK: Which commands there are

    @Test("What only a server can do is off where no server can do it")
    func menuItems() throws {
        let (able, _) = try window(
            capabilities: "{\"renameProvider\": true, \"codeActionProvider\": true, \"documentFormattingProvider\": true}",
            replies: "{}"
        )
        let (unable, _) = try window(capabilities: "{}", replies: "{}")
        for action in [
            #selector(EditorWindowController.renameSymbol(_:)), #selector(EditorWindowController.quickFix(_:)),
            #selector(EditorWindowController.formatDocument(_:)),
        ] {
            let item = NSMenuItem(title: "", action: action, keyEquivalent: "")
            #expect(able.validateMenuItem(item), "\(action)")
            #expect(!unable.validateMenuItem(item), "\(action)")
        }
        let restart = NSMenuItem(
            title: "", action: #selector(EditorWindowController.restartLanguageServers(_:)), keyEquivalent: ""
        )
        #expect(able.validateMenuItem(restart))
        let folder = try ServedFolder(script: "{}", files: ["notes.txt": "x\n"])
        kept.folders.append(folder)
        #expect(!(try folder.window()).validateMenuItem(restart), "off with no server started")
    }

    @Test("Restart Language Servers starts a dead server again")
    func restart() throws {
        let folder = try ServedFolder(
            script: "{\"capabilities\": {\"hoverProvider\": true}, \"after\": {\"initialized\": [{\"exit\": 3}]}}",
            files: ["a.demo": text]
        )
        kept.folders.append(folder)
        let controller = try folder.window()
        controller.openFile("a.demo")
        try controller.servers.hover(in: controller.editorDocument, at: nil) { _ in }
        #expect(try controller.servers.waitForEvents(timeout: 10) { events in
            events.contains { if case .server(_, _, .failed, _) = $0 { true } else { false } }
        })
        #expect(!controller.servers.isServing(controller.editorDocument))
        controller.restartLanguageServers(nil)
        #expect(controller.servers.isServing(controller.editorDocument))
        #expect(controller.statusText.hasPrefix("Language servers restarted   "), "\(controller.statusText)")
    }
}
