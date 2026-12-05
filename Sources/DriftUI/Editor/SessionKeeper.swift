import AppKit
import DriftCore

/// Keeps the saved session up to date with the windows that are open:
/// the session file, and beside it a draft for each document that has
/// never been saved, holding its text.
///
/// The drafts are why quitting drift does not have to ask about an
/// untitled document: its text is on disk, and comes back with its
/// window the next time. A draft is written when its text has changed,
/// not every time a caret moves, and removed once its document has been
/// saved to a file or its window closed.
@MainActor
public final class SessionKeeper {
    public let store: SessionStore
    /// For each draft written, the revision its text was at.
    private var written: [String: UInt64] = [:]

    public init(store: SessionStore) {
        self.store = store
    }

    /// Saves `windows`, back to front, as the session. Drafts are
    /// written first, so the session file never names one that is not
    /// there, and the ones no window names any more are removed last.
    public func save(_ windows: [EditorWindowController]) throws {
        var saved: [Session.Window] = []
        var drafts: Set<String> = []
        for controller in windows {
            guard let window = controller.sessionWindow() else { continue }
            // Every tab that was never saved, showing or not.
            let named = Set(([window.draft] + window.tabs.map(\.draft)).compactMap(\.self))
            let kept = controller.drafts().filter { named.contains($0.name) }
            // A draft that cannot be read is not named in the session:
            // the window is left out, as it was when it had one document.
            guard kept.count == named.count else { continue }
            for draft in kept {
                if written[draft.name] != draft.revision || !store.hasDraft(named: draft.name) {
                    try store.writeDraft(draft.text, named: draft.name)
                    written[draft.name] = draft.revision
                }
                drafts.insert(draft.name)
            }
            saved.append(window)
        }
        // Pins are the whole app's: any window's engine has them all.
        let pins = (try? windows.first?.editorDocument.session.pins()) ?? []
        // And so is what was looked for: any window has it all.
        let looked = windows.first?.histories
        let history = Session.History(find: looked?.find.entries ?? [], search: looked?.search.entries ?? [])
        try store.save(Session(windows: saved, pins: pins.map { Session.Pinned($0.query) }, history: history))
        store.removeDrafts(except: drafts)
        written = written.filter { drafts.contains($0.key) }
    }
}
