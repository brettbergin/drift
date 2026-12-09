import Foundation
import Testing
@testable import DriftCore

/// What a window says about an update: the words on its button and in
/// the sheet the button opens.
@Suite("What a window says about an update")
struct UpdateNoticeTests {
    private let installed = SemanticVersion("0.1.0")!

    private func offer(notes: String) -> UpdateOffer {
        let manifest = UpdateManifest(
            version: SemanticVersion("0.2.0")!, archive: URL(string: "https://example.com/drift.zip")!,
            signature: "c2ln", notes: notes
        )
        return UpdateOffer(manifest: manifest, archive: UpdateRequest(url: manifest.archive))
    }

    @Test("Nothing, while there is nothing to say", arguments: [UpdateModel.State.idle, .checking, .upToDate])
    func quiet(state: UpdateModel.State) {
        #expect(UpdateNotice(state, installed: installed) == nil)
    }

    @Test("A newer release is offered with its notes and a way to install it")
    func available() {
        let notice = UpdateNotice(.available(offer(notes: "  Tabs.\nFaster search.\n\n")), installed: installed)
        #expect(notice == UpdateNotice(
            label: "New version 0.2.0 available", title: "drift 0.2.0 is available",
            detail: "You have 0.1.0.", notes: "Tabs.\nFaster search.", action: .install
        ))
        #expect(notice?.action?.title == "Install and Relaunch")
    }

    @Test("Pressing the status line's notice of a newer release installs it; any other notice is read first")
    func press() {
        #expect(UpdateNotice(.available(offer(notes: "Tabs.")), installed: installed)?.press == .install)
        #expect(UpdateNotice(.failed("why"), installed: installed)?.press == .show)
        #expect(UpdateNotice(.installing(SemanticVersion("0.2.0")!), installed: installed)?.press == .show)
    }

    @Test("The button says, when the pointer rests on it, what pressing it does")
    func help() {
        #expect(UpdateNotice(.available(offer(notes: "Tabs.")), installed: installed)?.help
            == "drift 0.2.0 is available. Click to install it and relaunch.")
        #expect(UpdateNotice(.failed("why"), installed: installed)?.help == nil)
    }

    @Test("A release with no notes says only what you have")
    func noNotes() {
        let notice = UpdateNotice(.available(offer(notes: " \n")), installed: installed)
        #expect(notice?.detail == "You have 0.1.0.")
        #expect(notice?.notes == "")
    }

    @Test("While it installs there is nothing to press")
    func installing() {
        let notice = UpdateNotice(.installing(SemanticVersion("0.2.0")!), installed: installed)
        #expect(notice == UpdateNotice(
            label: "Installing 0.2.0...", title: "Installing drift 0.2.0",
            detail: "drift will quit and start again when the update is ready.", action: nil
        ))
    }

    @Test("While it downloads, the button counts in percent and the bar is that full")
    func downloading() {
        let version = SemanticVersion("0.2.0")!
        let notice = UpdateNotice(.installing(version), installed: installed, download: UpdateProgress(received: 425, expected: 1000))
        #expect(notice == UpdateNotice(
            label: "Installing 0.2.0... 42%", title: "Installing drift 0.2.0",
            detail: "drift will quit and start again when the update is ready.", action: nil, progress: .fraction(0.425)
        ))
    }

    @Test("A download of unknown length has no percent, and a bar that only says it is under way")
    func downloadingUnknownLength() {
        let version = SemanticVersion("0.2.0")!
        let notice = UpdateNotice(.installing(version), installed: installed, download: UpdateProgress(received: 425, expected: nil))
        #expect(notice == UpdateNotice(
            label: "Installing 0.2.0...", title: "Installing drift 0.2.0",
            detail: "drift will quit and start again when the update is ready.", action: nil, progress: .indeterminate
        ))
    }

    @Test("Only an install has a bar")
    func noBarOtherwise() {
        let coming = UpdateProgress(received: 1, expected: 2)
        #expect(UpdateNotice(.available(offer(notes: "")), installed: installed, download: coming)?.progress == nil)
        #expect(UpdateNotice(.failed("why"), installed: installed, download: coming)?.progress == nil)
        #expect(UpdateNotice(.installing(SemanticVersion("0.2.0")!), installed: installed)?.progress == nil)
    }

    @Test("How far along a download is: a part of the whole, never more than all of it, and unknown without a length")
    func fractions() {
        #expect(UpdateProgress(received: 0, expected: 200).fraction == 0)
        #expect(UpdateProgress(received: 50, expected: 200).fraction == 0.25)
        #expect(UpdateProgress(received: 50, expected: 200).percent == 25)
        #expect(UpdateProgress(received: 199, expected: 200).percent == 99, "not 100 until it is all here")
        #expect(UpdateProgress(received: 300, expected: 200).fraction == 1, "a server that sent more than it said")
        #expect(UpdateProgress(received: 50, expected: nil).fraction == nil)
        #expect(UpdateProgress(received: 50, expected: nil).percent == nil)
        // What URLSession gives for a length it was not told is -1.
        #expect(UpdateProgress(received: 50, expected: -1) == UpdateProgress(received: 50, expected: nil))
        #expect(UpdateProgress(received: 0, expected: 0).fraction == nil)
        #expect(UpdateProgress(received: -5, expected: 10).fraction == 0)
    }

    @Test("The app's transport says how much of a file has come, ending with all of it")
    func transportReports() async throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("drift-progress-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let file = folder.appendingPathComponent("drift.zip")
        let bytes = Data((0..<300_000).map { UInt8(truncatingIfNeeded: $0) })
        try bytes.write(to: file)

        final class Seen: @unchecked Sendable {
            private let lock = NSLock()
            private var reports: [UpdateProgress] = []
            func add(_ report: UpdateProgress) { lock.withLock { reports.append(report) } }
            var all: [UpdateProgress] { lock.withLock { reports } }
        }
        let seen = Seen()
        let data = try await URLSessionUpdateTransport().fetch(UpdateRequest(url: file)) { seen.add($0) }
        #expect(data == bytes)
        let reports = seen.all
        #expect(reports.last?.received == 300_000)
        #expect(reports.map(\.received) == reports.map(\.received).sorted(), "it only grows")
        #expect(reports.allSatisfy { $0.expected == nil || $0.expected == 300_000 })
    }

    @Test("A failure says why, and offers to ask again")
    func failed() {
        let notice = UpdateNotice(.failed("The update was refused: its signature is not valid."), installed: installed)
        #expect(notice == UpdateNotice(
            label: "Update failed", title: "The update did not happen",
            detail: "The update was refused: its signature is not valid.", action: .checkAgain
        ))
        #expect(notice?.action?.title == "Check Again")
    }

    @Test("Asked, drift says when it is up to date")
    func upToDate() {
        #expect(UpdateNotice.upToDate(installed: installed) == UpdateNotice(
            label: "", title: "drift 0.1.0 is up to date", detail: "There is no newer release.", action: nil
        ))
    }

    @Test("A build that cannot update says so")
    func notSetUp() {
        #expect(UpdateNotice.notSetUp == UpdateNotice(
            label: "", title: "This build does not update itself",
            detail: "Only a release build carries the address and the key it needs. Build one with make release.", action: nil
        ))
    }
}
