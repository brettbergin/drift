import AppKit
import DriftCore

/// Large files, which the engine opens behind the window: the tab and
/// the file's first lines are up at once, and the window asks now and
/// then how the reading is getting on, draws that as a thin bar along
/// the top of each pane on the file, and takes the whole text in when
/// it is there, leaving every pane where it was.
extension EditorWindowController {
    /// What the status line says of a file being read starts with this.
    private static let loadingSaid = "Loading "

    /// Whether any of the window's tabs is a file still being read.
    public var isLoading: Bool {
        tabs.contains { $0.info?.loading != nil }
    }

    /// Looks for tabs whose files are still being read, shows how far
    /// each has got, and starts asking after them. Called whenever a
    /// tab may have been added; it does nothing when none is loading.
    func watchLoading() {
        guard isLoading else { return }
        showLoading()
        guard loadTimer == nil else { return }
        loadTimer = Timer.scheduledTimer(withTimeInterval: 0.05, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.pollLoading() }
        }
    }

    /// Stops asking, for a window that is going away. Each load goes
    /// on, or is called off, with its document.
    func stopWatchingLoading() {
        loadTimer?.invalidate()
        loadTimer = nil
    }

    /// Asks the engine how each file still being read is getting on.
    /// One that has been read is taken in whole: its panes keep their
    /// carets and stay scrolled where they were, and can be typed in.
    /// What the timer does; a test calls it rather than wait.
    public func pollLoading() {
        var arrived: [DocumentID] = []
        var failed: [String] = []
        for tab in tabs where tab.info?.loading != nil {
            guard let load = try? tab.document.loadProgress() else { continue }
            tab.info = load.info
            // Read, or taken in already by another window on the same
            // document: either way the text is other than it was.
            if !load.loading { arrived.append(tab.id) }
            if let why = load.failed { failed.append("\(load.info.name) could not be read: \(why)") }
        }
        showLoading()
        if !isLoading { stopWatchingLoading() }
        if !arrived.isEmpty {
            documentsWereReloaded(arrived)
            onStateChange?()
        }
        if let failed = failed.first { say(failed) }
    }

    /// Draws how far each loading file has got in every pane view on
    /// it, and says it in the status line.
    private func showLoading() {
        var fractions: [DocumentID: Double] = [:]
        var said: [String] = []
        for tab in tabs {
            guard let loading = tab.info?.loading else { continue }
            fractions[tab.id] = loading.fraction
            said.append("\(Self.loadingSaid)\(tab.info?.name ?? "file") \(Int(loading.fraction * 100))%")
        }
        for views in paneViews.values {
            for (id, view) in views { view.loadProgress = fractions[id] }
        }
        let before = underWay.filter { $0.hasPrefix(Self.loadingSaid) }
        guard before != said else { return }
        underWay.removeAll { $0.hasPrefix(Self.loadingSaid) }
        underWay.append(contentsOf: said)
        refresh()
    }
}
