import AppKit
import DriftCore
import DriftUI

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    /// The one engine every window's document lives in.
    private var session: EngineSession?
    private var editors: [EditorWindowController] = []
    /// Files asked for before launch finished (Finder, `drift <file>`).
    private var pendingFiles: [String] = []
    private var launched = false
    private var quickEditObserver: NSObjectProtocol?
    /// Where the open files and their windows are remembered between
    /// runs. Nil when this run must not touch it (the smoke check).
    private var sessionStore: SessionStore?
    private var sessionSave: Timer?
    /// The look every window uses, from the Ghostty config.
    private var theme = EditorTheme.standard
    private var appearanceObserver: NSKeyValueObservation?

    func applicationDidFinishLaunching(_: Notification) {
        let options = CommandLine.arguments
        func option(_ flag: String) -> String? {
            options.firstIndex(of: flag).flatMap { $0 + 1 < options.count ? options[$0 + 1] : nil }
        }

        // M0 spike (docs/spikes/update.md). A release stamped as broken
        // stands in for a version that cannot start.
        if Bundle.main.infoDictionary?["DriftSpikeFailOnLaunch"] as? Bool == true {
            fail("drift: this build is marked as failing on launch (update spike)")
        }
        if let feed = option("--update-from").flatMap(URL.init(string:)), let key = option("--update-key") {
            UpdateSpike.run(feed: feed, publicKey: key, resultFile: option("--update-result"))
        }

        // Nothing else may call the engine until this succeeds: it checks
        // that the engine linked into this build is the one the app expects.
        do {
            session = try EngineSession()
        } catch {
            fail("drift: the engine in this build does not match the app (\(error)). Rebuild with make.")
        }
        SpikeProbe.enabled = ProcessInfo.processInfo.environment["DRIFT_SPIKE_PROBE"] == "1"
        NSApp.mainMenu = MainMenu.build()
        theme = .fromGhosttyConfig()
        // Light and dark each have their own scheme.
        appearanceObserver = NSApp.observe(\.effectiveAppearance) { [weak self] _, _ in
            MainActor.assumeIsolated { self?.reloadTheme() }
        }
        launched = true

        if let file = option("--benchmark"), let report = option("--report") {
            runBenchmark(file: file, reportPath: report)
            return
        }
        if !options.contains("--smoke") {
            sessionStore = .standard()
        }
        let files = pendingFiles + Self.filesNamed(in: options)
        pendingFiles = []
        if files.isEmpty {
            // Nothing asked for: carry on where the last run left off.
            for saved in sessionStore?.load()?.restorable().windows ?? [] {
                open(path: saved.path)?.restore(saved)
            }
        }
        for file in files { open(path: file) }
        if editors.isEmpty { newDocument(nil) }
        NSApp.activate()
        listenForQuickEditRequests()
        SpikeProbe.emit("app", "launched")

        // After an update, tell the helper this version started: it is
        // waiting to decide between keeping it and rolling back.
        if let health = option("--confirm-update"),
           let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String {
            try? Data(version.utf8).write(to: URL(fileURLWithPath: health), options: .atomic)
        }

        if options.contains("--smoke") {
            // One turn of the run loop, so the window is really on screen.
            DispatchQueue.main.async { [self] in runSmokeCheck() }
        }
    }

    func applicationShouldTerminateAfterLastWindowClosed(_: NSApplication) -> Bool {
        true
    }

    /// Coming back to drift is when a config edited elsewhere takes effect.
    func applicationDidBecomeActive(_: Notification) {
        guard launched else { return }
        reloadTheme()
    }

    func applicationWillTerminate(_: Notification) {
        saveSession()
    }

    /// Saves the session soon. Carets move constantly; the file is written
    /// at most twice a second.
    private func scheduleSessionSave() {
        guard sessionStore != nil, sessionSave == nil else { return }
        sessionSave = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.saveSession() }
        }
    }

    private func saveSession() {
        sessionSave?.invalidate()
        sessionSave = nil
        guard let sessionStore, launched else { return }
        // Back to front, so restoring in order leaves the same window on top.
        let order = Array(NSApp.orderedWindows.reversed())
        let windows = editors
            .sorted { first, second in
                let a = first.window.flatMap { order.firstIndex(of: $0) } ?? 0
                let b = second.window.flatMap { order.firstIndex(of: $0) } ?? 0
                return a < b
            }
            .compactMap { $0.sessionWindow() }
        do {
            try sessionStore.save(Session(windows: windows))
        } catch {
            FileHandle.standardError.write(Data("drift: could not save the session: \(error)\n".utf8))
        }
    }

    private func reloadTheme() {
        theme = .fromGhosttyConfig()
        for editor in editors { editor.theme = theme }
    }

    /// Quitting asks each window with unsaved changes, in turn. Any Cancel
    /// cancels the quit.
    func applicationShouldTerminate(_: NSApplication) -> NSApplication.TerminateReply {
        for editor in editors {
            guard let window = editor.window else { continue }
            if !editor.windowShouldClose(window) { return .terminateCancel }
        }
        return .terminateNow
    }

    // MARK: Opening

    /// The files named on the command line (`Drift notes.txt`): every
    /// argument that is an existing file and not a flag or a flag's value.
    static func filesNamed(in arguments: [String]) -> [String] {
        let flagsWithValues: Set<String> = [
            "--update-from", "--update-key", "--update-result", "--confirm-update", "--benchmark", "--report",
        ]
        var files: [String] = []
        var skipNext = true // the program's own path
        for argument in arguments {
            if skipNext {
                skipNext = false
                continue
            }
            if argument.hasPrefix("-") {
                // AppKit's own options (-NSSomething value) take a value too.
                skipNext = flagsWithValues.contains(argument) || !argument.hasPrefix("--")
                continue
            }
            var isDirectory: ObjCBool = false
            let path = URL(fileURLWithPath: argument).standardizedFileURL.path
            if FileManager.default.fileExists(atPath: path, isDirectory: &isDirectory), !isDirectory.boolValue {
                files.append(path)
            }
        }
        return files
    }

    /// Files from Finder or `drift <file>`, and `drift://quick-edit?path=`.
    func application(_: NSApplication, open urls: [URL]) {
        for url in urls {
            if url.isFileURL {
                open(path: url.path)
            } else {
                openQuickEdit(url, route: "url")
            }
        }
    }

    @objc func newDocument(_: Any?) {
        guard let session else { return }
        do {
            show(try EditorDocument.untitled(in: session))
        } catch {
            report(error, doing: "create a document")
        }
    }

    /// File > Close when the key window is not an editor (the About
    /// panel): an editor window answers this itself, pane by pane.
    @objc func closePane(_: Any?) {
        NSApp.keyWindow?.performClose(nil)
    }

    @objc func openDocument(_: Any?) {
        let panel = NSOpenPanel()
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = true
        guard panel.runModal() == .OK else { return }
        for url in panel.urls { open(path: url.path) }
    }

    /// Opens the file at `path` in a window, or brings its window forward
    /// if it is already open.
    @discardableResult
    private func open(path: String) -> EditorWindowController? {
        guard launched, let session else {
            pendingFiles.append(path)
            return nil
        }
        do {
            let document = try EditorDocument.open(path: path, in: session)
            if let existing = editors.first(where: { $0.editorDocument.id == document.id }) {
                existing.window?.makeKeyAndOrderFront(nil)
                return existing
            }
            // A new window replaces an untouched empty one, as it does in
            // most editors.
            let blank = editors.count == 1 ? editors.first.flatMap(untouched) : nil
            let controller = show(document)
            blank?.close()
            return controller
        } catch {
            report(error, doing: "open \((path as NSString).lastPathComponent)")
            return nil
        }
    }

    /// `editor` if it shows a never-saved document with nothing in it.
    private func untouched(_ editor: EditorWindowController) -> EditorWindowController? {
        guard let info = try? editor.editorDocument.info(), info.path == nil, !info.dirty, info.length == 0 else { return nil }
        return editor
    }

    @discardableResult
    private func show(_ document: EditorDocument) -> EditorWindowController {
        let controller = EditorWindowController(document: document, theme: theme)
        controller.onClose = { [weak self] closed in
            self?.editors.removeAll { $0 === closed }
            self?.scheduleSessionSave()
        }
        controller.onStateChange = { [weak self] in self?.scheduleSessionSave() }
        if let front = editors.last?.window {
            // Each new window steps down and right from the last.
            controller.window?.setFrameTopLeftPoint(NSPoint(x: front.frame.minX + 28, y: front.frame.maxY - 28))
        }
        editors.append(controller)
        controller.showWindow(nil)
        scheduleSessionSave()
        return controller
    }

    private func report(_ error: any Error, doing what: String) {
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = "drift could not \(what)."
        if case let EngineError.command(_, message) = error {
            alert.informativeText = message
        } else {
            alert.informativeText = "\(error)"
        }
        alert.runModal()
    }

    // MARK: Hand-off from Quick Look

    /// The Quick Look extension cannot open URLs from its sandbox, so it
    /// posts the same request as a distributed notification instead.
    private func listenForQuickEditRequests() {
        quickEditObserver = DistributedNotificationCenter.default().addObserver(
            forName: QuickEditRequest.notificationName, object: nil, queue: .main
        ) { [weak self] note in
            guard let text = note.object as? String, let url = URL(string: text) else { return }
            MainActor.assumeIsolated { self?.openQuickEdit(url, route: "notification") }
        }
    }

    /// Both routes are open to every local process, so only the one shape
    /// QuickEditRequest accepts, naming a regular file that exists, does
    /// anything, and all it does is open that file.
    private func openQuickEdit(_ url: URL, route: String) {
        guard let request = QuickEditRequest(url: url) else {
            SpikeProbe.emit("app", "handoff rejected route=\(route): not a quick-edit request")
            return
        }
        var isDirectory: ObjCBool = false
        guard FileManager.default.fileExists(atPath: request.path, isDirectory: &isDirectory),
              !isDirectory.boolValue
        else {
            SpikeProbe.emit("app", "handoff rejected route=\(route): not an existing file")
            return
        }
        SpikeProbe.emit("app", "handoff received route=\(route)")
        if let controller = open(path: request.path) {
            // Until M6 gives Quick Edit its own window: a small editor.
            controller.window?.setContentSize(NSSize(width: 760, height: 460))
            controller.window?.center()
        }
        NSApp.activate()
        SpikeProbe.emit("app", "handoff window shown")
    }

    // MARK: Benchmark

    private var benchmark: EditorBenchmark?

    /// `Drift --benchmark <file> --report <json>`: opens the file, measures
    /// the editor on it (see EditorBenchmark), writes the report, exits.
    private func runBenchmark(file: String, reportPath: String) {
        guard let session else { fail("benchmark: no engine") }
        let started = DispatchTime.now().uptimeNanoseconds
        let document: EditorDocument
        do {
            document = try EditorDocument.open(path: file, in: session)
        } catch {
            fail("benchmark: cannot open \(file): \(error)")
        }
        let openMs = Double(DispatchTime.now().uptimeNanoseconds - started) / 1_000_000
        // The same size every time, so the numbers compare.
        let controller = EditorWindowController(document: document, theme: theme, contentSize: NSSize(width: 1400, height: 900))
        editors.append(controller)
        controller.showWindow(nil)
        NSApp.activate()
        let info = try? document.info()
        let bytes = (try? FileManager.default.attributesOfItem(atPath: file)[.size] as? UInt64) ?? 0
        let benchmark = EditorBenchmark(
            view: controller.editor, file: (file as NSString).lastPathComponent, bytes: bytes,
            lines: info?.lines ?? 1, startedAt: started, openMs: openMs
        ) { report in
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
            do {
                try encoder.encode(report).write(to: URL(fileURLWithPath: reportPath))
            } catch {
                FileHandle.standardError.write(Data("benchmark: cannot write \(reportPath): \(error)\n".utf8))
                exit(1)
            }
            exit(0)
        }
        self.benchmark = benchmark
        benchmark.start()
    }

    // MARK: Smoke check

    /// `make smoke`: a window is up, it is glass, and text typed into its
    /// editor comes back from the engine. Prints one line and exits 0, or
    /// says what is wrong and exits 1.
    private func runSmokeCheck() {
        guard let controller = editors.first, let window = controller.window else {
            fail("smoke: no editor window")
        }
        guard window.isVisible else { fail("smoke: the editor window is not visible") }
        guard window.contentView === controller.glass, !window.isOpaque else {
            fail("smoke: the window is not glass")
        }
        let typed = "drift \(Engine.version)"
        controller.editor.insertText(typed, replacementRange: NSRange(location: NSNotFound, length: 0))
        let shown = controller.editorDocument.session.withViewport(document: controller.editorDocument.id, firstLine: 0, count: 1) { viewport in
            viewport.line_count > 0
                ? String(decoding: UnsafeBufferPointer(start: viewport.lines[0].text, count: Int(viewport.lines[0].text_len)), as: UTF8.self)
                : ""
        }
        guard shown == typed else {
            fail("smoke: typed \"\(typed)\", the engine holds \"\(shown ?? "nothing")\"")
        }
        guard window.isDocumentEdited else { fail("smoke: the window does not show the document as edited") }
        let bundle = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "unbundled"
        let size = window.frame.size
        print("drift \(bundle) engine \(Engine.version) abi \(Engine.linkedABI) window \(Int(size.width))x\(Int(size.height)) editor ok")
        exit(0)
    }

    private func fail(_ message: String) -> Never {
        FileHandle.standardError.write(Data((message + "\n").utf8))
        exit(1)
    }
}
