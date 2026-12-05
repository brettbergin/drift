import AppKit
import DriftCore

/// A feature's mark of a line: a dot in the margin, in one of a few
/// colours, with a note that is shown when the pointer is on it.
public struct FeatureMark: Equatable, Sendable {
    /// The colour's name, as the engine keeps it (`marks.set`).
    public var color: String
    /// What it says. Several features' marks of one line say one
    /// under another.
    public var note: String

    public init(color: String, note: String) {
        self.color = color
        self.note = note
    }

    /// The colour it is drawn in. A name that is not known is blue.
    var drawn: NSColor {
        switch color {
        case "green": .systemGreen
        case "yellow": .systemYellow
        case "orange": .systemOrange
        case "red": .systemRed
        case "purple": .systemPurple
        case "gray": .systemGray
        default: .systemBlue
        }
    }

    /// The marks the engine lists for a document (`marks.list`), by
    /// line. A line that more than one feature marked has the colour
    /// of the first, and every note.
    public static func byLine(_ listed: JSONValue) -> [UInt64: FeatureMark] {
        var marks: [UInt64: FeatureMark] = [:]
        for mark in listed["marks"]?.array ?? [] {
            // Flow's marks of its path are drawn as flow's.
            guard mark["owner"]?.string != FlowMarks.owner, let number = mark["line"]?.number, let line = UInt64(exactly: number)
            else { continue }
            let note = mark["note"]?.string ?? ""
            if var there = marks[line] {
                if !note.isEmpty { there.note = there.note.isEmpty ? note : there.note + "\n" + note }
                marks[line] = there
            } else {
                marks[line] = FeatureMark(color: mark["color"]?.string ?? "blue", note: note)
            }
        }
        return marks
    }
}
