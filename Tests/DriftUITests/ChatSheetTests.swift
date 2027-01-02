import AppKit
import Testing
import DriftCore
@testable import DriftUI

@MainActor
@Suite("Chat review and cancellation")
struct ChatSheetTests {
    @Test("Ask, Edit and attached Agent keep the prompt out of chat and require an explicit inspection",
          arguments: ["Ask", "Edit", "Agent"])
    func optionalRequest(mode: String) throws {
        let pane = ChatSheet(root: "/tmp", file: "one.py")
        pane.mode.selectItem(withTitle: mode)
        pane.transcript.string = "Earlier reply"
        pane.prompt.string = "Do this"
        pane.activity.start(theme: .standard, detailed: mode != "Ask")
        #expect(pane.activity.summary.stringValue == "Preparing request")
        let window = try chatWindow(pane, width: 330, height: 460)
        defer { window.close() }
        pane.receive(["activity":["kind":"read","state":"done","path":"one.py"], "activity_detail":"file text"])
        let request = "private instructions\n" + String(repeating: "file contents\n", count: 1000)
        pane.receive(["preview":request, "sharing":"1 file", "path":"one.py","reference":"local only"])
        window.layoutIfNeeded()
        let scroll = try #require(pane.details.enclosingScrollView)
        #expect(pane.scope.stringValue.contains("1 file"))
        #expect(pane.scope.stringValue.contains("GitHub Copilot"))
        #expect(pane.scope.stringValue.contains("Committed excerpts"))
        #expect(!pane.scope.stringValue.contains("private instructions"))
        #expect(scroll.isHidden && pane.details.string.isEmpty)
        #expect(pane.transcript.string == "Earlier reply" && pane.prompt.string == "Do this")
        #expect(pane.activity.model.state == .waiting && pane.activity.elapsed.isHidden)
        #expect(pane.status.stringValue.contains("1 file") && pane.status.stringValue.contains("GitHub Copilot"))
        #expect(!pane.status.stringValue.contains("private"))
        let button = try #require(pane.activity.enabledButton("View request"))
        #expect(button.visibleRect.width > 60)
        #expect(pane.activity.disclosure.bounds.width < 85)
        #expect(abs(button.convert(button.bounds, to: pane.activity).maxX - pane.activity.bounds.maxX) < 6)
        button.performClick(nil)
        window.layoutIfNeeded()
        #expect(!scroll.isHidden && scroll.visibleRect.height > 80 && pane.details.string == request)
        #expect(pane.sendButton.isEnabled && pane.activity.model.state == .waiting)
        try #require(pane.activity.enabledButton("Hide request")).performClick(nil)
        #expect(scroll.isHidden)
        button.performClick(nil)
        pane.send()
        #expect(scroll.isHidden && !pane.sendButton.isEnabled)
        #expect(!pane.transcript.string.contains("private"))
        pane.receive(["activity":["kind":"rules","state":"running","files":["one.py"]]])
        pane.receive(["activity":["kind":"rules","state":"failed"], "activity_detail":"bad line"])
        pane.receive(["preview":"private revision", "sharing":"edits and findings"])
        #expect(scroll.isHidden && pane.sendButton.isEnabled)
        #expect(pane.status.stringValue.contains("findings"))
        try #require(pane.activity.enabledButton("View request")).performClick(nil)
        #expect(pane.details.string == "private revision")
        pane.stop(nil)
        #expect(scroll.isHidden && !pane.sendButton.isEnabled)
        #expect(!pane.view.containsButton("View request"))
        pane.clear()
        #expect(!pane.view.containsButton("View request") && pane.details.string.isEmpty)
    }

    @Test("Workspace steps and revisions keep the history, goal and permissions separate from the full request")
    func optionalWorkspaceRequest() async throws {
        let place = try ShopPlace()
        try place.write("shop-api/app.py", ShopPlace.app)
        let chat = ChatSheet(root: place.api, file: "", helper: try place.demoHelper())
        chat.session = try EngineSession()
        chat.setModels(["demo"])
        chat.model.selectItem(at: 1)
        chat.mode.selectItem(withTitle: "Agent")
        _ = chat.mode.sendAction(chat.mode.action, to: chat.mode.target)
        chat.transcript.string = "First reply\n"
        chat.prompt.string = "Create two modules."
        chat.submit()
        defer { chat.clear() }
        #expect(chat.activity.model.state == .running)
        #expect(chat.composer.isHidden && chat.agentOptions.isHidden)
        try await waitOnMain(seconds: 15) { chat.sendButton.isEnabled || chat.provider.isEnabled }
        try #require(chat.sendButton.isEnabled)
        let goal = chat.transcript.string
        #expect(goal.contains("First reply") && goal.contains("Create two modules."))
        #expect(!goal.contains("Project files") && !goal.contains("PAGE_SIZE"))
        #expect(chat.status.stringValue.contains("GitHub Copilot") && chat.status.stringValue.contains("file names"))
        #expect(chat.details.enclosingScrollView?.isHidden == true)
        try #require(chat.activity.enabledButton("View request")).performClick(nil)
        #expect(chat.details.string.contains("Return a single JSON object"))
        chat.receive(["action":"working","title":"Receiving response","progress":true,"workspace":"raw progress"])
        chat.receive(["action":"working","title":"Reading the proposal…","workspace":"raw brief"])
        #expect(chat.transcript.string == goal && !chat.sendButton.isEnabled)
        chat.receive(["action":"send","title":"Step 2 of 6","workspace":"raw files","details":"next request",
                      "repair_attempt":1,"sharing":"accepted edits and command output"])
        #expect(chat.transcript.string == goal && chat.details.enclosingScrollView?.isHidden == true)
        #expect(chat.status.stringValue.contains("command output") && chat.sendButton.title == "Send for revision")
        try #require(chat.activity.enabledButton("View request")).performClick(nil)
        #expect(chat.details.string == "next request")
        chat.stop(nil)
        #expect(!chat.composer.isHidden && !chat.agentOptions.isHidden)
        #expect(chat.transcript.string == "First reply\n" && chat.prompt.string == "Create two modules.")
    }

    @Test("Live task activity is a separate disclosure and never replaces the conversation or enables approval")
    func activityDisclosure() throws {
        let pane = ChatSheet(root: "/tmp", file: "")
        pane.mode.selectItem(withTitle: "Agent")
        pane.transcript.string = "Original question"
        #expect(!pane.view.containsButton("Activity"))
        pane.receive(["activity":["kind":"read", "state":"running","path":"src/app.py"]])
        try #require(pane.view.containsButton("Activity"))
        #expect(pane.transcript.string == "Original question")
        #expect(!pane.sendButton.isEnabled)
        pane.stop(nil)
        pane.clear()
        #expect(!pane.view.containsButton("Activity"))
    }

    @Test("Activity keeps reads visible across approvals and relates partial approval to the correct file")
    func activityTimeline() throws {
        let pane = ChatSheet(root: "/tmp", file: "")
        pane.mode.selectItem(withTitle: "Agent")
        let panel = pane.activity
        pane.receive(["activity":["kind":"context","state":"done","path":"README.md"]])
        pane.receive(["activity":["kind":"model","state":"running","turn":1]])
        pane.receive(["activity":["kind":"read","state":"running","path":"src/app.py"]])
        pane.receive(["activity":["kind":"read","state":"done","path":"src/app.py"]])
        pane.receive(["action":"send","workspace":"Approve read"])
        #expect(panel.expanded && panel.elapsed.isHidden)
        #expect(panel.model.entries.filter { $0.kind == .read }.count == 1)
        panel.disclosure.performClick(nil)
        #expect(!panel.expanded)
        pane.receive(["activity":["kind":"model","state":"running","turn":2]])
        pane.receive(["activity":["kind":"model","state":"streaming","turn":2]])
        for line in [1, 1, 8, 8] {
            pane.receive(["live":["operation":"edit", "path":"src/app.py","line":line, "rows":[[line,"+","untrusted"]]] as [String:Any]])
        }
        #expect(!panel.expanded)
        #expect(panel.summary.stringValue.contains("src/app.py:8"))
        #expect(panel.model.entries.last { $0.kind == .model }?.label != "Reply received")
        pane.receive(["action":"working","workspace":"","title":"Receiving response","progress":true])
        #expect(!pane.status.stringValue.contains("elapsed"))
        panel.disclosure.performClick(nil)
        #expect(!panel.elapsed.isHidden && panel.model.entries.filter { $0.kind == .draft }.count == 1)
        #expect(panel.summary.stringValue == "1 file read · 1 draft")
        pane.receive(["action":"select","workspace":"Changes","patches":[
            ["id":1, "path":"src/app.py", "kind":"edit", "line":1, "old":"a\n", "new":"A\n"],
            ["id":2, "path":"src/app.py", "kind":"edit", "line":8, "old":"b\n", "new":"B\n"],
        ]])
        pane.review.accept.performClick(nil)
        pane.send()
        let draft = try #require(panel.model.entries.last { $0.kind == .draft })
        #expect(draft.description.contains("1 of 2 kept"))
        guard case .proposal(let checked) = draft.snapshot else { Issue.record("Missing locked changes"); return }
        #expect(checked.ids == [1])
        #expect(checked.sheet.rows.contains { $0.text == "A" })
        #expect(!checked.sheet.rows.contains { $0.text == "B" })
        #expect(!draft.description.contains(":8"))
        pane.receive(["activity":["kind":"rules","state":"running","files":["src/app.py"],"target":"test"]])
        #expect(panel.model.summary.contains("1 of 2"))
        pane.receive(["activity":["kind":"rules","state":"passed"]])
        pane.receive(["activity":["kind":"command","state":"waiting","target":"test"]])
        pane.receive(["action":"run","target":"test","workspace":"Confirm test"])
        #expect(panel.model.entries.last?.state == .waiting && panel.elapsed.isHidden)
        #expect(panel.summary.stringValue.contains("make test"))
        pane.send()
        pane.receive(["activity":["kind":"command","state":"running","target":"test"]])
        #expect(panel.model.summary.contains("make test") && !panel.elapsed.isHidden)
        pane.receive(["activity":["kind":"command","state":"failed","target":"test"]])
        pane.receive(["action":"send","workspace":"Try again","repair_attempt":1])
        #expect(panel.model.entries.last?.state == .failed && panel.elapsed.isHidden)
        #expect(panel.model.entries.filter { $0.kind == .command }.count == 1)
        #expect(!panel.model.entries.contains { $0.description.contains("untrusted") })
        pane.send()
        pane.receive(["activity":["kind":"model","state":"running","turn":3]])
        pane.stop(nil)
        #expect(panel.model.state == .stopped && panel.elapsed.isHidden)
        #expect(panel.model.entries.last?.state == .stopped)
        pane.clear()
        #expect(panel.model.entries.isEmpty)
    }

    @Test("Live updates follow the latest file, respect scrollback and fit in a small window")
    func activityLayout() throws {
        let folder = try TestFolder(["one.py": "x=1"])
        let session = try EngineSession()
        let host = EditorWindowController(document: try EditorDocument.untitled(in: session),
                                          contentSize: NSSize(width: 1080, height: 640))
        let window = try #require(host.window)
        defer { window.close() }
        host.openFolder(try Workspace.open(path: folder.path, in: session))
        host.showChat(nil)
        let pane = try #require(host.chat)
        pane.mode.selectItem(withTitle: "Agent")
        let panel = pane.activity
        let list = panel.list
        func read(_ index: Int) {
            pane.receive(["activity":["kind":"read","state":"done","path":"src/file\(index).py"]])
            window.layoutIfNeeded()
        }
        for index in 1...20 { read(index) }
        #expect(panel.expanded && list.visibleRect.maxY >= list.bounds.height - list.top)
        list.scroll(.zero)
        read(21)
        #expect(list.visibleRect.minY == 0)
        let large = panel.frame.height
        window.setContentSize(NSSize(width: 620, height: 380))
        host.windowDidResize(Notification(name: NSWindow.didResizeNotification))
        window.layoutIfNeeded()
        #expect(panel.frame.height < large)
        #expect(panel.frame.minY >= 0 && panel.frame.maxY <= pane.chatView.bounds.height)
        #expect(pane.chatScroll.frame.height > 0)
        let gridParent = try #require(host.grid.superview)
        let previous = gridParent.subviews
        pane.writing.grid = host.grid
        pane.receive(["live":["operation":"edit","kind":"Editing","path":"one.py","line":1,
                               "rows":[[1,"+","x=2"]]] as [String: Any]])
        window.layoutIfNeeded()
        let overlay = try #require(gridParent.subviews.first { !previous.contains($0) })
        #expect(overlay.layer?.backgroundColor?.alpha == 1)
        #expect(pane.status.stringValue.contains("Draft"))
        pane.stop(nil)
        #expect(!panel.expanded)
        panel.disclosure.performClick(nil)
        #expect(panel.expanded && panel.model.state == .stopped)
    }

    @Test("Activity bounds long tasks and never infers check results from a provider preview")
    func activityLimits() {
        var activity = ChatActivity()
        for index in 1...165 {
            activity.receive(["kind":"read","state":"done","path":"src/file\(index).py"])
        }
        #expect(activity.entries.count == 128)
        activity.preview(["operation":"edit","path":"../outside","line":2])
        activity.preview(["operation":"move","path":"src/old.py","to":"src/new.py","kind":"Checks passed"])
        #expect(activity.entries.count == 128)
        #expect(activity.entries.last?.detail == "src/old.py → src/new.py")
        #expect(!activity.entries.contains { $0.state == .passed || $0.description.contains("outside") })
        activity.finish(.stopped, "Stopped")
        activity.receive(["kind":"rules","state":"passed"])
        #expect(activity.entries.last?.state == .stopped && activity.summary == "Stopped")
    }

    @Test("Activity opens the recorded source and navigates the current review without deciding")
    func activityInspectFile() throws {
        let folder = try TestFolder(["one.py": "changed_on_disk = True\n"])
        let session = try EngineSession()
        let host = EditorWindowController(document: try EditorDocument.untitled(in: session),
                                          contentSize: NSSize(width: 1090, height: 660))
        let window = try #require(host.window)
        defer { window.close() }
        host.openFolder(try Workspace.open(path: folder.path, in: session))
        host.showChat(nil)
        let pane = try #require(host.chat)
        pane.mode.selectItem(withTitle: "Agent")
        pane.transcript.string = "Original chat"
        let panel = pane.activity
        let parent = try #require(host.grid.superview)
        let source = "x = 1\n# committed snapshot\n"
        pane.receive(["activity":["kind":"read","state":"done","path":"one.py"],"activity_detail":source])
        window.layoutIfNeeded()
        let list = panel.list
        let point = list.convert(NSPoint(x: 50, y: list.rowFrame(0).midY), to: nil)
        let click = try #require(NSEvent.mouseEvent(with: .leftMouseDown, location: point, modifierFlags: [],
            timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
        list.mouseDown(with: click)
        window.layoutIfNeeded()
        try #require(parent.containsButton("Close Preview"))
        let close = try #require(parent.enabledButton("Close Preview"))
        #expect(close.frame.width < 130)
        #expect(pane.inspection.source.string == source && !pane.inspection.source.isEditable)
        #expect(pane.inspection.view.frame == host.grid.frame)
        #expect(!list.describe(0).label.contains("committed snapshot"))
        #expect(pane.transcript.string == "Original chat")
        #expect(!pane.sendButton.isEnabled)
        host.showChat(nil)
        #expect(!parent.containsButton("Close Preview"))
        #expect(window.firstResponder === host.editor)
        host.showChat(nil)
        pane.receive(["action":"select","workspace":"Changes","patches":[
            ["id":1,"kind":"edit","path":"one.py","line":1,"old":"x = 1\n","new":"x = 2\n"],
            ["id":2,"kind":"create","path":"two.py","line":1,"old":"","new":"y = 3\n"]]])
        if !panel.expanded { panel.disclosure.performClick(nil) }
        panel.list.choose(2)
        #expect(pane.review.diff.sheet.path == "two.py")
        #expect(!pane.sendButton.isEnabled && pane.review.approval.isEmpty)
        pane.review.acceptFile.performClick(nil)
        panel.list.choose(0)
        #expect(pane.review.isHidden)
        try #require(parent.enabledButton("Close Preview")).performClick(nil)
        #expect(!pane.review.isHidden && pane.review.approval == "2")
        pane.send()
        pane.receive(["activity":["kind":"rules","state":"running","files":["two.py"]]])
        pane.receive(["activity":["kind":"rules","state":"passed"],"activity_detail":"Drift check passed"])
        pane.receive(["action":"apply","workspace":"Save two.py"])
        panel.list.choose(3)
        window.setContentSize(NSSize(width: 620, height: 380))
        host.windowDidResize(Notification(name: NSWindow.didResizeNotification))
        window.layoutIfNeeded()
        #expect(panel.check.text.string.contains("two.py") && !panel.check.text.string.contains("one.py"))
        #expect(panel.check.frame.maxY <= panel.bounds.maxY && panel.check.text.visibleRect.height > 20)
        #expect(pane.chatScroll.frame.height > 0)
        #expect(pane.sendButton.isEnabled && !pane.sendButton.isHiddenOrHasHiddenAncestor)
        try #require(panel.enabledButton("Expand Output")).performClick(nil)
        window.layoutIfNeeded()
        #expect(pane.inspection.view.frame == host.grid.frame)
        #expect(!pane.inspection.source.isEditable && pane.inspection.source.string == panel.check.text.string)
        #expect(pane.review.isHidden && pane.sendButton.isHidden)
        try #require(parent.enabledButton("Close Preview")).performClick(nil)
        #expect(!pane.review.isHidden && !pane.sendButton.isHidden && !panel.check.isHidden)
        panel.list.choose(3)
        pane.stop(nil)
        if !panel.expanded { panel.disclosure.performClick(nil) }
        panel.list.choose(2)
        try #require(parent.containsButton("Close Preview"))
        #expect(pane.inspection.diff.sheet.path == "two.py")
        #expect(pane.inspection.diff.sheet.rows.contains { $0.text == "y = 3" })
        #expect(pane.inspection.diff.onAction == nil)
        #expect(pane.inspection.view.frame == host.grid.frame)
        pane.clear()
        #expect(!parent.containsButton("Close Preview"))
        #expect(try !host.editorDocument.info().dirty)
    }

    @Test("Expanding a check preserves approval and keeps the matching output through revisions")
    func activityInspectCheck() throws {
        let pane = ChatSheet(root: "/tmp", file: "")
        pane.mode.selectItem(withTitle: "Agent")
        let panel = pane.activity
        let list = panel.list
        pane.receive(["activity":["kind":"rules","state":"running","files":["a.py"],"target":"test"]])
        pane.receive(["activity":["kind":"rules","state":"passed"],"activity_detail":"Drift check passed"])
        pane.receive(["activity":["kind":"command","state":"waiting","target":"test"]])
        pane.receive(["action":"run","target":"test","workspace":"Review permission"])
        list.choose(1)
        #expect(pane.sendButton.isEnabled && panel.model.entries.last?.state == .waiting)
        pane.send()
        pane.receive(["activity":["kind":"command","state":"running","target":"test"]])
        let problem = "one.py:10: AssertionError\nExpected 4, got 7"
        pane.receive(["activity":["kind":"command","state":"failed","target":"test"],"activity_detail":problem])
        try #require(panel.containsButton("Copy Output"))
        #expect(panel.check.text.string == problem)
        #expect(!panel.check.text.isEditable)
        #expect(!list.describe(1).label.contains("AssertionError"))
        pane.receive(["action":"send","workspace":"Request a revision","repair_attempt":1])
        #expect(!pane.transcript.string.contains(problem))
        list.choose(1)
        #expect(!panel.containsButton("Copy Output"))
        pane.receive(["activity":["kind":"model","state":"running","turn":2]])
        pane.receive(["activity":["kind":"rules","state":"running","files":["b.py"]]])
        pane.receive(["activity":["kind":"rules","state":"passed"],"activity_detail":"Checked b.py"])
        func key(_ text: String, _ code: UInt16) throws -> NSEvent {
            try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0,
                                         windowNumber: 0, context: nil, characters: text,
                                         charactersIgnoringModifiers: text, isARepeat: false, keyCode: code))
        }
        list.keyDown(with: try key("\r", 36))
        #expect(panel.containsButton("Copy Output"))
        #expect(panel.check.text.string == problem)
        list.choose(3)
        #expect(panel.check.text.string.contains("Checked b.py"))
        panel.check.text.keyDown(with: try key("\u{1b}", 53))
        #expect(panel.check.isHidden)
        pane.clear()
        #expect(!panel.containsButton("Copy Output"))
    }

    @Test("A diagnostic opens the checked line without reading disk or approving the next action")
    func activityJump() throws {
        let folder = try TestFolder(["one.py": "changed on disk\n"])
        let session = try EngineSession()
        let host = EditorWindowController(document: try EditorDocument.untitled(in: session),
                                          contentSize: NSSize(width: 620, height: 380))
        let window = try #require(host.window)
        defer { window.close() }
        host.openFolder(try Workspace.open(path: folder.path, in: session))
        host.showChat(nil)
        let pane = try #require(host.chat)
        let panel = pane.activity
        pane.receive(["activity":["kind":"rules","state":"running","files":["one.py"]]])
        let output = "❌ one.py:14  ·  logging\n../out.py:9"
        pane.receive(["activity":["kind":"rules","state":"failed"],"activity_detail":output,
                      "activity_locations":[
                        ["label":"one.py:14","offset":2,"path":"one.py","first":13,"line":14,"text":"# 🧭\nprint(2)\nend"],
                        ["label":"../out.py:9","offset":25,"path":"../out.py","first":9,"line":9,"text":"outside"]]])
        pane.receive(["check_failed":"Check failed", "repair":true])
        window.layoutIfNeeded()
        let text = panel.check.text
        try #require(text.string.hasPrefix(output))
        let link = try #require(text.textStorage?.attribute(.link, at: 3, effectiveRange: nil))
        #expect(text.textStorage?.attribute(.link, at: 27, effectiveRange: nil) == nil)
        #expect(panel.containsButton("Fix with Agent") && panel.containsButton("Rerun"))
        #expect(panel.check.frame.maxY <= panel.bounds.maxY && text.visibleRect.height > 20)
        let jump = pane.inspection.source
        text.clicked(onLink: link, at: 3)
        window.layoutIfNeeded()
        #expect(jump.string == "# 🧭\nprint(2)\nend" && !jump.isEditable)
        #expect((jump.string as NSString).substring(with: jump.selectedRange()) == "print(2)")
        #expect(pane.sendButton.isEnabled && panel.model.state == .waiting)
        #expect(panel.containsButton("Fix with Agent") && panel.containsButton("Rerun"))
        try #require(panel.enabledButton("Expand Output")).performClick(nil)
        try #require(jump.string.hasPrefix(output))
        let wide = try #require(jump.textStorage?.attribute(.link, at: 3, effectiveRange: nil))
        jump.clicked(onLink: wide, at: 3)
        #expect((jump.string as NSString).substring(with: jump.selectedRange()) == "print(2)")
        pane.stop(nil)
        #expect(!panel.containsButton("Rerun") && !panel.containsButton("Fix with Agent"))
    }

    @Test("A failed check stays available, including a check that could not start")
    func activityCheckError() {
        let pane = ChatSheet(root: "/tmp", file: "")
        pane.mode.selectItem(withTitle: "Agent")
        let panel = pane.activity
        pane.receive(["activity":["kind":"rules","state":"running","files":["src/book.py"]]])
        pane.receive(["error":"Check unavailable or incomplete. Nothing applied."])
        #expect(panel.expanded && panel.model.state == .failed)
        panel.list.choose(0)
        #expect(panel.check.text.string.contains("Check unavailable or incomplete."))
        #expect(panel.check.text.string.contains("src/book.py"))
        panel.list.choose(0)
        #expect(panel.expanded && panel.check.isHidden)
        panel.start(theme: .standard, detailed: true)
        #expect(panel.check.text.string.isEmpty && panel.model.entries.isEmpty)
        pane.receive(["activity":["kind":"command","state":"running","target":"test"]])
        pane.receive(["activity":["kind":"command","state":"skipped","target":"test"],
                      "activity_detail":"make: 'test' is up to date."])
        panel.list.choose(0)
        #expect(panel.check.text.string.contains("up to date") && panel.check.text.string.contains(".PHONY"))
        pane.clear()
    }

    @Test("Workspace command progress is tied to the exact files checked by the real helper", arguments: [false, true])
    func activityCommand(failing: Bool) async throws {
        let place = try ShopPlace()
        try place.write("shop-api/app.py", ShopPlace.app)
        let result = failing ? "@grep -q 'x = 42' first.py && echo 'one file checked' || (echo 'first.py:1: unexpected value' >&2; exit 1)" : "@echo 'one file checked'"
        try place.write("shop-api/Makefile", ".PHONY: test\ntest:\n\t@test -f first.py && test ! -f second.py\n\t\(result)\n")
        try place.git("add", "Makefile", in: place.api)
        try place.git("commit", "-qm", "Check only first", in: place.api)
        let chat = ChatSheet(root: place.api, file: "", helper: try place.demoHelper())
        chat.session = try EngineSession()
        chat.setModels(["demo"])
        chat.model.selectItem(withTitle: "demo")
        chat.mode.selectItem(withTitle: "Agent")
        _ = chat.mode.sendAction(chat.mode.action, to: chat.mode.target)
        let window = try chatWindow(chat, width: 330, height: 380)
        defer { window.close() }
        let target = chat.agentOptions.target
        target.selectItem(withTitle: "make test")
        _ = target.sendAction(target.action, to: target.target)
        chat.prompt.string = "Create two modules."
        chat.preview()
        defer { chat.stop(nil) }
        func ready(_ title: String) async throws {
            try await waitOnMain(seconds: 15) { chat.provider.isEnabled || chat.sendButton.isEnabled }
            try #require(chat.sendButton.title == title && chat.sendButton.isEnabled, "\(chat.status.stringValue)")
        }
        try await ready("Send")
        chat.send()
        try await waitOnMain(seconds: 15) { chat.review.active || chat.provider.isEnabled }
        try #require(chat.review.active)
        chat.review.acceptFile.performClick(nil)
        chat.send()
        try await ready("Run make test")
        let activity = chat.activity
        func visibleNotice() throws {
            window.layoutIfNeeded()
            let notice = chat.status
            let needed = try #require(notice.cell?.cellSize(forBounds: NSRect(x: 0, y: 0, width: notice.frame.width, height: 2000)))
            #expect(notice.frame.height + 1 >= needed.height)
            #expect(chat.view.bounds.contains(notice.convert(notice.bounds, to: chat.view)))
        }
        try visibleNotice()
        #expect(chat.status.stringValue.contains("network") && chat.status.stringValue.contains("Undo"))
        #expect(!chat.transcript.string.contains("temporary copy"))
        #expect(activity.model.entries.last { $0.kind == .rules }?.files == ["first.py"])
        #expect(activity.model.entries.last?.state == .waiting)
        #expect(activity.model.entries.last { $0.files == ["second.py"] }?.description.contains("Excluded") == true)
        let command = try #require(activity.list.entries.lastIndex { $0.kind == .command })
        #expect(activity.list.actions(at: command)?.item(withTitle: "Copy Output") != nil)
        activity.list.choose(command)
        #expect(activity.check.text.string.contains("approval") && !activity.check.copy.isEnabled)
        chat.send()
        if failing {
            try await ready("Send for revision")
            #expect(activity.check.text.string.contains("first.py:1: unexpected value"))
            #expect(!chat.transcript.string.contains("unexpected value"))
            try visibleNotice()
            #expect(chat.status.stringValue.contains("output") && chat.status.stringValue.contains("Fix"))
            #expect(chat.status.stringValue.contains("Rerun"))
            try #require(activity.enabledButton("View request")).performClick(nil)
            #expect(chat.details.string.contains("unexpected value"))
            try #require(activity.enabledButton("Hide request")).performClick(nil)
            #expect(activity.model.entries.last?.state == .failed)
            #expect(!FileManager.default.fileExists(atPath: place.api + "/first.py"))
            let text = activity.check.text
            let position = (text.string as NSString).range(of: "first.py:1").location
            try #require(position != NSNotFound)
            try #require(text.textStorage?.attribute(.link, at: position, effectiveRange: nil) != nil)
            #expect(chat.sendButton.isHidden)
            activity.disclosure.performClick(nil)
            #expect(!chat.sendButton.isHidden && !activity.containsButton("Rerun"))
            activity.disclosure.performClick(nil)
            activity.list.choose(command)
            try #require(activity.enabledButton("Rerun")).performClick(nil)
            try await ready("Run make test")
            #expect(activity.model.entries.filter { $0.kind == .command }.count == 2)
            #expect(activity.model.entries.last?.state == .waiting)
            #expect(chat.sendButton.isHidden)
            try visibleNotice()
            try #require(activity.enabledButton("Run make test")).performClick(nil)
            try await ready("Send for revision")
            let retry = try #require(activity.list.entries.lastIndex { $0.kind == .command })
            activity.list.choose(command)
            #expect(activity.enabledButton("Fix with Agent") == nil && activity.enabledButton("Rerun") == nil)
            activity.list.choose(retry)
            try #require(activity.enabledButton("Fix with Agent")).performClick(nil)
            try await waitOnMain(seconds: 15) { chat.review.active || chat.provider.isEnabled }
            try #require(chat.review.active && !chat.review.locked)
            #expect(chat.review.approval.isEmpty && activity.enabledButton("Rerun") == nil)
            chat.review.acceptFile.performClick(nil)
            try #require(activity.enabledButton("Rerun")).performClick(nil)
            try await ready("Run make test")
            try #require(activity.enabledButton("Run make test")).performClick(nil)
        }
        try await ready("Apply to Disk")
        #expect(!chat.sendButton.isHidden)
        try visibleNotice()
        #expect(chat.status.stringValue.contains("unstaged") && chat.status.stringValue.contains("checkpoint"))
        #expect(!chat.transcript.string.contains("one file checked"))
        #expect(activity.check.text.string.contains("one file checked"))
        #expect(activity.model.entries.filter { $0.state == .passed }.map(\.kind) == (failing
            ? [.rules, .rules, .rules, .command] : [.rules, .command]))
        #expect(activity.enabledButton("Fix with Agent") == nil && activity.enabledButton("Rerun") == nil)
        #expect(activity.elapsed.isHidden && activity.expanded)
        #expect(activity.summary.stringValue.contains("Checks passed"))
        chat.stop(nil)
        #expect(!FileManager.default.fileExists(atPath: place.api + "/first.py"))
    }

    @Test("Review starts with no implicit approvals and accepts hunks or files without typing IDs")
    func visualReview() throws {
        let pane = ChatSheet(root: "/tmp", file: "")
        pane.receive(["review": "Proposed replacements", "patches": [
            ["id":1, "path":"one.py", "kind":"edit", "line":1, "old":"a\n", "new":"A\n"],
            ["id":2, "path":"one.py", "kind":"edit", "line":8, "old":"b\n", "new":"B\n"],
            ["id":3, "path":"two.py", "kind":"edit", "line":2, "old":"c\n", "new":"C\n"],
        ]])
        #expect(pane.sendButton.title == "Check")
        try #require(!pane.sendButton.isEnabled)
        #expect(pane.view.containsButton("Accept All") && pane.view.containsButton("Reject All"))
        let review = pane.review
        #expect(pane.selection.isHidden && pane.composer.isHidden)
        #expect(review.diff.sheet.path == "one.py")
        #expect(review.diff.sheet.hunks.count == 2)
        #expect(review.diff.sheet.rows.contains { $0.kind == .added && $0.text == "B" && $0.new == 8 })
        review.acceptFile.performClick(nil)
        #expect(review.approval == "1 2")
        let second = try #require(review.diff.sheet.hunks.last)
        let row = try #require(review.diff.sheet.row(of: second))
        review.diff.click(at: CGPoint(x: 10, y: review.diff.rowFrame(row).midY))
        review.reject.performClick(nil)
        #expect(review.approval == "1" && pane.sendButton.isEnabled)
        review.files.choose(1)
        #expect(review.diff.sheet.path == "two.py")
        review.accept.performClick(nil)
        #expect(review.approval == "1 3")
        review.rejectFile.performClick(nil)
        #expect(review.approval == "1")
        pane.view.enabledButton("Accept All")?.performClick(nil)
        #expect(review.approval == "1 2 3")
        pane.view.enabledButton("Reject All")?.performClick(nil)
        #expect(review.approval.isEmpty && !pane.sendButton.isEnabled)
        review.files.choose(0)
        review.accept.performClick(nil)
        pane.send()
        #expect(review.locked && review.approval == "1")
        #expect(review.files.rowCount == 1 && review.diff.sheet.hunks.count == 1)
        #expect(!review.diff.sheet.rows.contains { $0.text == "B" })
        #expect(!review.reject.isEnabled && !pane.sendButton.isEnabled)
        pane.receive(["checked": "Passed"])
        #expect(pane.sendButton.isEnabled && pane.sendButton.title == "Apply")
        pane.stop(nil)
        #expect(!review.active && !pane.composer.isHidden && !pane.sendButton.isEnabled)
    }

    @Test("Line numbers follow insertions until the user excludes them from Check")
    func visualReviewLineNumbers() throws {
        var review = try #require(ChatReview([
            ["id":1, "path":"app.py", "kind":"edit", "line":9, "old":"x\n", "new":"y\n"],
            ["id":2, "path":"app.py", "kind":"edit", "line":2, "old":"", "new":"first\nsecond\n"],
        ]))
        let proposed = try #require(review.files.first?.sheet)
        #expect(proposed.rows.contains { $0.kind == .added && $0.text == "y" && $0.new == 11 })
        review.decide(.rejected, ids: [2])
        review.decide(.accepted, ids: [1])
        let accepted = try #require(review.acceptedOnly.files.first?.sheet)
        #expect(accepted.rows.contains { $0.kind == .added && $0.text == "y" && $0.new == 9 })
    }

    @Test("Nearby changes never appear as unchanged context in one another")
    func visualReviewAdjacent() throws {
        let review = try #require(ChatReview([
            ["id":1, "path":"app.py", "kind":"edit", "line":1, "old":"a\n", "new":"A\n", "trailing":"b\nc\n"],
            ["id":2, "path":"app.py", "kind":"edit", "line":2, "old":"b\n", "new":"B\n", "leading":"a\n", "trailing":"c\n"],
        ]))
        let rows = try #require(review.files.first?.sheet.rows)
        #expect(rows.filter { $0.kind == .context }.map(\.text) == ["c"])
    }

    @Test("A workspace selection survives hiding chat, locks before checks and resets for repair")
    func visualWorkspaceReview() throws {
        let folder = try TestFolder(["one.py": "x=1"])
        let session = try EngineSession()
        let host = EditorWindowController(document: try EditorDocument.untitled(in: session),
                                          contentSize: NSSize(width: 1080, height: 640))
        let window = try #require(host.window)
        defer { window.close() }
        host.openFolder(try Workspace.open(path: folder.path, in: session))
        host.showChat(nil)
        let pane = try #require(host.chat)
        let review = pane.review
        pane.mode.selectItem(withTitle: "Agent")
        let proposal: [String: Any] = ["action":"select", "workspace":"Two files", "patches":[
            ["id":1,"kind":"move","path":"a.py","line":1,"old":"","new":"","to":"src/a.py"],
            ["id":2,"kind":"edit","path":"one.py","line":1,"old":"x=1\n","new":"x=2\n"],
            ["id":3,"kind":"edit","path":"one.py","line":5,"old":"a\n","new":"b"],
        ]]
        pane.receive(proposal)
        window.layoutIfNeeded()
        #expect(review.preview.frame == host.grid.frame && review.preview.window === window)
        #expect(review.diff.sheet.rows.contains { $0.text.contains("src/a.py") })
        #expect(!pane.sendButton.isEnabled)
        func key(_ text: String, _ code: UInt16) throws -> NSEvent {
            try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0,
                                          windowNumber: 0, context: nil, characters: text,
                                          charactersIgnoringModifiers: text, isARepeat: false, keyCode: code))
        }
        let space = try key(" ", 49)
        let down = try key(String(UnicodeScalar(UInt16(NSDownArrowFunctionKey))!), 125)
        review.files.keyDown(with: space)
        review.files.keyDown(with: down)
        review.files.keyDown(with: try key("\r", 36))
        #expect(window.firstResponder === review.diff)
        review.diff.keyDown(with: down)
        review.diff.keyDown(with: space)
        #expect(review.approval == "1 3")
        #expect(review.diff.sheet.rows.contains { $0.text.contains("No newline") })
        review.diff.keyDown(with: try key("\u{1b}", 53))
        #expect(window.firstResponder === review.files)
        host.showChat(nil)
        #expect(review.preview.superview == nil)
        host.showChat(nil)
        #expect(review.preview.window === window && review.approval == "1 3")
        window.setContentSize(NSSize(width: 620, height: 380))
        host.windowDidResize(Notification(name: NSWindow.didResizeNotification))
        window.layoutIfNeeded()
        #expect(review.preview.frame == host.grid.frame)
        #expect(review.accept.window === window && !review.accept.isHiddenOrHasHiddenAncestor)
        #expect(review.reject.convert(review.reject.bounds, to: review.preview).maxX <= review.preview.bounds.maxX)
        pane.send()
        pane.receive(["action":"check","workspace":"Project approval"])
        #expect(pane.sendButton.isEnabled && review.locked)
        review.files.keyDown(with: space)
        #expect(review.approval == "1 3")
        pane.receive(["action":"send","workspace":"Retry","repair_attempt":1])
        #expect(!review.active && review.preview.superview == nil)
        pane.receive(proposal)
        #expect(!review.locked && review.approval.isEmpty && !pane.sendButton.isEnabled)
        pane.configure(.local, port: 8080)
        #expect(!review.active && review.preview.superview == nil)
    }

    @Test("Workspace Agent writes just the accepted file after review, check and explicit disk approval")
    func visualWorkspaceApply() async throws {
        let place = try ShopPlace()
        try place.write("shop-api/app.py", ShopPlace.app)
        let chat = ChatSheet(root: place.api, file: "", helper: try place.demoHelper())
        let session = try EngineSession()
        chat.session = session
        chat.setModels(["demo"])
        chat.model.selectItem(withTitle: "demo")
        chat.mode.selectItem(withTitle: "Agent")
        _ = chat.mode.sendAction(chat.mode.action, to: chat.mode.target)
        chat.prompt.string = "Create two modules."
        chat.preview()
        defer { chat.stop(nil) }
        func ready(_ title: String) async throws {
            try await waitOnMain(seconds: 15) { chat.provider.isEnabled || chat.sendButton.isEnabled }
            try #require(chat.sendButton.title == title && chat.sendButton.isEnabled, "\(chat.status.stringValue)")
        }
        try await ready("Send")
        chat.send()
        try await waitOnMain(seconds: 15) { chat.review.active || chat.provider.isEnabled || chat.sendButton.isEnabled }
        try #require(chat.review.files.rowCount == 2, "\(chat.status.stringValue)")
        #expect(chat.review.files.actions(at: 0)?.item(withTitle: "Accept File") != nil)
        #expect(chat.review.files.actions(at: 1)?.item(withTitle: "Reject File") != nil)
        #expect(!chat.sendButton.isEnabled)
        chat.review.acceptFile.performClick(nil)
        chat.review.files.choose(1)
        chat.review.rejectFile.performClick(nil)
        chat.send()
        try await ready("Apply to Disk")
        #expect(chat.review.locked && chat.review.files.rowCount == 1)
        #expect(chat.transcript.string.components(separatedBy: "Create two modules.").count == 2)
        let accepted = place.api + "/first.py"
        #expect(!FileManager.default.fileExists(atPath: accepted))
        chat.send()
        try await waitOnMain(seconds: 15) { chat.provider.isEnabled }
        #expect(!chat.review.active)
        #expect(chat.transcript.string.components(separatedBy: "Create two modules.").count == 2)
        #expect(try String(contentsOfFile: accepted, encoding: .utf8) == "x = 1\n")
        #expect(!FileManager.default.fileExists(atPath: place.api + "/second.py"))
        #expect(try place.git("diff", "--cached", "--name-only", in: place.api).isEmpty)
    }

    @Test("Workspace options disclose one group and keep choices until a new chat")
    func workspaceOptions() throws {
        _ = NSApplication.shared
        let pane = ChatSheet(root: "/tmp", file: "")
        let options = pane.agentOptions
        #expect(options.isHidden)
        pane.mode.selectItem(withTitle: "Agent")
        _ = pane.mode.sendAction(pane.mode.action, to: pane.mode.target)
        #expect(!options.isHidden)
        #expect(pane.prompt.accessibilityLabel()?.contains("Return to review") == true)
        #expect(options.files.accessibilityLabel() == "File changes, Create & edit")
        #expect(options.files.value.stringValue == "Create & edit")
        #expect(options.checks.value.stringValue == "Drift rules · Offer revisions")
        #expect(options.filePanel.isHidden && options.checkPanel.isHidden)
        #expect(options.target.itemTitles == ["No command", "make build", "make test", "make lint"])
        #expect(options.repair.state == .on)
        options.files.performClick(nil)
        #expect(!options.filePanel.isHidden && options.checkPanel.isHidden)
        #expect(options.files.isAccessibilityExpanded())
        options.choices[2].performClick(nil)
        #expect(options.files.value.stringValue.contains("delete"))
        #expect(options.choices.filter { $0.state == .on }.count == 1)
        options.checks.performClick(nil)
        #expect(options.filePanel.isHidden && !options.checkPanel.isHidden)
        #expect(!options.files.isAccessibilityExpanded() && options.checks.isAccessibilityExpanded())
        options.target.selectItem(withTitle: "make test")
        _ = options.target.sendAction(options.target.action, to: options.target.target)
        options.repair.performClick(nil)
        #expect(options.checks.value.stringValue == "Drift + make test · Stop on failure")
        #expect(options.selection.fields["task"] as? String == "test")
        #expect(options.selection.fields["access"] as? String == "manage")
        options.files.performClick(nil)
        options.choices[0].performClick(nil)
        #expect(options.checks.value.stringValue == "No changes to check")
        #expect(!options.checks.isEnabled && !options.target.isEnabled && !options.repair.isEnabled)
        #expect(options.selection.fields["task"] as? String == "")
        #expect(options.selection.fields["access"] as? String == "read")
        #expect(options.undo.isEnabled)
        options.choices[1].performClick(nil)
        #expect(options.checks.isEnabled && options.selection.target == .test && !options.selection.repair)
        #expect(pane.textView(pane.prompt, doCommandBy: #selector(NSResponder.cancelOperation(_:))))
        #expect(options.filePanel.isHidden && options.checkPanel.isHidden)
        options.scope.stringValue = "src"
        pane.file.stringValue = "a.py"
        pane.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: pane.file))
        #expect(options.isHidden && pane.view.containsButton("Review"))
        #expect(pane.prompt.accessibilityLabel()?.contains("Return to review") == false)
        pane.clear()
        #expect(options.selection == AgentOptions() && options.scope.stringValue.isEmpty)
        #expect(options.repair.state == .on && options.target.indexOfSelectedItem == 0)
        pane.receive(["handoff":"Plan", "scope":"a.py"])
        pane.mode.selectItem(withTitle: "Agent")
        _ = pane.mode.sendAction(pane.mode.action, to: pane.mode.target)
        #expect(options.isHidden)
    }

    @Test("Agent summaries and explanations wrap at the minimum dock width")
    func workspaceOptionsLayout() throws {
        _ = NSApplication.shared
        let pane = ChatSheet(root: "/tmp", file: "")
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 330, height: 560),
                              styleMask: .titled, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.close() }
        let host = try #require(window.contentView)
        host.addSubview(pane.view)
        NSLayoutConstraint.activate([
            pane.view.leadingAnchor.constraint(equalTo: host.leadingAnchor),
            pane.view.trailingAnchor.constraint(equalTo: host.trailingAnchor),
            pane.view.topAnchor.constraint(equalTo: host.topAnchor),
            pane.view.bottomAnchor.constraint(equalTo: host.bottomAnchor)
        ])
        pane.mode.selectItem(withTitle: "Agent")
        _ = pane.mode.sendAction(pane.mode.action, to: pane.mode.target)
        let options = pane.agentOptions
        window.layoutIfNeeded()
        let help = options.scope.hint
        #expect(help.stringValue.contains("entire checkout"))
        #expect(help.isHidden)
        #expect(window.makeFirstResponder(options.scope))
        #expect(!help.isHidden)
        #expect(window.makeFirstResponder(pane.prompt))
        #expect(help.isHidden)
        let collapsed = options.frame.height
        options.files.performClick(nil)
        options.choices[2].performClick(nil)
        func check(_ view: NSView) {
            guard !view.isHidden else { return }
            if let label = view as? NSTextField, !label.isEditable {
                #expect(label.bounds.width > 0)
                let size = label.cell?.cellSize(forBounds: NSRect(x: 0, y: 0, width: label.bounds.width, height: 1000))
                #expect(label.bounds.height + 1 >= (size?.height ?? 0), "\(label.stringValue)")
            }
            for child in view.subviews { check(child) }
        }
        window.layoutIfNeeded()
        #expect(options.frame.height > collapsed)
        check(options)
        options.checks.performClick(nil)
        options.target.selectItem(withTitle: "make build")
        _ = options.target.sendAction(options.target.action, to: options.target.target)
        window.layoutIfNeeded()
        #expect(options.frame.width <= 306)
        check(options)
        options.configure(visible: true, enabled: false)
        #expect(options.checkPanel.isHidden && !options.files.isEnabled && !options.undo.isEnabled)
    }

    @Test("Workspace Agent starts with a review, and labels each approval separately")
    func workspaceDecisions() {
        let pane = ChatSheet(root: "/tmp", file: "")
        pane.mode.selectItem(withTitle: "Agent")
        _ = pane.mode.sendAction(pane.mode.action, to: pane.mode.target)
        #expect(pane.view.containsButton("Review request"))
        pane.receive(["action":"send", "workspace":"Check failed", "repair_attempt":1])
        #expect(pane.sendButton.title == "Send for revision")
        pane.receive(["action":"run", "workspace":"Review command", "target":"test"])
        #expect(pane.sendButton.title == "Run make test")
        pane.receive(["action":"apply", "workspace":"Review files"])
        #expect(pane.sendButton.title == "Apply to Disk")
        pane.stop(nil)
        #expect(!pane.sendButton.isEnabled)
    }

    @Test("Rules in the sidebar preserve the draft and wait for human review")
    func rulesSidebar() async throws {
        let root = try TestFolder([:])
        let script = URL(fileURLWithPath: root.path).appendingPathComponent("fixture")
        let stub = #"""
        #!/bin/sh
        read -r draft || exit 1
        echo '{"report":"Logging methods","choices":["logging · lib.py::log"]}'
        read -r choice || exit 2
        echo '{"proposal":"One exception","written":"reviewed","place":"lib.py::log","capability":"logging","blocking":["abc"],"uncertain":[]}'
        """#
        try Data(stub.utf8).write(to: script)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
        let sheet = ChatSheet(root: root.path, file: "", helper: script)
        sheet.prompt.string = "unsent"
        func click(_ title: String) throws {
            func find(_ view: NSView) -> NSButton? {
                if let b = view as? NSButton, b.title == title { return b }
                for child in view.subviews { if let b = find(child) { return b } }
                return nil
            }
            try #require(find(sheet.view)).performClick(nil)
        }
        try click("Rules")
        #expect(sheet.prompt.isHiddenOrHasHiddenAncestor)
        try await waitOnMain(seconds: 3) { sheet.view.containsButton("Simulate") }
        try click("Simulate")
        try await waitOnMain(seconds: 3) { sheet.view.containsButton("Review in Rules") }
        try click("Back to Chat")
        #expect(!sheet.prompt.isHiddenOrHasHiddenAncestor)
        #expect(sheet.prompt.string == "unsent")
    }

    @Test("History sharing is scoped to a single Ask and cancels with Stop")
    func searchSession() async throws {
        let root = try TestFolder([:])
        let script = URL(fileURLWithPath: root.path).appendingPathComponent("fixture")
        let stub = #"""
        #!/bin/sh
        read -r draft || exit 1
        printf '%s' "$draft" > request
        case "$draft" in
            *'"new"'*) echo '{"log":{"action":"new","id":7}}'; exit 0 ;;
        esac
        echo '{"preview":"payload","path":"","matches":1}'
        read -r reply || exit 1
        [ "$reply" = send ] || exit 2
        echo '{"event":{"text":"Result"}}'
        echo '{"event":"done","chat_id":7}'
        """#
        try Data(stub.utf8).write(to: script)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
        let sheet = ChatSheet(root: root.path, file: "", helper: script)
        sheet.setModels(["fixture"])
        sheet.model.selectItem(at: 1)
        func button(_ view: NSView, _ title: String) -> NSButton? {
            if let b = view as? NSButton, b.title == title { return b }
            for child in view.subviews {
                if let b = button(child, title) { return b }
            }
            return nil
        }
        let new = try #require(button(sheet.view, "New Chat"))
        new.performClick(nil)
        try await waitOnMain(seconds: 3) { sheet.provider.isEnabled }
        let recall = try #require(button(sheet.view, "Share matching chats with next Ask"))
        recall.state = .on
        sheet.prompt.string = "Search for tulips"
        sheet.preview()
        try await waitOnMain(seconds: 3) { sheet.sendButton.isEnabled }
        sheet.stop(nil)
        #expect(recall.state == .off)
        recall.state = .on
        sheet.submit()
        try await waitOnMain(seconds: 3) { sheet.provider.isEnabled }
        let data = try Data(contentsOf: script.deletingLastPathComponent().appendingPathComponent("request"))
        let request = try #require(JSONSerialization.jsonObject(with: data) as? [String: Any])
        #expect(request["chat_id"] as? Int == 7)
        #expect(request["save_chat"] as? Bool == true)
        #expect(request["search_history"] as? Bool == true)
        #expect(sheet.history.turns.isEmpty)
        #expect(recall.state == .off)
        #expect(sheet.transcript.string.contains("History · 1 match"))
        let transcript = sheet.transcript.string
        sheet.prompt.string = "Unsent draft"
        sheet.attach("example.rb")
        try Data("#!/bin/sh\nread -r request\necho '{\"error\":\"History unavailable\"}'\n".utf8).write(to: script)
        new.performClick(nil)
        try await waitOnMain(seconds: 3) { sheet.provider.isEnabled }
        #expect(sheet.status.stringValue.contains("History unavailable"))
        #expect(sheet.transcript.string == transcript && sheet.prompt.string == "Unsent draft")
        #expect(sheet.file.stringValue == "example.rb")
        try Data(stub.utf8).write(to: script)
        new.performClick(nil)
        try await waitOnMain(seconds: 3) { sheet.provider.isEnabled }
        #expect(sheet.transcript.string.isEmpty && sheet.prompt.string.isEmpty && sheet.file.stringValue.isEmpty)
    }

    @Test("Pasted lists and code stay left aligned on send and when reopening a session")
    func pastedQuestionAlignment() throws {
        let pane = ChatSheet(root: "/tmp", file: "")
        pane.setModels(["fixture"])
        pane.model.selectItem(at: 1)
        let question = "Dashboard\n\n- Add a chart\n- Add a filter\n    draw(data)"
        let board = NSPasteboard.withUniqueName()
        defer { board.releaseGlobally() }
        try #require(board.setString(question, forType: .string))
        try #require(pane.prompt.readSelection(from: board, type: .string))
        #expect(pane.prompt.string == question)
        #expect(pane.prompt.alignment == .left)
        func checkMessage() throws {
            let text = pane.transcript.attributedString()
            #expect(text.string.contains(question))
            for line in ["You", "Dashboard", "- Add a filter", "    draw(data)"] {
                let at = (text.string as NSString).range(of: line).location
                try #require(at != NSNotFound)
                let style = try #require(text.attribute(.paragraphStyle, at: at, effectiveRange: nil) as? NSParagraphStyle)
                #expect(style.alignment == .left)
            }
        }
        pane.receive(["preview": "internal", "path": ""])
        pane.send()
        try checkMessage()
        pane.receive(["event": ["text": "Done"]])
        pane.receive(["event": "done"])
        pane.receive(["log": ["action": "open", "id": 41, "archived": false, "turns": [
            ["user": question, "assistant": "Done", "model": "fixture", "provider": "copilot", "plain": true]
        ]]])
        try checkMessage()
    }

    @Test("The question's bubble holds its own lines only, and stays put when the reply starts",
          arguments: ["hola", "Dashboard\n\n- Add a chart\n    draw(data)"])
    func questionBubble(question: String) throws {
        _ = NSApplication.shared
        let pane = ChatSheet(root: "/tmp", file: "")
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 360, height: 560),
                              styleMask: .titled, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.close() }
        let host = try #require(window.contentView)
        host.addSubview(pane.view)
        NSLayoutConstraint.activate([
            pane.view.leadingAnchor.constraint(equalTo: host.leadingAnchor),
            pane.view.trailingAnchor.constraint(equalTo: host.trailingAnchor),
            pane.view.topAnchor.constraint(equalTo: host.topAnchor),
            pane.view.bottomAnchor.constraint(equalTo: host.bottomAnchor)
        ])
        pane.setModels(["fixture"])
        pane.model.selectItem(at: 1)
        let text = pane.transcript
        let layout = try #require(text.layoutManager)
        let container = try #require(text.textContainer)
        // The rows painted in a column right of these short lines: only the bubble.
        func painted(in rect: NSRect) throws -> ClosedRange<CGFloat>? {
            let image = try #require(text.bitmapImageRepForCachingDisplay(in: rect))
            text.cacheDisplay(in: rect, to: image)
            let scale = CGFloat(image.pixelsHigh) / rect.height
            let rows = (0..<image.pixelsHigh).filter {
                (image.colorAt(x: image.pixelsWide / 2, y: $0)?.alphaComponent ?? 0) > 0.05
            }
            guard let first = rows.first, let last = rows.last else { return nil }
            return (rect.minY + CGFloat(first) / scale)...(rect.minY + CGFloat(last + 1) / scale)
        }
        func bubble() throws -> ClosedRange<CGFloat> {
            window.layoutIfNeeded()
            layout.ensureLayout(for: container)
            let column = NSRect(x: text.bounds.maxX - 60, y: 0, width: 20, height: text.bounds.height)
            return try #require(try painted(in: column))
        }
        func line(_ word: String) throws -> NSRect {
            let at = (text.string as NSString).range(of: word)
            try #require(at.location != NSNotFound)
            let glyphs = layout.glyphRange(forCharacterRange: at, actualCharacterRange: nil)
            let baseline = layout.lineFragmentRect(forGlyphAt: glyphs.location, effectiveRange: nil).minY
                + layout.location(forGlyphAt: glyphs.location).y + text.textContainerOrigin.y
            let font = try #require(text.textStorage?.attribute(.font, at: at.location, effectiveRange: nil) as? NSFont)
            return NSRect(x: 0, y: baseline - font.ascender, width: 1, height: font.ascender - font.descender)
        }
        pane.prompt.string = question
        pane.receive(["preview": "internal", "path": ""])
        pane.send()
        let sent = try bubble()
        pane.receive(["event": ["text": "Hello"]])
        let replied = try bubble()
        #expect(abs(sent.lowerBound - replied.lowerBound) < 1 && abs(sent.upperBound - replied.upperBound) < 1,
                "\(sent) then \(replied)")
        let lines = question.split(separator: "\n").map(String.init)
        let first = try line(#require(lines.first)), last = try line(#require(lines.last))
        #expect(replied.lowerBound <= first.minY && replied.upperBound >= last.maxY)
        #expect(try replied.lowerBound >= line("You").maxY)
        #expect(try replied.upperBound <= line("Drift").minY)
        // AppKit repaints strips: the padding alone must paint as it did.
        for y in [replied.lowerBound + 0.5, replied.upperBound - 2.5] {
            let strip = NSRect(x: text.bounds.maxX - 60, y: y, width: 20, height: 2)
            #expect(try painted(in: strip) != nil, "padding at \(y)")
        }
    }

    @Test("Opening a session restores visible replies and only ordinary matching context")
    func sessions() {
        let sheet = ChatSheet(root: "/tmp", file: "")
        sheet.setModels(["fixture"])
        sheet.model.selectItem(at: 1)
        sheet.receive(["log": ["action": "open", "id": 41, "archived": false, "turns": [
            ["user": "First", "assistant": "Hello", "model": "fixture", "provider": "copilot", "plain": true],
            ["user": "Second", "assistant": "Result", "references": "History · 1 match", "model": "fixture", "provider": "copilot", "plain": false]
        ]]])
        #expect(sheet.transcript.string.contains("Hello"))
        #expect(sheet.transcript.string.contains("History · 1 match"))
        #expect(sheet.history.turns.count == 1)
        sheet.receive(["log": ["action": "new", "id": 42]])
        #expect(sheet.transcript.string.isEmpty)
        #expect(sheet.history.turns.isEmpty)
    }

    private func chatWindow(_ pane: ChatSheet, width: CGFloat, height: CGFloat) throws -> NSWindow {
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: width, height: height),
                              styleMask: [.titled, .resizable], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let host = try #require(window.contentView)
        host.addSubview(pane.view)
        NSLayoutConstraint.activate([
            pane.view.leadingAnchor.constraint(equalTo: host.leadingAnchor),
            pane.view.trailingAnchor.constraint(equalTo: host.trailingAnchor),
            pane.view.topAnchor.constraint(equalTo: host.topAnchor),
            pane.view.bottomAnchor.constraint(equalTo: host.bottomAnchor)
        ])
        pane.focus()
        window.layoutIfNeeded()
        return window
    }

    @Test("The composer wraps paragraphs, reflows with the sidebar and keeps the insertion point visible")
    func paragraphComposer() throws {
        _ = NSApplication.shared
        let pane = ChatSheet(root: "/tmp", file: "")
        let window = try chatWindow(pane, width: 330, height: 620)
        defer { window.close() }
        let prompt = pane.prompt
        let scroll = try #require(prompt.enclosingScrollView)
        let layout = try #require(prompt.layoutManager)
        let container = try #require(prompt.textContainer)
        let line = layout.defaultLineHeight(for: try #require(prompt.font))
        let margins = 2 * prompt.textContainerInset.height
        func visibleHeight() -> CGFloat {
            window.layoutIfNeeded()
            let rect = prompt.firstRect(forCharacterRange: prompt.selectedRange(), actualRange: nil)
            let caret = prompt.convert(window.convertFromScreen(rect), from: nil)
            #expect(caret.height > 0)
            #expect(prompt.visibleRect.contains(CGPoint(x: caret.midX, y: caret.midY)))
            #expect(prompt.frame.width <= scroll.contentSize.width + 1)
            #expect(scroll.contentView.bounds.minX == 0)
            #expect(pane.view.bounds.contains(scroll.convert(scroll.bounds, to: pane.view)))
            let box = pane.composer
            #expect(box.bounds.contains(scroll.convert(scroll.bounds, to: box)))
            return scroll.contentSize.height
        }

        let initial = visibleHeight()
        #expect(initial >= 3 * line + margins)
        let paragraph = String(repeating: "Please explain how the message editor handles long drafts. ", count: 4)
        prompt.insertText(paragraph, replacementRange: prompt.selectedRange())
        let narrow = visibleHeight()
        #expect(narrow > initial)
        #expect(narrow >= layout.usedRect(for: container).maxY + margins)
        window.setContentSize(NSSize(width: 610, height: 620))
        #expect(visibleHeight() < narrow)
        window.setContentSize(NSSize(width: 330, height: 620))
        #expect(visibleHeight() == narrow)
        prompt.insertText("\n", replacementRange: prompt.selectedRange())
        #expect(visibleHeight() > narrow)

        let long = String(repeating: "veryLongFilename", count: 100) + "\n" + paragraph
        prompt.insertText(long, replacementRange: prompt.selectedRange())
        let capped = visibleHeight()
        #expect(capped > narrow && capped <= 10 * line + margins)
        #expect(prompt.visibleRect.minY > 0)
        let top = prompt.visibleRect.minY - prompt.textContainerOrigin.y
        let first = layout.glyphIndex(for: CGPoint(x: 8, y: top), in: container)
        #expect(layout.lineFragmentRect(forGlyphAt: first, effectiveRange: nil).minY == top)
        window.setContentSize(NSSize(width: 610, height: 620))
        #expect(visibleHeight() == capped)
        window.setContentSize(NSSize(width: 330, height: 620))
        #expect(visibleHeight() == capped)

        // Even with Agent options above it the draft and submit button stay on screen.
        window.setContentSize(NSSize(width: 330, height: 360))
        let short = visibleHeight()
        #expect(pane.view.bounds.height == 360)
        #expect(short <= 120)
        #expect((short - margins).truncatingRemainder(dividingBy: line) == 0)
        pane.mode.selectItem(withTitle: "Agent")
        _ = pane.mode.sendAction(pane.mode.action, to: pane.mode.target)
        #expect(visibleHeight() == short)
        let review = try #require(pane.view.enabledButton("Review request"))
        #expect(pane.view.bounds.contains(review.convert(review.bounds, to: pane.view)))
        #expect(prompt.string == paragraph + "\n" + long)
        pane.clear()
        #expect(visibleHeight() == initial)
        #expect(!pane.placeholder.isHidden)
    }

    @Test("Empty chat wraps inside the viewport and the placeholder follows the typing origin")
    func emptyLayout() throws {
        _ = NSApplication.shared
        let pane = ChatSheet(root: "/tmp", file: "")
        let window = try chatWindow(pane, width: 424, height: 780)
        defer { window.close() }
        let welcome = pane.welcome
        let hint = pane.placeholder
        let viewport = try #require(pane.transcript.enclosingScrollView?.contentView)
        let container = try #require(pane.prompt.textContainer)
        for size in [NSSize(width: 424, height: 780), NSSize(width: 330, height: 460),
                     NSSize(width: 570, height: 620), NSSize(width: 360, height: 620)] {
            window.setContentSize(size)
            window.layoutIfNeeded()
            let frame = welcome.convert(welcome.bounds, to: viewport)
            #expect(abs(frame.midX - viewport.bounds.midX) <= 1)
            #expect(abs(frame.midY - viewport.bounds.midY) <= 1)
            #expect(frame.width <= viewport.bounds.width - 40)
            let needed = try #require(welcome.cell?.cellSize(forBounds: NSRect(x: 0, y: 0, width: frame.width, height: 1000)))
            #expect(frame.height + 1 >= needed.height)
            let box = try #require(hint.superview).convert(hint.alignmentRect(forFrame: hint.frame), to: pane.prompt)
            let origin = pane.prompt.textContainerOrigin
            #expect(abs(box.minX - origin.x - container.lineFragmentPadding) <= 1)
            #expect(abs(box.minY - origin.y) <= 1)
            #expect(hint.font == pane.prompt.font)
            #expect(!welcome.isHidden && !hint.isHidden)
        }
        pane.prompt.insertText("hello", replacementRange: NSRange(location: 0, length: 0))
        #expect(hint.isHidden)
        pane.receive(["event": ["text": "Welcome"]])
        #expect(welcome.isHidden)
        pane.clear()
        #expect(!welcome.isHidden && !hint.isHidden)
    }

    @Test("Scrolling up pauses reply following through streaming and completion")
    func readEarlierLines() throws {
        _ = NSApplication.shared
        let pane = ChatSheet(root: "/tmp", file: "")
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 360, height: 560),
                              styleMask: .titled, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.close() }
        let host = try #require(window.contentView)
        host.addSubview(pane.view)
        NSLayoutConstraint.activate([
            pane.view.leadingAnchor.constraint(equalTo: host.leadingAnchor),
            pane.view.trailingAnchor.constraint(equalTo: host.trailingAnchor),
            pane.view.topAnchor.constraint(equalTo: host.topAnchor),
            pane.view.bottomAnchor.constraint(equalTo: host.bottomAnchor)
        ])
        pane.setModels(["fixture"])
        pane.model.selectItem(at: 1)
        pane.prompt.string = "Question"
        pane.receive(["preview": "internal", "path": ""])
        pane.send()
        window.layoutIfNeeded()
        let clip = try #require(pane.transcript.enclosingScrollView?.contentView)
        let lines = (1...120).map { "Paragraph \($0)" }.joined(separator: "\n\n")
        pane.receive(["event": ["text": lines]])
        window.layoutIfNeeded()
        #expect(clip.bounds.minY > 200)
        clip.scroll(to: NSPoint(x: 0, y: 140))
        let top = clip.bounds.minY
        pane.receive(["event": ["text": "\n\nNew paragraph"]])
        window.layoutIfNeeded()
        #expect(abs(clip.bounds.minY - top) < 2)
        pane.receive(["event": "done"])
        window.layoutIfNeeded()
        #expect(abs(clip.bounds.minY - top) < 2)
        #expect(pane.transcript.string.hasSuffix("New paragraph"))
        #expect(!pane.latest.isHidden)

        // Zoom must keep the paragraph in view even though the lines above it reflow.
        let layout = try #require(pane.transcript.layoutManager)
        let container = try #require(pane.transcript.textContainer)
        let marker = (pane.transcript.string as NSString).range(of: "Paragraph 60")
        func markerTop() -> CGFloat {
            layout.ensureLayout(for: container)
            let glyph = layout.glyphIndexForCharacter(at: marker.location)
            return layout.lineFragmentRect(forGlyphAt: glyph, effectiveRange: nil).minY + pane.transcript.textContainerOrigin.y
        }
        pane.transcript.setSelectedRange(marker)
        clip.scroll(to: NSPoint(x: 0, y: markerTop()))
        for size: CGFloat in [21, 11, 14] {
            pane.restyle(EditorTheme.standard.withFontSize(size))
            window.layoutIfNeeded()
            #expect(abs(clip.bounds.minY - markerTop()) < 2)
            #expect(pane.transcript.selectedRange() == marker)
        }
        _ = pane.latest.sendAction(pane.latest.action, to: pane.latest.target)
        #expect(clip.bounds.minY > 200 && pane.latest.isHidden)
        pane.restyle(EditorTheme.standard.withFontSize(21))
        window.layoutIfNeeded()
        #expect(abs(pane.transcript.frame.height - clip.bounds.maxY) < 2)
    }

    @Test("A reply starts at the first visible token, never on Send, Stop or a failed request")
    func waitingForText() {
        let pane = ChatSheet(root: "/tmp", file: "")
        pane.setModels(["fixture"])
        pane.model.selectItem(at: 1)
        func send() {
            pane.prompt.string = "Question"
            pane.receive(["preview": "internal", "path": ""])
            pane.send()
        }
        send()
        #expect(pane.transcript.string == "You\nQuestion\n")
        pane.receive(["event": ["text": " \n"]])
        #expect(pane.transcript.string == "You\nQuestion\n")
        pane.stop(nil)
        #expect(pane.prompt.string == "Question" && !pane.transcript.string.contains("Drift"))
        send()
        pane.receive(["error": "Offline"])
        #expect(!pane.transcript.string.contains("Drift") && pane.prompt.string == "Question")
        send()
        pane.receive(["event": ["text": "\n\n"]])
        pane.receive(["event": ["text": "First"]])
        #expect(pane.transcript.string.hasSuffix("Drift  ·  fixture\nFirst"))
        pane.receive(["event": ["text": " 🙂"]])
        pane.receive(["event": "done"])
        #expect(pane.transcript.string.components(separatedBy: "Drift  ·  fixture").count == 2)
        #expect(pane.history.turns.first?["assistant"] == "\n\nFirst 🙂")
        send()
        pane.receive(["event": ["text": "partial"]])
        pane.receive(["error": "Offline"])
        #expect(pane.transcript.string.contains("partial") && pane.prompt.string == "Question")
        #expect(pane.history.turns.count == 1)
    }

    @Test("Project rule answers are labeled and stay out of automatic follow-ups")
    func projectRuleContext() {
        let pane = ChatSheet(root: "/tmp", file: "")
        pane.setModels(["fixture"])
        pane.model.selectItem(at: 1)
        for rules in [true, false] {
            pane.prompt.string = rules ? "Can you see my Drift rules?" : "Hello"
            var preview: [String: Any] = ["preview": "internal", "path": ""]
            if rules { preview["rule_reference"] = "Project rules · 1" }
            pane.receive(preview)
            pane.send()
            pane.receive(["event": ["text": rules ? "Use the logger" : "Hello"]])
            pane.receive(["event": "done"])
            #expect(pane.transcript.string.contains("Project rules · 1"))
            #expect(pane.history.turns.count == (rules ? 0 : 1))
        }
    }

    @Test("Ask renders Markdown only in answers, keeping the original response for follow-ups")
    func markdown() throws {
        let pane = ChatSheet(root: "/tmp", file: "")
        pane.setModels(["qwen"])
        pane.model.selectItem(at: 1)
        pane.prompt.string = "Explain **this**"
        pane.receive(["preview": "internal", "path": ""])
        pane.send()
        let raw = "\n\n## What it does\n\nRuns as `git`.\n\n```sh\n#!/bin/sh\n  echo 'a * b'\n```\n\n- **Check** the result 🦀\n- [More](file:///tmp/a)"
        for part in [String(raw.prefix(26)), String(raw.dropFirst(26))] {
            pane.receive(["event": ["text": part]])
        }
        pane.receive(["event": "done"])
        let rendered = pane.transcript.string
        #expect(rendered.contains("Explain **this**"))
        #expect(rendered.contains("qwen\nWhat it does"))
        #expect(rendered.contains("Runs as git."))
        #expect(rendered.contains("#!/bin/sh\n  echo 'a * b'"))
        #expect(rendered.contains("• Check the result 🦀"))
        #expect(!rendered.contains("**Check**") && !rendered.contains("```") && !rendered.contains("file:///"))
        #expect(pane.history.turns.first?["assistant"] == raw)
        let storage = try #require(pane.transcript.textStorage)
        let index = (rendered as NSString).range(of: "git").location
        let font = try #require(storage.attribute(.font, at: index, effectiveRange: nil) as? NSFont)
        #expect(font.isFixedPitch)
        pane.prompt.string = "next"
        pane.receive(["preview": "private", "path": ""])
        pane.send()
        pane.receive(["event": ["text": "**Second**"]])
        pane.receive(["event": "done"])
        #expect(pane.transcript.string.hasPrefix(rendered))
        #expect(pane.transcript.string.hasSuffix("Second"))
    }

    @Test("Chat colors fenced examples with the editor grammar and keeps prose and copied text intact")
    func codeExamples() throws {
        _ = NSApplication.shared
        let root = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let session = try EngineSession()
        try session.configureSyntax(
            packs: root.appendingPathComponent("packs"), grammars: root.appendingPathComponent("build/grammars")
        )
        let pane = ChatSheet(root: "/tmp", file: "")
        pane.session = session
        pane.currentFile = { "connection.rb" }
        pane.prompt.string = "Explain this"
        pane.receive(["preview": "private", "path": ""])
        pane.send()
        let raw = "🦀 Here is `connect`.\n\n```rb\ndef connect\n  puts \"hello\"\nend\n```\n\n```\ndef retry_call\nend\n```\n\n```unknown99\ndef unknown\n```\n\n[More](file:///tmp/no)"
        for part in [String(raw.prefix(35)), String(raw.dropFirst(35))] {
            pane.receive(["event": ["text": part]])
        }
        pane.receive(["event": "done"])
        let storage = try #require(pane.transcript.textStorage)
        func attr(_ key: NSAttributedString.Key, _ needle: String) throws -> Any? {
            let range = (storage.string as NSString).range(of: needle)
            try #require(range.location != NSNotFound)
            return storage.attribute(key, at: range.location, effectiveRange: nil)
        }
        let palette = EditorTheme.standard.syntax
        #expect(try attr(.foregroundColor, "def connect") as? NSColor == palette[SyntaxRole.keyword.number])
        #expect(try attr(.foregroundColor, "hello") as? NSColor == palette[SyntaxRole.string.number])
        #expect(try attr(.foregroundColor, "def retry") as? NSColor == palette[SyntaxRole.keyword.number])
        #expect(try attr(.foregroundColor, "def unknown") as? NSColor != palette[SyntaxRole.keyword.number])
        #expect(try attr(.foregroundColor, "Here") as? NSColor == NSColor.textColor)
        #expect(try attr(.link, "More") == nil)
        let paragraph = try #require(try attr(.paragraphStyle, "def connect") as? NSParagraphStyle)
        #expect(paragraph.firstLineHeadIndent > 0 && paragraph.headIndent > paragraph.firstLineHeadIndent)
        #expect(paragraph.paragraphSpacingBefore > 0)
        let last = try #require(try attr(.paragraphStyle, "end") as? NSParagraphStyle)
        #expect(last.paragraphSpacing > 0)
        #expect(pane.history.turns.first?["assistant"] == raw)
    }

    @Test("Ask Drift shares the editor window and returns its space when collapsed")
    func dock() throws {
        _ = NSApplication.shared
        let folder = try TestFolder(["one.py": "x=1"])
        let session = try EngineSession()
        let host = EditorWindowController(document: try EditorDocument.untitled(in: session),
                                          contentSize: NSSize(width: 1080, height: 640))
        let window = try #require(host.window)
        defer { window.close() }
        host.openFolder(try Workspace.open(path: folder.path, in: session))
        window.layoutIfNeeded()
        let full = host.grid.frame
        host.showChat(nil)
        window.layoutIfNeeded()
        try #require(window.attachedSheet == nil)
        #expect(host.grid.frame.width < full.width)
        #expect(host.grid.frame.minX == full.minX)
        let pane = try #require(host.chat)
        #expect(pane.view.window === window)
        #expect(!pane.chatScroll.drawsBackground)
        #expect(!pane.transcript.drawsBackground)
        #expect(pane.view.containsButton("History") && pane.view.containsButton("Rules"))
        pane.receive(["action":"working","workspace":"Build it","title":"Waiting for fixture","progress":true])
        #expect(!pane.activity.isHidden && !pane.activity.elapsed.isHidden)
        pane.receive(["action":"working","workspace":"","title":"Receiving response","progress":true])
        #expect(pane.transcript.string.isEmpty && pane.activity.summary.stringValue == "Receiving response")
        pane.stop(nil)
        pane.mode.selectItem(withTitle: "Agent")
        pane.receive(["live": ["path":"one.py","kind":"Editing","rows":[[1,"-","x=1"],[1,"+","x=2"]],"focus":1] as [String:Any]])
        window.layoutIfNeeded()
        func displayed(_ v: NSView) -> Bool {
            if let field = v as? NSTextView, field.string.contains("x=2") && field.string.contains("x=1") { return true }
            return v.subviews.contains { displayed($0) }
        }
        #expect(displayed(try #require(host.grid.superview)))
        #expect(!displayed(pane.view))
        // A proposed file says it is not saved; a frame without a note shows none.
        func says(_ v: NSView, _ text: String) -> Bool {
            if let field = v as? NSTextField, !field.isHiddenOrHasHiddenAncestor, field.stringValue.contains(text) {
                return field.frame.height > 0
            }
            return v.subviews.contains { says($0, text) }
        }
        let over = try #require(host.grid.superview)
        pane.receive(["live": ["path":"pkg/new.py","kind":"1 · Creating","note":"Preview, not saved yet.","rows":[[1,"+","x=1"],[2,"+","x=2"]],"focus":1] as [String:Any]])
        window.layoutIfNeeded()
        #expect(says(over, "pkg/new.py"))
        #expect(says(over, "not saved yet"))
        pane.receive(["live": ["path":"one.py","kind":"Reading","rows":[[1," ","x=1"],[2," ","x=2"]],"focus":0] as [String:Any]])
        window.layoutIfNeeded()
        #expect(!says(over, "not saved yet"))
        host.showChat(nil)
        #expect(!displayed(try #require(host.grid.superview)))
        pane.receive(["live": ["path":"one.py","kind":"Editing","rows":[[1,"-","x=1"],[1,"+","x=2"]],"focus":1] as [String:Any]])
        #expect(!displayed(try #require(host.grid.superview)))
        host.showChat(nil)
        pane.receive(["action":"send","workspace":"one.py","details":"Full request"])
        #expect(!pane.transcript.string.contains("one.py") && pane.details.string.isEmpty)
        try #require(pane.view.enabledButton("View request")).performClick(nil)
        #expect(pane.details.string == "Full request")
        pane.receive(["action":"check","workspace":"Change x","title":"Review"])
        #expect(pane.sendButton.title == "Check" && pane.sendButton.isEnabled)
        pane.stop(nil)
        #expect(!displayed(try #require(host.grid.superview)))
        pane.mode.selectItem(withTitle: "Ask")
        #expect(host.chatDock.frame.minX == host.grid.frame.maxX)
        #expect(pane.prompt.frame.width > 250)
        #expect(pane.transcript.enclosingScrollView?.frame.height ?? 0 > 100)
        var openedAI = false
        host.onAISettings = { openedAI = true }
        pane.provider.performClick(nil)
        #expect(openedAI)
        let settings = Settings(file: TOMLDocument.parse("ai.provider = \"local\"\nai.local_port = 11434"))
        host.configureChat(settings)
        #expect(pane.provider.title == "Local · 11434")
        #expect(!(pane.provider as NSControl is NSPopUpButton))
        #expect(pane.model.window === window)
        #expect((pane.model as NSControl) is NSPopUpButton)
        pane.setModels(["qwen"])
        pane.model.selectItem(withTitle: "qwen")
        // A provider change removes the previous turn's Activity row.
        window.layoutIfNeeded()
        let area = try #require(pane.transcript.enclosingScrollView)
        let initial = area.frame.height
        _ = pane.model.sendAction(pane.model.action, to: pane.model.target)
        window.layoutIfNeeded()
        #expect(area.frame.height >= initial + 60)
        let compact = area.frame.height
        pane.setup.performClick(nil)
        window.layoutIfNeeded()
        #expect(area.frame.height == initial)
        pane.setup.performClick(nil)
        window.layoutIfNeeded()
        #expect(area.frame.height == compact)
        #expect(area.frame.height >= pane.view.frame.height * 0.70)
        pane.prompt.string = "Explain this project"
        pane.receive(["event": ["text": "Hello"]])
        window.layoutIfNeeded()
        host.header.chatButton.performClick(nil)
        window.layoutIfNeeded()
        #expect(host.grid.frame == full)
        #expect(pane.view.window == nil)
        pane.receive(["event": ["text": " there"]])
        host.showChat(nil)
        window.layoutIfNeeded()
        #expect(host.chat === pane)
        #expect(pane.prompt.string == "Explain this project")
        #expect(pane.transcript.string == "Hello there")
        let before = host.chatDock.frame.width
        host.chatHandle.onBegin?()
        host.chatHandle.onDrag?(-40)
        window.layoutIfNeeded()
        #expect(host.chatDock.frame.width == before + 40)
        window.setContentSize(NSSize(width: 520, height: 320))
        host.windowDidResize(Notification(name: NSWindow.didResizeNotification))
        window.layoutIfNeeded()
        #expect(host.grid.frame.width > 0)
        #expect(host.chatDock.frame.width >= 330)
        let longID = "local/" + String(repeating: "a", count: 100)
        pane.setModels([longID])
        pane.model.selectItem(withTitle: longID)
        window.layoutIfNeeded()
        #expect(pane.selectedModel == longID)
        #expect(pane.model.frame.width > 80)
        #expect(pane.reload.convert(pane.reload.bounds, to: host.chatDock).maxX <= host.chatDock.frame.width)
        #expect(pane.prompt.delegate != nil)
        #expect(pane.prompt.delegate?.textView?(pane.prompt, doCommandBy: #selector(NSResponder.cancelOperation(_:))) == true)
        #expect(host.chatDock.isHidden)
        host.letGoOfFolder()
        #expect(host.chat == nil && host.chatDock.isHidden)
        #expect(pane.transcript.string.isEmpty && pane.prompt.string.isEmpty)
    }

    @Test("Every mode discards the previous review and file context on a provider change")
    func providers() throws {
        let sheet = ChatSheet(root: "/tmp", file: "")
        let providers = Settings.AIProvider.allCases
        try #require(providers.count == 4)
        for index in 0..<4 {
            for mode in ["Ask", "Plan", "Edit", "Agent"] {
                sheet.configure(providers[index], port: 11434)
                #expect(sheet.destination == providers[index])
                #expect(sheet.localPort == 11434)
                sheet.mode.selectItem(withTitle: mode)
                sheet.setModels(["private-model"])
                sheet.model.selectItem(withTitle: "private-model")
                sheet.prompt.string = "question"
                sheet.file.stringValue = "selected.py"
                sheet.source.state = .on
                if mode == "Plan" { sheet.receive(["plan": "local"]) }
                else if mode == "Ask" { sheet.receive(["preview": "private"]) }
                else { sheet.receive(["review": "proposal"]) }
                #expect(sheet.sendButton.isEnabled)
                sheet.configure(providers[(index + 1) % 4], port: 11434)
                #expect(sheet.localPort == 11434)
                #expect(!sheet.sendButton.isEnabled)
                #expect(sheet.transcript.string.isEmpty && sheet.selectedModel == nil && sheet.model.numberOfItems == 1)
                #expect(sheet.file.stringValue.isEmpty && sheet.prompt.string.isEmpty)
                #expect(sheet.source.state == .off)
            }
        }
    }

    @Test("A repair has a new approval boundary and keeps the original review visible")
    func agent() throws {
        let sheet = ChatSheet(root: "/tmp", file: "one.py")
        #expect(sheet.mode.itemTitles.contains("Agent"))
        sheet.mode.selectItem(withTitle: "Agent")
        sheet.receive(["review": "First proposal"])
        sheet.receive(["preview": "Repair request after blocked check"])
        #expect(sheet.sendButton.title == "Send")
        #expect(sheet.transcript.string.contains("First proposal"))
        sheet.receive(["review": "Correction"])
        try #require(sheet.view.enabledButton("View request")).performClick(nil)
        #expect(sheet.details.string.contains("blocked check"))
        #expect(!sheet.transcript.string.contains("Repair request"))
        sheet.stop(nil)
        #expect(!sheet.sendButton.isEnabled)
    }

    @Test("A reviewed buffer edit survives the Swift bridge, remains unsaved and undoes")
    func reviewedBuffers() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let path = root.appendingPathComponent("one_file.py")
        try Data("pass\n".utf8).write(to: path)
        let session = try EngineSession()
        let doc = try EditorDocument.open(path: path.path, in: session)
        let absolute = path.resolvingSymlinksInPath().path
        let enginePath = try #require(doc.info().path)
        #expect(FileManager.default.contentsEqual(atPath: enginePath, andPath: absolute))
        #expect(absolute == root.resolvingSymlinksInPath().path + "/one_file.py")
        let buffers = try ChatBuffers(session: session, root: root.resolvingSymlinksInPath().path, paths: "one_file.py")
        let edits = [["path": absolute, "before": "pass\n", "after": "value=8\n"]]
        #expect(try buffers.apply(edits) == [absolute])
        #expect(try doc.info().dirty)
        #expect(try Data(contentsOf: path) == Data("pass\n".utf8))
        _ = try doc.undo()
        #expect(try !doc.info().dirty)
        #expect(throws: (any Error).self) { try buffers.apply(edits) }
    }

    @Test("Edit approval is distinct from send and drops on stop")
    func hunks() {
        let sheet = ChatSheet(root: "/tmp", file: "one.py")
        #expect(sheet.mode.itemTitles.contains("Edit"))
        sheet.receive(["review": "one.py\n- before\n+ after"])
        #expect(sheet.sendButton.title == "Check")
        #expect(sheet.transcript.string.contains("+ after"))
        #expect(!sheet.transcript.isEditable)
        sheet.stop(nil)
        #expect(!sheet.sendButton.isEnabled)
    }

    @Test("Check sends the IDs the field shows, with the caret still in it")
    func checkSendsWhatIsShown() async throws {
        let root = try TestFolder(["one.py": "x\n"])
        let script = URL(fileURLWithPath: root.path).appendingPathComponent("helper")
        let got = URL(fileURLWithPath: root.path).appendingPathComponent("got")
        try Data("""
        #!/bin/sh
        read -r request
        echo '{"review":"F1 one.py"}'
        read -r answer
        printf '%s' "$answer" > '\(got.path)'
        echo '{"checked":"passed"}'
        read -r last
        """.utf8).write(to: script)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
        let sheet = ChatSheet(root: root.path, file: "one.py", helper: script)
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 420, height: 700), styleMask: .titled, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { sheet.stop(nil); window.close() }
        window.contentView = sheet.view
        let session = try EngineSession()
        sheet.session = session
        let document = try EditorDocument.open(path: script.deletingLastPathComponent().appendingPathComponent("one.py").path, in: session)
        defer { withExtendedLifetime(document) {} }
        sheet.mode.selectItem(withTitle: "Agent")
        sheet.setModels(["m"])
        sheet.model.selectItem(withTitle: "m")
        sheet.source.state = .on
        sheet.prompt.string = "change it"
        sheet.preview()
        try await waitOnMain(seconds: 5) { sheet.sendButton.title == "Check" }
        sheet.selection.selectText(nil)
        let editor = try #require(sheet.selection.currentEditor() as? NSTextView)
        editor.insertText("F1", replacementRange: NSRange(location: 0, length: editor.string.utf16.count))
        sheet.sendButton.performClick(nil)
        try await waitOnMain(seconds: 5) { FileManager.default.fileExists(atPath: got.path) }
        #expect(try String(contentsOf: got, encoding: .utf8) == #"{"approve":"F1"}"#)
    }

    @Test("Plans are editable and handoff still requires another preview")
    func plans() {
        let sheet = ChatSheet(root: "/tmp", file: "one.py, two.py")
        #expect(sheet.mode.itemTitles.contains("Plan"))
        sheet.mode.selectItem(withTitle: "Plan")
        sheet.receive(["plan": "1. Review one.py", "revision": "abc"])
        #expect(sheet.transcript.isEditable)
        #expect(sheet.sendButton.title == "Approve")
        sheet.receive(["handoff": "revised instructions", "scope": "one.py, two.py", "revision": "abc", "policy": "def"])
        #expect(!sheet.transcript.isEditable)
        #expect(sheet.mode.titleOfSelectedItem == "Ask")
        #expect(!sheet.sendButton.isEnabled)
        #expect(sheet.transcript.string.contains("revised instructions"))
        sheet.clear()
        #expect(sheet.transcript.string.isEmpty)
    }

    @Test("A failed Copilot lookup offers setup in AI settings without changing the draft")
    func copilotRecovery() async throws {
        let root = try TestFolder([:])
        let script = URL(fileURLWithPath: root.path).appendingPathComponent("models")
        try Data("#!/bin/sh\nread -r request\necho '{\"error\":\"Copilot SDK is missing.\"}'\n".utf8).write(to: script)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
        let sheet = ChatSheet(root: root.path, file: "", helper: script)
        sheet.prompt.string = "private draft"
        sheet.loadModels()
        try await waitOnMain(seconds: 3) { sheet.reload.isEnabled }
        let button = try #require(sheet.view.enabledButton("Set Up Copilot…"))
        var opened = 0
        sheet.onAISettings = { opened += 1 }
        button.performClick(nil)
        #expect(opened == 1)
        #expect(sheet.prompt.string == "private draft")
        sheet.setModels(["available"])
        #expect(!sheet.view.containsButton("Set Up Copilot…"))
        sheet.configure(.local, port: 1234)
        sheet.loadModels()
        try await waitOnMain(seconds: 3) { sheet.reload.isEnabled }
        #expect(!sheet.view.containsButton("Set Up Copilot…"))
    }

    @Test("Only explicit model refresh contacts the selected port, never with the draft")
    func discovery() async throws {
        let root = try TestFolder([:])
        let script = URL(fileURLWithPath: root.path).appendingPathComponent("models")
        let stub = #"""
        #!/bin/sh
        read -r request || exit 1
        case "$request" in
            *private*|*prompt*|*path*|*handoff*) exit 2 ;;
            *list_models*) ;;
            *) exit 3 ;;
        esac
        case "$request" in
            *1234*) echo '{"models":["a","b"]}' ;;
            *11434*) echo '{"models":[]}' ;;
            *) echo '{"error":"offline"}' ;;
        esac
        """#
        try Data(stub.utf8).write(to: script)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
        let sheet = ChatSheet(root: root.path, file: "", helper: script)
        sheet.configure(.local, port: 1234)
        sheet.prompt.string = "private draft"
        sheet.file.stringValue = "private.txt"
        #expect(!sheet.model.isEnabled)
        sheet.loadModels()
        try await waitOnMain(seconds: 3) { sheet.model.isEnabled }
        #expect(sheet.model.itemTitles == ["Select model", "a", "b"])
        #expect(sheet.selectedModel == nil)
        sheet.model.selectItem(withTitle: "b")
        sheet.loadModels()
        try await waitOnMain(seconds: 3) { sheet.model.isEnabled }
        #expect(sheet.selectedModel == "b")
        #expect(sheet.prompt.string == "private draft" && sheet.file.stringValue == "private.txt")
        sheet.configure(.local, port: 1234)
        #expect(sheet.selectedModel == "b")
        try Data("#!/bin/sh\nread -r request\necho '{\"error\":\"offline\"}'\n".utf8).write(to: script)
        sheet.loadModels()
        try await waitOnMain(seconds: 3) { sheet.reload.isEnabled }
        #expect(sheet.selectedModel == "b" && sheet.model.isEnabled)
        #expect(sheet.status.stringValue.contains("offline"))
        #expect(sheet.prompt.string == "private draft" && sheet.file.stringValue == "private.txt")
        try Data(stub.utf8).write(to: script)
        sheet.configure(.local, port: 11434)
        #expect(sheet.prompt.string.isEmpty && sheet.file.stringValue.isEmpty)
        #expect(sheet.selectedModel == nil && !sheet.model.isEnabled)
        sheet.loadModels()
        try await waitOnMain(seconds: 3) { sheet.reload.isEnabled }
        #expect(sheet.status.stringValue.contains("No models"))
        sheet.configure(.local, port: 8000)
        sheet.loadModels()
        try await waitOnMain(seconds: 3) { sheet.reload.isEnabled }
        #expect(sheet.status.stringValue == "offline")
        #expect(sheet.transcript.string.isEmpty)
    }

    @Test("Editor attachments keep separate multiline, reversed and unsaved selections exact")
    func excerpts() throws {
        let doc = try EditorDocument.untitled(in: EngineSession())
        try doc.insert("zero\none\ntwo\nomit\nfour\n")
        func at(_ line: UInt64, _ column: UInt64 = 0) -> TextPosition { TextPosition(line: line, column: column) }
        try doc.setCursors([TextCursor(anchor: at(3), head: at(1)), TextCursor(anchor: at(4, 1), head: at(4, 4)), TextCursor(at: at(5))])
        let clips = try ChatExcerpt.capture(doc, path: "src/test.py")
        #expect(clips.map(\.label) == ["src/test.py:2-3", "src/test.py:5"])
        #expect(clips.map(\.text) == ["one\ntwo\n", "our"])
        let sheet = ChatSheet(root: "/tmp", file: "")
        sheet.selectedCode = { clips }
        sheet.addSelection()
        #expect(sheet.excerpts == clips)
        sheet.clear()
        #expect(sheet.excerpts.isEmpty)
    }

    @Test("Return keeps completed plain turns and optional file previews stay local")
    func conversation() async throws {
        let root = try TestFolder([:])
        let script = URL(fileURLWithPath: root.path).appendingPathComponent("fixture")
        let stub = #"""
        #!/bin/sh
        read -r draft || exit 1
        case "$draft" in
            *second*) case "$draft" in *previous*) ;; *) exit 2 ;; esac ;;
        esac
        echo '{"preview":"private internals","path":"","revision":"abc"}'
        read -r answer || exit 3
        [ "$answer" = send ] || exit 4
        echo '{"event":{"text":"prev"}}'
        echo '{"event":{"text":"ious"}}'
        echo '{"event":"done"}'
        """#
        try Data(stub.utf8).write(to: script)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
        let sheet = ChatSheet(root: root.path, file: "", helper: script)
        sheet.setModels(["fixture", "other"])
        sheet.model.selectItem(at: 1)
        for question in ["first\nline", "second"] {
            sheet.prompt.string = question
            #expect(sheet.textView(sheet.prompt, doCommandBy: #selector(NSResponder.insertNewline(_:))))
            try await waitOnMain(seconds: 3) { sheet.provider.isEnabled }
            #expect(sheet.transcript.string.components(separatedBy: question).count == 2)
            #expect(!sheet.transcript.string.contains("internals"))
            #expect(sheet.prompt.string.isEmpty)
        }
        #expect(sheet.history.turns.count == 2)
        let details = try #require(sheet.activity.enabledButton("View request"))
        details.performClick(nil)
        #expect(sheet.details.string == "private internals")
        sheet.attach("sample.py")
        sheet.prompt.string = "with files"
        sheet.preview()
        try await waitOnMain(seconds: 3) { sheet.sendButton.isEnabled }
        #expect(!sheet.transcript.string.contains("with files"))
        #expect(sheet.details.enclosingScrollView?.isHidden == true)
        sheet.stop(nil)
        sheet.model.selectItem(at: 2)
        _ = sheet.model.sendAction(sheet.model.action, to: sheet.model.target)
        #expect(sheet.history.turns.isEmpty)
        sheet.clear()
        #expect(sheet.details.string.isEmpty)
    }

    @Test("Explicit Ask previews wait for Send and retain a metadata opt-out")
    func fileAttachments() async throws {
        let root = try TestFolder([:])
        let script = URL(fileURLWithPath: root.path).appendingPathComponent("fixture")
        let stub = #"""
        #!/bin/sh
        read -r draft || exit 1
        case "$draft" in
            *'"include_source":true'*) echo '{"preview":"Committed source: value = 42","path":"demo.py"}' ;;
            *) echo '{"preview":"Policy only","path":"demo.py"}' ;;
        esac
        read -r answer || exit 2
        [ "$answer" = send ] || exit 3
        echo '{"event":{"text":"42"}}'
        echo '{"event":"done"}'
        """#
        try Data(stub.utf8).write(to: script)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
        let sheet = ChatSheet(root: root.path, file: "", helper: script)
        sheet.setModels(["fixture"])
        sheet.model.selectItem(at: 1)
        #expect(sheet.source.state == .off)
        sheet.attach("demo.py")
        #expect(sheet.source.state == .on)
        for question in ["Explain this", "What does it return?"] {
            sheet.prompt.string = question
            sheet.preview()
            try await waitOnMain(seconds: 3) { sheet.sendButton.isEnabled }
            #expect(sheet.details.enclosingScrollView?.isHidden == true)
            try #require(sheet.activity.enabledButton("View request")).performClick(nil)
            #expect(sheet.details.string.contains("value = 42"))
            #expect(!sheet.transcript.string.contains(question))
            sheet.send()
            try await waitOnMain(seconds: 3) { sheet.provider.isEnabled }
            #expect(sheet.transcript.string.contains("demo.py"))
            #expect(sheet.history.turns.isEmpty)
        }
        sheet.source.performClick(nil)
        sheet.attach("another.py")
        #expect(sheet.source.state == .off)
        sheet.prompt.string = "Policy?"
        sheet.preview()
        try await waitOnMain(seconds: 3) { sheet.sendButton.isEnabled }
        #expect(sheet.details.enclosingScrollView?.isHidden == true)
        try #require(sheet.activity.enabledButton("View request")).performClick(nil)
        #expect(sheet.details.string == "Policy only")
        #expect(sheet.status.stringValue.contains("without file contents"))
        sheet.clear()
        #expect(sheet.source.state == .off && sheet.file.stringValue.isEmpty)
        sheet.mode.selectItem(withTitle: "Plan")
        sheet.attach("demo.py")
        #expect(sheet.source.state == .off)
    }

    @Test("An uncommitted Ask attachment can be replaced with the open text before sending")
    func uncommittedAttachment() throws {
        let repo = try RepoFolder()
        try repo.write("new.py", "saved\n")
        let host = try repo.window()
        defer { host.window?.close() }
        host.openFile("new.py")
        try host.editorDocument.insert("unsaved 🙂\n")
        let cursors = try host.editorDocument.cursors().cursors
        host.showChat(nil)
        let pane = try #require(host.chat)
        pane.prompt.string = "now?"
        pane.attach("new.py")
        let error = ["error": "new.py is missing from the last commit.", "missing_file": "new.py"]
        pane.receive(error)
        #expect(pane.status.stringValue.contains("Not sent"))
        #expect(pane.status.stringValue.contains("new.py"))
        #expect(pane.file.stringValue == "new.py" && pane.excerpts.isEmpty)
        let attach = try #require(pane.view.enabledButton("Attach editor text"))
        host.openFile("a.txt")
        attach.performClick(nil)
        #expect(pane.file.stringValue == "new.py" && pane.excerpts.isEmpty)
        host.openFile("new.py")
        attach.performClick(nil)
        #expect(pane.file.stringValue.isEmpty && pane.source.state == .off)
        #expect(pane.prompt.string == "now?" && pane.transcript.string.isEmpty)
        #expect(pane.excerpts.map(\.label) == ["new.py:1-2"])
        #expect(pane.excerpts.first?.text == "unsaved 🙂\nsaved\n")
        #expect(try host.editorDocument.cursors().cursors == cursors)
        #expect(!pane.view.containsButton("Attach editor text"))
        #expect(try repo.read("new.py") == "saved\n")

        pane.clear()
        pane.attach("a.txt")
        pane.attach("new.py")
        pane.receive(error)
        try #require(pane.view.enabledButton("Attach editor text")).performClick(nil)
        #expect(pane.file.stringValue == "a.txt" && pane.source.state == .on)
        #expect(pane.excerpts.count == 1)
        pane.clear()
        pane.attach("new.py")
        pane.receive(error)
        try host.editorDocument.insert(String(repeating: "🙂", count: 16384))
        try #require(pane.view.enabledButton("Attach editor text")).performClick(nil)
        #expect(pane.status.stringValue.contains("64 KiB"))
        #expect(pane.file.stringValue == "new.py" && pane.excerpts.isEmpty)
        try host.editorDocument.setCursors([TextCursor(anchor: TextPosition(line: 0, column: 0),
                                                      head: TextPosition(line: 0, column: 7))])
        pane.addSelection()
        #expect(pane.excerpts.map(\.text) == ["unsaved"])
        #expect(pane.file.stringValue.isEmpty && !pane.view.containsButton("Attach editor text"))
        pane.clear()
        pane.attach("new.py")
        pane.source.performClick(nil)
        pane.receive(error)
        #expect(!pane.view.containsButton("Attach editor text"))
    }

    @Test("Ask previews the open project through the chat helper with no manual attachments")
    func askAboutThisRepo() async throws {
        let repo = try RepoFolder()
        try repo.write("README.md", "Inbox triage sorts incoming messages by priority.\n")
        try repo.write("pyproject.toml", "[project]\nname = 'triage'\n")
        try repo.write("src/cli.py", "def classify_inbox(): pass\n")
        try repo.write(".env", "NO_SHARE\n")
        try repo.commit("A sample project")
        try repo.write("README.md", "NO_SHARE")
        let checkout = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let script = repo.top.appendingPathComponent("preview")
        let stub = """
        #!/bin/sh
        export HOME="$PWD/../home" GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
        exec "\(checkout.path)/engine/target/debug/drift-chat"
        """
        try Data(stub.utf8).write(to: script)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
        let sheet = ChatSheet(root: repo.root, file: "", helper: script)
        sheet.setModels(["fixture"])
        sheet.model.selectItem(at: 1)
        sheet.prompt.string = "what does this repo do?"
        sheet.preview()
        try await waitOnMain(seconds: 10) { sheet.provider.isEnabled || sheet.sendButton.isEnabled }
        try #require(sheet.sendButton.isEnabled, "\(sheet.status.stringValue)")
        #expect(sheet.file.stringValue.isEmpty)
        #expect(sheet.details.enclosingScrollView?.isHidden == true)
        try #require(sheet.activity.enabledButton("View request")).performClick(nil)
        #expect(sheet.details.string.contains("sorts incoming messages by priority"))
        #expect(sheet.details.string.contains("pyproject.toml"))
        #expect(sheet.details.string.contains("classify_inbox"))
        #expect(!sheet.details.string.contains("NO_SHARE"))
        sheet.stop(nil)
    }

    @Test("Project context defaults on, asks before hosted sharing, and can be switched off")
    func projectContext() async throws {
        let root = try TestFolder([:])
        let script = URL(fileURLWithPath: root.path).appendingPathComponent("fixture")
        let stub = #"""
        #!/bin/sh
        read -r draft || exit 1
        case "$draft" in
            *'"project_context":true'*) echo '{"preview":"readme contents","project_id":"review1","project_reference":"Project · README.md","path":""}' ;;
            *'"project_context":false'*) echo '{"preview":"no project","path":""}' ;;
            *) exit 2 ;;
        esac
        read -r answer || exit 0
        [ "$answer" = send ] || exit 1
        echo '{"event":{"text":"answered"}}'
        echo '{"event":"done"}'
        """#
        try Data(stub.utf8).write(to: script)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
        let sheet = ChatSheet(root: root.path, file: "", helper: script)
        sheet.setModels(["fixture"])
        sheet.model.selectItem(at: 1)
        sheet.prompt.string = "what does this repo do?"
        sheet.submit()
        try await waitOnMain(seconds: 3) { sheet.provider.isEnabled || sheet.sendButton.isEnabled }
        try #require(sheet.sendButton.isEnabled)
        #expect(sheet.details.enclosingScrollView?.isHidden == true)
        try #require(sheet.activity.enabledButton("View request")).performClick(nil)
        #expect(sheet.details.string == "readme contents")
        #expect(sheet.details.enclosingScrollView?.isHidden == false)
        #expect(sheet.status.stringValue.contains("GitHub Copilot"))
        sheet.send()
        try await waitOnMain(seconds: 3) { sheet.provider.isEnabled }
        #expect(sheet.transcript.string.contains("README.md"))
        sheet.prompt.string = "What else?"
        sheet.submit()
        try await waitOnMain(seconds: 3) { sheet.provider.isEnabled || sheet.sendButton.isEnabled }
        #expect(sheet.provider.isEnabled)
        #expect(sheet.transcript.string.components(separatedBy: "answered").count == 3)
        func findToggle(_ v: NSView) -> NSButton? {
            if let b = v as? NSButton, b.title == "Project context" { return b }
            return v.subviews.compactMap(findToggle).first
        }
        let toggle = try #require(findToggle(sheet.view))
        toggle.performClick(nil)
        #expect(sheet.history.turns.isEmpty)
        sheet.prompt.string = "Just a general question"
        sheet.submit()
        try await waitOnMain(seconds: 3) { sheet.provider.isEnabled }
        #expect(sheet.details.enclosingScrollView?.isHidden == true)
        try #require(sheet.activity.enabledButton("View request")).performClick(nil)
        #expect(sheet.details.string == "no project")
    }

    @Test("Send and Return dispatch attached Ask turns once without opening the inspector")
    func directAttachments() async throws {
        let root = try TestFolder([:])
        let script = URL(fileURLWithPath: root.path).appendingPathComponent("fixture")
        let stub = #"""
        #!/bin/sh
        read -r draft || exit 1
        case "$draft" in
            *mixed*) case "$draft" in *selected_value*) ;; *) exit 2 ;; esac ;;
            *selection*) case "$draft" in *selected_value*) ;; *) exit 3 ;; esac ;;
        esac
        case "$draft" in
            *hosted*) echo '{"preview":"rule summary","rule_reference":"Project rules · 1","path":"","confirm_rules":true}'
                read -r answer || exit 0
                echo '{"event":{"text":"reviewed"}}'
                echo '{"event":"done"}'
                exit 0 ;;
            *mismatch*) path=unexpected.py ;;
            *demo.py*) path=demo.py ;;
            *) path= ;;
        esac
        printf '{"preview":"private internals","path":"%s"}\n' "$path"
        read -r answer || exit 4
        [ "$answer" = send ] || exit 5
        echo '{"event":{"text":"answered"}}'
        echo '{"event":"done"}'
        """#
        try Data(stub.utf8).write(to: script)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
        let sheet = ChatSheet(root: root.path, file: "", helper: script)
        sheet.setModels(["fixture"])
        sheet.model.selectItem(at: 1)
        let doc = try EditorDocument.untitled(in: EngineSession(), text: "selected_value")
        try doc.setCursors([TextCursor(anchor: TextPosition(line: 0, column: 0), head: TextPosition(line: 0, column: 14))])
        let clips = try ChatExcerpt.capture(doc, path: "part.py")
        sheet.selectedCode = { clips }
        for (index, question) in ["selection", "file", "mixed", "follow-up"].enumerated() {
            if index == 0 || index == 2 { sheet.addSelection() }
            if index == 1 { sheet.attach("demo.py") }
            sheet.prompt.string = question
            if index.isMultiple(of: 2) {
                #expect(sheet.textView(sheet.prompt, doCommandBy: #selector(NSResponder.insertNewline(_:))))
            } else {
                sheet.submit()
            }
            try await waitOnMain(seconds: 3) { sheet.provider.isEnabled || sheet.sendButton.isEnabled }
            try #require(sheet.provider.isEnabled)
            #expect(sheet.details.enclosingScrollView?.isHidden == true)
            #expect(sheet.details.enclosingScrollView?.isHidden == true)
            try #require(sheet.activity.enabledButton("View request")).performClick(nil)
            #expect(sheet.details.string == "private internals")
            #expect(sheet.transcript.string.components(separatedBy: "answered").count == index + 2)
            #expect(sheet.excerpts.isEmpty && sheet.history.turns.isEmpty)
        }
        sheet.prompt.string = "hosted"
        sheet.submit()
        try await waitOnMain(seconds: 3) { sheet.sendButton.isEnabled || sheet.provider.isEnabled }
        try #require(sheet.sendButton.isEnabled)
        #expect(sheet.details.enclosingScrollView?.isHidden == true)
        #expect(sheet.activity.containsButton("View request"))
        #expect(!sheet.transcript.string.contains("hosted"))
        sheet.send()
        try await waitOnMain(seconds: 3) { sheet.provider.isEnabled }
        #expect(sheet.transcript.string.contains("reviewed"))
        #expect(sheet.history.turns.isEmpty)
        sheet.prompt.string = "mismatch"
        sheet.submit()
        try await waitOnMain(seconds: 3) { sheet.provider.isEnabled || sheet.sendButton.isEnabled }
        #expect(!sheet.transcript.string.contains("mismatch"))
        sheet.clear()
    }

    @Test("You stays purple and Drift is orange in light and dark appearances")
    func speakerLabels() throws {
        let pane = ChatSheet(root: "/tmp", file: "")
        pane.prompt.string = "Hello"
        pane.receive(["preview": "private", "path": ""])
        pane.send()
        pane.receive(["event": ["text": "Welcome"]])
        pane.receive(["event": "done"])
        let storage = try #require(pane.transcript.textStorage)
        func color(_ word: String) throws -> NSColor {
            let at = (storage.string as NSString).range(of: word).location
            try #require(at != NSNotFound)
            return try #require(storage.attribute(.foregroundColor, at: at, effectiveRange: nil) as? NSColor)
        }
        let speaker = try color("You")
        let drift = try color("Drift")
        #expect(drift != speaker)
        #expect(try color("Welcome") != drift)
        #expect(try color("Hello") != speaker)
        #expect(try color("Welcome") != speaker)
        for name: NSAppearance.Name in [.aqua, .darkAqua] {
            let appearance = try #require(NSAppearance(named: name))
            var resolved: NSColor?
            appearance.performAsCurrentDrawingAppearance { resolved = speaker.usingColorSpace(.sRGB) }
            var reply: NSColor?
            appearance.performAsCurrentDrawingAppearance { reply = drift.usingColorSpace(.sRGB) }
            let orange = try #require(reply)
            #expect(orange.redComponent > orange.greenComponent && orange.greenComponent > orange.blueComponent)
            #expect(name == .aqua ? orange.redComponent < 0.75 : orange.redComponent > 0.9)
            let rgb = try #require(resolved)
            #expect(rgb.blueComponent > rgb.redComponent && rgb.redComponent > rgb.greenComponent)
            #expect(name == .aqua ? rgb.redComponent < 0.6 : rgb.redComponent > 0.7)
        }
    }

    @Test("A fresh preview is required after stop, clear or a workspace change")
    func previewScope() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let script = root.appendingPathComponent("scripted-provider")
        let fake = #"""
        #!/bin/sh
        read -r draft || exit 1
        echo '{"preview":"Selected file","path":"one.py","revision":"abcdef","reference":"print(0)"}'
        read -r answer || exit 2
        [ "$answer" = send ] || exit 2
        echo '{"event":{"text":"A response"}}'
        echo '{"event":"done"}'
        """#
        try Data(fake.utf8).write(to: script)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
        let sheet = ChatSheet(root: root.path, file: "one.py", helper: script)
        sheet.setModels(["fixture"])
        sheet.model.selectItem(withTitle: "fixture")
        sheet.prompt.string = "Explain"
        #expect(sheet.source.state == .off)
        sheet.preview()
        try await waitOnMain(seconds: 3) { sheet.sendButton.isEnabled }
        #expect(sheet.sendButton.isEnabled)
        #expect(!sheet.transcript.isEditable)
        #expect(!sheet.transcript.string.contains("Selected file"))
        #expect(!sheet.provider.isEnabled)
        sheet.send()
        try await waitOnMain(seconds: 3) { sheet.provider.isEnabled }
        #expect(sheet.transcript.string.contains("A response"))
        #expect(sheet.prompt.string.isEmpty && sheet.history.turns.isEmpty)
        sheet.prompt.string = "Next"
        sheet.preview()
        try await waitOnMain(seconds: 3) { sheet.sendButton.isEnabled }
        sheet.stop(nil)
        #expect(!sheet.sendButton.isEnabled)
        sheet.preview()
        try await waitOnMain(seconds: 3) { sheet.sendButton.isEnabled }
        sheet.active = { false }
        sheet.send()
        #expect(sheet.transcript.string.isEmpty)
        #expect(sheet.prompt.string.isEmpty)
        #expect(!sheet.sendButton.isEnabled)
        #expect(!FileManager.default.fileExists(atPath: root.appendingPathComponent("one.py").path))
    }
}

private extension NSView {
    func enabledButton(_ title: String) -> NSButton? {
        guard !isHidden else { return nil }
        if let b = self as? NSButton, b.title == title && b.isEnabled { return b }
        for child in subviews {
            if let b = child.enabledButton(title) { return b }
        }
        return nil
    }

    func containsButton(_ title: String) -> Bool {
        enabledButton(title) != nil
    }
}

@MainActor
struct WorkspaceIntegrityTests {
    @Test func workspaceIntegrityApplyAndRestore() throws {
        let repo = try RepoFolder()
        let window = try repo.window()
        window.showChat(nil)
        let pane = try #require(window.chat)
        let file = repo.path("src/animated-edit-demo.txt")
        for (action,title) in [("apply","Saved to disk"),("restore","Task undone")] {
            pane.receive(["workspace":"Review","action":action,"paths":[file]])
            try repo.write("src/animated-edit-demo.txt",title)
            pane.receive(["workspace":"Done","action":"done","title":title])
            #expect(try window.editorDocument.info().path == file)
            #expect(try window.editorDocument.info().disk != "changed")
        }
    }
}

extension WorkspaceIntegrityTests {
    @Test func workspaceIntegrityRejectsNonRelativeNames() throws {
        let repo = try RepoFolder()
        let window = try repo.window()
        let workspace = try #require(window.workspace)
        #expect(workspace.relativePath(of: repo.path("../outside")) == nil)
        #expect(workspace.relativePath(of: repo.path("/absolute")) == nil)
    }
}

extension WorkspaceIntegrityTests {
    @Test func workspaceIntegrityPreservesEditsDuringApply() throws {
        let repo = try RepoFolder()
        let window = try repo.window()
        window.openFile("a.txt")
        window.showChat(nil)
        let pane = try #require(window.chat)
        let file = repo.path("a.txt")
        pane.receive(["workspace":"Review","action":"apply","paths":[file]])
        _ = try window.editorDocument.insert("pending")
        try repo.write("a.txt","new on disk")
        pane.receive(["workspace":"Done","action":"done","title":"Saved to disk"])
        #expect(try window.editorDocument.info().dirty)
        #expect(try window.editorDocument.info().path == file)
    }
}

extension ChatSheetTests {
    @Test func AgentMaturityDraftAndRefresh() async throws {
        let root = try TestFolder([:])
        let script = URL(fileURLWithPath: root.path).appendingPathComponent("fixture")
        let stub = #"""
        #!/bin/sh
        read -r draft
        case "$draft" in
            *repository_status*) echo '{"action":"done","repository":"ready"}';;
            *) echo '{"action":"send","workspace":"One file","title":"Review"}'
               read -r choice
               echo '{"error":"Open a Git repository first.","repository":"missing"}';;
        esac
        """#
        try Data(stub.utf8).write(to: script)
        try FileManager.default.setAttributes([.posixPermissions:0o700],ofItemAtPath:script.path)
        let pane = ChatSheet(root:root.path,file:"",helper:script)
        pane.mode.selectItem(withTitle:"Agent")
        pane.model.addItem(withTitle:"fixture")
        pane.model.selectItem(withTitle:"fixture")
        pane.prompt.string = "Create the app"
        pane.submit()
        try await waitOnMain(seconds:3) { pane.sendButton.isEnabled }
        #expect(pane.prompt.string.isEmpty)
        pane.send()
        try await waitOnMain(seconds:3) { pane.provider.isEnabled }
        #expect(pane.prompt.string == "Create the app")
        #expect(!pane.refreshGit.isHidden)
        pane.refreshGit.performClick(nil)
        try await waitOnMain(seconds:3) { pane.provider.isEnabled }
        #expect(pane.refreshGit.isHidden && pane.status.stringValue.contains("Git is ready"))
        #expect(pane.prompt.string == "Create the app")
    }
}

extension WorkspaceIntegrityTests {
    @Test func AgentMaturityReadmeAndSiblings() throws {
        let repo = try RepoFolder()
        try repo.write("README.md","Initial\n")
        let window = try repo.window()
        window.openFile("README.md")
        window.showChat(nil)
        let pane = try #require(window.chat)
        var failures = [String]()
        window.tell = { message,_ in failures.append(message) }
        let paths = ["README.md","app.py","requirements.txt"]
        pane.receive(["workspace":"Review","action":"apply","paths":paths.map { repo.path($0) }])
        for path in paths { try repo.write(path,"Updated \(path)\n") }
        pane.receive(["workspace":"Done","action":"done","title":"Saved to disk"])
        #expect(failures.isEmpty)
        #expect(try window.editorDocument.text(in:TextRange(start:0,end:200)) == "Updated README.md\n")
        let names = window.fileTree.tree.rows.map(\.entry.name)
        #expect(paths.allSatisfy(names.contains))
        // A directory in place of a file must report only the open failure.
        let bad = repo.path("blocked.txt")
        try FileManager.default.createDirectory(atPath:bad,withIntermediateDirectories:false)
        pane.openResult([bad],"Saved to disk")
        #expect(failures == ["Saved to disk. Drift could not open blocked.txt."])
    }
}
