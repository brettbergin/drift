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
    /// A requirement, and how many paths or calls break it.
    public struct Requirement: Decodable, Equatable, Sendable {
        public var name: String
        public var from: String
        public var to: String
        /// The marks a path is to pass. Nil: no path may go at all.
        public var through: String?
        /// How the mark is to be passed, said when it is by value.
        public var by: String?
        /// The marks whose calls it is about (Only Here), and where they
        /// may be made.
        public var calls: String?
        public var onlyIn: [String]
        /// How many break it for sure and are not accepted.
        public var broken: Int
        /// How many drift could not tell of. They never block.
        public var uncertain: Int
        /// How many the folder's `.drift/accepted.toml` accepts.
        public var accepted: Int
        /// The capability it holds to its places (`capability =`), if it
        /// is one over a capability.
        public var capability: String?

        public init(
            name: String, from: String, to: String, through: String?, by: String? = nil, calls: String? = nil,
            onlyIn: [String] = [], broken: Int, uncertain: Int = 0, accepted: Int = 0, capability: String? = nil
        ) {
            self.name = name
            self.from = from
            self.to = to
            self.through = through
            self.by = by
            self.calls = calls
            self.onlyIn = onlyIn
            self.broken = broken
            self.uncertain = uncertain
            self.accepted = accepted
            self.capability = capability
        }

        private enum CodingKeys: String, CodingKey {
            case name, from, to, through, by, calls, onlyIn, broken, uncertain, accepted, capability
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            name = try container.decode(String.self, forKey: .name)
            from = try container.decodeIfPresent(String.self, forKey: .from) ?? ""
            to = try container.decodeIfPresent(String.self, forKey: .to) ?? ""
            through = try container.decodeIfPresent(String.self, forKey: .through)
            by = try container.decodeIfPresent(String.self, forKey: .by)
            calls = try container.decodeIfPresent(String.self, forKey: .calls)
            onlyIn = try container.decodeIfPresent([String].self, forKey: .onlyIn) ?? []
            broken = try container.decodeIfPresent(Int.self, forKey: .broken) ?? 0
            uncertain = try container.decodeIfPresent(Int.self, forKey: .uncertain) ?? 0
            accepted = try container.decodeIfPresent(Int.self, forKey: .accepted) ?? 0
            capability = try container.decodeIfPresent(String.self, forKey: .capability)
        }

        /// What it requires, as a sentence, whatever kind it is
        /// (`Assertions.sentence`; `CapabilitiesConsole.heldSentence`).
        public var said: String {
            if let capability { return CapabilitiesConsole.heldSentence(capability, onlyIn: onlyIn) }
            return Assertions.sentence(from: from, to: to, through: through, byValue: by == "value", calls: calls, onlyIn: onlyIn)
        }

        /// What breaks one of its kind, in a word: a path, a write, a
        /// call.
        func breaks(many: Bool) -> String {
            if capability != nil { return many ? "calls" : "call" }
            switch Assertions.Kind.of(from: from, through: through, calls: calls) {
            case .onlyHere: return many ? "calls" : "call"
            case .everyWrite: return many ? "writes" : "write"
            default: return many ? "paths" : "path"
            }
        }
    }

    /// What breaks a requirement: a path at its sink, a write, or a call
    /// made where it may not be. Where it is, which is where it is
    /// marked, and what is said there.
    public struct Broken: Decodable, Equatable, Sendable {
        public var requirement: String
        public var through: String?
        public var by: String?
        /// Whether drift could not tell: said, never counted as broken.
        public var uncertain: Bool
        /// Whether the folder's `.drift/accepted.toml` accepts it.
        public var accepted: Bool
        public var said: String
        public var file: String
        public var at: Flow.Place
        /// What it is known by from one check to the next.
        public var fingerprint: String?
        /// For a call made where it may not be: the marks the
        /// requirement is about, what is called as written, and where it
        /// may be.
        public var calls: String?
        public var callee: String?
        /// The callee with what it is sent to, where the engine says.
        public var shown: String?
        public var onlyIn: [String]
        /// For a call that carries a capability where it may not be: what
        /// it carries, why, and what to use.
        public var capability: CapabilityBreak?
        /// For a dependency a manifest lists that the lock does not
        /// record: which. It has no path of its own; its path is its
        /// line, at both ends.
        public var package: PackageBreak?
        public var path: Flow.Path

        private enum CodingKeys: String, CodingKey {
            case requirement, through, by, uncertain, accepted, said, file, at, fingerprint, calls, callee, shown, onlyIn, path
            case capability, package
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            requirement = try container.decode(String.self, forKey: .requirement)
            through = try container.decodeIfPresent(String.self, forKey: .through)
            by = try container.decodeIfPresent(String.self, forKey: .by)
            uncertain = try container.decodeIfPresent(Bool.self, forKey: .uncertain) ?? false
            accepted = try container.decodeIfPresent(Bool.self, forKey: .accepted) ?? false
            said = try container.decodeIfPresent(String.self, forKey: .said) ?? ""
            file = try container.decode(String.self, forKey: .file)
            at = try container.decode(Flow.Place.self, forKey: .at)
            fingerprint = try container.decodeIfPresent(String.self, forKey: .fingerprint)
            calls = try container.decodeIfPresent(String.self, forKey: .calls)
            callee = try container.decodeIfPresent(String.self, forKey: .callee)
            shown = try container.decodeIfPresent(String.self, forKey: .shown)
            onlyIn = try container.decodeIfPresent([String].self, forKey: .onlyIn) ?? []
            capability = try container.decodeIfPresent(CapabilityBreak.self, forKey: .capability)
            package = try container.decodeIfPresent(PackageBreak.self, forKey: .package)
            if let path = try container.decodeIfPresent(Flow.Path.self, forKey: .path) {
                self.path = path
            } else {
                // A place, with no path (a new package's line): the
                // place at both ends.
                let end = Flow.End(rule: requirement, kind: package == nil ? "place" : "package", file: file, function: nil, functionAt: nil, at: at, text: "", indent: nil)
                path = Flow.Path(source: end, hops: [], sink: end, confidence: 1.0, fingerprint: fingerprint)
            }
        }

        /// What it is known by: its own fingerprint, or its path's.
        public var knownBy: String? { fingerprint ?? path.fingerprint }

        /// Whether it is one the gate would block on: drift is sure of it
        /// and nobody accepted it.
        public var blocks: Bool { !uncertain && !accepted }

        /// Whether it would break once a person confirmed what drift read
        /// of its package (docs/capabilities.md, "Confirmed"): said apart
        /// from what drift is not sure of, and never blocking.
        public var waitsForConfirmation: Bool { capability?.unconfirmed != nil }

        /// What it is known by from one check to the next: the
        /// requirement and its fingerprint, or where it is if it has
        /// none.
        var identity: String {
            "\(requirement)\n\(knownBy ?? "\(file):\(at.line)")"
        }
    }

    /// A proposed call replacement verified against a private copy of the source.
    public struct Repair: Decodable, Sendable {
        public let file, approved, before, after, example, call: String
        public let line, definition: Int
    }

    /// How a check is getting on, and, once it is done, what it found.
    public struct Progress: Decodable, Equatable, Sendable {
        public var done: Bool
        public var verification: String?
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
        let count = broken.count == 1 ? "1 rule violated" : "\(broken.count) rules violated"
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
        let places = broken.reduce(0) { $0 + $1.broken }
        let all = progress.requirements.count
        var said: String
        if broken.isEmpty {
            said = all == 1 ? "The 1 rule holds: nothing violates it." : "All \(all) rules hold: nothing violates one."
        } else {
            said = "\(broken.count) of \(all) \(all == 1 ? "rule is" : "rules are") violated, in \(places) \(places == 1 ? "place" : "places")."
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
        case 1: return "1 \(found.breaks(many: false)) violates it"
        default: return "\(found.broken) \(found.breaks(many: true)) violate it"
        }
    }

    /// What breaks a rule in `progress` that did not in `before`: only
    /// what drift is sure of and nobody accepted.
    public static func newlyBroken(_ progress: Progress, before: Progress?) -> [Broken] {
        let had = Set((before?.broken ?? []).filter(\.blocks).map(\.identity))
        return progress.broken.filter { $0.blocks && !had.contains($0.identity) }
    }

    /// Whether anything in `progress` breaks a rule as the gate would
    /// block it.
    public static func blocks(_ progress: Progress?) -> Bool {
        progress?.broken.contains(where: \.blocks) ?? false
    }

    /// What is said in the status line once a check is done, given the
    /// check before: a break that is new as it appears, and the last one
    /// going. What is accepted, and what drift is not sure of, is not
    /// news.
    public static func news(_ progress: Progress, before: Progress?) -> String? {
        let new = newlyBroken(progress, before: before)
        if let first = new.first {
            let more = new.count == 1 ? "" : " (and \(new.count - 1) more)"
            return "Violates \(first.requirement): \(first.file):\(first.at.line + 1)\(more)"
        }
        return blocks(before) && !blocks(progress) ? "No rule is violated now" : nil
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
        progress.broken.filter { !$0.accepted }.map { broken in
            let prefix = "\(broken.requirement): "
            let said = broken.said.hasPrefix(prefix) ? String(broken.said.dropFirst(prefix.count)) : broken.said
            return Row(
                title: broken.requirement,
                detail: "\(broken.file):\(broken.at.line + 1)   \(said)\(broken.waitsForConfirmation ? "   (not confirmed)" : broken.uncertain ? "   (not sure)" : "")",
                file: broken.file,
                at: broken.at.start
            )
        }
    }
}

/// A check of a folder's requirements, under way or over.
public final class ArchCheck {
    private let owner: Workspace
    public var session: EngineSession { owner.session }
    public let id: UInt64

    private struct Asked: Encodable {
        var check: UInt64
    }

    fileprivate init(owner: Workspace, id: UInt64) {
        self.owner = owner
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
    /// Check the proposed line without replacing diagnostics or editing the document.
    public func previewRepair(_ fingerprint: String) throws(EngineError) -> (ArchCheck, ArchRules.Repair) {
        struct Start: Encodable {
            var workspace: UInt64
            var preview: String
        }
        struct Started: Decodable {
            var check: UInt64
            var preview: ArchRules.Repair
        }
        let started: Started = try session.run(.archStart, Start(workspace: id, preview: fingerprint))
        return (ArchCheck(owner: self, id: started.check), started.preview)
    }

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
        return ArchCheck(owner: self, id: started.check)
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
