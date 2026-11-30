/// An sRGB color, 8 bits a channel, with no AppKit in it.
///
/// `init?(hex:)` reads the hex forms a Ghostty configuration may use: six
/// digits, or three with each digit doubled, with or without a leading `#`,
/// in either case. Measured against Ghostty 1.4.0 (`ghostty +show-config`):
/// `#abc` and `abc` both read as `#aabbcc`; four, five, seven, and eight
/// digits are errors, so there is no `#rrggbbaa`.
///
/// Ghostty also accepts X11 color names (`red`) and `rgb:rr/gg/bb`. drift
/// does not carry the X11 table, so those read as nil here and surface as
/// an invalid value. None of the 819 themes Ghostty 1.4.0 ships uses them.
public struct RGBColor: Equatable, Hashable, Sendable, CustomStringConvertible {
    public var red: UInt8
    public var green: UInt8
    public var blue: UInt8
    /// 255 is opaque. Nothing in a Ghostty configuration sets this; it is
    /// here so chrome can carry a translucent color without AppKit.
    public var alpha: UInt8

    public init(red: UInt8, green: UInt8, blue: UInt8, alpha: UInt8 = 255) {
        self.red = red
        self.green = green
        self.blue = blue
        self.alpha = alpha
    }

    /// Nil unless `text` is exactly `rrggbb` or `rgb` in ASCII hex digits,
    /// optionally after one `#`. No surrounding whitespace: the config
    /// reader trims values before they get here.
    public init?(hex text: String) {
        var digits = text.utf8[...]
        if digits.first == UInt8(ascii: "#") { digits = digits.dropFirst() }
        guard digits.count == 3 || digits.count == 6 else { return nil }

        var nibbles: [UInt8] = []
        for byte in digits {
            guard let nibble = Self.nibble(byte) else { return nil }
            nibbles.append(nibble)
        }
        if nibbles.count == 3 {
            // A doubled digit: 0xA becomes 0xAA.
            self.init(red: nibbles[0] * 17, green: nibbles[1] * 17, blue: nibbles[2] * 17)
        } else {
            self.init(
                red: nibbles[0] << 4 | nibbles[1],
                green: nibbles[2] << 4 | nibbles[3],
                blue: nibbles[4] << 4 | nibbles[5]
            )
        }
    }

    /// The value of one ASCII hex digit. Bytes, not Characters: Unicode
    /// counts fullwidth digits as hex digits, and Ghostty does not.
    private static func nibble(_ byte: UInt8) -> UInt8? {
        switch byte {
        case UInt8(ascii: "0") ... UInt8(ascii: "9"): byte - UInt8(ascii: "0")
        case UInt8(ascii: "a") ... UInt8(ascii: "f"): byte - UInt8(ascii: "a") + 10
        case UInt8(ascii: "A") ... UInt8(ascii: "F"): byte - UInt8(ascii: "A") + 10
        default: nil
        }
    }

    /// `#rrggbb` in lowercase, or `#rrggbbaa` when not opaque.
    public var description: String {
        let channels = alpha == 255 ? [red, green, blue] : [red, green, blue, alpha]
        return "#" + channels.map(Self.hex).joined()
    }

    private static func hex(_ value: UInt8) -> String {
        let digits = Array("0123456789abcdef")
        return String([digits[Int(value >> 4)], digits[Int(value & 0xF)]])
    }

    /// This color moved `amount` of the way to `other`: 0 is this color,
    /// 1 is `other`. Each channel (alpha too) moves in a straight line and
    /// rounds to the nearest step. An amount outside 0...1 is clamped, and
    /// a NaN counts as 0.
    public func mixed(with other: RGBColor, by amount: Double) -> RGBColor {
        let fraction = amount.isNaN ? 0 : min(max(amount, 0), 1)
        func channel(_ from: UInt8, _ to: UInt8) -> UInt8 {
            UInt8((Double(from) + (Double(to) - Double(from)) * fraction).rounded())
        }
        return RGBColor(
            red: channel(red, other.red),
            green: channel(green, other.green),
            blue: channel(blue, other.blue),
            alpha: channel(alpha, other.alpha)
        )
    }
}
