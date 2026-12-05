import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Run Task: the project's tasks in a list, and a tab for what one
/// prints when it is run. And Open Recent, the other list a window
/// offers about what is outside it.
@MainActor
@Suite("Tasks and recents")
struct TasksTests {
    private func window(_ files: [String: String]?) throws -> (EditorWindowController, TestFolder?) {
        _ = NSApplication.shared
        let session = try EngineSession()
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: 900, height: 500)
        )
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        // A plain shell: the tests are not about anybody's login files.
        controller.taskShell = "/bin/sh"
        guard let files else { return (controller, nil) }
        let folder = try TestFolder(files)
        let workspace = try Workspace.open(path: folder.path, in: session)
        try workspace.finishIndexing()
        controller.openFolder(workspace)
        return (controller, folder)
    }

    private let project = [
        "Makefile": "hello:\n\t@echo hello from make\n\nfail:\n\t@echo about to fail; exit 4\n",
        "web/package.json": "{\"name\": \"web\", \"scripts\": {\"dev\": \"vite\"}}",
    ]

    /// The text of the tab that is showing.
    private func shown(_ controller: EditorWindowController) throws -> String {
        try controller.editorDocument.text(in: TextRange(start: 0, end: 100_000))
    }

    /// Runs task number `index` of the window's list.
    private func run(_ index: Int, in controller: EditorWindowController) throws {
        let items = controller.taskItems()
        try #require(items.indices.contains(index), "the window offers \(items.count) tasks")
        items[index].run()
    }

    /// Waits for `done`, for as long as two minutes: a busy machine can take
    /// seconds to start a shell, and a quiet one returns at once.
    private func wait(until done: () -> Bool) async throws {
        let deadline = Date().addingTimeInterval(120)
        while !done(), Date() < deadline {
            try await Task.sleep(for: .milliseconds(10))
        }
    }

    @Test("Run Task lists the project's tasks: the command to run, with its name and where it runs")
    func listed() throws {
        let (controller, folder) = try window(project)
        _ = folder
        let items = controller.taskItems()
        #expect(items.map(\.title) == ["make hello", "make fail", "npm install", "npm run dev"])
        #expect(items.map(\.detail) == ["hello", "fail", "install in web", "dev in web"])
    }

    @Test("A folder with no tasks, and a window on no folder, have nothing to run")
    func nothingToRun() throws {
        let (plain, folder) = try window(["notes.txt": ""])
        _ = folder
        #expect(plain.taskItems().isEmpty)
        let (none, _) = try window(nil)
        #expect(none.taskItems().isEmpty)
    }

    @Test("Running a task opens a tab named for the command and shows what it prints and how it ended")
    func running() async throws {
        let (controller, folder) = try window(project)
        _ = folder
        try run(0, in: controller)
        #expect(controller.currentTab.title == "make hello")
        try await wait { controller.isRunningTask == false }
        #expect(try shown(controller) == "$ make hello\nhello from make\n\n[finished]\n")
        #expect(controller.tabBar.items.last?.isDirty == false, "output is not something unsaved")
    }

    @Test("A task that fails says what it exited with")
    func failing() async throws {
        let (controller, folder) = try window(project)
        _ = folder
        try run(1, in: controller)
        try await wait { controller.isRunningTask == false }
        let text = try shown(controller)
        #expect(text.hasPrefix("$ make fail\nabout to fail\n"))
        #expect(text.hasSuffix("\n[exit 2]\n"), "make's own status for a recipe that failed")
    }

    @Test("Running a task again starts over in the tab it has")
    func again() async throws {
        let (controller, folder) = try window(project)
        _ = folder
        try run(0, in: controller)
        try await wait { controller.isRunningTask == false }
        try run(0, in: controller)
        try await wait { controller.isRunningTask == false }
        #expect(controller.tabs.filter { $0.title == "make hello" }.count == 1)
        #expect(try shown(controller) == "$ make hello\nhello from make\n\n[finished]\n")
    }

    @Test("A task's tab closes without asking, stops the task, and is not part of the session")
    func closing() async throws {
        let (controller, folder) = try window([
            "Makefile": "slow:\n\t@echo started; sleep 600\n",
            "notes.txt": "x\n",
        ])
        controller.openFile("notes.txt")
        try run(0, in: controller)
        try await wait { (try? shown(controller))?.contains("started") == true }
        #expect(controller.isRunningTask)
        let saved = try #require(controller.sessionWindow())
        #expect(saved.tabs.isEmpty, "one document to bring back: the notes")
        #expect(saved.path == folder!.path + "/notes.txt")
        #expect(controller.drafts().isEmpty)
        #expect(controller.close(controller.currentTab))
        #expect(!controller.isRunningTask)
        #expect(controller.tabs.map(\.title) == ["notes.txt"])
    }

    @Test("Stop Task ends the task and says so")
    func stopping() async throws {
        let (controller, folder) = try window(["Makefile": "slow:\n\t@echo started; sleep 600\n"])
        _ = folder
        try run(0, in: controller)
        try await wait { (try? shown(controller))?.contains("started") == true }
        controller.stopTask(nil)
        try await wait { controller.isRunningTask == false }
        #expect(!controller.isRunningTask)
        #expect(try shown(controller).hasSuffix("\n[stopped]\n"))
    }

    @Test("A task's tab moved to another window goes on showing what the task prints, there")
    func moved() async throws {
        let (controller, folder) = try window([
            // It waits to be told to go on, so it is still running when
            // the tab is moved however slowly a busy machine gets there.
            "Makefile": "slow:\n\t@echo started; while [ ! -f go ]; do sleep 0.1; done; echo later\n",
            "notes.txt": "x\n",
        ])
        controller.openFile("notes.txt")
        try run(0, in: controller)
        try await wait { (try? shown(controller))?.contains("started") == true }
        let other = EditorWindowController(
            document: try EditorDocument.untitled(in: try #require(controller.workspace).session),
            contentSize: NSSize(width: 900, height: 500)
        )
        let tab = controller.currentTab
        controller.move(tab, to: other, at: 1)
        #expect(!controller.isRunningTask)
        #expect(other.isRunningTask, "the task went with its tab")
        try Data().write(to: URL(fileURLWithPath: folder!.path + "/go"))
        try await wait { other.isRunningTask == false }
        #expect(try shown(other) == "$ make slow\nstarted\nlater\n\n[finished]\n")
        #expect(controller.tabs.map(\.title) == ["notes.txt"])
        _ = folder
    }

    @Test("A task's colors are shown in the theme's own, and the escapes that asked for them are not")
    func colors() async throws {
        let (controller, folder) = try window([
            "Makefile": "colors:\n\t@printf '\\033[31mredredred\\033[0m plainplain \\033[1;38;2;0;255;0mgreengreen\\033[m\\n'\n",
        ])
        _ = folder
        // White text on black, the theme's red pure red: nothing else
        // on the screen is either red or green.
        var theme = EditorTheme.standard
        theme.background = .black
        theme.text = .white
        theme.currentLine = .clear
        theme.ansi[1] = DriftCore.RGBColor(red: 255, green: 0, blue: 0)
        controller.theme = theme
        try run(0, in: controller)
        try await wait { controller.isRunningTask == false }
        #expect(try shown(controller) == "$ make colors\nredredred plainplain greengreen\n\n[finished]\n")

        let view = controller.editor
        view.frame = NSRect(x: 0, y: 0, width: 800, height: 300)
        let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        view.cacheDisplay(in: view.bounds, to: bitmap)
        /// The part of the output's line that columns `columns` are in.
        func area(_ columns: Range<Int>) -> NSRect {
            NSRect(
                x: view.textOrigin.x + CGFloat(columns.lowerBound) * view.characterWidth,
                y: view.textOrigin.y + view.lineHeight,
                width: CGFloat(columns.count) * view.characterWidth, height: view.lineHeight
            )
        }
        let red = tally(bitmap, in: area(0..<9))
        #expect(red.red > 20, "in the theme's red")
        #expect(red.white == 0)
        let plain = tally(bitmap, in: area(10..<20))
        #expect(plain.white > 5, "in the text's own color")
        #expect(plain.red == 0 && plain.green == 0)
        let green = tally(bitmap, in: area(21..<31))
        #expect(green.green > 20, "true color, as asked for")
        #expect(green.red == 0)
    }

    /// How many pixels of `area` are plainly red, plainly green, or
    /// white (as SyntaxColorTests counts them).
    private func tally(_ image: NSBitmapImageRep, in area: NSRect) -> (red: Int, green: Int, white: Int) {
        var (red, green, white) = (0, 0, 0)
        let scale = CGFloat(image.pixelsWide) / image.size.width
        for y in Int(area.minY * scale)..<Int(area.maxY * scale) {
            for x in Int(area.minX * scale)..<Int(area.maxX * scale) {
                guard let color = image.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { continue }
                let (r, g, b) = (color.redComponent, color.greenComponent, color.blueComponent)
                if r > 0.6, r > g + 0.3, r > b + 0.3 { red += 1 }
                if g > 0.6, g > r + 0.3, g > b + 0.3 { green += 1 }
                if r > 0.6, g > 0.6, b > 0.6, max(r, g, b) - min(r, g, b) < 0.2 { white += 1 }
            }
        }
        return (red, green, white)
    }

    @Test("Once the login shell's environment is known, a task runs in it without a login shell of its own")
    func keptEnvironment() async throws {
        let (controller, folder) = try window(["Makefile": "env:\n\t@echo \"$$DRIFT_KEPT\"\n"])
        _ = folder
        controller.taskShell = nil
        var wanted = 0
        controller.taskEnvironment = {
            wanted += 1
            return ["DRIFT_KEPT": "from the login shell", "PATH": "/usr/bin:/bin", "HOME": NSTemporaryDirectory()]
        }
        try run(0, in: controller)
        try await wait { controller.isRunningTask == false }
        #expect(try shown(controller) == "$ make env\nfrom the login shell\n\n[finished]\n")
        #expect(wanted == 1)
    }

    // MARK: Typing to a task

    /// Presses a key in the pane with the keyboard: `characters`, with
    /// `modifiers` held.
    private func press(
        _ characters: String, keyCode: UInt16 = 0, modifiers: NSEvent.ModifierFlags = [], in controller: EditorWindowController
    ) throws {
        let event = try #require(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: modifiers, timestamp: 0,
            windowNumber: controller.window?.windowNumber ?? 0, context: nil,
            characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: keyCode
        ))
        controller.editor.keyDown(with: event)
    }

    private func type(_ text: String, in controller: EditorWindowController) throws {
        for character in text {
            try press(String(character), in: controller)
        }
    }

    private func pressReturn(in controller: EditorWindowController) throws {
        try press("\r", keyCode: 36, in: controller)
    }

    @Test("What is typed in a running task's tab shows at its end, and Return sends the line to the task")
    func typing() async throws {
        let (controller, folder) = try window(["Makefile": "ask:\n\t@echo name?; read name; echo \"hello $$name\"\n"])
        _ = folder
        try run(0, in: controller)
        try await wait { (try? shown(controller))?.contains("name?") == true }
        try type("bop", in: controller)
        try press("\u{7f}", keyCode: 51, in: controller)
        try type("b", in: controller)
        #expect(try shown(controller) == "$ make ask\nname?\nbob")
        #expect(controller.isRunningTask, "nothing is sent before Return")
        try pressReturn(in: controller)
        try await wait { controller.isRunningTask == false }
        #expect(try shown(controller) == "$ make ask\nname?\nbob\nhello bob\n\n[finished]\n")
    }

    @Test("What the task prints while a line is being typed goes above the line")
    func printingWhileTyping() async throws {
        let (controller, folder) = try window([
            "Makefile": "ask:\n\t@echo ready; sleep 0.4; echo later; read x; echo \"got $$x\"\n",
        ])
        _ = folder
        try run(0, in: controller)
        try await wait { (try? shown(controller))?.contains("ready") == true }
        try type("abc", in: controller)
        try await wait { (try? shown(controller))?.contains("later") == true }
        #expect(try shown(controller) == "$ make ask\nready\nlater\nabc")
        try pressReturn(in: controller)
        try await wait { controller.isRunningTask == false }
        #expect(try shown(controller) == "$ make ask\nready\nlater\nabc\ngot abc\n\n[finished]\n")
    }

    @Test("Control-D ends the task's input; Control-C interrupts it")
    func controlKeys() async throws {
        let (controller, folder) = try window([
            "Makefile": "echo:\n\t@cat; echo done\n\nslow:\n\t@echo started; sleep 600\n",
        ])
        _ = folder
        try run(0, in: controller)
        try type("hi", in: controller)
        try pressReturn(in: controller)
        try await wait { (try? shown(controller))?.hasSuffix("hi\nhi\n") == true }
        #expect(controller.isRunningTask, "cat reads on until its input ends")
        try press("d", keyCode: 2, modifiers: .control, in: controller)
        try await wait { controller.isRunningTask == false }
        #expect(try shown(controller) == "$ make echo\nhi\nhi\ndone\n\n[finished]\n")

        try run(1, in: controller)
        try await wait { (try? shown(controller))?.contains("started") == true }
        try press("c", keyCode: 8, modifiers: .control, in: controller)
        try await wait { controller.isRunningTask == false }
        #expect(!controller.isRunningTask, "interrupted")
        let text = try shown(controller)
        #expect(!text.contains("[finished]") && !text.contains("[stopped]"), "it ended of itself, interrupted: \(text)")
    }

    @Test("Once the task has ended, keys edit the tab's text as anywhere else")
    func afterEnding() async throws {
        let (controller, folder) = try window(project)
        _ = folder
        try run(0, in: controller)
        try await wait { controller.isRunningTask == false }
        try type("x", in: controller)
        #expect(try shown(controller) == "$ make hello\nhello from make\n\n[finished]\nx")
    }

    // MARK: Open Recent

    @Test("Open Recent lists what the app says was opened lately, and choosing one asks the app to open it")
    func recents() throws {
        let (controller, _) = try window(nil)
        var recent = RecentItems()
        recent.note(file: "/work/notes/todo.md")
        recent.note(folder: "/work/code/drift")
        controller.recents = { recent }
        var opened: [String] = []
        controller.onOpenPath = { opened.append($0) }
        let items = controller.recentItems()
        #expect(items.map(\.title) == ["drift", "todo.md"])
        #expect(items.map(\.detail) == ["folder in /work/code", "/work/notes"])
        try #require(items.count == 2)
        items[1].run()
        items[0].run()
        #expect(opened == ["/work/notes/todo.md", "/work/code/drift"])
    }

    @Test("With nothing opened yet there is nothing recent")
    func noRecents() throws {
        let (controller, _) = try window(nil)
        #expect(controller.recentItems().isEmpty)
    }
}
