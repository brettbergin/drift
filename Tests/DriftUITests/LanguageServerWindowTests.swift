import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// A folder served by the scripted language server (`drift-fake-lsp`,
/// which `make engine` builds): its files, a pack that names the server
/// for `.demo` files, and the server's script. Gone when this is.
final class ServedFolder {
    static let repository = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    static let fake = repository.appendingPathComponent("engine/target/debug/drift-fake-lsp").path

    let top: URL

    /// The grammars `make grammars` built, which a test that wants a
    /// real language's colors uses.
    static let grammars = repository.appendingPathComponent("build/grammars")

    /// Whether the session knows real languages besides the scripted
    /// one: their grammars are the built ones.
    private let hasLanguages: Bool

    /// A folder of `files`, served as `script` (JSON) says. `command`,
    /// if given, is what the pack says starts the server, in place of
    /// the scripted one. `languages` are the repository's packs the
    /// session is to know as well, with their built grammars.
    init(script: String, files: [String: String], command: [String]? = nil, languages: [String] = []) throws {
        hasLanguages = !languages.isEmpty
        let made = FileManager.default.temporaryDirectory.appendingPathComponent("drift-ui-served-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: made.appendingPathComponent("proj"), withIntermediateDirectories: true)
        guard let real = realpath(made.path, nil) else { throw CocoaError(.fileNoSuchFile) }
        defer { free(real) }
        top = URL(fileURLWithPath: String(cString: real))
        for (path, text) in files {
            let file = top.appendingPathComponent("proj").appendingPathComponent(path)
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data(text.utf8).write(to: file)
        }
        var object = try #require(try JSONSerialization.jsonObject(with: Data(script.utf8)) as? [String: Any])
        object["log"] = top.appendingPathComponent("log.jsonl").path
        try JSONSerialization.data(withJSONObject: object).write(to: top.appendingPathComponent("script.json"))
        let words = command ?? [Self.fake, top.appendingPathComponent("script.json").path]
        let list = words.map { "\"\($0)\"" }.joined(separator: ", ")
        let pack = top.appendingPathComponent("packs/demo")
        try FileManager.default.createDirectory(at: pack, withIntermediateDirectories: true)
        let toml = """
        name = "demo"
        title = "Demo"

        [detect]
        extensions = ["demo"]

        [[lsp.servers]]
        name = "fake"
        command = [\(list)]
        install = "brew install fake-server"

        """
        try Data(toml.utf8).write(to: pack.appendingPathComponent("language.toml"))
        for language in languages {
            try FileManager.default.copyItem(
                at: Self.repository.appendingPathComponent("packs/\(language)"),
                to: top.appendingPathComponent("packs/\(language)")
            )
        }
    }

    /// Where the session is told the grammars are.
    var grammars: URL { hasLanguages ? Self.grammars : top.appendingPathComponent("grammars") }

    var root: String { top.appendingPathComponent("proj").path }

    func path(_ file: String) -> String { root + "/" + file }

    /// What the server has been sent, a message each, once one of them
    /// is of `method` (or two seconds have gone).
    func sent(until method: String) -> [[String: Any]] {
        let deadline = Date().addingTimeInterval(2)
        while true {
            let text = (try? String(contentsOf: top.appendingPathComponent("log.jsonl"), encoding: .utf8)) ?? ""
            let messages = text.split(separator: "\n").compactMap {
                try? JSONSerialization.jsonObject(with: Data($0.utf8)) as? [String: Any]
            }
            if messages.contains(where: { $0["method"] as? String == method }) || Date() > deadline {
                return messages
            }
            usleep(5000)
        }
    }

    /// A window on the folder, in a session that knows the pack.
    /// Nothing in it may put up a real alert.
    @MainActor
    func window() throws -> EditorWindowController {
        _ = NSApplication.shared
        let session = try EngineSession()
        _ = try session.configureSyntax(packs: top.appendingPathComponent("packs"), grammars: grammars)
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: 1000, height: 500)
        )
        controller.grid.animation = .off
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        controller.tell = { message, detail in
            Issue.record("was told \"\(message)\" (\(detail)), which no test said to expect")
        }
        let workspace = try Workspace.open(path: root, in: session)
        try workspace.finishIndexing()
        controller.openFolder(workspace)
        controller.window?.layoutIfNeeded()
        return controller
    }

    deinit {
        try? FileManager.default.removeItem(at: top)
    }
}

/// Language servers in a window: which files are shown to one, and what
/// a server finds wrong, counted, drawn, listed, and stepped through.
///
/// These need the scripted server built: `make engine`.
@MainActor
@Suite("Language servers in a window")
struct LanguageServerWindowTests {
    private let text = "let total = 1\nprint(totl)\nvalue = total\n"

    private func range(_ line: Int, _ column: Int, _ endLine: Int, _ endColumn: Int) -> String {
        "{\"start\": {\"line\": \(line), \"character\": \(column)}, \"end\": {\"line\": \(endLine), \"character\": \(endColumn)}}"
    }

    /// A script whose server says, of each file as it is opened, that
    /// `diagnostics` is what is wrong with it.
    private func finding(_ diagnostics: String) -> String {
        """
        {"after": {"textDocument/didOpen": [{"notify": "textDocument/publishDiagnostics",
            "params": {"uri": "$uri", "diagnostics": [\(diagnostics)]}}]}}
        """
    }

    private var twoProblems: String {
        """
        {"range": \(range(1, 6, 1, 10)), "severity": 1, "message": "undefined name", "source": "demo", "code": "E1"},
        {"range": \(range(0, 0, 0, 3)), "severity": 2, "message": "prefer const"}
        """
    }

    /// Takes in what the servers have said, until `done` says so of it.
    private func hear(_ controller: EditorWindowController, until done: ([LanguageServers.Event]) -> Bool) throws {
        #expect(try controller.servers.waitForEvents(timeout: 10, until: done), "what was waited for never came")
    }

    private func heardDiagnostics(_ events: [LanguageServers.Event]) -> Bool {
        events.contains { if case .diagnostics = $0 { true } else { false } }
    }

    // MARK: Which files are shown to a server

    @Test("A file opened in a window on a folder is shown to its language's server")
    func attaching() throws {
        let folder = try ServedFolder(script: "{}", files: ["a.demo": text, "b.demo": "b\n"])
        let controller = try folder.window()
        controller.openFile("a.demo")
        #expect(controller.servers.isServing(controller.editorDocument))
        controller.openFile("b.demo")
        #expect(controller.servers.isServing(controller.editorDocument))
        // Once the server has answered its introduction (which a window
        // hears on a timer, and a test by asking), it is shown both.
        try hear(controller) { events in
            events.contains { if case .server(_, _, .running, _) = $0 { true } else { false } }
        }
        let opened = folder.sent(until: "textDocument/didOpen").filter { $0["method"] as? String == "textDocument/didOpen" }
        #expect(!opened.isEmpty)
        #expect(try controller.servers.status().servers.count == 1, "one server for the folder")
    }

    /// A window on no folder, made for the file at `file` as the app
    /// makes one for a file opened on its own, in a session that knows
    /// the pack.
    private func windowOnItsOwn(_ file: String, in folder: ServedFolder) throws -> EditorWindowController {
        _ = NSApplication.shared
        let session = try EngineSession()
        _ = try session.configureSyntax(
            packs: folder.top.appendingPathComponent("packs"), grammars: folder.top.appendingPathComponent("grammars")
        )
        let document = try EditorDocument.open(path: folder.path(file), in: session)
        let controller = EditorWindowController(document: document, contentSize: NSSize(width: 800, height: 400))
        controller.tell = { message, detail in
            Issue.record("was told \"\(message)\" (\(detail)), which no test said to expect")
        }
        // What the app does with a window it has made.
        controller.attachToServers()
        return controller
    }

    @Test("A file opened on its own is shown to a server for the project it is in")
    func attachingOnItsOwn() throws {
        let folder = try ServedFolder(
            script: "{}", files: ["pkg/Cargo.toml": "", "pkg/src/a.demo": text, "loose/b.demo": "b\n"]
        )
        let controller = try windowOnItsOwn("pkg/src/a.demo", in: folder)
        #expect(controller.workspace == nil)
        #expect(controller.servers.isServing(controller.editorDocument))
        #expect(try controller.servers.status().servers.map(\.root) == [folder.path("pkg")], "rooted at its project")
        // One in no project is served from its own folder.
        let loose = try windowOnItsOwn("loose/b.demo", in: folder)
        #expect(loose.servers.isServing(loose.editorDocument))
        #expect(try loose.servers.status().servers.map(\.root) == [folder.path("loose")])
    }

    @Test("A Quick Edit window's file is shown to a server too")
    func attachingInQuickEdit() throws {
        let folder = try ServedFolder(script: "{}", files: ["pkg/Cargo.toml": "", "pkg/a.demo": text])
        let controller = try windowOnItsOwn("pkg/a.demo", in: folder)
        controller.beQuickEdit()
        #expect(controller.isQuickEdit)
        #expect(controller.servers.isServing(controller.editorDocument))
        // A file opened into it afterwards is too.
        try Data("c\n".utf8).write(to: URL(fileURLWithPath: folder.path("pkg/c.demo")))
        let other = try EditorDocument.open(path: folder.path("pkg/c.demo"), in: controller.editorDocument.session)
        controller.open(other)
        #expect(controller.servers.isServing(other))
        #expect(try controller.servers.status().servers.count == 1, "the same project, the same server")
    }

    @Test("A file that was open before the window was put on its folder is still served once it is")
    func attachingLater() throws {
        let folder = try ServedFolder(script: "{}", files: ["a.demo": text])
        let controller = try windowOnItsOwn("a.demo", in: folder)
        let document = controller.editorDocument
        #expect(controller.servers.isServing(document), "a file on its own is served from its own folder")
        let session = document.session
        let workspace = try Workspace.open(path: folder.root, in: session)
        try workspace.finishIndexing()
        controller.openFolder(workspace)
        #expect(controller.servers.isServing(document))
        #expect(try controller.servers.status().servers.count == 1)
    }

    @Test("A file outside the window's folder, or in no language a server serves, is shown to none")
    func notAttaching() throws {
        let folder = try ServedFolder(script: "{}", files: ["notes.txt": "plain\n"])
        let outside = try ServedFolder(script: "{}", files: ["other.demo": text])
        let controller = try folder.window()
        controller.openFile("notes.txt")
        #expect(!controller.servers.isServing(controller.editorDocument))
        let elsewhere = try EditorDocument.open(path: outside.path("other.demo"), in: controller.editorDocument.session)
        controller.open(elsewhere)
        #expect(!controller.servers.isServing(elsewhere))
        #expect(!controller.servers.hasServers)
    }

    @Test("A window told not to use language servers shows its files to none, until it is told it may")
    func turnedOff() throws {
        let folder = try ServedFolder(script: "{}", files: ["a.demo": text])
        let controller = try folder.window()
        controller.usesLanguageServers = false
        controller.openFile("a.demo")
        #expect(!controller.servers.isServing(controller.editorDocument))
        #expect(!controller.servers.hasServers)
        controller.usesLanguageServers = true
        controller.attachToServers()
        #expect(controller.servers.isServing(controller.editorDocument))
    }

    @Test("A server that is not installed is said once, with how to get it")
    func missingServer() throws {
        let folder = try ServedFolder(
            script: "{}", files: ["a.demo": text, "b.demo": "b\n"], command: ["drift-no-such-server"]
        )
        let controller = try folder.window()
        controller.openFile("a.demo")
        #expect(
            controller.statusText.hasPrefix("fake is not installed. To get it: brew install fake-server   "),
            "\(controller.statusText)"
        )
        controller.openFile("b.demo")
        #expect(!controller.statusText.contains("not installed"), "said once: \(controller.statusText)")
        // Asked to look again, the window says it again if it is still
        // not there: it may have been installed since.
        controller.attachToServers()
        #expect(controller.statusText.hasPrefix("fake is not installed. To get it: "), "\(controller.statusText)")
    }

    // MARK: What is wrong

    @Test("What a server finds wrong with the file in front is counted in the status line")
    func counting() throws {
        let folder = try ServedFolder(script: finding(twoProblems), files: ["a.demo": text, "b.demo": "b\n"])
        let controller = try folder.window()
        controller.openFile("a.demo")
        #expect(!controller.statusText.contains("error"))
        try hear(controller, until: heardDiagnostics)
        #expect(controller.statusText.hasPrefix("1 error, 1 warning   Ln 1, Col 1"), "\(controller.statusText)")
        // Another document has its own count.
        controller.newTab(nil)
        #expect(!controller.statusText.contains("error"), "\(controller.statusText)")
    }

    @Test("How much is wrong reads as a person would say it")
    func wording() {
        typealias Count = LanguageServers.ProblemCount
        #expect(EditorWindowController.problemsText(Count(errors: 0, warnings: 0)) == nil)
        #expect(EditorWindowController.problemsText(Count(errors: 1, warnings: 0)) == "1 error")
        #expect(EditorWindowController.problemsText(Count(errors: 3, warnings: 0)) == "3 errors")
        #expect(EditorWindowController.problemsText(Count(errors: 0, warnings: 1)) == "1 warning")
        #expect(EditorWindowController.problemsText(Count(errors: 2, warnings: 5)) == "2 errors, 5 warnings")
    }

    /// How many pixels of `area` are plainly red, and how many plainly
    /// green.
    private func tally(_ image: NSBitmapImageRep, in area: NSRect) -> (red: Int, green: Int) {
        var (red, green) = (0, 0)
        let scale = CGFloat(image.pixelsWide) / image.size.width
        for y in Int(area.minY * scale)..<Int(area.maxY * scale) {
            for x in Int(area.minX * scale)..<Int(area.maxX * scale) {
                guard let color = image.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { continue }
                let (r, g, b) = (color.redComponent, color.greenComponent, color.blueComponent)
                if r > 0.6, r > g + 0.3, r > b + 0.3 { red += 1 }
                if g > 0.6, g > r + 0.3, g > b + 0.3 { green += 1 }
            }
        }
        return (red, green)
    }

    @Test("What is wrong is drawn under its text, in a color for how bad it is")
    func drawing() throws {
        let folder = try ServedFolder(script: finding(twoProblems), files: ["a.demo": text])
        let controller = try folder.window()
        var theme = EditorTheme.standard
        theme.font = .monospacedSystemFont(ofSize: 14, weight: .regular)
        theme.background = .black
        theme.text = .white
        theme.currentLine = .clear
        theme.caret = .clear
        theme.syntax = Array(repeating: NSColor.white, count: SyntaxRole.allCases.count)
        theme.bracketMark = .clear
        // An error pure red, a warning pure green.
        theme.problemMarks = [
            NSColor(srgbRed: 1, green: 0, blue: 0, alpha: 1), NSColor(srgbRed: 0, green: 1, blue: 0, alpha: 1),
            .clear, .clear,
        ]
        controller.theme = theme
        controller.openFile("a.demo")
        try hear(controller, until: heardDiagnostics)
        let view = controller.editor
        let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        view.cacheDisplay(in: view.bounds, to: bitmap)
        func area(row: Int, columns: Range<Int>) -> NSRect {
            NSRect(
                x: view.textOrigin.x + CGFloat(columns.lowerBound) * view.characterWidth,
                y: view.textOrigin.y + CGFloat(row) * view.lineHeight,
                width: CGFloat(columns.count) * view.characterWidth, height: view.lineHeight
            )
        }
        // The error, under `totl` on the second line.
        let error = tally(bitmap, in: area(row: 1, columns: 6..<10))
        #expect(error.red > 8 && error.green == 0, "\(error)")
        // The warning, under `let` on the first.
        let warning = tally(bitmap, in: area(row: 0, columns: 0..<3))
        #expect(warning.green > 6 && warning.red == 0, "\(warning)")
        // Nothing under what is not wrong, and the text is not painted
        // over: a mark is a line under it, not a box behind it.
        #expect(tally(bitmap, in: area(row: 1, columns: 0..<5)) == (0, 0))
        #expect(tally(bitmap, in: area(row: 2, columns: 0..<13)) == (0, 0))
        let cell = area(row: 1, columns: 6..<10)
        #expect(error.red < Int(cell.width * cell.height) / 2, "a line, not a fill: \(error.red)")
    }

    /// How tall, in points, the rows of `area` that have any of a color
    /// in them are together, and how much of its width has any: `red`
    /// for red, else green.
    private func extent(of red: Bool, in image: NSBitmapImageRep, _ area: NSRect) -> (height: CGFloat, across: CGFloat) {
        let scale = CGFloat(image.pixelsWide) / image.size.width
        var rows = Set<Int>()
        var columns = Set<Int>()
        let xs = Int(area.minX * scale)..<Int(area.maxX * scale)
        for y in Int(area.minY * scale)..<Int(area.maxY * scale) {
            for x in xs {
                guard let color = image.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { continue }
                let (r, g, b) = (color.redComponent, color.greenComponent, color.blueComponent)
                let (has, others) = red ? (r, max(g, b)) : (g, max(r, b))
                // By how the colors stand to each other, not by how
                // much of one there is: the screen's colors are not
                // quite the ones asked for, and an edge is fainter.
                if has > 0.3, has > others * 1.5 {
                    rows.insert(y)
                    columns.insert(x)
                }
            }
        }
        guard let top = rows.min(), let bottom = rows.max() else { return (0, 0) }
        return (CGFloat(bottom - top + 1) / scale, CGFloat(columns.count) / CGFloat(xs.count))
    }

    @Test("An error is a wavy line under its text, and something to know is a line of dots")
    func shapes() throws {
        let problems = """
        {"range": \(range(1, 0, 1, 11)), "severity": 1, "message": "undefined name"},
        {"range": \(range(2, 0, 2, 13)), "severity": 3, "message": "could be shorter"}
        """
        let folder = try ServedFolder(script: finding(problems), files: ["a.demo": text])
        let controller = try folder.window()
        var theme = EditorTheme.standard
        theme.background = .black
        theme.text = .clear
        theme.currentLine = .clear
        theme.caret = .clear
        theme.syntax = Array(repeating: NSColor.clear, count: SyntaxRole.allCases.count)
        theme.bracketMark = .clear
        // An error pure red, something to know pure green.
        theme.problemMarks = [
            NSColor(srgbRed: 1, green: 0, blue: 0, alpha: 1), .clear,
            NSColor(srgbRed: 0, green: 1, blue: 0, alpha: 1), .clear,
        ]
        controller.theme = theme
        controller.openFile("a.demo")
        try hear(controller, until: heardDiagnostics)
        let view = controller.editor
        let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        view.cacheDisplay(in: view.bounds, to: bitmap)
        func area(row: Int, columns: Range<Int>) -> NSRect {
            NSRect(
                x: view.textOrigin.x + CGFloat(columns.lowerBound) * view.characterWidth,
                y: view.textOrigin.y + CGFloat(row) * view.lineHeight,
                width: CGFloat(columns.count) * view.characterWidth, height: view.lineHeight
            )
        }
        // Up and down, and unbroken from one end to the other.
        let wavy = extent(of: true, in: bitmap, area(row: 1, columns: 0..<11))
        #expect(wavy.height >= 2.5, "\(wavy)")
        #expect(wavy.across > 0.9, "\(wavy)")
        // Flat, with gaps.
        let dotted = extent(of: false, in: bitmap, area(row: 2, columns: 0..<13))
        #expect(dotted.height > 0 && dotted.height <= 2, "\(dotted)")
        #expect(dotted.across > 0.2 && dotted.across < 0.85, "\(dotted)")
    }

    // MARK: Going through what is wrong

    @Test("Next Problem and Previous Problem go through them in order, round the ends, and say each")
    func stepping() throws {
        let folder = try ServedFolder(script: finding(twoProblems), files: ["a.demo": text])
        let controller = try folder.window()
        controller.openFile("a.demo")
        try hear(controller, until: heardDiagnostics)
        controller.goTo(TextPosition(line: 0, column: 1))
        controller.goToNextProblem(nil)
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 1, column: 6))
        #expect(controller.statusText.hasPrefix("error: undefined name (demo E1)   "), "\(controller.statusText)")
        controller.goToNextProblem(nil)
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 0, column: 0), "round to the first")
        #expect(controller.statusText.hasPrefix("warning: prefer const   "), "\(controller.statusText)")
        controller.goToPreviousProblem(nil)
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 1, column: 6), "and back round")
        controller.goToPreviousProblem(nil)
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 0, column: 0))
    }

    @Test("With nothing wrong there is nowhere to go, and the commands are off")
    func nothingWrong() throws {
        let folder = try ServedFolder(script: "{}", files: ["a.demo": text])
        let controller = try folder.window()
        controller.openFile("a.demo")
        let next = NSMenuItem(title: "", action: #selector(EditorWindowController.goToNextProblem(_:)), keyEquivalent: "")
        let previous = NSMenuItem(title: "", action: #selector(EditorWindowController.goToPreviousProblem(_:)), keyEquivalent: "")
        #expect(!controller.validateMenuItem(next) && !controller.validateMenuItem(previous))
        controller.goToNextProblem(nil)
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 0, column: 0))
    }

    @Test("Show Problems lists what is wrong in every file, the worst first in each, and goes to the one chosen")
    func listing() throws {
        let folder = try ServedFolder(
            script: """
            {"after": {"textDocument/didOpen": [
                {"notify": "textDocument/publishDiagnostics", "params": {"uri": "$uri", "diagnostics": [\(twoProblems)]}},
                {"notify": "textDocument/publishDiagnostics", "params": {"uri": "$root/src/b.demo", "diagnostics": [
                    {"range": \(range(0, 0, 0, 1)), "severity": 1, "message": "there too"}
                ]}}
            ]}}
            """,
            files: ["a.demo": text, "src/b.demo": "b\n"]
        )
        let controller = try folder.window()
        controller.openFile("a.demo")
        try hear(controller) { events in
            events.contains { if case let .diagnostics(path, _, _, _) = $0 { path.hasSuffix("b.demo") } else { false } }
        }
        let items = controller.problemItems()
        #expect(items.map(\.title) == ["undefined name", "prefer const", "there too"])
        #expect(items.map(\.detail) == ["error   a.demo:2", "warning   a.demo:1", "error   src/b.demo:1"])
        try #require(items.count == 3)
        items[2].run()
        #expect(try controller.editorDocument.info().path == folder.path("src/b.demo"))
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 0, column: 0))
        // And it was a jump.
        controller.goBack(nil)
        #expect(try controller.editorDocument.info().path == folder.path("a.demo"))
    }

    // MARK: What a server does

    @Test("A server that keeps dying, and is given up on, says so in the status line")
    func dying() throws {
        let folder = try ServedFolder(
            script: "{\"capabilities\": {\"hoverProvider\": true}, \"stderr\": \"demo: cannot go on\", \"after\": {\"initialized\": [{\"exit\": 7}]}}",
            files: ["a.demo": text]
        )
        let controller = try folder.window()
        controller.openFile("a.demo")
        try controller.servers.hover(in: controller.editorDocument, at: nil) { _ in }
        try hear(controller) { events in
            events.contains { if case .server(_, _, .failed, _) = $0 { true } else { false } }
        }
        #expect(controller.statusText.hasPrefix("fake stopped: the server exited with status 7"), "\(controller.statusText)")
    }

    @Test("Show Language Servers lists each with how it is doing; choosing one that crashed starts it again")
    func listingServers() throws {
        // One that dies each time it starts, so that starting it again
        // of itself gives up.
        let folder = try ServedFolder(
            script: "{\"capabilities\": {\"hoverProvider\": true}, \"after\": {\"initialized\": [{\"exit\": 7}]}}",
            files: ["a.demo": text]
        )
        let controller = try folder.window()
        controller.openFile("a.demo")
        var items = controller.serverItems()
        #expect(items.map(\.title) == ["fake"])
        // Starting, or already started again after its first death.
        #expect(items.first?.detail.hasPrefix("starting") == true, "\(items.map(\.detail))")
        #expect(items.first?.detail.hasSuffix("   \(folder.root)") == true)
        try hear(controller) { events in
            events.contains { if case .server(_, _, .failed, _) = $0 { true } else { false } }
        }
        items = controller.serverItems()
        #expect(items.first?.detail.hasPrefix("crashed: the server exited with status 7") == true, "\(items.map(\.detail))")
        #expect(!controller.servers.isServing(controller.editorDocument))
        let script = "{\"capabilities\": {\"hoverProvider\": true}}"
        try Data(script.utf8).write(to: folder.top.appendingPathComponent("script.json"))
        try #require(items.count == 1)
        items[0].run()
        #expect(controller.servers.isServing(controller.editorDocument))
        #expect(controller.isHearingServers)
        #expect(controller.statusText.hasPrefix("fake started again   "), "\(controller.statusText)")
        try hear(controller) { events in
            events.contains { if case .server(_, _, .running, _) = $0 { true } else { false } }
        }
        #expect(controller.serverItems().map(\.detail) == ["running   \(folder.root)"])
    }

    @Test("The list of servers follows the servers while it is up")
    func listFollows() throws {
        // One that dies each time it starts, so that starting it again
        // of itself gives up.
        let folder = try ServedFolder(
            script: "{\"capabilities\": {\"hoverProvider\": true}, \"after\": {\"initialized\": [{\"exit\": 7}]}}",
            files: ["a.demo": text]
        )
        let controller = try folder.window()
        controller.openFile("a.demo")
        controller.showLanguageServers(nil)
        let list = try #require(controller.palette)
        defer { list.close() }
        #expect(list.listed.map(\.title) == ["fake"])
        #expect(list.listed.first?.detail.hasPrefix("starting") == true, "\(list.listed)")
        try hear(controller) { events in
            events.contains { if case .server(_, _, .failed, _) = $0 { true } else { false } }
        }
        #expect(list.listed.map(\.title) == ["fake"])
        #expect(
            list.listed.first?.detail.hasPrefix("crashed: the server exited with status 7") == true, "\(list.listed)"
        )
    }

    @Test("A list of anything else is as it was when it was opened, whatever the servers do")
    func otherListsStay() throws {
        let folder = try ServedFolder(
            script: "{\"capabilities\": {\"hoverProvider\": true}, \"after\": {\"initialized\": [{\"exit\": 7}]}}",
            files: ["a.demo": text]
        )
        let controller = try folder.window()
        controller.openFile("a.demo")
        controller.showProblems(nil)
        let list = try #require(controller.palette)
        defer { list.close() }
        let before = list.listed.map(\.title)
        try hear(controller) { events in
            events.contains { if case .server(_, _, .failed, _) = $0 { true } else { false } }
        }
        #expect(list.listed.map(\.title) == before)
    }

    @Test("A server that is missing is listed with how to get it, which choosing it says")
    func listingMissing() throws {
        let folder = try ServedFolder(script: "{}", files: ["a.demo": text], command: ["drift-no-such-server"])
        let controller = try folder.window()
        controller.openFile("a.demo")
        let items = controller.serverItems()
        #expect(items.map(\.title) == ["fake"])
        #expect(items.map(\.detail) == ["missing, for demo. To get it: brew install fake-server"])
        controller.say("something else")
        items.first?.run()
        #expect(controller.statusText.hasPrefix("fake is not installed. To get it: brew install fake-server   "))
    }

    @Test("A change a server makes shows in the window")
    func editedByAServer() throws {
        let folder = try ServedFolder(
            script: """
            {"after": {"textDocument/didOpen": [{"request": "workspace/applyEdit", "params": {"edit": {"changes": {
                "$uri": [{"range": \(range(0, 0, 0, 3)), "newText": "const"}]
            }}}}]}}
            """,
            files: ["a.demo": text]
        )
        let controller = try folder.window()
        controller.openFile("a.demo")
        #expect(controller.editor.document.state?.dirty != true)
        try hear(controller) { events in events.contains { if case .edited = $0 { true } else { false } } }
        // The pane has been told: it knows its text is no longer as saved.
        #expect(controller.editor.document.state?.dirty == true)
        #expect(controller.currentTab.isDirty)
        #expect(controller.window?.isDocumentEdited == true)
    }

    @Test("A window that closes stops hearing the servers")
    func closing() throws {
        // A server that complains of every file it is shown.
        let folder = try ServedFolder(
            script: """
            {"after": {"textDocument/didOpen": [{"notify": "window/showMessage", "params": {"type": 1, "message": "seen $uri"}}]}}
            """,
            files: ["a.demo": text, "b.demo": "b\n"]
        )
        let controller = try folder.window()
        controller.openFile("a.demo")
        #expect(controller.isHearingServers)
        try hear(controller) { events in events.contains { if case .message = $0 { true } else { false } } }
        #expect(controller.notice?.hasSuffix("a.demo") == true, "open, it hears: \(controller.notice ?? "nothing")")
        let session = controller.editorDocument.session
        let servers = controller.servers
        controller.windowWillClose(Notification(name: NSWindow.willCloseNotification))
        #expect(!controller.isHearingServers)
        // What a server says now is not said to it.
        let other = try EditorDocument.open(path: folder.path("b.demo"), in: session)
        try servers.open(other)
        #expect(try servers.waitForEvents(timeout: 10) { events in
            events.contains { if case let .message(_, _, text) = $0 { text.hasSuffix("b.demo") } else { false } }
        })
        // (Its status line shows nothing new either way, with no
        // document left to describe; what it was last told to say is
        // what tells.)
        #expect(controller.notice?.hasSuffix("a.demo") == true, "\(controller.notice ?? "nothing")")
    }
}
