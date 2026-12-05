import Foundation

/// A feature's panel as a window shows it: what the panel shows, which
/// row of a list, a tree, or a table is selected, which rows of a tree
/// a person has opened and closed, and what they have put in a form.
///
/// A feature changes what its panel shows whenever it likes, and often
/// right after a row is chosen. The selection stays on the item it was
/// on, known by its id, for as long as that item is there; a row of a
/// tree stays open or closed as a person left it; and a field of a
/// form holds what they put in it until the feature gives it
/// something else.
public struct FeatureList: Equatable, Sendable {
    /// A row, as it is shown.
    public struct Line: Equatable, Sendable {
        public var item: Features.Item
        /// How far in it is: 0 for a row under nothing.
        public var depth: Int
        /// Whether it is open, for a row of a tree with rows under it.
        /// Nil for one with none, and for a row of a list or a table.
        public var opens: Bool?
    }

    /// The panel that is shown. Nil when none is.
    public private(set) var panel: Features.Panel?
    /// The row that is selected. 0 when there are no rows.
    public private(set) var selection = 0
    /// The rows that show: a list's or a table's items, and those of a
    /// tree that are under nothing closed. A text and a form have none.
    public private(set) var lines: [Line] = []
    /// The rows of a tree a person has opened (true) or closed, by id.
    private var opened: [String: Bool] = [:]
    /// What a person has put in a form's fields, by id.
    private var edited: [String: JSONValue] = [:]

    public init() {}

    /// The rows' items, in the order they show.
    public var items: [Features.Item] {
        lines.map(\.item)
    }

    /// What a text panel says. Any other says nothing.
    public var text: String {
        guard let panel, panel.kind == .text else { return "" }
        return panel.text
    }

    /// What a table's columns are called. Any other has none.
    public var columns: [String] {
        guard let panel, panel.kind == .table else { return [] }
        return panel.columns
    }

    /// A form's fields. Any other has none.
    public var fields: [Features.Field] {
        guard let panel, panel.kind == .form else { return [] }
        return panel.fields
    }

    /// What a form's button says.
    public var submitTitle: String {
        panel?.submit ?? ""
    }

    /// What each field of a form holds now, by its id: what a person
    /// put there, or else what the feature gave it. This is what is
    /// sent when the form is submitted.
    public var values: [String: JSONValue] {
        Dictionary(uniqueKeysWithValues: fields.map { ($0.id, edited[$0.id] ?? $0.value) })
    }

    /// The item the selection is on.
    public var selected: Features.Item? {
        lines.indices.contains(selection) ? lines[selection].item : nil
    }

    /// Shows `panel` as it is now. The selection stays on the item it
    /// was on if that is still there, wherever it is now; if it has
    /// gone, on the row it was on, or the last. Another panel than the
    /// one that was shown starts at its top, as its feature says it.
    public mutating func show(_ panel: Features.Panel?) {
        let same = self.panel?.id == panel?.id
        let was = same ? selected?.id : nil
        let row = same ? selection : 0
        if same {
            // A field keeps what a person put in it while the feature
            // gives it what it gave before.
            let before = Dictionary(uniqueKeysWithValues: fields.map { ($0.id, $0) })
            let now = panel?.kind == .form ? panel?.fields ?? [] : []
            edited = edited.filter { id, _ in now.contains { $0.id == id && $0 == before[id] } }
        } else {
            opened = [:]
            edited = [:]
        }
        self.panel = panel
        layOut()
        if let was, let now = lines.firstIndex(where: { $0.item.id == was }) {
            selection = now
        } else {
            select(row)
        }
    }

    /// Works out which rows show.
    private mutating func layOut() {
        guard let panel else {
            lines = []
            return
        }
        switch panel.kind {
        case .list, .table:
            lines = panel.items.map { Line(item: $0, depth: 0, opens: nil) }
        case .tree:
            var shown: [Line] = []
            func add(_ items: [Features.Item], _ depth: Int) {
                for item in items {
                    let open = item.children.isEmpty ? nil : opened[item.id] ?? item.open
                    shown.append(Line(item: item, depth: depth, opens: open))
                    if open == true { add(item.children, depth + 1) }
                }
            }
            add(panel.items, 0)
            lines = shown
        case .text, .form:
            lines = []
        }
    }

    /// Selects row `index`, or the nearest there is.
    public mutating func select(_ index: Int) {
        selection = max(0, min(index, lines.count - 1))
    }

    /// Moves the selection by `delta` rows, stopping at the ends.
    public mutating func move(by delta: Int) {
        select(selection + delta)
    }

    // MARK: A tree

    /// Opens or closes the selected row and stays on it.
    private mutating func setOpen(_ open: Bool) {
        guard let item = selected else { return }
        opened[item.id] = open
        layOut()
        select(lines.firstIndex { $0.item.id == item.id } ?? selection)
    }

    /// What the right arrow does in a tree: opens the selected row, or,
    /// if it is open, goes to the first row under it.
    public mutating func open() {
        guard lines.indices.contains(selection) else { return }
        switch lines[selection].opens {
        case false?: setOpen(true)
        case true?: move(by: 1)
        case nil: break
        }
    }

    /// What the left arrow does in a tree: closes the selected row, or,
    /// if there is nothing of it to close, goes to the row it is under.
    public mutating func close() {
        guard lines.indices.contains(selection) else { return }
        if lines[selection].opens == true {
            setOpen(false)
        } else if let above = lines[..<selection].lastIndex(where: { $0.depth < lines[selection].depth }) {
            select(above)
        }
    }

    /// Opens the selected row of a tree if it is closed, and closes it
    /// if it is open.
    public mutating func toggle() {
        guard lines.indices.contains(selection), let open = lines[selection].opens else { return }
        setOpen(!open)
    }

    // MARK: A form

    /// Puts `value` in the field called `id`, as a person does. What
    /// the field cannot hold, it does not take: a check holds true or
    /// false, a choice one of its options, and text any words.
    public mutating func set(_ value: JSONValue, for id: String) {
        guard let field = fields.first(where: { $0.id == id }) else { return }
        switch (field.kind, value) {
        case (.text, .string), (.check, .bool): edited[id] = value
        case let (.choice, .string(chosen)) where field.options.contains(chosen): edited[id] = value
        default: break
        }
    }
}
