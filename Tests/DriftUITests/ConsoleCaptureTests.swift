import AppKit
import DriftCore
import ImageIO
import Testing
import UniformTypeIdentifiers
@testable import DriftUI

/// Pictures of the Flow Console's pages, drawn from drift's own views,
/// for looking at a change to how they are laid out.
///
/// Skipped unless `DRIFT_CONSOLE_CAPTURE_DIR` names a folder to write
/// them to:
///
///     DRIFT_CONSOLE_CAPTURE_DIR=/tmp/console swift test --filter ConsoleCaptures
///
/// The window is a test window, unseen as every window in a test run is
/// (`TestWindows`), on an invented folder in a temporary directory with
/// a repository of its own; git runs with an environment of its own, and
/// the gate through this checkout's `drift-check`.
@MainActor
@Suite("Console captures", .serialized, .enabled(if: ProcessInfo.processInfo.environment["DRIFT_CONSOLE_CAPTURE_DIR"] != nil))
struct ConsoleCaptures {
    private static let root = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    private static var out: URL {
        URL(fileURLWithPath: ProcessInfo.processInfo.environment["DRIFT_CONSOLE_CAPTURE_DIR"] ?? "")
    }

    private final class Kept {
        var folders: [FlowFolder] = []
    }

    private let kept = Kept()

    private static let chat = """
    import hashlib
    import hmac

    KEY = b"k"


    def fingerprint(text):
        return hashlib.sha256(text.encode()).hexdigest()


    def sign(body):
        return hmac.new(KEY, body, "sha256").hexdigest()


    def token(user):
        return hmac.new(KEY, user.encode(), "sha256").hexdigest()


    def check(user, given):
        return hmac.new(KEY, user.encode(), "sha256").hexdigest() == given

    """

    private static let series = """
    import hashlib

    from flask import request

    import db


    def etag(rows):
        return hashlib.sha256(repr(rows).encode()).hexdigest()


    def search():
        q = request.args.get("q")
        return db.run_query(q)

    """

    private static let db = "def run_query(q):\n    cursor.execute(q)\n"

    private static func environment(_ home: String) -> [String: String] {
        ["HOME": home, "GIT_CONFIG_GLOBAL": "\(home)/gitconfig", "GIT_CONFIG_NOSYSTEM": "1", "GIT_AUTHOR_NAME": "Ada",
         "GIT_AUTHOR_EMAIL": "ada@example.com", "GIT_COMMITTER_NAME": "Ada", "GIT_COMMITTER_EMAIL": "ada@example.com"]
    }

    private static func git(_ arguments: [String], in folder: String, home: String) throws {
        let ran = Assertions.run("/usr/bin/env", ["git"] + arguments, in: folder, environment: environment(home))
        try #require(ran.exit == 0, "git \(arguments): \(ran.err)")
    }

    @Test("Every page of the console, the Rules page with its form closed and open")
    func pages() throws {
        let folder = try FlowFolder([
            "src/command_center/chat.py": Self.chat, "src/command_center/api/series.py": Self.series,
            "src/command_center/db.py": Self.db,
        ])
        kept.folders.append(folder)
        let top = folder.top.path
        let home = top + "/.home"
        try FileManager.default.createDirectory(atPath: home, withIntermediateDirectories: true)
        try Data("[user]\n\tname = Ada\n\temail = ada@example.com\n".utf8).write(to: URL(fileURLWithPath: home + "/gitconfig"))
        try Data(".home\n".utf8).write(to: URL(fileURLWithPath: top + "/.gitignore"))
        try Self.git(["init", "-q", "-b", "main"], in: top, home: home)
        try Self.git(["add", "src", ".gitignore"], in: top, home: home)
        try Self.git(["commit", "-q", "-m", "first"], in: top, home: home)

        let controller = try folder.window()
        controller.window?.setContentSize(NSSize(width: 1400, height: 1500))
        controller.window?.appearance = NSAppearance(named: .darkAqua)
        let fill = Fill(frame: controller.glass.bounds)
        fill.autoresizingMask = [.width, .height]
        controller.glass.addSubview(fill, positioned: .below, relativeTo: nil)
        controller.window?.layoutIfNeeded()

        let console = try #require(controller.openFlowConsole(at: .requirements))
        console.tell = { _, _ in }
        let program = Self.root.appendingPathComponent("engine/target/debug/drift-check").path
        try #require(FileManager.default.isExecutableFile(atPath: program))
        console.helper = Assertions.GateHelper(program: program, environment: Self.environment(home))
        console.gateProgram = { Assertions.GateProgram(path: program, said: nil) }
        console.readStands()
        console.finishGateWork()
        (console.control("gate.install") as? NSButton)?.performClick(nil)
        console.finishGateWork()

        // A census, and each family's first way made the one way.
        console.confirmProposal = { _ in true }
        (console.control("census.take") as? NSButton)?.performClick(nil)
        try console.finishCensus()
        for kind in ["(hash)", "(token)", "(mac)"] {
            guard let family = (0 ..< 20).first(where: { (console.control("census.\($0)") as? NSButton)?.title.contains(kind) == true })
            else { continue }
            (console.control("census.\(family)") as? NSButton)?.performClick(nil)
            (console.control("census.\(family).way.0.choose") as? NSButton)?.performClick(nil)
            console.show(pane: .ways)
            if console.census == nil || console.census?.done != true {
                (console.control("census.take") as? NSButton)?.performClick(nil)
                try console.finishCensus()
            }
        }
        controller.checkArchitectureIfDue(at: Date().addingTimeInterval(60))
        try controller.finishCheckingArchitecture()
        controller.findFlows(nil)
        try controller.finishLookingForFlows()
        console.readStands()
        console.finishGateWork()
        console.message = nil
        console.show(pane: .assertions)
        settle(controller, seconds: 0.3)

        for section in FlowConsole.Section.allCases {
            console.show(section)
            settle(controller, seconds: section == .capabilities ? 4 : 0.3)
            try write(controller, "\(section.rawValue).png")
        }
        console.show(.requirements)
        (console.control("requirements.add") as? NSButton)?.performClick(nil)
        settle(controller, seconds: 0.3)
        try write(controller, "requirements-form.png")
        try more(console, controller)
    }

    /// The Capabilities page of a folder of one's own, read where it is
    /// and never written to, with one capability open: for looking at
    /// how a large folder's ways are laid out.
    ///
    ///     DRIFT_CONSOLE_CAPTURE_DIR=/tmp/console \
    ///     DRIFT_CONSOLE_CAPTURE_FOLDER=~/code/app DRIFT_CONSOLE_CAPTURE_CAPABILITY=hashing \
    ///     swift test --filter ConsoleCaptures
    @Test("The Capabilities page of a folder named, a capability open",
          .enabled(if: ProcessInfo.processInfo.environment["DRIFT_CONSOLE_CAPTURE_FOLDER"] != nil))
    func capabilitiesOfAFolder() throws {
        let environment = ProcessInfo.processInfo.environment
        let path = (environment["DRIFT_CONSOLE_CAPTURE_FOLDER"] ?? "") as NSString
        let asked = (environment["DRIFT_CONSOLE_CAPTURE_CAPABILITY"] ?? "hashing").lowercased()
        _ = NSApplication.shared
        let session = try EngineSession()
        try session.configureSyntax(packs: Self.root.appendingPathComponent("packs"), grammars: Self.root.appendingPathComponent("build/grammars"))
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: 1100, height: 1400)
        )
        controller.grid.animation = .off
        controller.usesGit = false
        controller.window?.appearance = NSAppearance(named: .darkAqua)
        let fill = Fill(frame: controller.glass.bounds)
        fill.autoresizingMask = [.width, .height]
        controller.glass.addSubview(fill, positioned: .below, relativeTo: nil)
        let workspace = try Workspace.open(path: path.expandingTildeInPath, in: session)
        try workspace.finishIndexing()
        controller.openFolder(workspace)
        controller.window?.layoutIfNeeded()

        let console = try #require(controller.openFlowConsole(at: .capabilities))
        console.tell = { _, _ in }
        let until = Date().addingTimeInterval(900)
        while console.caps.found == nil || console.caps.working != nil, Date() < until {
            RunLoop.main.run(until: Date().addingTimeInterval(0.2))
        }
        let found = try #require(console.caps.found, "the scan did not finish")
        settle(controller, seconds: 1)
        try write(controller, "capabilities-folder.png")
        let capability = try #require(found.capabilities.first {
            $0.name.lowercased() == asked || $0.called.lowercased() == asked || $0.called.lowercased().hasPrefix(asked)
        }, "no capability \(asked): \(found.capabilities.map(\.called))")
        console.showCapability(capability.name)
        settle(controller, seconds: 1)
        // Its heading at the top of the page.
        if let heading = console.control("caps.\(capability.name)"), let scroll = heading.enclosingScrollView,
           let page = scroll.documentView {
            let at = heading.convert(NSPoint.zero, to: page)
            let top = page.isFlipped ? at.y - 60 : page.bounds.height - at.y - 60
            scroll.contentView.scroll(to: NSPoint(x: 0, y: max(top, 0)))
            scroll.reflectScrolledClipView(scroll.contentView)
        }
        settle(controller, seconds: 0.5)
        try write(controller, "capabilities-folder-\(capability.name).png")
    }

    /// The other parts of the Assertions page, and a row opened.
    private func more(_ console: FlowConsoleTab, _ controller: EditorWindowController) throws {
        (console.control("requirement.form.cancel") as? NSButton)?.performClick(nil)
        (console.control("requirement.0.toggle") as? NSButton)?.performClick(nil)
        settle(controller, seconds: 0.3)
        try write(controller, "requirements-row-open.png")
        for pane in [Assertions.Pane.accepted, .ways] {
            console.show(pane: pane)
            settle(controller, seconds: 0.3)
            try write(controller, "requirements-\(pane.rawValue).png")
        }
        // A family opened: what it calls, and its ways.
        if let census = console.census,
           let family = census.families.indices.max(by: { census.families[$0].callees.count < census.families[$1].callees.count }) {
            (console.control("census.\(family)") as? NSButton)?.performClick(nil)
            settle(controller, seconds: 0.3)
            try write(controller, "requirements-ways-open.png")
            (console.control("census.\(family)") as? NSButton)?.performClick(nil)
        }
        console.show(pane: .assertions)
    }

    private final class Fill: NSView {
        override func draw(_: NSRect) {
            NSColor(srgbRed: 0.145, green: 0.145, blue: 0.155, alpha: 1).setFill()
            bounds.fill()
        }
    }

    private func settle(_ controller: EditorWindowController, seconds: Double) {
        // A window nobody sees lays itself out only when told to: first,
        // so that what follows a change of width has run before the
        // picture is taken.
        controller.window?.layoutIfNeeded()
        let until = Date().addingTimeInterval(seconds)
        while Date() < until { RunLoop.main.run(until: Date().addingTimeInterval(0.05)) }
        controller.window?.layoutIfNeeded()
        controller.window?.displayIfNeeded()
    }

    private func write(_ controller: EditorWindowController, _ name: String) throws {
        let view = try #require(controller.window?.contentView?.superview)
        view.layoutSubtreeIfNeeded()
        let bounds = view.bounds
        let bitmap = try #require(NSBitmapImageRep(
            bitmapDataPlanes: nil, pixelsWide: Int(bounds.width * 2), pixelsHigh: Int(bounds.height * 2),
            bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
            bytesPerRow: 0, bitsPerPixel: 0
        ))
        bitmap.size = bounds.size
        view.cacheDisplay(in: bounds, to: bitmap)
        let picture = try #require(bitmap.cgImage)
        try FileManager.default.createDirectory(at: Self.out, withIntermediateDirectories: true)
        let url = Self.out.appendingPathComponent(name)
        let destination = try #require(CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil))
        CGImageDestinationAddImage(destination, picture, [kCGImagePropertyDPIWidth: 144, kCGImagePropertyDPIHeight: 144] as CFDictionary)
        #expect(CGImageDestinationFinalize(destination))
    }
}
