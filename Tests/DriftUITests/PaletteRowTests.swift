import AppKit
import Testing
@testable import DriftUI

/// One line of the palette: what it is, and beside it what there is to
/// say of it. Both are on that one line, however long either is.
@MainActor
@Suite("A row of the palette")
struct PaletteRowTests {
    private func row(_ title: String, _ detail: String, width: CGFloat = 560) -> PaletteRow {
        let item = PaletteItem(title: title, detail: detail) {}
        let row = PaletteRow(result: PaletteModel.Result(item: item, positions: []), selected: false, theme: .standard)
        row.frame = NSRect(x: 0, y: 0, width: width, height: 30)
        row.layoutSubtreeIfNeeded()
        return row
    }

    /// What a commit's line in the log is like: longer than a row.
    private let subject = "Marks beside the lines git would call changed, and staging the change at the caret"
    private let about = "396e144   Brett Bergin   2026-11-30   HEAD -> brettbergin/m3-syntax"

    @Test("How a row's room is shared between what a thing is and what is said of it")
    func share() {
        // Room for both: each has what it needs.
        var shared = PaletteRow.share(title: 100, detail: 200, of: 540)
        #expect(shared.title == 100)
        #expect(shared.detail == 200)
        // A long title and a short detail: the detail is whole, and the
        // title has the rest, less the space between.
        shared = PaletteRow.share(title: 900, detail: 100, of: 540)
        #expect(shared.title == 428)
        #expect(shared.detail == 100)
        // Both long: the title has six tenths, the detail what is left.
        shared = PaletteRow.share(title: 900, detail: 400, of: 540)
        #expect(shared.title == 324)
        #expect(shared.detail == 204)
        // A title that needs less than its six tenths leaves the rest.
        shared = PaletteRow.share(title: 200, detail: 400, of: 540)
        #expect(shared.title == 200)
        #expect(shared.detail == 328)
        // Nothing said of it: the title has the row.
        shared = PaletteRow.share(title: 900, detail: 0, of: 540)
        #expect(shared.title == 540)
        #expect(shared.detail == 0)
        shared = PaletteRow.share(title: 100, detail: 0, of: 540)
        #expect(shared.title == 100)
        // No room at all is no room, not less than none.
        shared = PaletteRow.share(title: 100, detail: 100, of: 0)
        #expect(shared.title == 0)
        #expect(shared.detail == 0)
    }

    @Test("A title longer than the row is cut short on its one line, and does not run into what is beside it")
    func longTitle() {
        let row = row(subject, about)
        let (title, detail) = (row.titleLabel.frame, row.detailLabel.frame)
        let oneLine = row.titleLabel.cell?.cellSize.height ?? 0
        #expect(title.height <= oneLine + 0.5, "one line, not \(title.height / max(oneLine, 1))")
        #expect(row.titleLabel.maximumNumberOfLines == 1)
        #expect(row.titleLabel.lineBreakMode == .byTruncatingTail)
        // Styled text is cut as its own style says, whatever its field
        // says: without this the title was clipped with no mark.
        let style = row.titleLabel.attributedStringValue.attribute(.paragraphStyle, at: 0, effectiveRange: nil)
        #expect((style as? NSParagraphStyle)?.lineBreakMode == .byTruncatingTail)
        #expect(title.minX == 10)
        #expect(title.maxX + 12 <= detail.minX + 0.5, "the title ends before the detail begins")
        #expect(detail.maxX <= row.bounds.maxX - 10 + 0.5)
        #expect(title.minY >= 0 && title.maxY <= row.bounds.height, "inside its row")
        #expect(detail.minY >= 0 && detail.maxY <= row.bounds.height)
        #expect(title.width == 324, "six tenths of the room: \(title.width)")
    }

    @Test("With room for both, each is as wide as it needs, the detail at the right")
    func roomForBoth() {
        let row = row("Fetch", "Git")
        let (title, detail) = (row.titleLabel.frame, row.detailLabel.frame)
        #expect(title.minX == 10)
        #expect(title.width == ceil(row.titleLabel.cell?.cellSize.width ?? 0))
        #expect(detail.maxX == row.bounds.maxX - 10)
        #expect(detail.width == ceil(row.detailLabel.cell?.cellSize.width ?? 0))
        #expect(title.maxX < detail.minX)
    }

    @Test("A row with nothing said of it gives its title the row")
    func noDetail() {
        let row = row(subject + " " + subject, "")
        #expect(row.titleLabel.frame.width == 540)
        #expect(row.detailLabel.frame.width == 0)
    }
}
