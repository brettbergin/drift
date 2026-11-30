// M0 spike (docs/spikes/render.md): the simplest text view that could
// work, to find out whether CoreText is fast enough or drift needs Metal.
//
// One layer-backed NSView. Every frame it asks the Rust engine for the
// visible lines (borrowed slices, no copy), shapes any it has not seen with
// CoreText, and draws them all. No tiling, no per-line layers, no GPU text.
// If this is fast enough, anything smarter is too. M1 replaces it.

import AppKit
import CDrift
import CoreText
import DriftCore

@MainActor
public final class RenderSpikeView: NSView {
    /// The engine's store. Only touched on the main actor, and by deinit.
    private nonisolated(unsafe) let text: OpaquePointer
    private let font: CTFont
    private let baseAttributes: [NSAttributedString.Key: Any]
    private let numberAttributes: [NSAttributedString.Key: Any]
    private let styleColors: [UInt32: CGColor]
    private let background: CGColor
    private let caretColor: CGColor

    /// Ghostty's window-padding-x / window-padding-y.
    private let padding = CGPoint(x: 12, y: 10)
    private let gutterWidth: CGFloat
    private let ascent: CGFloat
    public let lineHeight: CGFloat

    /// Shaped lines by line number. Dropped whole when it grows too large;
    /// an edit drops just its line.
    private var lineCache: [UInt64: CTLine] = [:]
    private var numberCache: [UInt64: CTLine] = [:]
    private static let cacheLimit = 4000
    /// Longer lines are cut for the spike; M1 needs a real long-line plan.
    private static let maxLineBytes = 4096

    private var slots: [DriftSpikeLine] = []
    private var runBuffer = [DriftSpikeRun](repeating: DriftSpikeRun(), count: 96)

    /// Top of the viewport, in points from the top of the text.
    public var scrollY: CGFloat = 0 {
        didSet { needsDisplay = true }
    }

    public private(set) var caretLine: UInt64 = 0
    private var caretBytes = 0
    private var caretUnits = 0

    /// While true, each draw's duration in milliseconds is appended to
    /// `drawSamples`.
    public var recording = false
    public private(set) var drawSamples: [Double] = []
    public private(set) var drawCount = 0
    /// Lines shaped (cache misses) since the last `takeSamples`.
    public private(set) var shapedLines = 0

    public init?(path: String, frame: NSRect) {
        guard let opened = drift_spike_open(path) else { return nil }
        text = opened

        let nsFont = Rice.mono(14)
        font = nsFont as CTFont
        // Ghostty's adjust-cell-height = 10%.
        let natural = CTFontGetAscent(font) + CTFontGetDescent(font) + CTFontGetLeading(font)
        lineHeight = (natural * 1.1).rounded()
        ascent = (CTFontGetAscent(font) + (lineHeight - natural) / 2).rounded()
        let digit = NSAttributedString(string: "0", attributes: [.font: nsFont]).size().width
        gutterWidth = (digit * 10).rounded()

        let fontKey = NSAttributedString.Key(kCTFontAttributeName as String)
        let colorKey = NSAttributedString.Key(kCTForegroundColorAttributeName as String)
        baseAttributes = [fontKey: font, colorKey: Rice.text.cgColor]
        numberAttributes = [fontKey: font, colorKey: Rice.subtext.withAlphaComponent(0.55).cgColor]
        // Catppuccin Mocha: mauve, green, peach, overlay.
        styleColors = [
            1: NSColor(srgbRed: 0xCB / 255, green: 0xA6 / 255, blue: 0xF7 / 255, alpha: 1).cgColor,
            2: NSColor(srgbRed: 0xA6 / 255, green: 0xE3 / 255, blue: 0xA1 / 255, alpha: 1).cgColor,
            3: NSColor(srgbRed: 0xFA / 255, green: 0xB3 / 255, blue: 0x87 / 255, alpha: 1).cgColor,
            4: NSColor(srgbRed: 0x6C / 255, green: 0x70 / 255, blue: 0x86 / 255, alpha: 1).cgColor,
        ]
        // Mocha Black at Ghostty's background-opacity.
        background = NSColor(srgbRed: 0x0A / 255, green: 0x0A / 255, blue: 0x0A / 255, alpha: 0.92).cgColor
        caretColor = Rice.focus.cgColor

        super.init(frame: frame)
        wantsLayer = true
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    deinit {
        drift_spike_close(text)
    }

    override public var isFlipped: Bool { true }
    override public var acceptsFirstResponder: Bool { true }

    // MARK: The engine

    public var lineCount: UInt64 { drift_spike_line_count(text) }
    public var isIndexed: Bool { drift_spike_is_indexed(text) }

    public var maxScrollY: CGFloat {
        max(0, CGFloat(lineCount) * lineHeight + 2 * padding.y - bounds.height)
    }

    public var linesPerScreen: Int {
        Int((bounds.height / lineHeight).rounded(.down))
    }

    /// The first line whose top is at or below the top of the viewport.
    public var firstVisibleLine: UInt64 {
        UInt64(max(0, ((scrollY - padding.y) / lineHeight).rounded(.down)))
    }

    // MARK: Drawing

    override public func draw(_: NSRect) {
        let started = DispatchTime.now().uptimeNanoseconds
        guard let context = NSGraphicsContext.current?.cgContext else { return }

        context.setBlendMode(.copy)
        context.setFillColor(background)
        context.fill(bounds)
        context.setBlendMode(.normal)

        let first = firstVisibleLine
        let wanted = linesPerScreen + 2
        if slots.count < wanted {
            slots = [DriftSpikeLine](repeating: DriftSpikeLine(), count: wanted)
        }
        let got = Int(drift_spike_lines(text, first, UInt32(wanted), &slots))
        if lineCache.count > Self.cacheLimit {
            lineCache.removeAll(keepingCapacity: true)
            numberCache.removeAll(keepingCapacity: true)
        }

        // CoreText draws y-up; the view is flipped.
        context.textMatrix = CGAffineTransform(scaleX: 1, y: -1)
        for offset in 0..<got {
            let number = first + UInt64(offset)
            let baseline = padding.y + CGFloat(number) * lineHeight - scrollY + ascent
            context.textPosition = CGPoint(x: padding.x, y: baseline)
            CTLineDraw(numberLine(number), context)

            let line = shapedLine(number, slots[offset])
            let textX = padding.x + gutterWidth
            context.textPosition = CGPoint(x: textX, y: baseline)
            CTLineDraw(line, context)

            if number == caretLine {
                let caretX = textX + CTLineGetOffsetForStringIndex(line, caretUnits, nil)
                context.setFillColor(caretColor)
                context.fill(CGRect(x: caretX, y: baseline - ascent, width: 2, height: lineHeight))
            }
        }

        drawCount += 1
        if recording {
            drawSamples.append(Double(DispatchTime.now().uptimeNanoseconds - started) / 1_000_000)
        }
    }

    private func numberLine(_ number: UInt64) -> CTLine {
        if let cached = numberCache[number] { return cached }
        let label = String(number + 1)
        let padded = String(repeating: " ", count: max(0, 8 - label.count)) + label
        let line = CTLineCreateWithAttributedString(NSAttributedString(string: padded, attributes: numberAttributes))
        numberCache[number] = line
        return line
    }

    /// The CoreText line for `number`, shaped now if it is not cached: decode
    /// the engine's UTF-8, ask the engine for the style runs, apply colors.
    private func shapedLine(_ number: UInt64, _ slot: DriftSpikeLine) -> CTLine {
        if let cached = lineCache[number] { return cached }
        shapedLines += 1
        let length = min(Int(slot.len), Self.maxLineBytes)
        guard let bytes = slot.text, length > 0 else {
            let empty = CTLineCreateWithAttributedString(NSAttributedString(string: "", attributes: baseAttributes))
            lineCache[number] = empty
            return empty
        }
        let string = String(decoding: UnsafeBufferPointer(start: bytes, count: length), as: UTF8.self)
        let attributed = NSMutableAttributedString(string: string, attributes: baseAttributes)
        let total = attributed.length
        let runs = Int(drift_spike_style_runs(bytes, UInt32(length), &runBuffer, UInt32(runBuffer.count)))
        let colorKey = NSAttributedString.Key(kCTForegroundColorAttributeName as String)
        for run in runBuffer[0..<runs] {
            let range = NSRange(location: Int(run.start), length: Int(run.len))
            guard NSMaxRange(range) <= total, let color = styleColors[run.kind] else { continue }
            attributed.addAttribute(colorKey, value: color, range: range)
        }
        let line = CTLineCreateWithAttributedString(attributed)
        lineCache[number] = line
        return line
    }

    // MARK: Input

    /// Puts the caret at the end of `line`.
    public func placeCaret(line: UInt64) {
        var slot = DriftSpikeLine()
        guard drift_spike_lines(text, line, 1, &slot) == 1 else { return }
        caretLine = line
        caretBytes = Int(slot.len)
        caretUnits = slot.text.map {
            String(decoding: UnsafeBufferPointer(start: $0, count: Int(slot.len)), as: UTF8.self).utf16.count
        } ?? 0
        needsDisplay = true
    }

    /// Inserts `string` at the caret: one synchronous call into the engine,
    /// then that line is reshaped on the next draw.
    public func type(_ string: String) {
        let bytes = Array(string.utf8)
        guard !bytes.isEmpty, !bytes.contains(0x0A) else { return }
        let revision = drift_spike_insert(text, caretLine, UInt32(caretBytes), bytes, UInt32(bytes.count))
        guard revision != 0 else { return }
        caretBytes += bytes.count
        caretUnits += string.utf16.count
        lineCache[caretLine] = nil
        needsDisplay = true
    }

    override public func keyDown(with event: NSEvent) {
        guard let characters = event.characters, !event.modifierFlags.contains(.command),
              characters.unicodeScalars.allSatisfy({ $0.value >= 0x20 && $0.value != 0x7F })
        else { return super.keyDown(with: event) }
        type(characters)
    }

    override public func scrollWheel(with event: NSEvent) {
        let delta = event.hasPreciseScrollingDeltas ? event.scrollingDeltaY : event.scrollingDeltaY * lineHeight
        scrollY = min(max(0, scrollY - delta), maxScrollY)
    }

    override public func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        let y = convert(event.locationInWindow, from: nil).y
        let line = UInt64(max(0, ((y + scrollY - padding.y) / lineHeight).rounded(.down)))
        placeCaret(line: min(line, max(lineCount, 1) - 1))
    }

    // MARK: Measurement

    /// Returns the draw durations recorded so far and starts over.
    public func takeSamples() -> (drawMs: [Double], shaped: Int) {
        defer {
            drawSamples.removeAll(keepingCapacity: true)
            shapedLines = 0
        }
        return (drawSamples, shapedLines)
    }

    /// Forgets every shaped line, so the next draw starts cold.
    public func dropCache() {
        lineCache.removeAll(keepingCapacity: true)
        numberCache.removeAll(keepingCapacity: true)
    }
}
