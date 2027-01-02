import AppKit
import DriftCore

/// File rows, their preview and staging actions share one index. Scrolling
/// and selection changes only visit visible rows, even for large checkouts.
@MainActor
public final class ChangesListView: NSView {
    typealias DisplayLine = ChangesOutline.Line
    static let rowHeight: CGFloat = 22
    private var compact: Bool { (enclosingScrollView?.bounds.height ?? 0) < theme.scaled(220) }
    private var height: CGFloat { theme.scaled(compact ? Self.rowHeight : 41) }
    private var top: CGFloat { theme.scaled(4) }
    public var changes = ChangesList(Git.Status(repository: false, root: "", head: Git.Head(), entries: [])) {
        didSet {
            if changes.rows != oldValue.rows || changes.repositories != oldValue.repositories || changes.several != oldValue.several {
                rebuild()
            }
            if changes.chosen != oldValue.chosen { onChoose?() }
            if changes.selection != oldValue.selection {
                reveal()
                if !items.isEmpty { NSAccessibility.post(element: self, notification: .selectedRowsChanged) }
            }
            needsDisplay = true
        }
    }

    private(set) var outline = ChangesOutline(ChangesList(Git.Status(repository: false, root: "", head: Git.Head(), entries: [])))
    var lines: [DisplayLine] { outline.lines }
    private var query = ""
    private var revision = 0
    private var tracking: NSTrackingArea?
    private var hover: Int? { didSet { if hover != oldValue { needsDisplay = true } } }
    private var items: [String: AccessibleItem] = [:]
    public var theme: EditorTheme { didSet { fit() } }
    var onOpen: ((ChangesList.Row) -> Void)?
    var onToggle: ((ChangesList.Row) -> Void)?
    var onGroup: (([ChangesList.Row]) -> Void)?
    var onDiscard: ((ChangesList.Row) -> Void)?
    var onPreview: ((ChangesList.Row?) -> Void)?
    var onShowChanges: ((ChangesList.Row) -> Void)?
    var onLeave: (() -> Void)?
    var onChoose: (() -> Void)?
    var onMessage: (() -> Void)?
    var busy = false { didSet { needsDisplay = true } }

    public init(theme: EditorTheme) {
        self.theme = theme
        super.init(frame: .zero)
        setAccessibilityLabel("Changed files")
    }

    @available(*, unavailable)
    public required init?(coder: NSCoder) { fatalError() }

    override public var isFlipped: Bool { true }
    override public var acceptsFirstResponder: Bool { true }

    private func rebuild() {
        revision += 1
        outline = ChangesOutline(changes, filter: query)
        hover = nil
        fit()
        if !items.isEmpty { NSAccessibility.post(element: self, notification: .layoutChanged) }
    }

    func filter(_ value: String) {
        query = value
        rebuild()
        if let index = changes.selection, outline.line(for: index) == nil {
            changes.select(nil)
            onPreview?(nil)
        }
        if changes.selection == nil { scroll(.zero) } else { reveal() }
    }

    private func fit() {
        let wanted = CGFloat(lines.count) * height + 2 * top
        let size = max(wanted, enclosingScrollView?.contentSize.height ?? 0)
        if frame.height != size { setFrameSize(NSSize(width: frame.width, height: size)) }
        needsDisplay = true
    }

    override public func viewDidMoveToSuperview() { super.viewDidMoveToSuperview(); fit() }
    override public func resize(withOldSuperviewSize oldSize: NSSize) {
        super.resize(withOldSuperviewSize: oldSize)
        fit()
    }

    override public func becomeFirstResponder() -> Bool { needsDisplay = true; return true }
    override public func resignFirstResponder() -> Bool { needsDisplay = true; return true }

    func lineFrame(_ index: Int) -> CGRect {
        CGRect(x: 0, y: top + CGFloat(index) * height, width: bounds.width, height: height)
    }

    private func index(at point: CGPoint) -> Int? {
        let index = Int(floor((point.y - top) / height))
        return lines.indices.contains(index) ? index : nil
    }

    private func reveal() {
        if let selected = changes.selection, let line = outline.line(for: selected) {
            scrollToVisible(lineFrame(line))
        }
    }

    private func row(in line: Int) -> ChangesList.Row? {
        guard lines.indices.contains(line), case let .file(index) = lines[line] else { return nil }
        return changes.rows[index]
    }

    private func groupTitle(_ line: Int) -> String? {
        guard let row = row(in: line + 1), row.section != .conflicts else { return nil }
        let verb = row.section == .staged ? "Unstage" : "Stage"
        return verb + (outline.filtered ? " shown" : " all")
    }

    func actionRect(_ index: Int) -> CGRect {
        let frame = lineFrame(index)
        let width: CGFloat
        switch lines[index] {
        case .repository: return .zero
        case .heading:
            guard groupTitle(index) != nil else { return .zero }
            width = min(frame.width * 0.49, theme.scaled(94))
        case .file:
            guard row(in: index)?.section != .conflicts else { return .zero }
            width = theme.scaled(28)
        }
        let h = min(frame.height, theme.scaled(24))
        return CGRect(x: frame.maxX - width - 7, y: frame.midY - h / 2, width: width, height: h)
    }

    private func choose(_ index: Int) {
        changes.select(index)
        reveal()
        onPreview?(changes.selected)
    }

    private func activate(_ line: Int, action: Bool) {
        switch lines[line] {
        case let .file(index):
            if action {
                guard !busy else { return }
                changes.select(index)
                toggleSelected()
            } else { choose(index) }
        case let .repository(repo):
            changes.choose(repo)
            if changes.selection == nil { onPreview?(nil) }
        case .heading:
            guard action, !busy else { return }
            let group = outline.group(at: line).map { changes.rows[$0] }
            guard let first = group.first else { return }
            if changes.several { changes.choose(first.repository) }
            onGroup?(group)
        }
    }

    func click(at point: CGPoint) {
        guard let line = index(at: point) else { return }
        activate(line, action: actionRect(line).contains(point))
    }

    func move(by delta: Int) {
        if let next = outline.moving(from: changes.selection, by: delta) { choose(next) }
    }

    func openSelected() {
        if let row = changes.selected { onOpen?(row) }
    }

    func toggleSelected() {
        if !busy, let row = changes.selected { onToggle?(row) }
    }

    func discardSelected() {
        if !busy, let row = changes.selected { onDiscard?(row) }
    }

    override public func menu(for event: NSEvent) -> NSMenu? {
        guard let line = index(at: convert(event.locationInWindow, from: nil)) else { return nil }
        return actions(at: line)
    }

    func actions(at line: Int) -> NSMenu? {
        guard let file = row(in: line) else { return nil }
        let menu = NSMenu()
        let version = revision
        func add(_ title: String, _ perform: @escaping (ChangesListView) -> Void) {
            menu.addItem(DesktopMenuItem(title) { [weak self] in
                guard let self, revision == version, row(in: line) == file else { return }
                perform(self)
            })
        }
        add("Review Changes") { $0.onShowChanges?(file) }
        add("Open File") { $0.onOpen?(file) }
        add("Copy Relative Path") { _ in DesktopMenuItem.copyText(file.path) }
        if !busy, file.section != .conflicts {
            menu.addItem(.separator())
            add(file.section == .staged ? "Unstage File" : "Stage File") {
                if !$0.busy { $0.onToggle?(file) }
            }
            if file.section == .changes {
                menu.addItem(.separator())
                add("Discard Changes...") { if !$0.busy { $0.onDiscard?(file) } }
            }
        }
        return menu
    }

    override public func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        let point = convert(event.locationInWindow, from: nil)
        guard let line = index(at: point) else { return }
        if event.clickCount == 1 { click(at: point) }
        else if event.clickCount == 2, !actionRect(line).contains(point), let row = row(in: line), changes.selected == row {
            openSelected()
        }
    }

    override public func acceptsFirstMouse(for _: NSEvent?) -> Bool { true }

    override public func keyDown(with event: NSEvent) {
        let page = max(1, Int(visibleRect.height / height) - 1)
        switch event.specialKey {
        case .upArrow: move(by: -1)
        case .downArrow: move(by: 1)
        case .pageUp: move(by: -page)
        case .pageDown: move(by: page)
        case .home: if let first = outline.files.first { choose(first) }
        case .end: if let last = outline.files.last { choose(last) }
        case .rightArrow: if let row = changes.selected { onShowChanges?(row) }
        case .carriageReturn, .enter: openSelected()
        case .tab: onMessage?()
        case .delete, .backspace, .deleteForward: if !event.isARepeat { discardSelected() }
        default:
            if event.charactersIgnoringModifiers == " " {
                if !event.isARepeat { toggleSelected() }
            } else if event.keyCode == 53 { onLeave?() }
            else { super.keyDown(with: event) }
        }
    }

    override public func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let area = NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .inVisibleRect, .activeInKeyWindow],
                                  owner: self, userInfo: nil)
        tracking = area
        addTrackingArea(area)
    }

    override public func mouseMoved(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        hover = index(at: point)
        guard let line = hover else { toolTip = nil; return }
        if let row = row(in: line) {
            toolTip = actionRect(line).contains(point) ? actionLabel(row) : (row.from.map { "\($0) → " } ?? "") + row.path
        } else { toolTip = groupTitle(line) }
    }

    override public func mouseExited(with event: NSEvent) { hover = nil; toolTip = nil }

    private func actionLabel(_ row: ChangesList.Row) -> String {
        (row.section == .staged ? "Unstage " : "Stage ") + row.path
    }

    private func description(_ row: ChangesList.Row) -> String {
        switch row.letter {
        case "?": "Untracked"
        case "A": "Added"
        case "R": "Renamed"
        case "C": "Copied"
        case "T": "Type changed"
        case "D": "Deleted"
        case "U": "Conflict"
        default: "Modified"
        }
    }

    override public func isAccessibilityElement() -> Bool { true }
    override public func accessibilityRole() -> NSAccessibility.Role? { .list }

    override public func accessibilityChildren() -> [Any]? {
        let snapshot = revision
        var result: [AccessibleItem] = []
        var current: [String: AccessibleItem] = [:]
        for (line, entry) in lines.enumerated() {
            let label: String, key: String, selected: Bool
            var action: String?
            switch entry {
            case let .file(index):
                let row = changes.rows[index]
                key = "\(row.repository)/\(row.section.rawValue)/\(row.path)"
                label = "\(row.section.title), \(description(row)), \(row.path)"
                selected = index == changes.selection
                if row.section != .conflicts { action = actionLabel(row) }
            case let .heading(title, count):
                key = "section\(line)"
                label = "\(title), \(count)"
                selected = false
                action = groupTitle(line)
            case let .repository(index):
                label = changes.repositories[index].title
                key = changes.repositories[index].root
                selected = index == changes.chosen
            }
            func add(_ id: String, _ name: String, _ button: Bool) {
                let item = items[id] ?? AccessibleItem()
                item.configure(in: self, frame: button ? actionRect(line) : lineFrame(line), label: name,
                               role: button ? .button : .row, selected: !button && selected)
                item.setAccessibilityEnabled(!button || !busy)
                item.press = { [weak self] in
                    guard let self, revision == snapshot, !button || !busy else { return false }
                    window?.makeFirstResponder(self)
                    activate(line, action: button)
                    return true
                }
                current[id] = item
                result.append(item)
            }
            add(key, label, false)
            if let action { add("action " + key, action, true) }
        }
        items = current
        return result
    }

    /// How the room on a file's line is shared between its name and
    /// the folder written after it. The name has what it needs, since
    /// it is the name that tells one file from another; the folder has
    /// what is left, or nothing if that is too little to read.
    static func share(name: CGFloat, folder: CGFloat, of room: CGFloat) -> (name: CGFloat, folder: CGFloat) {
        let named = min(name, room)
        let left = room - named - nameToFolder
        return (named, left >= leastFolder ? min(folder, left) : 0)
    }

    /// The space between a name and its folder, and the least room a
    /// folder is worth writing in.
    private static let nameToFolder: CGFloat = 8
    private static let leastFolder: CGFloat = 28

    private func tint(_ row: ChangesList.Row) -> NSColor {
        let index = ["D", "U"].contains(row.letter) ? 0 : ["A", "?"].contains(row.letter) ? 2 : 1
        return theme.problemMarks.indices.contains(index) ? theme.problemMarks[index] : theme.text
    }

    override public func draw(_ dirty: NSRect) {
        let first = max(0, Int(floor((dirty.minY - top) / height)))
        let end = min(lines.count, Int(ceil((dirty.maxY - top) / height)))
        guard first < end else { return }
        let focused = window?.firstResponder === self
        let body = NSFont.systemFont(ofSize: theme.scaled(13), weight: .medium)
        let small = NSFont.systemFont(ofSize: theme.scaled(11))
        let bold = NSFont.systemFont(ofSize: theme.scaled(12), weight: .semibold)
        func write(_ text: String, _ font: NSFont, _ color: NSColor, _ left: CGFloat, _ right: CGFloat, _ y: CGFloat,
                   _ align: NSTextAlignment = .left, _ cut: NSLineBreakMode = .byTruncatingMiddle) {
            guard right > left else { return }
            let style = NSMutableParagraphStyle()
            style.lineBreakMode = cut
            style.alignment = align
            let string = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: color, .paragraphStyle: style])
            let h = string.size().height
            string.draw(in: CGRect(x: left, y: y - h / 2, width: right - left, height: h))
        }
        for index in first..<end {
            let rect = lineFrame(index)
            let middle = rect.midY
            let button = actionRect(index)
            let right = button.isEmpty ? bounds.width - 11 : button.minX - 4
            let over = hover == index
            if over {
                theme.text.withAlphaComponent(0.045).setFill()
                NSBezierPath(roundedRect: rect.insetBy(dx: 5, dy: 1), xRadius: 6, yRadius: 6).fill()
            }
            switch lines[index] {
            case let .repository(repo):
                let place = changes.repositories[repo]
                let selected = repo == changes.chosen
                theme.text.withAlphaComponent(0.045).setFill()
                rect.fill()
                write((selected ? "✓  " : "") + place.title, bold, theme.text, 11, right, middle - (compact ? 0 : theme.scaled(8)))
                if !compact { write(place.summary, small, theme.statusText, 11, right, middle + theme.scaled(8)) }
            case let .heading(title, count):
                write("\(title)   \(count)", bold, theme.statusText, 13, right, middle)
                if let verb = groupTitle(index) {
                    let short = button.width < theme.scaled(88)
                    let label = short && outline.filtered ? (verb.hasPrefix("Un") ? "Unstage " : "Stage ") + String(count) : verb
                    write(label, short ? small : bold, busy ? theme.statusText : theme.text, button.minX, button.maxX - 5, middle, .right)
                }
            case let .file(number):
                let row = changes.rows[number]
                let selected = changes.selection == number
                if selected {
                    theme.caret.withAlphaComponent(focused ? 0.17 : 0.10).setFill()
                    NSBezierPath(roundedRect: rect.insetBy(dx: 5, dy: 1), xRadius: 6, yRadius: 6).fill()
                    theme.caret.setFill()
                    NSBezierPath(roundedRect: CGRect(x: 5, y: middle - 9, width: 3, height: 18), xRadius: 1.5, yRadius: 1.5).fill()
                }
                let color = tint(row), size = theme.scaled(19)
                color.withAlphaComponent(0.13).setFill()
                NSBezierPath(roundedRect: CGRect(x: 13, y: middle - size / 2, width: size, height: size),
                             xRadius: 5, yRadius: 5).fill()
                write(row.letter, theme.mono(11, weight: .semibold), color, 13, 13 + size, middle, .center)
                let start = 21 + size
                if compact {
                    let room = Self.share(name: ceil((row.name as NSString).size(withAttributes: [.font: body]).width),
                                          folder: ceil((row.folder as NSString).size(withAttributes: [.font: small]).width),
                                          of: max(0, right - start))
                    write(row.name, body, theme.text, start, start + room.name, middle)
                    if room.folder > 0 { write(row.folder, small, theme.statusText, start + room.name + 8, right, middle) }
                } else {
                    write(row.name, body, theme.text, start, right, middle - theme.scaled(7))
                    let folder = row.from.map { "from " + $0 } ?? row.folder
                    let detail = description(row) + (folder.isEmpty ? "" : "  ·  " + folder)
                    write(detail, small, theme.statusText, start, right, middle + theme.scaled(8))
                }
                if !button.isEmpty {
                    if over || selected {
                        theme.text.withAlphaComponent(0.09).setFill()
                        NSBezierPath(roundedRect: button.insetBy(dx: 2, dy: 1), xRadius: 5, yRadius: 5).fill()
                    }
                    write(row.section == .staged ? "−" : "+", .systemFont(ofSize: 17 * theme.scale, weight: .medium),
                          busy ? theme.statusText.withAlphaComponent(0.5) : theme.text, button.minX, button.maxX, middle, .center)
                }
            }
        }
    }
}
