import AppKit
import DriftCore

// Architecture rules in a window: what the folder requires of its paths
// (`[[require]]` in `.drift/flow.toml`) is checked off to one side as
// the text is typed, a moment after the typing stops, and when a file
// is saved or the folder changes. What breaks a rule is underlined at
// the path's sink by the engine and is a problem like any other (F8,
// Show Problems); here it is checked, said when it is new, and listed.
//
// Nothing here waits on a check. A folder that requires nothing is not
// checked as it is typed in.

extension EditorWindowController {
    // MARK: Checking again as things change

    /// The text, a file, or the folder changed: the rules are checked
    /// again a moment after the last change, if the folder requires
    /// anything. `now` in the past checks as soon as nothing is under
    /// way: for a folder just opened.
    func architectureMayHaveChanged(at now: Date = Date()) {
        guard let workspace else { return }
        let requires = ArchRules.requires(in: workspace.flowRules())
        // What a folder that requires nothing had marked goes with
        // one last check, which reads nothing.
        guard requires || archFound.map({ !$0.broken.isEmpty }) == true else { return }
        archRefresh.changed(at: now)
        scheduleArchitectureCheck()
    }

    /// The text of `document` may have changed: if it has since it was
    /// last noted, and it is a file of the folder, the rules are
    /// checked again soon.
    func architectureNotes(_ document: EditorDocument) {
        guard let workspace, let info = try? document.info(), let path = info.path,
              workspace.relativePath(of: path) != nil,
              archSeenRevision[document.id] != info.revision
        else { return }
        archSeenRevision[document.id] = info.revision
        architectureMayHaveChanged()
    }

    /// Sees that a check is started when one is due. While a check is
    /// under way nothing is set: the end of it sets it.
    private func scheduleArchitectureCheck() {
        archRefreshTimer?.invalidate()
        archRefreshTimer = nil
        guard let due = archRefresh.due, archTimer == nil else { return }
        let wait = max(due.timeIntervalSinceNow, 0) + 0.01
        archRefreshTimer = Timer.scheduledTimer(withTimeInterval: wait, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.checkArchitectureIfDue() }
        }
    }

    /// Checks if a change is waiting and it is time.
    func checkArchitectureIfDue(at now: Date = Date()) {
        if archRefresh.take(at: now, looking: archTimer != nil) {
            startArchitectureCheck()
        } else {
            scheduleArchitectureCheck()
        }
    }

    // MARK: Checking

    /// Starts a check of the folder in front's rules, calling off any
    /// that was under way. Whether it could be.
    @discardableResult
    private func startArchitectureCheck() -> Bool {
        guard let workspace else { return false }
        archRefresh.forget()
        archRefreshTimer?.invalidate()
        archRefreshTimer = nil
        do {
            archCheck = try workspace.checkArchitecture()
        } catch {
            say("The assertions could not be checked: \(error)")
            return false
        }
        if archFolder !== workspace { archFound = nil }
        archFolder = workspace
        pollArchitecture()
        return true
    }

    /// Asks how the check is getting on; once it is done, the engine
    /// has marked what it found, which is drawn and, if new, said.
    func pollArchitecture() {
        guard let archCheck, let progress = try? archCheck.poll() else {
            archTimer?.invalidate()
            archTimer = nil
            return
        }
        guard progress.done else {
            let started = !archChecking
            archChecking = true
            archProgress = progress
            if started {
                for console in flowConsoles where console.workspace === archFolder { console.checkingChanged() }
            } else {
                for console in flowConsoles where console.workspace === archFolder { console.checkingMoved() }
            }
            if archTimer == nil {
                archTimer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
                    MainActor.assumeIsolated { self?.pollArchitecture() }
                }
            }
            return
        }
        archTimer?.invalidate()
        archTimer = nil
        archChecking = false
        archProgress = nil
        guard !progress.cancelled else {
            for console in flowConsoles where console.workspace === archFolder { console.checkingChanged() }
            return
        }
        let before = archFound
        archFound = progress
        redrawEditors()
        refresh()
        onArchitectureChecked?()
        updateFlowConsoles()
        if archListWhenDone {
            archListWhenDone = false
            listBrokenRules(progress)
        } else if let first = ArchRules.newlyBroken(progress, before: before).first {
            say(first.said)
        } else if ArchRules.blocks(before), !ArchRules.blocks(progress) {
            // An accepted break, or one drift is not sure of, is not news.
            say("No assertion is broken now")
        } else if progress.problems != (before?.problems ?? []), let problem = progress.problems.first {
            say(problem)
        }
        // What changed while it checked is checked now it is over.
        scheduleArchitectureCheck()
    }

    /// Does not return until the check under way is over, and what it
    /// found is taken in. For tests.
    func finishCheckingArchitecture() throws {
        try archCheck?.wait()
        pollArchitecture()
    }

    /// Lets go of the check and of what was found.
    func forgetArchitecture() {
        archTimer?.invalidate()
        archTimer = nil
        archRefreshTimer?.invalidate()
        archRefreshTimer = nil
        try? archCheck?.cancel()
        archCheck = nil
        archFolder = nil
        archFound = nil
        archRefresh.forget()
        archSeenRevision = [:]
        archListWhenDone = false
        onArchitectureChecked?()
    }

    // MARK: For the Settings window

    /// What the last check of the folder at `root` found, if it is the
    /// folder this window checks: the one in front.
    public func architectureFound(in root: String) -> ArchRules.Progress? {
        archFolder?.root == root ? archFound : nil
    }

    /// What is looked for in the folder at `root`, if this window is
    /// on it: for what a requirement can be from, to, and through.
    public func flowCatalog(of root: String) -> Flow.Catalog? {
        folders.first { $0.root == root }.flatMap { try? $0.flowCatalog() }
    }

    /// The rules of the folder at `root` were written: if it is the
    /// folder in front, they are checked now, without waiting to be
    /// told the folder changed.
    public func architectureRulesChanged(in root: String) {
        guard workspace?.root == root else { return }
        architectureMayHaveChanged(at: .distantPast)
        // Rules that require nothing any more leave nothing to check,
        // and nothing found.
        if !ArchRules.requires(in: workspace?.flowRules() ?? ""), archFound?.broken.isEmpty ?? true, archFound != nil {
            try? archCheck?.cancel()
            archCheck = nil
            archFound = nil
            onArchitectureChecked?()
        }
    }

    // MARK: Commands

    /// What List Broken Rules lists: each path that breaks a rule, at
    /// its sink. Choosing one goes there.
    func brokenRuleItems(_ progress: ArchRules.Progress) -> [PaletteItem] {
        guard let folder = archFolder else { return [] }
        return ArchRules.rows(of: progress).map { row in
            PaletteItem(title: row.title, detail: row.detail) { [weak self] in
                self?.jump(toPath: folder.path(of: row.file), at: row.at)
            }
        }
    }

    private func listBrokenRules(_ progress: ArchRules.Progress) {
        let empty = progress.requirements.isEmpty
            ? (progress.problems.first ?? "This folder has no assertions: [[require]] in .drift/flow.toml")
            : "No assertion is broken now"
        showList(brokenRuleItems(progress), placeholder: "Assertions broken: Return goes there", emptyMessage: empty)
    }

    /// Checks the folder's architecture rules now, and lists what
    /// breaks them.
    @objc public func checkArchitectureRules(_: Any?) {
        guard workspace != nil else { return }
        archListWhenDone = true
        if !startArchitectureCheck() { archListWhenDone = false }
    }

    /// Marks calls of the name at the caret as being for something,
    /// asked in a word ("auth"), for the folder's rules to require.
    @objc public func markAsArchitectureCheck(_: Any?) {
        guard let workspace else { return }
        guard let name = (try? editorDocument.wordAtCaret()) ?? nil else {
            say("No name at the caret")
            return
        }
        let model = PaletteModel { [weak self] typed in
            let kind = typed.trimmingCharacters(in: .whitespaces)
            guard !kind.isEmpty else { return [] }
            let item = PaletteItem(title: "Mark \(name) as \(kind)", detail: "a requirement's through = \"\(kind)\" is passed by calls of it") {
                self?.mark(name, as: kind, in: workspace)
            }
            return [PaletteModel.Result(item: item, positions: [])]
        }
        askForWords(model, placeholder: "What calls of \(name) are for, in a word: auth, sanitize")
    }

    private func mark(_ name: String, as kind: String, in workspace: Workspace) {
        do {
            let marked = try workspace.markForArchitecture(name, as: kind)
            say(marked.changed ? "Marked \(name) as \(kind)" : "\(name) is marked as \(kind) already")
            if marked.changed { architectureMayHaveChanged(at: .distantPast) }
        } catch {
            say("\(name) could not be marked: \(error)")
        }
    }
}
