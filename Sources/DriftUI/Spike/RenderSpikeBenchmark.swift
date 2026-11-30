// M0 spike (docs/spikes/render.md): drives RenderSpikeView from the display
// link and records what each frame cost. Phases, in order:
//
//   settle   wait for the first draw and for line indexing to finish
//   slow     smooth scroll, about 100 lines a second (mostly cached lines)
//   fast     smooth scroll, about ten screens a second
//   jump     a random place in the file every frame (nothing is cached)
//   typing   one character inserted per frame, drawn synchronously
//
// It writes a JSON report and calls back. M1 turns the useful parts into
// benchmarks that `make check` runs against the budgets in the plan.

import AppKit
import DriftCore
import QuartzCore

@MainActor
public final class RenderSpikeBenchmark: NSObject {
    public struct Phase: Codable, Sendable {
        public var frames: Int
        /// Frames whose interval was more than 1.5 display periods.
        public var droppedFrames: Int
        /// Frames whose draw alone took longer than one display period, so
        /// they reached the screen a refresh late even if none was skipped.
        public var drawsOverBudget: Int
        public var frameIntervalMs: SampleSummary?
        public var drawMs: SampleSummary?
        /// Lines shaped with CoreText per frame, on average.
        public var shapedLinesPerFrame: Double
    }

    public struct Report: Codable, Sendable {
        public var file: String
        public var bytes: UInt64
        public var lines: UInt64
        public var refreshHz: Int
        public var frameBudgetMs: Double
        public var linesPerScreen: Int
        /// The engine call that maps the file and starts indexing.
        public var openMs: Double
        /// From before that call until the first frame is drawn.
        public var firstDrawMs: Double
        /// From before that call until every line is indexed (to the frame).
        public var indexMs: Double
        public var scrollSlow: Phase?
        public var scrollFast: Phase?
        public var jump: Phase?
        /// From before the insert until its frame has been drawn.
        public var keyToDrawMs: SampleSummary?
    }

    private enum Step {
        case settle
        case scroll(pointsPerSecond: CGFloat, until: CFTimeInterval, slow: Bool)
        case jump(remaining: Int)
        case typing(remaining: Int)
        case done
    }

    private let view: RenderSpikeView
    private let openedAt: UInt64
    private let completion: (Report) -> Void
    private var report: Report
    private var link: CADisplayLink?
    private var step = Step.settle
    private var lastTimestamp: CFTimeInterval = 0
    private var intervals: [Double] = []
    private var keySamples: [Double] = []
    private var seed: UInt64 = 0x9E37_79B9_7F4A_7C15
    private var direction: CGFloat = 1

    /// `openedAt` and `openMs` come from whoever opened the file, so the
    /// report can count from before the engine call.
    public init(
        view: RenderSpikeView, file: String, bytes: UInt64, openedAt: UInt64, openMs: Double,
        completion: @escaping (Report) -> Void
    ) {
        self.view = view
        self.openedAt = openedAt
        self.completion = completion
        let hz = view.window?.screen?.maximumFramesPerSecond ?? NSScreen.main?.maximumFramesPerSecond ?? 60
        report = Report(
            file: file, bytes: bytes, lines: 0, refreshHz: hz, frameBudgetMs: 1000 / Double(hz),
            linesPerScreen: view.linesPerScreen, openMs: openMs, firstDrawMs: 0, indexMs: 0
        )
    }

    public func start() {
        let link = view.displayLink(target: self, selector: #selector(tick(_:)))
        let hz = Float(report.refreshHz)
        link.preferredFrameRateRange = CAFrameRateRange(minimum: hz, maximum: hz, preferred: hz)
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    private func sinceOpenMs() -> Double {
        Double(DispatchTime.now().uptimeNanoseconds - openedAt) / 1_000_000
    }

    @objc private func tick(_ link: CADisplayLink) {
        let interval = lastTimestamp == 0 ? 0 : (link.timestamp - lastTimestamp) * 1000
        let elapsed = lastTimestamp == 0 ? 0 : link.timestamp - lastTimestamp
        lastTimestamp = link.timestamp

        switch step {
        case .settle:
            if report.firstDrawMs == 0, view.drawCount > 0 {
                report.firstDrawMs = sinceOpenMs()
            }
            guard view.drawCount > 0, view.isIndexed else {
                view.needsDisplay = true
                return
            }
            report.indexMs = sinceOpenMs()
            report.lines = view.lineCount
            begin(.scroll(pointsPerSecond: 100 * view.lineHeight, until: link.timestamp + 4, slow: true))

        case let .scroll(pointsPerSecond, until, slow):
            intervals.append(interval)
            var next = view.scrollY + direction * pointsPerSecond * CGFloat(elapsed)
            // Short files: bounce between the ends.
            if next >= view.maxScrollY {
                next = view.maxScrollY
                direction = -1
            } else if next <= 0 {
                next = 0
                direction = 1
            }
            view.scrollY = next
            guard link.timestamp >= until else { return }
            let phase = finishPhase()
            if slow {
                report.scrollSlow = phase
                let screens = 10 * CGFloat(view.linesPerScreen) * view.lineHeight
                begin(.scroll(pointsPerSecond: screens, until: link.timestamp + 4, slow: false))
            } else {
                report.scrollFast = phase
                begin(.jump(remaining: 300))
            }

        case let .jump(remaining):
            intervals.append(interval)
            view.scrollY = CGFloat(random(below: max(view.lineCount, 1))) * view.lineHeight
            if remaining > 1 {
                step = .jump(remaining: remaining - 1)
            } else {
                report.jump = finishPhase()
                // Type on a line in the middle of the screen.
                view.scrollY = min(view.maxScrollY, CGFloat(view.lineCount / 2) * view.lineHeight)
                view.displayIfNeeded()
                view.placeCaret(line: view.firstVisibleLine + UInt64(view.linesPerScreen / 2))
                view.displayIfNeeded()
                begin(.typing(remaining: 300))
            }

        case let .typing(remaining):
            let started = DispatchTime.now().uptimeNanoseconds
            view.type("x")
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
            completion(report)
        }
    }

    private func begin(_ next: Step) {
        intervals.removeAll(keepingCapacity: true)
        _ = view.takeSamples()
        view.recording = true
        step = next
    }

    private func finishPhase() -> Phase {
        view.recording = false
        let samples = view.takeSamples()
        let dropLimit = report.frameBudgetMs * 1.5
        let frames = intervals.count
        return Phase(
            frames: frames,
            droppedFrames: intervals.count(where: { $0 > dropLimit }),
            drawsOverBudget: samples.drawMs.count(where: { $0 > report.frameBudgetMs }),
            frameIntervalMs: SampleSummary(intervals),
            drawMs: SampleSummary(samples.drawMs),
            shapedLinesPerFrame: frames == 0 ? 0 : Double(samples.shaped) / Double(frames)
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

/// Opens the spike's window on a file and, when `reportPath` is given, runs
/// the benchmark, writes the report there, and exits.
@MainActor
public enum RenderSpike {
    private static var window: NSWindow?
    private static var benchmark: RenderSpikeBenchmark?

    public static func run(path: String, reportPath: String?) {
        let frame = NSRect(x: 0, y: 0, width: 1400, height: 900)
        let opened = DispatchTime.now().uptimeNanoseconds
        guard let view = RenderSpikeView(path: path, frame: frame) else {
            FileHandle.standardError.write(Data("render spike: cannot open \(path)\n".utf8))
            exit(1)
        }
        let openMs = Double(DispatchTime.now().uptimeNanoseconds - opened) / 1_000_000

        let window = NSWindow(
            contentRect: frame,
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered, defer: false
        )
        window.title = "drift render spike"
        window.titlebarAppearsTransparent = true
        window.isOpaque = false
        window.backgroundColor = .clear
        window.isReleasedWhenClosed = false
        let glass = NSVisualEffectView(frame: frame)
        glass.material = .hudWindow
        glass.blendingMode = .behindWindow
        glass.state = .active
        view.autoresizingMask = [.width, .height]
        glass.addSubview(view)
        window.contentView = glass
        window.center()
        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(view)
        NSApp.activate()
        self.window = window

        guard let reportPath else { return }
        let bytes = (try? FileManager.default.attributesOfItem(atPath: path)[.size] as? UInt64) ?? 0
        let benchmark = RenderSpikeBenchmark(
            view: view, file: (path as NSString).lastPathComponent, bytes: bytes, openedAt: opened, openMs: openMs
        ) { report in
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
            do {
                try encoder.encode(report).write(to: URL(fileURLWithPath: reportPath))
            } catch {
                FileHandle.standardError.write(Data("render spike: cannot write \(reportPath): \(error)\n".utf8))
                exit(1)
            }
            print("render spike: \(report.file) done, report at \(reportPath)")
            exit(0)
        }
        self.benchmark = benchmark
        benchmark.start()
    }
}
