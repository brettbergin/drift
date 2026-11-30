import Foundation

/// The engine's estimate of how many rows a document takes when its lines
/// are wrapped, as a scroll bar uses it.
///
/// The editor wraps with its font and measures only the lines it shows,
/// so it cannot say how many rows the whole document comes to. The engine
/// can say roughly, from the lengths of the lines (`drift_row_estimate`),
/// and that is what puts the scroll bar's thumb where the rows are and
/// not where the lines are: a line of thirty rows counts as thirty.
///
/// The rows come summed over blocks of lines, one line to a block for a
/// document of ordinary size. A place in the document is a line, with a
/// fraction for part way through it; within a block every line has an
/// equal share of the block's rows.
public struct RowEstimate: Equatable, Sendable {
    /// How many lines the document had.
    public let lines: UInt64
    /// How many lines each entry of `rows` covers; the last may cover
    /// fewer.
    public let block: Int
    /// The estimated rows of each block of lines, in order.
    public let rows: [UInt32]
    /// The rows of all the blocks before each block, and after the last.
    private let before: [Double]

    /// Nil unless the blocks cover the lines: at least a line, a block
    /// of at least one, and exactly as many entries as that takes.
    public init?(lines: UInt64, block: Int, rows: [UInt32]) {
        guard lines >= 1, block >= 1, UInt64(rows.count) == (lines + UInt64(block) - 1) / UInt64(block) else {
            return nil
        }
        self.lines = lines
        self.block = block
        self.rows = rows
        var sums = [0.0]
        sums.reserveCapacity(rows.count + 1)
        for count in rows {
            sums.append(sums[sums.count - 1] + Double(count))
        }
        before = sums
    }

    /// The rows of the whole document.
    public var total: Double { before[before.count - 1] }

    /// How many lines block `index` covers.
    private func lineCount(of index: Int) -> Double {
        Double(min(UInt64(block), lines - UInt64(index) * UInt64(block)))
    }

    /// How many rows are above the place `line` lines into the document:
    /// 3.5 is half way through the fourth line. Outside the document is
    /// its nearest end.
    public func rows(before line: Double) -> Double {
        guard line > 0 else { return 0 }
        guard line < Double(lines) else { return total }
        let index = Int(line / Double(block))
        let into = (line - Double(index * block)) / lineCount(of: index)
        return before[index] + into * Double(rows[index])
    }

    /// The place with `rows` rows above it, as `rows(before:)` counts.
    public func line(at rows: Double) -> Double {
        guard rows > 0 else { return 0 }
        guard rows < total else { return Double(lines) }
        // The block that holds the row: the last whose rows start at or
        // before it. One with no rows of its own cannot hold a row.
        var low = 0
        var high = self.rows.count - 1
        while low < high {
            let middle = (low + high + 1) / 2
            if before[middle] <= rows {
                low = middle
            } else {
                high = middle - 1
            }
        }
        let count = Double(self.rows[low])
        guard count > 0 else { return Double(low * block) }
        return Double(low * block) + (rows - before[low]) / count * lineCount(of: low)
    }
}
