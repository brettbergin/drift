import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// A folder of code for a window to look through for flows, gone when
/// this is let go of.
final class FlowFolder {
    let top: URL

    init(_ files: [String: String]) throws {
        let made = FileManager.default.temporaryDirectory.appendingPathComponent("drift-ui-flow-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: made, withIntermediateDirectories: true)
        guard let real = realpath(made.path, nil) else { throw CocoaError(.fileNoSuchFile) }
        defer { free(real) }
        top = URL(fileURLWithPath: String(cString: real))
        for (path, text) in files { try write(path, text) }
    }

    func write(_ file: String, _ text: String) throws {
        let url = top.appendingPathComponent(file)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(text.utf8).write(to: url)
    }

    func read(_ file: String) -> String {
        (try? String(contentsOf: top.appendingPathComponent(file), encoding: .utf8)) ?? ""
    }

    /// A window on the folder, in a session that knows the packs, with
    /// the folder's files listed. Nothing in it may put up an alert.
    @MainActor
    func window() throws -> EditorWindowController {
        _ = NSApplication.shared
        let session = try EngineSession()
        let root = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        try session.configureSyntax(packs: root.appendingPathComponent("packs"), grammars: root.appendingPathComponent("build/grammars"))
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: 1000, height: 600)
        )
        controller.grid.animation = .off
        controller.usesGit = false
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        let workspace = try Workspace.open(path: top.path, in: session)
        try workspace.finishIndexing()
        controller.openFolder(workspace)
        controller.window?.layoutIfNeeded()
        return controller
    }

    deinit {
        try? FileManager.default.removeItem(at: top)
    }
}

/// Flow in a window: a folder is looked through, what was found is
/// listed down the side, a path is walked step by step with the editor
/// following, and what was found is written out.
@MainActor
@Suite("Flow in a window")
struct FlowWindowTests {
    private final class Kept {
        var folders: [FlowFolder] = []
    }

    private let kept = Kept()

    private static let app = "from flask import request\n\nimport db\n\n\ndef search():\n    q = request.args.get('q')\n    return db.run_query(q)\n\n\ndef ping():\n    return eval(request.args['x'])\n"
    private static let db = "def run_query(q):\n    cursor.execute(q)\n"

    private func window(_ files: [String: String] = ["app.py": app, "store/db.py": db, "notes.md": "words\n"]) throws -> (EditorWindowController, FlowFolder) {
        let folder = try FlowFolder(files)
        kept.folders.append(folder)
        return (try folder.window(), folder)
    }

    /// Looks through the folder and waits for what is found.
    private func find(_ controller: EditorWindowController) throws {
        controller.findFlows(nil)
        try controller.finishLookingForFlows()
    }

    private func isOn(_ controller: EditorWindowController, _ action: Selector) -> Bool {
        controller.validateMenuItem(NSMenuItem(title: "", action: action, keyEquivalent: ""))
    }

    private var caret: (EditorWindowController) -> TextPosition? {
        { controller in (try? controller.editorDocument.info())?.caret }
    }

    private func front(_ controller: EditorWindowController) -> String {
        ((try? controller.editorDocument.info())?.path as NSString?)?.lastPathComponent ?? ""
    }

    // MARK: Looking

    @Test("Find Flows looks through the folder and lists what it found down the side, the first path open")
    func finding() throws {
        let (controller, _) = try window()
        #expect(controller.flowPanel.summaryLabel.stringValue == "Find Flows looks through this folder")
        try find(controller)
        #expect(controller.sideMode == .flows)
        #expect(!controller.flowPanel.isHidden)
        #expect(controller.flowPanel.summaryLabel.stringValue == "2 paths, in 2 files")
        let list = controller.flowPanel.list
        #expect(list.flows.paths.map(\.title) == ["Flask request data to Code evaluation", "Flask request data to SQL execution"])
        #expect(list.flows.open == 0)
        #expect(list.flows.rows.count == 4, "a path, its source and its sink, and the other path")
        #expect(controller.statusText.hasPrefix("2 flows found   "), "\(controller.statusText)")
        #expect(controller.window?.firstResponder === list, "the keyboard is in the list")
        // What was found is said once: asked again how the look is
        // getting on, the window does not say it over something newer.
        controller.say("something newer")
        controller.pollFlows()
        #expect(controller.statusText.hasPrefix("something newer   "), "\(controller.statusText)")
    }

    @Test("While it looks, the panel says how far it has got; and what it says when it is done counts what there is")
    func progress() throws {
        let (controller, _) = try window()
        let panel = controller.flowPanel
        func said(_ progress: Flow.Progress) -> String {
            panel.show(progress)
            return panel.summaryLabel.stringValue
        }
        func progress(done: Bool = true, cancelled: Bool = false, files: Int = 40, read: Int = 40, paths: [Flow.Path] = [], truncated: Bool = false, problems: [String] = []) -> Flow.Progress {
            Flow.Progress(done: done, cancelled: cancelled, files: files, read: read, paths: paths, truncated: truncated, problems: problems)
        }
        #expect(said(progress(done: false, read: 12)) == "Looking: 12 of 40 files")
        #expect(said(progress()) == "No paths, in 40 files")
        #expect(said(progress(files: 1, read: 1)) == "No paths, in 1 file")
        #expect(said(progress(cancelled: true, read: 3)) == "Stopped, with 3 of 40 files read")
        try find(controller)
        let found = try #require(controller.flowFound)
        #expect(said(progress(files: 2, read: 2, paths: [found.paths[0]])) == "1 path, in 2 files")
        #expect(said(progress(files: 2, read: 2, paths: found.paths, truncated: true)) == "2 paths, in 2 files, and there may be more")
        #expect(said(progress(files: 2, read: 2, paths: found.paths, problems: ["x", "y"])) == "2 paths, in 2 files; 2 problems with the rules")
        #expect(said(progress(files: 2, read: 2, problems: ["x"])) == "No paths, in 2 files; 1 problem with the rules")
        // While it looks again, what was found before stays listed.
        panel.show(found)
        #expect(panel.list.flows.paths.count == 2)
        #expect(said(progress(done: false, files: 2, read: 1)) == "Looking: 1 of 2 files")
        #expect(panel.list.flows.paths.count == 2)
    }

    @Test("When nothing is found, that is said; and a problem with the rules is said first")
    func nothingAndProblems() throws {
        let (controller, folder) = try window(["app.py": "def a():\n    return 1\n"])
        try find(controller)
        #expect(controller.flowPanel.summaryLabel.stringValue == "No paths, in 1 file")
        #expect(controller.statusText.hasPrefix("No flows found   "), "\(controller.statusText)")
        #expect(controller.flowPanel.list.flows.rows.isEmpty)
        try folder.write(".drift/flow.toml", "[[sink]]\nname = \"Ours\"\n")
        try find(controller)
        #expect(controller.statusText.hasPrefix(".drift/flow.toml: "), "\(controller.statusText)")
        #expect(controller.flowPanel.summaryLabel.stringValue == "No paths, in 1 file; 1 problem with the rules")
    }

    @Test("Text that is not saved is looked through as it is in the window")
    func unsaved() throws {
        let (controller, folder) = try window(["app.py": Self.app, "store/db.py": Self.db])
        controller.openFile("store/db.py")
        controller.editor.selectAll(nil)
        controller.editor.insertText("def run_query(q):\n    return q\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        try find(controller)
        #expect(controller.flowPanel.list.flows.paths.map(\.title) == ["Flask request data to Code evaluation"])
        #expect(folder.read("store/db.py") == Self.db, "the file is as it was")
    }

    // MARK: Walking a path

    @Test("Next Step and Previous Step walk the open path, and the editor follows without taking the keyboard")
    func walking() throws {
        let (controller, _) = try window()
        try find(controller)
        let list = controller.flowPanel.list
        // The second path is the one with a hop in it: open it.
        list.select(3)
        list.toggleSelected()
        #expect(list.flows.open == 1)
        controller.nextFlowStep(nil)
        #expect(list.flows.selected == .step(path: 1, step: 0))
        #expect(front(controller) == "app.py")
        #expect(caret(controller) == TextPosition(line: 6, column: 8), "at the source")
        #expect(controller.window?.firstResponder === list, "the keyboard stays in the list")
        controller.nextFlowStep(nil)
        #expect(caret(controller) == TextPosition(line: 7, column: 11), "at the call")
        controller.nextFlowStep(nil)
        #expect(front(controller) == "db.py")
        #expect(caret(controller) == TextPosition(line: 1, column: 4), "at the sink, in the other file")
        controller.nextFlowStep(nil)
        #expect(caret(controller) == TextPosition(line: 1, column: 4))
        #expect(controller.statusText.hasPrefix("The path ends here   "), "\(controller.statusText)")
        controller.previousFlowStep(nil)
        #expect(front(controller) == "app.py")
        #expect(caret(controller) == TextPosition(line: 7, column: 11))
        controller.previousFlowStep(nil)
        controller.previousFlowStep(nil)
        #expect(controller.statusText.hasPrefix("The path starts here   "), "\(controller.statusText)")
    }

    @Test("In the list the arrows move, a step that is come to is shown, Return on a path opens it and on a step goes there")
    func keys() throws {
        let (controller, _) = try window()
        try find(controller)
        let list = controller.flowPanel.list
        list.move(by: 1)
        #expect(list.flows.selected == .step(path: 0, step: 0))
        #expect(front(controller) == "app.py")
        #expect(caret(controller) == TextPosition(line: 11, column: 16), "the source of the first path")
        #expect(controller.window?.firstResponder === list)
        // Return on a step gives the editor the keyboard, there.
        list.activateSelected()
        #expect(controller.window?.firstResponder === controller.editor)
        #expect(caret(controller) == TextPosition(line: 11, column: 16))
        // Return on a path opens it, and again closes it.
        controller.window?.makeFirstResponder(list)
        list.select(3)
        list.activateSelected()
        #expect(list.flows.open == 1)
        #expect(list.flows.selected == .path(1))
        list.activateSelected()
        #expect(list.flows.open == nil)
        // A click on a row selects it; on a step, shows it.
        list.activateSelected()
        list.click(at: CGPoint(x: 40, y: list.lineFrame(4).midY))
        #expect(list.flows.selected == .step(path: 1, step: 2))
        #expect(front(controller) == "db.py")
    }

    @Test("The lines of the open path's steps are marked in the margin of the files they are in")
    func marks() throws {
        let (controller, _) = try window()
        try find(controller)
        let list = controller.flowPanel.list
        controller.openFile("app.py")
        #expect(controller.editor.flowMarks == [11: .source], "the first path is open: its source and its sink are on one line, and the source is said")
        list.select(3)
        list.toggleSelected()
        #expect(controller.editor.flowMarks == [6: .source, 7: .hop])
        controller.openFile("store/db.py")
        #expect(controller.editor.flowMarks == [1: .sink])
        // No path open, nothing marked.
        list.toggleSelected()
        #expect(controller.editor.flowMarks.isEmpty)
        controller.openFile("app.py")
        #expect(controller.editor.flowMarks.isEmpty)
    }

    @Test("A step's line has a dot in the margin, in the color of what the step is")
    func drawnMarks() throws {
        let (controller, _) = try window()
        try find(controller)
        var theme = EditorTheme.standard
        theme.background = .black
        theme.text = .clear
        theme.currentLine = .clear
        theme.syntax = Array(repeating: NSColor.clear, count: SyntaxRole.allCases.count)
        theme.bracketMark = .clear
        theme.changeMarks = [.clear, .clear, .clear]
        // A sink pure red, a source pure blue, a hop (the caret's
        // color) pure green.
        theme.problemMarks = [
            NSColor(srgbRed: 1, green: 0, blue: 0, alpha: 1), NSColor(srgbRed: 0, green: 0, blue: 1, alpha: 1),
            NSColor.clear, NSColor.clear,
        ]
        theme.caret = NSColor(srgbRed: 0, green: 1, blue: 0, alpha: 1)
        controller.theme = theme
        let list = controller.flowPanel.list
        list.select(3)
        list.toggleSelected()

        /// What color the middle of line `row`'s mark is drawn in:
        /// which of red, green, and blue it plainly is, if any.
        func mark(_ row: Int) throws -> String {
            let view = controller.editor
            let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
            view.cacheDisplay(in: view.bounds, to: bitmap)
            let scale = CGFloat(bitmap.pixelsWide) / bitmap.size.width
            let frame = view.flowMarkFrame(top: view.textOrigin.y + CGFloat(row) * view.lineHeight)
            guard let color = bitmap.colorAt(x: Int(frame.midX * scale), y: Int(frame.midY * scale))?.usingColorSpace(.sRGB) else {
                return "nothing"
            }
            let (r, g, b) = (color.redComponent, color.greenComponent, color.blueComponent)
            // Plainly one color: a pure color drawn and read back is
            // not quite pure.
            if r > 0.3, r > g * 1.5, r > b * 1.5 { return "red" }
            if g > 0.3, g > r * 1.5, g > b * 1.5 { return "green" }
            if b > 0.3, b > r * 1.5, b > g * 1.5 { return "blue" }
            return "none (\(r), \(g), \(b))"
        }
        controller.openFile("app.py")
        // Away from the lines looked at: the caret is green too.
        controller.goTo(TextPosition(line: 0, column: 0))
        #expect(try mark(6) == "blue", "the source")
        #expect(try mark(7) == "green", "the call")
        #expect(try mark(5).hasPrefix("none"))
        #expect(try mark(8).hasPrefix("none"))
        controller.openFile("store/db.py")
        controller.goTo(TextPosition(line: 0, column: 0))
        #expect(try mark(1) == "red", "the sink")
        #expect(try mark(0).hasPrefix("none"))
    }

    // MARK: Writing out, marking

    @Test("Write Out as a Report and as SARIF open what was found as a document, to be saved wherever it is wanted")
    func export() throws {
        let (controller, _) = try window()
        try find(controller)
        let before = controller.tabs.count
        controller.exportFlowsAsReport(nil)
        #expect(controller.tabs.count == before + 1)
        let report = try controller.editorDocument.text(in: TextRange(start: 0, end: 100_000))
        #expect(report.hasPrefix("# Flow: 2 paths from sources to sinks\n"), "\(report.prefix(60))")
        #expect(try controller.editorDocument.info().language == "markdown")
        #expect(try controller.editorDocument.info().path == nil, "it is in no file yet")
        controller.exportFlowsAsSARIF(nil)
        #expect(controller.tabs.count == before + 2)
        let sarif = try controller.editorDocument.text(in: TextRange(start: 0, end: 1_000_000))
        let log = try #require(try JSONSerialization.jsonObject(with: Data(sarif.utf8)) as? [String: Any])
        #expect(log["version"] as? String == "2.1.0")
        #expect(try controller.editorDocument.info().language == "json")
    }

    @Test("Mark as a Source and Mark as a Sink mark the name at the caret in the folder's own rules, and look again")
    func marking() throws {
        let (controller, folder) = try window(["app.py": "def handle(message):\n    audit(read_queue())\n"])
        try find(controller)
        #expect(controller.flowPanel.list.flows.paths.isEmpty)
        controller.openFile("app.py")
        controller.goTo(TextPosition(line: 1, column: 6))
        controller.markAsFlowSink(nil)
        #expect(controller.statusText.hasPrefix("Marked audit as a sink   "), "\(controller.statusText)")
        controller.goTo(TextPosition(line: 1, column: 12))
        controller.markAsFlowSource(nil)
        #expect(controller.statusText.hasPrefix("Marked read_queue as a source   "), "\(controller.statusText)")
        #expect(folder.read(".drift/flow.toml").contains("read_queue"))
        // Having looked before, it looks again by itself.
        try controller.finishLookingForFlows()
        #expect(controller.flowPanel.list.flows.paths.map(\.title) == ["read_queue (marked) to audit (marked)"])
        // Marked already, it says so and writes nothing.
        let written = folder.read(".drift/flow.toml")
        controller.markAsFlowSource(nil)
        #expect(controller.statusText.hasPrefix("read_queue is marked as a source already   "), "\(controller.statusText)")
        #expect(folder.read(".drift/flow.toml") == written)
        // With no name at the caret there is nothing to mark.
        controller.goTo(TextPosition(line: 1, column: 0))
        controller.markAsFlowSink(nil)
        #expect(controller.statusText.hasPrefix("No name at the caret   "), "\(controller.statusText)")
    }

    @Test("What Flow Looks For lists the rules in force, each with its language and its kind")
    func catalog() throws {
        let (controller, _) = try window()
        controller.showFlowCatalog(nil)
        #expect(controller.isShowingPalette)
        controller.dismissPalette()
        let rules = controller.flowCatalogItems()
        let flask = try #require(rules.first { $0.title == "Flask request data" })
        #expect(flask.detail == "python   source   request   flask")
        let sql = rules.filter { $0.title == "SQL execution" }
        #expect(sql.map(\.detail) == [
            "bash   sink   sql", "go   sink   sql", "javascript   sink   sql", "python   sink   sql",
            "rust   sink   sql", "tsx   sink   sql", "typescript   sink   sql",
        ])
    }

    // MARK: The graph

    @Test("Show Flow Graph draws what was found: a box for each function, and choosing one goes to it")
    func graph() throws {
        let (controller, _) = try window()
        try find(controller)
        controller.showFlowGraph(nil)
        let canvas = try #require(controller.flowCanvas)
        #expect(canvas.window?.isVisible == true)
        #expect(canvas.graph.nodes.map(\.title) == ["ping", "search", "run_query"])
        #expect(canvas.graph.edges.count == 1)
        // Sources at the top, what they reach under them.
        let frames = canvas.graph.nodes.indices.map(canvas.nodeFrame)
        #expect(frames[0].minY == frames[1].minY, "two sources, side by side")
        #expect(frames[0].maxX < frames[1].minX)
        #expect(frames[2].minY > frames[1].maxY, "what search calls is under it")
        #expect(frames.allSatisfy { canvas.bounds.contains($0) }, "the canvas is as large as what it draws")
        // Choosing a box goes to its function.
        canvas.click(at: CGPoint(x: frames[2].midX, y: frames[2].midY))
        #expect(front(controller) == "db.py")
        #expect(caret(controller) == TextPosition(line: 0, column: 4))
        // Looked again, the graph is of what is found now.
        controller.openFile("app.py")
        controller.editor.selectAll(nil)
        controller.editor.insertText("x = 1\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        try find(controller)
        #expect(canvas.graph.nodes.isEmpty)
        controller.closeFlowGraph()
        #expect(controller.flowCanvas == nil)
    }

    // MARK: What is on, and when

    @Test("Commands are on only when there is something for them to act on")
    func validation() throws {
        let walking = [#selector(EditorWindowController.nextFlowStep(_:)), #selector(EditorWindowController.previousFlowStep(_:))]
        let ofWhatWasFound = [
            #selector(EditorWindowController.exportFlowsAsReport(_:)), #selector(EditorWindowController.exportFlowsAsSARIF(_:)),
            #selector(EditorWindowController.showFlowGraph(_:)),
        ]
        let ofAFolder = [
            #selector(EditorWindowController.findFlows(_:)), #selector(EditorWindowController.showFlows(_:)),
            #selector(EditorWindowController.showFlowCatalog(_:)), #selector(EditorWindowController.markAsFlowSource(_:)),
            #selector(EditorWindowController.markAsFlowSink(_:)),
        ]
        let (controller, _) = try window()
        for action in ofAFolder { #expect(isOn(controller, action), "\(action)") }
        for action in walking + ofWhatWasFound { #expect(!isOn(controller, action), "nothing has been looked for: \(action)") }
        #expect(!isOn(controller, #selector(EditorWindowController.stopLookingForFlows(_:))))
        try find(controller)
        for action in walking + ofWhatWasFound { #expect(isOn(controller, action), "\(action)") }
        #expect(!isOn(controller, #selector(EditorWindowController.stopLookingForFlows(_:))), "it is done")

        // With nothing found there is nothing to walk; what was found,
        // which is nothing, can still be written out.
        let (empty, _) = try window(["a.py": "x = 1\n"])
        try find(empty)
        for action in walking { #expect(!isOn(empty, action), "\(action)") }
        #expect(isOn(empty, #selector(EditorWindowController.exportFlowsAsReport(_:))))
        #expect(!isOn(empty, #selector(EditorWindowController.showFlowGraph(_:))), "there is nothing to draw")

        // A window on no folder has nothing to look through.
        _ = NSApplication.shared
        let alone = EditorWindowController(
            document: try EditorDocument.untitled(in: try EngineSession()), contentSize: NSSize(width: 800, height: 500)
        )
        for action in ofAFolder + walking + ofWhatWasFound { #expect(!isOn(alone, action), "\(action)") }
        alone.findFlows(nil)
        #expect(alone.flowFound == nil)
    }

    @Test("Show Flows shows what was found without looking again, and looks if nothing has been looked for")
    func showing() throws {
        let (controller, _) = try window()
        controller.showFlows(nil)
        try controller.finishLookingForFlows()
        #expect(controller.flowPanel.list.flows.paths.count == 2, "nothing had been looked for: it looked")
        let looks = controller.flowLooks
        controller.toggleSidebar(nil)
        controller.showFlows(nil)
        #expect(controller.sideMode == .flows)
        #expect(!controller.flowPanel.isHidden)
        #expect(controller.flowLooks == looks, "it did not look again")
        controller.findFlows(nil)
        #expect(controller.flowLooks == looks + 1)
        try controller.finishLookingForFlows()
    }

    // MARK: Looking again when the folder changes

    private static let harmless = "def run_query(q):\n    return q\n"

    /// The titles of the paths that are listed.
    private func listed(_ controller: EditorWindowController) -> [String] {
        controller.flowPanel.list.flows.paths.map(\.title)
    }

    /// A moment well past when a look that is owed is due.
    private var later: Date { Date().addingTimeInterval(60) }

    @Test("When a file under the folder changes, what is listed is made again, once, a moment later")
    func changed() throws {
        let (controller, folder) = try window()
        try find(controller)
        #expect(listed(controller) == ["Flask request data to Code evaluation", "Flask request data to SQL execution"])
        let looks = controller.flowLooks

        // The query is taken out of the file, and the folder says it
        // has changed, as it does several times for one save.
        try folder.write("store/db.py", Self.harmless)
        for _ in 0 ..< 3 { controller.reloadFolder() }
        #expect(controller.flowLooks == looks, "not at once")
        #expect(controller.flowRefresh.isWaiting)
        controller.refreshFlowsIfDue(at: Date().addingTimeInterval(-60))
        #expect(controller.flowLooks == looks, "and not before it is due")

        controller.refreshFlowsIfDue(at: later)
        #expect(controller.flowLooks == looks + 1, "one look for all of it")
        try controller.finishLookingForFlows()
        #expect(listed(controller) == ["Flask request data to Code evaluation"], "as the folder is now")
        #expect(controller.flowPanel.summaryLabel.stringValue == "1 path, in 2 files")
        #expect(controller.notice == "1 flow found", "the count changed, and is said")
        #expect(!controller.flowRefresh.isWaiting)
        controller.refreshFlowsIfDue(at: later)
        #expect(controller.flowLooks == looks + 1, "nothing more is owed")
    }

    @Test("Saving a file of the folder makes what is listed again, as the file is now")
    func saved() throws {
        let (controller, folder) = try window()
        try find(controller)
        let looks = controller.flowLooks
        controller.openFile("store/db.py")
        controller.editor.selectAll(nil)
        controller.editor.insertText(Self.harmless, replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(!controller.flowRefresh.isWaiting, "typing is not a change to the folder")
        #expect(controller.save())
        #expect(folder.read("store/db.py") == Self.harmless)
        #expect(controller.flowRefresh.isWaiting)
        controller.refreshFlowsIfDue(at: later)
        #expect(controller.flowLooks == looks + 1)
        try controller.finishLookingForFlows()
        #expect(listed(controller) == ["Flask request data to Code evaluation"])
    }

    @Test("The path that is open stays open when the list is made again, and nothing is said if the count is the same")
    func keptOpen() throws {
        let (controller, folder) = try window()
        try find(controller)
        controller.flowPanel.list.flows.select(controller.flowPanel.list.flows.rows.count - 1)
        controller.flowPanel.list.flows.toggle()
        let open = try #require(controller.flowPanel.list.flows.open)
        #expect(listed(controller)[open] == "Flask request data to SQL execution")
        controller.say("Something else")

        let looks = controller.flowLooks
        try folder.write("app.py", Self.app + "\n\n# Nothing that changes what is called.\n")
        controller.reloadFolder()
        controller.refreshFlowsIfDue(at: later)
        #expect(controller.flowLooks == looks + 1)
        try controller.finishLookingForFlows()
        #expect(controller.flowPanel.summaryLabel.stringValue == "2 paths, in 2 files")
        let now = try #require(controller.flowPanel.list.flows.open)
        #expect(listed(controller)[now] == "Flask request data to SQL execution")
        #expect(controller.notice == "Something else", "what is listed is what was: nothing to say")
    }

    @Test("A folder in which nothing has been looked for is not looked through because it changed")
    func notAsked() throws {
        let (controller, folder) = try window()
        try folder.write("store/db.py", Self.harmless)
        controller.reloadFolder()
        controller.openFile("store/db.py")
        #expect(controller.save())
        #expect(!controller.flowRefresh.isWaiting)
        controller.refreshFlowsIfDue(at: later)
        #expect(controller.flowLooks == 0)
        #expect(controller.flowLook == nil)
        // Nor one whose look was called off.
        controller.findFlows(nil)
        controller.stopLookingForFlows(nil)
        controller.reloadFolder()
        #expect(!controller.flowRefresh.isWaiting)
    }

    @Test("What changes while a look is under way is looked for when that look is over, and a look by hand owes nothing")
    func whileLooking() throws {
        let (controller, folder) = try window()
        try find(controller)
        let looks = controller.flowLooks
        // A look by hand, with a change that came before it: the look
        // is of the folder as it is, and nothing is owed.
        try folder.write("store/db.py", Self.harmless)
        controller.reloadFolder()
        #expect(controller.flowRefresh.isWaiting)
        controller.findFlows(nil)
        #expect(!controller.flowRefresh.isWaiting)
        #expect(controller.flowLooks == looks + 1)
        // A change while it looks: not looked for until it is over.
        try folder.write("store/db.py", Self.db)
        controller.reloadFolder()
        if controller.isLookingForFlows {
            controller.refreshFlowsIfDue(at: later)
            #expect(controller.flowLooks == looks + 1, "one look at a time")
            #expect(controller.flowRefresh.isWaiting)
        }
        try controller.finishLookingForFlows()
        controller.refreshFlowsIfDue(at: later)
        #expect(controller.flowLooks == looks + 2)
        try controller.finishLookingForFlows()
        #expect(listed(controller).count == 2, "the query is back")
    }

    @Test("Left to itself, the list is made again a moment after the folder changes")
    func byItself() throws {
        let (controller, folder) = try window()
        try find(controller)
        let looks = controller.flowLooks
        controller.flowRefresh.quiet = 0.05
        try folder.write("store/db.py", Self.harmless)
        controller.reloadFolder()
        // No one asks: the window's own clock does. Long enough for a
        // busy machine, and no longer than it takes.
        let deadline = Date().addingTimeInterval(30)
        while listed(controller).count != 1, Date() < deadline {
            RunLoop.current.run(until: Date().addingTimeInterval(0.02))
        }
        #expect(listed(controller) == ["Flask request data to Code evaluation"])
        #expect(controller.flowLooks > looks)
    }

    @Test("A window that closes calls its look off")
    func closing() throws {
        let (controller, _) = try window()
        try find(controller)
        controller.showFlowGraph(nil)
        let graph = try #require(controller.flowCanvas?.window)
        #expect(graph.isVisible)
        controller.findFlows(nil)
        let look = try #require(controller.flowLook)
        controller.window?.close()
        #expect(throws: EngineError.self) { try look.poll() }
        #expect(controller.flowCanvas == nil)
        #expect(!graph.isVisible, "its graph goes with it")
    }
}
