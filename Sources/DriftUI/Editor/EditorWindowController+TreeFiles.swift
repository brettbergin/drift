import AppKit
import DriftCore

// What the tree does to the folder's files: a new file, a new folder,
// a new name, a move, a copy, the Trash, and showing them in Finder. The tree says what was asked for
// (FileTreeView), `TreeFiles` in DriftCore checks it and does it on
// disk, and this is what the window does around that: asks before
// anything goes to the Trash or is written over, keeps the documents
// that were open on what moved, and shows the tree as it is now.

/// What the window needs from outside to do things to files, each of
/// which a test replaces: the real Trash and a question nobody answers
/// are not for a test.
@MainActor
public struct TreeFileActions {
    /// What is asked before something goes to the Trash.
    public struct TrashQuestion: Equatable, Sendable {
        /// The name of the file or folder: of the first, if there
        /// are several.
        public var name: String
        /// Whether it is a folder, or one of them is.
        public var isFolder: Bool
        /// How many documents open on it, or on something in it, have
        /// changes that are not saved. Those stay open.
        public var unsaved: Int

        /// How many files and folders are to go: 1 unless several
        /// rows were selected, which are asked about together.
        public var count: Int

        public init(name: String, isFolder: Bool, unsaved: Int, count: Int = 1) {
            self.name = name
            self.isFolder = isFolder
            self.unsaved = unsaved
            self.count = count
        }
    }

    /// Moves what is at a URL to the Trash.
    public var trash: (URL) throws -> Void = { try FileManager.default.trashItem(at: $0, resultingItemURL: nil) }

    /// Asks whether to move something to the Trash.
    public var askToTrash: (TrashQuestion) -> Bool = { question in
        let alert = NSAlert()
        alert.alertStyle = .warning
        let several = question.count > 1
        alert.messageText = several
            ? "Move \(question.count) items to the Trash?"
            : "Move \"\(question.name)\" to the Trash?"
        var detail = if several {
            question.isFolder
                ? "They, and everything in the folders, can be put back from the Trash."
                : "They can be put back from the Trash."
        } else {
            question.isFolder
                ? "The folder and everything in it can be put back from the Trash."
                : "It can be put back from the Trash."
        }
        let on = several ? "them" : "it"
        if question.unsaved == 1 {
            detail += " One document open on \(on) has changes that are not saved; it stays open, with its text."
        } else if question.unsaved > 1 {
            detail += " \(question.unsaved) documents open on \(on) have changes that are not saved; they stay open, with their text."
        }
        alert.informativeText = detail
        alert.addButton(withTitle: "Move to Trash")
        alert.addButton(withTitle: "Cancel")
        return alert.runModal() == .alertFirstButtonReturn
    }

    /// Asks whether something of this name, already there, is to be
    /// replaced. What is replaced goes to the Trash.
    public var askToReplace: (_ name: String) -> Bool = { name in
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = "There is already something named \"\(name)\" there. Replace it?"
        alert.informativeText = "What is there now goes to the Trash, from where it can be put back."
        alert.addButton(withTitle: "Replace")
        alert.addButton(withTitle: "Cancel")
        return alert.runModal() == .alertFirstButtonReturn
    }

    /// Called with the documents whose files this window moved or
    /// renamed, so that other windows showing them can say so
    /// (`documentsWereMoved`).
    public var onMoved: (([DocumentID]) -> Void)?

    /// Asks, once, whether several things of these names, already
    /// there, are all to be replaced: what several files moved or
    /// copied together are in the way of. What is replaced goes to the
    /// Trash.
    public var askToReplaceAll: (_ names: [String]) -> Bool = { names in
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = "There are already \(names.count) things with these names there. Replace them?"
        alert.informativeText = names.map { "\"\($0)\"" }.joined(separator: ", ")
            + ". What is there now goes to the Trash, from where it can be put back."
        alert.addButton(withTitle: "Replace")
        alert.addButton(withTitle: "Cancel")
        return alert.runModal() == .alertFirstButtonReturn
    }

    /// Shows the files at these URLs in Finder.
    public var reveal: ([URL]) -> Void = { NSWorkspace.shared.activateFileViewerSelecting($0) }

    public init() {}
}

extension EditorWindowController {
    /// What a path in the tree is in: the files of its folder, to do
    /// things to, its path from there, and the way back to the tree's
    /// paths. Nil with no folder. In a tree of several folders each row
    /// is of one of them (EditorWindowController+Folders.swift).
    private struct Spot {
        var files: TreeFiles
        var folder: Workspace
        var relative: String
        /// The tree's path of a path from the folder.
        var inTree: (String) -> String
    }

    private func spot(_ treePath: String) -> Spot? {
        guard let (folder, index, relative) = treeSpot(treePath) else { return nil }
        return Spot(
            files: TreeFiles(root: folder.root, trash: treeFiles.trash), folder: folder, relative: relative,
            inTree: { [weak self] path in self?.treePath(folder: index, path) ?? path }
        )
    }

    /// Has the tree ask this window for what is asked of it.
    func listenToTree() {
        fileTree.addActions = { [weak self] menu in
            guard let self else { return }
            let paths = fileTree.tree.selectedEntries.compactMap { wholePath(ofTreePath: $0.path) }
            guard !paths.isEmpty else { return }
            let ids = DesktopActions.shared.tree.filter { $0 != "tree.open_side" ||
                (paths.count == 1 && fileTree.tree.selected?.kind == .file) }
            menu.insertItem(.separator(), at: 0)
            for id in ids.reversed() {
                guard let cmd = MainMenu.command(id) else { continue }
                let label = cmd.title + (paths.count > 1 ? " (\(paths.count))" : "")
                menu.insertItem(DesktopMenuItem(label, id: id) { [weak self] in
                    guard let self, paths == fileTree.tree.selectedEntries.compactMap({ wholePath(ofTreePath: $0.path) }) else { return }
                    NSApp.sendAction(cmd.action, to: self, from: nil)
                }, at: 0)
            }
        }
        fileTree.root = workspace?.root
        fileTree.wholePath = { [weak self] path in self?.wholePath(ofTreePath: path) }
        fileTree.onRemoveRoot = { [weak self] key in
            guard let self, let (index, _) = WindowFolders.split(key) else { return }
            removeFolder(at: index)
        }
        fileTree.onNewFile = { [weak self] folder in self?.newFile(in: folder) }
        fileTree.onNewFolder = { [weak self] folder in self?.newFolder(in: folder) }
        fileTree.onRename = { [weak self] entry, name, isNew in self?.rename(entry, to: name, isNew: isNew) }
        fileTree.onTrash = { [weak self] entry in self?.moveToTrash(entry) }
        fileTree.onTrashSeveral = { [weak self] entries in self?.moveToTrash(entries) }
        fileTree.onDuplicate = { [weak self] entries in self?.duplicate(entries) }
        fileTree.onReveal = { [weak self] entries in self?.revealInFinder(entries) }
        fileTree.onDrop = { [weak self] paths, folder in self?.drop(paths, into: folder) }
    }

    // MARK: Commands

    /// File > New File in Folder: beside what is selected in the tree,
    /// or in the folder itself.
    @objc public func newFileInTree(_: Any?) {
        newFile(in: fileTree.tree.folder(forRow: fileTree.tree.selection))
    }

    @objc public func newFolderInTree(_: Any?) {
        newFolder(in: fileTree.tree.folder(forRow: fileTree.tree.selection))
    }

    /// File > Rename File...: asks, in the tree, for another name for
    /// what is selected there, which is the file being looked at
    /// unless the selection was moved.
    @objc public func renameInTree(_: Any?) {
        guard workspace != nil, let row = fileTree.tree.selection else { return }
        showTree()
        fileTree.beginRename(row: row)
    }

    /// File > Move to Trash: everything selected in the tree, asked
    /// about once.
    @objc public func moveToTrashInTree(_: Any?) {
        guard workspace != nil else { return }
        moveToTrash(fileTree.actedOn)
    }

    /// File > Duplicate: copies what is selected in the tree, each
    /// beside itself.
    @objc public func duplicateInTree(_: Any?) {
        duplicate(fileTree.actedOn)
    }

    /// File > Reveal in Finder: shows what is selected in the tree in
    /// Finder, or with nothing selected the folder itself.
    @objc public func revealInFinderFromTree(_: Any?) {
        revealInFinder(fileTree.tree.selectedEntries)
    }

    /// Whether one of the commands above can be chosen. Nil for a
    /// menu item that is none of them.
    func validateTreeFiles(_ item: NSMenuItem) -> Bool? {
        switch item.action {
        case #selector(newFileInTree(_:)), #selector(newFolderInTree(_:)):
            workspace != nil
        case #selector(revealInFinderFromTree(_:)):
            workspace != nil
        case #selector(renameInTree(_:)), #selector(moveToTrashInTree(_:)), #selector(duplicateInTree(_:)):
            workspace != nil && fileTree.tree.selection != nil
        default:
            nil
        }
    }

    /// Brings the tree into view, for a name to be typed in it.
    private func showTree() {
        if sidebar.isHidden { showSide(.files) }
        window?.layoutIfNeeded()
    }

    // MARK: Saying what could not be done

    private func say(_ error: any Error, doing what: String) {
        tell("drift could not \(what).", (error as? TreeFiles.Problem)?.message ?? error.localizedDescription)
    }

    // MARK: New

    /// Makes an empty file in `folder`, a path from the root, shows it
    /// in the tree, and asks its name there. Named, it opens.
    public func newFile(in folder: String) {
        make(what: "make a file", in: folder) { files, folder in try files.newFile(in: folder) }
    }

    /// Makes a folder in `folder`, and asks its name in the tree.
    public func newFolder(in folder: String) {
        make(what: "make a folder", in: folder) { files, folder in try files.newFolder(in: folder) }
    }

    private func make(what: String, in folder: String, _ making: (TreeFiles, String) throws -> String) {
        guard let spot = spot(folder) else { return }
        do {
            let path = spot.inTree(try making(spot.files, spot.relative))
            showTree()
            reloadFolder()
            if let row = fileTree.tree.reveal(path) {
                fileTree.beginRename(row: row, isNew: true)
            }
        } catch {
            say(error, doing: what)
        }
    }

    // MARK: Rename and move

    /// The tabs whose documents are on `path`, a path from the root,
    /// or on something in it.
    private func tabs(under path: String) -> [WindowTab] {
        guard let whole = wholePath(ofTreePath: path) else { return [] }
        return tabs.filter { tab in
            guard let file = tab.path else { return false }
            return file == whole || file.hasPrefix(whole + "/")
        }
    }

    /// Runs `change`, which renames or moves something to `destination`
    /// (a path from the root). If something is there already it is
    /// asked about, and replaced only on a yes, and never if it is
    /// open with changes that are not saved. Answers with what moved,
    /// or nil if nothing did.
    private func relocate(
        to destination: String, in spot: Spot, what: String,
        _ change: (TreeFiles, _ replacing: Bool) throws -> TreeFiles.Change?
    ) -> TreeFiles.Change? {
        let files = spot.files
        do {
            do {
                return try change(files, false)
            } catch TreeFiles.Problem.exists {
                let inTheWay = tabs(under: destination)
                if let unsaved = inTheWay.first(where: \.isDirty) {
                    tell(
                        "drift could not \(what).",
                        "\"\(unsaved.title)\" is open there with unsaved changes. Save it or close it first."
                    )
                    return nil
                }
                guard treeFiles.askToReplace(TreeFiles.name(of: destination)) else { return nil }
                // What is replaced is no longer what its tabs show.
                closeWithoutAsking(inTheWay)
                return try change(files, true)
            }
        } catch {
            say(error, doing: what)
            return nil
        }
    }

    /// Gives `entry` the name `name`. A file that was only just made
    /// (`isNew`) is then opened, whether or not the name was changed.
    public func rename(_ entry: Workspace.Entry, to name: String, isNew: Bool = false) {
        guard let spot = spot(entry.path) else { return }
        let destination = TreeFiles.path(in: TreeFiles.folder(of: entry.path), named: name)
        let what = "rename \"\(entry.name)\""
        let change = relocate(to: destination, in: spot, what: what) { files, replacing in
            try files.rename(spot.relative, to: name, replacing: replacing)
        }
        if let change { filesMoved(change, in: spot) }
        // Named, or left with the name it was made with.
        let path = change?.to ?? spot.relative
        if isNew, entry.kind == .file, change != nil || name == entry.name {
            openWhole(spot.folder.path(of: path), in: spot.folder)
            window?.makeFirstResponder(editor)
        }
    }

    /// Opens the file at `whole`, a whole path, of `folder`, in a tab.
    private func openWhole(_ whole: String, in folder: Workspace) {
        do {
            openInPlaceOfBlank(try EditorDocument.open(path: whole, in: folder.session))
        } catch {
            show(error, doing: "open \((whole as NSString).lastPathComponent) in")
        }
    }

    /// Something dropped on the tree that is yet to go where it was
    /// dropped, because something of its name is there.
    private struct InTheWay {
        var name: String
        /// Where it would go, a path from the root.
        var destination: String
        /// What was being done, for saying it could not be.
        var what: String
        /// Does it, trashing what is there first, and answers with
        /// where it went.
        var replace: () throws -> String?
    }

    /// Takes what was dropped on the tree into `folder`, a path from
    /// the root: what is the folder's own is moved, and what comes
    /// from anywhere else is copied in. Where things of the same names
    /// are there already, that is asked about: once for one, and once
    /// for them all if there are several.
    public func drop(_ paths: [String], into folder: String) {
        // A folder of the window's own, by its top row, changes place.
        if reorderIfFolders(paths, droppedOn: folder) { return }
        guard let spot = spot(folder) else { return }
        let workspace = spot.folder, files = spot.files, into = spot.relative
        var last: String?
        var inTheWay: [InTheWay] = []
        for whole in paths {
            let name = (whole as NSString).lastPathComponent
            let what: String
            let put: (_ replacing: Bool) throws -> String?
            if let path = workspace.relativePath(of: whole), !path.isEmpty {
                what = "move \"\(name)\""
                put = { [self] replacing in
                    guard let change = try files.move(path, into: into, replacing: replacing) else { return nil }
                    filesMoved(change, in: spot)
                    return spot.inTree(change.to)
                }
            } else {
                what = "copy \"\(name)\" in"
                put = { replacing in try spot.inTree(files.copyIn(whole, into: into, replacing: replacing)) }
            }
            do {
                last = try put(false) ?? last
            } catch TreeFiles.Problem.exists {
                inTheWay.append(InTheWay(
                    name: name, destination: TreeFiles.path(in: folder, named: name), what: what, replace: { try put(true) }
                ))
            } catch {
                say(error, doing: what)
            }
        }
        last = replace(inTheWay) ?? last
        reloadFolder()
        if let last { fileTree.tree.reveal(last) }
    }

    /// Asks about what is in the way of `waiting`, once, and on a yes
    /// replaces it: never something open with changes that are not
    /// saved, which is said instead. Answers with where the last one
    /// went, if any did.
    private func replace(_ waiting: [InTheWay]) -> String? {
        let asking = waiting.filter { item in
            guard let unsaved = tabs(under: item.destination).first(where: \.isDirty) else { return true }
            tell(
                "drift could not \(item.what).",
                "\"\(unsaved.title)\" is open there with unsaved changes. Save it or close it first."
            )
            return false
        }
        guard let first = asking.first else { return nil }
        let agreed = asking.count == 1 ? treeFiles.askToReplace(first.name) : treeFiles.askToReplaceAll(asking.map(\.name))
        guard agreed else { return nil }
        var last: String?
        for item in asking {
            // What is replaced is no longer what its tabs show.
            closeWithoutAsking(tabs(under: item.destination))
            do {
                last = try item.replace() ?? last
            } catch {
                say(error, doing: item.what)
            }
        }
        return last
    }

    // MARK: Duplicate and Reveal in Finder

    /// Copies each of `entries` beside itself, as `name copy`, and
    /// selects the copies in the tree. A copy is of the file as it is
    /// on disk, and is not opened.
    public func duplicate(_ entries: [Workspace.Entry]) {
        let outer = TreeFiles.outermost(entries.map(\.path))
        var copies: [String] = []
        for path in outer {
            guard let spot = spot(path) else { continue }
            do {
                copies.append(spot.inTree(try spot.files.duplicate(spot.relative)))
            } catch {
                say(error, doing: "duplicate \"\(TreeFiles.name(of: path))\"")
            }
        }
        guard !copies.isEmpty else { return }
        reloadFolder()
        fileTree.tree.select(paths: copies)
    }

    /// Shows `entries` in Finder, or with none the folder itself.
    public func revealInFinder(_ entries: [Workspace.Entry]) {
        guard let workspace else { return }
        let paths = entries.isEmpty ? [workspace.root] : entries.compactMap { wholePath(ofTreePath: $0.path) }
        treeFiles.reveal(paths.map { URL(fileURLWithPath: $0) })
    }

    /// What was at `change.from` is at `change.to`: the documents open
    /// on it follow, in this window and (through `onMoved`) in the
    /// others, and the tree shows it where it is.
    private func filesMoved(_ change: TreeFiles.Change, in spot: Spot) {
        let workspace = spot.folder
        let before = Dictionary(uniqueKeysWithValues: tabs.map { ($0.id, $0.path) })
        let followed = (try? workspace.session.filesMoved(
            from: workspace.path(of: change.from), to: workspace.path(of: change.to)
        )) ?? []
        fileTree.tree.moved(from: spot.inTree(change.from), to: spot.inTree(change.to))
        reloadFolder()
        // A document whose tab is in this window, told as one that
        // closed where it was and opened where it is.
        for tab in tabs where followed.contains(tab.id) {
            control?.documentClosed(tab.id, path: before[tab.id] ?? nil)
        }
        documentsWereMoved(followed)
        for tab in tabs where followed.contains(tab.id) {
            control?.documentOpened(tab.id, path: tab.path)
        }
        if !followed.isEmpty { treeFiles.onMoved?(followed) }
    }

    /// The files of the documents in `ids` were renamed or moved, and
    /// the engine has them where they are now: their tabs say so. The
    /// documents are the same ones, with what was typed in them.
    public func documentsWereMoved(_ ids: [DocumentID]) {
        let moved = Set(ids)
        var any = false
        for tab in tabs where moved.contains(tab.id) {
            tab.info = (try? tab.document.info()) ?? tab.info
            // What git had of the old path says nothing of the new.
            trackForGit(tab.document)
            any = true
        }
        guard any else { return }
        refresh()
        onStateChange?()
    }

    // MARK: The Trash

    /// Closes `closing`, none of which has anything unsaved, leaving
    /// the window open: on an empty document if they were all it had.
    private func closeWithoutAsking(_ closing: [WindowTab]) {
        guard !closing.isEmpty else { return }
        if closing.count == tabs.count, let blank = try? EditorDocument.untitled(in: editorDocument.session) {
            open(blank)
        }
        for tab in closing where tabs.count > 1 { close(tab) }
    }

    /// Asks, and on a yes moves `entry` to the Trash. Documents open
    /// on it close, except those with changes that are not saved,
    /// which stay open with their text.
    public func moveToTrash(_ entry: Workspace.Entry) {
        moveToTrash([entry])
    }

    /// Asks once, and on a yes moves every one of `entries` to the
    /// Trash, as `moveToTrash` does one. What is in a folder that is
    /// going too goes with its folder.
    public func moveToTrash(_ entries: [Workspace.Entry]) {
        let outer = Set(TreeFiles.outermost(entries.map(\.path)))
        var seen: Set<String> = []
        let going = entries.filter { outer.contains($0.path) && seen.insert($0.path).inserted }
        guard workspace != nil, let first = going.first else { return }
        var open: [WindowTab] = []
        for entry in going {
            open += tabs(under: entry.path).filter { tab in !open.contains { $0 === tab } }
        }
        let question = TreeFileActions.TrashQuestion(
            name: first.name, isFolder: going.contains { $0.kind == .folder },
            unsaved: open.filter(\.isDirty).count, count: going.count
        )
        guard treeFiles.askToTrash(question) else { return }
        // The tabs of what did go, should one of them not.
        var gone: [WindowTab] = []
        for entry in going {
            let onIt = tabs(under: entry.path)
            do {
                guard let spot = spot(entry.path), !spot.relative.isEmpty else {
                    // A folder of the window's own is taken out of the
                    // window, not thrown away from here.
                    tell(
                        "drift did not move \"\(entry.name)\" to the Trash.",
                        "It is a folder of this window. Remove Folder from Window takes it out of the window."
                    )
                    continue
                }
                try spot.files.moveToTrash(spot.relative)
                gone += onIt
            } catch {
                say(error, doing: "move \"\(entry.name)\" to the Trash")
            }
        }
        closeWithoutAsking(gone.filter { !$0.isDirty })
        reloadFolder()
    }
}
