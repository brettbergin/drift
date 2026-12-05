import AppKit
import DriftCore

/// The thin bar under the update button's words: how much of an update
/// has come down. Hidden while nothing is coming.
@MainActor
final class UpdateProgressBar: NSView {
    /// How thick the bar is, at any size of text: a hairline, not a
    /// thing in the status line.
    static let thickness: CGFloat = 2

    /// How much of a bar of unknown length is lit: a piece that goes
    /// from end to end, since there is no part to show.
    private static let piece: CGFloat = 0.3

    /// What the bar shows. Nil hides it.
    var progress: UpdateNotice.Progress? {
        didSet {
            guard progress != oldValue else { return }
            isHidden = progress == nil
            place()
        }
    }

    /// The color of what has come; the rest of the bar is the same,
    /// faint.
    var tint: NSColor = Rice.focus {
        didSet { paint() }
    }

    private let filled = CALayer()

    init() {
        super.init(frame: .zero)
        wantsLayer = true
        layer?.cornerRadius = Self.thickness / 2
        layer?.masksToBounds = true
        filled.anchorPoint = .zero
        // Its frame is set outright; nothing about it eases.
        filled.actions = ["bounds": NSNull(), "position": NSNull(), "backgroundColor": NSNull()]
        layer?.addSublayer(filled)
        isHidden = true
        paint()
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("not used")
    }

    /// Whether the bar says only that something is coming.
    var isIndeterminate: Bool { progress == .indeterminate }

    /// The lit part of the bar, in the bar's own space. For a download
    /// of unknown length, where the piece starts from.
    var filledFrame: CGRect {
        let width: CGFloat = switch progress {
        case .fraction(let part): bounds.width * CGFloat(min(1, max(0, part)))
        case .indeterminate: bounds.width * Self.piece
        case nil: 0
        }
        return CGRect(x: 0, y: 0, width: width, height: bounds.height)
    }

    override var intrinsicContentSize: NSSize {
        NSSize(width: NSView.noIntrinsicMetric, height: Self.thickness)
    }

    override func layout() {
        super.layout()
        place()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        paint()
    }

    private func paint() {
        layer?.backgroundColor = tint.withAlphaComponent(0.25).cgColor
        filled.backgroundColor = tint.cgColor
    }

    private static let sliding = "sliding"

    /// Puts the lit part where `progress` says, and sets a piece of
    /// unknown length going from end to end.
    private func place() {
        let frame = filledFrame
        filled.bounds = CGRect(origin: .zero, size: frame.size)
        filled.position = frame.origin
        guard isIndeterminate, bounds.width > 0, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else {
            filled.removeAnimation(forKey: Self.sliding)
            // With nothing moving, the piece sits in the middle.
            if isIndeterminate { filled.position.x = (bounds.width - frame.width) / 2 }
            return
        }
        guard filled.animation(forKey: Self.sliding) == nil else { return }
        let slide = CABasicAnimation(keyPath: "position.x")
        slide.fromValue = -frame.width
        slide.toValue = bounds.width
        slide.duration = 1.2
        slide.repeatCount = .infinity
        filled.add(slide, forKey: Self.sliding)
    }
}
