import AppKit
import DriftCore
import QuartzCore

/// How drift's chrome moves: ghostgrid's curves. `springy` overshoots a
/// little and settles; `smooth` does not; `off` jumps.
public enum AnimationStyle: String, CaseIterable, Sendable {
    case springy
    case smooth
    case off

    /// The timing curve, as cubic Bezier control points; nil when off.
    public var controlPoints: (Float, Float, Float, Float)? {
        switch self {
        case .springy: (0.32, 1.42, 0.6, 1)
        case .smooth: (0.2, 0.9, 0.25, 1)
        case .off: nil
        }
    }

    /// Seconds for a pane-sized change; small things use a fraction of it.
    public var duration: Double {
        switch self {
        case .springy: 0.46
        case .smooth: 0.3
        case .off: 0
        }
    }

    /// How far along a move is when `fraction` of its time has passed:
    /// 0 at the start, 1 at the end, and for `springy` a little past 1 on
    /// the way. `off` is there at once.
    public func value(at fraction: Double) -> Double {
        guard let points = controlPoints else { return 1 }
        let (x1, y1, x2, y2) = (Double(points.0), Double(points.1), Double(points.2), Double(points.3))
        // A cubic Bezier from (0, 0) to (1, 1), one coordinate at a time.
        func curve(_ t: Double, _ first: Double, _ second: Double) -> Double {
            let rest = 1 - t
            return 3 * rest * rest * t * first + 3 * rest * t * t * second + t * t * t
        }
        // Time runs along x, which only ever increases: find the point on
        // the curve at this time by halving.
        let time = min(max(fraction, 0), 1)
        var (low, high) = (0.0, 1.0)
        var t = time
        for _ in 0..<48 {
            let x = curve(t, x1, x2)
            if abs(x - time) < 1e-9 { break }
            if x < time { low = t } else { high = t }
            t = (low + high) / 2
        }
        return curve(t, y1, y2)
    }

    /// `DRIFT_SLOW_ANIMATIONS=8` plays everything 8 times slower, for
    /// tuning.
    public static let slowdown: Double = {
        let value = ProcessInfo.processInfo.environment["DRIFT_SLOW_ANIMATIONS"].flatMap(Double.init) ?? 1
        return value > 0 ? value : 1
    }()
}

/// A borderless panel that can take the keyboard.
private final class KeyPanel: NSPanel {
    override var canBecomeKey: Bool { true }
}

/// The palette: a glass panel over the editor with a field to type in and
/// the matching commands under it. Return runs one, Escape closes.
@MainActor
public final class PaletteController: NSObject, NSTextFieldDelegate, NSWindowDelegate {
    private let model: PaletteModel
    private var theme: EditorTheme
    private lazy var fieldTop = field.topAnchor.constraint(equalTo: glass.topAnchor)
    private lazy var resultsTop = rows.topAnchor.constraint(equalTo: glass.topAnchor)

    func restyle(_ theme: EditorTheme) {
        self.theme = theme
        field.font = theme.mono(15)
        fieldTop.constant = theme.scaled(13)
        resultsTop.constant = theme.scaled(Self.fieldHeight)
        if parent != nil { rebuild() }
    }
    private let panel: KeyPanel
    private let glass = NSVisualEffectView()
    private let field = NSTextField()
    private let rows = NSStackView()
    private weak var parent: NSWindow?
    private var closing = false
    /// Asks the model again while it is still filling (`keepFilling`).
    private var filling: Timer?
    /// Called when the palette has closed, whether or not it ran anything.
    public var onClose: (() -> Void)?
    public var animation = AnimationStyle.springy

    private static let width: CGFloat = 580
    private static let rowHeight: CGFloat = 30
    private static let fieldHeight: CGFloat = 46
    private static let visibleRows = 9

    /// `placeholder` is what the field says while nothing is typed.
    public init(model: PaletteModel, theme: EditorTheme, placeholder: String = "Type a command, or :line") {
        self.model = model
        self.theme = theme
        panel = KeyPanel(
            contentRect: NSRect(x: 0, y: 0, width: Self.width, height: Self.fieldHeight),
            styleMask: [.borderless], backing: .buffered, defer: true
        )
        TestWindows.keepOffScreen()
        super.init()
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.delegate = self

        glass.material = .hudWindow
        glass.blendingMode = .behindWindow
        glass.state = .active
        glass.wantsLayer = true
        glass.layer?.cornerRadius = 12
        glass.layer?.masksToBounds = true
        panel.contentView = glass

        field.isBordered = false
        field.drawsBackground = false
        field.focusRingType = .none
        restyle(theme)
        field.textColor = theme.text
        field.placeholderString = placeholder
        field.delegate = self
        field.translatesAutoresizingMaskIntoConstraints = false

        rows.orientation = .vertical
        rows.spacing = 0
        rows.alignment = .leading
        rows.translatesAutoresizingMaskIntoConstraints = false

        glass.addSubview(field)
        glass.addSubview(rows)
        NSLayoutConstraint.activate([
            fieldTop,
            field.leadingAnchor.constraint(equalTo: glass.leadingAnchor, constant: 16),
            field.trailingAnchor.constraint(equalTo: glass.trailingAnchor, constant: -16),
            resultsTop,
            rows.leadingAnchor.constraint(equalTo: glass.leadingAnchor, constant: 6),
            rows.trailingAnchor.constraint(equalTo: glass.trailingAnchor, constant: -6),
        ])
    }

    /// For a list of things that change while it is up: what to list
    /// now. `refresh()` asks.
    public var freshItems: (() -> [PaletteItem])?

    /// Lists what there is to list now, if this is a list that can
    /// ask; what has been typed still narrows it, and what was selected
    /// stays selected.
    public func refresh() {
        guard !closing, let freshItems else { return }
        model.replace(items: freshItems())
        rebuild()
    }

    /// What it lists now, a title and a detail each, in order.
    public var listed: [(title: String, detail: String)] {
        model.results.map { ($0.item.title, $0.item.detail) }
    }

    /// Shows the palette over `window`, with `query` already typed.
    public func show(over window: NSWindow, query: String = "") {
        parent = window
        field.stringValue = query
        model.query = query
        rebuild()
        window.addChildWindow(panel, ordered: .above)
        panel.makeKeyAndOrderFront(nil)
        panel.makeFirstResponder(field)
        // Typing continues after what was passed in, rather than over it.
        field.currentEditor()?.selectedRange = NSRange(location: field.stringValue.utf16.count, length: 0)
        animateIn()
        keepFilling()
    }

    /// How often a list that is still filling asks again.
    private static let fillEvery: TimeInterval = 0.2

    /// While the model says more may come (a folder is still being
    /// read), asks it again every so often and shows what it has by
    /// then, so that the list fills with nothing typed.
    private func keepFilling() {
        filling?.invalidate()
        filling = nil
        guard model.stillFilling?() == true else { return }
        filling = Timer.scheduledTimer(withTimeInterval: Self.fillEvery, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.fill() }
        }
    }

    private func fill() {
        let before = model.results.map { [$0.item.title, $0.item.detail] }
        let selected = model.selected
        let more = model.refill()
        // Rows are made again only for a list that has changed: one
        // under the pointer is not taken from under it for nothing.
        if model.selected != selected || model.results.map({ [$0.item.title, $0.item.detail] }) != before {
            rebuild()
        }
        if !more {
            filling?.invalidate()
            filling = nil
        }
    }

    public func close() {
        guard !closing else { return }
        closing = true
        filling?.invalidate()
        filling = nil
        parent?.removeChildWindow(panel)
        panel.orderOut(nil)
        parent?.makeKey()
        onClose?()
    }

    /// The titles of the rows on screen, top to bottom.
    var rowTitles: [String] {
        rows.arrangedSubviews.compactMap { ($0 as? PaletteRow)?.titleLabel.stringValue }
    }

    // MARK: Layout

    func refit() {
        if !closing { rebuild() }
    }

    private func rebuild() {
        for view in rows.arrangedSubviews {
            rows.removeArrangedSubview(view)
            view.removeFromSuperview()
        }
        // The window of results that keeps the selection in view.
        guard let parent else { return }
        let screen = parent.screen?.visibleFrame ?? parent.frame
        let width = min(Self.width, parent.frame.width - 24, screen.width)
        let desired = parent.frame.maxY - parent.frame.height * 0.2
        let top = min(screen.maxY, max(desired, screen.minY + theme.scaled(Self.fieldHeight + Self.rowHeight) + 6))
        let room = top - screen.minY
        let rowHeight = theme.scaled(Self.rowHeight)
        let fieldHeight = theme.scaled(Self.fieldHeight)
        let capacity = max(1, Int((room - fieldHeight - 6) / rowHeight))
        let count = min(model.results.count, Self.visibleRows, capacity)
        let first = max(0, min(model.selected - count + 1, model.results.count - count))
        for index in first..<(first + count) {
            let row = PaletteRow(result: model.results[index], selected: index == model.selected, theme: theme)
            row.onClick = { [weak self] in
                self?.model.select(index)
                self?.run()
            }
            rows.addArrangedSubview(row)
            row.widthAnchor.constraint(equalTo: rows.widthAnchor).isActive = true
            row.heightAnchor.constraint(equalToConstant: rowHeight).isActive = true
        }
        let height = fieldHeight + CGFloat(count) * rowHeight + (count > 0 ? 6 : 0)
        let left = min(max(parent.frame.midX - width / 2, screen.minX), screen.maxX - width)
        panel.setFrame(NSRect(x: left, y: top - height, width: width, height: height), display: true)
    }

    private func animateIn() {
        guard let layer = glass.layer, let points = animation.controlPoints else { return }
        let duration = animation.duration * 0.55 * AnimationStyle.slowdown
        // Scale about the center.
        let bounds = layer.bounds
        let centered = CATransform3DMakeTranslation(bounds.midX, bounds.midY, 0)
        let from = CATransform3DTranslate(CATransform3DScale(centered, 0.94, 0.94, 1), -bounds.midX, -bounds.midY, 0)
        let scale = CABasicAnimation(keyPath: "transform")
        scale.fromValue = from
        scale.toValue = CATransform3DIdentity
        let fade = CABasicAnimation(keyPath: "opacity")
        fade.fromValue = 0
        fade.toValue = 1
        let group = CAAnimationGroup()
        group.animations = [scale, fade]
        group.duration = duration
        group.timingFunction = CAMediaTimingFunction(controlPoints: points.0, points.1, points.2, points.3)
        layer.add(group, forKey: "appear")
    }

    // MARK: Keys

    private func run() {
        // Close first, so the command acts on the editor, not on the panel.
        let model = model
        close()
        model.activate()
    }

    public func controlTextDidChange(_: Notification) {
        model.query = field.stringValue
        rebuild()
    }

    public func control(_: NSControl, textView _: NSTextView, doCommandBy selector: Selector) -> Bool {
        switch NSStringFromSelector(selector) {
        case "moveUp:":
            model.moveSelection(by: -1)
        case "moveDown:":
            model.moveSelection(by: 1)
        case "insertNewline:":
            run()
            return true
        case "cancelOperation:":
            close()
            return true
        default:
            return false
        }
        rebuild()
        return true
    }

    /// Clicking elsewhere in drift dismisses the palette. Switching to
    /// another app does not: it is still there when you come back.
    public func windowDidResignKey(_: Notification) {
        if NSApp.isActive { close() }
    }
}

/// One line of the palette: the command, with the matched letters picked
/// out, and its menu and keys on the right. Both are on the one line,
/// however long either is: what does not fit is cut short at its end.
final class PaletteRow: NSView {
    var onClick: (() -> Void)?
    let titleLabel: NSTextField
    let detailLabel: NSTextField

    /// The room left clear at each end of a row, and between the title
    /// and the detail.
    private static let inset: CGFloat = 10
    private static let between: CGFloat = 12
    /// How much of a row its title may have when the detail wants the
    /// room too.
    private static let titleShare: CGFloat = 0.6

    /// How the room on a row is shared between what a thing is and
    /// what is said of it, given how wide each would be written out.
    /// With room for both, each has what it needs. Without, the title
    /// has what it needs up to six tenths of the row, or more if the
    /// detail leaves it; and the detail has what is left.
    static func share(title: CGFloat, detail: CGFloat, of room: CGFloat) -> (title: CGFloat, detail: CGFloat) {
        let room = max(0, room)
        guard detail > 0 else { return (min(title, room), 0) }
        let beside = max(0, room - between)
        if title + detail <= beside { return (title, detail) }
        let titled = max(beside - detail, min(title, (room * titleShare).rounded(.down)))
        let fits = min(titled, beside)
        return (fits, min(detail, beside - fits))
    }

    init(result: PaletteModel.Result, selected: Bool, theme: EditorTheme) {
        titleLabel = NSTextField(labelWithString: "")
        detailLabel = NSTextField(labelWithString: result.item.detail)
        super.init(frame: .zero)
        wantsLayer = true
        layer?.cornerRadius = 6
        if selected {
            layer?.backgroundColor = theme.selection.cgColor
        }
        // The selected row is a selection, and takes its text color too.
        let textColor = selected ? (theme.selectionText ?? theme.text) : theme.text.withAlphaComponent(0.82)
        // Styled text is cut as its own style says, whatever its field
        // says, so the style has to say it.
        let cutAtItsEnd = NSMutableParagraphStyle()
        cutAtItsEnd.lineBreakMode = .byTruncatingTail
        let title = NSMutableAttributedString(
            string: result.item.title,
            attributes: [.font: theme.mono(13), .foregroundColor: textColor, .paragraphStyle: cutAtItsEnd]
        )
        let characters = Array(result.item.title)
        for position in result.positions where position < characters.count {
            let start = String(characters[..<position]).utf16.count
            let length = String(characters[position]).utf16.count
            // Matched letters: bold, and in the accent color where that
            // reads (not on the selected row's own background).
            var matched: [NSAttributedString.Key: Any] = [.font: theme.mono(13, weight: .bold)]
            if !selected { matched[.foregroundColor] = theme.caret }
            title.addAttributes(matched, range: NSRange(location: start, length: length))
        }
        titleLabel.attributedStringValue = title
        detailLabel.font = theme.mono(11)
        detailLabel.textColor = selected ? (theme.selectionText ?? theme.statusText).withAlphaComponent(0.7) : theme.statusText
        detailLabel.alignment = .right
        for label in [titleLabel, detailLabel] {
            // One line each. A label made of styled text wraps unless
            // told not to, and a wrapped title ran over the rows above
            // and below it.
            label.maximumNumberOfLines = 1
            label.cell?.usesSingleLineMode = true
            label.cell?.wraps = false
            label.lineBreakMode = .byTruncatingTail
            addSubview(label)
        }
    }

    override func layout() {
        super.layout()
        let titled = titleLabel.cell?.cellSize ?? .zero
        let detailed = detailLabel.stringValue.isEmpty ? .zero : (detailLabel.cell?.cellSize ?? .zero)
        let shared = Self.share(
            title: titled.width.rounded(.up), detail: detailed.width.rounded(.up), of: bounds.width - 2 * Self.inset
        )
        func middle(_ height: CGFloat) -> CGFloat { ((bounds.height - height) / 2).rounded() }
        titleLabel.frame = NSRect(x: Self.inset, y: middle(titled.height), width: shared.title, height: titled.height)
        detailLabel.frame = NSRect(
            x: bounds.width - Self.inset - shared.detail, y: middle(detailed.height), width: shared.detail,
            height: detailed.height
        )
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override func mouseUp(with _: NSEvent) {
        onClick?()
    }
}
