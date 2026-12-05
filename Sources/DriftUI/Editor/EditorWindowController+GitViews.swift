import AppKit
import DriftCore

// git's views, each in a window of its own beside this one: a file's
// changes, staged and not, with a hunk at a time staged, unstaged, or
// discarded; the log drawn as a graph, with a chosen commit's message
// and files; and a file's lines beside who last changed each.

/// The views of git a window has up, and what each is showing.
@MainActor
final class GitViewPanels {
    /// A file's changes.
    var diffPanel: NSPanel?
    var diffView: DiffView? { (diffPanel?.contentView as? NSScrollView)?.documentView as? DiffView }
    /// The file whose changes are shown, from the repository's top;
    /// and the commit, if they are what a commit did.
    var diffPath: String?
    var diffCommit: String?

    /// The log, and a commit of it.
    var logPanel: NSPanel?
    var logView: GitLogView?
    var messageView: NSTextView?
    var filesView: CommitFilesView?
    /// The commit shown under the log, once git has said what it is.
    var shown: Git.Shown?

    /// A file's lines and who last changed them.
    var blamePanel: NSPanel?
    var blameView: BlameView? { (blamePanel?.contentView as? NSScrollView)?.documentView as? BlameView }
    /// The file it is of, as a path on disk.
    var blameFile: String?

    func closeAll() {
        for panel in [diffPanel, logPanel, blamePanel] { panel?.close() }
        (diffPanel, logPanel, blamePanel) = (nil, nil, nil)
        (logView, messageView, filesView, shown) = (nil, nil, nil, nil)
        (diffPath, diffCommit, blameFile) = (nil, nil, nil)
    }
}

extension EditorWindowController {
    /// Whether a command of these views is on: each needs a
    /// repository. Nil for any other command.
    func validateGitView(_ item: NSMenuItem) -> Bool? {
        switch item.action {
        case #selector(showFileChanges(_:)), #selector(showHistory(_:)):
            return gitStatus != nil
        case #selector(toggleBlame(_:)):
            item.state = gitViews.blamePanel != nil ? .on : .off
            return gitStatus != nil
        default:
            return nil
        }
    }

    /// A window of its own beside this one, `size` large, over the
    /// panes' top right corner.
    private func panel(_ title: String, size: NSSize, holding content: NSView) -> NSPanel {
        let panel = NSPanel(
            contentRect: NSRect(origin: .zero, size: size),
            styleMask: [.titled, .closable, .resizable, .utilityWindow], backing: .buffered, defer: false
        )
        panel.title = title
        panel.isReleasedWhenClosed = false
        // It is this window's, and is looked at beside it.
        panel.hidesOnDeactivate = false
        panel.becomesKeyOnlyIfNeeded = false
        panel.backgroundColor = theme.background.withAlphaComponent(1)
        panel.contentView = content
        if let window {
            panel.setFrameTopLeftPoint(NSPoint(x: window.frame.maxX - size.width - 24, y: window.frame.maxY - 64))
        }
        return panel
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

    /// Gives the keyboard back to the editor in this window.
    private func backToEditor() {
        window?.makeKeyAndOrderFront(nil)
        window?.makeFirstResponder(editor)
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
        views.diffPath = path
        views.diffCommit = nil
        let view = diffView(titled: "Changes to \((path as NSString).lastPathComponent)")
        view.sheet = DiffSheet(path: path, notStaged: nil, staged: nil)
        readChanges(selectingFirst: true)
    }

    /// The diff view, put up with `title` and the keyboard in it.
    private func diffView(titled title: String) -> DiffView {
        let views = gitViews
        if let panel = views.diffPanel, let view = views.diffView {
            panel.title = title
            panel.makeKeyAndOrderFront(nil)
            panel.makeFirstResponder(view)
            return view
        }
        let view = DiffView(theme: theme)
        view.onAction = { [weak self] action, hunk in self?.act(action, on: hunk) }
        view.onOpen = { [weak self] hunk in self?.open(hunk) }
        view.onLeave = { [weak self] in self?.backToEditor() }
        let panel = panel(title, size: NSSize(width: 760, height: 520), holding: scrolling(view))
        views.diffPanel = panel
        panel.makeKeyAndOrderFront(nil)
        panel.makeFirstResponder(view)
        return view
    }

    /// Asks git again for what is staged of the file the diff view is
    /// on and what is not, and shows them both once both have come.
    private func readChanges(selectingFirst: Bool = false) {
        let views = gitViews
        guard let workspace, let path = views.diffPath, views.diffCommit == nil else { return }
        var staged: Git.FileDiff?
        var notStaged: Git.FileDiff?
        var answers = 0
        let both = { [weak self] in
            answers += 1
            guard answers == 2, let view = self?.gitViews.diffView, self?.gitViews.diffPath == path,
                  self?.gitViews.diffCommit == nil
            else { return }
            if selectingFirst {
                view.sheet = DiffSheet(path: path, notStaged: notStaged, staged: staged)
            } else {
                view.sheet.update(notStaged: notStaged, staged: staged)
            }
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

    /// Does `action` to `hunk` of the file the diff view is on. A file
    /// git does not know yet is staged or discarded whole.
    private func act(_ action: DiffSheet.Action, on hunk: DiffSheet.HunkID) {
        let views = gitViews
        guard let workspace, let path = views.diffPath, views.diffCommit == nil,
              let untracked = views.diffView?.sheet.diff(of: hunk)?.untracked
        else { return }
        let name = (path as NSString).lastPathComponent
        switch (action, untracked) {
        case (.stage, true):
            doGit("Staged \(name)") { git, done in try git.stage([path], in: workspace, then: done) }
        case (.stage, false):
            doGit("Staged a change to \(name)") { git, done in try git.stageHunk(hunk.index, of: path, in: workspace, then: done) }
        case (.unstage, _):
            doGit("Unstaged a change to \(name)") { git, done in
                try git.unstageHunk(hunk.index, of: path, in: workspace, then: done)
            }
        case (.discard, true):
            doGitAsking("Discarded \(name)") { git, agreed, done in
                try git.discard([path], in: workspace, confirmed: agreed, then: done)
            }
        case (.discard, false):
            doGitAsking("Discarded a change to \(name)") { git, agreed, done in
                try git.discardHunk(hunk.index, of: path, in: workspace, confirmed: agreed, then: done)
            }
        }
    }

    /// Opens the file the diff view is on, at the first line `hunk`
    /// changed.
    private func open(_ hunk: DiffSheet.HunkID) {
        guard let status = gitStatus, let view = gitViews.diffView else { return }
        let path = view.sheet.path
        // The line of the new side the hunk's first change is at: an
        // added line's own, or for lines gone, the line after them.
        var line = 1
        for row in view.sheet.rows where row.hunk == hunk && row.kind != .hunk {
            if row.kind == .context, let new = row.new {
                line = new + 1
                continue
            }
            line = row.new ?? line
            break
        }
        let file = status.root + "/" + path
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

    /// Shows what `commit` did to `file`, in the diff view.
    func showChanges(madeBy commit: String, to file: Git.ChangedFile) {
        guard let workspace else { return }
        let views = gitViews
        views.diffPath = file.path
        views.diffCommit = commit
        let short = String(commit.prefix(7))
        let view = diffView(titled: "\(short): \((file.path as NSString).lastPathComponent)")
        view.sheet = DiffSheet(path: file.path, notStaged: nil, staged: nil)
        askGit({ git, done in try git.diff(of: file.path, madeBy: commit, from: file.from, in: workspace, then: done) }) {
            [weak self] answer in
            guard let self, gitViews.diffCommit == commit, gitViews.diffPath == file.path else { return }
            switch answer {
            case let .success(diff): gitViews.diffView?.sheet = DiffSheet(path: file.path, commit: short, diff: diff)
            case let .failure(why): say(why.said)
            }
        }
    }

    /// The repository has changed: what the views show is read again.
    func gitViewsHearChange() {
        readChanges()
    }

    // MARK: The log

    /// Shows the log of every branch, drawn as a graph, with the
    /// newest commit chosen.
    @objc public func showHistory(_: Any?) {
        guard let workspace else { return }
        askGit({ git, done in try git.log(in: workspace, all: true, then: done) }) { [weak self] answer in
            switch answer {
            case let .failure(why): self?.say(why.said)
            case let .success(log) where log.commits.isEmpty: self?.say("There are no commits yet")
            case let .success(log): self?.presentLog(log, graph: true, choosing: log.commits.first?.id)
            }
        }
    }

    /// Puts `log` up in the log's window, drawn as a graph with
    /// `graph`, and chooses the commit `chosen`.
    func presentLog(_ log: Git.Log, graph: Bool, choosing chosen: String?) {
        let views = gitViews
        let view = views.logView ?? makeLogPanel()
        view.showsGraph = graph
        view.log = log
        views.logPanel?.makeKeyAndOrderFront(nil)
        views.logPanel?.makeFirstResponder(view)
        if let index = log.commits.firstIndex(where: { $0.id == chosen }) { view.choose(index) }
    }

    /// Shows commit `id` by itself, or in the log that is up if it is
    /// in it.
    func showCommit(_ id: String) {
        guard let workspace else { return }
        if let view = gitViews.logView, let index = view.log.commits.firstIndex(where: { $0.id == id }) {
            gitViews.logPanel?.makeKeyAndOrderFront(nil)
            view.choose(index)
            return
        }
        askGit({ git, done in try git.show(id, in: workspace, then: done) }) { [weak self] answer in
            switch answer {
            case let .failure(why): self?.say(why.said)
            case let .success(shown):
                self?.presentLog(Git.Log(commits: [shown.commit], graph: []), graph: false, choosing: shown.commit.id)
            }
        }
    }

    /// The log's window: the log at the top, and under it the chosen
    /// commit's message and its files.
    private func makeLogPanel() -> GitLogView {
        let views = gitViews
        let log = GitLogView(theme: theme)
        let files = CommitFilesView(theme: theme)
        let message = NSTextView()
        message.isEditable = false
        message.isSelectable = true
        message.drawsBackground = false
        message.font = theme.mono(12)
        message.textColor = theme.text
        message.textContainerInset = NSSize(width: 8, height: 6)
        message.isVerticallyResizable = true
        message.autoresizingMask = [.width]
        let messageScroll = NSScrollView()
        messageScroll.documentView = message
        messageScroll.hasVerticalScroller = true
        messageScroll.autohidesScrollers = true
        messageScroll.drawsBackground = false

        log.onSelect = { [weak self] commit in self?.chose(commit) }
        log.onOpen = { [weak self] in
            guard let files = self?.gitViews.filesView else { return }
            self?.gitViews.logPanel?.makeFirstResponder(files)
        }
        log.onLeave = { [weak self] in self?.backToEditor() }
        files.onOpen = { [weak self] file in
            guard let commit = self?.gitViews.shown?.commit.id else { return }
            self?.showChanges(madeBy: commit, to: file)
        }
        files.onLeave = { [weak self] in
            guard let log = self?.gitViews.logView else { return }
            self?.gitViews.logPanel?.makeFirstResponder(log)
        }

        let under = NSSplitView()
        under.isVertical = true
        under.dividerStyle = .thin
        under.addArrangedSubview(messageScroll)
        under.addArrangedSubview(scrolling(files))
        let whole = NSSplitView()
        whole.isVertical = false
        whole.dividerStyle = .thin
        whole.addArrangedSubview(scrolling(log))
        whole.addArrangedSubview(under)
        let size = NSSize(width: 820, height: 600)
        let panel = panel("History", size: size, holding: whole)
        whole.frame = NSRect(origin: .zero, size: size)
        whole.adjustSubviews()
        whole.setPosition(size.height * 0.58, ofDividerAt: 0)
        under.setPosition(size.width * 0.55, ofDividerAt: 0)
        views.logPanel = panel
        views.logView = log
        views.messageView = message
        views.filesView = files
        return log
    }

    /// A commit was chosen in the log: says nothing yet of it, and
    /// asks git for its message and files.
    private func chose(_ commit: Git.Commit) {
        guard let workspace else { return }
        let views = gitViews
        views.shown = nil
        views.messageView?.string = commit.subject
        views.filesView?.files = []
        askGit({ git, done in try git.show(commit.id, in: workspace, then: done) }) { [weak self] answer in
            guard let views = self?.gitViews, views.logView?.selectedCommit?.id == commit.id else { return }
            switch answer {
            case let .failure(why): self?.say(why.said)
            case let .success(shown):
                views.shown = shown
                views.messageView?.string = shown.message
                views.filesView?.files = shown.files
            }
        }
    }

    // MARK: Blame

    /// Shows the lines of the file in front, as they are in the window,
    /// saved or not, each beside who last changed it; or, if that is
    /// up, puts it away.
    @objc public func toggleBlame(_: Any?) {
        let views = gitViews
        if let panel = views.blamePanel {
            panel.close()
            views.blamePanel = nil
            views.blameFile = nil
            return
        }
        guard let workspace, let path = pathInRepository(), let info = try? editorDocument.info(),
              let text = try? editorDocument.text(in: TextRange(start: 0, end: info.length))
        else {
            say("There is no file here to blame")
            return
        }
        let document = editorDocument
        let file = info.path
        askGit({ git, done in try git.blame(path, as: document, in: workspace, then: done) }) { [weak self] answer in
            switch answer {
            case let .failure(why): self?.say(why.said)
            case let .success(lines): self?.showBlame(BlameSheet(lines), of: text, file: file, named: info.name)
            }
        }
    }

    private func showBlame(_ sheet: BlameSheet, of text: String, file: String?, named name: String) {
        let views = gitViews
        var lines = text.components(separatedBy: "\n")
        if text.hasSuffix("\n") { lines.removeLast() }
        let view = BlameView(theme: theme)
        view.sheet = sheet
        view.lines = lines
        view.selection = lines.isEmpty ? nil : 0
        view.onGo = { [weak self] line in
            // The file's tab, if it is still open.
            guard let self, let file, let tab = tabs.first(where: { (try? $0.document.info())?.path == file }) else { return }
            select(tab)
            goTo(TextPosition(line: UInt64(line), column: 0))
            window?.makeKeyAndOrderFront(nil)
            window?.makeFirstResponder(editor)
        }
        view.onShowCommit = { [weak self] commit in self?.showCommit(commit) }
        view.onLeave = { [weak self] in self?.backToEditor() }
        let panel = panel("Blame: \(name)", size: NSSize(width: 820, height: 560), holding: scrolling(view))
        views.blamePanel = panel
        views.blameFile = file
        panel.makeKeyAndOrderFront(nil)
        panel.makeFirstResponder(view)
    }
}
