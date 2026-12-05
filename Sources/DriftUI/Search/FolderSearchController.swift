import AppKit
import DriftCore

/// A window's search of its folder: reads what the panel asks for, sets
/// the engine looking, takes what it finds into the list a little at a
/// time, and replaces across the folder after asking.
///
/// Every change to what is asked for calls the last search off and
/// starts another; the engine finds a gigabyte's worth in a tenth of a
/// second, so there is nothing to wait for before starting.
@MainActor
public final class FolderSearchController {
    public let panel: SearchPanelView
    /// The folder to search. Nil for a window with none.
    public var workspace: Workspace? {
        didSet {
            guard workspace !== oldValue else { return }
            stop()
            query = nil
            panel.list.results = SearchResults()
            panel.summaryLabel.stringValue = ""
            // What another folder's replace wrote is not this one's
            // to put back.
            lastUndo = nil
            panel.notice = .none
        }
    }

    /// What has been looked for before, here and in other windows.
    public var histories = SearchHistories()

    /// What to hand the engine to put back what the last Replace All
    /// wrote. Nil with nothing to put back.
    public private(set) var lastUndo: UInt64?
    /// Whether there is a replace across the folder to put back.
    public var canUndoReplace: Bool { workspace != nil && lastUndo != nil }

    /// Who is looking: the scope what the list's results are for is
    /// picked out for. A window gives its search its own.
    public var scope: UInt64 = 0

    /// The search that is running, or has run.
    private var search: FolderSearch?
    private var timer: Timer?
    /// Waits for the folder's files to be gathered (`startWhenGathered`).
    private var gathering: Timer?
    /// What the list's results are for. Nil with nothing looked for.
    public private(set) var query: SearchQuery?
    /// How often the search is asked for what is new, in seconds.
    private static let pollEvery = 0.03

    /// Show a match in the editor; with true, put the keyboard there.
    var onShow: ((String, SearchHit, Bool) -> Void)?
    /// Give the editor the keyboard.
    var onLeave: (() -> Void)?
    /// What is picked out in every document's text changed.
    var onHighlightChange: (() -> Void)?
    /// A replace across the folder has been written.
    var onReplaced: ((ReplaceOutcome) -> Void)?
    /// A replace across the folder has been put back: the documents
    /// that were read again from their files.
    var onUndone: (([DocumentID]) -> Void)?

    /// Asks whether to go ahead with a replace across the folder. An
    /// alert, unless a test answers for it.
    public var confirm: (SearchResults.Question) -> Bool = { question in
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = question.message
        alert.informativeText = question.detail
        alert.addButton(withTitle: "Replace")
        alert.addButton(withTitle: "Cancel")
        return alert.runModal() == .alertFirstButtonReturn
    }

    /// Says what a replace left undone, or why it could not be done:
    /// one line, and the rest. An alert, unless a test listens instead.
    public var report: (String, String) -> Void = { message, detail in
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = message
        alert.informativeText = detail
        alert.runModal()
    }

    /// What has been found.
    public var results: SearchResults { panel.list.results }

    public init(theme: EditorTheme) {
        panel = SearchPanelView(theme: theme)
        panel.onChange = { [weak self] in self?.start() }
        panel.onReplaceAll = { [weak self] in self?.replaceAll() }
        panel.onSearchAgain = { [weak self] in self?.start() }
        panel.onUndo = { [weak self] in self?.undoReplace() }
        panel.onHistory = { [weak self] older in self?.stepHistory(older: older) ?? false }
        panel.onCommit = { [weak self] in self?.remember() }
        panel.list.onLeftOutChange = { [weak self] in
            guard let self else { return }
            panel.summaryLabel.stringValue = results.summary
        }
        panel.onLeave = { [weak self] in self?.onLeave?() }
        panel.list.onLeave = { [weak self] in self?.onLeave?() }
        panel.list.onPreview = { [weak self] path, hit in self?.onShow?(path, hit, false) }
        panel.list.onOpen = { [weak self] path, hit in
            self?.remember()
            self?.onShow?(path, hit, true)
        }
    }

    /// Takes in that what the field holds was looked for in earnest:
    /// its results were gone into, or replaced.
    func remember() {
        histories.searchedFolder(panel.field.stringValue)
    }

    /// The up arrow in the search field, or with false the down arrow:
    /// puts what was looked for before, or after, in the field and
    /// looks for it. False with nothing to put there.
    private func stepHistory(older: Bool) -> Bool {
        let shown = panel.field.stringValue
        guard let text = older ? histories.search.older(than: shown) : histories.search.newer(than: shown) else {
            return false
        }
        panel.field.stringValue = text
        start()
        return true
    }

    // MARK: Kept with the session

    /// What the panel asks for, as a session keeps it. Nil with
    /// nothing to look for.
    public var saved: Session.Search? {
        let pattern = panel.field.stringValue
        guard !pattern.isEmpty else { return nil }
        let (replacement, files) = (panel.replaceField.stringValue, panel.filesField.stringValue)
        return Session.Search(
            pattern: pattern, regex: panel.regexButton.isOn, caseSensitive: panel.caseButton.isOn,
            wholeWord: panel.wordButton.isOn, replacement: replacement.isEmpty ? nil : replacement,
            files: files.isEmpty ? nil : files
        )
    }

    /// Puts in the panel what a saved session says it asked for. The
    /// looking is the caller's to start, when the panel is showing.
    public func restore(_ saved: Session.Search) {
        panel.field.stringValue = saved.pattern
        panel.replaceField.stringValue = saved.replacement ?? ""
        panel.filesField.stringValue = saved.files ?? ""
        panel.regexButton.isOn = saved.regex
        panel.caseButton.isOn = saved.caseSensitive
        panel.wordButton.isOn = saved.wholeWord
    }

    /// Looks for what the panel asks for, and again once the folder's
    /// files have all been gathered if they have not been yet: a
    /// search looks through the files gathered so far, and a window
    /// that has just come back with its session is still gathering.
    /// It stops waiting if what is asked for changes meanwhile.
    public func startWhenGathered() {
        start()
        awaitGathered(asking: wanted(), tries: 150)
    }

    private func awaitGathered(asking asked: SearchQuery?, tries: Int) {
        gathering?.invalidate()
        gathering = nil
        guard let workspace, let asked, (try? workspace.status())?.indexing == true, tries > 0 else { return }
        let timer = Timer(timeInterval: 0.2, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.wanted() == asked else { return }
                if (try? self.workspace?.status())?.indexing == true {
                    self.awaitGathered(asking: asked, tries: tries - 1)
                } else {
                    self.start()
                }
            }
        }
        RunLoop.main.add(timer, forMode: .common)
        gathering = timer
    }

    /// Whether `one` and `other` look for the same thing in the same
    /// files, whatever each would put in its place.
    private static func sameSearch(_ one: SearchQuery?, _ other: SearchQuery) -> Bool {
        guard var one else { return false }
        one.replacement = other.replacement
        return one == other
    }

    /// What the panel asks for. Nil with nothing to look for.
    private func wanted() -> SearchQuery? {
        let pattern = panel.field.stringValue
        guard !pattern.isEmpty else { return nil }
        let globs = SearchQuery.globs(panel.filesField.stringValue)
        let replacement = panel.replaceField.stringValue
        return SearchQuery(
            pattern: pattern, regex: panel.regexButton.isOn, caseSensitive: panel.caseButton.isOn,
            wholeWord: panel.wordButton.isOn, include: globs.include, exclude: globs.exclude,
            // With one, each result shows what it would become.
            replacement: replacement.isEmpty ? nil : replacement
        )
    }

    /// The part of `query` that says what to pick out in the text.
    private static func highlight(_ query: SearchQuery) -> SearchQuery {
        SearchQuery(pattern: query.pattern, regex: query.regex, caseSensitive: query.caseSensitive, wholeWord: query.wholeWord)
    }

    /// What the list's results are for, as text to pick out: without
    /// where it was looked for or what it would become.
    public var highlighted: SearchQuery? { query.map(Self.highlight) }

    /// Picks out in every document what the list's results are for, or
    /// nothing if there are none, for `scope`.
    public func highlight() {
        guard let workspace else { return }
        if let query {
            try? workspace.session.setHighlight(Self.highlight(query), slot: 0, scope: scope)
        } else {
            try? workspace.session.clearHighlight(slot: 0, scope: scope)
        }
    }

    /// Looks for what the panel now asks for, from the start.
    public func start() {
        stop()
        // Asked again for the same thing (what it would become is all
        // that changed, or the files may have): what was left out of a
        // replace still is.
        let wanted = wanted()
        let leftOut = wanted.map { Self.sameSearch(query, $0) } == true ? results.leftOut : []
        var fresh = SearchResults()
        fresh.leaveOut(leftOut)
        panel.list.results = fresh
        panel.summaryLabel.toolTip = nil
        panel.notice = .none
        guard let workspace, let wanted else {
            query = nil
            panel.summaryLabel.stringValue = ""
            highlight()
            onHighlightChange?()
            return
        }
        do {
            search = try workspace.search(wanted)
            query = wanted
            panel.summaryLabel.stringValue = "Looking..."
        } catch {
            query = nil
            if case let .command(code: "bad_pattern", message) = error {
                panel.summaryLabel.stringValue = "Bad pattern"
                panel.summaryLabel.toolTip = message
            } else {
                panel.summaryLabel.stringValue = "The folder could not be searched"
                DriftLog.problem("search could not start", detail: "\(error)", category: "search")
            }
        }
        highlight()
        onHighlightChange?()
        // Most of a search is there at once.
        poll()
        if search != nil, !results.isDone {
            let timer = Timer(timeInterval: Self.pollEvery, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.poll() }
            }
            RunLoop.main.add(timer, forMode: .common)
            self.timer = timer
        }
    }

    /// Takes in what the search has found since it was last asked.
    private func poll() {
        guard let search else { return }
        guard let progress = try? search.poll(after: results.received) else {
            stop()
            return
        }
        panel.list.results.add(progress)
        panel.summaryLabel.stringValue = results.summary
        if progress.done {
            timer?.invalidate()
            timer = nil
        }
    }

    /// Asks whether the files searched are still as they were, and
    /// says so if any is not: when the window comes to the front, and
    /// after a save. The rows of a listed file that has changed are
    /// drawn fainter; a file that had no match and has changed may
    /// have one now, and has no row to show it.
    public func checkStale() {
        guard let search, results.isDone, !results.rows.isEmpty, let stale = try? search.staleness() else { return }
        let elsewhere = stale.unmatchedChanged?.isEmpty == false
        guard panel.list.results.markStale(stale.files, elsewhere: elsewhere) else { return }
        panel.notice = results.isStale ? .stale : .none
    }

    /// Does not return until the search is over and all of what it
    /// found is in the list. For Replace All, which says how much it
    /// would change, and for tests.
    public func finish() {
        guard let search, !results.isDone else { return }
        try? search.wait()
        poll()
    }

    /// Says that `server` is being asked, in place of a list.
    public func showAsking(_ server: String) {
        stop()
        query = nil
        panel.list.results = SearchResults()
        panel.summaryLabel.toolTip = nil
        panel.summaryLabel.stringValue = "Asking \(server)..."
    }

    /// Lists `places`, which are where `server` says `name` is used, in
    /// place of a search. What is picked out in the text is the name,
    /// as a search for it would pick it out; typing in the panel is a
    /// search again.
    public func show(places: [LanguageServers.Location], of name: String, by server: String) {
        stop()
        let listed = SearchResults(places: places, under: workspace?.root)
        panel.list.results = listed
        query = SearchQuery(pattern: name, caseSensitive: true, wholeWord: true)
        let references = "\(listed.matchCount) reference\(listed.matchCount == 1 ? "" : "s")"
        let files = "\(listed.matchedFileCount) file\(listed.matchedFileCount == 1 ? "" : "s")"
        panel.summaryLabel.toolTip = nil
        panel.summaryLabel.stringValue = "\(references) in \(files), by \(server)"
        highlight()
        onHighlightChange?()
    }

    /// Calls the search off. What is in the list stays.
    public func stop() {
        timer?.invalidate()
        timer = nil
        if let search, !results.isDone { try? search.cancel() }
        search = nil
    }

    /// Replaces every match with what the replace field holds: says how
    /// much would change, asks, writes the files, and says what
    /// happened.
    public func replaceAll() {
        guard let workspace, var wanted = wanted() else { return }
        wanted.replacement = panel.replaceField.stringValue
        // All of it, before asking: the question says how much.
        if query != wanted { start() }
        finish()
        // Nothing found, or all of it left out: nothing to do.
        guard results.matchCount > 0, results.replaceCount > 0 else { return }
        remember()
        let question = results.replaceQuestion(pattern: wanted.pattern, replacement: wanted.replacement ?? "")
        guard confirm(question) else { return }
        do {
            let outcome = try workspace.replace(wanted, leaving: results.leaving)
            stop()
            // What was listed is no longer there to find.
            panel.list.results = SearchResults()
            query = nil
            highlight()
            onHighlightChange?()
            panel.summaryLabel.stringValue = outcome.summary
            // What it wrote can be put back, from here or the menu.
            if let undo = outcome.undo { lastUndo = undo }
            panel.notice = outcome.undo == nil ? .none : .undo
            onReplaced?(outcome)
            if let problems = outcome.problems { report(outcome.summary, problems) }
        } catch {
            var why = "\(error)"
            if case let .command(_, message) = error { why = message }
            report("drift could not replace across the folder.", why)
        }
    }

    /// Undo Replace in Files: puts back the files the last Replace All
    /// wrote, as they were before it, and says what happened. A file
    /// that has changed since, or is open with unsaved changes, is
    /// left alone and named.
    public func undoReplace() {
        guard let workspace, let undo = lastUndo else { return }
        // Once, however it goes: the engine has let go of it.
        lastUndo = nil
        panel.notice = .none
        do {
            let outcome = try workspace.undoReplace(undo)
            // What is listed, if anything, was found after the replace.
            if !results.rows.isEmpty { start() }
            panel.summaryLabel.stringValue = outcome.summary
            onUndone?(outcome.reloaded)
            if let problems = outcome.problems { report(outcome.summary, problems) }
        } catch {
            var why = "\(error)"
            if case let .command(_, message) = error { why = message }
            report("drift could not undo the replace across the folder.", why)
        }
    }
}
