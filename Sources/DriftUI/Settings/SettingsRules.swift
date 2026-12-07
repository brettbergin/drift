import AppKit
import DriftCore

// The Architecture Rules category of the Settings window: a folder's
// marks and requirements (`[[mark]]` and `[[require]]` in its
// `.drift/flow.toml`, docs/flow.md), a row for each, to change, take
// out, and add to.
//
// Like everything in the window, a change waits in the draft until
// Apply, and is then made to the file as it is at that moment
// (`ArchRuleEdit`): what was written there by hand stays. What can be
// chosen for a requirement's ends is what the folder's catalog looks
// for; how many paths break each is what a window's check last found.
// Both are asked of whoever opened the window, and neither is needed
// to change a rule.

extension SettingsWindowController {
    /// The file the category changes: the shown folder's own rules.
    private var rulesFile: SettingsFile? {
        projectFolder.map { .projectFlow(folder: $0) }
    }

    /// What a requirement of the shown folder can be from, to, and
    /// through, with what waits for Apply taken in.
    private var ruleChoices: ArchRuleEdit.Choices {
        guard let folder = projectFolder, let file = rulesFile else { return ArchRuleEdit.choices(catalog: nil, text: "") }
        if catalogs[folder] == nil, let asked = flowCatalog?(folder) { catalogs[folder] = asked }
        return ArchRuleEdit.choices(catalog: catalogs[folder], text: text(of: file))
    }

    func architectureViews() -> [NSView] {
        guard let folder = projectFolder, let file = rulesFile else {
            let none = note("No folder is open in the window in front. Open a folder, and its architecture rules are here.")
            register(none, as: "architecture.none")
            return [none]
        }
        let text = text(of: file)
        ruleMarks = ArchRuleEdit.marks(in: text)
        ruleRequirements = ArchRuleEdit.requirements(in: text)
        let choices = ruleChoices

        let standing = NSTextField(wrappingLabelWithString: "")
        standing.preferredMaxLayoutWidth = 560
        standing.font = .systemFont(ofSize: NSFont.systemFontSize, weight: .medium)
        register(standing, as: "architecture.standing")
        let problems = note("")
        problems.textColor = .systemOrange
        register(problems, as: "architecture.problems")

        var views: [NSView] = [folderChooser(named: "architecture.folder"), standing, problems]
        views += [
            heading("Marks"),
            note(
                "A mark says what calls of some names are for, in a word: calls of require_login are for auth. "
                    + "Names are written with commas between; *.require_login is the name called on anything. "
                    + "A requirement below names a mark by that word, or by the mark's own name."
            ),
        ]
        if !ruleMarks.isEmpty { views.append(marksGrid(file: file, kinds: choices.marks.kinds)) }
        views.append(button("Add Mark", named: "architecture.mark.add") { [weak self] in self?.addMark(to: file) })

        views += [
            heading("Requirements"),
            note(
                "A requirement is about the paths, by calls, from some sources to some sinks. With a mark to pass, every "
                    + "such path must pass it before it goes on; with none, there must be no such path at all. It is by "
                    + "calls and not by values: a mark on the way is passed whether or not it checks what goes by."
            ),
        ]
        for index in ruleRequirements.indices { views.append(requirementGrid(index, file: file, choices: choices)) }
        views.append(button("Add Requirement", named: "architecture.require.add") { [weak self] in
            self?.addRequirement(to: file)
        })

        let url = URL(fileURLWithPath: folder, isDirectory: true).appendingPathComponent(FlowRules.file)
        views += [
            note(
                "Kept in the folder's .drift/flow.toml, which can still be written by hand: only what you change here is "
                    + "written over, on Apply. A mark's query, and the folder's own sources and sinks, are written there."
            ),
            button("Open flow.toml", named: "architecture.open_flow") { [weak self] in self?.onOpenFile?(url) },
        ]
        refreshRuleStanding()
        return views
    }

    // MARK: Marks

    private func field(_ text: String, width: CGFloat, hint: String, named name: String, _ typed: @escaping (String) -> Void) -> NSTextField {
        let field = NSTextField(string: text)
        field.placeholderString = hint
        field.widthAnchor.constraint(equalToConstant: width).isActive = true
        let action = keep(SettingsAction { sender in
            guard let field = sender as? NSTextField else { return }
            typed(field.stringValue.trimmingCharacters(in: .whitespaces))
        })
        field.target = action
        field.action = #selector(SettingsAction.fire(_:))
        field.cell?.sendsActionOnEndEditing = true
        register(field, as: name)
        return field
    }

    private func small(_ text: String) -> NSTextField {
        let label = NSTextField(labelWithString: text)
        label.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        label.textColor = .secondaryLabelColor
        return label
    }

    /// A row for each mark: its name, what it is for, the names whose
    /// calls it is of, and a button that takes it out.
    private func marksGrid(file: SettingsFile, kinds: [String]) -> NSView {
        let grid = NSGridView(numberOfColumns: 4, rows: 0)
        grid.rowSpacing = 6
        grid.columnSpacing = 8
        grid.rowAlignment = .firstBaseline
        grid.addRow(with: [small("Name"), small("For"), small("Calls of"), NSGridCell.emptyContentView])
        for (index, mark) in ruleMarks.enumerated() {
            let id = "architecture.mark.\(index)"
            let name = field(mark.name, width: 170, hint: "Login check", named: id + ".name") { [weak self] typed in
                self?.changeMark(index, in: file) { $0.name = typed }
            }
            let kind = NSComboBox(string: mark.kind)
            kind.addItems(withObjectValues: kinds)
            kind.completes = true
            kind.placeholderString = "auth"
            kind.widthAnchor.constraint(equalToConstant: 110).isActive = true
            let chose = keep(SettingsAction { [weak self] sender in
                guard let box = sender as? NSComboBox else { return }
                let typed = box.stringValue.trimmingCharacters(in: .whitespaces)
                self?.changeMark(index, in: file) { $0.kind = typed }
            })
            kind.target = chose
            kind.action = #selector(SettingsAction.fire(_:))
            kind.cell?.sendsActionOnEndEditing = true
            register(kind, as: id + ".kind")
            let symbols = field(
                mark.symbols.joined(separator: ", "), width: 220,
                hint: mark.hasQuery ? "found by a query, in flow.toml" : "require_login, *.require_login", named: id + ".symbols"
            ) { [weak self] typed in
                let names = typed.split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
                self?.changeMark(index, in: file) { $0.symbols = names }
            }
            let remove = button("Remove", named: id + ".remove") { [weak self] in
                guard let self, ruleMarks.indices.contains(index) else { return }
                make(.removeMark(ruleMarks[index]), in: file)
                rebuildPane()
            }
            remove.controlSize = .small
            grid.addRow(with: [name, kind, symbols, remove])
        }
        return grid
    }

    private func changeMark(_ index: Int, in file: SettingsFile, _ change: (inout ArchRuleEdit.Mark) -> Void) {
        guard ruleMarks.indices.contains(index) else { return }
        let was = ruleMarks[index]
        var now = was
        change(&now)
        guard now != was else { return }
        ruleMarks[index] = now
        make(.changeMark(was: was, to: now), in: file)
        // What a path can be required to pass has changed with it.
        refreshRuleChoices()
        refreshRuleStanding()
    }

    private func addMark(to file: SettingsFile) {
        window?.makeFirstResponder(nil)
        let name = ArchRuleEdit.newName("New mark", among: ruleMarks.map(\.name))
        make(.addMark(ArchRuleEdit.Mark(name: name, kind: "auth", symbols: [])), in: file)
        rebuildPane()
    }

    // MARK: Requirements

    /// What a pop-up of a requirement's end offers: `first`, then the
    /// kinds, then the rules' names under a line. What the requirement
    /// says is listed too if it is none of them, so that showing it
    /// changes nothing.
    private func fill(
        _ popup: NSPopUpButton, first: [(value: String, title: String)], from named: ArchRuleEdit.Choices.Named, on current: String
    ) {
        popup.removeAllItems()
        func add(_ value: String, _ title: String) {
            popup.addItem(withTitle: title)
            popup.lastItem?.representedObject = value
        }
        for item in first { add(item.value, item.title) }
        for kind in named.kinds { add(kind, kind) }
        if !named.names.isEmpty {
            popup.menu?.addItem(.separator())
            for name in named.names { add(name, name) }
        }
        let values = popup.itemArray.map { $0.representedObject as? String }
        if !values.contains(current) { add(current, "\(current) (not known)") }
        popup.selectItem(at: popup.itemArray.firstIndex { $0.representedObject as? String == current } ?? 0)
    }

    private static let anySource = [(value: "*", title: "Any source")]
    private static let anySink = [(value: "*", title: "Any sink")]
    private static let marksFirst = [(value: "", title: "No mark: no such path may go"), (value: "*", title: "Any mark")]

    private func popup(named name: String, _ chosen: @escaping (String) -> Void) -> NSPopUpButton {
        let popup = NSPopUpButton()
        let action = keep(SettingsAction { sender in
            guard let value = (sender as? NSPopUpButton)?.selectedItem?.representedObject as? String else { return }
            chosen(value)
        })
        popup.target = action
        popup.action = #selector(SettingsAction.fire(_:))
        popup.widthAnchor.constraint(lessThanOrEqualToConstant: 240).isActive = true
        register(popup, as: name)
        return popup
    }

    /// One requirement: its name, where its paths are from and to,
    /// what they are to pass, what to say where one does not, how many
    /// do not, and a button that takes it out.
    private func requirementGrid(_ index: Int, file: SettingsFile, choices: ArchRuleEdit.Choices) -> NSView {
        let requirement = ruleRequirements[index]
        let id = "architecture.require.\(index)"
        let name = field(requirement.name, width: 300, hint: "Handlers check the login before the database", named: id + ".name") {
            [weak self] typed in
            self?.changeRequirement(index, in: file) { $0.name = typed }
        }
        let standing = small("")
        register(standing, as: id + ".standing")
        let remove = button("Remove", named: id + ".remove") { [weak self] in
            guard let self, ruleRequirements.indices.contains(index) else { return }
            make(.removeRequirement(ruleRequirements[index]), in: file)
            rebuildPane()
        }
        remove.controlSize = .small

        let from = popup(named: id + ".from") { [weak self] value in self?.changeRequirement(index, in: file) { $0.from = value } }
        fill(from, first: Self.anySource, from: choices.sources, on: requirement.from)
        let to = popup(named: id + ".to") { [weak self] value in self?.changeRequirement(index, in: file) { $0.to = value } }
        fill(to, first: Self.anySink, from: choices.sinks, on: requirement.to)
        let through = popup(named: id + ".through") { [weak self] value in
            self?.changeRequirement(index, in: file) { $0.through = value.isEmpty ? nil : value }
        }
        fill(through, first: Self.marksFirst, from: choices.marks, on: requirement.through ?? "")
        let message = field(requirement.message ?? "", width: 300, hint: "call require_login first", named: id + ".message") {
            [weak self] typed in
            self?.changeRequirement(index, in: file) { $0.message = typed.isEmpty ? nil : typed }
        }

        let grid = NSGridView(numberOfColumns: 2, rows: 0)
        grid.rowSpacing = 6
        grid.columnSpacing = 8
        grid.column(at: 0).xPlacement = .trailing
        // The same in every requirement, so that they line up.
        grid.column(at: 0).width = 64
        grid.rowAlignment = .firstBaseline
        grid.addRow(with: [NSTextField(labelWithString: "Rule:"), row([name, remove, standing])])
        grid.addRow(with: [NSTextField(labelWithString: "From:"), row([from, NSTextField(labelWithString: "to"), to])])
        grid.addRow(with: [NSTextField(labelWithString: "Passing:"), through])
        grid.addRow(with: [NSTextField(labelWithString: "Say:"), message])
        return grid
    }

    private func changeRequirement(_ index: Int, in file: SettingsFile, _ change: (inout ArchRuleEdit.Requirement) -> Void) {
        guard ruleRequirements.indices.contains(index) else { return }
        let was = ruleRequirements[index]
        var now = was
        change(&now)
        guard now != was else { return }
        ruleRequirements[index] = now
        make(.changeRequirement(was: was, to: now), in: file)
        refreshRuleStanding()
    }

    private func addRequirement(to file: SettingsFile) {
        window?.makeFirstResponder(nil)
        let choices = ruleChoices
        let name = ArchRuleEdit.newName("New rule", among: ruleRequirements.map(\.name))
        make(.addRequirement(ArchRuleEdit.Requirement(
            name: name,
            from: choices.sources.kinds.contains("request") ? "request" : "*",
            to: choices.sinks.kinds.contains("sql") ? "sql" : "*",
            through: choices.marks.kinds.first
        )), in: file)
        rebuildPane()
    }

    // MARK: What changes without the pane being made again

    /// Fills each requirement's pop-ups again: a mark's name or what it
    /// is for was typed over, and they offer it.
    private func refreshRuleChoices() {
        let choices = ruleChoices
        for (index, requirement) in ruleRequirements.enumerated() {
            guard let popup = control("architecture.require.\(index).through") as? NSPopUpButton else { continue }
            fill(popup, first: Self.marksFirst, from: choices.marks, on: requirement.through ?? "")
        }
    }

    /// Says how the shown folder's rules stand, over the rows and
    /// beside each requirement, as a window's check last found them.
    func refreshRuleStanding() {
        guard selected == .architecture, let folder = projectFolder, let file = rulesFile else { return }
        let found = architectureFound?(folder)
        let waiting = draft.ruleChanges.contains { $0.file == file }
        (control("architecture.standing") as? NSTextField)?.stringValue = ArchRules.standing(
            of: found, requires: ArchRules.requires(in: store.read(file)), waiting: waiting
        )
        let problems = control("architecture.problems") as? NSTextField
        problems?.stringValue = (found?.problems ?? []).joined(separator: "\n")
        problems?.isHidden = found?.problems.isEmpty ?? true
        for (index, requirement) in ruleRequirements.enumerated() {
            let label = control("architecture.require.\(index).standing") as? NSTextField
            let said = ArchRules.standing(of: requirement.name, in: found)
            label?.stringValue = said
            label?.textColor = said.isEmpty || said == "holds" ? .secondaryLabelColor : .systemOrange
        }
    }

    /// A check of a folder's rules is over: if they are the ones
    /// shown, what is said of them is said again. Nothing typed is
    /// lost by it.
    public func architectureChecked() {
        refreshRuleStanding()
    }
}
