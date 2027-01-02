import AppKit
import DriftCore

/// A folder's tree, drawn: a row for each entry in view, each with a
/// picture of what it is (`FileIconImages`), folders with a
/// mark that says whether they are open, what git ignores drawn
/// fainter, and a dot at the end of each row git says has changed. Clicking a folder opens or closes it; clicking a file
/// opens the file. With the keyboard, the arrows move through it and
/// Return opens.
///
/// Several rows can be selected: a Cmd-click adds a row or takes it
/// out, and a Shift-click, or Shift and an arrow, selects from where
/// the selection started to there.
///
/// It also asks for things to be done to the files: a right click
/// brings up New File, New Folder, Rename, Duplicate, Move to Trash,
/// and Reveal in Finder; F2 renames the selected row and Cmd+Delete
/// moves what is selected to the Trash; a name is typed in a field
/// over its row; and a row can be dragged onto a folder, with the
/// other selected rows if it is one of several, as a file can from
/// Finder. The view does none of it
/// itself: it says what was asked for (`onNewFile` and the rest), and
/// the window does it (EditorWindowController+TreeFiles.swift).
///
/// It is as tall as its rows, and is meant to sit in a scroll view.
@MainActor
public final class FileTreeView: NSView, NSTextFieldDelegate, NSDraggingSource {
    /// Where a key takes the selection.
    public enum Move: Sendable {
        case up
        case down
        /// Opens a folder, or goes into one that is open.
        case right
        /// Closes a folder, or goes out to the folder an entry is in.
        case left
    }

    static let rowHeight: CGFloat = 22
    /// How far each level is set in.
    private static let indent: CGFloat = 14
    /// Space above the first row.
    private static let top: CGFloat = 6
    /// How big a row's picture is, and the space between it and the
    /// name.
    private static let iconSide: CGFloat = 16
    private static let iconGap: CGFloat = 5

    /// The pictures shown beside the names (docs/icons.md): the app's
    /// own unless told otherwise. With none a row is its name alone.
    public var icons: FileIconImages? = FileIconImages.standard {
        didSet { needsDisplay = true }
    }

    /// The rows, what is open, and what is selected.
    public var tree = FileTree { _ in [] } {
        didSet {
            fit()
            if tree.expandedPaths != oldValue.expandedPaths { onExpandedChange?() }
            if !accessibleRows.isEmpty {
                NSAccessibility.post(element: self, notification: .layoutChanged)
                if tree.selection != oldValue.selection {
                    NSAccessibility.post(element: self, notification: .selectedRowsChanged)
                }
            }
        }
    }

    public var theme: EditorTheme {
        // Its rows are as tall as the look's size makes them.
        didSet { fit() }
    }

    /// Called with a file that was clicked, or chosen with Return.
    public var onOpen: ((Workspace.Entry) -> Void)?
    /// Called when a folder in the tree is opened or closed.
    public var onExpandedChange: (() -> Void)?

    /// The folder the tree is of, by its whole path: what a dragged
    /// row's file is named with.
    public var root: String?
    /// The whole path of a row's file, by its path in the tree, where
    /// that is not simply the root's and the row's: in a tree of
    /// several folders.
    public var wholePath: ((String) -> String?)?
    /// Whether the rows at the top are folders of the window, one each:
    /// in a window with several. Their menus offer Remove Folder from
    /// Window, and not what would change the folder itself on disk.
    public var rootRows = false {
        didSet { if rootRows != oldValue { needsDisplay = true } }
    }
    /// What is shown in grey after a top row's name, by its path: the
    /// name of the folder it is in, when two have the same name.
    public var rootDetails: [String: String] = [:] {
        didSet { if rootDetails != oldValue { needsDisplay = true } }
    }
    /// Called with a top row's path when Remove Folder from Window is
    /// chosen from its menu.
    public var onRemoveRoot: ((String) -> Void)?
    /// Called to make a file, or a folder, in the folder at a path
    /// from the root.
    public var onNewFile: ((_ folder: String) -> Void)?
    public var onNewFolder: ((_ folder: String) -> Void)?
    /// Called with an entry and the name typed for it. `isNew` when
    /// the entry was only just made and this is its first name.
    public var onRename: ((_ entry: Workspace.Entry, _ name: String, _ isNew: Bool) -> Void)?
    /// Called with an entry to move to the Trash. Asking first is the
    /// listener's to do.
    public var onTrash: ((Workspace.Entry) -> Void)?
    /// Called with several entries to move to the Trash together, when
    /// more than one row is selected. One question for them all is
    /// the listener's to ask.
    public var onTrashSeveral: (([Workspace.Entry]) -> Void)?
    /// Called with the entries to copy, each beside itself.
    public var onDuplicate: (([Workspace.Entry]) -> Void)?
    /// Called with the entries to show in Finder.
    public var onReveal: (([Workspace.Entry]) -> Void)?
    /// Called with the whole paths of what was dropped, and the folder
    /// it was dropped in, a path from the root.
    public var onDrop: ((_ paths: [String], _ folder: String) -> Void)?

    /// Which rows have changed, as git sees it.
    public var marks = TreeMarks() {
        didSet { needsDisplay = true }
    }

    /// How row number `index` has changed, if it has.
    func mark(ofRow index: Int) -> TreeMark? {
        guard tree.rows.indices.contains(index) else { return nil }
        let entry = tree.rows[index].entry
        return marks.mark(of: entry.path, folder: entry.kind == .folder)
    }

    /// What row number `index` is marked in, if it has changed: the
    /// look's colour for a new line, a changed one, or lines gone.
    func markColor(ofRow index: Int) -> NSColor? {
        guard let mark = mark(ofRow: index), theme.changeMarks.indices.contains(mark.changeMark) else { return nil }
        return theme.changeMarks[mark.changeMark]
    }

    public init(theme: EditorTheme) {
        self.theme = theme
        super.init(frame: .zero)
        registerForDraggedTypes([.fileURL])
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override public var isFlipped: Bool { true }
    override public var acceptsFirstResponder: Bool { true }

    /// Makes the view as tall as its rows, and at least as tall as the
    /// scroll view it is in.
    private func fit() {
        let rows = CGFloat(tree.rows.count) * rowHeight + 2 * top
        let height = max(rows, enclosingScrollView?.contentSize.height ?? 0)
        if frame.height != height { setFrameSize(NSSize(width: frame.width, height: height)) }
        needsDisplay = true
    }

    override public func viewDidMoveToSuperview() {
        super.viewDidMoveToSuperview()
        fit()
    }

    override public func resize(withOldSuperviewSize oldSize: NSSize) {
        super.resize(withOldSuperviewSize: oldSize)
        fit()
    }

    // MARK: Where things are

    /// What an entry's name is drawn in.
    var nameFont: NSFont {
        theme.mono(12)
    }

    /// How tall a row is, and the space above the first, at the look's
    /// size.
    private var rowHeight: CGFloat { theme.scaled(Self.rowHeight) }
    private var top: CGFloat { theme.scaled(Self.top) }

    /// Where row number `index` is, in this view.
    func rowFrame(_ index: Int) -> CGRect {
        CGRect(x: 0, y: top + CGFloat(index) * rowHeight, width: bounds.width, height: rowHeight)
    }

    private func row(at point: CGPoint) -> Int? {
        let index = Int(((point.y - top) / rowHeight).rounded(.down))
        return point.y >= top && tree.rows.indices.contains(index) ? index : nil
    }

    private var accessibleRows: [String: AccessibleItem] = [:]

    public override func isAccessibilityElement() -> Bool { true }
    public override func accessibilityRole() -> NSAccessibility.Role? { .outline }
    public override func accessibilityLabel() -> String? { "Files" }
    public override func accessibilityRows() -> [Any]? { accessibilityChildren() }
    public override func accessibilitySelectedRows() -> [Any]? {
        let rows = accessibilityChildren() ?? []
        return tree.selectedRows.compactMap { rows.indices.contains($0) ? rows[$0] : nil }
    }

    public override func accessibilityChildren() -> [Any]? {
        var current: [String: AccessibleItem] = [:]
        let selected = Set(tree.selectedRows)
        let children = tree.rows.enumerated().map { index, row in
            let path = row.entry.path
            let item = accessibleRows[path] ?? AccessibleItem()
            current[path] = item
            item.configure(in: self, frame: rowFrame(index), label: row.entry.name,
                           role: .row, selected: selected.contains(index))
            item.setAccessibilityIndex(index)
            item.setAccessibilityDisclosureLevel(row.depth)
            if row.entry.kind == .folder {
                item.setAccessibilityExpanded(row.isExpanded)
                item.setAccessibilityDisclosed(row.isExpanded)
            }
            item.press = { [weak self] in
                guard let self, let index = self.row(of: path) else { return false }
                self.tree.select(index)
                self.scrollToVisible(self.rowFrame(index))
                self.activateSelection()
                return true
            }
            return item
        }
        accessibleRows = current
        return children
    }

    // MARK: Acting

    /// What a click at `point` does.
    func click(at point: CGPoint) {
        guard let index = row(at: point) else { return }
        tree.select(index)
        activateSelection()
    }

    /// Opens the selected file, or opens or closes the selected folder.
    func activateSelection() {
        guard let index = tree.selection else { return }
        let entry = tree.rows[index].entry
        if entry.kind == .folder {
            tree.toggle(index)
        } else {
            onOpen?(entry)
        }
    }

    /// Moves the selection as a key would.
    func move(_ move: Move) {
        switch move {
        case .up:
            tree.moveSelection(by: -1)
        case .down:
            tree.moveSelection(by: 1)
        case .right:
            guard let index = tree.selection, tree.rows[index].entry.kind == .folder else { break }
            if tree.rows[index].isExpanded {
                // Into it, if it has anything in it.
                if tree.rows.indices.contains(index + 1), tree.rows[index + 1].depth > tree.rows[index].depth {
                    tree.select(index + 1)
                }
            } else {
                tree.toggle(index)
            }
        case .left:
            guard let index = tree.selection else { break }
            let row = tree.rows[index]
            if row.entry.kind == .folder, row.isExpanded {
                tree.toggle(index)
            } else if let above = tree.rows[..<index].lastIndex(where: { $0.depth < row.depth }) {
                tree.select(above)
            }
        }
        if let index = tree.selection { scrollToVisible(rowFrame(index)) }
    }

    /// Extends the selection a row up or down, as Shift and an arrow
    /// do.
    func extendSelection(by delta: Int) {
        tree.extendSelection(by: delta)
        if let index = tree.selection { scrollToVisible(rowFrame(index)) }
    }

    /// Where the mouse went down, on which row, until it comes up or
    /// is dragged away: a press that becomes a drag carries the row's
    /// file, and one that does not is a click.
    private var pressed: (point: CGPoint, row: Int)?
    /// How far the mouse moves before a press is a drag.
    private static let dragDistance: CGFloat = 4

    override public func mouseDown(with event: NSEvent) {
        cancelRename()
        window?.makeFirstResponder(self)
        let point = convert(event.locationInWindow, from: nil)
        guard let index = row(at: point) else { return }
        // With Cmd or Shift a click only changes what is selected: it
        // opens nothing, and is not the start of a drag.
        if event.modifierFlags.contains(.command) {
            tree.toggleSelected(index)
            return
        }
        if event.modifierFlags.contains(.shift) {
            tree.extendSelection(to: index)
            return
        }
        // A press on one of several selected rows keeps them, to be
        // dragged together; let go without a drag, it is a click.
        if !isOneOfSeveral(index) { tree.select(index) }
        needsDisplay = true
        pressed = (point, index)
    }

    /// Whether row `index` is selected along with others.
    private func isOneOfSeveral(_ index: Int) -> Bool {
        let selected = tree.selectedRows
        return selected.count > 1 && selected.contains(index)
    }

    /// What Move to Trash, Duplicate, and a drag act on: the selected
    /// entries, top to bottom, less those in a folder that is selected
    /// too, which go where their folder goes.
    var actedOn: [Workspace.Entry] {
        let entries = tree.selectedEntries
        let outer = Set(TreeFiles.outermost(entries.map(\.path)))
        return entries.filter { outer.contains($0.path) }
    }

    /// Asks for what is selected to go to the Trash: one entry, or
    /// several together.
    private func trashSelection() {
        let entries = actedOn
        if entries.count == 1 {
            onTrash?(entries[0])
        } else if !entries.isEmpty {
            onTrashSeveral?(entries)
        }
    }

    override public func mouseDragged(with event: NSEvent) {
        guard let pressed else { return }
        let point = convert(event.locationInWindow, from: nil)
        guard hypot(point.x - pressed.point.x, point.y - pressed.point.y) >= Self.dragDistance else { return }
        self.pressed = nil
        beginDrag(pressed.row, event)
    }

    override public func mouseUp(with _: NSEvent) {
        guard let pressed else { return }
        self.pressed = nil
        tree.select(pressed.row)
        activateSelection()
    }

    override public func acceptsFirstMouse(for _: NSEvent?) -> Bool { true }

    override public func keyDown(with event: NSEvent) {
        let extending = event.modifierFlags.contains(.shift)
        switch event.specialKey {
        case .upArrow where extending: extendSelection(by: -1)
        case .downArrow where extending: extendSelection(by: 1)
        case .upArrow: move(.up)
        case .downArrow: move(.down)
        case .rightArrow: move(.right)
        case .leftArrow: move(.left)
        case .carriageReturn, .enter: activateSelection()
        default: super.keyDown(with: event)
        }
    }

    /// F2 renames the selected row and Cmd+Delete moves what is
    /// selected to the Trash, while the keyboard is in the tree. They are taken here,
    /// ahead of the menus, because in the text F2 is Rename Symbol's;
    /// anywhere else they are not the tree's.
    override public func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard event.type == .keyDown, window?.firstResponder === self, let index = tree.selection else {
            return super.performKeyEquivalent(with: event)
        }
        let modifiers = event.modifierFlags.intersection([.command, .control, .option, .shift])
        if event.specialKey == .f2, modifiers.isEmpty {
            beginRename(row: index)
            return true
        }
        if event.specialKey == .delete, modifiers == .command {
            trashSelection()
            return true
        }
        return super.performKeyEquivalent(with: event)
    }

    // MARK: The menu

    override public func menu(for event: NSEvent) -> NSMenu? {
        window?.makeFirstResponder(self)
        return actions(at: convert(event.locationInWindow, from: nil))
    }

    var addActions: ((NSMenu) -> Void)?

    func actions(at point: CGPoint) -> NSMenu {
        let menu = contextMenu(at: point)
        if row(at: point) != nil { addActions?(menu) }
        return menu
    }

    /// What a right click at `point` offers: on a row, which it
    /// selects, a new file or folder there and what can be done to the
    /// row; below the rows, a new file or folder in the folder itself.
    /// On one of several selected rows they stay selected, and what is
    /// offered is for all of them: no Rename, which is for one.
    func contextMenu(at point: CGPoint) -> NSMenu {
        cancelRename()
        let index = row(at: point)
        let several = index.map(isOneOfSeveral) ?? false
        if let index, !several {
            tree.select(index)
            needsDisplay = true
        }
        let menu = NSMenu()
        menu.autoenablesItems = false
        let folder = tree.folder(forRow: index)
        func add(_ title: String, _ action: Selector, _ about: Any) {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
            item.target = self
            item.representedObject = about
            menu.addItem(item)
        }
        add("New File", #selector(newFileChosen(_:)), folder)
        add("New Folder", #selector(newFolderChosen(_:)), folder)
        if let index, !several, rootRows, tree.rows[index].depth == 0 {
            // A folder of the window: it is taken out of the window,
            // not renamed, copied, or thrown away from here.
            menu.addItem(.separator())
            add("Reveal in Finder", #selector(revealChosen(_:)), [tree.rows[index].entry.path])
            menu.addItem(.separator())
            add("Remove Folder from Window", #selector(removeRootChosen(_:)), tree.rows[index].entry.path)
        } else if let index {
            menu.addItem(.separator())
            if !several { add("Rename...", #selector(renameChosen(_:)), tree.rows[index].entry.path) }
            add("Duplicate", #selector(duplicateChosen(_:)), actedOn.map(\.path))
            add("Move to Trash", #selector(trashChosen(_:)), actedOn.map(\.path))
            menu.addItem(.separator())
            add("Reveal in Finder", #selector(revealChosen(_:)), tree.selectedEntries.map(\.path))
        }
        return menu
    }

    /// The entries a menu item was made for, those still in view.
    private func entries(of item: NSMenuItem) -> [Workspace.Entry] {
        let paths = Set(item.representedObject as? [String] ?? [])
        return tree.rows.map(\.entry).filter { paths.contains($0.path) }
    }

    @objc private func duplicateChosen(_ item: NSMenuItem) {
        let entries = entries(of: item)
        if !entries.isEmpty { onDuplicate?(entries) }
    }

    @objc private func revealChosen(_ item: NSMenuItem) {
        let entries = entries(of: item)
        if !entries.isEmpty { onReveal?(entries) }
    }

    @objc private func removeRootChosen(_ item: NSMenuItem) {
        if let path = item.representedObject as? String { onRemoveRoot?(path) }
    }

    @objc private func newFileChosen(_ item: NSMenuItem) {
        if let folder = item.representedObject as? String { onNewFile?(folder) }
    }

    @objc private func newFolderChosen(_ item: NSMenuItem) {
        if let folder = item.representedObject as? String { onNewFolder?(folder) }
    }

    /// The row of the entry at `path`, if it is in view.
    private func row(of path: String) -> Int? {
        tree.rows.firstIndex { $0.entry.path == path }
    }

    @objc private func renameChosen(_ item: NSMenuItem) {
        if let path = item.representedObject as? String, let index = row(of: path) { beginRename(row: index) }
    }

    @objc private func trashChosen(_ item: NSMenuItem) {
        let entries = entries(of: item)
        if entries.count == 1 {
            onTrash?(entries[0])
        } else if !entries.isEmpty {
            onTrashSeveral?(entries)
        }
    }

    // MARK: Naming

    /// The field a name is being typed in, over its row. Nil when
    /// nothing is being named.
    public private(set) var nameField: NSTextField?
    /// What is being named, and whether it was only just made.
    private var naming: (entry: Workspace.Entry, isNew: Bool)?

    /// How far in the name of a row at `depth` starts.
    func nameStart(depth: Int) -> CGFloat {
        (12 + CGFloat(depth) * Self.indent + 14 + (icons == nil ? 0 : Self.iconSide + Self.iconGap)) * theme.scale
    }

    /// Where row number `index`'s picture is, in this view: after the
    /// place of a folder's arrow and before the name. Nil with no
    /// pictures.
    func iconFrame(ofRow index: Int) -> CGRect? {
        guard icons != nil, tree.rows.indices.contains(index) else { return nil }
        let frame = rowFrame(index)
        let side = Self.iconSide * theme.scale
        let x = (12 + CGFloat(tree.rows[index].depth) * Self.indent + 14) * theme.scale
        return CGRect(x: x.rounded(), y: (frame.midY - side / 2).rounded(), width: side, height: side)
    }

    /// Whether the tree is on a light background: some pictures have a
    /// form drawn for one.
    private var isLight: Bool {
        guard let color = theme.background.usingColorSpace(.sRGB) else { return false }
        return 0.2126 * color.redComponent + 0.7152 * color.greenComponent + 0.0722 * color.blueComponent > 0.5
    }

    /// Which picture row number `index` has, by its name: its entry's
    /// (`FileIcons`), a folder's as it is open or not, in the form
    /// for this background.
    func picture(ofRow index: Int) -> String? {
        guard let icons, tree.rows.indices.contains(index) else { return nil }
        let row = tree.rows[index]
        return icons.icons.picture(of: icons.icons.icon(for: row.entry, open: row.isExpanded), light: isLight)
    }

    /// The part of `name` that is selected when it is first shown to
    /// be changed: all of it but its extension, as in Finder, so that
    /// typing replaces the name and keeps what kind of file it is.
    func selectedNameRange(of name: String) -> NSRange {
        let whole = name as NSString
        let stem = whole.deletingPathExtension as NSString
        return NSRange(location: 0, length: stem.length == 0 ? whole.length : stem.length)
    }

    /// Puts a field over row `index` to type its name in. Return
    /// gives the name (`onRename`); Escape, or the keyboard going
    /// anywhere else, puts the field away and changes nothing.
    public func beginRename(row index: Int, isNew: Bool = false) {
        cancelRename()
        guard tree.rows.indices.contains(index) else { return }
        let row = tree.rows[index]
        tree.select(index)
        let frame = rowFrame(index)
        scrollToVisible(frame)
        let start = nameStart(depth: row.depth) - 4 * theme.scale
        let field = NSTextField(string: row.entry.name)
        field.font = nameFont
        field.isBordered = false
        field.focusRingType = .none
        field.drawsBackground = true
        field.backgroundColor = theme.background.withAlphaComponent(1)
        field.textColor = theme.text
        field.cell?.isScrollable = true
        field.cell?.wraps = false
        field.delegate = self
        let height = min(frame.height - 2, field.intrinsicContentSize.height)
        field.frame = CGRect(
            x: start, y: frame.midY - height / 2, width: max(40, frame.maxX - start - 8 * theme.scale), height: height
        )
        addSubview(field)
        nameField = field
        naming = (row.entry, isNew)
        window?.makeFirstResponder(field)
        field.currentEditor()?.selectedRange = selectedNameRange(of: row.entry.name)
        needsDisplay = true
    }

    /// Takes the field away, and answers with what was being named.
    private func endNaming() -> (entry: Workspace.Entry, isNew: Bool, typed: String)? {
        guard let field = nameField, let naming else { return nil }
        let typed = field.stringValue
        let hadKeyboard = (window?.firstResponder as? NSView)?.isDescendant(of: field) == true
            || window?.firstResponder === field
        nameField = nil
        self.naming = nil
        field.delegate = nil
        field.removeFromSuperview()
        if hadKeyboard { window?.makeFirstResponder(self) }
        needsDisplay = true
        return (naming.entry, naming.isNew, typed)
    }

    /// Gives what is being named the name in the field.
    public func commitRename() {
        guard let done = endNaming() else { return }
        onRename?(done.entry, done.typed, done.isNew)
    }

    /// Puts the field away, leaving the name as it was.
    public func cancelRename() {
        _ = endNaming()
    }

    public func control(_: NSControl, textView _: NSTextView, doCommandBy selector: Selector) -> Bool {
        switch selector {
        case #selector(NSResponder.insertNewline(_:)):
            commitRename()
            return true
        case #selector(NSResponder.cancelOperation(_:)):
            cancelRename()
            return true
        default:
            return false
        }
    }

    public func controlTextDidEndEditing(_: Notification) {
        // The keyboard went somewhere else: the name stays as it was.
        cancelRename()
    }

    // MARK: Dragging a row

    /// Starts carrying row `index`'s file with the mouse, and with it
    /// the other selected rows' if it is one of several. A test puts
    /// something else here: a drag is the system's to run.
    lazy var beginDrag: (_ row: Int, _ event: NSEvent) -> Void = { [unowned self] index, event in
        let dragged = draggedRows(from: index).compactMap { row -> NSDraggingItem? in
            guard let item = pasteboardItem(forRow: row) else { return nil }
            let dragged = NSDraggingItem(pasteboardWriter: item)
            let frame = rowFrame(row)
            let name = NSAttributedString(string: tree.rows[row].entry.name, attributes: [
                .font: nameFont, .foregroundColor: theme.text,
            ])
            let size = name.size()
            let image = NSImage(size: NSSize(width: size.width + 12, height: frame.height), flipped: false) { rect in
                name.draw(at: CGPoint(x: 6, y: (rect.height - size.height) / 2))
                return true
            }
            let start = nameStart(depth: tree.rows[row].depth) - 6
            dragged.setDraggingFrame(CGRect(x: start, y: frame.minY, width: image.size.width, height: frame.height), contents: image)
            return dragged
        }
        guard !dragged.isEmpty else { return }
        beginDraggingSession(with: dragged, event: event, source: self)
    }

    /// The rows a drag that starts on row `index` carries: the row, or
    /// if it is one of several selected, all of those, less what is in
    /// a folder that is carried too.
    private func draggedRows(from index: Int) -> [Int] {
        guard tree.rows.indices.contains(index) else { return [] }
        guard isOneOfSeveral(index) else { return [index] }
        let carried = Set(actedOn.map(\.path))
        return tree.selectedRows.filter { carried.contains(tree.rows[$0].entry.path) }
    }

    /// What a drag that starts on row `index` carries: a file for each
    /// row of `draggedRows`.
    func pasteboardItems(forDragOf index: Int) -> [NSPasteboardItem] {
        draggedRows(from: index).compactMap(pasteboardItem(forRow:))
    }

    /// What is carried for row `index`: its file, by its address. Nil
    /// if there is no such row, or the tree does not know its folder.
    func pasteboardItem(forRow index: Int) -> NSPasteboardItem? {
        guard tree.rows.indices.contains(index) else { return nil }
        let path = tree.rows[index].entry.path
        guard let whole = wholePath.map({ $0(path) }) ?? root.map({ $0 + "/" + path }) else { return nil }
        let item = NSPasteboardItem()
        item.setString(URL(fileURLWithPath: whole).absoluteString, forType: .fileURL)
        return item
    }

    /// What may be done with a dragged row: moved or copied within
    /// drift, and only copied anywhere else, so that a file never
    /// leaves its folder by being dropped on something.
    func dragOperations(for context: NSDraggingContext) -> NSDragOperation {
        context == .withinApplication ? [.move, .copy] : .copy
    }

    public func draggingSession(_: NSDraggingSession, sourceOperationMaskFor context: NSDraggingContext) -> NSDragOperation {
        dragOperations(for: context)
    }

    // MARK: Taking a drop

    /// The folder a drop would go in, while something is being dragged
    /// over the tree: drawn picked out.
    private var dropTarget: String? {
        didSet { if dropTarget != oldValue { needsDisplay = true } }
    }

    /// The folder a drop at `point` goes in: the folder under it, the
    /// folder the file under it is in, or the root below the rows.
    func dropFolder(at point: CGPoint) -> String {
        tree.folder(forRow: row(at: point))
    }

    /// Takes the files at `paths`, whole paths, dropped at `point`.
    /// False if there was nothing to take.
    @discardableResult
    func drop(_ paths: [String], at point: CGPoint) -> Bool {
        guard !paths.isEmpty else { return false }
        onDrop?(paths, dropFolder(at: point))
        return true
    }

    private func paths(in sender: any NSDraggingInfo) -> [String] {
        let read = sender.draggingPasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true])
        return (read as? [URL] ?? []).map(\.path)
    }

    /// A row of this tree is moved; anything else is copied in.
    private func operation(for sender: any NSDraggingInfo) -> NSDragOperation {
        guard onDrop != nil, !paths(in: sender).isEmpty else { return [] }
        return (sender.draggingSource as? FileTreeView) === self ? .move : .copy
    }

    override public func draggingEntered(_ sender: any NSDraggingInfo) -> NSDragOperation {
        draggingUpdated(sender)
    }

    override public func draggingUpdated(_ sender: any NSDraggingInfo) -> NSDragOperation {
        let operation = operation(for: sender)
        dropTarget = operation.isEmpty ? nil : dropFolder(at: convert(sender.draggingLocation, from: nil))
        return operation
    }

    override public func draggingExited(_: (any NSDraggingInfo)?) {
        dropTarget = nil
    }

    override public func draggingEnded(_: any NSDraggingInfo) {
        dropTarget = nil
    }

    override public func performDragOperation(_ sender: any NSDraggingInfo) -> Bool {
        dropTarget = nil
        return drop(paths(in: sender), at: convert(sender.draggingLocation, from: nil))
    }

    // MARK: Drawing

    override public func draw(_ dirty: NSRect) {
        // The line between the tree and the panes.
        theme.divider.withAlphaComponent(0.6).setFill()
        NSRect(x: bounds.maxX - 1, y: dirty.minY, width: 1, height: dirty.height).fill()

        if let dropTarget {
            // Where a drop would go: the folder's row and what is
            // under it, or all of the tree for the folder itself.
            var area = bounds.insetBy(dx: 3 * theme.scale, dy: 2)
            if let first = tree.rows.firstIndex(where: { $0.entry.path == dropTarget }) {
                let depth = tree.rows[first].depth
                let last = tree.rows[(first + 1)...].firstIndex { $0.depth <= depth }.map { $0 - 1 } ?? tree.rows.count - 1
                area = rowFrame(first).union(rowFrame(last)).insetBy(dx: 3 * theme.scale, dy: 0)
            }
            let outline = NSBezierPath(roundedRect: area, xRadius: 5 * theme.scale, yRadius: 5 * theme.scale)
            theme.caret.withAlphaComponent(0.12).setFill()
            outline.fill()
            theme.caret.withAlphaComponent(0.7).setStroke()
            outline.lineWidth = 1
            outline.stroke()
        }

        let focused = window?.firstResponder === self || nameField != nil
        // Everything across a row is as much bigger as its height.
        let scale = theme.scale
        let selected = Set(tree.selectedRows)
        for (index, row) in tree.rows.enumerated() {
            let frame = rowFrame(index)
            guard frame.intersects(dirty) else { continue }
            if selected.contains(index) {
                let pill = NSBezierPath(roundedRect: frame.insetBy(dx: 5 * scale, dy: 1), xRadius: 5 * scale, yRadius: 5 * scale)
                theme.text.withAlphaComponent(focused ? 0.16 : 0.09).setFill()
                pill.fill()
            }
            let isFolder = row.entry.kind == .folder
            let color = (isFolder ? theme.text : theme.text.withAlphaComponent(0.86))
                .withAlphaComponent(row.entry.ignored ? 0.4 : (isFolder ? 1 : 0.86))
            let x = (12 + CGFloat(row.depth) * Self.indent) * scale
            if isFolder {
                // A small arrow: across for closed, down for open.
                let mark = NSBezierPath()
                let center = CGPoint(x: x + 4 * scale, y: frame.midY)
                if row.isExpanded {
                    mark.move(to: CGPoint(x: center.x - 3.5 * scale, y: center.y - 2 * scale))
                    mark.line(to: CGPoint(x: center.x, y: center.y + 2 * scale))
                    mark.line(to: CGPoint(x: center.x + 3.5 * scale, y: center.y - 2 * scale))
                } else {
                    mark.move(to: CGPoint(x: center.x - 2 * scale, y: center.y - 3.5 * scale))
                    mark.line(to: CGPoint(x: center.x + 2 * scale, y: center.y))
                    mark.line(to: CGPoint(x: center.x - 2 * scale, y: center.y + 3.5 * scale))
                }
                mark.lineWidth = 1.2 * scale
                mark.lineCapStyle = .round
                mark.lineJoinStyle = .round
                color.withAlphaComponent(0.7).setStroke()
                mark.stroke()
            }
            let style = NSMutableParagraphStyle()
            style.lineBreakMode = .byTruncatingMiddle
            let name = NSMutableAttributedString(string: row.entry.name, attributes: [
                .font: nameFont, .foregroundColor: color, .paragraphStyle: style,
            ])
            // A top row whose name another has too: its folder's, in grey.
            if rootRows, row.depth == 0, let detail = rootDetails[row.entry.path] {
                name.append(NSAttributedString(string: " - " + detail, attributes: [
                    .font: nameFont, .foregroundColor: theme.text.withAlphaComponent(0.45), .paragraphStyle: style,
                ]))
            }
            if let picture = picture(ofRow: index), let area = iconFrame(ofRow: index),
               let image = icons?.image(named: picture, side: area.width, scale: window?.backingScaleFactor ?? 2),
               let context = NSGraphicsContext.current?.cgContext {
                // The view counts down from its top and the picture
                // up from its foot: turned over in its own place.
                context.saveGState()
                context.setAlpha(row.entry.ignored ? 0.4 : 1)
                context.translateBy(x: area.minX, y: area.maxY)
                context.scaleBy(x: 1, y: -1)
                context.draw(image, in: CGRect(origin: .zero, size: area.size))
                context.restoreGState()
            }
            let height = name.size().height
            let start = nameStart(depth: row.depth)
            // A changed row has a dot at its end, and its name gives it
            // room.
            let markColor = markColor(ofRow: index)
            let dot = markColor == nil ? 0 : 12 * scale
            name.draw(in: CGRect(
                x: start, y: frame.midY - height / 2, width: max(0, frame.maxX - start - 10 * scale - dot), height: height
            ))
            if let markColor {
                let size = 6 * scale
                markColor.withAlphaComponent(row.entry.ignored ? 0.4 : 1).setFill()
                NSBezierPath(ovalIn: CGRect(x: frame.maxX - 14 * scale - size / 2, y: frame.midY - size / 2, width: size, height: size)).fill()
            }
        }
    }
}
