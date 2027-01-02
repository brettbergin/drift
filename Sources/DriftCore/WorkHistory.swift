import Foundation

/// Transient, per-window notices. Keep failures separately so that routine
/// indexing messages cannot displace them.
public struct WorkHistory {
    private var failures = [String]()
    private var notices = [String]()
    public init() {}
    public var entries: [String] { failures + notices }
    public var failed: Bool { !failures.isEmpty }
    public mutating func clear() { self = Self() }

    public mutating func record(_ message: String) {
        let text = String(message.trimmingCharacters(in: .whitespacesAndNewlines).prefix(2048))
        guard !text.isEmpty else { return }
        let lower = text.lowercased()
        let failure = ["failed", "failure", "error", "could not", "denied", "no safe edit",
                       "blocked", "refused", "violation"].contains(where: lower.contains)
        if failure { Self.keep(text, in: &failures) } else { Self.keep(text, in: &notices) }
    }

    private static func keep(_ text: String, in list: inout [String]) {
        if list.first == text { return }
        list.removeAll { $0 == text }
        list.insert(text, at: 0)
        if list.count > 12 { list.removeLast() }
    }
}
