import DriftCore

/// What has been looked for before: by the find bars, and by the
/// search panels. One for the whole app, so that what one window looked
/// for another can have again; the session keeps it.
@MainActor
public final class SearchHistories {
    /// What the find bars looked for.
    public var find: SearchHistory
    /// What the search panels looked for.
    public var search: SearchHistory
    /// Called when something was looked for: there is more to keep.
    public var onChange: (() -> Void)?

    public init(find: SearchHistory = SearchHistory(), search: SearchHistory = SearchHistory()) {
        self.find = find
        self.search = search
    }

    /// Takes in that a find bar looked for `text`.
    public func foundInDocument(_ text: String) {
        guard !text.isEmpty, find.entries.last != text else { return }
        find.add(text)
        onChange?()
    }

    /// Takes in that a search panel looked for `text`.
    public func searchedFolder(_ text: String) {
        guard !text.isEmpty, search.entries.last != text else { return }
        search.add(text)
        onChange?()
    }
}
