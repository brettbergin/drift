import AppKit
import DriftCore

// Language servers in a window: which of its files are shown to one,
// and what a server finds wrong, counted in the status line, listed,
// and stepped through. (Drawing it under its text is the editor
// view's.)
//
// In a window on a folder, a file is shown to a server only if it is
// one of the folder's files: one reached outside it, such as a system
// header a definition led to, would start a server of its own. In a
// window on no folder (a file opened on its own, Quick Edit), the file
// is shown, and the engine roots its server at the project the file is
// in, or at its folder if it is in none.

extension EditorWindowController {
    /// The language servers of this window's engine: the same ones
    /// every window of the app hears.
    var servers: LanguageServers { editorDocument.session.languageServers }

    /// Whether this window is being told what the servers say.
    var isHearingServers: Bool { serverObserver != nil }

    /// Shows `tab`'s document to the server for its language, if it is
    /// a file of this window's folder, or a file at all in a window on
    /// no folder. A server that is not installed is got, if the app
    /// can get it, and otherwise said so once, with how to get it.
    func attachToServer(_ tab: WindowTab) {
        guard usesLanguageServers, let path = (try? tab.document.info())?.path,
              workspace.map({ $0.relativePath(of: path) != nil }) ?? true,
              let shown = try? servers.open(tab.document)
        else { return }
        if let missing = shown.missing, toldMissing.insert(missing.language).inserted {
            if getServer?(missing) == true {
                say("Getting \(missing.name), which drift does once. Its files are served when it is ready.")
            } else {
                say(LanguageServers.Missing.notice(for: missing))
            }
        } else if let problem = shown.problem {
            say(problem)
        }
        if shown.server != nil { hearServers() }
    }

    /// The document was put in another language (Set Language): the
    /// server of the language it had lets go of it, and its new
    /// language's server, if it has one, is shown it.
    func serveInNewLanguage() {
        guard usesLanguageServers else { return }
        do {
            try servers.close(editorDocument)
        } catch {
            return
        }
        if let tab = tabs.first(where: { $0.document.id == editorDocument.id }) {
            attachToServer(tab)
        }
    }

    /// Shows every file the window has open to its server: the window
    /// has just been made, or put on a folder, or servers have just
    /// become findable.
    public func attachToServers() {
        // What was missing may have been found, or installed, since it
        // was last said to be.
        toldMissing = []
        for tab in tabs { attachToServer(tab) }
    }

    private func hearServers() {
        if serverObserver == nil {
            serverObserver = servers.observe { [weak self] events in
                MainActor.assumeIsolated { self?.serversSaid(events) }
            }
        }
        servers.listen()
    }

    func stopHearingServers() {
        if let serverObserver { servers.stopObserving(serverObserver) }
        serverObserver = nil
    }

    /// The first line of `text`, which is what there is room for.
    private static func firstLine(_ text: String) -> String {
        String(text.split(separator: "\n", maxSplits: 1, omittingEmptySubsequences: true).first ?? "")
    }

    /// Something the servers said: what is wrong somewhere, what the
    /// names in a document are, that one changed a file or died.
    private func serversSaid(_ events: [LanguageServers.Event]) {
        var redraw = false
        var changed: [DocumentID] = []
        var wrote = false
        for event in events {
            // A list of the servers that is up says how each is now.
            switch event {
            case .server, .progress: palette?.refresh()
            default: break
            }
            switch event {
            case .diagnostics, .tokens:
                redraw = true
            case let .edited(documents, written):
                changed += documents
                wrote = wrote || !written.isEmpty
            case let .files(_, renamed, _):
                documentsWereRenamed(renamed)
                wrote = true
            case let .editAsked(asked):
                answer(asked)
            case let .server(_, name, .failed, message):
                say("\(name) stopped: \(Self.firstLine(message ?? "it gave no reason"))")
            case let .message(_, level, text) where level == .error || level == .warning:
                say(Self.firstLine(text))
            default:
                break
            }
        }
        if !changed.isEmpty { documentsWereReloaded(changed) }
        if wrote { reloadFolder() }
        if redraw {
            redrawEditors()
            refresh()
        }
    }

    // MARK: What is wrong

    /// How much is wrong, as the status line says it: "2 errors, 1
    /// warning". Nil when nothing is.
    static func problemsText(_ count: LanguageServers.ProblemCount) -> String? {
        var parts: [String] = []
        if count.errors > 0 { parts.append(count.errors == 1 ? "1 error" : "\(count.errors) errors") }
        if count.warnings > 0 { parts.append(count.warnings == 1 ? "1 warning" : "\(count.warnings) warnings") }
        return parts.isEmpty ? nil : parts.joined(separator: ", ")
    }

    /// What is wrong with the document in front, in the order of its
    /// text.
    private func problemsHere() -> [LanguageServers.Diagnostic] {
        (try? servers.diagnostics(of: editorDocument)) ?? []
    }

    private func show(_ problem: LanguageServers.Diagnostic) {
        goTo(problem.position)
        say(problemSaid(problem, separator: "  "))
    }

    /// Goes to the next thing that is wrong after the caret, and round
    /// to the first after the last; and says what it is.
    @objc public func goToNextProblem(_: Any?) {
        let all = problemsHere()
        guard let first = all.first, let caret = try? editorDocument.info().caret else { return }
        show(all.first { ($0.line, $0.column) > (caret.line, caret.column) } ?? first)
    }

    /// Goes to the thing that is wrong before the caret, and round to
    /// the last before the first.
    @objc public func goToPreviousProblem(_: Any?) {
        let all = problemsHere()
        guard let last = all.last, let caret = try? editorDocument.info().caret else { return }
        show(all.last { ($0.line, $0.column) < (caret.line, caret.column) } ?? last)
    }

    /// Whether anything is wrong with the document in front.
    var hasProblemsHere: Bool { !problemsHere().isEmpty }

    /// Opens the file at `path`, wherever it is, and goes to `position`
    /// in it, remembering where from.
    func jump(toPath path: String, at position: TextPosition) {
        recordJump()
        if let workspace, let inside = workspace.relativePath(of: path) {
            openFile(inside)
        } else if let document = try? EditorDocument.open(path: path, in: editorDocument.session) {
            openInPlaceOfBlank(document)
        }
        guard (try? editorDocument.info())?.path == path else { return }
        goTo(position)
        window?.makeFirstResponder(editor)
    }

    /// What Show Problems lists: what is wrong in every file a server
    /// has said anything about, the files in order and the worst first
    /// in each. Choosing one goes to it.
    func problemItems() -> [PaletteItem] {
        let rank: [LanguageServers.Severity: Int] = [.error: 0, .warning: 1, .info: 2, .hint: 3]
        return ((try? servers.problems()) ?? []).flatMap { file -> [PaletteItem] in
            let shown = workspace?.relativePath(of: file.path) ?? file.path
            return file.diagnostics
                .sorted { (rank[$0.severity] ?? 9, $0.line, $0.column) < (rank[$1.severity] ?? 9, $1.line, $1.column) }
                .map { problem in
                    PaletteItem(
                        title: Self.firstLine(problem.message),
                        detail: "\(problem.severity.rawValue)   \(shown):\(problem.line + 1)"
                    ) { [weak self] in self?.jump(toPath: file.path, at: problem.position) }
                }
        }
    }

    /// Opens a list of what is wrong; choosing one goes to it.
    @objc public func showProblems(_: Any?) {
        showList(
            problemItems(), placeholder: "Go to a problem", emptyMessage: "No language server has found anything wrong"
        )
    }

    // MARK: The servers

    /// What Show Language Servers lists: every server that has been
    /// started, with how it is doing and the folder it serves, then
    /// every one a language needs that is missing. Choosing a server
    /// starts it again; choosing one that is missing says how to get it.
    func serverItems() -> [PaletteItem] {
        guard let status = try? servers.status() else { return [] }
        return ServerLine.lines(status).map { line in
            PaletteItem(title: line.title, detail: line.detail) { [weak self] in
                switch line.choice {
                case let .restart(id): self?.restartServer(id, named: line.title)
                case let .install(missing): self?.say(LanguageServers.Missing.notice(for: missing))
                }
            }
        }
    }

    /// Starts server `id` again, with what it had been shown.
    private func restartServer(_ id: UInt64, named name: String) {
        do {
            try servers.restart(id)
            attachToServers()
            say("\(name) started again")
        } catch {
            show(error, doing: "restart \(name) for")
        }
    }

    /// Lists the language servers and how each is doing; choosing one
    /// starts it again. The list follows the servers while it is up.
    @objc public func showLanguageServers(_: Any?) {
        guard palette == nil else { return }
        showList(
            serverItems(), placeholder: "Restart a language server",
            emptyMessage: "No language server has been started, and none is missing"
        )
        // It follows the servers while it is up: one that starts,
        // dies, or is started again says so in the list.
        palette?.freshItems = { [weak self] in self?.serverItems() ?? [] }
        if servers.hasServers { hearServers() }
    }
}
