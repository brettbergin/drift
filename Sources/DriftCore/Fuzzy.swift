/// How well a query matched a candidate.
public struct FuzzyMatch: Equatable, Sendable {
    /// Higher is better. Only comparable between matches of one query.
    public let score: Int
    /// Which characters of the candidate were matched, in order.
    public let positions: [Int]

    public init(score: Int, positions: [Int]) {
        self.score = score
        self.positions = positions
    }
}

/// Matching what was typed against names, the way a palette does: the
/// letters typed must appear in order, not necessarily together.
///
/// Among the ways a query fits a name, the best one is used: letters at
/// the start of the name, at the start of a word, and next to each other
/// count for more, and gaps count against. So "sa" finds "Save" before
/// "Select All", and "cp" finds "Command Palette" before "Copy".
///
/// This is for short lists of short names (commands, open files). The
/// file finder over a whole project needs a faster one, in the engine.
public enum Fuzzy {
    private static let wordStart = 8
    private static let consecutive = 12
    private static let leading = 6
    private static let largestGapPenalty = 5

    /// The best way `query` matches `candidate`, or nil if it does not.
    /// An empty query matches anything, with a score of 0.
    public static func match(_ query: String, in candidate: String) -> FuzzyMatch? {
        let wanted = query.map { String($0).lowercased() }
        guard !wanted.isEmpty else { return FuzzyMatch(score: 0, positions: []) }
        let characters = Array(candidate)
        let folded = characters.map { String($0).lowercased() }
        guard wanted.count <= characters.count else { return nil }

        /// What matching the character at `index` is worth on its own.
        func worth(_ index: Int) -> Int {
            var value = 1
            if index == 0 {
                value += wordStart + leading
            } else {
                let before = characters[index - 1]
                let startsWord = !(before.isLetter || before.isNumber)
                    || (before.isLowercase && characters[index].isUppercase)
                if startsWord { value += wordStart }
            }
            return value
        }

        // best[i][j]: the best total with query letter i on candidate
        // character j; from[i][j]: where letter i - 1 was in that case.
        let none = Int.min
        var best = [[Int]](repeating: [Int](repeating: none, count: characters.count), count: wanted.count)
        var from = [[Int]](repeating: [Int](repeating: -1, count: characters.count), count: wanted.count)
        for index in 0..<characters.count where folded[index] == wanted[0] {
            best[0][index] = worth(index)
        }
        for letter in 1..<wanted.count {
            for index in letter..<characters.count where folded[index] == wanted[letter] {
                for previous in (letter - 1)..<index where best[letter - 1][previous] != none {
                    let gap = index - previous - 1
                    let step = gap == 0 ? consecutive : -min(gap, largestGapPenalty)
                    let total = best[letter - 1][previous] + worth(index) + step
                    if total > best[letter][index] {
                        best[letter][index] = total
                        from[letter][index] = previous
                    }
                }
            }
        }

        let last = wanted.count - 1
        // The earliest of equally good endings.
        guard let end = (0..<characters.count).filter({ best[last][$0] != none }).max(by: { a, b in
            best[last][a] != best[last][b] ? best[last][a] < best[last][b] : a > b
        }) else { return nil }
        var positions = [end]
        var letter = last
        while letter > 0, let previous = positions.first.map({ from[letter][$0] }), previous >= 0 {
            positions.insert(previous, at: 0)
            letter -= 1
        }
        // A shorter name wins a tie.
        return FuzzyMatch(score: best[last][end] * 100 - characters.count, positions: positions)
    }
}
