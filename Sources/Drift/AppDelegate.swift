import AppKit
import DriftCore
import DriftUI

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    private var mainWindow: MainWindowController?

    func applicationDidFinishLaunching(_: Notification) {
        // Nothing else may call the engine until this passes.
        do {
            try Engine.requireCompatibleABI()
        } catch {
            fail("drift: the engine in this build does not match the app (\(error)). Rebuild with make.")
        }

        NSApp.mainMenu = MainMenu.build()
        let window = MainWindowController()
        mainWindow = window
        window.showWindow(nil)
        NSApp.activate()

        if CommandLine.arguments.contains("--smoke") {
            // One turn of the run loop, so the window is really on screen.
            DispatchQueue.main.async { [self] in runSmokeCheck() }
        }
    }

    func applicationShouldTerminateAfterLastWindowClosed(_: NSApplication) -> Bool {
        true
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
