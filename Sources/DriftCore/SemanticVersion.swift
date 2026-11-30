/// A `MAJOR.MINOR.PATCH` version, compared numerically.
///
/// Deliberately strict: no pre-release or build suffixes, no leading zeros,
/// no surrounding whitespace. drift's own versions never use them, and the
/// updater must not guess at a version it cannot order.
public struct SemanticVersion: Equatable, Comparable, Hashable, Sendable, CustomStringConvertible {
    public let major: Int
    public let minor: Int
    public let patch: Int

    public init(major: Int, minor: Int, patch: Int) {
        self.major = major
        self.minor = minor
        self.patch = patch
    }

    /// Nil unless `text` is exactly three dot-separated decimal numbers.
    public init?(_ text: String) {
        let parts = text.split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count == 3 else { return nil }
        var numbers: [Int] = []
        for part in parts {
            guard let number = Self.number(part) else { return nil }
            numbers.append(number)
        }
        self.init(major: numbers[0], minor: numbers[1], patch: numbers[2])
    }

    /// ASCII digits only, no leading zero unless the number is zero, and
    /// small enough for an Int.
    private static func number(_ part: Substring) -> Int? {
        guard !part.isEmpty, part.utf8.allSatisfy({ $0 >= 0x30 && $0 <= 0x39 }) else { return nil }
        guard part.count == 1 || part.first != "0" else { return nil }
        return Int(part)
    }

    public var description: String {
        "\(major).\(minor).\(patch)"
    }

    public static func < (lhs: SemanticVersion, rhs: SemanticVersion) -> Bool {
        (lhs.major, lhs.minor, lhs.patch) < (rhs.major, rhs.minor, rhs.patch)
    }
}
