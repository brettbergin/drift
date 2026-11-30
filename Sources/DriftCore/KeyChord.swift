import Foundation

/// A key and the modifiers held with it, written the way Ghostty writes
/// one: `cmd+shift+d`, `ctrl+g`, `cmd+opt+left`.
///
/// A chord becomes a menu shortcut, so it has to be one that typing does
/// not need: it must hold Command or Control, unless its key is a
/// function key.
public struct KeyChord: Hashable, Sendable, CustomStringConvertible {
    public struct Modifiers: OptionSet, Hashable, Sendable {
        public let rawValue: Int

        public init(rawValue: Int) {
            self.rawValue = rawValue
        }

        public static let control = Modifiers(rawValue: 1)
        public static let option = Modifiers(rawValue: 2)
        public static let shift = Modifiers(rawValue: 4)
        public static let command = Modifiers(rawValue: 8)
    }

    /// A key that is named instead of typed.
    public enum Named: String, CaseIterable, Sendable {
        case left, right, up, down
        case `return`, tab, space, escape, delete
        case forwardDelete = "forward_delete"
        case home, end
        case pageUp = "page_up"
        case pageDown = "page_down"
        case f1, f2, f3, f4, f5, f6, f7, f8, f9, f10, f11, f12

        var isFunctionKey: Bool {
            rawValue.hasPrefix("f") && rawValue.dropFirst().allSatisfy(\.isNumber)
        }
    }

    public enum Key: Hashable, Sendable {
        /// A key by the character it types, in lower case.
        case character(Character)
        case named(Named)
    }

    public let key: Key
    public let modifiers: Modifiers

    /// Other names for a modifier, and the one this prints.
    private static let modifierNames: [(names: [String], modifier: Modifiers)] = [
        (["ctrl", "control"], .control),
        (["opt", "option", "alt"], .option),
        (["shift"], .shift),
        (["cmd", "command", "super"], .command),
    ]

    private static let keyAliases = ["enter": "return", "esc": "escape", "backspace": "delete", "plus": "+"]

    /// Reads `cmd+shift+d`. The parts may be in any order and any case,
    /// with spaces around them. Nil if this is not a chord, or is one
    /// that would take a key you type with.
    public init?(_ text: String) {
        var text = text.trimmingCharacters(in: .whitespaces).lowercased()
        // The plus key itself, written as the last part.
        var plusKey = false
        if text.hasSuffix("++") {
            plusKey = true
            text.removeLast(2)
        }
        var parts = text.isEmpty ? [] : text.split(separator: "+", omittingEmptySubsequences: false)
            .map { $0.trimmingCharacters(in: .whitespaces) }
        if plusKey { parts.append("+") }
        guard let last = parts.popLast(), !last.isEmpty else { return nil }

        var modifiers: Modifiers = []
        for part in parts {
            guard let modifier = Self.modifierNames.first(where: { $0.names.contains(part) })?.modifier,
                  !modifiers.contains(modifier)
            else { return nil }
            modifiers.insert(modifier)
        }

        let name = Self.keyAliases[last] ?? last
        let key: Key
        if let named = Named(rawValue: name) {
            key = .named(named)
        } else if name.count == 1, let character = name.first, !character.isWhitespace,
                  !Self.modifierNames.contains(where: { $0.names.contains(name) }) {
            key = .character(character)
        } else {
            return nil
        }

        let isFunctionKey = if case let .named(named) = key { named.isFunctionKey } else { false }
        guard isFunctionKey || modifiers.contains(.command) || modifiers.contains(.control) else { return nil }
        self.key = key
        self.modifiers = modifiers
    }

    /// `ctrl+opt+shift+cmd+key`: the modifiers in the order macOS shows
    /// them, then the key. `init` reads it back.
    public var description: String {
        var parts = Self.modifierNames.filter { modifiers.contains($0.modifier) }.map { $0.names[0] }
        switch key {
        case let .character(character): parts.append(String(character))
        case let .named(named): parts.append(named.rawValue)
        }
        return parts.joined(separator: "+")
    }
}
