import Foundation
import Testing
@testable import DriftCore

/// When what flow found is looked for again by itself: a moment after
/// the folder was last changed, once however much changed in between,
/// never while a look is under way, and not put off for ever by a
/// folder that never stops changing.
@Suite("Flow, looked for again when the folder changes")
struct FlowRefreshTests {
    private let start = Date(timeIntervalSinceReferenceDate: 1000)

    private func at(_ seconds: TimeInterval) -> Date {
        start.addingTimeInterval(seconds)
    }

    /// One being told and asked, held so that asking it can be
    /// written where what it answers is expected.
    private final class Told {
        var refresh: FlowRefresh

        init(_ refresh: FlowRefresh = FlowRefresh(quiet: 1, longest: 10)) {
            self.refresh = refresh
        }

        var isWaiting: Bool { refresh.isWaiting }
        var due: Date? { refresh.due }
        func changed(at now: Date) { refresh.changed(at: now) }
        func take(at now: Date, looking: Bool) -> Bool { refresh.take(at: now, looking: looking) }
        func forget() { refresh.forget() }
    }

    @Test("Nothing changed, nothing to do")
    func nothing() {
        let refresh = Told(FlowRefresh())
        #expect(!refresh.isWaiting)
        #expect(refresh.due == nil)
        #expect(!refresh.take(at: at(100), looking: false))
    }

    @Test("A look is due once the folder has been quiet for a moment, and is taken once")
    func quiet() {
        let refresh = Told()
        refresh.changed(at: at(0))
        #expect(refresh.isWaiting)
        #expect(refresh.due == at(1))
        #expect(!refresh.take(at: at(0.5), looking: false), "not yet")
        #expect(refresh.isWaiting)
        #expect(refresh.take(at: at(1), looking: false))
        #expect(!refresh.isWaiting)
        #expect(!refresh.take(at: at(2), looking: false), "it was taken")
    }

    @Test("Changes that come close together are one look, a moment after the last of them")
    func together() {
        let refresh = Told()
        for moment in [0, 0.4, 0.8, 1.2, 1.6] {
            refresh.changed(at: at(moment))
            #expect(!refresh.take(at: at(moment), looking: false))
        }
        #expect(refresh.due == at(2.6))
        #expect(!refresh.take(at: at(2.5), looking: false))
        #expect(refresh.take(at: at(2.6), looking: false))
        #expect(!refresh.take(at: at(5), looking: false), "one look for all of them")
    }

    @Test("A folder that never stops changing is still looked through, every so often")
    func neverQuiet() {
        let refresh = Told()
        var moment: TimeInterval = 0
        while moment < 9.9 {
            refresh.changed(at: at(moment))
            #expect(!refresh.take(at: at(moment), looking: false), "at \(moment)")
            moment += 0.5
        }
        #expect(refresh.due == at(10), "ten seconds after the first change, quiet or not")
        refresh.changed(at: at(10))
        #expect(refresh.take(at: at(10), looking: false))
        // And what changes after that starts another wait.
        refresh.changed(at: at(10.5))
        #expect(refresh.due == at(11.5))
    }

    @Test("While a look is under way none is started; what changed meanwhile is looked for after it")
    func whileLooking() {
        let refresh = Told()
        refresh.changed(at: at(0))
        #expect(!refresh.take(at: at(3), looking: true))
        #expect(refresh.isWaiting, "it is still owed")
        #expect(refresh.take(at: at(3.1), looking: false))
    }

    @Test("A look that was asked for by hand covers what had changed before it")
    func byHand() {
        let refresh = Told()
        refresh.changed(at: at(0))
        refresh.forget()
        #expect(!refresh.isWaiting)
        #expect(!refresh.take(at: at(5), looking: false))
    }
}
