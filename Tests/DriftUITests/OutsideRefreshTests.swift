import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// What a window takes in after a program outside drift has had the
/// engine do something: only what the command could have changed.
@MainActor
@Suite("Windows take in only what a program changed", .serialized)
struct OutsideRefreshTests {
    /// A window on no folder, on a document of `session`.
    private func window(_ session: EngineSession, _ text: String) throws -> EditorWindowController {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session, text: text), contentSize: NSSize(width: 1000, height: 600)
        )
        controller.grid.animation = .off
        controller.usesGit = false
        controller.askToSave = { _ in .cancel }
        controller.window?.layoutIfNeeded()
        return controller
    }

    /// How often each window has brought itself up to date.
    private final class Counts {
        var of: [ObjectIdentifier: Int] = [:]
    }

    private func counting(_ windows: [EditorWindowController]) -> Counts {
        let counts = Counts()
        for window in windows {
            let id = ObjectIdentifier(window)
            window.onStateChange = { counts.of[id, default: 0] += 1 }
        }
        return counts
    }

    @Test("A command that named a document is taken in by the windows that show it, by its number or by its view's, and by no other window")
    func onlyItsWindows() throws {
        let session = try EngineSession()
        let (one, two) = (try window(session, "first"), try window(session, "second"))
        let drift = try WindowDrift(session: session)
        let program = try drift.client()
        let counts = counting([one, two])
        let (first, second) = (one.editorDocument, two.editorDocument)

        try drift.ask(program, "edit.insert", ["doc": Int(first.id), "text": "written from outside "])
        #expect(!one.statusShown.contains("Col 22"), "nothing has told the window yet")
        for window in [one, two] { window.engineWasAskedFromOutside(.document(first.id)) }
        #expect(one.statusShown.contains("Ln 1, Col 22"), "\(one.statusShown)")
        #expect(one.window?.isDocumentEdited == true)
        #expect(counts.of[ObjectIdentifier(one)] == 1)
        #expect(counts.of[ObjectIdentifier(two)] == nil, "the other window shows none of it, and did nothing")

        // By the view's number, as a command may name it.
        try drift.ask(program, "edit.insert", ["view": Int(second.view), "text": "also "])
        for window in [one, two] { window.engineWasAskedFromOutside(.view(second.view)) }
        #expect(two.statusShown.contains("Ln 1, Col 6"), "\(two.statusShown)")
        #expect(counts.of[ObjectIdentifier(one)] == 1)
        #expect(counts.of[ObjectIdentifier(two)] == 1)

        // A document or a view no window shows: nobody does anything.
        for window in [one, two] {
            window.engineWasAskedFromOutside(.document(999_999))
            window.engineWasAskedFromOutside(.view(999_999))
        }
        #expect(counts.of.values.reduce(0, +) == 2)

        // Anything: every window.
        for window in [one, two] { window.engineWasAskedFromOutside(.everything) }
        #expect(counts.of.values.reduce(0, +) == 4)
    }

    @Test("A hundred commands on one document cost the windows that do not show it nothing, and less in all than taking everything in")
    func timed() throws {
        let session = try EngineSession()
        let text = (1...2000).map { "line \($0) of a file that is long enough to be worth drawing" }.joined(separator: "\n")
        // Four windows, each on a document of three tabs' worth: as a
        // person with a few folders open has.
        let windows = try (0..<4).map { _ in try window(session, text) }
        for window in windows {
            for _ in 0..<2 { window.newTab(nil) }
        }
        let target = windows[0].editorDocument.id
        let counts = counting(windows)

        func seconds(_ work: () -> Void) -> Double {
            let start = DispatchTime.now().uptimeNanoseconds
            work()
            return Double(DispatchTime.now().uptimeNanoseconds - start) / 1_000_000_000
        }
        // As it was: every window, every document, after every command.
        let everything = seconds {
            for _ in 0..<100 {
                for window in windows { window.engineWasAskedFromOutside(.everything) }
            }
        }
        #expect(counts.of.values.reduce(0, +) == 400)
        // As it is for a command that names a document.
        let oneDocument = seconds {
            for _ in 0..<100 {
                for window in windows { window.engineWasAskedFromOutside(.document(target)) }
            }
        }
        #expect(counts.of.values.reduce(0, +) == 500, "only the window that shows it")
        // A command that only reads has no window do anything: the
        // server does not call the shell at all (ControlPermissionsTests).
        print(String(
            format: "outside-refresh: 100 commands, 4 windows of 3 tabs: everything %.1f ms, one document %.1f ms, reading 0 ms",
            everything * 1000, oneDocument * 1000
        ))
        #expect(oneDocument < everything, "\(oneDocument) against \(everything)")
    }
}
