import Foundation

extension TOMLValue {
    /// The value as a TOML file writes it, on one line: `TOMLDocument`
    /// reads it back as the same value.
    public var written: String {
        switch self {
        case let .string(text):
            var out = "\""
            for scalar in text.unicodeScalars {
                switch scalar {
                case "\"": out += "\\\""
                case "\\": out += "\\\\"
                case "\n": out += "\\n"
                case "\t": out += "\\t"
                case "\r": out += "\\r"
                default:
                    if scalar.value < 0x20 || scalar.value == 0x7F {
                        out += "\\u" + String(format: "%04X", scalar.value)
                    } else {
                        out.unicodeScalars.append(scalar)
                    }
                }
            }
            return out + "\""
        case let .integer(number):
            return String(number)
        case let .float(number):
            if number.isNaN { return "nan" }
            if number.isInfinite { return number < 0 ? "-inf" : "inf" }
            let text = String(number)
            return text.contains(".") || text.contains("e") ? text : text + ".0"
        case let .boolean(flag):
            return flag ? "true" : "false"
        case let .array(values):
            return "[" + values.map(\.written).joined(separator: ", ") + "]"
        }
    }

    /// What `text` is as a value written in a TOML file (`true`, `12`,
    /// `"words"`, `["a", "b"]`), or nil if it is not one.
    public static func read(_ text: String) -> TOMLValue? {
        guard !text.contains("\n") else { return nil }
        let file = TOMLDocument.parse("value = \(text)")
        guard file.diagnostics.isEmpty else { return nil }
        return file["value"]
    }
}

/// Changes one value of a TOML file as text, and leaves the rest of the
/// file as it is written: its comments, its order, its blank lines.
/// It is how the Settings window writes drift's config files, so that a
/// file kept by hand stays the file its owner wrote.
public enum TOMLEdit {
    /// `text` with the value at `path` (a table's name and a key,
    /// joined with dots, as `TOMLDocument` names an entry) set to
    /// `value`, or taken out when `value` is nil.
    ///
    /// A value that is there is written over where it is, and whatever
    /// follows it on its line (a comment) stays. One that is not is
    /// put at the end of the table it belongs to: the table with the
    /// longest name that starts the path, or a new table, at the end of
    /// the file, named for all of the path but its last part. Taking
    /// out a table's last value takes the table's line out too.
    public static func set(_ path: String, to value: TOMLValue?, in text: String) -> String {
        var lines = split(text)
        let file = TOMLDocument.parse(text)
        if let entry = file.entries.first(where: { $0.path == path }) {
            let first = entry.line - 1
            guard lines.indices.contains(first), let extent = valueExtent(lines, from: first) else { return text }
            if let value {
                let head = lines[first][..<extent.valueStart]
                let tail = lines[extent.lastLine][extent.valueEnd...]
                lines.replaceSubrange(first...extent.lastLine, with: [head + value.written + tail])
            } else {
                lines.removeSubrange(first...extent.lastLine)
                removeEmptyTable(&lines, above: first)
            }
            return lines.joined(separator: "\n")
        }
        guard let value else { return text }
        let parts = path.split(separator: ".", omittingEmptySubsequences: false).map(String.init)
        guard !parts.isEmpty, !parts.contains("") else { return text }

        // The table that is there and names the most of the path.
        let headers = self.headers(lines)
        let home = headers
            .filter { !$0.name.isEmpty && $0.name.count < parts.count && Array(parts.prefix($0.name.count)) == $0.name }
            .max { $0.name.count < $1.name.count }
        func line(_ key: ArraySlice<String>) -> String {
            key.map(written(key:)).joined(separator: ".") + " = " + value.written
        }
        if let home {
            let end = headers.first { $0.line > home.line }?.line ?? lines.count
            var at = end
            while at > home.line + 1, isBlank(lines[at - 1]) { at -= 1 }
            lines.insert(line(parts.dropFirst(home.name.count)), at: at)
            return lines.joined(separator: "\n")
        }
        if parts.count == 1 {
            // A key that is in no table goes above the first table.
            let end = headers.first?.line ?? lines.count
            var at = end
            while at > 0, isBlank(lines[at - 1]) { at -= 1 }
            lines.insert(line(parts[...]), at: at)
            if at == end, end < lines.count - 1 || headers.first != nil { lines.insert("", at: at + 1) }
            return ensureNewline(lines.joined(separator: "\n"))
        }
        // A table of its own, at the end.
        while let last = lines.last, isBlank(last) { lines.removeLast() }
        if !lines.isEmpty { lines.append("") }
        lines.append("[" + parts.dropLast().map(written(key:)).joined(separator: ".") + "]")
        lines.append(line(parts.suffix(1)))
        lines.append("")
        return lines.joined(separator: "\n")
    }

    // MARK: Lines

    private static func split(_ text: String) -> [String] {
        text.split(omittingEmptySubsequences: false) { $0 == "\n" || $0 == "\r\n" }.map(String.init)
    }

    private static func ensureNewline(_ text: String) -> String {
        text.hasSuffix("\n") ? text : text + "\n"
    }

    private static func isBlank(_ line: String) -> Bool {
        line.allSatisfy { $0 == " " || $0 == "\t" || $0 == "\r" }
    }

    /// A key as a file writes it: bare if it can be, else in quotes.
    private static func written(key: String) -> String {
        let bare = !key.isEmpty && key.unicodeScalars.allSatisfy {
            ("a"..."z").contains($0) || ("A"..."Z").contains($0) || ("0"..."9").contains($0) || $0 == "_" || $0 == "-"
        }
        return bare ? key : TOMLValue.string(key).written
    }

    /// Every line that starts a table or an array of tables, with the
    /// table's name in parts; an array of tables has none, so that
    /// nothing is put in it.
    private static func headers(_ lines: [String]) -> [(line: Int, name: [String])] {
        var found: [(line: Int, name: [String])] = []
        var index = 0
        while index < lines.count {
            let trimmed = lines[index].drop { $0 == " " || $0 == "\t" }
            if trimmed.hasPrefix("[[") {
                found.append((index, []))
            } else if trimmed.hasPrefix("[") {
                found.append((index, keyParts(trimmed.dropFirst()) ?? []))
            } else if let extent = valueExtent(lines, from: index) {
                // A value may go on over lines that start with a bracket.
                index = extent.lastLine
            }
            index += 1
        }
        return found
    }

    /// `first.second."third part"` up to a `]` or `=`, in parts.
    private static func keyParts(_ text: Substring) -> [String]? {
        var parts: [String] = []
        var rest = text
        while true {
            rest = rest.drop { $0 == " " || $0 == "\t" }
            guard let first = rest.first else { return nil }
            if first == "\"" || first == "'" {
                rest = rest.dropFirst()
                var part = ""
                var closed = false
                while let character = rest.first {
                    rest = rest.dropFirst()
                    if character == first {
                        closed = true
                        break
                    }
                    if character == "\\", first == "\"", let next = rest.first {
                        rest = rest.dropFirst()
                        part.append(next)
                    } else {
                        part.append(character)
                    }
                }
                guard closed else { return nil }
                parts.append(part)
            } else {
                let part = rest.prefix { !" \t.]=".contains($0) }
                guard !part.isEmpty else { return nil }
                parts.append(String(part))
                rest = rest.dropFirst(part.count)
            }
            rest = rest.drop { $0 == " " || $0 == "\t" }
            if rest.first == "." {
                rest = rest.dropFirst()
            } else {
                return parts
            }
        }
    }

    /// Where the value of the key on line `first` is: where it starts
    /// on that line, and the line and place it ends at. Nil if the line
    /// is not a key and a value.
    private static func valueExtent(
        _ lines: [String], from first: Int
    ) -> (valueStart: String.Index, lastLine: Int, valueEnd: String.Index)? {
        let line = lines[first]
        // The `=`, which a key in quotes may hold one of.
        var index = line.startIndex
        var quote: Character?
        var equals: String.Index?
        while index < line.endIndex {
            let character = line[index]
            if let open = quote {
                if character == "\\", open == "\"" {
                    index = line.index(after: index)
                    if index == line.endIndex { break }
                } else if character == open {
                    quote = nil
                }
            } else if character == "\"" || character == "'" {
                quote = character
            } else if character == "#" {
                return nil
            } else if character == "=" {
                equals = index
                break
            }
            index = line.index(after: index)
        }
        guard let equals else { return nil }
        var start = line.index(after: equals)
        while start < line.endIndex, line[start] == " " || line[start] == "\t" { start = line.index(after: start) }
        guard start < line.endIndex else { return nil }

        // To the end of the value: of a string, of a word, or of an
        // array, which may go on over lines.
        var current = first
        var at = start
        var depth = 0
        quote = nil
        while true {
            let text = lines[current]
            while at < text.endIndex {
                let character = text[at]
                if let open = quote {
                    if character == "\\", open == "\"" {
                        at = text.index(after: at)
                        if at == text.endIndex { break }
                    } else if character == open {
                        quote = nil
                        if depth == 0 { return (start, current, text.index(after: at)) }
                    }
                } else if character == "\"" || character == "'" {
                    quote = character
                } else if character == "[" {
                    depth += 1
                } else if character == "]" {
                    depth -= 1
                    if depth <= 0 { return (start, current, text.index(after: at)) }
                } else if character == "#" {
                    if depth == 0 { return (start, current, at) }
                    break
                } else if depth == 0, character == " " || character == "\t" {
                    return (start, current, at)
                }
                at = text.index(after: at)
            }
            // A string does not go on over a line; an array does.
            guard depth > 0, quote == nil, current + 1 < lines.count else { return (start, current, text.endIndex) }
            current += 1
            at = lines[current].startIndex
        }
    }

    /// Takes out the table whose last value was on line `index`, if
    /// that left it with nothing: its line, and a blank line beside it.
    private static func removeEmptyTable(_ lines: inout [String], above index: Int) {
        var below = index
        while below < lines.count, isBlank(lines[below]) { below += 1 }
        let endsTable = below == lines.count || lines[below].drop { $0 == " " || $0 == "\t" }.hasPrefix("[")
        var above = index - 1
        while above >= 0, isBlank(lines[above]) { above -= 1 }
        guard endsTable, above >= 0 else { return }
        let header = lines[above].drop { $0 == " " || $0 == "\t" }
        guard header.hasPrefix("["), !header.hasPrefix("[[") else { return }
        // The table's line, and the blank lines that were under it.
        lines.removeSubrange(above..<below)
    }
}
