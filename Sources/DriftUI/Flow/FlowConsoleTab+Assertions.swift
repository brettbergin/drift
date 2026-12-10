import AppKit
import DriftCore

// The Flow Console's Assertions section (docs/flow.md, "The Flow
// Console"; docs/assertions.md, "In the editor"): how the gate and the
// seal stand, with what changes them; the folder's assertions, each with
// how it stands and what breaks it, and the form that writes one; the
// census of how the folder does each thing today, with Make This the One
// Way; and the breaks the folder accepted. What it says and works out is
// `Assertions`, in DriftCore, in the words drift for Linux uses; here it
// is drawn, and what blocks (the gate's program) runs off the main
// thread.

extension FlowConsoleTab {
    /// What Make This the Sanctioned Way... was told: a family's index,
    /// or words of the person's own.
    public enum SanctionAnswer: Equatable {
        case family(Int)
        case words(String)
    }

    // MARK: The section

    func assertions(_ config: FlowConfig) -> [NSView] {
        var views: [NSView] = []
        views += gateStrip()
        views.append(heading("Assertions", size: 14))
        views.append(note(
            "What must stay true of this folder, held to as the code is typed and at every commit. What breaks one "
                + "is underlined where it is. A break drift is not sure of is said, and never blocks."
        ))
        views.append(row([
            button("Add an Assertion", "requirements.add") { [weak self] in self?.openForm("new", Assertions.Draft()) },
            small("Paths pass a mark, every write goes through one, calls are made only here, or there is no path"),
        ]))
        if formKey == "new", let draft { views += form(draft, config: config, was: nil) }
        let checked = checked()
        let checking = checking()
        if checking.under {
            let spinner = NSProgressIndicator()
            spinner.style = .spinning
            spinner.controlSize = .small
            spinner.startAnimation(nil)
            let said = small(Assertions.checkingSaid(checking.progress))
            register(said, "checking")
            checkingSaid = said
            views.append(row([spinner, said]))
        }
        if !config.requirements.isEmpty { views.append(heading("This Folder's", size: 14)) }
        for (index, requirement) in config.requirements.enumerated() {
            views += assertion(requirement, index: index, config: config, checked: checked)
        }
        views += part("census", key: censusDrawn) { censusViews() }
        if let census, census.done, !census.cancelled {
            // Each family a part of its own: Show More draws only its own.
            for (number, family) in census.families.enumerated() {
                let key: [AnyHashable] = [censusDrawn, folded.contains(family.kind), waysAsked[family.kind] ?? 0]
                views += part("census.\(number)", key: key) { familyViews(family, number: number) }
            }
        }
        views += acceptedPart(checked: checked)
        return views
    }

    /// A check started or was called off: what is said of it is drawn.
    func checkingChanged() {
        if section == .requirements { rebuild(keepScroll: true) }
    }

    /// Says how far the window's check of the assertions has read, in
    /// place.
    func checkingMoved() {
        let checking = checking()
        guard checking.under, let checkingSaid else { return }
        checkingSaid.stringValue = Assertions.checkingSaid(checking.progress)
    }

    private func assertion(_ requirement: FlowConfig.Requirement, index: Int, config: FlowConfig, checked: ArchRules.Progress?) -> [NSView] {
        let key = "requirement.\(index)"
        let stands = Assertions.standing(requirement, checked: checked)
        let name = NSTextField(labelWithString: (stands.holds ? "\u{2713} " : "\u{26A0}\u{FE0E} ") + requirement.name)
        name.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
        name.textColor = stands.holds ? .labelColor : .systemOrange
        register(name, "\(key).name")
        let standing = small(stands.said)
        if stands.broken > 0 { standing.textColor = .systemRed }
        register(standing, "\(key).standing")
        let open = formKey == requirement.name
        // One over a capability is chosen, added to, and let go of
        // under Capabilities: here it is read, not edited.
        let action: NSButton
        if let capability = requirement.capability {
            action = button("Show in Capabilities", "\(key).capability") { [weak self] in self?.showCapability(capability) }
        } else {
            action = button(open ? "Close" : "Edit", "\(key).edit") { [weak self] in
                guard let self else { return }
                if open { closeForm() } else { openForm(requirement.name, Assertions.Draft(requirement)) }
            }
        }
        var views: [NSView] = [row([name, standing, action])]
        let sentence = wrapping(requirement.sentence)
        register(sentence, "\(key).sentence")
        views.append(sentence)
        if requirement.capability != nil {
            let held = small("Held over a capability: chosen, added to, and let go of under Capabilities")
            register(held, "\(key).held")
            views.append(held)
        }
        if let message = requirement.message, !message.isEmpty { views.append(small("Says: \(message)")) }
        if open, let draft { views += form(draft, config: config, was: requirement.name) }
        let rows = Assertions.breakRows(checked, name: requirement.name)
        for (number, broken) in rows.prefix(Assertions.breaksShown).enumerated() {
            let mark = switch broken.state {
            case .broken: "\u{26A0}\u{FE0E}"
            case .notSure: "?"
            case .accepted: "\u{2713}"
            }
            let go = ClickLabel("\(mark)  \(Assertions.soft(broken.detail))   \(broken.title)", wraps: true, width: contentWidth - 100) { [weak self] in
                self?.onGo(broken.file, Int(broken.at.line))
            }
            go.textColor = broken.state == .broken ? .systemRed : .secondaryLabelColor
            go.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            register(go, "\(key).break.\(number)")
            var parts: [NSView] = [go]
            if let accept = broken.accept {
                parts.append(button("Accept...", "\(key).break.\(number).accept") { [weak self] in
                    self?.accept(accept, said: "\(broken.detail): \(broken.title)")
                })
            }
            views.append(row(parts))
        }
        if rows.count > Assertions.breaksShown {
            let more = small("and \(rows.count - Assertions.breaksShown) more: Flow > Check Assertions lists every one")
            register(more, "\(key).more")
            views.append(more)
        }
        return views
    }

    // MARK: The form

    func openForm(_ key: String, _ draft: Assertions.Draft) {
        formKey = key
        self.draft = draft
        preview = nil
        rebuild(keepScroll: true)
    }

    func closeForm() {
        formKey = nil
        draft = nil
        preview = nil
        rebuild(keepScroll: true)
    }

    /// Changes the draft and what follows it, in place: what is being
    /// typed keeps the keyboard.
    private func change(_ change: (inout Assertions.Draft) -> Void) {
        guard var draft else { return }
        change(&draft)
        self.draft = draft
        preview = nil
        refreshForm()
    }

    /// Changes the draft and draws the form again: for what changes its
    /// rows.
    private func changeAndDraw(_ change: (inout Assertions.Draft) -> Void) {
        guard var draft else { return }
        change(&draft)
        self.draft = draft
        preview = nil
        rebuild(keepScroll: true)
    }

    private func refreshForm() {
        guard let draft, let config else { return }
        readsAs?.stringValue = draft.sentence
        let problems = draft.problems(config, was: formKey == "new" ? nil : formKey)
        problemsLabel?.stringValue = problems.map { "\u{26A0}\u{FE0E} \($0)" }.joined(separator: "\n")
        problemsLabel?.isHidden = problems.isEmpty
        saveButton?.isEnabled = problems.isEmpty
    }

    private func form(_ draft: Assertions.Draft, config: FlowConfig, was: String?) -> [NSView] {
        func field(_ value: String, _ name: String, width: CGFloat, hint: String = "", _ set: @escaping (inout Assertions.Draft, String) -> Void) -> NSTextField {
            let field = NSTextField(string: value)
            field.placeholderString = hint
            field.widthAnchor.constraint(equalToConstant: width).isActive = true
            field.isContinuous = true
            let typed = keep { [weak self] sender in
                guard let field = sender as? NSTextField else { return }
                self?.change { set(&$0, field.stringValue) }
            }
            field.target = typed
            field.action = #selector(SettingsAction.fire(_:))
            register(field, "requirement.form.\(name)")
            return field
        }
        func chooser(_ what: String, _ current: String, _ name: String, first: Assertions.Choice? = nil, _ set: @escaping (inout Assertions.Draft, String) -> Void) -> NSPopUpButton {
            let choices = (first.map { [$0] } ?? []) + Assertions.choices(config, what: what, current: current)
            let popup = NSPopUpButton(frame: .zero, pullsDown: false)
            popup.addItems(withTitles: choices.map(\.title))
            if let at = choices.firstIndex(where: { $0.value == current }) { popup.selectItem(at: at) }
            let chose = keep { [weak self] sender in
                guard let popup = sender as? NSPopUpButton, choices.indices.contains(popup.indexOfSelectedItem) else { return }
                self?.changeAndDraw { set(&$0, choices[popup.indexOfSelectedItem].value) }
            }
            popup.target = chose
            popup.action = #selector(SettingsAction.fire(_:))
            register(popup, "requirement.form.\(name)")
            return popup
        }
        func byValue(_ about: String) -> [NSView] {
            let toggled = keep { [weak self] sender in
                guard let box = sender as? NSButton else { return }
                self?.changeAndDraw { $0.byValue = box.state == .on }
            }
            let box = NSButton(checkboxWithTitle: "By value", target: toggled, action: #selector(SettingsAction.fire(_:)))
            box.state = draft.byValue ? .on : .off
            register(box, "requirement.form.by_value")
            return [box, small(about)]
        }

        var views: [NSView] = [heading(was == nil ? "New assertion" : "Assertion: \(was ?? "")", size: 13)]
        views.append(row([label("Name"), field(draft.name, "name", width: 320) { $0.name = $1 }]))
        let kinds = NSPopUpButton(frame: .zero, pullsDown: false)
        kinds.addItems(withTitles: Assertions.Kind.allCases.map(\.title))
        kinds.selectItem(withTitle: draft.kind.title)
        let chose = keep { [weak self] sender in
            guard let popup = sender as? NSPopUpButton, Assertions.Kind.allCases.indices.contains(popup.indexOfSelectedItem) else { return }
            self?.changeAndDraw { $0.setKind(Assertions.Kind.allCases[popup.indexOfSelectedItem]) }
        }
        kinds.target = chose
        kinds.action = #selector(SettingsAction.fire(_:))
        register(kinds, "requirement.form.kind")
        views.append(row([label("It says"), kinds]))
        views.append(small(draft.kind.about))
        switch draft.kind {
        case .through:
            views.append(row([label("Paths from"), chooser("source", draft.from, "from") { $0.from = $1 }]))
            views.append(row([label("To"), chooser("sink", draft.to, "to") { $0.to = $1 }]))
            views.append(row([label("Pass"), chooser("mark", draft.through, "through") { $0.through = $1 }]))
            views.append(row(byValue("What reaches the sink came out of the mark: db.save(encrypt(row)). Off, a call of the mark on the way is enough.")))
        case .everyWrite:
            views.append(row([label("Every call of"), chooser("sink", draft.to, "to") { $0.to = $1 }]))
            let none = Assertions.Choice(value: "", title: "No mark: only what is written out")
            views.append(row([label("Is handed what this made"), chooser("mark", draft.through, "through", first: none) { $0.through = $1 }]))
            views.append(row(byValue("The call is handed what the mark made: db.save(encrypt(row)). Off, a call of the mark above it is enough.")))
        case .noPath:
            views.append(row([label("No path from"), chooser("source", draft.from, "from") { $0.from = $1 }]))
            views.append(row([label("To"), chooser("sink", draft.to, "to") { $0.to = $1 }]))
        case .onlyHere:
            views.append(row([label("Calls of"), chooser("calls", draft.calls, "calls") { $0.calls = $1 }]))
            for (index, place) in draft.onlyIn.enumerated() {
                let named = label(place)
                register(named, "requirement.form.place.\(index)")
                views.append(row([
                    named, small(place.contains("::") ? "Only in this function" : "Anywhere in these files"),
                    button("Remove", "requirement.form.place.\(index).remove") { [weak self] in
                        self?.changeAndDraw { $0.onlyIn.removeAll { $0 == place } }
                    },
                ]))
            }
            let entry = NSTextField(string: "")
            entry.placeholderString = "Add a place: a file, a glob of files, or file::function"
            entry.widthAnchor.constraint(equalToConstant: 360).isActive = true
            let added = keep { [weak self] sender in
                guard let field = sender as? NSTextField, !field.stringValue.trimmingCharacters(in: .whitespaces).isEmpty else { return }
                let place = field.stringValue
                self?.changeAndDraw { $0.addPlace(place) }
            }
            entry.target = added
            entry.action = #selector(SettingsAction.fire(_:))
            register(entry, "requirement.form.place")
            let files = openFiles().filter { !$0.hasPrefix(".drift/") }
            let addFile = button("Add This File", "requirement.form.add_file") { [weak self] in
                guard let self else { return }
                let file = files.count == 1 ? files.first : chooseFile(files)
                if let file { changeAndDraw { $0.addPlace(file) } }
            }
            addFile.isEnabled = !files.isEmpty
            addFile.toolTip = files.isEmpty ? "No file of this folder is open" : "A file open in this window: the calls may be made anywhere in it"
            views.append(row([entry, addFile]))
        }
        views.append(row([
            label("What to say where it is broken (optional)"),
            field(draft.message, "message", width: 320) { $0.message = $1 },
        ]))
        let reads = wrapping(draft.sentence)
        register(reads, "requirement.form.reads_as")
        readsAs = reads
        views.append(row([label("Reads as"), reads]))
        let problems = draft.problems(config, was: was)
        let problemsSaid = wrapping(problems.map { "\u{26A0}\u{FE0E} \($0)" }.joined(separator: "\n"))
        problemsSaid.textColor = .systemOrange
        problemsSaid.isHidden = problems.isEmpty
        register(problemsSaid, "requirement.form.problems")
        problemsLabel = problemsSaid
        views.append(problemsSaid)
        var buttons: [NSView] = []
        if let was {
            buttons.append(button("Remove", "requirement.form.remove") { [weak self] in self?.removeAssertion(was) })
        }
        if draft.kind == .onlyHere {
            let preview = button("What Would This Break?", "requirement.form.preview") { [weak self] in self?.previewDraft() }
            preview.isEnabled = !(census?.working ?? false)
            buttons.append(preview)
        }
        let save = button(was == nil ? "Add" : "Save", "requirement.form.save") { [weak self] in self?.saveDraft() }
        save.keyEquivalent = "\r"
        save.isEnabled = problems.isEmpty
        saveButton = save
        buttons.append(save)
        buttons.append(button("Cancel", "requirement.form.cancel") { [weak self] in self?.closeForm() })
        views.append(row(buttons))
        views += previewViews()
        return views
    }

    /// What a change to the assertions adds, where the folder seals.
    private var waitsSaid: String {
        seal.seals ? ". This waits for a seal" : ""
    }

    func saveDraft() {
        guard let draft, let formKey else { return }
        let was = formKey == "new" ? nil : formKey
        guard let config, draft.problems(config, was: was).isEmpty else { return }
        let name = draft.requirement.name
        if apply([draft.edit(was: was)], said: "\(name) is written\(waitsSaid)") {
            self.formKey = nil
            self.draft = nil
            preview = nil
            afterWrite()
        }
    }

    func removeAssertion(_ name: String) {
        if apply([.unrequire(name)], said: "\(name) is taken out\(waitsSaid)") {
            formKey = nil
            draft = nil
            afterWrite()
        }
    }

    /// After anything is written: the window checks again (`apply` and
    /// the engine have told it), and the gate and seal are read again:
    /// a change to a sealed folder waits for a seal at once.
    func afterWrite() {
        onSay(message ?? "")
        readStands()
        rebuild(keepScroll: true)
    }

    func say(_ text: String) {
        message = text
        onSay(text)
        rebuild(keepScroll: true)
    }

    // MARK: What Would This Break?

    func previewDraft() {
        guard let draft else { return }
        let calls = draft.calls.trimmingCharacters(in: .whitespaces)
        let places = draft.onlyIn.filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
        guard !calls.isEmpty, !places.isEmpty else {
            say("Choose what the calls are of, and add a place, first")
            return
        }
        let key = formKey
        withCensus(saying: "Taking a census to see what it would break") { [weak self] census in
            guard let self, formKey == key else { return }
            do {
                preview = .success(try workspace.propose(census: census, kind: calls, places: places))
            } catch {
                preview = .failure(error)
            }
            rebuild(keepScroll: true)
        }
    }

    private func previewViews() -> [NSView] {
        guard let preview else { return [] }
        switch preview {
        case let .failure(error):
            let said = wrapping("What it would break: \(error)")
            said.textColor = .systemOrange
            register(said, "requirement.form.preview.said")
            return [said]
        case let .success(proposal):
            if let problem = proposal.problem {
                let said = wrapping("What it would break: \(problem)")
                said.textColor = .systemOrange
                register(said, "requirement.form.preview.said")
                return [said]
            }
            let n = proposal.breaks.count
            let said = label("What it would break: " + (n == 0
                    ? "Nothing today: every call is inside the places (\(proposal.allowed) of them)"
                    : n == 1 ? "1 call today, which you can accept as debt once it is saved"
                    : "\(n) calls today, which you can accept as debt once it is saved"))
            register(said, "requirement.form.preview.said")
            var views: [NSView] = [said]
            for (index, broken) in proposal.breaks.prefix(Assertions.breaksShown).enumerated() {
                let go = ClickLabel("\(broken.line)   \(broken.text)") { [weak self] in
                    self?.onGo(broken.file, Int(broken.at.line))
                }
                go.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
                shrinks(go)
                register(go, "requirement.form.preview.\(index)")
                views.append(go)
            }
            if n > Assertions.breaksShown {
                let more = small("and \(n - Assertions.breaksShown) more")
                register(more, "requirement.form.preview.more")
                views.append(more)
            }
            return views
        }
    }

    // MARK: Accepting

    /// Who accepts: git's name in the folder, or the login name.
    var who: String {
        Assertions.who(gitName: gitName, login: NSUserName())
    }

    func accept(_ broken: Assertions.AcceptBreak, said: String) {
        let body = "\(said)\n\nAn accepted break never blocks a commit. It is written to .drift/accepted.toml with your name and the reason, for whoever reads it next. Why is it accepted?"
        guard let why = askReason(body) else { return }
        guard !why.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            say("Not accepted: a break is accepted with a reason")
            return
        }
        do {
            let answer = try workspace.accept([broken], why: why, by: who)
            message = Assertions.acceptedSaid(written: answer.written ?? 0, waitsForSeal: answer.waitsForSeal)
        } catch {
            tell("Not accepted", "\(error)")
            return
        }
        reload()
        onChanged()
        afterWrite()
    }

    func unaccept(_ fingerprint: String) {
        do {
            let answer = try workspace.unaccept([fingerprint])
            message = Assertions.unacceptedSaid(removed: answer.removed ?? [], waitsForSeal: answer.waitsForSeal)
        } catch {
            tell("Not removed", "\(error)")
            return
        }
        reload()
        onChanged()
        afterWrite()
    }

    /// The accepted breaks, drawn again only when the file, what the last
    /// check found of them, or how many are asked for changes.
    private func acceptedPart(checked: ArchRules.Progress?) -> [NSView] {
        let text = try? String(contentsOfFile: workspace.path(of: ".drift/accepted.toml"), encoding: .utf8)
        var found = Hasher()
        for broken in checked?.broken ?? [] where broken.accepted {
            found.combine(broken.file)
            found.combine(broken.at.line)
            found.combine(broken.knownBy)
        }
        return part("accepted", key: [AnyHashable(text), AnyHashable(found.finalize()), AnyHashable(acceptedAsked)]) {
            acceptedViews(text, checked: checked)
        }
    }

    private func acceptedViews(_ text: String?, checked: ArchRules.Progress?) -> [NSView] {
        guard let text else { return [] }
        let entries: [Assertions.AcceptedEntry]
        var views: [NSView] = [heading("Accepted Breaks", size: 14)]
        do {
            entries = try Assertions.readAccepted(text)
        } catch {
            let said = wrapping(".drift/accepted.toml cannot be read: \(error). Until it is fixed by hand, nothing is accepted.")
            said.textColor = .systemOrange
            register(said, "accepted.problem")
            return views + [said]
        }
        guard !entries.isEmpty else { return [] }
        views.append(note(
            "Breaks someone said are known, in .drift/accepted.toml: debt to pay down. An accepted break never blocks. "
                + "Remove one and the gate holds it again."
        ))
        let rows = Assertions.acceptedRows(entries, checked: checked)
        let paged = Assertions.paged(rows.count, asked: acceptedAsked, less: nil)
        for (index, row) in rows.prefix(paged.shown).enumerated() {
            let go = ClickLabel(Assertions.soft(row.title), wraps: true, width: contentWidth - 120) { [weak self] in
                if let jump = row.jump { self?.onGo(jump.file, Int(jump.line)) }
            }
            go.toolTip = row.title
            register(go, "accepted.\(index)")
            let detail = smallWrapping(Assertions.soft(row.detail), width: contentWidth - 120)
            register(detail, "accepted.\(index).detail")
            let remove = button("Remove", "accepted.\(index).remove") { [weak self] in
                self?.unaccept(row.fingerprint)
            }
            views.append(row2(go, detail, remove))
        }
        if let more = paged.more {
            views.append(self.more(more, "accepted.more") { [weak self] in self?.acceptedAsked += 1 })
        }
        return views
    }

    /// What ends a list not all shown: what is left, and a button that
    /// shows more where the list is.
    func more(_ more: Assertions.More, _ name: String, _ ask: @escaping () -> Void) -> NSView {
        let said = small(more.said)
        register(said, "\(name).said")
        return row([said, button(more.label, name) { [weak self] in
            ask()
            self?.rebuild(keepScroll: true)
        }])
    }

    /// Small text that wraps at the console's width, or at `width`.
    func smallWrapping(_ text: String, width: CGFloat? = nil) -> NSTextField {
        let label = wrapping(text)
        if let width {
            label.preferredMaxLayoutWidth = width
            label.isSelectable = false
        }
        label.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        label.textColor = .secondaryLabelColor
        return label
    }

    /// Lets `view` give way, its text cut short at the end, so that a
    /// long line does not push its row past the console's edge.
    func shrinks(_ view: NSControl) {
        view.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        view.cell?.lineBreakMode = .byTruncatingTail
        view.cell?.truncatesLastVisibleLine = true
        if view.toolTip == nil { view.toolTip = (view as? NSButton)?.title ?? (view as? NSTextField)?.stringValue }
    }

    /// A row of a title, what is said of it under, and a button.
    func row2(_ title: NSView, _ detail: NSView, _ action: NSView) -> NSView {
        let column = NSStackView(views: [title, detail])
        column.orientation = .vertical
        column.alignment = .leading
        column.spacing = 2
        return row([column, action])
    }

    // MARK: The census

    /// Runs `then` with a census of the folder that is done: the last
    /// one, or one taken now.
    func withCensus(saying: String, _ then: @escaping (UInt64) -> Void) {
        if let censusID, let census, census.done, !census.cancelled {
            then(censusID)
            return
        }
        say(saying)
        takeCensus(then: then)
    }

    /// Takes a census of the folder, in place of the one it had.
    func takeCensus(then: ((UInt64) -> Void)? = nil) {
        if let censusID { workspace.cancelCensus(censusID) }
        do {
            censusID = try workspace.startCensus()
            census = Assertions.Census(phase: "reading")
        } catch {
            censusID = nil
            say("The census could not be taken: \(error)")
            return
        }
        waysAsked = [:]
        if let then { afterCensus.append(then) }
        rebuild(keepScroll: true)
        if censusTimer == nil {
            censusTimer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.pollCensus() }
            }
        }
    }

    /// Asks how the census is getting on, and says it in place; once
    /// done, draws it, once, and runs what waited.
    func pollCensus() {
        guard let censusID, let found = try? workspace.pollCensus(censusID) else {
            stopCensusTimer()
            afterCensus = []
            return
        }
        guard found.done || found.cancelled else {
            // Said where it is, without drawing the page again.
            census?.files = found.files
            census?.read = found.read
            census?.phase = found.phase
            censusSaid?.stringValue = found.said
            onSay(found.said)
            return
        }
        census = found
        stopCensusTimer()
        rebuild(keepScroll: true)
        let waiting = afterCensus
        afterCensus = []
        if !found.cancelled {
            for then in waiting { then(censusID) }
        }
    }

    private func stopCensusTimer() {
        censusTimer?.invalidate()
        censusTimer = nil
    }

    /// Does not return until the census under way is done, and what
    /// waited for it has run. For tests.
    public func finishCensus() throws {
        guard let censusID else { return }
        try workspace.waitForCensus(censusID)
        pollCensus()
    }

    /// Lets go of the census, and of what is read off the main thread:
    /// the tab is going.
    func stop() {
        stopCapabilities()
        stopCensusTimer()
        afterCensus = []
        if let censusID { workspace.cancelCensus(censusID) }
        censusID = nil
        gateReads += 1
        gateTimer?.invalidate()
        gateTimer = nil
    }

    private func censusViews() -> [NSView] {
        var views: [NSView] = [heading("Find the Ways", size: 14)]
        let working = census?.working ?? false
        if let census, census.done, !census.cancelled {
            let said = note(census.said)
            register(said, "census.said")
            views.append(said)
            for (index, problem) in census.problems.enumerated() {
                let line = smallWrapping(problem)
                line.textColor = .systemOrange
                register(line, "census.problem.\(index)")
                views.append(line)
            }
            views.append(button("Find Them Again", "census.take") { [weak self] in self?.takeCensus() })
        } else {
            views.append(note(working
                ? "How this folder does each thing today."
                : "How does this folder do each thing today? A census lists every place it encrypts, hashes a password, "
                + "opens a connection, and the rest. Choose the one way, and what is there already is accepted as "
                + "debt, so the gate blocks only what is new."))
            let take = button("Find the Ways", "census.take") { [weak self] in self?.takeCensus() }
            take.isEnabled = !working
            take.keyEquivalent = working ? "" : "\r"
            var parts: [NSView] = [take]
            if working {
                let spinner = NSProgressIndicator()
                spinner.style = .spinning
                spinner.controlSize = .small
                spinner.startAnimation(nil)
                censusSpinner = spinner
                parts.append(spinner)
            }
            if let census, working || census.cancelled {
                let said = small(census.said)
                register(said, "census.progress")
                censusSaid = said
                parts.append(said)
            }
            views.append(row(parts))
        }
        return views
    }

    /// A family of the census, and as many of its ways as are asked for.
    private func familyViews(_ family: Assertions.Family, number: Int) -> [NSView] {
        var views: [NSView] = []
        let width = contentWidth - 200
        do {
            let key = "census.\(number)"
            let open = !folded.contains(family.kind)
            let title = button("\(open ? "\u{25BE}" : "\u{25B8}") \(family.heading)", key) { [weak self] in
                guard let self else { return }
                if open { folded.insert(family.kind) } else { folded.remove(family.kind) }
                rebuild(keepScroll: true)
            }
            title.isBordered = false
            title.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
            let counts = smallWrapping(Assertions.soft("\(family.countsReadAs)\(Assertions.dot)calls \(family.called)"), width: contentWidth - 260)
            register(counts, "\(key).counts")
            views.append(row([title, counts]))
            guard open else { return views }
            let paged = Assertions.paged(family.ways.count, asked: waysAsked[family.kind] ?? 0)
            for (index, way) in family.ways.prefix(paged.shown).enumerated() {
                let go = ClickLabel(Assertions.soft(way.name), wraps: true, width: width) { [weak self] in
                    if let jump = way.jump { self?.onGo(jump.file, Int(jump.at.line)) }
                }
                var tip = "\(way.title)\nCalled from:\n" + way.callerSites.map(\.said).joined(separator: "\n")
                if way.callers > way.callerSites.count { tip += "\n..." }
                go.toolTip = tip
                register(go, "\(key).way.\(index)")
                let file = smallWrapping(Assertions.soft(way.fileSaid), width: width)
                register(file, "\(key).way.\(index).file")
                let detail = smallWrapping(Assertions.soft(way.detail), width: width)
                register(detail, "\(key).way.\(index).detail")
                let choose = button("Make This the One Way", "\(key).way.\(index).choose") { [weak self] in
                    self?.makeOneWay(kind: family.kind, places: [way.place])
                }
                views.append(row([column([go, file, detail]), choose]))
            }
            if let more = paged.more {
                views.append(self.more(more, "\(key).more") { [weak self] in self?.waysAsked[family.kind, default: 0] += 1 })
            }
        }
        return views
    }

    /// Views one under another, close.
    func column(_ views: [NSView]) -> NSStackView {
        let column = NSStackView(views: views)
        column.orientation = .vertical
        column.alignment = .leading
        column.spacing = 2
        return column
    }

    /// Make This the One Way: shows what would be written and what it
    /// would break, and on the person's word writes it and accepts what
    /// breaks it today as debt.
    func makeOneWay(kind: String, places: [String]) {
        withCensus(saying: "Taking a census to see what it would break") { [weak self] census in
            self?.propose(census: census, kind: kind, places: places)
        }
    }

    private func propose(census: UInt64, kind: String, places: [String]) {
        let proposal: Assertions.Proposal
        do {
            proposal = try workspace.propose(census: census, kind: kind, places: places)
        } catch {
            tell("It cannot be made the one way", "\(error)")
            return
        }
        let confirm = proposal.confirm()
        guard confirm.canWrite, confirmProposal(confirm) else { return }
        do {
            try workspace.editFlowConfig(proposal.edits.map(FlowConfig.Edit.raw))
        } catch {
            tell("Not written", "\(error)")
            return
        }
        var said = "\(proposal.name) is written"
        let accepts = proposal.accepts()
        if !accepts.isEmpty {
            do {
                let answer = try workspace.accept(accepts, why: Assertions.whyBefore, by: who)
                said += ". " + Assertions.acceptedSaid(written: answer.written ?? 0, waitsForSeal: answer.waitsForSeal)
            } catch {
                tell("The assertion is written, and its breaks were not accepted", "\(error)")
            }
        }
        message = said
        reload()
        onChanged()
        afterWrite()
    }

    // MARK: Make This the Sanctioned Way

    /// Asks what `function` of `file` is the one way to do, and writes
    /// it: a family it calls, as Make This the One Way does, or a mark
    /// of the person's words and the form to finish.
    public func sanction(file: String, function: Assertions.Function) {
        withCensus(saying: "Looking at what \(function.last) calls, to ask what it is the one way to do") { [weak self] _ in
            self?.askWhatItIs(file: file, function: function)
        }
    }

    private func askWhatItIs(file: String, function: Assertions.Function) {
        guard let census else { return }
        let offered = Assertions.sanctions(census, file: file, function: function)
        let body = offered.isEmpty
            ? "What is it the one way to do? It calls nothing the packs know as a family, so say it in your own words. The function is marked, and you say what must go through it."
            : "What is it the one way to do? Choose what it calls, and calls of that anywhere else will break the assertion; or say it in your own words."
        guard let answer = askSanction("Make \(function.last) the Sanctioned Way", body, offered.map(\.title)) else { return }
        switch answer {
        case let .family(index) where offered.indices.contains(index):
            makeOneWay(kind: offered[index].kind, places: [offered[index].place])
        case .family:
            return
        case let .words(words):
            guard let own = Assertions.ownWords(file: file, function: function, words: words) else {
                say("Not marked: say in a word or two what it is the one way to do")
                return
            }
            do {
                try workspace.editFlowConfig([own.edit])
            } catch {
                tell("Not marked", "\(error)")
                return
            }
            reload()
            onChanged()
            show(.requirements)
            openForm("new", own.draft)
            say("\(function.last) is marked as \(own.kind). Say what must go through it, and Add")
            readStands()
        }
    }

    // MARK: The gate and the seal

    private func gateStrip() -> [NSView] {
        var views: [NSView] = [heading("The Gate", size: 14), note(
            "The gate refuses a commit that newly breaks an assertion, whatever makes it. The seal is your signature "
                + "over the assertions: a change to them counts only once you approve it."
        )]
        let strip = gate.strip()
        let mark = gate == .unknown ? "" : strip.ok ? "\u{2713} " : "\u{26A0}\u{FE0E} "
        let title = NSTextField(labelWithString: mark + strip.title)
        title.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
        title.textColor = gate == .unknown || strip.ok ? .labelColor : .systemOrange
        register(title, "gate.title")
        var buttons: [NSView] = [title]
        if let install = strip.install {
            buttons.append(button(install, "gate.install") { [weak self] in self?.installGate() })
        }
        if strip.check {
            buttons.append(button("Check Them Now", "gate.check") { [weak self] in self?.checkRound() })
        }
        if strip.uninstall {
            buttons.append(button("Uninstall", "gate.uninstall") { [weak self] in self?.uninstallGate() })
        }
        views.append(row(buttons))
        if !strip.lines.isEmpty {
            let lines = smallWrapping(strip.lines.joined(separator: "\n"))
            register(lines, "gate.lines")
            views.append(lines)
        }
        for (index, commit) in strip.unchecked.enumerated() {
            let line = small(commit)
            line.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
            register(line, "gate.unchecked.\(index)")
            views.append(line)
        }

        let sealed = seal.strip()
        let sealMark = seal == .unknown ? "" : sealed.start && sealed.ok ? "\u{24D8} " : sealed.ok ? "\u{2713} " : "\u{26A0}\u{FE0E} "
        let sealTitle = NSTextField(labelWithString: sealMark + sealed.title)
        sealTitle.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
        sealTitle.textColor = seal == .unknown || sealed.ok ? (sealed.start ? .secondaryLabelColor : .labelColor) : .systemOrange
        register(sealTitle, "seal.title")
        var sealButtons: [NSView] = [sealTitle]
        if sealed.approve { sealButtons.append(button("Approve", "seal.approve") { [weak self] in self?.sealNow(starting: false) }) }
        if sealed.start { sealButtons.append(button("Start Sealing", "seal.start") { [weak self] in self?.sealNow(starting: true) }) }
        views.append(row(sealButtons))
        for (index, line) in sealed.lines.enumerated() {
            let said = smallWrapping((line.weaker ? "\u{26A0}\u{FE0E} " : "") + line.text)
            if line.weaker { said.textColor = .systemOrange }
            register(said, "seal.line.\(index)")
            views.append(said)
        }
        // Nothing of the strip runs twice at once.
        for case let control as NSButton in (buttons + sealButtons) {
            control.isEnabled = !gateBusy
        }
        return views
    }

    /// Reads how the gate and the seal stand, and git's name, off the
    /// main thread. A later read wins over an earlier one still running.
    func readStands() {
        guard let helper else {
            let why = "drift-check is not in this app: the gate is read by the one in drift.app (Contents/Helpers)"
            gate = .failed(why)
            seal = .failed(why)
            rebuild(keepScroll: true)
            return
        }
        gateReads += 1
        let read = gateReads
        let root = workspace.root
        let inbox = gateInbox
        started()
        DispatchQueue.global(qos: .userInitiated).async { [gateWork] in
            let gate = helper.status(of: root)
            let seal = helper.seal(of: root)
            let name = Assertions.gitConfig("user.name", in: root, environment: helper.environment)
            inbox.put(.stands(read: read, gate: gate, seal: seal, name: name))
            gateWork.leave()
        }
    }

    /// Runs the gate's program with `arguments` off the main thread, the
    /// strip's buttons off meanwhile; then `then` with what it came to,
    /// and the gate and seal read again.
    private func runGate(_ arguments: [String], saying: String, then: @escaping (Assertions.Ran, Assertions.Seal) -> Void) {
        guard let helper else {
            tell("The gate cannot be reached", "drift-check is not in this app.")
            return
        }
        gateBusy = true
        say(saying)
        let root = workspace.root
        gateRuns += 1
        let run = gateRuns
        gateThen[run] = then
        let inbox = gateInbox
        started()
        DispatchQueue.global(qos: .userInitiated).async { [gateWork] in
            let ran = helper.run(arguments, in: root)
            inbox.put(.ran(run: run, ran, seal: helper.seal(of: root)))
            gateWork.leave()
        }
    }

    /// Something is set going off the main thread: what it comes to is
    /// looked for on it until it is in.
    private func started() {
        gateWork.enter()
        gateOutstanding += 1
        if gateTimer == nil {
            gateTimer = Timer.scheduledTimer(withTimeInterval: 0.05, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.takeInGateWork() }
            }
        }
    }

    /// Takes in what came back from off the main thread.
    func takeInGateWork() {
        for arrived in gateInbox.take() {
            gateOutstanding -= 1
            switch arrived {
            case let .stands(read, gate, seal, name):
                guard read == gateReads else { continue }
                self.gate = gate
                self.seal = seal
                gitName = name
                if section == .requirements { rebuild(keepScroll: true) }
            case let .ran(run, ran, seal):
                gateBusy = false
                gateThen.removeValue(forKey: run)?(ran, seal)
                readStands()
                rebuild(keepScroll: true)
            }
        }
        if gateOutstanding <= 0 {
            gateTimer?.invalidate()
            gateTimer = nil
        }
    }

    /// Does not return until what the strip set going is over, and taken
    /// in. For tests.
    public func finishGateWork() {
        while gateOutstanding > 0 {
            gateWork.wait()
            takeInGateWork()
        }
    }

    /// What Install names in the hooks: the drift command where it is
    /// installed, so that they outlive an update; else the app's own
    /// program, said.
    static func installProgram(app appPath: String) -> Assertions.GateProgram {
        let path = (ProcessInfo.processInfo.environment["PATH"] ?? "") + ":/opt/homebrew/bin:/usr/local/bin"
        return Assertions.gateProgram(app: appPath, home: NSHomeDirectory(), searchPath: path) { file in
            guard FileManager.default.fileExists(atPath: file) else { return nil }
            return URL(fileURLWithPath: file).resolvingSymlinksInPath().path
        }
    }

    func installGate() {
        let program = gateProgram()
        guard let path = program.path else {
            tell("The gate cannot be installed", program.said ?? Assertions.noGateProgram)
            return
        }
        runGate(["gate", "install", "--program", path], saying: "Installing the gate") { [weak self] ran, _ in
            guard let self else { return }
            if ran.exit == 0 {
                let said = "The gate is installed: a commit that newly breaks an assertion is refused here"
                say(program.said.map { "\(said). \($0)" } ?? said)
            } else {
                say("")
                tell("The gate was not installed", ran.why)
            }
        }
    }

    func uninstallGate() {
        guard confirmUninstall() else { return }
        runGate(["gate", "uninstall"], saying: "Taking the gate out") { [weak self] ran, _ in
            guard let self else { return }
            if ran.exit == 0 {
                say("The gate is taken out: nothing holds a commit here")
            } else {
                say("")
                tell("The gate was not taken out", ran.why)
            }
        }
    }

    func checkRound() {
        runGate(["gate", "check-unchecked", "--json"], saying: "Checking the commits that went round the gate") { [weak self] ran, _ in
            guard let self else { return }
            guard let checked = Assertions.checkedRound(ran) else {
                say("")
                tell("The commits could not be checked", ran.why)
                return
            }
            say(checked.said)
            if !checked.failing.isEmpty { tell("What the check said", checked.failing.joined(separator: "\n\n")) }
        }
    }

    func sealNow(starting: Bool) {
        var arguments = ["gate", "seal"]
        if starting {
            arguments.append("--init")
            if let email = Assertions.gitConfig("user.email", in: workspace.root, environment: helper?.environment ?? [:]) { arguments += ["--identity", email] }
        }
        arguments.append("--yes")
        let owners = workspace.path(of: ".drift/owners")
        let hadOwners = FileManager.default.fileExists(atPath: owners)
        let saying = starting ? "Starting to seal: your key may ask for you" : "Sealing: your key may ask for you"
        runGate(arguments, saying: saying) { [weak self] ran, after in
            guard let self else { return }
            // The words come from the seal as it now stands.
            let wrote = !hadOwners && FileManager.default.fileExists(atPath: owners)
            switch Assertions.sealed(ran, starting: starting, after: after, owners: wrote) {
            case let .done(said, warning):
                say(said)
                if let warning { tell("Sealed, with a key that asks nothing", warning) }
            case let .failed(heading, body):
                say("")
                tell(heading, body)
            }
        }
    }

    // MARK: Asking, in the app

    static func alert(_ heading: String, _ body: String) {
        let alert = NSAlert()
        alert.messageText = heading
        alert.informativeText = body
        alert.runModal()
    }

    static func ask(_ heading: String, _ body: String, placeholder: String, button: String) -> String? {
        let alert = askAlert(heading, body, placeholder: placeholder, button: button)
        let field = alert.accessoryView as? NSTextField
        return alert.runModal() == .alertFirstButtonReturn ? field?.stringValue : nil
    }

    static func askAlert(_ heading: String, _ body: String, placeholder: String, button: String) -> NSAlert {
        let alert = NSAlert()
        alert.messageText = heading
        alert.informativeText = body
        let field = NSTextField(frame: NSRect(x: 0, y: 0, width: 320, height: 24))
        field.placeholderString = placeholder
        alert.accessoryView = field
        alert.addButton(withTitle: button)
        alert.addButton(withTitle: "Cancel")
        alert.window.initialFirstResponder = field
        return alert
    }

    static func confirmUninstall() -> Bool {
        let alert = NSAlert()
        alert.messageText = "Uninstall the Gate?"
        alert.informativeText = "Its three hooks are taken out, and any that were there before are put back. Commits here are no longer held to the assertions. The ledger of what was checked stays."
        alert.addButton(withTitle: "Uninstall").hasDestructiveAction = true
        alert.addButton(withTitle: "Cancel")
        return alert.runModal() == .alertFirstButtonReturn
    }

    static func choose(_ files: [String]) -> String? {
        let alert = NSAlert()
        alert.messageText = "Which file may make the calls"
        let popup = NSPopUpButton(frame: NSRect(x: 0, y: 0, width: 360, height: 26), pullsDown: false)
        popup.addItems(withTitles: files)
        alert.accessoryView = popup
        alert.addButton(withTitle: "Add")
        alert.addButton(withTitle: "Cancel")
        return alert.runModal() == .alertFirstButtonReturn ? popup.titleOfSelectedItem : nil
    }

    /// A monospace text to read and select, scrolling past `most`.
    private static func text(_ text: String, most: CGFloat) -> NSScrollView {
        let font = NSFont.monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
        let lines = CGFloat(max(text.split(separator: "\n", omittingEmptySubsequences: false).count, 1))
        let height = min(lines * ceil(font.ascender - font.descender + font.leading + 2) + 12, most)
        let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: 600, height: height))
        scroll.hasVerticalScroller = true
        scroll.borderType = .bezelBorder
        let view = NSTextView(frame: NSRect(origin: .zero, size: scroll.contentSize))
        view.isEditable = false
        view.font = font
        view.string = text
        view.isVerticallyResizable = true
        view.autoresizingMask = [.width]
        view.textContainerInset = NSSize(width: 4, height: 4)
        scroll.documentView = view
        scroll.translatesAutoresizingMaskIntoConstraints = false
        scroll.widthAnchor.constraint(equalToConstant: 600).isActive = true
        scroll.heightAnchor.constraint(equalToConstant: height).isActive = true
        return scroll
    }

    /// The calls that break a proposal, each on two lines (what is called,
    /// then where, dimmed), five tall and scrolling past that.
    private static func breakList(_ breaks: [Assertions.ConfirmBreak]) -> NSScrollView {
        let font = NSFont.systemFont(ofSize: NSFont.smallSystemFontSize)
        let what: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: NSColor.labelColor]
        let place: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: NSColor.secondaryLabelColor]
        let text = NSMutableAttributedString()
        for (index, broken) in breaks.enumerated() {
            if index > 0 { text.append(NSAttributedString(string: "\n", attributes: what)) }
            text.append(NSAttributedString(string: broken.what + "\n", attributes: what))
            text.append(NSAttributedString(string: broken.place, attributes: place))
        }
        let line = ceil(font.ascender - font.descender + font.leading) + 1
        let height = min(CGFloat(breaks.count) * 2 * line, 5 * 2 * line) + 12
        let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: 600, height: height))
        scroll.hasVerticalScroller = true
        scroll.borderType = .bezelBorder
        let view = NSTextView(frame: NSRect(origin: .zero, size: scroll.contentSize))
        view.isEditable = false
        view.textStorage?.setAttributedString(text)
        view.isVerticallyResizable = true
        view.autoresizingMask = [.width]
        view.textContainerInset = NSSize(width: 4, height: 4)
        view.textContainer?.lineBreakMode = .byTruncatingMiddle
        view.toolTip = breaks.map(\.line).joined(separator: "\n")
        view.setAccessibilityIdentifier("confirm.breaks")
        scroll.documentView = view
        scroll.translatesAutoresizingMaskIntoConstraints = false
        scroll.widthAnchor.constraint(equalToConstant: 600).isActive = true
        scroll.heightAnchor.constraint(equalToConstant: height).isActive = true
        return scroll
    }

    static func confirm(_ confirm: Assertions.Confirm) -> Bool {
        confirmAlert(confirm).runModal() == .alertFirstButtonReturn
    }

    static func confirmAlert(_ confirm: Assertions.Confirm) -> NSAlert {
        let alert = NSAlert()
        alert.messageText = confirm.heading
        alert.informativeText = confirm.body
        var parts: [NSView] = []
        if !confirm.written.isEmpty {
            parts.append(NSTextField(labelWithString: "This is written to .drift/flow.toml:"))
            parts.append(text(confirm.written, most: 190))
        }
        let debt = NSTextField(wrappingLabelWithString: confirm.debt)
        debt.preferredMaxLayoutWidth = 600
        debt.widthAnchor.constraint(equalToConstant: 600).isActive = true
        parts.append(debt)
        if !confirm.parts.isEmpty { parts.append(breakList(confirm.parts)) }
        let stack = NSStackView(views: parts)
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 6
        stack.layoutSubtreeIfNeeded()
        stack.frame = NSRect(x: 0, y: 0, width: 600, height: stack.fittingSize.height)
        alert.accessoryView = stack
        alert.addButton(withTitle: confirm.button)
        alert.addButton(withTitle: "Cancel")
        return alert
    }

    static func askSanction(_ heading: String, _ body: String, _ titles: [String]) -> SanctionAnswer? {
        let alert = NSAlert()
        alert.messageText = heading
        alert.informativeText = body
        let own = "Something else, in my own words"
        let popup = NSPopUpButton(frame: NSRect(x: 0, y: 0, width: 420, height: 26), pullsDown: false)
        popup.addItems(withTitles: titles + [own])
        let words = NSTextField(frame: NSRect(x: 0, y: 0, width: 420, height: 24))
        words.placeholderString = "check the login"
        words.isHidden = !titles.isEmpty
        let shown = SettingsAction { _ in words.isHidden = popup.indexOfSelectedItem < titles.count }
        popup.target = shown
        popup.action = #selector(SettingsAction.fire(_:))
        let stack = NSStackView(views: titles.isEmpty ? [words] : [popup, words])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.frame = NSRect(x: 0, y: 0, width: 420, height: titles.isEmpty ? 26 : 58)
        alert.accessoryView = stack
        alert.addButton(withTitle: "Continue")
        alert.addButton(withTitle: "Cancel")
        let answer = withExtendedLifetime(shown) { alert.runModal() }
        guard answer == .alertFirstButtonReturn else { return nil }
        return popup.indexOfSelectedItem < titles.count && !titles.isEmpty ? .family(popup.indexOfSelectedItem) : .words(words.stringValue)
    }
}

/// What the gate's program came to off the main thread, until the main
/// thread takes it in.
final class GateInbox: @unchecked Sendable {
    enum Arrived: Sendable {
        case stands(read: Int, gate: Assertions.Gate, seal: Assertions.Seal, name: String?)
        case ran(run: Int, Assertions.Ran, seal: Assertions.Seal)
    }

    private let lock = NSLock()
    private var items: [Arrived] = []

    func put(_ item: Arrived) {
        lock.withLock { items.append(item) }
    }

    func take() -> [Arrived] {
        lock.withLock {
            defer { items = [] }
            return items
        }
    }
}
