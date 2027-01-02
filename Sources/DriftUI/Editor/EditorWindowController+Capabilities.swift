import AppKit
import DriftCore

// Flow > Capabilities, Make This the Sanctioned Way..., and Why Is This a
// Capability? (docs/capabilities.md): the folder's console at
// Capabilities; what the function at the caret looks like, what is like
// it, and making it the sanctioned way; and why the caret's line reaches
// what it reaches, in a popover. What they say is `CapabilitiesConsole`,
// in DriftCore, in the words drift for Linux uses.

/// Keep the dialog open while the capability name is incomplete.
final class CapabilityNameField: NSTextField {
    weak var createButton: NSButton? {
        didSet { updateCreate() }
    }

    override func textDidChange(_ notification: Notification) {
        super.textDidChange(notification)
        updateCreate()
    }

    private func updateCreate() {
        createButton?.isEnabled = CapabilitiesConsole.nameOf(stringValue) != nil
    }
}

/// A place Why Is This was asked about, while the summaries it waits
/// for are worked out.
struct WhyPlace {
    var file: String
    var line: UInt64
    var column: UInt64
}

/// What Why Is This and Make This the Sanctioned Way... wait for: the
/// folder's effect summaries, and a census that is not done yet.
struct CapabilityAsking {
    /// The folder the summaries are of, by its root, their number, and
    /// whether they are done.
    var whyFolder: String?
    var summary: UInt64?
    var summaryDone = false
    var whyTimer: Timer?
    var waiting: WhyPlace?
    /// What Why Is This shows.
    var popover: NSPopover?
    /// What Make This the Sanctioned Way... asked, of which folder,
    /// while the census it waits for is taken.
    var pointing: CapabilitiesConsole.PointArguments?
    var pointFolder: String?
    var pointTimer: Timer?
}

extension EditorWindowController {
    /// Capabilities: the folder's console at Capabilities.
    @objc public func showCapabilities(_: Any?) {
        openFlowConsole(at: .capabilities)
    }

    /// The file in front, from the root of `workspace`, if it is in it.
    private func fileInFolder(_ workspace: Workspace) -> String? {
        let root = workspace.root + "/"
        guard let path = currentTab.path, path.hasPrefix(root) else { return nil }
        return String(path.dropFirst(root.count))
    }

    private func folder(at root: String?) -> Workspace? {
        folders.first { $0.root == root }
    }

    /// Opens `file` of `workspace` with the caret at the start of
    /// `line` (from 0).
    private func goToCapabilityPlace(_ file: String, line: UInt64, in workspace: Workspace) {
        recordJump()
        do {
            openInPlaceOfBlank(try EditorDocument.open(path: workspace.path(of: file), in: workspace.session))
        } catch {
            show(error, doing: "open \((file as NSString).lastPathComponent) in")
            return
        }
        goTo(TextPosition(line: line, column: 0))
        window?.makeFirstResponder(editor)
    }

    // MARK: A problem that is a capability's break

    /// What is said of `problem`: for a call that carries a capability
    /// where it may not be, the `breaks:`, `why:` and `use:` lines under
    /// it, as `drift check` says them.
    func problemSaid(_ problem: LanguageServers.Diagnostic, separator: String = "\n") -> String {
        guard problem.source == "drift", let workspace, let file = fileInFolder(workspace),
              let progress = architectureFound(in: workspace.root)
        else { return problem.said }
        let lines = ArchRules.capabilityLines(progress, file: file, line: problem.line, column: problem.column)
        return ([problem.said] + lines).joined(separator: separator)
    }

    // MARK: Why Is This a Capability?

    /// What the editor's menu calls Why Is This on the caret's line of
    /// `document`: the capability its own sites carry, if they carry
    /// one. Nil where the line has no site.
    func whyCapabilityTitle(for document: EditorDocument) -> String? {
        guard let workspace, let caret = try? document.info().caret, let effects = try? document.effects() else { return nil }
        let sites = effects.on(caret.line)
        guard !sites.isEmpty else { return nil }
        let defined = (try? workspace.flowConfig())?.capabilities ?? []
        return CapabilitiesConsole.whyTitle(CapabilitiesConsole.carriedBy(sites, defined))
    }

    /// Why Is This a Capability?: what the caret's line reaches at the
    /// edge of the runtime, and the chain of calls that takes it there.
    /// The first asking sums the folder up.
    @objc public func whyIsThisCapability(_: Any?) {
        guard let workspace else {
            say("Open a project folder to analyze this line.")
            return
        }
        guard let file = fileInFolder(workspace), let caret = try? editorDocument.info().caret else {
            say("Select a line in a file inside the open project.")
            return
        }
        if capabilityAsking.whyFolder == workspace.root, capabilityAsking.summaryDone, let summary = capabilityAsking.summary {
            answerWhy(summary: summary, at: WhyPlace(file: file, line: caret.line, column: caret.column), in: workspace)
            return
        }
        if capabilityAsking.whyFolder != workspace.root || capabilityAsking.summary == nil {
            forgetWhy()
            do {
                capabilityAsking.summary = try workspace.startSummary()
                capabilityAsking.whyFolder = workspace.root
                capabilityAsking.summaryDone = false
            } catch {
                say("Project analysis failed. \(error)")
                return
            }
        }
        capabilityAsking.waiting = WhyPlace(file: file, line: caret.line, column: caret.column)
        say("Tracing function calls across the project…")
        if capabilityAsking.whyTimer == nil {
            capabilityAsking.whyTimer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.pollWhy() }
            }
        }
    }

    /// Lets go of the summaries: the folder changed since, or is gone.
    func forgetWhy() {
        capabilityAsking.whyTimer?.invalidate()
        capabilityAsking.whyTimer = nil
        if let summary = capabilityAsking.summary, !capabilityAsking.summaryDone {
            folder(at: capabilityAsking.whyFolder)?.cancelSummary(summary)
        }
        capabilityAsking.summary = nil
        capabilityAsking.whyFolder = nil
        capabilityAsking.summaryDone = false
        capabilityAsking.waiting = nil
    }

    private func pollWhy() {
        guard let summary = capabilityAsking.summary, let workspace = folder(at: capabilityAsking.whyFolder) else {
            forgetWhy()
            return
        }
        let polled: (done: Bool, cancelled: Bool)
        do {
            polled = try workspace.summaryDone(summary)
        } catch {
            forgetWhy()
            say("Project analysis failed. Run the command again to retry.")
            return
        }
        guard polled.done else { return }
        capabilityAsking.whyTimer?.invalidate()
        capabilityAsking.whyTimer = nil
        if polled.cancelled {
            forgetWhy()
            return
        }
        capabilityAsking.summaryDone = true
        if let waiting = capabilityAsking.waiting {
            capabilityAsking.waiting = nil
            answerWhy(summary: summary, at: waiting, in: workspace)
        }
    }

    private func answerWhy(summary: UInt64, at place: WhyPlace, in workspace: Workspace) {
        let why: CapabilitiesConsole.Why
        do {
            why = try workspace.why(summary: summary, file: place.file, line: place.line, column: place.column)
        } catch {
            say("Couldn’t trace calls from this line. \(error)")
            return
        }
        let defined = (try? workspace.flowConfig())?.capabilities ?? []
        let shown = CapabilitiesConsole.whyShown(why, defined: defined, line: place.line)
        sayNothing()
        showWhy(shown.heading, shown.shown, in: workspace)
    }

    /// The popover at the caret: what the line reaches, each chain a
    /// line at a time, each line going to its call.
    private func showWhy(_ heading: String, _ shown: [CapabilitiesConsole.Shown], in workspace: Workspace) {
        capabilityAsking.popover?.close()
        let popover = NSPopover()
        popover.behavior = .transient
        let width: CGFloat = 600
        let font = NSFont.monospacedSystemFont(ofSize: NSFont.smallSystemFontSize * theme.scale, weight: .regular)
        let title = NSTextField(labelWithString: heading)
        title.font = .boldSystemFont(ofSize: NSFont.systemFontSize * theme.scale)
        var views: [NSView] = [title]
        for chain in shown {
            let head = NSTextField(wrappingLabelWithString: chain.heading)
            head.preferredMaxLayoutWidth = width
            head.textColor = .secondaryLabelColor
            views.append(head)
            for step in chain.steps {
                if let file = step.file, let line = step.line, FileManager.default.fileExists(atPath: workspace.path(of: file)) {
                    let go = ClickLabel(step.text, wraps: true, width: width) { [weak self, weak popover, weak workspace] in
                        popover?.close()
                        guard let self, let workspace else { return }
                        goToCapabilityPlace(file, line: line, in: workspace)
                    }
                    go.font = font
                    go.toolTip = "Go to this line"
                    views.append(go)
                } else {
                    let text = NSTextField(wrappingLabelWithString: step.text)
                    text.preferredMaxLayoutWidth = width
                    text.font = font
                    views.append(text)
                }
            }
        }
        if !shown.isEmpty {
            let note = NSTextField(wrappingLabelWithString: "By calls, as drift works them out: a link that is not sure says so, and nothing blocks on it.")
            note.preferredMaxLayoutWidth = width
            note.font = .systemFont(ofSize: NSFont.smallSystemFontSize * theme.scale)
            note.textColor = .secondaryLabelColor
            views.append(note)
        }
        let stack = NSStackView(views: views)
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 4
        stack.edgeInsets = NSEdgeInsets(top: 10, left: 12, bottom: 10, right: 12)
        stack.layoutSubtreeIfNeeded()
        let fitting = stack.fittingSize
        stack.frame = NSRect(x: 0, y: 0, width: max(fitting.width, width + 24), height: fitting.height)
        let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: stack.frame.width, height: min(stack.frame.height, 360)))
        scroll.hasVerticalScroller = stack.frame.height > 360
        scroll.drawsBackground = false
        scroll.documentView = stack
        // The top of what is said first.
        scroll.contentView.scroll(to: NSPoint(x: 0, y: max(stack.frame.height - scroll.contentSize.height, 0)))
        let controller = NSViewController()
        controller.view = scroll
        popover.contentViewController = controller
        popover.contentSize = scroll.frame.size
        capabilityAsking.popover = popover
        popover.show(relativeTo: editor.caretRect(), of: editor, preferredEdge: .maxY)
    }

    // MARK: Make This the Sanctioned Way...

    /// Make This the Sanctioned Way...: what the function at the caret
    /// looks like and what is like it, first; then making it the
    /// sanctioned way of the capability its effects fit, or of one of
    /// the folder's own.
    @objc public func pointCapability(_: Any?) {
        guard let workspace else {
            say("Open a project folder to set a standard function.")
            return
        }
        guard let file = fileInFolder(workspace) else {
            say("Choose a function in a file inside the open project.")
            return
        }
        guard let caret = try? editorDocument.info().caret else {
            say("Open a project file and place the cursor inside a function.")
            return
        }
        point(CapabilitiesConsole.PointArguments(workspace: workspace.id, file: file, line: caret.line, column: caret.column), in: workspace)
    }

    private func point(_ arguments: CapabilitiesConsole.PointArguments, in workspace: Workspace) {
        let pointed: CapabilitiesConsole.Pointed
        do {
            pointed = try workspace.pointCapability(arguments)
        } catch let EngineError.command(code, text) where code == "no_such_function" {
            _ = text
            say("Place the cursor inside a function defined in this project.")
            return
        } catch {
            FlowConsoleTab.alert("Couldn’t analyze this function", "\(error)")
            return
        }
        if pointed.done {
            sayNothing()
            offer(pointed, in: workspace)
            return
        }
        say("Looking for similar functions in the project…")
        capabilityAsking.pointing = arguments.of(census: pointed.capabilities)
        capabilityAsking.pointFolder = workspace.root
        if capabilityAsking.pointTimer == nil {
            capabilityAsking.pointTimer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.pollPointing() }
            }
        }
    }

    private func stopPointing() {
        capabilityAsking.pointTimer?.invalidate()
        capabilityAsking.pointTimer = nil
        capabilityAsking.pointing = nil
        capabilityAsking.pointFolder = nil
    }

    private func pollPointing() {
        guard let again = capabilityAsking.pointing, let census = again.capabilities,
              let workspace = folder(at: capabilityAsking.pointFolder)
        else {
            stopPointing()
            return
        }
        let polled: CapabilitiesConsole.Census
        do {
            polled = try workspace.pollCapabilities(CapabilitiesConsole.PollArguments(capabilities: census, limit: 1))
        } catch {
            stopPointing()
            say("Project scan failed. \(error)")
            return
        }
        guard polled.done else { return }
        stopPointing()
        if polled.cancelled {
            say("The scan was stopped")
        } else {
            point(again, in: workspace)
        }
    }

    /// What is chosen in the offer.
    private enum PointChoice {
        case sanction(CapabilitiesConsole.Fit)
        case hold(CapabilitiesConsole.Fit)
        case new
    }

    /// The offer: what it looks like, what is like it (each going to
    /// the function), what its effects fit; and the choices.
    private func offer(_ pointed: CapabilitiesConsole.Pointed, in workspace: Workspace) {
        let offer = pointed.offer()
        let width: CGFloat = 560
        let alert = NSAlert()
        alert.messageText = offer.heading
        alert.informativeText = offer.looks
        var parts: [NSView] = []
        let lookalikes = NSTextField(wrappingLabelWithString: offer.lookalikesHeading)
        lookalikes.preferredMaxLayoutWidth = width
        lookalikes.font = .boldSystemFont(ofSize: NSFont.systemFontSize * theme.scale)
        parts.append(lookalikes)
        var going: CapabilitiesConsole.Lookalike?
        for alike in offer.lookalikes {
            let go = ClickLabel("\(alike.name)\n\(alike.detail)\n\(alike.evidenceSaid)", wraps: true, width: width) {
                going = alike
                NSApplication.shared.stopModal(withCode: .cancel)
            }
            go.toolTip = "Go to this function"
            parts.append(go)
        }
        for fit in offer.fits {
            let line = NSTextField(wrappingLabelWithString: fit)
            line.preferredMaxLayoutWidth = width
            line.font = .systemFont(ofSize: NSFont.smallSystemFontSize * theme.scale)
            line.textColor = .secondaryLabelColor
            parts.append(line)
        }
        let hint = NSTextField(wrappingLabelWithString: "Name this capability to flag similar functions in the project. These suggestions won’t block commits.")
        hint.preferredMaxLayoutWidth = width
        hint.font = .systemFont(ofSize: NSFont.smallSystemFontSize * theme.scale)
        hint.textColor = .secondaryLabelColor
        parts.append(hint)
        let named = CapabilityNameField(string: "")
        named.setAccessibilityLabel("Capability name")
        named.placeholderString = "Capability name (for example, Round money)"
        named.widthAnchor.constraint(equalToConstant: width).isActive = true
        parts.append(named)
        let stack = NSStackView(views: parts)
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 6
        stack.layoutSubtreeIfNeeded()
        stack.frame = NSRect(x: 0, y: 0, width: width, height: stack.fittingSize.height)
        alert.accessoryView = stack
        var choices: [PointChoice] = []
        if let fit = offer.fit {
            alert.addButton(withTitle: "Add as a Standard Way of \(fit.called)")
            choices.append(.sanction(fit))
            alert.addButton(withTitle: "Enforce as the Only Way of \(fit.called)...")
            choices.append(.hold(fit))
        }
        named.createButton = alert.addButton(withTitle: "Create Capability")
        choices.append(.new)
        alert.addButton(withTitle: "Cancel")
        if offer.fit == nil { alert.window.initialFirstResponder = named }
        let response = alert.runModal()
        if let going {
            goToCapabilityPlace(going.file, line: going.at.line, in: workspace)
            return
        }
        let index = response.rawValue - NSApplication.ModalResponse.alertFirstButtonReturn.rawValue
        guard choices.indices.contains(index) else { return }
        switch choices[index] {
        case let .sanction(fit):
            define(pointed.defineArguments(workspace: workspace.id, name: fit.name, title: "", does: "", new: false), in: workspace)
        case let .hold(fit):
            let console = openFlowConsole(in: workspace, at: .capabilities)
            console?.holdTo(census: pointed.capabilities, capability: fit.name, place: pointed.function.place)
        case .new:
            let words = named.stringValue
            guard let name = CapabilitiesConsole.nameOf(words) else {
                say("Enter a capability name, such as Round money.")
                return
            }
            define(
                pointed.defineArguments(workspace: workspace.id, name: name, title: CapabilitiesConsole.titleOf(words), does: "", new: true),
                in: workspace
            )
        }
    }

    private func define(_ arguments: CapabilitiesConsole.DefineArguments, in workspace: Workspace) {
        let answer: JSONValue
        do {
            answer = try workspace.defineCapability(arguments)
        } catch {
            FlowConsoleTab.alert("Couldn’t save the capability", "\(error)")
            return
        }
        lookAgainForFlows()
        architectureRulesChanged(in: workspace.root)
        say(CapabilitiesConsole.definedSaid(answer))
        for console in flowConsoles where console.workspace === workspace {
            console.reload()
            console.capabilitiesChanged()
        }
    }
}
