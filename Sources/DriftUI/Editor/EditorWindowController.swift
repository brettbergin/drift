import AppKit
import DriftCore

/// One editor window: glass, an editor, and a slim status line.
///
/// It owns the document's life on disk: save, save as, revert, the "save
/// changes?" question on close, and noticing when the file changed
/// underneath it. The File menu's standard actions reach it through the
/// responder chain.
@MainActor
public final class EditorWindowController: NSWindowController, NSWindowDelegate {
    public let editor: EditorView
    public var editorDocument: EditorDocument { editor.document }
    /// Called once, when the window has closed and the document with it.
    public var onClose: ((EditorWindowController) -> Void)?
    /// Called when anything a saved session records has changed: the
    /// caret, the file, or the window's place.
    public var onStateChange: (() -> Void)?
    private var lastInfo: DocumentInfo?

    /// The frosted glass behind everything, as in ghostgrid.
    public let glass = NSVisualEffectView()
    private let status = NSTextField(labelWithString: "")
    private var askedAboutDiskChange = false

    public init(document: EditorDocument, theme: EditorTheme = .standard, contentSize: NSSize = NSSize(width: 1100, height: 720)) {
        editor = EditorView(document: document, theme: theme)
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

        for view in [editor, status] {
            view.translatesAutoresizingMaskIntoConstraints = false
            glass.addSubview(view)
        }
        NSLayoutConstraint.activate([
            // Below the transparent title bar.
            editor.topAnchor.constraint(equalTo: glass.safeAreaLayoutGuide.topAnchor),
            editor.leadingAnchor.constraint(equalTo: glass.leadingAnchor),
            editor.trailingAnchor.constraint(equalTo: glass.trailingAnchor),
            editor.bottomAnchor.constraint(equalTo: status.topAnchor, constant: -4),
            status.leadingAnchor.constraint(equalTo: glass.leadingAnchor, constant: 12),
            status.trailingAnchor.constraint(equalTo: glass.trailingAnchor, constant: -12),
            status.bottomAnchor.constraint(equalTo: glass.bottomAnchor, constant: -6),
        ])

        super.init(window: window)
        window.delegate = self
        window.center()
        window.initialFirstResponder = editor
        editor.onChange = { [weak self] _ in self?.refresh() }
        status.textColor = theme.statusText
        refresh()
    }

    /// The look of the editor and the status line. Set it to restyle the
    /// window, for instance after the Ghostty config changed.
    public var theme: EditorTheme {
        get { editor.theme }
        set {
            editor.theme = newValue
            status.textColor = newValue.statusText
        }
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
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

    /// Puts the caret at the start of `line` (counted from 0) and brings
    /// it into view.
    public func goTo(line: UInt64) {
        _ = try? editorDocument.setCursor(TextPosition(line: line, column: 0))
        editor.documentDidChangeElsewhere()
    }

    // MARK: Sessions

    /// This window as a saved session records it. Nil for a document that
    /// has never been saved: there is nothing to reopen.
    public func sessionWindow() -> Session.Window? {
        guard let window, let path = lastInfo?.path else { return nil }
        let frame = window.frame
        return Session.Window(
            path: path,
            frame: Session.Frame(x: frame.minX, y: frame.minY, width: frame.width, height: frame.height),
            caret: editor.caret,
            scroll: Session.Point(x: editor.scrollOffset.x, y: editor.scrollOffset.y)
        )
    }

    /// Puts the window, the caret, and the scroll position back where a
    /// saved session had them, as far as that still makes sense.
    public func restore(_ saved: Session.Window) {
        let frame = NSRect(x: saved.frame.x, y: saved.frame.y, width: saved.frame.width, height: saved.frame.height)
        // Only onto a screen that is still there.
        if saved.frame.isUsable, NSScreen.screens.contains(where: { $0.visibleFrame.intersects(frame) }) {
            window?.setFrame(frame, display: false)
        }
        _ = try? editorDocument.setCursor(saved.caret)
        editor.documentDidChangeElsewhere()
        editor.scrollOffset = CGPoint(x: saved.scroll.x, y: saved.scroll.y)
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
