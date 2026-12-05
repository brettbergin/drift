import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Markdown a server wrote, as a panel by the caret draws it: what a
/// list's item and a table's row look like.
@MainActor
@Suite("A panel's Markdown, drawn")
struct TipStyleTests {
    private func drawn(_ markdown: String) -> NSAttributedString {
        TipStyle.attributed(HoverText.styled(markdown, markdown: true), theme: .standard)
    }

    @Test("What wraps of a list's item is set in under its words, and prose is not set in at all")
    func items() throws {
        let drawn = drawn("About:\n- an item\n  - an inner one")
        #expect(drawn.string == "About:\n\u{2022} an item\n  \u{2022} an inner one")
        func indent(at index: Int) -> CGFloat {
            (drawn.attribute(.paragraphStyle, at: index, effectiveRange: nil) as? NSParagraphStyle)?.headIndent ?? 0
        }
        #expect(indent(at: 0) == 0)
        let outer = indent(at: 8)
        let inner = indent(at: 20)
        #expect(outer > 0)
        #expect(inner > outer, "one inside another is set in further")
        // As wide as its bullet and the space after it.
        let mark = NSAttributedString(string: "\u{2022} ", attributes: [.font: TipStyle.prose]).size().width
        #expect(abs(outer - ceil(mark)) < 0.5)
    }

    @Test("A table's rows are in the editor's font, so that its columns line up, and its heading is bold")
    func tables() throws {
        let drawn = drawn("Fields:\n\n| a | b |\n|---|---|\n| long | 2 |")
        #expect(drawn.string == "Fields:\n\na     b\nlong  2")
        func font(at index: Int) throws -> NSFont {
            try #require(drawn.attribute(.font, at: index, effectiveRange: nil) as? NSFont)
        }
        #expect(try font(at: 0).fontName == TipStyle.prose.fontName)
        let heading = try font(at: 9)
        let row = try font(at: 17)
        #expect(row.fontName == TipStyle.code.fontName)
        #expect(NSFontManager.shared.traits(of: heading).contains(.boldFontMask))
        #expect(!NSFontManager.shared.traits(of: row).contains(.boldFontMask))
        // Every row is as wide as every other up to its last column.
        let widths = ["a     b", "long  2"].map {
            NSAttributedString(string: String($0.prefix(6)), attributes: [.font: row]).size().width
        }
        #expect(widths[0] == widths[1])
    }
}
