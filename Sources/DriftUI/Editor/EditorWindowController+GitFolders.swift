import AppKit
import DriftCore

// git in a window of several folders (docs/workspaces.md, phase 3).
//
// The folder in front is asked about as it always was (`refreshGit`),
// and its answer is what the status line and the Git menu go by. In a
// window of several, each of the others is asked about after it, and
// what each says is kept by the folder's root: the changes panel then
// has a section for each repository, the tree marks every folder, and
// what is staged, discarded, or committed from the panel goes to the
// repository it was done in. A window of one folder asks nothing more.

/// What a window of several folders has heard of how each stands with
/// git, and which it is asking about.
final class GitOfFolders {
    /// How each folder stands, by its root, as last heard: in no
    /// repository too, so that a folder in none is not asked again
    /// before it is in one.
    var statuses: [String: Git.Status] = [:]
    /// The folders, by root, that git has been asked about and has not
    /// answered; and those to ask about again once it has.
    var asking: Set<String> = []
    var again: Set<String> = []

    func forget() {
        statuses = [:]
        asking = []
        again = []
    }
}

extension EditorWindowController {
    /// Asks how each of the window's folders but the one in front
    /// stands, one asking for each at a time.
    func refreshOtherFolders() {
        guard usesGit, folders.count > 1 else { return }
        let front = workspace
        for folder in folders where folder !== front {
            askGitStatus(of: folder)
        }
    }

    private func askGitStatus(of folder: Workspace) {
        let root = folder.root
        guard !gitOfFolders.asking.contains(root) else {
            gitOfFolders.again.insert(root)
            return
        }
        gitOfFolders.asking.insert(root)
        let asked = askGit({ git, done in try git.status(of: folder, then: done) }) { [weak self, weak folder] answer in
            guard let self else { return }
            gitOfFolders.asking.remove(root)
            // Not if git was turned off, or the folder taken out of the
            // window, while it was out.
            guard usesGit, let folder, folders.contains(where: { $0 === folder }) else { return }
            switch answer {
            case let .success(status): gitOfFolders.statuses[root] = status
            case .failure: gitOfFolders.statuses[root] = nil
            }
            showRepositories()
            if gitOfFolders.again.remove(root) != nil { askGitStatus(of: folder) }
        }
        if !asked { gitOfFolders.asking.remove(root) }
    }

    /// The folder in front has been heard of: `status`, or nil if git
    /// could not say.
    func frontFolderHeard(_ status: Git.Status?, root: String) {
        gitOfFolders.statuses[root] = status
        showRepositories()
        refreshOtherFolders()
    }

    /// Shows what is known of each repository: in the changes panel,
    /// by repository, and as the tree's marks. Only in a window of
    /// several.
    func showRepositories() {
        guard folders.count > 1 else { return }
        let repositories = GitRepositories.of(folders.map { gitOfFolders.statuses[$0.root] })
        changesPanel.show(repositories: repositories, front: gitStatus?.root)
        fileTree.marks = marksForTree(gitStatus)
    }

    /// The tree's marks for a window of several: every folder's, under
    /// its top row. The folder in front's from `front`.
    func marksForFolders(front status: Git.Status?) -> TreeMarks {
        var marks = TreeMarks()
        let front = workspace
        for (index, folder) in folders.enumerated() {
            let its = folder === front ? status ?? gitOfFolders.statuses[folder.root] : gitOfFolders.statuses[folder.root]
            marks = marks.merged(with: TreeMarks(its, folder: folder.root).under(String(index)))
        }
        return marks
    }

    /// Another of the window's folders has come in front: what git last
    /// said of it is shown at once, until it says again.
    func gitFolderCameInFront() {
        let known = workspace.flatMap { gitOfFolders.statuses[$0.root] }
        gitStatus = folders.count > 1 ? known.flatMap { $0.repository ? $0 : nil } : nil
        fileTree.marks = folders.count > 1 ? marksForTree(gitStatus) : TreeMarks()
    }

    // MARK: Where git acts

    /// One of the window's folders in the repository at `root`, and
    /// how that repository stands.
    func repositoryFolder(_ root: String) -> (folder: Workspace, status: Git.Status)? {
        if let workspace, let gitStatus, gitStatus.root == root { return (workspace, gitStatus) }
        for folder in folders {
            if let status = gitOfFolders.statuses[folder.root], status.repository, status.root == root {
                return (folder, status)
            }
        }
        return nil
    }

    /// Where git acts, and how that repository stands. In a window of
    /// several, for what is done from the changes panel (`fromPanel`),
    /// the repository chosen there; else, and in a window of one, the
    /// repository of the folder in front.
    func gitPlace(fromPanel: Bool) -> (folder: Workspace, status: Git.Status)? {
        let changes = changesPanel.list.changes
        if fromPanel, changes.several {
            guard let chosen = changes.chosen, changes.repositories.indices.contains(chosen) else { return nil }
            return repositoryFolder(changes.repositories[chosen].root)
        }
        guard let workspace, let gitStatus else { return nil }
        return (workspace, gitStatus)
    }

    /// Where git acts for a row of the changes panel: the repository it
    /// is in.
    func gitPlace(of row: ChangesList.Row) -> (folder: Workspace, status: Git.Status)? {
        let changes = changesPanel.list.changes
        guard changes.several else { return gitPlace(fromPanel: false) }
        guard changes.repositories.indices.contains(row.repository) else { return nil }
        return repositoryFolder(changes.repositories[row.repository].root)
    }
}
