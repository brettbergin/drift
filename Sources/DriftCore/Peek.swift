import Foundation

/// What Peek Definition shows: where a name is defined, to be looked
/// at under the line the name was asked about from, without going
/// there.
public struct PeekTarget: Equatable, Sendable {
    /// The name whose definition this is.
    public var name: String
    /// The file it is in, by its whole path; nil for a definition in
    /// the document it was asked from, where that is no file.
    public var path: String?
    /// Where in the file the name is.
    public var position: TextPosition
    /// How many definitions the name has. The first is the one shown.
    public var count: Int

    public init(name: String, path: String?, position: TextPosition, count: Int = 1) {
        self.name = name
        self.path = path
        self.position = position
        self.count = count
    }

    /// What is written over what is shown: the name, where it is
    /// defined, and how many definitions there are if more than one.
    /// `file` is the file as it is to be named, from its folder's root;
    /// nil for a definition in a document that is no file.
    public func title(showing file: String?) -> String {
        var parts = [name, file.map { "\($0):\(position.line + 1)" } ?? "Ln \(position.line + 1)"]
        if count > 1 { parts.append("1 of \(count)") }
        return parts.joined(separator: "   ")
    }
}

/// How much of a definition's file a peek shows.
public enum PeekLayout {
    /// The most lines shown, however much room there is.
    public static let mostLines = 12

    /// How many lines to show of a file of `total` lines where `room`
    /// lines would fit: as many as fit, up to `mostLines`, no more than
    /// the file has, and one at the least.
    public static func lines(inFile total: Int, room: Int) -> Int {
        max(1, min(mostLines, total, room))
    }
}
