import DriftCore
import Testing

/// The size the editor's text is drawn at: Cmd+= and Cmd+- make it a
/// point bigger and smaller, and Cmd+0 puts it back to the Ghostty
/// config's.
@Suite("Font size")
struct FontSizeTests {
    @Test("Until the keys are used, the size is the config's, and follows it")
    func config() {
        let size = FontSize()
        #expect(size.size(config: 13) == 13)
        #expect(size.size(config: 15.5) == 15.5)
        #expect(size.chosen == nil)
        #expect(!size.canReset, "there is nothing to put back")
    }

    @Test("Bigger and smaller go a point at a time from what is drawn")
    func steps() {
        var size = FontSize()
        size.increase(config: 13)
        #expect(size.size(config: 13) == 14)
        size.increase(config: 13)
        #expect(size.size(config: 13) == 15)
        size.decrease(config: 13)
        #expect(size.size(config: 13) == 14)
        #expect(size.canReset)

        var smaller = FontSize()
        smaller.decrease(config: 13)
        #expect(smaller.size(config: 13) == 12)

        // A size in the config that is not a whole number keeps its
        // fraction.
        var half = FontSize()
        half.increase(config: 13.5)
        #expect(half.size(config: 13.5) == 14.5)
    }

    @Test("A size chosen with the keys stays when the config changes, until it is reset")
    func chosenStays() {
        var size = FontSize()
        size.increase(config: 13)
        #expect(size.size(config: 16) == 14, "the config said 16 since; the keys said 14")
        // The next step goes from what is drawn, not from the config.
        size.increase(config: 16)
        #expect(size.size(config: 16) == 15)

        size.reset()
        #expect(size.size(config: 16) == 16)
        #expect(size.chosen == nil)
        #expect(!size.canReset)
        #expect(size == FontSize())
    }

    @Test("Back to the config's size is still a size chosen, until it is reset")
    func backAgain() {
        var size = FontSize()
        size.increase(config: 13)
        size.decrease(config: 13)
        #expect(size.size(config: 13) == 13)
        #expect(size.size(config: 16) == 13, "it was chosen, so the config does not move it")
        #expect(size.canReset)
    }

    @Test("Neither goes past 6 or 72 points, and says so")
    func limits() {
        #expect(FontSize.smallest == 6)
        #expect(FontSize.largest == 72)

        var big = FontSize()
        big.increase(config: 71)
        #expect(big.size(config: 71) == 72)
        #expect(!big.canIncrease(config: 71))
        big.increase(config: 71)
        #expect(big.size(config: 71) == 72, "at the largest, bigger does nothing")
        #expect(big.canDecrease(config: 71))

        var small = FontSize()
        small.decrease(config: 7)
        #expect(small.size(config: 7) == 6)
        #expect(!small.canDecrease(config: 7))
        small.decrease(config: 7)
        #expect(small.size(config: 7) == 6, "at the smallest, smaller does nothing")
        #expect(small.canIncrease(config: 7))

        // A step that would go past a limit is not taken in part.
        var near = FontSize()
        #expect(!near.canIncrease(config: 71.5))
        near.increase(config: 71.5)
        #expect(near.chosen == nil, "71.5 is drawn, and 72.5 is too big")
        #expect(near.size(config: 71.5) == 71.5)
        #expect(near.canDecrease(config: 71.5))
    }

    @Test("A config size outside the limits can only be brought back inside them")
    func configOutside() {
        var huge = FontSize()
        #expect(!huge.canIncrease(config: 80))
        #expect(huge.canDecrease(config: 80))
        huge.increase(config: 80)
        #expect(huge.size(config: 80) == 80, "bigger does not make it smaller")
        huge.decrease(config: 80)
        #expect(huge.size(config: 80) == 79)

        var tiny = FontSize()
        #expect(!tiny.canDecrease(config: 4))
        #expect(tiny.canIncrease(config: 4))
        tiny.decrease(config: 4)
        #expect(tiny.size(config: 4) == 4, "smaller does not make it bigger")
        tiny.increase(config: 4)
        #expect(tiny.size(config: 4) == 5)
    }
}
