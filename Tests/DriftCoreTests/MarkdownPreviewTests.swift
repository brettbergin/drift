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
}
