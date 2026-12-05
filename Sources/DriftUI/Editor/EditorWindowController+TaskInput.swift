import AppKit
import DriftCore

// Typing to a task: while a task runs, what is typed in its tab goes to
// it, a line at a time. The line being typed shows at the end of the
// tab, after what the task has printed, and Return sends it. Control-C
// interrupts the task and Control-D ends its input, as in a terminal.
// Keys that are not typing (the arrows, the menus' keys) do what they
// always do, and once the task has ended every key edits the text.

extension EditorWindowController {
    /// Does what `event` asks of the task whose tab `view` shows, if a
    /// task is running there. False if the key is not the task's.
    func taskKey(_ event: NSEvent, in view: EditorView) -> Bool {
        guard let entry = running[view.document.id], let tab = tabs.first(where: { $0.id == view.document.id }) else {
            return false
        }
        let modifiers = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        guard !modifiers.contains(.command) else { return false }
        let key = event.charactersIgnoringModifiers ?? ""
        if modifiers.contains(.control) {
            switch key {
            case "c":
                entry.run.interrupt()
                return true
            case "d":
                // On a line with something typed, that is sent as it
                // is; on an empty one, it is the end of the input.
                if entry.typed.isEmpty {
                    entry.run.endInput()
                } else {
                    entry.run.send(entry.typed)
                    entry.reader.skip(entry.typed)
                    entry.typed = ""
                }
                return true
            default:
                return false
            }
        }
        let characters = event.characters ?? ""
        switch characters {
        case "\r", "\n", "\u{03}":
            // Return, and Enter on the keypad.
            let line = entry.typed + "\n"
            entry.typed = ""
            entry.run.send(line)
            entry.reader.skip(line)
            write("\n", to: tab)
            return true
        case "\u{7f}":
            // Delete takes back what was typed, and only that.
            if let last = entry.typed.last {
                entry.typed.removeLast()
                erase(String(last), from: tab)
            }
            return true
        default:
            guard Self.isTyping(characters) else { return false }
            entry.typed += characters
            write(characters, to: tab)
            return true
        }
    }

    /// Whether `characters` are something typed: text, or a tab, and
    /// not a key that moves or does something (the arrows and the
    /// function keys come as characters of their own).
    static func isTyping(_ characters: String) -> Bool {
        !characters.isEmpty && characters.unicodeScalars.allSatisfy { scalar in
            (scalar.value >= 0x20 || scalar == "\t") && scalar.value != 0x7F && !(0xF700...0xF8FF).contains(scalar.value)
        }
    }

    /// Takes `text` off the end of `tab`'s document.
    private func erase(_ text: String, from tab: WindowTab) {
        guard let length = try? tab.document.info().length else { return }
        let start = length - min(length, UInt64(text.utf16.count))
        _ = try? tab.document.replace(TextRange(start: start, end: length), with: "")
        write("", to: tab)
    }
}
