import AppKit
import DriftCore

extension EditorWindowController {
    /// A sidebar preview belongs to the selected checkout. The file in
    /// the editor can be from a different one, even with the same path.
    var reviewWorkspace: Workspace? {
        if let preview = gitViews.preview { return repositoryFolder(preview.root)?.folder }
        return workspace
    }

    func previewChange(_ row: ChangesList.Row?, focus: Bool = false) {
        let views = gitViews
        guard let row, let place = gitPlace(of: row) else {
            if views.preview != nil {
                views.preview = nil
                views.diffPath = nil
                views.diffGeneration = UUID()
                let inDiff = window?.firstResponder === views.changes
                views.surface?.review(nil)
                views.surface?.remove(.changes, takeFocus: false)
                if inDiff { window?.makeFirstResponder(changesPanel.isHidden ? editor : changesPanel.list) }
            }
            return
        }
        let next = GitWindowViews.Preview(root: place.status.root, row: row)
        let same = views.preview == next && views.surface?.page == .changes
        views.diffPath = row.path
        views.preview = next
        let title = Self.diffTitle(row.path, conflicted: row.section == .conflicts)
        let view = diffView(titled: title, takeFocus: focus)
        if same && focus { return }
        if !same {
            views.surface?.review(row)
            view.sheet = DiffSheet(path: row.path, note: "Loading diff…")
            view.scroll(.zero)
        }
        views.diffGeneration = UUID()
        readPreview()
    }

    /// Status refreshes move a selection across sections after staging.
    /// Keep that file in view, or return to the editor after the last one.
    func refreshChangePreview() {
        guard let preview = gitViews.preview, gitViews.surface?.page == .changes else { return }
        let list = changesPanel.list
        guard let row = list.changes.selected, gitPlace(of: row)?.status.root == preview.root else {
            previewChange(nil)
            return
        }
        previewChange(row)
    }

    /// Read only the requested side. At most one preview is outstanding.
    /// When the user keeps moving, the next request uses the latest row.
    private func readPreview() {
        let views = gitViews
        guard !views.readingPreview, let preview = views.preview, let workspace = reviewWorkspace else { return }
        let generation = views.diffGeneration
        let row = preview.row
        views.readingPreview = true
        // Skip building and coloring sheets for obsolete selections.
        let finish: (() -> Result<DiffSheet, Git.Failure>) -> Void = { [weak self] build in
            guard let self else { return }
            let views = gitViews
            views.readingPreview = false
            guard generation == views.diffGeneration else { readPreview(); return }
            guard views.preview == preview, let view = views.changes else { return }
            switch build() {
            case let .failure(why):
                views.surface?.review(row)
                view.sheet = DiffSheet(path: row.path, note: why.said)
                say(why.said)
            case let .success(sheet):
                let current = view.sheet
                if current.staged == sheet.staged, current.notStaged == sheet.notStaged,
                   current.conflicts == sheet.conflicts, current.rows.first?.kind != .note { return }
                var refreshed = sheet
                if let hunk = current.selected { refreshed.select(hunk) }
                view.sheet = colored(refreshed)
                views.surface?.review(row, sheet: refreshed)
            }
        }
        let asked: Bool
        if row.section == .conflicts {
            asked = askGit({ git, done in try git.conflicts(of: row.path, in: workspace, then: done) }) {
                (answer: Result<Git.Conflicts, Git.Failure>) in
                finish { answer.map { DiffSheet(path: row.path, conflicts: ConflictSheet($0)) } }
            }
        } else {
            let staged = row.section == .staged
            asked = askGit({ git, done in try git.diff(of: row.path, staged: staged, in: workspace, then: done) }) {
                (answer: Result<Git.FileDiff, Git.Failure>) in
                finish { answer.map { DiffSheet(path: row.path, notStaged: staged ? nil : $0, staged: staged ? $0 : nil) } }
            }
        }
        if !asked {
            views.readingPreview = false
            views.changes?.sheet = DiffSheet(path: row.path, note: "Could not read the diff. Refresh to retry.")
        }
    }
}
