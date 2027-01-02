import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The header across the top of a window: in the title bar's room, and
/// clickable there; the folder and the branch; the field that opens the
/// palette; and the gate's light, asked through drift-check in a
/// repository of the test's own.
@MainActor
@Suite("The window's header")
struct HeaderWindowTests {
    private final class Kept {
        var folders: [RepoFolder] = []
    }

    private let kept = Kept()

    private static let repository = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    private static let crypto = "from cryptography.fernet import Fernet\n\n\ndef encrypt(key, data):\n    return Fernet(key).encrypt(data)\n"
    private static let billing = "from cryptography.fernet import Fernet\n\n\ndef export(key, rows):\n    return Fernet(key).encrypt(rows)\n"
    private static let rules = """
    [[require]]
    name = "One way to encrypt"
    calls = "cipher"
    only_in = ["app/security/crypto.py"]

    """

    private func window(_ prepare: (RepoFolder) throws -> Void = { _ in }) throws -> (EditorWindowController, RepoFolder) {
        let folder = try RepoFolder()
        try prepare(folder)
        kept.folders.append(folder)
        let controller = try folder.window()
        try settle(controller)
        return (controller, folder)
    }

    private func settle(_ controller: EditorWindowController) throws {
        let deadline = Date().addingTimeInterval(30)
        while let asked = controller.gitAsked.first, Date() < deadline {
            try controller.git.wait(for: asked, timeout: 30)
        }
        controller.finishCheckingGate()
    }

    private func label(_ button: NSButton) -> String? {
        button.isHidden ? nil : button.attributedTitle.string
    }

    /// The gate's program as the engine's build has it, run as the
    /// repository's git is.
    private func gate(_ controller: EditorWindowController, _ folder: RepoFolder) throws {
        let program = Self.repository.appendingPathComponent("engine/target/debug/drift-check").path
        try #require(FileManager.default.isExecutableFile(atPath: program))
        controller.gateHelper = Assertions.GateHelper(program: program, environment: folder.environment)
    }

    @Test("The header is in the title bar's room, takes clicks there, and says the folder, the branch and what is in front")
    func placeAndWords() throws {
        let (controller, folder) = try window()
        let window = try #require(controller.window)
        let header = controller.header
        #expect(window.titleVisibility == .hidden)
        #expect(header.frame.height > 0)
        #expect(header.frame.height == window.contentView!.safeAreaInsets.top)
        #expect(label(header.folderButton) == "repo")
        #expect(header.folderButton.toolTip == folder.root)
        #expect(label(header.branchButton) == "main")
        #expect(header.paletteField.title == window.title)
        // Without a gate to ask, there is no light.
        #expect(header.gateButton.isHidden)

        // A click on the branch reaches it, though it is where the
        // title bar is.
        let frame = try #require(window.contentView?.superview)
        let point = frame.convert(NSPoint(x: header.branchButton.bounds.midX, y: header.branchButton.bounds.midY), from: header.branchButton)
        #expect(frame.hitTest(point) === header.branchButton)
        let field = frame.convert(NSPoint(x: header.paletteField.bounds.midX, y: header.paletteField.bounds.midY), from: header.paletteField)
        #expect(frame.hitTest(field) === header.paletteField)

        // It follows the checkout.
        try folder.git("switch", "-q", "-c", "topic")
        controller.reloadFolder()
        try settle(controller)
        #expect(label(header.branchButton) == "topic")
    }

    @Test("Full screen reserves its own header below the safe area and restores the title bar on exit")
    func fullScreenHeader() throws {
        let (controller, _) = try window()
        let window = try #require(controller.window)
        let glass = controller.glass
        controller.showChat(nil)
        window.layoutIfNeeded()
        let header = controller.header
        let ordinary = header.frame
        let enter = Notification(name: NSWindow.willEnterFullScreenNotification, object: window)
        let exit = Notification(name: NSWindow.didExitFullScreenNotification, object: window)
        window.delegate?.windowWillEnterFullScreen?(enter)
        for extra: CGFloat in [0, 34, 0] {
            glass.additionalSafeAreaInsets = NSEdgeInsets(top: extra, left: 0, bottom: 0, right: 0)
            window.layoutIfNeeded()
            #expect(header.frame.maxY == glass.safeAreaRect.maxY)
            #expect(header.frame.height >= 28)
            #expect(header.bounds.contains(header.paletteField.frame))
            #expect(header.bounds.contains(header.chatButton.frame))
            for pane in [controller.tabBar, controller.sidebar, controller.chatDock] as [NSView] {
                #expect(pane.frame.maxY == header.frame.minY)
            }
        }
        window.delegate?.windowDidExitFullScreen?(exit)
        window.layoutIfNeeded()
        #expect(header.frame == ordinary)
        window.delegate?.windowWillEnterFullScreen?(enter)
        window.delegate?.windowDidFailToEnterFullScreen?(window)
        window.layoutIfNeeded()
        #expect(header.frame == ordinary)
    }

    @Test("Zoom gives the branch room before the command field, including a failing gate")
    func zoomClearance() throws {
        let (controller, _) = try window()
        let window = try #require(controller.window)
        let header = controller.header
        for width: CGFloat in [1060, 780, 530] {
            window.setContentSize(NSSize(width: width, height: 400))
            for size: CGFloat in [18, 21, 14] {
                controller.theme = EditorTheme.standard.withFontSize(size)
                header.show(light: .init(tone: .bad, label: "1 refused", tip: ""))
                header.show(folders: "shop-api", tip: "")
                header.show(branch: "main", tip: "")
                window.layoutIfNeeded()
                let branch = header.convert(header.branchButton.bounds, from: header.branchButton)
                #expect(branch.maxX + 8 <= header.paletteField.frame.minX)
                #expect(header.paletteField.frame.maxX <= header.chatButton.frame.minX)
                if width >= 780 { #expect(branch.width >= header.branchButton.intrinsicContentSize.width - 1) }
            }
        }
    }

    @Test("The header holds no window wider than it is: a narrow one stays narrow")
    func narrow() throws {
        let (controller, _) = try window()
        let window = try #require(controller.window)
        controller.toggleSidebar(nil)
        window.setContentSize(NSSize(width: 330, height: 400))
        window.layoutIfNeeded()
        let least = window.contentView?.frame.width ?? 0
        #expect(least <= window.minSize.width, "\(least) \(controller.header.subviews.map(\.frame))")
        #expect(controller.header.frame.width == least)
    }

    @Test("Outside a repository there is no branch, and no light")
    func noRepository() throws {
        let folder = try RepoFolder(repository: false)
        kept.folders.append(folder)
        let controller = try folder.window()
        try gate(controller, folder)
        try settle(controller)
        #expect(controller.header.branchButton.isHidden)
        #expect(controller.header.gateButton.isHidden)
        #expect(label(controller.header.folderButton) == "repo")
    }

    @Test("The field in the middle opens the palette")
    func palette() throws {
        let (controller, _) = try window()
        _ = NSApplication.shared
        let before = NSApp.mainMenu
        defer { NSApp.mainMenu = before }
        NSApp.mainMenu = MainMenu.build(keymap: Keymap(defaults: MainMenu.keymapDefaults, file: nil))
        controller.header.paletteField.onClick?()
        #expect(controller.palette != nil)
        controller.palette?.close()
    }

    @Test("The folders' menu marks the one in front and offers to open another")
    func foldersMenu() throws {
        let (controller, _) = try window()
        let menu = controller.foldersMenu()
        #expect(menu.items.map(\.title) == ["repo", "", "Open Folder...", "Add Folder to Window..."])
        #expect(menu.items[0].state == .on)
    }

    @Test("The light: green while nothing new is violated, red with a count when a commit would be refused, each reason opening where it is")
    func light() throws {
        let (controller, folder) = try window { folder in
            try folder.write("app/security/crypto.py", Self.crypto)
            try folder.write(".drift/flow.toml", Self.rules)
            try folder.commit("rules")
        }
        try gate(controller, folder)
        controller.checkGate()
        try settle(controller)
        let header = controller.header
        #expect(controller.gateChecked == .passes)
        #expect(label(header.gateButton) == "passes")
        #expect(header.light?.tone == .good)

        try folder.write("app/billing/export.py", Self.billing)
        controller.checkGate()
        try settle(controller)
        let reasons = controller.gateChecked.reasons
        #expect(reasons.count == 1)
        #expect(reasons.first?.file == "app/billing/export.py")
        #expect(reasons.first?.line == 5)
        #expect(label(header.gateButton) == "1 refused")
        #expect(header.light?.tone == .bad)

        let menu = controller.gateMenu()
        #expect(menu.items.first?.title == "A commit of the working tree would be refused, for 1 thing: click to see it")
        let reason = try #require(menu.items.first { $0.title.hasPrefix("app/billing/export.py:5") })
        #expect(reason.isEnabled)
        #expect(menu.items.suffix(2).map(\.title) == ["Check Again", "Commit Check Status"])
        controller.goToGateReason(reason)
        #expect(controller.currentTab.path == folder.path("app/billing/export.py"))
        #expect(try controller.editorDocument.info().caret.line == 4)

        // Committed past the gate, it is no longer new.
        try folder.commit("export")
        controller.checkGate()
        try settle(controller)
        #expect(controller.gateChecked == .passes)
    }

    @Test("A folder that has no rules has a quiet light")
    func nothingAsserted() throws {
        let (controller, folder) = try window()
        try gate(controller, folder)
        controller.checkGate()
        try settle(controller)
        #expect(controller.gateChecked == .nothingAsserted)
        #expect(label(controller.header.gateButton) == "no rules")
    }

    /// The header as it is drawn, for a pull request: written only when
    /// `DRIFT_CAPTURE_DIR` names a folder.
    @Test("header-*.png: the header drawn, passing and refused", .enabled(if: ProcessInfo.processInfo.environment["DRIFT_CAPTURE_DIR"] != nil))
    func capture() throws {
        let out = URL(fileURLWithPath: ProcessInfo.processInfo.environment["DRIFT_CAPTURE_DIR"] ?? "")
        let (controller, folder) = try window { folder in
            try folder.write("app/security/crypto.py", Self.crypto)
            try folder.write(".drift/flow.toml", Self.rules)
            try folder.commit("rules")
        }
        try gate(controller, folder)
        controller.window?.setContentSize(NSSize(width: 1200, height: 420))
        controller.goToGateReason(WindowHeader.Reason(said: "", file: "app/security/crypto.py", line: 5, column: 12), root: folder.root)
        controller.checkGate()
        try settle(controller)
        try draw(controller, out.appendingPathComponent("header-passes.png"))
        try folder.write("app/billing/export.py", Self.billing)
        controller.goToGateReason(WindowHeader.Reason(said: "", file: "app/billing/export.py", line: 5, column: 12), root: folder.root)
        controller.reloadFolder()
        try settle(controller)
        controller.checkGate()
        try settle(controller)
        #expect(controller.gateChecked.reasons.count == 1)
        try draw(controller, out.appendingPathComponent("header-refused.png"))
    }

    private func draw(_ controller: EditorWindowController, _ url: URL) throws {
        for _ in 0 ..< 5 { RunLoop.main.run(until: Date().addingTimeInterval(0.05)) }
        controller.refresh()
        let view = try #require(controller.window?.contentView?.superview)
        view.layoutSubtreeIfNeeded()
        let rep = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        view.cacheDisplay(in: view.bounds, to: rep)
        let data = try #require(rep.representation(using: .png, properties: [:]))
        try data.write(to: url)
    }
}
