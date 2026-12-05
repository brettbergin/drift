import Foundation
import Testing
@testable import DriftCore

/// What the views of git show, worked out with no window: a file's
/// changes a row at a time, a file's lines in runs by who last changed
/// them, and the lines of the log's graph.
@Suite("Git views")
struct GitViewsTests {
    private func line(_ kind: Git.Line.Kind, _ text: String, _ within: [Range<Int>] = []) -> Git.Line {
        Git.Line(kind: kind, text: text, noNewline: false, within: within)
    }

    /// A row as a test reads it: its kind, its numbers, and its text.
    private func said(_ row: DiffSheet.Row) -> String {
        let number = { (number: Int?) in number.map(String.init) ?? "-" }
        return "\(row.kind) \(number(row.old)) \(number(row.new)) \(row.text)"
    }

    private var notStaged: Git.FileDiff {
        Git.FileDiff(path: "f.txt", from: nil, hunks: [
            Git.Hunk(oldStart: 1, oldCount: 2, newStart: 1, newCount: 2, section: "", lines: [
                line(.context, "line 1"), line(.removed, "line 2", [5..<6]), line(.added, "line two", [5..<8]),
            ]),
            Git.Hunk(oldStart: 9, oldCount: 1, newStart: 9, newCount: 2, section: "fn x() {", lines: [
                line(.context, "line 9"), line(.added, "line 9 and a half"),
            ]),
        ], binary: false, untracked: false)
    }

    private var staged: Git.FileDiff {
        Git.FileDiff(path: "f.txt", from: nil, hunks: [
            Git.Hunk(oldStart: 5, oldCount: 1, newStart: 5, newCount: 0, section: "", lines: [line(.removed, "line 5")]),
        ], binary: false, untracked: false)
    }

    // MARK: A file's changes

    @Test("A file's changes are what is staged, then what is not, a heading for each part and a row for each hunk and line")
    func rows() throws {
        let sheet = DiffSheet(path: "f.txt", notStaged: notStaged, staged: staged)
        #expect(sheet.rows.map(said) == [
            "heading - - Staged",
            "hunk - - @@ -5 +5,0 @@",
            "removed 5 - line 5",
            "heading - - Changes",
            "hunk - - @@ -1,2 +1,2 @@",
            "context 1 1 line 1",
            "removed 2 - line 2",
            "added - 2 line two",
            "hunk - - @@ -9 +9,2 @@ fn x() {",
            "context 9 9 line 9",
            "added - 10 line 9 and a half",
        ])
        #expect(sheet.hunks == [
            DiffSheet.HunkID(part: .staged, index: 0), DiffSheet.HunkID(part: .notStaged, index: 0),
            DiffSheet.HunkID(part: .notStaged, index: 1),
        ])
        // Each line knows its hunk, so that a click on it is a click
        // on the hunk.
        try #require(sheet.rows.count == 11)
        #expect(sheet.rows[7].hunk == DiffSheet.HunkID(part: .notStaged, index: 0))
        #expect(sheet.rows[0].hunk == nil)
        // What changed inside a line is in places Swift's strings count.
        #expect(sheet.rows[7].marks == [5..<8])
    }

    @Test("What can be done to a hunk is what its part allows: stage or discard what is not staged, unstage what is")
    func actions() throws {
        let sheet = DiffSheet(path: "f.txt", notStaged: notStaged, staged: staged)
        try #require(sheet.hunks.count == 3)
        #expect(sheet.actions(for: sheet.hunks[0]) == [.unstage])
        #expect(sheet.actions(for: sheet.hunks[1]) == [.stage, .discard])
        let commit = DiffSheet(path: "f.txt", commit: "abc1234", diff: notStaged)
        #expect(commit.rows.first.map(said) == "heading - - abc1234")
        #expect(commit.hunks.allSatisfy { commit.actions(for: $0).isEmpty }, "what a commit did is only looked at")
    }

    @Test("A file with no changes, or that is not text, says so in a row")
    func notes() {
        let none = Git.FileDiff(path: "f.txt", from: nil, hunks: [], binary: false, untracked: false)
        #expect(DiffSheet(path: "f.txt", notStaged: none, staged: none).rows.map(said) == ["note - - No changes"])
        let binary = Git.FileDiff(path: "f.png", from: nil, hunks: [], binary: true, untracked: false)
        #expect(DiffSheet(path: "f.png", notStaged: binary, staged: none).rows.map(said) == [
            "heading - - Changes", "note - - Not text: there are no lines to show",
        ])
        #expect(DiffSheet(path: "f.png", notStaged: binary, staged: none).hunks.isEmpty)
    }

    @Test("The selection is a hunk: it moves between hunks, stops at the ends, and stays near where it was when the changes are read again")
    func selection() {
        var sheet = DiffSheet(path: "f.txt", notStaged: notStaged, staged: staged)
        #expect(sheet.selection == 0, "the first hunk, once there is one")
        sheet.move(by: 1)
        sheet.move(by: 1)
        sheet.move(by: 1)
        #expect(sheet.selected == DiffSheet.HunkID(part: .notStaged, index: 1))
        sheet.move(by: -5)
        #expect(sheet.selected == sheet.hunks.first)
        // The second unstaged hunk is staged: it goes, and the
        // selection stays on the part it was in.
        sheet.select(DiffSheet.HunkID(part: .notStaged, index: 1))
        var fewer = notStaged
        fewer.hunks.removeLast()
        sheet.update(notStaged: fewer, staged: staged)
        #expect(sheet.selected == DiffSheet.HunkID(part: .notStaged, index: 0))
        sheet.update(notStaged: nil, staged: nil)
        #expect(sheet.selection == nil)
    }

    @Test("A place in UTF-8 is read as the same place in UTF-16, and one off the text's characters is dropped")
    func places() {
        #expect(Git.Line.utf16("café au lait", [6..<13]) == [5..<12])
        #expect(Git.Line.utf16("a😀b", [1..<5, 5..<6]) == [1..<3, 3..<4])
        #expect(Git.Line.utf16("é", [1..<2, 0..<9]) == [], "inside a character, or past the end")
    }

    // MARK: Blame

    private func blamed(_ line: UInt64, _ commit: String, _ summary: String, committed: Bool = true) -> Git.BlameLine {
        Git.BlameLine(line: line, commit: commit, committed: committed, author: "Ada", time: 1_767_323_045, summary: summary)
    }

    @Test("A file's lines are put in runs by the commit that last changed them, and a run says whose it is at its top")
    func blameRuns() {
        let zero = String(repeating: "0", count: 40)
        let sheet = BlameSheet([
            blamed(0, "a1b2c3d4", "first"), blamed(1, "a1b2c3d4", "first"), blamed(2, "a1b2c3d4", "first"),
            blamed(3, "e5f6", "second"), blamed(4, zero, "", committed: false), blamed(5, "a1b2c3d4", "first"),
        ])
        #expect(sheet.runs.map(\.lines) == [0..<3, 3..<4, 4..<5, 5..<6], "the same commit again later is a run of its own")
        #expect(sheet.runs.map(\.commit) == ["a1b2c3d4", "e5f6", zero, "a1b2c3d4"])
        let day = Git.day(1_767_323_045)
        #expect((0..<6).map { sheet.gutter(at: $0) } == [
            "a1b2c3d  Ada  \(day)", "first", "", "e5f6  Ada  \(day)", "Not committed yet", "a1b2c3d  Ada  \(day)",
        ])
        #expect(sheet.run(at: 2)?.commit == "a1b2c3d4")
        #expect(sheet.run(at: 9) == nil)
        #expect(sheet.startsRun(3) && !sheet.startsRun(2))
    }

    // MARK: The graph

    @Test("A row of the graph is drawn as strokes: lines passing, lines coming into the commit, and lines going on from it")
    func strokes() {
        typealias Stroke = Git.GraphRow.Stroke
        // A merge, at the top: it goes on down in two columns.
        let merge = Git.GraphRow(column: 0, joins: [], through: [], forks: [0, 1])
        #expect(merge.strokes == [Stroke(from: 0, .middle, to: 0, .bottom), Stroke(from: 0, .middle, to: 1, .bottom)])
        // A commit on the side line, with main's line passing it by.
        let side = Git.GraphRow(column: 1, joins: [1], through: [0], forks: [1])
        #expect(side.strokes == [
            Stroke(from: 0, .top, to: 0, .bottom), Stroke(from: 1, .top, to: 1, .middle), Stroke(from: 1, .middle, to: 1, .bottom),
        ])
        // Where the two lines meet.
        let base = Git.GraphRow(column: 0, joins: [0, 1], through: [], forks: [])
        #expect(base.strokes == [Stroke(from: 0, .top, to: 0, .middle), Stroke(from: 1, .top, to: 0, .middle)])
        #expect([merge, side, base].map(\.width) == [2, 2, 2])
        #expect(Git.GraphRow(column: 0, joins: [], through: [3], forks: []).width == 4)
    }
}
