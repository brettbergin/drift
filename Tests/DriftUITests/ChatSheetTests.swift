import AppKit
import Testing
import DriftCore
@testable import DriftUI

@MainActor
@Suite("Chat review and cancellation")
struct ChatSheetTests {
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
        #expect(host.chatDock.frame.minX == host.grid.frame.maxX)
        #expect(pane.prompt.frame.width > 250)
        #expect(pane.transcript.enclosingScrollView?.frame.height ?? 0 > 100)
        pane.provider.selectItem(withTitle: "Local")
        _ = pane.provider.sendAction(pane.provider.action, to: pane.provider.target)
        #expect((pane.model as NSControl) is NSPopUpButton)
        pane.setModels(["qwen"])
        pane.model.selectItem(withTitle: "qwen")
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
        #expect(pane.port.convert(pane.port.bounds, to: host.chatDock).maxX <= host.chatDock.frame.width)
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
        try #require(sheet.provider.itemTitles.contains("Local"))
        for index in 0..<4 {
            for mode in ["Ask", "Plan", "Edit", "Agent"] {
                sheet.provider.selectItem(at: index)
                _ = sheet.provider.sendAction(sheet.provider.action, to: sheet.provider.target)
                #expect(sheet.port.isHidden == (index != 3))
                #expect(sheet.port.stringValue == "1234")
                if index == 3 { sheet.port.stringValue = "11434" }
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
                sheet.provider.selectItem(at: (index + 1) % 4)
                _ = sheet.provider.sendAction(sheet.provider.action, to: sheet.provider.target)
                #expect(sheet.port.stringValue == "1234")
                #expect(!sheet.sendButton.isEnabled)
                #expect(sheet.transcript.string.isEmpty && sheet.selectedModel == nil && sheet.model.numberOfItems == 1)
                #expect(sheet.file.stringValue.isEmpty && sheet.prompt.string.isEmpty)
                #expect(sheet.source.state == .off)
            }
        }
    }

    @Test("A repair has a new approval boundary and keeps the original review visible")
    func agent() {
        let sheet = ChatSheet(root: "/tmp", file: "one.py")
        #expect(sheet.mode.itemTitles.contains("Agent"))
        sheet.mode.selectItem(withTitle: "Agent")
        sheet.receive(["review": "First proposal"])
        sheet.receive(["preview": "Repair request after blocked check"])
        #expect(sheet.sendButton.title == "Send")
        #expect(sheet.transcript.string.contains("First proposal"))
        sheet.receive(["review": "Correction"])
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
        sheet.provider.selectItem(withTitle: "Local")
        _ = sheet.provider.sendAction(sheet.provider.action, to: sheet.provider.target)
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
        sheet.port.stringValue = "11434"
        sheet.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: sheet.port))
        #expect(sheet.selectedModel == nil && !sheet.model.isEnabled)
        sheet.loadModels()
        try await waitOnMain(seconds: 3) { sheet.reload.isEnabled }
        #expect(sheet.status.stringValue.contains("No models"))
        sheet.port.stringValue = "8000"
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

    @Test("Return sends only plain questions, keeps completed turns and isolates file review")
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
        sheet.attach("sample.py")
        sheet.prompt.string = "with files"
        sheet.submit()
        try await waitOnMain(seconds: 3) { sheet.sendButton.isEnabled }
        #expect(!sheet.transcript.string.contains("with files"))
        sheet.stop(nil)
        sheet.model.selectItem(at: 2)
        _ = sheet.model.sendAction(sheet.model.action, to: sheet.model.target)
        #expect(sheet.history.turns.isEmpty)
        sheet.clear()
        #expect(sheet.details.string.isEmpty)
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
