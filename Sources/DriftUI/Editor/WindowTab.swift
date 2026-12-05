import AppKit
import DriftCore

/// A document open in a window: one tab.
///
/// A window's panes show its tabs' documents. A pane that shows one has
/// a view on it with cursors of its own, and keeps that view while it
/// shows another, so coming back finds the caret and the scroll where
/// they were.
@MainActor
public final class WindowTab {
    /// The document, through its first view. A document always has
    /// this view, whether or not a pane is using it.
    public let document: EditorDocument
    /// What the document last said about itself, as of the last time it
    /// was the one being looked at.
    public internal(set) var info: DocumentInfo?
    /// The name of the draft the document's text is kept in between
    /// runs while it has never been saved (see `SessionKeeper`). A tab
    /// brought back from a session is given the name it had.
    public var draftName = SessionStore.newDraftName()
    /// Whether the window has already asked what to do about this
    /// document having changed on disk under unsaved changes.
    var askedAboutDiskChange = false
    /// The pane view that shows the document through `document` itself.
    /// Any other pane showing it has a view of its own.
    weak var holder: EditorView?
    /// Where a saved session had the caret and the scroll, for a tab
    /// that has come back from one and has not been shown since: the
    /// first pane to show it puts them there.
    var restoredPlace: (caret: TextPosition, scroll: Session.Point)?

    init(document: EditorDocument) {
        self.document = document
        info = try? document.info()
    }

    /// What the tab is called when that is not its document's name: a
    /// task's command, for the tab its output is in.
    public var label: String?
    /// Whether the document is only somewhere for drift to write: a
    /// task's output. Such a tab is never asked about, kept as a draft,
    /// or made part of a session.
    public var isScratch = false
    /// The styles of stretches of a task's output, by line: the colors
    /// the program printed it in (see `TerminalText`).
    public var outputStyles: [UInt64: [TerminalText.Run]] = [:]
    /// Whether the file is only being looked at, from a search's
    /// results: the next file looked at takes this tab's place. Opening
    /// it on purpose, or typing in it, makes it stay.
    public var isPreview = false

    public var id: DocumentID { document.id }

    /// The tab's label, or its document's name: its file's, or
    /// "untitled".
    public var title: String { label ?? info?.name ?? "untitled" }

    /// Whether the document has unsaved changes that are a person's.
    public var isDirty: Bool { !isScratch && (info?.dirty ?? false) }

    /// The document's file, if it has one.
    public var path: String? { info?.path }

    /// Whether the document has never been saved and has text in it:
    /// what a session keeps as a draft.
    public var isUntitledWithText: Bool {
        guard let info, !isScratch else { return false }
        return info.path == nil && info.length > 0
    }

    /// The text to keep as this tab's draft, and the revision it is at.
    /// Nil for a file and for an empty document.
    public func draft() -> (text: String, revision: UInt64)? {
        guard isUntitledWithText, let info,
              let text = try? document.text(in: TextRange(start: 0, end: info.length))
        else { return nil }
        return (text, info.revision)
    }
}
