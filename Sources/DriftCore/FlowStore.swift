import Foundation

/// Where what Flow finds in files is kept beyond one run of drift
/// (`flow.store`): a SQLite database under the user's caches, shared by
/// every window, every folder, and `drift check`, so that a look, a
/// census, or a check does not read through a file drift has read
/// before, even after the app is started again.
public struct FlowStore: Decodable, Equatable, Sendable {
    /// Where it is: nil when nothing is kept.
    public var path: String?
    /// How many files it holds.
    public var files: Int
    /// How large it is, in bytes.
    public var bytes: Int
}

extension EngineSession {
    private struct StoreAt: Encodable {
        var path: String?
        var off: Bool
    }

    /// Keeps what Flow finds in files beyond this run: in the store at
    /// `url`, or in the usual place (`~/Library/Caches/drift/flow.sqlite`)
    /// if none is given.
    @discardableResult
    public func keepFlowFindings(at url: URL? = nil) throws(EngineError) -> FlowStore {
        try run(.flowStore, StoreAt(path: url?.path, off: false))
    }

    /// Keeps nothing Flow finds beyond this run, from now on.
    @discardableResult
    public func keepNoFlowFindings() throws(EngineError) -> FlowStore {
        try run(.flowStore, StoreAt(path: nil, off: true))
    }

    /// Empties the store: every file is read through again the next
    /// time it is read.
    @discardableResult
    public func clearFlowFindings() throws(EngineError) -> FlowStore {
        try run(.flowStoreClear, as: FlowStore.self)
    }
}
