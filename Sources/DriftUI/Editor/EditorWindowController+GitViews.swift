import AppKit
import DriftCore

/// All Git pages belong to the current repository in this editor window.
/// Working tree actions and read-only previews never share a diff view.
@MainActor
final class GitWindowViews {
    var surface: GitWorkspaceView?
    var navigation = UUID()
    var changes: DiffView?
    var diffGeneration = UUID()
    var diffPath: String?
    struct Preview: Equatable {
        let root: String
        let row: ChangesList.Row
    }
    var preview: Preview?
    var readingPreview = false
    var diffView: DiffView? { surface?.page == .history ? history?.browser.diff : changes }

    var history: GitHistorySession?
    // Keep the last two completed scopes, including their filters and
    // scroll positions, while moving among All, Branch and File.
    var recent: [GitHistorySession] = []
    var visits: [GitHistoryLocation] = []
    var logPage = 200
    var logView: GitLogView? { history?.browser.log }
    var messageView: NSTextView? { history?.browser.message }
    var filesView: CommitFilesView? { history?.browser.files }
    var shown: Git.Shown? { history?.shown }

    /// Blame still follows edits when focus moves back to the document.
    /// A new file or repository replaces it.
    var blameView: BlameView?
    /// The file it is of, as a path on disk, and from the repository's
    /// top.
    var blameFile: String?
    var blamePath: String?
    /// The text blame was last asked of, as the document counts its
    /// changes, and what waits a moment after the text changes before
    /// asking again: `blameDelay` seconds after the last change.
    var blameRevision: UInt64?
    var blameTimer: Timer?
    var blameDelay: TimeInterval = 0.4

    /// A function's history.
    var historyPane: FunctionHistoryPane?

    /// The look for where a flow's path came in, while it is under
    /// way; what asks how it is getting on; and what the last one
    /// found.
    var originLook: FlowOriginLook?
    var originTimer: Timer?
    var origin: Flow.Origin?

    func stopBlame() {
        blameTimer?.invalidate()
        (blameView, blameFile, blamePath, blameRevision, blameTimer) = (nil, nil, nil, nil, nil)
    }

    func closeAll() {
        stopBlame()
        originTimer?.invalidate()
        originTimer = nil
        try? originLook?.cancel()
        (originLook, origin) = (nil, nil)
        navigation = UUID()
        recent.removeAll()
        visits.removeAll()
        surface?.hide()
        surface?.removeFromSuperview()
        (surface, changes, history, historyPane) = (nil, nil, nil, nil)
        diffGeneration = UUID()
        diffPath = nil
        preview = nil
    }
}

extension EditorWindowController {
    func gitSurface() -> GitWorkspaceView {
        if let surface = gitViews.surface { return surface }
        let surface = GitWorkspaceView(theme: theme)
        gitViews.surface = surface
        grid.superview?.addSubview(surface, positioned: .above, relativeTo: grid)
        NSLayoutConstraint.activate([
            surface.leadingAnchor.constraint(equalTo: grid.leadingAnchor),
            surface.trailingAnchor.constraint(equalTo: grid.trailingAnchor),
            surface.topAnchor.constraint(equalTo: breadcrumbBar.topAnchor),
            surface.bottomAnchor.constraint(equalTo: grid.bottomAnchor),
        ])
        surface.onLayoutChange = { [weak self] in self?.layOutSidebar() }
        surface.onReturn = { [weak self] in self?.returnToCommit() }
        surface.onClose = { [weak self] in self?.leaveGit() }
        surface.onHistory = { [weak self] in self?.showHistory(nil) }
        surface.onScope = { [weak self] segment in
            guard let self else { return }
            switch segment {
            case 0: showHistory(nil)
            case 1: showLog(nil)
            default: showFileHistory(nil)
            }
        }
        surface.onBackToChanges = { [weak self] in self?.refreshChangePreview() }
        surface.onStageFile = { [weak self] in
            guard let self, let preview = gitViews.preview, !changesPanel.list.busy,
                  let row = changesPanel.list.changes.selected, preview.row == row,
                  gitPlace(of: row)?.status.root == preview.root else { return }
            toggle([row])
        }
        surface.onReload = { [weak self] in self?.refreshHistory() }
        return surface
    }

    /// Switching to a document should never leave an editor hidden behind Git.
    func hideGit(keepingBlame: Bool = false) {
        gitViews.navigation = UUID()
        if !keepingBlame { gitViews.stopBlame() }
        guard let surface = gitViews.surface, surface.page != nil else { return }
        if gitViews.preview != nil {
            gitViews.preview = nil
            gitViews.diffPath = nil
            gitViews.diffGeneration = UUID()
        }
        gitViews.visits.removeAll()
        surface.hasReturn = false
        surface.hide()
    }

    func leaveGit() {
        hideGit()
        giveKeyboard(to: keyPane)
    }

    /// Whether a command of these views is on: each needs a
    /// repository. Nil for any other command.
    func validateGitView(_ item: NSMenuItem) -> Bool? {
        if let archaeology = validateArchaeology(item) { return archaeology }
        switch item.action {
        case #selector(showFileChanges(_:)), #selector(showHistory(_:)):
            return gitStatus != nil
        case #selector(toggleBlame(_:)):
            item.state = gitViews.surface?.page == .blame ? .on : .off
            return gitStatus != nil
        default:
            return nil
        }
    }

    /// `view` in a scroll view that scrolls both ways.
    private func scrolling(_ view: NSView) -> NSScrollView {
        let scroll = NSScrollView()
        // As wide as the window at least, however it is sized: the
        // view fits itself whenever the scroll view resizes it.
        view.autoresizingMask = [.width]
        scroll.documentView = view
        scroll.hasVerticalScroller = true
        scroll.hasHorizontalScroller = true
        scroll.autohidesScrollers = true
        scroll.scrollerStyle = .overlay
        scroll.drawsBackground = true
        scroll.backgroundColor = theme.background.withAlphaComponent(1)
        return scroll
    }

    // MARK: A file's changes

    /// Shows what has changed of the file selected in the list of
    /// changes, or the one in front: what is staged and what is not.
    @objc public func showFileChanges(_: Any?) {
        guard let target = gitTarget() else {
            say("There is no file here to show the changes of")
            return
        }
        showChanges(of: target.path)
    }

    /// Shows the changes to `path`, from the repository's top.
    func showChanges(of path: String) {
        let views = gitViews
        views.preview = nil
        views.surface?.review(nil)
        views.diffPath = path
        let conflicted = gitStatus?.entries.contains { $0.path == path && $0.conflicted } == true
        let view = diffView(titled: Self.diffTitle(path, conflicted: conflicted))
        view.scroll(.zero)
        view.sheet = DiffSheet(path: path, notStaged: nil, staged: nil)
        readChanges(selectingFirst: true)
    }

    /// What the diff view's window is called when it shows `path`.
    static func diffTitle(_ path: String, conflicted: Bool) -> String {
        "\(conflicted ? "Conflicts in" : "Changes to") \((path as NSString).lastPathComponent)"
    }

    /// `sheet` with its lines colored as the language of its file, the
    /// way the editor colors them: each side of the changes is parsed
    /// as a text of its own, so a line is colored by the lines around
    /// it that the view shows, not by the whole file.
    func colored(_ sheet: DiffSheet) -> DiffSheet {
        // Past this much text the colors are not worth the wait.
        let most = 400_000
        guard sheet.conflicts == nil, !theme.syntax.isEmpty else { return sheet }
        let session = editorDocument.session
        let name = (sheet.path as NSString).lastPathComponent
        var sheet = sheet
        sheet.color { text in
            text.utf16.count > most ? [] : ((try? session.syntaxRoles(of: text, like: name)) ?? [])
        }
        return sheet
    }

    /// The tab `file` (a path on disk) is open in, if it is.
    private func openTab(of file: String) -> WindowTab? {
        tabs.first { (try? $0.document.info())?.path == file }
    }

    func diffView(titled title: String, takeFocus: Bool = true) -> DiffView {
        let view = gitViews.changes ?? DiffView(theme: theme)
        gitViews.changes = view
        gitViews.navigation = UUID()
        view.onAction = { [weak self] action, hunk, lines in self?.act(action, on: hunk, lines: lines) }
        view.onOpen = { [weak self] hunk in self?.open(hunk, in: self?.gitViews.changes) }
        view.onLeave = { [weak self] in
            guard let self else { return }
            if gitViews.preview != nil && !changesPanel.isHidden {
                window?.makeFirstResponder(changesPanel.list)
            } else {
                gitViews.surface?.goBack()
            }
        }
        if gitViews.surface?.page == .changes {
            gitViews.surface?.title = title
            if takeFocus { window?.makeFirstResponder(view) }
        } else {
            let body = view.enclosingScrollView ?? scrolling(view)
            gitSurface().show(.changes, title: title, body: body, focus: view, takeFocus: takeFocus)
        }
        return view
    }

    /// Asks git again how the file the diff view is on stands. In
    /// conflict, its places in conflict are shown, from its text.
    /// Otherwise git is asked for what is staged of it and what is
    /// not, and both are shown once both have come.
    private func readChanges(selectingFirst: Bool = false) {
        let views = gitViews
        if views.preview != nil { refreshChangePreview(); return }
        guard let workspace, let path = views.diffPath else { return }
        let generation = UUID()
        views.diffGeneration = generation
        let still = { [weak self] in self?.gitViews.diffGeneration == generation && self?.gitViews.diffPath == path }
        askGit({ git, done in try git.status(of: workspace, then: done) }) { [weak self] (answer: Result<Git.Status, Git.Failure>) in
            guard let self, still(), let view = gitViews.changes else { return }
            let conflicted = (try? answer.get())?.entries.contains { $0.path == path && $0.conflicted } == true
            gitViews.surface?.rename(.changes, title: Self.diffTitle(path, conflicted: conflicted))
            guard conflicted else {
                readDiffs(of: path, selectingFirst: selectingFirst || view.sheet.conflicts != nil)
                return
            }
            askGit({ git, done in try git.conflicts(of: path, in: workspace, then: done) }) { [weak self] answer in
                guard let self, still(), let view = gitViews.changes else { return }
                switch answer {
                case let .failure(why): say(why.said)
                case let .success(read):
                    if view.sheet.conflicts != nil, !selectingFirst {
                        view.sheet.update(conflicts: ConflictSheet(read))
                    } else {
                        view.sheet = DiffSheet(path: path, conflicts: ConflictSheet(read))
                    }
                }
            }
        }
    }

    /// Asks git for what is staged of `path` and what is not, and
    /// shows them both once both have come.
    private func readDiffs(of path: String, selectingFirst: Bool) {
        guard let workspace else { return }
        let generation = gitViews.diffGeneration
        var staged: Git.FileDiff?
        var notStaged: Git.FileDiff?
        var answers = 0
        let both = { [weak self] in
            answers += 1
            guard answers == 2, let self, gitViews.diffGeneration == generation, let view = gitViews.changes, gitViews.diffPath == path
            else { return }
            var sheet = view.sheet
            if selectingFirst {
                sheet = DiffSheet(path: path, notStaged: notStaged, staged: staged)
            } else {
                sheet.update(notStaged: notStaged, staged: staged)
            }
            view.sheet = colored(sheet)
        }
        for side in [true, false] {
            askGit({ git, done in try git.diff(of: path, staged: side, in: workspace, then: done) }) { [weak self] answer in
                switch answer {
                case let .success(diff): if side { staged = diff } else { notStaged = diff }
                case let .failure(why): self?.say(why.said)
                }
                both()
            }
        }
    }

    /// Does `action` to `hunk` of the file the diff view is on, or to
    /// `lines` of it if there are any (each as which of the hunk's
    /// lines it is). A file git does not know yet is staged or
    /// discarded whole.
    private func act(_ action: DiffSheet.Action, on hunk: DiffSheet.HunkID, lines: [Int]) {
        let views = gitViews
        guard let workspace = reviewWorkspace, let path = views.diffPath, let sheet = views.changes?.sheet else { return }
        let name = (path as NSString).lastPathComponent
        if let conflicts = sheet.conflicts {
            settle(hunk.index, of: conflicts, in: path, with: action)
            return
        }
        guard let diff = sheet.diff(of: hunk), let review = diff.review else { return }
        let untracked = diff.untracked
        let some = "\(lines.count) \(lines.count == 1 ? "line" : "lines") of \(name)"
        switch (action, untracked, lines.isEmpty) {
        case (.stage, true, _):
            doGit("Staged \(name)") { git, done in try git.stage([path], in: workspace, review: review, then: done) }
        case (.stage, false, true):
            doGit("Staged a change to \(name)") { git, done in try git.stageHunk(hunk.index, of: path, in: workspace, review: review, then: done) }
        case (.stage, false, false):
            doGit("Staged \(some)") { git, done in try git.stageLines(lines, ofHunk: hunk.index, of: path, in: workspace, review: review, then: done) }
        case (.unstage, _, true):
            doGit("Unstaged a change to \(name)") { git, done in
                try git.unstageHunk(hunk.index, of: path, in: workspace, review: review, then: done)
            }
        case (.unstage, _, false):
            doGit("Unstaged \(some)") { git, done in
                try git.unstageLines(lines, ofHunk: hunk.index, of: path, in: workspace, review: review, then: done)
            }
        case (.discard, true, _):
            doGitAsking("Discarded \(name)") { git, agreed, done in
                try git.discard([path], in: workspace, confirmed: agreed, review: review, then: done)
            }
        case (.discard, false, true):
            doGitAsking("Discarded a change to \(name)") { git, agreed, done in
                try git.discardHunk(hunk.index, of: path, in: workspace, confirmed: agreed, review: review, then: done)
            }
        case (.discard, false, false):
            doGitAsking("Discarded \(some)") { git, agreed, done in
                try git.discardLines(lines, ofHunk: hunk.index, of: path, in: workspace, confirmed: agreed, review: review, then: done)
            }
        case (.takeOurs, _, _), (.takeTheirs, _, _), (.takeBoth, _, _):
            break
        }
    }

    /// Settles place `region` of `conflicts`, which is what the view
    /// shows of `path`, with the lines `action` names. The engine does
    /// it, in the file on disk, by the key it gave the place: a file
    /// open with unsaved text is saved first, which is asked; a place
    /// that is not what was shown is refused, and the file is shown
    /// again. Taking one side is asked about first, by the engine.
    /// With the last place settled the engine stages the file.
    private func settle(_ region: Int, of conflicts: ConflictSheet, in path: String, with action: DiffSheet.Action) {
        let (take, whose): (Git.Take, String)
        switch action {
        case .takeOurs: (take, whose) = (.ours, "our side")
        case .takeTheirs: (take, whose) = (.theirs, "their side")
        case .takeBoth: (take, whose) = (.both, "both sides")
        default: return
        }
        guard let workspace = reviewWorkspace, conflicts.regions.indices.contains(region),
              savedForGit(path, to: "settle", in: gitViews.preview?.root) else { return }
        let name = (path as NSString).lastPathComponent
        let key = conflicts.regions[region].key
        let done = conflicts.regions.count == 1 ? "Took \(whose) of the last conflict in \(name)" : "Took \(whose) of a conflict in \(name)"
        settleAsking(done, agreed: false) { git, agreed, then in
            try git.resolveRegion(region, key: key, of: path, taking: take, in: workspace, confirmed: agreed, then: then)
        }
    }

    /// Asks the engine to settle a place, puts its question to the
    /// person if it has one, and says `done` or git's reason. Refused,
    /// the file is shown again: it is not as it was shown.
    private func settleAsking(
        _ done: String, agreed: Bool,
        _ ask: @escaping (Git, Bool, @escaping (Result<Git.Asked, Git.Failure>) -> Void) throws -> Git.RequestID
    ) {
        askGit({ git, then in try ask(git, agreed, then) }) { [weak self] (answer: Result<Git.Asked, Git.Failure>) in
            guard let self else { return }
            switch answer {
            case let .failure(why):
                say(why.said)
                readChanges()
            case .success(.done):
                say(done)
            case let .success(.ask(question)):
                if confirmGit(question) { settleAsking(done, agreed: true, ask) }
            }
        }
    }

    /// Opens the file the diff view is on, at the first line `hunk`
    /// changed.
    func open(_ hunk: DiffSheet.HunkID?, in view: DiffView?) {
        guard let view else { return }
        let owner = view === gitViews.changes ? gitViews.preview?.root : nil
        guard let root = owner ?? gitStatus?.root else { return }
        let path = view.sheet.path
        // The line of the new side the hunk's first change is at: an
        // added line's own, or for lines gone, the line after them.
        var line = 1
        for row in view.sheet.rows where hunk != nil && row.hunk == hunk && row.kind != .hunk {
            if row.kind == .context, let new = row.new {
                line = new + 1
                continue
            }
            line = row.new ?? line
            break
        }
        let file = root + "/" + path
        guard FileManager.default.fileExists(atPath: file) else {
            say("\((path as NSString).lastPathComponent) is not there to open")
            return
        }
        if let workspace, let inside = workspace.relativePath(of: file) {
            openFile(inside)
        } else if let document = try? EditorDocument.open(path: file, in: editorDocument.session) {
            openInPlaceOfBlank(document)
        }
        guard (try? editorDocument.info())?.path == file else { return }
        goTo(TextPosition(line: UInt64(max(line, 1) - 1), column: 0))
        window?.makeKeyAndOrderFront(nil)
        window?.makeFirstResponder(editor)
    }

    /// The repository has changed: what the views show is read again.
    func gitViewsHearChange() {
        if gitViews.surface?.page != nil, gitViews.preview == nil { readChanges() }
        readBlameAgain()
    }

    // MARK: Blame

    /// Shows the lines of the file in front, as they are in the window,
    /// saved or not, each beside who last changed it; or, if that is
    /// up, puts it away.
    @objc public func toggleBlame(_: Any?) {
        let views = gitViews
        if views.blameView != nil {
            let showing = views.surface?.page == .blame
            views.surface?.remove(.blame)
            views.stopBlame()
            if showing { return }
        }
        guard let workspace, let path = pathInRepository(), let info = try? editorDocument.info(),
              let text = try? editorDocument.text(in: TextRange(start: 0, end: info.length))
        else {
            say("There is no file here to blame")
            return
        }
        let document = editorDocument
        let file = info.path
        let token = UUID()
        views.navigation = token
        askGit({ git, done in try git.blame(path, as: document, in: workspace, then: done) }) { [weak self] answer in
            guard self?.gitViews.navigation == token else { return }
            switch answer {
            case let .failure(why): self?.say(why.said)
            case let .success(lines):
                self?.showBlame(BlameSheet(lines), of: text, file: file, named: info.name, at: Int(info.caret.line))
                self?.gitViews.blamePath = path
                self?.gitViews.blameRevision = info.revision
            }
        }
    }

    /// `text` a line at a time, as blame counts lines.
    private static func blameLines(_ text: String) -> [String] {
        var lines = text.components(separatedBy: "\n")
        if text.hasSuffix("\n") { lines.removeLast() }
        return lines
    }

    /// `document`'s text has changed, or may have: if it is the file
    /// blame is up for, blame is read again a moment after the last
    /// change, so that typing does not ask git at every key.
    func gitViewsNote(_ document: EditorDocument) {
        let views = gitViews
        guard views.blameView != nil, let file = views.blameFile, let info = try? document.info(), info.path == file,
              info.revision != views.blameRevision
        else { return }
        views.blameTimer?.invalidate()
        views.blameTimer = Timer.scheduledTimer(withTimeInterval: views.blameDelay, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.readBlameAgain() }
        }
    }

    /// Asks git again who last changed each line of the file blame is
    /// up for, as its text is now, and shows that in the view that is
    /// up, the selection where it was.
    private func readBlameAgain() {
        let views = gitViews
        views.blameTimer?.invalidate()
        views.blameTimer = nil
        guard let workspace, views.blameView != nil, let file = views.blameFile, let path = views.blamePath,
              let document = openTab(of: file)?.document, let info = try? document.info(),
              let text = try? document.text(in: TextRange(start: 0, end: info.length))
        else { return }
        askGit({ git, done in try git.blame(path, as: document, in: workspace, then: done) }) { [weak self] answer in
            guard let views = self?.gitViews, views.blameFile == file, let view = views.blameView,
                  case let .success(lines) = answer
            else { return }
            // Of text that has changed again since: the next answer is
            // the one to show.
            guard (try? document.info())?.revision == info.revision else { return }
            views.blameRevision = info.revision
            let shown = Self.blameLines(text)
            view.sheet = BlameSheet(lines)
            view.lines = shown
            view.selection = shown.isEmpty ? nil : min(view.selection ?? 0, shown.count - 1)
        }
    }

    /// Shows blame of `text`, on line `caret`: the one the caret was on.
    private func showBlame(_ sheet: BlameSheet, of text: String, file: String?, named name: String, at caret: Int) {
        let views = gitViews
        let lines = Self.blameLines(text)
        let view = BlameView(theme: theme)
        view.sheet = sheet
        view.lines = lines
        view.selection = lines.isEmpty ? nil : min(caret, lines.count - 1)
        view.onGo = { [weak self] line in
            // The file's tab, if it is still open.
            guard let self, let file, let tab = tabs.first(where: { (try? $0.document.info())?.path == file }) else { return }
            select(tab)
            goTo(TextPosition(line: UInt64(line), column: 0))
            window?.makeKeyAndOrderFront(nil)
            window?.makeFirstResponder(editor)
        }
        view.onShowCommit = { [weak self] commit in self?.showCommit(commit) }
        view.onLeave = { [weak self] in self?.gitViews.surface?.goBack() }
        views.blameView = view
        views.blameFile = file
        gitSurface().show(.blame, title: "Blame: \(name)", body: scrolling(view), focus: view)
        if let selection = view.selection {
            view.layoutSubtreeIfNeeded()
            view.reveal(selection)
        }
    }
}
