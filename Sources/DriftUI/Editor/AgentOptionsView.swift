import AppKit
import DriftCore

/// One keyboard stop and one hit area for the label, current value and arrow.
@MainActor
final class AgentDisclosure: NSButton {
    private let label: NSTextField
    let value = NSTextField(wrappingLabelWithString: "")
    private let arrow = NSImageView()

    init(_ name: String) {
        label = NSTextField(labelWithString: name)
        super.init(frame: .zero)
        title = ""
        isBordered = false
        setButtonType(.momentaryChange)
        value.textColor = .secondaryLabelColor
        value.alignment = .right
        value.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        value.setContentHuggingPriority(.defaultLow, for: .horizontal)
        arrow.contentTintColor = .secondaryLabelColor
        let row = NSStackView(views: [label, value, arrow])
        row.distribution = .fill
        row.spacing = 6
        row.translatesAutoresizingMaskIntoConstraints = false
        addSubview(row)
        NSLayoutConstraint.activate([
            row.leadingAnchor.constraint(equalTo: leadingAnchor),
            row.trailingAnchor.constraint(equalTo: trailingAnchor),
            row.centerYAnchor.constraint(equalTo: centerYAnchor),
            heightAnchor.constraint(greaterThanOrEqualTo: row.heightAnchor, constant: 6),
            heightAnchor.constraint(greaterThanOrEqualToConstant: 26),
            arrow.widthAnchor.constraint(equalToConstant: 12)
        ])
    }

    required init?(coder: NSCoder) { fatalError() }

    override func hitTest(_ point: NSPoint) -> NSView? {
        super.hitTest(point) == nil ? nil : self
    }

    func display(_ summary: String, expanded: Bool, enabled: Bool) {
        value.stringValue = summary
        isEnabled = enabled
        label.textColor = enabled ? .labelColor : .secondaryLabelColor
        arrow.image = enabled ? NSImage(systemSymbolName: expanded ? "chevron.down" : "chevron.right",
                                        accessibilityDescription: nil) : nil
        setAccessibilityLabel("\(label.stringValue), \(summary)")
        setAccessibilityExpanded(expanded)
    }
}

@MainActor
final class AgentScopeField: NSTextField {
    let hint = NSTextField(wrappingLabelWithString: "Use a relative path to narrow the open folder or / for the entire checkout. Checks can span the project.")

    override func becomeFirstResponder() -> Bool {
        guard super.becomeFirstResponder() else { return false }
        hint.isHidden = false
        return true
    }

    override func textDidEndEditing(_ notification: Notification) {
        hint.isHidden = true
        super.textDidEndEditing(notification)
    }
}

@MainActor
final class AgentOptionsView: NSStackView {
    let scope = AgentScopeField()
    let undo = NSButton(title: "Undo Task…", target: nil, action: nil)
    let files = AgentDisclosure("File changes")
    let checks = AgentDisclosure("Checks")
    let filePanel = NSStackView()
    let checkPanel = NSStackView()
    let target = NSPopUpButton()
    let repair = NSButton(checkboxWithTitle: "Offer revisions if checks fail", target: nil, action: nil)
    private let commandHelp = NSTextField(wrappingLabelWithString: "")
    let approval = NSTextField(wrappingLabelWithString: "")
    private(set) var choices = [NSButton]()
    private(set) var selection = AgentOptions()

    init() {
        super.init(frame: .zero)
        let group = NSStackView()
        for stack in [self, group, filePanel, checkPanel] {
            stack.orientation = .vertical
            stack.alignment = .leading
            stack.spacing = 4
        }
        func add(_ child: NSView, to parent: NSStackView) {
            parent.addArrangedSubview(child)
            child.widthAnchor.constraint(equalTo: parent.widthAnchor).isActive = true
        }
        func note(_ text: String, in panel: NSStackView, inset: CGFloat = 0) {
            let field = NSTextField(wrappingLabelWithString: text)
            field.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
            field.textColor = .secondaryLabelColor
            field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            let row = NSStackView(views: [field])
            row.edgeInsets = NSEdgeInsets(top: 0, left: inset, bottom: 4, right: 0)
            add(row, to: panel)
            field.widthAnchor.constraint(equalTo: row.widthAnchor, constant: -inset).isActive = true
        }
        scope.placeholderString = "Open folder"
        scope.setAccessibilityLabel("Agent scope")
        scope.toolTip = scope.hint.stringValue
        scope.setAccessibilityHelp(scope.toolTip)
        scope.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        scope.setContentHuggingPriority(.defaultLow, for: .horizontal)
        undo.controlSize = .small
        undo.toolTip = "Review the last task for this checkout before restoring files."
        add(NSStackView(views: [NSTextField(labelWithString: "Scope"), scope, undo]), to: self)
        scope.hint.isHidden = true
        add(scope.hint, to: self)
        let box = NSBox()
        box.boxType = .custom
        box.titlePosition = .noTitle
        box.fillColor = .controlBackgroundColor
        box.borderColor = .separatorColor
        box.cornerRadius = 8
        box.contentViewMargins = .zero
        add(box, to: self)
        group.translatesAutoresizingMaskIntoConstraints = false
        box.addSubview(group)
        NSLayoutConstraint.activate([
            group.leadingAnchor.constraint(equalTo: box.leadingAnchor, constant: 9),
            group.trailingAnchor.constraint(equalTo: box.trailingAnchor, constant: -9),
            group.topAnchor.constraint(equalTo: box.topAnchor, constant: 3),
            group.bottomAnchor.constraint(equalTo: box.bottomAnchor, constant: -3)
        ])
        group.spacing = 2
        for header in [files, checks] {
            header.target = self
            header.action = #selector(toggle)
        }
        add(files, to: group)
        add(filePanel, to: group)
        note("Agent can propose changes within scope. Project and personal restrictions still apply.", in: filePanel)
        for access in AgentOptions.Access.allCases {
            let button = NSButton(radioButtonWithTitle: access.title, target: self, action: #selector(selectAccess))
            button.setAccessibilityHelp(access.explanation)
            choices.append(button)
            filePanel.addArrangedSubview(button)
            note(access.explanation, in: filePanel, inset: 20)
        }
        let separator = NSBox()
        separator.boxType = .separator
        add(separator, to: group)
        add(checks, to: group)
        add(checkPanel, to: group)
        note("Drift rules must pass before applying. Drift checks the whole proposal against project rules on the latest commit. Policy may require approval first.", in: checkPanel)
        target.addItems(withTitles: AgentOptions.Target.allCases.map(\.title))
        target.setAccessibilityLabel("After Drift passes")
        target.target = self
        target.action = #selector(changeChecks)
        add(NSStackView(views: [NSTextField(labelWithString: "After Drift passes"), NSView(), target]), to: checkPanel)
        for label in [scope.hint, approval, commandHelp] {
            label.textColor = .secondaryLabelColor
            label.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
            label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        }
        add(commandHelp, to: checkPanel)
        repair.target = self
        repair.action = #selector(changeChecks)
        let help = "Ask for up to two revised proposals. Each request can share the previous proposal, findings and command output. You review each one before sending."
        repair.setAccessibilityHelp(help)
        checkPanel.addArrangedSubview(repair)
        note(help, in: checkPanel, inset: 20)
        reset()
    }

    required init?(coder: NSCoder) { fatalError() }

    func reset() {
        selection = AgentOptions()
        scope.stringValue = ""
        for (button, access) in zip(choices, AgentOptions.Access.allCases) {
            button.state = access == selection.access ? .on : .off
        }
        target.selectItem(withTitle: selection.target.title)
        repair.state = selection.repair ? .on : .off
        show(nil)
    }

    func configure(visible: Bool, enabled: Bool) {
        isHidden = !visible
        approval.isHidden = !visible || !enabled
        if !visible || !enabled { collapse() }
        if scope.isEnabled != enabled {
            scope.isEnabled = enabled
            undo.isEnabled = enabled
            refresh()
        }
    }

    @objc private func selectAccess(_ sender: NSButton) {
        guard let index = choices.firstIndex(of: sender) else { return }
        selection.access = AgentOptions.Access.allCases[index]
        refresh()
    }

    @objc private func changeChecks() {
        selection.target = AgentOptions.Target.allCases[target.indexOfSelectedItem]
        selection.repair = repair.state == .on
        refresh()
    }

    private func refresh() {
        files.display(selection.access.title, expanded: !filePanel.isHidden, enabled: scope.isEnabled)
        let available = scope.isEnabled && selection.access != .read
        checks.display(selection.checks, expanded: !checkPanel.isHidden, enabled: available)
        target.isEnabled = available
        repair.isEnabled = available
        commandHelp.stringValue = selection.target.explanation
        target.setAccessibilityHelp(commandHelp.stringValue)
        approval.stringValue = selection.approval
    }

    private func show(_ header: AgentDisclosure?) {
        filePanel.isHidden = header !== files
        checkPanel.isHidden = header !== checks
        refresh()
    }

    @objc private func toggle(_ header: AgentDisclosure) {
        let panel = header === files ? filePanel : checkPanel
        show(panel.isHidden ? header : nil)
    }

    @discardableResult
    func collapse(focus: Bool = false) -> Bool {
        guard !filePanel.isHidden || !checkPanel.isHidden else { return false }
        let header = filePanel.isHidden ? checks : files
        show(nil)
        if focus { window?.makeFirstResponder(header) }
        return true
    }

    override func cancelOperation(_ sender: Any?) {
        if !collapse(focus: true) { super.cancelOperation(sender) }
    }
}
