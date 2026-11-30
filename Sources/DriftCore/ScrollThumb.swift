import Foundation

/// The thumb of a scroll bar: where it sits in its track for a scroll
/// position, and which scroll position a place in the track means.
///
/// Everything is measured along the bar. `start` is from the top of the
/// track.
public struct ScrollThumb: Equatable, Sendable {
    public let start: Double
    public let length: Double
    /// How far the thumb can move, and how far the text can scroll.
    private let travel: Double
    private let range: Double
    private let offset: Double

    /// The thumb for `content` points of text seen through a view
    /// `visible` points tall and scrolled by `offset`, in a track `track`
    /// points long. Nil when the text fits in the view, or there is no
    /// track. The thumb is as much of the track as the view is of the
    /// text, but never shorter than `minimumLength` or longer than the
    /// track.
    public init?(content: Double, visible: Double, offset: Double, track: Double, minimumLength: Double = 28) {
        guard content.isFinite, visible.isFinite, offset.isFinite, track.isFinite,
              visible > 0, track > 0, content > visible
        else { return nil }
        length = min(track, max(minimumLength, track * visible / content))
        travel = track - length
        range = content - visible
        self.offset = min(max(offset, 0), range)
        start = travel * self.offset / range
    }

    /// The scroll position that puts the thumb's top at `start`. Outside
    /// the track means its nearest end. In a track that is all thumb
    /// there is nowhere to drag to, and the answer is where the text is.
    public func offset(forStart start: Double) -> Double {
        guard travel > 0 else { return offset }
        return min(max(start, 0), travel) / travel * range
    }
}
