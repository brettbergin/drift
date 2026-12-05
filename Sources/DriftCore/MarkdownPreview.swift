import Foundation

/// View > Markdown Preview: a Markdown file drawn as what it says,
/// beside its text. It is read as a hover's Markdown is (`HoverText`),
/// with the same fences and the same names for their languages, but
/// all of it: a preview stops at no number of lines.
public enum MarkdownPreview {
    /// The pack whose documents are previewed.
    public static let language = "markdown"

    /// Whether a document in `language` has a preview.
    public static func previews(language: String?) -> Bool {
        language == Self.language
    }

    /// `text` as the preview draws it.
    public static func styled(_ text: String) -> StyledText {
        HoverText.styled(text, markdown: true, lines: .max)
    }
}
