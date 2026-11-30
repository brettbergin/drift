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
}
