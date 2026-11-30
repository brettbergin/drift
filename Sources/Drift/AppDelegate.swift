import AppKit
import DriftCore
import DriftUI

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    private var mainWindow: MainWindowController?
    private var quickEdits: [QuickEditPlaceholder] = []
    private var quickEditObserver: NSObjectProtocol?

    func applicationDidFinishLaunching(_: Notification) {
        // Nothing else may call the engine until this passes.
        do {
            try Engine.requireCompatibleABI()
        } catch {
            fail("drift: the engine in this build does not match the app (\(error)). Rebuild with make.")
        }
        SpikeProbe.enabled = ProcessInfo.processInfo.environment["DRIFT_SPIKE_PROBE"] == "1"

        NSApp.mainMenu = MainMenu.build()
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

        // M0 spike: `Drift --spike-render <file> [--report <json>]` opens
        // the render spike instead of the main window. With --report it
        // runs the benchmark and exits.
        let arguments = CommandLine.arguments
        if let flag = arguments.firstIndex(of: "--spike-render"), flag + 1 < arguments.count {
            let report = arguments.firstIndex(of: "--report").flatMap { $0 + 1 < arguments.count ? arguments[$0 + 1] : nil }
            RenderSpike.run(path: arguments[flag + 1], reportPath: report)
            return
        }

        let window = MainWindowController()
        mainWindow = window
        window.showWindow(nil)
        NSApp.activate()
        listenForQuickEditRequests()
        SpikeProbe.emit("app", "launched")

        // After an update, tell the helper this version started: it is
        // waiting to decide between keeping it and rolling back.
        if let health = option("--confirm-update"),
           let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String {
            try? Data(version.utf8).write(to: URL(fileURLWithPath: health), options: .atomic)
        }

        if CommandLine.arguments.contains("--smoke") {
            // One turn of the run loop, so the window is really on screen.
            DispatchQueue.main.async { [self] in runSmokeCheck() }
        }
    }

    func applicationShouldTerminateAfterLastWindowClosed(_: NSApplication) -> Bool {
        true
    }

    /// `drift://quick-edit?path=...` opened by any process.
    func application(_: NSApplication, open urls: [URL]) {
        for url in urls { openQuickEdit(url, route: "url") }
    }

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
    /// anything, and all it does is show that file.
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
        let panel = QuickEditPlaceholder(path: request.path)
        quickEdits.append(panel)
        panel.showWindow(nil)
        NSApp.activate()
        SpikeProbe.emit("app", "handoff window shown")
    }

    /// `make smoke`: the window is up, is glass, and shows the version the
    /// engine reports. Prints one line and exits 0, or says what is wrong
    /// and exits 1.
    private func runSmokeCheck() {
        guard let controller = mainWindow, let window = controller.window else {
            fail("smoke: no main window")
        }
        guard window.isVisible else { fail("smoke: the main window is not visible") }
        guard window.contentView === controller.glass, !window.isOpaque else {
            fail("smoke: the window is not glass")
        }
        let engine = Engine.version
        guard !engine.isEmpty, controller.engineLabel.stringValue == "engine \(engine)" else {
            fail("smoke: the window shows \"\(controller.engineLabel.stringValue)\", the engine reports \"\(engine)\"")
        }
        let bundle = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "unbundled"
        let size = window.frame.size
        print("drift \(bundle) engine \(engine) abi \(Engine.linkedABI) window \(Int(size.width))x\(Int(size.height)) ok")
        exit(0)
    }

    private func fail(_ message: String) -> Never {
        FileHandle.standardError.write(Data((message + "\n").utf8))
        exit(1)
    }
}
