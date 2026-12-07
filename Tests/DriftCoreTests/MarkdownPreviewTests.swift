import Foundation
import Testing
@testable import DriftCore

/// Toggle Markdown Preview: a Markdown file drawn as what it says, read
/// as a hover is, but all of it, in a tab of its own beside the file.
@Suite("Markdown preview")
struct MarkdownPreviewTests {
    @Test("Only a document in the Markdown pack is previewed")
    func previews() {
        #expect(MarkdownPreview.previews(language: "markdown"))
        #expect(!MarkdownPreview.previews(language: "python"))
        #expect(!MarkdownPreview.previews(language: nil))
    }

    @Test("Every line is kept, past the thirty a hover stops at")
    func everyLine() {
        let text = (1...100).map { "paragraph \($0)" }.joined(separator: "\n\n")
        let styled = MarkdownPreview.styled(text)
        #expect(styled.text == text)
        #expect(HoverText.styled(text, markdown: true).text != text, "a hover's is cut")
    }

    @Test("Headings, emphasis, and fenced blocks are read as a hover's are")
    func styles() {
        let styled = MarkdownPreview.styled("# Title\n\nSome **bold** text.\n\n```py\nx = 1\n```\n")
        #expect(styled.text == "Title\n\nSome bold text.\n\nx = 1")
        #expect(styled.runs.contains { $0.style == .heading && $0.range == 0..<5 })
        #expect(styled.runs.contains { $0.style == .strong })
        #expect(styled.runs.contains { $0.style == .block(language: "py") })
    }

    @Test("A table's row wraps under its last column, so its columns stay lined up")
    func tableWraps() {
        let styled = MarkdownPreview.styled("| Path | What |\n|---|---|\n| src/geo/ | One package |\n")
        let lines = styled.text.components(separatedBy: "\n")
        #expect(lines.count == 2)
        let second = lines[0].utf16.count + 1
        let under = styled.runs.compactMap { run -> Int? in
            if case let .wrapsUnder(at) = run.style, run.range.lowerBound == second { return at }
            return nil
        }
        #expect(under == [10], "under \"One package\", which starts ten letters in")
    }

    @Test("A preview's tab is named for its file")
    func title() {
        #expect(MarkdownPreview.title(of: "README.md") == "Preview: README.md")
    }

    @Test("A preview's tab has a number no document's has")
    func numbers() {
        #expect(MarkdownPreview.isPreviewNumber(MarkdownPreview.firstNumber))
        #expect(MarkdownPreview.isPreviewNumber(MarkdownPreview.firstNumber + 7))
        #expect(!MarkdownPreview.isPreviewNumber(1))
        #expect(!MarkdownPreview.isPreviewNumber(1 << 40))
    }

    @Test("The key opens a Markdown file's preview, closes one it has, and closes the preview it is pressed in")
    func toggle() {
        #expect(MarkdownPreview.toggle(focusedPreview: nil, language: "markdown", existing: nil) == .open)
        #expect(MarkdownPreview.toggle(focusedPreview: nil, language: "markdown", existing: 9) == .close(9))
        #expect(MarkdownPreview.toggle(focusedPreview: 4, language: nil, existing: nil) == .close(4))
        #expect(MarkdownPreview.toggle(focusedPreview: 4, language: "markdown", existing: 9) == .close(4))
        #expect(MarkdownPreview.toggle(focusedPreview: nil, language: "python", existing: nil) == .nothing)
        #expect(MarkdownPreview.toggle(focusedPreview: nil, language: nil, existing: nil) == .nothing)
    }

    @Test("A preview goes in the pane on its file's right, or a new one made there")
    func placementRight() throws {
        var layout = PaneLayout()
        #expect(MarkdownPreview.placement(beside: 0, in: layout) == .splitRight)
        let made = layout.split(0, toward: .right)
        let right = try #require(made)
        #expect(MarkdownPreview.placement(beside: 0, in: layout) == .pane(right))
        // From the right-hand pane, there is nothing further right: a
        // new pane is made.
        #expect(MarkdownPreview.placement(beside: right, in: layout) == .splitRight)
    }

    @Test("In a window as split as it gets, a preview goes in the pane on its file's right, or else on its left")
    func placementFull() throws {
        var layout = PaneLayout()
        var round = 0
        while layout.panes.count < PaneLayout.maximumPanes {
            for pane in layout.panes { layout.split(pane, toward: round.isMultiple(of: 2) ? .right : .down) }
            round += 1
        }
        #expect(layout.panes.count == PaneLayout.maximumPanes)
        let first = layout.panes[0]
        let right = try #require(layout.neighbor(of: first, toward: .right))
        #expect(MarkdownPreview.placement(beside: first, in: layout) == .pane(right))
        // At the right edge, nothing is further right, and no pane can
        // be made: the pane on its left.
        let edge = try #require(layout.panes.first { layout.neighbor(of: $0, toward: .right) == nil })
        let left = try #require(layout.neighbor(of: edge, toward: .left))
        #expect(MarkdownPreview.placement(beside: edge, in: layout) == .pane(left))
    }

    // MARK: Where each line is

    private static let blocks = """
    # Title

    Some text
    that runs on.

    - one
    - two

    | A | B |
    |---|---|
    | 1 | 2 |

    ```py
    x = 1
    y = 2
    ```

    > quoted
    """

    /// What the preview shows from `offset` on.
    private func shown(_ styled: StyledText, from offset: Int) -> String {
        let units = Array(styled.text.utf16)
        return String(decoding: units[min(offset, units.count)...], as: UTF16.self)
    }

    @Test("Each block's first line is marked where the block starts in the preview")
    func marksEachBlock() throws {
        let (styled, map) = MarkdownPreview.rendered(Self.blocks)
        #expect(styled == MarkdownPreview.styled(Self.blocks), "drawn the same")
        let expected: [(line: Int, starts: String)] = [
            (0, "Title"), (2, "Some text that runs on."), (5, "\u{2022} one"), (6, "\u{2022} two"),
            (8, "A"), (10, "1"), (13, "x = 1"), (14, "y = 2"), (17, "> quoted"),
        ]
        for (line, starts) in expected {
            let mark = try #require(map.marks.first { $0.line == line }, "no mark for line \(line)")
            #expect(shown(styled, from: mark.offset).hasPrefix(starts), "line \(line) is at \(shown(styled, from: mark.offset).prefix(12))")
        }
        let marked = Set(map.marks.map(\.line))
        for unshown in [3, 9, 12, 15] {
            #expect(!marked.contains(unshown), "line \(unshown) shows nothing of its own")
        }
    }

    @Test("Marks go down the file and down the preview together, and end at the end of both")
    func marksInOrder() throws {
        let (styled, map) = MarkdownPreview.rendered(Self.blocks + "\n")
        let pairs = zip(map.marks, map.marks.dropFirst())
        #expect(pairs.allSatisfy { $0.line < $1.line && $0.offset <= $1.offset })
        #expect(map.marks.first == SourceMap.Mark(line: 0, offset: 0))
        let last = try #require(map.marks.last)
        #expect(last.offset == styled.text.utf16.count)
        #expect(last.line == Self.blocks.components(separatedBy: "\n").count + 1, "past the last line")
    }

    @Test("A line between two marks is between their places")
    func interpolates() throws {
        let map = MarkdownPreview.rendered(Self.blocks).map
        let two = try #require(map.marks.first { $0.line == 2 })
        // The paragraph's second line has no mark; the empty line under
        // it has one.
        let four = try #require(map.marks.first { $0.line == 4 })
        let place = try #require(map.place(ofLine: 3.5))
        #expect(place.from == two && place.to == four)
        #expect(abs(place.fraction - 0.75) < 1e-9)
        #expect(abs(map.offset(ofLine: 3) - Double(two.offset + four.offset) / 2) < 1e-9)
        #expect(map.offset(ofLine: 2) == Double(two.offset), "on a mark, its place")
        var previous = -1.0
        for step in 0...100 {
            let offset = map.offset(ofLine: Double(step) * 0.25)
            #expect(offset >= previous, "never back up the preview")
            previous = offset
        }
        #expect(map.offset(ofLine: -3) == 0)
        #expect(map.offset(ofLine: 1000) == Double(MarkdownPreview.styled(Self.blocks).text.utf16.count))
    }

    @Test("Empty lines at the top come before the first block, which is at the top of the preview")
    func leadingSpace() {
        let map = MarkdownPreview.rendered("\n\n# A\n\ntext\n").map
        #expect(map.marks.prefix(2) == [SourceMap.Mark(line: 0, offset: 0), SourceMap.Mark(line: 2, offset: 0)])
        #expect(map.offset(ofLine: 1) == 0)
    }

    @Test("A long file is mapped all the way down")
    func longFile() throws {
        let text = (0..<2000).map { "## Heading \($0)\n\nparagraph \($0)" }.joined(separator: "\n\n")
        let (styled, map) = MarkdownPreview.rendered(text)
        let mark = try #require(map.marks.first { $0.line == 4 * 1996 })
        #expect(shown(styled, from: mark.offset).hasPrefix("Heading 1996"))
    }
}
