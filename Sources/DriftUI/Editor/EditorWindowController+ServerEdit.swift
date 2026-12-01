import AppKit
import DriftCore

// Changes a language server makes when asked: a rename, a fix, a
// reformat.
//
// A change to a file that is open is made to its text, as one step to
// undo, and is not saved. A change to a file that is not open is
// written to disk, where there is no undoing it from here; so a change
// that reaches such a file is asked about first.

extension EditorWindowController {
    /// What is asked before a change that writes files that are not
    /// open.
    public struct EditQuestion: Equatable, Sendable {
        public var message: String
        public var detail: String
    }

    /// The server of the document in front, if it can do `what`; and
    /// if it cannot, or there is none, says so.
    private func server(thatCan what: LanguageServers.Capability, _ doing: String) -> LanguageServers.Server? {
        guard let server = servers.server(for: editorDocument) else {
            say("No language server is serving this file")
            return nil
        }
        guard servers.can(what, for: editorDocument) else {
            say("\(server.name) cannot \(doing)")
            return nil
        }
        return server
    }

    /// Whether the document in front has a server that can do `what`.
    func canAskServer(_ what: LanguageServers.Capability) -> Bool {
        servers.isServing(editorDocument) && servers.can(what, for: editorDocument)
    }

    /// Makes `edit`, which is to `doing` (as a sentence starts:
    /// "Rename total to sum"), asking first if it would write files
    /// that are not open. Whether it was made.
    @discardableResult
    private func make(_ edit: LanguageServers.WorkspaceEdit, _ doing: String) -> Bool {
        let open = Set(tabs.compactMap { $0.info?.path ?? (try? $0.document.info())?.path })
        let unopened = edit.files.map(\.path).filter { !open.contains($0) }.map { workspace?.relativePath(of: $0) ?? $0 }
        if !unopened.isEmpty {
            let count = unopened.count == 1 ? "1 file that is not open" : "\(unopened.count) files that are not open"
            let question = EditQuestion(
                message: "\(doing) \(edit.extent)?",
                detail: "\(count) will be changed on disk: \(unopened.joined(separator: ", "))"
            )
            guard confirmEdit(question) else { return false }
        }
        do {
            let applied = try servers.apply(edit)
            if !applied.failed.isEmpty {
                tell(
                    "drift could not make every change.",
                    applied.failed.map { "\(workspace?.relativePath(of: $0.path) ?? $0.path): \($0.why)" }.joined(separator: "\n")
                )
            }
            return !(applied.changed.isEmpty && applied.written.isEmpty)
        } catch {
            show(error, doing: "change")
            return false
        }
    }

    // MARK: Rename

    /// What Rename Symbol shows: one row, saying what the name at the
    /// caret would be changed to, for as long as that is a change. Nil,
    /// having said why, where there is no name or no server to rename
    /// it.
    func renameModel() -> PaletteModel? {
        guard let old = (try? editorDocument.wordAtCaret()) ?? nil else {
            say("No name at the caret")
            return nil
        }
        guard server(thatCan: .rename, "rename") != nil else { return nil }
        renameStart = old
        return PaletteModel { [weak self] typed in
            let name = typed.trimmingCharacters(in: .whitespaces)
            guard !name.isEmpty, name != old else { return [] }
            let item = PaletteItem(title: "Rename \(old) to \(name)", detail: "") { self?.rename(to: name) }
            return [PaletteModel.Result(item: item, positions: [])]
        }
    }

    /// Asks for a new name for the name at the caret, and renames it
    /// everywhere its language server says it is used.
    @objc public func renameSymbol(_: Any?) {
        guard let window, palette == nil, let model = renameModel() else { return }
        let controller = PaletteController(model: model, theme: theme, placeholder: "Rename to")
        controller.onClose = { [weak self] in self?.palette = nil }
        palette = controller
        controller.show(over: window, query: renameStart ?? "")
    }

    /// Renames the name at the caret to `name`, wherever its language
    /// server says it is used.
    func rename(to name: String) {
        guard let old = (try? editorDocument.wordAtCaret()) ?? nil, server(thatCan: .rename, "rename") != nil else { return }
        pendingEdit = try? servers.rename(in: editorDocument, at: nil, to: name) { [weak self] answer in
            MainActor.assumeIsolated { self?.renameAnswered(answer, from: old, to: name) }
        }
    }

    private func renameAnswered(
        _ answer: Result<LanguageServers.WorkspaceEdit, LanguageServers.Failure>, from old: String, to name: String
    ) {
        pendingEdit = nil
        switch answer {
        case let .failure(why):
            say(why.message)
        case let .success(edit) where edit.editCount == 0:
            say("Nothing to rename")
        case let .success(edit):
            if make(edit, "Rename \(old) to \(name)") {
                say("Renamed \(old) to \(name) \(edit.extent)")
            }
        }
    }

    // MARK: Quick Fix

    /// `actions` as rows of a list: the one the server would pick
    /// first, and what cannot be done last, saying why.
    func actionItems(_ actions: [LanguageServers.CodeAction]) -> [PaletteItem] {
        let ordered = actions.filter { $0.preferred && $0.disabled == nil }
            + actions.filter { !$0.preferred && $0.disabled == nil }
            + actions.filter { $0.disabled != nil }
        return ordered.map { action in
            let detail = action.disabled.map { "cannot be done: \($0)" } ?? action.kind ?? ""
            return PaletteItem(title: action.title, detail: detail) { [weak self] in self?.take(action) }
        }
    }

    /// Does what `action` is: makes its changes, and then has its
    /// server run its command.
    private func take(_ action: LanguageServers.CodeAction) {
        guard action.disabled == nil else { return }
        if let edit = action.edit, edit.editCount > 0, !make(edit, action.title) { return }
        guard action.command != nil else { return }
        pendingEdit = try? servers.run(action) { [weak self] answer in
            MainActor.assumeIsolated {
                self?.pendingEdit = nil
                if case let .failure(why) = answer { self?.say(why.message) }
            }
        }
    }

    /// Lists what the file's language server offers to do about what
    /// is selected, or where the caret is.
    @objc public func quickFix(_: Any?) {
        guard let server = server(thatCan: .codeActions, "offer fixes") else { return }
        let name = server.name
        pendingEdit = try? servers.codeActions(in: editorDocument) { [weak self] answer in
            MainActor.assumeIsolated { self?.fixesAnswered(answer, by: name) }
        }
    }

    private func fixesAnswered(_ answer: Result<[LanguageServers.CodeAction], LanguageServers.Failure>, by server: String) {
        pendingEdit = nil
        switch answer {
        case let .failure(why):
            say(why.message)
        case let .success(actions) where actions.isEmpty:
            say("\(server) has nothing to offer here")
        case let .success(actions):
            lastActions = actions
            showList(actionItems(actions), placeholder: "Quick fix", emptyMessage: nil)
        }
    }

    // MARK: Format

    /// Has the file's language server lay it out. The change is one
    /// step to undo.
    @objc public func formatDocument(_: Any?) {
        guard let server = server(thatCan: .format, "format") else { return }
        let name = server.name
        pendingEdit = try? servers.format(editorDocument) { [weak self] answer in
            MainActor.assumeIsolated { self?.formatAnswered(answer, by: name) }
        }
    }

    private func formatAnswered(_ answer: Result<LanguageServers.Formatted, LanguageServers.Failure>, by server: String) {
        pendingEdit = nil
        switch answer {
        case let .failure(why): say(why.message)
        case let .success(done) where done.applied: say("Formatted by \(server)")
        case let .success(done) where done.edits == 0: say("Already as \(server) would lay it out")
        case .success: say("Not formatted: the text changed while \(server) was working")
        }
    }

    // MARK: Servers

    /// Lets every language server go and starts them again: for one
    /// that has died, or gone wrong.
    @objc public func restartLanguageServers(_: Any?) {
        do {
            try servers.restart()
            attachToServers()
            say("Language servers restarted")
        } catch {
            show(error, doing: "restart the language servers of")
        }
    }
}
