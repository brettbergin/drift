import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The lists of a window with several folders cover every folder (docs/
/// workspaces.md, phase 2): Go to File, Go to Symbol in Folder, Find in
/// Files and its Replace All, Find References with no server, and Run
/// Task. Each item says which folder it is of.
///
/// The symbols need the packs' grammars built: `make grammars`.
@MainActor
@Suite("Lists across a window's folders")
struct AcrossFoldersWindowTests {
    private static let root = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    /// Two folders, `alpha` and `beta`, in a scratch folder each.
    @MainActor
    private final class Pair {
        let holders: [TestFolder]
        let alpha: String
        let beta: String

        init(alpha: [String: String], beta: [String: String], betaName: String = "beta") throws {
            let one = try TestFolder(Dictionary(uniqueKeysWithValues: alpha.map { ("alpha/\($0)", $1) }))
            let two = try TestFolder(Dictionary(uniqueKeysWithValues: beta.map { ("\(betaName)/\($0)", $1) }))
            holders = [one, two]
            self.alpha = one.path + "/alpha"
            self.beta = two.path + "/" + betaName
        }
    }

    private let sources = (
        alpha: [
            "src/server.rs": "fn serve() {}\nfn needle() {}\n",
            "notes.txt": "a needle here\n",
            "Makefile": "where:\n\t@pwd\n",
        ],
        beta: [
            "server.rs": "fn listen() {}\n",
            "lib.rs": "fn needle() {}\n// needle again\n",
            "Makefile": "where:\n\t@pwd\n\nbuild:\n\t@echo building\n",
        ]
    )

    private func pair() throws -> Pair {
        try Pair(alpha: sources.alpha, beta: sources.beta)
    }

    /// A window on `pair`'s two folders, their files gathered and, in
    /// a session that knows the packs, what they define. Nothing may
    /// ask a question or put up an alert unless a test says to expect
    /// it.
    private func window(on pair: Pair, packs: Bool = false) throws -> EditorWindowController {
        _ = NSApplication.shared
        let session = try EngineSession()
        if packs {
            try session.configureSyntax(
                packs: Self.root.appendingPathComponent("packs"),
                grammars: Self.root.appendingPathComponent("build/grammars")
            )
        }
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: 1000, height: 500)
        )
        controller.grid.animation = .off
        controller.taskShell = "/bin/sh"
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        controller.tell = { message, detail in Issue.record("told \(message) \(detail)") }
        controller.windowsOfTheApp = { [weak controller] in controller.map { [$0] } ?? [] }
        controller.search.confirm = { question in
            Issue.record("asked \"\(question.message)\", which no test said to expect")
            return false
        }
        controller.search.report = { message, _ in
            Issue.record("was told \"\(message)\", which no test said to expect")
        }
        for path in [pair.alpha, pair.beta] {
            let folder = try Workspace.open(path: path, in: session)
            try folder.finishIndexing()
            if packs { try folder.finishIndexingSymbols() }
            controller.askForFolderToAdd = { path }
            controller.addFolderToWindow(nil)
        }
        controller.askForFolderToAdd = {
            Issue.record("asked for a folder to add, which no test said to expect")
            return nil
        }
        try #require(controller.folders.map(\.root) == [pair.alpha, pair.beta])
        controller.window?.layoutIfNeeded()
        return controller
    }

    private func type(_ text: String, into field: NSTextField, of controller: EditorWindowController) {
        field.stringValue = text
        controller.searchPanel.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: field))
    }

    /// Looks for `text` in the search panel and waits for all of what
    /// is found.
    private func look(for text: String, in controller: EditorWindowController) {
        controller.showFindInFiles(nil)
        type(text, into: controller.searchPanel.field, of: controller)
        controller.search.finish()
    }

    /// The rows of the search panel's list as text.
    private func rows(_ controller: EditorWindowController) -> [String] {
        let results = controller.search.results
        return results.rows.map { row in
            switch row {
            case let .folder(_, name, count): "\(name) (\(count))"
            case let .file(path, count, _): "  \(results.shownPath(path)) (\(count))"
            case let .hit(_, hit): "    \(hit.line + 1): \(hit.text)"
            }
        }
    }

    private func read(_ path: String) throws -> String {
        try String(contentsOfFile: path, encoding: .utf8)
    }

    /// Waits for `done`, for as long as 30 seconds.
    private func wait(until done: () -> Bool) async throws {
        try await waitOnMain(seconds: 30, until: done)
    }

    // MARK: Go to File

    @Test("Go to File ranks the files of every folder together, each with its folder's name")
    func goToFile() throws {
        let pair = try pair()
        let controller = try window(on: pair)
        let found = controller.fileResults("server")
        #expect(found.map(\.item.title) == ["server.rs", "server.rs"])
        #expect(found.map(\.item.detail) == ["beta", "alpha  src"])

        // Choosing the second folder's opens it there.
        found[0].item.run()
        #expect(controller.currentTab.path == pair.beta + "/server.rs")
        found[1].item.run()
        #expect(controller.currentTab.path == pair.alpha + "/src/server.rs")

        // Typed for nothing in particular: both folders' files.
        let all = Set(controller.fileFinder().results.map(\.item.detail))
        #expect(all.contains("alpha") && all.contains("beta"))
    }

    @Test("Folders of the same name are told apart by their parents' names")
    func sameNames() throws {
        let pair = try Pair(alpha: sources.alpha, beta: sources.beta, betaName: "alpha")
        let controller = try window(on: pair)
        let parents = [pair.alpha, pair.beta].map { (($0 as NSString).deletingLastPathComponent as NSString).lastPathComponent }
        let details = controller.fileResults("notes").map(\.item.detail)
        #expect(details == ["alpha - \(parents[0])"])
        let makefiles = controller.fileResults("Makefile").map(\.item.detail)
        #expect(Set(makefiles) == ["alpha - \(parents[0])", "alpha - \(parents[1])"])
    }

    // MARK: Go to Symbol in Folder

    @Test("Go to Symbol in Folder lists what every folder defines, each with its folder's name")
    func goToSymbol() throws {
        let pair = try pair()
        let controller = try window(on: pair, packs: true)
        let found = controller.folderSymbolResults("needle")
        #expect(found.map(\.item.title) == ["needle", "needle"])
        #expect(found.map(\.item.detail) == ["function   alpha  src/server.rs:2", "function   beta  lib.rs:1"])
        found[1].item.run()
        #expect(controller.currentTab.path == pair.beta + "/lib.rs")
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 0, column: 3))
        found[0].item.run()
        #expect(controller.currentTab.path == pair.alpha + "/src/server.rs")
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 1, column: 3))
    }

    // MARK: Find in Files

    @Test("Find in Files looks through every folder, its results under a row for each folder")
    func findInFiles() throws {
        let pair = try pair()
        let controller = try window(on: pair)
        look(for: "needle", in: controller)
        #expect(rows(controller) == [
            "alpha (2)",
            "  notes.txt (1)", "    1: a needle here",
            "  src/server.rs (1)", "    2: fn needle() {}",
            "beta (2)",
            "  lib.rs (2)", "    1: fn needle() {}", "    2: // needle again",
        ])
        #expect(controller.searchPanel.summaryLabel.stringValue == "4 results in 3 files")

        // A match of the second folder opens its file.
        let index = try #require(rows(controller).firstIndex(of: "    2: // needle again"))
        controller.searchPanel.list.results.select(index)
        controller.searchPanel.list.activateSelection()
        #expect(controller.currentTab.path == pair.beta + "/lib.rs")
        #expect(try controller.editorDocument.info().selection == TextRange(start: 18, end: 24))
    }

    @Test("Replace All across folders asks once, writes in each, and Undo puts each back")
    func replaceAll() throws {
        let pair = try pair()
        let controller = try window(on: pair)
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        type("pin", into: panel.replaceField, of: controller)
        controller.search.finish()
        var asked: [String] = []
        controller.search.confirm = { question in
            asked.append(question.message)
            return true
        }
        panel.replaceAllButton.performClick(nil)
        #expect(asked == ["Replace 4 results in 3 files?"])
        #expect(try read(pair.alpha + "/notes.txt") == "a pin here\n")
        #expect(try read(pair.alpha + "/src/server.rs") == "fn serve() {}\nfn pin() {}\n")
        #expect(try read(pair.beta + "/lib.rs") == "fn pin() {}\n// pin again\n")
        #expect(panel.summaryLabel.stringValue == "Replaced 4 in 3 files")
        #expect(controller.search.canUndoReplace)

        controller.undoReplaceInFiles(nil)
        #expect(try read(pair.alpha + "/notes.txt") == "a needle here\n")
        #expect(try read(pair.alpha + "/src/server.rs") == "fn serve() {}\nfn needle() {}\n")
        #expect(try read(pair.beta + "/lib.rs") == "fn needle() {}\n// needle again\n")
        #expect(panel.summaryLabel.stringValue == "Put back 3 files")
        #expect(!controller.search.canUndoReplace)
    }

    @Test("What Replace All leaves out in one folder it leaves there, and nowhere else")
    func replaceLeaving() throws {
        let pair = try pair()
        let controller = try window(on: pair)
        look(for: "needle", in: controller)
        type("pin", into: controller.searchPanel.replaceField, of: controller)
        controller.search.finish()
        let index = try #require(rows(controller).firstIndex(of: "    2: // needle again"))
        controller.searchPanel.list.toggleLeftOut(index)
        controller.search.confirm = { _ in true }
        controller.searchPanel.replaceAllButton.performClick(nil)
        #expect(try read(pair.beta + "/lib.rs") == "fn pin() {}\n// needle again\n")
        #expect(try read(pair.alpha + "/notes.txt") == "a pin here\n")
    }

    @Test("Find References with no server looks through every folder")
    func references() throws {
        let pair = try pair()
        let controller = try window(on: pair)
        controller.openFile("src/server.rs")
        _ = try controller.editorDocument.setCursor(TextPosition(line: 1, column: 5))
        controller.findReferences(nil)
        controller.search.finish()
        #expect(rows(controller) == [
            "alpha (2)",
            "  notes.txt (1)", "    1: a needle here",
            "  src/server.rs (1)", "    2: fn needle() {}",
            "beta (2)",
            "  lib.rs (2)", "    1: fn needle() {}", "    2: // needle again",
        ])
    }

    @Test("A stale preview refuses Replace All and cannot move exclusions onto other hits")
    func stalePreview() throws {
        let pair = try pair()
        let controller = try window(on: pair)
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        type("pin", into: panel.replaceField, of: controller)
        controller.search.finish()
        let index = try #require(rows(controller).firstIndex(of: "    2: // needle again"))
        panel.list.toggleLeftOut(index)
        let changed = "// intro\nfn needle() {}\n// needle again\n"
        try changed.write(toFile: pair.beta + "/lib.rs", atomically: true, encoding: .utf8)
        try "// new needle\n".write(toFile: pair.beta + "/server.rs", atomically: true, encoding: .utf8)
        var asked = false
        controller.search.confirm = { _ in asked = true; return true }
        panel.replaceAllButton.performClick(nil)
        #expect(!asked)
        #expect(try read(pair.beta + "/lib.rs") == changed)
        #expect(try read(pair.beta + "/server.rs") == "// new needle\n")
        controller.search.start()
        controller.search.finish()
        #expect(controller.search.results.leftOut.isEmpty)
    }

    @Test("Changes while the question is open invalidate the entire confirmation")
    func changedWhileConfirming() throws {
        let pair = try pair()
        let controller = try window(on: pair)
        let panel = controller.searchPanel
        look(for: "needle", in: controller)
        type("pin", into: panel.replaceField, of: controller)
        controller.search.finish()
        let original = try read(pair.beta + "/lib.rs")
        let added = pair.beta + "/server.rs"
        controller.search.confirm = { _ in
            try? "// new needle\n".write(toFile: added, atomically: true, encoding: .utf8)
            return true
        }
        panel.replaceAllButton.performClick(nil)
        #expect(try read(added) == "// new needle\n")
        #expect(try read(pair.beta + "/lib.rs") == original)
    }

    // MARK: Run Task

    @Test("Run Task lists every folder's tasks, named with their folders, and each runs in its own folder")
    func tasks() async throws {
        let pair = try pair()
        let controller = try window(on: pair)
        let items = controller.taskItems()
        #expect(items.map(\.title) == ["make where", "make where", "make build"])
        #expect(items.map(\.detail) == ["where in alpha", "where in beta", "build in beta"])

        items[1].run()
        try await wait { controller.isRunningTask == false }
        let text = try controller.editorDocument.text(in: TextRange(start: 0, end: 100_000))
        #expect(text == "$ make where\n\(pair.beta)\n\n[finished]\n")

        // The same command of the other folder has a tab of its own.
        items[0].run()
        try await wait { controller.isRunningTask == false }
        let other = try controller.editorDocument.text(in: TextRange(start: 0, end: 100_000))
        #expect(other == "$ make where\n\(pair.alpha)\n\n[finished]\n")
        #expect(controller.tabs.filter { $0.isScratch }.count == 2)
    }
}
