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
        rendered(text).styled
    }

    /// `text` as the preview draws it, and where in what it draws each
    /// line of `text` is: what keeps a preview at the place its file is
    /// scrolled to.
    public static func rendered(_ text: String) -> (styled: StyledText, map: SourceMap) {
        HoverText.mapped(text, markdown: true, lines: .max)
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

/// Where each line of a Markdown file is in its preview: a mark for
/// every line that starts something the preview shows (a heading, a
/// paragraph, an item of a list, a row of a table, a line of a fenced
/// block, a quote), and one for the end. Lines between two marks are
/// between their places: a paragraph's later lines are joined to its
/// first, and an empty line or a fence's own line shows nothing.
public struct SourceMap: Equatable, Sendable {
    /// A line of the file, counted from zero, and where what it starts
    /// begins in the preview's text, in UTF-16 units.
    public struct Mark: Equatable, Sendable {
        public var line: Int
        public var offset: Int

        public init(line: Int, offset: Int) {
            self.line = line
            self.offset = offset
        }
    }

    /// In the order of their lines, which is also that of their
    /// offsets. The first is line zero's; the last is past the file's
    /// last line, at the end of the text.
    public var marks: [Mark]

    public init(marks: [Mark]) {
        self.marks = marks
    }

    /// Where a place `line` lines down the file is (a fraction is part
    /// of the way through a line): the marks it is between, and how far
    /// from the first toward the second, from zero to one. Past the
    /// last mark, the last twice and zero.
    public func place(ofLine line: Double) -> (from: Mark, to: Mark, fraction: Double)? {
        guard let first = marks.first, let last = marks.last else { return nil }
        if line <= Double(first.line) { return (first, first, 0) }
        if line >= Double(last.line) { return (last, last, 0) }
        // The last mark at or above the line.
        var (low, high) = (0, marks.count - 1)
        while low < high {
            let middle = (low + high + 1) / 2
            if Double(marks[middle].line) <= line { low = middle } else { high = middle - 1 }
        }
        let from = marks[low]
        let to = marks[min(low + 1, marks.count - 1)]
        let span = Double(to.line - from.line)
        return (from, to, span > 0 ? (line - Double(from.line)) / span : 0)
    }

    /// The offset in the preview's text of the place `line` lines down
    /// the file, between the marks either side of it.
    public func offset(ofLine line: Double) -> Double {
        guard let (from, to, fraction) = place(ofLine: line) else { return 0 }
        return Double(from.offset) + fraction * Double(to.offset - from.offset)
    }
}
