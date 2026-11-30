// M0 spike (docs/spikes/quick-look.md): the smallest Quick Look preview
// extension that answers three questions. Does macOS load it when it is
// signed ad hoc? For which file types? Can it hand a file to the app?
//
// It shows the text in a plain system text view. M6 replaces this with
// drift's own highlighter and renderer, and removes the SpikeProbe calls.

import Cocoa
import DriftCore
import QuickLookUI

/// The view the preview lives in. It asks for keyboard focus so the spike
/// can tell whether a preview ever receives key presses.
final class PreviewRootView: NSView {
    var onKey: ((NSEvent) -> Bool)?

    override var acceptsFirstResponder: Bool { true }

    override func keyDown(with event: NSEvent) {
        if onKey?(event) != true { super.keyDown(with: event) }
    }
}

@objc(DriftPreviewViewController)
final class PreviewViewController: NSViewController, QLPreviewingController {
    private let textView = NSTextView()
    private let header = NSTextField(labelWithString: "")
    private var fileURL: URL?

    override func loadView() {
        let root = PreviewRootView(frame: NSRect(x: 0, y: 0, width: 900, height: 640))
        root.onKey = { [weak self] event in self?.handleKey(event) ?? false }

        header.font = .monospacedSystemFont(ofSize: 11, weight: .medium)
        header.textColor = .secondaryLabelColor

        let edit = NSButton(title: "Edit in drift", target: self, action: #selector(editInDrift(_:)))
        edit.bezelStyle = .rounded
        edit.keyEquivalent = "\r"

        let bar = NSStackView(views: [header, NSView(), edit])
        bar.orientation = .horizontal
        bar.edgeInsets = NSEdgeInsets(top: 6, left: 12, bottom: 6, right: 12)

        textView.isEditable = false
        textView.isSelectable = true
        textView.font = NSFont(name: "JetBrainsMono NF", size: 13) ?? .monospacedSystemFont(ofSize: 13, weight: .regular)
        textView.textContainerInset = NSSize(width: 12, height: 10)
        textView.autoresizingMask = [.width]
        let scroll = NSScrollView()
        scroll.hasVerticalScroller = true
        scroll.documentView = textView

        let stack = NSStackView(views: [bar, scroll])
        stack.orientation = .vertical
        stack.spacing = 0
        stack.translatesAutoresizingMaskIntoConstraints = false
        root.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: root.topAnchor),
            stack.bottomAnchor.constraint(equalTo: root.bottomAnchor),
            stack.leadingAnchor.constraint(equalTo: root.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: root.trailingAnchor),
        ])
        view = root
        SpikeProbe.emit("ql", "loadView")
    }

    func preparePreviewOfFile(at url: URL, completionHandler handler: @escaping (Error?) -> Void) {
        let start = DispatchTime.now().uptimeNanoseconds
        fileURL = url
        // Only files in a folder named ql-test (the spike's fixtures) have
        // their names reported; anything else reports extension and type.
        let isFixture = url.deletingLastPathComponent().lastPathComponent == "ql-test"
        let name = isFixture ? url.lastPathComponent : "(redacted)"
        SpikeProbe.enabled = isFixture
        do {
            let data = try Data(contentsOf: url, options: .mappedIfSafe)
            // Enough to prove the point; M6 streams large files.
            let text = String(decoding: data.prefix(1_000_000), as: UTF8.self)
            let type = (try? url.resourceValues(forKeys: [.contentTypeKey]))?.contentType?.identifier ?? "unknown"
            _ = view // The host may ask for the preview before the view.
            textView.string = text
            header.stringValue = "\(url.lastPathComponent)  -  \(type)  -  drift preview"
            let ms = Double(DispatchTime.now().uptimeNanoseconds - start) / 1_000_000
            SpikeProbe.emit("ql", "preview name=\(name) type=\(type) bytes=\(data.count) ms=\(String(format: "%.2f", ms))")
            handler(nil)
            // ql-handoff.* triggers the hand-off unattended, so the spike
            // can time it without a click.
            if isFixture, url.deletingPathExtension().lastPathComponent == "ql-handoff" {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self] in self?.editInDrift(nil) }
            }
        } catch {
            SpikeProbe.emit("ql", "preview-failed name=\(name) error=\(error.localizedDescription)")
            handler(error)
        }
    }

    override func viewDidAppear() {
        super.viewDidAppear()
        let became = view.window?.makeFirstResponder(view) ?? false
        SpikeProbe.emit("ql", "appeared firstResponder=\(became)")
    }

    private func handleKey(_ event: NSEvent) -> Bool {
        let chars = event.charactersIgnoringModifiers ?? ""
        SpikeProbe.emit("ql", "key chars=\(chars) code=\(event.keyCode)")
        if chars == "e" {
            editInDrift(nil)
            return true
        }
        return false
    }

    /// Hands the file to the drift app. The sandbox refuses to open URLs
    /// from a preview extension (measured in the spike), so the request goes
    /// out as a distributed notification that the running app listens for.
    @objc private func editInDrift(_: Any?) {
        guard let fileURL, let url = QuickEditRequest.url(forPath: fileURL.path) else { return }
        SpikeProbe.emit("ql", "handoff sending")
        let opened = NSWorkspace.shared.open(url)
        SpikeProbe.emit("ql", "handoff NSWorkspace.open returned \(opened)")
        DistributedNotificationCenter.default().postNotificationName(
            QuickEditRequest.notificationName, object: url.absoluteString, userInfo: nil, deliverImmediately: true
        )
        SpikeProbe.emit("ql", "handoff notification posted")
    }
}
