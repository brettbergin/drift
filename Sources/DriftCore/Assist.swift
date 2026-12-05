import Foundation

// What a language server says about a place, made ready to show: a
// hover's text, a call's signature, what is wrong there, and a list of
// completions that narrows as more is typed.

/// Which keys, typed, ask a server something: what could be typed
/// next, or how the function being called is called. A server says
/// which it wants to hear of; for each thing it names none for, the
/// keys drift has always used.
public struct AssistKeys: Equatable, Sendable {
    /// Those that ask what could be typed.
    public var completion: Set<String>
    /// Those that ask how the function being called is called.
    public var signature: Set<String>
    /// Those that ask that again, while it is being shown.
    public var signatureAgain: Set<String>

    /// What drift asks with when a server names none: a full stop for
    /// what could be typed, and an opening bracket or a comma for how a
    /// function is called.
    public static let usual = AssistKeys(completion: ["."], signature: ["(", ","], signatureAgain: [])

    public init(completion: Set<String>, signature: Set<String>, signatureAgain: Set<String>) {
        self.completion = completion
        self.signature = signature
        self.signatureAgain = signatureAgain
    }

    /// The keys for a server that listed `triggers`, or that has not
    /// yet said.
    public init(_ triggers: LanguageServers.Triggers?) {
        self = .usual
        guard let triggers else { return }
        if !triggers.completion.isEmpty { completion = Set(triggers.completion) }
        if !triggers.signature.isEmpty || !triggers.signatureAgain.isEmpty {
            signature = Set(triggers.signature)
            signatureAgain = Set(triggers.signatureAgain)
        }
    }

    /// Whether `key` asks what could be typed after it.
    public func asksCompletion(_ key: String) -> Bool {
        completion.contains(key)
    }

    /// Whether `key` asks how the function being called is called;
    /// `showing` is whether that is being shown already.
    public func asksSignature(_ key: String, showing: Bool) -> Bool {
        signature.contains(key) || showing && signatureAgain.contains(key)
    }
}

/// A hover and a signature, as text for a small panel by the caret.
public enum HoverText {
    /// A line of Markdown that is not code, as the text it stands for:
    /// a heading without its hashes, a rule as an empty line, a name
    /// without the ticks round it, and what was escaped as itself.
    /// (Emphasis is left as it is: a star or an underscore is as likely
    /// to be the text.)
    private static func unmarked(_ line: String) -> String {
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        if trimmed.count >= 3, let mark = trimmed.first, "-*_".contains(mark), trimmed.allSatisfy({ $0 == mark }) {
            return ""
        }
        var text = line
        if trimmed.hasPrefix("#") {
            text = String(trimmed.drop { $0 == "#" }).trimmingCharacters(in: .whitespaces)
        }
        text = text.replacingOccurrences(of: "`", with: "")
        return text.replacingOccurrences(of: "\\\\([\\\\`*_{}\\[\\]()#+.!<>-])", with: "$1", options: .regularExpression)
    }

    /// What a hover says, as text to show as it is: Markdown's code
    /// fences taken off (what was in them stays, untouched) and its
    /// other marks with them, the space around it gone, a run of empty
    /// lines made one, and no more than `lines` lines of it.
    public static func shown(_ hover: LanguageServers.Hover, lines: Int = 30) -> String {
        var kept: [String] = []
        var inCode = false
        for line in hover.text.components(separatedBy: "\n") {
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if hover.markdown, trimmed.hasPrefix("```") || trimmed.hasPrefix("~~~") {
                inCode.toggle()
                continue
            }
            let said = hover.markdown && !inCode ? unmarked(line) : line
            let ended = said.replacingOccurrences(of: "\\s+$", with: "", options: .regularExpression)
            if ended.isEmpty, kept.last?.isEmpty ?? true { continue }
            kept.append(ended)
        }
        while kept.last?.isEmpty == true { kept.removeLast() }
        if let first = kept.first { kept[0] = first.trimmingCharacters(in: .whitespaces) }
        if kept.count > lines {
            kept = Array(kept.prefix(lines)) + ["..."]
        }
        return kept.joined(separator: "\n")
    }

    /// A call as it would be written, and where in it the parameter
    /// being typed is, in UTF-16 units.
    public struct Signature: Equatable, Sendable {
        public var text: String
        public var parameter: Range<Int>?

        public init(text: String, parameter: Range<Int>?) {
            self.text = text
            self.parameter = parameter
        }
    }

    /// The signature that fits what has been typed (the first, if the
    /// server names one that is not there), or nil if there is none.
    public static func signature(_ help: LanguageServers.SignatureHelp) -> Signature? {
        guard let first = help.signatures.first else { return nil }
        let active = help.signatures.indices.contains(help.active) ? help.signatures[help.active] : first
        var parameter: Range<Int>?
        if let index = help.activeParameter, active.parameters.indices.contains(index) {
            let ends = active.parameters[index]
            if ends.count == 2, ends[0] <= ends[1] { parameter = Int(ends[0])..<Int(ends[1]) }
        }
        return Signature(text: active.label, parameter: parameter)
    }
}

extension LanguageServers.Diagnostic {
    /// It in a line: how bad, what, and who says.
    public var said: String {
        let first = message.split(separator: "\n", maxSplits: 1, omittingEmptySubsequences: true).first.map(String.init) ?? ""
        let who = [source, code].compactMap(\.self).joined(separator: " ")
        return "\(severity.rawValue): \(first)" + (who.isEmpty ? "" : " (\(who))")
    }

    /// Whether `position` is in it, or at either end of it.
    public func contains(_ position: TextPosition) -> Bool {
        (line, column) <= (position.line, position.column) && (position.line, position.column) <= (endLine, endColumn)
    }
}

/// What a completion offers, narrowed by what has been typed since it
/// was asked for, with one of them selected.
///
/// What starts with what was typed comes first, then what only holds
/// its letters in order; capitals do not matter. Within each, the order
/// is the server's.
public struct CompletionList: Sendable {
    private let all: [LanguageServers.CompletionItem]
    /// What is offered now, best first.
    public private(set) var shown: [LanguageServers.CompletionItem] = []
    /// Which of `shown` is selected. Nothing is with nothing shown.
    public private(set) var selection = 0
    /// Where the word being typed starts.
    public let anchor: TextPosition
    /// Whether typing more should ask the server again: it held some
    /// back.
    public let incomplete: Bool

    /// `completions`, asked for when what had been typed of the word
    /// starting at `anchor` was `prefix`.
    public init(_ completions: LanguageServers.Completions, anchor: TextPosition, prefix: String) {
        // The server's order: by what it says to sort by, and as it
        // listed them where that is the same.
        all = completions.items.enumerated()
            .sorted { one, other in
                let order = one.element.sort.caseInsensitiveCompare(other.element.sort)
                return order == .orderedSame ? one.offset < other.offset : order == .orderedAscending
            }
            .map(\.element)
        self.anchor = anchor
        incomplete = completions.incomplete
        narrow(to: prefix)
        if let picked = shown.firstIndex(where: \.preselect) { selection = picked }
    }

    public var isEmpty: Bool { shown.isEmpty }

    /// The one that is selected.
    public var selected: LanguageServers.CompletionItem? {
        shown.indices.contains(selection) ? shown[selection] : nil
    }

    /// Where the first of `typed`'s letters is in `text`, if `text`
    /// holds them all in order.
    private static func firstMatch(of typed: String, in text: String) -> Int? {
        var wanted = typed.makeIterator()
        var next = wanted.next()
        var first: Int?
        for (index, character) in text.enumerated() {
            guard let want = next else { break }
            if character == want {
                if first == nil { first = index }
                next = wanted.next()
            }
        }
        return next == nil ? first ?? 0 : nil
    }

    /// Narrows what is offered to what `prefix` (what has now been
    /// typed of the word) fits. What was selected stays selected while
    /// it is still offered.
    public mutating func narrow(to prefix: String) {
        let was = selected
        let typed = prefix.lowercased()
        if typed.isEmpty {
            shown = all
        } else {
            var starting: [LanguageServers.CompletionItem] = []
            var holding: [(at: Int, item: LanguageServers.CompletionItem)] = []
            for item in all {
                let text = item.filter.lowercased()
                if text.hasPrefix(typed) {
                    starting.append(item)
                } else if let at = Self.firstMatch(of: typed, in: text) {
                    holding.append((at, item))
                }
            }
            // The sooner its letters start, the better it fits; a sort
            // that keeps the server's order where that is the same.
            let held = holding.enumerated()
                .sorted { ($0.element.at, $0.offset) < ($1.element.at, $1.offset) }
                .map(\.element.item)
            shown = starting + held
        }
        selection = was.flatMap { shown.firstIndex(of: $0) } ?? 0
    }

    /// Moves the selection up or down, stopping at the ends.
    public mutating func move(by delta: Int) {
        guard !shown.isEmpty else { return }
        selection = min(max(0, selection + delta), shown.count - 1)
    }

    /// The changes choosing `item` makes, with the caret at `caret`:
    /// what has been typed of the word (or what the item says it
    /// replaces, taken up to the caret) becomes what it inserts; and
    /// whatever else it brings, such as an import.
    public func edits(for item: LanguageServers.CompletionItem, caret: TextPosition) -> [LanguageServers.TextEdit] {
        var replaced = LanguageServers.Span(
            line: anchor.line, column: anchor.column, endLine: caret.line, endColumn: caret.column
        )
        if let says = item.replace {
            replaced.line = says.line
            replaced.column = says.column
            // More may have been typed since the server answered.
            if (says.endLine, says.endColumn) > (caret.line, caret.column) {
                replaced.endLine = says.endLine
                replaced.endColumn = says.endColumn
            }
        }
        let main = LanguageServers.TextEdit(
            line: replaced.line, column: replaced.column, endLine: replaced.endLine, endColumn: replaced.endColumn,
            text: item.insert
        )
        return [main] + item.extra
    }
}
