import AppKit
import DriftCore

// Peek Definition: where the name at the caret is defined, shown under
// the caret's line without leaving the file.
//
// What is shown is found as Go to Definition finds it: the file's
// language server is asked first, and the folder's index of names
// answers if the server has nothing to say or takes too long. It is
// laid over the lines under the caret's line, which stay where they
// are; the keyboard stays in the file. Escape puts it away, Return
// goes to what it shows, and so does leaving the line.

extension EditorWindowController {
    var isShowingPeek: Bool { peek != nil }

    /// A file larger than this is not peeked at when it is not open:
    /// it would be read whole to show a dozen lines of it.
    static let mostPeekedBytes = 2 * 1024 * 1024

    /// Shows where the name at the caret is defined, under its line.
    @objc public func peekDefinition(_: Any?) {
        guard let asked = definitionChoice() else {
            say("No name at the caret")
            return
        }
        let byIndex = { [weak self] in
            guard let self else { return }
            peekDefinition(byIndex: asked)
        }
        let asking = askServer(for: .definition, patience: Self.navigationPatience, then: { [weak self] places in
            self?.showPeek(PeekTarget(name: asked.name, path: places[0].path, position: places[0].position, count: places.count))
        }, otherwise: byIndex)
        if !asking { byIndex() }
    }

    /// Shows where the folder's index of names says a name is defined:
    /// its one definition, or the first of several.
    private func peekDefinition(byIndex asked: (name: String, choice: DefinitionChoice)) {
        let target = { [weak self] (symbol: FolderSymbol, count: Int) in
            PeekTarget(
                name: asked.name, path: symbol.path.isEmpty ? nil : self?.workspace?.path(of: symbol.path),
                position: symbol.position, count: count
            )
        }
        switch asked.choice {
        case .none:
            // Not among the names gathered so far: asked again once
            // the folder has been read.
            let again = { @MainActor [weak self] in
                guard let self, let asked = definitionChoice() else { return }
                peekDefinition(byIndex: asked)
            }
            if !afterFolderIsRead(again) { say("No definition of \(asked.name)") }
        case .here:
            say("\(asked.name) is defined here")
        case let .go(symbol):
            showPeek(target(symbol, 1))
        case let .choose(symbols):
            guard let first = symbols.first else { return }
            showPeek(target(first, symbols.count))
        }
    }

    /// The document to show `target` through, and how it is held: a
    /// view of its own on a document this window has open, or a copy
    /// of a file it has not. Nil, having said why, if the file cannot
    /// be shown.
    private func peekSource(of target: PeekTarget) -> (EditorDocument, PeekView.Hold)? {
        let open: WindowTab? = if let path = target.path {
            tabs.first { ($0.info?.path ?? (try? $0.document.info())?.path) == path }
        } else {
            currentTab
        }
        if let open {
            guard let view = try? open.document.openView() else { return nil }
            return (view, .view)
        }
        guard let path = target.path else { return nil }
        let name = (path as NSString).lastPathComponent
        let size = (try? FileManager.default.attributesOfItem(atPath: path)[.size] as? Int) ?? 0
        guard size <= Self.mostPeekedBytes else {
            say("\(name) is too large to peek at")
            return nil
        }
        guard let data = FileManager.default.contents(atPath: path),
              let text = String(data: data, encoding: .utf8) ?? String(data: data, encoding: .isoLatin1),
              let copy = try? EditorDocument.untitled(in: editorDocument.session, text: text, like: path)
        else {
            say("\(name) could not be read")
            return nil
        }
        return (copy, .copy)
    }

    /// Shows `target` under the caret's line, in place of whatever was
    /// being peeked at.
    func showPeek(_ target: PeekTarget) {
        closePeek()
        let host = editor
        guard let here = try? editorDocument.info(), let (document, hold) = peekSource(of: target) else { return }
        // The name, picked out; a read-only view draws no caret.
        let end = TextPosition(line: target.position.line, column: target.position.column + UInt64(target.name.utf16.count))
        _ = try? document.setCursors([TextCursor(anchor: target.position, head: end)])
        if (try? document.selectedText()) != [target.name] {
            // Not where the name is, as far as this text goes: the
            // place alone.
            _ = try? document.setCursors([TextCursor(at: target.position)])
        }
        let total = (try? document.info())?.lines ?? 1
        // What fits in the pane under one line of the file.
        let bar = host.lineHeight + 8
        let room = Int(((host.bounds.height - host.lineHeight - bar) / host.lineHeight).rounded(.down))
        let view = PeekView(
            document: document, hold: hold, lines: PeekLayout.lines(inFile: Int(clamping: total), room: room), theme: theme
        )
        view.editor.wrapsLines = wrapsLines
        view.title.stringValue = target.title(showing: target.path.map { workspace?.relativePath(of: $0) ?? $0 })
        // Its keys are the peek's, wherever the keyboard is.
        view.editor.onAssistKey = { [weak self] _, key in self?.peekKey(key) ?? false }
        view.autoresizingMask = [.width]
        // Whatever was last said was about not having this.
        sayNothing()
        peek = view
        peekTarget = target
        peekHost = host
        peekMark = try? host.document.setMark(at: here.caret)
        peekLine = here.caret
        host.addSubview(view)
        host.onScroll = { [weak self] _ in self?.placePeek() }

        // Room for it under the line: the text moves up if it must.
        let under = host.rect(of: here.caret).maxY
        let over = under + view.height - host.bounds.height
        if over > 0 { host.scroll(by: CGPoint(x: 0, y: over)) }
        placePeek()
        view.layoutSubtreeIfNeeded()
        // The definition's line at the top of what is shown.
        view.editor.documentDidChangeElsewhere()
        view.editor.scrollOffset = CGPoint(x: 0, y: CGFloat(target.position.line) * view.editor.lineHeight)
    }

    /// Where the line being peeked from is now: what was typed above
    /// it since has moved it.
    private func peekAnchor() -> TextPosition {
        if let host = peekHost, let mark = peekMark, let now = (try? host.document.places(of: [mark]))?[mark] {
            peekLine = now
        }
        return peekLine
    }

    /// Puts the peek under its line, as wide as the text.
    func placePeek() {
        guard let peek, let host = peekHost else { return }
        let under = host.rect(of: peekAnchor()).maxY
        peek.frame = NSRect(x: 0, y: under, width: host.bounds.width - EditorView.scrollBarWidth, height: peek.height)
    }

    /// Something changed in `view`: the text, or where its caret is.
    /// A peek from that pane stays under its line while the caret is
    /// on it and is put away when the caret leaves; one showing the
    /// document that changed shows the change.
    func peekFollows(_ view: EditorView) {
        guard let peek, let host = peekHost else { return }
        if view !== peek.editor, view.document.id == peek.editor.document.id {
            peek.editor.documentChangedInAnotherView()
        }
        guard view === host else { return }
        guard host.superview != nil, let caret = host.document.state?.caret, caret.line == peekAnchor().line else {
            closePeek()
            return
        }
        placePeek()
    }

    /// A key that would break the line or cancel, while a peek is up:
    /// Return goes to what it shows, and Escape puts it away. Whether
    /// the key was taken.
    func peekKey(_ name: String) -> Bool {
        guard isShowingPeek else { return false }
        switch name {
        case "insertNewline:":
            goToPeeked()
            return true
        case "cancelOperation:":
            closePeek()
            window?.makeFirstResponder(editor)
            return true
        default:
            return false
        }
    }

    /// Goes to what the peek shows, as a jump, and puts the peek away.
    func goToPeeked() {
        guard let target = peekTarget else { return }
        // Away first: a copy of the file is let go of before the file
        // itself is opened.
        closePeek()
        if let path = target.path, path != (try? editorDocument.info())?.path {
            jump(toPath: path, at: target.position)
        } else {
            jump(to: target.position)
            window?.makeFirstResponder(editor)
        }
    }

    /// Puts the peek away, and lets go of what it showed.
    func closePeek() {
        guard let peek else { return }
        let hadKeyboard = peek.editor === window?.firstResponder
        if let host = peekHost {
            host.onScroll = nil
            if let mark = peekMark { try? host.document.dropMarks([mark]) }
        }
        peek.removeFromSuperview()
        peek.letGo()
        self.peek = nil
        peekTarget = nil
        peekHost = nil
        peekMark = nil
        if hadKeyboard { window?.makeFirstResponder(editor) }
    }

    /// `tab`'s document is leaving this window: a peek that shows it,
    /// or is in a pane showing it, goes first.
    func closePeek(showing tab: WindowTab) {
        guard let peek else { return }
        if peek.editor.document.id == tab.id || peekHost?.document.id == tab.id { closePeek() }
    }
}
