import Foundation

// Assertions: what a folder says must stay true of it, as the Flow
// Console's Assertions section shows and changes it (docs/assertions.md,
// "In the editor"; docs/flow.md, "The Flow Console").
//
// An assertion is a `[[require]]` of the folder's `.drift/flow.toml`, of
// one of four kinds: paths pass a mark, every write goes through one,
// calls are made only here, or there is no path. This is the part that
// is not drawing: each kind as a sentence, the form that writes one and
// what is wrong with it before the engine is asked, how each stands
// (broken, not sure, accepted), the census a folder is adopted from and
// what choosing a way would write, the breaks that were accepted, and
// how the gate and the seal stand, in words. drift for Linux says the
// same, in the same words (`linux/crates/drift-shell/src/assertions.rs`).
//
// The answers read here are the engine's (`flow.config`, `arch.poll`,
// `flow.census_poll`, `flow.census_propose`: docs/commands.md) and the
// gate's (`drift gate status --json`, `drift gate seal --status --json`:
// docs/gate.md). Nothing here words a path as a finding that data
// arrives, and nothing blocks on what drift is not sure of.

public enum Assertions {
    /// The dot between the parts of a line.
    public static let dot = "  \u{b7}  "

    static func count(_ n: Int, _ one: String, _ many: String) -> String {
        n == 1 ? "1 \(one)" : "\(n) \(many)"
    }

    static func whereOf(_ file: String, _ at: Flow.Place) -> String {
        "\(file):\(at.line + 1)"
    }

    // MARK: Kinds and sentences

    /// What an assertion is about.
    public enum Kind: CaseIterable, Equatable, Sendable {
        /// Every path from some sources to some sinks passes a mark.
        case through
        /// Every call of a sink is handed what passed a mark (no `from`).
        case everyWrite
        /// The calls of a mark are made only in the places listed.
        case onlyHere
        /// There is no path from some sources to some sinks.
        case noPath

        /// What the chooser calls it.
        public var title: String {
            switch self {
            case .through: "Must pass through"
            case .everyWrite: "Every write passes through"
            case .onlyHere: "Only allowed here"
            case .noPath: "Must never reach"
            }
        }

        /// What it holds, on a line under the chooser.
        public var about: String {
            switch self {
            case .through: "Every path, by calls, from these sources to these sinks passes the mark on the way."
            case .everyWrite: "Every call of these sinks, whatever reaches it, is handed what the mark made."
            case .onlyHere:
                "Calls of this are made only in the places listed. A call anywhere else violates it, the moment it is written."
            case .noPath: "No path, by calls, leads from these sources to these sinks."
            }
        }

        /// The kind of a requirement that says these.
        public static func of(from: String, through: String?, calls: String?) -> Kind {
            if calls != nil { return .onlyHere }
            if from.trimmingCharacters(in: .whitespaces).isEmpty { return .everyWrite }
            if let through, !through.trimmingCharacters(in: .whitespaces).isEmpty { return .through }
            return .noPath
        }
    }

    /// The families the packs ship, as the engine's census calls them:
    /// the kind of their marks, and what a person calls it.
    public static let families: [(kind: String, title: String)] = [
        ("cipher", "Encryption"),
        ("password-hash", "Password hashing"),
        ("hash", "Hashing"),
        ("token", "Tokens"),
        ("random", "Randomness"),
        ("sql-connect", "Database connections"),
        ("http-client", "HTTP clients"),
        ("subprocess", "Subprocesses"),
        ("deserialize", "Unsafe loading"),
    ]

    /// The kind of the mark that choosing a sanctioned way writes: the
    /// answer, not a family.
    public static let sanctioned = "sanctioned"

    /// What a person calls the family `kind`, if the packs ship it.
    public static func familyTitle(_ kind: String) -> String? {
        families.first { $0.kind == kind }?.title
    }

    private static func named(_ word: String, _ any: String) -> String {
        switch word.trimmingCharacters(in: .whitespaces) {
        case "*": any
        case "": "nothing named"
        case let word: word
        }
    }

    /// A requirement as a sentence, whatever kind it is: "Paths from
    /// request to sql pass auth", "Every call of datastore is handed
    /// what encrypt made", "No path from request to eval", "Calls of
    /// cipher are made only in app/security/crypto.py::seal".
    public static func sentence(
        from: String, to: String, through: String?, byValue: Bool, calls: String?, onlyIn: [String]
    ) -> String {
        let through = through.map { $0.trimmingCharacters(in: .whitespaces) }.flatMap { $0.isEmpty ? nil : $0 }
        let sink = named(to, "any sink")
        switch Kind.of(from: from, through: through, calls: calls) {
        case .onlyHere:
            let places = onlyIn.isEmpty ? "no place named" : onlyIn.joined(separator: ", ")
            return "Calls of \(named(calls ?? "", "any mark")) are made only in \(places)"
        case .everyWrite:
            guard let through else { return "Every call of \(sink) is handed only what is written out" }
            return byValue
                ? "Every call of \(sink) is handed what \(named(through, "any mark")) made"
                : "Every call of \(sink) is handed what passed \(named(through, "any mark"))"
        case .noPath:
            return "No path from \(named(from, "any source")) to \(sink)"
        case .through:
            let said = "Paths from \(named(from, "any source")) to \(sink) pass \(named(through ?? "", "any mark"))"
            return byValue ? "\(said), by value: what reaches \(sink) came out of it" : said
        }
    }

    // MARK: How an assertion stands

    /// How one assertion stands after the last check.
    public struct Standing: Equatable, Sendable {
        /// Breaks drift is sure of that nobody accepted.
        public var broken: Int
        /// What drift could not tell of. These never block.
        public var unsure: Int
        /// Breaks the folder's `.drift/accepted.toml` accepts.
        public var accepted: Int
        /// Whether the folder has been checked at all.
        public var checked: Bool
        /// What it names that nothing is: it could never be broken.
        public var unknown: [String]

        /// What the row says after the sentence: "2 broken  ·  1 not
        /// sure  ·  3 accepted", "Holds", "Not checked yet".
        public var said: String {
            if !unknown.isEmpty { return "It can never be violated: \(unknown.joined(separator: "; "))" }
            if !checked { return "Not checked yet" }
            var parts = [broken == 0 ? "Holds" : "\(broken) violated"]
            if unsure > 0 { parts.append("\(unsure) not sure") }
            if accepted > 0 { parts.append("\(accepted) allowed") }
            return parts.joined(separator: dot)
        }

        /// Whether the row is marked as holding: checked, and nothing
        /// sure breaks it.
        public var holds: Bool { checked && broken == 0 }
    }

    /// How `requirement` stands, by the last check.
    public static func standing(_ requirement: FlowConfig.Requirement, checked: ArchRules.Progress?) -> Standing {
        let found = checked?.requirements.first { $0.name == requirement.name }
        return Standing(
            broken: found?.broken ?? 0, unsure: found?.uncertain ?? 0, accepted: found?.accepted ?? 0,
            checked: checked != nil, unknown: requirement.unknown
        )
    }

    /// How a break stands.
    public enum BreakState: Int, Comparable, Sendable {
        /// drift is sure of it and nobody accepted it: the gate blocks it.
        case broken
        /// drift could not tell: said, and never blocks.
        case notSure
        /// The folder's `.drift/accepted.toml` accepts it.
        case accepted

        public static func < (a: BreakState, b: BreakState) -> Bool { a.rawValue < b.rawValue }
    }

    /// One break, as `flow.accept` takes it.
    public struct AcceptBreak: Encodable, Equatable, Sendable {
        public var fingerprint: String
        public var requirement: String
        /// Where it is: `app/db.py:12`.
        public var place: String

        public init(fingerprint: String, requirement: String, place: String) {
            self.fingerprint = fingerprint
            self.requirement = requirement
            self.place = place
        }

        private enum Keys: String, CodingKey {
            case fingerprint, requirement
            case place = "where"
        }

        public func encode(to encoder: any Encoder) throws {
            var container = encoder.container(keyedBy: Keys.self)
            try container.encode(fingerprint, forKey: .fingerprint)
            try container.encode(requirement, forKey: .requirement)
            try container.encode(place, forKey: .place)
        }
    }

    /// One break of an assertion, as its row lists it.
    public struct BreakRow: Equatable, Sendable {
        /// What is said at the place, without the assertion's name twice.
        public var title: String
        /// Where, and how it stands if not plainly broken.
        public var detail: String
        public var file: String
        public var at: Flow.Place
        public var fingerprint: String?
        public var state: BreakState
        /// What `flow.accept` takes for it, when it can be accepted: a
        /// break drift is sure of, with a fingerprint, not accepted yet.
        public var accept: AcceptBreak?
    }

    /// What a break says, without its requirement's name in front.
    static func saidOf(_ broken: ArchRules.Broken) -> String {
        let prefix = "\(broken.requirement): "
        return broken.said.hasPrefix(prefix) ? String(broken.said.dropFirst(prefix.count)) : broken.said
    }

    /// The breaks of the assertion `name` in the last check: the broken
    /// first, then what drift is not sure of, then the accepted.
    public static func breakRows(_ checked: ArchRules.Progress?, name: String) -> [BreakRow] {
        let rows = (checked?.broken ?? []).filter { $0.requirement == name }.map { broken -> BreakRow in
            let state: BreakState = broken.accepted ? .accepted : broken.uncertain ? .notSure : .broken
            let place = whereOf(broken.file, broken.at)
            let fingerprint = broken.knownBy
            // An Only Here break names what is called there, where the
            // assertion's own message stands in its title.
            let title = saidOf(broken)
            var shown = place
            if let callee = broken.callee.map({ shownOr(broken.shown, $0) }), !callee.isEmpty, !title.contains(callee) {
                shown = "\(place)\(dot)calls \(callee)"
            }
            let detail = switch state {
            case .broken: shown
            case .notSure: "\(shown)\(dot)not sure: it does not block"
            case .accepted: "\(shown)\(dot)allowed"
            }
            return BreakRow(
                title: title, detail: detail, file: broken.file, at: broken.at, fingerprint: fingerprint, state: state,
                accept: state == .broken ? fingerprint.map { AcceptBreak(fingerprint: $0, requirement: broken.requirement, place: place) } : nil
            )
        }
        // Stable: in the order the check gave them, within a state.
        return rows.enumerated().sorted { ($0.element.state, $0.offset) < ($1.element.state, $1.offset) }.map(\.element)
    }

    /// What the side of the console says beside Assertions: how many
    /// there are, and how many breaks drift is sure of.
    public static func sideCount(_ config: FlowConfig, checked: ArchRules.Progress?) -> String {
        let broken = checked?.requirements.reduce(0) { $0 + $1.broken } ?? 0
        return broken > 0 ? "\(config.requirements.count) \u{b7} \(broken) violated" : "\(config.requirements.count)"
    }

    // MARK: The form

    /// One thing a field of the form can name, and what the chooser
    /// calls it.
    public struct Choice: Equatable, Sendable {
        /// What is written: `*`, a kind, or a rule's name.
        public var value: String
        /// What a person reads: "Any source", "Encryption (cipher)".
        public var title: String

        public init(value: String, title: String) {
            self.value = value
            self.title = title
        }
    }

    /// `*`, then every kind rules of `role` have, then every name, each
    /// once.
    static func words(_ config: FlowConfig, _ role: String) -> [String] {
        let of = config.rules.filter { $0.as.rawValue == role }
        var words = ["*"]
        for word in Set(of.map(\.kind)).sorted() + Set(of.map(\.name)).sorted() where !words.contains(word) {
            words.append(word)
        }
        return words
    }

    /// What a field of the form may name, from the folder's catalog.
    /// `what` is `source`, `sink`, `mark` (a mark to pass), or `calls`
    /// (the marks an Only Here is about): `*`, then every kind, the
    /// packs' families under their plain titles, then every rule's
    /// name. A value the form holds that is none of them comes last,
    /// said as not known.
    public static func choices(_ config: FlowConfig, what: String, current: String) -> [Choice] {
        let of = what == "calls" ? "mark" : what
        let any = switch what {
        case "source": "Any source"
        case "sink": "Any sink"
        default: "Any mark"
        }
        var choices = [Choice(value: "*", title: any)]
        for word in words(config, of).dropFirst() {
            // The sanctioned way is the answer to an Only Here, not what
            // one is about.
            if what == "calls", word == sanctioned { continue }
            let title = of == "mark" ? familyTitle(word).map { "\($0) (\(word))" } ?? word : word
            choices.append(Choice(value: word, title: title))
        }
        if !current.isEmpty, !choices.contains(where: { $0.value == current }) {
            choices.append(Choice(value: current, title: "\(current) (not known)"))
        }
        return choices
    }

    /// Whether `place`, one of an Only Here's places, names somewhere:
    /// a glob of files, or a glob and a function after `::`. As the
    /// engine reads one.
    public static func placeIsRight(_ place: String) -> Bool {
        let blank = { (text: Substring) in text.trimmingCharacters(in: .whitespaces).isEmpty }
        guard let split = place.range(of: "::") else { return !blank(Substring(place)) }
        let file = place[..<split.lowerBound]
        let function = place[split.upperBound...]
        return !blank(file) && !blank(function)
            && function.replacingOccurrences(of: "::", with: ".").split(separator: ".", omittingEmptySubsequences: false).allSatisfy { !blank($0) }
    }

    /// An assertion being written in the console's form, kept as it is
    /// typed.
    public struct Draft: Equatable, Sendable {
        public var kind: Kind = .through
        public var name = ""
        public var from = "*"
        public var to = "*"
        public var through = ""
        /// Whether the mark is passed only by what it made. On for an
        /// assertion made here.
        public var byValue = true
        public var calls = ""
        public var onlyIn: [String] = []
        public var message = ""

        /// A new assertion: paths pass a mark, by value.
        public init() {}

        /// The form for a requirement the folder has, as it is.
        public init(_ requirement: FlowConfig.Requirement) {
            kind = requirement.kind
            name = requirement.name
            from = requirement.from
            to = requirement.to
            through = requirement.through ?? ""
            byValue = requirement.byValue
            calls = requirement.calls ?? ""
            onlyIn = requirement.onlyIn
            message = requirement.message ?? ""
        }

        /// Changes its kind, keeping what the new kind also says. A kind
        /// about paths that had no source named is about any.
        public mutating func setKind(_ kind: Kind) {
            self.kind = kind
            if kind == .through || kind == .noPath, from.trimmingCharacters(in: .whitespaces).isEmpty { from = "*" }
            if kind != .onlyHere, to.trimmingCharacters(in: .whitespaces).isEmpty { to = "*" }
        }

        /// Adds a place the calls may be made, once. Whether it was
        /// added.
        @discardableResult
        public mutating func addPlace(_ place: String) -> Bool {
            let place = place.trimmingCharacters(in: .whitespaces)
            guard !place.isEmpty, !onlyIn.contains(place) else { return false }
            onlyIn.append(place)
            return true
        }

        /// The requirement it writes: only what its kind says.
        public var requirement: FlowConfig.Requirement {
            func word(_ text: String) -> String { text.trimmingCharacters(in: .whitespaces) }
            let through = word(through).isEmpty ? nil : word(through)
            let message = word(message).isEmpty ? nil : word(message)
            var requirement = FlowConfig.Requirement(name: word(name), from: "", to: "", message: message)
            switch kind {
            case .onlyHere:
                requirement.calls = word(calls)
                requirement.onlyIn = onlyIn.map(word).filter { !$0.isEmpty }
            case .through:
                requirement.from = word(from)
                requirement.to = word(to)
                requirement.by = byValue ? "value" : "call"
                requirement.through = through
            case .everyWrite:
                requirement.to = word(to)
                requirement.by = byValue && through != nil ? "value" : "call"
                requirement.through = through
            case .noPath:
                requirement.from = word(from)
                requirement.to = word(to)
                requirement.by = "call"
            }
            return requirement
        }

        /// It as a sentence, as it would read once written.
        public var sentence: String { requirement.sentence }

        /// What is wrong with it, as the engine would refuse it: nothing,
        /// if it can be written. `was` is the name of the one being
        /// changed.
        public func problems(_ config: FlowConfig, was: String?) -> [String] {
            var problems: [String] = []
            func empty(_ text: String) -> Bool { text.trimmingCharacters(in: .whitespaces).isEmpty }
            let name = name.trimmingCharacters(in: .whitespaces)
            if name.isEmpty {
                problems.append("Give it a name")
            } else if name != was, config.requirements.contains(where: { $0.name == name }) {
                problems.append("Another rule is called \"\(name)\"")
            }
            switch kind {
            case .onlyHere:
                if empty(calls) { problems.append("Choose what the calls are of") }
                let places = onlyIn.filter { !empty($0) }
                if places.isEmpty { problems.append("Add at least one place the calls may be made") }
                for wrong in places where !placeIsRight(wrong) {
                    problems.append("\"\(wrong)\" names no place: a file, a glob of files, or file::function")
                }
            case .through:
                if empty(from) { problems.append("Choose where the paths are from") }
                if empty(to) { problems.append("Choose where the paths are to") }
                if empty(through) { problems.append("Choose the mark the paths are to pass") }
            case .everyWrite:
                if empty(to) { problems.append("Choose what is written to") }
            case .noPath:
                if empty(from) { problems.append("Choose where the paths are from") }
                if empty(to) { problems.append("Choose where the paths are to") }
            }
            return problems
        }

        /// The edit that writes it, called `was` before if it was
        /// another.
        public func edit(was: String?) -> FlowConfig.Edit {
            requirement.edit(was: was)
        }
    }

    // MARK: The census

    /// What a family calls, as it is written, and how often.
    public struct Callee: Decodable, Equatable, Sendable {
        public var callee: String
        /// What is called with what it is sent to (`OpenSSL::Cipher.new`,
        /// whose `callee` is `new`): what to show. Nil from an engine
        /// that does not say it.
        public var shown: String?
        public var calls: Int

        /// What to show of it: `shown`, else `callee`.
        public var said: String { shownOr(shown, callee) }
    }

    /// What to show of a call: `shown` where the engine says it, else
    /// `callee`.
    static func shownOr(_ shown: String?, _ callee: String) -> String {
        guard let shown, !shown.isEmpty else { return callee }
        return shown
    }

    /// One call of a family, made by a way itself.
    public struct Direct: Decodable, Equatable, Sendable {
        public var callee: String
        /// What to show in its place, if the engine says (`Callee.shown`).
        public var shown: String?
        public var rule: String
        public var at: Flow.Place
        public var text: String
    }

    /// One call of a way's function, from elsewhere in the folder.
    public struct CallerSite: Decodable, Equatable, Sendable {
        public var file: String
        public var function: String?
        public var at: Flow.Place
        public var unsure: Bool

        /// "app/accounts.py:7  in register", and "(not sure)" where drift
        /// matched it by name alone.
        public var said: String {
            var said = whereOf(file, at)
            said += function.map { "  in \($0)" } ?? "  at the top of the file"
            if unsure { said += "  (not sure)" }
            return said
        }
    }

    /// Where a row goes: a file of the folder, at a place.
    public struct Jump: Equatable, Sendable {
        public var file: String
        /// From 0.
        public var line: UInt64
        public var column: UInt64

        public init(file: String, line: UInt64, column: UInt64) {
            self.file = file
            self.line = line
            self.column = column
        }
    }

    /// One manner in which a folder does what a family is for.
    public struct Way: Decodable, Equatable, Sendable {
        /// `wrapper` (a function others call) or `direct`.
        public var kind: String
        public var function: String?
        public var file: String
        /// The way as a requirement's `only_in` writes it.
        public var place: String
        /// Where the function's name is; nil at the top of a file.
        public var at: Flow.Place?
        public var calls: Int
        public var direct: [Direct]
        public var callers: Int
        public var unsure: Int
        public var callerSites: [CallerSite]

        /// Its row's title: the place, the top of a file said as that.
        public var title: String {
            function != nil ? place : "\(file) (top level)"
        }

        /// Its row's first line: the function, which is what a person
        /// chooses; the top of a file by the file's own name.
        public var name: String {
            function ?? "\(file.split(separator: "/").last.map(String.init) ?? file), at the top of the file"
        }

        /// Its row's second line: the file it is in, from the folder.
        public var fileSaid: String { file }

        /// What it calls, as written, each once: "Fernet", "AES.new x2".
        public var callees: String {
            var seen: [(callee: String, times: Int)] = []
            for direct in direct {
                let shown = shownOr(direct.shown, direct.callee)
                if let index = seen.firstIndex(where: { $0.callee == shown }) {
                    seen[index].times += 1
                } else {
                    seen.append((shown, 1))
                }
            }
            return seen.map { $0.times > 1 ? "\($0.callee) x\($0.times)" : $0.callee }.joined(separator: ", ")
        }

        /// Its row's second line: who calls it, with how many drift is
        /// not sure of, and what it calls.
        public var detail: String {
            var said: String
            if callers > 0 {
                said = count(callers, "caller", "callers")
                if unsure > 0 { said += " (\(unsure) not sure)" }
            } else if function != nil {
                said = "direct: nothing calls it"
            } else {
                said = "direct: at the top of the file"
            }
            let callees = callees
            return callees.isEmpty ? said : "\(said)\(dot)calls \(callees)"
        }

        /// Where choosing its row goes: the function's name, or its first
        /// call of the family.
        public var jump: (file: String, at: Flow.Place)? {
            (at ?? direct.first?.at).map { (file, $0) }
        }
    }

    /// How a folder does one thing today: every way.
    public struct Family: Decodable, Equatable, Sendable {
        /// The marks' kind: `cipher`.
        public var kind: String
        /// What a person calls it: "Encryption".
        public var title: String
        public var calls: Int
        public var uses: Int
        public var ways: [Way]
        public var libraries: [String]
        public var callees: [Callee]
        /// Of a family read as a capability: its name (`encryption`).
        public var capability: String?

        /// "Encryption (cipher)"; a folder's own family is its kind alone.
        public var heading: String {
            title.isEmpty || title == kind ? kind : "\(title) (\(kind))"
        }

        /// "4 ways, 10 uses".
        public var counts: String {
            "\(count(ways.count, "way", "ways")), \(count(uses, "use", "uses"))"
        }

        /// "4 ways, 10 uses", and the capability it is read as where it
        /// is one.
        public var countsReadAs: String {
            capability.map { "\(counts)\(dot)read as the capability \($0)" } ?? counts
        }

        /// What it calls, the most called first; those called as often
        /// keep the engine's order.
        public var calleesByCalls: [Callee] {
            callees.enumerated()
                .sorted { ($0.element.calls, -$0.offset) > ($1.element.calls, -$1.offset) }
                .map(\.element)
        }

        /// Summarize ties and distinguish a leading call from a majority.
        public var summary: String {
            let ranked = calleesByCalls
            guard let most = ranked.first else { return counts }
            if ranked.count == 1 { return "\(counts)\(dot)calls \(most.said)" }
            let tied = ranked.prefix { $0.calls == most.calls }.count
            if tied > 1 { return "\(counts)\(dot)\(tied) calls tied at \(most.calls) each" }
            let qualifier = most.calls > calls / 2 ? "mostly" : "most frequent"
            return "\(counts)\(dot)\(qualifier) \(most.said)"
        }

        /// "Read as the capability hashing", where it is read as one.
        public var readAs: String? {
            capability.map { "Read as the capability \($0)" }
        }

        /// What it calls in all: "AES.new 2, Fernet 2".
        public var called: String {
            callees.map { "\($0.said) \($0.calls)" }.joined(separator: ", ")
        }
    }

    // MARK: A family in Standardize

    /// How many of what a family calls are listed until all are asked
    /// for.
    public static let calleesAtFirst = 5

    /// What a family calls, as its card lists it when open.
    public struct CalleeRows: Equatable, Sendable {
        /// The most called first.
        public var rows: [Callee]
        /// The button under them, where there are more than a few:
        /// "Show All 34", or "Show Top 5" once all are shown.
        public var toggle: String?
    }

    /// What `family` calls, the most called first and those called as
    /// often in the engine's order: a few, or `all` of them.
    public static func calleeRows(_ family: Family, all: Bool) -> CalleeRows {
        let sorted = family.calleesByCalls
        guard sorted.count > calleesAtFirst else { return CalleeRows(rows: sorted, toggle: nil) }
        return all
            ? CalleeRows(rows: sorted, toggle: "Show Top \(calleesAtFirst)")
            : CalleeRows(rows: Array(sorted.prefix(calleesAtFirst)), toggle: "Show All \(sorted.count)")
    }

    /// The heading over what a family calls: "What it calls (34)".
    public static func whatItCalls(_ family: Family) -> String {
        "What it calls (\(family.callees.count))"
    }

    /// The heading over a family's ways: "Ways (271)".
    public static func waysHeading(_ family: Family) -> String {
        "Ways (\(family.ways.count))"
    }

    /// The way already chosen for a family: the assertion that holds its
    /// calls to some places.
    public struct Chosen: Equatable, Hashable, Sendable {
        /// The assertion's name: "One way to encrypt".
        public var requirement: String
        public var onlyIn: [String]
        /// Whether it is one over the capability the family is read as,
        /// which Capabilities changes, not an Only Here of its own.
        public var byCapability: Bool

        /// "The one way is chosen: only in app/crypto.py::seal (One way
        /// to encrypt)", and where to change it.
        public var said: String {
            let places = onlyIn.isEmpty ? "no place named" : onlyIn.joined(separator: ", ")
            let change = byCapability
                ? "It is enforced in Capabilities: change it there."
                : "Choose Again takes the rule out, and its ways are offered again."
            return "The standard way is chosen: only in \(places) (\(requirement)). \(change)"
        }

        /// Whether `way` is one of the places chosen.
        public func isChosen(_ way: Way) -> Bool {
            onlyIn.contains(way.place)
        }
    }

    /// What a way that is the chosen one says in place of its button.
    public static let theOneWay = "The standard way"

    /// The way already chosen for `family`, by the folder's
    /// `requirements`: an Only Here over its calls, or one over the
    /// capability it is read as. Nil while none is: then each way is
    /// offered.
    public static func chosen(_ family: Family, requirements: [FlowConfig.Requirement]) -> Chosen? {
        if let own = requirements.first(where: { $0.calls == family.kind && !$0.onlyIn.isEmpty }) {
            return Chosen(requirement: own.name, onlyIn: own.onlyIn, byCapability: false)
        }
        if let capability = family.capability,
           let over = requirements.first(where: { $0.capability == capability && !$0.onlyIn.isEmpty }) {
            return Chosen(requirement: over.name, onlyIn: over.onlyIn, byCapability: true)
        }
        return nil
    }

    /// A family as Standardize lists it: its place in the census, and
    /// the way chosen for it, if one is.
    public struct Listed: Equatable, Sendable {
        /// Its place among the census's families.
        public var number: Int
        public var family: Family
        public var chosen: Chosen?
    }

    /// The census's families as Standardize lists them: those with no
    /// standard chosen first, which is what there is to do, then those
    /// already standardized. Each keeps its order within its part.
    public static func listed(_ families: [Family], requirements: [FlowConfig.Requirement]) -> [Listed] {
        let all = families.enumerated().map {
            Listed(number: $0.offset, family: $0.element, chosen: chosen($0.element, requirements: requirements))
        }
        return all.filter { $0.chosen == nil } + all.filter { $0.chosen != nil }
    }

    /// How many families have no standard chosen yet: what Standardize
    /// counts.
    public static func toChoose(_ families: [Family], requirements: [FlowConfig.Requirement]) -> Int {
        families.count { chosen($0, requirements: requirements) == nil }
    }

    /// The heading over the families already standardized.
    public static func alreadyStandardized(_ count: Int) -> String {
        "Already standardized (\(count))"
    }

    /// What `flow.census_poll` says.
    public struct Census: Decodable, Equatable, Sendable {
        public var done = false
        public var cancelled = false
        public var files = 0
        public var read = 0
        /// What it is doing, as the engine says: `reading`, `counting`,
        /// `done`, `cancelled`. Nil from an engine that does not say.
        public var phase: String?
        public var testsLeftOut = 0
        public var problems: [String] = []
        public var families: [Family] = []

        public init(done: Bool = false, cancelled: Bool = false, files: Int = 0, read: Int = 0, phase: String? = nil) {
            self.done = done
            self.cancelled = cancelled
            self.files = files
            self.read = read
            self.phase = phase
        }

        /// Whether it is under way: its button waits, and a spinner turns.
        public var working: Bool { !done && !cancelled }

        /// What is said over the families: how it is getting on, or what
        /// it found.
        public var said: String {
            if cancelled { return "The scan was stopped." }
            if !done {
                // What it is doing is the engine's to say (`phase`): every
                // file read is not yet the end of it.
                if phase == "counting" {
                    return "Counting the ways: \(read) of \(files) files read, working out who calls what..."
                }
                if files == 0 { return "Counting the ways: listing the folder's files..." }
                return "Counting the ways: \(read) of \(files) files read..."
            }
            if read < files && !problems.isEmpty { return "Incomplete scan. Read \(read) of \(files) files. Check the skipped files below." }
            if families.isEmpty {
                let result = read == 0 ? "No source files were scanned." : "No calls matched a built-in pattern or project mark in " + count(read, "file", "files") + "."
                if testsLeftOut > 0 {
                    return "Scan complete. " + result + " Excluded \(count(testsLeftOut, "test file", "test files")). Set tests = true to include them."
                }
                return "Scan complete. " + result + " Check the folder and language support, or add a project mark in Rules."
            }
            let several = families.count { $0.ways.count > 1 }
            var said = "\(count(families.count, "family", "families")) found in \(count(files, "file", "files"))."
            if several > 0 { said += " \(several == 1 ? "1 is" : "\(several) are") done more than one way." }
            if testsLeftOut > 0 { said += " \(count(testsLeftOut, "test file", "test files")) left out." }
            return said
        }
    }

    /// One call that would break a proposed assertion today.
    public struct ProposedBreak: Decodable, Equatable, Sendable {
        public var fingerprint: String
        public var requirement: String
        public var file: String
        public var function: String?
        public var at: Flow.Place
        public var callee: String
        /// What to show in its place, if the engine says (`Callee.shown`).
        public var shown: String?
        public var text: String
        public var said: String

        /// What is called and in which function: "Fernet  in export_rows".
        /// With `place` under it, it is `line` on two lines.
        public var what: String {
            "\(shownOr(shown, callee))  \(function.map { "in \($0)" } ?? "at the top of the file")"
        }

        /// Where it is: "billing/export.py:6".
        public var place: String { whereOf(file, at) }

        /// "billing/export.py:6  Fernet  in export_rows".
        public var line: String {
            "\(whereOf(file, at))  \(what)"
        }
    }

    /// What `flow.census_propose` says: what choosing would write, and
    /// break.
    public struct Proposal: Decodable, Equatable, Sendable {
        public var kind: String
        /// The requirement, as `flow.config_edit` takes it.
        public var requirement: JSONValue
        public var mark: JSONValue?
        /// What to hand `flow.config_edit` when the person says.
        public var edits: [JSONValue]
        /// What the edits alone write, as TOML.
        public var written: String
        public var allowed: Int
        public var breaks: [ProposedBreak]
        /// The folder's requirements about the same calls already.
        public var already: [String]
        public var path: String
        /// Why the rules file would not take the edits.
        public var problem: String?

        /// The assertion's name.
        public var name: String {
            requirement["name"]?.string ?? "The rule"
        }

        /// What to show before writing it.
        public func confirm() -> Confirm {
            let onlyIn = (requirement["only_in"]?.array ?? []).compactMap(\.string)
            let calls = requirement["calls"]?.string ?? kind
            var body = sentence(from: "", to: "", through: nil, byValue: false, calls: calls, onlyIn: onlyIn) + "."
            if let mark, !mark.isNull { body += " The function is marked as the standard way." }
            if !already.isEmpty {
                body += " This folder already has a rule about the same calls: \(already.joined(separator: ", "))."
            }
            if let problem { body += " It cannot be written: \(problem)" }
            let n = breaks.count
            let debt = n == 0
                ? "Nothing violates it today."
                : "\(n == 1 ? "1 call violates it" : "\(n) calls violate it") today. \(n == 1 ? "It is allowed as an exception" : "They are allowed as exceptions") in .drift/accepted.toml, so the commit check blocks only what is new:"
            return Confirm(
                heading: name, body: body, written: written, debt: debt, breaks: breaks.map(\.line),
                parts: breaks.map { ConfirmBreak(what: $0.what, place: $0.place, line: $0.line) },
                canWrite: problem == nil && !edits.isEmpty, button: n == 0 ? "Write" : "Write and Allow \(n)"
            )
        }

        /// What `flow.accept` takes for the breaks it would accept as
        /// debt.
        public func accepts() -> [AcceptBreak] {
            breaks.map {
                AcceptBreak(
                    fingerprint: $0.fingerprint, requirement: $0.requirement.isEmpty ? name : $0.requirement,
                    place: whereOf($0.file, $0.at)
                )
            }
        }
    }

    /// Why a break that was there when its assertion was made is
    /// accepted.
    public static let whyBefore = "there before the rule"

    /// What is shown before a proposal is written, for the person to
    /// confirm.
    public struct Confirm: Equatable, Sendable {
        /// The assertion's name: "One way to encrypt".
        public var heading: String
        /// What it says, and anything to know first.
        public var body: String
        /// What is written to `.drift/flow.toml`, as TOML.
        public var written: String
        /// What is said over the breaks.
        public var debt: String
        /// Each call that breaks it today, a line each.
        public var breaks: [String]
        /// The same, each as what is called, and where.
        public var parts: [ConfirmBreak] = []
        /// Whether it can be written at all.
        public var canWrite: Bool
        /// What the button that writes says.
        public var button: String
    }

    /// One call that breaks a proposal, as the confirmation lists it: what
    /// is called and in which function, then where.
    public struct ConfirmBreak: Equatable, Sendable {
        public var what: String
        public var place: String
        /// Both on one line.
        public var line: String
    }

    /// Who accepts a break: git's `user.name`, or the login name.
    public static func who(gitName: String?, login: String?) -> String {
        [gitName, login].compactMap { $0?.trimmingCharacters(in: .whitespacesAndNewlines) }.first { !$0.isEmpty } ?? "someone"
    }

    /// What `flow.accept` takes: these breaks, why, and who.
    public struct AcceptArguments: Encodable, Equatable, Sendable {
        public var workspace: UInt64
        public var breaks: [AcceptBreak]
        public var why: String
        public var by: String

        public init(workspace: UInt64, breaks: [AcceptBreak], why: String, by: String) {
            self.workspace = workspace
            self.breaks = breaks
            self.why = why.trimmingCharacters(in: .whitespacesAndNewlines)
            self.by = by.trimmingCharacters(in: .whitespacesAndNewlines)
        }
    }

    /// What is said once `flow.accept` has answered.
    public static func acceptedSaid(written: Int, waitsForSeal: Bool) -> String {
        var said = switch written {
        case 0: "Allowed already: nothing was written"
        case 1: "1 violation allowed in .drift/accepted.toml"
        default: "\(written) violations allowed in .drift/accepted.toml"
        }
        if waitsForSeal, written > 0 { said += ". It waits for sign-off: Sign Off in the Flow Console, or drift gate seal" }
        return said
    }

    /// What is said once `flow.unaccept` has answered.
    public static func unacceptedSaid(removed: [String], waitsForSeal: Bool) -> String {
        if removed.isEmpty { return "It was not an allowed exception: nothing was removed" }
        return waitsForSeal
            ? "The violation is no longer allowed. This waits for sign-off"
            : "The violation is no longer allowed: the commit check blocks it again"
    }

    // MARK: Make This the Sanctioned Way

    /// The function the caret is on or in.
    public struct Function: Equatable, Sendable {
        /// Its name with what it is written in: `Vault.seal`.
        public var name: String
        /// Its own name: `seal`.
        public var last: String
        /// The line its name is on, from 0.
        public var line: UInt64
        public var column: UInt64

        public init(name: String, last: String, line: UInt64, column: UInt64) {
            self.name = name
            self.last = last
            self.line = line
            self.column = column
        }

        /// It as a requirement's `only_in` writes it, in `file`.
        public func place(in file: String) -> String {
            "\(file)::\(name)"
        }
    }

    /// The function `caret` is on or in, by the document's outline: the
    /// outermost function or method that holds it, named with the
    /// classes it is written in. A function written inside another is
    /// its function's, as the census counts it.
    public static func function(at caret: TextPosition, in symbols: [OutlineSymbol]) -> Function? {
        let around = Breadcrumbs.around(caret, in: symbols)
        guard let at = around.firstIndex(where: { $0.kind == "function" || $0.kind == "method" }) else { return nil }
        let symbol = around[at]
        return Function(
            name: around[...at].map(\.name).joined(separator: "."), last: symbol.name, line: symbol.line, column: symbol.column
        )
    }

    /// A family the function calls itself: what it can be made the one
    /// way to do.
    public struct Sanction: Equatable, Sendable {
        /// The family's kind: `cipher`.
        public var kind: String
        /// What the chooser calls it: "Encryption (cipher): calls Fernet".
        public var title: String
        /// The way's place, for `flow.census_propose`.
        public var place: String
    }

    /// The families the function at `function` of `file` calls itself,
    /// by the census: the most called way first.
    public static func sanctions(_ census: Census, file: String, function: Function) -> [Sanction] {
        var found: [(callers: Int, sanction: Sanction)] = []
        for family in census.families {
            for way in family.ways where way.file == file && (way.at?.line == function.line || way.function == function.name) {
                found.append((way.callers, Sanction(kind: family.kind, title: "\(family.heading): calls \(way.callees)", place: way.place)))
            }
        }
        return found.enumerated().sorted { ($1.element.callers, $0.offset) < ($0.element.callers, $1.offset) }.map(\.element.sanction)
    }

    /// A mark's kind from a person's words: "Check the login" is
    /// `check-the-login`.
    public static func kindWord(_ words: String) -> String {
        var kind = ""
        for character in words.trimmingCharacters(in: .whitespacesAndNewlines) {
            if character.isLetter || character.isNumber {
                kind += character.lowercased()
            } else if !kind.isEmpty, !kind.hasSuffix("-") {
                kind += "-"
            }
        }
        while kind.hasSuffix("-") { kind.removeLast() }
        return kind
    }

    /// What Make This the Sanctioned Way writes for words of the
    /// person's own: a mark on the function, of a kind made from the
    /// words, and the form to open, filled in as far as is known. No
    /// assertion is guessed.
    public struct OwnWords: Equatable, Sendable {
        /// The mark's kind.
        public var kind: String
        /// The edit that writes the mark.
        public var edit: FlowConfig.Edit
        /// The form to open: paths pass the mark, by value, its ends for
        /// the person to choose.
        public var draft: Draft
    }

    /// The mark and the form for `function` of `file` as the one way to
    /// do what `words` say. Nil when the words name nothing.
    public static func ownWords(file: String, function: Function, words: String) -> OwnWords? {
        let kind = kindWord(words)
        guard !kind.isEmpty else { return nil }
        let words = words.trimmingCharacters(in: .whitespacesAndNewlines)
        let rule = FlowConfig.RuleEntry(
            name: "\(function.last) (the one way to \(words))", kind: kind,
            symbols: [function.last, "*.\(function.last)"], defined: FlowConfig.Defined(file: file, line: function.line)
        )
        var draft = Draft()
        draft.name = "One way to \(words)"
        draft.through = kind
        return OwnWords(kind: kind, edit: .put(.mark, rule), draft: draft)
    }

    // MARK: Accepted breaks

    /// One entry of `.drift/accepted.toml`.
    public struct AcceptedEntry: Equatable, Sendable {
        public var fingerprint: String
        public var requirement: String?
        public var by: String?
        public var at: String?
        public var why: String?
        /// Its `where`: `file:line`.
        public var place: String?

        public init(
            fingerprint: String, requirement: String? = nil, by: String? = nil, at: String? = nil,
            why: String? = nil, place: String? = nil
        ) {
            self.fingerprint = fingerprint
            self.requirement = requirement
            self.by = by
            self.at = at
            self.why = why
            self.place = place
        }
    }

    /// Why a folder's `.drift/accepted.toml` cannot be read.
    public struct Unreadable: Error, Equatable, CustomStringConvertible {
        public var description: String
    }

    /// The entries of a folder's `.drift/accepted.toml`, as the gate
    /// reads them: an `[[accepted]]` table each, with a fingerprint.
    /// What is not that file is unreadable, and then nothing counts as
    /// accepted.
    public static func readAccepted(_ text: String) throws(Unreadable) -> [AcceptedEntry] {
        var tables: [(line: Int, text: String)] = []
        var before = ""
        for (number, line) in text.split(separator: "\n", omittingEmptySubsequences: false).enumerated() {
            let bare = line.trimmingCharacters(in: .whitespaces)
            if bare.hasPrefix("[[") {
                let header = bare.split(separator: "#", maxSplits: 1).first.map { $0.trimmingCharacters(in: .whitespaces) } ?? ""
                guard header == "[[accepted]]" else {
                    throw Unreadable(description: "line \(number + 1): only [[accepted]] tables belong here")
                }
                tables.append((number + 1, ""))
            } else if bare.hasPrefix("[") {
                throw Unreadable(description: "line \(number + 1): only [[accepted]] tables belong here")
            } else if tables.isEmpty {
                before += line + "\n"
            } else {
                tables[tables.count - 1].text += quotingDate(String(line)) + "\n"
            }
        }
        if let stray = TOMLDocument.parse(before).entries.first {
            throw Unreadable(description: "line \(stray.line): \(stray.path) is in no [[accepted]] table")
        }
        return try tables.map { table throws(Unreadable) in
            let read = TOMLDocument.parse(table.text)
            if let problem = read.diagnostics.first {
                throw Unreadable(description: "line \(table.line + problem.line): \(problem.message)")
            }
            func string(_ key: String) throws(Unreadable) -> String? {
                switch read[key] {
                case nil: return nil
                case let .string(text): return text
                default: throw Unreadable(description: "line \(table.line): \(key) is not a string")
                }
            }
            guard let fingerprint = try string("fingerprint"), !fingerprint.isEmpty else {
                throw Unreadable(description: "line \(table.line): an allowed exception has no fingerprint")
            }
            return AcceptedEntry(
                fingerprint: fingerprint, requirement: try string("requirement"), by: try string("by"),
                at: try string("at"), why: try string("why"), place: try string("where")
            )
        }
    }

    /// The line, with a TOML date and time after its `=` (`at =
    /// 2026-12-09T10:00:00Z`, as the engine writes one) in quotes, for
    /// the reader of settings, which reads no dates, to take as text.
    static func quotingDate(_ line: String) -> String {
        guard let equals = line.firstIndex(of: "=") else { return line }
        let value = line[line.index(after: equals)...].drop { $0 == " " || $0 == "\t" }
        let date = value.prefix { !$0.isWhitespace && $0 != "#" }
        let digits = Array(date)
        guard digits.count >= 10, digits[4] == "-", digits[7] == "-", digits[0...3].allSatisfy(\.isNumber) else { return line }
        return line[...equals] + " \"" + date + "\"" + value.dropFirst(date.count)
    }

    /// An accepted break, as its row lists it.
    public struct AcceptedRow: Equatable, Sendable {
        public var fingerprint: String
        /// Where, and which assertion: "billing/export.py:6  ·  One way
        /// to encrypt".
        public var title: String
        /// Who, when, and why: "Ada, 2026-12-09: there before the
        /// assertion".
        public var detail: String
        /// Whether the last check still finds the break. Nil before any
        /// check.
        public var current: Bool?
        /// Where choosing it goes, if that is known.
        public var jump: Jump?
    }

    /// The day of an RFC 3339 time, or the text as it is.
    static func day(_ at: String) -> String {
        let characters = Array(at)
        guard characters.count >= 10, characters[4] == "-", characters[7] == "-" else { return at }
        return String(characters[..<10])
    }

    /// `file:line` as an accepted entry's `where` writes it, apart.
    static func parseWhere(_ place: String) -> Jump? {
        guard let colon = place.lastIndex(of: ":") else { return nil }
        let file = String(place[..<colon])
        guard !file.isEmpty, let line = UInt64(place[place.index(after: colon)...].trimmingCharacters(in: .whitespaces)) else { return nil }
        return Jump(file: file, line: line == 0 ? 0 : line - 1, column: 0)
    }

    /// The folder's accepted breaks as rows: those the last check still
    /// finds first, then those it does not, said as no longer broken.
    public static func acceptedRows(_ entries: [AcceptedEntry], checked: ArchRules.Progress?) -> [AcceptedRow] {
        // The first break known by each fingerprint, looked up and not
        // searched for: two thousand entries are not four million looks.
        var known: [String: ArchRules.Broken] = [:]
        for broken in checked?.broken ?? [] {
            if let by = broken.knownBy, known[by] == nil { known[by] = broken }
        }
        let rows = entries.map { entry -> AcceptedRow in
            let found = known[entry.fingerprint]
            let current = checked.map { _ in found != nil }
            let place = found.map { whereOf($0.file, $0.at) } ?? entry.place
            let requirement = entry.requirement ?? found?.requirement
            let title = switch (place, requirement) {
            case let (place?, requirement?): "\(place)\(dot)\(requirement)"
            case let (one?, nil), let (nil, one?): one
            case (nil, nil): "Violation \(entry.fingerprint)"
            }
            var detail = switch (entry.by, entry.at) {
            case let (by?, at?): "\(by), \(day(at))"
            case let (by?, nil): by
            case let (nil, at?): day(at)
            case (nil, nil): "Nobody named"
            }
            if let why = entry.why?.trimmingCharacters(in: .whitespacesAndNewlines), !why.isEmpty {
                detail += ": \(why)"
            } else {
                detail += ": no reason given"
            }
            if current == false { detail += "\(dot)no longer violated" }
            let jump = found.map { Jump(file: $0.file, line: $0.at.line, column: $0.at.column) } ?? entry.place.flatMap(parseWhere)
            return AcceptedRow(fingerprint: entry.fingerprint, title: title, detail: detail, current: current, jump: jump)
        }
        return rows.enumerated().sorted {
            ($0.element.current == false ? 1 : 0, $0.offset) < ($1.element.current == false ? 1 : 0, $1.offset)
        }.map(\.element)
    }

    // MARK: The gate

    /// One hook, as `drift gate status` finds it.
    public struct Hook: Decodable, Equatable, Sendable {
        public var name: String
        /// `drift`, `stale`, `other`, `not_executable`, or `missing`.
        public var state: String
        public var program: String?
        public var programPresent: Bool
        /// Whether that program can run the gate: a drift command from
        /// before it is there, and only opens files. Not in the JSON:
        /// asked of the program (`GateHelper.status(of:)`).
        public var programRunsGate = true

        private enum CodingKeys: String, CodingKey {
            case name, state, program, programPresent
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            name = try container.decode(String.self, forKey: .name)
            state = try container.decode(String.self, forKey: .state)
            program = try container.decodeIfPresent(String.self, forKey: .program)
            programPresent = try container.decodeIfPresent(Bool.self, forKey: .programPresent) ?? false
        }
    }

    /// A commit the gate's ledger does not speak for.
    public struct Unchecked: Decodable, Equatable, Sendable {
        public var commit: String
        public var subject: String
        /// What checking it now came to, if it was checked: 1, it breaks
        /// an assertion; anything else, its assertions could not be read.
        public var checked: Int?
        /// What checking it said, where it did not pass.
        public var said: String?

        private enum CodingKeys: String, CodingKey {
            case commit, subject, checked, said
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            commit = try container.decode(String.self, forKey: .commit)
            subject = try container.decodeIfPresent(String.self, forKey: .subject) ?? ""
            checked = try container.decodeIfPresent(Int.self, forKey: .checked)
            said = try container.decodeIfPresent(String.self, forKey: .said)
        }

        /// "3f0c2a9b81d4  skip the login", and what checking it came to.
        public var line: String {
            let came = switch checked {
            case nil: ""
            case 1?: "  (checked now: it violates a rule, or its rules are not signed off)"
            case _?: "  (checked now: its rules could not be read)"
            }
            return "\(commit.prefix(12))  \(subject)\(came)"
        }
    }

    /// Where git looks for hooks, when it has been told.
    public struct HooksPath: Decodable, Equatable, Sendable {
        public var set: String?
        public var away: Bool
    }

    /// What `drift gate status --json` says.
    public struct GateStatus: Decodable, Equatable, Sendable {
        public var ok: Bool
        public var inPlace: Bool
        /// When and by which drift it was installed; nil, it is not.
        public var installed: JSONValue?
        public var hooksDir: String
        public var hooksPath: HooksPath
        public var hooks: [Hook]
        public var branch: String?
        public var unchecked: [Unchecked]
        /// The folder the repository is, if the folder is in one.
        public var repository: String?
        /// How many packages drift read wait for a person to confirm
        /// them; nil from a drift-check that does not say.
        public var unconfirmedPackages: Int?
        /// How many dependencies the manifests list the lock does not
        /// record, and whether such a one blocks (`block`) or not
        /// (`allow`); nil from a drift-check that does not say.
        public var unrecordedDependencies: Int?
        public var newPackages: String?

        private enum CodingKeys: String, CodingKey {
            case ok, inPlace, installed, hooksDir, hooksPath, hooks, branch, unchecked, repository
            case unconfirmedPackages, unrecordedDependencies, newPackages
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            ok = try container.decodeIfPresent(Bool.self, forKey: .ok) ?? false
            inPlace = try container.decodeIfPresent(Bool.self, forKey: .inPlace) ?? false
            let installed = try container.decodeIfPresent(JSONValue.self, forKey: .installed)
            self.installed = installed?.isNull == true ? nil : installed
            hooksDir = try container.decodeIfPresent(String.self, forKey: .hooksDir) ?? ""
            hooksPath = try container.decodeIfPresent(HooksPath.self, forKey: .hooksPath) ?? HooksPath(set: nil, away: false)
            hooks = try container.decodeIfPresent([Hook].self, forKey: .hooks) ?? []
            branch = try container.decodeIfPresent(String.self, forKey: .branch)
            unchecked = try container.decodeIfPresent([Unchecked].self, forKey: .unchecked) ?? []
            repository = try container.decodeIfPresent(String.self, forKey: .repository)
            unconfirmedPackages = try container.decodeIfPresent(Int.self, forKey: .unconfirmedPackages)
            unrecordedDependencies = try container.decodeIfPresent(Int.self, forKey: .unrecordedDependencies)
            newPackages = try container.decodeIfPresent(String.self, forKey: .newPackages)
        }

        /// What the strip says of the folder's packages, as `drift gate
        /// status` says it: what the manifests list unrecorded, and what
        /// waits for a confirmation. Nothing where there is nothing.
        public var packagesSaid: [String] {
            var lines: [String] = []
            let blocks = newPackages == "block"
            switch unrecordedDependencies {
            case nil, 0?:
                if blocks {
                    lines.append("New packages block, and every dependency the manifests list is recorded in .drift/effects.lock.")
                }
            case let count?:
                lines.append(
                    "\(Assertions.count(count, "dependency", "dependencies")) the manifests list \(count == 1 ? "is" : "are") not recorded in .drift/effects.lock"
                        + (blocks
                            ? " (new packages block: a commit that adds one is refused)"
                            : " (new packages do not block here: drift gate init holds them)")
                        + ". Record them: drift capabilities sync, or drift capabilities record NAME --none."
                )
            }
            if let waiting = unconfirmedPackages, waiting > 0 {
                lines.append(
                    "\(Assertions.count(waiting, "package", "packages")) drift read \(waiting == 1 ? "waits" : "wait") for a person to confirm what \(waiting == 1 ? "it does: its calls do" : "they do: their calls do") not block until one does (drift capabilities review)."
                )
            }
            return lines
        }

        /// The ones of `packagesSaid` that ask for something to be done:
        /// dependencies to record, packages to confirm.
        public var packagesNotices: [String] {
            var all = packagesSaid
            // The one line that asks for nothing: all is recorded.
            if (unrecordedDependencies ?? 0) == 0, newPackages == "block", !all.isEmpty { all.removeFirst() }
            return all
        }
    }

    /// The three hooks, by name.
    public static let hooks = "pre-commit, reference-transaction and pre-push"

    /// The gate's half of the strip over Assertions.
    public struct GateStrip: Equatable, Sendable {
        public var title: String
        public var lines: [String]
        /// Whether all is in place and nothing went round it.
        public var ok = false
        /// What the button that installs says, if there is one:
        /// "Install", or "Put It Back in Place".
        public var install: String?
        public var uninstall = false
        /// The commits that went round it, a line each.
        public var unchecked: [String] = []
        /// Whether "Check Them Now" is offered.
        public var check = false
        /// The one of `lines` that says how it stands in a sentence, shown
        /// with the title; the rest are details, shown on asking.
        public var summary: String?
        /// The ones of `lines` that ask for something to be done, shown
        /// whether or not the details are.
        public var notices: [String] = []
        /// How it stands, for the mark beside the title.
        public var tone: Tone = .unknown

        /// The lines that are neither the summary nor a notice.
        public var details: [String] {
            lines.filter { $0 != summary && !notices.contains($0) }
        }
    }

    /// How the gate stands in a folder.
    public enum Gate: Equatable, Sendable {
        /// Not asked yet.
        case unknown
        /// The folder is in no checkout of a git repository.
        case noRepository
        /// As `drift gate status` says.
        case status(GateStatus)
        /// It could not be asked: why.
        case failed(String)

        /// It as the strip says it.
        public func strip() -> GateStrip {
            let status: GateStatus
            switch self {
            case .unknown: return GateStrip(title: "Reading how the commit check stands", lines: [])
            case .noRepository:
                let said = "The commit check runs on commits, so it needs one. Rules are still checked as you type."
                return GateStrip(title: "This folder is not in a git repository", lines: [said], summary: said, tone: .info)
            case let .failed(why):
                return GateStrip(title: "How the commit check stands could not be read", lines: [why], summary: why, tone: .attention)
            case let .status(said): status = said
            }
            guard status.installed != nil else {
                let said = "Nothing checks a commit here. Turn On Commit Check sets three git hooks (\(hooks)) that refuse a commit that newly violates a rule, whatever makes it."
                return GateStrip(title: "The commit check is off", lines: [said], install: "Turn On Commit Check", summary: said, tone: .attention)
            }
            let unchecked = status.unchecked.map(\.line)
            let on = status.branch ?? "what is checked out"
            guard status.inPlace else {
                var lines: [String] = []
                for hook in status.hooks {
                    let wrong: String
                    switch hook.state {
                    case "drift" where hook.programPresent && hook.programRunsGate: continue
                    case "drift" where hook.programPresent:
                        wrong = "its program \(hook.program ?? "drift-check") cannot run the commit check, and refuses every commit"
                    case "drift": wrong = "its program \(hook.program ?? "drift-check") is gone"
                    case "stale": wrong = "drift's, but not as this drift writes it"
                    case "other": wrong = "there, and not drift's"
                    case "not_executable": wrong = "drift's, but git cannot run it"
                    default: wrong = "missing"
                    }
                    lines.append("\(hook.name): \(wrong)")
                }
                if status.hooksPath.away {
                    lines.append("core.hooksPath points git at \(status.hooksDir), not where the commit check put its hooks: git does not run its hooks.")
                }
                let refuses = status.hooks.contains { $0.state == "drift" && $0.programPresent && !$0.programRunsGate }
                let held = refuses
                    ? "Every commit is refused until it is put back: the drift command its hooks run is too old for it."
                    : "Commits are not checked until it is put back."
                lines.append(held)
                return GateStrip(
                    title: "The commit check is NOT in place", lines: lines, install: "Put It Back in Place", uninstall: true, unchecked: unchecked,
                    summary: held, tone: .attention
                )
            }
            let said = "\(hooks) are drift's, and their program is there."
            let notices = status.packagesNotices
            if unchecked.isEmpty {
                let every = "Every commit of \(on) made since was checked."
                return GateStrip(
                    title: "The commit check is on", lines: [said, every] + status.packagesSaid,
                    ok: true, uninstall: true, summary: every, notices: notices, tone: .good
                )
            }
            let never = "Never checked on \(on): made around the commit check, or brought in from elsewhere."
            return GateStrip(
                title: "The commit check is on, and \(count(unchecked.count, "commit", "commits")) went around it",
                lines: [said, never] + status.packagesSaid,
                uninstall: true, unchecked: unchecked, check: status.unchecked.contains { $0.checked == nil },
                summary: never, notices: notices, tone: .attention
            )
        }
    }

    // MARK: The seal

    /// One thing that changed since the last seal.
    public struct Change: Decodable, Equatable, Sendable {
        public var file: String
        /// `weaker`, `stronger`, or `other`.
        public var effect: String
        public var said: String
    }

    /// Who made a seal, and when.
    public struct Signed: Decodable, Equatable, Sendable {
        public var signer: String
        public var at: String
    }

    /// What `drift gate seal --status --json` says.
    public struct SealStatus: Decodable, Equatable, Sendable {
        /// `sealed`, `stale`, `unsealed`, `not_owner`, or `none`.
        public var state: String
        public var signer: String?
        public var at: String?
        public var serial: Int?
        public var why: String?
        public var changes: [Change]
        public var since: Signed?
        public var firstUse: Bool
        public var pinned: Bool

        private enum CodingKeys: String, CodingKey {
            case state, signer, at, serial, why, changes, since, firstUse, pinned
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            state = try container.decode(String.self, forKey: .state)
            signer = try container.decodeIfPresent(String.self, forKey: .signer)
            at = try container.decodeIfPresent(String.self, forKey: .at)
            serial = try container.decodeIfPresent(Int.self, forKey: .serial)
            why = try container.decodeIfPresent(String.self, forKey: .why)
            changes = try container.decodeIfPresent([Change].self, forKey: .changes) ?? []
            since = try container.decodeIfPresent(Signed.self, forKey: .since)
            firstUse = try container.decodeIfPresent(Bool.self, forKey: .firstUse) ?? false
            pinned = try container.decodeIfPresent(Bool.self, forKey: .pinned) ?? false
        }
    }

    /// One line of the seal's half of the strip.
    public struct SealLine: Equatable, Sendable {
        public var text: String
        /// Whether it is a change that makes the gate hold less.
        public var weaker = false
    }

    /// The seal's half of the strip over Assertions.
    public struct SealStrip: Equatable, Sendable {
        public var title: String
        public var lines: [SealLine]
        /// Whether the assertions are sealed as they are, or not sealed
        /// at all: nothing waits.
        public var ok: Bool
        /// Whether Approve is offered: a change waits for a seal.
        public var approve = false
        /// Whether Start Sealing is offered: the folder does not seal yet.
        public var start = false
        /// The one of `lines` that says how it stands in a sentence, shown
        /// with the title; the rest are details, shown on asking.
        public var summary: String?
        /// How it stands, for the mark beside the title.
        public var tone: Tone = .unknown

        /// The lines that are not the summary.
        public var details: [SealLine] {
            lines.filter { $0.text != summary }
        }
    }

    /// The command that seals, for where a window cannot.
    public static let sealCommand = "drift gate seal"

    /// How the seal stands in a folder.
    public enum Seal: Equatable, Sendable {
        /// Not asked yet.
        case unknown
        /// As `drift gate seal --status` says.
        case status(SealStatus)
        /// It could not be asked: why.
        case failed(String)

        /// Whether a change waits for a seal.
        public var waits: Bool {
            if case let .status(status) = self { return ["stale", "unsealed", "not_owner"].contains(status.state) }
            return false
        }

        /// Whether the folder seals at all: a change to its assertions
        /// counts only once it is sealed.
        public var seals: Bool {
            if case let .status(status) = self { return status.state != "none" }
            return false
        }

        /// It as the strip says it.
        public func strip() -> SealStrip {
            let status: SealStatus
            switch self {
            case .unknown: return SealStrip(title: "Reading how the sign-off stands", lines: [], ok: true)
            case let .failed(why):
                return SealStrip(
                    title: "How the sign-off stands could not be read", lines: [SealLine(text: why)], ok: false, summary: why, tone: .attention
                )
            case let .status(said): status = said
            }
            switch status.state {
            case "none":
                let said = "Whoever can change .drift/flow.toml or .drift/accepted.toml can get around the commit check. Start signing off, and a change to them counts only once you have signed it with your SSH key."
                return SealStrip(title: "Not signed off", lines: [SealLine(text: said)], ok: true, start: true, summary: said, tone: .info)
            case "sealed":
                var lines: [SealLine] = []
                if status.firstUse {
                    lines.append(SealLine(text: "The owners were first set here: no commit before lists any, so this folder's own .drift/owners is trusted."))
                }
                if status.pinned { lines.append(SealLine(text: "The owners that count are the pinned ones.")) }
                return SealStrip(
                    title: "Signed off by \(status.signer ?? "an owner") at \(status.at ?? "no time said")", lines: lines, ok: true, tone: .good
                )
            case let state:
                let title = switch state {
                case "stale": "CHANGED SINCE SIGN-OFF"
                case "unsealed": "NOT SIGNED OFF YET"
                default: "SIGNED OFF BY NO OWNER"
                }
                var lines: [SealLine] = []
                if let why = status.why, !why.isEmpty {
                    lines.append(SealLine(text: why.prefix(1).uppercased() + why.dropFirst() + "."))
                }
                lines.append(SealLine(text: status.since.map { "What changed since the last sign-off by an owner (\($0.signer), \($0.at)):" }
                    ?? "No sign-off by an owner is in the history before this, so all of it is new:"))
                // What makes the gate hold less is read first.
                let changes = status.changes.filter { $0.effect == "weaker" } + status.changes.filter { $0.effect != "weaker" }
                if changes.isEmpty { lines.append(SealLine(text: "Nothing in the three files: only the sign-off itself.")) }
                for change in changes.prefix(changesShown) {
                    let effect = switch change.effect {
                    case "weaker": " (weaker)"
                    case "stronger": " (stronger)"
                    default: ""
                    }
                    lines.append(SealLine(text: "\(change.file): \(change.said)\(effect)", weaker: change.effect == "weaker"))
                }
                if let more = moreChanges(changes.count) { lines.append(SealLine(text: more)) }
                let weaker = changes.count { $0.effect == "weaker" }
                if weaker > 0 {
                    lines.append(SealLine(text: "\(weaker == 1 ? "1 of these makes" : "\(weaker) of these make") the commit check weaker."))
                }
                let waits = "This waits for sign-off: until an owner signs it off, the commit check refuses every commit."
                lines.append(SealLine(text: waits))
                return SealStrip(title: title, lines: lines, ok: false, approve: true, summary: waits, tone: .attention)
            }
        }
    }

    /// What is said when sealing from the window failed: the failure as
    /// it is, and the command to run where a key can ask for its
    /// passphrase.
    public static func sealFailed(_ why: String, starting: Bool) -> String {
        "\(why.trimmingCharacters(in: .whitespacesAndNewlines))\n\nA window cannot answer a key that asks at a terminal. Run this in a terminal, in the folder:\n\n    \(sealCommand)\(starting ? " --init" : "")"
    }

    // MARK: The program the gate's hooks run

    /// What the Flow Console's Install writes into the gate's hooks, and
    /// what to say of it.
    public struct GateProgram: Equatable, Sendable {
        /// The program, or nil when there is none to name.
        public var path: String?
        /// What to say of it, if anything: why it is the app's own, or
        /// why there is none.
        public var said: String?

        public init(path: String?, said: String?) {
            self.path = path
            self.said = said
        }
    }

    /// What is said when there is no program to install the gate with.
    public static let noGateProgram =
        "drift-check, the program the commit check's hooks run, was not found in drift.app, and the drift command is not installed. Install drift again (make install, or Homebrew), then turn on the commit check."

    /// The program Install names in the gate's hooks. The hooks must
    /// keep working as drift updates itself, so the first of:
    ///
    /// - the drift command `make install` puts in `~/.local/bin`, which
    ///   finds whichever drift.app is installed each time a hook runs;
    /// - a drift command on the search path that is a link to a drift
    ///   app's launcher (Homebrew's), which an update leaves in place;
    /// - the app's own `Contents/Helpers/drift-check`, which drift's
    ///   updates replace in place, said: moving or deleting the app
    ///   leaves the hooks with no program, and then they refuse commits.
    ///
    /// A drift command that cannot run the gate (`runsGate`), from
    /// before there was one, is passed over: a hook that ran it would
    /// refuse every commit. That is said if the app's own is named.
    ///
    /// `resolve` says where a path really is, following links, or nil if
    /// there is nothing there.
    public static func gateProgram(
        app: String, home: String, searchPath: String?, resolve: (String) -> String?, runsGate: (String) -> Bool = { _ in true }
    ) -> GateProgram {
        let installed = "\(home)/.local/bin/drift"
        var old: String?
        if resolve(installed) != nil {
            if runsGate(installed) { return GateProgram(path: installed, said: nil) }
            old = installed
        }
        for folder in (searchPath ?? "").split(separator: ":") where !folder.isEmpty {
            let path = "\(folder)/drift"
            if let real = resolve(path), real.hasSuffix(".app/Contents/Resources/drift") {
                guard runsGate(path) else {
                    old = old ?? path
                    continue
                }
                return GateProgram(path: path, said: nil)
            }
        }
        let helper = "\(app)/Contents/Helpers/drift-check"
        guard resolve(helper) != nil else { return GateProgram(path: nil, said: noGateProgram) }
        if let old {
            return GateProgram(
                path: helper,
                said: "\(old) is too old to run the commit check, so its hooks run \(helper): they stop if the app is moved or deleted. Install the drift command again (make install, or Homebrew) and turn the commit check on again to have them run that."
            )
        }
        return GateProgram(
            path: helper,
            said: "The commit check's hooks run \(helper): they keep working as drift updates itself, and stop if the app is moved or deleted. Install the drift command (make install, or Homebrew) and turn the commit check on again to have them run that."
        )
    }
}
