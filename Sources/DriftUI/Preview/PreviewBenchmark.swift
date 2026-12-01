import AppKit
import DriftCore

/// Measures the space-bar preview: how long from being handed a file
/// to its first frame drawn. `make bench` holds it to the plan's limit
/// for a file of a megabyte.
///
/// The first time includes whatever is loaded once in a process: the
/// file's grammar and its queries. That is the time that matters, since
/// Quick Look starts a fresh process for the extension when it likes.
/// This runs in the app, not in the extension's sandbox, which it has
/// no way into; what the sandbox adds is not in these numbers.
@MainActor
public enum PreviewBenchmark {
    public struct Report: Codable, Sendable {
        /// "preview": which kind of report this is.
        public var kind = "preview"
        public var file: String
        public var bytes: Int
        /// The language the preview was shown in, if any.
        public var language: String?
        /// The first preview in this process, in milliseconds.
        public var firstMs: Double
        /// The previews after it.
        public var again: SampleSummary
    }

    /// One preview: the file read, its view made in a window that is
    /// never shown, and its first frame drawn. In milliseconds.
    private static func once(_ url: URL, session: EngineSession, theme: EditorTheme) throws -> (Double, String?) {
        let started = DispatchTime.now().uptimeNanoseconds
        let shown = try FilePreview(contentsOf: url)
        let view = FilePreviewView(session: session, theme: theme)
        view.frame = NSRect(x: 0, y: 0, width: 900, height: 640)
        let window = NSWindow(contentRect: view.frame, styleMask: [.titled], backing: .buffered, defer: true)
        window.contentView = view
        try view.show(shown, of: url)
        if let image = view.bitmapImageRepForCachingDisplay(in: view.bounds) {
            view.cacheDisplay(in: view.bounds, to: image)
        }
        let ms = Double(DispatchTime.now().uptimeNanoseconds - started) / 1_000_000
        let language = try? view.editor?.document.info().language
        // Let go of the document, as the next file in a preview does.
        try? view.editor?.document.close()
        return (ms, language ?? nil)
    }

    /// Previews the file at `url` once, and then `runs` times more.
    public static func measure(
        url: URL, session: EngineSession, theme: EditorTheme = .standard, runs: Int = 20
    ) throws -> Report {
        let bytes = (try? FileManager.default.attributesOfItem(atPath: url.path)[.size] as? Int) ?? 0
        let (first, language) = try once(url, session: session, theme: theme)
        var samples: [Double] = []
        for _ in 0..<max(runs, 1) {
            samples.append(try once(url, session: session, theme: theme).0)
        }
        // There is at least one sample.
        let again = SampleSummary(samples) ?? SampleSummary([first])!
        return Report(file: url.lastPathComponent, bytes: bytes, language: language, firstMs: first, again: again)
    }
}
