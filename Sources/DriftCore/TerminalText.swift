/// What a terminal would show of what a program printed: the text, and
/// the stretches of it in a color, bold, or underlined.
///
/// A program colors what it prints with SGR escapes ("ESC [ 31 m"):
/// the sixteen colors, the 256, true color, bold, and underline, each
/// until it is turned off or everything is reset. Those are read into
/// runs; everything else a terminal would act on and not show (cursor
/// moves, a window title) is left out. A line ending is one line feed,
/// and a line drawn over itself is a line for each time it was drawn.
///
/// What a program prints comes in pieces, and a piece may end in the
/// middle of an escape or between a carriage return and its line feed:
/// such an end is held until the next piece. A style goes on from one
/// piece to the next. Each run says which line it is on, counted from
/// the first text read, and its columns in UTF-16 units, as the editor
/// counts them.
public struct TerminalText {
    /// A color as a program asks for it.
    public enum Color: Equatable, Hashable, Sendable {
        /// One of the 256: the sixteen of the theme, then a cube of
        /// colors, then grays.
        case palette(Int)
        /// One exactly, from true color.
        case rgb(RGBColor)

        /// The color itself, the sixteen being `sixteen`, the theme's.
        public func rgb(_ sixteen: [RGBColor]) -> RGBColor {
            switch self {
            case let .rgb(color):
                return color
            case let .palette(index):
                if index < 16 {
                    return sixteen.indices.contains(index) ? sixteen[index] : RGBColor(red: 0, green: 0, blue: 0)
                }
                if index < 232 {
                    // Six levels each of red, green, and blue.
                    let levels: [UInt8] = [0, 95, 135, 175, 215, 255]
                    let cube = index - 16
                    return RGBColor(red: levels[cube / 36], green: levels[cube / 6 % 6], blue: levels[cube % 6])
                }
                let gray = UInt8(8 + 10 * (min(index, 255) - 232))
                return RGBColor(red: gray, green: gray, blue: gray)
            }
        }
    }

    /// How a stretch of text is drawn. Nil colors are the text's own
    /// and no background.
    public struct Style: Equatable, Hashable, Sendable {
        public var foreground: Color?
        public var background: Color?
        public var bold: Bool
        public var underline: Bool

        public init(foreground: Color? = nil, background: Color? = nil, bold: Bool = false, underline: Bool = false) {
            self.foreground = foreground
            self.background = background
            self.bold = bold
            self.underline = underline
        }

        /// Text as it is when nothing has been asked for.
        public static let plain = Style()
    }

    /// A stretch of one line in a style that is not plain: from column
    /// `start` up to `end`, in UTF-16 units.
    public struct Run: Equatable, Hashable, Sendable {
        public var line: Int
        public var start: Int
        public var end: Int
        public var style: Style

        public init(line: Int, start: Int, end: Int, style: Style) {
            self.line = line
            self.start = start
            self.end = end
            self.style = style
        }
    }

    /// The style asked for last, which what comes next is in.
    public private(set) var style = Style.plain
    /// The line the next text goes on, and the column on it.
    public private(set) var line = 0
    public private(set) var column = 0
    /// The end of the last piece, if it stopped inside an escape or
    /// just after a carriage return.
    private var held: [Unicode.Scalar] = []

    public init() {}

    /// The text to show of `piece`, and the runs of it that are not
    /// plain.
    public mutating func take(_ piece: String) -> (text: String, runs: [Run]) {
        let scalars = held + Array(piece.unicodeScalars)
        held = []
        var out = String.UnicodeScalarView()
        var runs: [Run] = []
        // Where on this line the stretch in the current style began.
        var stretch = column

        func endStretch() {
            if style != .plain, column > stretch {
                runs.append(Run(line: line, start: stretch, end: column, style: style))
            }
            stretch = column
        }

        func newLine() {
            endStretch()
            out.append("\n")
            line += 1
            column = 0
            stretch = 0
        }

        var index = 0
        reading: while index < scalars.count {
            let scalar = scalars[index]
            switch scalar {
            case "\u{1b}":
                guard index + 1 < scalars.count else {
                    held = Array(scalars[index...])
                    break reading
                }
                let kind = scalars[index + 1]
                if kind == "[" {
                    // A control sequence: parameters, then one letter.
                    guard let last = scalars[(index + 2)...].firstIndex(where: { (0x40...0x7E).contains($0.value) }) else {
                        held = Array(scalars[index...])
                        break reading
                    }
                    if scalars[last] == "m" {
                        endStretch()
                        select(String(String.UnicodeScalarView(scalars[(index + 2)..<last])))
                    }
                    index = last + 1
                } else if kind == "]" {
                    // An operating system command: to a bell, or to
                    // escape and backslash.
                    var end: Int?
                    var at = index + 2
                    while at < scalars.count {
                        if scalars[at] == "\u{07}" {
                            end = at + 1
                            break
                        }
                        if scalars[at] == "\u{1b}" {
                            if at + 1 < scalars.count { end = at + 2 }
                            break
                        }
                        at += 1
                    }
                    guard let end else {
                        held = Array(scalars[index...])
                        break reading
                    }
                    index = end
                } else {
                    // Any other escape is two characters, both gone.
                    index += 2
                }
            case "\r":
                // With a line feed, a line ending; alone, the line is
                // about to be drawn again. Which, the next piece may say.
                guard index + 1 < scalars.count else {
                    held = ["\r"]
                    break reading
                }
                newLine()
                index += scalars[index + 1] == "\n" ? 2 : 1
            case "\n":
                newLine()
                index += 1
            default:
                out.append(scalar)
                column += UTF16.width(scalar)
                index += 1
            }
        }
        endStretch()
        return (String(out), runs)
    }

    /// What is left when there are no more pieces: a carriage return
    /// is a line ending, and an escape cut off is nothing.
    public mutating func finish() -> (text: String, runs: [Run]) {
        let ending = held == ["\r"]
        held = []
        return ending ? take("\n") : ("", [])
    }

    /// Counts `text`, put in after what has been read so far by
    /// someone else (what was typed, say), so that the runs after it
    /// are on the lines and columns they are.
    public mutating func skip(_ text: String) {
        for scalar in text.unicodeScalars {
            if scalar == "\n" {
                line += 1
                column = 0
            } else {
                column += UTF16.width(scalar)
            }
        }
    }

    /// Applies the parameters of an SGR escape: what is between "ESC ["
    /// and "m".
    private mutating func select(_ parameters: String) {
        let parts = parameters.isEmpty ? ["0"] : parameters.split(separator: ";", omittingEmptySubsequences: false).map(String.init)
        var index = 0
        while index < parts.count {
            let part = parts[index]
            index += 1
            if part.contains(":") {
                // The colon form keeps a code's own parameters together:
                // 38:2::r:g:b, 38:5:n, 4:3.
                let values = part.split(separator: ":", omittingEmptySubsequences: false).map { Int($0) }
                guard let code = values.first ?? nil else { continue }
                if code == 38 || code == 48 {
                    let color = Self.color(Array(values.dropFirst()))
                    if code == 38 { style.foreground = color } else { style.background = color }
                } else if code == 4 {
                    style.underline = (values.count > 1 ? values[1] : 1) != 0
                } else {
                    apply(code)
                }
                continue
            }
            let code = Int(part) ?? 0
            guard code == 38 || code == 48 else {
                apply(code)
                continue
            }
            // 38;5;n and 38;2;r;g;b take the parameters after them.
            let mode = index < parts.count ? Int(parts[index]) : nil
            let count = mode == 5 ? 2 : mode == 2 ? 4 : 1
            let values = parts[min(index, parts.count)..<min(index + count, parts.count)].map { Int($0) }
            index += count
            let color = Self.color(values)
            if code == 38 { style.foreground = color } else { style.background = color }
        }
    }

    /// A color from what follows 38 or 48: 5 and an index, or 2 and
    /// red, green, and blue (with, in the colon form, perhaps a color
    /// space before them). Nil if it is neither.
    private static func color(_ values: [Int?]) -> Color? {
        guard let mode = values.first ?? nil else { return nil }
        func channel(_ value: Int?) -> UInt8 { UInt8(min(max(value ?? 0, 0), 255)) }
        if mode == 5, values.count >= 2, let index = values[1] {
            return .palette(min(max(index, 0), 255))
        }
        if mode == 2, values.count >= 4 {
            let rgb = values.suffix(3).map(channel)
            return .rgb(RGBColor(red: rgb[0], green: rgb[1], blue: rgb[2]))
        }
        return nil
    }

    /// Applies one SGR code that stands alone.
    private mutating func apply(_ code: Int) {
        switch code {
        case 0: style = .plain
        case 1: style.bold = true
        case 22: style.bold = false
        case 4, 21: style.underline = true
        case 24: style.underline = false
        case 30...37: style.foreground = .palette(code - 30)
        case 39: style.foreground = nil
        case 40...47: style.background = .palette(code - 40)
        case 49: style.background = nil
        case 90...97: style.foreground = .palette(code - 90 + 8)
        case 100...107: style.background = .palette(code - 100 + 8)
        default: break
        }
    }
}
