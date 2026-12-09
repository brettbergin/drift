import Foundation

/// Everything that sets what flow looks for in a folder, as the engine
/// says it at once (`flow.config`): every pack's rules and the
/// folder's own, each saying where it comes from and whether it is
/// switched off; what the folder requires; how far a look goes;
/// whether tests are read; and how many paths have been reviewed.
///
/// The Flow Console shows this, and changes the folder's
/// `.drift/flow.toml` through `FlowConfig.Edit`s, an entry at a time:
/// the rest of the file stays as a person wrote it.
public struct FlowConfig: Decodable, Equatable, Sendable {
    /// Which of the tables a rule is in.
    public enum Role: String, Codable, CaseIterable, Sendable {
        case source
        case sink
        case mark

        /// What a person calls one.
        public var title: String {
            switch self {
            case .source: "Source"
            case .sink: "Sink"
            case .mark: "Mark"
            }
        }

        /// What a person calls several.
        public var plural: String {
            switch self {
            case .source: "Sources"
            case .sink: "Sinks"
            case .mark: "Marks"
            }
        }
    }

    /// How far a look goes.
    public struct Bounds: Decodable, Equatable, Sendable {
        public var depth: Int
        public var returns: Int
        public var each: Int
        public var limit: Int

        public init(depth: Int, returns: Int, each: Int, limit: Int) {
            self.depth = depth
            self.returns = returns
            self.each = each
            self.limit = limit
        }

        public subscript(bound: Bound) -> Int {
            switch bound {
            case .depth: depth
            case .returns: returns
            case .each: each
            case .limit: limit
            }
        }
    }

    /// The bounds `[look]` may set.
    public enum Bound: String, Codable, CaseIterable, Sendable {
        case depth
        case returns
        case each
        case limit

        /// What a person calls it.
        public var title: String {
            switch self {
            case .depth: "Hops in a path"
            case .returns: "Hops that hand back"
            case .each: "Paths from one source to one sink"
            case .limit: "Paths in all"
            }
        }
    }

    /// A rule: a source, a sink, or a mark.
    public struct Rule: Decodable, Equatable, Sendable {
        public var `as`: Role
        public var name: String
        public var kind: String
        public var framework: String?
        /// The language it is for; nil for a folder's rule of every
        /// language.
        public var language: String?
        public var symbols: [String]
        public var query: String?
        public var defined: Defined?
        /// `pack` or `folder`.
        public var from: String
        /// Whether it is in force: not switched off by its name.
        public var on: Bool
        /// Whether one of the folder's own takes this pack rule's
        /// place.
        public var overridden: Bool
        /// Of a sink: the one argument judged, counted from 0; nil for
        /// every one.
        public var argument: Int?
        /// Of a sink: whether what it is handed builds a command, so
        /// that it is never judged fixed.
        public var builds: Bool

        public init(
            as role: Role, name: String, kind: String, framework: String? = nil, language: String? = nil,
            symbols: [String] = [], query: String? = nil, defined: Defined? = nil, from: String = "folder",
            on: Bool = true, overridden: Bool = false, argument: Int? = nil, builds: Bool = false
        ) {
            self.argument = argument
            self.builds = builds
            self.as = role
            self.name = name
            self.kind = kind
            self.framework = framework
            self.language = language
            self.symbols = symbols
            self.query = query
            self.defined = defined
            self.from = from
            self.on = on
            self.overridden = overridden
        }

        /// Whether it is the folder's own, written in its file.
        public var isFolders: Bool { from == "folder" }
    }

    /// The one function a rule's calls are to be calls of.
    public struct Defined: Codable, Equatable, Sendable {
        public var file: String
        public var line: UInt64

        public init(file: String, line: UInt64) {
            self.file = file
            self.line = line
        }
    }

    /// What the folder requires of its paths.
    public struct Requirement: Decodable, Equatable, Sendable {
        public var name: String
        public var from: String
        public var to: String
        public var through: String?
        public var message: String?
        /// What it names that no rule is.
        public var unknown: [String]

        public init(name: String, from: String, to: String, through: String? = nil, message: String? = nil, unknown: [String] = []) {
            self.name = name
            self.from = from
            self.to = to
            self.through = through
            self.message = message
            self.unknown = unknown
        }
    }

    /// What has been said of the folder's paths.
    public struct Reviews: Decodable, Equatable, Sendable {
        public var fine: Int
        public var fix: Int
        public var problem: String?
        /// Each path that has been said of. Nil from an engine that
        /// gives only the counts.
        public var paths: [Reviewed]?
    }

    /// One path that has been said of.
    public struct Reviewed: Decodable, Equatable, Sendable {
        public var fingerprint: String
        public var title: String
        public var verdict: Flow.Verdict
        public var note: String

        public init(fingerprint: String, title: String, verdict: Flow.Verdict, note: String = "") {
            self.fingerprint = fingerprint
            self.title = title
            self.verdict = verdict
            self.note = note
        }
    }

    /// The folder's `.drift/flow.toml`.
    public var path: String
    /// Whether that file is there.
    public var exists: Bool
    /// The file's version, to hand back with an edit; empty for none.
    public var version: String
    /// What is wrong with the file, if it cannot be read.
    public var problem: String?
    /// The names it switches off.
    public var disable: [String]
    /// Whether tests are looked through.
    public var tests: Bool
    /// Whether a look puts its calls to the language servers.
    public var servers: Bool
    /// The bounds a look goes by.
    public var look: Bounds
    /// Those `[look]` sets.
    public var lookSet: [String: Int]
    /// Those a look goes by when `[look]` says nothing.
    public var usual: Bounds
    /// The most each may be.
    public var most: Bounds
    public var rules: [Rule]
    public var requirements: [Requirement]
    public var reviews: Reviews
    public var reviewsPath: String
    /// Everything wrong with the rules.
    public var problems: [String]

    /// What an edit did: the file, whether it changed, and its version
    /// now.
    public struct Edited: Decodable, Equatable, Sendable {
        public var path: String
        public var changed: Bool
        public var version: String
    }

    /// Where a rule not yet written would find its places
    /// (`flow.config_try`): the Flow Console's Try It.
    public struct Tried: Decodable, Equatable, Sendable {
        public struct Place: Decodable, Equatable, Sendable {
            /// The file, from the folder.
            public var file: String
            /// From 0.
            public var line: Int
            public var column: Int
            public var endLine: Int
            public var endColumn: Int
            /// Its line, to show.
            public var text: String
        }

        public var places: [Place]
        /// Whether there are more than were given.
        public var truncated: Bool
        /// Why the rule can find nothing, if it cannot.
        public var problem: String?

        public init(places: [Place] = [], truncated: Bool = false, problem: String? = nil) {
            self.places = places
            self.truncated = truncated
            self.problem = problem
        }
    }

    /// A rule as an edit puts it in the folder's file.
    public struct RuleEntry: Encodable, Equatable, Sendable {
        public var name: String
        public var kind: String
        public var framework: String?
        public var language: String?
        public var query: String?
        public var symbols: [String]
        public var defined: Defined?
        /// A sink's argument judged; left out for every one.
        public var argument: Int?
        /// True for a sink that builds a command; left out otherwise.
        public var builds: Bool?

        public init(
            name: String, kind: String, framework: String? = nil, language: String? = nil, query: String? = nil,
            symbols: [String] = [], defined: Defined? = nil, argument: Int? = nil, builds: Bool = false
        ) {
            self.argument = argument
            self.builds = builds ? true : nil
            self.name = name
            self.kind = kind
            self.framework = framework
            self.language = language
            self.query = query
            self.symbols = symbols
            self.defined = defined
        }

        /// What `rule` says, to be written as the folder's own.
        public init(_ rule: Rule) {
            self.init(
                name: rule.name, kind: rule.kind, framework: rule.framework, language: rule.language,
                query: rule.query, symbols: rule.symbols, defined: rule.defined,
                argument: rule.argument, builds: rule.builds
            )
        }
    }

    /// A requirement as an edit puts it.
    public struct RequirementEntry: Encodable, Equatable, Sendable {
        public var name: String
        public var from: String
        public var to: String
        public var through: String?
        public var message: String?

        public init(name: String, from: String, to: String, through: String? = nil, message: String? = nil) {
            self.name = name
            self.from = from
            self.to = to
            self.through = through
            self.message = message
        }

        public init(_ requirement: Requirement) {
            self.init(
                name: requirement.name, from: requirement.from, to: requirement.to,
                through: requirement.through, message: requirement.message
            )
        }
    }

    /// One change to the folder's file (`flow.config_edit`).
    public enum Edit: Encodable, Equatable, Sendable {
        /// Switches the rules of a name off, in every language.
        case disable(String)
        /// Switches them on again.
        case enable(String)
        /// Whether test files are looked through.
        case tests(Bool)
        /// Whether a look puts its calls to the language servers.
        case servers(Bool)
        /// Sets a bound; nil takes it out, for the usual.
        case look(Bound, Int?)
        /// Adds a rule, or changes the one called `was` (or its own
        /// name) where it is.
        case put(Role, RuleEntry, was: String? = nil)
        /// Takes a rule out.
        case remove(Role, String)
        /// Adds a requirement, or changes the one called `was`.
        case require(RequirementEntry, was: String? = nil)
        /// Takes a requirement out.
        case unrequire(String)

        private enum Keys: String, CodingKey {
            case op, name, value, bound, `as`, rule, was, requirement, on
        }

        public func encode(to encoder: any Encoder) throws {
            var container = encoder.container(keyedBy: Keys.self)
            switch self {
            case let .disable(name):
                try container.encode("disable", forKey: .op)
                try container.encode(name, forKey: .name)
            case let .enable(name):
                try container.encode("enable", forKey: .op)
                try container.encode(name, forKey: .name)
            case let .tests(value):
                try container.encode("tests", forKey: .op)
                try container.encode(value, forKey: .value)
            case let .servers(on):
                try container.encode("servers", forKey: .op)
                try container.encode(on, forKey: .on)
            case let .look(bound, value):
                try container.encode("look", forKey: .op)
                try container.encode(bound, forKey: .bound)
                try container.encodeIfPresent(value, forKey: .value)
            case let .put(role, rule, was):
                try container.encode("put", forKey: .op)
                try container.encode(role, forKey: .as)
                try container.encode(rule, forKey: .rule)
                try container.encodeIfPresent(was, forKey: .was)
            case let .remove(role, name):
                try container.encode("remove", forKey: .op)
                try container.encode(role, forKey: .as)
                try container.encode(name, forKey: .name)
            case let .require(requirement, was):
                try container.encode("require", forKey: .op)
                try container.encode(requirement, forKey: .requirement)
                try container.encodeIfPresent(was, forKey: .was)
            case let .unrequire(name):
                try container.encode("unrequire", forKey: .op)
                try container.encode(name, forKey: .name)
            }
        }
    }
}

extension Workspace {
    /// Everything that sets what flow looks for in the folder.
    public func flowConfig() throws(EngineError) -> FlowConfig {
        struct Arguments: Encodable {
            var workspace: UInt64
        }
        return try session.run(.flowConfig, Arguments(workspace: id))
    }

    /// Makes `edits` to the folder's `.drift/flow.toml`, all of them or
    /// none. Given the `version` `flowConfig()` said, an edit to a file
    /// changed since is refused (`changed`); `bad_rules` says what the
    /// edits would have made that a look could not read.
    @discardableResult
    public func editFlowConfig(_ edits: [FlowConfig.Edit], version: String? = nil) throws(EngineError) -> FlowConfig.Edited {
        struct Arguments: Encodable {
            var workspace: UInt64
            var edits: [FlowConfig.Edit]
            var version: String?
        }
        return try session.run(.flowConfigEdit, Arguments(workspace: id, edits: edits, version: version))
    }

    /// Where a rule of `language`, a source, a sink or a mark, with
    /// `query` or `symbols`, would find its places in the folder's
    /// files. Nothing is written.
    public func tryFlowRule(
        as role: FlowConfig.Role, language: String, query: String?, symbols: [String]
    ) throws(EngineError) -> FlowConfig.Tried {
        struct Arguments: Encodable {
            var workspace: UInt64
            var `as`: FlowConfig.Role
            var language: String
            var query: String?
            var symbols: [String]
        }
        return try session.run(.flowConfigTry, Arguments(workspace: id, as: role, language: language, query: query, symbols: symbols))
    }
}
