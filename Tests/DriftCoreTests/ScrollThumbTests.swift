import Foundation
import Testing
@testable import DriftCore

/// The thumb of a scroll bar: where it sits in its track for a scroll
/// position, and which scroll position a place in the track means.
@Suite("ScrollThumb")
struct ScrollThumbTests {
    /// 1000 points of text in a 100 point view, a 100 point track, and no
    /// minimum length, so the numbers are plain.
    private func thumb(offset: Double, minimum: Double = 0) -> ScrollThumb? {
        ScrollThumb(content: 1000, visible: 100, offset: offset, track: 100, minimumLength: minimum)
    }

    @Test("Text that fits has no thumb")
    func nothingToScroll() {
        #expect(ScrollThumb(content: 100, visible: 100, offset: 0, track: 100) == nil)
        #expect(ScrollThumb(content: 40, visible: 100, offset: 0, track: 100) == nil)
        #expect(ScrollThumb(content: 0, visible: 0, offset: 0, track: 0) == nil)
    }

    @Test("No track, no thumb; and nothing that is not a number")
    func degenerate() {
        #expect(ScrollThumb(content: 1000, visible: 100, offset: 0, track: 0) == nil)
        #expect(ScrollThumb(content: 1000, visible: 100, offset: 0, track: -5) == nil)
        #expect(ScrollThumb(content: .nan, visible: 100, offset: 0, track: 100) == nil)
        #expect(ScrollThumb(content: 1000, visible: 0, offset: 0, track: 100) == nil)
        #expect(ScrollThumb(content: .infinity, visible: 100, offset: 0, track: 100) == nil)
    }

    @Test("The thumb is as much of the track as the view is of the text")
    func length() throws {
        #expect(try #require(thumb(offset: 0)).length == 10)
        let half = try #require(ScrollThumb(content: 200, visible: 100, offset: 0, track: 80, minimumLength: 0))
        #expect(half.length == 40)
    }

    @Test("It moves from the top of the track to the bottom as the text scrolls")
    func position() throws {
        #expect(try #require(thumb(offset: 0)).start == 0)
        #expect(try #require(thumb(offset: 450)).start == 45)
        #expect(try #require(thumb(offset: 900)).start == 90)
        // A scroll position outside the text is treated as its nearest end.
        #expect(try #require(thumb(offset: -50)).start == 0)
        #expect(try #require(thumb(offset: 5000)).start == 90)
    }

    @Test("A thumb is never too short to grab, and still reaches both ends")
    func minimumLength() throws {
        let top = try #require(thumb(offset: 0, minimum: 30))
        #expect(top.length == 30)
        #expect(top.start == 0)
        let bottom = try #require(thumb(offset: 900, minimum: 30))
        #expect(bottom.start == 70)
        #expect(try #require(thumb(offset: 450, minimum: 30)).start == 35)
        // A track shorter than the minimum is all thumb.
        let cramped = try #require(ScrollThumb(content: 1000, visible: 100, offset: 300, track: 20, minimumLength: 30))
        #expect(cramped.length == 20)
        #expect(cramped.start == 0)
    }

    @Test("A place in the track means a scroll position, the other way round")
    func dragging() throws {
        let thumb = try #require(thumb(offset: 0))
        #expect(thumb.offset(forStart: 0) == 0)
        #expect(thumb.offset(forStart: 45) == 450)
        #expect(thumb.offset(forStart: 90) == 900)
        #expect(thumb.offset(forStart: -20) == 0, "above the track is the top")
        #expect(thumb.offset(forStart: 400) == 900, "below it is the bottom")

        let long = try #require(self.thumb(offset: 0, minimum: 30))
        #expect(long.offset(forStart: 35) == 450)
        #expect(long.offset(forStart: 70) == 900)
    }

    @Test("Where a thumb is and the scroll position it means agree")
    func roundTrip() throws {
        for offset in stride(from: 0.0, through: 900, by: 75) {
            let thumb = try #require(thumb(offset: offset, minimum: 30))
            #expect(abs(thumb.offset(forStart: thumb.start) - offset) < 0.000001)
        }
    }

    @Test("A track that is all thumb cannot be dragged anywhere")
    func crampedDrag() throws {
        let cramped = try #require(ScrollThumb(content: 1000, visible: 100, offset: 300, track: 20, minimumLength: 30))
        #expect(cramped.offset(forStart: 10) == 300, "the scroll position stays where it was")
    }
}
