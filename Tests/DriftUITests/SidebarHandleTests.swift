import AppKit
import Testing
@testable import DriftUI

/// The edge that drags: it draws nothing until the pointer is on it,
/// and then a line, so that there is something to aim at.
@MainActor
@Suite("Sidebar handle")
struct SidebarHandleTests {
    private func event(_ type: NSEvent.EventType, x: CGFloat = 4) throws -> NSEvent {
        if type == .mouseEntered || type == .mouseExited {
            return try #require(NSEvent.enterExitEvent(
                with: type, location: CGPoint(x: x, y: 10), modifierFlags: [], timestamp: 0, windowNumber: 0,
                context: nil, eventNumber: 0, trackingNumber: 0, userData: nil
            ))
        }
        return try #require(NSEvent.mouseEvent(
            with: type, location: CGPoint(x: x, y: 10), modifierFlags: [], timestamp: 0, windowNumber: 0,
            context: nil, eventNumber: 0, clickCount: 1, pressure: 1
        ))
    }

    @Test("It is lit while the pointer is on it, and not otherwise")
    func hover() throws {
        let handle = SidebarHandleView(frame: NSRect(x: 0, y: 0, width: SidebarHandleView.width, height: 100))
        #expect(!handle.isLit)
        handle.mouseEntered(with: try event(.mouseEntered))
        #expect(handle.isLit)
        handle.mouseExited(with: try event(.mouseExited))
        #expect(!handle.isLit)
    }

    @Test("It stays lit through a drag, even where the pointer leaves it, until let go")
    func drag() throws {
        let handle = SidebarHandleView(frame: NSRect(x: 0, y: 0, width: SidebarHandleView.width, height: 100))
        handle.mouseEntered(with: try event(.mouseEntered))
        handle.mouseDown(with: try event(.leftMouseDown))
        handle.mouseExited(with: try event(.mouseExited))
        handle.mouseDragged(with: try event(.leftMouseDragged, x: 60))
        #expect(handle.isLit, "the pointer ran ahead of the edge")
        handle.mouseUp(with: try event(.leftMouseUp, x: 60))
        #expect(!handle.isLit, "let go away from it")
    }

    @Test("A press on it is its own, not a move of the window")
    func keepsThePress() {
        #expect(!SidebarHandleView().mouseDownCanMoveWindow)
    }

    @Test("It tracks the pointer for its cursor and its line")
    func tracks() throws {
        let handle = SidebarHandleView(frame: NSRect(x: 0, y: 0, width: SidebarHandleView.width, height: 100))
        handle.updateTrackingAreas()
        let area = try #require(handle.trackingAreas.first)
        #expect(area.options.contains(.cursorUpdate))
        #expect(area.options.contains(.mouseEnteredAndExited))
    }
}
