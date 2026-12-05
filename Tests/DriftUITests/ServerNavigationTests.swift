import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Getting around by what a language server knows: where a name is
/// defined, where it is used, and who calls it. The server is asked
/// first; the folder's own index of names answers when the server has
/// nothing to say, says no, or takes too long.
///
/// These need the scripted server built: `make engine`.
@MainActor
@Suite("Navigation by language server")
struct ServerNavigationTests {
    /// Lines: 0 `let total = 1`, 1 `print(total)`.
    private let text = "let total = 1\nprint(total)\n"

    private func range(_ line: Int, _ column: Int, _ endLine: Int, _ endColumn: Int) -> String {
        "{\"start\": {\"line\": \(line), \"character\": \(column)}, \"end\": {\"line\": \(endLine), \"character\": \(endColumn)}}"
    }

    private func place(_ file: String, _ line: Int, _ column: Int, _ endColumn: Int) -> String {
        "{\"uri\": \"$root/\(file)\", \"range\": \(range(line, column, line, endColumn))}"
    }

    /// The folders the test's windows are on, kept until it is over: a
    /// folder is removed from the disk when the last of it is let go.
    private final class Kept {
        var folders: [ServedFolder] = []
    }

    private let kept = Kept()

    /// A window on a folder whose server can do `capabilities` and
    /// answers as `replies` says, with `a.demo` open and the server
    /// known to be running.
    private func window(
        capabilities: String, replies: String, files: [String: String]? = nil
    ) throws -> (EditorWindowController, ServedFolder) {
        let folder = try ServedFolder(
            script: "{\"capabilities\": \(capabilities), \"replies\": \(replies)}",
            files: files ?? ["a.demo": text, "src/b.demo": "first\n    total here\n", "notes.txt": "total\n"]
        )
        kept.folders.append(folder)
        let controller = try folder.window()
        controller.search.confirm = { question in
            Issue.record("asked \"\(question.message)\", which no test said to expect")
            return false
        }
        // The folder's names are gathered: until they have been, a
        // name the folder is asked for is waited for, not given up on.
        try controller.workspace?.finishIndexingSymbols()
        controller.openFile("a.demo")
        #expect(try controller.servers.waitForEvents(timeout: 10) { events in
            events.contains { if case .server(_, _, .running, _) = $0 { true } else { false } }
        })
        return (controller, folder)
    }

    /// Where the window is: the file in front, from the folder's root,
    /// and its caret.
    private func here(_ controller: EditorWindowController) throws -> String {
        let info = try controller.editorDocument.info()
        let file = info.path.flatMap { controller.workspace?.relativePath(of: $0) } ?? info.name
        return "\(file) \(info.caret.line):\(info.caret.column)"
    }

    /// Lets the server answer whatever the window last asked it.
    private func answered(_ controller: EditorWindowController) throws {
        let request = try #require(controller.pendingNavigation, "nothing was asked")
        try controller.servers.wait(for: request, timeout: 10)
    }

    // MARK: Go to Definition

    @Test("Go to Definition goes where the server says a name is defined")
    func definition() throws {
        let (controller, _) = try window(
            capabilities: "{\"definitionProvider\": true}",
            replies: "{\"textDocument/definition\": {\"result\": [\(place("src/b.demo", 1, 4, 9))]}}"
        )
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.goToDefinition(nil)
        #expect(try here(controller) == "a.demo 1:8", "nowhere, until the server has answered")
        try answered(controller)
        #expect(try here(controller) == "src/b.demo 1:4")
        controller.goBack(nil)
        #expect(try here(controller) == "a.demo 1:8")
    }

    @Test("Several places are a list to choose from, each with its file and line")
    func severalDefinitions() throws {
        let (controller, _) = try window(
            capabilities: "{\"definitionProvider\": true}",
            replies: "{\"textDocument/definition\": {\"result\": [\(place("src/b.demo", 1, 4, 9)), \(place("a.demo", 0, 4, 9))]}}"
        )
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.goToDefinition(nil)
        try answered(controller)
        #expect(try here(controller) == "a.demo 1:8")
        #expect(controller.isShowingPalette)
        controller.dismissPalette()
        let items = controller.placeItems(try #require(controller.lastPlaces))
        #expect(items.map(\.title) == ["total here", "let total = 1"])
        #expect(items.map(\.detail) == ["src/b.demo:2", "a.demo:1"])
        try #require(items.count == 2)
        items[0].run()
        #expect(try here(controller) == "src/b.demo 1:4")
    }

    @Test("When the server knows of no definition, the folder's index of names answers")
    func indexWhenTheServerHasNone() throws {
        // The index knows `helper` from the pack's own reading of the
        // file; the demo pack has no grammar, so it knows nothing, and
        // says so.
        let (controller, _) = try window(
            capabilities: "{\"definitionProvider\": true}", replies: "{\"textDocument/definition\": {\"result\": null}}"
        )
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.goToDefinition(nil)
        try answered(controller)
        #expect(try here(controller) == "a.demo 1:8")
        #expect(controller.statusText.hasPrefix("No definition of total   "), "\(controller.statusText)")
    }

    @Test("When the server refuses, the index answers")
    func indexWhenTheServerRefuses() throws {
        let (controller, _) = try window(
            capabilities: "{\"definitionProvider\": true}",
            replies: "{\"textDocument/definition\": {\"error\": {\"code\": -32603, \"message\": \"it broke\"}}}"
        )
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.goToDefinition(nil)
        try answered(controller)
        #expect(controller.statusText.hasPrefix("No definition of total   "), "\(controller.statusText)")
    }

    @Test("A server that takes too long is not waited for, and its late answer goes nowhere")
    func slowServer() throws {
        let (controller, folder) = try window(
            capabilities: "{\"definitionProvider\": true}",
            replies: "{\"textDocument/definition\": {\"delay_ms\": 120, \"result\": [\(place("src/b.demo", 1, 4, 9))]}}"
        )
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.goToDefinition(nil)
        let asked = try #require(controller.pendingNavigation)
        // What the window does when its patience runs out.
        controller.giveUpOnNavigation()
        #expect(controller.pendingNavigation == nil)
        #expect(controller.statusText.hasPrefix("No definition of total   "), "\(controller.statusText)")
        try controller.servers.wait(for: asked, timeout: 1)
        _ = try controller.servers.pump()
        #expect(try here(controller) == "a.demo 1:8", "the late answer was called off")
        // And the server is told nobody is waiting, so that it can stop
        // working it out.
        #expect(folder.sent(until: "$/cancelRequest").contains { $0["method"] as? String == "$/cancelRequest" })
    }

    @Test("An answer about where the caret no longer is goes nowhere")
    func caretMoved() throws {
        let (controller, _) = try window(
            capabilities: "{\"definitionProvider\": true}",
            replies: "{\"textDocument/definition\": {\"delay_ms\": 60, \"result\": [\(place("src/b.demo", 1, 4, 9))]}}"
        )
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.goToDefinition(nil)
        let asked = try #require(controller.pendingNavigation)
        controller.goTo(TextPosition(line: 0, column: 0))
        try controller.servers.wait(for: asked, timeout: 2)
        #expect(try here(controller) == "a.demo 0:0")
    }

    @Test("A server that cannot say where names are defined is not asked")
    func serverThatCannot() throws {
        let (controller, _) = try window(capabilities: "{}", replies: "{}")
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.goToDefinition(nil)
        #expect(controller.pendingNavigation == nil)
        #expect(controller.statusText.hasPrefix("No definition of total   "), "\(controller.statusText)")
    }

    @Test("Go to Implementation and Go to Type Definition go where the server says, and say so when it says nowhere")
    func implementationAndType() throws {
        let (controller, _) = try window(
            capabilities: "{\"implementationProvider\": true, \"typeDefinitionProvider\": true}",
            replies: "{\"textDocument/implementation\": {\"result\": [\(place("src/b.demo", 1, 4, 9))]}, \"textDocument/typeDefinition\": {\"result\": null}}"
        )
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.goToImplementation(nil)
        try answered(controller)
        #expect(try here(controller) == "src/b.demo 1:4")
        controller.goBack(nil)
        controller.goToTypeDefinition(nil)
        try answered(controller)
        #expect(try here(controller) == "a.demo 1:8")
        #expect(controller.statusText.hasPrefix("fake knows of no type definition of total   "), "\(controller.statusText)")
    }

    // MARK: Find References

    @Test("Find References lists what the server says, by file, each with its line")
    func references() throws {
        let (controller, folder) = try window(
            capabilities: "{\"referencesProvider\": true}",
            replies: "{\"textDocument/references\": {\"result\": [\(place("a.demo", 0, 4, 9)), \(place("a.demo", 1, 6, 11)), \(place("src/b.demo", 1, 4, 9))]}}"
        )
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.findReferences(nil)
        #expect(controller.sideMode == .search, "the panel is up while the server is asked")
        #expect(controller.searchPanel.summaryLabel.stringValue == "Asking fake...")
        try answered(controller)
        let rows = controller.search.results.rows.map { row -> String in
            switch row {
            case let .folder(_, name, count): "\(name) (\(count))"
            case let .file(path, count, _): "\(path) (\(count))"
            case let .hit(_, hit): "  \(hit.line + 1): \(hit.text)"
            }
        }
        #expect(rows == [
            "a.demo (2)", "  1: let total = 1", "  2: print(total)",
            "src/b.demo (1)", "  2:     total here",
        ])
        #expect(controller.searchPanel.summaryLabel.stringValue == "3 references in 2 files, by fake")
        // The panel says what was looked for, as a search for it would.
        #expect(controller.searchPanel.field.stringValue == "total")
        #expect(controller.searchPanel.wordButton.isOn && controller.searchPanel.caseButton.isOn)
        // The text file that only mentions the word is not a reference.
        #expect(!controller.search.results.paths.contains("notes.txt"))
        // And a row opens its place.
        let hit = try #require(controller.search.results.files.last?.hits.first)
        controller.showHit("src/b.demo", hit, takeKeyboard: true)
        #expect(try controller.editorDocument.info().path == folder.path("src/b.demo"))
        #expect(try controller.editorDocument.info().selection == TextRange(start: 10, end: 15))
    }

    @Test("When the server knows of no uses, the folder is looked through for the name")
    func referencesBySearch() throws {
        let (controller, _) = try window(
            capabilities: "{\"referencesProvider\": true}", replies: "{\"textDocument/references\": {\"result\": []}}"
        )
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.findReferences(nil)
        try answered(controller)
        controller.search.finish()
        #expect(controller.search.results.matchCount == 4, "two in a.demo, one in b.demo, one in notes.txt")
        #expect(controller.search.results.paths.contains("notes.txt"))
    }

    @Test("Typing in the panel after a server's list is a search again")
    func searchingAfterReferences() throws {
        let (controller, _) = try window(
            capabilities: "{\"referencesProvider\": true}",
            replies: "{\"textDocument/references\": {\"result\": [\(place("a.demo", 0, 4, 9))]}}"
        )
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.findReferences(nil)
        try answered(controller)
        #expect(controller.search.results.matchCount == 1)
        let field = controller.searchPanel.field
        field.stringValue = "print"
        controller.searchPanel.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: field))
        controller.search.finish()
        #expect(controller.search.results.matchCount == 1)
        #expect(controller.searchPanel.summaryLabel.stringValue == "1 result in 1 file")
    }

    // MARK: Who calls it

    private var hierarchy: (capabilities: String, replies: String) {
        let item = "{\"name\": \"total\", \"kind\": 12, \"uri\": \"$root/a.demo\", \"range\": \(range(0, 0, 0, 13)), \"selectionRange\": \(range(0, 4, 0, 9))}"
        let caller = "{\"name\": \"main\", \"kind\": 12, \"uri\": \"$root/src/b.demo\", \"range\": \(range(0, 0, 1, 14)), \"selectionRange\": \(range(0, 0, 0, 5))}"
        let callee = "{\"name\": \"print\", \"kind\": 6, \"detail\": \"builtins\", \"uri\": \"$root/src/b.demo\", \"range\": \(range(0, 0, 0, 5)), \"selectionRange\": \(range(0, 0, 0, 5))}"
        return (
            "{\"callHierarchyProvider\": true}",
            """
            {"textDocument/prepareCallHierarchy": {"result": [\(item)]},
             "callHierarchy/incomingCalls": {"result": [{"from": \(caller), "fromRanges": [\(range(1, 4, 1, 9)), \(range(1, 12, 1, 13))]}]},
             "callHierarchy/outgoingCalls": {"result": [{"to": \(callee), "fromRanges": [\(range(1, 0, 1, 5))]}]}}
            """
        )
    }

    @Test("Show Callers lists who calls the function at the caret, and goes to where one does")
    func callers() throws {
        let (controller, _) = try window(capabilities: hierarchy.capabilities, replies: hierarchy.replies)
        controller.goTo(TextPosition(line: 0, column: 5))
        controller.showCallers(nil)
        try answered(controller)
        try answered(controller)
        #expect(controller.isShowingPalette)
        controller.dismissPalette()
        let calls = try #require(controller.lastCalls)
        let items = controller.callItems(calls, direction: .incoming)
        #expect(items.map(\.title) == ["main"])
        #expect(items.map(\.detail) == ["function   src/b.demo:2   2 calls"])
        try #require(items.count == 1)
        items[0].run()
        #expect(try here(controller) == "src/b.demo 1:4", "where the first call is")
    }

    @Test("Show Callees lists whom it calls, and goes to the one chosen")
    func callees() throws {
        let (controller, _) = try window(capabilities: hierarchy.capabilities, replies: hierarchy.replies)
        controller.goTo(TextPosition(line: 0, column: 5))
        controller.showCallees(nil)
        try answered(controller)
        try answered(controller)
        let calls = try #require(controller.lastCalls)
        let items = controller.callItems(calls, direction: .outgoing)
        #expect(items.map(\.title) == ["print"])
        #expect(items.map(\.detail) == ["method   src/b.demo:1"])
        try #require(items.count == 1)
        items[0].run()
        #expect(try here(controller) == "src/b.demo 0:0", "where it is defined")
    }

    @Test("With no server to ask, who calls a function is not known, and that is said")
    func callersWithNoServer() throws {
        let (controller, _) = try window(capabilities: "{}", replies: "{}")
        controller.goTo(TextPosition(line: 0, column: 5))
        controller.showCallers(nil)
        #expect(controller.pendingNavigation == nil)
        #expect(
            controller.statusText.hasPrefix("fake cannot say who calls what   "), "\(controller.statusText)"
        )
        let item = NSMenuItem(title: "", action: #selector(EditorWindowController.showCallers(_:)), keyEquivalent: "")
        let folder = try ServedFolder(script: "{}", files: ["notes.txt": "x\n"])
        let plain = try folder.window()
        plain.openFile("notes.txt")
        #expect(!plain.validateMenuItem(item), "off where no server serves the file")
    }

    @Test("A function nobody calls says so")
    func noCallers() throws {
        let item = "{\"name\": \"total\", \"kind\": 12, \"uri\": \"$root/a.demo\", \"range\": \(range(0, 0, 0, 13)), \"selectionRange\": \(range(0, 4, 0, 9))}"
        let (controller, _) = try window(
            capabilities: "{\"callHierarchyProvider\": true}",
            replies: "{\"textDocument/prepareCallHierarchy\": {\"result\": [\(item)]}, \"callHierarchy/incomingCalls\": {\"result\": []}}"
        )
        controller.goTo(TextPosition(line: 0, column: 5))
        controller.showCallers(nil)
        try answered(controller)
        try answered(controller)
        #expect(!controller.isShowingPalette)
        #expect(controller.statusText.hasPrefix("Nothing calls total   "), "\(controller.statusText)")
    }
}
