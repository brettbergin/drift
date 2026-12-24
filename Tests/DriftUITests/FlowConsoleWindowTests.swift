import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Flow > Flow Console: a folder's flow rules, requirements, reviews
/// and bounds in a tab of their own, read from the engine and changed
/// through it, the folder's file kept as a person wrote it.
@MainActor
@Suite("Flow Console in a window")
struct FlowConsoleWindowTests {
    private final class Kept {
        var folders: [FlowFolder] = []
    }

    private let kept = Kept()

    private static let app = "from flask import request\n\nimport db\n\n\ndef search():\n    q = request.args.get('q')\n    return db.run_query(q)\n\n\ndef ping():\n    return eval(request.args['x'])\n"
    private static let db = "def run_query(q):\n    cursor.execute(q)\n"
    private static let rules = """
    # Rules for this folder.
    disable = ["Template rendering"]   # too noisy here

    [[sink]]
    name = "Our own shell"
    kind = "command"
    symbols = ["run_shell"]

    """

    private func window(_ files: [String: String] = ["app.py": app, "store/db.py": db, ".drift/flow.toml": rules]) throws -> (EditorWindowController, FlowFolder) {
        let folder = try FlowFolder(files)
        kept.folders.append(folder)
        return (try folder.window(), folder)
    }

    private func look(_ controller: EditorWindowController) throws {
        controller.findFlows(nil)
        try controller.finishLookingForFlows()
    }

    private func rule(_ console: FlowConsoleTab, _ name: String, from: String = "pack", as role: FlowConfig.Role? = nil) throws -> FlowConfig.Rule {
        try #require(console.config?.rules.first { $0.name == name && $0.from == from && (role == nil || $0.as == role) && ($0.language == "python" || $0.language == nil) })
    }

    private func click(_ console: FlowConsoleTab, _ name: String) throws {
        let button = try #require(console.control(name) as? NSButton, "no \(name)")
        button.performClick(nil)
    }

    private func type(_ text: String, into name: String, of console: FlowConsoleTab) throws {
        let field = try #require(console.control(name) as? NSTextField, "no \(name)")
        field.stringValue = text
        _ = field.sendAction(field.action, to: field.target)
    }

    /// Types over what `name` holds and leaves the caret there, as a
    /// person does who goes straight to a button.
    private func typeAndStay(_ text: String, in name: String, of console: FlowConsoleTab) throws {
        let field = try #require(console.control(name) as? NSTextField, "no \(name)")
        field.selectText(nil)
        let editor = try #require(field.currentEditor() as? NSTextView)
        editor.insertText(text, replacementRange: NSRange(location: 0, length: editor.string.utf16.count))
    }

    @Test("Try It and Add use what the field in hand shows, with the caret still in it")
    func whatIsShownIsUsed() throws {
        let (controller, _) = try window()
        let console = try #require(controller.openFlowConsole(at: .rules))
        try click(console, "rules.add.sink")
        let language = try #require(console.control("form.language") as? NSPopUpButton)
        language.selectItem(withTitle: "python")
        _ = language.sendAction(language.action, to: language.target)
        try type("Queue", into: "form.name", of: console)
        try type("queue", into: "form.kind", of: console)
        // From nothing, straight to Try It.
        try typeAndStay("*.run_query", in: "form.symbols", of: console)
        try click(console, "form.try")
        #expect(console.tried?.problem == nil)
        #expect(console.tried?.places.count == 1)
        // Typed over, and again.
        try typeAndStay("qa_no_such_call", in: "form.symbols", of: console)
        try click(console, "form.try")
        #expect(console.tried?.places.isEmpty == true)
        #expect((console.control("form.symbols") as? NSTextField)?.stringValue == "qa_no_such_call")
        // Another control than a button.
        try typeAndStay("The queue", in: "form.name", of: console)
        let builds = try #require(console.control("form.builds") as? NSButton)
        builds.performClick(nil)
        #expect(console.ruleForm?.name == "The queue")
        #expect(console.ruleForm?.builds == true)
        // And Add.
        try typeAndStay("other_call", in: "form.symbols", of: console)
        try click(console, "form.save")
        #expect(try rule(console, "The queue", from: "folder").symbols == ["other_call"])
        // What was typed goes with a form that is cancelled, not into the next.
        try click(console, "rules.add.sink")
        try typeAndStay("dropped", in: "form.name", of: console)
        try click(console, "form.cancel")
        try click(console, "rules.add.sink")
        #expect(console.ruleForm?.name != "dropped")
    }

    @Test("Flow Console opens a tab of the folder's, with the keyboard; choosing it again shows that one")
    func opens() throws {
        let (controller, folder) = try window()
        let tabs = controller.strip.count
        controller.showFlowConsole(nil)
        let console = try #require(controller.focusedConsole)
        #expect(controller.strip.count == tabs + 1)
        #expect(console.title == "Flow Console: " + folder.top.lastPathComponent)
        #expect(controller.window?.title == console.title)
        #expect(console.section == .overview)
        #expect(console.view.rows.map(\.section) == FlowConsole.Section.allCases)
        #expect(console.view.rows.first { $0.section == .rules }?.count != nil)
        let overview = (0..<7).compactMap { (console.control("overview.\($0)") as? NSTextField)?.stringValue }
        #expect(overview.first == "Rules of this folder: " + folder.top.path + "/.drift/flow.toml")
        #expect(overview.contains("No look has been made yet: Flow > Find Flows"))

        // Away to a file and back: the same tab.
        controller.openFile("app.py")
        #expect(controller.focusedConsole == nil)
        controller.showFlowConsole(nil)
        #expect(controller.focusedConsole === console)
        #expect(controller.flowConsoles.count == 1)

        controller.closeTab(nil)
        #expect(controller.flowConsoles.isEmpty)
    }

    @Test("Only a usable capability name enables Create")
    func capabilityName() throws {
        _ = NSApplication.shared
        let button = NSButton()
        let field = CapabilityNameField(string: "")
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 340, height: 80),
                              styleMask: .titled, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.close() }
        field.frame = NSRect(x: 10, y: 10, width: 300, height: 25)
        window.contentView?.addSubview(field)
        field.createButton = button
        field.selectText(nil)
        let editor = try #require(field.currentEditor() as? NSTextView)
        #expect(!button.isEnabled)
        for (name, valid) in [("...", false), ("round money", true), ("   ", false)] {
            editor.insertText(name, replacementRange: NSRange(location: 0, length: editor.string.utf16.count))
            #expect(button.isEnabled == valid)
        }
    }

    @Test("A window on no folder has no console, and says so")
    func noFolder() throws {
        _ = NSApplication.shared
        let session = try EngineSession()
        let controller = EditorWindowController(document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: 800, height: 500))
        controller.grid.animation = .off
        #expect(controller.openFlowConsole() == nil)
        #expect(controller.notice == "Open a project folder to use the Flow Console.")
        controller.whyIsThisCapability(nil)
        #expect(controller.notice == "Open a project folder to analyze this line.")
        controller.pointCapability(nil)
        #expect(controller.notice == "Open a project folder to set a standard function.")
        controller.makeSanctionedWay(nil)
        #expect(controller.notice == "Open a project folder to set a standard function.")
        #expect(controller.flowConsoles.isEmpty)
    }

    @Test("Switching a pack's rule off writes its name to disable, keeps what a person wrote, and looks again")
    func switchOff() throws {
        let (controller, folder) = try window()
        try look(controller)
        #expect(controller.flowFound?.paths.count == 2)
        let console = try #require(controller.openFlowConsole(at: .rules))
        let eval = try rule(console, "Code evaluation")
        let key = FlowConsoleTab.key(eval)
        #expect((console.control("\(key).paths") as? NSTextField)?.stringValue == "1 path")
        let box = try #require(console.control("\(key).switch") as? NSButton)
        #expect(box.state == .on)
        box.state = .off
        _ = box.sendAction(box.action, to: box.target)
        #expect(folder.read(".drift/flow.toml").contains("disable = [\"Template rendering\", \"Code evaluation\"]   # too noisy here"))
        #expect(folder.read(".drift/flow.toml").hasPrefix("# Rules for this folder."))
        #expect(console.message == "Code evaluation is switched off")
        try controller.finishLookingForFlows()
        #expect(controller.flowFound?.paths.count == 1, "looked again, without it")
        #expect(try rule(console, "Code evaluation").on == false)
        // And on again.
        let again = try #require(console.control("\(key).switch") as? NSButton)
        again.state = .on
        _ = again.sendAction(again.action, to: again.target)
        #expect(folder.read(".drift/flow.toml") == Self.rules)
    }

    @Test("A name switched off that no rule has is listed under Sources & Sinks, and Take Out takes it out of disable")
    func stray() throws {
        let (controller, folder) = try window(["app.py": Self.app, ".drift/flow.toml": "disable = [\"No such rule\"]\n"])
        let console = try #require(controller.openFlowConsole(at: .rules))
        #expect((console.control("stray.0.name") as? NSTextField)?.stringValue == "No such rule")
        try click(console, "stray.0.remove")
        #expect(!folder.read(".drift/flow.toml").contains("No such rule"))
        #expect(console.config?.disable == [])
        #expect(console.control("stray.0.name") == nil)
        #expect(console.message == "No such rule is taken out")
    }

    @Test("The rules are grouped by language and table, and filtered by what is typed")
    func filtered() throws {
        let (controller, _) = try window()
        let console = try #require(controller.openFlowConsole(at: .rules))
        let filter = try #require(console.control("rules.filter") as? NSSearchField)
        filter.stringValue = "our own"
        _ = filter.sendAction(filter.action, to: filter.target)
        #expect(console.filter == "our own")
        let shown = console.controls.keys.filter { $0.hasPrefix("rule.") && $0.hasSuffix(".switch") }
        #expect(shown == ["rule.sink.*.folder.Our own shell.switch"])
        #expect(console.control("rule.sink.*.folder.Our own shell.edit") != nil)
        #expect(console.control("rule.sink.*.folder.Our own shell.override") == nil)
    }

    @Test("Override in This Folder copies a pack's rule into the folder's file, where it is edited, and dims the pack's")
    func override() throws {
        let (controller, folder) = try window()
        let console = try #require(controller.openFlowConsole(at: .rules))
        let sql = try rule(console, "SQL execution")
        try click(console, "\(FlowConsoleTab.key(sql)).override")
        #expect(folder.read(".drift/flow.toml").contains("name = \"SQL execution\""))
        #expect(try rule(console, "SQL execution").overridden)
        let own = try rule(console, "SQL execution", from: "folder")
        #expect(own.language == "python")
        #expect(console.ruleForm?.was == "SQL execution", "its form is open")
        #expect(console.control("\(FlowConsoleTab.key(sql)).override") == nil)
        #expect(console.control("\(FlowConsoleTab.key(own)).remove") != nil)
        // Taken out, the pack's is in force again.
        try click(console, "form.cancel")
        try click(console, "\(FlowConsoleTab.key(own)).remove")
        #expect(!(try rule(console, "SQL execution").overridden))
        #expect(!folder.read(".drift/flow.toml").contains("SQL execution"))
    }

    @Test("A new source is written, tried first, and saved; an edit to it keeps the file's other lines")
    func addAndTry() throws {
        let (controller, folder) = try window()
        let console = try #require(controller.openFlowConsole(at: .rules))
        try click(console, "rules.add.source")
        #expect(console.ruleForm?.role == .source)
        #expect(console.ruleForm?.language != nil, "a language, to try it in")
        let language = try #require(console.control("form.language") as? NSPopUpButton)
        language.selectItem(withTitle: "python")
        _ = language.sendAction(language.action, to: language.target)
        #expect(console.ruleForm?.language == "python")
        try type("The queue", into: "form.name", of: console)
        try type("queue", into: "form.kind", of: console)
        try type("*.run_query", into: "form.symbols", of: console)
        try click(console, "form.try")
        #expect(console.tried?.problem == nil)
        #expect(console.tried?.places.map(\.file) == ["app.py"], "\(String(describing: console.tried))")
        #expect((console.control("form.tried.count") as? NSTextField)?.stringValue == "It finds 1 place")
        try click(console, "form.save")
        #expect(console.ruleForm == nil)
        let queue = try rule(console, "The queue", from: "folder")
        #expect(queue.symbols == ["*.run_query"])
        #expect(queue.kind == "queue")
        #expect(folder.read(".drift/flow.toml").hasPrefix(Self.rules))

        // Renamed: the same entry, where it is.
        try click(console, "\(FlowConsoleTab.key(queue)).edit")
        try type("The queue, read", into: "form.name", of: console)
        try click(console, "form.save")
        #expect(console.config?.rules.contains { $0.name == "The queue" } == false)
        #expect(try rule(console, "The queue, read", from: "folder").kind == "queue")
    }

    @Test("A sink says which argument is judged and whether it builds a command; a source has neither")
    func sinkArgument() throws {
        let (controller, folder) = try window()
        let console = try #require(controller.openFlowConsole(at: .rules))
        try click(console, "rules.add.source")
        #expect(console.control("form.argument") == nil)
        #expect(console.control("form.builds") == nil)
        try click(console, "form.cancel")
        let shell = try rule(console, "Our own shell", from: "folder")
        try click(console, "\(FlowConsoleTab.key(shell)).edit")
        try type("x", into: "form.argument", of: console)
        try click(console, "form.save")
        #expect(console.message == "The argument judged is a number from 0, or blank for every one")
        #expect(console.ruleForm != nil)
        try type("0", into: "form.argument", of: console)
        let builds = try #require(console.control("form.builds") as? NSButton)
        builds.state = .on
        _ = builds.sendAction(builds.action, to: builds.target)
        try click(console, "form.save")
        #expect(console.ruleForm == nil)
        let saved = try rule(console, "Our own shell", from: "folder")
        #expect(saved.argument == 0)
        #expect(saved.builds)
        #expect(folder.read(".drift/flow.toml").contains("argument = 0"))
        #expect((console.control("\(FlowConsoleTab.key(saved)).detail") as? NSTextField)?.stringValue.contains("judges argument 0 · builds a command") == true)
        // Blank again: every argument.
        try click(console, "\(FlowConsoleTab.key(saved)).edit")
        #expect((console.control("form.argument") as? NSTextField)?.stringValue == "0")
        try type("", into: "form.argument", of: console)
        try click(console, "form.save")
        #expect(try rule(console, "Our own shell", from: "folder").argument == nil)
    }

    @Test("A rule that can find nothing is refused, and its form stays to be put right")
    func refused() throws {
        let (controller, folder) = try window()
        let console = try #require(controller.openFlowConsole(at: .rules))
        try click(console, "rules.add.sink")
        try type("Nothing at all", into: "form.name", of: console)
        try type("sql", into: "form.kind", of: console)
        try click(console, "form.try")
        #expect(console.tried?.problem != nil)
        try click(console, "form.save")
        #expect(console.message?.hasPrefix("Not changed:") == true)
        #expect(console.ruleForm?.name == "Nothing at all")
        #expect(folder.read(".drift/flow.toml") == Self.rules)
    }

    @Test("A change to the file made by hand since it was read is not written over: it is read again, and the form stays")
    func changedByHand() throws {
        let (controller, folder) = try window()
        let console = try #require(controller.openFlowConsole(at: .rules))
        try click(console, "rules.add.sink")
        try type("Our log", into: "form.name", of: console)
        try type("log", into: "form.kind", of: console)
        try type("write_log", into: "form.symbols", of: console)
        try folder.write(".drift/flow.toml", Self.rules + "# by hand\n")
        try click(console, "form.save")
        #expect(console.message?.contains("was changed outside the console") == true)
        #expect(folder.read(".drift/flow.toml") == Self.rules + "# by hand\n")
        #expect(console.ruleForm?.name == "Our log", "what was typed stays")
        // Saved again, it is written over what is there now.
        try click(console, "form.save")
        #expect(folder.read(".drift/flow.toml").contains("# by hand"))
        #expect(folder.read(".drift/flow.toml").contains("name = \"Our log\""))
    }

    @Test("Look sets each bound within its most, Usual takes it back, and tests are switched; your own settings are asked for")
    func lookSection() throws {
        let (controller, folder) = try window()
        var set: [String] = []
        controller.onSetting = { name, value in set.append("\(name)=\(value)") }
        let console = try #require(controller.openFlowConsole(at: .look))
        let depth = try #require(console.control("look.depth.stepper") as? NSStepper)
        let usual = depth.integerValue
        #expect(depth.maxValue == 32)
        depth.integerValue = usual + 2
        _ = depth.sendAction(depth.action, to: depth.target)
        #expect(console.config?.look.depth == usual + 2)
        #expect(folder.read(".drift/flow.toml").contains("[look]\ndepth = \(usual + 2)"))
        #expect((console.control("look.depth.value") as? NSTextField)?.stringValue == "\(usual + 2)")
        #expect((console.control("look.depth.usual") as? NSButton)?.isEnabled == true)
        try click(console, "look.depth.usual")
        #expect(console.config?.look.depth == usual)
        #expect(console.config?.lookSet == [:])

        let servers = try #require(console.control("look.servers") as? NSButton)
        #expect(servers.state == .off)
        servers.state = .on
        _ = servers.sendAction(servers.action, to: servers.target)
        #expect(console.config?.servers == true)
        #expect(folder.read(".drift/flow.toml").contains("servers = true"))
        #expect(console.message == "A look asks the language servers where calls go")
        #expect(console.control("look.servers.note") != nil)

        let tests = try #require(console.control("look.tests") as? NSButton)
        tests.state = .on
        _ = tests.sendAction(tests.action, to: tests.target)
        #expect(console.config?.tests == true)

        let auto = try #require(console.control("look.auto") as? NSButton)
        #expect(auto.state == .on)
        auto.state = .off
        _ = auto.sendAction(auto.action, to: auto.target)
        let group = try #require(console.control("look.group_by") as? NSPopUpButton)
        group.selectItem(withTitle: FlowGrouping.file.name)
        _ = group.sendAction(group.action, to: group.target)
        #expect(set == ["flow.auto_look=\(TOMLValue.boolean(false))", "flow.group_by=\(TOMLValue.string("file"))"])
    }

    @Test("Reviews lists what has been said of each path, flags one the last look did not find, and Clear takes it back")
    func reviews() throws {
        let (controller, folder) = try window()
        try look(controller)
        let found = try #require(controller.flowFound?.paths.first)
        try controller.flowFolder?.reviewFlow(found, as: .fix, note: "check the id")
        try controller.flowFolder?.reviewFlow(fingerprint: "00ff00ff00ff00ff", title: "A path no longer there", as: .fine)
        let console = try #require(controller.openFlowConsole(at: .reviews))
        let paths = try #require(console.config?.reviews.paths)
        #expect(paths.count == 2)
        #expect((console.control("reviews.counts") as? NSTextField)?.stringValue == "1 fine, 1 to fix")
        let gone = try #require(paths.firstIndex { $0.fingerprint == "00ff00ff00ff00ff" })
        let kept = try #require(paths.firstIndex { $0.fingerprint == found.fingerprint })
        #expect((console.control("review.\(gone).gone") as? NSTextField)?.stringValue == "not found in the last look")
        #expect(console.control("review.\(kept).gone") == nil)
        try click(console, "review.\(gone).clear")
        #expect(console.config?.reviews.paths?.map(\.fingerprint) == [try #require(found.fingerprint)])
        #expect(!folder.read(".drift/flow-reviews.toml").contains("00ff00ff00ff00ff"))
    }

    @Test("The console reads the folder's file again when it changes on disk")
    func readsAgain() throws {
        let (controller, folder) = try window()
        let console = try #require(controller.openFlowConsole(at: .rules))
        try folder.write(".drift/flow.toml", Self.rules.replacingOccurrences(of: "[\"Template rendering\"]", with: "[]"))
        controller.reloadFolder()
        #expect(console.config?.disable == [])
    }

    @Test("flow.auto_look off: a change to the folder does not make a look by itself")
    func autoLookOff() throws {
        let (controller, _) = try window()
        try look(controller)
        controller.flowAutoLook = false
        controller.flowsMayHaveChanged()
        #expect(controller.flowRefresh.due == nil)
        controller.flowAutoLook = true
        controller.flowsMayHaveChanged()
        #expect(controller.flowRefresh.due != nil)
    }

    @Test("flow.group_by is how the list is grouped, as the setting says")
    func groupBy() throws {
        let (controller, _) = try window()
        controller.flowGroupingSetting = .sink
        #expect(controller.flowPanel.list.flows.grouping == .sink)
        controller.flowGroupingSetting = .file
        #expect(controller.flowPanel.list.flows.grouping == .file)
    }
}

extension FlowConsoleWindowTests {
    @Test func GuidedFlowExample() throws {
        let (controller, folder) = try window()
        let console = try #require(controller.openFlowConsole(at: .rules))
        let before = folder.read(".drift/flow.toml")
        try click(console,"rules.guide")
        try type("db.run_query(user_id)", into: "guide.example", of: console)
        try click(console,"guide.sink")
        #expect(console.ruleForm?.role == .sink)
        #expect(console.ruleForm?.symbols == "db.run_query")
        try click(console,"guide.generalize")
        #expect(console.ruleForm?.symbols == "*.run_query")
        let language = try #require(console.control("form.language") as? NSPopUpButton)
        language.selectItem(withTitle:"python")
        _ = language.sendAction(language.action,to:language.target)
        try click(console,"form.try")
        #expect(console.tried?.places.map(\.file) == ["app.py"])
        #expect(folder.read(".drift/flow.toml") == before)
        try type("*.not_called", into:"form.symbols", of:console)
        try click(console,"form.save")
        #expect(folder.read(".drift/flow.toml") == before)
        try click(console,"form.try")
        #expect(console.tried?.places.isEmpty == true)
        try type("*.run_query", into:"form.symbols", of:console)
        try click(console,"form.try")
        try click(console,"form.save")
        #expect(folder.read(".drift/flow.toml").contains("*.run_query"))
    }
}
