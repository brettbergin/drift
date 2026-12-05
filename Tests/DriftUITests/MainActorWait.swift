import Foundation

/// Waits on the main actor until `done`, for at least `seconds`, and
/// returns as soon as it is.
///
/// A deadline on the clock alone is not enough here. Every window test
/// shares the main thread, and one that waits by spinning the run loop
/// keeps it from everything else for as long as it waits: a test can
/// go a minute and more without being let back in, while what it waits
/// for (a task's output, its end) sits in the main queue behind it.
/// Coming back after its deadline, it would give up with the answer
/// queued right behind it. So it gives up only once the time has gone
/// and it has also been let back in `turns` times since, which is time
/// for what was queued to arrive.
@MainActor
func waitOnMain(
    seconds: TimeInterval, turns: Int = 200, until done: () -> Bool
) async throws {
    let deadline = Date().addingTimeInterval(seconds)
    var turnsAfter = 0
    while !done() {
        if Date() >= deadline {
            if turnsAfter >= turns { return }
            turnsAfter += 1
        }
        try await Task.sleep(for: .milliseconds(10))
    }
}
