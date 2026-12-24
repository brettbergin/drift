import Foundation

/// The Flow Console: what sets what flow looks for in a folder, shown
/// in a tab of its own as one thing, and changed from there. What is
/// here is what the console says and works out; the tab draws it
/// (`FlowConsoleTab`, in DriftUI).
///
/// What it shows comes only from the engine (`flow.config`), and every
/// change goes back through it (`flow.config_edit`) with the version
/// last read, so a change made to the file by hand meanwhile is never
/// written over: the console reads the file again and says so.
public enum FlowConsole {
    /// A reference for building a symbol rule. This only proposes a spelling.
    /// Try It uses the selected language pack to find actual matches.
    public struct Example: Equatable {
        public let text: String
        public let symbol: String
        public var generalized: String? {
            guard symbol.contains("."), let last = symbol.split(separator: ".").last else { return nil }
            return "*." + last
        }

        public init?(_ source: String) {
            let text = source.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !text.isEmpty, text.utf8.count <= 2048, !text.contains(where: \.isNewline),
                  let prefix = text.range(of: #"^[a-zA-Z_][a-zA-Z_0-9]*(?:\.[a-zA-Z_][a-zA-Z_0-9]*)*(?=\s*(?:\(|$))"#, options:.regularExpression)
            else { return nil }
            let tail = text[prefix.upperBound...].trimmingCharacters(in: .whitespaces)
            guard tail.isEmpty || (tail.first == "(" && tail.last == ")"
                && !tail.dropFirst().dropLast().contains(where: { "();".contains($0) })) else { return nil }
            self.text = text
            symbol = String(text[prefix])
        }
    }

    /// What the console is called, in its tab and its menu.
    public static let title = "Flow Console"

    /// The parts of the console, down its side.
    public enum Section: String, CaseIterable, Sendable {
        case overview
        case rules
        case requirements
        case capabilities
        case reviews
        case look

        public var title: String {
            switch self {
            case .overview: "Overview"
            case .rules: "Sources & Sinks"
            case .requirements: "Rules"
            case .capabilities: "Capabilities"
            case .reviews: "Reviews"
            case .look: "Look"
            }
        }

        /// The system symbol beside its title.
        public var symbol: String {
            switch self {
            case .overview: "gauge.with.dots.needle.33percent"
            case .rules: "arrow.triangle.branch"
            case .requirements: "checkmark.shield"
            case .capabilities: "square.stack.3d.up"
            case .reviews: "checklist"
            case .look: "scope"
            }
        }
    }

    /// The title of the console's tab, for a folder called `folder`.
    public static func tabTitle(folder: String) -> String {
        "\(title): \(folder)"
    }

    // MARK: Counts

    /// What the side says beside `section`: how many there are of what
    /// it is about. `broken` is how many paths break a requirement, as
    /// the last check found, if one was made.
    public static func count(of section: Section, in config: FlowConfig, broken: Int? = nil) -> String? {
        switch section {
        case .overview:
            return config.problems.isEmpty ? nil : "\(config.problems.count) !"
        case .rules:
            let on = config.rules.count { $0.on && !$0.overridden }
            return "\(on)"
        case .requirements:
            guard !config.requirements.isEmpty else { return nil }
            if let broken, broken > 0 { return "\(config.requirements.count) \u{b7} \(broken) violated" }
            return "\(config.requirements.count)"
        case .capabilities:
            return CapabilitiesConsole.sideCount(config)
        case .reviews:
            let all = config.reviews.fine + config.reviews.fix
            return all == 0 ? nil : "\(all)"
        case .look:
            return nil
        }
    }

    // MARK: Overview

    /// The languages the packs' rules are for, in order.
    public static func languages(of config: FlowConfig) -> [String] {
        Array(Set(config.rules.filter { !$0.isFolders }.compactMap(\.language))).sorted()
    }

    /// What the Overview says, line by line: the folder's file, the
    /// languages covered, the rules on and off, what the last look
    /// found, how the requirements stand, and what is wrong.
    public static func overview(_ config: FlowConfig, found: Flow.Progress?, broken: Int?) -> [String] {
        var lines: [String] = []
        lines.append(config.exists ? "Rules of this folder: \(config.path)" : "This folder has no rules of its own yet: \(config.path) is made by the first change")
        let languages = languages(of: config)
        lines.append(languages.isEmpty ? "No language's rules are known" : "Languages: " + languages.joined(separator: ", "))
        let on = config.rules.count { $0.on && !$0.overridden }
        let off = config.rules.count { !$0.on }
        let own = config.rules.count(where: \.isFolders)
        lines.append("Rules: \(on) on, \(off) off, \(own) of this folder's own")
        if let found, found.done, !found.cancelled {
            var look = "Last look: \(plural(found.paths.count, "path")) in \(plural(found.files, "file"))"
            if let left = found.testsLeftOut, left > 0 { look += ", \(plural(left, "test file")) left out" }
            if found.truncated { look += ", stopped at a bound" }
            lines.append(look)
        } else {
            lines.append("No look has been made yet: Flow > Find Flows")
        }
        if config.requirements.isEmpty {
            lines.append("Rules: none, this folder has no rules yet")
        } else {
            var standing = "Rules: \(config.requirements.count)"
            switch broken {
            case nil: standing += ", not checked yet"
            case 0?: standing += ", all holding"
            case let broken?: standing += ", violated in \(plural(broken, "place"))"
            }
            let unknown = config.requirements.count { !$0.unknown.isEmpty }
            if unknown > 0 { standing += ", \(unknown) naming what no rule is" }
            lines.append(standing)
        }
        lines.append("Reviewed: \(config.reviews.fine) fine, \(config.reviews.fix) to fix")
        lines.append("Tests are " + (config.tests ? "looked through" : "left out"))
        return lines
    }

    public static func plural(_ count: Int, _ one: String) -> String {
        count == 1 ? "1 \(one)" : "\(count) \(one)s"
    }

    // MARK: Sources & Sinks

    /// The rules of one language and one table.
    public struct Group: Equatable, Sendable {
        /// The language; nil for a folder's rules of every language.
        public var language: String?
        public var role: FlowConfig.Role
        public var rules: [FlowConfig.Rule]

        /// What its heading says.
        public var title: String {
            "\(language ?? "Every language") · \(role.plural)"
        }
    }

    /// `rules`, by language and then by table, the languages in order
    /// and a folder's rules of every language last; only those `filter`
    /// is in the name, kind, framework, or language of, if it says
    /// anything.
    public static func groups(_ rules: [FlowConfig.Rule], filter: String = "") -> [Group] {
        let words = filter.lowercased().split(separator: " ").map(String.init)
        let kept = rules.filter { rule in
            let said = [rule.name, rule.kind, rule.framework ?? "", rule.language ?? "", rule.from].joined(separator: " ").lowercased()
            return words.allSatisfy { said.contains($0) }
        }
        let languages = Array(Set(kept.compactMap(\.language))).sorted().map { Optional($0) } + [nil]
        var groups: [Group] = []
        for language in languages {
            for role in FlowConfig.Role.allCases {
                let these = kept.filter { $0.language == language && $0.as == role }
                if !these.isEmpty { groups.append(Group(language: language, role: role, rules: these)) }
            }
        }
        return groups
    }

    /// How many of `paths` each rule makes a source or a sink of, by
    /// the rule's name.
    public static func pathCounts(_ paths: [Flow.Path]) -> [String: Int] {
        var counts: [String: Int] = [:]
        for path in paths {
            counts[path.source.rule, default: 0] += 1
            if path.sink.rule != path.source.rule { counts[path.sink.rule, default: 0] += 1 }
        }
        return counts
    }

    /// The names `disable` switches off that no rule has: each once,
    /// as written, to be taken out.
    public static func strays(_ config: FlowConfig) -> [String] {
        let named = Set(config.rules.map(\.name))
        var seen = Set<String>()
        return config.disable.filter { !named.contains($0) && seen.insert($0).inserted }
    }

    /// What a rule's row says of it, after its name.
    public static func detail(of rule: FlowConfig.Rule) -> String {
        var parts = [rule.kind]
        if let framework = rule.framework, !framework.isEmpty { parts.append(framework) }
        parts.append(rule.isFolders ? "this folder's" : "pack")
        if rule.overridden { parts.append("overridden by this folder") }
        if let argument = rule.argument { parts.append("judges argument \(argument)") }
        if rule.builds { parts.append("builds a command") }
        if let capability = rule.capability { parts.append("read as the capability \(capability)") }
        return parts.joined(separator: " · ")
    }

    /// The edit that makes `rule`, a pack's, the folder's own: a copy
    /// of it in the folder's file, for the language it is of, which
    /// then takes its place.
    public static func override(_ rule: FlowConfig.Rule) -> FlowConfig.Edit {
        .put(rule.as, FlowConfig.RuleEntry(rule))
    }

    /// A name for a new rule of the folder's that no rule has yet.
    public static func newName(_ role: FlowConfig.Role, in config: FlowConfig) -> String {
        let taken = Set(config.rules.filter(\.isFolders).map(\.name))
        let base = "New \(role.rawValue)"
        if !taken.contains(base) { return base }
        var number = 2
        while taken.contains("\(base) \(number)") { number += 1 }
        return "\(base) \(number)"
    }

    /// The names a symbols field lists, from what was typed in it:
    /// split at commas, each without the space around it.
    public static func symbols(from typed: String) -> [String] {
        typed.split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
    }

    // MARK: Requirements

    /// What a requirement says, as a sentence.
    public static func sentence(_ requirement: FlowConfig.Requirement) -> String {
        requirement.sentence
    }

    /// What a requirement's ends and mark can be chosen from: each
    /// kind and each name of the rules of that table, and `*`.
    public static func choices(_ role: FlowConfig.Role, in config: FlowConfig) -> [String] {
        let rules = config.rules.filter { $0.as == role && $0.on }
        var seen = Set<String>()
        var words: [String] = ["*"]
        for word in rules.map(\.kind).sorted() + rules.map(\.name).sorted() where seen.insert(word).inserted {
            words.append(word)
        }
        return words
    }

    /// A name for a new requirement that none has yet.
    public static func newRequirementName(in config: FlowConfig) -> String {
        let taken = Set(config.requirements.map(\.name))
        if !taken.contains("New rule") { return "New rule" }
        var number = 2
        while taken.contains("New rule \(number)") { number += 1 }
        return "New rule \(number)"
    }

    /// How many paths break the requirement called `name`, as `found`
    /// says. Nil without a check.
    public static func broken(_ name: String, in found: ArchRules.Progress?) -> Int? {
        guard let found else { return nil }
        return found.broken.count { $0.requirement == name }
    }

    // MARK: Reviews

    /// Whether the path a review is of was among what the last look
    /// found. Nil without a look.
    public static func wasFound(_ review: FlowConfig.Reviewed, in found: Flow.Progress?) -> Bool? {
        guard let found, found.done, !found.cancelled else { return nil }
        return found.paths.contains { $0.fingerprint == review.fingerprint }
    }

    // MARK: Look

    /// The least `bound` may be: a path of no hops is a source that
    /// is its own sink, but a look keeps at least one path.
    public static func least(_ bound: FlowConfig.Bound) -> Int {
        switch bound {
        case .depth, .returns: 0
        case .each, .limit: 1
        }
    }

    /// `value`, kept between the least and the most `bound` may be.
    public static func clamp(_ value: Int, _ bound: FlowConfig.Bound, in config: FlowConfig) -> Int {
        min(max(value, least(bound)), config.most[bound])
    }
}
