import AppKit
import DriftCore

// More of flow in a window: the graph follows the list, picking out
// the path the list is on; and the folder's own rules are changed from
// here, a mark taken back and a rule switched off or on. Both of those
// are edits to `.drift/flow.toml`, of which the rest is left as it is
// written (FlowRules).

extension EditorWindowController {
    // MARK: The graph follows the list

    /// What the graph does when used: a box goes to its function, a
    /// line to the hop that makes it, and the arrows step along the
    /// path, each as the list would.
    func wireFlowGraph(_ canvas: FlowCanvasView) {
        canvas.onChooseHop = { [weak self] path, hop in
            // A path's first step is its source: its hops follow.
            self?.flowPanel.list.go(path: path, step: hop + 1)
        }
        canvas.onWalk = { [weak self] delta in
            if delta > 0 { self?.nextFlowStep(nil) } else { self?.previousFlowStep(nil) }
        }
        canvas.onLeave = { [weak self] in
            guard let self else { return }
            window?.makeKeyAndOrderFront(nil)
            window?.makeFirstResponder(editor)
        }
        updateFlowGraphPick()
    }

    /// Picks out, in the graph, the path the list is on, and the step
    /// of it the list is at.
    func updateFlowGraphPick() {
        guard let canvas = flowCanvas else { return }
        let list = flowPanel.list.flows
        canvas.picked = switch list.selected {
        case let .path(path): FlowCanvasView.Picked(path: path, step: nil)
        case let .step(path, step): FlowCanvasView.Picked(path: path, step: step)
        case .heading, .group, nil: nil
        }
    }

    // MARK: Taking a mark back

    /// What Remove a Mark lists: each name that is marked in the
    /// folder's own rules, the name at the caret first. Choosing one
    /// takes its mark back.
    func flowMarkItems() -> [PaletteItem] {
        guard let workspace else { return [] }
        let here = (try? editorDocument.wordAtCaret()) ?? nil
        let marks = workspace.flowMarks()
        return (marks.filter { $0.name == here } + marks.filter { $0.name != here }).map { mark in
            let detail = "marked as a \(mark.what.rawValue)" + (mark.place.map { ", the one at \($0)" } ?? "")
            return PaletteItem(title: mark.name, detail: detail) { [weak self] in
                self?.takeBack(mark)
            }
        }
    }

    /// Takes `mark` out of the folder's own rules, and looks again if
    /// a look has been made: what was found by it is no longer what
    /// there is to find.
    private func takeBack(_ mark: FlowRules.Mark) {
        guard let workspace else { return }
        let what = mark.what.rawValue
        do {
            guard try workspace.removeFlowMark(mark) else {
                say("\(mark.name) is not marked as a \(what)")
                return
            }
            lookAgainForFlows()
            say("\(mark.name) is no longer marked as a \(what)")
        } catch {
            say("The mark of \(mark.name) could not be taken back: \(error)")
        }
    }

    /// Lists the names that are marked as sources and as sinks in this
    /// folder, to take one's mark back.
    @objc public func removeFlowMark(_: Any?) {
        guard workspace != nil else { return }
        showList(flowMarkItems(), placeholder: "Remove the mark of", emptyMessage: "Nothing is marked in this folder")
    }

    // MARK: Switching a rule off and on

    /// What What Flow Looks For lists over the rules in force: each
    /// rule the folder's own rules switch off, with its language and
    /// its kind as the engine says them. Choosing one switches it on.
    /// A rule is switched off by its name, so every language's rule of
    /// that name is listed. A name in `disable` that no rule has, or
    /// that the engine says nothing of, is listed by itself: it is
    /// still there to be taken out.
    func flowRulesOffItems(_ catalog: Flow.Catalog) -> [PaletteItem] {
        guard let workspace else { return [] }
        func item(_ name: String, _ detail: String) -> PaletteItem {
            PaletteItem(title: name, detail: detail) { [weak self] in self?.switchFlowRule(name, off: false) }
        }
        let said = catalog.disabled ?? []
        let known = said.map { rule in
            let detail = [rule.language, rule.as.rawValue, rule.kind, rule.framework, "switched off"].compactMap(\.self)
            return item(rule.name, detail.joined(separator: "   "))
        }
        let names = Set(said.map(\.name))
        return known + workspace.flowRulesOff().filter { !names.contains($0) }.map { item($0, "switched off") }
    }

    /// Switches the rule called `name` off, or on, in the folder's own
    /// rules; looks again if a look has been made; and puts the list
    /// of rules up again, as it now is.
    func switchFlowRule(_ name: String, off: Bool) {
        guard let workspace else { return }
        let how = off ? "off" : "on"
        do {
            if try workspace.setFlowRule(name, off: off) { lookAgainForFlows() }
            say("\(name) is switched \(how)")
        } catch {
            say("\(name) could not be switched \(how): \(error)")
            return
        }
        showFlowCatalog(nil)
    }

    // MARK: Marking the one definition

    /// Asks for a mark of the one thing the name at the caret is: what
    /// is defined at `definition`. Whether the mark is of that one, or
    /// of the name wherever it is defined, is the engine's to answer,
    /// and is said.
    private func markForFlow(_ name: String, definedAt definition: Flow.Definition, as mark: Flow.Mark) {
        guard let workspace else { return }
        let what = mark.rawValue
        do {
            let marked = try workspace.markForFlow(name, definedAt: definition, as: mark)
            if marked.changed { lookAgainForFlows() }
            let one = "the one in \(definition.file)"
            let said = switch (marked.ofDefinition, marked.changed) {
            case (true, true): "Marked \(name), \(one), as a \(what)"
            case (true, false): "\(name), \(one), is marked as a \(what) already"
            // Only from an engine that does not answer for the
            // definition: it has marked the name.
            case (false, true): "Marked \(name) as a \(what) by name: the engine cannot tell \(one) from others of its name"
            case (false, false): "\(name) is marked as a \(what) already, by name"
            }
            say(said)
        } catch {
            say("\(name) could not be marked: \(error)")
        }
    }

    /// Marks what the name at the caret is, where the folder's index
    /// of names says it is defined: the one definition, the one the
    /// caret is on, or one chosen from several.
    private func markDefinitionForFlow(as what: Flow.Mark) {
        guard workspace != nil else { return }
        guard let asked = definitionChoice(), let info = try? editorDocument.info() else {
            say("No name at the caret")
            return
        }
        func mark(_ symbol: FolderSymbol) {
            markForFlow(asked.name, definedAt: Flow.Definition(file: symbol.path, line: symbol.line), as: what)
        }
        switch asked.choice {
        case .none:
            say("No definition of \(asked.name) in this folder")
        case .here:
            guard let file = info.path.flatMap({ workspace?.relativePath(of: $0) }) else {
                say("\(asked.name) is not defined in a file of this folder")
                return
            }
            markForFlow(asked.name, definedAt: Flow.Definition(file: file, line: info.caret.line), as: what)
        case let .go(symbol):
            mark(symbol)
        case let .choose(symbols):
            let items = symbols.filter { !$0.path.isEmpty }.map { symbol in
                PaletteItem(title: symbol.name, detail: SymbolRows.detail(symbol)) { mark(symbol) }
            }
            showList(items, placeholder: "Which \(asked.name) is a \(what.rawValue)", emptyMessage: nil)
        }
    }

    /// Marks the one thing the name at the caret is as a source.
    @objc public func markDefinitionAsFlowSource(_: Any?) {
        markDefinitionForFlow(as: .source)
    }

    /// Marks the one thing the name at the caret is as a sink.
    @objc public func markDefinitionAsFlowSink(_: Any?) {
        markDefinitionForFlow(as: .sink)
    }
}
