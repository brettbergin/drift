import Foundation

/// Toggle Markdown Preview: a Markdown file drawn as what it says, in a
/// tab of its own beside the file. It is read as a hover's Markdown is
/// (`HoverText`), with the same fences and the same names for their
/// languages, but all of it: a preview stops at no number of lines.
///
/// A preview is a tab like a document's: it sits in a pane, moves
/// between panes and into and out of split screen. It is of one file,
/// whatever pane has the keyboard, and goes when that file's tab
/// closes.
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

    /// What the tab of a preview of the file called `name` says.
    public static func title(of name: String) -> String {
        "Preview: \(name)"
    }

    // MARK: Its tab's number

    /// A pane holds tabs by number (`PaneTabs`). A document's number is
    /// the engine's; a preview's is from a range of its own, which
    /// starts here, far past any the engine gives.
    public static let firstNumber: DocumentID = 1 << 62

    /// Whether `number` is a preview's, not a document's.
    public static func isPreviewNumber(_ number: DocumentID) -> Bool {
        number >= firstNumber
    }

    // MARK: The key

    /// What the key does.
    public enum Toggle: Equatable, Sendable {
        /// Opens a preview of the file with the keyboard.
        case open
        /// Closes the preview numbered so.
        case close(DocumentID)
        /// Nothing: the file is not Markdown.
        case nothing
    }

    /// What the key does: in a preview, it closes that preview; in a
    /// file that has one, it closes it; in a Markdown file that has
    /// none, it opens one. `focusedPreview` is the preview with the
    /// keyboard, if one has it; `language` is that of the file with
    /// the keyboard otherwise; `existing` that file's preview, if it
    /// has one.
    public static func toggle(focusedPreview: DocumentID?, language: String?, existing: DocumentID?) -> Toggle {
        if let focusedPreview { return .close(focusedPreview) }
        if let existing { return .close(existing) }
        return previews(language: language) ? .open : .nothing
    }

    // MARK: Where it goes

    /// Where a new preview goes.
    public enum Placement: Equatable, Sendable {
        /// Into a pane there is.
        case pane(PaneLayout.Pane)
        /// Into a new pane, made on the right of the file's.
        case splitRight
    }

    /// Where a preview of the file in `source` goes: into the pane on
    /// its right, or a new one made there. In a window as split as it
    /// gets, into the pane on its left, below, or above it, or else
    /// any other.
    public static func placement(beside source: PaneLayout.Pane, in layout: PaneLayout) -> Placement {
        if let right = layout.neighbor(of: source, toward: .right) { return .pane(right) }
        if layout.panes.count < PaneLayout.maximumPanes { return .splitRight }
        for direction in [PaneLayout.Direction.left, .down, .up] {
            if let beside = layout.neighbor(of: source, toward: direction) { return .pane(beside) }
        }
        return layout.panes.first { $0 != source }.map(Placement.pane) ?? .splitRight
    }
}
