import AppKit
import DriftCore
import DriftUI

/// The app's half of self-update: it gives the model (DriftCore) a
/// network, a place to unpack, and the helper to hand over to, and puts
/// what the model says in front of the user. The decisions are the
/// model's; nothing here is one.
@MainActor
final class UpdateController {
    /// What this build is and where it would update from. Nil for a
    /// build that carries no feed or key, and for one not run from an
    /// app bundle.
    struct Build {
        let source: UpdateSource
        let installed: SemanticVersion
        let app: URL
        let bundleID: String

        static func current() -> Build? {
            let info = Bundle.main.infoDictionary
            guard let source = UpdateSource(info: info),
                  let installed = (info?["CFBundleShortVersionString"] as? String).flatMap({ SemanticVersion($0) }),
                  let bundleID = Bundle.main.bundleIdentifier, Bundle.main.bundleURL.pathExtension == "app"
            else { return nil }
            return Build(source: source, installed: installed, app: Bundle.main.bundleURL, bundleID: bundleID)
        }
    }

    /// The helper an install started, so that a quit that is called off
    /// can call it off too.
    private final class Helper: @unchecked Sendable {
        private let lock = NSLock()
        private var process: Process?
        private var folder: URL?

        func started(_ process: Process, in folder: URL) {
            lock.withLock {
                self.process = process
                self.folder = folder
            }
        }

        func callOff() {
            let (process, folder) = lock.withLock { () -> (Process?, URL?) in
                defer {
                    self.process = nil
                    self.folder = nil
                }
                return (self.process, self.folder)
            }
            process?.terminate()
            if let folder { try? FileManager.default.removeItem(at: folder) }
        }
    }

    private let build: Build?
    private let model: UpdateModel?
    private let record: UpdateRecord?
    private let helper = Helper()
    private var timer: Timer?

    /// Whether drift asks by itself (`updates.check`).
    var asksByItself = true

    /// How long drift waits between the times it asks by itself, in
    /// seconds (`updates.interval_minutes`).
    var interval: TimeInterval = UpdateSchedule.interval

    /// The words for the button in every window changed.
    var onChange: (() -> Void)?

    /// `stateFolder` is where the session is kept; the time of the last
    /// check and the helper's report go beside it.
    init(sessionFile: URL?) {
        build = Build.current()
        record = sessionFile.map { UpdateRecord(besideSession: $0) }
        if let build {
            let result = (sessionFile?.deletingLastPathComponent() ?? build.app.deletingLastPathComponent())
                .appendingPathComponent("update-result")
            model = Self.model(for: build, result: result, helper: helper)
        } else {
            model = nil
        }
        model?.onChange = { [weak self] _ in self?.onChange?() }
        // The bar and the percent on the button, as the download comes.
        model?.onProgress = { [weak self] _ in self?.onChange?() }
    }

    /// A model wired to the network, the scratch folder, and the helper.
    private static func model(for build: Build, result: URL, helper: Helper) -> UpdateModel {
        var client = UpdateClient(
            feed: build.source.feed,
            // Only a GitHub feed has a use for the token.
            token: { if case .github = build.source.feed { UpdateToken.read() } else { nil } }(),
            transport: URLSessionUpdateTransport()
        )
        client.allowsFileURLs = build.source.allowsFileURLs
        let (app, bundleID) = (build.app, build.bundleID)
        let pid = ProcessInfo.processInfo.processIdentifier
        return UpdateModel(installed: build.installed, publicKey: build.source.publicKey, client: client) { archive, version throws(UpdateError) in
            let staged = try UpdateStaging.stage(archive: archive, version: version, over: app, bundleID: bundleID)
            let process = Process()
            process.executableURL = staged.helper
            process.arguments = staged.helperArguments(pid: pid, app: app, version: version, result: result)
            do {
                try process.run()
            } catch {
                try? FileManager.default.removeItem(at: staged.folder)
                throw .cannotStage("the helper did not start (\(error.localizedDescription))")
            }
            helper.started(process, in: staged.folder)
        }
    }

    /// What every window's button says, and the sheet behind it. Nil
    /// when there is nothing to offer.
    var notice: UpdateNotice? {
        guard let model else { return nil }
        return UpdateNotice(model.state, installed: model.installed, download: model.download)
    }

    /// Clears out what an unfinished update left, asks the feed if a day
    /// has passed, and keeps asking while drift runs.
    func start() {
        guard let build, model != nil else { return }
        UpdateLeftovers.clean(beside: build.app, now: Date())
        checkIfDue()
        // Looked at every minute, so that a drift left running asks as
        // often as the settings say, and one that slept asks soon after
        // it wakes. Looking is only a comparison of two times.
        timer = Timer.scheduledTimer(withTimeInterval: 60, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.checkIfDue() }
        }
    }

    private func checkIfDue() {
        guard asksByItself, let model else { return }
        Task { @MainActor in
            let now = Date()
            if await model.checkIfDue(lastChecked: record?.lastChecked, now: now, interval: interval) {
                record?.lastChecked = now
            }
        }
    }

    /// drift > Check for Updates: asks now, and says what came of it.
    func checkNow(over window: NSWindow?) {
        guard let model else {
            show(.notSetUp, over: window)
            return
        }
        Task { @MainActor in
            if await model.check(quietly: false) {
                record?.lastChecked = Date()
            }
            show(UpdateNotice(model.state, installed: model.installed) ?? .upToDate(installed: model.installed), over: window)
        }
    }

    /// The button in a window's status line was pressed: a newer
    /// release is installed at once, anything else is shown.
    func present(over window: NSWindow?) {
        guard let notice else { return }
        switch notice.press {
        case .install: perform(.install, over: window)
        case .show: show(notice, over: window)
        }
    }

    /// Puts `notice` up, as a sheet on `window` if there is one, and
    /// does what the user picks.
    private func show(_ notice: UpdateNotice, over window: NSWindow?) {
        let alert = NSAlert()
        alert.messageText = notice.title
        alert.informativeText = notice.detail
        if !notice.notes.isEmpty {
            alert.accessoryView = Self.notesView(notice.notes)
        }
        if let action = notice.action {
            alert.addButton(withTitle: action.title)
            alert.addButton(withTitle: action == .install ? "Later" : "Close")
        } else {
            alert.addButton(withTitle: "OK")
        }
        let chosen: (NSApplication.ModalResponse) -> Void = { [weak self] response in
            guard response == .alertFirstButtonReturn, let action = notice.action else { return }
            self?.perform(action, over: window)
        }
        if let window, window.isVisible {
            alert.beginSheetModal(for: window, completionHandler: chosen)
        } else {
            chosen(alert.runModal())
        }
    }

    /// The tallest the notes box grows before it scrolls. Long notes
    /// once made the sheet taller than the screen, and its buttons could
    /// not be reached.
    static let notesMaxHeight: CGFloat = 240

    /// A release's notes in a box that scrolls past `notesMaxHeight`.
    static func notesView(_ notes: String) -> NSView {
        let width: CGFloat = 360
        let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: width, height: notesMaxHeight))
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.borderType = .bezelBorder
        let size = scroll.contentSize
        let text = NSTextView(frame: NSRect(origin: .zero, size: size))
        text.isEditable = false
        text.isSelectable = true
        text.drawsBackground = false
        text.font = NSFont.systemFont(ofSize: NSFont.smallSystemFontSize)
        text.textContainerInset = NSSize(width: 4, height: 4)
        text.isVerticallyResizable = true
        text.isHorizontallyResizable = false
        text.autoresizingMask = [.width]
        text.textContainer?.containerSize = NSSize(width: size.width, height: .greatestFiniteMagnitude)
        text.textContainer?.widthTracksTextView = true
        text.string = notes
        scroll.documentView = text
        // Short notes get a short box.
        if let container = text.textContainer, let layout = text.layoutManager {
            layout.ensureLayout(for: container)
            let used = layout.usedRect(for: container).height + text.textContainerInset.height * 2 + 4
            scroll.frame.size.height = min(notesMaxHeight, max(40, ceil(used)))
        }
        return scroll
    }

    private func perform(_ action: UpdateNotice.Action, over window: NSWindow?) {
        guard let model else { return }
        switch action {
        case .checkAgain:
            checkNow(over: window)
        case .install:
            Task { @MainActor in
                await model.install()
                // The helper is waiting for drift to go.
                if case .installing = model.state {
                    NSApp.terminate(nil)
                } else {
                    present(over: window)
                }
            }
        }
    }

    /// The quit an install ends with was cancelled (unsaved changes, and
    /// Cancel). Nothing is installed, and the offer stands.
    func quitWasCalledOff() {
        guard let model, case .installing = model.state else { return }
        helper.callOff()
        model.installWasCalledOff()
    }

    /// What the helper said when it started this drift: the update it
    /// tried did not take.
    func report(launchOptions options: [String]) {
        if options.contains("--update-rolled-back") {
            DriftLog.problem("the new version did not start; this one was put back", category: "update")
            show(UpdateNotice(
                label: "", title: "The update was undone",
                detail: "The new version did not start, so drift put this one back.", action: nil
            ), over: nil)
        } else if options.contains("--update-failed") {
            DriftLog.problem("the update could not be installed; this version is unchanged", category: "update")
            show(UpdateNotice(
                label: "", title: "The update could not be installed", detail: "This version of drift is unchanged.", action: nil
            ), over: nil)
        }
    }

    /// `Drift --update-now [--update-result <file>]`: checks, and if
    /// there is a newer release installs it, with no window and no
    /// questions. For scripts (`Scripts/check-update.sh`). It uses the
    /// feed and the key this build carries, like the button.
    ///
    /// Exit 0: handed to the helper. 10: up to date. 20: refused or
    /// failed, and why is printed. 25: this build does not update.
    static func runNow(resultFile: String?) {
        func stop(_ message: String, _ code: Int32) -> Never {
            print("update: \(message)")
            exit(code)
        }
        guard let build = Build.current() else { stop("this build was not set up to update itself", 25) }
        let result = resultFile.map { URL(fileURLWithPath: $0) }
            ?? build.app.deletingLastPathComponent().appendingPathComponent(".drift-update-result")
        let model = model(for: build, result: result, helper: Helper())
        Task { @MainActor in
            await model.check(quietly: false)
            if case .upToDate = model.state { stop("up to date (installed \(build.installed))", 10) }
            await model.install()
            switch model.state {
            case .installing(let version): stop("installing \(version) over \(build.installed)", 0)
            case .failed(let why): stop(why, 20)
            default: stop("nothing happened", 20)
            }
        }
    }
}
