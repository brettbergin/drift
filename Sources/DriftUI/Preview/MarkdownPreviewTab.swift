import AppKit
import DriftCore

/// A tab of a window: a document's (`WindowTab`), or a Markdown
/// preview of one (`MarkdownPreviewTab`). A pane holds either kind, and
/// a tab of either kind is shown, moved between panes, into and out of
/// split screen, and closed the same way.
@MainActor
public protocol PaneTab: AnyObject {
    /// Its number among the window's tabs (see `PaneTabs`).
    var id: DocumentID { get }
    /// What its tab says.
    var title: String { get }
    /// The file it is of, if it has one.
    var path: String? { get }
    /// Whether it has unsaved changes.
    var isDirty: Bool { get }
    /// Whether it is only being looked at, from a search (see
    /// `WindowTab.isPreview`).
    var isPreview: Bool { get }
}

extension WindowTab: PaneTab {}

/// What a preview last drew: the revision of its file's text, and the
/// size it was drawn at. Either changing draws it again.
struct MarkdownPreviewKey: Equatable {
    var revision: UInt64
    var size: CGFloat
}

/// Toggle Markdown Preview: a tab that draws one Markdown file as what
/// it says. It is of that file, whichever pane has the keyboard, and
/// follows what is typed in it, saved or not; it closes when the
/// file's tab closes, and goes with that tab to another window.
@MainActor
public final class MarkdownPreviewTab: PaneTab {
    /// Numbers given so far, from `MarkdownPreview.firstNumber`.
    private static var given: DocumentID = 0

    public let id: DocumentID
    /// The tab of the file it draws.
    public let source: WindowTab
    /// What it shows in a pane.
    let view: MarkdownPreviewView
    /// What it last drew.
    var drawn: MarkdownPreviewKey?

    /// Every preview there is, in any window: what follows a file
    /// that scrolls. One that has closed goes when nothing holds it.
    private static let made = NSHashTable<MarkdownPreviewTab>.weakObjects()
    static var all: [MarkdownPreviewTab] { made.allObjects }

    init(of source: WindowTab, theme: EditorTheme) {
        id = MarkdownPreview.firstNumber + Self.given
        Self.given += 1
        self.source = source
        view = MarkdownPreviewView(theme: theme)
        Self.made.add(self)
    }

    public var title: String { MarkdownPreview.title(of: source.title) }
    public var path: String? { source.path }
    public var isDirty: Bool { false }
    public var isPreview: Bool { false }
}
