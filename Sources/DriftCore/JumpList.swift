import Foundation

/// Somewhere a jump was made from: a line of a document.
public struct JumpPlace: Equatable, Sendable {
    /// The file's whole path; nil for a document with no file.
    public var path: String?
    /// The document it was in when it was recorded. A file closed and
    /// opened again is another document, so a place in a file is found
    /// by its path.
    public var document: DocumentID
    public var position: TextPosition
    /// The mark that keeps the place on its text while its document is
    /// open (`EditorDocument.setMark`); nil while it is not, when
    /// `position` is where the text last was. No part of which spot
    /// the place is.
    public var mark: UInt64?

    public init(path: String?, document: DocumentID, position: TextPosition, mark: UInt64? = nil) {
        self.path = path
        self.document = document
        self.position = position
        self.mark = mark
    }

    /// Whether `other` is the same line of the same file, or of the
    /// same document where neither has a file.
    public func isSameSpot(as other: JumpPlace) -> Bool {
        guard position.line == other.position.line else { return false }
        switch (path, other.path) {
        case let (mine?, theirs?): return mine == theirs
        case (nil, nil): return document == other.document
        default: return false
        }
    }
}

/// The places jumps were made from, in order, and where among them the
/// window is now.
///
/// It works as a browser's history does. A jump records where it was
/// made from. Back returns to the last of those, remembering where
/// Back was pressed so that Forward can return there. A jump made
/// after going back forgets what was ahead.
public struct JumpList: Sendable {
    /// The places, oldest first.
    public private(set) var places: [JumpPlace] = []
    /// Which of `places` the window is at; `places.count` when it is
    /// past them all, somewhere no jump has been made from yet.
    private var index = 0
    private let limit: Int

    public init(limit: Int = 100) {
        self.limit = max(1, limit)
    }

    /// A list of `places`, oldest first, at the one `at` counts to:
    /// one kept from before (see `Session.Jumps`). Somewhere that is
    /// not among them is past them all.
    public init(places: [JumpPlace], at: Int, limit: Int = 100) {
        self.limit = max(1, limit)
        self.places = Array(places.suffix(self.limit))
        let dropped = places.count - self.places.count
        index = (0..<self.places.count).contains(at - dropped) ? at - dropped : self.places.count
    }

    /// Which of `places` the window is at; `places.count` when it is
    /// past them all.
    public var at: Int { index }

    private var isPastThemAll: Bool { index >= places.count }

    public var canGoBack: Bool { isPastThemAll ? !places.isEmpty : index > 0 }

    public var canGoForward: Bool { index + 1 < places.count }

    /// A jump is about to be made from `here`.
    public mutating func record(leaving here: JumpPlace) {
        if !isPastThemAll {
            // What was ahead is no longer where Forward goes.
            places.removeSubrange((index + 1)...)
        }
        if let last = places.last, last.isSameSpot(as: here) {
            // The same line twice running is one place.
        } else {
            places.append(here)
        }
        if places.count > limit {
            places.removeFirst(places.count - limit)
        }
        index = places.count
    }

    /// The place to go back to from `here`, or nil if there is none.
    public mutating func back(from here: JumpPlace) -> JumpPlace? {
        if isPastThemAll {
            guard let last = places.last else { return nil }
            // Where Back was pressed is where Forward returns to;
            // unless that is the last place already.
            if !last.isSameSpot(as: here) {
                places.append(here)
            }
            index = places.count - 1
        }
        guard index > 0 else { return nil }
        index -= 1
        return places[index]
    }

    /// The place to go forward to, or nil if nothing is ahead.
    public mutating func forward() -> JumpPlace? {
        guard canGoForward else { return nil }
        index += 1
        return places[index]
    }

    /// Makes each place what `change` says it is now, the list staying
    /// at the one it was at: for places whose text has moved.
    public mutating func update(_ change: (JumpPlace) -> JumpPlace) {
        places = places.map(change)
    }

    /// Drops every place `gone` says can no longer be gone to.
    public mutating func forget(where gone: (JumpPlace) -> Bool) {
        let wasPastThemAll = isPastThemAll
        var kept: [JumpPlace] = []
        var at = 0
        for (position, place) in places.enumerated() {
            if gone(place) {
                continue
            }
            if position <= index { at = kept.count }
            kept.append(place)
        }
        places = kept
        index = wasPastThemAll ? kept.count : min(at, max(0, kept.count - 1))
    }
}
