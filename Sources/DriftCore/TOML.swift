import Foundation

/// A value in a TOML file, of the kinds drift reads.
public enum TOMLValue: Equatable, Sendable {
    case string(String)
    case integer(Int64)
    case float(Double)
    case boolean(Bool)
    case array([TOMLValue])
}

/// A TOML file as drift's own config files use it: tables, dotted keys,
/// strings, numbers, booleans, and arrays.
///
/// Every value is kept under its whole path, joined with dots, so
/// `[pane]` followed by `split_right = "cmd+d"` and the single line
/// `pane.split_right = "cmd+d"` are the same entry.
///
/// This is not all of TOML. Multi-line strings, inline tables, arrays of
/// tables, and dates are not read. What is not read, and what is wrong,
/// is in `diagnostics` with its line, and the rest of the file still
/// applies: a mistake on one line does not cost the others.
public struct TOMLDocument: Equatable, Sendable {
    public struct Entry: Equatable, Sendable {
        /// The table's name and the key, joined with dots.
        public var path: String
        public var value: TOMLValue
        /// The line the key is on, counted from 1.
        public var line: Int
    }

    public struct Diagnostic: Equatable, Sendable {
        public var line: Int
        public var message: String
    }

    /// In the order they are written.
    public var entries: [Entry] = []
    /// In the order of their lines.
    public var diagnostics: [Diagnostic] = []

    public init() {}

    /// The value at `path`, if the file sets it.
    public subscript(path: String) -> TOMLValue? {
        entries.first { $0.path == path }?.value
    }

    public static func parse(_ text: String) -> TOMLDocument {
        var parser = Parser(text)
        parser.run()
        return parser.document
    }
}

/// Why a value could not be read, and the last line it took up when
/// that is not the line it started on.
private struct Problem: Error {
    var message: String
    var resumeAt: Int?

    init(_ message: String, resumeAt: Int? = nil) {
        self.message = message
        self.resumeAt = resumeAt
    }
}

private struct Parser {
    var document = TOMLDocument()
    private let lines: [Substring]
    private var index = 0
    /// The table the keys that follow belong to.
    private var table: [String] = []
    /// After an array of tables, which is not read: keys are dropped
    /// until the next table, since they belong to nothing drift keeps.
    private var skippingTable = false

    init(_ text: String) {
        var text = Substring(text)
        if text.first == "\u{FEFF}" { text = text.dropFirst() }
        lines = text.split(omittingEmptySubsequences: false) { $0 == "\n" || $0 == "\r\n" }
    }

    private var lineNumber: Int { index + 1 }

    private mutating func report(_ message: String, line: Int? = nil) {
        document.diagnostics.append(TOMLDocument.Diagnostic(line: line ?? lineNumber, message: message))
    }

    mutating func run() {
        while index < lines.count {
            var scanner = Scanner(lines[index])
            scanner.skipSpace()
            if scanner.atEnd || scanner.peek == "#" {
                index += 1
            } else if scanner.peek == "[" {
                header(&scanner)
                index += 1
            } else {
                keyValue(&scanner)
            }
        }
    }

    /// `[table]`, or `[[array of tables]]`, which is not read.
    private mutating func header(_ scanner: inout Scanner) {
        scanner.advance()
        if scanner.peek == "[" {
            report("an array of tables ([[...]]) is not something drift reads")
            skippingTable = true
            return
        }
        guard let path = scanner.keyPath(), scanner.take("]"), scanner.onlyCommentLeft() else {
            report("this is not a table name: write [name] or [first.second]")
            // What follows belongs to a table that could not be read.
            skippingTable = true
            return
        }
        table = path
        skippingTable = false
    }

    private mutating func keyValue(_ scanner: inout Scanner) {
        let line = lineNumber
        guard let key = scanner.keyPath() else {
            report("this is not a key: write key = value")
            index += 1
            return
        }
        guard scanner.take("=") else {
            report("a key needs = and a value after it")
            index += 1
            return
        }
        scanner.skipSpace()

        let value: TOMLValue
        do {
            value = try self.value(&scanner)
            guard scanner.onlyCommentLeft() else {
                throw Problem("there is something after the value")
            }
        } catch let problem as Problem {
            report(problem.message, line: line)
            index = max(index, problem.resumeAt ?? index) + 1
            return
        } catch {
            report("this value cannot be read", line: line)
            index += 1
            return
        }
        index += 1
        guard !skippingTable else { return }
        let path = (table + key).joined(separator: ".")
        if document.entries.contains(where: { $0.path == path }) {
            report("\(path) is already set above; the first value is kept", line: line)
        } else {
            document.entries.append(TOMLDocument.Entry(path: path, value: value, line: line))
        }
    }

    private mutating func value(_ scanner: inout Scanner) throws -> TOMLValue {
        guard let first = scanner.peek else { throw Problem("there is no value after the =") }
        switch first {
        case "\"", "'":
            if scanner.rest.hasPrefix("\"\"\"") || scanner.rest.hasPrefix("'''") {
                let delimiter = String(scanner.rest.prefix(3))
                throw Problem("a multi-line string is not something drift reads", resumeAt: endOfMultiline(delimiter, scanner: scanner))
            }
            return try .string(scanner.string())
        case "[":
            return try array(&scanner)
        case "{":
            throw Problem("an inline table ({ ... }) is not something drift reads")
        default:
            return try scanner.scalar()
        }
    }

    /// The line a multi-line string that starts on this line ends on.
    private func endOfMultiline(_ delimiter: String, scanner: Scanner) -> Int {
        if scanner.rest.dropFirst(3).contains(delimiter) { return index }
        return lines[(index + 1)...].firstIndex { $0.contains(delimiter) } ?? lines.count - 1
    }

    /// `[a, b, c]`, which may go on over several lines.
    private mutating func array(_ scanner: inout Scanner) throws -> TOMLValue {
        scanner.advance()
        var values: [TOMLValue] = []
        var expectingValue = true
        while true {
            scanner.skipSpace()
            if scanner.atEnd || scanner.peek == "#" {
                // The array goes on on the next line.
                guard index + 1 < lines.count else {
                    throw Problem("this array is never closed with ]", resumeAt: lines.count - 1)
                }
                index += 1
                scanner = Scanner(lines[index])
                continue
            }
            if scanner.take("]") { return .array(values) }
            if scanner.take(",") {
                guard !expectingValue else { throw Problem("there is a comma with no value before it") }
                expectingValue = true
                continue
            }
            guard expectingValue else { throw Problem("values in an array are separated by commas") }
            values.append(try value(&scanner))
            expectingValue = false
        }
    }
}

/// Reads one line from the left.
private struct Scanner {
    var rest: Substring

    init(_ line: Substring) {
        rest = line
    }

    var atEnd: Bool { rest.isEmpty }
    var peek: Character? { rest.first }

    mutating func advance() {
        rest = rest.dropFirst()
    }

    mutating func skipSpace() {
        rest = rest.drop { $0 == " " || $0 == "\t" }
    }

    /// Takes `character`, after any space, if it is next.
    mutating func take(_ character: Character) -> Bool {
        skipSpace()
        guard rest.first == character else { return false }
        advance()
        return true
    }

    /// Whether nothing but space and a comment is left.
    mutating func onlyCommentLeft() -> Bool {
        skipSpace()
        return atEnd || peek == "#"
    }

    /// `first.second."third part"`: the parts of a key or a table name.
    mutating func keyPath() -> [String]? {
        var parts: [String] = []
        while true {
            skipSpace()
            guard let first = peek else { return nil }
            if first == "\"" || first == "'" {
                guard let part = try? string() else { return nil }
                parts.append(part)
            } else {
                let bare = rest.prefix { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "_" || $0 == "-") }
                guard !bare.isEmpty else { return nil }
                parts.append(String(bare))
                rest = rest.dropFirst(bare.count)
            }
            skipSpace()
            guard peek == "." else { return parts }
            advance()
        }
    }

    /// A string in double quotes, with escapes, or in single quotes,
    /// without.
    mutating func string() throws -> String {
        guard let quote = peek else { throw problem("there is no value") }
        advance()
        var text = ""
        while let character = peek {
            advance()
            if character == quote { return text }
            guard character == "\\", quote == "\"" else {
                text.append(character)
                continue
            }
            guard let escape = peek else { break }
            advance()
            switch escape {
            case "\"": text.append("\"")
            case "\\": text.append("\\")
            case "n": text.append("\n")
            case "t": text.append("\t")
            case "r": text.append("\r")
            case "b": text.append("\u{8}")
            case "f": text.append("\u{C}")
            case "u", "U":
                let count = escape == "u" ? 4 : 8
                let digits = rest.prefix(count)
                guard digits.count == count, let code = UInt32(digits, radix: 16), let scalar = Unicode.Scalar(code) else {
                    throw problem("\\\(escape) needs \(count) hexadecimal digits that name a character")
                }
                rest = rest.dropFirst(count)
                text.unicodeScalars.append(scalar)
            default:
                throw problem("\\\(escape) is not an escape; write \\\\ for a backslash")
            }
        }
        throw problem("this string is never closed with \(quote)")
    }

    /// A number or a boolean: everything up to a space, a comma, a
    /// bracket, or a comment.
    mutating func scalar() throws -> TOMLValue {
        let word = rest.prefix { !" \t,]#".contains($0) }
        rest = rest.dropFirst(word.count)
        switch word {
        case "true": return .boolean(true)
        case "false": return .boolean(false)
        case "inf", "+inf": return .float(.infinity)
        case "-inf": return .float(-.infinity)
        case "nan", "+nan", "-nan": return .float(.nan)
        default: break
        }
        let digits = word.replacingOccurrences(of: "_", with: "")
        var unsigned = Substring(digits)
        let negative = unsigned.first == "-"
        if unsigned.first == "+" || negative { unsigned = unsigned.dropFirst() }
        for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] where unsigned.hasPrefix(prefix) {
            guard !negative, digits.first != "+", let value = Int64(unsigned.dropFirst(2), radix: radix) else {
                throw problem("\(word) is not a number")
            }
            return .integer(value)
        }
        guard let first = unsigned.first, first.isNumber else {
            throw problem("\(word) is not a value: strings go in quotes")
        }
        if unsigned.allSatisfy(\.isNumber) {
            guard let value = Int64(digits) else { throw problem("\(word) is too large a number") }
            return .integer(value)
        }
        if let value = Double(digits), value.isFinite { return .float(value) }
        if unsigned.contains("-") || unsigned.contains(":") {
            throw problem("\(word) looks like a date or a time, which drift does not read")
        }
        throw problem("\(word) is not a number")
    }

    private func problem(_ message: String) -> Problem {
        Problem(message)
    }
}
