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

    // MARK: Some lines of a hunk

    @Test("Lines of a hunk are chosen a row at a time, and what is chosen is counted in the hunk's lines, changes only")
    func choosingLines() throws {
        var sheet = DiffSheet(path: "f.txt", notStaged: notStaged, staged: staged)
        // heading, hunk, line 5; heading, hunk, line 1, line 2, line two, hunk, line 9, line 9 and a half.
        #expect(sheet.rows.map(\.kind) == [.heading, .hunk, .removed, .heading, .hunk, .context, .removed, .added, .hunk, .context, .added])
        #expect(sheet.lines == nil && sheet.chosenLines.isEmpty, "a hunk whole, until a line is chosen")

        sheet.selectLine(7)
        #expect(sheet.selected == DiffSheet.HunkID(part: .notStaged, index: 0), "a line's hunk is the one selected")
        #expect(sheet.lines == 7...7)
        #expect(sheet.chosenLines == [2], "the hunk's third line")

        // Extended back over the line before it and the one that did
        // not change: only changes count.
        sheet.selectLine(5, extending: true)
        #expect(sheet.lines == 5...7)
        #expect(sheet.chosenLines == [1, 2])
        // Not past the hunk's own lines.
        sheet.selectLine(10, extending: true)
        #expect(sheet.lines == 10...10, "a line of another hunk is chosen by itself there")
        #expect(sheet.selected == DiffSheet.HunkID(part: .notStaged, index: 1))
        #expect(sheet.chosenLines == [1])

        // A row that is no line chooses none.
        sheet.selectLine(4)
        #expect(sheet.lines == nil)
        #expect(sheet.selected == DiffSheet.HunkID(part: .notStaged, index: 0))
    }

    @Test("The keyboard goes into a hunk at its first change, moves a line at a time inside it, and comes out to the hunk whole")
    func movingByLine() throws {
        var sheet = DiffSheet(path: "f.txt", notStaged: notStaged, staged: nil)
        // heading, hunk, line 1, line 2, line two, hunk, line 9, line 9 and a half.
        sheet.moveLine(by: 1)
        #expect(sheet.lines == 3...3, "the first line that changed")
        sheet.moveLine(by: 1, extending: true)
        #expect(sheet.lines == 3...4)
        #expect(sheet.chosenLines == [1, 2])
        sheet.moveLine(by: 1, extending: true)
        #expect(sheet.lines == 3...4, "it stops at the hunk's last line")
        sheet.moveLine(by: -1)
        #expect(sheet.lines == 3...3, "moving without extending leaves one line chosen, the one moved to")
        sheet.moveLine(by: -1)
        sheet.moveLine(by: -1)
        #expect(sheet.lines == 2...2, "and at its first")
        sheet.clearLines()
        #expect(sheet.lines == nil && sheet.selected == DiffSheet.HunkID(part: .notStaged, index: 0))
        // Moving to another hunk, or the changes read again, chooses
        // no lines.
        sheet.selectLine(4)
        sheet.move(by: 1)
        #expect(sheet.lines == nil)
        sheet.selectLine(7)
        sheet.update(notStaged: notStaged, staged: nil)
        #expect(sheet.lines == nil)
    }

    @Test("What a commit did has no lines to choose")
    func noLinesOfACommit() {
        var sheet = DiffSheet(path: "f.txt", commit: "a1b2c3d", diff: notStaged)
        sheet.selectLine(3)
        #expect(sheet.lines == nil && sheet.chosenLines.isEmpty)
    }

    // MARK: Color

    @Test("Each side of the changes is one text to color, and the colors of a text go to the rows its lines are")
    func color() throws {
        var sheet = DiffSheet(path: "f.txt", notStaged: notStaged, staged: nil)
        let old = sheet.text(of: .old)
        let new = sheet.text(of: .new)
        #expect(old.text == "line 1\nline 2\nline 9")
        #expect(old.rows == [2, 3, 6])
        #expect(new.text == "line 1\nline two\nline 9\nline 9 and a half")
        #expect(new.rows == [2, 4, 6, 7])

        // "line" of each old line a keyword; "two" and "half" on the new.
        sheet.color(
            old: [SyntaxStretch(range: 0..<4, role: .keyword), SyntaxStretch(range: 7..<11, role: .keyword), SyntaxStretch(range: 14..<18, role: .keyword)],
            new: [SyntaxStretch(range: 12..<15, role: .string), SyntaxStretch(range: 36..<40, role: .number)]
        )
        // A line that did not change is colored as the new side has it.
        #expect(sheet.rows[2].colors == [])
        #expect(sheet.rows[3].colors == [SyntaxStretch(range: 0..<4, role: .keyword)], "in places of the row's own text")
        #expect(sheet.rows[4].colors == [SyntaxStretch(range: 5..<8, role: .string)])
        #expect(sheet.rows[7].colors == [SyntaxStretch(range: 13..<17, role: .number)])
        #expect(sheet.rows[1].colors == [] && sheet.rows[0].colors == [])

        // Asked for with something that colors a text.
        var again = DiffSheet(path: "f.txt", notStaged: notStaged, staged: nil)
        var asked: [String] = []
        again.color { text in
            asked.append(text)
            return [SyntaxStretch(range: 0..<4, role: .keyword)]
        }
        #expect(asked == [old.text, new.text])
        #expect(again.rows[2].colors == [SyntaxStretch(range: 0..<4, role: .keyword)])
    }

    // MARK: The log, a page at a time

    @Test("A page of the log is put after the pages before it, and the log says what its graph is still waiting for")
    func pages() throws {
        func commit(_ id: String) -> Git.Commit {
            Git.Commit(id: id, parents: [], author: "Ada", email: "", time: 0, refs: [], subject: id)
        }
        let row = Git.GraphRow(column: 0, joins: [0], through: [], forks: [0])
        var log = Git.Log(commits: [commit("c"), commit("b")], graph: [row, row], waiting: ["a", nil, "s"])
        #expect(log.waiting == ["a", nil, "s"])
        log.append(Git.Log(commits: [commit("a")], graph: [row], waiting: []))
        #expect(log.commits.map(\.id) == ["c", "b", "a"])
        #expect(log.graph.count == 3)
        #expect(log.waiting == [])
        // What the engine says, read.
        let read = try JSONDecoder().decode(Git.Log.self, from: Data(#"{"commits": [], "graph": [], "waiting": ["a", null]}"#.utf8))
        #expect(read.waiting == ["a", nil])
        #expect(try JSONDecoder().decode(Git.Log.self, from: Data(#"{"commits": [], "graph": []}"#.utf8)).waiting == [])
    }

    // MARK: A conflict

    /// What `git.conflicts` says of a file in conflict in two places,
    /// the first with what was there before.
    private static let conflicted = #"""
    {"regions": [
      {"start_line": 1, "end_line": 8, "ours_label": "HEAD", "base_label": "base", "theirs_label": "topic",
       "ours": ["ours 1\n", "ours 2\n"], "base": ["was\n"], "theirs": ["theirs 1\r\n"], "key": "00000000000000aa"},
      {"start_line": 10, "end_line": 13, "ours_label": "HEAD", "base_label": null, "theirs_label": "topic",
       "ours": [], "base": null, "theirs": ["added by them"], "key": "00000000000000bb"}
    ]}
    """#

    @Test("Filtering keeps row identities, indexes incoming pages once and never draws false ancestry")
    func timeline() {
        func page(_ id: String, _ subject: String, column: Int) -> Git.Log {
            let commit = Git.Commit(id: id, parents: [], author: "Ada", email: "ada@example.org",
                                    time: 1_767_323_045, refs: ["tag: ship"], subject: subject)
            return Git.Log(commits: [commit], graph: [.init(column: column, joins: [], through: [], forks: [])])
        }
        var timeline = GitTimeline()
        timeline.append(page("123456789", "Tidy README", column: 1))
        timeline.filter("  ADA   fix ")
        #expect(timeline.count == 0)
        timeline.append(page("abcdef012", "Fix file", column: 2))
        #expect(timeline.count == 1)
        #expect(timeline.commit(at: 0)?.id == "abcdef012")
        #expect(timeline.graph(at: 0) == nil)
        for term in ["abcDEF", "ada@EXAMPLE.org", "SHIP", Git.day(1_767_323_045)] {
            timeline.filter(term)
            #expect(timeline.position(of: "abcdef012") != nil)
        }
        timeline.filter("")
        #expect(timeline.count == 2)
        #expect(timeline.columns == 3)
        #expect(timeline.graph(at: 0)?.column == 1)
        #expect(timeline.position(of: "abcdef012") == 1)
    }

    private func conflicts() throws -> Git.Conflicts {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try decoder.decode(Git.Conflicts.self, from: Data(Self.conflicted.utf8))
    }

    @Test("What git says of a file in conflict is read: each place's lines, whose they are, and the key it is settled by")
    func conflictsRead() throws {
        let read = try conflicts()
        #expect(read.regions.count == 2)
        #expect(read.regions[0].startLine == 1 && read.regions[0].endLine == 8)
        #expect(read.regions[0].key == "00000000000000aa" && read.regions[1].key == "00000000000000bb")
        #expect(read.regions[0].base == ["was\n"] && read.regions[1].base == nil)
        let sheet = ConflictSheet(read)
        #expect(sheet.regions.map(\.key) == ["00000000000000aa", "00000000000000bb"], "the key is kept, to be sent back")
        #expect(sheet.regions[0].lines == 1..<9)
        #expect(sheet.regions[0].ours == ["ours 1", "ours 2"], "lines are shown without their endings")
        #expect(sheet.regions[0].theirs == ["theirs 1"])
        #expect(sheet.regions[1].theirs == ["added by them"])
    }

    @Test("A file in conflict is shown a place at a time, each settled with our side, theirs, or both")
    func conflictRows() throws {
        var sheet = DiffSheet(path: "f.txt", conflicts: ConflictSheet(try conflicts()))
        #expect(sheet.rows.map { "\($0.kind) \($0.text)" } == [
            "heading Conflicts",
            "hunk Conflict 1 of 2, lines 2 to 9",
            "note Ours: HEAD", "ours ours 1", "ours ours 2",
            "note Before: base", "base was",
            "note Theirs: topic", "theirs theirs 1",
            "hunk Conflict 2 of 2, lines 11 to 14",
            "note Ours: HEAD", "note Theirs: topic", "theirs added by them",
        ])
        let first = DiffSheet.HunkID(part: .conflict, index: 0)
        #expect(sheet.hunks == [first, DiffSheet.HunkID(part: .conflict, index: 1)])
        #expect(sheet.selected == first)
        #expect(sheet.actions(for: first) == [.takeOurs, .takeTheirs, .takeBoth])
        #expect(sheet.rows[3].old == 3 && sheet.rows[8].old == 8, "a line's number is its own in the file")
        sheet.selectLine(3)
        #expect(sheet.lines == nil, "a place is settled whole")
        #expect(DiffSheet(path: "f.txt", conflicts: ConflictSheet(Git.Conflicts(regions: []))).rows.map(\.text) == [
            "Conflicts", "No conflict marks are left: stage the file to settle it",
        ])
    }
}
