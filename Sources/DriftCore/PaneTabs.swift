import Foundation

/// Which of a window's tabs each pane holds: the tabs its own tab bar
/// shows while the window is split.
///
/// The window keeps one list of its tabs, in their order; a pane holds
/// some of them, in that order. Every tab is held by at least one pane,
/// and the same document may be held by more than one (Split Right
/// shows what was showing in two). With one pane, it holds every tab,
/// and its bar is the window's.
public struct PaneTabs: Equatable, Sendable {
    public typealias Pane = PaneLayout.Pane

    private var held: [Pane: [DocumentID]]

    /// One pane holding `tabs`.
    public init(pane: Pane, tabs: [DocumentID]) {
        held = [pane: tabs]
    }

    /// The panes that hold anything.
    public var panes: [Pane] { held.keys.sorted() }

    /// What `pane` holds, in the window's order `order`.
    public func tabs(in pane: Pane, order: [DocumentID]) -> [DocumentID] {
        let mine = Set(held[pane] ?? [])
        return order.filter { mine.contains($0) }
    }

    public func holds(_ pane: Pane, _ tab: DocumentID) -> Bool {
        held[pane]?.contains(tab) ?? false
    }

    /// How many tabs `pane` holds.
    public func count(in pane: Pane) -> Int {
        held[pane]?.count ?? 0
    }

    /// The panes that hold `tab`.
    public func panes(holding tab: DocumentID) -> [Pane] {
        panes.filter { holds($0, tab) }
    }

    /// `pane` holds `tab` too.
    public mutating func add(_ tab: DocumentID, to pane: Pane) {
        if !holds(pane, tab) { held[pane, default: []].append(tab) }
    }

    /// `pane` no longer holds `tab`. A pane left holding nothing is
    /// forgotten.
    public mutating func remove(_ tab: DocumentID, from pane: Pane) {
        held[pane]?.removeAll { $0 == tab }
        if held[pane]?.isEmpty == true { held[pane] = nil }
    }

    /// No pane holds `tab`: it was closed, or went to another window.
    public mutating func remove(_ tab: DocumentID) {
        for pane in panes { remove(tab, from: pane) }
    }

    /// `pane` closed: what it held goes to `heir`.
    public mutating func close(_ pane: Pane, into heir: Pane) {
        guard pane != heir else { return }
        for tab in held.removeValue(forKey: pane) ?? [] { add(tab, to: heir) }
    }

    /// Every tab in `order` that no pane holds, to `pane`; and no pane
    /// holds a tab that is not in `order`, or is forgotten if it is not
    /// in `layout`.
    public mutating func settle(order: [DocumentID], panes layout: [Pane], into pane: Pane) {
        for gone in panes where !layout.contains(gone) {
            close(gone, into: pane)
        }
        let present = Set(order)
        for kept in panes {
            for tab in held[kept] ?? [] where !present.contains(tab) { remove(tab, from: kept) }
        }
        for tab in order where panes(holding: tab).isEmpty { add(tab, to: pane) }
    }

    /// The tab a pane holding `tabs` shows in place of `tab` when `tab`
    /// leaves it: the one after it, or else the one before. Nil if it
    /// holds nothing else.
    public static func neighbor(of tab: DocumentID, in tabs: [DocumentID]) -> DocumentID? {
        guard let index = tabs.firstIndex(of: tab) else { return tabs.first }
        if index + 1 < tabs.count { return tabs[index + 1] }
        return index > 0 ? tabs[index - 1] : nil
    }
}
