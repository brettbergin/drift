import Testing
@testable import DriftCore

@Suite("SemanticVersion")
struct SemanticVersionTests {
    @Test("Parses MAJOR.MINOR.PATCH", arguments: [
        ("0.0.1", 0, 0, 1),
        ("1.2.3", 1, 2, 3),
        ("10.20.30", 10, 20, 30),
        ("0.0.0", 0, 0, 0),
    ])
    func parses(text: String, major: Int, minor: Int, patch: Int) {
        #expect(SemanticVersion(text) == SemanticVersion(major: major, minor: minor, patch: patch))
    }

    @Test("Rejects anything that is not exactly three decimal numbers", arguments: [
        "", "1", "1.2", "1.2.3.4", "1.2.x", "a.b.c", "1..3", ".1.2", "1.2.",
        " 1.2.3", "1.2.3 ", "1.2.3\n", "-1.2.3", "+1.2.3", "1.2.-3",
        "1.2.3-beta", "1.2.3+build", "v1.2.3", "01.2.3", "1.02.3", "1.2.03",
        "1.2.3e1", "0x1.2.3", "99999999999999999999.0.0",
    ])
    func rejects(text: String) {
        #expect(SemanticVersion(text) == nil)
    }

    @Test("Round-trips through its description", arguments: ["0.0.1", "1.2.3", "10.20.30"])
    func roundTrips(text: String) {
        #expect(SemanticVersion(text)?.description == text)
    }

    @Test("Orders numerically, most significant part first", arguments: [
        ("0.0.1", "0.0.2"),
        ("0.0.9", "0.0.10"),
        ("0.0.99", "0.1.0"),
        ("0.9.0", "0.10.0"),
        ("0.99.99", "1.0.0"),
        ("1.9.9", "2.0.0"),
        ("9.0.0", "10.0.0"),
    ])
    func orders(lower: String, higher: String) throws {
        let low = try #require(SemanticVersion(lower))
        let high = try #require(SemanticVersion(higher))
        #expect(low < high)
        #expect(high > low)
        #expect(low != high)
        #expect(!(high < low))
    }

    @Test("Equal versions are neither less nor greater")
    func equalVersions() throws {
        let one = try #require(SemanticVersion("1.2.3"))
        let other = try #require(SemanticVersion("1.2.3"))
        #expect(one == other)
        #expect(!(one < other))
        #expect(!(one > other))
    }
}
