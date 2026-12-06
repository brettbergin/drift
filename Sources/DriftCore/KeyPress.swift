/// A key as it is pressed, made into the chord a keys file would name:
/// how the Settings window takes a new key for a command.
extension KeyChord {
    /// The keys that are named and not typed, by the Mac's key code.
    private static let namedKeyCodes: [UInt16: Named] = [
        123: .left, 124: .right, 125: .down, 126: .up, 36: .return, 76: .return, 48: .tab, 49: .space, 53: .escape,
        51: .delete, 117: .forwardDelete, 115: .home, 119: .end, 116: .pageUp, 121: .pageDown,
        122: .f1, 120: .f2, 99: .f3, 118: .f4, 96: .f5, 97: .f6, 98: .f7, 100: .f8, 101: .f9, 109: .f10, 103: .f11, 111: .f12,
    ]

    /// The chord for a key pressed with these modifiers held: the key
    /// by its code if it is one that is named, and otherwise by `base`,
    /// what the key types with no modifier held. Nil if that is not a
    /// chord a command can have: one with neither Command nor Control
    /// that is not a function key.
    public init?(keyCode: UInt16, base: String, control: Bool, option: Bool, shift: Bool, command: Bool) {
        var parts: [String] = []
        if control { parts.append("ctrl") }
        if option { parts.append("opt") }
        if shift { parts.append("shift") }
        if command { parts.append("cmd") }
        if let named = Self.namedKeyCodes[keyCode] {
            parts.append(named.rawValue)
        } else {
            guard base.count == 1, let character = base.lowercased().first, !character.isWhitespace else { return nil }
            parts.append(String(character))
        }
        self.init(parts.joined(separator: "+"))
    }

    /// The chord the way a menu prints it: modifier symbols, then the
    /// key.
    public var symbols: String {
        var text = ""
        if modifiers.contains(.control) { text += "\u{2303}" }
        if modifiers.contains(.option) { text += "\u{2325}" }
        if modifiers.contains(.shift) { text += "\u{21E7}" }
        if modifiers.contains(.command) { text += "\u{2318}" }
        switch key {
        case let .character(character):
            return text + String(character).uppercased()
        case let .named(named):
            let names: [Named: String] = [
                .left: "\u{2190}", .right: "\u{2192}", .up: "\u{2191}", .down: "\u{2193}", .return: "\u{21A9}", .tab: "\u{21E5}",
                .space: "Space", .escape: "\u{238B}", .delete: "\u{232B}", .forwardDelete: "\u{2326}", .home: "\u{2196}",
                .end: "\u{2198}", .pageUp: "\u{21DE}", .pageDown: "\u{21DF}",
            ]
            return text + (names[named] ?? named.rawValue.uppercased())
        }
    }
}
