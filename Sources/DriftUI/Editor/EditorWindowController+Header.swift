import AppKit
import DriftCore

// The header across the top of the window (HeaderBarView): the gate's
// light, the folders and the branch, and the palette's field. The gate
// is asked through the app's `drift-check`, off the main thread, one
// check at a time: wanted again while one is out, it is asked again
// when that one comes back. It is asked when the window comes to a
// folder, when git says the checkout moved, and when a file is saved.

extension EditorWindowController {
    /// Puts the header in the title bar's room, over the glass.
    func placeHeader() {
        guard let window, let glass = window.contentView else { return }
        // The field in the middle says what the title said.
        window.titleVisibility = .hidden
        header.translatesAutoresizingMaskIntoConstraints = false
        glass.addSubview(header)
        // The transparent title bar can disappear entirely in full screen.
        // Give the header its own row there and follow the system safe area.
        titleBarConstraints = [
            header.topAnchor.constraint(equalTo: glass.topAnchor),
            header.bottomAnchor.constraint(equalTo: glass.safeAreaLayoutGuide.topAnchor),
        ]
        fullScreenHeaderConstraints = [
            header.topAnchor.constraint(equalTo: glass.safeAreaLayoutGuide.topAnchor),
            header.heightAnchor.constraint(equalToConstant: 32),
        ]
        NSLayoutConstraint.activate([
            header.leadingAnchor.constraint(equalTo: glass.leadingAnchor),
            header.trailingAnchor.constraint(equalTo: glass.trailingAnchor),
            tabBar.topAnchor.constraint(equalTo: header.bottomAnchor),
            sidebar.topAnchor.constraint(equalTo: header.bottomAnchor),
        ])
        layoutHeader(fullScreen: window.styleMask.contains(.fullScreen))
        header.onPalette = { [weak self] in self?.showCommandPalette(nil) }
        header.onBranch = { [weak self] _ in self?.switchBranch(nil) }
        header.onFolders = { [weak self] view in self?.showFoldersMenu(under: view) }
        header.onGate = { [weak self] view in self?.showGateMenu(under: view) }
        header.paletteField.keys = Self.paletteKeys() ?? header.paletteField.keys
    }

    private func layoutHeader(fullScreen: Bool) {
        NSLayoutConstraint.deactivate(fullScreen ? titleBarConstraints : fullScreenHeaderConstraints)
        NSLayoutConstraint.activate(fullScreen ? fullScreenHeaderConstraints : titleBarConstraints)
    }

    public func windowWillEnterFullScreen(_ notification: Notification) {
        layoutHeader(fullScreen: true)
    }

    public func windowDidFailToEnterFullScreen(_ window: NSWindow) {
        layoutHeader(fullScreen: false)
    }

    public func windowDidExitFullScreen(_ notification: Notification) {
        layoutHeader(fullScreen: false)
    }

    /// The palette's keys as the menu has them now.
    private static func paletteKeys() -> String? {
        guard let item = NSApp.mainMenu.flatMap({ find(#selector(showCommandPalette(_:)), in: $0) }),
              !item.keyEquivalent.isEmpty else { return nil }
        var said = ""
        let mask = item.keyEquivalentModifierMask
        if mask.contains(.control) { said += "\u{2303}" }
        if mask.contains(.option) { said += "\u{2325}" }
        if mask.contains(.shift) || item.keyEquivalent != item.keyEquivalent.lowercased() { said += "\u{21E7}" }
        if mask.contains(.command) { said += "\u{2318}" }
        return said + item.keyEquivalent.uppercased()
    }

    private static func find(_ action: Selector, in menu: NSMenu) -> NSMenuItem? {
        for item in menu.items {
            if item.action == action { return item }
            if let sub = item.submenu, let found = find(action, in: sub) { return found }
        }
        return nil
    }

    /// Shows what the header says now: called with the rest of what the
    /// window shows (`refresh`).
    func refreshHeader() {
        header.font = theme.mono(11)
        let extra = max(0, ceil(header.font.ascender - header.font.descender) + 6 - 28)
        titleBarConstraints.last?.constant = extra
        fullScreenHeaderConstraints.last?.constant = 32 + extra
        header.show(title: window?.title ?? "")
        let names = folders.map(\.name)
        let front = workspace
        var folderTip = front.map { "\($0.root)" }
        if folders.count > 1 { folderTip = folders.map(\.root).joined(separator: "\n") }
        header.show(folders: WindowHeader.folders(names, front: front?.name), tip: folderTip)
        if let status = gitStatus {
            var tip = "Switch Branch..."
            if let upstream = status.head.upstream { tip = "Follows \(upstream). Click to switch branch" }
            header.show(branch: WindowHeader.branch(status.head), tip: tip)
        } else {
            header.show(branch: nil, tip: nil)
        }
        header.show(light: gateChecked == .unknown && gateFolder == nil ? nil : gateChecked.light)
    }

    // MARK: The gate

    /// Asks the gate how the working tree stands, unless it was asked
    /// of the same folder within `quiet`; one check at a time.
    func checkGate() {
        let folder = gitStatus?.root
        guard let folder, let helper = gateHelper else {
            gateFolder = nil
            gateChecked = .unknown
            refreshHeader()
            return
        }
        if folder != gateFolder {
            gateFolder = folder
            gateChecked = .checking
            refreshHeader()
        }
        guard !gateRunning else {
            gateWanted = true
            return
        }
        gateRunning = true
        gateChecks += 1
        let inbox = gateInbox
        gateWork.enter()
        DispatchQueue.global(qos: .utility).async { [gateWork] in
            let gate = WindowHeader.gate(helper.run(WindowHeader.checkArguments(folder: folder), in: folder))
            inbox.put((gate, folder))
            gateWork.leave()
        }
        if gateTimer == nil {
            gateTimer = Timer.scheduledTimer(withTimeInterval: 0.05, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.takeInGate() }
            }
        }
    }

    /// Takes in what the check came to, once it is in.
    func takeInGate() {
        guard let (gate, folder) = gateInbox.take() else { return }
        gateTimer?.invalidate()
        gateTimer = nil
        gateRunning = false
        // Another folder came in front while it was out.
        if folder == gateFolder { gateChecked = gate }
        refreshHeader()
        if gateWanted || folder != gateFolder {
            gateWanted = false
            checkGate()
        }
    }

    /// Does not return until the gate's checks are over and taken in:
    /// for tests.
    public func finishCheckingGate() {
        while gateRunning {
            gateWork.wait()
            takeInGate()
        }
    }

    /// The gate's light was clicked: what a commit would be refused for,
    /// each opening where it is, and the way to the gate's status.
    func showGateMenu(under view: NSView) {
        let menu = gateMenu()
        menu.popUp(positioning: nil, at: NSPoint(x: 0, y: view.bounds.height + 4), in: view)
    }

    /// What the light's menu holds.
    func gateMenu() -> NSMenu {
        let menu = NSMenu()
        menu.autoenablesItems = false
        let heading = NSMenuItem(title: gateChecked.light.tip, action: nil, keyEquivalent: "")
        heading.isEnabled = false
        menu.addItem(heading)
        let reasons = gateChecked.reasons
        if !reasons.isEmpty { menu.addItem(.separator()) }
        for (index, reason) in reasons.enumerated() {
            let title = reason.place.map { "\($0)   \(reason.said)" } ?? reason.said
            let item = NSMenuItem(title: title, action: #selector(goToGateReason(_:)), keyEquivalent: "")
            item.target = self
            item.tag = index
            item.isEnabled = reason.file != nil
            menu.addItem(item)
        }
        menu.addItem(.separator())
        let again = NSMenuItem(title: "Check Again", action: #selector(checkGateAgain(_:)), keyEquivalent: "")
        again.target = self
        again.isEnabled = gateFolder != nil
        menu.addItem(again)
        let status = NSMenuItem(title: "Commit Check Status", action: #selector(showGateStatus(_:)), keyEquivalent: "")
        status.target = self
        menu.addItem(status)
        return menu
    }

    @objc func checkGateAgain(_: Any?) {
        checkGate()
    }

    /// Opens where the reason chosen is.
    @objc func goToGateReason(_ sender: NSMenuItem) {
        let reasons = gateChecked.reasons
        guard reasons.indices.contains(sender.tag), let root = gateFolder else { return }
        goToGateReason(reasons[sender.tag], root: root)
    }

    func goToGateReason(_ reason: WindowHeader.Reason, root: String) {
        guard let file = reason.file else { return }
        let whole = (root as NSString).appendingPathComponent(file)
        guard let folder = folder(of: whole) ?? workspace else { return }
        recordJump()
        do {
            openInPlaceOfBlank(try EditorDocument.open(path: whole, in: folder.session))
        } catch {
            show(error, doing: "open \((file as NSString).lastPathComponent) in")
            return
        }
        if let line = reason.line {
            goTo(TextPosition(line: UInt64(max(line - 1, 0)), column: UInt64(max((reason.column ?? 1) - 1, 0))))
        }
        window?.makeFirstResponder(editor)
    }

    // MARK: The folders

    func showFoldersMenu(under view: NSView) {
        foldersMenu().popUp(positioning: nil, at: NSPoint(x: 0, y: view.bounds.height + 4), in: view)
    }

    /// The window's folders, the one in front marked, and the ways to
    /// open another.
    func foldersMenu() -> NSMenu {
        let menu = NSMenu()
        menu.autoenablesItems = false
        let front = workspace
        for (index, folder) in folders.enumerated() {
            let item = NSMenuItem(title: folder.name, action: #selector(revealFolder(_:)), keyEquivalent: "")
            item.target = self
            item.tag = index
            item.state = folder === front ? .on : .off
            item.toolTip = folder.root
            menu.addItem(item)
        }
        menu.addItem(.separator())
        for (title, action) in [("Open Folder...", #selector(openFolderInWindow(_:))), ("Add Folder to Window...", #selector(addFolderToWindow(_:)))] {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
            item.target = self
            menu.addItem(item)
        }
        return menu
    }

    /// Shows the folder chosen in the tree.
    @objc func revealFolder(_ sender: NSMenuItem) {
        guard folders.indices.contains(sender.tag) else { return }
        if sidebar.isHidden { showSide(.files) }
        guard folders.count > 1 else { return }
        fileTree.tree.reveal(WindowFolders.treePath(folder: sender.tag, ""))
    }
}

/// What a check of the gate came to, handed from the thread it ran on
/// to the main one.
final class HeaderGateInbox: @unchecked Sendable {
    private let lock = NSLock()
    private var arrived: (WindowHeader.Gate, String)?

    func put(_ value: (WindowHeader.Gate, String)) {
        lock.withLock { arrived = value }
    }

    func take() -> (WindowHeader.Gate, String)? {
        lock.withLock {
            defer { arrived = nil }
            return arrived
        }
    }
}
