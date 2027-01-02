import AppKit
import DriftCore

// The small panels by the caret: one that says something (what a name
// is, how a function is called, what is wrong), and one that lists what
// could be typed. Neither takes the keyboard: the editor keeps it, and
// hands the list the few keys that are the list's.

/// A borderless panel that floats over its window and takes nothing:
/// no keyboard, no clicks.
private final class FloatingPanel: NSPanel {
    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }
}

@MainActor
private func floatingPanel() -> FloatingPanel {
    let panel = FloatingPanel(
        contentRect: NSRect(x: 0, y: 0, width: 100, height: 20), styleMask: [.borderless, .nonactivatingPanel],
        backing: .buffered, defer: true
    )
    panel.isOpaque = false
    panel.backgroundColor = .clear
    panel.hasShadow = true
    panel.ignoresMouseEvents = true
    panel.isReleasedWhenClosed = false
    // It belongs to its window, not to the app's being in front: a
    // panel hides itself when its app is left, unless told not to.
    panel.hidesOnDeactivate = false
    return panel
}

@MainActor
private func glass() -> NSVisualEffectView {
    let glass = NSVisualEffectView()
    glass.material = .hudWindow
    glass.blendingMode = .behindWindow
    glass.state = .active
    glass.wantsLayer = true
    glass.layer?.cornerRadius = 7
    glass.layer?.masksToBounds = true
    return glass
}

/// Where a panel of `size` goes by `anchor` (a stretch of text, in
/// screen coordinates): under it, or over it if asked or if there is no
/// room under; and not off the side of `screen`.
@MainActor
private func place(_ size: NSSize, by anchor: NSRect, above: Bool, on screen: NSRect?) -> NSPoint {
    let gap: CGFloat = 4
    var origin = NSPoint(x: anchor.minX, y: above ? anchor.maxY + gap : anchor.minY - gap - size.height)
    if let screen {
        if !above, origin.y < screen.minY { origin.y = anchor.maxY + gap }
        if above, origin.y + size.height > screen.maxY { origin.y = anchor.minY - gap - size.height }
        origin.x = max(screen.minX + gap, min(origin.x, screen.maxX - size.width - gap))
    }
    return origin
}

/// What a panel by the caret says, as it is drawn: Markdown a server
/// wrote, made from what each stretch of it is.
@MainActor
enum TipStyle {
    static let size: CGFloat = 12

    /// The font prose is in: not the editor's, so that code stands out.
    static var prose: NSFont { .systemFont(ofSize: size) }
    /// The font code is in: the editor's.
    static var code: NSFont { Rice.mono(size) }
    /// The font a slanted role's code is in: the editor's slant of
    /// `code`, its italic or the same face leaned over.
    static var slantedCode: NSFont { EditorTheme.slanted(code as CTFont) as NSFont }

    private static func font(_ font: NSFont, adding trait: NSFontTraitMask) -> NSFont {
        NSFontManager.shared.convert(font, toHaveTrait: trait)
    }

    /// `styled` as it is drawn in `theme`: prose in the system's font,
    /// code in the editor's, a fenced block colored as its language
    /// and slanted where the theme slants a role, where `colors` knows
    /// the language, a link to a web page linked.
    /// Text that is not Markdown is all code.
    /// `size` is the size its text is drawn at, and a heading is
    /// `headingScale` times as big: a preview's are bigger than a
    /// panel's.
    static func attributed(
        _ styled: StyledText, markdown: Bool = true, theme: EditorTheme, size: CGFloat = TipStyle.size,
        headingScale: CGFloat = 1,
        colors: (_ language: String?, _ code: String) -> [SyntaxStretch] = { _, _ in [] }
    ) -> NSAttributedString {
        let prose = NSFont.systemFont(ofSize: size)
        let code = Rice.mono(size)
        let slantedCode = EditorTheme.slanted(code as CTFont) as NSFont
        let whole = NSMutableAttributedString(
            string: styled.text, attributes: [.font: markdown ? prose : code, .foregroundColor: theme.text]
        )
        let length = whole.length
        // Code first, which other styles are made bold or italic in.
        let ordered = styled.runs.sorted { one, _ in
            switch one.style {
            case .code, .block, .table: true
            default: false
            }
        }
        for run in ordered {
            let range = NSRange(location: run.range.lowerBound, length: min(run.range.upperBound, length) - run.range.lowerBound)
            guard range.length > 0, NSMaxRange(range) <= length else { continue }
            switch run.style {
            case .code:
                whole.addAttribute(.font, value: code, range: range)
            case let .block(language):
                whole.addAttribute(.font, value: code, range: range)
                let text = (styled.text as NSString).substring(with: range)
                for stretch in colors(language, text) where theme.syntax.indices.contains(stretch.role.number) {
                    let colored = NSRange(location: range.location + stretch.range.lowerBound, length: stretch.range.count)
                    guard NSMaxRange(colored) <= NSMaxRange(range) else { continue }
                    whole.addAttribute(.foregroundColor, value: theme.syntax[stretch.role.number], range: colored)
                    // Slanted where the editor slants it: a parameter.
                    if theme.slanted.contains(stretch.role) {
                        whole.addAttribute(.font, value: slantedCode, range: colored)
                    }
                }
            case .heading where headingScale != 1:
                whole.enumerateAttribute(.font, in: range) { value, part, _ in
                    let was = value as? NSFont ?? prose
                    let bigger = NSFontManager.shared.convert(was, toSize: was.pointSize * headingScale)
                    whole.addAttribute(.font, value: font(bigger, adding: .boldFontMask), range: part)
                }
            case .table:
                whole.addAttribute(.font, value: code, range: range)
            case let .wrapsUnder(at):
                // A table's row wraps under its last column.
                let indent = whole.attributedSubstring(
                    from: NSRange(location: range.location, length: min(at, range.length))
                ).size().width
                let paragraph = NSMutableParagraphStyle()
                paragraph.headIndent = ceil(indent)
                whole.addAttribute(.paragraphStyle, value: paragraph, range: range)
            case let .item(mark):
                // What the panel wraps of an item starts under the
                // item's words, not under its bullet.
                let indent = whole.attributedSubstring(
                    from: NSRange(location: range.location, length: min(mark, range.length))
                ).size().width
                let paragraph = NSMutableParagraphStyle()
                paragraph.headIndent = ceil(indent)
                whole.addAttribute(.paragraphStyle, value: paragraph, range: range)
            case .strong, .heading:
                restyle(whole, in: range, adding: .boldFontMask)
            case .emphasis:
                restyle(whole, in: range, adding: .italicFontMask)
            case let .link(url):
                whole.addAttributes([.link: url, .underlineStyle: NSUnderlineStyle.single.rawValue], range: range)
                if theme.syntax.indices.contains(SyntaxRole.link.number) {
                    whole.addAttribute(.foregroundColor, value: theme.syntax[SyntaxRole.link.number], range: range)
                }
            }
        }
        return whole
    }

    /// Makes the fonts in `range` bold or italic, whatever each is.
    private static func restyle(_ text: NSMutableAttributedString, in range: NSRange, adding trait: NSFontTraitMask) {
        text.enumerateAttribute(.font, in: range) { value, part, _ in
            let was = value as? NSFont ?? prose
            text.addAttribute(.font, value: font(was, adding: trait), range: part)
        }
    }

    /// `text` in the editor's font, `emphasis` picked out: a signature.
    static func code(_ text: String, emphasis: NSRange?, theme: EditorTheme) -> NSAttributedString {
        let code = theme.mono(size)
        let styled = NSMutableAttributedString(string: text, attributes: [.font: code, .foregroundColor: theme.text])
        if let emphasis, emphasis.location >= 0, NSMaxRange(emphasis) <= styled.length {
            styled.addAttributes(
                [.font: font(code, adding: .boldFontMask), .underlineStyle: NSUnderlineStyle.single.rawValue],
                range: emphasis
            )
        }
        return styled
    }

    /// `text` in the system's font: what is said that no server wrote.
    static func prose(_ text: String, theme: EditorTheme) -> NSAttributedString {
        NSAttributedString(string: text, attributes: [.font: NSFont.systemFont(ofSize: size * theme.scale), .foregroundColor: theme.text])
    }
}

/// The text of a panel by the caret: drawn, not edited or selected,
/// and a link in it opens when it is clicked.
private final class TipTextView: NSTextView {
    var onLink: ((URL) -> Void)?

    override func acceptsFirstMouse(for _: NSEvent?) -> Bool { true }

    /// The link at `point`, in this view's coordinates, if there is one.
    func link(at point: NSPoint) -> URL? {
        guard let layoutManager, let textContainer, let storage = textStorage, storage.length > 0 else { return nil }
        let glyph = layoutManager.glyphIndex(for: point, in: textContainer)
        guard layoutManager.boundingRect(forGlyphRange: NSRange(location: glyph, length: 1), in: textContainer).contains(point)
        else { return nil }
        let index = layoutManager.characterIndexForGlyph(at: glyph)
        guard index < storage.length else { return nil }
        return storage.attribute(.link, at: index, effectiveRange: nil) as? URL
    }

    /// Where the character at `index` is, in the window's coordinates.
    func point(ofCharacter index: Int) -> NSPoint? {
        guard let layoutManager, let textContainer else { return nil }
        let glyphs = layoutManager.glyphRange(forCharacterRange: NSRange(location: index, length: 1), actualCharacterRange: nil)
        let rect = layoutManager.boundingRect(forGlyphRange: glyphs, in: textContainer)
        return convert(NSPoint(x: rect.midX, y: rect.midY), to: nil)
    }

    override func mouseDown(with event: NSEvent) {
        if let url = link(at: convert(event.locationInWindow, from: nil)) { onLink?(url) }
    }
}

/// Where a panel of `size` goes beside `frame` (another panel, in
/// screen coordinates): to its right, or to its left if there is no
/// room on the right; level with its top, and not off `screen`.
@MainActor
private func place(_ size: NSSize, beside frame: NSRect, on screen: NSRect?) -> NSPoint {
    let gap: CGFloat = 4
    var origin = NSPoint(x: frame.maxX + gap, y: frame.maxY - size.height)
    if let screen {
        if origin.x + size.width > screen.maxX { origin.x = frame.minX - gap - size.width }
        origin.y = max(screen.minY + gap, min(origin.y, screen.maxY - size.height - gap))
    }
    return origin
}

/// A panel that says something by the caret.
@MainActor
final class TipController {
    private let panel = floatingPanel()
    private let label = TipTextView(frame: .zero)
    private weak var parent: NSWindow?
    /// What it says, while it is up.
    private(set) var text: String?
    /// What it says as it is drawn, while it is up.
    private(set) var attributedText: NSAttributedString?
    /// The part of what it says that is picked out, in UTF-16 units.
    private(set) var emphasis: NSRange?
    /// What clicking a link does: opens it in the browser.
    var openLink: (URL) -> Void = { NSWorkspace.shared.open($0) }

    private static let padding: CGFloat = 9
    private static let widest: CGFloat = 560
    private static let tallest: CGFloat = 320

    init() {
        let back = glass()
        panel.contentView = back
        label.isEditable = false
        label.isSelectable = false
        label.drawsBackground = false
        label.textContainerInset = .zero
        label.textContainer?.lineFragmentPadding = 0
        label.textContainer?.widthTracksTextView = false
        label.isVerticallyResizable = false
        label.isHorizontallyResizable = false
        // A link is drawn as it is styled, not in AppKit's own blue.
        label.linkTextAttributes = [.cursor: NSCursor.pointingHand]
        label.onLink = { [weak self] url in self?.openLink(url) }
        back.addSubview(label)
    }

    var isShown: Bool { text != nil }

    /// Whether its panel stays up when drift stops being the app in
    /// front, as AppKit has been told.
    var staysWhenAppIsLeft: Bool { !panel.hidesOnDeactivate }

    /// Whether its panel takes clicks: only while it has a link in it.
    var takesClicks: Bool { !panel.ignoresMouseEvents }

    /// Shows `text` by `anchor` (in `window`'s coordinates), with
    /// `emphasis` picked out; over it if `above`.
    func show(
        _ text: String, emphasis: NSRange?, by anchor: NSRect, above: Bool, over window: NSWindow, theme: EditorTheme
    ) {
        show(TipStyle.code(text, emphasis: emphasis, theme: theme), by: anchor, above: above, over: window)
        self.emphasis = emphasis
    }

    /// Shows `styled` by `anchor` (in `window`'s coordinates); over it
    /// if `above`.
    func show(_ styled: NSAttributedString, by anchor: NSRect, above: Bool, over window: NSWindow) {
        let onScreen = window.convertToScreen(anchor)
        show(styled, over: window) { size, screen in place(size, by: onScreen, above: above, on: screen) }
    }

    /// Shows `styled` beside `frame`, another panel of `window`'s, in
    /// screen coordinates.
    func show(_ styled: NSAttributedString, beside frame: NSRect, over window: NSWindow) {
        show(styled, over: window) { size, screen in place(size, beside: frame, on: screen) }
    }

    /// Where its panel is on the screen, while it is up.
    var frame: NSRect? { isShown ? panel.frame : nil }

    private var placement: ((NSSize, NSRect?) -> NSPoint)?

    func zoom(from old: CGFloat, to new: CGFloat) {
        guard let parent, let attributedText, let placement, old != new else { return }
        let copy = NSMutableAttributedString(attributedString: attributedText)
        ControlZoom.resizeFonts(in: copy, from: old, to: new)
        let range = emphasis
        show(copy, over: parent, at: placement)
        emphasis = range
    }

    private func show(_ styled: NSAttributedString, over window: NSWindow, at origin: @escaping (NSSize, NSRect?) -> NSPoint) {
        placement = origin
        let room = Self.widest - 2 * Self.padding
        label.textStorage?.setAttributedString(styled)
        label.textContainer?.size = NSSize(width: room, height: .greatestFiniteMagnitude)
        var used = NSSize(width: 0, height: 0)
        if let layoutManager = label.layoutManager, let container = label.textContainer {
            layoutManager.ensureLayout(for: container)
            used = layoutManager.usedRect(for: container).size
        }
        let size = NSSize(
            width: min(Self.widest, ceil(used.width) + 2 * Self.padding),
            height: min(Self.tallest, ceil(used.height) + 2 * Self.padding)
        )
        label.frame = NSRect(
            x: Self.padding, y: Self.padding, width: size.width - 2 * Self.padding, height: size.height - 2 * Self.padding
        )
        panel.setFrame(NSRect(origin: origin(size, window.screen?.visibleFrame), size: size), display: true)
        var hasLink = false
        styled.enumerateAttribute(.link, in: NSRange(location: 0, length: styled.length)) { value, _, stop in
            if value != nil {
                hasLink = true
                stop.pointee = true
            }
        }
        panel.ignoresMouseEvents = !hasLink
        if parent !== window {
            parent?.removeChildWindow(panel)
            window.addChildWindow(panel, ordered: .above)
            parent = window
        }
        panel.orderFront(nil)
        text = styled.string
        attributedText = styled
        emphasis = nil
    }

    /// Clicks the character at `index` of what it says, as a person
    /// would with the pointer.
    func click(atCharacter index: Int) {
        guard let point = label.point(ofCharacter: index),
              let event = NSEvent.mouseEvent(
                  with: .leftMouseDown, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                  windowNumber: panel.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1
              )
        else { return }
        label.mouseDown(with: event)
    }

    func close() {
        guard text != nil else { return }
        parent?.removeChildWindow(panel)
        parent = nil
        panel.orderOut(nil)
        text = nil
        attributedText = nil
        placement = nil
        emphasis = nil
    }
}

/// One row of a list of completions: what it is called, and what it is.
struct CompletionRow: Equatable {
    var label: String
    var detail: String
}

/// Draws the rows of a list of completions, the selected one picked
/// out.
private final class CompletionRowsView: NSView {
    var rows: [CompletionRow] = []
    var selection = 0
    /// The first row in view.
    var first = 0
    var theme = EditorTheme.standard

    var rowHeight: CGFloat { theme.scaled(22) }

    override var isFlipped: Bool { true }

    override func draw(_: NSRect) {
        let font = theme.mono(12)
        for (offset, row) in rows.dropFirst(first).enumerated() {
            let frame = NSRect(x: 0, y: CGFloat(offset) * rowHeight, width: bounds.width, height: rowHeight)
            guard frame.minY < bounds.maxY else { break }
            let isSelected = first + offset == selection
            if isSelected {
                theme.selection.setFill()
                NSBezierPath(roundedRect: frame.insetBy(dx: 3, dy: 1), xRadius: 4, yRadius: 4).fill()
            }
            let colors = theme.rowColors(selected: isSelected)
            let detail = NSAttributedString(string: row.detail, attributes: [.font: font, .foregroundColor: colors.detail])
            let detailWidth = min(detail.size().width, bounds.width / 2)
            detail.draw(in: NSRect(
                x: bounds.width - detailWidth - 10, y: frame.minY + theme.scaled(3), width: detailWidth, height: rowHeight
            ))
            let label = NSAttributedString(string: row.label, attributes: [.font: font, .foregroundColor: colors.text])
            label.draw(with: NSRect(
                x: 10, y: frame.minY + theme.scaled(3), width: bounds.width - detailWidth - 30, height: rowHeight
            ), options: [.truncatesLastVisibleLine, .usesLineFragmentOrigin])
        }
    }
}

/// A panel that lists what could be typed, under the caret.
@MainActor
final class CompletionController {
    private let panel = floatingPanel()
    private let list = CompletionRowsView()
    private weak var parent: NSWindow?
    private(set) var isShown = false

    /// Whether its panel stays up when drift stops being the app in
    /// front, as AppKit has been told.
    var staysWhenAppIsLeft: Bool { !panel.hidesOnDeactivate }

    private static let most = 8
    private static let width: CGFloat = 420

    init() {
        let back = glass()
        panel.contentView = back
        list.autoresizingMask = [.width, .height]
        back.addSubview(list)
    }

    /// Shows `rows`, with the one numbered `selection` picked out and
    /// in view, under `anchor` (in `window`'s coordinates).
    func show(_ rows: [CompletionRow], selection: Int, by anchor: NSRect, over window: NSWindow, theme: EditorTheme) {
        let room = window.screen?.visibleFrame.height ?? window.frame.height
        let count = min(rows.count, Self.most, max(1, Int(room * 0.6 / theme.scaled(22))))
        list.rows = rows
        list.selection = selection
        list.theme = theme
        // The stretch of rows that keeps the selection in view, moved
        // no more than it has to be.
        list.first = max(0, min(max(list.first, selection - count + 1), min(selection, rows.count - count)))
        let size = NSSize(width: Self.width, height: CGFloat(count) * list.rowHeight + 6)
        let onScreen = window.convertToScreen(anchor)
        panel.setFrame(
            NSRect(origin: place(size, by: onScreen, above: false, on: window.screen?.visibleFrame), size: size), display: true
        )
        list.frame = NSRect(x: 0, y: 3, width: size.width, height: size.height - 6)
        list.needsDisplay = true
        if parent !== window {
            parent?.removeChildWindow(panel)
            window.addChildWindow(panel, ordered: .above)
            parent = window
        }
        panel.orderFront(nil)
        isShown = true
    }

    /// Where its panel is on the screen, while it is up.
    var frame: NSRect? { isShown ? panel.frame : nil }

    func close() {
        guard isShown else { return }
        parent?.removeChildWindow(panel)
        parent = nil
        panel.orderOut(nil)
        list.first = 0
        isShown = false
    }
}
