import AppKit
import DriftCore

// A fetch, a pull, or a push while it runs: how far it has got, said in
// the status line after what is running, and calling it off.

/// What a window knows of what it has asked of a remote.
@MainActor
final class GitRemoteRun {
    /// The request that is the fetch, pull, or push last started here.
    var request: Git.RequestID?
    /// How far it has got, as git last said: "Receiving objects 45%".
    var progress: String?
}

extension EditorWindowController {
    /// The fetch, pull, or push that is running or waiting its turn,
    /// if one is: what Stop calls off.
    var gitRemoteRequest: Git.RequestID? {
        gitRemote.request.flatMap { gitAsked.contains($0) ? $0 : nil }
    }

    /// How far what runs has got, to say after what is running. Nil
    /// once it is over.
    var gitRemoteProgress: String? {
        gitRemoteRequest == nil ? nil : gitRemote.progress
    }

    /// Something that goes to a remote was asked for just now: it is
    /// whatever has been asked since `before`.
    func gitRemoteStarted(since before: Set<Git.RequestID>) {
        guard let request = gitAsked.subtracting(before).max() else { return }
        gitRemote.request = request
        gitRemote.progress = nil
    }

    /// What the engine said of how far things have got: what is said
    /// of the one running here is put in the status line.
    func gitHearsProgress(_ events: [Git.Event]) {
        guard let workspace, let running = gitRemoteRequest else { return }
        var said: String?
        for case let .progress(request, place, phase, percent) in events where request == running && place == workspace.id {
            said = [phase.isEmpty ? nil : phase, percent.map { "\($0)%" }].compactMap(\.self).joined(separator: " ")
        }
        guard let said, said != gitRemote.progress else { return }
        gitRemote.progress = said
        refresh()
    }

    /// What is said of `why`, which ended what `running` said was
    /// running ("Fetching..."): that it was called off, in a line, if
    /// it was; or git's reason.
    func gitSaidOfEnding(_ why: Git.Failure, running: String?) -> String {
        guard why.code == "cancelled" else { return why.said }
        let named = [("Fetch", "Fetch"), ("Pull", "Pull"), ("Push", "Push"), ("Updating", "Update")]
        let what = named.first { running?.hasPrefix($0.0) == true }?.1 ?? "It"
        return "\(what) called off"
    }

    /// Calls off the fetch, pull, or push that is running. It ends as
    /// one that was refused, and that is what says so.
    @objc public func stopRemote(_: Any?) {
        guard let running = gitRemoteRequest else {
            say("Nothing is being fetched, pulled, or pushed")
            return
        }
        do {
            if try !git.cancel(running) { say("It is over already") }
        } catch {
            say("git could not be asked: \(error)")
        }
    }
}
