import AppKit
import DriftCore

// Flow > Flow Console: a folder's Flow Console in a tab of its own
// (`FlowConsoleTab`), one for each folder of the window. The tab is a
// window's tab like any other: what moves, shows, and closes tabs is in
// EditorWindowController.swift; what is only a console's is here.

extension EditorWindowController {
    /// The consoles open in this window, in the order of their tabs.
    public var flowConsoles: [FlowConsoleTab] {
        strip.compactMap { $0 as? FlowConsoleTab }
    }

    /// The console the pane with the keyboard shows, if it shows one.
    public var focusedConsole: FlowConsoleTab? {
        currentItem as? FlowConsoleTab
    }

    /// Flow Console: opens the folder's console in a tab, or shows the
    /// one it has.
    @objc public func showFlowConsole(_: Any?) {
        openFlowConsole()
    }

    /// Opens the console of `folder` (the folder in front, if none is
    /// said) at `section`, or shows the one it has there. Nil, said,
    /// in a window on no folder.
    @discardableResult
    public func openFlowConsole(in folder: Workspace? = nil, at section: FlowConsole.Section? = nil) -> FlowConsoleTab? {
        guard let workspace = folder ?? workspace else {
            say("Open a project folder to use the Flow Console.")
            return nil
        }
        // Capture the example before the console takes keyboard focus.
        var selection: (example: String, language: String?, reference: String)?
        if focusedConsole == nil, let path = currentTab.path, let relative = workspace.relativePath(of: path),
           let selected = try? editorDocument.selectedText(), selected.count == 1,
           let call = FlowConsole.Example(selected[0]), let info = try? editorDocument.info() {
            selection = (call.text, info.language, relative)
        }
        if let had = flowConsoles.first(where: { $0.workspace === workspace }) {
            if focusedConsole == nil { had.selectedCall = selection }
            if let section { had.show(section) }
            had.reload()
            select(had)
            return had
        }
        let console = FlowConsoleTab(of: workspace, theme: theme)
        console.selectedCall = selection
        wire(console)
        if let section { console.show(section) }
        console.reload()
        settlePaneTabs()
        let after = strip.firstIndex { $0 === currentItem }.map { $0 + 1 } ?? strip.count
        strip.insert(console, at: after)
        paneTabs.add(console.id, to: keyPane)
        show(console, in: keyPane)
        giveKeyboard(to: keyPane)
        refresh()
        onStateChange?()
        return console
    }

    private func wire(_ console: FlowConsoleTab) {
        let root = console.workspace.root
        console.found = { [weak self, weak console] in
            guard let self, let console, flowFolder === console.workspace else { return nil }
            return flowFound
        }
        console.checked = { [weak self] in self?.architectureFound(in: root) }
        console.checking = { [weak self] in
            guard let self, archCheck != nil, archFolder?.root == root || workspace?.root == root else { return (false, nil) }
            return (archChecking, archProgress)
        }
        console.settings = { [weak self] in (self?.flowAutoLook ?? true, self?.flowGroupingSetting ?? .kind) }
        console.onChanged = { [weak self] in
            guard let self else { return }
            lookAgainForFlows()
            architectureRulesChanged(in: root)
        }
        console.onGo = { [weak self, weak console] file, line in
            guard let self, let console else { return }
            goToFlowConsolePlace(file, line: line, in: console.workspace)
        }
        console.onSetting = { [weak self] name, value in self?.onSetting?(name, value) }
        console.onOpenFile = { [weak self] path in
            guard let self else { return }
            do {
                openInPlaceOfBlank(try EditorDocument.open(path: path, in: editorDocument.session))
            } catch {
                // A file not there yet is made by the first change.
                say("\((path as NSString).lastPathComponent) is not there yet: the console makes it with the first change")
            }
        }
        console.onSay = { [weak self] text in if !text.isEmpty { self?.say(text) } }
        console.openFiles = { [weak self, weak console] in
            guard let self, let console else { return [] }
            let root = console.workspace.root + "/"
            return tabs.compactMap(\.path).filter { $0.hasPrefix(root) }.map { String($0.dropFirst(root.count)) }
        }
        console.onFocus = { [weak self, weak console] in
            guard let self, let console, let pane = grid.pane(of: console.view) else { return }
            keyPane = pane
            refresh()
        }
    }

    /// Opens `file` of `folder` with the caret at the start of `line`
    /// (from 0), in the pane with the keyboard.
    private func goToFlowConsolePlace(_ file: String, line: Int, in folder: Workspace) {
        recordJump()
        do {
            openInPlaceOfBlank(try EditorDocument.open(path: folder.path(of: file), in: folder.session))
        } catch {
            show(error, doing: "open \((file as NSString).lastPathComponent) in")
            return
        }
        goTo(TextPosition(line: UInt64(max(line, 0)), column: 0))
        window?.makeFirstResponder(editor)
    }

    /// Closes `console`: the tab beside it shows wherever it was
    /// showing. Nothing to ask: everything it changed is written.
    public func close(_ console: FlowConsoleTab) {
        guard strip.contains(where: { $0 === console }) else { return }
        console.stop()
        letGo(of: console, heir: currentTab)
        strip.removeAll { $0 === console }
        console.view.removeFromSuperview()
        settleEditor()
        refresh()
        onStateChange?()
    }

    /// Gate Status: the folder's console at Assertions, whose top says
    /// how the gate and the seal stand.
    @objc public func showGateStatus(_: Any?) {
        openFlowConsole(at: .requirements)
    }

    /// Make This the Sanctioned Way...: asks what the function at the
    /// caret is the one way to do, in the folder's console.
    @objc public func makeSanctionedWay(_: Any?) {
        guard let workspace else {
            say("Open a project folder to set a standard function.")
            return
        }
        let root = workspace.root + "/"
        guard let path = currentTab.path, path.hasPrefix(root),
              let symbols = try? editorDocument.outline(),
              let caret = try? editorDocument.info().caret,
              let function = Assertions.function(at: caret, in: symbols)
        else {
            say("Place the cursor inside a function defined in this project.")
            return
        }
        let console = openFlowConsole(in: workspace, at: .requirements)
        console?.sanction(file: String(path.dropFirst(root.count)), function: function)
    }

    /// Reads every console's folder again: its files or its rules may
    /// have changed, or a look or a check may have ended.
    public func updateFlowConsoles(in folder: Workspace? = nil) {
        // What Why Is This summed up may be out of date now.
        if capabilityAsking.summaryDone { forgetWhy() }
        for console in flowConsoles where folder.map({ $0 === console.workspace }) ?? true {
            console.reload()
        }
    }

    /// Closes the consoles of folders the window is no longer on.
    func closeFlowConsolesOfGoneFolders() {
        for console in flowConsoles where !folders.contains(where: { $0 === console.workspace }) {
            close(console)
        }
    }
}
