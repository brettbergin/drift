import Testing
@testable import DriftCore

/// What a terminal would show of what a program printed: the text, and
/// the stretches of it in a color, bold, or underlined, from the SGR
/// escapes ("ESC [ ... m") it printed around them.
@Suite("TerminalText")
struct TerminalTextTests {
    private typealias Style = TerminalText.Style
    private typealias Run = TerminalText.Run

    /// All of `chunks`, read one after another.
    private func read(_ chunks: [String]) -> (text: String, runs: [Run]) {
        var reader = TerminalText()
        var text = ""
        var runs: [Run] = []
        for chunk in chunks {
            let part = reader.take(chunk)
            text += part.text
            runs += part.runs
        }
        let rest = reader.finish()
        return (text + rest.text, runs + rest.runs)
    }

    private func read(_ text: String) -> (text: String, runs: [Run]) {
        read([text])
    }

    private func fg(_ index: Int) -> Style {
        Style(foreground: .palette(index))
    }

    @Test("Plain text is itself, with no runs")
    func plain() {
        let seen = read("hello\nworld\n")
        #expect(seen.text == "hello\nworld\n")
        #expect(seen.runs.isEmpty)
    }

    @Test("The sixteen colors, foreground and background, and back to the default")
    func sixteen() {
        let seen = read("a \u{1b}[31mred\u{1b}[0m b \u{1b}[92mbright\u{1b}[39m c \u{1b}[44mon blue\u{1b}[49m d \u{1b}[103mx\u{1b}[m")
        #expect(seen.text == "a red b bright c on blue d x")
        #expect(seen.runs == [
            Run(line: 0, start: 2, end: 5, style: fg(1)),
            Run(line: 0, start: 8, end: 14, style: fg(10)),
            Run(line: 0, start: 17, end: 24, style: Style(background: .palette(4))),
            Run(line: 0, start: 27, end: 28, style: Style(background: .palette(11))),
        ])
    }

    @Test("256 colors and true color, with semicolons or colons")
    func extended() {
        let seen = read(
            "\u{1b}[38;5;208mo\u{1b}[0m\u{1b}[48;5;17mb\u{1b}[0m\u{1b}[38;2;10;20;30mt\u{1b}[0m\u{1b}[38:2::1:2:3mc\u{1b}[38:5:99md\u{1b}[0m"
        )
        #expect(seen.text == "obtcd")
        #expect(seen.runs == [
            Run(line: 0, start: 0, end: 1, style: fg(208)),
            Run(line: 0, start: 1, end: 2, style: Style(background: .palette(17))),
            Run(line: 0, start: 2, end: 3, style: Style(foreground: .rgb(RGBColor(red: 10, green: 20, blue: 30)))),
            Run(line: 0, start: 3, end: 4, style: Style(foreground: .rgb(RGBColor(red: 1, green: 2, blue: 3)))),
            Run(line: 0, start: 4, end: 5, style: fg(99)),
        ])
    }

    @Test("Bold and underline, on their own and together, each turned off by its own code or by reset")
    func boldAndUnderline() {
        let seen = read("\u{1b}[1mB\u{1b}[22m \u{1b}[4mU\u{1b}[24m \u{1b}[1;4;32mall\u{1b}[0m.")
        #expect(seen.text == "B U all.")
        #expect(seen.runs == [
            Run(line: 0, start: 0, end: 1, style: Style(bold: true)),
            Run(line: 0, start: 2, end: 3, style: Style(underline: true)),
            Run(line: 0, start: 4, end: 7, style: Style(foreground: .palette(2), bold: true, underline: true)),
        ])
    }

    @Test("A style goes on across lines, a run for each line, and across pieces")
    func acrossLines() {
        let seen = read(["\u{1b}[33mone\ntw", "o\u{1b}[0m three\n"])
        #expect(seen.text == "one\ntwo three\n")
        #expect(seen.runs == [
            Run(line: 0, start: 0, end: 3, style: fg(3)),
            Run(line: 1, start: 0, end: 2, style: fg(3)),
            Run(line: 1, start: 2, end: 3, style: fg(3)),
        ])
    }

    @Test("An escape cut in two between pieces is read whole")
    func splitEscape() {
        let seen = read(["x\u{1b}", "[3", "1mred\u{1b}[", "0m"])
        #expect(seen.text == "xred")
        #expect(seen.runs == [Run(line: 0, start: 1, end: 4, style: fg(1))])
    }

    @Test("Columns are in UTF-16 units, as the editor counts them")
    func columns() {
        let seen = read("\u{1d11e}\u{e9} \u{1b}[35mz\u{1b}[0m")
        #expect(seen.runs == [Run(line: 0, start: 4, end: 5, style: fg(5))])
    }

    @Test("Everything else a terminal acts on is left out, as before")
    func other() {
        #expect(read("\u{1b}]0;a title\u{07}text").text == "text")
        #expect(read("\u{1b}[2K\u{1b}[1Gline").text == "line")
        #expect(read("one\r\ntwo\r\n").text == "one\ntwo\n")
        #expect(read("10%\r50%\r100%\n").text == "10%\n50%\n100%\n")
        // A line ending cut between pieces is still one line ending.
        #expect(read(["one\r", "\ntwo"]).text == "one\ntwo")
        #expect(read("plain text, [not] an escape").text == "plain text, [not] an escape")
    }

    @Test("Text written around it by someone else moves where its runs are")
    func skipping() {
        var reader = TerminalText()
        _ = reader.take("\u{1b}[31m")
        reader.skip("$ make\n> ")
        let seen = reader.take("red\n")
        #expect(seen.runs == [Run(line: 1, start: 2, end: 5, style: fg(1))])
        reader.skip("typed\n")
        #expect(reader.take("more").runs == [Run(line: 3, start: 0, end: 4, style: fg(1))])
    }

    @Test("The 256 colors: the theme's sixteen, a cube of colors, and grays")
    func palette() {
        let sixteen = (0..<16).map { RGBColor(red: UInt8($0), green: 0, blue: 0) }
        #expect(TerminalText.Color.palette(9).rgb(sixteen) == sixteen[9])
        #expect(TerminalText.Color.palette(16).rgb(sixteen) == RGBColor(red: 0, green: 0, blue: 0))
        #expect(TerminalText.Color.palette(196).rgb(sixteen) == RGBColor(red: 255, green: 0, blue: 0))
        #expect(TerminalText.Color.palette(110).rgb(sixteen) == RGBColor(red: 135, green: 175, blue: 215))
        #expect(TerminalText.Color.palette(232).rgb(sixteen) == RGBColor(red: 8, green: 8, blue: 8))
        #expect(TerminalText.Color.palette(255).rgb(sixteen) == RGBColor(red: 238, green: 238, blue: 238))
        #expect(TerminalText.Color.rgb(RGBColor(red: 1, green: 2, blue: 3)).rgb(sixteen) == RGBColor(red: 1, green: 2, blue: 3))
    }
}
