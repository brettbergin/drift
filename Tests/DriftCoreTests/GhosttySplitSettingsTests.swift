import Foundation
import Testing
@testable import DriftCore

/// The two Ghostty settings about splits that drift follows: how far a
/// pane without the keyboard is faded, and the color of the line between
/// panes. Behavior is from Ghostty 1.4.0's reference for each key.
@Suite("Ghostty split settings")
struct GhosttySplitSettingsTests: GhosttyTesting {
    @Test("By default an unfocused split is at 0.7 and the divider's color is Ghostty's choice")
    func defaults() throws {
        let appearance = try resolve("font-size = 14\n").appearance
        #expect(appearance.unfocusedSplitOpacity == 0.7)
        #expect(appearance.splitDividerColor == nil)
        #expect(GhosttyAppearance().unfocusedSplitOpacity == 0.7)
        #expect(GhosttyAppearance().splitDividerColor == nil)
    }

    @Test("Both are read from the configuration")
    func read() throws {
        let result = try resolve("""
        unfocused-split-opacity = 0.85
        split-divider-color = #5c5c5c
        """)
        #expect(result.appearance.unfocusedSplitOpacity == 0.85)
        #expect(result.appearance.splitDividerColor == rgb(0x5C5C5C))
        #expect(result.diagnostics == [])
    }

    // "A value outside of the range 0.15 to 1 will be clamped to the
    // nearest valid value."
    @Test("The opacity is kept between 0.15 and 1", arguments: [
        ("0", 0.15), ("0.1", 0.15), ("0.15", 0.15), ("1", 1.0), ("3", 1.0), ("-2", 0.15),
    ])
    func clamped(value: String, expected: Double) throws {
        let result = try resolve("unfocused-split-opacity = \(value)\n")
        #expect(result.appearance.unfocusedSplitOpacity == expected)
        #expect(result.diagnostics == [])
    }

    @Test("A value drift cannot read is reported and the earlier one stays")
    func invalid() throws {
        let result = try resolve("""
        unfocused-split-opacity = 0.5
        unfocused-split-opacity = faint
        split-divider-color = #112233
        split-divider-color = nope
        unfocused-split-opacity = nan
        """)
        #expect(result.appearance.unfocusedSplitOpacity == 0.5)
        #expect(result.appearance.splitDividerColor == rgb(0x112233))
        #expect(result.diagnostics == [
            diagnostic(.invalidValue(key: "unfocused-split-opacity", value: "faint"), line: 2),
            diagnostic(.invalidValue(key: "split-divider-color", value: "nope"), line: 4),
            diagnostic(.invalidValue(key: "unfocused-split-opacity", value: "nan"), line: 5),
        ])
    }

    @Test("An empty value puts each back to its default; a later line wins")
    func reset() throws {
        let result = try resolve("""
        unfocused-split-opacity = 0.5
        unfocused-split-opacity =
        split-divider-color = #112233
        split-divider-color =
        """)
        #expect(result.appearance.unfocusedSplitOpacity == 0.7)
        #expect(result.appearance.splitDividerColor == nil)
        #expect(result.diagnostics == [])

        let later = try resolve("split-divider-color = #112233\nsplit-divider-color = 445566\n")
        #expect(later.appearance.splitDividerColor == rgb(0x445566))
    }

    @Test("A key with no value at all is reported")
    func missingValue() throws {
        let result = try resolve("unfocused-split-opacity\nsplit-divider-color\n")
        #expect(result.appearance.unfocusedSplitOpacity == 0.7)
        #expect(result.appearance.splitDividerColor == nil)
        #expect(result.diagnostics == [
            diagnostic(.missingValue(key: "unfocused-split-opacity"), line: 1),
            diagnostic(.missingValue(key: "split-divider-color"), line: 2),
        ])
    }
}
