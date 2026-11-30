import Testing
@testable import DriftCore

@Suite("RGBColor")
struct RGBColorTests {
    // Ghostty 1.4.0 accepts six or three hex digits, with or without the
    // leading `#`, in either case (measured with `ghostty +show-config`).
    @Test("Parses the hex forms Ghostty accepts", arguments: [
        ("#aabbcc", 0xAA, 0xBB, 0xCC),
        ("aabbcc", 0xAA, 0xBB, 0xCC),
        ("#AABBCC", 0xAA, 0xBB, 0xCC),
        ("AABBCC", 0xAA, 0xBB, 0xCC),
        ("#AbCdEf", 0xAB, 0xCD, 0xEF),
        ("#1e1e2e", 0x1E, 0x1E, 0x2E),
        ("#000000", 0x00, 0x00, 0x00),
        ("#ffffff", 0xFF, 0xFF, 0xFF),
        ("#abc", 0xAA, 0xBB, 0xCC),
        ("abc", 0xAA, 0xBB, 0xCC),
        ("#FFF", 0xFF, 0xFF, 0xFF),
        ("012", 0x00, 0x11, 0x22),
    ] as [(String, UInt8, UInt8, UInt8)])
    func parses(text: String, red: UInt8, green: UInt8, blue: UInt8) {
        #expect(RGBColor(hex: text) == RGBColor(red: red, green: green, blue: blue, alpha: 255))
    }

    @Test("Rejects everything else", arguments: [
        "", "#", "#a", "#ab", "#abcd", "#abcde", "#aabbccd", "#aabbccdd", "aabbccdd",
        "#ggg", "#gghhii", "#aabbcg", "0xaabbcc", "##aabbcc", "#aabbcc#", "#aab#cc",
        " #aabbcc", "#aabbcc ", "#aab bcc", "#aabbcc # note", "\"#aabbcc\"",
        "+aabbc", "-aabbc", "#+12345", "#-12345", "#1.2345",
        // Not ASCII: fullwidth digits, which Unicode still calls hex digits.
        "#\u{FF11}\u{FF11}2233", "\u{FF41}\u{FF42}\u{FF43}",
        // Ghostty also takes X11 names and `rgb:` specs; drift does not.
        "red", "Red", "rgb:aa/bb/cc",
    ])
    func rejects(text: String) {
        #expect(RGBColor(hex: text) == nil)
    }

    @Test("Colors are opaque unless given an alpha")
    func alpha() {
        #expect(RGBColor(red: 1, green: 2, blue: 3).alpha == 255)
        #expect(RGBColor(red: 1, green: 2, blue: 3, alpha: 128).alpha == 128)
        #expect(RGBColor(red: 1, green: 2, blue: 3) != RGBColor(red: 1, green: 2, blue: 3, alpha: 128))
    }

    @Test("Describes itself as lowercase hex, with alpha only when translucent")
    func description() {
        #expect(RGBColor(red: 0xAB, green: 0xCD, blue: 0xEF).description == "#abcdef")
        #expect(RGBColor(red: 0, green: 0x0A, blue: 0xFF).description == "#000aff")
        #expect(RGBColor(red: 0xAB, green: 0xCD, blue: 0xEF, alpha: 0x80).description == "#abcdef80")
    }

    @Test("Round-trips through its description", arguments: ["#000000", "#1e1e2e", "#89b4fa", "#ffffff"])
    func roundTrips(text: String) {
        #expect(RGBColor(hex: text)?.description == text)
    }

    @Test("Mixes channel by channel, rounding to the nearest step")
    func mixes() {
        let black = RGBColor(red: 0, green: 0, blue: 0)
        let white = RGBColor(red: 255, green: 255, blue: 255)
        #expect(black.mixed(with: white, by: 0) == black)
        #expect(black.mixed(with: white, by: 1) == white)
        // 127.5 rounds away from zero.
        #expect(black.mixed(with: white, by: 0.5) == RGBColor(red: 128, green: 128, blue: 128))
        #expect(white.mixed(with: black, by: 0.2) == RGBColor(red: 204, green: 204, blue: 204))

        let from = RGBColor(red: 0, green: 100, blue: 200, alpha: 255)
        let to = RGBColor(red: 100, green: 200, blue: 0, alpha: 55)
        #expect(from.mixed(with: to, by: 0.25) == RGBColor(red: 25, green: 125, blue: 150, alpha: 205))
    }

    @Test("A mix amount outside 0...1 is clamped")
    func mixClamps() {
        let from = RGBColor(red: 10, green: 20, blue: 30)
        let to = RGBColor(red: 200, green: 210, blue: 220)
        #expect(from.mixed(with: to, by: -1) == from)
        #expect(from.mixed(with: to, by: 2) == to)
        #expect(from.mixed(with: to, by: .nan) == from)
    }
}
