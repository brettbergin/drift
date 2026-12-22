import AppKit
import ObjectiveC

/// Keeps the windows a test run makes off the person's screen.
///
/// The tests drive real windows and panels, and the code under test
/// puts them in front as it would in the app. Run by the hundred, and
/// by several runs at once, that fills the screen of whoever is sitting
/// at the machine. In a test process every window is made clear and
/// put beneath the desktop as it is ordered in: it is still visible to
/// AppKit, so what the tests ask of it holds, and nobody sees it.
/// This also includes the smoke, benchmark and disposable updater apps.
public enum TestWindows {
    static func isBackgroundCheck(arguments: [String], updateTest: Bool) -> Bool {
        updateTest || arguments.contains { ["--smoke", "--benchmark", "--benchmark-preview"].contains($0) }
    }

    /// Decide before AppKit can activate the process. Only a test bundle
    /// carries the update marker. Normal relaunches still activate.
    @MainActor public static func prepareLaunch() -> NSApplication.ActivationPolicy {
        guard isTestRun else { return .regular }
        keepOffScreen()
        // Smoke and benchmarks must order real windows into AppKit for
        // layout and typing. A prohibited application cannot do that.
        if Bundle.main.infoDictionary?["DriftUpdateTestFeed"] as? Bool == true { return .prohibited }
        return .accessory
    }

    /// Whether this process is a test run and not the app.
    static let isTestRun: Bool = {
        let name = ProcessInfo.processInfo.processName
        return isBackgroundCheck(arguments: CommandLine.arguments,
                                 updateTest: Bundle.main.infoDictionary?["DriftUpdateTestFeed"] as? Bool == true)
            || name.contains("swiftpm-testing-helper") || name.contains("xctest")
            || NSClassFromString("XCTestCase") != nil
    }()

    /// Call before a window is made. Does its work once, and only in a
    /// test run.
    static func keepOffScreen() {
        _ = installed
    }

    /// Makes one window unseen, in a test run: for a window that can
    /// come on screen without being ordered in, as a panel's parent does.
    @MainActor static func keepOffScreen(_ window: NSWindow?) {
        guard isTestRun else { return }
        window?.drift_unseen()
    }

    private static let installed: Void = {
        guard isTestRun else { return }
        exchange(#selector(NSWindow.order(_:relativeTo:)), #selector(NSWindow.drift_testOrder(_:relativeTo:)))
        exchange(#selector(NSWindow.orderFrontRegardless), #selector(NSWindow.drift_testOrderFrontRegardless))
        exchange(#selector(NSWindow.addChildWindow(_:ordered:)), #selector(NSWindow.drift_testAddChild(_:ordered:)))
    }()

    private static func exchange(_ original: Selector, _ replacement: Selector) {
        guard let from = class_getInstanceMethod(NSWindow.self, original),
              let to = class_getInstanceMethod(NSWindow.self, replacement)
        else { return }
        method_exchangeImplementations(from, to)
    }
}

extension NSWindow {
    fileprivate func drift_unseen() {
        alphaValue = 0
        // Under the desktop, so that no click meant for anything else
        // can land on it. Whether it takes clicks is left as the code
        // under test set it: tests ask about that.
        level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.minimumWindow)))
    }

    @objc fileprivate func drift_testOrder(_ place: NSWindow.OrderingMode, relativeTo other: Int) {
        if place != .out { drift_unseen() }
        // Exchanged: this calls AppKit's own.
        drift_testOrder(place, relativeTo: other)
    }

    /// A child put on screen brings its parent with it, and the parent
    /// is never ordered in by name.
    @objc fileprivate func drift_testAddChild(_ child: NSWindow, ordered place: NSWindow.OrderingMode) {
        drift_unseen()
        child.drift_unseen()
        drift_testAddChild(child, ordered: place)
    }

    @objc fileprivate func drift_testOrderFrontRegardless() {
        drift_unseen()
        drift_testOrderFrontRegardless()
    }
}
