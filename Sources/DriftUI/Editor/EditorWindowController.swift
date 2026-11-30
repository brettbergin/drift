import AppKit
import DriftCore

/// One editor window: glass, the document in one or more panes, and a
/// slim status line.
///
/// It owns the document's life on disk: save, save as, revert, the "save
/// changes?" question on close, and noticing when the file changed
/// underneath it. It also owns the panes: splitting, closing, moving the
/// keyboard between them, and keeping every pane current with what the
/// others type. The menus' actions reach it through the responder chain.
@MainActor
public final class EditorWindowController: NSWindowController, NSWindowDelegate, NSMenuItemValidation {
    /// The pane with the keyboard: the one commands, the status line, and
    /// the palette act on.
    public private(set) var editor: EditorView
    /// The panes and the dividers between them.
    public let grid: PaneGridView
    public var editorDocument: EditorDocument { editor.document }
    /// Called once, when the window has closed and the document with it.
    public var onClose: ((EditorWindowController) -> Void)?
    /// Called when anything a saved session records has changed: a
    /// caret, the file, the panes, or the window's place.
    public var onStateChange: (() -> Void)?
    private var lastInfo: DocumentInfo?
    /// The name of the draft this window's text is kept in between runs
    /// while its document has never been saved (see `SessionKeeper`). A
    /// window brought back from a session is given the name it had.
    public var draftName = SessionStore.newDraftName()

    /// Whether this window shows a document that has never been saved
    /// and has text in it: what a session keeps as a draft.
    public var isUntitledWithText: Bool {
        guard let info = lastInfo else { return false }
        return info.path == nil && info.length > 0
    }

    /// The text to keep as this window's draft, and the revision it is
    /// at. Nil for a file's window and for an empty document.
    public func draft() -> (text: String, revision: UInt64)? {
        guard isUntitledWithText, let info = lastInfo,
              let text = try? editorDocument.text(in: TextRange(start: 0, end: info.length))
        else { return nil }
        return (text, info.revision)
    }

    /// The revision of the document's text, as last reported.
    public var textRevision: UInt64? { lastInfo?.revision }

    /// Whether this window was opened for something that is waiting for
    /// it to close (`drift --wait`, as git runs its editor). Such a
    /// window is not part of the saved session.
    public var isTransient = false

    /// The frosted glass behind everything, as in ghostgrid.
    public let glass = NSVisualEffectView()
    private let status = NSTextField(labelWithString: "")
    /// Offers an update, at the left of the status line, while there is
    /// one. Hidden otherwise.
    let updateButton = NSButton(title: "", target: nil, action: nil)

    /// What the update button says. Nil, the usual case, hides it.
    public var updateLabel: String? {
        didSet {
            updateButton.title = updateLabel ?? ""
            updateButton.isHidden = updateLabel == nil
            styleUpdateButton()
        }
    }

    /// The update button was pressed.
    public var onUpdate: (() -> Void)?

    /// Where the status text is, in the window's content.
    var statusFrame: NSRect { status.frame }

    /// What the status line says.
    var statusText: String { status.stringValue }
    private var askedAboutDiskChange = false

    public init(document: EditorDocument, theme: EditorTheme = .standard, contentSize: NSSize = NSSize(width: 1100, height: 720)) {
        editor = EditorView(document: document, theme: theme)
        grid = PaneGridView(first: editor)
        grid.dividerColor = theme.divider
        let window = NSWindow(
            contentRect: NSRect(origin: .zero, size: contentSize),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        window.titlebarAppearsTransparent = true
        window.tabbingMode = .disallowed
        window.isOpaque = false
        window.backgroundColor = .clear
        window.minSize = NSSize(width: 420, height: 240)
        window.isReleasedWhenClosed = false

        glass.material = .hudWindow
        glass.blendingMode = .behindWindow
        glass.state = .active
        window.contentView = glass

        status.font = Rice.mono(11)
        status.textColor = Rice.subtext
        status.alignment = .right
        status.lineBreakMode = .byTruncatingHead

        updateButton.isBordered = false
        updateButton.isHidden = true
        updateButton.font = Rice.mono(11, weight: .medium)
        updateButton.setContentHuggingPriority(.required, for: .horizontal)
        updateButton.setContentCompressionResistancePriority(.required, for: .horizontal)
        status.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

        for view in [grid, status, updateButton] {
            view.translatesAutoresizingMaskIntoConstraints = false
            glass.addSubview(view)
        }
        NSLayoutConstraint.activate([
            // Below the transparent title bar.
            grid.topAnchor.constraint(equalTo: glass.safeAreaLayoutGuide.topAnchor),
            grid.leadingAnchor.constraint(equalTo: glass.leadingAnchor),
            grid.trailingAnchor.constraint(equalTo: glass.trailingAnchor),
            grid.bottomAnchor.constraint(equalTo: status.topAnchor, constant: -4),
            updateButton.leadingAnchor.constraint(equalTo: glass.leadingAnchor, constant: 12),
            updateButton.centerYAnchor.constraint(equalTo: status.centerYAnchor),
            // The status text starts after the button, which takes no
            // room while it is hidden.
            status.leadingAnchor.constraint(equalTo: updateButton.trailingAnchor, constant: 12),
            status.trailingAnchor.constraint(equalTo: glass.trailingAnchor, constant: -12),
            status.bottomAnchor.constraint(equalTo: glass.bottomAnchor, constant: -6),
        ])

        super.init(window: window)
        window.delegate = self
        window.center()
        window.initialFirstResponder = editor
        adopt(editor)
        grid.onLayoutChange = { [weak self] in self?.onStateChange?() }
        status.textColor = theme.statusText
        updateButton.target = self
        updateButton.action = #selector(updatePressed(_:))
        refresh()
    }

    @objc private func updatePressed(_: Any?) {
        onUpdate?()
    }

    /// The button's words in the accent color: the one thing in the
    /// status line that can be pressed.
    private func styleUpdateButton() {
        updateButton.attributedTitle = NSAttributedString(
            string: updateButton.title,
            attributes: [.foregroundColor: Rice.focus, .font: Rice.mono(11, weight: .medium)]
        )
    }

    /// The look of the panes, the dividers, and the status line. Set it
    /// to restyle the window, for instance after the Ghostty config
    /// changed.
    public var theme: EditorTheme {
        get { editor.theme }
        set {
            for pane in editors { pane.theme = newValue }
            grid.dividerColor = newValue.divider
            status.textColor = newValue.statusText
        }
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    // MARK: Panes

    /// Every pane's editor, in reading order: left before right, top
    /// before bottom.
    public var editors: [EditorView] {
        grid.arrangement.panes.compactMap { grid.view(for: $0) as? EditorView }
    }

    /// How far one press of a resize key moves a divider, in points.
    /// Ghostty's default for resize_split.
    public static let resizeStep: CGFloat = 10

    private func adopt(_ pane: EditorView) {
        pane.onChange = { [weak self] view in self?.paneChanged(view) }
        pane.onFocus = { [weak self] view in self?.paneTookFocus(view) }
    }

    /// Only one pane among several fades when it loses the keyboard.
    private func updateFading() {
        let panes = editors
        for pane in panes { pane.fadesWhenUnfocused = panes.count > 1 }
    }

    private func paneChanged(_ view: EditorView) {
        // What one pane types, the others show. Each asks the engine
        // where its own cursors were carried to.
        let revision = view.document.state?.revision
        for other in editors where other !== view && other.document.state?.revision != revision {
            other.documentChangedInAnotherView()
        }
        refresh()
    }

    private func paneTookFocus(_ view: EditorView) {
        guard view !== editor else { return }
        let previous = editor
        editor = view
        previous.needsDisplay = true
        refresh()
    }

    /// Splits the pane with the keyboard and gives the new pane the
    /// keyboard. The new pane shows the same document from where you
    /// were, with cursors of its own.
    @discardableResult
    public func split(toward direction: PaneLayout.Direction) -> EditorView? {
        guard let pane = grid.pane(of: editor) else { return nil }
        let document: EditorDocument
        do {
            document = try editor.document.openView()
        } catch {
            show(error, doing: "split")
            return nil
        }
        let new = EditorView(document: document, theme: theme)
        new.wrapsLines = wrapsLines
        new.scrollOffset = editor.scrollOffset
        guard grid.split(pane, toward: direction, adding: new) != nil else {
            // The window is as split as it gets.
            try? document.closeView()
            NSSound.beep()
            return nil
        }
        adopt(new)
        updateFading()
        window?.makeFirstResponder(new)
        onStateChange?()
        return new
    }

    @objc public func splitRight(_: Any?) {
        split(toward: .right)
    }

    @objc public func splitDown(_: Any?) {
        split(toward: .down)
    }

    /// Closes the pane with the keyboard. The document stays open in the
    /// others; the last pane goes with the window.
    @objc public func closePane(_: Any?) {
        guard editors.count > 1, let pane = grid.pane(of: editor) else {
            guard let window else { return }
            if windowShouldClose(window) { window.close() }
            return
        }
        let closing = editor
        guard let heir = grid.close(pane), let next = grid.view(for: heir) as? EditorView else { return }
        closing.onChange = nil
        closing.onFocus = nil
        try? closing.document.closeView()
        editor = next
        updateFading()
        window?.makeFirstResponder(next)
        refresh()
    }

    /// Moves the keyboard to the pane across the focused pane's edge in
    /// `direction`. False if there is none.
    @discardableResult
    public func focus(toward direction: PaneLayout.Direction) -> Bool {
        guard let pane = grid.pane(of: editor),
              let neighbor = grid.arrangement.neighbor(of: pane, toward: direction),
              let view = grid.view(for: neighbor) as? EditorView
        else { return false }
        grid.unzoom()
        window?.makeFirstResponder(view)
        return true
    }

    @objc public func focusPaneLeft(_: Any?) {
        focus(toward: .left)
    }

    @objc public func focusPaneRight(_: Any?) {
        focus(toward: .right)
    }

    @objc public func focusPaneUp(_: Any?) {
        focus(toward: .up)
    }

    @objc public func focusPaneDown(_: Any?) {
        focus(toward: .down)
    }

    private func resize(toward direction: PaneLayout.Direction) {
        guard let pane = grid.pane(of: editor) else { return }
        grid.resize(pane, toward: direction, by: Self.resizeStep)
    }

    @objc public func resizePaneLeft(_: Any?) {
        resize(toward: .left)
    }

    @objc public func resizePaneRight(_: Any?) {
        resize(toward: .right)
    }

    @objc public func resizePaneUp(_: Any?) {
        resize(toward: .up)
    }

    @objc public func resizePaneDown(_: Any?) {
        resize(toward: .down)
    }

    /// Whether this window's panes wrap lines too long for them. One
    /// switch for the window: every pane shows the same document.
    public var wrapsLines = false {
        didSet {
            guard wrapsLines != oldValue else { return }
            for pane in editors { pane.wrapsLines = wrapsLines }
            onStateChange?()
        }
    }

    @objc public func toggleSoftWrap(_: Any?) {
        wrapsLines.toggle()
    }

    @objc public func equalizePanes(_: Any?) {
        grid.equalize()
    }

    /// Gives the pane with the keyboard the whole window, or gives it
    /// back.
    @objc public func zoomPane(_: Any?) {
        guard let pane = grid.pane(of: editor) else { return }
        grid.toggleZoom(pane)
    }

    /// Commands that need another pane are off while there is only one.
    public func validateMenuItem(_ item: NSMenuItem) -> Bool {
        switch item.action {
        case #selector(focusPaneLeft(_:)), #selector(focusPaneRight(_:)), #selector(focusPaneUp(_:)),
             #selector(focusPaneDown(_:)), #selector(resizePaneLeft(_:)), #selector(resizePaneRight(_:)),
             #selector(resizePaneUp(_:)), #selector(resizePaneDown(_:)), #selector(equalizePanes(_:)),
             #selector(zoomPane(_:)):
            return editors.count > 1
        case #selector(toggleSoftWrap(_:)):
            // Checked while the window wraps.
            item.state = wrapsLines ? .on : .off
            return true
        default:
            return true
        }
    }

    // MARK: What the window shows about the document

    /// Updates the title, the edited dot, and the status line.
    public func refresh() {
        guard let window, let info = try? editorDocument.info() else { return }
        lastInfo = info
        onStateChange?()
        window.title = info.name
        window.representedURL = info.path.map { URL(fileURLWithPath: $0) }
        window.isDocumentEdited = info.dirty
        status.stringValue = Self.statusLine(info)
    }

    /// "Ln 12, Col 4   2 cursors   Spaces: 4   UTF-8   LF"
    static func statusLine(_ info: DocumentInfo) -> String {
        var parts = ["Ln \(info.caret.line + 1), Col \(info.caret.column + 1)"]
        if info.cursors > 1 { parts.append("\(info.cursors) cursors") }
        if info.selection.end > info.selection.start, info.cursors == 1 {
            parts.append("\(info.selection.end - info.selection.start) selected")
        }
        parts.append(info.indentTabs ? "Tabs" : "Spaces: \(info.indentWidth)")
        let encodings = ["utf8": "UTF-8", "utf8_bom": "UTF-8 BOM", "utf16_le": "UTF-16 LE", "utf16_be": "UTF-16 BE", "latin1": "Latin-1"]
        parts.append(encodings[info.encoding] ?? info.encoding)
        parts.append(["lf": "LF", "crlf": "CRLF", "mixed": "Mixed"][info.lineEnding] ?? info.lineEnding)
        if let language = info.languageTitle { parts.append(language) }
        if info.binary { parts.append("binary") }
        if info.disk == "missing" { parts.append("deleted on disk") }
        return parts.joined(separator: "   ")
    }

    // MARK: The palette

    private var palette: PaletteController?

    /// Opens the command palette: everything in the menus, by typing.
    @objc public func showCommandPalette(_: Any?) {
        showPalette(query: "")
    }

    /// Opens the palette ready for a line number.
    @objc public func showGoToLine(_: Any?) {
        showPalette(query: ":")
    }

    private func showPalette(query: String) {
        guard let window, palette == nil, let menu = NSApp.mainMenu else { return }
        let skipped = [#selector(showCommandPalette(_:)), #selector(showGoToLine(_:))]
        let model = PaletteModel(items: PaletteItem.items(from: menu, skipping: skipped))
        model.onGoToLine = { [weak self] line in self?.goTo(line: line) }
        let controller = PaletteController(model: model, theme: theme)
        controller.onClose = { [weak self] in self?.palette = nil }
        palette = controller
        controller.show(over: window, query: query)
    }

    /// What Go to Symbol lists: everything the document defines.
    /// Choosing one puts the caret on its name.
    func symbolItems() -> [PaletteItem] {
        let symbols = (try? editorDocument.outline()) ?? []
        return Outline.rows(symbols).map { row in
            PaletteItem(title: row.title, detail: row.detail) { [weak self] in self?.goTo(row.position) }
        }
    }

    /// What Set Language lists: going by the file, then every language
    /// there is a pack for.
    func languageItems() -> [PaletteItem] {
        let current = (try? editorDocument.info())?.language
        let languages = ((try? editorDocument.session.languages()) ?? [])
            .sorted { $0.title.localizedCaseInsensitiveCompare($1.title) == .orderedAscending }
        let automatic = PaletteItem(title: "Automatic", detail: "by the file's name and first lines") { [weak self] in
            self?.setLanguage(nil)
        }
        return [automatic] + languages.map { language in
            PaletteItem(title: language.title, detail: language.name == current ? "current" : "") { [weak self] in
                self?.setLanguage(language.name)
            }
        }
    }

    /// Puts the document in the language pack called `name`, or, with
    /// nil, in whatever its file's name and first lines say, and shows
    /// it that way in every pane.
    public func setLanguage(_ name: String?) {
        do {
            try editorDocument.setLanguage(name)
        } catch {
            show(error, doing: "change the language of")
            return
        }
        for pane in editors {
            pane.documentChangedInAnotherView()
        }
        refresh()
    }

    /// Opens a list of everything the document defines; choosing one
    /// goes to it.
    @objc public func showGoToSymbol(_: Any?) {
        showList(symbolItems(), placeholder: "Go to a symbol", emptyMessage: "Nothing in this file has a name drift knows")
    }

    /// Opens a list of languages to put the document in.
    @objc public func showSetLanguage(_: Any?) {
        showList(languageItems(), placeholder: "Set the language", emptyMessage: nil)
    }

    private func showList(_ items: [PaletteItem], placeholder: String, emptyMessage: String?) {
        guard let window, palette == nil else { return }
        let model = PaletteModel(items: items, emptyMessage: emptyMessage)
        model.onGoToLine = { [weak self] line in self?.goTo(line: line) }
        let controller = PaletteController(model: model, theme: theme, placeholder: placeholder)
        controller.onClose = { [weak self] in self?.palette = nil }
        palette = controller
        controller.show(over: window)
    }

    /// Puts the caret at `position` and brings it into view, in the pane
    /// with the keyboard.
    public func goTo(_ position: TextPosition) {
        _ = try? editorDocument.setCursor(position)
        editor.documentDidChangeElsewhere()
    }

    /// Puts the caret at the start of `line` (counted from 0) and brings
    /// it into view, in the pane with the keyboard.
    public func goTo(line: UInt64) {
        _ = try? editorDocument.setCursor(TextPosition(line: line, column: 0))
        editor.documentDidChangeElsewhere()
    }

    // MARK: Sessions

    private static func point(_ offset: CGPoint) -> Session.Point {
        Session.Point(x: offset.x, y: offset.y)
    }

    /// This window as a saved session records it: by its file's path,
    /// or, for a document that has never been saved, by the name of its
    /// draft. Nil for a transient window, and for an untitled document
    /// with nothing in it, which there is nothing to bring back of.
    public func sessionWindow() -> Session.Window? {
        guard !isTransient, let window, let info = lastInfo, info.path != nil || info.length > 0 else { return nil }
        let frame = window.frame
        let panes = editors
        var split: Session.Split?
        if panes.count > 1, let focus = panes.firstIndex(where: { $0 === editor }) {
            split = Session.Split(
                layout: grid.arrangement,
                panes: panes.map { Session.Pane(caret: $0.caret, scroll: Self.point($0.scrollOffset)) },
                focus: focus
            )
        }
        let place = Session.Frame(x: frame.minX, y: frame.minY, width: frame.width, height: frame.height)
        let scroll = Self.point(editor.scrollOffset)
        guard let path = info.path else {
            return Session.Window(
                draft: draftName, frame: place, caret: editor.caret, scroll: scroll, split: split, wrap: wrapsLines
            )
        }
        return Session.Window(
            path: path, frame: place, caret: editor.caret, scroll: scroll, split: split, wrap: wrapsLines
        )
    }

    /// Puts the window, its panes, and each pane's caret and scroll
    /// position back where a saved session had them, as far as that
    /// still makes sense.
    public func restore(_ saved: Session.Window) {
        let frame = NSRect(x: saved.frame.x, y: saved.frame.y, width: saved.frame.width, height: saved.frame.height)
        // Only onto a screen that is still there.
        if saved.frame.isUsable, NSScreen.screens.contains(where: { $0.visibleFrame.intersects(frame) }) {
            window?.setFrame(frame, display: false)
        }
        // Before the panes are placed: where a pane is scrolled to is
        // read by how its lines are shown.
        wrapsLines = saved.wrap
        if let split = saved.split, restore(split) { return }
        place(editor, caret: saved.caret, scroll: saved.scroll)
    }

    private func place(_ pane: EditorView, caret: TextPosition, scroll: Session.Point) {
        _ = try? pane.document.setCursor(caret)
        pane.documentDidChangeElsewhere()
        pane.scrollOffset = CGPoint(x: scroll.x, y: scroll.y)
    }

    /// Splits a window that is still one pane the way `split` says.
    /// False, with the window left as one pane, if that cannot be done.
    private func restore(_ split: Session.Split) -> Bool {
        guard split.isUsable, editors.count == 1 else { return false }
        // This window's pane, and a new view of the document for each of
        // the others.
        var panes = [editor]
        while panes.count < split.panes.count, let document = try? editor.document.openView() {
            let pane = EditorView(document: document, theme: theme)
            pane.wrapsLines = wrapsLines
            panes.append(pane)
        }
        guard panes.count == split.panes.count, grid.restore(split.layout, views: panes) else {
            for pane in panes.dropFirst() { try? pane.document.closeView() }
            return false
        }
        for pane in panes.dropFirst() { adopt(pane) }
        updateFading()
        // Sizes first: a scroll position only means something in a pane
        // that has its size.
        window?.layoutIfNeeded()
        for (pane, saved) in zip(panes, split.panes) {
            place(pane, caret: saved.caret, scroll: saved.scroll)
        }
        editor = panes[split.focus]
        window?.makeFirstResponder(editor)
        refresh()
        return true
    }

    public func windowDidMove(_: Notification) {
        onStateChange?()
    }

    public func windowDidResize(_: Notification) {
        onStateChange?()
    }

    // MARK: Saving

    /// Saves to the document's file, asking where if it has none. Returns
    /// whether it was saved.
    @discardableResult
    public func save() -> Bool {
        guard let info = try? editorDocument.info() else { return false }
        return info.path == nil ? saveAs() : write(to: nil)
    }

    /// Asks for a file and saves there. Returns whether it was saved.
    @discardableResult
    public func saveAs() -> Bool {
        let panel = NSSavePanel()
        panel.canCreateDirectories = true
        if let info = try? editorDocument.info() {
            panel.nameFieldStringValue = info.name
            if let path = info.path {
                panel.directoryURL = URL(fileURLWithPath: path).deletingLastPathComponent()
            }
        }
        guard panel.runModal() == .OK, let url = panel.url else { return false }
        return write(to: url.path)
    }

    /// Writes the document to `path`, or to its own file when nil, and
    /// says so if it cannot.
    @discardableResult
    public func write(to path: String?) -> Bool {
        do {
            try editorDocument.save(to: path)
            askedAboutDiskChange = false
            refresh()
            return true
        } catch {
            show(error, doing: "save")
            return false
        }
    }

    @objc public func saveDocument(_: Any?) {
        save()
    }

    @objc public func saveDocumentAs(_: Any?) {
        saveAs()
    }

    /// Reads the file again, dropping unsaved changes.
    @objc public func revertDocumentToSaved(_: Any?) {
        do {
            try editorDocument.reload()
            askedAboutDiskChange = false
            for pane in editors where pane !== editor {
                pane.documentChangedInAnotherView()
            }
            editor.documentDidChangeElsewhere()
            refresh()
        } catch {
            show(error, doing: "reload")
        }
    }

    private func show(_ error: any Error, doing what: String) {
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = "drift could not \(what) \"\(window?.title ?? "this document")\"."
        if case let EngineError.command(_, message) = error {
            alert.informativeText = message
        } else {
            alert.informativeText = "\(error)"
        }
        alert.runModal()
    }

    // MARK: Closing

    public func windowShouldClose(_: NSWindow) -> Bool {
        guard (try? editorDocument.info())?.dirty == true else { return true }
        let alert = NSAlert()
        alert.messageText = "Save changes to \"\(window?.title ?? "this document")\"?"
        alert.informativeText = "Your changes will be lost if you do not save them."
        alert.addButton(withTitle: "Save")
        alert.addButton(withTitle: "Cancel")
        alert.addButton(withTitle: "Don't Save")
        switch alert.runModal() {
        case .alertFirstButtonReturn: return save()
        case .alertThirdButtonReturn: return true
        default: return false
        }
    }

    public func windowWillClose(_: Notification) {
        // Closing the document closes every pane's view of it.
        try? editorDocument.close()
        onClose?(self)
        onClose = nil
    }

    // MARK: Changes made by something else

    public func windowDidBecomeKey(_: Notification) {
        guard let info = try? editorDocument.info(), info.disk == "changed" else { return }
        if !info.dirty {
            // Nothing of ours to lose: just show what is on disk now.
            revertDocumentToSaved(nil)
            return
        }
        guard !askedAboutDiskChange else { return }
        askedAboutDiskChange = true
        let alert = NSAlert()
        alert.messageText = "\"\(info.name)\" changed on disk."
        alert.informativeText = "You also have unsaved changes here. Reloading discards them."
        alert.addButton(withTitle: "Keep My Changes")
        alert.addButton(withTitle: "Reload")
        if alert.runModal() == .alertSecondButtonReturn {
            revertDocumentToSaved(nil)
        }
    }
}
