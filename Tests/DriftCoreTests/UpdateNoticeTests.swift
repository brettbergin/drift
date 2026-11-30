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
            label: "Update to 0.2.0", title: "drift 0.2.0 is available",
            detail: "You have 0.1.0.\n\nTabs.\nFaster search.", action: .install
        ))
        #expect(notice?.action?.title == "Install and Relaunch")
    }

    @Test("A release with no notes says only what you have")
    func noNotes() {
        let notice = UpdateNotice(.available(offer(notes: " \n")), installed: installed)
        #expect(notice?.detail == "You have 0.1.0.")
    }

    @Test("While it installs there is nothing to press")
    func installing() {
        let notice = UpdateNotice(.installing(SemanticVersion("0.2.0")!), installed: installed)
        #expect(notice == UpdateNotice(
            label: "Installing 0.2.0...", title: "Installing drift 0.2.0",
            detail: "drift will quit and start again when the update is ready.", action: nil
        ))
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
