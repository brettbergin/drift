import AppKit
import DriftCore

/// Something the palette can run.
public struct PaletteItem {
    public let title: String
    /// Shown dimmed beside the title: where the command lives and its keys.
    public let detail: String
    let aliases: [String]
    let available: Bool
    public let run: () -> Void

    public init(title: String, detail: String, aliases: [String] = [], available: Bool = true, run: @escaping () -> Void) {
        self.title = title
        self.detail = detail
        self.aliases = aliases
        self.available = available
        self.run = run
    }

    /// Every item in a menu bar that does something, as palette items.
    ///
    /// The menus are the list of what the app can do, so the palette is
    /// built from them: a command added to a menu is in the palette with
    /// no further work, and running it from the palette is the same as
    /// choosing it from the menu. Disabled items are left out, as are any
    /// whose action is in `skipping`.
    @MainActor
    public static func items(
        from menuBar: NSMenu, skipping: [Selector] = [], includeHints: Bool = false,
        file: String? = nil, openChangesIfEmpty: (() -> Void)? = nil
    ) -> [PaletteItem] {
        var items: [PaletteItem] = []
        /// Whether choosing `item` would do anything right now: the rule a
        /// menu applies to its items before it opens.
        func isEnabled(_ item: NSMenuItem, action: Selector, in menu: NSMenu) -> Bool {
            guard menu.autoenablesItems else { return item.isEnabled }
            let target = item.target ?? NSApplication.shared.target(forAction: action, to: nil, from: item) as AnyObject?
            guard let target, target.responds(to: action) else { return false }
            if let validator = target as? any NSMenuItemValidation {
                return validator.validateMenuItem(item)
            }
            return true
        }
        func walk(_ menu: NSMenu, path: [String]) {
            for item in menu.items where !item.isSeparatorItem && !item.isHidden {
                if let submenu = item.submenu {
                    walk(submenu, path: path + [item.title.isEmpty ? submenu.title : item.title])
                    continue
                }
                guard let action = item.action, !skipping.contains(action) else { continue }
                if !isEnabled(item, action: action, in: menu) {
                    if includeHints, let id = item.identifier?.rawValue, let reason = DesktopActions.shared.hints[id] {
                        items.append(PaletteItem(title: item.title, detail: reason,
                            aliases: DesktopActions.shared.aliases[id] ?? [], available: false) {})
                    }
                    continue
                }
                let keys = keyEquivalent(of: item)
                var detail = path.joined(separator: " > ") + (keys.isEmpty ? "" : "  " + keys)
                if let file, let id = item.identifier?.rawValue,
                   DesktopActions.shared.document.contains(id) || DesktopActions.shared.selection.contains(id) {
                    detail += "  ·  " + file
                }
                let aliases = item.identifier.flatMap { DesktopActions.shared.aliases[$0.rawValue] } ?? []
                if item.identifier?.rawValue == "git.commit", let openChangesIfEmpty {
                    items.append(PaletteItem(title: item.title, detail: "Nothing staged · Open Changes", aliases: aliases, run: openChangesIfEmpty))
                    continue
                }
                items.append(PaletteItem(title: item.title, detail: detail, aliases: aliases) { [weak item] in
                    guard let item else { return }
                    NSApplication.shared.sendAction(action, to: item.target, from: item)
                })
            }
        }
        for top in menuBar.items {
            if let submenu = top.submenu {
                walk(submenu, path: [submenu.title])
            }
        }
        return items
    }

    /// An item's shortcut the way menus print it: modifier symbols, then
    /// the key.
    @MainActor
    private static func keyEquivalent(of item: NSMenuItem) -> String {
        guard !item.keyEquivalent.isEmpty else { return "" }
        let flags = item.keyEquivalentModifierMask
        var text = ""
        if flags.contains(.control) { text += "\u{2303}" }
        if flags.contains(.option) { text += "\u{2325}" }
        if flags.contains(.shift) { text += "\u{21E7}" }
        if flags.contains(.command) { text += "\u{2318}" }
        let names: [Unicode.Scalar: String] = [
            Unicode.Scalar(NSUpArrowFunctionKey)!: "\u{2191}", Unicode.Scalar(NSDownArrowFunctionKey)!: "\u{2193}",
            Unicode.Scalar(NSLeftArrowFunctionKey)!: "\u{2190}", Unicode.Scalar(NSRightArrowFunctionKey)!: "\u{2192}",
        ]
        if let scalar = item.keyEquivalent.unicodeScalars.first, let name = names[scalar] {
            return text + name
        }
        return text + item.keyEquivalent.uppercased()
    }
}

/// What the palette is showing: the items that match what has been typed,
/// best first, and which one Return would run.
///
/// Typing a colon and a number offers to go to that line instead.
@MainActor
public final class PaletteModel {
    public struct Result {
        public let item: PaletteItem
        /// Which characters of the title matched the query.
        public let positions: [Int]
        public private(set) var runnable = true

        public init(item: PaletteItem, positions: [Int]) {
            self.item = item
            self.positions = positions
        }

        fileprivate init(item: PaletteItem, positions: [Int], runnable: Bool) {
            self.item = item
            self.positions = positions
            self.runnable = runnable
        }
    }

    private var items: [PaletteItem]
    /// For a list that is not a fixed one: what to show for what has
    /// been typed.
    private let source: ((String) -> [Result])?

    public var query = "" {
        didSet { refilter() }
    }

    public private(set) var results: [Result] = []
    /// The index in `results` that Return runs; -1 when there is none.
    public private(set) var selected = -1
    /// Called with a line number counted from 0.
    public var onGoToLine: ((UInt64) -> Void)?

    /// What to say, in place of a list, when there are no items at all.
    private let emptyMessage: String?

    public init(items: [PaletteItem], emptyMessage: String? = nil) {
        self.items = items
        self.emptyMessage = emptyMessage
        source = nil
        refilter()
    }

    /// A list that asks `source` what to show each time what is typed
    /// changes: the results, best first, already narrowed and ranked.
    /// For a list too long to hold here, such as a project's files.
    public init(source: @escaping (String) -> [Result]) {
        items = []
        emptyMessage = nil
        self.source = source
        refilter()
    }

    /// Lists `items` instead, with what has been typed still narrowing
    /// them. What was selected stays selected if it is still listed, by
    /// its title. For a list of things that change while it is up.
    public func replace(items: [PaletteItem]) {
        let was = results.indices.contains(selected) && results[selected].runnable ? results[selected].item.title : nil
        self.items = items
        refilter()
        if let was, let still = results.firstIndex(where: { $0.item.title == was }) { selected = still }
    }

    private func refilter() {
        if query.hasPrefix(":") {
            results = [goToLine(String(query.dropFirst()))]
        } else if let source {
            results = source(query)
        } else if items.isEmpty, let emptyMessage {
            results = [Result(item: PaletteItem(title: emptyMessage, detail: "") {}, positions: [], runnable: false)]
        } else {
            results = items.enumerated()
                .compactMap { index, item -> (Int, PaletteItem, FuzzyMatch)? in
                    if !item.available && query.isEmpty { return nil }
                    if let match = Fuzzy.match(query, in: item.title) { return (index, item, match) }
                    if item.aliases.contains(where: { $0.hasPrefix(query.lowercased()) }) {
                        return (index, item, FuzzyMatch(score: 0, positions: []))
                    }
                    return nil
                }
                .sorted {
                    if $0.1.available != $1.1.available { return $0.1.available }
                    return $0.2.score != $1.2.score ? $0.2.score > $1.2.score : $0.0 < $1.0
                }
                .map { Result(item: $0.1, positions: $0.2.positions, runnable: $0.1.available) }
        }
        selected = results.isEmpty ? -1 : 0
    }

    private func goToLine(_ text: String) -> Result {
        guard let number = UInt64(text), number >= 1 else {
            return Result(item: PaletteItem(title: "Type a line number", detail: "") {}, positions: [], runnable: false)
        }
        let item = PaletteItem(title: "Go to line \(number)", detail: "") { [weak self] in
            self?.onGoToLine?(number - 1)
        }
        return Result(item: item, positions: [])
    }

    /// For a list that asks a source: whether what the source says may
    /// still change with nothing typed, as a folder's files and what
    /// they define do while the folder is being read. A list on
    /// screen fills again and again until this says no.
    public var stillFilling: (() -> Bool)?

    /// Asks the source again for what is typed, with nothing typed:
    /// what it says may have changed. The selection stays on the item
    /// it was on, wherever that is now, or failing that where it was
    /// in the list. Whether more may still come. A list that is all
    /// there is left as it is.
    @discardableResult
    public func refill() -> Bool {
        guard let source, !query.hasPrefix(":") else { return false }
        let was = results.indices.contains(selected) ? results[selected].item : nil
        let at = selected
        results = source(query)
        if results.isEmpty {
            selected = -1
        } else if let was, let index = results.firstIndex(where: { $0.item.title == was.title && $0.item.detail == was.detail }) {
            selected = index
        } else {
            selected = min(max(at, 0), results.count - 1)
        }
        return stillFilling?() ?? false
    }

    /// Moves the selection up or down, stopping at the ends.
    public func moveSelection(by delta: Int) {
        guard !results.isEmpty else { return }
        selected = min(max(0, selected + delta), results.count - 1)
    }

    /// Selects a result directly, as a click does.
    public func select(_ index: Int) {
        guard results.indices.contains(index) else { return }
        selected = index
    }

    /// Runs the selected item. False if there is nothing to run.
    @discardableResult
    public func activate() -> Bool {
        guard results.indices.contains(selected), results[selected].runnable else { return false }
        results[selected].item.run()
        return true
    }
}
