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
        if !config.requirements.isEmpty { views.append(heading("This Folder's", size: 14)) }
        for (index, requirement) in config.requirements.enumerated() {
            views += assertion(requirement, index: index, config: config, checked: checked)
        }
        views += censusViews()
        views += acceptedViews(checked: checked)
        return views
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
        var views: [NSView] = [row([
            name, standing,
            button(open ? "Close" : "Edit", "\(key).edit") { [weak self] in
                guard let self else { return }
                if open { closeForm() } else { openForm(requirement.name, Assertions.Draft(requirement)) }
            },
        ])]
        let sentence = wrapping(requirement.sentence)
        register(sentence, "\(key).sentence")
        views.append(sentence)
        if let message = requirement.message, !message.isEmpty { views.append(small("Says: \(message)")) }
        if open, let draft { views += form(draft, config: config, was: requirement.name) }
        for (number, broken) in Assertions.breakRows(checked, name: requirement.name).prefix(50).enumerated() {
            let mark = switch broken.state {
            case .broken: "\u{26A0}\u{FE0E}"
            case .notSure: "?"
            case .accepted: "\u{2713}"
            }
            let go = button("\(mark)  \(broken.detail)   \(broken.title)", "\(key).break.\(number)") { [weak self] in
                self?.onGo(broken.file, Int(broken.at.line))
            }
            go.isBordered = false
            go.alignment = .left
            go.contentTintColor = broken.state == .broken ? .systemRed : .secondaryLabelColor
            var parts: [NSView] = [go]
            if let accept = broken.accept {
                parts.append(button("Accept...", "\(key).break.\(number).accept") { [weak self] in
                    self?.accept(accept, said: "\(broken.detail): \(broken.title)")
                })
            }
            views.append(row(parts))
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
            buttons.append(button("What Would This Break?", "requirement.form.preview") { [weak self] in self?.previewDraft() })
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
            for (index, broken) in proposal.breaks.enumerated() {
                let go = button("\(broken.line)   \(broken.text)", "requirement.form.preview.\(index)") { [weak self] in
                    self?.onGo(broken.file, Int(broken.at.line))
                }
                go.isBordered = false
                go.alignment = .left
                go.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
                views.append(go)
            }
            return views
        }
    }

    // MARK: Accepting

    /// Who accepts: git's name in the folder, or the login name.
    private var who: String {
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

    private func acceptedViews(checked: ArchRules.Progress?) -> [NSView] {
        let path = workspace.path(of: ".drift/accepted.toml")
        guard let text = try? String(contentsOfFile: path, encoding: .utf8) else { return [] }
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
        for (index, row) in Assertions.acceptedRows(entries, checked: checked).enumerated() {
            let go = button(row.title, "accepted.\(index)") { [weak self] in
                if let jump = row.jump { self?.onGo(jump.file, Int(jump.line)) }
            }
            go.isBordered = false
            go.alignment = .left
            let detail = small(row.detail)
            register(detail, "accepted.\(index).detail")
            views.append(row2(go, detail, button("Remove", "accepted.\(index).remove") { [weak self] in
                self?.unaccept(row.fingerprint)
            }))
        }
        return views
    }

    /// A row of a title, what is said of it under, and a button.
    private func row2(_ title: NSView, _ detail: NSView, _ action: NSView) -> NSView {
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
            census = Assertions.Census()
        } catch {
            censusID = nil
            say("The census could not be taken: \(error)")
            return
        }
        if let then { afterCensus.append(then) }
        rebuild(keepScroll: true)
        if censusTimer == nil {
            censusTimer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.pollCensus() }
            }
        }
    }

    /// Asks how the census is getting on; once done, runs what waited.
    func pollCensus() {
        guard let censusID, let found = try? workspace.pollCensus(censusID) else {
            stopCensusTimer()
            afterCensus = []
            return
        }
        census = found
        guard found.done else {
            onSay(found.said)
            return
        }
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
        let running = census.map { !$0.done } ?? false
        if let census, census.done {
            let said = note(census.said)
            register(said, "census.said")
            views.append(said)
            let again = button("Find Them Again", "census.take") { [weak self] in self?.takeCensus() }
            views.append(again)
        } else {
            views.append(note(
                "How does this folder do each thing today? A census lists every place it encrypts, hashes a password, "
                    + "opens a connection, and the rest. Choose the one way, and what is there already is accepted as "
                    + "debt, so the gate blocks only what is new."
            ))
            let take = button(running ? (census?.said ?? "Reading") : "Find the Ways", "census.take") { [weak self] in self?.takeCensus() }
            take.isEnabled = !running
            take.keyEquivalent = running ? "" : "\r"
            views.append(take)
        }
        guard let census, census.done else { return views }
        for (number, family) in census.families.enumerated() {
            let key = "census.\(number)"
            let open = !folded.contains(family.kind)
            let title = button("\(open ? "\u{25BE}" : "\u{25B8}") \(family.heading)", key) { [weak self] in
                guard let self else { return }
                if open { folded.insert(family.kind) } else { folded.remove(family.kind) }
                rebuild(keepScroll: true)
            }
            title.isBordered = false
            title.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
            views.append(row([title, small("\(family.counts)\(Assertions.dot)calls \(family.called)")]))
            guard open else { continue }
            for (index, way) in family.ways.enumerated() {
                let go = button(way.title, "\(key).way.\(index)") { [weak self] in
                    if let jump = way.jump { self?.onGo(jump.file, Int(jump.at.line)) }
                }
                go.isBordered = false
                go.alignment = .left
                var tip = "Called from:\n" + way.callerSites.map(\.said).joined(separator: "\n")
                if way.callers > way.callerSites.count { tip += "\n..." }
                go.toolTip = tip
                let detail = small(way.detail)
                register(detail, "\(key).way.\(index).detail")
                views.append(row2(go, detail, button("Make This the One Way", "\(key).way.\(index).choose") { [weak self] in
                    self?.makeOneWay(kind: family.kind, places: [way.place])
                }))
            }
        }
        return views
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
            let lines = small(strip.lines.joined(separator: "\n"))
            lines.maximumNumberOfLines = 0
            lines.preferredMaxLayoutWidth = 640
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
            let said = small((line.weaker ? "\u{26A0}\u{FE0E} " : "") + line.text)
            said.maximumNumberOfLines = 0
            said.preferredMaxLayoutWidth = 640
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
        let alert = NSAlert()
        alert.messageText = heading
        alert.informativeText = body
        let field = NSTextField(frame: NSRect(x: 0, y: 0, width: 320, height: 24))
        field.placeholderString = placeholder
        alert.accessoryView = field
        alert.addButton(withTitle: button)
        alert.addButton(withTitle: "Cancel")
        alert.window.initialFirstResponder = field
        return alert.runModal() == .alertFirstButtonReturn ? field.stringValue : nil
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
        let view = NSTextView(frame: NSRect(x: 0, y: 0, width: 580, height: 60))
        view.string = text
        view.isEditable = false
        view.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
        view.sizeToFit()
        view.layoutManager?.ensureLayout(for: view.textContainer!)
        let height = min(max(view.layoutManager?.usedRect(for: view.textContainer!).height ?? 40, 20) + 8, most)
        let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: 580, height: height))
        scroll.documentView = view
        scroll.hasVerticalScroller = true
        scroll.borderType = .bezelBorder
        return scroll
    }

    static func confirm(_ confirm: Assertions.Confirm) -> Bool {
        let alert = NSAlert()
        alert.messageText = confirm.heading
        alert.informativeText = confirm.body
        var parts: [NSView] = []
        if !confirm.written.isEmpty {
            parts.append(NSTextField(labelWithString: "This is written to .drift/flow.toml:"))
            parts.append(text(confirm.written, most: 180))
        }
        parts.append(NSTextField(wrappingLabelWithString: confirm.debt))
        if !confirm.breaks.isEmpty { parts.append(text(confirm.breaks.joined(separator: "\n"), most: 180)) }
        let stack = NSStackView(views: parts)
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 6
        stack.frame = NSRect(x: 0, y: 0, width: 600, height: stack.fittingSize.height)
        alert.accessoryView = stack
        alert.addButton(withTitle: confirm.button)
        alert.addButton(withTitle: "Cancel")
        return alert.runModal() == .alertFirstButtonReturn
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
