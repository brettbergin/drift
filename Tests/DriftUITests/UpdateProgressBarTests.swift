import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The thin bar under the update button: how much of an update has
/// come down.
@MainActor
@Suite("The update's progress bar")
struct UpdateProgressBarTests {
    private func controller() throws -> EditorWindowController {
        _ = NSApplication.shared
        let session = try EngineSession()
        return EditorWindowController(
            document: try EditorDocument.untitled(in: session), theme: EditorTheme(appearance: GhosttyAppearance(fontFamilies: ["Menlo"], fontSize: 14), dark: true), contentSize: NSSize(width: 900, height: 500)
        )
    }

    @Test("There is no bar until an update is coming down")
    func hidden() throws {
        let controller = try controller()
        #expect(controller.updateBar.isHidden)
        controller.updateLabel = "Update to 0.2.0"
        controller.window?.layoutIfNeeded()
        #expect(controller.updateBar.isHidden, "an offer is not a download")
    }

    @Test("The bar is thin, as wide as the button's words, just under them, and as full as the download")
    func filled() throws {
        let controller = try controller()
        let window = try #require(controller.window)
        controller.updateLabel = "Installing 0.2.0... 40%"
        controller.updateProgress = .fraction(0.4)
        window.layoutIfNeeded()
        let bar = controller.updateBar
        let button = controller.updateButton
        #expect(!bar.isHidden)
        #expect(!bar.isIndeterminate)
        #expect(bar.frame.height == 2)
        #expect(bar.frame.width == button.frame.width)
        #expect(bar.frame.width > 50, "\(bar.frame)")
        #expect(bar.convert(bar.bounds, to: nil).minX == button.convert(button.bounds, to: nil).minX)
        #expect(bar.convert(bar.bounds, to: nil).minY >= 0, "inside the window")
        #expect(bar.convert(bar.bounds, to: nil).maxY <= button.convert(button.bounds, to: nil).minY + 2)
        #expect(abs(bar.filledFrame.width - bar.bounds.width * 0.4) < 0.01)
        #expect(bar.filledFrame.minX == 0)

        controller.updateProgress = .fraction(1)
        window.layoutIfNeeded()
        #expect(bar.filledFrame.width == bar.bounds.width)
    }

    @Test("A download of unknown length shows a bar that is under way, not one that is part full")
    func indeterminate() throws {
        let controller = try controller()
        let window = try #require(controller.window)
        controller.updateLabel = "Installing 0.2.0..."
        controller.updateProgress = .indeterminate
        window.layoutIfNeeded()
        let bar = controller.updateBar
        #expect(!bar.isHidden)
        #expect(bar.isIndeterminate)
        // A piece of the bar, not a fill from its start.
        #expect(bar.filledFrame.width > 0)
        #expect(bar.filledFrame.width < bar.bounds.width / 2)

        controller.updateProgress = .fraction(0.5)
        window.layoutIfNeeded()
        #expect(!bar.isIndeterminate)
        #expect(abs(bar.filledFrame.width - bar.bounds.width * 0.5) < 0.01)
    }

    @Test("The bar goes when the download does, and the button is where it was")
    func goes() throws {
        let controller = try controller()
        let window = try #require(controller.window)
        controller.updateLabel = "Update to 0.2.0"
        window.layoutIfNeeded()
        let before = controller.updateButton.frame
        controller.updateProgress = .fraction(0.4)
        window.layoutIfNeeded()
        #expect(controller.updateButton.frame == before, "the bar takes no room from the status line")
        controller.updateProgress = nil
        window.layoutIfNeeded()
        #expect(controller.updateBar.isHidden)
        #expect(controller.updateButton.frame == before)
    }

    @Test("The bar is the button's color")
    func color() throws {
        let controller = try controller()
        controller.updateProgress = .fraction(0.4)
        #expect(controller.updateBar.tint == Rice.focus)
    }
}
