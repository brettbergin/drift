// The Quick Look preview extension: what the space bar shows in Finder
// for the files drift's language packs name.
//
// It is `FilePreviewView` (DriftUI) and little else: the file's text in
// a read-only editor view, drawn by the same engine, packs, and
// renderer as the editor. What is here is only what an extension has
// to do for itself: find its packs, read the one file its sandbox lets
// it read, and talk to a running drift.
//
// The sandbox decides the rest (docs/spikes/quick-look.md):
// - It cannot open the app or a URL, so the Edit button posts a
//   notification that a running drift listens for.
// - So the button is shown only once a running drift has answered.
// - It does not get the keyboard: Finder keeps it.

import Cocoa
import DriftCore
import DriftUI
import QuickLookUI

@objc(DriftPreviewViewController)
final class PreviewViewController: NSViewController, QLPreviewingController {
    private var preview: FilePreviewView?
    private var answer: NSObjectProtocol?

    /// The engine could not be started, or its view could not be made:
    /// Quick Look then shows what it would have shown without drift.
    private struct Unavailable: Error {}

    override func loadView() {
        // Something to stand in until `preparePreviewOfFile` has made
        // the real one, and if it cannot.
        view = NSView(frame: NSRect(x: 0, y: 0, width: 900, height: 640))
    }

    /// The preview's view, made once: an engine that knows the packs
    /// of the app this extension is inside.
    private func makePreview() throws -> FilePreviewView {
        if let preview { return preview }
        let session: EngineSession
        do {
            session = try EngineSession()
        } catch {
            DriftLog.problem("the preview could not start the engine: \(error.code)", category: "quicklook")
            throw Unavailable()
        }
        // The packs and their grammars are this extension's own copy,
        // in its own bundle: its sandbox lets it read that, and not the
        // app it is inside (tried: the app's Resources are there to be
        // seen and may not be read). Scripts/bundle.sh puts them here.
        let bundle = Bundle.main
        do {
            let setup = try session.configureSyntax(
                packs: (bundle.resourceURL ?? bundle.bundleURL).appendingPathComponent("packs"),
                grammars: (bundle.privateFrameworksURL ?? bundle.bundleURL).appendingPathComponent("grammars")
            )
            if setup.packs.isEmpty {
                // Still a preview, in the colors any text has.
                DriftLog.problem("the preview found no language packs in its bundle", category: "quicklook")
            }
        } catch {
            DriftLog.problem("the preview could not read the language packs: \(error.code)", category: "quicklook")
        }
        let made = FilePreviewView(session: session)
        made.onEdit = { [weak self] url in self?.handToDrift(url) }
        made.frame = view.bounds
        made.autoresizingMask = [.width, .height]
        view.addSubview(made)
        preview = made
        return made
    }

    func preparePreviewOfFile(at url: URL, completionHandler handler: @escaping (Error?) -> Void) {
        let started = DispatchTime.now().uptimeNanoseconds
        do {
            let shown = try FilePreview(contentsOf: url)
            let preview = try makePreview()
            try preview.show(shown, of: url)
            handler(nil)
            // What was shown and how long it took, for `make logs`:
            // nothing of the file, and not its name.
            let ms = Double(DispatchTime.now().uptimeNanoseconds - started) / 1_000_000
            let language = (try? preview.editor?.document.info().language) ?? nil
            let what = shown.isBinary ? "not text" : (language ?? "plain text")
            DriftLog.note(
                "preview shown: \(what), \(shown.text.utf8.count) bytes, \(String(format: "%.1f", ms)) ms",
                category: "quicklook"
            )
            askWhetherDriftIsThere()
        } catch {
            DriftLog.problem("a preview could not be shown", detail: "\(error)", category: "quicklook")
            handler(error)
        }
    }

    /// Asks a running drift to say it is there, with a word made up for
    /// the question; the Edit button shows when the word comes back.
    private func askWhetherDriftIsThere() {
        let center = DistributedNotificationCenter.default()
        if let answer { center.removeObserver(answer) }
        preview?.canEdit = false
        let word = WaitRequest.makeToken()
        answer = center.addObserver(forName: QuickEditRequest.pongName, object: word, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let preview = self?.preview, !preview.canEdit else { return }
                preview.canEdit = true
                DriftLog.note("preview: drift answered, so the Edit button is there", category: "quicklook")
            }
        }
        center.postNotificationName(QuickEditRequest.pingName, object: word, userInfo: nil, deliverImmediately: true)
    }

    /// Hands the file to drift, which opens it in Quick Edit. The
    /// request is the one `drift://quick-edit` carries, sent as a
    /// notification because the sandbox will not open a URL.
    private func handToDrift(_ file: URL) {
        guard let request = QuickEditRequest.url(forPath: file.path) else { return }
        DistributedNotificationCenter.default().postNotificationName(
            QuickEditRequest.notificationName, object: request.absoluteString, userInfo: nil, deliverImmediately: true
        )
        DriftLog.note("preview: handed its file to drift", category: "quicklook")
    }

    deinit {
        if let answer { DistributedNotificationCenter.default().removeObserver(answer) }
    }
}
