import AppKit
import DriftCore

// Flow in a window: the folder is looked through for the ways by calls
// from sources to sinks, what was found is listed down the side in the
// tree's place, a path is walked step by step with the editor
// following, and what was found is drawn as a graph and written out.
//
// Nothing here waits on a look. It runs in the engine, off to one
// side; a window asks now and then how it is getting on, and shows
// what was found when it is done. What is found is reachability, not
// proof, and nothing here words a path as more than that.

extension EditorWindowController {
    /// What the flow panel and its list do when used.
    func wireFlows() {
        let list = flowPanel.list
        list.onShow = { [weak self] step in self?.show(step, takingTheKeyboard: false) }
        list.onGo = { [weak self] step in self?.show(step, takingTheKeyboard: true) }
        list.onLeave = { [weak self] in
            guard let self else { return }
            window?.makeFirstResponder(editor)
        }
        list.onChange = { [weak self] in
            self?.updateFlowMarks()
            self?.updateFlowGraphPick()
        }
        list.onMenu = { [weak self] row in self?.flowMenu(for: row) }
    }

    // MARK: Looking

    /// Sets a look through `folder` going (the folder in front, if
    /// none is said), calling off whatever look there was. Whether it
    /// could be. `byItself` is whether nobody asked for it: the folder
    /// changed.
    @discardableResult
    private func lookForFlows(byItself: Bool = false, in folder: Workspace? = nil) -> Bool {
        guard let workspace = folder ?? workspace else { return false }
        flowTimer?.invalidate()
        flowTimer = nil
        // It reads the folder as it is now: nothing that changed
        // before this is still to be looked for.
        flowRefresh.forget()
        flowRefreshTimer?.invalidate()
        flowRefreshTimer = nil
        flowLookIsItsOwn = byItself
        do {
            flowLook = try workspace.lookForFlows(since: flowSince, ask: flowAsk)
        } catch {
            say("The folder could not be looked through: \(error)")
            return false
        }
        flowLooks += 1
        flowFolder = workspace
        // In a window of several, the panel says which folder it is.
        flowPanel.folderName = folders.firstIndex { $0 === workspace }.flatMap { index in
            folders.count > 1 ? WindowFolders.labels(for: folders.map(\.root))[index].text : nil
        }
        flowShown = false
        pollFlows()
        return true
    }

    /// Asks how the look is getting on and shows it; and, the first
    /// time it is found to be done, shows and says what it found. Asks
    /// again in a moment if it is not done.
    func pollFlows() {
        guard let flowLook, let progress = try? flowLook.poll() else {
            flowTimer?.invalidate()
            flowTimer = nil
            return
        }
        guard progress.done else {
            flowPanel.show(progress)
            if flowTimer == nil {
                flowTimer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
                    MainActor.assumeIsolated { self?.pollFlows() }
                }
            }
            return
        }
        flowTimer?.invalidate()
        flowTimer = nil
        guard !flowShown else { return }
        flowShown = true
        let before = flowFound
        if flowAsk != nil, !progress.cancelled {
            let replaced = flowAskReplaced
            flowAskReplaced = nil
            if let asked = progress.asked {
                // Asked again, it is that function wherever it then is.
                flowAsk = asked.again
            } else {
                // No function there to ask about: said, and what was
                // listed stays, as it was asked for, looked for again
                // if anything was.
                flowAsk = replaced?.ask
                flowSince = replaced?.since
                flowPanel.onlyChanged = replaced?.onlyChanged ?? false
                say(progress.problems.first ?? "No function here to ask about")
                if before != nil {
                    lookForFlows(byItself: true, in: flowFolder)
                    return
                }
            }
        }
        flowPanel.show(progress)
        guard !progress.cancelled else { return }
        flowFound = progress
        updateFlowConsoles(in: flowFolder)
        flowCanvas?.graph = FlowGraph(flowPanel.list.flows.paths)
        updateFlowMarks()
        // What is wrong with the rules matters more than a count that
        // was made without them.
        let reviewed = progress.paths.count { $0.review != nil }
        var found = switch progress.paths.count {
        case 0: "No flows found"
        case 1: "1 flow found"
        default: "\(progress.paths.count) flows found"
        }
        if reviewed > 0 { found += ": \(progress.paths.count - reviewed) new, \(reviewed) reviewed" }
        if flowSince != nil, progress.since != nil {
            // Only those the change touches are listed.
            found = FlowPanelView.summary(of: progress, onlyChanged: true)
        }
        if let asked = progress.asked { found = asked.said(progress.paths.count) }
        // A look nobody asked for says what it found only if that is
        // not what was found before.
        let same = before?.paths.count == progress.paths.count && before?.problems == progress.problems
        if !(flowLookIsItsOwn && same) { say(progress.problems.first ?? found) }
        // What changed while it looked is looked for now it is over.
        scheduleFlowRefresh()
    }

    // MARK: Looking again when the folder changes

    /// Whether a look is under way.
    var isLookingForFlows: Bool { flowTimer != nil }

    /// Something under the folder has changed, or a file of it was
    /// saved: if the folder has been looked through, it is looked
    /// through again in a moment, once for however much changes
    /// together. What is listed is then as the folder is.
    func flowsMayHaveChanged(at now: Date = Date()) {
        guard flowAutoLook, flowFolder != nil, flowLook != nil else { return }
        flowRefresh.changed(at: now)
        scheduleFlowRefresh()
    }

    /// Sees that `refreshFlowsIfDue` is called when the look that is
    /// waiting is due. While a look is under way nothing is set: the
    /// end of that look sets it.
    private func scheduleFlowRefresh() {
        flowRefreshTimer?.invalidate()
        flowRefreshTimer = nil
        guard let due = flowRefresh.due, !isLookingForFlows else { return }
        let wait = max(due.timeIntervalSinceNow, 0) + 0.01
        flowRefreshTimer = Timer.scheduledTimer(withTimeInterval: wait, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.refreshFlowsIfDue() }
        }
    }

    /// Looks again if a change is waiting to be looked for and it is
    /// time: the folder has been left alone for a moment, and no look
    /// is under way.
    func refreshFlowsIfDue(at now: Date = Date()) {
        guard flowLook != nil else {
            flowRefresh.forget()
            return
        }
        if flowRefresh.take(at: now, looking: isLookingForFlows) {
            lookForFlows(byItself: true, in: flowFolder)
        } else {
            scheduleFlowRefresh()
        }
    }

    /// Does not return until the look that is under way is over, and
    /// what it found is shown. For tests.
    func finishLookingForFlows() throws {
        try flowLook?.wait()
        pollFlows()
    }

    /// Looks through the folder for flows, and lists what is found
    /// down the side, with the keyboard in the list.
    @objc public func findFlows(_: Any?) {
        // The rules' ends again, if one function was asked about.
        flowAsk = nil
        flowAskReplaced = nil
        findFlowsAsAsked()
    }

    /// Looks through the folder as `findFlows` does, about whatever is
    /// asked: `folder`, or the folder in front if none is said.
    func findFlowsAsAsked(in folder: Workspace? = nil) {
        guard workspace != nil else { return }
        showSide(.flows)
        window?.makeFirstResponder(flowPanel.list)
        lookForFlows(in: folder)
    }

    /// Puts what was found down the side, with the keyboard in the
    /// list; and looks, if nothing has been looked for yet.
    @objc public func showFlows(_: Any?) {
        guard workspace != nil else { return }
        guard flowLook != nil else {
            findFlows(nil)
            return
        }
        showSide(.flows)
        window?.makeFirstResponder(flowPanel.list)
    }

    /// Calls off the look that is under way.
    @objc public func stopLookingForFlows(_: Any?) {
        guard flowTimer != nil else { return }
        flowTimer?.invalidate()
        flowTimer = nil
        try? flowLook?.cancel()
        flowLook = nil
        flowRefresh.forget()
        flowRefreshTimer?.invalidate()
        flowRefreshTimer = nil
        flowPanel.summaryLabel.stringValue = "Stopped"
    }

    /// Lets go of whatever look there is, and of what was found: the
    /// window is no longer on the folder it was found in.
    func forgetFlows() {
        stopFlows()
        flowLook = nil
        flowFolder = nil
        flowPanel.folderName = nil
        flowFound = nil
        flowShown = false
        flowSince = nil
        flowAsk = nil
        flowAskReplaced = nil
        flowPanel.onlyChanged = false
        flowRefresh.forget()
        flowPanel.list.flows.update([])
        flowPanel.summaryLabel.stringValue = ""
        updateFlowMarks()
    }

    /// Lets go of whatever look there is, and of the graph.
    func stopFlows() {
        flowTimer?.invalidate()
        flowTimer = nil
        flowRefreshTimer?.invalidate()
        flowRefreshTimer = nil
        try? flowLook?.cancel()
        closeFlowGraph()
    }

    /// Looks again, if a look has been made: for when the rules that
    /// were looked by have changed, so that what was found is no
    /// longer what there is to find. The rules changed are the folder
    /// in front's: another folder's look was not made by them.
    func lookAgainForFlows() {
        if flowLook != nil, let flowFolder, flowFolder === workspace { lookForFlows(in: flowFolder) }
    }

    // MARK: Walking a path

    /// Shows a step: its file, with the caret where the step is. The
    /// keyboard stays where it is unless it is to be taken.
    func show(_ step: Flow.Step, takingTheKeyboard: Bool) {
        go(toFile: step.file, at: step.at.start, takingTheKeyboard: takingTheKeyboard)
    }

    /// Opens the file at `path` from the root of the folder the look
    /// was made in, and puts the caret at `position`.
    private func go(toFile path: String, at position: TextPosition, takingTheKeyboard: Bool) {
        guard let folder = flowFolder else { return }
        let had = window?.firstResponder
        if takingTheKeyboard { recordJump() }
        do {
            openInPlaceOfBlank(try EditorDocument.open(path: folder.path(of: path), in: folder.session))
        } catch {
            show(error, doing: "open \((path as NSString).lastPathComponent) in")
        }
        let front = (try? editorDocument.info())?.path
        guard front.flatMap(folder.relativePath(of:)) == path else { return }
        goTo(position)
        window?.makeFirstResponder(takingTheKeyboard ? editor : had)
    }

    private func walkFlow(by delta: Int, atItsEnd said: String) {
        guard !flowPanel.list.flows.paths.isEmpty else { return }
        if !flowPanel.list.walk(by: delta) { say(said) }
    }

    /// Goes to the next step of the path that is open, toward its
    /// sink. The editor follows; the keyboard stays where it is.
    @objc public func nextFlowStep(_: Any?) {
        walkFlow(by: 1, atItsEnd: "The path ends here")
    }

    /// Goes to the step before, toward the path's source.
    @objc public func previousFlowStep(_: Any?) {
        walkFlow(by: -1, atItsEnd: "The path starts here")
    }

    /// Marks the open path in every file it passes through: each
    /// step's line, in each document of the window that is one of
    /// those files, open now or opened later. The engine keeps where
    /// each is (`FlowMarks`), so a mark stays on its text through
    /// edits; each pane then shows its own document's, the line of the
    /// step the list is on the stronger, and each step's own text boxed,
    /// the step the list is on filled. Nothing is marked while the
    /// flow panel is not shown, no path is open, or there is no
    /// folder.
    func updateFlowMarks() {
        let list = flowPanel.list.flows
        let marking = flowFolder != nil && !flowPanel.isHidden && list.open != nil
        let state = FlowMarksState(
            path: marking ? list.open.map { list.paths[$0] } : nil, folder: flowFolder?.root, documents: tabs.map(\.id)
        )
        if state != flowMarksState {
            flowMarksState = state
            markFlow(marking ? list : FlowList())
        }
        for view in editors {
            guard let marked = flowMarked[view.document.id],
                  let listed: JSONValue = try? view.document.session.run(.marksList, JSONValue.object(["doc": .number(Double(view.document.id))]))
            else {
                if !view.flowMarks.isEmpty { view.flowMarks = [:] }
                view.flowSelectedLine = nil
                if !view.flowSpans.isEmpty { view.flowSpans = [] }
                continue
            }
            let placed = FlowMarks.placed(listed)
            let shown = FlowMarks.shown(placed, wanted: FlowMarks.lines(of: list, in: marked.file))
            if view.flowMarks != shown.kinds { view.flowMarks = shown.kinds }
            view.flowSelectedLine = shown.selected
            view.flowSpans = FlowMarks.shown(FlowMarks.spans(of: list, in: marked.file), placed: placed)
        }
    }

    /// Asks the engine to keep, in each document of the window, the
    /// lines of `list`'s open path that are in its file, in place of
    /// what it kept before; and to keep none in a document whose file
    /// the path does not touch. A document whose lines are the ones it
    /// has already is left alone, so its marks stay where edits have
    /// put them.
    private func markFlow(_ list: FlowList) {
        let open = Set(tabs.map(\.id))
        flowMarked = flowMarked.filter { open.contains($0.key) }
        for tab in tabs {
            let document = tab.document
            let info = try? document.info()
            // A file of the folder the look was made in: another
            // folder's file of the same path is not the one meant.
            let file = info?.path.flatMap { flowFolder?.relativePath(of: $0) }
            // What was found may be of a file that is shorter now.
            let lines = file.map { file in
                FlowMarks.lines(of: list, in: file).filter { $0.line < (info?.lines ?? 0) }.map { line in
                    FlowMarks.Line(line: line.line, kind: line.kind, selected: false)
                }
            } ?? []
            let had = flowMarked[document.id]
            guard (had?.lines ?? []) != lines else { continue }
            let asked: JSONValue = .object([
                "doc": .number(Double(document.id)), "owner": .string(FlowMarks.owner), "marks": FlowMarks.marks(lines),
            ])
            do {
                let _: JSONValue = try document.session.run(.marksSet, asked)
                flowMarked[document.id] = lines.isEmpty ? nil : FlowMarked(file: file ?? "", lines: lines)
            } catch {
                flowMarked[document.id] = nil
            }
        }
    }

    // MARK: Writing out

    /// Opens what was found, written out as `format`, as a document
    /// that is in no file yet: to be read, and saved wherever it is
    /// wanted. `like` is a name such a file would have, which says
    /// what language it is in.
    private func writeOutFlows(as format: Flow.Format, like: String) {
        guard let flowLook, flowFound != nil else { return }
        do {
            let text = try flowLook.export(as: format)
            open(try EditorDocument.untitled(in: editorDocument.session, text: text, like: like))
            window?.makeFirstResponder(editor)
        } catch {
            say("What was found could not be written out: \(error)")
        }
    }

    /// Opens what was found as a report in Markdown.
    @objc public func exportFlowsAsReport(_: Any?) {
        writeOutFlows(as: .markdown, like: "flows.md")
    }

    /// Opens what was found as SARIF.
    @objc public func exportFlowsAsSARIF(_: Any?) {
        writeOutFlows(as: .sarif, like: "flows.json")
    }

    // MARK: The rules

    private func markForFlow(as what: Flow.Mark) {
        guard let workspace else { return }
        guard let name = (try? editorDocument.wordAtCaret()) ?? nil else {
            say("No name at the caret")
            return
        }
        do {
            let marked = try workspace.markForFlow(name, as: what)
            // Having looked before, look again by the new rule: what
            // was found is no longer what there is to find. Said
            // after, so that it is this that is read.
            if marked.changed { lookAgainForFlows() }
            say(marked.changed ? "Marked \(name) as a \(what.rawValue)" : "\(name) is marked as a \(what.rawValue) already")
        } catch {
            say("\(name) could not be marked: \(error)")
        }
    }

    /// Makes calls of the name at the caret sources, in the folder's
    /// own rules.
    @objc public func markAsFlowSource(_: Any?) {
        markForFlow(as: .source)
    }

    /// Makes calls of the name at the caret sinks.
    @objc public func markAsFlowSink(_: Any?) {
        markForFlow(as: .sink)
    }

    /// What What Flow Looks For lists: every rule in force, language
    /// by language, its sources and then its sinks; and over them the
    /// rules that are switched off. Choosing a rule switches it off,
    /// or on.
    func flowCatalogItems() -> [PaletteItem] {
        guard let workspace, let catalog = try? workspace.flowCatalog() else { return [] }
        func items(_ rules: [Flow.Rule], _ what: String, in language: Flow.Language) -> [PaletteItem] {
            rules.map { rule in
                let detail = [language.pack, what, rule.kind, rule.framework].compactMap(\.self).joined(separator: "   ")
                // Choosing a rule switches it off.
                return PaletteItem(title: rule.name, detail: detail) { [weak self] in
                    self?.switchFlowRule(rule.name, off: true)
                }
            }
        }
        let inForce = catalog.languages.flatMap { language in
            items(language.sources, "source", in: language) + items(language.sinks, "sink", in: language)
        }
        // What is switched off first: it is what is come back for,
        // and the rules in force are many.
        return flowRulesOffItems(catalog) + inForce
    }

    /// Lists the sources and sinks that are looked for in this folder,
    /// to switch one off or on.
    @objc public func showFlowCatalog(_: Any?) {
        guard workspace != nil else { return }
        showList(flowCatalogItems(), placeholder: "What flow looks for: Return switches a rule off, or on", emptyMessage: "No language here has a catalog")
    }

    // MARK: The graph

    /// Draws what was found as a graph, in a window of its own beside
    /// this one. Choosing a box goes to its function.
    @objc public func showFlowGraph(_: Any?) {
        guard let found = flowFound, !found.paths.isEmpty else { return }
        if let flowGraphPanel {
            flowGraphPanel.orderFront(nil)
            return
        }
        let canvas = FlowCanvasView(theme: theme)
        canvas.onChoose = { [weak self] node in
            guard let self else { return }
            go(toFile: node.file, at: node.at?.start ?? TextPosition(line: 0, column: 0), takingTheKeyboard: true)
            window?.makeKeyAndOrderFront(nil)
        }
        canvas.graph = FlowGraph(flowPanel.list.flows.paths)
        let scroll = NSScrollView()
        scroll.documentView = canvas
        scroll.hasVerticalScroller = true
        scroll.hasHorizontalScroller = true
        scroll.autohidesScrollers = true
        scroll.scrollerStyle = .overlay
        scroll.backgroundColor = theme.background
        // As large as what it draws, within what a window beside this
        // one can reasonably be.
        let wanted = canvas.wanted
        let panel = NSPanel(
            contentRect: NSRect(
                x: 0, y: 0, width: min(max(wanted.width, 360), 900), height: min(max(wanted.height, 240), 640)
            ),
            styleMask: [.titled, .closable, .resizable, .utilityWindow], backing: .buffered, defer: false
        )
        panel.title = "Flow Graph"
        panel.isReleasedWhenClosed = false
        // It is this window's, and is looked at beside it: it does
        // not go away when another app is come to.
        panel.hidesOnDeactivate = false
        panel.contentView = scroll
        if let window {
            // Over the panes' top right corner, clear of the list.
            panel.setFrameTopLeftPoint(NSPoint(x: window.frame.maxX - panel.frame.width - 24, y: window.frame.maxY - 64))
        }
        flowGraphPanel = panel
        wireFlowGraph(canvas)
        panel.orderFront(nil)
    }

    /// Puts the graph away.
    func closeFlowGraph() {
        flowGraphPanel?.close()
        flowGraphPanel = nil
    }
}

/// What the open path was last marked from: the path, if one was, the
/// folder it is of, and the documents the window had. Marked again when either changes.
struct FlowMarksState: Equatable {
    var path: Flow.Path?
    /// The root of the folder the look was made in.
    var folder: String?
    var documents: [DocumentID]
}

/// What the engine keeps of the open path for a document: the file it
/// is, from the folder's root, and the lines asked for.
struct FlowMarked: Equatable {
    var file: String
    var lines: [FlowMarks.Line]
}
