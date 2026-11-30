import AppKit
import DriftCore
import QuartzCore

/// Measures the editor against the budgets in docs/PLAN.md section 8, by
/// driving a real EditorView from the display link:
///
///   settle   wait for the first frame
///   scroll   smooth scroll, about ten screens a second, turning round
///            at either end of the text
///   jump     a random place in the file every frame (nothing is cached),
///            which in wrapped text is a random row of a random line
///   typing   one character typed per frame, through the same path a key
///            press takes, and drawn at once: in the middle of the file,
///            or where `typeAt` says, for a file whose middle line is not
///            where the weight is
///
/// `Drift --benchmark <file> --report <json>` runs it; Scripts/bench.sh
/// compares the report with the limits and is part of `make check`.
@MainActor
public final class EditorBenchmark: NSObject {
    public struct Phase: Codable, Sendable {
        public var frames: Int
        /// Frames whose interval was more than 1.5 display periods.
        public var droppedFrames: Int
        /// Frames whose draw alone took longer than one display period.
        public var drawsOverBudget: Int
        public var drawMs: SampleSummary?
    }

    public struct Report: Codable, Sendable {
        public var file: String
        public var bytes: UInt64
        public var lines: UInt64
        public var refreshHz: Int
        public var frameBudgetMs: Double
        /// Reading the file into the engine.
        public var openMs: Double
        /// From before the file was opened until its first frame was drawn.
        public var firstDrawMs: Double
        public var scroll: Phase?
        public var jump: Phase?
        /// From before a character is typed until its frame has been drawn.
        public var keyToDrawMs: SampleSummary?
    }

    private enum Step {
        case settle
        case scroll(until: CFTimeInterval)
        case jump(remaining: Int)
        case typing(remaining: Int)
        case done
    }

    private let view: EditorView
    private let typeAt: TextPosition?
    private let startedAt: UInt64
    private let completion: (Report) -> Void
    private var report: Report
    private var link: CADisplayLink?
    private var step = Step.settle
    private var lastTimestamp: CFTimeInterval = 0
    private var intervals: [Double] = []
    private var draws: [Double] = []
    private var keySamples: [Double] = []
    private var drawCount = 0
    private var seed: UInt64 = 0x9E37_79B9_7F4A_7C15
    private var direction: CGFloat = 1

    /// `startedAt` (uptime nanoseconds) and `openMs` come from whoever
    /// opened the file, so the report can count from before that.
    public init(
        view: EditorView, file: String, bytes: UInt64, lines: UInt64, startedAt: UInt64, openMs: Double,
        typeAt: TextPosition? = nil, completion: @escaping (Report) -> Void
    ) {
        self.view = view
        self.typeAt = typeAt
        self.startedAt = startedAt
        self.completion = completion
        let hz = view.window?.screen?.maximumFramesPerSecond ?? NSScreen.main?.maximumFramesPerSecond ?? 60
        report = Report(
            file: file, bytes: bytes, lines: lines, refreshHz: hz, frameBudgetMs: 1000 / Double(hz),
            openMs: openMs, firstDrawMs: 0
        )
        super.init()
        view.onDraw = { [weak self] milliseconds in
            self?.drawCount += 1
            self?.draws.append(milliseconds)
        }
    }

    public func start() {
        let link = view.displayLink(target: self, selector: #selector(tick(_:)))
        let hz = Float(report.refreshHz)
        link.preferredFrameRateRange = CAFrameRateRange(minimum: hz, maximum: hz, preferred: hz)
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    @objc private func tick(_ link: CADisplayLink) {
        let interval = lastTimestamp == 0 ? 0 : (link.timestamp - lastTimestamp) * 1000
        let elapsed = lastTimestamp == 0 ? 0 : link.timestamp - lastTimestamp
        lastTimestamp = link.timestamp

        switch step {
        case .settle:
            guard drawCount > 0 else {
                view.needsDisplay = true
                return
            }
            report.firstDrawMs = Double(DispatchTime.now().uptimeNanoseconds - startedAt) / 1_000_000
            begin(.scroll(until: link.timestamp + 2))

        case let .scroll(until):
            intervals.append(interval)
            let speed = 10 * view.bounds.height
            let before = view.scrollOffset.y
            // By distance on screen, as the wheel scrolls: in wrapped
            // text that is rows, however long the lines are.
            view.scroll(by: CGPoint(x: 0, y: direction * speed * CGFloat(elapsed)))
            if elapsed > 0, view.scrollOffset.y == before {
                // The end of the text: back the other way.
                direction = -direction
            }
            guard link.timestamp >= until else { return }
            report.scroll = finishPhase()
            begin(.jump(remaining: 150))

        case let .jump(remaining):
            intervals.append(interval)
            // A line, and a place part way through it: in wrapped text
            // one of its rows.
            let place = CGFloat(random(below: max(report.lines, 1) * 1024)) / 1024
            view.scrollOffset.y = view.textOrigin.y + place * view.lineHeight
            if remaining > 1 {
                step = .jump(remaining: remaining - 1)
            } else {
                report.jump = finishPhase()
                // Type in the middle of the file, unless told where.
                _ = try? view.document.setCursor(typeAt ?? TextPosition(line: report.lines / 2, column: 0))
                view.documentDidChangeElsewhere()
                view.displayIfNeeded()
                begin(.typing(remaining: 150))
            }

        case let .typing(remaining):
            let started = DispatchTime.now().uptimeNanoseconds
            view.insertText("x", replacementRange: NSRange(location: NSNotFound, length: 0))
            view.displayIfNeeded()
            keySamples.append(Double(DispatchTime.now().uptimeNanoseconds - started) / 1_000_000)
            if remaining > 1 {
                step = .typing(remaining: remaining - 1)
            } else {
                report.keyToDrawMs = SampleSummary(keySamples)
                step = .done
            }

        case .done:
            link.invalidate()
            self.link = nil
            view.onDraw = nil
            completion(report)
        }
    }

    private func begin(_ next: Step) {
        intervals.removeAll(keepingCapacity: true)
        draws.removeAll(keepingCapacity: true)
        step = next
    }

    private func finishPhase() -> Phase {
        let dropLimit = report.frameBudgetMs * 1.5
        return Phase(
            frames: intervals.count,
            droppedFrames: intervals.count(where: { $0 > dropLimit }),
            drawsOverBudget: draws.count(where: { $0 > report.frameBudgetMs }),
            drawMs: SampleSummary(draws)
        )
    }

    /// A fixed sequence, so every run jumps to the same places.
    private func random(below bound: UInt64) -> UInt64 {
        seed ^= seed << 13
        seed ^= seed >> 7
        seed ^= seed << 17
        return seed % bound
    }
}
