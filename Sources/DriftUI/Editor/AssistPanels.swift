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

/// A panel that says something by the caret.
@MainActor
final class TipController {
    private let panel = floatingPanel()
    private let label = NSTextField(wrappingLabelWithString: "")
    private weak var parent: NSWindow?
    /// What it says, while it is up.
    private(set) var text: String?
    /// The part of what it says that is picked out, in UTF-16 units.
    private(set) var emphasis: NSRange?

    private static let padding: CGFloat = 9
    private static let widest: CGFloat = 560
    private static let tallest: CGFloat = 320

    init() {
        let back = glass()
        panel.contentView = back
        label.isSelectable = false
        label.translatesAutoresizingMaskIntoConstraints = true
        back.addSubview(label)
    }

    var isShown: Bool { text != nil }

    /// Whether its panel stays up when drift stops being the app in
    /// front, as AppKit has been told.
    var staysWhenAppIsLeft: Bool { !panel.hidesOnDeactivate }

    /// Shows `text` by `anchor` (in `window`'s coordinates), with
    /// `emphasis` picked out; over it if `above`.
    func show(
        _ text: String, emphasis: NSRange?, by anchor: NSRect, above: Bool, over window: NSWindow, theme: EditorTheme
    ) {
        let styled = NSMutableAttributedString(
            string: text, attributes: [.font: Rice.mono(12), .foregroundColor: theme.text]
        )
        if let emphasis, emphasis.location >= 0, NSMaxRange(emphasis) <= styled.length {
            styled.addAttributes(
                [.font: NSFontManager.shared.convert(Rice.mono(12), toHaveTrait: .boldFontMask), .underlineStyle: NSUnderlineStyle.single.rawValue],
                range: emphasis
            )
        }
        label.attributedStringValue = styled
        label.preferredMaxLayoutWidth = Self.widest - 2 * Self.padding
        let fitting = label.sizeThatFits(NSSize(width: Self.widest - 2 * Self.padding, height: .greatestFiniteMagnitude))
        let size = NSSize(
            width: min(Self.widest, ceil(fitting.width) + 2 * Self.padding),
            height: min(Self.tallest, ceil(fitting.height) + 2 * Self.padding)
        )
        label.frame = NSRect(
            x: Self.padding, y: Self.padding, width: size.width - 2 * Self.padding, height: size.height - 2 * Self.padding
        )
        let onScreen = window.convertToScreen(anchor)
        panel.setFrame(NSRect(origin: place(size, by: onScreen, above: above, on: window.screen?.visibleFrame), size: size), display: true)
        if parent !== window {
            parent?.removeChildWindow(panel)
            window.addChildWindow(panel, ordered: .above)
            parent = window
        }
        panel.orderFront(nil)
        self.text = text
        self.emphasis = emphasis
    }

    func close() {
        guard text != nil else { return }
        parent?.removeChildWindow(panel)
        parent = nil
        panel.orderOut(nil)
        text = nil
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

    static let rowHeight: CGFloat = 22

    override var isFlipped: Bool { true }

    override func draw(_: NSRect) {
        let font = Rice.mono(12)
        for (offset, row) in rows.dropFirst(first).enumerated() {
            let frame = NSRect(x: 0, y: CGFloat(offset) * Self.rowHeight, width: bounds.width, height: Self.rowHeight)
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
                x: bounds.width - detailWidth - 10, y: frame.minY + 3, width: detailWidth, height: Self.rowHeight
            ))
            let label = NSAttributedString(string: row.label, attributes: [.font: font, .foregroundColor: colors.text])
            label.draw(with: NSRect(
                x: 10, y: frame.minY + 3, width: bounds.width - detailWidth - 30, height: Self.rowHeight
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
        let count = min(rows.count, Self.most)
        list.rows = rows
        list.selection = selection
        list.theme = theme
        // The stretch of rows that keeps the selection in view, moved
        // no more than it has to be.
        list.first = max(0, min(max(list.first, selection - count + 1), min(selection, rows.count - count)))
        let size = NSSize(width: Self.width, height: CGFloat(count) * CompletionRowsView.rowHeight + 6)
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

    func close() {
        guard isShown else { return }
        parent?.removeChildWindow(panel)
        parent = nil
        panel.orderOut(nil)
        list.first = 0
        isShown = false
    }
}
