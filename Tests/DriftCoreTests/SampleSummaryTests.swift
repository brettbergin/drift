import Testing
@testable import DriftCore

@Suite("SampleSummary")
struct SampleSummaryTests {
    @Test("No samples, no summary")
    func empty() {
        #expect(SampleSummary([]) == nil)
    }

    @Test("One sample is every figure")
    func single() throws {
        let summary = try #require(SampleSummary([5]))
        #expect(summary.count == 1)
        #expect(summary.min == 5)
        #expect(summary.mean == 5)
        #expect(summary.p50 == 5)
        #expect(summary.p95 == 5)
        #expect(summary.p99 == 5)
        #expect(summary.max == 5)
    }

    @Test("1 to 100: the nth percentile is n")
    func oneToHundred() throws {
        let summary = try #require(SampleSummary((1...100).map(Double.init)))
        #expect(summary.count == 100)
        #expect(summary.min == 1)
        #expect(summary.mean == 50.5)
        #expect(summary.p50 == 50)
        #expect(summary.p95 == 95)
        #expect(summary.p99 == 99)
        #expect(summary.max == 100)
    }

    @Test("Order of the samples does not matter")
    func unsorted() throws {
        let sorted = try #require(SampleSummary((1...100).map(Double.init)))
        let reversed = try #require(SampleSummary((1...100).reversed().map(Double.init)))
        #expect(sorted == reversed)
    }

    @Test("With few samples the tail percentiles are the largest values")
    func fewSamples() throws {
        // Nearest rank: p50 of 10 is the 5th, p95 and p99 are the 10th.
        let summary = try #require(SampleSummary([10, 20, 30, 40, 50, 60, 70, 80, 90, 1000]))
        #expect(summary.p50 == 50)
        #expect(summary.p95 == 1000)
        #expect(summary.p99 == 1000)
        #expect(summary.max == 1000)
        #expect(summary.mean == 145)
    }

    @Test("One slow sample in 200 shows in p99 but not p95")
    func oneOutlier() throws {
        let samples = Array(repeating: 1.0, count: 197) + [9, 9, 9]
        let summary = try #require(SampleSummary(samples))
        #expect(summary.p95 == 1)
        #expect(summary.p99 == 9)
    }
}
