import Foundation

// Where a path came in: the commit that brought one of a look's paths
// into the folder, found by the engine reading the folder as commits
// back along the first parents have it (`flow.origin`). Blame says who
// last changed a line; this says when a way from a source to a sink
// first was there.

extension Flow {
    /// How a look for where a path came in is getting on, and what it
    /// found.
    public struct Origin: Decodable, Equatable, Sendable {
        public var done: Bool
        public var cancelled: Bool
        /// How many commits it looks between, and at how many it has
        /// read the folder.
        public var searched: Int
        public var checked: Int
        /// The commit the path came in with.
        public var commit: Git.Commit?
        /// The commit before it, at which the path was not there.
        public var before: String?
        /// Whether it came in with what is not committed.
        public var uncommitted: Bool
        /// Whether it came in with the first commit there is.
        public var first: Bool
        public var problems: [String]

        public init(
            done: Bool, cancelled: Bool = false, searched: Int = 0, checked: Int = 0, commit: Git.Commit? = nil,
            before: String? = nil, uncommitted: Bool = false, first: Bool = false, problems: [String] = []
        ) {
            self.done = done
            self.cancelled = cancelled
            self.searched = searched
            self.checked = checked
            self.commit = commit
            self.before = before
            self.uncommitted = uncommitted
            self.first = first
            self.problems = problems
        }

        /// What a window says of it, in one line: how far it has got,
        /// or the commit, who made it, and the day, where the person is.
        public func said(in zone: TimeZone = .current) -> String {
            if !done {
                return searched == 0
                    ? "Looking back through the commits"
                    : "Looking back through \(searched) commits: read the folder at \(checked)"
            }
            if cancelled { return "Stopped looking for where the path came in" }
            if uncommitted { return "This path came in with changes not yet committed" }
            guard let commit else { return problems.first ?? "Where the path came in could not be found" }
            let what = first ? "with the first commit" : "with"
            return "This path came in \(what) \(commit.id.prefix(7)) by \(commit.author) on \(Git.day(commit.time, in: zone)): \(commit.subject)"
        }
    }
}

/// A look for where a path came in, under way or over.
public final class FlowOriginLook {
    private let owner: FlowLook
    public var session: EngineSession { owner.session }
    public let id: UInt64

    private struct Asked: Encodable {
        var origin: UInt64
    }

    fileprivate init(owner: FlowLook, id: UInt64) {
        self.owner = owner
        self.id = id
    }

    /// How it is getting on; and, once it is done, what it found.
    public func poll() throws(EngineError) -> Flow.Origin {
        try session.run(.flowOriginPoll, Asked(origin: id))
    }

    /// Does not return until it is over. For tests.
    public func wait() throws(EngineError) {
        let _: Nothing = try session.run(.flowOriginWait, Asked(origin: id))
    }

    /// Calls it off. One that is already gone stays gone.
    public func cancel() throws(EngineError) {
        do {
            let _: Nothing = try session.run(.flowOriginCancel, Asked(origin: id))
        } catch {
            if case .command(code: "no_such_origin", _) = error { return }
            throw error
        }
    }
}

extension FlowLook {
    /// Sets a look going for the commit that brought `path`, which this
    /// look found, into the folder. Whatever look of this kind the
    /// folder had is called off.
    public func findOrigin(of path: Flow.Path) throws(EngineError) -> FlowOriginLook {
        struct Arguments: Encodable {
            var flow: UInt64
            var fingerprint: String
        }
        struct Started: Decodable {
            var origin: UInt64
        }
        let started: Started = try session.run(.flowOrigin, Arguments(flow: id, fingerprint: path.fingerprint ?? ""))
        return FlowOriginLook(owner: self, id: started.origin)
    }
}
