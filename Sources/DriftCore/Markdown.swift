import Foundation

// Markdown, as a language server writes it in a hover or a
// completion's documentation, made into text with what each stretch of
// it is: bold, italic, code, a heading, a link, a fenced block, an item
// of a list, a row of a table. Enough of CommonMark for what servers
// write, and no more: a paragraph's lines are joined, for the panel to
// wrap; a list's items are a line each; a table is set in columns; and
// of HTML only a few entities are read.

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
        /// An item of a list, all of its line: `mark` is how much of
        /// the line, in UTF-16 units, is the space it is set in by and
        /// its bullet or number. What wraps is set in under its words.
        case item(mark: Int)
        /// A row of a table: its cells padded with spaces to the width
        /// of their columns, so drawn in a font whose letters are all
        /// one width.
        case table
        /// What wraps of the line is set in under the letter `at`, in
        /// UTF-16 units from the line's start: a table's row wraps
        /// under its last column, which keeps its columns.
        case wrapsUnder(at: Int)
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
        if isRule(trimmed) { return ("", []) }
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

    /// Whether `trimmed`, a line without the space around it, is a
    /// rule: three or more of one mark and nothing else.
    static func isRule(_ trimmed: String) -> Bool {
        guard trimmed.count >= 3, let mark = trimmed.first, "-*_".contains(mark) else { return false }
        return trimmed.allSatisfy { $0 == mark || $0 == " " } && trimmed.filter { $0 == mark }.count >= 3
    }

    /// Whether `trimmed` is a heading: up to six hashes, and a space
    /// before anything else.
    static func isHeading(_ trimmed: String) -> Bool {
        let hashes = trimmed.prefix { $0 == "#" }
        guard (1...6).contains(hashes.count) else { return false }
        let rest = trimmed.dropFirst(hashes.count)
        return rest.isEmpty || rest.first == " "
    }

    /// What is in a line, read: its text without its marks, and what
    /// each stretch of it is. Not a heading or a rule, whatever it
    /// starts with: for a paragraph, an item of a list, a cell.
    static func inlined(_ body: String) -> (text: String, runs: [StyledText.Run]) {
        flatten(inline(Array(body)))
    }

    /// `line` as an item of a list, if it starts one: what it is shown
    /// behind (the space it is set in by, two for each list it is
    /// inside, and a bullet or its own number), and the rest of it.
    static func item(_ line: String) -> (mark: String, rest: String)? {
        let indent = line.prefix { $0 == " " }.count
        let body = line.dropFirst(indent)
        var mark: String
        var rest: Substring
        if let first = body.first, "-*+".contains(first) {
            mark = "\u{2022}"
            rest = body.dropFirst()
        } else {
            let digits = body.prefix { $0.isASCII && $0.isNumber }
            let after = body.dropFirst(digits.count)
            guard (1...9).contains(digits.count), let end = after.first, end == "." || end == ")" else { return nil }
            mark = String(digits) + String(end)
            rest = after.dropFirst()
        }
        // A mark is followed by a space, and then by something.
        guard rest.first == " " else { return nil }
        let said = rest.trimmingCharacters(in: .whitespaces)
        guard !said.isEmpty else { return nil }
        return (String(repeating: "  ", count: min(indent / 2, 6)) + mark + " ", said)
    }

    /// Which side of its column a table's cells are set to.
    enum Side {
        case left, right, center
    }

    /// The cells of `line` as a row of a table: what is between its
    /// bars, a bar at either edge being the edge. A bar that is escaped
    /// or in code is in a cell. Nil for a line with no bar in it.
    static func cells(_ line: String) -> [String]? {
        var cells: [String] = []
        var cell = ""
        var inCode = false
        var found = false
        var characters = Array(line.trimmingCharacters(in: .whitespaces))[...]
        while let character = characters.first {
            characters = characters.dropFirst()
            switch character {
            case "\\" where characters.first == "|":
                // The bar is the cell's; outside code it stays
                // escaped, for whatever reads the cell.
                cell += inCode ? "|" : "\\|"
                characters = characters.dropFirst()
            case "`":
                inCode.toggle()
                cell.append(character)
            case "|" where !inCode:
                found = true
                cells.append(cell)
                cell = ""
            default:
                cell.append(character)
            }
        }
        cells.append(cell)
        guard found else { return nil }
        if cells.first?.trimmingCharacters(in: .whitespaces).isEmpty == true { cells.removeFirst() }
        if cells.last?.trimmingCharacters(in: .whitespaces).isEmpty == true { cells.removeLast() }
        return cells.map { $0.trimmingCharacters(in: .whitespaces) }
    }

    /// `line` as the row under a table's heading: dashes for each
    /// column, with a colon at the side its cells are set to. Nil for
    /// any other line.
    static func sides(_ line: String) -> [Side]? {
        guard let cells = cells(line), !cells.isEmpty else { return nil }
        var sides: [Side] = []
        for cell in cells {
            let dashes = cell.drop { $0 == ":" }.prefix { $0 == "-" }
            let left = cell.hasPrefix(":")
            let right = cell.hasSuffix(":") && cell.count > 1
            guard !dashes.isEmpty, dashes.count + (left ? 1 : 0) + (right ? 1 : 0) == cell.count else { return nil }
            sides.append(left && right ? .center : right ? .right : .left)
        }
        return sides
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
        mapped(text, markdown: markdown, lines: lines).styled
    }

    /// `text` as `styled(_:markdown:lines:)` has it, and which line of
    /// `text` each line of what is shown was read from: a mark for each
    /// line shown that a line of `text` starts, and one at the end.
    static func mapped(_ text: String, markdown: Bool, lines: Int = 30) -> (styled: StyledText, map: SourceMap) {
        var kept: [(text: String, runs: [StyledText.Run])] = []
        // The line of `text` each kept line was read from, where it
        // starts one.
        var from: [Int?] = []
        /// Keeps a line: the space at its end goes, and what was styled
        /// with it; and an empty line after an empty line is not kept.
        func keep(_ said: (text: String, runs: [StyledText.Run]), _ source: Int?) {
            let ended = said.text.replacingOccurrences(of: "\\s+$", with: "", options: .regularExpression)
            if ended.isEmpty, kept.last?.text.isEmpty ?? true { return }
            kept.append((ended, clip(said.runs, to: ended.utf16.count)))
            from.append(source)
        }
        let all = text.components(separatedBy: "\n")
        if markdown {
            read(all, keep: keep)
        } else {
            for (number, line) in all.enumerated() { keep((line, []), number) }
        }
        while kept.last?.text.isEmpty == true {
            kept.removeLast()
            from.removeLast()
        }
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
            from = Array(from.prefix(lines)) + [nil]
        }
        let styled = join(kept)
        var marks: [SourceMap.Mark] = []
        var offset = 0
        for (line, source) in zip(kept, from) {
            if let source, source > (marks.last?.line ?? -1) {
                marks.append(SourceMap.Mark(line: source, offset: offset))
            }
            offset += line.text.utf16.count + 1
        }
        if marks.first.map({ $0.line > 0 }) ?? true { marks.insert(SourceMap.Mark(line: 0, offset: 0), at: 0) }
        // The end of the text is the end of what is shown.
        let end = SourceMap.Mark(line: max(all.count, (marks.last?.line ?? 0) + 1), offset: styled.text.utf16.count)
        marks.append(end)
        return (styled, SourceMap(marks: marks))
    }

    /// Reads `text` as Markdown, a block at a time, and hands `keep`
    /// each line there is to show: a fenced block's lines as they are;
    /// a heading; a paragraph, its lines joined into one for the panel
    /// to wrap; each item of a list, likewise; and each row of a table.
    private static func read(_ all: [String], keep: ((text: String, runs: [StyledText.Run]), Int?) -> Void) {
        var fence: (mark: String, language: String?)?
        // The paragraph or item being read: what it is shown behind,
        // its lines so far, and the line it starts on.
        var open: (mark: String, isItem: Bool, parts: [String], line: Int)?
        func close() {
            guard let said = open else { return }
            open = nil
            let (text, runs) = MarkdownLine.inlined(said.parts.joined(separator: " "))
            let units = said.mark.utf16.count
            var all = runs.map { StyledText.Run(range: ($0.range.lowerBound + units)..<($0.range.upperBound + units), style: $0.style) }
            let whole = said.mark + text
            if said.isItem {
                all.insert(StyledText.Run(range: 0..<whole.utf16.count, style: .item(mark: units)), at: 0)
            }
            keep((whole, all), said.line)
        }
        /// Adds `line` to what is being read, and ends that there if
        /// the line says to: with two spaces at its end, or a backslash.
        func add(_ line: String) {
            var part = line.trimmingCharacters(in: .whitespaces)
            var ends = line.hasSuffix("  ")
            if part.hasSuffix("\\") {
                part.removeLast()
                ends = true
            }
            open?.parts.append(part)
            if ends { close() }
        }
        var index = 0
        while index < all.count {
            let line = all[index]
            let number = index
            index += 1
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if let inside = fence {
                if trimmed.hasPrefix(inside.mark), trimmed.allSatisfy({ String($0) == String(inside.mark.first ?? "`") }) {
                    fence = nil
                } else {
                    let block = StyledText.Run(range: 0..<line.utf16.count, style: .block(language: inside.language))
                    keep((line, line.isEmpty ? [] : [block]), number)
                }
            } else if trimmed.hasPrefix("```") || trimmed.hasPrefix("~~~") {
                close()
                let mark = String(trimmed.prefix { $0 == trimmed.first })
                fence = (mark, trimmed.dropFirst(mark.count).split(separator: " ").first.map(String.init))
            } else if trimmed.isEmpty {
                close()
                keep(("", []), number)
            } else if MarkdownLine.isRule(trimmed) || MarkdownLine.isHeading(trimmed) {
                close()
                keep(MarkdownLine.read(line), number)
            } else if let item = MarkdownLine.item(line) {
                close()
                open = (item.mark, true, [], number)
                add(item.rest)
            } else if let heading = MarkdownLine.cells(line), index < all.count,
                      let sides = MarkdownLine.sides(all[index]), sides.count == heading.count {
                close()
                index += 1
                var rows = [heading]
                var from = [number]
                while index < all.count, let row = MarkdownLine.cells(all[index]) {
                    rows.append(row)
                    from.append(index)
                    index += 1
                }
                for (row, source) in zip(table(rows, sides: sides), from) { keep(row, source) }
            } else {
                if open == nil { open = ("", false, [], number) }
                add(line)
            }
        }
        close()
    }

    /// The rows of a table as lines: each cell read, and padded with
    /// spaces to the width of its column on the side away from the one
    /// its column is set to; two spaces between columns; the first row,
    /// its heading, bold. A row with too few cells has empty ones, and
    /// one with too many loses the rest.
    private static func table(
        _ rows: [[String]], sides: [MarkdownLine.Side]
    ) -> [(text: String, runs: [StyledText.Run])] {
        let read = rows.map { row in
            sides.indices.map { MarkdownLine.inlined($0 < row.count ? row[$0] : "") }
        }
        let widths = sides.indices.map { column in read.map { $0[column].text.count }.max() ?? 0 }
        return read.enumerated().map { number, row in
            var text = ""
            var runs: [StyledText.Run] = []
            var lastColumn = 0
            for (column, cell) in row.enumerated() {
                if column > 0 { text += "  " }
                lastColumn = text.utf16.count
                let spare = widths[column] - cell.text.count
                let before = switch sides[column] {
                case .left: 0
                case .right: spare
                case .center: spare / 2
                }
                text += String(repeating: " ", count: before)
                let offset = text.utf16.count
                runs += cell.runs.map {
                    StyledText.Run(range: ($0.range.lowerBound + offset)..<($0.range.upperBound + offset), style: $0.style)
                }
                text += cell.text + String(repeating: " ", count: spare - before)
            }
            let whole = 0..<text.utf16.count
            var row = [StyledText.Run(range: whole, style: .table)]
            if lastColumn > 0, !whole.isEmpty {
                row.append(StyledText.Run(range: whole, style: .wrapsUnder(at: lastColumn)))
            }
            return (text, row + (number == 0 ? [StyledText.Run(range: whole, style: .strong)] : []) + runs)
        }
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
    /// alias, an extension, a modeline's name), in any case: `c++` is
    /// the C++ pack's. A pack's own name comes first, then the first
    /// pack that answers to the name, then the usual short names.
    public static func pack(forFence language: String?, among languages: [LanguageNames]) -> String? {
        guard let name = language?.lowercased(), !name.isEmpty else { return nil }
        if let own = languages.first(where: { $0.name.lowercased() == name }) { return own.name }
        if let answers = languages.first(where: { $0.names.contains { $0.lowercased() == name } }) { return answers.name }
        return pack(forFence: name, among: languages.map(\.name))
    }
}
