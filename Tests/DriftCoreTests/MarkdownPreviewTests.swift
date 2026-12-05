import Foundation
import Testing
@testable import DriftCore

/// View > Markdown Preview: a Markdown file drawn as what it says, read
/// as a hover is, but all of it.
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
}
