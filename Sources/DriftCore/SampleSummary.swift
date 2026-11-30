/// The shape of a set of measurements: how many, and where the middle and
/// the tail sit. Percentiles use the nearest-rank rule, so every figure is a
/// value that was actually measured.
public struct SampleSummary: Equatable, Sendable, Codable {
    public let count: Int
    public let min: Double
    public let mean: Double
    public let p50: Double
    public let p95: Double
    public let p99: Double
    public let max: Double

    /// Nil when there are no samples.
    public init?(_ samples: [Double]) {
        guard !samples.isEmpty else { return nil }
        let sorted = samples.sorted()
        /// Nearest rank: the smallest value with at least `percent` of the
        /// samples at or below it.
        func percentile(_ percent: Double) -> Double {
            let rank = Int((percent / 100 * Double(sorted.count)).rounded(.up))
            return sorted[Swift.min(Swift.max(rank, 1), sorted.count) - 1]
        }
        count = sorted.count
        min = sorted[0]
        mean = sorted.reduce(0, +) / Double(sorted.count)
        p50 = percentile(50)
        p95 = percentile(95)
        p99 = percentile(99)
        max = sorted[sorted.count - 1]
    }
}
