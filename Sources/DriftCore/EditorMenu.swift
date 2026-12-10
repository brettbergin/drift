import Foundation

// What a right click in the text offers: drift's commands that act on
// the place clicked, a few at a time. Each item is a menu bar command,
// so it has the key the keys file gives it and does what the menu bar's
// does; what is offered, and in what groups, is here.

/// The items of the editor's own menu.
public enum EditorMenu {
    /// One item: a menu bar command by its id, or a tab's move to or
    /// from the split screen, which the tab menu has and the menu bar
    /// does not.
    public enum Entry: Equatable, Sendable {
        case command(String)
        case addToSplitScreen
        case exitSplitScreen
    }

    /// What is at the place clicked, once the caret is there.
    public struct Here: Equatable, Sendable {
        /// Whether there is a name at the caret, to go to or mark.
        public var name: Bool
        /// Whether any text is selected, to cut or copy.
        public var selection: Bool
        /// Whether the caret's line is in a change git sees, to stage
        /// or discard.
        public var changed: Bool
        /// Whether the text is in the window's first pane; the others
        /// are its split screen.
        public var inFirstPane: Bool
        /// How many tabs that pane holds.
        public var tabsInPane: Int

        public init(name: Bool, selection: Bool, changed: Bool, inFirstPane: Bool, tabsInPane: Int) {
            self.name = name
            self.selection = selection
            self.changed = changed
            self.inFirstPane = inFirstPane
            self.tabsInPane = tabsInPane
        }
    }

    /// What a command needs at the place clicked, beyond what the
    /// window says it can do now.
    private enum Needs {
        case nothing, name, selection, change
    }

    /// The commands, group by group: going from a name, changing code,
    /// the clipboard, flow, and git on the line.
    private static let groups: [[(id: String, needs: Needs)]] = [
        [("go.definition", .name), ("go.peek_definition", .name), ("go.references", .name),
         ("go.implementation", .name), ("go.callers", .name)],
        [("code.rename", .name), ("code.quick_fix", .nothing), ("code.format", .nothing)],
        [("edit.cut", .selection), ("edit.copy", .selection), ("edit.paste", .nothing)],
        [("flow.goes_from_here", .nothing), ("flow.reaches_here", .nothing), ("flow.origin", .nothing),
         ("flow.mark_source", .name), ("flow.mark_sink", .name), ("flow.mark_check", .name),
         ("flow.sanction", .nothing), ("flow.point_capability", .nothing), ("flow.why_capability", .nothing)],
        [("git.blame_line", .nothing), ("git.function_history", .nothing), ("git.stage_change", .change),
         ("git.discard_change", .change)],
    ]

    /// Every command the menu can offer.
    public static var commandIDs: [String] {
        groups.flatMap { $0.map(\.id) }
    }

    /// The menu at `here`, nil between groups: only what applies, so a
    /// group with nothing left is not there at all. `applies` is
    /// whether the window would run a command now, as the menu bar
    /// asks it.
    public static func entries(_ here: Here, applies: (String) -> Bool) -> [Entry?] {
        func has(_ needs: Needs) -> Bool {
            switch needs {
            case .nothing: true
            case .name: here.name
            case .selection: here.selection
            case .change: here.changed
            }
        }
        var shown: [[Entry]] = groups.map { group in
            group.filter { has($0.needs) && applies($0.id) }.map { .command($0.id) }
        }
        if !here.inFirstPane {
            shown.append([.exitSplitScreen])
        } else if here.tabsInPane > 1 {
            // The first pane keeps a tab.
            shown.append([.addToSplitScreen])
        }
        var entries: [Entry?] = []
        for group in shown where !group.isEmpty {
            if !entries.isEmpty { entries.append(nil) }
            entries += group.map(Optional.some)
        }
        return entries
    }

    /// Whether `line` is in one of `changes`: one of its lines, or, for
    /// lines that are gone, the line they were above.
    public static func changed(line: UInt64, in changes: [Git.LineChange]) -> Bool {
        changes.contains { change in
            change.kind == .removed ? change.line == line : (change.line ..< change.line + change.count).contains(line)
        }
    }
}
