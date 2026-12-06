import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The editor window, apart from its panes.
@MainActor
@Suite("EditorWindowController")
struct EditorWindowTests {
    @Test("A window opened for someone who is waiting on it is not part of the session")
    func transientWindowsAreNotSaved() throws {
        _ = NSApplication.shared
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("drift-window-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }
        let file = directory.appendingPathComponent("COMMIT_EDITMSG")
        try Data("subject\n".utf8).write(to: file)

        let controller = EditorWindowController(document: try EditorDocument.open(path: file.path, in: EngineSession()))
        controller.refresh()
        #expect(!controller.isTransient)
        #expect(controller.sessionWindow() != nil)
        // `drift --wait`: git's commit message is not somewhere to come
        // back to next time drift starts.
        controller.isTransient = true
        #expect(controller.sessionWindow() == nil)
    }

    @Test("A window offers an update while there is one, in its status line")
    func updateButton() throws {
        _ = NSApplication.shared
        let controller = EditorWindowController(document: try EditorDocument.untitled(in: EngineSession()))
        #expect(controller.updateButton.isHidden, "nothing to offer, nothing shown")

        var pressed = 0
        controller.onUpdate = { pressed += 1 }
        controller.updateLabel = "Update to 0.2.0"
        #expect(!controller.updateButton.isHidden)
        #expect(controller.updateButton.title == "Update to 0.2.0")
        controller.window?.layoutIfNeeded()
        let button = controller.updateButton.frame
        #expect(button.width > 0)
        #expect(button.minX >= 12, "at the left, where the status text is not")
        #expect(button.maxY < controller.grid.frame.minY + 1, "below the panes")

        controller.updateButton.performClick(nil)
        #expect(pressed == 1)

        controller.updateLabel = "Installing 0.2.0..."
        #expect(controller.updateButton.title == "Installing 0.2.0...")

        controller.updateLabel = nil
        #expect(controller.updateButton.isHidden)
    }

    @Test("A window says which version of drift is running, at the left of its status line, before any update")
    func versionLabel() throws {
        _ = NSApplication.shared
        let controller = EditorWindowController(document: try EditorDocument.untitled(in: EngineSession()))
        let window = try #require(controller.window)
        #expect(controller.versionField.isHidden, "no version given, none shown")

        controller.versionLabel = "v0.1.15"
        controller.updateLabel = "New version 0.1.16 available"
        window.layoutIfNeeded()
        #expect(!controller.versionField.isHidden)
        #expect(controller.versionField.stringValue == "v0.1.15")
        // A text field keeps two points clear at each end of its text,
        // outside where it is laid out.
        let clear: CGFloat = 2
        #expect(controller.versionField.frame.minX == 12 - clear, "at the left edge")
        #expect(controller.versionField.frame.width > 0)
        #expect(controller.updateButton.frame.minX - controller.versionField.frame.maxX == 12 - clear, "the update right after it")
        #expect(controller.versionField.frame.maxY < controller.grid.frame.minY + 1, "below the panes")

        controller.updateLabel = nil
        window.layoutIfNeeded()
        #expect(!controller.versionField.isHidden, "shown whether or not there is an update")

        controller.versionLabel = nil
        controller.updateLabel = "New version 0.1.16 available"
        window.layoutIfNeeded()
        #expect(controller.versionField.isHidden)
        #expect(controller.updateButton.frame.minX == 12, "the update back at the edge")
    }

    @Test("The status text gives way to the update button rather than run under it")
    func statusBesideTheButton() throws {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: EngineSession()), contentSize: NSSize(width: 420, height: 240)
        )
        controller.updateLabel = "Update to 0.2.0"
        controller.window?.layoutIfNeeded()
        #expect(controller.statusFrame.minX >= controller.updateButton.frame.maxX)
    }

    @Test("The status line says what language the document is in")
    func statusLanguage() throws {
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let session = try EngineSession()
        try session.configureSyntax(packs: root.appendingPathComponent("packs"), grammars: root.appendingPathComponent("build/grammars"))
        let document = try EditorDocument.untitled(in: session, text: "x = 1")
        #expect(EditorWindowController.statusLine(try document.info()) == "Ln 1, Col 1   Spaces: 4   UTF-8   LF")
        try document.setLanguage("python")
        #expect(EditorWindowController.statusLine(try document.info()) == "Ln 1, Col 1   Spaces: 4   UTF-8   LF   Python")
    }
}
