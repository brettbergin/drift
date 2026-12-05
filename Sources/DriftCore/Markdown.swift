import Foundation

// Markdown, as a language server writes it in a hover or a
// completion's documentation, made into text with what each stretch of
// it is: bold, italic, code, a heading, a link, a fenced block. Enough
// of CommonMark for what servers write, and no more: no tables, no
// HTML beyond a few of its entities, and a line stays a line.

/// Text with what each stretch of it is.
public struct StyledText: Equatable, Sendable {
    public enum Style: Hashable, Sendable {
        case strong
        case emphasis
        /// Code in a line.
        case code
        case heading
        /// A link to a web page. A link to anything else is its text.
        case link(URL)
        /// A fenced block of code, in the language its fence names if
        /// it names one.
        case block(language: String?)
    }

    /// A stretch of the text, in UTF-16 units, and what it is.
    public struct Run: Hashable, Sendable {
        public var range: Range<Int>
        public var style: Style

        public init(range: Range<Int>, style: Style) {
            self.range = range
            self.style = style
        }
    }

    public var text: String
    /// What each stretch is, in the order they start. Stretches may
    /// overlap: a word may be bold and a link.
    public var runs: [Run]

    public init(text: String, runs: [Run]) {
        self.text = text
        self.runs = runs
    }
}

/// One line of Markdown that is not in a fenced block, read.
enum MarkdownLine {
    /// The schemes a link may have to be one: what opens in a browser
    /// or a mail program. A server's `command:` or `file:` link is its
    /// text alone.
    static let linkSchemes: Set<String> = ["http", "https", "mailto"]

    /// The few of HTML's entities servers write, as what they stand
    /// for. A space that does not break is a space here.
    private static let entities: [String: String] = [
        "&nbsp;": " ", "&lt;": "<", "&gt;": ">", "&amp;": "&", "&quot;": "\"", "&#39;": "'",
    ]

    /// A piece of a line as it is read: text with its styles, or a run
    /// of stars or underscores that may yet open or close emphasis.
    private struct Piece {
        var text: String
        var styles: [StyledText.Style] = []
        var delimiter: Delimiter?
    }

    private struct Delimiter {
        var mark: Character
        /// How many of it are left over: those that mark nothing are
        /// text.
        var count: Int
        var canOpen: Bool
        var canClose: Bool
    }

    /// `line` as text and runs, the runs from its own start.
    static func read(_ line: String) -> (text: String, runs: [StyledText.Run]) {
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        // A rule is an empty line.
        if trimmed.count >= 3, let mark = trimmed.first, "-*_".contains(mark), trimmed.allSatisfy({ $0 == mark || $0 == " " }) {
            return ("", [])
        }
        var body = line
        var heading = false
        if trimmed.hasPrefix("#") {
            let hashes = trimmed.prefix { $0 == "#" }
            let rest = trimmed.dropFirst(hashes.count)
            if hashes.count <= 6, rest.isEmpty || rest.first == " " {
                body = rest.trimmingCharacters(in: .whitespaces)
                heading = true
            }
        }
        let (text, runs) = flatten(inline(Array(body)))
        guard heading, !text.isEmpty else { return (text, runs) }
        return (text, [StyledText.Run(range: 0..<text.utf16.count, style: .heading)] + runs)
    }

    // MARK: Reading a line

    private static func isSpace(_ character: Character?) -> Bool {
        character.map { $0.isWhitespace } ?? true
    }

    private static func isPunctuation(_ character: Character?) -> Bool {
        character.map { $0.isPunctuation || $0.isSymbol } ?? false
    }

    /// The pieces of `characters`: code, links, what is escaped, and
    /// emphasis, each worked out.
    private static func inline(_ characters: [Character]) -> [Piece] {
        var pieces: [Piece] = []
        var plain = ""
        func flush() {
            if !plain.isEmpty { pieces.append(Piece(text: plain)) }
            plain = ""
        }
        var index = 0
        while index < characters.count {
            let character = characters[index]
            switch character {
            case "\\" where index + 1 < characters.count && isPunctuation(characters[index + 1]):
                plain.append(characters[index + 1])
                index += 2
            case "`":
                let ticks = run(of: "`", in: characters, at: index)
                if let close = closingTicks(ticks, in: characters, after: index + ticks) {
                    flush()
                    var code = String(characters[(index + ticks)..<close])
                    if code.count >= 2, code.first == " ", code.last == " ", code.contains(where: { $0 != " " }) {
                        code = String(code.dropFirst().dropLast())
                    }
                    pieces.append(Piece(text: code, styles: [.code]))
                    index = close + ticks
                } else {
                    // Ticks that close nothing are themselves.
                    plain += String(repeating: "`", count: ticks)
                    index += ticks
                }
            case "[":
                if let (label, target, end) = link(in: characters, at: index) {
                    flush()
                    var inside = inline(label)
                    if let url = webURL(target) {
                        for part in inside.indices { inside[part].styles.insert(.link(url), at: 0) }
                    }
                    pieces += inside
                    index = end
                } else {
                    plain.append(character)
                    index += 1
                }
            case "<":
                if let close = characters[index...].firstIndex(of: ">"),
                   let url = webURL(String(characters[(index + 1)..<close])), url.scheme != "mailto" {
                    flush()
                    pieces.append(Piece(text: url.absoluteString, styles: [.link(url)]))
                    index = close + 1
                } else {
                    plain.append(character)
                    index += 1
                }
            case "&":
                if let (said, length) = entity(in: characters, at: index) {
                    plain += said
                    index += length
                } else {
                    plain.append(character)
                    index += 1
                }
            case "*", "_":
                let count = run(of: character, in: characters, at: index)
                let before = index > 0 ? characters[index - 1] : nil
                let after = index + count < characters.count ? characters[index + count] : nil
                // As CommonMark has it: a run opens if it leans on what
                // follows, and closes if it leans on what comes before;
                // an underscore inside a word does neither.
                let leftFlanking = !isSpace(after) && (!isPunctuation(after) || isSpace(before) || isPunctuation(before))
                let rightFlanking = !isSpace(before) && (!isPunctuation(before) || isSpace(after) || isPunctuation(after))
                let canOpen = character == "*" ? leftFlanking : leftFlanking && (!rightFlanking || isPunctuation(before))
                let canClose = character == "*" ? rightFlanking : rightFlanking && (!leftFlanking || isPunctuation(after))
                flush()
                pieces.append(Piece(
                    text: "", delimiter: Delimiter(mark: character, count: count, canOpen: canOpen, canClose: canClose)
                ))
                index += count
            default:
                plain.append(character)
                index += 1
            }
        }
        flush()
        emphasize(&pieces)
        return pieces
    }

    /// How many of `mark` there are in a row from `index`.
    private static func run(of mark: Character, in characters: [Character], at index: Int) -> Int {
        var end = index
        while end < characters.count, characters[end] == mark { end += 1 }
        return end - index
    }

    /// Where a run of exactly `count` ticks starts after `start`, if
    /// one does.
    private static func closingTicks(_ count: Int, in characters: [Character], after start: Int) -> Int? {
        var index = start
        while index < characters.count {
            if characters[index] == "`" {
                let found = run(of: "`", in: characters, at: index)
                if found == count { return index }
                index += found
            } else {
                index += 1
            }
        }
        return nil
    }

    /// A link that starts at `index`: its text, where it goes, and
    /// where the link ends. Nil if what is there is not one.
    private static func link(in characters: [Character], at index: Int) -> ([Character], String, Int)? {
        var depth = 0
        var close: Int?
        var at = index
        while at < characters.count {
            switch characters[at] {
            case "\\": at += 1
            case "[": depth += 1
            case "]":
                depth -= 1
                if depth == 0 { close = at }
            default: break
            }
            if close != nil { break }
            at += 1
        }
        guard let close, close + 1 < characters.count, characters[close + 1] == "(",
              let end = characters[(close + 2)...].firstIndex(of: ")")
        else { return nil }
        // What it goes to, without a title after it.
        let target = String(characters[(close + 2)..<end]).trimmingCharacters(in: .whitespaces)
        let address = target.split(separator: " ", maxSplits: 1).first.map(String.init) ?? ""
        let unbracketed = address.hasPrefix("<") && address.hasSuffix(">") ? String(address.dropFirst().dropLast()) : address
        return (Array(characters[(index + 1)..<close]), unbracketed, end + 1)
    }

    /// `text` as a link that opens in a browser, if it is one.
    private static func webURL(_ text: String) -> URL? {
        guard !text.contains(" "), let url = URL(string: text), let scheme = url.scheme?.lowercased(),
              linkSchemes.contains(scheme)
        else { return nil }
        return url
    }

    /// The entity at `index`, as what it stands for, and how long it
    /// is.
    private static func entity(in characters: [Character], at index: Int) -> (String, Int)? {
        guard let end = characters[index...].prefix(8).firstIndex(of: ";") else { return nil }
        let name = String(characters[index...end])
        return entities[name].map { ($0, name.count) }
    }

    /// Pairs runs of stars and underscores that open with ones that
    /// close, nearest first, and styles what is between: two of each
    /// is bold, one italic. What is left of a run is text.
    private static func emphasize(_ pieces: inout [Piece]) {
        var openers: [Int] = []
        for closer in pieces.indices {
            guard let mark = pieces[closer].delimiter?.mark else { continue }
            if pieces[closer].delimiter?.canClose == true {
                while (pieces[closer].delimiter?.count ?? 0) > 0,
                      let found = openers.lastIndex(where: { pieces[$0].delimiter?.mark == mark }) {
                    let opener = openers[found]
                    guard let open = pieces[opener].delimiter, let shut = pieces[closer].delimiter else { break }
                    let used = open.count >= 2 && shut.count >= 2 ? 2 : 1
                    pieces[opener].delimiter?.count -= used
                    pieces[closer].delimiter?.count -= used
                    let style: StyledText.Style = used == 2 ? .strong : .emphasis
                    for inside in (opener + 1)..<closer {
                        pieces[inside].styles.append(style)
                    }
                    // What was between can no longer open anything.
                    openers.removeSubrange((found + 1)...)
                    if pieces[opener].delimiter?.count == 0 { openers.remove(at: found) }
                }
            }
            if let left = pieces[closer].delimiter, left.count > 0, left.canOpen {
                openers.append(closer)
            }
        }
    }

    /// The pieces as text, and the runs of each style, joined where
    /// they meet.
    private static func flatten(_ pieces: [Piece]) -> (String, [StyledText.Run]) {
        var text = ""
        var length = 0
        var runs: [StyledText.Run] = []
        for piece in pieces {
            let said = piece.delimiter.map { String(repeating: $0.mark, count: $0.count) } ?? piece.text
            let units = said.utf16.count
            guard units > 0 else { continue }
            for style in piece.styles {
                if let last = runs.lastIndex(where: { $0.style == style }), runs[last].range.upperBound == length {
                    runs[last].range = runs[last].range.lowerBound..<(length + units)
                } else {
                    runs.append(StyledText.Run(range: length..<(length + units), style: style))
                }
            }
            text += said
            length += units
        }
        return (text, runs)
    }
}

extension HoverText {
    /// What a hover says, as text to show and what each stretch of it
    /// is: Markdown's marks taken off and what they mark kept, a fenced
    /// block as code in its language, the space around it gone, a run
    /// of empty lines made one, and no more than `lines` lines of it.
    /// Text that is not Markdown is as it is, with no styles.
    public static func styled(_ hover: LanguageServers.Hover, lines: Int = 30) -> StyledText {
        styled(hover.text, markdown: hover.markdown, lines: lines)
    }

    /// `text`, Markdown or not, as `styled(_:lines:)` has a hover.
    public static func styled(_ text: String, markdown: Bool, lines: Int = 30) -> StyledText {
        var kept: [(text: String, runs: [StyledText.Run])] = []
        var fence: (mark: String, language: String?)?
        for line in text.components(separatedBy: "\n") {
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if markdown, let open = fence {
                if trimmed.hasPrefix(open.mark), trimmed.allSatisfy({ String($0) == String(open.mark.first ?? "`") }) {
                    fence = nil
                    continue
                }
            } else if markdown, trimmed.hasPrefix("```") || trimmed.hasPrefix("~~~") {
                let mark = String(trimmed.prefix { $0 == trimmed.first })
                let language = trimmed.dropFirst(mark.count).split(separator: " ").first.map(String.init)
                fence = (mark, language)
                continue
            }
            var said: (text: String, runs: [StyledText.Run])
            if let open = fence {
                said = (line, line.isEmpty ? [] : [StyledText.Run(range: 0..<line.utf16.count, style: .block(language: open.language))])
            } else if markdown {
                said = MarkdownLine.read(line)
            } else {
                said = (line, [])
            }
            // The space at its end goes, and what was styled with it.
            let ended = said.text.replacingOccurrences(of: "\\s+$", with: "", options: .regularExpression)
            said = (ended, clip(said.runs, to: ended.utf16.count))
            if ended.isEmpty, kept.last?.text.isEmpty ?? true { continue }
            kept.append(said)
        }
        while kept.last?.text.isEmpty == true { kept.removeLast() }
        if let first = kept.first {
            let start = first.text.utf16.count
            let trimmed = first.text.trimmingCharacters(in: .whitespaces)
            // Only space at its start can have gone: the rest moves back.
            let shift = start - trimmed.utf16.count
            kept[0] = (trimmed, clip(first.runs.map { run in
                var moved = run
                moved.range = max(0, run.range.lowerBound - shift)..<max(0, run.range.upperBound - shift)
                return moved
            }, to: trimmed.utf16.count))
        }
        if kept.count > lines {
            kept = Array(kept.prefix(lines)) + [("...", [])]
        }
        return join(kept)
    }

    /// `runs`, cut to the first `length` units, and those with nothing
    /// left gone.
    private static func clip(_ runs: [StyledText.Run], to length: Int) -> [StyledText.Run] {
        runs.compactMap { run in
            let range = min(run.range.lowerBound, length)..<min(run.range.upperBound, length)
            return range.isEmpty ? nil : StyledText.Run(range: range, style: run.style)
        }
    }

    /// Lines as one text, a line break after each but the last. A block
    /// of code is one run, over the breaks between its lines.
    private static func join(_ lines: [(text: String, runs: [StyledText.Run])]) -> StyledText {
        var text = ""
        var runs: [StyledText.Run] = []
        for (number, line) in lines.enumerated() {
            if number > 0 { text += "\n" }
            let offset = text.utf16.count
            for run in line.runs {
                let range = (run.range.lowerBound + offset)..<(run.range.upperBound + offset)
                if case .block = run.style, let last = runs.lastIndex(where: { $0.style == run.style }),
                   onlyBreaks(in: text, from: runs[last].range.upperBound, to: range.lowerBound) {
                    runs[last].range = runs[last].range.lowerBound..<range.upperBound
                } else {
                    runs.append(StyledText.Run(range: range, style: run.style))
                }
            }
            text += line.text
        }
        runs.sort { $0.range.lowerBound < $1.range.lowerBound }
        return StyledText(text: text, runs: runs)
    }

    /// Whether `text` holds only line breaks between two places in it,
    /// in UTF-16 units.
    private static func onlyBreaks(in text: String, from start: Int, to end: Int) -> Bool {
        guard start <= end else { return false }
        let units = Array(text.utf16)
        guard end <= units.count else { return false }
        return units[start..<end].allSatisfy { $0 == 10 }
    }

    /// The usual short names of languages, and the pack each is.
    private static let fenceNames: [String: String] = [
        "py": "python", "python3": "python", "js": "javascript", "jsx": "javascript", "mjs": "javascript",
        "ts": "typescript", "rs": "rust", "sh": "bash", "shell": "bash", "zsh": "bash", "golang": "go",
        "yml": "yaml", "md": "markdown", "jsonc": "json", "docker": "dockerfile", "makefile": "make",
        "h": "c", "html5": "html",
    ]

    /// The language pack a fence that names `language` is colored as:
    /// the one of that name among `packs`, or of a name it is short
    /// for. Nil for a fence that names no language, or one no pack is.
    public static func pack(forFence language: String?, among packs: [String]) -> String? {
        guard let name = language?.lowercased(), !name.isEmpty else { return nil }
        if packs.contains(name) { return name }
        return fenceNames[name].flatMap { packs.contains($0) ? $0 : nil }
    }

    /// The same, among packs that say what else each answers to (an
    /// alias, an extension, a modeline's name), in any case: `cpp` is
    /// the C pack's. A pack's own name comes first, then the first
    /// pack that answers to the name, then the usual short names.
    public static func pack(forFence language: String?, among languages: [LanguageNames]) -> String? {
        guard let name = language?.lowercased(), !name.isEmpty else { return nil }
        if let own = languages.first(where: { $0.name.lowercased() == name }) { return own.name }
        if let answers = languages.first(where: { $0.names.contains { $0.lowercased() == name } }) { return answers.name }
        return pack(forFence: name, among: languages.map(\.name))
    }
}
