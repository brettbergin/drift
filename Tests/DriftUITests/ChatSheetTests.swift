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
        pane.model.stringValue = "qwen"
        pane.prompt.stringValue = "Explain this project"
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
        #expect(pane.prompt.stringValue == "Explain this project")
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
        #expect(pane.model.frame.width > 80)
        #expect(pane.prompt.delegate != nil)
        #expect(pane.prompt.delegate?.control?(pane.prompt, textView: NSTextView(),
                                               doCommandBy: #selector(NSResponder.cancelOperation(_:))) == true)
        #expect(host.chatDock.isHidden)
        host.letGoOfFolder()
        #expect(host.chat == nil && host.chatDock.isHidden)
        #expect(pane.transcript.string.isEmpty && pane.prompt.stringValue.isEmpty)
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
                sheet.model.stringValue = "private-model"
                sheet.prompt.stringValue = "question"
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
                #expect(sheet.transcript.string.isEmpty && sheet.model.stringValue.isEmpty)
                #expect(sheet.file.stringValue.isEmpty && sheet.prompt.stringValue.isEmpty)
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
        #expect(sheet.transcript.string.contains("blocked check"))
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
        sheet.model.stringValue = "fixture"
        sheet.prompt.stringValue = "Explain"
        #expect(sheet.source.state == .off)
        sheet.preview()
        try await waitOnMain(seconds: 3) { sheet.sendButton.isEnabled }
        #expect(sheet.sendButton.isEnabled)
        #expect(!sheet.transcript.isEditable)
        #expect(!sheet.provider.isEnabled)
        sheet.send()
        try await waitOnMain(seconds: 3) { sheet.provider.isEnabled }
        #expect(sheet.transcript.string.contains("A response"))
        sheet.preview()
        try await waitOnMain(seconds: 3) { sheet.sendButton.isEnabled }
        sheet.stop(nil)
        #expect(!sheet.sendButton.isEnabled)
        sheet.preview()
        try await waitOnMain(seconds: 3) { sheet.sendButton.isEnabled }
        sheet.active = { false }
        sheet.send()
        #expect(sheet.transcript.string.isEmpty)
        #expect(sheet.prompt.stringValue.isEmpty)
        #expect(!sheet.sendButton.isEnabled)
        #expect(!FileManager.default.fileExists(atPath: root.appendingPathComponent("one.py").path))
    }
}
