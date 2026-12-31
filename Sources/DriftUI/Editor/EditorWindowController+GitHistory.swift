import AppKit
import DriftCore

enum GitHistoryScope: Equatable {
    case all, branch, file(String), commit(String), reflog

    var path: String? {
        if case let .file(path) = self { return path }
        return nil
    }
}

/// Back links retain only a location, never a stack of loaded logs.
struct GitHistoryLocation {
    let scope: GitHistoryScope
    let id: String
    let path: String?
    let filter: String
}

/// A session belongs to a single repository and log request. Replacing
/// it invalidates every old page and preview callback, including failures.
@MainActor
final class GitHistorySession {
    let scope: GitHistoryScope
    let browser: GitHistoryBrowser
    var reading = false
    var ended = false
    var stale = false
    var reusable: Bool {
        !stale && !reading && !loadingCommit && !loadingDiff && browser.log.log.commits.count <= 5000
    }
    var shown: Git.Shown?
    var selectedFile: Git.ChangedFile?
    var loadingCommit = false
    var loadingDiff = false
    var pendingFocus = false
    var preferredCommit: String?
    var preferredFile: String?

    // Only immutable commit data. Large reviews still display but bypass
    // the cache so a few generated files can't take over the window.
    private var details: [Git.Shown] = []
    private var patches: [(id: String, sheet: DiffSheet)] = []

    init(scope: GitHistoryScope, theme: EditorTheme) {
        self.scope = scope
        browser = GitHistoryBrowser(theme: theme)
    }

    func cached(_ id: String) -> Git.Shown? { details.last { $0.commit.id == id } }

    func remember(_ value: Git.Shown) {
        guard value.files.count < 500, value.message.utf8.count < 64_000 else { return }
        if details.count == 32 { details.removeFirst() }
        details.append(value)
    }

    func cached(_ id: String, _ file: Git.ChangedFile) -> DiffSheet? {
        patches.last { $0.id == id && $0.sheet.path == file.path }?.sheet
    }

    func remember(_ id: String, _ sheet: DiffSheet) {
        guard sheet.rows.count < 1500, sheet.rows.reduce(0, { $0 + $1.text.utf8.count }) < 100_000 else { return }
        if patches.count == 12 { patches.removeFirst() }
        patches.append((id, sheet))
    }

    func updateCount() {
        let log = browser.log
        let suffix = ended ? "" : "+"
        let count = log.log.commits.count
        let unit = scope == .reflog ? "entry" : "commit"
        let plural = scope == .reflog ? "entries" : "commits"
        browser.count.stringValue = reading ? (count == 0 ? "Loading history…" : "Loading older commits…")
            : log.timeline.filtered ? "\(log.rowCount) of \(count) loaded"
            : "\(count)\(suffix) \(count == 1 && ended ? unit : plural)"
        browser.earlier.isEnabled = !reading && !ended
        browser.needsLayout = true
    }
}

extension EditorWindowController {
    @objc public func showHistory(_: Any?) { browseHistory(.all) }

    func browseHistory(_ scope: GitHistoryScope, reload: Bool = false) {
        guard let workspace else { return }
        let views = gitViews
        views.navigation = UUID()
        let surface = gitSurface()
        let current = views.history
        let previous = current?.scope == scope ? current : views.recent.first { $0.scope == scope }
        views.recent.removeAll { $0.scope == scope }
        if let current, current.scope != scope, current.reusable {
            views.recent = [current] + views.recent.prefix(1)
        }
        let session: GitHistorySession
        let reuse = previous?.stale == false && !reload
        if reuse, let previous {
            session = previous
        } else {
            session = GitHistorySession(scope: scope, theme: theme)
            if let previous {
                session.preferredCommit = previous.browser.log.selectedCommit?.id
                session.preferredFile = previous.selectedFile?.path
                session.browser.search.stringValue = previous.browser.search.stringValue
            }
            wireHistory(session.browser)
        }
        views.history = session
        let browser = session.browser
        let repository = ((gitStatus?.root ?? workspace.root) as NSString).lastPathComponent
        var title = "History  /  \(repository)"
        let file = scope.path ?? pathInRepository()
        surface.scope.setEnabled(file != nil, forSegment: 2)
        surface.scope.setToolTip(gitStatus?.head.branch ?? "Current checkout", forSegment: 1)
        surface.scope.setToolTip(file, forSegment: 2)
        switch scope {
        case .all: surface.scope.selectedSegment = 0
        case .branch:
            title = "Log  /  \(gitStatus?.head.branch ?? "HEAD")"
            surface.scope.selectedSegment = 1
        case let .file(path):
            title = "History  /  \(path)"
            surface.scope.selectedSegment = 2
        case .reflog:
            title = "Reflog  /  \(repository)"
            surface.scope.selectedSegment = -1
            browser.search.placeholderString = "Filter checkout history"
        case let .commit(id):
            title = "Commit  /  \(id.prefix(9))"
            surface.scope.selectedSegment = -1
        }
        // A refresh can arrive while someone is writing in a sidebar.
        let takeFocus = !reload || (window?.firstResponder as? NSView)?.isDescendant(of: surface) == true
        surface.show(.history, title: title, body: browser, focus: browser.expanded ? browser.diff : browser.log,
                     takeFocus: takeFocus)
        if takeFocus && !browser.expanded { browser.focusLog() }
        guard !reuse else { return }
        browser.selectCommit(nil, note: "Loading history…")
        if case let .commit(id) = scope {
            session.reading = true
            session.ended = true
            session.updateCount()
            let asked = askGit({ git, done in try git.show(id, in: workspace, then: done) }) { [weak self, weak session] answer in
                guard let self, let session, gitViews.history === session else { return }
                session.reading = false
                switch answer {
                case let .failure(why): historyError(why.said, session)
                case let .success(shown):
                    browser.log.log = Git.Log(commits: [shown.commit], graph: [])
                    browser.log.showsGraph = false
                    browser.selectCommit(shown.commit)
                    session.remember(shown)
                    display(shown, in: session)
                    session.updateCount()
                }
            }
            if !asked { historyError("Could not load the commit", session) }
        } else {
            browser.log.showsGraph = scope.path == nil && scope != .reflog
            readMoreLog()
        }
    }

    func refreshHistory() {
        gitViews.recent.removeAll()
        guard let scope = gitViews.history?.scope else { return }
        browseHistory(scope, reload: true)
    }

    func historyHeadChanged() {
        gitViews.recent.removeAll()
        guard let session = gitViews.history else { return }
        if case .commit = session.scope { return }
        session.stale = true
        guard gitViews.surface?.page == .history else { return }
        let selection = session.browser.search.currentEditor()?.selectedRange
        refreshHistory()
        // Updating the branch while someone types must keep their insertion point.
        if let selection, let field = gitViews.history?.browser.search {
            window?.makeFirstResponder(field)
            field.currentEditor()?.selectedRange = selection
        }
    }

    private func wireHistory(_ browser: GitHistoryBrowser) {
        let log = browser.log
        browser.onMore = { [weak self] in self?.readMoreLog() }
        browser.onFilter = { [weak self] query in self?.filterHistory(query) }
        browser.onParent = { [weak self] id in
            self?.rememberCommit()
            self?.showCommit(id)
        }
        browser.onFileHistory = { [weak self] in
            guard let self, let path = gitViews.history?.selectedFile?.path, gitViews.history?.scope.path != path else { return }
            rememberCommit()
            browseHistory(.file(path))
        }
        browser.onOpenFile = { [weak self, weak browser] in
            self?.open(browser?.diff.sheet.selected, in: browser?.diff)
        }
        log.onSelect = { [weak self] commit in self?.chooseCommit(commit) }
        log.onNeedMore = { [weak self] in self?.readMoreLog() }
        log.onOpen = { [weak self] in
            guard let self, let session = gitViews.history, session.browser.log.selectedCommit != nil else { return }
            if session.shown == nil { session.pendingFocus = true }
            else { session.browser.focusFiles() }
        }
        log.onLeave = { [weak self] in self?.gitViews.surface?.goBack() }
        log.onExpand = { [weak browser] in browser?.setExpanded(true) }
        browser.files.onExpand = log.onExpand
        browser.files.onLeave = { [weak browser] in browser?.focusLog() }
        browser.files.onSelect = { [weak self] in self?.chooseFile($0) }
        browser.files.onOpen = { [weak self, weak browser] file in
            self?.chooseFile(file)
            if let browser, !browser.diff.isHiddenOrHasHiddenAncestor { browser.window?.makeFirstResponder(browser.diff) }
        }
        browser.diff.onLeave = { [weak browser] in
            guard let browser else { return }
            if browser.expanded { browser.setExpanded(false) }
            else { browser.window?.makeFirstResponder(browser.files) }
        }
        browser.diff.onOpen = { [weak self, weak browser] hunk in self?.open(hunk, in: browser?.diff) }
    }

    private func historyError(_ text: String, _ session: GitHistorySession) {
        session.reading = false
        session.ended = true
        session.stale = true
        session.updateCount()
        session.browser.count.stringValue = "Refresh to retry"
        session.browser.count.toolTip = text
        if session.browser.log.rowCount == 0 { session.browser.selectCommit(nil, note: text) }
        if gitViews.surface?.page == .history { say(text) }
    }

    private func readMoreLog() {
        guard let workspace, let session = gitViews.history, !session.ended, !session.reading else { return }
        let log = session.browser.log
        let page = gitViews.logPage, offset = log.log.commits.count
        session.reading = true
        session.updateCount()
        let asked = askGit({ git, done in
            if session.scope == .reflog {
                return try git.reflog(in: workspace, count: page) { done($0.map(GitTimeline.reflog)) }
            }
            return try git.log(in: workspace, count: page, skip: offset, all: session.scope == .all,
                        path: session.scope.path, waiting: log.log.waiting, then: done)
        }) { [weak self, weak session] (answer: Result<Git.Log, Git.Failure>) in
            guard let self, let session, gitViews.history === session else { return }
            session.reading = false
            switch answer {
            case let .failure(why): historyError(why.said, session)
            case let .success(next):
                session.ended = session.scope == .reflog || next.commits.count < page
                log.append(next)
                if offset == 0 || log.selection == nil {
                    filterHistory(session.browser.search.stringValue)
                }
                session.updateCount()
            }
        }
        if !asked { historyError("Could not read history", session) }
    }

    func filterHistory(_ query: String) {
        guard let session = gitViews.history else { return }
        let browser = session.browser
        let log = browser.log
        if browser.search.stringValue != query { browser.search.stringValue = query }
        log.filter(query)
        if let id = session.preferredCommit {
            if let index = log.timeline.position(of: id) {
                log.selection = index
                log.reveal(index)
            } else {
                session.preferredFile = nil
            }
        }
        session.preferredCommit = nil
        session.updateCount()
        if let commit = log.selectedCommit {
            chooseCommit(commit)
        } else {
            session.shown = nil
            session.selectedFile = nil
            session.pendingFocus = false
            if log.timeline.filtered {
                browser.selectCommit(nil, note: session.ended ? "No matching commits" : "No matches in loaded commits. Load older commits to search further.")
            } else if !session.reading {
                let note = session.scope == .reflog ? "The checkout has not been anywhere yet"
                    : session.scope.path == nil ? "There are no commits yet" : "No commits have changed this file"
                browser.selectCommit(nil, note: note)
                if gitViews.surface?.page == .history { say(note) }
            }
        }
    }

    private func rememberCommit() {
        guard let session = gitViews.history, let commit = session.browser.log.selectedCommit else { return }
        let location = GitHistoryLocation(scope: session.scope, id: commit.id, path: session.selectedFile?.path,
                                          filter: session.browser.search.stringValue)
        gitViews.visits.append(location)
        gitViews.surface?.hasReturn = true
    }

    func returnToCommit() {
        guard let place = gitViews.visits.popLast() else { return }
        gitViews.surface?.hasReturn = !gitViews.visits.isEmpty
        browseHistory(place.scope)
        guard let session = gitViews.history else { return }
        let browser = session.browser
        browser.setExpanded(false)
        browser.focusLog()
        browser.search.stringValue = place.filter
        session.preferredCommit = place.id
        session.preferredFile = place.path
        if !session.reading {
            filterHistory(place.filter)
            if session.shown?.commit.id == place.id,
               let index = browser.files.files.firstIndex(where: { $0.path == place.path }) {
                browser.files.choose(index)
                session.preferredFile = nil
            }
        }
    }

    /// Follow a blame line, function revision, parent, or reflog entry.
    func showCommit(_ id: String) {
        if let session = gitViews.history, !session.stale,
           session.browser.log.log.commits.contains(where: { $0.id == id }) {
            browseHistory(session.scope)
            let browser = session.browser
            browser.setExpanded(false)
            if browser.log.timeline.position(of: id) == nil {
                browser.search.stringValue = ""
                browser.log.filter("")
                session.updateCount()
            }
            if let index = browser.log.timeline.position(of: id) { browser.log.choose(index) }
            browser.focusLog()
        } else {
            browseHistory(.commit(id))
        }
    }

    /// Keep at most one detail request in flight. On completion read the
    /// current selection, skipping every intermediate arrow-key repeat.
    private func chooseCommit(_ commit: Git.Commit) {
        guard let workspace, let session = gitViews.history, session.shown?.commit.id != commit.id else { return }
        let browser = session.browser
        session.shown = nil
        session.selectedFile = nil
        browser.selectCommit(commit, note: "Loading changed files…")
        if let shown = session.cached(commit.id) { display(shown, in: session); return }
        guard !session.loadingCommit else { return }
        session.loadingCommit = true
        let asked = askGit({ git, done in try git.show(commit.id, in: workspace, then: done) }) { [weak self, weak session] answer in
            guard let self, let session, gitViews.history === session else { return }
            session.loadingCommit = false
            if case let .success(shown) = answer { session.remember(shown) }
            guard let selected = browser.log.selectedCommit else { return }
            guard selected.id == commit.id else { chooseCommit(selected); return }
            switch answer {
            case let .failure(why): browser.showPatch(nil, note: why.said)
            case let .success(shown): display(shown, in: session)
            }
        }
        if !asked { session.loadingCommit = false; browser.showPatch(nil, note: "Could not load this commit") }
    }

    private func display(_ shown: Git.Shown, in session: GitHistorySession) {
        session.shown = shown
        let browser = session.browser
        browser.showMetadata(shown.commit)
        browser.showMessage(shown.message)
        browser.files.files = shown.files
        let total = shown.files.count
        browser.fileCount.stringValue = "\(total) changed \(total == 1 ? "file" : "files")"
        if shown.commit.parents.count > 1 { browser.fileCount.stringValue += "  ·  Compared with first parent" }
        let path = session.preferredFile ?? session.scope.path
        session.preferredFile = nil
        let focus = session.pendingFocus && window?.firstResponder === browser.log
        session.pendingFocus = false
        guard !shown.files.isEmpty else { browser.showPatch(nil, note: "No file changes in this commit"); return }
        let index = shown.files.firstIndex { $0.path == path } ?? 0
        browser.files.choose(index)
        if focus { browser.focusFiles() }
    }

    private func chooseFile(_ file: Git.ChangedFile) {
        guard let session = gitViews.history, session.shown != nil, session.selectedFile != file else { return }
        session.selectedFile = file
        let browser = session.browser
        browser.fileHistory.isEnabled = session.scope.path != file.path
        browser.path.stringValue = file.path
        browser.path.toolTip = file.from.map { "\($0) → \(file.path)" } ?? file.path
        loadPatch(session)
    }

    private func loadPatch(_ session: GitHistorySession) {
        guard let workspace, let id = session.shown?.commit.id, let file = session.selectedFile else { return }
        let browser = session.browser
        if let hit = session.cached(id, file) { browser.showPatch(hit); return }
        browser.showPatch(nil, note: "Loading diff…")
        guard !session.loadingDiff else { return }
        session.loadingDiff = true
        let asked = askGit({ git, done in
            try git.diff(of: file.path, madeBy: id, from: file.from, in: workspace, then: done)
        }) { [weak self, weak session] answer in
            guard let self, let session, gitViews.history === session else { return }
            session.loadingDiff = false
            guard session.shown?.commit.id == id, session.selectedFile == file else { loadPatch(session); return }
            switch answer {
            case let .failure(why):
                session.selectedFile = nil
                browser.showPatch(nil, note: why.said)
            case let .success(diff):
                let sheet = colored(DiffSheet(path: file.path, commit: String(id.prefix(7)), diff: diff))
                session.remember(id, sheet)
                browser.showPatch(sheet)
            }
        }
        if !asked { session.loadingDiff = false; session.selectedFile = nil; browser.showPatch(nil, note: "Could not load the diff") }
    }
}
