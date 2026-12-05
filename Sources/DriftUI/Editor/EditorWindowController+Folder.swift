import AppKit
import DriftCore

// Open Folder and Close Folder: a window goes onto a folder, or onto
// another one in place of the one it is on, or lets go of its folder,
// and stays open with its tabs either way.
//
// A folder another window is already on is not opened twice: that
// window comes forward instead. Letting go of a folder lets go of what
// belongs to it as closing the window does (`letGoOfFolder`), and asks
// first if a task is running, since that stops it.

extension EditorWindowController {
    /// Asks for a folder and puts this window on it: in place of the
    /// folder it is on, which is closed first as Close Folder closes
    /// it. If another window is on that folder, that window comes
    /// forward and nothing else changes.
    @objc public func openFolderInWindow(_: Any?) {
        guard !isQuickEdit, let path = askForFolderToOpen() else { return }
        let chosen: Workspace
        do {
            chosen = try Workspace.open(path: path, in: editorDocument.session)
        } catch {
            tell("drift could not open the folder \"\((path as NSString).lastPathComponent)\".", "\(error)")
            return
        }
        if let other = windowsOfTheApp().first(where: { $0 !== self && $0.folders.contains { $0.root == chosen.root } }) {
            other.window?.makeKeyAndOrderFront(nil)
            return
        }
        // On it alone already: there is nothing to do.
        guard folders.count > 1 || workspace?.root != chosen.root else { return }
        // Every folder goes, which is worth asking about when there are
        // several.
        if folders.count > 1, !askToCloseFolders() { return }
        if workspace != nil, !mayLetGoOfFolder() { return }
        letGoOfFolder()
        openFolder(chosen)
        onFolderOpened?(self)
    }

    /// Lets go of the folders this window is on. The window stays open,
    /// with its tabs and what is typed in them, as a window on no
    /// folder. If a task is running, asks first whether to stop it.
    @objc public func closeFolder(_: Any?) {
        guard workspace != nil, mayLetGoOfFolder() else { return }
        letGoOfFolder()
    }

    /// Whether the folder may go: it may unless a task is running and
    /// the person would rather it ran on. If they agree, the tasks are
    /// stopped.
    private func mayLetGoOfFolder() -> Bool {
        guard isRunningTask else { return true }
        guard askToStopTasks() else { return false }
        stopEveryTask()
        return true
    }

    /// The panel that asks for a folder: folders only, one of them.
    static func askForFolderToOpen() -> String? {
        let panel = NSOpenPanel()
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = false
        panel.prompt = "Open"
        panel.message = "Choose a folder for this window"
        return panel.runModal() == .OK ? panel.url?.path : nil
    }

    /// The question asked before a folder with a task running in its
    /// window goes.
    static func askToStopTasks() -> Bool {
        let alert = NSAlert()
        alert.messageText = "Stop the tasks running in this window?"
        alert.informativeText = "Closing the folder stops them."
        alert.addButton(withTitle: "Stop Tasks")
        alert.addButton(withTitle: "Cancel")
        return alert.runModal() == .alertFirstButtonReturn
    }
}
