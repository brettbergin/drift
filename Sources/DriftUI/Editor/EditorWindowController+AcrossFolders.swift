import AppKit
import DriftCore

// The lists of a window with several folders (docs/workspaces.md,
// phase 2). Go to File, Go to Symbol in Folder and Run Task cover every
// folder, and each item names its folder, with its parent's name where
// two folders have the same one, as the tree's top rows do. Find in
// Files does the same in FolderSearchController, and Find References
// with no server is a search. A window with one folder uses none of
// this: its lists are as they always were.

extension EditorWindowController {
    /// Whether the window's lists cover several folders.
    var listsAcrossFolders: Bool { folders.count > 1 }

    /// The name `folder` is shown by in a list: its own, with its
    /// parent's after it where another of the window's folders has the
    /// same name (`WindowFolders.labels`).
    func folderLabel(_ folder: Workspace) -> String {
        guard let index = folders.firstIndex(where: { $0 === folder }) else { return folder.name }
        return WindowFolders.labels(for: folders.map(\.root))[index].text
    }

    /// The window's folder the engine knows by `id`.
    func windowFolder(id: UInt64?) -> Workspace? {
        guard let id else { return nil }
        return folders.first { $0.id == id }
    }

    /// Whether the files of any of the window's folders are still being
    /// gathered: a list of them may fill yet.
    func anyFolderGathering() -> Bool {
        folders.contains { (try? $0.status())?.indexing == true }
    }

    /// Whether any of the window's folders is still being read for what
    /// it defines.
    func anyFolderReadingSymbols() -> Bool {
        folders.contains { (try? $0.symbolStatus())?.indexing == true }
    }

    /// Opens the file at `path`, a whole path, remembering where from:
    /// a file of any of the window's folders.
    func jump(toWhole path: String) {
        recordJump()
        do {
            openInPlaceOfBlank(try EditorDocument.open(path: path, in: editorDocument.session))
        } catch {
            show(error, doing: "open \((path as NSString).lastPathComponent) in")
        }
    }

    /// Goes to `symbol`, which `folder` defines, remembering where from.
    func jump(to symbol: FolderSymbol, in folder: Workspace) {
        let whole = folder.path(of: symbol.path)
        jump(toWhole: whole)
        // A file that could not be opened has said so; the caret of
        // whatever is in front stays where it is.
        guard (try? editorDocument.info())?.path == whole else { return }
        goTo(symbol.position)
        window?.makeFirstResponder(editor)
    }

    /// What Run Task lists in a window of several folders: every
    /// folder's tasks, in the folders' order, each saying which folder
    /// it runs in. Choosing one runs it there.
    func taskItemsAcrossFolders() -> [PaletteItem] {
        folders.flatMap { folder -> [PaletteItem] in
            // The folder in front's is known already; another's is
            // asked for now.
            let known = folder === workspace ? profile : nil
            let tasks = (known ?? (try? folder.profile()))?.runnableTasks ?? []
            let label = folderLabel(folder)
            return tasks.map { task in
                let place = task.folder.isEmpty ? label : "\(label)/\(task.folder)"
                return PaletteItem(title: task.command, detail: "\(task.name) in \(place)") { [weak self, weak folder] in
                    guard let folder else { return }
                    self?.run(task, in: folder)
                }
            }
        }
    }
}
