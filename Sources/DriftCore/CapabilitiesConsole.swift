import Foundation

// Capabilities: how a folder does each common thing today (calling out
// over HTTP, reading its configuration, running another program), as the
// Flow Console's Capabilities section shows it, and choosing one way of
// one (docs/capabilities.md; docs/flow.md, "The census over
// capabilities"). This is the part that is not drawing: the census as it
// is said, the quiet ones folded away, a capability's ways a page at a
// time, whether a requirement holds it, what choosing a way would write
// and break, the folder's packages and its effects lock, why a line is
// what it is (`flow.why`), the functions that look like a sanctioned way,
// and Make This the Sanctioned Way... by pointing. drift for Linux says
// the same, in the same words (`linux/crates/drift-shell/src/capabilities.rs`
// and `lookalikes.rs`).
//
// The answers read here are the engine's (`flow.capabilities_poll`,
// `flow.capabilities_propose`, `flow.capabilities_promote`,
// `flow.capabilities_demote`, `flow.packages_poll`, `flow.lock_write`,
// `flow.effects`, `flow.why`, `flow.config`, `flow.capability_point`,
// `flow.capability_define`: docs/commands.md). What drift is not sure of
// is said as such, and nothing blocks on it. A look-alike is a
// suggestion: never a way, never counted, never blocking.

private extension KeyedDecodingContainer {
    /// The value under `key`, or `fallback` where there is none or it is
    /// null: the engine leaves out what it has nothing to say of.
    func get<T: Decodable>(_ key: Key, _ fallback: T) throws -> T {
        try decodeIfPresent(T.self, forKey: key) ?? fallback
    }

    /// The place under `key`, where there is one: an end the engine
    /// leaves out is where it starts.
    func place(_ key: Key) throws -> Flow.Place? {
        guard let place = try decodeIfPresent(LoosePlace.self, forKey: key) else { return nil }
        let line = place.line ?? 0
        let column = place.column ?? 0
        return Flow.Place(line: line, column: column, endLine: place.endLine ?? line, endColumn: place.endColumn ?? column)
    }
}

/// A place as an answer may write it, an end left out.
private struct LoosePlace: Decodable {
    var line: UInt64?
    var column: UInt64?
    var endLine: UInt64?
    var endColumn: UInt64?
}

public enum CapabilitiesConsole {
    /// The dot between the parts of a line.
    public static let dot = "  \u{b7}  "

    /// How many ways of a capability the engine answers with unless
    /// asked: what is drawn at first.
    public static let waysAtFirst = 10

    /// How many more ways each Show More asks the engine for.
    public static let waysMore = 50

    /// How many of a way's sites are shown under it.
    public static let sitesShown = 3

    static func count(_ n: Int, _ one: String, _ many: String) -> String {
        n == 1 ? "1 \(one)" : "\(n) \(many)"
    }

    static func whereOf(_ file: String, _ at: Flow.Place) -> String {
        "\(file):\(at.line + 1)"
    }

    /// A place to stand in for one the engine did not say.
    public static let nowhere = Flow.Place(line: 0, column: 0, endLine: 0, endColumn: 0)

    // MARK: What the folder goes by

    /// A capability as the folder goes by it (`flow.config`'s
    /// `capabilities`): what drift ships, with the folder's own over it.
    public struct Defined: Decodable, Equatable, Sendable {
        public var name: String
        public var title: String
        public var does: String
        public var effects: [String]
        public var except: [String]
        public var quiet: Bool
        public var sanctioned: [String]
        public var folder: Bool

        public init(
            name: String, title: String = "", does: String = "", effects: [String] = [], except: [String] = [],
            quiet: Bool = false, sanctioned: [String] = [], folder: Bool = false
        ) {
            self.name = name
            self.title = title
            self.does = does
            self.effects = effects
            self.except = except
            self.quiet = quiet
            self.sanctioned = sanctioned
            self.folder = folder
        }

        private enum CodingKeys: String, CodingKey {
            case name, title, does, effects, except, quiet, sanctioned, folder
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            name = try c.decode(String.self, forKey: .name)
            title = try c.get(.title, "")
            does = try c.get(.does, "")
            effects = try c.get(.effects, [])
            except = try c.get(.except, [])
            quiet = try c.get(.quiet, false)
            sanctioned = try c.get(.sanctioned, [])
            folder = try c.get(.folder, false)
        }

        /// Whether a site with `effect` carries it: the effect is one it
        /// lists or under one, and not one it excepts or under one of
        /// those.
        public func carries(_ effect: String) -> Bool {
            effects.contains { CapabilitiesConsole.under(effect, $0) }
                && !except.contains { CapabilitiesConsole.under(effect, $0) }
        }

        /// What it is called, or its name where it has no title.
        public var called: String { title.isEmpty ? name : title }
    }

    /// Whether `effect` is `root` or under it (`net.http` is under
    /// `net`).
    static func under(_ effect: String, _ root: String) -> Bool {
        effect == root || effect.hasPrefix(root + ".")
    }

    /// The capabilities of `defined` that a site with `effect` carries.
    public static func carried(_ effect: String, _ defined: [Defined]) -> [Defined] {
        defined.filter { $0.carries(effect) }
    }

    /// A requirement over a capability, as a sentence.
    public static func heldSentence(_ capability: String, onlyIn: [String]) -> String {
        let places = onlyIn.isEmpty ? "no place named" : onlyIn.joined(separator: ", ")
        return "Calls that carry \(capability) are made only in \(places)"
    }

    /// What the console's side says beside Capabilities: how many are
    /// held to one way, if any is.
    public static func sideCount(_ config: FlowConfig) -> String? {
        let held = config.requirements.count { $0.capability != nil }
        return held == 0 ? nil : "\(held) enforced"
    }

    // MARK: Whether a capability is held

    /// How a requirement over a capability holds it, by the folder's
    /// rules and the last check.
    public struct Held: Equatable, Hashable, Sendable {
        /// The requirement's name: "one way to call out over HTTP".
        public var requirement: String
        public var onlyIn: [String]
        public var noUnrecorded: Bool
        /// Whether a check is done to count by.
        public var checked: Bool
        /// Breaks drift is sure of that nobody accepted: they block.
        public var broken: Int
        /// Breaks drift is not sure of: said, never blocking.
        public var uncertain: Int
        /// Breaks `.drift/accepted.toml` accepts: the debt.
        public var accepted: Int

        /// "Held: only in app/settings.py::setting. 3 accepted as debt,
        /// 1 broken".
        public var said: String {
            var said = "Enforced: only in \(onlyIn.joined(separator: ", "))"
            if noUnrecorded { said += ", every package recorded in the lock" }
            guard checked else { return said + ". Not checked yet" }
            var counts = ["\(accepted) allowed as exceptions"]
            if broken > 0 { counts.append("\(broken) violated") }
            if uncertain > 0 { counts.append("\(uncertain) not sure") }
            return said + ". " + counts.joined(separator: ", ")
        }
    }

    /// What is said of a capability no requirement holds.
    public static let notHeld = "Not enforced: nothing stops another way"

    /// Whether a capability is enforced, in a word or two: what its
    /// heading carries at its end. `Held.said` and `notHeld` say it in
    /// full.
    public static func enforcedSaid(_ held: Held?) -> String {
        guard let held else { return "Not enforced" }
        return held.checked && held.broken > 0 ? "Enforced, \(held.broken) violated" : "Enforced"
    }

    /// What the button that chooses a way says: short, as the rows
    /// repeat it.
    public static func chooseLabel(held: Bool) -> String {
        held ? "Also Allow Here" : "Make Standard"
    }

    /// What choosing a way does, in full: the button's tooltip.
    public static func chooseTip(does: String, held: Bool) -> String {
        held
            ? "Make this one of the places the standard way to \(does) may be done too"
            : "Make this the standard way to \(does): what is there today is allowed as an exception, and the commit check refuses only a new way"
    }

    /// How the capability `name` is held, if a requirement of the
    /// folder's holds it: by `config`'s rules, counted by `checked`, the
    /// last check.
    public static func held(_ name: String, config: FlowConfig, checked: ArchRules.Progress?) -> Held? {
        guard let requirement = config.requirements.first(where: { $0.capability == name }) else { return nil }
        let found = checked?.requirements.first { $0.name == requirement.name }
        return Held(
            requirement: requirement.name, onlyIn: requirement.onlyIn, noUnrecorded: requirement.noUnrecorded,
            checked: checked != nil, broken: found?.broken ?? 0, uncertain: found?.uncertain ?? 0,
            accepted: found?.accepted ?? 0
        )
    }

    // MARK: The census

    /// A package a site's name is of.
    public struct SitePackage: Decodable, Equatable, Sendable {
        public var name: String
        public var version: String?
        public var how: String

        private enum CodingKeys: String, CodingKey {
            case name, version, how
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            name = try c.get(.name, "")
            version = try c.decodeIfPresent(String.self, forKey: .version)
            how = try c.get(.how, "")
        }
    }

    /// One of a way's own sites: a call of a door, or of a package's
    /// name.
    public struct Site: Decodable, Equatable, Sendable {
        public var effect: String
        public var module: String
        public var name: String
        public var at: Flow.Place
        public var text: String
        public var sure: Bool
        public var native: Bool
        /// Of a package's name: where what it does is known from,
        /// whether it was worked out with no link by a name alone, and
        /// whether it holds.
        public var origin: String?
        public var certain: Bool?
        public var holdsSaid: Bool?
        public var package: SitePackage?

        private enum CodingKeys: String, CodingKey {
            case effect, module, name, at, text, sure, native, origin, certain, package
            case holdsSaid = "holds"
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            effect = try c.get(.effect, "")
            module = try c.get(.module, "")
            name = try c.get(.name, "")
            at = try c.place(.at) ?? CapabilitiesConsole.nowhere
            text = try c.get(.text, "")
            sure = try c.get(.sure, false)
            native = try c.get(.native, false)
            origin = try c.decodeIfPresent(String.self, forKey: .origin)
            certain = try c.decodeIfPresent(Bool.self, forKey: .certain)
            holdsSaid = try c.decodeIfPresent(Bool.self, forKey: .holdsSaid)
            package = try c.decodeIfPresent(SitePackage.self, forKey: .package)
        }

        /// Whether it counts: a door of a table holds where it is sure.
        public var holds: Bool { holdsSaid ?? sure }

        /// "9: return fakehttp.get(url)", and "(not sure)" where it does
        /// not hold.
        public var line: String {
            "\(at.line + 1): \(text.trimmingCharacters(in: .whitespaces))\(holds ? "" : "   (not sure)")"
        }
    }

    /// One line of a chain, with where it is if its line says.
    public struct Step: Equatable, Sendable {
        public var text: String
        /// The file, as the line writes it (from the folder's root, or a
        /// package's file).
        public var file: String?
        /// The line, from 0.
        public var line: UInt64?

        public init(text: String, file: String?, line: UInt64?) {
            self.text = text
            self.file = file
            self.line = line
        }

        /// A line of a chain: `app/main.py:28  relay reaches ...`.
        public static func parse(_ text: String) -> Step {
            let head = text.split(whereSeparator: \.isWhitespace).first.map(String.init) ?? ""
            if let colon = head.lastIndex(of: ":") {
                let file = String(head[..<colon])
                if let line = UInt64(head[head.index(after: colon)...]), !file.isEmpty, line > 0 {
                    return Step(text: text, file: file, line: line - 1)
                }
            }
            return Step(text: text, file: nil, line: nil)
        }
    }

    /// A call on the way from a place to a door, as `flow.why` says one.
    public struct Reached: Decodable, Equatable, Sendable {
        public var effect: String
        public var sure: Bool
        public var depth: Int
        public var cut: Bool
        /// The chain as lines to show, each starting with its file and
        /// line from 1.
        public var lines: [String]

        private enum CodingKeys: String, CodingKey {
            case effect, sure, depth, cut, lines
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            effect = try c.get(.effect, "")
            sure = try c.get(.sure, false)
            depth = try c.get(.depth, 0)
            cut = try c.get(.cut, false)
            lines = try c.get(.lines, [])
        }

        /// What is said over its chain: "net.http, sure", or "not sure".
        public var heading: String {
            "\(effect)\(cut ? ", too far to follow" : sure ? ", sure" : ", not sure")"
        }

        /// Its lines, each with where it is.
        public var steps: [Step] { lines.map(Step.parse) }
    }

    /// The page of the engine's a way came in: asked for again, with its
    /// chains, by that page.
    public struct Page: Equatable, Sendable {
        public var offset: Int
        public var limit: Int

        public init(offset: Int, limit: Int) {
            self.offset = offset
            self.limit = limit
        }
    }

    /// A way of doing a capability: a function of the folder's, or the
    /// top of a file, with a site of its own that carries it.
    public struct Way: Decodable, Equatable, Sendable {
        public var kind: String
        public var function: String?
        public var file: String
        public var place: String
        /// Where its function's name is; nil at the top of a file.
        public var at: Flow.Place?
        public var via: String
        public var language: String
        public var from: String
        public var version: String?
        public var effects: [String]
        public var sites: Int
        public var sureSites: Int
        public var sure: Bool
        /// Its first sites.
        public var shown: [Site]
        public var callers: Int
        public var unsureCallers: Int
        public var callerFiles: Int
        public var users: Int
        public var unsureUsers: Int
        public var userFiles: Int
        public var sanctioned: Bool
        public var pointed: Bool
        /// Why it is the capability, when asked for (`chains`).
        public var chains: [Reached]
        /// The page it came in: not the engine's to say.
        public var page = Page(offset: 0, limit: 0)

        private enum CodingKeys: String, CodingKey {
            case kind, function, file, place, at, via, language, from, version, effects, sites, sureSites, sure, shown
            case callers, unsureCallers, callerFiles, users, unsureUsers, userFiles, sanctioned, pointed, chains
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            kind = try c.get(.kind, "")
            function = try c.decodeIfPresent(String.self, forKey: .function)
            file = try c.get(.file, "")
            place = try c.get(.place, "")
            at = try c.place(.at)
            via = try c.get(.via, "")
            language = try c.get(.language, "")
            from = try c.get(.from, "")
            version = try c.decodeIfPresent(String.self, forKey: .version)
            effects = try c.get(.effects, [])
            sites = try c.get(.sites, 0)
            sureSites = try c.get(.sureSites, 0)
            sure = try c.get(.sure, false)
            shown = try c.get(.shown, [])
            callers = try c.get(.callers, 0)
            unsureCallers = try c.get(.unsureCallers, 0)
            callerFiles = try c.get(.callerFiles, 0)
            users = try c.get(.users, 0)
            unsureUsers = try c.get(.unsureUsers, 0)
            userFiles = try c.get(.userFiles, 0)
            sanctioned = try c.get(.sanctioned, false)
            pointed = try c.get(.pointed, false)
            chains = try c.get(.chains, [])
        }

        /// Its function, or the top of its file.
        public var name: String { function ?? "top of \(file)" }

        /// Where it is: "shop/net/client.py:6".
        public var whereSaid: String { CapabilitiesConsole.whereOf(file, at ?? CapabilitiesConsole.nowhere) }

        /// What kind of way it is, in a word.
        public var kindSaid: String {
            pointed ? "pointed at" : kind == "wrapper" ? "wrapper" : "direct"
        }

        /// Who calls it, the sure first: "3 callers in 2 files (2 sure, 1
        /// not)".
        public var callersSaid: String {
            guard callers > 0 else { return "no callers" }
            var said = "\(count(callers, "caller", "callers")) in \(count(callerFiles, "file", "files"))"
            if unsureCallers > 0 { said += " (\(max(callers - unsureCallers, 0)) sure, \(unsureCallers) not)" }
            return said
        }

        /// Who reaches it through any number of calls.
        public var usersSaid: String {
            guard users > 0 else { return "" }
            var said = "reached from \(count(users, "place", "places")) in \(count(userFiles, "file", "files"))"
            if unsureUsers > 0 { said += " (\(unsureUsers) not sure)" }
            return said
        }

        /// The line under its name: where, what kind, who calls it, who
        /// reaches it.
        public var detail: String {
            var parts = [whereSaid, kindSaid]
            if !pointed { parts.append(callersSaid) }
            let users = usersSaid
            if !users.isEmpty { parts.append(users) }
            if sanctioned { parts.insert("the standard way", at: 0) }
            return parts.joined(separator: CapabilitiesConsole.dot)
        }

        /// The line under its name, short enough for one line: where,
        /// what kind, how many call it and reach it. `detail` says it in
        /// full, for a tooltip.
        public var summary: String {
            var parts = [whereSaid, kindSaid]
            if !pointed { parts.append(callers > 0 ? count(callers, "caller", "callers") : "no callers") }
            if users > 0 { parts.append("reached from \(count(users, "place", "places"))") }
            if sanctioned { parts.insert("the standard way", at: 0) }
            if notSure { parts.append("not sure") }
            return parts.joined(separator: CapabilitiesConsole.dot)
        }

        /// Whether none of its sites holds: said, and never counted.
        public var notSure: Bool { !pointed && sureSites == 0 }

        /// What is said of a way none of whose sites holds.
        public var notSureSaid: String? {
            notSure
                ? "Not sure: no site of it holds (a name matched alone, or a package's effect only read, not in the lock). Said, never blocking."
                : nil
        }

        /// The first sites, a line each, and how many more it has.
        public var siteLines: (sites: [Site], more: String?) {
            let first = Array(shown.prefix(CapabilitiesConsole.sitesShown))
            let left = max(sites - first.count, 0)
            return (first, left > 0 ? "and \(count(left, "more site", "more sites"))" : nil)
        }

        /// What it is known by in a capability: its place and what it
        /// goes through (a function through two packages is two ways).
        public var key: String { "\(place)|\(from)|\(language)|\(via)" }

        /// Where choosing it goes: its function's name, or its first
        /// site.
        public var jump: Flow.Place? { at ?? shown.first?.at }
    }

    /// The ways that go through one thing.
    public struct Group: Decodable, Equatable, Sendable {
        public var via: String
        public var language: String
        public var from: String
        public var version: String?
        /// How many ways go through it in all, on the page or not.
        public var total: Int
        public var ways: [Way]

        public init(via: String = "", language: String = "", from: String = "", version: String? = nil, total: Int = 0, ways: [Way] = []) {
            self.via = via
            self.language = language
            self.from = from
            self.version = version
            self.total = total
            self.ways = ways
        }

        private enum CodingKeys: String, CodingKey {
            case via, language, from, version, total, ways
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            via = try c.get(.via, "")
            language = try c.get(.language, "")
            from = try c.get(.from, "")
            version = try c.decodeIfPresent(String.self, forKey: .version)
            total = try c.get(.total, 0)
            ways = try c.get(.ways, [])
        }

        /// What its ways go through: "through fakehttp 1.2.3 (a
        /// package): 1 way".
        public var heading: String {
            let version = self.version.map { " \($0)" } ?? ""
            let through = switch from {
            case "package": "through \(via)\(version) (a package)"
            case "runtime": "through \(via) (\(language)'s runtime)"
            case "native": "through \(via) (compiled: its effects as the table says)"
            case "pointed": "pointed at by a person"
            default: via.isEmpty ? "\(language)'s own names" : "through \(via)"
            }
            return "\(through): \(count(total, "way", "ways"))"
        }

        func same(_ other: Group) -> Bool {
            via == other.via && language == other.language && from == other.from
        }
    }

    /// What `flow.capabilities_poll` is asked.
    public struct PollArguments: Encodable, Equatable, Sendable {
        public var capabilities: UInt64
        /// Only this capability, by its name.
        public var capability: String?
        public var offset: Int?
        public var limit: Int?
        public var chains: Bool?

        public init(capabilities: UInt64, capability: String? = nil, offset: Int? = nil, limit: Int? = nil, chains: Bool? = nil) {
            self.capabilities = capabilities
            self.capability = capability
            self.offset = offset
            self.limit = limit
            self.chains = chains
        }
    }

    /// A capability the folder does, with a page of its ways.
    public struct Capability: Decodable, Equatable, Sendable {
        public var name: String
        public var title: String
        public var does: String
        public var effects: [String]
        public var quiet: Bool
        public var folder: Bool
        public var waysTotal: Int
        public var waysSure: Int
        public var vias: Int
        public var files: Int
        public var sanctioned: [String]
        public var sanctionedMissing: [String]
        public var offset: Int
        /// How many ways come after those it has.
        public var more: Int
        public var groups: [Group]
        /// Functions shaped like a sanctioned one (`lookalikes`):
        /// suggestions, never ways. Those that cannot be read are left
        /// out.
        public var lookalikes: [Lookalike]
        /// How many more look-alikes there are than those said.
        public var lookalikesMore: Int
        /// Whether the function pointed at changed shape since it was,
        /// where the folder keeps its fingerprint.
        public var fingerprint: ShapeChange?

        private enum CodingKeys: String, CodingKey {
            case name, title, does, effects, quiet, folder, waysTotal, waysSure, vias, files, sanctioned
            case sanctionedMissing, offset, more, groups, lookalikes, lookalikesMore, fingerprint
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            name = try c.decode(String.self, forKey: .name)
            title = try c.get(.title, "")
            does = try c.get(.does, "")
            effects = try c.get(.effects, [])
            quiet = try c.get(.quiet, false)
            folder = try c.get(.folder, false)
            waysTotal = try c.get(.waysTotal, 0)
            waysSure = try c.get(.waysSure, 0)
            vias = try c.get(.vias, 0)
            files = try c.get(.files, 0)
            sanctioned = try c.get(.sanctioned, [])
            sanctionedMissing = try c.get(.sanctionedMissing, [])
            offset = try c.get(.offset, 0)
            more = try c.get(.more, 0)
            groups = try c.get(.groups, [])
            let values: [JSONValue] = try c.get(.lookalikes, [])
            lookalikes = values.compactMap { try? $0.read(as: Lookalike.self) }
            lookalikesMore = try c.get(.lookalikesMore, 0)
            fingerprint = try c.decodeIfPresent(ShapeChange.self, forKey: .fingerprint)
        }

        /// What a person calls it.
        public var called: String { title.isEmpty ? name : title }

        /// "HTTP calls: 4 ways in 31 files".
        public var heading: String {
            "\(called): \(count(waysTotal, "way", "ways")) in \(count(files, "file", "files"))"
        }

        /// "3 sure, 1 not sure  .  through 2 things".
        public var counts: String {
            "\(waysSure) sure, \(max(waysTotal - waysSure, 0)) not sure\(CapabilitiesConsole.dot)through \(count(vias, "thing", "things"))"
        }

        /// The line beside its heading: "3 sure  .  through 2 things",
        /// with how many are not sure only when some are.
        public var summary: String {
            let notSure = max(waysTotal - waysSure, 0)
            let sure = notSure == 0 ? "\(waysSure) sure" : "\(waysSure) sure, \(notSure) not sure"
            return "\(sure)\(CapabilitiesConsole.dot)through \(count(vias, "thing", "things"))"
        }

        /// The ways it has, page after page, in the engine's order within
        /// each page.
        public var ways: [Way] { groups.flatMap(\.ways) }

        /// How many ways it has.
        public var shown: Int { groups.reduce(0) { $0 + $1.ways.count } }

        /// What ends its list when the engine has more.
        public var moreSaid: Assertions.More? {
            guard more > 0 else { return nil }
            return Assertions.More(label: "Show \(min(more, CapabilitiesConsole.waysMore)) More", said: "\(more) more, less spread")
        }

        /// What `flow.capabilities_poll` is asked for the next page of
        /// it.
        public func nextPage(census: UInt64) -> PollArguments {
            PollArguments(capabilities: census, capability: name, offset: shown, limit: CapabilitiesConsole.waysMore)
        }

        /// Marks each way with the page it came in: `offset`, and how
        /// many ways that page has.
        mutating func markPage(_ offset: Int) {
            let limit = max(shown - offset, 0)
            for group in groups.indices {
                for way in groups[group].ways.indices where groups[group].ways[way].page == Page(offset: 0, limit: 0) {
                    groups[group].ways[way].page = Page(offset: offset, limit: limit)
                }
            }
        }

        /// Takes `page`, the next page of it, in under what it has: each
        /// way into its group, a group it did not have under the rest.
        public mutating func merge(_ page: Capability) {
            let offset = shown
            for group in page.groups {
                if let had = groups.firstIndex(where: { $0.same(group) }) {
                    groups[had].total = group.total
                    groups[had].ways += group.ways
                } else {
                    groups.append(group)
                }
            }
            more = page.more
            markPage(offset)
        }

        /// The way known by `key` (`Way.key`).
        public func way(_ key: String) -> Way? {
            ways.first { $0.key == key }
        }
    }

    /// What `flow.capabilities_poll` says.
    public struct Census: Decodable, Equatable, Sendable {
        public var done = false
        public var cancelled = false
        public var phase = ""
        public var files = 0
        public var read = 0
        public var testsLeftOut = 0
        public var truncated = false
        public var problems: [String] = []
        public var capabilities: [Capability] = []
        /// Packages no effect puts in a capability (`unclaimed`), as
        /// suggestions; those that cannot be read are left out.
        public var unclaimed: [Unclaimed] = []
        /// How many more there are than those said.
        public var unclaimedMore = 0
        /// Packages waiting for a person to confirm them (`unconfirmed`),
        /// the first five, and how many more.
        public var unconfirmed: [Unconfirmed] = []
        public var unconfirmedMore = 0

        public init(done: Bool = false, cancelled: Bool = false, phase: String = "", files: Int = 0, read: Int = 0) {
            self.done = done
            self.cancelled = cancelled
            self.phase = phase
            self.files = files
            self.read = read
        }

        private enum CodingKeys: String, CodingKey {
            case done, cancelled, phase, files, read, testsLeftOut, truncated, problems, capabilities
            case unclaimed, unclaimedMore, unconfirmed, unconfirmedMore
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            done = try c.get(.done, false)
            cancelled = try c.get(.cancelled, false)
            phase = try c.get(.phase, "")
            files = try c.get(.files, 0)
            read = try c.get(.read, 0)
            testsLeftOut = try c.get(.testsLeftOut, 0)
            truncated = try c.get(.truncated, false)
            problems = try c.get(.problems, [])
            capabilities = try c.get(.capabilities, [])
            let unclaimed: [JSONValue] = try c.get(.unclaimed, [])
            self.unclaimed = unclaimed.compactMap { try? $0.read(as: Unclaimed.self) }
            unclaimedMore = try c.get(.unclaimedMore, 0)
            let unconfirmed: [JSONValue] = try c.get(.unconfirmed, [])
            self.unconfirmed = unconfirmed.compactMap { try? $0.read(as: Unconfirmed.self) }
            unconfirmedMore = try c.get(.unconfirmedMore, 0)
        }

        /// Whether it is under way.
        public var working: Bool { !done && !cancelled }

        /// Marks each way with the page it came in: what the census was
        /// first answered with is the first page of each capability.
        public mutating func firstPages() {
            for index in capabilities.indices { capabilities[index].markPage(0) }
        }

        /// The capabilities in the order the engine ranks them, without
        /// the quiet ones.
        public var loud: [Capability] { capabilities.filter { !$0.quiet } }

        /// The quiet ones: what a program does everywhere by its nature,
        /// folded away.
        public var quiet: [Capability] { capabilities.filter(\.quiet) }

        /// What the fold of the quiet ones says.
        public var quietSaid: String? {
            let quiet = self.quiet.map(\.called)
            return quiet.isEmpty ? nil : "Everywhere by nature: \(quiet.joined(separator: ", "))"
        }

        /// The capability called `name`.
        public func capability(_ name: String) -> Capability? {
            capabilities.first { $0.name == name }
        }

        /// Takes in the next page of one capability, as
        /// `flow.capabilities_poll` with `capability` answered it.
        public mutating func mergePage(_ page: Census) {
            for capability in page.capabilities {
                if let had = capabilities.firstIndex(where: { $0.name == capability.name }) {
                    capabilities[had].merge(capability)
                }
            }
        }

        /// How it is getting on, or what it found.
        public var said: String {
            if cancelled { return "The scan was stopped." }
            if !done {
                switch phase {
                case "packages": return "Reading the packages the folder imports..."
                case "counting":
                    return "Counting the ways: \(read) files read, working out what each function reaches..."
                default:
                    return files == 0 ? "Listing the folder's files..." : "Reading the folder: \(read) of \(files) files read..."
                }
            }
            if capabilities.isEmpty { return "Nothing here reaches the outside world through a door drift knows." }
            let loud = self.loud
            let several = loud.count { $0.waysTotal > 1 }
            var said = "\(count(loud.count, "capability", "capabilities")) done in \(count(files, "file", "files"))."
            if several > 0 { said += " \(several == 1 ? "1 is" : "\(several) are") done more than one way." }
            if testsLeftOut > 0 { said += " \(count(testsLeftOut, "test file", "test files")) left out." }
            if truncated { said += " Some chains were too long to follow to the end." }
            return said
        }
    }

    // MARK: Choosing the one way

    /// A call that would break a proposed requirement.
    public struct ProposedBreak: Decodable, Equatable, Sendable {
        public var fingerprint: String
        public var file: String
        public var function: String?
        public var at: Flow.Place
        public var text: String
        public var callee: String
        public var why: String

        private enum CodingKeys: String, CodingKey {
            case fingerprint, file, function, at, text, callee, why
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            fingerprint = try c.get(.fingerprint, "")
            file = try c.get(.file, "")
            function = try c.decodeIfPresent(String.self, forKey: .function)
            at = try c.place(.at) ?? CapabilitiesConsole.nowhere
            text = try c.get(.text, "")
            callee = try c.get(.callee, "")
            why = try c.get(.why, "")
        }

        /// What is called and in which function: "urlopen  in
        /// push_invoice".
        public var what: String {
            "\(callee)  \(function.map { "in \($0)" } ?? "at the top of the file")"
        }

        /// Where it is: "shop/billing/sync.py:10".
        public var place: String { CapabilitiesConsole.whereOf(file, at) }

        /// "shop/billing/sync.py:10  urlopen  in push_invoice".
        public var line: String { "\(place)  \(what)" }
    }

    /// How many break in one file.
    public struct FileCount: Decodable, Equatable, Sendable {
        public var file: String
        public var blocking: Int
        public var notSure: Int

        private enum CodingKeys: String, CodingKey {
            case file, blocking, notSure
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            file = try c.get(.file, "")
            blocking = try c.get(.blocking, 0)
            notSure = try c.get(.notSure, 0)
        }
    }

    /// A package the lock would record.
    public struct LockEntry: Decodable, Equatable, Sendable {
        public var package: String
        public var version: String?
        public var names: [String]

        private enum CodingKeys: String, CodingKey {
            case package, version, names
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            package = try c.get(.package, "")
            version = try c.decodeIfPresent(String.self, forKey: .version)
            names = try c.get(.names, [])
        }
    }

    /// What is shown before a choice is written, for the person to
    /// confirm.
    public struct Confirm: Equatable, Sendable {
        /// The requirement's name: "one way to call out over HTTP".
        public var heading: String
        /// What it holds, and where to go instead.
        public var body: String
        /// What is written to `.drift/flow.toml`, as TOML.
        public var written: String
        /// What is said over the breaks that will be accepted as debt.
        public var blocking: String
        /// What is said over those drift is not sure of.
        public var notSure: String
        /// How many break in each file, a line each.
        public var files: [String]
        /// What the lock would record, a line each.
        public var lock: [String]
        /// What its button says.
        public var button: String
        /// Each call that breaks it today: those that would block, then
        /// those drift is not sure of.
        public var breaks: [Assertions.ConfirmBreak]

        /// The same, as the Assertions section's confirmation shows one:
        /// what is written (and what the lock records) as text, what is
        /// said over the debt, and each call.
        public var shown: Assertions.Confirm {
            var text = written
            if !lock.isEmpty {
                text += "\nAnd .drift/effects.lock records:\n" + lock.map { "  \($0)\n" }.joined()
            }
            var debt = blocking
            if !notSure.isEmpty { debt += "\n" + notSure }
            if !files.isEmpty { debt += "\n" + files.joined(separator: "\n") }
            return Assertions.Confirm(
                heading: heading, body: body, written: text, debt: debt, breaks: breaks.map(\.line), parts: breaks,
                canWrite: true, button: button
            )
        }
    }

    /// A legacy helper, its resolved callers and the ambiguous ones.
    public struct Legacy: Decodable, Equatable, Sendable {
        public var helper: String
        public var callers: [String]
        public var ambiguous: [String]

        public var details: String {
            let existing = callers.isEmpty ? "No existing calls" : "Keep " + callers.joined(separator: ", ")
            return ambiguous.isEmpty ? existing : existing + "\nUnresolved " + ambiguous.joined(separator: ", ")
        }
    }

    /// What `flow.capabilities_propose` says: what choosing would write
    /// and break, nothing written.
    public struct Proposal: Decodable, Equatable, Sendable {
        public var capability: String
        public var title: String
        public var requirement: JSONValue
        public var written: String
        public var path: String
        public var allowed: Int
        public var legacy: [Legacy]
        public var blocking: [ProposedBreak]
        public var notSure: [ProposedBreak]
        public var files: [FileCount]
        public var lock: [LockEntry]
        public var lockChanges: [String]
        public var already: String?
        public var problems: [String]

        private enum CodingKeys: String, CodingKey {
            case capability, title, requirement, written, path, allowed, blocking, notSure, files, lock, lockChanges
            case already, problems, legacy
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            capability = try c.decode(String.self, forKey: .capability)
            title = try c.get(.title, "")
            requirement = try c.get(.requirement, JSONValue.null)
            written = try c.get(.written, "")
            path = try c.get(.path, "")
            allowed = try c.get(.allowed, 0)
            legacy = try c.get(.legacy, [])
            blocking = try c.get(.blocking, [])
            notSure = try c.get(.notSure, [])
            files = try c.get(.files, [])
            lock = try c.get(.lock, [])
            lockChanges = try c.get(.lockChanges, [])
            already = try c.decodeIfPresent(String.self, forKey: .already)
            problems = try c.get(.problems, [])
        }

        /// The requirement's name.
        public var name: String { requirement["name"]?.string ?? "The rule" }

        var onlyIn: [String] { (requirement["only_in"]?.array ?? []).compactMap(\.string) }

        /// What to show before writing it.
        public func confirm() -> Confirm {
            var body = "\(CapabilitiesConsole.heldSentence(capability, onlyIn: onlyIn)) (\(title.isEmpty ? capability : title))."
            if let message = requirement["message"]?.string { body += " Elsewhere it says: \(message)." }
            if let already { body += " This adds to \(already), which the folder has." }
            if allowed > 0 { body += " \(count(allowed, "call is", "calls are")) inside the places." }
            for problem in problems { body += " \(problem)." }
            if !legacy.isEmpty { body += " Block new calls to selected helpers. Existing calls remain allowed." }
            let blocking = self.blocking.count
            let notSure = self.notSure.count
            let blockingSaid = blocking == 0
                ? "Nothing that would block violates it today."
                : "Will be allowed as exceptions: \(count(blocking, "call violates it", "calls violate it")) today that would block. Each is written to .drift/accepted.toml, so the commit check blocks only what is new."
            let notSureSaid = notSure == 0
                ? ""
                : "Said, not blocking: \(count(notSure, "call", "calls")) drift is not sure of. \(notSure == 1 ? "It is" : "They are") allowed too, so a lock written later does not make \(notSure == 1 ? "it" : "them") new."
            let files = self.files.map { file in
                file.notSure > 0 ? "\(file.file): \(file.blocking) blocking, \(file.notSure) not sure" : "\(file.file): \(file.blocking) blocking"
            }
            var lock = self.lock.map { entry in
                "\(entry.package)\(entry.version.map { " \($0)" } ?? ""): \(entry.names.joined(separator: ", "))"
            }
            if lock.isEmpty { lock = lockChanges }
            let accepted = blocking + notSure
            let breaks = self.blocking.map { Assertions.ConfirmBreak(what: $0.what, place: $0.place, line: $0.line) }
                + self.notSure.map {
                    Assertions.ConfirmBreak(what: "\($0.what)   (not sure)", place: $0.place, line: "\($0.line)   (not sure)")
                }
            return Confirm(
                heading: name, body: body, written: written, blocking: blockingSaid, notSure: notSureSaid, files: files,
                lock: lock, button: accepted == 0 ? "Write" : "Write and Allow \(accepted)", breaks: breaks
            )
        }
    }

    /// What is said once a choice is written (`flow.capabilities_promote`'s
    /// answer).
    public static func promotedSaid(_ answer: JSONValue) -> String {
        let name = answer["requirement"]?["name"]?.string ?? "The rule"
        let wrote = answer["wrote"]
        let accepted = Int(wrote?["accepted"]?.unsigned ?? 0)
        var said = "\(name) is written"
        if accepted > 0 { said += ", \(count(accepted, "call", "calls")) allowed as exceptions" }
        if wrote?["lock"]?.bool == true { said += ", and the lock records what its packages do" }
        if answer["waits_for_seal"]?.bool == true { said += ". It waits for sign-off: Sign Off under Rules" }
        return said
    }

    /// Whether what an answer wrote waits for an owner's seal.
    public static func waitsForSeal(_ answer: JSONValue) -> Bool {
        answer["waits_for_seal"]?.bool == true
    }

    /// What is said once a capability is held no more
    /// (`flow.capabilities_demote`'s answer).
    public static func demotedSaid(_ answer: JSONValue) -> String {
        let removed = (answer["removed"]?.array ?? []).compactMap(\.string)
        let orphaned = answer["orphaned"]?.array?.count ?? 0
        var said = removed.isEmpty ? "Nothing enforced it" : "\(removed.joined(separator: ", ")) is taken out"
        if orphaned > 0 {
            said += ". \(count(orphaned, "entry", "entries")) it allowed \(orphaned == 1 ? "is" : "are") orphaned in "
                + ".drift/accepted.toml: nothing is violated by \(orphaned == 1 ? "it" : "them") now, to take out under Allowed Exceptions"
        }
        if waitsForSeal(answer) { said += ". It waits for sign-off" }
        return said
    }

    // MARK: Packages

    /// An effect a name of a package reaches, as drift read it.
    public struct NameEffect: Decodable, Equatable, Sendable {
        public var effect: String
        /// Whether it was worked out with no link by a name alone.
        public var certain: Bool
        /// Whether the package uses what it reads only inside.
        public var inside: Bool

        private enum CodingKeys: String, CodingKey {
            case effect, certain, inside
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            effect = try c.get(.effect, "")
            certain = try c.get(.certain, false)
            inside = try c.get(.inside, false)
        }
    }

    /// A name of a package the folder calls.
    public struct PackageName: Decodable, Equatable, Sendable {
        public var name: String
        public var calls: Int
        public var recorded: Bool
        public var unresolved: Bool
        public var effects: [NameEffect]

        private enum CodingKeys: String, CodingKey {
            case name, calls, recorded, unresolved, effects
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            name = try c.get(.name, "")
            calls = try c.get(.calls, 0)
            recorded = try c.get(.recorded, false)
            unresolved = try c.get(.unresolved, false)
            effects = try c.get(.effects, [])
        }
    }

    /// A package the folder's files import, or one a package imports.
    public struct Package: Decodable, Equatable, Sendable {
        public var language: String
        public var name: String
        public var direct: Bool
        public var version: String?
        public var found: String?
        public var how: String
        public var reaches: [String]
        public var native: Bool
        public var names: [PackageName]
        /// Of a package the lock records: the effects a person confirmed
        /// of it there, by their exact names (docs/capabilities.md,
        /// "Confirmed"). Only those block.
        public var confirmed: [String]
        /// The constants of an algorithm or a wire protocol its own
        /// files carry: evidence for a person, which confirms nothing and
        /// never blocks.
        public var constants: [Evidence]

        private enum CodingKeys: String, CodingKey {
            case language, name, direct, version, found, how, reaches, native, names, confirmed, constants
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            language = try c.get(.language, "")
            name = try c.get(.name, "")
            direct = try c.get(.direct, false)
            version = try c.decodeIfPresent(String.self, forKey: .version)
            found = try c.decodeIfPresent(String.self, forKey: .found)
            how = try c.get(.how, "")
            reaches = try c.get(.reaches, [])
            native = try c.get(.native, false)
            names = try c.get(.names, [])
            confirmed = try c.get(.confirmed, [])
            constants = try c.get(.constants, [])
        }

        /// The constants its own files carry, a line each, to say next to
        /// what drift read of it.
        public var evidence: [String] { CapabilitiesConsole.evidenceLines(constants) }

        /// "fakehttp 1.2.3".
        public var title: String { version.map { "\(name) \($0)" } ?? name }

        /// "python  .  read where it is installed  .  reaches env,
        /// net.http  .  2 names called".
        public var detail: String {
            var parts = [language, CapabilitiesConsole.howSaid(how)]
            if native { parts.append("compiled code: effects unknown") }
            parts.append(reaches.isEmpty ? "reaches nothing" : "reaches \(reaches.joined(separator: ", "))")
            if !names.isEmpty { parts.append("\(count(names.count, "name", "names")) called") }
            if !confirmed.isEmpty { parts.append("confirmed: \(confirmed.joined(separator: ", "))") }
            let waiting = unconfirmed
            if !waiting.isEmpty { parts.append("not confirmed: \(waiting.joined(separator: ", "))") }
            return parts.filter { !$0.isEmpty }.joined(separator: CapabilitiesConsole.dot)
        }

        /// Of a package the lock records as drift read it: the effects
        /// its names reach certainly, and not only inside, that no
        /// person confirmed. Its calls that reach them are said, and
        /// never block, until one does. What Confirm confirms.
        public var unconfirmed: [String] {
            guard how == "lock" else { return [] }
            let waiting = names.flatMap(\.effects)
                .filter { $0.certain && !$0.inside && !confirmed.contains($0.effect) }
                .map(\.effect)
            return Array(Set(waiting)).sorted()
        }

        /// Whether Confirm has something to confirm.
        public var canConfirm: Bool { !unconfirmed.isEmpty }

        /// Whether Unconfirm has something to take back.
        public var canUnconfirm: Bool { how == "lock" && !confirmed.isEmpty }
    }

    /// What `flow.capabilities_confirm` and `flow.capabilities_unconfirm`
    /// are asked for a package: every effect as the lock records it, or
    /// those named.
    public struct ConfirmArguments: Encodable, Equatable, Sendable {
        public var workspace: UInt64
        public var package: String
        public var language: String?
        public var effects: [String]?

        public init(workspace: UInt64, package: String, language: String?, effects: [String]? = nil) {
            self.workspace = workspace
            self.package = package
            self.language = language.flatMap { $0.isEmpty ? nil : $0 }
            self.effects = effects
        }

        public init(workspace: UInt64, package: Package, effects: [String]? = nil) {
            self.init(workspace: workspace, package: package.name, language: package.language, effects: effects)
        }
    }

    /// What a confirmation, or one taken back, came to, in a sentence.
    public static func confirmationSaid(_ answer: JSONValue, confirm: Bool) -> String {
        let package = answer["package"]?.string ?? ""
        let changed = (answer[confirm ? "added" : "removed"]?.array ?? []).compactMap(\.string)
        if changed.isEmpty {
            return confirm ? "\(package): nothing more to confirm" : "\(package): nothing confirmed to take back"
        }
        let them = changed.count == 1 ? "it" : "them"
        var said = confirm
            ? "\(package): confirmed \(changed.joined(separator: ", ")). Its calls that reach \(them) block from now on where they violate a rule"
            : "\(package): took back \(changed.joined(separator: ", ")). Its calls that reach \(them) are said from now on, and do not block"
        if answer["waits_for_seal"]?.bool == true { said += ". It waits for sign-off, as any change to .drift does" }
        return said
    }

    /// How a package is known, in words.
    public static func howSaid(_ how: String) -> String {
        switch how {
        case "read": "read where it is installed"
        case "lock": "as the lock records it"
        case "declared": "as a person declared it in the lock"
        case "unknown": "unknown: in no lock, and not installed here"
        default: "known some other way"
        }
    }

    /// A lock entry that is not what is installed.
    public struct Stale: Decodable, Equatable, Sendable {
        public var name: String
        public var locked: String?
        public var installed: String?
        public var why: String

        private enum CodingKeys: String, CodingKey {
            case name, locked, installed, why
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            name = try c.get(.name, "")
            locked = try c.decodeIfPresent(String.self, forKey: .locked)
            installed = try c.decodeIfPresent(String.self, forKey: .installed)
            why = try c.get(.why, "")
        }
    }

    /// One of the lists of packages that want something done, with what
    /// it means.
    public struct PackageList: Equatable, Sendable {
        public var title: String
        public var meaning: String
        public var items: [String]
    }

    /// What `flow.packages_poll` says.
    public struct Packages: Decodable, Equatable, Sendable {
        public var done = false
        public var cancelled = false
        public var phase = ""
        public var files = 0
        public var read = 0
        public var package = ""
        public var packagesRead = 0
        public var packagesWanted = 0
        public var locked = false
        public var packages: [Package] = []
        public var unrecorded: [String] = []
        public var unrecordedNames: [String] = []
        public var unknown: [String] = []
        public var stale: [Stale] = []
        public var truncated = false
        public var problems: [String] = []
        /// What the folder's manifests list that its lock does not
        /// record (docs/flow.md, New packages).
        public var notRecorded: [NotRecorded] = []

        public init(done: Bool = false, cancelled: Bool = false, phase: String = "") {
            self.done = done
            self.cancelled = cancelled
            self.phase = phase
        }

        private enum CodingKeys: String, CodingKey {
            case done, cancelled, phase, files, read, package, packagesRead, packagesWanted, locked, packages
            case unrecorded, unrecordedNames, unknown, stale, truncated, problems, notRecorded
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            done = try c.get(.done, false)
            cancelled = try c.get(.cancelled, false)
            phase = try c.get(.phase, "")
            files = try c.get(.files, 0)
            read = try c.get(.read, 0)
            package = try c.get(.package, "")
            packagesRead = try c.get(.packagesRead, 0)
            packagesWanted = try c.get(.packagesWanted, 0)
            locked = try c.get(.locked, false)
            packages = try c.get(.packages, [])
            unrecorded = try c.get(.unrecorded, [])
            unrecordedNames = try c.get(.unrecordedNames, [])
            unknown = try c.get(.unknown, [])
            stale = try c.get(.stale, [])
            truncated = try c.get(.truncated, false)
            problems = try c.get(.problems, [])
            let listed: [JSONValue] = try c.get(.notRecorded, [])
            notRecorded = listed.compactMap { try? $0.read(as: NotRecorded.self) }
        }

        /// Whether it is under way.
        public var working: Bool { !done && !cancelled }

        /// The packages the folder's own files import, by name.
        public var used: [Package] { packages.filter(\.direct) }

        /// How it is getting on, or what it found.
        public var said: String {
            if cancelled { return "The read of the packages was called off." }
            if !done {
                if phase == "packages" {
                    return "Reading the packages: \(packagesRead) of \(packagesWanted) read\(package.isEmpty ? "" : ", now \(package)")..."
                }
                return "Reading the folder for its imports: \(read) of \(files) files..."
            }
            let used = self.used.count
            if used == 0 { return "The folder imports no package drift can find." }
            return "The folder uses \(count(used, "package", "packages")). "
                + (locked
                    ? "Its effects lock is read first."
                    : "It has no effects lock: what a package does is read where it is installed, one machine's answer until it is recorded.")
        }

        /// The lists that want something done, each with what it means;
        /// only those with something in them.
        public var lists: [PackageList] {
            [
                PackageList(
                    title: "Unrecorded",
                    meaning: "Read where installed and not in the lock: one machine's answer, and a call through one never blocks until it is recorded and a person confirms it.",
                    items: unrecorded + unrecordedNames
                ),
                PackageList(
                    title: "Not confirmed",
                    meaning: "Recorded in the lock as drift read them, and confirmed by no person: calls of them are said and never block. Confirm what you vouch for.",
                    items: used.filter(\.canConfirm).map { "\($0.name): \($0.unconfirmed.joined(separator: ", "))" }
                ),
                PackageList(
                    title: "Unknown",
                    meaning: "In no lock and not installed here: nothing is known of what they do. Install them, or declare them in the lock.",
                    items: unknown
                ),
                PackageList(
                    title: "Stale",
                    meaning: "The lock says one thing and what is installed is another. The lock is used all the same; record again to take what is installed.",
                    items: stale.map { "\($0.name): \($0.why)" }
                ),
            ].filter { !$0.items.isEmpty }
        }
    }

    /// A dependency a manifest lists that `.drift/effects.lock` does not
    /// record, as `flow.packages_poll` says one: where new packages
    /// block, a commit that adds one is refused.
    public struct NotRecorded: Decodable, Equatable, Sendable {
        public var language: String
        public var name: String
        public var file: String
        public var at: Flow.Place

        private enum CodingKeys: String, CodingKey {
            case language, name, file, at
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            language = try c.get(.language, "")
            name = try c.decode(String.self, forKey: .name)
            file = try c.get(.file, "")
            at = try c.place(.at) ?? CapabilitiesConsole.nowhere
        }

        /// Its row's title: its name.
        public var title: String { name }

        /// Its row's line: its language, and where it is listed.
        public var detail: String { "\(language)\(CapabilitiesConsole.dot)\(file):\(at.line + 1)" }
    }

    /// What is said over the list of what the manifests list unrecorded.
    public static let notRecordedNote =
        "Listed in a manifest and not recorded in .drift/effects.lock: where new packages block, a commit that adds one is refused. Record in the Lock records one that is installed; Record as None, one installed nowhere drift looks."

    /// What `flow.capabilities_record` is asked to record a dependency
    /// as: a person's word that it reaches nothing (Record as None).
    public struct RecordNoneArguments: Encodable, Equatable, Sendable {
        public var workspace: UInt64
        public var packages: [String]
        public var language: String
        public var none = true

        public init(workspace: UInt64, _ one: NotRecorded) {
            self.workspace = workspace
            packages = [one.name]
            language = one.language
        }
    }

    /// What a record (`flow.capabilities_record`) came to, in a line.
    public static func recordSaid(_ answer: JSONValue) -> String {
        let names = (answer["recorded"]?.array ?? []).compactMap { $0["name"]?.string }
        var said = "\(names.joined(separator: ", ")) \(names.count == 1 ? "is" : "are") recorded in the lock as reaching nothing"
        if answer["waits_for_seal"]?.bool == true { said += ". It waits for sign-off, as any change to .drift does" }
        return said
    }

    /// What a write of the lock (`flow.lock_write`) says: a heading, and
    /// what changed in words, a line each.
    public static func lockSaid(_ answer: JSONValue) -> (heading: String, lines: [String]) {
        let lines = (answer["changes"]?["lines"]?.array ?? []).compactMap(\.string)
        let packages = Int(answer["packages"]?.unsigned ?? 0)
        let heading = if answer["written"]?.bool == true {
            "The lock is written: \(count(packages, "package", "packages")). It waits for sign-off, as any change to .drift does"
        } else if answer["differs"]?.bool == true {
            "Recording would change the lock (\(count(packages, "package", "packages")) in it)"
        } else {
            "The lock records the packages as they are: nothing to change"
        }
        return (heading, lines)
    }

    // MARK: Why a line is what it is

    /// One of a file's effect sites, as `flow.effects` says it.
    public struct EffectSite: Decodable, Equatable, Sendable {
        public var effect: String
        public var module: String
        public var name: String
        public var at: Flow.Place
        public var sure: Bool

        private enum CodingKeys: String, CodingKey {
            case effect, module, name, at, sure
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            effect = try c.get(.effect, "")
            module = try c.get(.module, "")
            name = try c.get(.name, "")
            at = try c.place(.at) ?? CapabilitiesConsole.nowhere
            sure = try c.get(.sure, false)
        }
    }

    /// What `flow.effects` says of a file: its sites. One that cannot be
    /// read is left out.
    public struct Effects: Decodable, Equatable, Sendable {
        public var effects: [EffectSite]

        private enum CodingKeys: String, CodingKey {
            case effects
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            let values: [JSONValue] = try c.get(.effects, [])
            effects = values.compactMap { try? $0.read(as: EffectSite.self) }
        }

        /// The sites on `line` (from 0).
        public func on(_ line: UInt64) -> [EffectSite] {
            effects.filter { $0.at.line <= line && line <= max($0.at.endLine, $0.at.line) }
        }
    }

    /// The capabilities `sites` carry, by what the folder goes by, each
    /// once, in the order of `defined`.
    public static func carriedBy(_ sites: [EffectSite], _ defined: [Defined]) -> [Defined] {
        defined.filter { capability in sites.contains { capability.carries($0.effect) } }
    }

    /// A title in title case: "HTTP calls" is "HTTP Calls",
    /// "Configuration and secrets" is "Configuration and Secrets".
    static func titled(_ title: String) -> String {
        title.split(separator: " ", omittingEmptySubsequences: false).enumerated().map { at, word in
            if at > 0, ["and", "or", "of", "the", "a"].contains(String(word)) { return String(word) }
            guard let first = word.first else { return "" }
            return first.uppercased() + word.dropFirst()
        }.joined(separator: " ")
    }

    /// What the editor's menu calls Why Is This (`flow.why_capability`)
    /// on a line whose sites carry `carried`.
    public static func whyTitle(_ carried: [Defined]) -> String {
        carried.first.map { "Why Is This \(titled($0.called))?" } ?? "Why Is This a Capability?"
    }

    /// A call, or the function round a place, and each effect it
    /// reaches.
    public struct WhyOf: Decodable, Equatable, Sendable {
        public var file: String
        public var function: String?
        public var callee: String?
        public var effects: [Reached]

        private enum CodingKeys: String, CodingKey {
            case file, function, callee, effects
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            file = try c.get(.file, "")
            function = try c.decodeIfPresent(String.self, forKey: .function)
            callee = try c.decodeIfPresent(String.self, forKey: .callee)
            effects = try c.get(.effects, [])
        }
    }

    /// What `flow.why` says of a place.
    public struct Why: Decodable, Equatable, Sendable {
        public var call: WhyOf?
        public var function: WhyOf?

        public init(call: WhyOf? = nil, function: WhyOf? = nil) {
            self.call = call
            self.function = function
        }

        private enum CodingKeys: String, CodingKey {
            case call, function
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            call = try c.decodeIfPresent(WhyOf.self, forKey: .call)
            function = try c.decodeIfPresent(WhyOf.self, forKey: .function)
        }
    }

    /// A chain to show: what it is, and its steps.
    public struct Shown: Equatable, Sendable {
        public var heading: String
        public var steps: [Step]
    }

    /// What Why Is This shows of `why`, asked at `line` (from 0): each
    /// effect of the call on the line (or, where no call is written
    /// there, of the function round it, those whose chain starts on the
    /// line if any does) with the capabilities it carries and its chain;
    /// and a line when there is none.
    public static func whyShown(_ why: Why, defined: [Defined], line: UInt64) -> (heading: String, shown: [Shown]) {
        let call = why.call.flatMap { $0.effects.isEmpty ? nil : $0 }
        guard let of = call ?? why.function, !of.effects.isEmpty else {
            return ("Nothing on this line reaches a door of the runtime, or a package that does", [])
        }
        let heading = if let callee = of.callee {
            "\(callee) reaches"
        } else if let function = of.function {
            "\(function) reaches"
        } else {
            "The top of \(of.file) reaches"
        }
        let here = of.effects.filter { $0.lines.first.flatMap { Step.parse($0).line } == line }
        let effects = why.call == nil && !here.isEmpty ? here : of.effects
        let shown = effects.map { reached in
            let titles = carried(reached.effect, defined).map(\.called)
            return Shown(
                heading: titles.isEmpty ? reached.heading : "\(titles.joined(separator: ", ")): \(reached.heading)",
                steps: reached.steps
            )
        }
        return (heading, shown)
    }

    // MARK: Look-alikes

    /// What is said under every list of look-alikes: they are not ways.
    public static let suggestionsOnly =
        "Suggestions, not ways: never counted, never blocking. Confirm one to make it a way pointed at, or Dismiss it for good."

    /// A function shaped like another, as the engine says one.
    public struct Lookalike: Decodable, Equatable, Sendable {
        public var file: String
        public var function: String
        /// As `functions` and `dismissed` write it: `file::function`.
        public var place: String
        public var at: Flow.Place
        /// How alike, from 0 to 1.
        public var score: Double
        /// How alike the bodies alone are.
        public var body: Double
        /// What they share, in words.
        public var evidence: [String]
        /// The function it is like, where several were asked about.
        public var like: String

        private enum CodingKeys: String, CodingKey {
            case file, function, place, at, score, body, evidence, like
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            file = try c.get(.file, "")
            function = try c.get(.function, "")
            place = try c.get(.place, "")
            at = try c.place(.at) ?? CapabilitiesConsole.nowhere
            score = try c.get(.score, 0.0)
            body = try c.get(.body, 0.0)
            evidence = try c.get(.evidence, [])
            like = try c.get(.like, "")
        }

        /// Its function, or its place where the engine named none.
        public var name: String { function.isEmpty ? place : function }

        /// How alike, in words: "82% alike".
        public var scoreSaid: String { "\(Int((score * 100).rounded()))% alike" }

        /// Where it is: "app/billing/totals.py:4".
        public var whereSaid: String { CapabilitiesConsole.whereOf(file, at) }

        /// The line under its name: where, how alike, and what it is
        /// like.
        public var detail: String {
            var parts = [whereSaid, scoreSaid]
            if !like.isEmpty { parts.append("like \(like)") }
            return parts.joined(separator: CapabilitiesConsole.dot)
        }

        /// What they share, in a line.
        public var evidenceSaid: String { evidence.joined(separator: "; ") }
    }

    /// Whether the function pointed at changed shape since it was.
    public struct ShapeChange: Decodable, Equatable, Sendable {
        public var stored: String
        public var now: String?
        public var changed: Bool

        private enum CodingKeys: String, CodingKey {
            case stored, now, changed
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            stored = try c.get(.stored, "")
            now = try c.decodeIfPresent(String.self, forKey: .now)
            changed = try c.get(.changed, false)
        }
    }

    /// What is shown of a capability's look-alikes, apart from its ways.
    public struct LooksLike: Equatable, Sendable {
        /// "Looks like the sanctioned way: 2 functions".
        public var heading: String
        /// What they are, and are not.
        public var note: String
        public var lookalikes: [Lookalike]
    }

    /// What a capability's look-alikes are shown as: none where it has
    /// none.
    public static func looksLike(_ capability: Capability) -> LooksLike? {
        guard !capability.lookalikes.isEmpty else { return nil }
        var heading = "Looks like the standard way: \(count(capability.lookalikes.count, "function", "functions"))"
        if capability.lookalikesMore > 0 { heading += " and \(capability.lookalikesMore) more" }
        return LooksLike(heading: heading, note: suggestionsOnly, lookalikes: capability.lookalikes)
    }

    /// What is said where the function a capability was pointed at
    /// changed shape since.
    public static func shapeSaid(_ capability: Capability) -> String? {
        guard let change = capability.fingerprint, change.changed else { return nil }
        if let now = change.now {
            return "The function pointed at changed shape since it was (\(change.stored) is now \(now)): its look-alikes are by what it is now"
        }
        return "The function pointed at (\(change.stored)) is not found any more"
    }

    /// The edit Confirm makes: `place` among `capability`'s functions.
    public static func confirmEdit(_ capability: String, place: String) -> FlowConfig.Edit {
        .raw(.object(["op": .string("confirm"), "capability": .string(capability), "place": .string(place)]))
    }

    /// The edit Dismiss makes: `place` among `capability`'s dismissed,
    /// not suggested again.
    public static func dismissEdit(_ capability: String, place: String) -> FlowConfig.Edit {
        .raw(.object(["op": .string("dismiss"), "capability": .string(capability), "place": .string(place)]))
    }

    /// What is said once one is confirmed or dismissed.
    public static func decidedSaid(confirmed: Bool, lookalike: String, capability: String) -> String {
        confirmed
            ? "\(lookalike) is a way of \(capability) now, pointed at. Scanning again"
            : "\(lookalike) is not suggested for \(capability) again. Scanning again"
    }

    // MARK: Unclaimed packages

    /// What is said under the list: they are suggestions.
    public static let unclaimedSuggestionsOnly =
        "Packages no effect puts in a capability: suggestions, never counted, never blocking. Claim one for a capability, and its calls carry it from then on; Dismiss it, and it is not suggested again."

    /// The constants of an algorithm or a wire protocol a package's own
    /// files carry (`packs/constants.toml`): evidence of what it may do,
    /// for a person, never a block.
    public struct Evidence: Decodable, Equatable, Sendable {
        /// The set's name: "SHA-256 round constants".
        public var set: String
        /// The capability the set tells.
        public var capability: String
        public var found: Int
        public var needed: Int
        public var of: Int
        public var file: String
        /// From 0.
        public var line: Int
        /// "contains 64 of 64 SHA-256 round constants (sha/index.js:40)".
        public var said: String

        private enum CodingKeys: String, CodingKey {
            case set, capability, found, needed, of, file, line, said
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            set = try c.get(.set, "")
            capability = try c.get(.capability, "")
            found = try c.get(.found, 0)
            needed = try c.get(.needed, 0)
            of = try c.get(.of, 0)
            file = try c.get(.file, "")
            line = try c.get(.line, 0)
            said = try c.get(.said, "")
        }

        /// "Evidence for hashing: contains 64 of 64 SHA-256 round
        /// constants (sha/index.js:40)"; empty where it says nothing.
        public var lineSaid: String {
            if said.isEmpty { return "" }
            return capability.isEmpty ? "Evidence: \(said)" : "Evidence for \(capability): \(said)"
        }
    }

    /// Each piece of evidence, a line each.
    public static func evidenceLines(_ all: [Evidence]) -> [String] {
        all.map(\.lineSaid).filter { !$0.isEmpty }
    }

    /// A capability a package could be claimed for.
    public struct Could: Decodable, Equatable, Sendable {
        public var capability: String
        public var title: String
        /// Its words the package's names say.
        public var words: [String]
        /// How many of its names say one.
        public var names: Int
        /// The sets of constants that suggest it.
        public var constants: [String]

        private enum CodingKeys: String, CodingKey {
            case capability, title, words, names, constants
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            capability = try c.get(.capability, "")
            title = try c.get(.title, "")
            words = try c.get(.words, [])
            names = try c.get(.names, 0)
            constants = try c.get(.constants, [])
        }

        /// "Database access (query)".
        public var said: String {
            let called = title.isEmpty ? capability : title
            return words.isEmpty ? called : "\(called) (\(words.joined(separator: ", ")))"
        }
    }

    /// Where a package is first called.
    public struct FirstCall: Equatable, Sendable {
        public var file: String
        public var at: Flow.Place
    }

    /// A package the census suggests claiming (`flow.capabilities_unclaimed`).
    public struct Unclaimed: Decodable, Equatable, Sendable {
        public var language: String
        public var package: String
        public var version: String?
        /// `socket` or `nothing`.
        public var reaches: String
        /// What drift knows of it, in words.
        public var known: String
        public var files: Int
        public var calls: Int
        /// The names of it the folder calls most.
        public var names: [String]
        public var first: FirstCall?
        /// What it could be claimed for, the best first.
        public var could: [Could]
        /// The constants its own files carry that suggest it.
        public var constants: [Evidence]

        private enum CodingKeys: String, CodingKey {
            case language, package, version, reaches, known, files, calls, names, first, could, constants
        }

        private enum FirstKeys: String, CodingKey {
            case file, at
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            language = try c.get(.language, "")
            package = try c.decode(String.self, forKey: .package)
            version = try c.decodeIfPresent(String.self, forKey: .version)
            reaches = try c.get(.reaches, "")
            known = try c.get(.known, "")
            files = try c.get(.files, 0)
            calls = try c.get(.calls, 0)
            names = try c.get(.names, [])
            if (try? c.decodeNil(forKey: .first)) == false, c.contains(.first) {
                let f = try c.nestedContainer(keyedBy: FirstKeys.self, forKey: .first)
                first = FirstCall(file: try f.get(.file, ""), at: try f.place(.at) ?? CapabilitiesConsole.nowhere)
            } else {
                first = nil
            }
            could = try c.get(.could, [])
            constants = try c.get(.constants, [])
        }

        /// The constants its own files carry, a line each.
        public var evidence: [String] { CapabilitiesConsole.evidenceLines(constants) }

        /// "pg 8.11.0".
        public var title: String { version.map { "\(package) \($0)" } ?? package }

        /// The line under its name: what drift knows, and how far it is
        /// called.
        public var detail: String {
            var parts = [known, "\(count(files, "file", "files")), \(count(calls, "call", "calls"))"]
            if let first { parts.append("first at \(CapabilitiesConsole.whereOf(first.file, first.at))") }
            return parts.joined(separator: CapabilitiesConsole.dot)
        }

        /// "Could be: Database access (query), HTTP calls".
        public var couldSaid: String { "Could be: \(could.map(\.said).joined(separator: ", "))" }
    }

    /// The heading of the list: "Unclaimed packages: 2 packages and 3 more".
    public static func unclaimedHeading(_ shown: Int, more: Int) -> String {
        let heading = "Unclaimed packages: \(count(shown, "package", "packages"))"
        return more > 0 ? "\(heading) and \(more) more" : heading
    }

    /// The edits Dismiss makes: the package among the `dismissed_packages`
    /// of each capability it was suggested for.
    public static func dismissPackageEdits(_ unclaimed: Unclaimed) -> [FlowConfig.Edit] {
        unclaimed.could.map {
            .raw(.object(["op": .string("dismiss_package"), "capability": .string($0.capability), "package": .string(unclaimed.package)]))
        }
    }

    /// What is said once one is claimed or dismissed.
    public static func packageDecidedSaid(claimed: String?, package: String) -> String {
        if let claimed { return "\(package) is claimed for \(claimed): its calls carry it now. Scanning again" }
        return "\(package) is not suggested again. Scanning again"
    }

    // MARK: Packages waiting for a confirmation

    /// What is said under the list.
    public static let reviewNote =
        "Packages drift read to reach what a rule holds, that no person confirmed in .drift/effects.lock: their calls are said, and never block until a person confirms them. Confirm what you vouch for; what the lock does not record yet is synced first (drift capabilities sync)."

    /// An effect of a package waiting for a confirmation.
    public struct ReviewEffect: Decodable, Equatable, Sendable {
        public var effect: String
        /// The capabilities a call that reaches it carries.
        public var capabilities: [String]
        /// The door at its end.
        public var via: String
        /// The names of the package called that reach it.
        public var names: [String]
        public var files: Int
        public var calls: Int

        private enum CodingKeys: String, CodingKey {
            case effect, capabilities, via, names, files, calls
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            effect = try c.decode(String.self, forKey: .effect)
            capabilities = try c.get(.capabilities, [])
            via = try c.get(.via, "")
            names = try c.get(.names, [])
            files = try c.get(.files, 0)
            calls = try c.get(.calls, 0)
        }

        /// "db, for database: pg.Client, 3 files, 5 calls".
        public var said: String {
            var head = effect
            if !capabilities.isEmpty { head += ", for \(capabilities.joined(separator: ", "))" }
            var parts: [String] = []
            if !names.isEmpty { parts.append(names.joined(separator: ", ")) }
            parts.append("\(count(files, "file", "files")), \(count(calls, "call", "calls"))")
            return "\(head): \(parts.joined(separator: ", "))"
        }
    }

    /// A package the census found waiting for a person
    /// (`flow.capabilities_review`).
    public struct Unconfirmed: Decodable, Equatable, Sendable {
        public var language: String
        public var package: String
        public var version: String?
        /// `lock`, or `read` where it is installed and not recorded.
        public var how: String
        /// Whether the lock records every name the effects are of.
        public var recorded: Bool
        public var effects: [ReviewEffect]
        public var confirmed: [String]
        public var files: Int
        public var calls: Int
        public var first: FirstCall?
        /// What to run: `drift capabilities confirm pg db`.
        public var command: String
        /// The constants its own files carry.
        public var constants: [Evidence]

        private enum CodingKeys: String, CodingKey {
            case language, package, version, how, recorded, effects, confirmed, files, calls, first, command, constants
        }

        private enum FirstKeys: String, CodingKey {
            case file, at
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            language = try c.get(.language, "")
            package = try c.decode(String.self, forKey: .package)
            version = try c.decodeIfPresent(String.self, forKey: .version)
            how = try c.get(.how, "")
            recorded = try c.get(.recorded, false)
            effects = try c.get(.effects, [])
            confirmed = try c.get(.confirmed, [])
            files = try c.get(.files, 0)
            calls = try c.get(.calls, 0)
            if (try? c.decodeNil(forKey: .first)) == false, c.contains(.first) {
                let f = try c.nestedContainer(keyedBy: FirstKeys.self, forKey: .first)
                first = FirstCall(file: try f.get(.file, ""), at: try f.place(.at) ?? CapabilitiesConsole.nowhere)
            } else {
                first = nil
            }
            command = try c.get(.command, "")
            constants = try c.get(.constants, [])
        }

        /// The constants its own files carry, a line each.
        public var evidence: [String] { CapabilitiesConsole.evidenceLines(constants) }

        /// "pg 8.11.0".
        public var title: String { version.map { "\(package) \($0)" } ?? package }

        /// How it is known, how far it is called, and what is confirmed.
        public var detail: String {
            var parts = [how == "lock" ? howSaid(how) : "read where it is installed, not in the lock"]
            parts.append("\(count(files, "file", "files")), \(count(calls, "call", "calls"))")
            if let first { parts.append("first at \(CapabilitiesConsole.whereOf(first.file, first.at))") }
            if !confirmed.isEmpty { parts.append("confirmed: \(confirmed.joined(separator: ", "))") }
            return parts.joined(separator: CapabilitiesConsole.dot)
        }

        /// Whether drift can confirm it as it is: the lock records it
        /// and every name the effects are of.
        public var canConfirm: Bool { how == "lock" && recorded && !effects.isEmpty }
    }

    /// A page of `flow.capabilities_review`.
    public struct Review: Decodable, Equatable, Sendable {
        public var offset: Int
        public var unconfirmed: [Unconfirmed]
        public var more: Int

        private enum CodingKeys: String, CodingKey {
            case offset, unconfirmed, more
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            offset = try c.get(.offset, 0)
            let all: [JSONValue] = try c.get(.unconfirmed, [])
            unconfirmed = all.compactMap { try? $0.read(as: Unconfirmed.self) }
            more = try c.get(.more, 0)
        }
    }

    /// The heading of the list: "Not confirmed: 2 packages and 4 more".
    public static func reviewHeading(_ shown: Int, more: Int) -> String {
        let heading = "Not confirmed: \(count(shown, "package", "packages"))"
        return more > 0 ? "\(heading) and \(more) more" : heading
    }

    // MARK: Make This the Sanctioned Way...

    /// What `flow.capability_point` is asked, of the caret in `file`:
    /// by the folder (`workspace`), or by a census that is done.
    public struct PointArguments: Encodable, Equatable, Sendable {
        public var workspace: UInt64?
        public var capabilities: UInt64?
        public var file: String
        public var line: UInt64
        public var column: UInt64

        public init(workspace: UInt64? = nil, capabilities: UInt64? = nil, file: String, line: UInt64, column: UInt64) {
            self.workspace = workspace
            self.capabilities = capabilities
            self.file = file
            self.line = line
            self.column = column
        }

        /// The same place, asked of the census `census`.
        public func of(census: UInt64) -> PointArguments {
            PointArguments(workspace: nil, capabilities: census, file: file, line: line, column: column)
        }
    }

    /// The function pointed at.
    public struct PointedFunction: Decodable, Equatable, Sendable {
        public var file: String
        public var function: String
        public var place: String
        public var at: Flow.Place

        public init(file: String = "", function: String = "", place: String = "", at: Flow.Place = CapabilitiesConsole.nowhere) {
            self.file = file
            self.function = function
            self.place = place
            self.at = at
        }

        private enum CodingKeys: String, CodingKey {
            case file, function, place, at
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            file = try c.get(.file, "")
            function = try c.get(.function, "")
            place = try c.get(.place, "")
            at = try c.place(.at) ?? CapabilitiesConsole.nowhere
        }
    }

    /// A function's shape, as its fingerprint says it.
    public struct Shape: Decodable, Equatable, Sendable {
        public var parameters: [String] = []
        public var returns = false
        public var isAsync = false

        public init() {}

        private enum CodingKeys: String, CodingKey {
            case parameters, returns
            case isAsync = "async"
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            parameters = try c.get(.parameters, [])
            returns = try c.get(.returns, false)
            isAsync = try c.get(.isAsync, false)
        }
    }

    /// A function's fingerprint, as far as it is shown.
    public struct Print: Decodable, Equatable, Sendable {
        public var effectsSure: [String] = []
        public var effectsUnsure: [String] = []
        public var shape = Shape()
        public var tokens = 0
        public var id = ""

        public init() {}

        private enum CodingKeys: String, CodingKey {
            case effectsSure, effectsUnsure, shape, tokens, id
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            effectsSure = try c.get(.effectsSure, [])
            effectsUnsure = try c.get(.effectsUnsure, [])
            shape = try c.get(.shape, Shape())
            tokens = try c.get(.tokens, 0)
            id = try c.get(.id, "")
        }
    }

    /// A way of a capability a function fits, as pointing says it.
    public struct FitWay: Decodable, Equatable, Sendable {
        public var place: String
        public var sanctioned: Bool

        private enum CodingKeys: String, CodingKey {
            case place, sanctioned
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            place = try c.get(.place, "")
            sanctioned = try c.get(.sanctioned, false)
        }
    }

    /// A capability a function's effects fit.
    public struct Fit: Decodable, Equatable, Sendable {
        public var name: String
        public var title: String
        public var quiet: Bool
        public var sure: Bool
        public var waysTotal: Int
        public var ways: [FitWay]

        private enum CodingKeys: String, CodingKey {
            case name, title, quiet, sure, waysTotal, ways
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            name = try c.decode(String.self, forKey: .name)
            title = try c.get(.title, "")
            quiet = try c.get(.quiet, false)
            sure = try c.get(.sure, false)
            waysTotal = try c.get(.waysTotal, 0)
            ways = try c.get(.ways, [])
        }

        /// What a person calls it.
        public var called: String { title.isEmpty ? name : title }
    }

    /// What `flow.capability_point` says.
    public struct Pointed: Decodable, Equatable, Sendable {
        /// The census it is of, or the one to wait for.
        public var capabilities: UInt64
        public var done: Bool
        public var started: Bool
        public var function: PointedFunction
        public var fingerprint: Print
        public var trivial: Bool
        public var fits: [Fit]
        public var namedBy: [String]
        public var lookalikes: [Lookalike]
        public var more: Int

        private enum CodingKeys: String, CodingKey {
            case capabilities, done, started, function, fingerprint, trivial, fits, namedBy, lookalikes, more
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            capabilities = try c.get(.capabilities, 0)
            done = try c.get(.done, false)
            started = try c.get(.started, false)
            function = try c.get(.function, PointedFunction())
            fingerprint = try c.get(.fingerprint, Print())
            trivial = try c.get(.trivial, false)
            fits = try c.get(.fits, [])
            namedBy = try c.get(.namedBy, [])
            let values: [JSONValue] = try c.get(.lookalikes, [])
            lookalikes = values.compactMap { try? $0.read(as: Lookalike.self) }
            more = try c.get(.more, 0)
        }

        /// The capability it would be sanctioned in, as
        /// `flow.capability_define` chooses: the first it fits that is
        /// not quiet.
        public var fit: Fit? { fits.first { !$0.quiet } }

        /// What is offered for it.
        public func offer() -> Offer {
            let name = function.function
            let shape = fingerprint.shape
            var looks = ["\(name)(\(shape.parameters.joined(separator: ", ")))"]
            if shape.isAsync { looks.append("async") }
            looks.append(shape.returns ? "hands a value back" : "hands nothing back")
            let effects = fingerprint.effectsSure + fingerprint.effectsUnsure.map { "\($0) (not sure)" }
            looks.append(effects.isEmpty ? "reaches no effect" : "reaches \(effects.joined(separator: ", "))")
            let lookalikesHeading: String
            if trivial {
                lookalikesHeading = "Too small to compare: a function this short has no look-alikes"
            } else if lookalikes.isEmpty {
                lookalikesHeading = "Nothing in the folder looks like it"
            } else {
                var said = "Looks like it: \(count(lookalikes.count, "function", "functions"))"
                if more > 0 { said += " and \(more) more" }
                lookalikesHeading = said + ". Suggestions only: never counted, never blocking"
            }
            var fits = self.fits.map { fit in
                "Its effects fit \(fit.called) (\(count(fit.waysTotal, "way", "ways"))\(fit.sure ? "" : ", not sure"))"
                    + (fit.quiet ? ": everywhere by nature, not offered" : "")
            }
            if !namedBy.isEmpty { fits.append("Already named by \(namedBy.joined(separator: ", "))") }
            return Offer(
                heading: "Make \(name) the Standard Way", looks: looks.joined(separator: CapabilitiesConsole.dot),
                lookalikesHeading: lookalikesHeading, lookalikes: lookalikes, fits: fits, fit: fit,
                name: CapabilitiesConsole.nameOf(name) ?? ""
            )
        }

        /// What `flow.capability_define` is asked to make it the
        /// sanctioned way: of the capability it fits (`new` false, `name`
        /// that capability's), or of a capability of the folder's own
        /// called `name`, with `title` and `does` where said.
        public func defineArguments(workspace: UInt64, name: String, title: String, does: String, new: Bool) -> DefineArguments {
            let title = title.trimmingCharacters(in: .whitespacesAndNewlines)
            let does = does.trimmingCharacters(in: .whitespacesAndNewlines)
            return DefineArguments(
                workspace: workspace, capabilities: capabilities, name: name, title: title.isEmpty ? nil : title,
                does: does.isEmpty ? nil : does, file: function.file, function: function.function, new: new
            )
        }
    }

    /// What `flow.capability_define` takes.
    public struct DefineArguments: Encodable, Equatable, Sendable {
        public var workspace: UInt64
        public var capabilities: UInt64
        public var name: String
        public var title: String?
        public var does: String?
        public var file: String
        public var function: String
        public var new: Bool
    }

    /// What Make This the Sanctioned Way... offers for a function.
    public struct Offer: Equatable, Sendable {
        /// "Make round_money the Sanctioned Way".
        public var heading: String
        /// What the function looks like.
        public var looks: String
        /// What is like it, first: "Looks like it: 2 functions".
        public var lookalikesHeading: String
        public var lookalikes: [Lookalike]
        /// What it fits, and whether a capability names it already.
        public var fits: [String]
        /// The capability it would be sanctioned in, where its effects
        /// fit one that is not quiet: the engine's own choice.
        public var fit: Fit?
        /// What a capability of its own would be called, to start from.
        public var name: String
    }

    /// The words a function's name is made of, in lower case:
    /// `roundMoney` and `round_money` are "round money".
    static func wordsOf(_ name: String) -> [String] {
        let last = name.split(omittingEmptySubsequences: false, whereSeparator: { $0 == "." || $0 == ":" }).last.map(String.init) ?? name
        var words: [String] = []
        var word = ""
        var previousLower = false
        for character in last {
            guard character.isLetter || character.isNumber else {
                if !word.isEmpty {
                    words.append(word)
                    word = ""
                }
                previousLower = false
                continue
            }
            if character.isUppercase, previousLower, !word.isEmpty {
                words.append(word)
                word = ""
            }
            previousLower = character.isLowercase || (character.isASCII && character.isNumber)
            word += character.lowercased()
        }
        if !word.isEmpty { words.append(word) }
        return words
    }

    /// A capability's name from words: lower-case words with hyphens
    /// between, as the engine takes it. Nil where nothing is left.
    public static func nameOf(_ words: String) -> String? {
        let name = wordsOf(words).joined(separator: "-")
        return name.isEmpty ? nil : name
    }

    /// What a capability of the folder's own is called by a person,
    /// from their words: "money rounding" is "Money rounding".
    public static func titleOf(_ words: String) -> String {
        let words = words.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let first = words.first else { return "" }
        return first.uppercased() + words.dropFirst()
    }

    /// What is said once `flow.capability_define` answered.
    public static func definedSaid(_ answer: JSONValue) -> String {
        func text(_ key: String) -> String { answer[key]?.string ?? "" }
        let place = text("place")
        let capability = text("capability")
        var said = switch text("did") {
        case "defined":
            "\(place) is the standard way of \(capability), a capability of the folder's own, by its fingerprint \(text("fingerprint"))"
        case "pointed": "\(place) is pointed at in \(capability), which the folder had"
        default: "\(place) is the standard way of \(capability)"
        }
        if answer["written"]?.bool == false { said += ". It was so already" }
        said += ". Nothing is enforced yet: Make This the Standard in Capabilities enforces it"
        if waitsForSeal(answer) { said += ". It waits for sign-off" }
        return said
    }
}

// MARK: What a check says of a capability's break

extension ArchRules {
    /// A way to do a capability its requirement sanctions, as a break
    /// says it.
    public struct Use: Decodable, Equatable, Sendable {
        public var place: String
        /// What to call, as code writes it: `app.net.client.request`.
        public var said: String
        public var file: String?
        /// The line its name is on, from 1.
        public var line: Int?

        private enum CodingKeys: String, CodingKey {
            case place, said, file, line
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            place = try c.get(.place, "")
            said = try c.get(.said, "")
            file = try c.decodeIfPresent(String.self, forKey: .file)
            line = try c.decodeIfPresent(Int.self, forKey: .line)
        }

        /// What to call, and where it is defined if that is known.
        public var lineSaid: String {
            if let file, let line { return "\(said), defined at \(file):\(line)" }
            return said
        }
    }

    /// What `arch.poll` says of a call that carries a capability outside
    /// its places (docs/flow.md, "Only here", over a capability).
    public struct CapabilityBreak: Decodable, Equatable, Sendable {
        /// The capability, by its name: `http`.
        public var capability: String
        public var title: String
        /// What is called, to show.
        public var shown: String
        public var onlyIn: [String]
        /// The door or the package's name it goes out by.
        public var door: String
        /// How drift knows the call carries it, in words.
        public var why: String
        public var holds: Bool
        public var uses: [Use]
        public var unrecordedPackage: String?
        /// For a call that would break the requirement once a person
        /// confirmed what its package reaches: what to confirm. It does
        /// not block.
        public var unconfirmed: Waiting?
        /// Of a place where the door is named and not called
        /// (docs/capabilities.md, "Mentions of a door"): what kind of
        /// mention it is. Nil of a call, and of what a drift from
        /// before mentions says.
        public var mention: String?

        private enum CodingKeys: String, CodingKey {
            case capability, title, shown, onlyIn, door, why, holds, unrecordedPackage, unconfirmed, mention
            case uses = "use"
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            capability = try c.get(.capability, "")
            title = try c.get(.title, "")
            shown = try c.get(.shown, "")
            onlyIn = try c.get(.onlyIn, [])
            door = try c.get(.door, "")
            why = try c.get(.why, "")
            holds = try c.get(.holds, false)
            uses = try c.get(.uses, [])
            unrecordedPackage = try c.decodeIfPresent(String.self, forKey: .unrecordedPackage)
            unconfirmed = try c.decodeIfPresent(Waiting.self, forKey: .unconfirmed)
            mention = try c.decodeIfPresent(String.self, forKey: .mention)
        }

        /// What is done with what is named, as the break says it: "is
        /// called here" of a call, and of a mention what its kind says,
        /// in the engine's words (`MentionKind::done`) and drift for
        /// Linux's. A kind this drift does not know says what a call
        /// says.
        var done: String {
            switch mention {
            case "door": "is named here"
            case "holder", "member": "is handed on here"
            case "made": "is made here"
            case "imported": "is imported here"
            case "loaded": "is taken in here"
            case "hidden": "hides what it reaches here"
            default: "is called here"
            }
        }

        /// The three lines `drift check` says under such a break:
        /// `breaks:`, `why:` and `use:`; for one that waits for a
        /// confirmation, `not confirmed:`, `why:` and `run:`.
        public var lines: [String] {
            if let unconfirmed {
                var lines = ["not confirmed: \(shown.isEmpty ? door : shown) \(unconfirmed.would(capability))", "why:    \(why)"]
                if !unconfirmed.command.isEmpty { lines.append("run:    \(unconfirmed.command)") }
                return lines
            }
            let breaks = unrecordedPackage.map { "unrecorded package \($0): .drift/effects.lock does not say what it does" }
                ?? "\(capability) (\(title)): \(shown) \(done), outside \(onlyIn.joined(separator: ", "))"
            let uses = unrecordedPackage != nil
                ? "run drift capabilities sync, and sign off what it writes"
                : self.uses.map(\.lineSaid).joined(separator: "; or ")
            var lines = ["breaks: \(breaks)", "why:    \(why)"]
            if !uses.isEmpty { lines.append("use:    \(uses)") }
            return lines
        }
    }

    /// What a call waits for before it blocks: a person's confirmation
    /// of what drift read of its package.
    public struct Waiting: Decodable, Equatable, Sendable {
        public var package: String
        /// The effects to confirm, by their exact names. Empty where what
        /// the call reaches is confirmed already and the lock does not
        /// record the name called.
        public var effects: [String]
        /// Whether `.drift/effects.lock` records the name called.
        public var recorded: Bool
        /// What to run: `drift capabilities confirm pg db`.
        public var command: String

        private enum CodingKeys: String, CodingKey {
            case package, effects, recorded, command
        }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            package = try c.get(.package, "")
            effects = try c.get(.effects, [])
            recorded = try c.get(.recorded, false)
            command = try c.get(.command, "")
        }

        /// "would break 'http' if octokit net.http were confirmed", as
        /// `drift check` says it.
        public func would(_ capability: String) -> String {
            effects.isEmpty
                ? "would break '\(capability)' once .drift/effects.lock records what it calls of \(package)"
                : "would break '\(capability)' if \(package) \(effects.joined(separator: " and ")) were confirmed"
        }
    }

    /// What `progress` says under a problem at `line` and `column` in
    /// `file` (from the folder's root): for a call that carries a
    /// capability where it may not be, the `breaks:`, `why:` and `use:`
    /// lines; nothing for any other.
    public static func capabilityLines(_ progress: Progress, file: String, line: UInt64, column: UInt64) -> [String] {
        let here = progress.broken.filter { $0.file == file && $0.at.line == line && $0.at.column == column }
        if let lines = here.lazy.compactMap(\.capability).first?.lines { return lines }
        return here.lazy.compactMap(\.package).first?.lines ?? []
    }

    /// A dependency a manifest lists that the lock does not record,
    /// where the folder holds new packages (docs/flow.md, New packages).
    public struct PackageBreak: Decodable, Equatable, Sendable {
        public var language: String
        public var name: String

        public init(language: String, name: String) {
            self.language = language
            self.name = name
        }

        /// The lines said under it: `breaks:` and `use:`.
        public var lines: [String] {
            [
                "breaks: new package \(name)\(language.isEmpty ? "" : " (\(language))"): .drift/effects.lock does not record it",
                "use:    drift capabilities sync records it where it is installed; drift capabilities record \(name) --none, where it is not",
            ]
        }
    }
}

// MARK: Asking the engine

extension Workspace {
    private struct CapsFolder: Encodable { var workspace: UInt64 }
    private struct CapsCensus: Encodable { var capabilities: UInt64 }
    private struct CapsPackages: Encodable { var packages: UInt64 }
    private struct CapsSummary: Encodable { var summary: UInt64 }

    /// Sets a census over the folder's capabilities going
    /// (`flow.capabilities_start`), in place of any it had. Its number.
    public func startCapabilities() throws(EngineError) -> UInt64 {
        struct Started: Decodable { var capabilities: UInt64 }
        let started: Started = try session.run(.flowCapabilitiesStart, CapsFolder(workspace: id))
        return started.capabilities
    }

    /// How the census is getting on, and what it found once done; or a
    /// page of one capability's ways, as `arguments` ask.
    public func pollCapabilities(_ arguments: CapabilitiesConsole.PollArguments) throws(EngineError) -> CapabilitiesConsole.Census {
        try session.run(.flowCapabilitiesPoll, arguments)
    }

    /// Calls the census off.
    public func cancelCapabilities(_ census: UInt64) {
        _ = try? session.run(.flowCapabilitiesCancel, CapsCensus(capabilities: census), as: Nothing.self)
    }

    /// Does not return until the census is over. For tests.
    public func waitForCapabilities(_ census: UInt64) throws(EngineError) {
        let _: Nothing = try session.run(.flowCapabilitiesWait, CapsCensus(capabilities: census))
    }

    private struct CapsChoice: Encodable {
        var capabilities: UInt64
        var capability: String
        var sanctioned: [String]
        var freeze: [String]?
        var accept: Bool?
        var by: String?
    }

    /// What making `sanctioned` the one way of `capability` would write
    /// and break (`flow.capabilities_propose`). Nothing is written.
    public func proposeCapability(census: UInt64, capability: String, sanctioned: [String]) throws(EngineError) -> CapabilitiesConsole.Proposal {
        try session.run(.flowCapabilitiesPropose, CapsChoice(capabilities: census, capability: capability, sanctioned: sanctioned))
    }

    /// Makes `sanctioned` the one way of `capability`, and accepts what
    /// breaks it today as debt, by `by` (`flow.capabilities_promote`).
    public func promoteCapability(census: UInt64, capability: String, sanctioned: [String], by: String, freeze: [String] = []) throws(EngineError) -> JSONValue {
        try session.run(
            .flowCapabilitiesPromote,
            CapsChoice(capabilities: census, capability: capability, sanctioned: sanctioned, freeze: freeze, accept: true, by: by)
        )
    }

    /// Claims `package` for `capability` (`flow.capabilities_claim`): its
    /// calls carry the capability from the next read on.
    public func claimPackage(census: UInt64, package: String, capability: String) throws(EngineError) -> JSONValue {
        struct Arguments: Encodable {
            var capabilities: UInt64
            var package: String
            var capability: String
        }
        return try session.run(.flowCapabilitiesClaim, Arguments(capabilities: census, package: package, capability: capability))
    }

    /// Holds `capability` to one way no more (`flow.capabilities_demote`).
    /// Confirm, or Unconfirm, what drift read of a package
    /// (`flow.capabilities_confirm`, `flow.capabilities_unconfirm`).
    public func confirmPackage(_ package: String, language: String?, effects: [String]? = nil, confirm: Bool) throws(EngineError) -> JSONValue {
        let arguments = CapabilitiesConsole.ConfirmArguments(workspace: id, package: package, language: language, effects: effects)
        return try session.run(confirm ? .flowCapabilitiesConfirm : .flowCapabilitiesUnconfirm, arguments)
    }

    /// A further page of the packages waiting for a person
    /// (`flow.capabilities_review`).
    public func reviewPackages(census: UInt64, offset: Int, limit: Int = 20) throws(EngineError) -> CapabilitiesConsole.Review {
        struct Arguments: Encodable {
            var capabilities: UInt64
            var offset: Int
            var limit: Int
        }
        return try session.run(.flowCapabilitiesReview, Arguments(capabilities: census, offset: offset, limit: limit))
    }

    public func demoteCapability(_ capability: String) throws(EngineError) -> JSONValue {
        struct Arguments: Encodable {
            var workspace: UInt64
            var capability: String
        }
        return try session.run(.flowCapabilitiesDemote, Arguments(workspace: id, capability: capability))
    }

    /// Sets a read of the folder's packages going (`flow.packages_start`).
    /// Its number.
    /// Read as for the lock (`recording`): what the manifests list is
    /// read too, so that Record in the Lock records it as sync does.
    public func startPackages() throws(EngineError) -> UInt64 {
        struct Arguments: Encodable {
            var workspace: UInt64
            var recording: Bool
        }
        struct Started: Decodable { var packages: UInt64 }
        let started: Started = try session.run(.flowPackagesStart, Arguments(workspace: id, recording: true))
        return started.packages
    }

    /// Record as None (`flow.capabilities_record`): a person's word in
    /// the lock that a dependency drift cannot read reaches nothing.
    public func recordNone(_ one: CapabilitiesConsole.NotRecorded) throws(EngineError) -> JSONValue {
        try session.run(.flowCapabilitiesRecord, CapabilitiesConsole.RecordNoneArguments(workspace: id, one))
    }

    /// How the read of the packages is getting on, and what it found.
    public func pollPackages(_ packages: UInt64) throws(EngineError) -> CapabilitiesConsole.Packages {
        try session.run(.flowPackagesPoll, CapsPackages(packages: packages))
    }

    /// Calls the read of the packages off.
    public func cancelPackages(_ packages: UInt64) {
        _ = try? session.run(.flowPackagesCancel, CapsPackages(packages: packages), as: Nothing.self)
    }

    /// Writes the folder's effects lock from the read `packages`
    /// (`flow.lock_write`), or only says what would change.
    public func writeLock(packages: UInt64, dryRun: Bool) throws(EngineError) -> JSONValue {
        struct Arguments: Encodable {
            var workspace: UInt64
            var packages: UInt64
            var dryRun: Bool
        }
        return try session.run(.flowLockWrite, Arguments(workspace: id, packages: packages, dryRun: dryRun))
    }

    /// What the function at a place looks like, and what is like it
    /// (`flow.capability_point`).
    public func pointCapability(_ arguments: CapabilitiesConsole.PointArguments) throws(EngineError) -> CapabilitiesConsole.Pointed {
        try session.run(.flowCapabilityPoint, arguments)
    }

    /// Makes a function the sanctioned way (`flow.capability_define`).
    public func defineCapability(_ arguments: CapabilitiesConsole.DefineArguments) throws(EngineError) -> JSONValue {
        try session.run(.flowCapabilityDefine, arguments)
    }

    /// Sets the folder's effect summaries going (`flow.summary_start`).
    /// Its number.
    public func startSummary() throws(EngineError) -> UInt64 {
        struct Started: Decodable { var summary: UInt64 }
        let started: Started = try session.run(.flowSummaryStart, CapsFolder(workspace: id))
        return started.summary
    }

    /// Whether the summaries are done, and whether they were called off.
    public func summaryDone(_ summary: UInt64) throws(EngineError) -> (done: Bool, cancelled: Bool) {
        struct Arguments: Encodable {
            var summary: UInt64
            var limit: Int
        }
        struct Polled: Decodable {
            var done: Bool?
            var cancelled: Bool?
        }
        let polled: Polled = try session.run(.flowSummaryPoll, Arguments(summary: summary, limit: 1))
        return (polled.done ?? false, polled.cancelled ?? false)
    }

    /// Calls the summaries off.
    public func cancelSummary(_ summary: UInt64) {
        _ = try? session.run(.flowSummaryCancel, CapsSummary(summary: summary), as: Nothing.self)
    }

    /// Why the place at `line` and `column` of `file` has the effects it
    /// has (`flow.why`), from summaries that are done.
    public func why(summary: UInt64, file: String, line: UInt64, column: UInt64) throws(EngineError) -> CapabilitiesConsole.Why {
        struct Arguments: Encodable {
            var summary: UInt64
            var file: String
            var line: UInt64
            var column: UInt64
        }
        return try session.run(.flowWhy, Arguments(summary: summary, file: file, line: line, column: column))
    }
}

extension EditorDocument {
    /// The effect sites of the document as it stands (`flow.effects`).
    public func effects() throws(EngineError) -> CapabilitiesConsole.Effects {
        struct Arguments: Encodable { var doc: DocumentID }
        return try session.run(.flowEffects, Arguments(doc: id))
    }
}
