import Testing
@testable import DriftCore

/// A status line is something just said, then what is always there:
/// where the caret is, what the file is, where the checkout is. When
/// the line is longer than its room, it is what was said that is cut
/// short, at its end: its beginning is what tells one message from
/// another.
@Suite("A status line fitted to its room")
struct StatusLineTests {
    private let rest = ["Ln 1, Col 1", "main"] // 18 characters, joined
    private let long = "0123456789abcdefghijklmnopqrstuvwxyz" // 36

    @Test("What fits is all there")
    func fits() {
        #expect(StatusLine.fitted(said: "Fetched", rest: rest, columns: 80) == "Fetched   Ln 1, Col 1   main")
        #expect(StatusLine.fitted(said: "Fetched", rest: rest, columns: 28) == "Fetched   Ln 1, Col 1   main", "to the character")
        #expect(StatusLine.fitted(said: nil, rest: rest, columns: 80) == "Ln 1, Col 1   main")
        #expect(StatusLine.fitted(said: "", rest: rest, columns: 80) == "Ln 1, Col 1   main", "nothing said is nothing")
        #expect(StatusLine.fitted(said: "Fetched", rest: [], columns: 80) == "Fetched")
    }

    @Test("What was said is cut at its end to what the rest leaves it")
    func cutsWhatWasSaid() {
        // 40, less the rest's 18 and the 3 between, is 19: 18 and a mark.
        let fitted = StatusLine.fitted(said: long, rest: rest, columns: 40)
        #expect(fitted == "0123456789abcdefgh\u{2026}   Ln 1, Col 1   main")
        #expect(fitted.count == 40)
        // The least it is cut to is sixteen: 37 leaves it just that.
        #expect(StatusLine.fitted(said: long, rest: rest, columns: 37) == "0123456789abcde\u{2026}   Ln 1, Col 1   main")
    }

    @Test("Something short said is not cut to a stub: the rest gives up its start")
    func shortThings() {
        // One character too many: "Fetched" stays, as the field alone would have left it.
        let fitted = StatusLine.fitted(said: "Fetched", rest: rest, columns: 27)
        #expect(fitted == "Fetched   \u{2026} 1, Col 1   main")
        #expect(fitted.count == 27)
    }

    @Test("With little room, what was said has most of it, and the rest keeps its end")
    func littleRoom() {
        // 30, less 18 and 3, leaves 9: too few to say anything in. So
        // what was said has six tenths, 18, and the rest the 9 left.
        let fitted = StatusLine.fitted(said: long, rest: rest, columns: 30)
        #expect(fitted == "0123456789abcdefg\u{2026}   \u{2026}1   main")
        #expect(fitted.count == 30)
        // Something short said is said whole, and the rest has what is left.
        #expect(StatusLine.fitted(said: "Fetched", rest: ["Ln 100, Col 100", "a/long/branch"], columns: 24) == "Fetched   \u{2026}a/long/branch")
        // No room for any of the rest worth reading: what was said, alone.
        #expect(StatusLine.fitted(said: long, rest: rest, columns: 20) == "0123456789abcdefghi\u{2026}")
        #expect(StatusLine.fitted(said: long, rest: rest, columns: 21) == "0123456789abcdefghij\u{2026}")
    }

    @Test("With nothing said, or no room known, the line is whole: its field cuts its start")
    func whole() {
        #expect(StatusLine.fitted(said: nil, rest: rest, columns: 5) == "Ln 1, Col 1   main")
        #expect(StatusLine.fitted(said: long, rest: rest, columns: 0) == long + "   Ln 1, Col 1   main", "before a window is laid out")
        #expect(StatusLine.fitted(said: long, rest: rest, columns: -3) == long + "   Ln 1, Col 1   main")
    }

    @Test("A character is what a person would count as one")
    func characters() {
        let said = "caf\u{e9} \u{1F469}\u{200D}\u{1F4BB} wrote this line of the file"
        let fitted = StatusLine.fitted(said: said, rest: rest, columns: 37)
        #expect(fitted == "caf\u{e9} \u{1F469}\u{200D}\u{1F4BB} wrote th\u{2026}   Ln 1, Col 1   main")
        #expect(fitted.count == 37)
    }
}
