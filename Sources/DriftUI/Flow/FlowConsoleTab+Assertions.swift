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
        var views: [NSView] = [standCard(config, goes: false), panes(config)]
        switch pane {
        case .assertions: views += assertionsPane(config)
        case .accepted: views += acceptedPart(checked: checked())
        case .ways:
            views += part("census", key: censusDrawn) { censusViews() }
            if let census, census.done, !census.cancelled {
                // Each family a part of its own: Show More draws only its own.
                // Those with a standard chosen have left what there is to
                // do: they come after the rest, under a heading, shut.
                let listed = Assertions.listed(census.families, requirements: config.requirements)
                let done = listed.count { $0.chosen != nil }
                for one in listed {
                    if one.chosen != nil, one.number == listed.first(where: { $0.chosen != nil })?.number {
                        views += part("census.done", key: done) {
                            let said = heading(Assertions.alreadyStandardized(done), size: NSFont.systemFontSize)
                            register(said, "census.done")
                            return [said]
                        }
                    }
                    let key: [AnyHashable] = [censusDrawn, unfolded.contains(one.family.kind), calleesAll.contains(one.family.kind), waysAsked[one.family.kind] ?? 0, one.chosen]
                    views += part("census.\(one.number)", key: key) {
                        [card { familyViews(one.family, number: one.number, chosen: one.chosen) }]
                    }
                }
            }
        }
        return views
    }

    /// Shows `pane` of the Assertions page.
    public func show(pane: Assertions.Pane) {
        guard pane != self.pane else { return }
        self.pane = pane
        if section == .requirements { rebuild(keepScroll: true) }
    }

    /// The page's parts, to choose between, each with how many it lists.
    private func panes(_ config: FlowConfig) -> NSView {
        let all = Assertions.Pane.allCases
        let counts: [Assertions.Pane: Int?] = [
            .assertions: config.requirements.count, .accepted: acceptedCount(),
            // What there is still to choose: a family with its standard chosen is done.
            .ways: census.flatMap {
                $0.done && !$0.cancelled ? Assertions.toChoose($0.families, requirements: config.requirements) : nil
            },
        ]
        let chose = keep { [weak self] sender in
            guard let control = sender as? NSSegmentedControl, all.indices.contains(control.selectedSegment) else { return }
            self?.show(pane: all[control.selectedSegment])
        }
        let control = NSSegmentedControl(
            labels: all.map { $0.tab(counts[$0] ?? nil) }, trackingMode: .selectOne, target: chose,
            action: #selector(SettingsAction.fire(_:))
        )
        control.selectedSegment = all.firstIndex(of: pane) ?? 0
        control.setAccessibilityLabel("Parts of the Rules page")
        register(control, "requirements.panes")
        return control
    }

    /// How many breaks the folder's file accepts: counted when the file
    /// changes, not at every draw.
    private func acceptedCount() -> Int {
        let text = try? String(contentsOfFile: workspace.path(of: ".drift/accepted.toml"), encoding: .utf8)
        if text != acceptedCounted.text {
            acceptedCounted = (text, text.flatMap { try? Assertions.readAccepted($0).count } ?? 0)
        }
        return acceptedCounted.count
    }

    /// The folder's assertions, each a row, and the form that writes one
    /// once it is asked for.
    private func assertionsPane(_ config: FlowConfig) -> [NSView] {
        var views: [NSView] = []
        let add = button("Add a Rule", "requirements.add") { [weak self] in self?.openForm("new", Assertions.Draft()) }
        if config.requirements.isEmpty, formKey == nil {
            let stand = Assertions.summary([], checked: nil)
            views.append(card {
                let find = button("Standardize", "census.take") { [weak self] in
                    self?.pane = .ways
                    self?.takeCensus()
                }
                primary(find)
                return [heading(stand.title, size: 14), note(stand.detail ?? ""), row([find, add])]
            })
        } else {
            views.append(add)
        }
        if formKey == "new", let draft { views.append(card { form(draft, config: config, was: nil) }) }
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
        for (index, requirement) in config.requirements.enumerated() {
            views.append(card { assertion(requirement, index: index, config: config, checked: checked) })
        }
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

    /// An assertion's row: how it stands, its name and what it says, and
    /// what can be done with it; what is under it (what it says where it
    /// is broken, and each break) shows when there is something to do
    /// about it, or on asking.
    private func assertion(_ requirement: FlowConfig.Requirement, index: Int, config: FlowConfig, checked: ArchRules.Progress?) -> [NSView] {
        let key = "requirement.\(index)"
        let stands = Assertions.standing(requirement, checked: checked)
        let rows = Assertions.breakRows(checked, name: requirement.name)
        let editing = formKey == requirement.name
        let message = requirement.message.flatMap { $0.isEmpty ? nil : $0 }
        let under = !rows.isEmpty || message != nil || requirement.capability != nil
        let open = editing || (rowsOpen[requirement.name] ?? Assertions.opensAtFirst(stands))
        let tone: Assertions.Tone = !stands.unknown.isEmpty || stands.broken > 0 ? .attention : stands.checked ? .good : .unknown
        let name = NSTextField(labelWithString: requirement.name)
        name.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
        name.lineBreakMode = .byTruncatingTail
        name.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        register(name, "\(key).name")
        let standing = small(stands.said)
        if stands.broken > 0 { standing.textColor = .systemRed }
        register(standing, "\(key).standing")
        // One over a capability is chosen, added to, and let go of
        // under Capabilities: here it is read, not edited.
        let action: NSButton
        if let capability = requirement.capability {
            action = button("Show in Capabilities", "\(key).capability") { [weak self] in self?.showCapability(capability) }
        } else {
            action = button(editing ? "Close" : "Edit", "\(key).edit") { [weak self] in
                guard let self else { return }
                if editing { closeForm() } else { openForm(requirement.name, Assertions.Draft(requirement)) }
            }
        }
        action.controlSize = .small
        var left: [NSView] = [icon(tone), name, standing]
        if under, !editing {
            let toggle = disclosure(open ? "Hide" : Assertions.underSaid(rows.count), open: open, "\(key).toggle") { [weak self] in
                self?.rowsOpen[requirement.name] = !open
            }
            left.append(toggle)
        }
        var views: [NSView] = [spread(left, [action])]
        let sentence = wrapping(requirement.sentence)
        sentence.textColor = .secondaryLabelColor
        register(sentence, "\(key).sentence")
        views.append(sentence)
        if editing, let draft {
            views.append(separator())
            views += form(draft, config: config, was: requirement.name)
        }
        guard open else { return views }
        if requirement.capability != nil {
            let held = small("Enforced over a capability: chosen, added to, and let go of under Capabilities")
            register(held, "\(key).held")
            views.append(held)
        }
        if let message { views.append(small("Says: \(message)")) }
        if !rows.isEmpty { views.append(separator()) }
        for (number, broken) in rows.prefix(Assertions.breaksShown).enumerated() {
            let mark = switch broken.state {
            case .broken: "\u{26A0}\u{FE0E}"
            case .notSure: "?"
            case .accepted: "\u{2713}"
            }
            let go = ClickLabel("\(mark)  \(Assertions.soft(broken.detail))   \(broken.title)", wraps: true, width: contentWidth - 100) { [weak self] in
                self?.onGo(broken.file, Int(broken.at.line))
            }
            let menu = NSMenu()
            menu.addItem(DesktopMenuItem("Open Location") { [weak go] in go?.onClick?() })
            menu.addItem(DesktopMenuItem("Copy Location") {
                DesktopMenuItem.copyText("\(broken.file):\(broken.at.line + 1):\(broken.at.column + 1)")
            })
            menu.addItem(DesktopMenuItem("Copy Rule") { DesktopMenuItem.copyText(requirement.sentence) })
            let uses = checked?.broken.first {
                $0.file == broken.file && $0.at == broken.at && $0.requirement == requirement.name
            }?.capability?.uses ?? []
            if let sample = uses.first(where: { !$0.said.isEmpty }) {
                menu.addItem(DesktopMenuItem("Copy Approved Call") { DesktopMenuItem.copyText(sample.said) })
            }
            if let sample = uses.first(where: { $0.file != nil && ($0.line ?? 0) > 0 }),
               let path = sample.file, let line = sample.line,
               !path.contains(":"), !path.contains("\\"), !path.contains("\0"),
               path.components(separatedBy: "/").allSatisfy({ !["", ".", ".."].contains($0) }) {
                menu.addItem(DesktopMenuItem("Open Approved Example") { [weak self] in self?.onGo(path, line - 1) })
            }
            menu.addItem(.separator())
            menu.addItem(DesktopMenuItem("Recheck Rules") { [weak go] in
                guard go?.window?.isKeyWindow == true else { return }
                NSApp.sendAction(#selector(EditorWindowController.checkArchitectureRules(_:)), to: nil, from: go)
            })
            let repair = NSStackView()
            repair.orientation = .vertical
            repair.alignment = .leading
            repair.isHidden = true
            go.menu = menu
            go.textColor = broken.state == .broken ? .systemRed : .secondaryLabelColor
            go.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            register(go, "\(key).break.\(number)")
            var parts: [NSView] = [go]
            if let id = broken.fingerprint, broken.state == .broken,
               uses.contains(where: { $0.file != nil && ($0.line ?? 0) > 0 }) {
                let name = "\(key).break.\(number).preview"
                let show = { [weak self, weak repair] in
                    guard let self, let repair else { return }
                    self.previewRepair(id, in: repair, name: name)
                }
                menu.addItem(DesktopMenuItem("Preview Fix and Check") { show() })
                let preview = button("Preview Fix", name, show)
                preview.controlSize = .small
                parts.append(preview)
            }
            if let accept = broken.accept {
                let accepts = button("Allow...", "\(key).break.\(number).accept") { [weak self] in
                    self?.accept(accept, said: "\(broken.detail): \(broken.title)")
                }
                accepts.controlSize = .small
                parts.append(accepts)
            }
            views.append(row(parts))
            views.append(repair)
        }
        if rows.count > Assertions.breaksShown {
            let more = small("and \(rows.count - Assertions.breaksShown) more: Flow > Check Rules lists every one")
            register(more, "\(key).more")
            views.append(more)
        }
        return views
    }

    private func previewRepair(_ id: String, in box: NSStackView, name: String) {
        for child in box.arrangedSubviews { child.removeFromSuperview() }
        box.isHidden = false
        let status = smallWrapping("Checking proposed line…")
        let dismiss = button("Dismiss", "\(name).dismiss") { [weak box] in box?.isHidden = true }
        box.addArrangedSubview(row([status, dismiss]))
        do {
            let (check, change) = try workspace.previewRepair(id)
            let lines: [(String, NSColor)] = [
                ("− " + change.before, .systemRed), ("+ " + change.after, .systemGreen),
                ("\(change.approved):\(change.definition + 1)  " + change.example, .labelColor),
            ]
            for (text, color) in lines {
                let line = smallWrapping(text)
                line.isSelectable = true
                line.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
                line.textColor = color
                box.addArrangedSubview(line)
            }
            box.addArrangedSubview(smallWrapping("Review imports and arguments. No file has changed."))
            box.addArrangedSubview(button("Copy Proposed Line", "\(name).copy") {
                DesktopMenuItem.copyText(change.after)
            })
            Task { @MainActor [weak self, weak box, weak status] in
                do {
                    while true {
                        try await Task.sleep(for: .milliseconds(100))
                        guard let status, status.window != nil, box?.isHidden == false else {
                            try? check.cancel()
                            return
                        }
                        let result = try check.poll()
                        if !result.done {
                            status.stringValue = "Checking \(result.read) of \(result.files) files…"
                            continue
                        }
                        status.stringValue = switch result.verification {
                        case "cleared": "Finding cleared in preview"
                        case "reported": "Rule still reported in this file"
                        default: result.problems.first ?? "Preview check incomplete. Recheck rules."
                        }
                        self?.onSay(status.stringValue)
                        return
                    }
                } catch {
                    status?.stringValue = String(describing: error)
                }
            }
        } catch {
            status.stringValue = String(describing: error)
        }
    }

    // MARK: The form

    func openForm(_ key: String, _ draft: Assertions.Draft) {
        formKey = key
        self.draft = draft
        preview = nil
        formTouched = false
        pane = .assertions
        rebuild(keepScroll: true)
    }

    func closeForm() {
        formKey = nil
        draft = nil
        preview = nil
        formTouched = false
        rebuild(keepScroll: true)
    }

    /// Changes the draft and what follows it, in place: what is being
    /// typed keeps the keyboard.
    private func change(_ change: (inout Assertions.Draft) -> Void) {
        guard var draft else { return }
        change(&draft)
        self.draft = draft
        preview = nil
        formTouched = true
        refreshForm()
    }

    /// Changes the draft and draws the form again: for what changes its
    /// rows.
    private func changeAndDraw(_ change: (inout Assertions.Draft) -> Void) {
        guard var draft else { return }
        change(&draft)
        self.draft = draft
        preview = nil
        formTouched = true
        rebuild(keepScroll: true)
    }

    private func refreshForm() {
        guard let draft, let config else { return }
        readsAs?.stringValue = draft.sentence
        let problems = draft.problems(config, was: formKey == "new" ? nil : formKey)
        problemsLabel?.stringValue = problemsSaid(problems)
        problemsLabel?.textColor = formTouched ? .systemOrange : .secondaryLabelColor
        problemsLabel?.isHidden = problems.isEmpty
        saveButton?.isEnabled = problems.isEmpty
    }

    /// What the form says is missing: quietly until something was typed
    /// in it, as warnings after.
    private func problemsSaid(_ problems: [String]) -> String {
        formTouched ? problems.map { "\u{26A0}\u{FE0E} \($0)" }.joined(separator: "\n") : Assertions.stillNeeded(problems)
    }

    private func form(_ draft: Assertions.Draft, config: FlowConfig, was: String?) -> [NSView] {
        let label = formLabel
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
            return [row([label(""), box]), row([label(""), smallWrapping(about, width: contentWidth - 190)])]
        }

        var views: [NSView] = [heading(was == nil ? "New Rule" : "Edit \(was ?? "")", size: 14)]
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
        views.append(row([label(""), smallWrapping(draft.kind.about, width: contentWidth - 190)]))
        switch draft.kind {
        case .through:
            views.append(row([label("Paths from"), chooser("source", draft.from, "from") { $0.from = $1 }]))
            views.append(row([label("To"), chooser("sink", draft.to, "to") { $0.to = $1 }]))
            views.append(row([label("Pass"), chooser("mark", draft.through, "through") { $0.through = $1 }]))
            views += byValue("What reaches the sink came out of the mark: db.save(encrypt(row)). Off, a call of the mark on the way is enough.")
        case .everyWrite:
            views.append(row([label("Every call of"), chooser("sink", draft.to, "to") { $0.to = $1 }]))
            let none = Assertions.Choice(value: "", title: "No mark: only what is written out")
            views.append(row([label("Is handed what this made"), chooser("mark", draft.through, "through", first: none) { $0.through = $1 }]))
            views += byValue("The call is handed what the mark made: db.save(encrypt(row)). Off, a call of the mark above it is enough.")
        case .noPath:
            views.append(row([label("No path from"), chooser("source", draft.from, "from") { $0.from = $1 }]))
            views.append(row([label("To"), chooser("sink", draft.to, "to") { $0.to = $1 }]))
        case .onlyHere:
            views.append(row([label("Calls of"), chooser("calls", draft.calls, "calls") { $0.calls = $1 }]))
            for (index, place) in draft.onlyIn.enumerated() {
                let named = NSTextField(labelWithString: place)
                register(named, "requirement.form.place.\(index)")
                views.append(row([
                    label(index == 0 ? "Only in" : ""), named, small(place.contains("::") ? "Only in this function" : "Anywhere in these files"),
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
            views.append(row([label(draft.onlyIn.isEmpty ? "Only in" : ""), entry, addFile]))
        }
        views.append(row([
            label("Say where it is violated"),
            field(draft.message, "message", width: 320, hint: "Optional: what to use instead") { $0.message = $1 },
        ]))
        let reads = wrapping(draft.sentence)
        register(reads, "requirement.form.reads_as")
        readsAs = reads
        views.append(row([label("Reads as"), reads]))
        let problems = draft.problems(config, was: was)
        let problemsSaid = wrapping(problemsSaid(problems))
        problemsSaid.textColor = formTouched ? .systemOrange : .secondaryLabelColor
        problemsSaid.isHidden = problems.isEmpty
        register(problemsSaid, "requirement.form.problems")
        problemsLabel = problemsSaid
        views.append(problemsSaid)
        var buttons: [NSView] = []
        if let was {
            let remove = button("Remove", "requirement.form.remove") { [weak self] in self?.removeAssertion(was) }
            remove.hasDestructiveAction = true
            buttons.append(remove)
        }
        if draft.kind == .onlyHere {
            let preview = button("What Would This Violate?", "requirement.form.preview") { [weak self] in self?.previewDraft() }
            preview.isEnabled = !(census?.working ?? false)
            buttons.append(preview)
        }
        let save = button(was == nil ? "Add" : "Save", "requirement.form.save") { [weak self] in self?.saveDraft() }
        save.keyEquivalent = "\r"
        primary(save)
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
        seal.seals ? ". This waits for sign-off" : ""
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
        withCensus(saying: "Scanning to see what it would violate") { [weak self] census in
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
            let said = wrapping("What it would violate: \(error)")
            said.textColor = .systemOrange
            register(said, "requirement.form.preview.said")
            return [said]
        case let .success(proposal):
            if let problem = proposal.problem {
                let said = wrapping("What it would violate: \(problem)")
                said.textColor = .systemOrange
                register(said, "requirement.form.preview.said")
                return [said]
            }
            let n = proposal.breaks.count
            let said = label("What it would violate: " + (n == 0
                    ? "Nothing today: every call is inside the places (\(proposal.allowed) of them)"
                    : n == 1 ? "1 call today, which you can allow as an exception once it is saved"
                    : "\(n) calls today, which you can allow as an exception once it is saved"))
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
        let body = "\(said)\n\nAn allowed exception never blocks a commit. It is written to .drift/accepted.toml with your name and the reason, for whoever reads it next. Why is it allowed?"
        guard let why = askReason(body) else { return }
        guard !why.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            say("Not allowed: a violation is allowed with a reason")
            return
        }
        do {
            let answer = try workspace.accept([broken], why: why, by: who)
            message = Assertions.acceptedSaid(written: answer.written ?? 0, waitsForSeal: answer.waitsForSeal)
        } catch {
            tell("Not allowed", "\(error)")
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
        let about = note(
            "Violations someone said are known, in .drift/accepted.toml: exceptions to fix over time. An allowed exception never blocks. "
                + "Remove one and the commit check blocks it again."
        )
        let entries: [Assertions.AcceptedEntry]
        do {
            entries = try Assertions.readAccepted(text ?? "")
        } catch {
            let said = wrapping(".drift/accepted.toml cannot be read: \(error). Until it is fixed by hand, nothing is allowed.")
            said.textColor = .systemOrange
            register(said, "accepted.problem")
            return [about, said]
        }
        guard !entries.isEmpty else {
            let none = note("Nothing is allowed: every violation blocks.")
            register(none, "accepted.none")
            return [about, none]
        }
        let rows = Assertions.acceptedRows(entries, checked: checked)
        let paged = Assertions.paged(rows.count, asked: acceptedAsked, less: nil)
        return [about, card {
            var views: [NSView] = []
            for (index, row) in rows.prefix(paged.shown).enumerated() {
                if index > 0 { views.append(separator()) }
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
                remove.controlSize = .small
                views.append(spread([column([go, detail])], [remove]))
            }
            if let more = paged.more {
                views.append(separator())
                views.append(self.more(more, "accepted.more") { [weak self] in self?.acceptedAsked += 1 })
            }
            return views
        }]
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
            say("The scan could not be run: \(error)")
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
        var views: [NSView] = []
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
            let again = button("Scan Again", "census.take") { [weak self] in self?.takeCensus() }
            again.controlSize = .small
            views.append(again)
        } else {
            views.append(note(working
                ? "How this folder does each thing today."
                : "Scan this folder and choose a shared helper. Preview which new calls would be blocked. For a sample rule, run drift check --demo in Terminal. Run drift check --start for a suggestion here."))
            let take = button("Standardize", "census.take") { [weak self] in self?.takeCensus() }
            take.isEnabled = !working
            take.keyEquivalent = working ? "" : "\r"
            if !working { primary(take) }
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
    private func familyViews(_ family: Assertions.Family, number: Int, chosen: Assertions.Chosen?) -> [NSView] {
        var views: [NSView] = []
        let width = contentWidth - 200
        do {
            let key = "census.\(number)"
            // Shut until asked for: a line says it, and what is under it waits.
            let open = unfolded.contains(family.kind)
            let title = button("\(open ? "\u{25BE}" : "\u{25B8}") \(family.heading)", key) { [weak self] in
                guard let self else { return }
                if open { unfolded.remove(family.kind) } else { unfolded.insert(family.kind) }
                rebuild(keepScroll: true)
            }
            title.isBordered = false
            title.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
            title.setContentCompressionResistancePriority(.required, for: .horizontal)
            let counts = small(Assertions.soft(family.summary))
            register(counts, "\(key).counts")
            shrinks(counts)
            let head = row([title, counts])
            head.widthAnchor.constraint(lessThanOrEqualToConstant: contentWidth).isActive = true
            views.append(head)
            guard open || chosen != nil else { return views }
            if let chosen {
                let said = smallWrapping(Assertions.soft(chosen.said), width: width)
                register(said, "\(key).chosen")
                var again: [NSView] = []
                if !chosen.byCapability {
                    let stop = button("Choose Again", "\(key).chosen.stop") { [weak self] in self?.removeAssertion(chosen.requirement) }
                    stop.controlSize = .small
                    again.append(stop)
                }
                views.append(spread([row([icon(.good), said])], again))
                // Which way it is says so above: its ways are there to read when asked for.
                guard open else { return views }
                views.append(separator())
            }
            if chosen == nil { views.append(separator()) }
            views += calleeViews(family, key: key)
            views.append(separator())
            let ways = sectionHeading(Assertions.waysHeading(family))
            register(ways, "\(key).ways")
            views.append(ways)
            let paged = Assertions.paged(family.ways.count, asked: waysAsked[family.kind] ?? 0)
            for (index, way) in family.ways.prefix(paged.shown).enumerated() {
                let go = ClickLabel(Assertions.soft(way.name), wraps: true, width: width - 60) { [weak self] in
                    if let jump = way.jump { self?.onGo(jump.file, Int(jump.at.line)) }
                }
                var tip = "\(way.title)\nCalled from:\n" + way.callerSites.map(\.said).joined(separator: "\n")
                if way.callers > way.callerSites.count { tip += "\n..." }
                go.toolTip = tip
                register(go, "\(key).way.\(index)")
                let file = smallWrapping(Assertions.soft(way.fileSaid), width: width - 60)
                register(file, "\(key).way.\(index).file")
                let detail = smallWrapping(Assertions.soft(way.detail), width: width - 60)
                register(detail, "\(key).way.\(index).detail")
                // Offered only while no way of the family is chosen.
                var beside: [NSView] = []
                if let chosen {
                    if chosen.isChosen(way) {
                        let isOne = small(Assertions.theOneWay)
                        register(isOne, "\(key).way.\(index).is")
                        beside = [icon(.good), isOne]
                    }
                } else {
                    let choose = button("Make This the Standard", "\(key).way.\(index).choose") { [weak self] in
                        self?.makeOneWay(kind: family.kind, places: [way.place])
                    }
                    choose.controlSize = .small
                    beside = [choose]
                }
                if index > 0 { views.append(separator()) }
                views.append(spread([column([go, file, detail])], beside))
            }
            if let more = paged.more {
                views.append(self.more(more, "\(key).more") { [weak self] in self?.waysAsked[family.kind, default: 0] += 1 })
            }
        }
        return views
    }

    /// What heads a part of an open family: small, and not dim.
    private func sectionHeading(_ text: String) -> NSTextField {
        let label = NSTextField(labelWithString: text)
        label.font = .systemFont(ofSize: NSFont.smallSystemFontSize, weight: .semibold)
        return label
    }

    /// What an open family calls: a table of each call and how often,
    /// the most called first, a few until all are asked for; and the
    /// capability it is read as.
    private func calleeViews(_ family: Assertions.Family, key: String) -> [NSView] {
        var views: [NSView] = []
        if let readAs = family.readAs {
            let said = small(readAs)
            register(said, "\(key).readAs")
            views.append(said)
        }
        let calls = Assertions.calleeRows(family, all: calleesAll.contains(family.kind))
        guard !calls.rows.isEmpty else { return views }
        let heading = sectionHeading(Assertions.whatItCalls(family))
        register(heading, "\(key).callees")
        views.append(heading)
        let digits = NSFont.monospacedDigitSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
        let rows: [[NSView]] = calls.rows.enumerated().map { index, callee in
            let name = NSTextField(labelWithString: Assertions.soft(callee.said))
            name.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
            name.lineBreakMode = .byTruncatingMiddle
            name.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            name.toolTip = callee.said
            register(name, "\(key).callee.\(index)")
            let count = NSTextField(labelWithString: "\(callee.calls)")
            count.font = digits
            count.textColor = .secondaryLabelColor
            count.setContentCompressionResistancePriority(.required, for: .horizontal)
            register(count, "\(key).callee.\(index).calls")
            return [name, count]
        }
        let grid = NSGridView(views: rows)
        grid.rowSpacing = 3
        grid.columnSpacing = 24
        grid.column(at: 1).xPlacement = .trailing
        grid.rowAlignment = .firstBaseline
        // As wide as its longest name, the counts beside them.
        grid.setContentHuggingPriority(.defaultHigh, for: .horizontal)
        grid.widthAnchor.constraint(lessThanOrEqualToConstant: contentWidth).isActive = true
        views.append(grid)
        if let toggle = calls.toggle {
            let more = button(toggle, "\(key).callees.more") { [weak self] in
                guard let self else { return }
                if calleesAll.contains(family.kind) { calleesAll.remove(family.kind) } else { calleesAll.insert(family.kind) }
                rebuild(keepScroll: true)
            }
            more.controlSize = .small
            views.append(more)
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
        withCensus(saying: "Scanning to see what it would violate") { [weak self] census in
            self?.propose(census: census, kind: kind, places: places)
        }
    }

    private func propose(census: UInt64, kind: String, places: [String]) {
        let proposal: Assertions.Proposal
        do {
            proposal = try workspace.propose(census: census, kind: kind, places: places)
        } catch {
            tell("It cannot be made the standard way", "\(error)")
            return
        }
        let confirm = proposal.confirm()
        guard confirm.canWrite, confirmProposal?(confirm) ?? Self.confirm(confirm) else { return }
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
                tell("The rule is written, and its violations were not allowed", "\(error)")
            }
        }
        message = said
        // Its standard chosen, the family is shut until asked for.
        unfolded.remove(kind)
        // Where the assertion just written is.
        pane = .assertions
        reload()
        onChanged()
        afterWrite()
    }

    // MARK: Make This the Sanctioned Way

    /// Asks what `function` of `file` is the one way to do, and writes
    /// it: a family it calls, as Make This the One Way does, or a mark
    /// of the person's words and the form to finish.
    public func sanction(file: String, function: Assertions.Function) {
        withCensus(saying: "Looking at what \(function.last) calls, to ask what it is the standard way to do") { [weak self] _ in
            self?.askWhatItIs(file: file, function: function)
        }
    }

    private func askWhatItIs(file: String, function: Assertions.Function) {
        guard let census else { return }
        let offered = Assertions.sanctions(census, file: file, function: function)
        let body = offered.isEmpty
            ? "What is it the standard way to do? It calls nothing the packs know as a family, so say it in your own words. The function is marked, and you say what must go through it."
            : "What is it the standard way to do? Choose what it calls, and calls of that anywhere else will violate the rule; or say it in your own words."
        guard let answer = askSanction("Make \(function.last) the Standard Way", body, offered.map(\.title)) else { return }
        switch answer {
        case let .family(index) where offered.indices.contains(index):
            makeOneWay(kind: offered[index].kind, places: [offered[index].place])
        case .family:
            return
        case let .words(words):
            guard let own = Assertions.ownWords(file: file, function: function, words: words) else {
                say("Not marked: say in a word or two what it is the standard way to do")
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

    /// How things stand, at the top of the page: the gate, the seal and
    /// the assertions, each a row with its mark, one sentence, and what
    /// can be done; the rest of what each says under Details, shown by
    /// itself only where something wants doing. `goes`: with a button
    /// that goes to the Assertions page, for the Overview.
    func standCard(_ config: FlowConfig, goes: Bool) -> NSView {
        card {
            let strip = gate.strip()
            let sealed = seal.strip()
            var controls: [NSButton] = []
            // The one thing to press, if anything wants doing.
            var pressed = false
            @MainActor func action(_ title: String, _ name: String, first: Bool = false, _ run: @escaping () -> Void) -> NSButton {
                let button = button(title, name, run)
                if first, !pressed {
                    primary(button)
                    pressed = true
                }
                controls.append(button)
                return button
            }
            var sealButtons: [NSView] = []
            if sealed.approve { sealButtons.append(action("Sign Off", "seal.approve", first: true) { [weak self] in self?.sealNow(starting: false) }) }
            var gateButtons: [NSView] = []
            if let install = strip.install {
                gateButtons.append(action(install, "gate.install", first: true) { [weak self] in self?.installGate() })
            }
            if strip.check {
                gateButtons.append(action("Check Them Now", "gate.check", first: true) { [weak self] in self?.checkRound() })
            }
            if strip.uninstall {
                gateButtons.append(action("Turn Off Commit Check", "gate.uninstall") { [weak self] in self?.uninstallGate() })
            }
            if sealed.start { sealButtons.append(action("Start Signing Off", "seal.start") { [weak self] in self?.sealNow(starting: true) }) }

            var views: [NSView] = []
            // The gate.
            let gateOpen = detailsOpen["gate"] ?? (strip.tone == .attention)
            var gateUnder: [NSView] = []
            if !strip.details.isEmpty {
                gateButtons.insert(disclosure("Details", open: gateOpen, "gate.details") { [weak self] in self?.detailsOpen["gate"] = !gateOpen }, at: 0)
                if gateOpen {
                    let lines = smallWrapping(strip.details.joined(separator: "\n"))
                    register(lines, "gate.lines")
                    gateUnder.append(lines)
                }
            }
            views.append(stand(strip.tone, strip.title, strip.summary, "gate", gateButtons))
            for (index, notice) in strip.notices.enumerated() {
                let said = smallWrapping(notice, width: contentWidth - 30)
                said.textColor = .systemOrange
                register(said, "gate.notice.\(index)")
                views.append(row([icon(.attention), said]))
            }
            for (index, commit) in strip.unchecked.enumerated() {
                let line = small(commit)
                line.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
                register(line, "gate.unchecked.\(index)")
                views.append(line)
            }
            views += gateUnder
            views.append(separator())
            // The seal.
            let sealOpen = detailsOpen["seal"] ?? (sealed.tone == .attention)
            var sealUnder: [NSView] = []
            if !sealed.details.isEmpty {
                sealButtons.insert(disclosure("Details", open: sealOpen, "seal.details") { [weak self] in self?.detailsOpen["seal"] = !sealOpen }, at: 0)
                if sealOpen {
                    for (index, line) in sealed.details.enumerated() {
                        let said = smallWrapping((line.weaker ? "\u{26A0}\u{FE0E} " : "") + line.text)
                        if line.weaker { said.textColor = .systemOrange }
                        register(said, "seal.line.\(index)")
                        sealUnder.append(said)
                    }
                }
            }
            views.append(stand(sealed.tone, sealed.title, sealed.summary, "seal", sealButtons))
            views += sealUnder
            views.append(separator())
            // The assertions.
            let all = Assertions.summary(config.requirements, checked: checked())
            var go: [NSView] = []
            if goes {
                let open = button("Open Rules", "overview.requirements") { [weak self] in self?.show(.requirements) }
                open.controlSize = .small
                go.append(open)
            }
            views.append(stand(all.tone, all.title, all.detail, "stand.assertions", go))
            // Nothing of the strip runs twice at once.
            for control in controls { control.isEnabled = !gateBusy }
            return views
        }
    }

    /// The least room for the words of a row with buttons beside them.
    private static let standTextWidth: CGFloat = 260

    /// One row of how things stand: its mark, what it is in bold with a
    /// sentence under it, and what can be done at its end; or, where
    /// that would leave the words too little room, under them.
    private func stand(_ tone: Assertions.Tone, _ title: String, _ summary: String?, _ name: String, _ buttons: [NSView]) -> NSView {
        for case let button as NSButton in buttons where button.isBordered { button.controlSize = .small }
        let gap: CGFloat = 8
        let mark = icon(tone)
        let room = contentWidth - mark.fittingSize.width - gap
        let taken = buttons.reduce(0) { $0 + $1.fittingSize.width + gap }
        // Beside the words there is a gap, and the space that gives way.
        let beside = room - taken - gap
        let stacks = !buttons.isEmpty && beside < Self.standTextWidth
        let width = stacks || buttons.isEmpty ? room - gap : beside
        let titled = NSTextField(wrappingLabelWithString: title)
        titled.isSelectable = false
        titled.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
        titled.preferredMaxLayoutWidth = width
        register(titled, "\(name).title")
        var lines: [NSView] = [titled]
        if let summary, !summary.isEmpty {
            let said = smallWrapping(summary, width: width)
            register(said, "\(name).summary")
            lines.append(said)
        }
        guard stacks else { return spread([mark, column(lines)], buttons, alignment: .top) }
        guard taken <= room else {
            // Not even a row of them fits under the words: one under
            // another, from the edge.
            let whole = column([spread([mark, column(lines)], [], alignment: .top)] + buttons)
            whole.spacing = 6
            return whole
        }
        let words = column(lines + [row(buttons)])
        words.setCustomSpacing(6, after: lines[lines.count - 1])
        return spread([mark, words], [], alignment: .top)
    }

    /// Reads how the gate and the seal stand, and git's name, off the
    /// main thread. A later read wins over an earlier one still running.
    func readStands() {
        guard let helper else {
            let why = "drift-check is not in this app: the commit check is read by the one in drift.app (Contents/Helpers)"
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
            tell("The commit check cannot be reached", "drift-check is not in this app.")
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
                if section == .requirements || section == .overview { rebuild(keepScroll: true) }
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
        return Assertions.gateProgram(app: appPath, home: NSHomeDirectory(), searchPath: path, resolve: { file in
            guard FileManager.default.fileExists(atPath: file) else { return nil }
            return URL(fileURLWithPath: file).resolvingSymlinksInPath().path
        }, runsGate: { Assertions.runsGate($0) })
    }

    func installGate() {
        let program = gateProgram()
        guard let path = program.path else {
            tell("The commit check cannot be turned on", program.said ?? Assertions.noGateProgram)
            return
        }
        runGate(["gate", "install", "--program", path], saying: "Turning on the commit check") { [weak self] ran, _ in
            guard let self else { return }
            if ran.exit == 0 {
                let said = "The commit check is on: a commit that newly violates a rule is refused here"
                say(program.said.map { "\(said). \($0)" } ?? said)
            } else {
                say("")
                tell("The commit check was not turned on", ran.why)
            }
        }
    }

    func uninstallGate() {
        guard confirmUninstall() else { return }
        runGate(["gate", "uninstall"], saying: "Turning off the commit check") { [weak self] ran, _ in
            guard let self else { return }
            if ran.exit == 0 {
                say("The commit check is off: nothing checks a commit here")
            } else {
                say("")
                tell("The commit check was not turned off", ran.why)
            }
        }
    }

    func checkRound() {
        runGate(["gate", "check-unchecked", "--json"], saying: "Checking the commits that went around the commit check") { [weak self] ran, _ in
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
        let saying = starting ? "Starting to sign off: your key may ask for you" : "Signing off: your key may ask for you"
        runGate(arguments, saying: saying) { [weak self] ran, after in
            guard let self else { return }
            // The words come from the seal as it now stands.
            let wrote = !hadOwners && FileManager.default.fileExists(atPath: owners)
            switch Assertions.sealed(ran, starting: starting, after: after, owners: wrote) {
            case let .done(said, warning):
                say(said)
                if let warning { tell("Signed off, with a key that asks nothing", warning) }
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
        alert.messageText = "Turn Off the Commit Check?"
        alert.informativeText = "Its three hooks are taken out, and any that were there before are put back. Commits here are no longer held to the rules. The ledger of what was checked stays."
        alert.addButton(withTitle: "Turn Off").hasDestructiveAction = true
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
