import AppKit
import DriftCore

/// A list of named values of one file, under one table: a language
/// server's settings, a feature's. Each is shown by the rest of its name
/// and its value as the file writes it; a value can be written over, a
/// row taken out, and a new one added underneath.
@MainActor
final class SettingsEntriesView: NSView, NSTableViewDataSource, NSTableViewDelegate {
    struct Row: Equatable {
        /// The name after the prefix: `pyright.settings.python.venv`.
        var name: String
        var value: TOMLValue
        /// Whether the file says it; a row that is not is one of the
        /// `defaults`, at its own value.
        var written: Bool
    }

    private weak var owner: SettingsWindowController?
    let file: SettingsFile
    let prefix: String
    private let defaults: [(name: String, value: TOMLValue)]
    private(set) var rows: [Row] = []
    let table = NSTableView()
    private let zoom = ControlZoom()
    var scale: CGFloat = 1 {
        didSet {
            guard scale != oldValue else { return }
            table.rowHeight = (22 * scale).rounded()
            table.enumerateAvailableRowViews { row, _ in self.zoom.apply(self.scale, to: row) }
        }
    }
    let nameField = NSTextField()
    let valueField = NSTextField()
    let addButton = NSButton(title: "Add", target: nil, action: nil)
    let removeButton = NSButton(title: "Remove", target: nil, action: nil)
    let message = NSTextField(labelWithString: "")

    init(
        owner: SettingsWindowController, file: SettingsFile, prefix: String, defaults: [(name: String, value: TOMLValue)],
        nameHint: String, valueHint: String
    ) {
        self.owner = owner
        self.file = file
        self.prefix = prefix
        self.defaults = defaults
        super.init(frame: .zero)

        for (id, title, width) in [("name", "Name", 300.0), ("value", "Value", 220.0)] {
            let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier(id))
            column.title = title
            column.width = width
            table.addTableColumn(column)
        }
        table.usesAlternatingRowBackgroundColors = true
        table.rowHeight = 22
        table.dataSource = self
        table.delegate = self
        table.columnAutoresizingStyle = .lastColumnOnlyAutoresizingStyle
        let scroll = NSScrollView()
        scroll.documentView = table
        scroll.hasVerticalScroller = true
        scroll.borderType = .bezelBorder

        nameField.placeholderString = nameHint
        valueField.placeholderString = valueHint
        addButton.target = self
        addButton.action = #selector(addPressed(_:))
        removeButton.target = self
        removeButton.action = #selector(removePressed(_:))
        message.textColor = .secondaryLabelColor
        message.font = .systemFont(ofSize: NSFont.smallSystemFontSize)

        for view in [scroll, nameField, valueField, addButton, removeButton, message] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            scroll.topAnchor.constraint(equalTo: topAnchor),
            scroll.leadingAnchor.constraint(equalTo: leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor),
            scroll.heightAnchor.constraint(equalToConstant: 150),
            nameField.topAnchor.constraint(equalTo: scroll.bottomAnchor, constant: 8),
            nameField.leadingAnchor.constraint(equalTo: leadingAnchor),
            valueField.leadingAnchor.constraint(equalTo: nameField.trailingAnchor, constant: 8),
            valueField.centerYAnchor.constraint(equalTo: nameField.centerYAnchor),
            valueField.widthAnchor.constraint(equalTo: nameField.widthAnchor, multiplier: 0.6),
            addButton.leadingAnchor.constraint(equalTo: valueField.trailingAnchor, constant: 8),
            addButton.centerYAnchor.constraint(equalTo: nameField.centerYAnchor),
            removeButton.leadingAnchor.constraint(equalTo: addButton.trailingAnchor, constant: 8),
            removeButton.trailingAnchor.constraint(equalTo: trailingAnchor),
            removeButton.centerYAnchor.constraint(equalTo: nameField.centerYAnchor),
            message.topAnchor.constraint(equalTo: nameField.bottomAnchor, constant: 6),
            message.leadingAnchor.constraint(equalTo: leadingAnchor),
            message.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor),
            message.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        reload()
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not used")
    }

    /// Reads the rows again: what is declared, at the file's value for
    /// it if it gives one, then whatever else the file says.
    func reload() {
        guard let owner else { return }
        let entries = owner.document(file).entries.filter { $0.path.hasPrefix(prefix) }
        var rows: [Row] = defaults.map { declared in
            let said = entries.first { $0.path == prefix + declared.name }
            return Row(name: declared.name, value: said?.value ?? declared.value, written: said != nil)
        }
        for entry in entries where !rows.contains(where: { prefix + $0.name == entry.path }) {
            rows.append(Row(name: String(entry.path.dropFirst(prefix.count)), value: entry.value, written: true))
        }
        self.rows = rows
        table.reloadData()
        removeButton.isEnabled = table.selectedRow >= 0
    }

    /// What `text` is as a value: as a file writes one if it is, and
    /// otherwise the words themselves.
    static func value(_ text: String) -> TOMLValue {
        let text = text.trimmingCharacters(in: .whitespaces)
        return TOMLValue.read(text) ?? .string(text)
    }

    /// Adds a value, or writes over the one of that name. Returns
    /// whether `name` was one that can be given.
    @discardableResult
    func add(name: String, value: String) -> Bool {
        let name = name.trimmingCharacters(in: .whitespaces)
        let parts = name.split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count >= 2, !parts.contains(where: \.isEmpty), !name.contains(where: \.isWhitespace) else {
            message.stringValue = "A name is the server's or the feature's, a dot, and the setting's: \(nameField.placeholderString ?? "")"
            return false
        }
        owner?.change(prefix + name, to: Self.value(value), in: file)
        message.stringValue = ""
        nameField.stringValue = ""
        valueField.stringValue = ""
        reload()
        return true
    }

    /// Takes a row's value out of the file: a declared one goes back to
    /// its own value, and any other goes.
    func remove(row: Int) {
        guard rows.indices.contains(row) else { return }
        owner?.change(prefix + rows[row].name, to: nil, in: file)
        reload()
    }

    /// Writes `value` over a row's.
    func setValue(_ value: String, row: Int) {
        guard rows.indices.contains(row) else { return }
        owner?.change(prefix + rows[row].name, to: Self.value(value), in: file)
        reload()
    }

    @objc private func addPressed(_: Any?) {
        add(name: nameField.stringValue, value: valueField.stringValue)
    }

    @objc private func removePressed(_: Any?) {
        remove(row: table.selectedRow)
    }

    @objc private func valueEdited(_ sender: NSTextField) {
        let row = table.row(for: sender)
        guard rows.indices.contains(row), sender.stringValue != rows[row].value.written else { return }
        setValue(sender.stringValue, row: row)
    }

    func numberOfRows(in _: NSTableView) -> Int {
        rows.count
    }

    func tableView(_: NSTableView, viewFor column: NSTableColumn?, row: Int) -> NSView? {
        let entry = rows[row]
        let isValue = column?.identifier.rawValue == "value"
        let text = NSTextField(labelWithString: isValue ? entry.value.written : entry.name)
        text.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
        text.lineBreakMode = .byTruncatingMiddle
        text.textColor = entry.written ? .labelColor : .secondaryLabelColor
        if isValue {
            text.isEditable = true
            text.target = self
            text.action = #selector(valueEdited(_:))
        }
        let cell = NSTableCellView()
        text.translatesAutoresizingMaskIntoConstraints = false
        cell.addSubview(text)
        cell.textField = text
        NSLayoutConstraint.activate([
            text.leadingAnchor.constraint(equalTo: cell.leadingAnchor, constant: 2),
            text.trailingAnchor.constraint(equalTo: cell.trailingAnchor, constant: -2),
            text.centerYAnchor.constraint(equalTo: cell.centerYAnchor),
        ])
        zoom.apply(scale, to: cell)
        return cell
    }

    func tableViewSelectionDidChange(_: Notification) {
        removeButton.isEnabled = table.selectedRow >= 0
    }
}

/// The table of the list of keys, which takes the next key pressed for
/// the command that is waiting for one.
@MainActor
final class KeyRecordingTableView: NSTableView {
    /// Given a key that was pressed; says whether it was taken.
    var onKey: ((NSEvent) -> Bool)?

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if event.type == .keyDown, onKey?(event) == true { return true }
        return super.performKeyEquivalent(with: event)
    }

    override func keyDown(with event: NSEvent) {
        if onKey?(event) == true { return }
        super.keyDown(with: event)
    }
}

/// Every command with the key it has. Click a command's key and press
/// the new one: it is the command's from then on, and whichever command
/// had it is said to have lost it.
@MainActor
final class SettingsKeysView: NSView, NSTableViewDataSource, NSTableViewDelegate, NSSearchFieldDelegate {
    private weak var owner: SettingsWindowController?
    let search = NSSearchField()
    let table = KeyRecordingTableView()
    private let zoom = ControlZoom()
    var scale: CGFloat = 1 {
        didSet {
            guard scale != oldValue else { return }
            table.rowHeight = (22 * scale).rounded()
            table.enumerateAvailableRowViews { row, _ in self.zoom.apply(self.scale, to: row) }
        }
    }
    let recordButton = NSButton(title: "Record Key", target: nil, action: nil)
    let clearButton = NSButton(title: "No Key", target: nil, action: nil)
    let resetButton = NSButton(title: "Reset", target: nil, action: nil)
    let message = NSTextField(labelWithString: "")
    /// Every command, and the ones the search leaves.
    private var all: [KeyAssignment.Row] = []
    private(set) var rows: [KeyAssignment.Row] = []
    /// The command waiting for a key, if one is.
    private(set) var recording: String?

    init(owner: SettingsWindowController) {
        self.owner = owner
        super.init(frame: .zero)

        for (id, title, width) in [("command", "Command", 300.0), ("id", "Name", 210.0), ("key", "Key", 110.0)] {
            let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier(id))
            column.title = title
            column.width = width
            table.addTableColumn(column)
        }
        table.usesAlternatingRowBackgroundColors = true
        table.rowHeight = 22
        table.dataSource = self
        table.delegate = self
        table.target = self
        table.action = #selector(clicked(_:))
        table.doubleAction = #selector(recordPressed(_:))
        table.onKey = { [weak self] event in self?.pressed(event) ?? false }
        table.columnAutoresizingStyle = .firstColumnOnlyAutoresizingStyle
        let scroll = NSScrollView()
        scroll.documentView = table
        scroll.hasVerticalScroller = true
        scroll.borderType = .bezelBorder

        search.placeholderString = "Find a command or a key"
        search.delegate = self
        search.target = self
        search.action = #selector(searched(_:))
        recordButton.target = self
        recordButton.action = #selector(recordPressed(_:))
        clearButton.target = self
        clearButton.action = #selector(clearPressed(_:))
        resetButton.target = self
        resetButton.action = #selector(resetPressed(_:))
        message.textColor = .secondaryLabelColor
        message.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        message.lineBreakMode = .byTruncatingTail
        message.stringValue = Self.hint

        for view in [search, scroll, recordButton, clearButton, resetButton, message] as [NSView] {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            search.topAnchor.constraint(equalTo: topAnchor),
            search.leadingAnchor.constraint(equalTo: leadingAnchor),
            search.trailingAnchor.constraint(equalTo: trailingAnchor),
            scroll.topAnchor.constraint(equalTo: search.bottomAnchor, constant: 8),
            scroll.leadingAnchor.constraint(equalTo: leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor),
            scroll.bottomAnchor.constraint(equalTo: recordButton.topAnchor, constant: -8),
            recordButton.leadingAnchor.constraint(equalTo: leadingAnchor),
            recordButton.bottomAnchor.constraint(equalTo: bottomAnchor),
            clearButton.leadingAnchor.constraint(equalTo: recordButton.trailingAnchor, constant: 8),
            clearButton.centerYAnchor.constraint(equalTo: recordButton.centerYAnchor),
            resetButton.leadingAnchor.constraint(equalTo: clearButton.trailingAnchor, constant: 8),
            resetButton.centerYAnchor.constraint(equalTo: recordButton.centerYAnchor),
            message.leadingAnchor.constraint(equalTo: resetButton.trailingAnchor, constant: 12),
            message.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor),
            message.centerYAnchor.constraint(equalTo: recordButton.centerYAnchor),
        ])
        reload()
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not used")
    }

    private static let hint = "Click a command's key, then press the new one. Escape leaves it as it is."

    private var titles: [String: String] {
        Dictionary(MainMenu.commands.map { ($0.id, $0.title) }) { first, _ in first }
    }

    /// Reads the keys again, and keeps to what is searched for.
    func reload() {
        guard let owner else { return }
        let chosen = table.selectedRow >= 0 && rows.indices.contains(table.selectedRow) ? rows[table.selectedRow].command : nil
        all = KeyAssignment.rows(defaults: MainMenu.keymapDefaults, titles: titles, file: owner.document(.keys))
        let query = search.stringValue.trimmingCharacters(in: .whitespaces).lowercased()
        rows = query.isEmpty ? all : all.filter { row in
            row.title.lowercased().contains(query) || row.command.contains(query)
                || (row.key?.description.contains(query) ?? false) || (row.key?.symbols.lowercased().contains(query) ?? false)
        }
        table.reloadData()
        if let chosen, let row = rows.firstIndex(where: { $0.command == chosen }) {
            table.selectRowIndexes([row], byExtendingSelection: false)
        }
        refreshButtons()
    }

    private func refreshButtons() {
        let row = table.selectedRow
        let chosen = rows.indices.contains(row) ? rows[row] : nil
        recordButton.isEnabled = chosen != nil
        recordButton.title = recording != nil ? "Press a Key..." : "Record Key"
        clearButton.isEnabled = chosen?.key != nil
        resetButton.isEnabled = chosen?.changed ?? false
    }

    /// Shows only the commands that have `text` in their name or key.
    func filter(_ text: String) {
        search.stringValue = text
        stopRecording()
        reload()
    }

    /// Waits for the key the command of `row` is to have.
    func record(row: Int) {
        guard rows.indices.contains(row) else { return }
        table.selectRowIndexes([row], byExtendingSelection: false)
        recording = rows[row].command
        message.stringValue = "Press the key for \(rows[row].title). Escape leaves it as it is."
        window?.makeFirstResponder(table)
        table.reloadData(forRowIndexes: [row], columnIndexes: IndexSet(0..<table.numberOfColumns))
        refreshButtons()
    }

    func stopRecording() {
        guard recording != nil else { return }
        recording = nil
        message.stringValue = Self.hint
        table.reloadData()
        refreshButtons()
    }

    /// Gives the command of `row` the key `chord`, or none.
    func assign(_ chord: KeyChord?, row: Int) {
        guard let owner, rows.indices.contains(row) else { return }
        let command = rows[row].command
        let file = owner.document(.keys)
        let loser = chord.flatMap { KeyAssignment.holder(of: $0, besides: command, defaults: MainMenu.keymapDefaults, file: file) }
        for change in KeyAssignment.changes(giving: chord, to: command, defaults: MainMenu.keymapDefaults, file: file) {
            owner.change(change.path, to: change.value, in: .keys)
        }
        recording = nil
        if let chord, let loser {
            message.stringValue = "\(chord.symbols) was \(titles[loser] ?? loser)'s, which now has no key."
        } else {
            message.stringValue = Self.hint
        }
        reload()
    }

    /// Gives the command of `row` back the key it has by itself.
    func reset(row: Int) {
        guard let owner, rows.indices.contains(row) else { return }
        owner.change(rows[row].command, to: nil, in: .keys)
        recording = nil
        message.stringValue = Self.hint
        reload()
    }

    /// A key pressed while the table has the keyboard. Taken only
    /// while a command waits for one.
    private func pressed(_ event: NSEvent) -> Bool {
        guard let command = recording, let row = rows.firstIndex(where: { $0.command == command }) else { return false }
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        if event.keyCode == 53, flags.isDisjoint(with: [.command, .control, .option, .shift]) {
            stopRecording()
            return true
        }
        let chord = KeyChord(
            keyCode: event.keyCode, base: event.characters(byApplyingModifiers: []) ?? "",
            control: flags.contains(.control), option: flags.contains(.option), shift: flags.contains(.shift),
            command: flags.contains(.command)
        )
        guard let chord else {
            message.stringValue = "A key for a command needs Command or Control held, or is a function key."
            return true
        }
        assign(chord, row: row)
        return true
    }

    @objc private func clicked(_: Any?) {
        let row = table.clickedRow
        guard rows.indices.contains(row) else { return }
        if table.clickedColumn == table.column(withIdentifier: NSUserInterfaceItemIdentifier("key")) {
            record(row: row)
        } else {
            stopRecording()
        }
    }

    @objc private func recordPressed(_: Any?) {
        if recording != nil {
            stopRecording()
        } else {
            record(row: table.selectedRow)
        }
    }

    @objc private func clearPressed(_: Any?) {
        assign(nil, row: table.selectedRow)
    }

    @objc private func resetPressed(_: Any?) {
        reset(row: table.selectedRow)
    }

    @objc private func searched(_: Any?) {
        stopRecording()
        reload()
    }

    func controlTextDidChange(_: Notification) {
        stopRecording()
        reload()
    }

    func numberOfRows(in _: NSTableView) -> Int {
        rows.count
    }

    func tableView(_: NSTableView, viewFor column: NSTableColumn?, row: Int) -> NSView? {
        let entry = rows[row]
        let text: String
        switch column?.identifier.rawValue {
        case "command": text = entry.title
        case "id": text = entry.command
        default: text = recording == entry.command ? "Press a key..." : entry.key?.symbols ?? ""
        }
        let label = NSTextField(labelWithString: text)
        label.lineBreakMode = .byTruncatingTail
        switch column?.identifier.rawValue {
        case "id":
            label.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
            label.textColor = .secondaryLabelColor
        case "key":
            label.font = .systemFont(ofSize: NSFont.systemFontSize, weight: entry.changed ? .semibold : .regular)
            if recording == entry.command { label.textColor = .controlAccentColor }
        default: break
        }
        let cell = NSTableCellView()
        label.translatesAutoresizingMaskIntoConstraints = false
        cell.addSubview(label)
        cell.textField = label
        NSLayoutConstraint.activate([
            label.leadingAnchor.constraint(equalTo: cell.leadingAnchor, constant: 2),
            label.trailingAnchor.constraint(equalTo: cell.trailingAnchor, constant: -2),
            label.centerYAnchor.constraint(equalTo: cell.centerYAnchor),
        ])
        zoom.apply(scale, to: cell)
        return cell
    }

    func tableViewSelectionDidChange(_: Notification) {
        if let recording, !(rows.indices.contains(table.selectedRow) && rows[table.selectedRow].command == recording) {
            stopRecording()
        }
        refreshButtons()
    }
}
