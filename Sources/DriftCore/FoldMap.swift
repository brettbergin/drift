/// Which lines of a document a view shows when some are folded away:
/// turns a line's number into the row it is on, counting only the lines
/// in view, and a row back into its line.
///
/// A view scrolls, draws, and takes clicks by rows; the engine and
/// everything a person reads count lines. With nothing folded the two
/// are the same.
public struct FoldMap: Equatable, Sendable {
    /// The stretches of hidden lines, in order, with none touching the
    /// next.
    public let hidden: [ClosedRange<UInt64>]
    /// For each stretch, how many lines are hidden in the ones before
    /// it; and after them all, how many are hidden altogether.
    private let before: [UInt64]

    /// Nothing folded.
    public static let none = FoldMap(hidden: [])

    /// A map with `hidden` folded away. The stretches may come in any
    /// order and may touch or overlap.
    public init(hidden: [ClosedRange<UInt64>]) {
        var tidy: [ClosedRange<UInt64>] = []
        for stretch in hidden.sorted(by: { $0.lowerBound < $1.lowerBound }) {
            if let last = tidy.last, stretch.lowerBound <= last.upperBound &+ 1 {
                tidy[tidy.count - 1] = last.lowerBound...max(last.upperBound, stretch.upperBound)
            } else {
                tidy.append(stretch)
            }
        }
        self.hidden = tidy
        var counts: [UInt64] = [0]
        for stretch in tidy {
            counts.append(counts[counts.count - 1] + UInt64(stretch.count))
        }
        before = counts
    }

    /// Whether nothing is folded.
    public var isEmpty: Bool { hidden.isEmpty }

    /// How many of a document's `lines` lines are in view.
    public func shown(of lines: UInt64) -> UInt64 {
        // The stretches that start inside the document; the last may
        // run to its end and no further.
        var gone: UInt64 = 0
        for stretch in hidden where stretch.lowerBound < lines {
            gone += min(stretch.upperBound, lines - 1) - stretch.lowerBound + 1
        }
        return lines - gone
    }

    /// How many stretches end before `line`.
    private func stretches(before line: UInt64) -> Int {
        var (low, high) = (0, hidden.count)
        while low < high {
            let middle = (low + high) / 2
            if hidden[middle].upperBound < line {
                low = middle + 1
            } else {
                high = middle
            }
        }
        return low
    }

    /// Whether `line` is folded away.
    public func isHidden(_ line: UInt64) -> Bool {
        let index = stretches(before: line)
        return index < hidden.count && hidden[index].contains(line)
    }

    /// The row `line` is on, counting only the lines in view, from 0.
    /// A hidden line is on the row of the line it is folded under.
    public func row(of line: UInt64) -> UInt64 {
        let index = stretches(before: line)
        if index < hidden.count, hidden[index].contains(line) {
            // The line a fold starts on is the one before its first
            // hidden line, and is always in view.
            return hidden[index].lowerBound - 1 - before[index]
        }
        return line - before[index]
    }

    /// The line on `row`.
    public func line(atRow row: UInt64) -> UInt64 {
        // Each stretch comes after this many lines in view; the row's
        // line is past every stretch that comes at or before the row.
        var (low, high) = (0, hidden.count)
        while low < high {
            let middle = (low + high) / 2
            if hidden[middle].lowerBound - before[middle] <= row {
                low = middle + 1
            } else {
                high = middle
            }
        }
        return row + before[low]
    }

    /// A place counted in rows, which may be part of the way down a
    /// row, as the same place counted in lines. A place above the first
    /// row is itself.
    public func line(atRowOffset offset: Double) -> Double {
        guard offset > 0, !hidden.isEmpty else { return offset }
        let row = offset.rounded(.down)
        return Double(line(atRow: UInt64(row))) + (offset - row)
    }

    /// A place counted in lines as the same place counted in rows. A
    /// place in a hidden line is the end of the row it is folded under.
    public func rowOffset(ofLine offset: Double) -> Double {
        guard offset > 0, !hidden.isEmpty else { return offset }
        let whole = offset.rounded(.down)
        let line = UInt64(whole)
        if isHidden(line) { return Double(row(of: line)) + 1 }
        return Double(row(of: line)) + (offset - whole)
    }
}
