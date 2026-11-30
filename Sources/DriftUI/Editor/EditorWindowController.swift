import AppKit
import DriftCore

/// One editor window: glass, its documents in one or more panes, and a
/// slim status line.
///
/// A window has tabs, one for each document open in it, and panes, each
/// showing one of them. It owns each document's life on disk: save, save
/// as, revert, the "save changes?" question on close, and noticing when
/// the file changed underneath it. It also owns the panes: splitting,
/// closing, moving the keyboard between them, and keeping every pane
/// current with what the others type. The menus' actions reach it
/// through the responder chain.
@MainActor
public final class EditorWindowController: NSWindowController, NSWindowDelegate, NSMenuItemValidation {
    /// The pane with the keyboard: the one commands, the status line, and
    /// the palette act on.
    public private(set) var editor: EditorView
    /// The panes and the dividers between them.
    public let grid: PaneGridView
    /// The document the pane with the keyboard shows, through that
    /// pane's view of it.
    public var editorDocument: EditorDocument { editor.document }
    /// The documents open in this window, in the order of their tabs.
    /// Never empty while the window is open.
    public private(set) var tabs: [WindowTab]
    /// For each pane, the view it has on each document it has shown.
    /// One of them is the one it shows now.
    private var paneViews: [PaneLayout.Pane: [DocumentID: EditorView]] = [:]
    /// Called once, when the window has closed and its documents with it.
    public var onClose: ((EditorWindowController) -> Void)?
    /// Called when anything a saved session records has changed: a
    /// caret, a file, the tabs, the panes, or the window's place.
    public var onStateChange: (() -> Void)?
    /// Called when the tabs, or what one of them says, have changed.
    var onTabsChange: (() -> Void)?

    /// The tab of the document the pane with the keyboard shows.
    public var currentTab: WindowTab {
        tabs.first { $0.id == editor.document.id } ?? tabs[0]
    }

    private var lastInfo: DocumentInfo? {
        get { currentTab.info }
        set { currentTab.info = newValue }
    }

    /// The draft name of the document being shown (see `WindowTab`).
    public var draftName: String {
        get { currentTab.draftName }
        set { currentTab.draftName = newValue }
    }

    /// Whether the document being shown has never been saved and has
    /// text in it: what a session keeps as a draft.
    public var isUntitledWithText: Bool { currentTab.isUntitledWithText }

    /// The text to keep as the draft of the document being shown, and
    /// the revision it is at. Nil for a file and for an empty document.
    public func draft() -> (text: String, revision: UInt64)? {
        currentTab.draft()
    }

    /// The revision of the shown document's text, as last reported.
    public var textRevision: UInt64? { lastInfo?.revision }

    /// What to do about a document with unsaved changes that is about
    /// to close.
    public enum SaveAnswer: Sendable {
        case save
        case discard
        case cancel
    }

    /// Asks what to do about the document `info` describes, which has
    /// unsaved changes and is about to close. An alert, unless a test
    /// answers for it.
    public var askToSave: (DocumentInfo) -> SaveAnswer = { info in
        let alert = NSAlert()
        alert.messageText = "Save changes to \"\(info.name)\"?"
        alert.informativeText = "Your changes will be lost if you do not save them."
        alert.addButton(withTitle: "Save")
        alert.addButton(withTitle: "Cancel")
        alert.addButton(withTitle: "Don't Save")
        switch alert.runModal() {
        case .alertFirstButtonReturn: return .save
        case .alertThirdButtonReturn: return .discard
        default: return .cancel
        }
    }

    /// Whether this window was opened for something that is waiting for
    /// it to close (`drift --wait`, as git runs its editor). Such a
    /// window is not part of the saved session.
    public var isTransient = false

    /// The frosted glass behind everything, as in ghostgrid.
    public let glass = NSVisualEffectView()
    /// The tabs across the top, while there is more than one document.
    public let tabBar = TabBarView(theme: .standard)
    /// How tall the tab bar is: nothing while it is hidden.
    private var tabBarHeight: NSLayoutConstraint?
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

    public init(document: EditorDocument, theme: EditorTheme = .standard, contentSize: NSSize = NSSize(width: 1100, height: 720)) {
        editor = EditorView(document: document, theme: theme)
        grid = PaneGridView(first: editor)
        tabs = [WindowTab(document: document)]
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

        tabBar.theme = theme
        tabBar.isHidden = true
        for view in [tabBar, grid, status, updateButton] {
            view.translatesAutoresizingMaskIntoConstraints = false
            glass.addSubview(view)
        }
        let tabBarHeight = tabBar.heightAnchor.constraint(equalToConstant: 0)
        self.tabBarHeight = tabBarHeight
        NSLayoutConstraint.activate([
            // Below the transparent title bar: the tabs, when there are
            // any to show, and then the panes.
            tabBar.topAnchor.constraint(equalTo: glass.safeAreaLayoutGuide.topAnchor),
            tabBar.leadingAnchor.constraint(equalTo: glass.leadingAnchor),
            tabBar.trailingAnchor.constraint(equalTo: glass.trailingAnchor),
            tabBarHeight,
            grid.topAnchor.constraint(equalTo: tabBar.bottomAnchor),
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
        tabs[0].holder = editor
        paneViews[0] = [document.id: editor]
        grid.onLayoutChange = { [weak self] in self?.onStateChange?() }
        status.textColor = theme.statusText
        updateButton.target = self
        updateButton.action = #selector(updatePressed(_:))
        tabBar.onSelect = { [weak self] index in
            guard let self, tabs.indices.contains(index) else { return }
            select(tabs[index])
        }
        tabBar.onClose = { [weak self] index in
            guard let self, tabs.indices.contains(index) else { return }
            close(tabs[index])
        }
        refresh()
    }

    /// Brings the tab bar up to date with the tabs: what each is
    /// called, which have unsaved changes, and which one is shown. The
    /// bar is there only while there is more than one tab.
    private func reloadTabBar() {
        let titles = TabTitles.unique(tabs.map { (name: $0.title, path: $0.path) })
        let current = currentTab
        tabBar.items = zip(tabs, titles).map { tab, title in
            TabBarView.Item(title: title, isDirty: tab.isDirty, isCurrent: tab === current)
        }
        let shows = tabs.count > 1
        if tabBar.isHidden == shows {
            tabBar.isHidden = !shows
            tabBarHeight?.constant = shows ? TabBarView.height : 0
        }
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
            // The views that are not showing just now, too.
            for views in paneViews.values {
                for view in views.values { view.theme = newValue }
            }
            tabBar.theme = newValue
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
        for other in editors where other !== view && other.document.id == view.document.id
            && other.document.state?.revision != revision {
            other.documentChangedInAnotherView()
        }
        refresh()
    }

    // MARK: Tabs

    private func tab(of view: EditorView) -> WindowTab? {
        tabs.first { $0.id == view.document.id }
    }

    /// Opens `document` as a tab after the current one and shows it in
    /// the pane with the keyboard. A document that is already a tab is
    /// shown, and nothing is added.
    @discardableResult
    public func open(_ document: EditorDocument) -> WindowTab {
        if let existing = tabs.first(where: { $0.id == document.id }) {
            select(existing)
            return existing
        }
        let tab = WindowTab(document: document)
        let current = tabs.firstIndex { $0 === currentTab } ?? tabs.count - 1
        tabs.insert(tab, at: current + 1)
        select(tab)
        return tab
    }

    /// Shows `tab`'s document in the pane with the keyboard.
    public func select(_ tab: WindowTab) {
        guard tabs.contains(where: { $0 === tab }), let pane = grid.pane(of: editor) else { return }
        show(tab, in: pane)
        refresh()
        onStateChange?()
    }

    /// A new, empty document in a tab of its own, shown in the pane
    /// with the keyboard.
    @objc public func newTab(_: Any?) {
        do {
            open(try EditorDocument.untitled(in: editorDocument.session))
        } catch {
            show(error, doing: "make a tab in")
        }
    }

    /// Closes the tab that is showing, whatever the panes.
    @objc public func closeTab(_: Any?) {
        close(currentTab)
    }

    @objc public func selectNextTab(_: Any?) {
        step(by: 1)
    }

    @objc public func selectPreviousTab(_: Any?) {
        step(by: -1)
    }

    private func step(by count: Int) {
        guard tabs.count > 1, let current = tabs.firstIndex(where: { $0 === currentTab }) else { return }
        select(tabs[(current + count + tabs.count) % tabs.count])
    }

    /// Shows `tab` in `pane`, through the view that pane had on it
    /// before, or a new one.
    private func show(_ tab: WindowTab, in pane: PaneLayout.Pane) {
        guard let showing = grid.view(for: pane) as? EditorView, showing.document.id != tab.id else { return }
        let view: EditorView
        if let kept = paneViews[pane]?[tab.id] {
            view = kept
            // What was typed there while this pane looked elsewhere.
            view.documentChangedInAnotherView()
        } else {
            guard let made = makeView(of: tab) else { return }
            view = made
            paneViews[pane, default: [:]][tab.id] = view
        }
        let hadKeyboard = showing === editor
        grid.replace(pane, with: view)
        if hadKeyboard {
            editor = view
            window?.makeFirstResponder(view)
        }
        updateFading()
    }

    /// A view for a pane to show `tab` through: the document's first
    /// view if no pane is using it, or else a new one.
    private func makeView(of tab: WindowTab) -> EditorView? {
        let document: EditorDocument
        if tab.holder == nil {
            document = tab.document
        } else {
            do {
                document = try tab.document.openView()
            } catch {
                show(error, doing: "show")
                return nil
            }
        }
        let view = EditorView(document: document, theme: theme)
        view.wrapsLines = wrapsLines
        adopt(view)
        if document === tab.document { tab.holder = view }
        return view
    }

    /// Lets go of a view a pane had on a document: the engine's view
    /// goes with it, unless it is the document's first.
    private func discard(_ view: EditorView) {
        view.onChange = nil
        view.onFocus = nil
        if tab(of: view)?.document !== view.document {
            try? view.document.closeView()
        }
    }

    /// Closes `tab`: asks first if its document has unsaved changes,
    /// then shows the tab beside it wherever it was showing. Closing
    /// the only tab closes the window. False if it stays open.
    @discardableResult
    public func close(_ tab: WindowTab) -> Bool {
        guard let index = tabs.firstIndex(where: { $0 === tab }) else { return false }
        guard tabs.count > 1 else {
            guard let window, windowShouldClose(window) else { return false }
            window.close()
            return true
        }
        guard mayClose(tab) else { return false }
        let heir = index + 1 < tabs.count ? tabs[index + 1] : tabs[index - 1]
        for pane in grid.arrangement.panes where (grid.view(for: pane) as? EditorView)?.document.id == tab.id {
            show(heir, in: pane)
        }
        for pane in Array(paneViews.keys) {
            if let view = paneViews[pane]?.removeValue(forKey: tab.id) {
                view.onChange = nil
                view.onFocus = nil
            }
        }
        // Closing the document closes every view of it.
        try? tab.document.close()
        tabs.remove(at: index)
        refresh()
        onStateChange?()
        return true
    }

    /// Whether `tab` may close: yes if it has nothing unsaved, and
    /// otherwise what the person says.
    private func mayClose(_ tab: WindowTab) -> Bool {
        guard let info = try? tab.document.info(), info.dirty else { return true }
        switch askToSave(info) {
        case .save: return save(tab)
        case .discard: return true
        case .cancel: return false
        }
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
        guard let added = grid.split(pane, toward: direction, adding: new) else {
            // The window is as split as it gets.
            try? document.closeView()
            NSSound.beep()
            return nil
        }
        paneViews[added] = [document.id: new]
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

    /// Closes the pane with the keyboard; its documents stay open as
    /// tabs. With only one pane, closes the tab it shows, and the last
    /// tab goes with the window.
    @objc public func closePane(_: Any?) {
        guard editors.count > 1, let pane = grid.pane(of: editor) else {
            close(currentTab)
            return
        }
        guard let heir = grid.close(pane), let next = grid.view(for: heir) as? EditorView else { return }
        for view in (paneViews.removeValue(forKey: pane) ?? [:]).values {
            discard(view)
        }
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
    /// switch for the window.
    public var wrapsLines = false {
        didSet {
            guard wrapsLines != oldValue else { return }
            for views in paneViews.values {
                for view in views.values { view.wrapsLines = wrapsLines }
            }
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
        case #selector(selectNextTab(_:)), #selector(selectPreviousTab(_:)):
            return tabs.count > 1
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
        reloadTabBar()
        onTabsChange?()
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
        for pane in editors where pane.document.id == editorDocument.id {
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

    /// The tabs a saved session can bring back, in their order, each
    /// as the session names it: a file by its path, a document that was
    /// never saved by the name of its draft. One with no file and no
    /// text is not among them: there is nothing to bring back of it.
    private func savableTabs() -> [(tab: WindowTab, saved: Session.Tab)] {
        tabs.compactMap { tab in
            // Asked fresh: a tab that is not showing may have been
            // saved or typed in through another pane since it was.
            tab.info = (try? tab.document.info()) ?? tab.info
            if let path = tab.path { return (tab, Session.Tab(path: path)) }
            return tab.isUntitledWithText ? (tab, Session.Tab(draft: tab.draftName)) : nil
        }
    }

    /// The text of every tab that was never saved, to keep as its
    /// draft: the draft's name, the text, and the revision it is at.
    public func drafts() -> [(name: String, text: String, revision: UInt64)] {
        savableTabs().compactMap { entry in
            guard entry.saved.draft != nil, let draft = entry.tab.draft() else { return nil }
            return (entry.tab.draftName, draft.text, draft.revision)
        }
    }

    /// This window as a saved session records it: its documents, each
    /// by its file's path or, if it was never saved, by the name of its
    /// draft; which of them each pane shows; and where the window is.
    /// Nil for a transient window, and for one with nothing but an
    /// untitled document with nothing in it.
    public func sessionWindow() -> Session.Window? {
        guard !isTransient, let window else { return nil }
        let savable = savableTabs()
        // The document showing stands for the window; if there is
        // nothing to bring back of that one, the first tab that has.
        guard let own = savable.first(where: { $0.tab === currentTab }) ?? savable.first else { return nil }
        let showsOwn = own.tab === currentTab
        let several = savable.count > 1
        let frame = window.frame
        let panes = editors
        var split: Session.Split?
        if panes.count > 1, let focus = panes.firstIndex(where: { $0 === editor }) {
            split = Session.Split(
                layout: grid.arrangement,
                panes: panes.map { pane in
                    Session.Pane(
                        caret: pane.caret, scroll: Self.point(pane.scrollOffset),
                        tab: several ? savable.firstIndex { $0.tab.id == pane.document.id } : nil
                    )
                },
                focus: focus
            )
        }
        let place = Session.Frame(x: frame.minX, y: frame.minY, width: frame.width, height: frame.height)
        let caret = showsOwn ? editor.caret : TextPosition(line: 0, column: 0)
        let scroll = showsOwn ? Self.point(editor.scrollOffset) : Session.Point(x: 0, y: 0)
        var saved = if let path = own.saved.path {
            Session.Window(path: path, frame: place, caret: caret, scroll: scroll, split: split, wrap: wrapsLines)
        } else {
            Session.Window(
                draft: own.tab.draftName, frame: place, caret: caret, scroll: scroll, split: split, wrap: wrapsLines
            )
        }
        if several { saved.tabs = savable.map(\.saved) }
        return saved
    }

    /// Puts the window, its tabs, its panes, and each pane's caret and
    /// scroll position back where a saved session had them, as far as
    /// that still makes sense. The window is on the document the saved
    /// one names as its own; `open` opens each of its other tabs, and
    /// answers nil for one that cannot be opened, which is left out.
    public func restore(_ saved: Session.Window, opening open: (Session.Tab) -> EditorDocument? = { _ in nil }) {
        let frame = NSRect(x: saved.frame.x, y: saved.frame.y, width: saved.frame.width, height: saved.frame.height)
        // Only onto a screen that is still there.
        if saved.frame.isUsable, NSScreen.screens.contains(where: { $0.visibleFrame.intersects(frame) }) {
            window?.setFrame(frame, display: false)
        }
        // Before the panes are placed: where a pane is scrolled to is
        // read by how its lines are shown.
        wrapsLines = saved.wrap

        // The tabs, in the order they were in. Which saved tab each is.
        var restored: [Int: WindowTab] = [:]
        if !saved.tabs.isEmpty {
            let own = currentTab
            let ownPlace = saved.tabs.firstIndex { $0.path == saved.path && $0.draft == saved.draft }
            var ordered: [WindowTab] = []
            for (index, entry) in saved.tabs.enumerated() {
                if index == ownPlace {
                    restored[index] = own
                    ordered.append(own)
                    continue
                }
                guard let document = open(entry),
                      !ordered.contains(where: { $0.id == document.id }), document.id != own.id
                else { continue }
                let tab = WindowTab(document: document)
                if let draft = entry.draft { tab.draftName = draft }
                restored[index] = tab
                ordered.append(tab)
            }
            if !ordered.contains(where: { $0 === own }) { ordered.insert(own, at: 0) }
            tabs = ordered
        }

        if let split = saved.split, restore(split, tabs: restored) { return }
        place(editor, caret: saved.caret, scroll: saved.scroll)
        refresh()
    }

    private func place(_ pane: EditorView, caret: TextPosition, scroll: Session.Point) {
        _ = try? pane.document.setCursor(caret)
        pane.documentDidChangeElsewhere()
        pane.scrollOffset = CGPoint(x: scroll.x, y: scroll.y)
    }

    /// Splits a window that is still one pane the way `split` says,
    /// with each pane on the tab it showed: `tabs` has the tab for each
    /// number a saved pane can name. False, with the window left as one
    /// pane, if that cannot be done.
    private func restore(_ split: Session.Split, tabs restored: [Int: WindowTab] = [:]) -> Bool {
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
        paneViews = [:]
        for pane in panes {
            if let place = grid.pane(of: pane) { paneViews[place] = [pane.document.id: pane] }
        }
        updateFading()
        // Each pane on its own tab. A pane whose tab did not come back
        // stays on the window's own document.
        for (pane, saved) in zip(panes, split.panes) {
            guard let tab = saved.tab.flatMap({ restored[$0] }), let place = grid.pane(of: pane) else { continue }
            show(tab, in: place)
        }
        // Sizes first: a scroll position only means something in a pane
        // that has its size.
        window?.layoutIfNeeded()
        let shown = editors
        for (pane, saved) in zip(shown, split.panes) {
            place(pane, caret: saved.caret, scroll: saved.scroll)
        }
        if shown.indices.contains(split.focus) { editor = shown[split.focus] }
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

    /// Saves the shown document to its file, asking where if it has
    /// none. Returns whether it was saved.
    @discardableResult
    public func save() -> Bool {
        save(currentTab)
    }

    /// Saves `tab`'s document to its file, asking where if it has none.
    @discardableResult
    func save(_ tab: WindowTab) -> Bool {
        guard let info = try? tab.document.info() else { return false }
        return info.path == nil ? saveAs(tab) : write(tab, to: nil)
    }

    /// Asks for a file and saves the shown document there. Returns
    /// whether it was saved.
    @discardableResult
    public func saveAs() -> Bool {
        saveAs(currentTab)
    }

    private func saveAs(_ tab: WindowTab) -> Bool {
        let panel = NSSavePanel()
        panel.canCreateDirectories = true
        if let info = try? tab.document.info() {
            panel.nameFieldStringValue = info.name
            if let path = info.path {
                panel.directoryURL = URL(fileURLWithPath: path).deletingLastPathComponent()
            }
        }
        guard panel.runModal() == .OK, let url = panel.url else { return false }
        return write(tab, to: url.path)
    }

    /// Writes the shown document to `path`, or to its own file when
    /// nil, and says so if it cannot.
    @discardableResult
    public func write(to path: String?) -> Bool {
        write(currentTab, to: path)
    }

    private func write(_ tab: WindowTab, to path: String?) -> Bool {
        do {
            try tab.document.save(to: path)
            tab.askedAboutDiskChange = false
            tab.info = try? tab.document.info()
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
            currentTab.askedAboutDiskChange = false
            for pane in editors where pane !== editor && pane.document.id == editorDocument.id {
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

    /// Asks about each document with unsaved changes, in the order of
    /// the tabs. Any Cancel keeps the window open.
    public func windowShouldClose(_: NSWindow) -> Bool {
        mayCloseEveryTab(keepingDrafts: false)
    }

    /// Whether every tab may close. With `keepingDrafts`, a document
    /// that was never saved is not asked about: its text is being kept
    /// as a draft, and comes back with the session.
    public func mayCloseEveryTab(keepingDrafts: Bool) -> Bool {
        for tab in tabs {
            tab.info = (try? tab.document.info()) ?? tab.info
            if keepingDrafts, tab.isUntitledWithText { continue }
            guard mayClose(tab) else { return false }
        }
        return true
    }

    public func windowWillClose(_: Notification) {
        // Closing a document closes every pane's view of it.
        for tab in tabs {
            try? tab.document.close()
        }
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
        guard !currentTab.askedAboutDiskChange else { return }
        currentTab.askedAboutDiskChange = true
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
