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
    var diffGeneration = UUID()
    var diffPath: String?
    var diffCommit: String?

    /// The log, and a commit of it.
    var logPanel: NSPanel?
    var logView: GitLogView?
    var messageView: NSTextView?
    var filesView: CommitFilesView?
    /// The commit shown under the log, once git has said what it is.
    var shown: Git.Shown?
    /// How many commits the drawn log reads at a time.
    var logPage = 200
    /// Whether the log shown is one that is read a page at a time (the
    /// log of every branch), whether its last page has been read, and
    /// whether a page is being read now.
    var logPaged = false
    var logEnded = false
    var logReading = false

    /// A file's lines and who last changed them.
    var blamePanel: NSPanel?
    var blameView: BlameView? { (blamePanel?.contentView as? NSScrollView)?.documentView as? BlameView }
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
    var historyPanel: NSPanel?
    var historyPane: FunctionHistoryPane?

    /// The look for where a flow's path came in, while it is under
    /// way; what asks how it is getting on; and what the last one
    /// found.
    var originLook: FlowOriginLook?
    var originTimer: Timer?
    var origin: Flow.Origin?

    func closeAll() {
        blameTimer?.invalidate()
        blameTimer = nil
        originTimer?.invalidate()
        originTimer = nil
        try? originLook?.cancel()
        (originLook, origin) = (nil, nil)
        for panel in [diffPanel, logPanel, blamePanel, historyPanel] { panel?.close() }
        (diffPanel, logPanel, blamePanel, historyPanel, historyPane) = (nil, nil, nil, nil, nil)
        (logView, messageView, filesView, shown) = (nil, nil, nil, nil)
        diffGeneration = UUID()
        (diffPath, diffCommit, blameFile, blamePath, blameRevision) = (nil, nil, nil, nil, nil)
    }
}

extension EditorWindowController {
    /// Whether a command of these views is on: each needs a
    /// repository. Nil for any other command.
    func validateGitView(_ item: NSMenuItem) -> Bool? {
        if let archaeology = validateArchaeology(item) { return archaeology }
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
    func panel(_ title: String, size: NSSize, holding content: NSView) -> NSPanel {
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
        let conflicted = gitStatus?.entries.contains { $0.path == path && $0.conflicted } == true
        let view = diffView(titled: Self.diffTitle(path, conflicted: conflicted))
        view.sheet = DiffSheet(path: path, notStaged: nil, staged: nil)
        readChanges(selectingFirst: true)
    }

    /// What the diff view's window is called when it shows `path`.
    private static func diffTitle(_ path: String, conflicted: Bool) -> String {
        "\(conflicted ? "Conflicts in" : "Changes to") \((path as NSString).lastPathComponent)"
    }

    /// `sheet` with its lines colored as the language of its file, the
    /// way the editor colors them: each side of the changes is parsed
    /// as a text of its own, so a line is colored by the lines around
    /// it that the view shows, not by the whole file.
    private func colored(_ sheet: DiffSheet) -> DiffSheet {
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
        view.onAction = { [weak self] action, hunk, lines in self?.act(action, on: hunk, lines: lines) }
        view.onOpen = { [weak self] hunk in self?.open(hunk) }
        view.onLeave = { [weak self] in self?.backToEditor() }
        let panel = panel(title, size: NSSize(width: 760, height: 520), holding: scrolling(view))
        views.diffPanel = panel
        panel.makeKeyAndOrderFront(nil)
        panel.makeFirstResponder(view)
        return view
    }

    /// Asks git again how the file the diff view is on stands. In
    /// conflict, its places in conflict are shown, from its text.
    /// Otherwise git is asked for what is staged of it and what is
    /// not, and both are shown once both have come.
    private func readChanges(selectingFirst: Bool = false) {
        let views = gitViews
        guard let workspace, let path = views.diffPath, views.diffCommit == nil else { return }
        let generation = UUID()
        views.diffGeneration = generation
        let still = { [weak self] in self?.gitViews.diffGeneration == generation && self?.gitViews.diffPath == path && self?.gitViews.diffCommit == nil }
        askGit({ git, done in try git.status(of: workspace, then: done) }) { [weak self] (answer: Result<Git.Status, Git.Failure>) in
            guard let self, still(), let view = gitViews.diffView else { return }
            let conflicted = (try? answer.get())?.entries.contains { $0.path == path && $0.conflicted } == true
            gitViews.diffPanel?.title = Self.diffTitle(path, conflicted: conflicted)
            guard conflicted else {
                readDiffs(of: path, selectingFirst: selectingFirst || view.sheet.conflicts != nil)
                return
            }
            askGit({ git, done in try git.conflicts(of: path, in: workspace, then: done) }) { [weak self] answer in
                guard let self, still(), let view = gitViews.diffView else { return }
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
            guard answers == 2, let self, gitViews.diffGeneration == generation, let view = gitViews.diffView, gitViews.diffPath == path, gitViews.diffCommit == nil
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
        guard let workspace, let path = views.diffPath, views.diffCommit == nil, let sheet = views.diffView?.sheet else { return }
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
        guard let workspace, conflicts.regions.indices.contains(region), savedForGit(path, to: "settle") else { return }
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
            case let .success(diff): gitViews.diffView?.sheet = colored(DiffSheet(path: file.path, commit: short, diff: diff))
            case let .failure(why): say(why.said)
            }
        }
    }

    /// The repository has changed: what the views show is read again.
    func gitViewsHearChange() {
        readChanges()
        readBlameAgain()
    }

    // MARK: The log

    /// Shows the log of every branch, drawn as a graph, with the
    /// newest commit chosen.
    @objc public func showHistory(_: Any?) {
        guard let workspace else { return }
        let page = gitViews.logPage
        askGit({ git, done in try git.log(in: workspace, count: page, all: true, then: done) }) { [weak self] answer in
            switch answer {
            case let .failure(why): self?.say(why.said)
            case let .success(log) where log.commits.isEmpty: self?.say("There are no commits yet")
            case let .success(log):
                guard let self else { return }
                presentLog(log, graph: true, choosing: nil)
                // Before a commit is chosen: choosing the last of a
                // short page asks for the next.
                (gitViews.logPaged, gitViews.logEnded, gitViews.logReading) = (true, log.commits.count < gitViews.logPage, false)
                gitViews.logView?.choose(0)
            }
        }
    }

    /// Reads the next page of the drawn log, if there is one and none
    /// is being read, and puts it after what is shown: the graph's
    /// lines go on from where the page before left them.
    private func readMoreLog() {
        let views = gitViews
        guard let workspace, let view = views.logView, views.logPaged, !views.logEnded, !views.logReading else { return }
        let (have, page) = (view.log.commits.count, views.logPage)
        views.logReading = true
        let asked = askGit({ git, done in
            try git.log(in: workspace, count: page, skip: have, all: true, waiting: view.log.waiting, then: done)
        }) { [weak self] (answer: Result<Git.Log, Git.Failure>) in
            guard let views = self?.gitViews, views.logView === view, views.logPaged, view.log.commits.count == have else { return }
            views.logReading = false
            switch answer {
            case let .failure(why):
                // Not asked for again and again as the view scrolls.
                views.logEnded = true
                self?.say(why.said)
            case let .success(next):
                views.logEnded = next.commits.count < page
                var log = view.log
                log.append(next)
                view.log = log
            }
        }
        if !asked { views.logReading = false }
    }

    /// Puts `log` up in the log's window, drawn as a graph with
    /// `graph`, and chooses the commit `chosen`.
    func presentLog(_ log: Git.Log, graph: Bool, choosing chosen: String?) {
        let views = gitViews
        let view = views.logView ?? makeLogPanel()
        (views.logPaged, views.logEnded, views.logReading) = (false, true, false)
        view.showsGraph = graph
        view.selection = nil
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
        log.onNeedMore = { [weak self] in self?.readMoreLog() }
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
            views.blameTimer?.invalidate()
            (views.blamePanel, views.blameFile, views.blamePath, views.blameRevision, views.blameTimer) = (nil, nil, nil, nil, nil)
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
        guard views.blamePanel != nil, let file = views.blameFile, let info = try? document.info(), info.path == file,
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
        guard let workspace, views.blamePanel != nil, let file = views.blameFile, let path = views.blamePath,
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
        view.onLeave = { [weak self] in self?.backToEditor() }
        let panel = panel("Blame: \(name)", size: NSSize(width: 820, height: 560), holding: scrolling(view))
        views.blamePanel = panel
        views.blameFile = file
        panel.makeKeyAndOrderFront(nil)
        panel.makeFirstResponder(view)
        if let selection = view.selection {
            view.layoutSubtreeIfNeeded()
            view.reveal(selection)
        }
    }
}
