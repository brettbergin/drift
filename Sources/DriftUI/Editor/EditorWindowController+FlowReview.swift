import AppKit
import DriftCore

// Saying what a path is: looked at and fine, or needing a fix, with a
// note. What is said is the folder's (`.drift/flow-reviews.toml`, kept
// by the engine), and the list shows it at once: the look that was made
// is asked again, not made again.

extension EditorWindowController {
    /// The path the flow list's selection is in, if there is one.
    var currentFlowPath: Flow.Path? {
        let list = flowPanel.list.flows
        return list.current.map { list.paths[$0] }
    }

    /// Asks for a note, then says `verdict` of the path the list is on.
    private func reviewCurrentFlow(as verdict: Flow.Verdict) {
        guard let path = currentFlowPath else {
            say("No path is chosen in the flow list")
            return
        }
        let model = PaletteModel { [weak self] typed in
            let note = typed.trimmingCharacters(in: .whitespaces)
            let item = PaletteItem(
                title: note.isEmpty ? "\(path.title): \(verdict.said)" : "\(path.title): \(verdict.said), \"\(note)\"",
                detail: note.isEmpty ? "with no note" : ""
            ) {
                self?.review(path, as: verdict, note: note)
            }
            return [PaletteModel.Result(item: item, positions: [])]
        }
        askForWords(model, placeholder: "Say why this path is \(verdict.said), or nothing")
    }

    /// Says `verdict` of `path`, or takes back what was said, and shows
    /// it in the list.
    func review(_ path: Flow.Path, as verdict: Flow.Verdict?, note: String = "") {
        guard let folder = flowFolder else { return }
        do {
            let said = try folder.reviewFlow(path, as: verdict, note: note)
            refreshFlowReviews()
            if let verdict {
                say(said.changed ? "Marked \(path.title) as \(verdict.said)" : "\(path.title) is marked \(verdict.said) already")
            } else {
                say(said.changed ? "Took back what was said of \(path.title)" : "Nothing was said of \(path.title)")
            }
        } catch {
            say("What was said of the path could not be kept: \(error)")
        }
    }

    /// Asks the look that was made for what it found again, with what
    /// is said of each path now, and lists it: the selection stays on
    /// the path it was on.
    func refreshFlowReviews() {
        guard let flowLook, flowShown, let progress = try? flowLook.poll(), progress.done, !progress.cancelled else { return }
        flowFound = progress
        flowPanel.show(progress)
        flowCanvas?.graph = FlowGraph(flowPanel.list.flows.paths)
    }

    /// Says the path the list is on was looked at and is fine.
    @objc public func reviewFlowAsFine(_: Any?) {
        reviewCurrentFlow(as: .fine)
    }

    /// Says the path the list is on needs fixing.
    @objc public func reviewFlowAsNeedingFix(_: Any?) {
        reviewCurrentFlow(as: .fix)
    }

    /// Takes back what was said of the path the list is on.
    @objc public func clearFlowReview(_: Any?) {
        guard let path = currentFlowPath else { return }
        review(path, as: nil)
    }
}
