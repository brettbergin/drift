import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The marks beside a file's lines that say how each stands against
/// what git's index holds, and what is done from them: going from one
/// change to the next, and staging or discarding the change the caret
/// is in.
@MainActor
@Suite("Changed lines in a window")
struct GitLinesWindowTests {
    private final class Kept {
        var folders: [RepoFolder] = []
    }

    private let kept = Kept()

    static let twenty = (1...20).map { "line \($0)\n" }.joined()

    /// Twenty lines of which the second has changed, one has been put
    /// in after the tenth, and the fifteenth is gone.
    static let changed = twenty
        .replacingOccurrences(of: "line 2\n", with: "line two\n")
        .replacingOccurrences(of: "line 10\n", with: "line 10\nline ten and a half\n")
        .replacingOccurrences(of: "line 15\n", with: "")

    /// A repository whose `long.txt` is twenty committed lines, changed
    /// since as `text` says, with a window on it, `long.txt` in front,
    /// and everything asked of git answered.
    private func window(_ text: String = GitLinesWindowTests.changed) throws -> (EditorWindowController, RepoFolder) {
        let folder = try RepoFolder()
        try folder.write("long.txt", Self.twenty)
        try folder.commit("twenty lines")
        try folder.write("long.txt", text)
        kept.folders.append(folder)
        let controller = try folder.window()
        controller.openFile("long.txt")
        try settle(controller)
        return (controller, folder)
    }

    /// Waits until git has answered everything the window has asked,
    /// and every document it has open has been compared as it is.
    private func settle(_ controller: EditorWindowController) throws {
        let deadline = Date().addingTimeInterval(30)
        while Date() < deadline {
            if let asked = controller.gitAsked.first {
                try controller.git.wait(for: asked, timeout: 30)
                continue
            }
            let behind = try controller.tabs.map(\.document).first { try !controller.git.lines(of: $0).current }
            guard let behind else { return }
            try controller.git.wait(forLinesOf: behind, timeout: 0.1)
        }
        Issue.record("git never caught up")
    }

    private func runs(_ controller: EditorWindowController) throws -> [String] {
        try controller.git.lines(of: controller.editorDocument).changes.map { "\($0.kind.rawValue) \($0.line)+\($0.count)" }
    }

    private func caretLine(_ controller: EditorWindowController) throws -> UInt64 {
        try controller.editorDocument.info().caret.line
    }

    // MARK: Marks

    @Test("The file in front is compared with what the index holds of it")
    func compared() throws {
        let (controller, folder) = try window()
        #expect(try runs(controller) == ["modified 1+1", "added 10+1", "removed 15+0"])
        // And a file opened afterwards.
        try folder.write("a.txt", "a\nand more\n")
        controller.openFile("a.txt")
        try settle(controller)
        #expect(try runs(controller) == ["added 1+1"])
        // One git does not know has nothing to be compared with.
        try folder.write("new.txt", "new\n")
        controller.openFile("new.txt")
        try settle(controller)
        #expect(try controller.git.lines(of: controller.editorDocument).tracked == false)
    }

    /// How many pixels of the margin beside line `row` are plainly
    /// red, green, and blue.
    private func margin(_ image: NSBitmapImageRep, _ view: EditorView, row: Int) -> (red: Int, green: Int, blue: Int) {
        let scale = CGFloat(image.pixelsWide) / image.size.width
        let top = view.textOrigin.y + CGFloat(row) * view.lineHeight
        var (red, green, blue) = (0, 0, 0)
        // From just above the line to its bottom: what was taken from
        // above a line is marked at its top edge.
        for y in Int((top - 2) * scale)..<Int((top + view.lineHeight - 2) * scale) {
            for x in 0..<Int(8 * scale) {
                guard let color = image.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { continue }
                let (r, g, b) = (color.redComponent, color.greenComponent, color.blueComponent)
                if r > 0.3, r > g * 1.5, r > b * 1.5 { red += 1 }
                if g > 0.3, g > r * 1.5, g > b * 1.5 { green += 1 }
                if b > 0.3, b > r * 1.5, b > g * 1.5 { blue += 1 }
            }
        }
        return (red, green, blue)
    }

    @Test("Each changed line is marked in the margin: a bar for a new or changed line, a notch where lines are gone")
    func drawing() throws {
        let (controller, _) = try window()
        var theme = EditorTheme.standard
        theme.background = .black
        theme.text = .clear
        theme.currentLine = .clear
        theme.caret = .clear
        theme.syntax = Array(repeating: NSColor.clear, count: SyntaxRole.allCases.count)
        theme.bracketMark = .clear
        // New lines pure green, changed ones pure blue, where lines are
        // gone pure red.
        theme.changeMarks = [
            NSColor(srgbRed: 0, green: 1, blue: 0, alpha: 1), NSColor(srgbRed: 0, green: 0, blue: 1, alpha: 1),
            NSColor(srgbRed: 1, green: 0, blue: 0, alpha: 1),
        ]
        controller.theme = theme
        let view = controller.editor
        let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        view.cacheDisplay(in: view.bounds, to: bitmap)
        let scale = CGFloat(bitmap.pixelsWide) / bitmap.size.width
        let tall = Int(view.lineHeight * scale)

        let changedLine = margin(bitmap, view, row: 1)
        #expect(changedLine.blue >= tall && changedLine.green == 0 && changedLine.red == 0, "\(changedLine)")
        let newLine = margin(bitmap, view, row: 10)
        #expect(newLine.green >= tall && newLine.blue == 0 && newLine.red == 0, "\(newLine)")
        // The line that `line 15` was above: a notch at its top, and
        // not a bar down its side.
        let below = margin(bitmap, view, row: 15)
        #expect(below.red > 0 && below.red < tall * 3 && below.green == 0 && below.blue == 0, "\(below)")
        // Nothing beside what has not changed.
        for row in [0, 3, 8, 12, 18] {
            #expect(margin(bitmap, view, row: row) == (0, 0, 0), "row \(row)")
        }
    }

    @Test("A changed line that wraps has its bar down every row it takes")
    func drawingWrapped() throws {
        let long = String(repeating: "word ", count: 80)
        let (controller, _) = try window(GitLinesWindowTests.twenty.replacingOccurrences(of: "line 2\n", with: long + "\n"))
        var theme = EditorTheme.standard
        theme.background = .black
        theme.text = .clear
        theme.currentLine = .clear
        theme.caret = .clear
        theme.syntax = Array(repeating: NSColor.clear, count: SyntaxRole.allCases.count)
        theme.bracketMark = .clear
        theme.changeMarks = [.clear, NSColor(srgbRed: 0, green: 0, blue: 1, alpha: 1), .clear]
        controller.theme = theme
        controller.wrapsLines = true
        controller.window?.layoutIfNeeded()
        let view = controller.editor
        let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        view.cacheDisplay(in: view.bounds, to: bitmap)
        let tall = Int(view.lineHeight * CGFloat(bitmap.pixelsWide) / bitmap.size.width)
        // The first line takes one row; the second, which is the one
        // that changed, the rows after it.
        #expect(margin(bitmap, view, row: 0).blue == 0)
        #expect(margin(bitmap, view, row: 1).blue >= tall)
        #expect(margin(bitmap, view, row: 2).blue >= tall, "its second row too")
    }

    @Test("A file with unsaved text in it is left as it is when git changes the file on disk")
    func unsavedTextIsKept() throws {
        let (controller, folder) = try window()
        controller.goTo(TextPosition(line: 0, column: 0))
        controller.editor.insertText("typed ", replacementRange: NSRange(location: NSNotFound, length: 0))
        let typed = "typed " + Self.changed
        // The file's changes are discarded on disk through the engine
        // (not through this window, which would ask to save first).
        let workspace = try #require(controller.workspace)
        var reviewed = false
        let review = try controller.git.discard(["long.txt"], in: workspace, confirmed: false) { result in
            if case .success(.ask) = result { reviewed = true }
        }
        try controller.git.wait(for: review, timeout: 30)
        try #require(reviewed)
        let discarding = try controller.git.discard(["long.txt"], in: workspace, confirmed: true) { result in
            if case .success(.done) = result { return }
            Issue.record("The confirmed discard did not complete")
        }
        try controller.git.wait(for: discarding, timeout: 30)
        try settle(controller)
        #expect(try folder.read("long.txt") == Self.twenty, "git put the file back")
        #expect(try controller.editorDocument.text(in: TextRange(start: 0, end: 1_000_000)) == typed, "what was typed is still here")
    }

    @Test("What is typed is marked once it has been compared, and the window says there is something to hear")
    func typing() throws {
        let (controller, _) = try window(GitLinesWindowTests.twenty)
        #expect(try runs(controller).isEmpty)
        controller.goTo(TextPosition(line: 4, column: 0))
        controller.editor.insertText("x", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(controller.git.hasWork, "the window told git the text changed")
        try settle(controller)
        #expect(try runs(controller) == ["modified 4+1"])
        // A caret that only moves is no news for git.
        controller.goTo(TextPosition(line: 9, column: 0))
        #expect(!controller.git.hasWork)
    }

    // MARK: Going through them

    @Test("Next Change and Previous Change go through the changes in order, and round the ends")
    func stepping() throws {
        let (controller, _) = try window()
        controller.goTo(TextPosition(line: 0, column: 0))
        controller.goToNextChange(nil)
        #expect(try caretLine(controller) == 1)
        controller.goToNextChange(nil)
        #expect(try caretLine(controller) == 10)
        controller.goToNextChange(nil)
        #expect(try caretLine(controller) == 15, "where lines are gone: the line they were above")
        controller.goToNextChange(nil)
        #expect(try caretLine(controller) == 1, "round to the first")
        controller.goToPreviousChange(nil)
        #expect(try caretLine(controller) == 15, "and back round")
        controller.goToPreviousChange(nil)
        #expect(try caretLine(controller) == 10)
        // From inside a change, the next is the one after it.
        controller.goTo(TextPosition(line: 10, column: 3))
        controller.goToNextChange(nil)
        #expect(try caretLine(controller) == 15)
    }

    @Test("With nothing changed there is nowhere to go, and the commands are off")
    func nothingChanged() throws {
        let (controller, _) = try window(GitLinesWindowTests.twenty)
        let next = NSMenuItem(title: "", action: #selector(EditorWindowController.goToNextChange(_:)), keyEquivalent: "")
        let previous = NSMenuItem(title: "", action: #selector(EditorWindowController.goToPreviousChange(_:)), keyEquivalent: "")
        #expect(!controller.validateMenuItem(next) && !controller.validateMenuItem(previous))
        controller.goTo(TextPosition(line: 5, column: 0))
        controller.goToNextChange(nil)
        #expect(try caretLine(controller) == 5)
        let (changed, _) = try window()
        #expect(changed.validateMenuItem(next) && changed.validateMenuItem(previous))
    }

    // MARK: The change at the caret

    @Test("Stage Change stages the change the caret is in, and its mark goes")
    func stagingAChange() throws {
        let (controller, folder) = try window()
        controller.goTo(TextPosition(line: 10, column: 2))
        controller.stageChange(nil)
        try settle(controller)
        // The index has the line put in, and neither of the others.
        #expect(try folder.git("show", ":long.txt") == Self.twenty.replacingOccurrences(of: "line 10\n", with: "line 10\nline ten and a half\n"))
        #expect(try runs(controller) == ["modified 1+1", "removed 15+0"])
        #expect(controller.statusText.hasPrefix("Staged the change at line 11   "), "\(controller.statusText)")
    }

    @Test("With no change at the caret nothing is staged and why is said")
    func notStagingAChange() throws {
        let (controller, folder) = try window()
        controller.goTo(TextPosition(line: 18, column: 0))
        controller.stageChange(nil)
        try settle(controller)
        #expect(controller.statusText.hasPrefix("There is no change at the caret to stage   "), "\(controller.statusText)")
        #expect(try folder.git("show", ":long.txt") == Self.twenty)
    }

    /// `changed` with `typed` put at the start of its second line.
    private func typing(_ typed: String, in controller: EditorWindowController) {
        controller.goTo(TextPosition(line: 1, column: 0))
        controller.editor.insertText(typed, replacementRange: NSRange(location: NSNotFound, length: 0))
    }

    @Test("A change in text not yet saved is staged as it is typed, once the file is saved, which is asked first")
    func stagingUnsavedText() throws {
        let (controller, folder) = try window()
        typing("x", in: controller)
        let typed = Self.changed.replacingOccurrences(of: "line two\n", with: "xline two\n")
        // git stages what is on disk, which is not yet what is here.
        folder.agree = false
        controller.stageChange(nil)
        #expect(folder.questions.map(\.message) == ["Save long.txt first?"])
        #expect(folder.questions.first?.detail == "git stages the file as it is on disk, and what is typed here is not saved yet.")
        #expect(controller.gitAsked.isEmpty, "declined: git is not asked")
        try settle(controller)
        #expect(try folder.read("long.txt") == Self.changed, "nor is anything saved")
        #expect(try folder.git("show", ":long.txt") == Self.twenty)
        #expect(controller.statusText.hasPrefix("Nothing was staged: long.txt is not saved   "), "\(controller.statusText)")

        folder.agree = true
        controller.stageChange(nil)
        try settle(controller)
        #expect(folder.questions.count == 2)
        #expect(try folder.read("long.txt") == typed, "saved")
        #expect(try !controller.editorDocument.info().dirty)
        #expect(try folder.git("show", ":long.txt") == Self.twenty.replacingOccurrences(of: "line 2\n", with: "xline two\n"))
        #expect(controller.statusText.hasPrefix("Staged the change at line 2   "), "\(controller.statusText)")
    }

    @Test("A change in text not yet saved is discarded once the file is saved; both are asked first")
    func discardingUnsavedText() throws {
        let (controller, folder) = try window()
        typing("x", in: controller)
        folder.agree = true
        controller.discardChange(nil)
        try settle(controller)
        #expect(folder.questions.map(\.message) == ["Save long.txt first?", "Discard this change to long.txt?"])
        let without = Self.changed.replacingOccurrences(of: "line two\n", with: "line 2\n")
        #expect(try folder.read("long.txt") == without)
        #expect(try controller.editorDocument.text(in: TextRange(start: 0, end: 1_000_000)) == without, "the window shows what is on disk now")
    }

    @Test("Staging or discarding a whole file with unsaved text asks to save it first too")
    func wholeFileUnsaved() throws {
        let (controller, folder) = try window()
        typing("x", in: controller)
        controller.window?.makeFirstResponder(controller.editor)
        folder.agree = false
        controller.stageSelection(nil)
        controller.discardSelection(nil)
        #expect(folder.questions.map(\.message) == ["Save long.txt first?", "Save long.txt first?"])
        #expect(controller.gitAsked.isEmpty)
        #expect(controller.statusText.hasPrefix("Nothing was discarded: long.txt is not saved   "), "\(controller.statusText)")
        folder.agree = true
        controller.stageSelection(nil)
        try settle(controller)
        let typed = Self.changed.replacingOccurrences(of: "line two\n", with: "xline two\n")
        #expect(try folder.git("show", ":long.txt") == typed, "staged as typed")
    }

    @Test("Discard Change asks first; agreed to, the lines go back, on disk and in the window")
    func discardingAChange() throws {
        let (controller, folder) = try window()
        controller.goTo(TextPosition(line: 1, column: 0))
        folder.agree = false
        controller.discardChange(nil)
        try settle(controller)
        #expect(folder.questions.map(\.message) == ["Discard this change to long.txt?"])
        #expect(try folder.read("long.txt") == Self.changed, "refused: nothing goes")
        folder.agree = true
        controller.discardChange(nil)
        try settle(controller)
        let without = Self.changed.replacingOccurrences(of: "line two\n", with: "line 2\n")
        #expect(try folder.read("long.txt") == without)
        #expect(try controller.editorDocument.text(in: TextRange(start: 0, end: 1_000_000)) == without, "the window shows what is on disk now")
        #expect(try runs(controller) == ["added 10+1", "removed 15+0"])
    }

    @Test("Discarding a file's changes shows the file as it now is, if it is open")
    func discardingAnOpenFile() throws {
        let (controller, folder) = try window()
        controller.window?.makeFirstResponder(controller.editor)
        controller.discardSelection(nil)
        try settle(controller)
        #expect(try folder.read("long.txt") == Self.twenty)
        #expect(try controller.editorDocument.text(in: TextRange(start: 0, end: 1_000_000)) == Self.twenty)
        #expect(try runs(controller).isEmpty)
    }

    @Test("Once a file's changes are committed, none of its lines is marked")
    func afterACommit() throws {
        let (controller, _) = try window()
        controller.stageAll(nil)
        try settle(controller)
        #expect(try runs(controller).isEmpty, "all of it is in the index now")
        controller.changesPanel.messageField.stringValue = "Change the long file"
        controller.commitChanges(nil)
        try settle(controller)
        #expect(try runs(controller).isEmpty)
    }
}
