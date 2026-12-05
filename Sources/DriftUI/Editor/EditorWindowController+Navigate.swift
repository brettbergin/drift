import AppKit
import DriftCore

// Getting around by name: Go to Definition, Find References, Go to
// Symbol in Folder, and Back and Forward through the places jumps were
// made from.
//
// All of it goes by the folder's symbol index, which knows names and
// not meanings: what is found is everything called that, and which of
// several is meant is a guess the window makes only when it is a safe
// one (`DefinitionChoice`).

extension EditorWindowController {
    // MARK: Places

    /// Where the caret is, as somewhere to come back to.
    func currentPlace() -> JumpPlace? {
        guard let info = try? editorDocument.info() else { return nil }
        return JumpPlace(path: info.path, document: editorDocument.id, position: info.caret)
    }

    /// A jump is about to be made from where the caret is.
    func recordJump() {
        followEdits()
        if let here = currentPlace() {
            jumps.record(leaving: here)
        }
        followEdits()
    }

    /// The tab a place is in, if its document is open here.
    private func tab(holding place: JumpPlace) -> WindowTab? {
        if let path = place.path {
            return tabs.first { ($0.info?.path ?? (try? $0.document.info())?.path) == path }
        }
        return tabs.first { $0.id == place.document }
    }

    /// Brings the jump list up to date with the text: each place in a
    /// document that is open is moved to where its text is now, and
    /// marked, if it was not, so that it stays on that text from here
    /// on. A place whose document is not open keeps where it last was.
    /// Marks of places the list no longer holds are dropped.
    ///
    /// Done before the list is asked anything and after it changes,
    /// and when a document opens here.
    func followEdits() {
        // Where each marked place is now, a document at a time.
        var open: [DocumentID: WindowTab] = [:]
        var wanted: [DocumentID: [UInt64]] = [:]
        for place in jumps.places {
            guard let tab = tab(holding: place) else { continue }
            open[tab.id] = tab
            if let mark = place.mark, place.document == tab.id { wanted[tab.id, default: []].append(mark) }
        }
        var found: [UInt64: TextPosition] = [:]
        for (id, marks) in wanted {
            guard let places = try? open[id]?.document.places(of: marks) else { continue }
            found.merge(places) { first, _ in first }
        }
        var kept: [DocumentID: Set<UInt64>] = [:]
        jumps.update { place in
            var place = place
            guard let tab = tab(holding: place) else {
                place.mark = nil
                return place
            }
            if let mark = place.mark, place.document == tab.id, let position = found[mark] {
                place.position = position
            } else {
                // Not marked yet, or its mark went with the text it
                // was in (a file read again): marked where it last was.
                place.mark = try? tab.document.setMark(at: place.position)
            }
            place.document = tab.id
            if let mark = place.mark { kept[tab.id, default: []].insert(mark) }
            return place
        }
        for (id, marks) in jumpMarks {
            let gone = marks.subtracting(kept[id] ?? [])
            guard !gone.isEmpty, let tab = tabs.first(where: { $0.id == id }) else { continue }
            try? tab.document.dropMarks(Array(gone))
        }
        jumpMarks = kept
    }

    /// `tab`'s document is leaving this window: its places are left
    /// where their text is now, and their marks dropped. A peek that
    /// shows it is put away first.
    func settlePlaces(in tab: WindowTab) {
        closePeek(showing: tab)
        followEdits()
        if let marks = jumpMarks.removeValue(forKey: tab.id) {
            try? tab.document.dropMarks(Array(marks))
        }
        jumps.update { place in
            guard place.document == tab.id, place.mark != nil else { return place }
            var place = place
            place.mark = nil
            return place
        }
    }

    /// Goes to the start of `line`, counted from 0, remembering where
    /// from.
    func jump(toLine line: UInt64) {
        recordJump()
        goTo(line: line)
    }

    /// Goes to `position` in the document in front, remembering where
    /// from.
    func jump(to position: TextPosition) {
        recordJump()
        goTo(position)
    }

    /// Opens the folder's file at `path`, remembering where from.
    func jump(toFile path: String) {
        recordJump()
        openFile(path)
    }

    /// Shows `place`: its file, opened again if its tab was closed,
    /// with the caret where it was. False if it can no longer be gone
    /// to: a file that is gone, a document that was thrown away.
    private func show(_ place: JumpPlace) -> Bool {
        if let path = place.path {
            guard let document = try? EditorDocument.open(path: path, in: editorDocument.session) else { return false }
            openInPlaceOfBlank(document)
        } else {
            guard let tab = tabs.first(where: { $0.id == place.document }) else { return false }
            select(tab)
        }
        goTo(place.position)
        window?.makeFirstResponder(editor)
        return true
    }

    /// Goes back to where the last jump was made from.
    @objc public func goBack(_: Any?) {
        followEdits()
        guard let here = currentPlace() else { return }
        while let place = jumps.back(from: here) {
            if show(place) { break }
        }
        followEdits()
    }

    /// Goes forward again, to where Back was pressed.
    @objc public func goForward(_: Any?) {
        followEdits()
        while let place = jumps.forward() {
            if show(place) { break }
        }
        followEdits()
    }

    // MARK: Go to Definition

    /// The name at the caret and what to do about its definitions, or
    /// nil where there is no name.
    ///
    /// A document that is not one of the folder's files answers for
    /// what it defines itself, ahead of the folder; its own definitions
    /// have no path.
    func definitionChoice() -> (name: String, choice: DefinitionChoice)? {
        guard let name = (try? editorDocument.wordAtCaret()) ?? nil, let info = try? editorDocument.info() else {
            return nil
        }
        let inFolder = info.path.flatMap { workspace?.relativePath(of: $0) }
        var definitions: [FolderSymbol] = []
        if inFolder == nil {
            let own = (try? editorDocument.outline()) ?? []
            definitions = own.filter { $0.name == name }.map {
                FolderSymbol(name: $0.name, kind: $0.kind, path: "", line: $0.line, column: $0.column)
            }
        }
        if let workspace, let found = try? workspace.definitions(of: name, near: inFolder) {
            definitions += found.definitions
        }
        return (name, DefinitionChoice.among(definitions, from: inFolder ?? "", at: info.caret))
    }

    /// Goes to `symbol`, remembering where from. A symbol with no path
    /// is in the document in front.
    func jump(to symbol: FolderSymbol) {
        recordJump()
        if !symbol.path.isEmpty {
            guard let workspace else { return }
            openFile(symbol.path)
            // A file that could not be opened has said so; the caret
            // of whatever is in front stays where it is.
            guard (try? editorDocument.info())?.path == workspace.path(of: symbol.path) else { return }
        }
        goTo(symbol.position)
        window?.makeFirstResponder(editor)
    }

    /// `symbols` as rows of a list: each its name, with what it is and
    /// where beside it. Choosing one goes to it.
    func definitionItems(_ symbols: [FolderSymbol]) -> [PaletteItem] {
        symbols.map { symbol in
            let detail = symbol.path.isEmpty ? "\(symbol.kind)   Ln \(symbol.line + 1)" : SymbolRows.detail(symbol)
            return PaletteItem(title: symbol.name, detail: detail) { [weak self] in self?.jump(to: symbol) }
        }
    }

    /// Goes to where the folder's index of names says a name is
    /// defined, `asked` being what it said. One definition is gone to;
    /// so is the one in the file being read; several that are no
    /// likelier than each other are a list to choose from. (The command
    /// itself asks a language server first:
    /// EditorWindowController+ServerNavigate.swift.)
    func goToDefinition(byIndex asked: (name: String, choice: DefinitionChoice)) {
        switch asked.choice {
        case .none:
            // Not among the names gathered so far: asked again once
            // the folder has been read.
            let again = { @MainActor [weak self] in
                guard let self, let asked = definitionChoice() else { return }
                goToDefinition(byIndex: asked)
            }
            if !afterFolderIsRead(again) { say("No definition of \(asked.name)") }
        case .here:
            say("\(asked.name) is defined here")
        case let .go(symbol):
            jump(to: symbol)
        case let .choose(symbols):
            showList(definitionItems(symbols), placeholder: "Definitions of \(asked.name)", emptyMessage: nil)
        }
    }

    // MARK: A folder still being read

    /// How often a window that is waiting for the folder's names asks
    /// whether they have been gathered, in seconds.
    static let readingPoll: TimeInterval = 0.1

    /// Whether the folder's files are still being asked what they
    /// define, so that a name not found may yet be.
    var isReadingFolder: Bool { (try? workspace?.symbolStatus())?.indexing ?? false }

    /// If the folder's names are still being gathered, says so, and
    /// has `again` called once they have been, unless the caret has
    /// moved by then: a name asked for a moment after a window opens
    /// is found, a moment late, and not said to be defined nowhere.
    /// False, with nothing done, if the folder has been read.
    func afterFolderIsRead(_ again: @escaping @MainActor () -> Void) -> Bool {
        readingWait?.timer.invalidate()
        readingWait = nil
        guard isReadingFolder, let here = currentPlace() else { return false }
        say("Reading the folder...")
        // A timer, not a task: it is the run loop that a window waits in.
        let timer = Timer.scheduledTimer(
            timeInterval: Self.readingPoll, target: self, selector: #selector(askWhetherFolderIsRead(_:)), userInfo: nil,
            repeats: true
        )
        readingWait = (timer, here, again)
        return true
    }

    /// Calls what is waiting for the folder's names, if they have been
    /// gathered; and stops waiting if the caret has moved since.
    @objc func askWhetherFolderIsRead(_ timer: Timer) {
        guard let waiting = readingWait, waiting.timer === timer, currentPlace() == waiting.from else {
            // Moved on, or asked again since: nobody is waiting for this.
            timer.invalidate()
            if readingWait?.timer === timer { readingWait = nil }
            return
        }
        guard !isReadingFolder else { return }
        timer.invalidate()
        readingWait = nil
        waiting.again()
    }

    // MARK: Go to Symbol in Folder

    /// What the folder defines that `query` fits, best first, as rows
    /// of a list: each a name, with what it is and where beside it.
    /// Of several folders, ranked together, each with its folder's
    /// name.
    func folderSymbolResults(_ query: String) -> [PaletteModel.Result] {
        guard let workspace else { return [] }
        let across = listsAcrossFolders
        let asked = across
            ? try? Workspace.symbols(matching: query, across: folders, limit: 50)
            : try? workspace.symbols(matching: query, limit: 50)
        guard let found = asked else { return [] }
        return found.symbols.map { symbol in
            // The engine counts a name's letters in UTF-16 units; a row
            // marks characters.
            var places: [Int: Int] = [:]
            var units = 0
            for (index, character) in symbol.name.enumerated() {
                places[units] = index
                units += character.utf16.count
            }
            if across, let owner = windowFolder(id: symbol.workspace) {
                let detail = "\(symbol.kind)   \(folderLabel(owner))  \(symbol.path):\(symbol.line + 1)"
                let item = PaletteItem(title: symbol.name, detail: detail) { [weak self, weak owner] in
                    guard let owner else { return }
                    self?.jump(to: symbol, in: owner)
                }
                return PaletteModel.Result(item: item, positions: symbol.positions.compactMap { places[$0] })
            }
            let item = PaletteItem(title: symbol.name, detail: SymbolRows.detail(symbol)) { [weak self] in
                self?.jump(to: symbol)
            }
            return PaletteModel.Result(item: item, positions: symbol.positions.compactMap { places[$0] })
        }
    }

    /// What Go to Symbol in Folder shows: a list that asks the folder
    /// what it defines as you type, and again by itself while the
    /// folder is still being read.
    func symbolFinder() -> PaletteModel {
        guard workspace != nil else {
            return PaletteModel(items: [], emptyMessage: "Open a folder to find what it defines")
        }
        let model = PaletteModel { [weak self] query in self?.folderSymbolResults(query) ?? [] }
        // While the folder is being read, the list fills as it is.
        model.stillFilling = { [weak self] in self?.anyFolderReadingSymbols() ?? false }
        model.onGoToLine = { [weak self] line in self?.jump(toLine: line) }
        return model
    }

    /// Opens a list of what the folder's files define; choosing one
    /// goes to it.
    @objc public func showGoToSymbolInFolder(_: Any?) {
        guard let window, palette == nil else { return }
        let controller = PaletteController(model: symbolFinder(), theme: theme, placeholder: "Go to a symbol in the folder")
        controller.onClose = { [weak self] in self?.palette = nil }
        palette = controller
        controller.show(over: window)
    }

    // MARK: Find References

    /// Has the search panel ask for `name`, whole and as it is written.
    func setSearchPanel(for name: String) {
        let panel = searchPanel
        panel.field.stringValue = name
        panel.regexButton.isOn = false
        panel.caseButton.isOn = true
        panel.wordButton.isOn = true
    }

    /// Looks through the folder for `name`, whole and as it is written,
    /// and lists what it finds in the search panel, with the keyboard
    /// in the list.
    ///
    /// It is a search for the word, so it finds the name wherever it is
    /// written, in a comment as much as in a call. (The command itself
    /// asks a language server first:
    /// EditorWindowController+ServerNavigate.swift.)
    func searchForReferences(_ name: String) {
        setSearchPanel(for: name)
        showSide(.search)
        search.start()
        window?.makeFirstResponder(searchPanel.list)
    }
}
