import Foundation

/// How much of a download has come.
public struct UpdateProgress: Equatable, Sendable {
    /// Bytes so far.
    public var received: Int64
    /// Bytes in all. Nil when the server did not say.
    public var expected: Int64?

    /// A length that is not above nothing is one the server did not
    /// give: `URLSession` says -1 for it.
    public init(received: Int64, expected: Int64?) {
        self.received = received
        self.expected = expected.flatMap { $0 > 0 ? $0 : nil }
    }

    /// The part that has come, from 0 to 1. Nil when the length is not
    /// known.
    public var fraction: Double? {
        guard let expected else { return nil }
        return min(1, max(0, Double(received) / Double(expected)))
    }

    /// The same in whole percent, rounded down: 100 only when it is
    /// all here.
    public var percent: Int? {
        fraction.map { Int(($0 * 100).rounded(.down)) }
    }
}

extension UpdateTransport {
    /// A transport that cannot count says nothing of how far along it
    /// is, which reads as a download of unknown length.
    public func fetch(_ request: UpdateRequest, progress _: @escaping @Sendable (UpdateProgress) -> Void) async throws(UpdateError) -> Data {
        try await fetch(request)
    }
}
