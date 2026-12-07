import Foundation

/// A folder's own rules for flow, `.drift/flow.toml`, as text that the
/// editor changes: a mark taken back, and a rule switched off or on.
///
/// The engine reads the file and adds marks to it (`flow.mark`). What
/// is here changes the text and nothing else of it: the file's
/// comments, its order, and how it is spaced are a person's, and are
/// left as they are written. Only the rule that is taken out, or the
/// one name in `disable`, is touched.
public enum FlowRules {
    /// Where a folder keeps its own rules, from its root.
    public static let file = ".drift/flow.toml"

    /// The kind a rule has that marking a name made.
    static let marked = "marked"

    /// A rule that marking a name made: what the rule is called, and
    /// whether it is of sources or of sinks.
    public struct Mark: Equatable, Sendable {
        public var rule: String
        public var what: Flow.Mark

        public init(rule: String, what: Flow.Mark) {
            self.rule = rule
            self.what = what
        }

        /// The name that was marked, and where the one definition it
        /// is a mark of is, if it is of one: the rule's name, taken
        /// apart from what the engine adds to it (`run (marked)`,
        /// `run (marked at store/db.py:12)`).
        private var parts: (name: String, place: String?) {
            if rule.hasSuffix(" (marked)") { return (String(rule.dropLast(" (marked)".count)), nil) }
            if rule.hasSuffix(")"), let at = rule.range(of: " (marked at ", options: .backwards) {
                return (String(rule[..<at.lowerBound]), String(rule[at.upperBound...].dropLast()))
            }
            return (rule, nil)
        }

        /// The name that was marked.
        public var name: String { parts.name }

        /// Where the one definition is that the mark is of, as a
        /// person writes it: `store/db.py:12`. Nil for a mark of the
        /// name wherever it is defined.
        public var place: String? { parts.place }
    }

    /// A `disable` that cannot be changed, since it cannot be read:
    /// writing over it would lose what a person meant by it.
    public struct Unreadable: Error, Equatable, CustomStringConvertible {
        public var description: String { "`disable` in \(FlowRules.file) is not a list of names" }
    }

    // MARK: Reading

    /// A rule as it is written: the lines it takes up, from its
    /// `[[source]]` or `[[sink]]` to the last line that says something
    /// of it.
    private struct Block {
        var what: Flow.Mark
        var lines: Range<Int>
    }

    /// The text as lines, each without its ending.
    static func lines(of text: String) -> [Substring] {
        var lines = text.split(omittingEmptySubsequences: false) { $0 == "\n" || $0 == "\r\n" }
        // What follows the last line ending is not a line.
        if lines.last?.isEmpty == true { lines.removeLast() }
        return lines
    }

    static func isBlank(_ line: Substring) -> Bool {
        line.allSatisfy { $0 == " " || $0 == "\t" }
    }

    static func isComment(_ line: Substring) -> Bool {
        line.drop { $0 == " " || $0 == "\t" }.first == "#"
    }

    /// Which lines start a table, and which are inside a string that
    /// goes on over lines, where a line that looks like a table's
    /// start is not one. A query is such a string, and is full of
    /// brackets.
    static func headers(in lines: [Substring]) -> [Int] {
        var headers: [Int] = []
        var inside: String?
        for (number, line) in lines.enumerated() {
            var rest = line
            if let delimiter = inside {
                guard let end = rest.range(of: delimiter) else { continue }
                rest = rest[end.upperBound...]
                inside = nil
            } else if line.drop(while: { $0 == " " || $0 == "\t" }).first == "[" {
                headers.append(number)
                continue
            }
            // Past each string on the line, to see whether one is left
            // open at its end.
            while let first = rest.first {
                if first == "#" { break }
                if rest.hasPrefix("\"\"\"") || rest.hasPrefix("'''") {
                    let delimiter = String(rest.prefix(3))
                    rest = rest.dropFirst(3)
                    if let end = rest.range(of: delimiter) {
                        rest = rest[end.upperBound...]
                    } else {
                        inside = delimiter
                        break
                    }
                } else if first == "\"" || first == "'" {
                    rest = rest.dropFirst()
                    while let character = rest.first, character != first {
                        rest = rest.dropFirst(character == "\\" && first == "\"" ? 2 : 1)
                    }
                    rest = rest.dropFirst()
                } else {
                    rest = rest.dropFirst()
                }
            }
        }
        return headers
    }

    /// The rules written in `lines`.
    private static func blocks(in lines: [Substring]) -> [Block] {
        let headers = headers(in: lines)
        return headers.enumerated().compactMap { index, start in
            let header = lines[start].filter { $0 != " " && $0 != "\t" }
            let what: Flow.Mark
            if header.hasPrefix("[[source]]") {
                what = .source
            } else if header.hasPrefix("[[sink]]") {
                what = .sink
            } else {
                return nil
            }
            // Comments and blank lines under it and over the next may
            // be about the next.
            var end = index + 1 < headers.count ? headers[index + 1] : lines.count
            while end > start + 1, isBlank(lines[end - 1]) || isComment(lines[end - 1]) { end -= 1 }
            return Block(what: what, lines: start..<end)
        }
    }

    /// What a rule says of itself: its keys, read as a file of their
    /// own.
    private static func said(by block: Block, in lines: [Substring]) -> TOMLDocument {
        TOMLDocument.parse(lines[block.lines].dropFirst().joined(separator: "\n"))
    }

    private static func mark(_ block: Block, in lines: [Substring]) -> Mark? {
        let said = said(by: block, in: lines)
        guard said["kind"] == .string(marked), case let .string(rule)? = said["name"] else { return nil }
        return Mark(rule: rule, what: block.what)
    }

    /// The marks in `text`, in the order they are written.
    public static func marks(in text: String) -> [Mark] {
        let lines = lines(of: text)
        return blocks(in: lines).compactMap { mark($0, in: lines) }
    }

    /// The names of the rules `text` switches off.
    public static func disabled(in text: String) -> [String] {
        guard case let .array(values)? = TOMLDocument.parse(text)["disable"] else { return [] }
        return values.compactMap { if case let .string(name) = $0 { name } else { nil } }
    }

    // MARK: Taking a mark back

    /// `text` without the rule that is `mark`. Nil if it has no such
    /// mark.
    public static func removing(_ mark: Mark, from text: String) -> String? {
        var lines = lines(of: text)
        guard let block = blocks(in: lines).first(where: { self.mark($0, in: lines) == mark }) else { return nil }
        take(block.lines, outOf: &lines)
        return joined(lines.map(String.init), as: text)
    }

    /// Takes the lines of a rule out of `lines`, with the blank line
    /// that set it off.
    static func take(_ rule: Range<Int>, outOf lines: inout [Substring]) {
        lines.removeSubrange(rule)
        let at = rule.lowerBound
        if at == 0 {
            while lines.first.map(isBlank) == true { lines.removeFirst() }
        } else if at == lines.count {
            while lines.last.map(isBlank) == true { lines.removeLast() }
        } else if isBlank(lines[at - 1]), isBlank(lines[at]) {
            lines.remove(at: at - 1)
        }
    }

    /// Lines as a file, each with the ending `text` has its lines end
    /// with.
    static func joined(_ lines: [String], as text: String) -> String {
        let ending = text.contains("\r\n") ? "\r\n" : "\n"
        return lines.isEmpty ? "" : lines.joined(separator: ending) + ending
    }

    // MARK: Switching a rule off and on

    /// A name, written as TOML reads it back.
    static func quoted(_ name: String) -> String {
        var written = "\""
        for scalar in name.unicodeScalars {
            switch scalar {
            case "\"": written += "\\\""
            case "\\": written += "\\\\"
            case "\n": written += "\\n"
            case "\t": written += "\\t"
            case "\r": written += "\\r"
            case _ where scalar.value < 0x20 || scalar.value == 0x7F:
                let digits = String(scalar.value, radix: 16, uppercase: true)
                written += "\\u" + String(repeating: "0", count: 4 - digits.count) + digits
            default: written.unicodeScalars.append(scalar)
            }
        }
        return written + "\""
    }

    /// `text` with the rule called `rule` switched off, or on: its
    /// name in the file's `disable`, or out of it. The same text if it
    /// is so already.
    public static func setting(_ rule: String, off: Bool, in text: String) throws(Unreadable) -> String {
        let lines = lines(of: text)
        let top = headers(in: lines).first ?? lines.count
        // The line `disable` is written on, if it is written.
        let written = lines[..<top].firstIndex { line in
            let from = line.drop { $0 == " " || $0 == "\t" }
            guard let key = ["disable", "\"disable\"", "'disable'"].first(where: from.hasPrefix) else { return false }
            return from.dropFirst(key.count).drop { $0 == " " || $0 == "\t" }.first == "="
        }
        guard let written else {
            return off ? joined(adding(disable: rule, to: lines, above: top), as: text) : text
        }
        let document = TOMLDocument.parse(text)
        guard let entry = document.entries.first(where: { $0.path == "disable" }), entry.line == written + 1,
              case let .array(values) = entry.value
        else { throw Unreadable() }
        var names: [String] = []
        for value in values {
            guard case let .string(name) = value else { throw Unreadable() }
            names.append(name)
        }
        guard names.contains(rule) != off else { return text }
        guard let list = NameList(text: text, line: written, count: names.count) else { throw Unreadable() }
        return off ? list.adding(quoted(rule)) : list.removing(at: names.firstIndex(of: rule) ?? 0)
    }

    /// `lines` with a `disable` of one name, above the first table:
    /// a key of the file itself has to be written before any table.
    private static func adding(disable rule: String, to lines: [Substring], above top: Int) -> [String] {
        var lines = lines.map(String.init)
        // Above the comment that is the first rule's, too.
        var at = top
        if top < lines.count {
            while at > 0, isComment(Substring(lines[at - 1])) { at -= 1 }
        }
        var added = ["disable = [\(quoted(rule))]"]
        // Set off from a comment over it, which is about something
        // else, and from what follows.
        if at > 0, isComment(Substring(lines[at - 1])) { added.insert("", at: 0) }
        if at < lines.count, !isBlank(Substring(lines[at])) { added.append("") }
        lines.insert(contentsOf: added, at: at)
        return lines
    }
}

/// The names of a `disable` as they are written: where each is in the
/// text, so that one can be taken out, or one put in after the last,
/// with nothing else moved.
private struct NameList {
    let text: String
    /// Where the list's `[` is, and its `]`.
    private var opening: String.Index
    private var closing: String.Index
    /// Where each name is, quotes and all.
    private var names: [Range<String.Index>] = []

    /// Reads the list that starts on line `line` of `text`, which is
    /// known to hold `count` names. Nil if that is not what is found.
    init?(text: String, line: Int, count: Int) {
        self.text = text
        var at = text.startIndex
        for _ in 0..<line {
            guard let end = text[at...].firstIndex(where: \.isNewline) else { return nil }
            at = text.index(after: end)
        }
        guard let open = text[at...].firstIndex(of: "[") else { return nil }
        opening = open
        at = text.index(after: open)
        while at < text.endIndex {
            let character = text[at]
            switch character {
            case "]":
                closing = at
                guard names.count == count else { return nil }
                return
            case "#":
                at = text[at...].firstIndex(where: \.isNewline) ?? text.endIndex
            case "\"", "'":
                let start = at
                at = text.index(after: at)
                while at < text.endIndex, text[at] != character {
                    if text[at] == "\\", character == "\"" { at = text.index(after: at) }
                    guard at < text.endIndex else { return nil }
                    at = text.index(after: at)
                }
                guard at < text.endIndex else { return nil }
                at = text.index(after: at)
                names.append(start..<at)
            default:
                at = text.index(after: at)
            }
        }
        return nil
    }

    private func isSpace(_ character: Character) -> Bool {
        character == " " || character == "\t"
    }

    /// The line `index` is on: from its first character to just past
    /// its ending.
    private func line(of index: String.Index) -> Range<String.Index> {
        let start = text[..<index].lastIndex(where: \.isNewline).map(text.index(after:)) ?? text.startIndex
        let end = text[index...].firstIndex(where: \.isNewline).map(text.index(after:)) ?? text.endIndex
        return start..<end
    }

    /// Whether the name at `range` has a line to itself: nothing else
    /// of the list is on it.
    private func isAlone(_ range: Range<String.Index>) -> Bool {
        let line = line(of: range.lowerBound)
        guard !line.contains(opening), !line.contains(closing), text[line.lowerBound..<range.lowerBound].allSatisfy(isSpace) else {
            return false
        }
        return !names.contains { $0 != range && line.contains($0.lowerBound) }
    }

    /// Where the comma after the name at `range` is, if it has one.
    private func comma(after range: Range<String.Index>) -> String.Index? {
        var at = range.upperBound
        while at < closing {
            if text[at] == "," { return at }
            // A comment, or the next name: there is no comma.
            if !isSpace(text[at]), !text[at].isNewline { return nil }
            at = text.index(after: at)
        }
        return nil
    }

    /// The text with `name`, written as it is to be read, after the
    /// last name.
    func adding(_ name: String) -> String {
        var text = text
        guard let last = names.last else {
            text.insert(contentsOf: name, at: text.index(after: opening))
            return text
        }
        guard isAlone(last) else {
            text.insert(contentsOf: ", " + name, at: last.upperBound)
            return text
        }
        // A name to a line: one more line, set in as the last is.
        let line = line(of: last.lowerBound)
        let indent = text[line.lowerBound..<last.lowerBound]
        let ended = text[line].last?.isNewline == true
        text.insert(contentsOf: (ended ? "" : "\n") + indent + name + "," + (ended ? "\n" : ""), at: line.upperBound)
        if comma(after: last) == nil { text.insert(",", at: last.upperBound) }
        return text
    }

    /// The text without the name that is number `index` of the list.
    func removing(at index: Int) -> String {
        var text = text
        let name = names[index]
        if isAlone(name) {
            text.removeSubrange(line(of: name.lowerBound))
        } else if let comma = comma(after: name) {
            // With its comma, and the space that set the next off.
            var end = text.index(after: comma)
            while end < closing, isSpace(text[end]) { end = text.index(after: end) }
            text.removeSubrange(name.lowerBound..<end)
        } else if index > 0 {
            // The last: with the comma before it.
            text.removeSubrange(names[index - 1].upperBound..<name.upperBound)
        } else {
            text.removeSubrange(name)
        }
        return text
    }
}
