import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// A test run's windows stay off the screen of whoever is at the machine.
@MainActor
@Suite("Test windows")
struct TestWindowsTests {
    @Test func backgroundRunsOnly() {
        for flag in ["--smoke","--benchmark","--benchmark-preview"] {
            #expect(TestWindows.isBackgroundCheck(arguments:["Drift",flag], updateTest:false))
        }
        #expect(TestWindows.isBackgroundCheck(arguments:["Drift","--confirm-update"], updateTest:true))
        #expect(!TestWindows.isBackgroundCheck(arguments:["Drift","--confirm-update"], updateTest:false))
        #expect(!TestWindows.isBackgroundCheck(arguments:["Drift","project"], updateTest:false))
    }

    @Test("A test run knows it is one")
    func knowsItself() {
        #expect(TestWindows.isTestRun)
    }

    @Test("A window put in front during a test run is there for AppKit and cannot be seen or clicked on")
    func unseen() throws {
        let controller = EditorWindowController(document: try EditorDocument.untitled(in: EngineSession()))
        let window = try #require(controller.window)
        window.makeKeyAndOrderFront(nil)
        defer { window.orderOut(nil) }
        #expect(window.isVisible)
        #expect(window.alphaValue == 0)
        #expect(window.level.rawValue == Int(CGWindowLevelForKey(.minimumWindow)), "beneath the desktop")
    }

    @Test("So is a panel, and one ordered in any other way")
    func panels() throws {
        _ = EditorWindowController(document: try EditorDocument.untitled(in: EngineSession()))
        for show in [{ (p: NSPanel) in p.orderFront(nil) }, { $0.orderFrontRegardless() }, { $0.order(.above, relativeTo: 0) }] {
            let panel = NSPanel(
                contentRect: NSRect(x: 0, y: 0, width: 200, height: 100), styleMask: [.titled], backing: .buffered,
                defer: true
            )
            show(panel)
            #expect(panel.isVisible)
            #expect(panel.alphaValue == 0)
            panel.orderOut(nil)
        }
    }

    @Test("A window is unseen from the start, and stays so when a panel of its own comes up over it")
    func parents() throws {
        let controller = EditorWindowController(document: try EditorDocument.untitled(in: EngineSession()))
        let window = try #require(controller.window)
        #expect(window.alphaValue == 0)
        window.alphaValue = 1
        let panel = NSPanel(
            contentRect: NSRect(x: 0, y: 0, width: 200, height: 100), styleMask: [.borderless], backing: .buffered,
            defer: true
        )
        window.addChildWindow(panel, ordered: .above)
        panel.orderFront(nil)
        defer {
            window.removeChildWindow(panel)
            panel.orderOut(nil)
            window.orderOut(nil)
        }
        #expect(window.alphaValue == 0)
        #expect(panel.alphaValue == 0)
    }
}
