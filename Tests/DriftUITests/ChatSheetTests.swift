import AppKit
import Testing
@testable import DriftUI

@MainActor
@Suite("Chat review and cancellation")
struct ChatSheetTests {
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
