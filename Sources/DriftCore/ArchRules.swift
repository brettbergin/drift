import Foundation

// Architecture rules: what a folder requires of its paths. A folder's
// `.drift/flow.toml` marks what places are for (`[[mark]]`: a check of
// a login, an escape) and says what it requires (`[[require]]`): that
// every path by calls from some sources to some sinks passes a mark, or
// that there is none. The engine checks (`arch.*`, docs/flow.md), marks
// what breaks one in the text, and says it as a problem; this is what
// it found, as the shell holds and says it.
//
// It is by calls, as every path is: a mark on the way is passed whether
// or not it checks the data, and nothing here words it as more.

/// What a folder requires of its paths, and what breaks it.
public enum ArchRules {
    /// A requirement, and how many paths break it.
    public struct Requirement: Decodable, Equatable, Sendable {
        public var name: String
        public var from: String
        public var to: String
        /// The marks a path is to pass. Nil: no path may go at all.
        public var through: String?
        public var broken: Int

        public init(name: String, from: String, to: String, through: String?, broken: Int) {
            self.name = name
            self.from = from
            self.to = to
            self.through = through
            self.broken = broken
        }

        /// What it requires, in a few words.
        public var said: String {
            let from = from == "*" ? "any source" : from
            let to = to == "*" ? "any sink" : to
            if let through { return "every path from \(from) to \(to) passes \(through)" }
            return "no path from \(from) to \(to)"
        }
    }

    /// A path that breaks a requirement: where its sink is, which is
    /// where it is marked, and what is said there.
    public struct Broken: Decodable, Equatable, Sendable {
        public var requirement: String
        public var through: String?
        public var said: String
        public var file: String
        public var at: Flow.Place
        public var path: Flow.Path

        /// What it is known by from one check to the next: the
        /// requirement and the path's fingerprint, or where it is if it
        /// has none.
        var identity: String {
            "\(requirement)\n\(path.fingerprint ?? "\(file):\(at.line)")"
        }
    }

    /// How a check is getting on, and, once it is done, what it found.
    public struct Progress: Decodable, Equatable, Sendable {
        public var done: Bool
        public var cancelled: Bool
        public var files: Int
        public var read: Int
        public var requirements: [Requirement]
        public var broken: [Broken]
        public var truncated: Bool
        public var problems: [String]

        public init(
            done: Bool = true, cancelled: Bool = false, files: Int = 0, read: Int = 0, requirements: [Requirement],
            broken: [Broken] = [], truncated: Bool = false, problems: [String] = []
        ) {
            self.done = done
            self.cancelled = cancelled
            self.files = files
            self.read = read
            self.requirements = requirements
            self.broken = broken
            self.truncated = truncated
            self.problems = problems
        }
    }

    /// Whether `text`, a folder's own rules, requires anything: has a
    /// `[[require]]` that is not a comment. A folder that requires
    /// nothing is not checked as it is written in.
    public static func requires(in text: String) -> Bool {
        text.split(separator: "\n").contains { line in
            line.trimmingCharacters(in: .whitespaces).hasPrefix("[[require]]")
        }
    }

    /// What the status line says of a check that is done: how many
    /// rules are broken and the first, or nil if none is.
    public static func summary(of progress: Progress) -> String? {
        let broken = progress.requirements.filter { $0.broken > 0 }
        guard let first = broken.first else { return nil }
        let count = broken.count == 1 ? "1 architecture rule broken" : "\(broken.count) architecture rules broken"
        return "\(count): \(first.name)"
    }

    /// What the Settings window says of how a folder's rules stand:
    /// how many are broken as a check last found them, or why that is
    /// not known. `requires` is whether the folder's file requires
    /// anything; `waiting` whether rules have been changed in the
    /// window and not applied, which no check has seen.
    public static func standing(of progress: Progress?, requires: Bool, waiting: Bool) -> String {
        guard requires else {
            return waiting ? "Nothing is required yet: what is here waits for Apply." : "This folder requires nothing yet."
        }
        guard let progress else {
            return "Not checked yet: the rules are checked in a window with this folder in front."
        }
        let broken = progress.requirements.filter { $0.broken > 0 }
        let paths = broken.reduce(0) { $0 + $1.broken }
        let all = progress.requirements.count
        var said: String
        if broken.isEmpty {
            said = all == 1 ? "The 1 rule holds: no path breaks it." : "All \(all) rules hold: no path breaks one."
        } else {
            said = "\(broken.count) of \(all) \(all == 1 ? "rule is" : "rules are") broken, by \(paths) \(paths == 1 ? "path" : "paths")."
        }
        if waiting { said += " Counted before the changes that wait for Apply." }
        return said
    }

    /// What the Settings window says beside one requirement: how many
    /// paths break it as it was last checked, or nothing if no check
    /// knows it by that name.
    public static func standing(of name: String, in progress: Progress?) -> String {
        guard let found = progress?.requirements.first(where: { $0.name == name }) else { return "" }
        switch found.broken {
        case 0: return "holds"
        case 1: return "1 path breaks it"
        default: return "\(found.broken) paths break it"
        }
    }

    /// What breaks a rule in `progress` that did not in `before`.
    public static func newlyBroken(_ progress: Progress, before: Progress?) -> [Broken] {
        let had = Set((before?.broken ?? []).map(\.identity))
        return progress.broken.filter { !had.contains($0.identity) }
    }

    /// A row of the list of what is broken.
    public struct Row: Equatable, Sendable {
        public var title: String
        public var detail: String
        public var file: String
        public var at: TextPosition
    }

    /// What is broken, as a list shows it: the requirement, then where
    /// and what is said there.
    public static func rows(of progress: Progress) -> [Row] {
        progress.broken.map { broken in
            let prefix = "\(broken.requirement): "
            let said = broken.said.hasPrefix(prefix) ? String(broken.said.dropFirst(prefix.count)) : broken.said
            return Row(
                title: broken.requirement,
                detail: "\(broken.file):\(broken.at.line + 1)   \(said)",
                file: broken.file,
                at: broken.at.start
            )
        }
    }
}

/// A check of a folder's requirements, under way or over.
public final class ArchCheck {
    public let session: EngineSession
    public let id: UInt64

    private struct Asked: Encodable {
        var check: UInt64
    }

    fileprivate init(session: EngineSession, id: UInt64) {
        self.session = session
        self.id = id
    }

    /// How it is getting on; and, once it is done, what breaks each
    /// requirement. The first time it is answered done, the engine
    /// marks what is broken in what is open.
    public func poll() throws(EngineError) -> ArchRules.Progress {
        try session.run(.archPoll, Asked(check: id))
    }

    /// Does not return until the check is over. For tests.
    public func wait() throws(EngineError) {
        let _: Nothing = try session.run(.archWait, Asked(check: id))
    }

    /// Calls the check off. One that is already gone stays gone.
    public func cancel() throws(EngineError) {
        do {
            let _: Nothing = try session.run(.archCancel, Asked(check: id))
        } catch {
            if case .command(code: "no_such_check", _) = error { return }
            throw error
        }
    }
}

extension Workspace {
    /// Sets a check of the folder's requirements going. Whatever check
    /// the folder had is called off. Text that is open and not saved
    /// is read as it is in the editor.
    public func checkArchitecture() throws(EngineError) -> ArchCheck {
        struct Start: Encodable {
            var workspace: UInt64
        }
        struct Started: Decodable {
            var check: UInt64
        }
        let started: Started = try session.run(.archStart, Start(workspace: id))
        return ArchCheck(session: session, id: started.check)
    }

    /// Marks calls of `name` as being for `kind` (`auth`) in the
    /// folder's own rules, for its requirements to name.
    @discardableResult
    public func markForArchitecture(_ name: String, as kind: String) throws(EngineError) -> Flow.Marked {
        struct Arguments: Encodable {
            var workspace: UInt64
            var name: String
            var `as`: String
            var kind: String
        }
        return try session.run(.flowMark, Arguments(workspace: id, name: name, as: "mark", kind: kind))
    }
}
