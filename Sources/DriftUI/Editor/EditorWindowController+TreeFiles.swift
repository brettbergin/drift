import AppKit
import DriftCore

// What the tree does to the folder's files: a new file, a new folder,
// a new name, a move, and the Trash. The tree says what was asked for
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
        /// The name of the file or folder.
        public var name: String
        public var isFolder: Bool
        /// How many documents open on it, or on something in it, have
        /// changes that are not saved. Those stay open.
        public var unsaved: Int

        public init(name: String, isFolder: Bool, unsaved: Int) {
            self.name = name
            self.isFolder = isFolder
            self.unsaved = unsaved
        }
    }

    /// Moves what is at a URL to the Trash.
    public var trash: (URL) throws -> Void = { try FileManager.default.trashItem(at: $0, resultingItemURL: nil) }

    /// Asks whether to move something to the Trash.
    public var askToTrash: (TrashQuestion) -> Bool = { question in
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = "Move \"\(question.name)\" to the Trash?"
        var detail = question.isFolder
            ? "The folder and everything in it can be put back from the Trash."
            : "It can be put back from the Trash."
        if question.unsaved == 1 {
            detail += " One document open on it has changes that are not saved; it stays open, with its text."
        } else if question.unsaved > 1 {
            detail += " \(question.unsaved) documents open on it have changes that are not saved; they stay open, with their text."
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

    public init() {}
}

extension EditorWindowController {
    /// The folder's files, to do things to. Nil with no folder.
    private var files: TreeFiles? {
        workspace.map { TreeFiles(root: $0.root, trash: treeFiles.trash) }
    }

    /// Has the tree ask this window for what is asked of it.
    func listenToTree() {
        fileTree.root = workspace?.root
        fileTree.onNewFile = { [weak self] folder in self?.newFile(in: folder) }
        fileTree.onNewFolder = { [weak self] folder in self?.newFolder(in: folder) }
        fileTree.onRename = { [weak self] entry, name, isNew in self?.rename(entry, to: name, isNew: isNew) }
        fileTree.onTrash = { [weak self] entry in self?.moveToTrash(entry) }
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

    @objc public func moveToTrashInTree(_: Any?) {
        guard workspace != nil, let entry = fileTree.tree.selected else { return }
        moveToTrash(entry)
    }

    /// Whether one of the commands above can be chosen. Nil for a
    /// menu item that is none of them.
    func validateTreeFiles(_ item: NSMenuItem) -> Bool? {
        switch item.action {
        case #selector(newFileInTree(_:)), #selector(newFolderInTree(_:)):
            workspace != nil
        case #selector(renameInTree(_:)), #selector(moveToTrashInTree(_:)):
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
        make(what: "make a file") { files in try files.newFile(in: folder) }
    }

    /// Makes a folder in `folder`, and asks its name in the tree.
    public func newFolder(in folder: String) {
        make(what: "make a folder") { files in try files.newFolder(in: folder) }
    }

    private func make(what: String, _ making: (TreeFiles) throws -> String) {
        guard let files else { return }
        do {
            let path = try making(files)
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
        guard let workspace else { return [] }
        let whole = workspace.path(of: path)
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
        to destination: String, what: String, _ change: (TreeFiles, _ replacing: Bool) throws -> TreeFiles.Change?
    ) -> TreeFiles.Change? {
        guard let files else { return nil }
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
        let destination = TreeFiles.path(in: TreeFiles.folder(of: entry.path), named: name)
        let what = "rename \"\(entry.name)\""
        let change = relocate(to: destination, what: what) { files, replacing in
            try files.rename(entry.path, to: name, replacing: replacing)
        }
        if let change { filesMoved(change) }
        // Named, or left with the name it was made with.
        let path = change?.to ?? entry.path
        if isNew, entry.kind == .file, change != nil || name == entry.name {
            openFile(path)
            window?.makeFirstResponder(editor)
        }
    }

    /// Takes what was dropped on the tree into `folder`, a path from
    /// the root: what is the folder's own is moved, and what comes
    /// from anywhere else is copied in.
    public func drop(_ paths: [String], into folder: String) {
        guard let workspace else { return }
        var last: String?
        for whole in paths {
            let name = (whole as NSString).lastPathComponent
            let destination = TreeFiles.path(in: folder, named: name)
            if let path = workspace.relativePath(of: whole), !path.isEmpty {
                let change = relocate(to: destination, what: "move \"\(name)\"") { files, replacing in
                    try files.move(path, into: folder, replacing: replacing)
                }
                if let change {
                    filesMoved(change)
                    last = change.to
                }
            } else {
                var copied: String?
                _ = relocate(to: destination, what: "copy \"\(name)\" in") { files, replacing in
                    copied = try files.copyIn(whole, into: folder, replacing: replacing)
                    return nil
                }
                last = copied ?? last
            }
        }
        reloadFolder()
        if let last { fileTree.tree.reveal(last) }
    }

    /// What was at `change.from` is at `change.to`: the documents open
    /// on it follow, in this window and (through `onMoved`) in the
    /// others, and the tree shows it where it is.
    private func filesMoved(_ change: TreeFiles.Change) {
        guard let workspace else { return }
        let before = Dictionary(uniqueKeysWithValues: tabs.map { ($0.id, $0.path) })
        let followed = (try? workspace.session.filesMoved(
            from: workspace.path(of: change.from), to: workspace.path(of: change.to)
        )) ?? []
        fileTree.tree.moved(from: change.from, to: change.to)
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
        guard let files else { return }
        let open = tabs(under: entry.path)
        let question = TreeFileActions.TrashQuestion(
            name: entry.name, isFolder: entry.kind == .folder, unsaved: open.filter(\.isDirty).count
        )
        guard treeFiles.askToTrash(question) else { return }
        do {
            try files.moveToTrash(entry.path)
        } catch {
            say(error, doing: "move \"\(entry.name)\" to the Trash")
            return
        }
        closeWithoutAsking(open.filter { !$0.isDirty })
        reloadFolder()
    }
}
