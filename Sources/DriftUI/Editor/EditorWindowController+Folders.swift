import AppKit
import DriftCore

// Several folders in one window (docs/workspaces.md, phase 1): Add
// Folder to Window and Remove Folder from Window, the tree's top rows
// and their order, and which folder a file or a row is of.
//
// A window on one folder is as it always was: its tree has no top row,
// and a row's path is from the folder. With two or more, each folder
// has a top row, whose path is its place among the folders, and a
// row's path is that place, a slash, and its path from the folder
// (`WindowFolders.treePath`). Everything else still works on the
// folder in front (`workspace`): that of the file in front, or the
// first.

extension EditorWindowController {
    // MARK: Which folder

    /// The window's folder that `path`, a whole path, is in or is.
    public func folder(of path: String) -> Workspace? {
        folders.first { $0.relativePath(of: path) != nil }
    }

    /// Whether the window is on a folder, and `path` is in none of its.
    func isOutsideFolders(_ path: String) -> Bool {
        !folders.isEmpty && folder(of: path) == nil
    }

    /// The path in the tree of what is at `path`, a whole path; nil if
    /// it is in none of the window's folders.
    func treePath(ofWhole path: String) -> String? {
        guard folders.count > 1 else { return folders.first?.relativePath(of: path) }
        for (index, folder) in folders.enumerated() {
            if let relative = folder.relativePath(of: path) { return WindowFolders.treePath(folder: index, relative) }
        }
        return nil
    }

    /// The folder a row of the tree at `treePath` is of, and its path
    /// from that folder. In a tree of several, the empty path (below
    /// the rows) is the folder in front's own.
    func treeSpot(_ treePath: String) -> (folder: Workspace, index: Int, relative: String)? {
        guard folders.count > 1 else { return folders.first.map { ($0, 0, treePath) } }
        if treePath.isEmpty {
            guard let front = workspace, let index = folders.firstIndex(where: { $0 === front }) else { return nil }
            return (front, index, "")
        }
        guard let (index, relative) = WindowFolders.split(treePath), folders.indices.contains(index) else { return nil }
        return (folders[index], index, relative)
    }

    /// The path in the tree of `relative`, a path from the folder at
    /// place `index`.
    func treePath(folder index: Int, _ relative: String) -> String {
        folders.count > 1 ? WindowFolders.treePath(folder: index, relative) : relative
    }

    /// The whole path of the row at `treePath`.
    func wholePath(ofTreePath treePath: String) -> String? {
        treeSpot(treePath).map { $0.folder.path(of: $0.relative) }
    }

    // MARK: The tree

    /// Makes the tree again for the window's folders: `open` is what is
    /// open in each folder, by paths from it, and `closed` the places
    /// of the folders whose top rows are closed.
    func buildTree(open: [[String]], closed: Set<Int>) {
        if folders.count > 1 {
            let labels = WindowFolders.labels(for: folders.map(\.root))
            fileTree.tree = FileTree { [weak self] path in self?.treeEntries(of: path) ?? [] }
            var expanded: [String] = []
            for index in folders.indices where !closed.contains(index) {
                expanded.append(String(index))
                for path in open.indices.contains(index) ? open[index] : [] {
                    expanded.append(WindowFolders.treePath(folder: index, path))
                }
            }
            fileTree.tree.expand(expanded)
            fileTree.rootRows = true
            fileTree.rootDetails = Dictionary(uniqueKeysWithValues: labels.enumerated().compactMap { index, label in
                label.parent.map { (String(index), $0) }
            })
        } else if let only = folders.first {
            fileTree.tree = FileTree { [weak only] folder in (try? only?.children(of: folder)) ?? [] }
            fileTree.tree.expand(open.first ?? [])
            fileTree.rootRows = false
            fileTree.rootDetails = [:]
        }
        fileTree.onOpen = { [weak self] entry in self?.openFromTree(entry) }
        fileTree.marks = marksForTree(gitStatus)
        revealed = nil
        fileTree.needsDisplay = true
    }

    /// What is in the folder at `path` in a tree of several: the top
    /// rows for the empty path.
    private func treeEntries(of path: String) -> [Workspace.Entry] {
        if path.isEmpty {
            let labels = WindowFolders.labels(for: folders.map(\.root))
            return labels.enumerated().map { index, label in
                Workspace.Entry(name: label.name, path: String(index), kind: .folder, ignored: false)
            }
        }
        guard let (index, relative) = WindowFolders.split(path), folders.indices.contains(index),
              let entries = try? folders[index].children(of: relative)
        else { return [] }
        return entries.map { entry in
            Workspace.Entry(
                name: entry.name, path: WindowFolders.treePath(folder: index, entry.path), kind: entry.kind,
                ignored: entry.ignored
            )
        }
    }

    /// What is open in the tree now: in each folder, by paths from it,
    /// and which top rows are closed.
    func treeOpenNow() -> (open: [[String]], closed: Set<Int>) {
        let expanded = fileTree.tree.expandedPaths
        guard folders.count > 1 else { return ([expanded], []) }
        var open = Array(repeating: [String](), count: folders.count)
        var closed = Set(folders.indices)
        for path in expanded {
            guard let (index, relative) = WindowFolders.split(path), folders.indices.contains(index) else { continue }
            if relative.isEmpty {
                closed.remove(index)
            } else {
                open[index].append(relative)
            }
        }
        return (open, closed)
    }

    /// The tree's marks from how git says the folder in front's
    /// repository stands; in a tree of several, every folder's, each
    /// under its top row.
    func marksForTree(_ status: Git.Status?) -> TreeMarks {
        guard let front = workspace else { return TreeMarks() }
        guard folders.count > 1 else { return TreeMarks(status, folder: front.root) }
        return marksForFolders(front: status)
    }

    /// Opens what a row of the tree is: a file, as a tab.
    private func openFromTree(_ entry: Workspace.Entry) {
        guard folders.count > 1 else {
            openFile(entry.path)
            return
        }
        guard let whole = wholePath(ofTreePath: entry.path), let front = folder(of: whole) else { return }
        do {
            openInPlaceOfBlank(try EditorDocument.open(path: whole, in: front.session))
        } catch {
            show(error, doing: "open \((whole as NSString).lastPathComponent) in")
        }
    }

    /// Watches `folder` for changes.
    func watcher(of folder: Workspace) -> DirectoryWatcher? {
        DirectoryWatcher(directories: [URL(fileURLWithPath: folder.root)], latency: 0.5) { [weak self] in
            MainActor.assumeIsolated { self?.reloadFolder() }
        }
    }

    /// Shows the tree, and in it selects the row at `relative` in the
    /// folder at place `index`: its top row for the empty path.
    private func showRow(folder index: Int, _ relative: String) {
        if sideMode != .files || sidebar.isHidden { showSide(.files) }
        let path = treePath(folder: index, relative)
        if !path.isEmpty { fileTree.tree.reveal(path) }
        fileTree.needsDisplay = true
    }

    // MARK: Add Folder to Window

    /// Asks for a folder and adds it to this window, below the others.
    /// A folder the window has, or one inside one it has, is shown and
    /// selected in the tree instead; one that holds a folder the window
    /// has is not added, and drift says why. A window on no folder goes
    /// onto it, as with Open Folder.
    @objc public func addFolderToWindow(_: Any?) {
        guard !isQuickEdit, let path = askForFolderToAdd() else { return }
        addFolder(path: path)
    }

    /// Adds the folder at `path`, a whole path, as Add Folder to Window
    /// does. Whether it is in the window now, added or there already.
    @discardableResult
    public func addFolder(path: String) -> Bool {
        guard !isQuickEdit else { return false }
        guard !folders.isEmpty else { return putOnFolder(path) }
        // As the engine names a folder: with no links on the way.
        let real = realpath(path, nil).map { resolved in
            defer { free(resolved) }
            return String(cString: resolved)
        } ?? path
        switch WindowFolders.placement(of: real, among: folders.map(\.root)) {
        case let .already(index):
            showRow(folder: index, "")
            return true
        case let .inside(index, relative):
            showRow(folder: index, relative)
            return true
        case .holds:
            tell(
                "drift did not add the folder \"\((real as NSString).lastPathComponent)\".",
                "It holds a folder this window has already. Remove that one from the window first, then add this one."
            )
            return false
        case .new:
            break
        }
        let opened: Workspace
        do {
            opened = try Workspace.open(path: real, in: editorDocument.session)
        } catch {
            tell("drift could not open the folder \"\((real as NSString).lastPathComponent)\".", "\(error)")
            return false
        }
        // The engine's name for it may differ from the one asked for.
        if case let .already(index) = WindowFolders.placement(of: opened.root, among: folders.map(\.root)) {
            showRow(folder: index, "")
            return true
        }
        append(opened)
        onFolderOpened?(self)
        return true
    }

    /// Puts this window, on no folder, onto the folder at `path`, as
    /// Open Folder does. Whether it is on it now.
    func putOnFolder(_ path: String) -> Bool {
        let chosen: Workspace
        do {
            chosen = try Workspace.open(path: path, in: editorDocument.session)
        } catch {
            tell("drift could not open the folder \"\((path as NSString).lastPathComponent)\".", "\(error)")
            return false
        }
        if let other = windowsOfTheApp().first(where: { $0 !== self && $0.folders.contains { $0.root == chosen.root } }) {
            other.window?.makeKeyAndOrderFront(nil)
            return true
        }
        openFolder(chosen)
        onFolderOpened?(self)
        return true
    }

    /// Adds `folder` below the others, its top row open, and the rest of
    /// the tree as it was.
    private func append(_ folder: Workspace) {
        let now = treeOpenNow()
        folders.append(folder)
        folderWatchers.append(watcher(of: folder))
        buildTree(open: now.open + [[]], closed: now.closed)
        showRow(folder: folders.count - 1, "")
        // A file already open may be one of it.
        attachToServers()
        noteFolderInFront()
        refresh()
        // And how it stands with git, beside the others.
        refreshGit()
        onStateChange?()
    }

    /// Puts back the folders a saved session had, the first of which
    /// the window is on already, and what was open in each tree.
    func restoreFolders(_ saved: [Session.Folder]) {
        guard folders.count == 1, saved.first?.path == folders[0].root else { return }
        for entry in saved.dropFirst() {
            guard let opened = try? Workspace.open(path: entry.path, in: editorDocument.session),
                  case .new = WindowFolders.placement(of: opened.root, among: folders.map(\.root))
            else { continue }
            folders.append(opened)
            folderWatchers.append(watcher(of: opened))
        }
        let open = folders.map { folder in saved.first { $0.path == folder.root }?.treeOpen ?? [] }
        buildTree(open: open, closed: [])
        noteFolderInFront()
        refreshGit()
    }

    // MARK: Remove Folder from Window

    /// Takes a folder out of this window: the one whose top row's menu
    /// it was chosen from, the window's only one, or the one chosen
    /// from a list of them. Its files' tabs stay open. The last is
    /// Close Folder.
    @objc public func removeFolderFromWindow(_ sender: Any?) {
        if let key = (sender as? NSMenuItem)?.representedObject as? String,
           let (index, _) = WindowFolders.split(key), folders.indices.contains(index)
        {
            removeFolder(at: index)
            return
        }
        guard !folders.isEmpty else { return }
        if folders.count == 1 {
            removeFolder(at: 0)
            return
        }
        let labels = WindowFolders.labels(for: folders.map(\.root)).map(\.text)
        guard let index = chooseFolderToRemove(labels) else { return }
        removeFolder(at: index)
    }

    /// Takes the folder at place `index` out of this window. If a task
    /// is running in it, asks first whether to stop it. The last folder
    /// goes as Close Folder closes it.
    public func removeFolder(at index: Int) {
        guard folders.indices.contains(index) else { return }
        guard folders.count > 1 else {
            closeFolder(nil)
            return
        }
        let root = folders[index].root
        let there = running.values.filter { $0.run.folder == root || $0.run.folder.hasPrefix(root + "/") }
        if !there.isEmpty {
            guard askToStopTasks() else { return }
            for entry in there { stop(entry) }
        }
        let hadKeyboard = keyboardIsInSide
        // What flow found there goes with it.
        if folders[index] === flowFolder { forgetFlows() }
        var now = treeOpenNow()
        now.open.remove(at: index)
        now.closed = Set(now.closed.compactMap { $0 == index ? nil : ($0 > index ? $0 - 1 : $0) })
        folders.remove(at: index)
        folderWatchers.remove(at: index)
        buildTree(open: now.open, closed: now.closed)
        if hadKeyboard { window?.makeFirstResponder(fileTree) }
        noteFolderInFront()
        refresh()
        // Its repository goes from the changes panel; with one folder
        // left, the panel is as a window of one has it.
        refreshGit()
        onStateChange?()
    }

    // MARK: Order

    /// Puts the folder at place `from` at place `to`, as dragging its
    /// top row does. What is open in each stays open.
    public func moveFolder(from: Int, to: Int) {
        guard folders.indices.contains(from), from != to else { return }
        let now = treeOpenNow()
        let places = WindowFolders.moving(Array(folders.indices), from: from, to: to)
        folders = places.map { folders[$0] }
        folderWatchers = places.map { folderWatchers[$0] }
        let closed = Set(places.indices.filter { now.closed.contains(places[$0]) })
        buildTree(open: places.map { now.open[$0] }, closed: closed)
        refresh()
        onStateChange?()
    }

    /// If `paths`, dropped on the tree at `folder`, are all top rows'
    /// folders, they go to the place of the top row they were dropped
    /// on, or to the end below the rows; and the answer is true. False
    /// for anything else, which is moved or copied as files are.
    func reorderIfFolders(_ paths: [String], droppedOn folder: String) -> Bool {
        guard folders.count > 1, !paths.isEmpty else { return false }
        let roots = folders.map(\.root)
        guard paths.allSatisfy(roots.contains) else { return false }
        let target = WindowFolders.split(folder)?.folder ?? folders.count - 1
        for path in paths {
            guard let from = folders.firstIndex(where: { $0.root == path }) else { continue }
            moveFolder(from: from, to: target)
        }
        return true
    }

    // MARK: Asking

    /// The panel that asks for a folder to add: folders only, one.
    static func askForFolderToAdd() -> String? {
        let panel = NSOpenPanel()
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = false
        panel.prompt = "Add"
        panel.message = "Choose a folder to add to this window"
        return panel.runModal() == .OK ? panel.url?.path : nil
    }

    /// The question asked before Open Folder closes several folders.
    static func askToCloseFolders() -> Bool {
        let alert = NSAlert()
        alert.messageText = "Close every folder of this window?"
        alert.informativeText = "Open Folder puts the window on the one folder chosen. The tabs stay open."
        alert.addButton(withTitle: "Open Folder")
        alert.addButton(withTitle: "Cancel")
        return alert.runModal() == .alertFirstButtonReturn
    }

    /// Asks which folder to remove, from a list of their names.
    static func chooseFolderToRemove(among names: [String]) -> Int? {
        let alert = NSAlert()
        alert.messageText = "Remove which folder from this window?"
        alert.informativeText = "Its files' tabs stay open."
        let list = NSPopUpButton(frame: NSRect(x: 0, y: 0, width: 260, height: 26), pullsDown: false)
        list.addItems(withTitles: names)
        alert.accessoryView = list
        alert.addButton(withTitle: "Remove")
        alert.addButton(withTitle: "Cancel")
        guard alert.runModal() == .alertFirstButtonReturn else { return nil }
        return list.indexOfSelectedItem
    }
}
