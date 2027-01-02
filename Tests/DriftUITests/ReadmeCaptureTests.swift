import AppKit
import DriftCore
import ImageIO
import Testing
import UniformTypeIdentifiers
@testable import DriftUI

/// The pictures in the README, drawn from drift's own views.
///
/// Skipped unless `DRIFT_CAPTURE_DIR` names a folder to write them to:
///
///     DRIFT_CAPTURE_DIR=$PWD/docs/images swift test --filter ReadmeCaptures
///
/// Each window is a test window: made unseen as every window in a test
/// run is (`TestWindows`), on a small invented folder made in a
/// temporary directory, and driven by the commands a person would
/// choose. What is written is the window's content view drawn into a
/// bitmap at twice its size, not the screen. Nothing of this Mac is in
/// them: the folders are `shop-api` and `shop-lib`, git runs with an
/// environment of its own, and the theme is drift's standard one.
@MainActor
@Suite("README captures", .serialized, .enabled(if: ProcessInfo.processInfo.environment["DRIFT_CAPTURE_DIR"] != nil))
struct ReadmeCaptures {
    private static let root = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    private static var out: URL {
        URL(fileURLWithPath: ProcessInfo.processInfo.environment["DRIFT_CAPTURE_DIR"] ?? "")
    }

    private static let size = NSSize(width: 1400, height: 900)

    private final class Kept {
        var places: [ShopPlace] = []
        var folders: [TestFolder] = []
    }

    private let kept = Kept()

    // MARK: The pictures

    @Test("flow.png: Find Flows, one path open, its lines tinted")
    func flow() throws {
        let place = try ShopPlace()
        kept.places.append(place)
        let controller = try window(on: [place.api], git: false)
        try findAndOpenSQLPath(controller)
        // Onto the call in the middle of the path, so its line is the
        // stronger tint and the source's beside it the lighter.
        controller.nextFlowStep(nil)
        controller.nextFlowStep(nil)
        settle(controller)
        try write(controller.window?.contentView?.superview, "flow.png")
    }

    @Test("flow-graph.png: Show Flow Graph")
    func flowGraph() throws {
        let place = try ShopPlace()
        kept.places.append(place)
        let controller = try window(on: [place.api], git: false)
        try findAndOpenSQLPath(controller)
        controller.nextFlowStep(nil)
        controller.showFlowGraph(nil)
        let panel = try #require(controller.flowGraphPanel)
        panel.layoutIfNeeded()
        settle(controller)
        try write(panel.contentView, "flow-graph.png")
        controller.closeFlowGraph()
    }

    @Test("workspace.png: one window, two folders in the tree")
    func workspace() throws {
        let place = try ShopPlace()
        kept.places.append(place)
        let controller = try window(on: [place.api, place.lib], git: true)
        let tree = controller.fileTree
        for name in ["shop", "shop_lib"] {
            if let row = tree.tree.rows.firstIndex(where: { $0.entry.name == name && !$0.isExpanded }) {
                tree.tree.toggle(row)
            }
        }
        if let row = tree.tree.rows.first(where: { $0.entry.name == "money.py" }) {
            tree.onOpen?(row.entry)
        }
        if let row = tree.tree.rows.firstIndex(where: { $0.entry.name == "money.py" }) {
            tree.tree.select(row)
        }
        try settleGit(controller)
        try write(controller.window?.contentView?.superview, "workspace.png")
    }

    @Test("icons.png: the tree, a picture for each kind of file")
    func icons() throws {
        let scripts = ["scripts/deploy": "#!/bin/bash\nset -e\n", "scripts/seed": "#!/usr/bin/env python3\nprint('seeded')\n"]
        let plain = [
            "src/main.rs", "src/lib.rs", "src/app.ts", "src/app.test.ts", "src/types.d.ts", "src/index.html",
            "src/styles.css", "src/server.py", "src/handler.go", "src/App.swift", "src/view.tsx",
            "tests/test_api.py", "docs/guide.md", ".github/workflows/ci.yml",
            "assets/logo.png", "assets/logo.svg", "assets/prices.csv", "assets/fonts.zip",
            "Cargo.toml", "Cargo.lock", "package.json", "go.mod", "Dockerfile", "Makefile", "LICENSE", "README.md",
            ".gitignore", ".env", "docker-compose.yml", "notes.txt", "mystery.xyz",
        ]
        var files = scripts
        for name in plain { files[name] = "" }
        files["README.md"] = "# shop-web\n\nA shop's front, in a little of everything.\n"
        let folder = try TestFolder(Dictionary(uniqueKeysWithValues: files.map { ("shop-web/\($0)", $1) }))
        kept.folders.append(folder)
        let controller = try window(on: [folder.path + "/shop-web"], git: false)
        let tree = controller.fileTree
        for name in ["src", "scripts", "assets"] {
            if let row = tree.tree.rows.firstIndex(where: { $0.entry.name == name && !$0.isExpanded }) {
                tree.tree.toggle(row)
            }
        }
        controller.openFile("README.md")
        settle(controller)
        // The tree and a little of the editor beside it.
        try write(controller.window?.contentView?.superview, "icons.png", width: 620)
    }

    @Test("git.png: the changes panel, a staged and an unstaged change, the margin marked")
    func git() throws {
        let place = try ShopPlace()
        kept.places.append(place)
        // One change staged, one not.
        try place.write("shop-api/README.md", ShopPlace.readme + "\n## Running the tests\n\n    pytest -q\n")
        try place.git("add", "README.md", in: place.api)
        try place.write("shop-api/shop/catalog.py", ShopPlace.catalogChanged)
        let controller = try window(on: [place.api], git: true)
        controller.openFile("shop/catalog.py")
        try settleGit(controller)
        controller.showChanges(nil)
        try settleGit(controller)
        let list = controller.changesPanel.list
        if let index = list.changes.rows.firstIndex(where: { $0.path == "shop/catalog.py" }) {
            list.changes.select(index)
        }
        controller.window?.makeFirstResponder(controller.editor)
        settle(controller)
        try write(controller.window?.contentView?.superview, "git.png")
    }

    @Test("markdown.png: Markdown Preview beside README.md")
    func markdown() throws {
        let place = try ShopPlace()
        kept.places.append(place)
        let controller = try window(on: [place.api], git: false)
        controller.openFile("README.md")
        controller.toggleMarkdownPreview(nil)
        settle(controller)
        try write(controller.window?.contentView?.superview, "markdown.png")
    }

    @Test("ask-drift.gif follows a product limit from Ask through Agent review and Apply")
    func aiDemo() async throws {
        let place = try ShopPlace()
        kept.places.append(place)
        try place.write("shop-api/app.py", ShopPlace.app)
        let controller = try window(on: [place.api], git: true)
        controller.window?.setContentSize(NSSize(width: Self.demoSize.width, height: 552))
        controller.toggleSidebar(nil)
        controller.openFile("shop/catalog.py")
        controller.goTo(line: 7)
        try settleGit(controller)

        let root = try #require(controller.workspace?.root)
        let chat = ChatSheet(root: root, file: "", helper: try place.demoHelper())
        chat.session = controller.editorDocument.session
        chat.writing.grid = controller.grid
        chat.didApply = { [weak controller] in controller?.engineWasAskedFromOutside() }
        controller.chat = chat
        controller.chatWidth = 432
        controller.showChat(nil)
        chat.loadModels()
        try await waitOnMain(seconds: 10) { chat.provider.isEnabled }
        try #require(chat.model.itemTitles.contains("demo"), "\(chat.status.stringValue)")
        chat.model.selectItem(withTitle: "demo")
        _ = chat.model.sendAction(chat.model.action, to: chat.model.target)
        chat.clear()

        var frames: [(CGImage, Double)] = []
        func frame(_ step: Int, _ label: String, _ key: String, _ seconds: Double) throws {
            try settleGit(controller)
            frames.append((try demoFrame(controller, step, label, key), seconds))
        }
        func reviewRequest() async throws {
            chat.submit()
            try await waitOnMain(seconds: 10) { chat.sendButton.isEnabled || chat.provider.isEnabled }
            try #require(chat.sendButton.isEnabled, "\(chat.status.stringValue)")
            try #require(chat.details.enclosingScrollView?.isHidden == true)
            try #require(!chat.activity.request.isHidden)
            if chat.mode.titleOfSelectedItem == "Ask" {
                try frame(1, "See what Drift will share with Copilot", "Send", 1.8)
            }
            chat.activity.request.performClick(nil)
            try #require(chat.details.string.contains("PAGE_SIZE = 20"))
            chat.sendButton.performClick(nil)
        }

        chat.prompt.insertText("Why does search stop at 20 products?", replacementRange: chat.prompt.selectedRange())
        try frame(1, "Ask why search stops at 20 products", "Ask", 2.3)
        try await reviewRequest()
        try await waitOnMain(seconds: 10) { chat.provider.isEnabled }
        try #require(chat.transcript.string.contains("PAGE_SIZE"), "\(chat.status.stringValue)")
        controller.openFile("app.py")
        try controller.editorDocument.fold(at: 17) // Keep the unrelated reports handler collapsed.
        controller.goTo(line: 7)
        try frame(2, "Follow the answer to app.py", "PAGE_SIZE = 20", 3.2)

        chat.setup.performClick(nil)
        chat.attach("app.py")
        chat.mode.selectItem(withTitle: "Agent")
        _ = chat.mode.sendAction(chat.mode.action, to: chat.mode.target)
        try frame(3, "Attach app.py and switch to Agent", "+ Files", 2)
        chat.setup.performClick(nil)
        chat.focus()
        for part in ["Raise the ", "search limit ", "to 50 products."] {
            chat.prompt.insertText(part, replacementRange: chat.prompt.selectedRange())
            try frame(4, "Ask Agent to raise the limit", "Review", part.hasSuffix(".") ? 1.8 : 0.3)
        }
        // Pause the scripted provider after its first streamed region.
        // Capture the real progress UI before review becomes available.
        try place.write("home/hold-preview", "")
        try await reviewRequest()
        try await waitOnMain(seconds: 10) {
            chat.activity.model.entries.last?.kind == .draft || chat.sendButton.isEnabled || chat.provider.isEnabled
        }
        try #require(!chat.sendButton.isEnabled && chat.activity.expanded)
        try #require(chat.activity.model.entries.contains { $0.kind == .read && $0.files == ["app.py"] })
        try #require(chat.activity.model.entries.last?.kind == .draft)
        try frame(5, "Follow the edit as Agent drafts it", "Activity", 2.4)
        let activity = chat.activity
        let read = try #require(activity.list.entries.firstIndex { $0.kind == .read && $0.files == ["app.py"] })
        activity.list.choose(read)
        try #require(chat.inspection.source.string == ShopPlace.app)
        try #require(!chat.inspection.source.isEditable && !chat.sendButton.isEnabled)
        try frame(6, "Click a file to see what Agent read", "Read", 2.4)
        chat.inspection.dismiss()
        try FileManager.default.removeItem(at: place.top.appendingPathComponent("home/hold-preview"))
        try await waitOnMain(seconds: 10) { chat.sendButton.title == "Check" || chat.provider.isEnabled }
        try #require(chat.transcript.string.contains("- PAGE_SIZE = 20"))
        try #require(chat.transcript.string.contains("+ PAGE_SIZE = 50"), "\(chat.status.stringValue)")
        try #require(chat.review.active && !chat.sendButton.isEnabled)
        try #require(chat.review.diff.sheet.hunks.count == 2)
        try frame(7, "Review both proposed changes", "Review", 2.5)
        chat.review.accept.performClick(nil)
        try frame(8, "Accept the new page size", "Accept", 1.8)
        chat.review.next.performClick(nil)
        chat.review.reject.performClick(nil)
        try #require(chat.sendButton.isEnabled && chat.review.approval == "1")
        try frame(9, "Reject the unrelated change and check the rest", "Reject · Check", 2.5)
        chat.sendButton.performClick(nil)
        try await waitOnMain(seconds: 10) { chat.sendButton.title == "Apply" || chat.provider.isEnabled }
        try #require(chat.sendButton.title == "Apply", "\(chat.status.stringValue)")
        try #require(try !controller.editorDocument.info().dirty)
        try #require(chat.review.diff.sheet.hunks.count == 1)
        try #require(chat.activity.model.entries.last?.state == .passed)
        try #require(chat.activity.model.entries.contains { $0.badge == "1 of 2 kept" })
        let rules = try #require(activity.list.entries.lastIndex { $0.kind == .rules })
        activity.list.choose(rules)
        try #require(activity.check.text.string.contains("passed Drift rules"))
        try #require(activity.check.text.string.contains("app.py"))
        try frame(10, "Expand Drift rules to see the result", "Activity", 2.6)
        activity.list.choose(rules)
        try frame(11, "Apply the checked edit to the open file", "Apply", 2.0)
        chat.sendButton.performClick(nil)
        try await waitOnMain(seconds: 10) { chat.provider.isEnabled }
        let doc = controller.editorDocument
        try #require(try doc.info().dirty, "\(chat.status.stringValue)")
        controller.showChat(nil)
        controller.toggleSidebar(nil)
        try doc.fold(at: 17)
        _ = try doc.selectLine(at: TextPosition(line: 7, column: 0))
        try #require(try doc.selectedText().first?.trimmingCharacters(in: .whitespacesAndNewlines) == "PAGE_SIZE = 50")
        try #require(try String(contentsOfFile: place.api + "/app.py", encoding: .utf8) == ShopPlace.app)
        controller.editor.scrollOffset = .zero
        let applied = try doc.text(in: TextRange(start: 0, end: doc.info().length))
        try #require(applied == ShopPlace.app.replacingOccurrences(of: "PAGE_SIZE = 20", with: "PAGE_SIZE = 50"))
        try frame(12, "Review the result before saving", "PAGE_SIZE = 50", 2.4)
        try #require(controller.editor.topLine == 0)
        try writeGIF(frames, "ask-drift.gif", width: Int(Self.demoSize.width))
    }

    @Test("checker.gif follows a configuration read from refusal to a passing check")
    func checkerDemo() throws {
        let place = try ShopPlace()
        kept.places.append(place)
        try place.write("shop-api/app.py", ShopPlace.app)
        try place.write("shop-api/settings.py", "import os\n\ndef read(key):\n    return os.getenv(key)\n")
        try place.git("add", "settings.py", in: place.api)
        try place.git("commit", "-qm", "Read configuration through settings", in: place.api)
        let gate = Assertions.GateHelper(
            program: Self.root.appendingPathComponent("engine/target/debug/drift-check").path, environment: place.environment
        )
        let setup = gate.run(["gate", "init", "--capability", "config=settings.py::read"], in: place.api)
        try #require(setup.exit == 0, "\(setup.why)")
        try place.git("add", ".drift", in: place.api)
        try place.git("commit", "-qm", "Require settings.read for configuration", in: place.api)
        try place.write("shop-api/feature.py", "")
        let controller = try window(on: [place.api], git: true)
        controller.gateHelper = gate
        let size = NSSize(width: Self.demoSize.width, height: 384)
        controller.window?.setContentSize(size)
        controller.window?.center()
        controller.theme = .standard.withFontSize(18)
        controller.sidebarHandle.onBegin?()
        controller.sidebarHandle.onDrag?(-60)
        controller.openFile("settings.py")
        controller.goTo(line: 2)
        controller.checkGate()
        controller.finishCheckingGate()
        try #require(controller.gateChecked == .passes)

        var frames: [(CGImage, Double)] = []
        func frame(_ step: Int, _ label: String, _ key: String?, _ seconds: Double) throws {
            settle(controller)
            let light = controller.gateChecked.light
            let color = key == nil ? HeaderBarView.color(light.tone) : nil
            frames.append((try demoFrame(controller, step, label, key ?? light.label, accent: color), seconds))
        }
        func type(_ text: String) {
            controller.editor.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
        }
        func saveAndCheck() throws {
            try #require(controller.save())
            controller.checkArchitectureIfDue(at: .distantFuture)
            try controller.finishCheckingArchitecture()
            controller.checkGateAgain(nil)
            try settleGit(controller)
            controller.finishCheckingGate()
        }

        try frame(1, "Configuration reads go through settings.read", "Project rule", 2.4)
        controller.openFile("feature.py")
        type("import os\nregion = ")
        try frame(2, "A new feature reads REGION directly", "feature.py", 0.5)
        type("os.getenv(\"REGION\")\n")
        try frame(2, "Save the direct call to os.getenv", "Cmd + S", 1.1)
        try saveAndCheck()
        let reasons = controller.gateChecked.reasons
        try #require(reasons.count == 1 && reasons.first?.file == "feature.py" && reasons.first?.line == 2, "\(controller.gateChecked)")
        let reason = try #require(controller.gateMenu().items.first { $0.title.hasPrefix("feature.py:2") })
        controller.goToGateReason(reason)
        try frame(3, "Drift flags the rule violation on line 2", nil, 2.1)
        controller.showHover(nil)
        let tip = try #require(controller.tipText)
        // Drift pads the labels so the explanations line up.
        let suggestion = tip.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        try #require(suggestion.contains("use: settings.read"))
        try #require(suggestion.contains("os.getenv") && suggestion.contains("defined at settings.py:3"))
        try frame(4, "Hover to see why Drift suggests settings.read", "Cmd + Shift + I", 4)
        controller.closeAssist()

        controller.editor.selectAll(nil)
        try frame(5, "Replace the direct call with the suggested helper", "settings.read", 1.1)
        let newImport = "from settings import read\n"
        let newRead = "region = read(\"REGION\")\n"
        type(newImport)
        try frame(5, "Import read from settings", "settings.read", 0.95)
        type(newRead)
        try saveAndCheck()
        let saved = try String(contentsOfFile: place.api + "/feature.py", encoding: .utf8)
        try #require(saved == newImport + newRead)
        try #require(controller.gateChecked == .passes)
        try #require(!controller.hasProblemsHere)
        try #require(try place.git("diff", "HEAD", "--", ".drift", in: place.api).isEmpty)
        controller.goTo(line: 1)
        try frame(6, "The same check passes after saving the fix", nil, 3.45)
        try writeGIF(frames, "checker.gif", width: Int(size.width))
    }

    @Test("git-changes.gif follows one edit from the working tree into History")
    func changesDemo() throws {
        let place = try ShopPlace()
        kept.places.append(place)
        try place.write("shop-api/shop/catalog.py", ShopPlace.catalogChanged)
        try place.write("shop-api/README.md", ShopPlace.readme + "\n## Tests\n\nRun pytest.\n")
        let controller = try window(on: [place.api], git: true)
        let date = "2026-11-07T12:00:00+00:00"
        try controller.editorDocument.session.git.configure(environment: place.environment.merging([
            "GIT_AUTHOR_DATE": date, "GIT_COMMITTER_DATE": date,
        ]) { _, new in new })
        let panel = controller.changesPanel
        controller.window?.setContentSize(Self.demoSize)
        controller.openFile("shop/catalog.py")
        controller.showChanges(nil)
        try settleGit(controller)
        var frames: [(CGImage, Double)] = []
        func frame(_ step: Int, _ label: String, _ key: String, _ seconds: Double) throws {
            try settleGit(controller)
            frames.append((try demoFrame(controller, step, label, key), seconds))
        }

        let row = try #require(panel.list.changes.rows.firstIndex { $0.path == "shop/catalog.py" })
        let line = try #require(panel.list.outline.line(for: row))
        panel.list.click(at: CGPoint(x: 46, y: panel.list.lineFrame(line).midY))
        try frame(1, "Open Changes and select a file", "Ctrl + Shift + G", 2.3)
        panel.list.toggleSelected()
        try frame(2, "Stage just the file you reviewed", "Space", 1.8)
        panel.list.onMessage?()
        let editor = try #require(panel.messageField.currentEditor() as? NSTextView)
        for part in ["Normalize ", "catalog ", "searches"] {
            editor.insertText(part, replacementRange: editor.selectedRange())
            try frame(3, "Write a commit message", "Tab", part == "searches" ? 1.4 : 0.28)
        }
        panel.commitButton.performClick(nil)
        try frame(4, "Commit the staged file", "Return", 1.9)
        let hash = try place.git("rev-parse", "HEAD", in: place.api).trimmingCharacters(in: .whitespacesAndNewlines)
        let button = try #require(panel.subviews.compactMap { $0 as? NSButton }.first { $0.toolTip == "View commit" })
        try #require(!button.isHidden)
        button.performClick(nil)
        if !panel.isHidden { controller.toggleSidebar(nil) }
        try frame(5, "Review the new commit", "View commit", 1.8)
        #expect(controller.gitViews.shown?.commit.id == hash)
        #expect(controller.gitViews.diffView?.sheet.path == "shop/catalog.py")
        controller.showHistory(nil)
        try frame(6, "Browse the rest of the history", "All branches", 2.4)
        try writeGIF(frames, "git-changes.gif", width: Int(Self.demoSize.width))
    }

    @Test("git-history.gif follows a merge across the request handler and the catalog")
    func historyDemo() throws {
        let place = try ShopPlace()
        kept.places.append(place)
        try place.addPriceHistory()
        let controller = try window(on: [place.api], git: true)
        controller.window?.setContentSize(NSSize(width: Self.demoSize.width, height: 640))
        controller.toggleSidebar(nil)
        controller.openFile("app.py")
        var frames: [(CGImage, Double)] = []
        func frame(_ step: Int, _ label: String, _ key: String, _ seconds: Double) throws {
            try settleGit(controller)
            frames.append((try demoFrame(controller, step, label, key), seconds))
        }

        controller.showHistory(nil)
        try frame(1, "Browse commits across all branches", "Git > Show History", 2.3)
        let views = controller.gitViews
        let browser = try #require(views.history?.browser)
        let log = browser.log
        try #require(log.showsGraph && log.columns == 2)
        try #require(browser.diff.sheet.rows.contains { $0.kind == .added && $0.text == "PAGE_SIZE = 50" })

        func key(_ text: String, _ code: UInt16) throws -> NSEvent {
            try #require(NSEvent.keyEvent(
                with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil,
                characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code
            ))
        }
        let down = try key(String(UnicodeScalar(UInt16(NSDownArrowFunctionKey))!), 125)
        log.keyDown(with: down)
        try frame(2, "Step back to the price sorting test", "Down", 2.5)
        try #require(browser.diff.sheet.path == "tests/test_catalog.py")
        log.keyDown(with: down)
        try frame(3, "Select the merge that added price sorting", "Down", 1.8)
        let merge = try #require(views.shown?.commit)
        try #require(merge.parents.count == 2)
        try #require(browser.files.files.map(\.path) == ["app.py", "shop/catalog.py"])
        log.keyDown(with: try key("\r", 36))
        try frame(4, "Review the new sort option in app.py", "Return", 2.2)
        try #require(controller.window?.firstResponder === browser.files)
        try #require(browser.diff.sheet.path == "app.py")
        try #require(browser.diff.sheet.rows.contains { $0.kind == .added && $0.text.contains("request.args.get(\"sort\"") })
        browser.files.keyDown(with: down)
        try frame(5, "Switch to the sorting logic in shop/catalog.py", "Down", 2.6)
        try #require(browser.diff.sheet.path == "shop/catalog.py")
        try #require(browser.diff.sheet.rows.contains { $0.kind == .added && $0.text.contains("row[\"price\"]") })
        browser.files.keyDown(with: try key(" ", 49))
        try frame(6, "Expand the diff for a closer look", "Space", 2.8)
        try #require(browser.expanded)
        browser.diff.keyDown(with: try key("\u{1b}", 53))
        try #require(!browser.expanded)
        browser.fileHistory.performClick(nil)
        try frame(7, "Follow the history of shop/catalog.py", "Esc, then click the clock", 2.4)
        try #require(views.history?.scope == .file("shop/catalog.py"))
        let fileLog = try #require(views.logView)
        fileLog.keyDown(with: down)
        try frame(8, "See how the original code put best sellers first", "Down", 2.3)
        try #require(views.shown?.commit.subject == "Search the catalog by name")
        let original = try #require(views.diffView?.sheet)
        try #require(original.path == "shop/catalog.py")
        try #require(original.rows.contains { $0.kind == .added && $0.text.contains("row[\"sold\"]") })
        views.surface?.goBack()
        try frame(9, "Return to the same file in the merge", "Back", 2.0)
        try #require(views.shown?.commit.id == merge.id && views.diffView?.sheet.path == "shop/catalog.py")
        try writeGIF(frames, "git-history.gif", width: Int(Self.demoSize.width))
    }

    @Test("demo.gif follows a request parameter through three files")
    func demo() throws {
        let place = try ShopPlace()
        kept.places.append(place)
        let app = try #require(ShopPlace.app.components(separatedBy: "@app.post").first)
        try place.write("shop-api/app.py", app.replacingOccurrences(of: "import subprocess\n\n", with: ""))
        let store = ShopPlace.store.replacingOccurrences(of: "id, name, price, sold", with: "*")
        try place.write("shop-api/shop/store.py", store)
        let controller = try window(on: [place.api], git: false)
        controller.window?.setContentSize(Self.demoSize)
        controller.openFile("app.py")
        try findAndOpenSQLPath(controller)
        var frames: [(CGImage, Double)] = []
        let labels = [
            "Select a possible path to a SQL query",
            "Start at the request parameter",
            "Follow the call into the catalog",
            "See where search calls the product store",
            "Review the database query",
        ]
        for (index, label) in labels.enumerated() {
            if index > 0 { controller.nextFlowStep(nil) }
            settle(controller)
            let key = index == 0 ? "Find Flows" : "F9"
            let duration = index == labels.count - 1 ? 2.6 : 1.75
            frames.append((try demoFrame(controller, index + 1, label, key), duration))
        }
        try writeGIF(frames, "demo.gif", width: Int(Self.demoSize.width))
    }

    // Leave the app itself unannotated. The strip below names the current action.
    private static let demoSize = NSSize(width: 1060, height: 480)

    private func demoFrame(
        _ controller: EditorWindowController, _ step: Int, _ label: String, _ key: String, accent: NSColor? = nil
    ) throws -> CGImage {
        let picture = try image(of: controller.window?.contentView, scale: 2)
        let w = CGFloat(picture.width) / 2
        let strip: CGFloat = 52
        let context = try #require(CGContext(
            data: nil, width: picture.width, height: picture.height + Int(strip * 2),
            bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ))
        context.scaleBy(x: 2, y: 2)
        context.draw(picture, in: CGRect(x: 0, y: strip, width: w, height: CGFloat(picture.height) / 2))
        // The diagnostic is a child panel, outside the window's content view.
        if let window = controller.window, let tip = controller.tip.frame {
            let panel = try #require(window.childWindows?.first { $0.frame == tip })
            let content = try #require(panel.contentView)
            let fill = Fill(frame: content.bounds)
            content.addSubview(fill, positioned: .below, relativeTo: nil)
            defer { fill.removeFromSuperview() }
            let rect = window.convertFromScreen(tip).offsetBy(dx: 0, dy: strip)
            try #require(CGRect(x: 0, y: strip, width: w, height: CGFloat(picture.height) / 2).contains(rect))
            context.saveGState()
            context.addPath(CGPath(roundedRect: rect, cornerWidth: 7, cornerHeight: 7, transform: nil))
            context.clip()
            context.draw(try image(of: content, scale: 2), in: rect)
            context.restoreGState()
        }
        NSGraphicsContext.saveGraphicsState()
        defer { NSGraphicsContext.restoreGraphicsState() }
        NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
        NSColor(srgbRed: 0.09, green: 0.11, blue: 0.16, alpha: 1).setFill()
        NSRect(x: 0, y: 0, width: w, height: strip).fill()
        let accent = accent ?? NSColor(srgbRed: 0.59, green: 0.79, blue: 1, alpha: 1)
        let text = NSAttributedString(string: "\(step)   /   \(label)", attributes: [
            .font: NSFont.systemFont(ofSize: 18, weight: .semibold), .foregroundColor: NSColor.white,
        ])
        text.draw(at: NSPoint(x: 20, y: (strip - text.size().height) / 2))
        let action = NSAttributedString(string: key, attributes: [
            .font: NSFont.systemFont(ofSize: 15, weight: .semibold), .foregroundColor: accent,
        ])
        let box = NSRect(x: w - action.size().width - 44, y: 11, width: action.size().width + 24, height: 30)
        accent.withAlphaComponent(0.12).setFill()
        NSBezierPath(roundedRect: box, xRadius: 6, yRadius: 6).fill()
        action.draw(at: NSPoint(x: box.minX + 12, y: (strip - action.size().height) / 2))
        return try #require(context.makeImage())
    }

    // MARK: Windows

    /// A window on `folders`, the first in front, in a session that
    /// knows the packs; git on or off, run with the place's own
    /// environment. Nothing in it may put up an alert.
    private func window(on folders: [String], git: Bool) throws -> EditorWindowController {
        _ = NSApplication.shared
        let session = try EngineSession()
        try session.configureSyntax(
            packs: Self.root.appendingPathComponent("packs"), grammars: Self.root.appendingPathComponent("build/grammars")
        )
        try session.git.configure(program: nil, environment: kept.places.last?.environment ?? [:])
        let controller = EditorWindowController(document: try EditorDocument.untitled(in: session), contentSize: Self.size)
        controller.grid.animation = .off
        controller.usesGit = git
        // The app's own pictures in the tree: a test has no bundle to
        // find them in.
        controller.fileTree.icons = try FileIconImages(folder: Self.root.appendingPathComponent("icons"))
        // No language server: whether one is installed is this Mac's business.
        controller.usesLanguageServers = false
        controller.askToSave = { info in
            Issue.record("asked about \(info.name)")
            return .cancel
        }
        controller.tell = { message, detail in Issue.record("told \(message) \(detail)") }
        controller.confirmGit = { _ in false }
        let first = try Workspace.open(path: folders[0], in: session)
        try first.finishIndexing()
        controller.openFolder(first)
        for more in folders.dropFirst() {
            controller.askForFolderToAdd = { more }
            controller.addFolderToWindow(nil)
        }
        opaque(controller)
        controller.window?.layoutIfNeeded()
        if git { try settleGit(controller) }
        return controller
    }

    /// The window's glass shows what is behind the window, which a
    /// window drawn into a bitmap has none of: it comes out a flat
    /// grey. In its place, an opaque dark fill under everything, about
    /// what the glass looks like over a dark desktop.
    private func opaque(_ controller: EditorWindowController) {
        guard let window = controller.window else { return }
        window.appearance = NSAppearance(named: .darkAqua)
        let fill = Fill(frame: controller.glass.bounds)
        fill.autoresizingMask = [.width, .height]
        controller.glass.addSubview(fill, positioned: .below, relativeTo: nil)
    }

    private final class Fill: NSView {
        override func draw(_: NSRect) {
            NSColor(srgbRed: 0.145, green: 0.145, blue: 0.155, alpha: 1).setFill()
            bounds.fill()
        }
    }

    /// Looks through the folder and opens the path that ends in SQL,
    /// with the list on its own row.
    private func findAndOpenSQLPath(_ controller: EditorWindowController) throws {
        controller.findFlows(nil)
        try controller.finishLookingForFlows()
        let list = controller.flowPanel.list
        let sql = try #require(list.flows.paths.firstIndex { $0.title.hasSuffix("SQL execution") }, "no SQL path found")
        let row = try #require(list.flows.rows.firstIndex(of: .path(sql)))
        list.select(row)
        if list.flows.open != sql { list.toggleSelected() }
        #expect(list.flows.open == sql)
    }

    /// Waits until git has answered what the window asked.
    private func settleGit(_ controller: EditorWindowController) throws {
        let deadline = Date().addingTimeInterval(30)
        while Date() < deadline {
            if let asked = controller.gitAsked.first {
                try controller.git.wait(for: asked, timeout: 30)
                continue
            }
            let behind = try controller.tabs.map(\.document).first { try !controller.git.lines(of: $0).current }
            guard let behind else { break }
            try controller.git.wait(forLinesOf: behind, timeout: 0.1)
        }
        controller.refresh()
        settle(controller)
    }

    /// Lets what was queued on the main thread run, and lays the window out.
    private func settle(_ controller: EditorWindowController) {
        for _ in 0..<5 {
            RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        }
        controller.window?.layoutIfNeeded()
        controller.window?.displayIfNeeded()
    }

    // MARK: Pictures

    /// `view` drawn into a bitmap at `scale` times its size.
    private func image(of view: NSView?, scale: CGFloat) throws -> CGImage {
        let view = try #require(view)
        view.layoutSubtreeIfNeeded()
        let bounds = view.bounds
        let bitmap = try #require(NSBitmapImageRep(
            bitmapDataPlanes: nil, pixelsWide: Int(bounds.width * scale), pixelsHigh: Int(bounds.height * scale),
            bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
            bytesPerRow: 0, bitsPerPixel: 0
        ))
        bitmap.size = bounds.size
        view.cacheDisplay(in: bounds, to: bitmap)
        return try #require(bitmap.cgImage)
    }

    /// Writes `view` as it is drawn: all of it, or its left `width`
    /// points.
    private func write(_ view: NSView?, _ name: String, width: CGFloat? = nil) throws {
        var picture = try image(of: view, scale: 2)
        if let width {
            picture = try #require(picture.cropping(to: CGRect(x: 0, y: 0, width: Int(width * 2), height: picture.height)))
        }
        let url = Self.out.appendingPathComponent(name)
        let destination = try #require(CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil))
        CGImageDestinationAddImage(destination, picture, [kCGImagePropertyDPIWidth: 144, kCGImagePropertyDPIHeight: 144] as CFDictionary)
        #expect(CGImageDestinationFinalize(destination))
    }

    /// The frames, each shown for its seconds, as a looping GIF `width` pixels wide.
    private func writeGIF(_ frames: [(CGImage, Double)], _ name: String, width: Int) throws {
        let url = Self.out.appendingPathComponent(name)
        let destination = try #require(CGImageDestinationCreateWithURL(url as CFURL, UTType.gif.identifier as CFString, frames.count, nil))
        CGImageDestinationSetProperties(
            destination, [kCGImagePropertyGIFDictionary: [kCGImagePropertyGIFLoopCount: 0]] as CFDictionary
        )
        for (picture, seconds) in frames {
            let height = Int((Double(picture.height) * Double(width) / Double(picture.width)).rounded())
            let context = try #require(CGContext(
                data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
                space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
            ))
            context.interpolationQuality = .high
            context.draw(picture, in: CGRect(x: 0, y: 0, width: width, height: height))
            let scaled = try #require(context.makeImage())
            CGImageDestinationAddImage(
                destination, scaled,
                [kCGImagePropertyGIFDictionary: [kCGImagePropertyGIFDelayTime: seconds, kCGImagePropertyGIFUnclampedDelayTime: seconds]]
                    as CFDictionary
            )
        }
        #expect(CGImageDestinationFinalize(destination))
    }
}

/// Two small invented folders in a temporary directory, gone when this
/// is let go of: `shop-api`, a Flask app in a git repository with a few
/// commits, and `shop-lib`, a library beside it.
final class ShopPlace {
    let top: URL

    var api: String { top.appendingPathComponent("shop-api").path }
    var lib: String { top.appendingPathComponent("shop-lib").path }

    var environment: [String: String] {
        let home = top.appendingPathComponent("home").path
        return [
            "HOME": home, "XDG_CONFIG_HOME": home,
            "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "/dev/null",
            "GIT_AUTHOR_NAME": "Ada", "GIT_AUTHOR_EMAIL": "ada@example.com",
            "GIT_COMMITTER_NAME": "Ada", "GIT_COMMITTER_EMAIL": "ada@example.com",
            "GIT_TERMINAL_PROMPT": "0",
        ]
    }

    static let readme = """
    # shop-api

    A small HTTP API for the shop's product catalog, written with
    [Flask](https://flask.palletsprojects.com).

    ## Endpoints

    | Method | Path        | What it does                         |
    |--------|-------------|--------------------------------------|
    | GET    | `/products` | Products whose name matches `q`      |
    | GET    | `/health`   | `{"ok": true}` while the app is up   |

    ## Running it

    ```sh
    pip install -r requirements.txt
    flask --app app run --debug
    ```

    Then open <http://127.0.0.1:5000/products?q=mug>.

    > **Note:** the catalog lives in `shop.db`, made by `python -m shop.store --init`.

    """

    static let app = """
    import subprocess

    from flask import Flask, jsonify, request

    from shop import catalog

    app = Flask(__name__)
    PAGE_SIZE = 20


    @app.get("/products")
    def list_products():
        term = request.args.get("q", "")
        return jsonify(catalog.search(term, PAGE_SIZE))


    @app.post("/reports")
    def build_report():
        month = request.form["month"]
        subprocess.run(f"bin/sales-report --month {month}", shell=True)
        return {"queued": month}


    @app.get("/health")
    def health():
        return {"ok": True}

    """

    static let catalog = """
    from shop import store


    def search(term, limit):
        \"\"\"Products whose name matches term, best sellers first.\"\"\"
        rows = store.find_products(term)
        rows.sort(key=lambda row: row["sold"], reverse=True)
        return rows[:limit]

    """

    static let catalogChanged = """
    from shop import store

    DEFAULT_LIMIT = 20


    def search(term, limit=DEFAULT_LIMIT):
        \"\"\"Products whose name matches term, best sellers first.\"\"\"
        rows = store.find_products(term.strip())
        rows.sort(key=lambda row: row["sold"], reverse=True)
        return rows[:limit]

    """

    static let store = """
    import sqlite3

    DB_PATH = "shop.db"


    def connect():
        connection = sqlite3.connect(DB_PATH)
        connection.row_factory = sqlite3.Row
        return connection


    def find_products(term):
        cursor = connect().cursor()
        query = "SELECT id, name, price, sold FROM products WHERE name LIKE '%" + term + "%'"
        cursor.execute(query)
        return [dict(row) for row in cursor.fetchall()]

    """

    init() throws {
        let made = FileManager.default.temporaryDirectory.appendingPathComponent("drift-capture-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: made.appendingPathComponent("home"), withIntermediateDirectories: true)
        guard let real = realpath(made.path, nil) else { throw CocoaError(.fileNoSuchFile) }
        defer { free(real) }
        top = URL(fileURLWithPath: String(cString: real))

        try write("shop-api/requirements.txt", "flask>=3.0\n")
        try write("shop-api/.gitignore", "__pycache__/\nshop.db\n")
        try write("shop-api/shop/__init__.py", "")
        try write("shop-api/shop/store.py", Self.store)
        try git("init", "-q", "-b", "main", in: api)
        try commit("Add the product store", at: "2026-11-02T09:14:00+00:00")
        try write("shop-api/shop/catalog.py", Self.catalog)
        try commit("Search the catalog by name", at: "2026-11-03T16:40:00+00:00")
        try write("shop-api/app.py", Self.app)
        try commit("Serve /products and /health", at: "2026-11-05T11:02:00+00:00")
        try write("shop-api/README.md", Self.readme)
        try commit("Say how to run it", at: "2026-11-06T10:21:00+00:00")
        // One change in no commit.
        try write("shop-api/app.py", Self.app.replacingOccurrences(
            of: "    return {\"ok\": True}\n",
            with: "    return {\"ok\": True, \"version\": \"0.3.0\"}\n"
        ))

        try write("shop-lib/README.md", "# shop-lib\n\nMoney and tax helpers shared by the shop's services.\n")
        try write("shop-lib/pyproject.toml", "[project]\nname = \"shop-lib\"\nversion = \"0.3.0\"\n")
        try write("shop-lib/shop_lib/__init__.py", "")
        try write("shop-lib/shop_lib/money.py", """
        from decimal import ROUND_HALF_UP, Decimal

        CENT = Decimal("0.01")


        def to_cents(amount):
            \"\"\"An amount in dollars, as a whole number of cents.\"\"\"
            return int((Decimal(str(amount)) / CENT).quantize(Decimal(1), ROUND_HALF_UP))


        def format_price(cents, currency="USD"):
            return f"{cents / 100:,.2f} {currency}"

        """)
        try write("shop-lib/shop_lib/tax.py", """
        from shop_lib.money import to_cents

        RATES = {"CA": 0.0725, "NY": 0.04, "OR": 0.0}


        def sales_tax(cents, state):
            return to_cents(cents / 100 * RATES.get(state, 0.0))

        """)
        try git("init", "-q", "-b", "main", in: lib)
        try git("add", "-A", in: lib)
        try git("commit", "-q", "-m", "Money and tax helpers", in: lib, date: "2026-10-28T15:00:00+00:00")
    }

    func write(_ file: String, _ text: String) throws {
        let url = top.appendingPathComponent(file)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(text.utf8).write(to: url)
    }

    /// The debug helper from 'make build' runs with a temporary home and the
    /// offline Copilot fixture. Only the model replies are scripted.
    func demoHelper() throws -> URL {
        let checkout = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let files = FileManager.default
        let runtime = top.appendingPathComponent("copilot-runtime")
        try files.copyItem(at: checkout.appendingPathComponent("engine/target/debug/drift-chat"),
                           to: top.appendingPathComponent("drift-chat"))
        try files.copyItem(at: checkout.appendingPathComponent("engine/crates/drift-chat/tests/fixtures/copilot-runtime.py"),
                           to: runtime)
        try write("home/mode", "shop")
        try files.createSymbolicLink(at: top.appendingPathComponent("checkout"), withDestinationURL: checkout)
        try write("chat", """
        #!/bin/sh
        exec /usr/bin/env -i HOME="$PWD/../home" PATH=/usr/bin:/bin TMPDIR="$TMPDIR" GIT_CONFIG_NOSYSTEM=1 \
            DRIFT_PACKS="$PWD/../checkout/packs" DRIFT_GRAMMARS="$PWD/../checkout/build/grammars" "$PWD/../drift-chat"
        """)
        let wrapper = top.appendingPathComponent("chat")
        for file in [wrapper, runtime] { try files.setAttributes([.posixPermissions: 0o700], ofItemAtPath: file.path) }
        return wrapper
    }

    func addPriceHistory() throws {
        try commit("Show the API version in health checks", at: "2026-11-08T12:00:00+00:00")
        try git("switch", "-q", "-c", "price-sort", "HEAD^", in: api)
        try write("shop-api/app.py", Self.app.replacingOccurrences(
            of: "    return jsonify(catalog.search(term, PAGE_SIZE))",
            with: "    sort = request.args.get(\"sort\", \"popular\")\n    return jsonify(catalog.search(term, PAGE_SIZE, sort))"
        ))
        try write("shop-api/shop/catalog.py", """
        from shop import store


        def search(term, limit, sort="popular"):
            \"\"\"Products whose name matches term.\"\"\"
            rows = store.find_products(term)
            if sort == "price":
                rows.sort(key=lambda row: row["price"])
            else:
                rows.sort(key=lambda row: row["sold"], reverse=True)
            return rows[:limit]

        """)
        try commit("Sort products by price", at: "2026-11-07T12:00:00+00:00")
        try git("switch", "-q", "main", in: api)
        try git("merge", "-q", "--no-ff", "-m", "Merge price sorting into search", "price-sort",
                in: api, date: "2026-11-09T12:00:00+00:00")

        try write("shop-api/tests/test_catalog.py", """
        from unittest.mock import patch

        from shop.catalog import search


        @patch("shop.store.find_products")
        def test_price_sort(find):
            find.return_value = [{"price": 12}, {"price": 8}]
            results = search("mug", 2, sort="price")
            assert results[0]["price"] == 8

        """)
        try commit("Test lowest price first", at: "2026-11-10T12:00:00+00:00")
        let merged = try String(contentsOf: top.appendingPathComponent("shop-api/app.py"), encoding: .utf8)
        try write("shop-api/app.py", merged.replacingOccurrences(of: "PAGE_SIZE = 20", with: "PAGE_SIZE = 50"))
        try commit("Show 50 products per page", at: "2026-11-11T12:00:00+00:00")
    }

    private func commit(_ message: String, at date: String) throws {
        try git("add", "-A", in: api)
        try git("commit", "-q", "-m", message, in: api, date: date)
    }

    @discardableResult
    func git(_ arguments: String..., in folder: String, date: String = "2026-11-06T10:21:00+00:00") throws -> String {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        process.arguments = ["git"] + arguments
        process.currentDirectoryURL = URL(fileURLWithPath: folder)
        process.environment = ProcessInfo.processInfo.environment
            .merging(environment) { _, ours in ours }
            .merging(["GIT_AUTHOR_DATE": date, "GIT_COMMITTER_DATE": date]) { _, ours in ours }
        let (printed, complaint) = (Pipe(), Pipe())
        process.standardOutput = printed
        process.standardError = complaint
        try process.run()
        let said = printed.fileHandleForReading.readDataToEndOfFile()
        let complained = complaint.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        guard process.terminationStatus == 0 else {
            throw RepoFolder.Refused(description: "git \(arguments.joined(separator: " ")): \(String(decoding: complained, as: UTF8.self))")
        }
        return String(decoding: said, as: UTF8.self)
    }

    deinit {
        try? FileManager.default.removeItem(at: top)
    }
}
