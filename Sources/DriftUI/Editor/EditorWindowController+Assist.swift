import AppKit
import DriftCore

// What a language server says while you read and type, in small panels
// by the caret: what a name is (hover), how a function is called
// (signature help), and what could be typed next (completion).
//
// The server is asked and never waited for. Each asking has a number;
// an answer whose number is no longer the latest of its kind, or that
// is about somewhere the caret no longer is, is not shown.

/// What a window is in the middle of showing, or asking, by the caret.
struct AssistState {
    enum Tip {
        case hover
        case signature
    }

    /// What the panel that says something is saying.
    var tip: Tip?
    /// Whether what it is saying was asked for by the pointer coming
    /// to rest, and not from the keyboard.
    var tipByPointer = false
    /// The line the panel is about: a signature is put away when the
    /// caret leaves it.
    var tipLine: UInt64 = 0
    var pendingHover: LanguageServers.RequestID?
    var pendingSignature: LanguageServers.RequestID?
    var pendingCompletion: LanguageServers.RequestID?
    /// More about a completion, asked for and not yet said.
    var pendingResolve: LanguageServers.RequestID?
    /// The request the list of completions on offer answered: what one
    /// of them is asked about again by.
    var listRequest: LanguageServers.RequestID?
    /// What servers have said more about the completions on offer, by
    /// where each is in the list; nil where nothing more was said.
    var resolved: [Int: LanguageServers.CompletionItem?] = [:]
    /// The last thing asked, of any kind.
    var last: LanguageServers.RequestID?
    /// Counts the askings of each kind, so that an answer knows whether
    /// it is still the one wanted.
    var hoverToken = 0
    var signatureToken = 0
    var completionToken = 0
    var resolveToken = 0
    /// The completions on offer, while there are any.
    var completions: CompletionList?
    /// The revision of the text the list was last fitted to: the same
    /// revision at the next change means the caret moved, and no more.
    var revision: UInt64 = 0
}

extension EditorWindowController {
    /// What a language server was last asked for the caret and has not
    /// yet answered.
    var pendingAssist: LanguageServers.RequestID? {
        [assist.pendingHover, assist.pendingSignature, assist.pendingCompletion, assist.pendingResolve].contains(assist.last)
            ? assist.last : nil
    }

    var isShowingTip: Bool { tip.isShown }
    var tipText: String? { tip.text }
    var tipEmphasis: NSRange? { tip.emphasis }

    var isShowingCompletions: Bool { assist.completions != nil }
    /// What the panel beside the list of completions says, while it is
    /// up: the selected one's documentation.
    var completionDocText: String? { completionDoc.text }
    var completionSelection: Int { assist.completions?.selection ?? 0 }

    /// The completions on offer, as the list shows them: each with what
    /// kind of thing it is and what the server adds.
    var completionRows: [CompletionRow] {
        (assist.completions?.shown ?? []).map { item in
            CompletionRow(label: item.label, detail: [item.kind, item.detail].compactMap(\.self).joined(separator: "   "))
        }
    }

    // MARK: The panel that says something

    /// Where on the screen a place in the pane with the keyboard is, in
    /// the window's coordinates: where a panel about it goes.
    private func anchor(at position: TextPosition) -> NSRect {
        editor.convert(editor.rect(of: position), to: nil)
    }

    private func showTip(_ text: String, emphasis: NSRange? = nil, as kind: AssistState.Tip, at position: TextPosition) {
        guard let window else { return }
        tip.show(text, emphasis: emphasis, by: anchor(at: position), above: kind == .signature, over: window, theme: theme)
        assist.tip = kind
        assist.tipLine = position.line
    }

    private func showTip(_ styled: NSAttributedString, as kind: AssistState.Tip, at position: TextPosition) {
        guard let window else { return }
        tip.show(styled, by: anchor(at: position), above: kind == .signature, over: window)
        assist.tip = kind
        assist.tipLine = position.line
    }

    /// What a server wrote, Markdown or not, as a panel draws it: a
    /// fenced block colored as its language if a pack is that language
    /// or answers to its name.
    func drawn(_ text: String, markdown: Bool) -> NSAttributedString {
        TipStyle.attributed(
            HoverText.styled(text, markdown: markdown), markdown: markdown, theme: theme, size: TipStyle.size * theme.scale, colors: fenceColors()
        )
    }

    /// What colors a fenced block: its language's pack, if a pack is
    /// that language or answers to its name. A hover's and a Markdown
    /// preview's alike.
    func fenceColors() -> (_ language: String?, _ code: String) -> [SyntaxStretch] {
        let session = editorDocument.session
        let packs = (try? session.languageNames()) ?? []
        return { language, code in
            guard let pack = HoverText.pack(forFence: language, among: packs) else { return [] }
            return (try? session.syntaxRoles(of: code, as: pack)) ?? []
        }
    }

    private func closeTip() {
        tip.close()
        assist.tip = nil
    }

    // MARK: Hover

    /// Shows what there is to say about the name at the caret: what is
    /// wrong there, and what its language server says of it.
    @objc public func showHover(_: Any?) {
        guard let caret = try? editorDocument.info().caret else { return }
        hover(at: caret, quietly: false)
    }

    /// The pointer has rested over `position` in `view`: what there is
    /// to say about it is shown, if there is anything.
    func pointerRested(at position: TextPosition, in view: EditorView) {
        guard view === editor, !isShowingCompletions, palette == nil else { return }
        // What the keyboard asked to see stays until the keyboard, or
        // the caret, says otherwise.
        if isShowingTip, !assist.tipByPointer { return }
        hover(at: position, quietly: true)
    }

    /// Shows what is wrong at `position` at once, and asks the server
    /// what it says of the name there. `quietly`, having nothing to
    /// show is not worth saying.
    private func hover(at position: TextPosition, quietly: Bool) {
        let wrong = ((try? servers.diagnostics(of: editorDocument)) ?? [])
            .filter { $0.contains(position) }.map { problemSaid($0) }.joined(separator: "\n")
        cancelHover()
        closeTip()
        assist.tipByPointer = quietly
        if !wrong.isEmpty { showTip(TipStyle.prose(wrong, theme: theme), as: .hover, at: position) }
        guard canAskServer(.hover), let server = servers.server(for: editorDocument)?.name else {
            if wrong.isEmpty, !quietly { say("Nothing to say here") }
            return
        }
        let token = assist.hoverToken
        assist.pendingHover = try? servers.hover(in: editorDocument, at: position) { [weak self] answer in
            MainActor.assumeIsolated {
                self?.hoverAnswered(answer, asking: token, at: position, with: wrong, quietly: quietly, by: server)
            }
        }
        assist.last = assist.pendingHover
    }

    private func cancelHover() {
        if let pending = assist.pendingHover { servers.cancel(pending) }
        assist.pendingHover = nil
        assist.hoverToken += 1
    }

    private func hoverAnswered(
        _ answer: Result<LanguageServers.Hover?, LanguageServers.Failure>, asking token: Int, at position: TextPosition,
        with wrong: String, quietly: Bool, by server: String
    ) {
        guard token == assist.hoverToken else { return }
        assist.pendingHover = nil
        let said = ((try? answer.get()) ?? nil).map { drawn($0.text, markdown: $0.markdown) }
        var parts: [NSAttributedString] = []
        if !wrong.isEmpty { parts.append(TipStyle.prose(wrong, theme: theme)) }
        if let said, said.length > 0 { parts.append(said) }
        guard !parts.isEmpty else {
            if !quietly { say("\(server) has nothing to say here") }
            return
        }
        let all = NSMutableAttributedString()
        for (number, part) in parts.enumerated() {
            if number > 0 { all.append(TipStyle.prose("\n\n", theme: theme)) }
            all.append(part)
        }
        showTip(all, as: .hover, at: position)
    }

    // MARK: Signatures

    /// Asks how the function being called at the caret is called.
    private func askSignature() {
        guard canAskServer(.signatureHelp), let caret = try? editorDocument.info().caret else { return }
        if let pending = assist.pendingSignature { servers.cancel(pending) }
        assist.signatureToken += 1
        let token = assist.signatureToken
        assist.pendingSignature = try? servers.signatureHelp(in: editorDocument, at: nil) { [weak self] answer in
            MainActor.assumeIsolated { self?.signatureAnswered(answer, asking: token, at: caret) }
        }
        assist.last = assist.pendingSignature
    }

    private func signatureAnswered(
        _ answer: Result<LanguageServers.SignatureHelp?, LanguageServers.Failure>, asking token: Int, at position: TextPosition
    ) {
        guard token == assist.signatureToken else { return }
        assist.pendingSignature = nil
        guard let help = (try? answer.get()) ?? nil, let signature = HoverText.signature(help),
              (try? editorDocument.info().caret.line) == position.line
        else {
            if assist.tip == .signature { closeTip() }
            return
        }
        let picked = signature.parameter.map { NSRange(location: $0.lowerBound, length: $0.count) }
        showTip(signature.text, emphasis: picked, as: .signature, at: position)
    }

    // MARK: Completion

    private static func isNameCharacter(_ character: Character) -> Bool {
        character.isLetter || character.isNumber || character == "_"
    }

    /// What has been typed of the word the caret is at the end of:
    /// where it starts, and its letters.
    private func wordBeforeCaret() -> (start: TextPosition, typed: String)? {
        guard let info = try? editorDocument.info(), info.selection.start == info.selection.end else { return nil }
        let caret = info.caret
        let lineStart = info.selection.end - caret.column
        guard let before = try? editorDocument.text(in: TextRange(start: lineStart, end: info.selection.end)) else { return nil }
        let typed = String(before.reversed().prefix(while: Self.isNameCharacter).reversed())
        return (TextPosition(line: caret.line, column: caret.column - UInt64(typed.utf16.count)), typed)
    }

    /// What has been typed since the word at `anchor` began, if the
    /// caret is still at the end of that word.
    private func typed(since anchor: TextPosition) -> String? {
        guard let word = wordBeforeCaret(), word.start.line == anchor.line, word.start.column <= anchor.column,
              let caret = try? editorDocument.info().caret, caret.column >= anchor.column
        else { return nil }
        // The word may start before the anchor (a server's own range);
        // what counts is from the anchor on.
        let skipped = Int(anchor.column - word.start.column)
        let units = Array(word.typed.utf16)
        guard skipped <= units.count else { return nil }
        return String(decoding: units[skipped...], as: UTF16.self)
    }

    /// Asks what could be typed at the caret. `trigger` is the key that
    /// asked, if it was one the server wants to hear of.
    private func askCompletion(trigger: String?) {
        guard canAskServer(.completion), let word = wordBeforeCaret() else { return }
        if let pending = assist.pendingCompletion { servers.cancel(pending) }
        assist.completionToken += 1
        let token = assist.completionToken
        // After a key such as a full stop, the word starts at the caret.
        let anchor = trigger == nil ? word.start : (try? editorDocument.info().caret) ?? word.start
        assist.pendingCompletion = try? servers.completion(in: editorDocument, at: nil, trigger: trigger) { [weak self] answer in
            MainActor.assumeIsolated { self?.completionAnswered(answer, asking: token, from: anchor) }
        }
        assist.last = assist.pendingCompletion
    }

    private func completionAnswered(
        _ answer: Result<LanguageServers.Completions, LanguageServers.Failure>, asking token: Int, from anchor: TextPosition
    ) {
        guard token == assist.completionToken else { return }
        let request = assist.pendingCompletion
        assist.pendingCompletion = nil
        // More may have been typed since it was asked; and the caret
        // may have gone, in which case this is for nobody.
        guard case let .success(completions) = answer, let typed = typed(since: anchor) else {
            closeCompletions()
            return
        }
        let list = CompletionList(completions, anchor: anchor, prefix: typed)
        guard !list.isEmpty else {
            closeCompletions()
            return
        }
        assist.completions = list
        assist.revision = (try? editorDocument.info().revision) ?? 0
        assist.listRequest = request
        assist.resolved = [:]
        showCompletions()
    }

    func showCompletions() {
        guard let window, let list = assist.completions else { return }
        completionPanel.show(completionRows, selection: list.selection, by: anchor(at: list.anchor), over: window, theme: theme)
        showCompletionDoc()
    }

    /// Shows what the selected completion is beside the list: its
    /// documentation, as the list gave it or as its server has since
    /// said. Asks the server for more about one the list said nothing
    /// of, once.
    private func showCompletionDoc() {
        guard let window, let item = assist.completions?.selected, let frame = completionPanel.frame else {
            completionDoc.close()
            return
        }
        let known = assist.resolved[item.index].map { $0 ?? item } ?? item
        if let documentation = known.documentation, !documentation.isEmpty {
            completionDoc.show(drawn(documentation, markdown: known.markdown), beside: frame, over: window)
            return
        }
        completionDoc.close()
        guard assist.resolved[item.index] == nil, canAskServer(.resolveCompletion), let list = assist.listRequest else {
            return
        }
        if let pending = assist.pendingResolve { servers.cancel(pending) }
        assist.resolveToken += 1
        let token = assist.resolveToken
        assist.pendingResolve = try? servers.resolve(item, of: list) { [weak self] answer in
            MainActor.assumeIsolated { self?.resolveAnswered(answer, asking: token, about: item) }
        }
        assist.last = assist.pendingResolve
    }

    private func resolveAnswered(
        _ answer: Result<LanguageServers.CompletionItem?, LanguageServers.Failure>, asking token: Int,
        about item: LanguageServers.CompletionItem
    ) {
        guard token == assist.resolveToken else { return }
        assist.pendingResolve = nil
        // What failed is not asked again either: it would fail again.
        assist.resolved[item.index] = .some((try? answer.get()) ?? nil)
        if assist.completions?.selected?.index == item.index { showCompletionDoc() }
    }

    private func closeCompletions() {
        if let pending = assist.pendingCompletion { servers.cancel(pending) }
        assist.pendingCompletion = nil
        assist.completionToken += 1
        if let pending = assist.pendingResolve { servers.cancel(pending) }
        assist.pendingResolve = nil
        assist.resolveToken += 1
        assist.resolved = [:]
        assist.listRequest = nil
        assist.completions = nil
        completionPanel.close()
        completionDoc.close()
    }

    /// Asks the file's language server what could be typed at the
    /// caret.
    @objc public func askForCompletions(_: Any?) {
        askCompletion(trigger: nil)
    }

    /// Puts the selected completion in place of what was typed of it.
    private func acceptCompletion() {
        guard let list = assist.completions, let item = list.selected, let info = try? editorDocument.info(),
              let path = info.path
        else { return }
        let edits = list.edits(for: item, caret: info.caret)
        closeCompletions()
        _ = try? servers.apply(LanguageServers.WorkspaceEdit(files: [LanguageServers.FileEdit(path: path, edits: edits)]))
    }

    // MARK: What the pane tells the window

    /// Something was typed in `view`: a key, not a paste.
    func typed(_ text: String, in view: EditorView) {
        guard view === editor, text.count == 1, let key = text.first, servers.isServing(editorDocument) else { return }
        // The keys the server wants to hear of, or the usual ones.
        let keys = AssistKeys(servers.server(for: editorDocument)?.triggers)
        if keys.asksSignature(text, showing: assist.tip == .signature) {
            askSignature()
        } else if key == ")", assist.tip == .signature {
            closeTip()
        }
        if Self.isNameCharacter(key) {
            // A list that is all of it only narrows, which the change
            // itself has done; one that is not is asked for again.
            if assist.completions == nil || assist.completions?.incomplete == true { askCompletion(trigger: nil) }
        } else if keys.asksCompletion(text) {
            askCompletion(trigger: text)
        } else {
            closeCompletions()
        }
    }

    /// The text or the caret of the pane with the keyboard changed.
    func assistAfterChange() {
        // What was said of where the caret was is no longer about
        // where it is.
        if assist.tip == .hover { closeTip() }
        cancelHover()
        if assist.tip == .signature, (try? editorDocument.info().caret.line) != assist.tipLine { closeTip() }
        guard var list = assist.completions else { return }
        let revision = (try? editorDocument.info().revision) ?? 0
        // The same text: the caret moved, and the list is not about
        // where it went.
        guard revision != assist.revision, let typed = typed(since: list.anchor) else {
            closeCompletions()
            return
        }
        list.narrow(to: typed)
        guard !list.isEmpty else {
            closeCompletions()
            return
        }
        assist.completions = list
        assist.revision = revision
        showCompletions()
    }

    /// A key that would move the caret, break the line, indent, or
    /// cancel, pressed in `view`: taken by the list of completions if
    /// it is up, and by a panel if Escape. Whether it was taken.
    func assistKey(_ name: String, in view: EditorView) -> Bool {
        guard view === editor else { return false }
        if var list = assist.completions {
            switch name {
            case "moveUp:", "moveDown:":
                list.move(by: name == "moveUp:" ? -1 : 1)
                assist.completions = list
                showCompletions()
                return true
            case "insertNewline:", "insertTab:":
                acceptCompletion()
                return true
            case "cancelOperation:":
                closeCompletions()
                return true
            default:
                return false
            }
        }
        if name == "cancelOperation:", isShowingTip {
            cancelHover()
            closeTip()
            return true
        }
        // A peek under the line: Return goes there, Escape closes it.
        return peekKey(name)
    }

    /// Puts away everything by the caret: the window is closing, or
    /// showing another document.
    func closeAssist() {
        closePeek()
        cancelHover()
        closeTip()
        closeCompletions()
        if let pending = assist.pendingSignature { servers.cancel(pending) }
        assist.pendingSignature = nil
        assist.signatureToken += 1
    }
}
