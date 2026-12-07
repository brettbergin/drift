import AppKit
import DriftCore

/// What a Markdown preview's tab shows in its pane: the file drawn as
/// what it says. It is read, not edited: what it shows can be selected
/// and copied, and a link in it opens in the browser.
///
/// It follows where its file is scrolled to: `follow(_:)` with the line
/// at the top of the file's view puts what that line starts at the top
/// of this one, between the marks of the lines around it. Many calls in
/// one frame scroll it once. Scrolled by hand, it stays where it is put
/// until its file scrolls again.
final class MarkdownPreviewView: NSView {
    private let scroll = NSScrollView()
    /// Where the drawn file is: what takes the keyboard when the pane
    /// does. Laid out by a layout manager, which says where each line
    /// of it is.
    let textView = PreviewTextView(usingTextLayoutManager: false)

    /// Where each line of the file is in what is shown.
    private var map = SourceMap(marks: [])
    /// The line of the file it was last put at the top of, and where
    /// that left it: drawn again, or laid out at another width, it is
    /// put at that line again, unless it was scrolled by hand since.
    private var followed: (line: Double, origin: CGPoint)?
    /// The line to follow at the next frame.
    private var pending: Double?
    /// What calls once a frame while a line is pending.
    private var link: CADisplayLink?
    /// How many times it has scrolled to follow its file.
    private(set) var follows = 0

    /// What is shown.
    var shown: NSAttributedString {
        textView.textStorage.map { NSAttributedString(attributedString: $0) } ?? NSAttributedString()
    }

    /// How wide the text is laid out, and how wide the room it is
    /// scrolled in: the first is never more than the second.
    var textWidth: CGFloat { textView.frame.width }
    var scrollWidth: CGFloat { scroll.contentSize.width }

    /// How far down it is scrolled.
    var scrollOffset: CGPoint { scroll.contentView.bounds.origin }

    /// The keyboard came into it: a click, or the window gave it.
    var onFocus: (() -> Void)? {
        get { textView.onFocus }
        set { textView.onFocus = newValue }
    }

    var theme: EditorTheme {
        didSet { restyle() }
    }

    init(theme: EditorTheme) {
        self.theme = theme
        super.init(frame: .zero)
        textView.isEditable = false
        textView.isSelectable = true
        textView.isRichText = true
        textView.drawsBackground = false
        textView.isVerticallyResizable = true
        textView.isHorizontallyResizable = false
        textView.autoresizingMask = [.width]
        textView.minSize = .zero
        textView.maxSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude)
        textView.textContainer?.widthTracksTextView = true
        textView.textContainerInset = NSSize(width: 16, height: 12)
        scroll.documentView = textView
        scroll.hasVerticalScroller = true
        scroll.hasHorizontalScroller = false
        scroll.autohidesScrollers = true
        scroll.scrollerStyle = .overlay
        scroll.drawsBackground = false
        textView.onWidthChange = { [unowned self] done in
            if done { widthChanged() } else { wasFollowing = isWhereFollowed }
        }
        scroll.translatesAutoresizingMaskIntoConstraints = false
        addSubview(scroll)
        NSLayoutConstraint.activate([
            scroll.topAnchor.constraint(equalTo: topAnchor),
            scroll.leadingAnchor.constraint(equalTo: leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor),
            scroll.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        wantsLayer = true
        restyle()
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override func layout() {
        super.layout()
        // The text is laid out in the room the scroller leaves it, so
        // that it wraps there and never runs past the right edge.
        let width = scroll.contentSize.width
        if textView.frame.width != width {
            textView.setFrameSize(NSSize(width: width, height: textView.frame.height))
        }
    }

    /// Whether it was where following its file put it, when its text
    /// started to change width.
    private var wasFollowing = false

    /// The text is laid out at another width now, by this view or by
    /// the scroller coming or going: what it follows is somewhere else.
    private func widthChanged() {
        if pending != nil {
            settle()
        } else if wasFollowing, let line = followed?.line {
            place(line)
        }
    }

    /// Shows `text`, whose lines are where `map` says: at the line of
    /// the file it was following, or where the reader had scrolled it
    /// to by hand.
    func show(_ text: NSAttributedString, map: SourceMap = SourceMap(marks: [])) {
        let origin = scroll.contentView.bounds.origin
        let following = isWhereFollowed
        textView.textStorage?.setAttributedString(text)
        self.map = map
        if following, let line = followed?.line {
            place(line)
        } else {
            scroll(to: origin)
        }
    }

    /// Puts what line `line` of the file starts at the top, at the next
    /// frame: the last line asked for in a frame is the one it goes to.
    /// One not in a window goes there when it is in one.
    func follow(_ line: Double) {
        pending = line
        guard window != nil else { return }
        if link == nil {
            let made = displayLink(target: self, selector: #selector(frame(_:)))
            made.add(to: .main, forMode: .common)
            link = made
        }
        link?.isPaused = false
    }

    /// Goes to the line pending now, not at the next frame.
    func settle() {
        link?.isPaused = true
        // Not laid out yet: it goes there when it is.
        guard let line = pending, textView.frame.width > 0 else { return }
        pending = nil
        place(line)
        follows += 1
    }

    @objc private func frame(_: CADisplayLink) {
        settle()
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window == nil {
            link?.invalidate()
            link = nil
        } else {
            settle()
        }
    }

    /// Whether it is where following its file last put it.
    private var isWhereFollowed: Bool {
        guard let followed else { return false }
        let origin = scroll.contentView.bounds.origin
        return abs(origin.y - followed.origin.y) < 0.5
    }

    /// Scrolls so that the place of `line` in the file is at the top,
    /// as far as there is to scroll: between where the marks either
    /// side of it are laid out, as far as it is between their lines.
    private func place(_ line: Double) {
        guard let (from, to, fraction) = map.place(ofLine: line),
              let layout = textView.layoutManager, let container = textView.textContainer
        else { return }
        // Laid out to its end, and as tall as that, so that there is
        // as far to scroll as there is text.
        layout.ensureLayout(for: container)
        textView.sizeToFit()
        let top = y(of: from.offset, layout, container)
        let below = to.offset == from.offset ? top : y(of: to.offset, layout, container)
        let y = top + CGFloat(fraction) * (below - top)
        scroll(to: CGPoint(x: 0, y: y))
        followed = (line, scroll.contentView.bounds.origin)
    }

    /// How far down the text the line that holds the UTF-16 unit at
    /// `offset` starts, from the top of the text: its end for the end.
    private func y(of offset: Int, _ layout: NSLayoutManager, _ container: NSTextContainer) -> CGFloat {
        let length = textView.textStorage?.length ?? 0
        guard offset < length else { return layout.usedRect(for: container).maxY }
        let glyph = layout.glyphIndexForCharacter(at: max(0, offset))
        return layout.lineFragmentRect(forGlyphAt: glyph, effectiveRange: nil).minY
    }

    /// Scrolls to `point`, as far as there is to scroll.
    func scroll(to point: CGPoint) {
        let clip = scroll.contentView
        let bounds = clip.constrainBoundsRect(NSRect(origin: point, size: clip.bounds.size))
        clip.scroll(to: bounds.origin)
        scroll.reflectScrolledClipView(clip)
    }

    private func restyle() {
        layer?.backgroundColor = theme.background.cgColor
        textView.linkTextAttributes = [.underlineStyle: NSUnderlineStyle.single.rawValue, .cursor: NSCursor.pointingHand]
        textView.selectedTextAttributes = [.backgroundColor: theme.selection]
    }
}

/// The text of a preview, which says when it takes the keyboard: the
/// pane it is in is then the one with the keyboard.
final class PreviewTextView: NSTextView {
    var onFocus: (() -> Void)?
    /// Called as its width changes: false before, true after.
    var onWidthChange: ((_ done: Bool) -> Void)?

    override func setFrameSize(_ newSize: NSSize) {
        let changes = newSize.width != frame.width
        if changes { onWidthChange?(false) }
        super.setFrameSize(newSize)
        if changes { onWidthChange?(true) }
    }

    override func becomeFirstResponder() -> Bool {
        let took = super.becomeFirstResponder()
        if took { onFocus?() }
        return took
    }
}
