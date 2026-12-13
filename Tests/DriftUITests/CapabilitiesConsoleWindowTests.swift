import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The Flow Console's Capabilities section in a window: a capability's
/// heading is one line, and each of its ways is a row whose buttons are
/// short, say what they do in full on hover, and line up with the rows
/// above and below.
@MainActor
@Suite("Capabilities in the console", .serialized)
struct CapabilitiesConsoleWindowTests {
    private final class Kept {
        var folders: [FlowFolder] = []
    }

    private let kept = Kept()

    private static let files = [
        "app/chat.py": """
        import hashlib


        def fingerprint(text):
            return hashlib.sha256(text.encode()).hexdigest()

        """,
        "app/series.py": """
        import hashlib


        def etag(rows):
            return hashlib.sha256(repr(rows).encode()).hexdigest()


        def cache_key(name, version):
            return hashlib.sha1(f"{name}:{version}".encode()).hexdigest()

        """,
        "app/views.py": """
        from app.chat import fingerprint
        from app.series import cache_key, etag


        def show(text, rows):
            return fingerprint(text) + etag(rows) + cache_key("v", 1)

        """,
    ]

    /// The console at Capabilities on a folder that hashes three ways,
    /// its census done, and the capability with the most ways open.
    private func opened() throws -> (FlowConsoleTab, CapabilitiesConsole.Capability, EditorWindowController) {
        let folder = try FlowFolder(Self.files)
        kept.folders.append(folder)
        let controller = try folder.window()
        controller.window?.setContentSize(NSSize(width: 1100, height: 900))
        let console = try #require(controller.openFlowConsole(at: .capabilities))
        console.tell = { _, _ in }
        let until = Date().addingTimeInterval(60)
        while console.caps.found == nil || console.caps.working != nil, Date() < until {
            RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        }
        let found = try #require(console.caps.found, "the scan did not finish")
        let capability = try #require(found.capabilities.max { $0.ways.count < $1.ways.count })
        try #require(capability.ways.count >= 2, "\(found.capabilities.map { ($0.name, $0.ways.count) })")
        console.showCapability(capability.name)
        controller.window?.layoutIfNeeded()
        return (console, capability, controller)
    }

    @Test("A capability's heading is one line: how sure and through what beside it, whether it is enforced at its end")
    func aCapabilitysHeadingIsOneLine() throws {
        let (console, capability, _) = try opened()
        let key = "caps.\(capability.name)"
        let counts = try #require(console.control("\(key).counts") as? NSTextField)
        #expect(counts.stringValue == capability.summary)
        #expect(counts.toolTip == capability.counts)
        #expect(counts.maximumNumberOfLines <= 1)
        let enforced = try #require(console.control("\(key).enforced") as? NSTextField)
        #expect(enforced.stringValue == "Not enforced")
        #expect(enforced.toolTip == CapabilitiesConsole.notHeld)
        let title = try #require(console.control(key))
        #expect(abs(title.convert(title.bounds, to: nil).midY - enforced.convert(enforced.bounds, to: nil).midY) < 6)
    }

    @Test("A way's buttons are short, say what they do in full on hover, and line up at the card's end from row to row")
    func aWaysButtonsLineUp() throws {
        let (console, capability, _) = try opened()
        let key = "caps.\(capability.name)"
        var lefts: [CGFloat] = []
        var rights: [CGFloat] = []
        for index in capability.ways.indices {
            let choose = try #require(console.control("\(key).way.\(index).choose") as? NSButton)
            #expect(choose.title == "Make Standard")
            #expect(choose.toolTip == CapabilitiesConsole.chooseTip(does: capability.does, held: false))
            let why = try #require(console.control("\(key).way.\(index).why") as? NSButton)
            #expect(why.title == "Why")
            let chooseFrame = choose.convert(choose.bounds, to: nil)
            let whyFrame = why.convert(why.bounds, to: nil)
            #expect(chooseFrame.maxX <= whyFrame.minX)
            lefts.append(whyFrame.minX)
            rights.append(whyFrame.maxX)
        }
        #expect(Set(lefts.map { Int($0.rounded()) }).count == 1, "the buttons start at \(lefts)")
        // At the end of the card, where its heading says whether it is
        // enforced: the text has the rest of its width.
        let enforced = try #require(console.control("\(key).enforced"))
        let end = enforced.convert(enforced.bounds, to: nil).maxX
        #expect(abs((rights.first ?? 0) - end) < 4, "Why ends at \(rights), the heading at \(end)")
    }

    @Test("A way's line under its name is short and one line; hovering says it in full")
    func aWaysLineIsShort() throws {
        let (console, capability, _) = try opened()
        let key = "caps.\(capability.name)"
        for (index, way) in capability.ways.enumerated() {
            let detail = try #require(console.control("\(key).way.\(index).detail") as? NSTextField)
            #expect(detail.stringValue == Assertions.soft(way.summary))
            #expect(detail.toolTip?.hasPrefix(way.detail) == true)
            #expect(detail.cell?.lineBreakMode == .byTruncatingTail)
            #expect(!detail.cell!.wraps)
        }
    }
}
