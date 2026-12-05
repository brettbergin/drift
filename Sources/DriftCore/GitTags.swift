import Foundation

// Tags and submodules, as the engine's git has them: listed, and what
// is done to them asked for without waiting, as the rest of `Git` is.

extension Git {
    /// A tag: a name for a commit, which may say something of its own.
    public struct Tag: Decodable, Equatable, Sendable {
        /// Its name: `v1.0`.
        public var name: String
        /// The commit it is on.
        public var commit: String
        /// Whether it is an object of its own, with a message, rather
        /// than a name and nothing more.
        public var annotated: Bool
        /// The first line of what it says, if it is annotated.
        public var message: String?
        /// When it was made, if it is annotated; when its commit was,
        /// if not. In seconds since 1970.
        public var time: Int64
    }

    /// A repository checked out inside this one, at a commit this one
    /// records.
    public struct Submodule: Decodable, Equatable, Sendable {
        /// How a submodule stands.
        public enum State: String, Decodable, Sendable {
            /// Recorded and not checked out: its folder is empty.
            case notInitialized = "not_initialized"
            /// The commit recorded is checked out, and nothing in it
            /// has changed.
            case upToDate = "up_to_date"
            /// Another commit is checked out in it.
            case moved
            /// It has changes of its own, or files git does not know.
            case changed
        }

        /// Its name in `.gitmodules`, which is often its path.
        public var name: String
        /// Where it is, from the repository's top folder.
        public var path: String
        /// Where it is cloned from, as `.gitmodules` says.
        public var url: String?
        /// The commit the repository records for it.
        public var recorded: String
        /// The commit checked out in it, if it is checked out.
        public var checkedOut: String?
        public var state: State
    }

    // MARK: Tags

    /// Every tag, in the order git gives them.
    @discardableResult
    public func tags(
        in workspace: Workspace, then: @escaping (Result<[Tag], Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Tags: Decodable {
            var tags: [Tag]
        }
        return try ask(.gitTags, In(workspace: workspace.id), read: { try $0.read(as: Tags.self).tags }, then: then)
    }

    private struct Tagged: Encodable {
        var workspace: UInt64
        var name: String
        var target: String?
        var message: String?
        var confirmed = false
    }

    /// Makes the tag `name` on `target`, or where the checkout is.
    /// With a `message` the tag is annotated, and says it.
    @discardableResult
    public func createTag(
        _ name: String, at target: String? = nil, message: String?, in workspace: Workspace,
        then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try tell(.gitTagCreate, Tagged(workspace: workspace.id, name: name, target: target, message: message), then: then)
    }

    /// Deletes the tag `name`, here only. Asks first.
    @discardableResult
    public func deleteTag(
        _ name: String, in workspace: Workspace, confirmed: Bool, then: @escaping (Result<Asked, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try askFirst(.gitTagDelete, Tagged(workspace: workspace.id, name: name, confirmed: confirmed), then: then)
    }

    /// Pushes the tag `name`, alone, to the remote the branch follows,
    /// or `origin`. It can be called off, as a fetch can.
    @discardableResult
    public func pushTag(
        _ name: String, in workspace: Workspace, then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        try tell(.gitTagPush, Tagged(workspace: workspace.id, name: name), then: then)
    }

    /// Checks out the commit `name` is on (a tag, or a commit) with no
    /// branch checked out. git refuses if changes would be lost.
    @discardableResult
    public func checkOut(
        _ name: String, in workspace: Workspace, then: @escaping (Result<Void, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Arguments: Encodable {
            var workspace: UInt64
            var name: String
            var detach = true
        }
        return try tell(.gitSwitch, Arguments(workspace: workspace.id, name: name), then: then)
    }

    /// `tags` with the newest first. Those made at one moment are put
    /// by name, the higher number first: `v1.10` before `v1.9`.
    public static func newestFirst(_ tags: [Tag]) -> [Tag] {
        tags.sorted { one, other in
            if one.time != other.time { return one.time > other.time }
            return one.name.compare(other.name, options: .numeric) == .orderedDescending
        }
    }

    // MARK: Submodules

    /// Every submodule the repository records, with how each stands,
    /// by path.
    @discardableResult
    public func submodules(
        in workspace: Workspace, then: @escaping (Result<[Submodule], Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Submodules: Decodable {
            var submodules: [Submodule]
        }
        return try ask(
            .gitSubmodules, In(workspace: workspace.id), read: { try $0.read(as: Submodules.self).submodules }, then: then
        )
    }

    /// Checks out in each submodule at `paths`, or in every one if
    /// there are none, the commit the repository records for it; with
    /// `initializing`, cloning those not yet checked out. Asks first
    /// if one has moved or has changes of its own. It may go to the
    /// network, and can be called off, as a fetch can.
    @discardableResult
    public func updateSubmodules(
        _ paths: [String] = [], initializing: Bool, in workspace: Workspace, confirmed: Bool,
        then: @escaping (Result<Asked, Failure>) -> Void
    ) throws(EngineError) -> RequestID {
        struct Arguments: Encodable {
            var workspace: UInt64
            var paths: [String]
            var `init`: Bool
            var confirmed: Bool
        }
        return try askFirst(
            .gitSubmoduleUpdate, Arguments(workspace: workspace.id, paths: paths, init: initializing, confirmed: confirmed),
            then: then
        )
    }
}

extension Git.Tag {
    /// The tag in a line for a list: its commit, the day it was made
    /// in `zone`, and what it says, if it says anything.
    public func summary(in zone: TimeZone = .current) -> String {
        let says = message.flatMap { $0.isEmpty ? nil : $0 }
        return ([String(commit.prefix(7)), Git.day(time, in: zone)] + (says.map { [$0] } ?? [])).joined(separator: "   ")
    }
}

extension Git.Submodule {
    /// How it stands, in a few words for a list.
    public var summary: String {
        let was = String(recorded.prefix(7))
        let now = String((checkedOut ?? recorded).prefix(7))
        return switch state {
        case .notInitialized: "not checked out yet: \(was) is recorded"
        case .upToDate: "up to date, at \(now)"
        case .moved: "moved: \(now) is checked out, \(was) is recorded"
        case .changed: "has changes of its own, at \(now)"
        }
    }
}
