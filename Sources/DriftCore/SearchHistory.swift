import Foundation

/// What has been looked for before, so that it can be had again: the
/// up arrow in a find field steps back through it and the down arrow
/// comes forward, back to what was being typed.
///
/// The find bar has one and the search panel another. The session keeps
/// both.
public struct SearchHistory: Equatable, Sendable {
    /// The most that are kept; past it, the oldest go.
    public static let most = 50

    /// What was looked for, oldest first, each once.
    public private(set) var entries: [String] = []
    /// Which of `entries` stepping is on, and what was in the field
    /// before it started. Nil while nobody is stepping.
    private var stepping: (at: Int, typed: String)?

    public init(_ entries: [String] = []) {
        for entry in entries { add(entry) }
    }

    public static func == (one: SearchHistory, other: SearchHistory) -> Bool {
        one.entries == other.entries
    }

    /// Takes in that `text` was looked for: it is the newest, wherever
    /// it was before. Nothing is not kept.
    public mutating func add(_ text: String) {
        stepping = nil
        guard !text.isEmpty else { return }
        entries.removeAll { $0 == text }
        entries.append(text)
        if entries.count > Self.most { entries.removeFirst(entries.count - Self.most) }
    }

    /// What to put in a field that holds `shown`, for the up arrow:
    /// the one before. The first step remembers `shown`, to come back
    /// to. Nil with nothing older.
    public mutating func older(than shown: String) -> String? {
        // Typed over since the last step: stepping starts again.
        if let stepping, entries[stepping.at] != shown { self.stepping = nil }
        guard let stepping else {
            // What is in the field already is not a step back.
            guard let at = entries.lastIndex(where: { $0 != shown }) else { return nil }
            self.stepping = (at, shown)
            return entries[at]
        }
        guard stepping.at > 0 else { return nil }
        self.stepping = (stepping.at - 1, stepping.typed)
        return entries[stepping.at - 1]
    }

    /// What to put in a field that holds `shown`, for the down arrow:
    /// the one after, and after the newest what was being typed. Nil
    /// when nobody is stepping, so the arrow can mean something else.
    public mutating func newer(than shown: String) -> String? {
        guard let stepping, entries[stepping.at] == shown else {
            stepping = nil
            return nil
        }
        guard stepping.at + 1 < entries.count else {
            self.stepping = nil
            return stepping.typed
        }
        self.stepping = (stepping.at + 1, stepping.typed)
        return entries[stepping.at + 1]
    }
}
