import Foundation

/// A folder's architecture rules as the Settings window changes them:
/// the `[[mark]]` and `[[require]]` entries of its `.drift/flow.toml`
/// (docs/flow.md), read from the text and changed in it.
///
/// Like `FlowRules`, what is here changes the text and nothing else of
/// it. An entry that is changed has the values that changed written
/// over where they are; one that is added goes under the last of its
/// kind; one taken out goes with the blank line that set it off. The
/// file's comments, its order, and whatever else a person wrote in it
/// (a mark's `query`, a rule this does not show) stay as written, so
/// the file can still be kept by hand.
public enum ArchRuleEdit {
    /// A mark: what calls of some names are for.
    public struct Mark: Equatable, Sendable {
        public var name: String
        /// What it is for, in a word: `auth`. A requirement's `through`
        /// names it by this or by its name.
        public var kind: String
        /// The names whose calls are its places.
        public var symbols: [String]
        /// Whether it has a query that finds places too. A query is
        /// written by hand and is not changed here.
        public var hasQuery: Bool

        public init(name: String, kind: String, symbols: [String], hasQuery: Bool = false) {
            self.name = name
            self.kind = kind
            self.symbols = symbols
            self.hasQuery = hasQuery
        }
    }

    /// A requirement of the folder's paths.
    public struct Requirement: Equatable, Sendable {
        public var name: String
        /// The sources it is about: a rule's kind or its name, or `*`.
        public var from: String
        /// The sinks it is about, the same.
        public var to: String
        /// The marks a path is to pass. Nil: no path may go at all.
        public var through: String?
        /// What to say where it is broken, if not what drift says.
        public var message: String?

        public init(name: String, from: String, to: String, through: String? = nil, message: String? = nil) {
            self.name = name
            self.from = from
            self.to = to
            self.through = through
            self.message = message
        }
    }

    /// One change to the entries. An entry is known by what it says
    /// (`was`), not by where it is, so that a change made in the window
    /// is made to the same entry of a file that was edited by hand
    /// meanwhile; if the file no longer has it, nothing is changed.
    public enum Change: Equatable, Sendable {
        case addMark(Mark)
        case changeMark(was: Mark, to: Mark)
        case removeMark(Mark)
        case addRequirement(Requirement)
        case changeRequirement(was: Requirement, to: Requirement)
        case removeRequirement(Requirement)
    }

    // MARK: Reading

    private enum Table: String {
        case mark = "[[mark]]"
        case require = "[[require]]"
        case source = "[[source]]"
        case sink = "[[sink]]"
    }

    /// An entry as it is written: the lines it takes up, from its
    /// header to the last line that says something of it.
    private struct Block {
        var table: Table
        var lines: Range<Int>
    }

    private static func blocks(in lines: [Substring]) -> [Block] {
        let headers = FlowRules.headers(in: lines)
        return headers.enumerated().compactMap { index, start in
            let header = lines[start].filter { $0 != " " && $0 != "\t" }
            guard let table = [Table.mark, .require, .source, .sink].first(where: { header.hasPrefix($0.rawValue) }) else {
                return nil
            }
            // Comments and blank lines under it and over the next may
            // be about the next.
            var end = index + 1 < headers.count ? headers[index + 1] : lines.count
            while end > start + 1, FlowRules.isBlank(lines[end - 1]) || FlowRules.isComment(lines[end - 1]) { end -= 1 }
            return Block(table: table, lines: start..<end)
        }
    }

    /// What an entry says of itself, under its header.
    private static func body(of block: Block, in lines: [Substring]) -> String {
        lines[block.lines].dropFirst().joined(separator: "\n")
    }

    private static func string(_ value: TOMLValue?) -> String? {
        if case let .string(text)? = value { text } else { nil }
    }

    private static func mark(_ block: Block, in lines: [Substring]) -> Mark {
        let said = TOMLDocument.parse(body(of: block, in: lines))
        var symbols: [String] = []
        if case let .array(values)? = said["symbols"] { symbols = values.compactMap { string($0) } }
        // A query is a string over several lines, which is not read
        // as a value: it is there if its key is.
        let hasQuery = lines[block.lines].dropFirst().contains { line in
            let from = line.drop { $0 == " " || $0 == "\t" }
            return from.hasPrefix("query") && from.dropFirst(5).drop { $0 == " " || $0 == "\t" }.first == "="
        }
        return Mark(name: string(said["name"]) ?? "", kind: string(said["kind"]) ?? "", symbols: symbols, hasQuery: hasQuery)
    }

    private static func requirement(_ block: Block, in lines: [Substring]) -> Requirement {
        let said = TOMLDocument.parse(body(of: block, in: lines))
        return Requirement(
            name: string(said["name"]) ?? "", from: string(said["from"]) ?? "", to: string(said["to"]) ?? "",
            through: string(said["through"]), message: string(said["message"])
        )
    }

    /// The marks in `text`, in the order they are written.
    public static func marks(in text: String) -> [Mark] {
        let lines = FlowRules.lines(of: text)
        return blocks(in: lines).filter { $0.table == .mark }.map { mark($0, in: lines) }
    }

    /// The requirements in `text`, in the order they are written.
    public static func requirements(in text: String) -> [Requirement] {
        let lines = FlowRules.lines(of: text)
        return blocks(in: lines).filter { $0.table == .require }.map { requirement($0, in: lines) }
    }

    // MARK: Changing

    /// `text` with `change` made. The same text if the entry it is a
    /// change to is not there.
    public static func making(_ change: Change, in text: String) -> String {
        var lines = FlowRules.lines(of: text)
        let blocks = blocks(in: lines)
        func found(_ table: Table, _ matches: (Block) -> Bool) -> Block? {
            blocks.first { $0.table == table && matches($0) }
        }
        switch change {
        case let .addMark(mark):
            add(written(mark), as: .mark, to: &lines, among: blocks)
        case let .addRequirement(requirement):
            add(written(requirement), as: .require, to: &lines, among: blocks)
        case let .removeMark(mark):
            guard let block = found(.mark, { self.mark($0, in: lines) == mark }) else { return text }
            FlowRules.take(block.lines, outOf: &lines)
        case let .removeRequirement(requirement):
            guard let block = found(.require, { self.requirement($0, in: lines) == requirement }) else { return text }
            FlowRules.take(block.lines, outOf: &lines)
        case let .changeMark(was, to):
            guard let block = found(.mark, { self.mark($0, in: lines) == was }) else { return text }
            var values: [(String, TOMLValue?)] = []
            if to.name != was.name { values.append(("name", .string(to.name))) }
            if to.kind != was.kind { values.append(("kind", .string(to.kind))) }
            if to.symbols != was.symbols {
                // A mark with a query needs no names; one without is
                // left saying it has none, which is said as a problem.
                values.append(("symbols", to.symbols.isEmpty && was.hasQuery ? nil : .array(to.symbols.map(TOMLValue.string))))
            }
            set(values, in: block, of: &lines)
        case let .changeRequirement(was, to):
            guard let block = found(.require, { self.requirement($0, in: lines) == was }) else { return text }
            var values: [(String, TOMLValue?)] = []
            if to.name != was.name { values.append(("name", .string(to.name))) }
            if to.from != was.from { values.append(("from", .string(to.from))) }
            if to.to != was.to { values.append(("to", .string(to.to))) }
            if to.through != was.through { values.append(("through", to.through.map(TOMLValue.string))) }
            if to.message != was.message { values.append(("message", to.message.map(TOMLValue.string))) }
            set(values, in: block, of: &lines)
        }
        return FlowRules.joined(lines.map(String.init), as: text)
    }

    /// Writes `values` in the entry that is `block`: each over the
    /// value that is there, or under the entry's last line, or, given
    /// nil, taken out.
    private static func set(_ values: [(String, TOMLValue?)], in block: Block, of lines: inout [Substring]) {
        var body = body(of: block, in: lines)
        for (key, value) in values { body = TOMLEdit.set(key, to: value, in: body) }
        var written = FlowRules.lines(of: body)
        while written.last.map(FlowRules.isBlank) == true { written.removeLast() }
        lines.replaceSubrange((block.lines.lowerBound + 1)..<block.lines.upperBound, with: written)
    }

    /// Puts an entry under the last of its kind, or at the file's end,
    /// set off by a blank line.
    private static func add(_ entry: [String], as table: Table, to lines: inout [Substring], among blocks: [Block]) {
        let entry = entry.map { Substring($0) }
        if let last = blocks.last(where: { $0.table == table }) {
            lines.insert(contentsOf: [""] + entry, at: last.lines.upperBound)
            return
        }
        while lines.last.map(FlowRules.isBlank) == true { lines.removeLast() }
        if !lines.isEmpty { lines.append("") }
        lines.append(contentsOf: entry)
    }

    private static func written(_ mark: Mark) -> [String] {
        [
            Table.mark.rawValue,
            "name = " + TOMLValue.string(mark.name).written,
            "kind = " + TOMLValue.string(mark.kind).written,
            "symbols = " + TOMLValue.array(mark.symbols.map(TOMLValue.string)).written,
        ]
    }

    private static func written(_ requirement: Requirement) -> [String] {
        var lines = [
            Table.require.rawValue,
            "name = " + TOMLValue.string(requirement.name).written,
            "from = " + TOMLValue.string(requirement.from).written,
            "to = " + TOMLValue.string(requirement.to).written,
        ]
        if let through = requirement.through { lines.append("through = " + TOMLValue.string(through).written) }
        if let message = requirement.message { lines.append("message = " + TOMLValue.string(message).written) }
        return lines
    }

    // MARK: What cannot be written

    /// What is wrong with the marks and requirements of `text`, each in
    /// a line: what the engine would refuse the whole file for, and
    /// with it every rule the folder has. Nothing is said of the rest
    /// of the file.
    public static func problems(in text: String) -> [String] {
        var problems: [String] = []
        for mark in marks(in: text) {
            let name = mark.name.trimmingCharacters(in: .whitespaces)
            if name.isEmpty {
                problems.append("A mark has no name.")
            } else if mark.kind.trimmingCharacters(in: .whitespaces).isEmpty {
                problems.append("The mark \"\(name)\" does not say what it is for.")
            } else if mark.symbols.isEmpty, !mark.hasQuery {
                problems.append("The mark \"\(name)\" names nothing to call: give it a name, as require_login.")
            }
        }
        var seen: [String] = []
        for requirement in requirements(in: text) {
            let name = requirement.name.trimmingCharacters(in: .whitespaces)
            if name.isEmpty {
                problems.append("A requirement has no name.")
                continue
            }
            if seen.contains(name) {
                problems.append("Two requirements are called \"\(name)\".")
            }
            seen.append(name)
            if requirement.from.isEmpty { problems.append("The requirement \"\(name)\" does not say where from.") }
            if requirement.to.isEmpty { problems.append("The requirement \"\(name)\" does not say where to.") }
            if requirement.through == "" { problems.append("The requirement \"\(name)\" passes a mark with no name.") }
        }
        return problems
    }

    // MARK: What can be chosen

    /// What a requirement's `from`, `to`, and `through` can be chosen
    /// from: for each, the kinds there are, then the names of the
    /// rules, both in the order of the alphabet.
    public struct Choices: Equatable, Sendable {
        public struct Named: Equatable, Sendable {
            public var kinds: [String]
            public var names: [String]

            public init(kinds: [String], names: [String]) {
                self.kinds = kinds
                self.names = names
            }
        }

        public var sources: Named
        public var sinks: Named
        public var marks: Named
    }

    /// The kinds the packs use, for a folder whose catalog is not at
    /// hand (docs/flow.md).
    static let packSources = ["argv", "browser", "environment", "file", "input", "request"]
    static let packSinks = ["command", "deserialize", "eval", "outbound", "path", "sql", "template"]

    /// The choices for a folder: what its catalog looks for (`flow.catalog`),
    /// or the packs' kinds if there is none to ask, with what `text`,
    /// the folder's own rules as they would be, adds: a mark that waits
    /// for Apply can be chosen already.
    public static func choices(catalog: Flow.Catalog?, text: String) -> Choices {
        let lines = FlowRules.lines(of: text)
        let blocks = blocks(in: lines)
        func own(_ table: Table) -> [(name: String, kind: String)] {
            blocks.filter { $0.table == table }.map {
                let mark = mark($0, in: lines)
                return (mark.name, mark.kind)
            }
        }
        func named(_ rules: [(name: String, kind: String)], standard: [String]) -> Choices.Named {
            let kinds = Set(rules.map(\.kind) + standard).subtracting([""])
            let names = Set(rules.map(\.name)).subtracting(kinds).subtracting([""])
            return Choices.Named(kinds: kinds.sorted(), names: names.sorted())
        }
        func known(_ rules: (Flow.Language) -> [Flow.Rule]) -> [(name: String, kind: String)] {
            (catalog?.languages ?? []).flatMap(rules).map { ($0.name, $0.kind) }
        }
        return Choices(
            sources: named(known(\.sources) + own(.source), standard: catalog == nil ? packSources : []),
            sinks: named(known(\.sinks) + own(.sink), standard: catalog == nil ? packSinks : []),
            marks: named(known { $0.marks ?? [] } + own(.mark), standard: [])
        )
    }

    /// `base`, or `base` with the first number after it that makes it
    /// a name none of `names` is.
    public static func newName(_ base: String, among names: [String]) -> String {
        guard names.contains(base) else { return base }
        var number = 2
        while names.contains("\(base) \(number)") { number += 1 }
        return "\(base) \(number)"
    }
}
