import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The Flow Console's Assertions section in a window: an assertion
/// written with the form and what it would break seen first, a break
/// accepted and taken back, a census with a way made the one way, Make
/// This the Sanctioned Way..., and the gate installed and taken out
/// through drift-check, in a repository of the test's own.
@MainActor
@Suite("Rules in the Flow Console")
struct AssertionsConsoleWindowTests {
    private final class Kept {
        var folders: [FlowFolder] = []
        var told: [String] = []
    }

    private let kept = Kept()

    private static let crypto = "from cryptography.fernet import Fernet\n\nKEY = b'k'\n\n\ndef seal(data):\n    return Fernet(KEY).encrypt(data)\n"
    private static let export = "from cryptography.fernet import Fernet\n\n\ndef export_rows(key, rows):\n    return Fernet(key).encrypt(rows)\n"
    private static let repository = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    private func window(_ files: [String: String] = ["app/crypto.py": crypto, "billing/export.py": export]) throws -> (EditorWindowController, FlowFolder) {
        let folder = try FlowFolder(files)
        kept.folders.append(folder)
        return (try folder.window(), folder)
    }

    /// The console at Assertions, whose alerts are written down, not put
    /// up.
    private func console(_ controller: EditorWindowController) throws -> FlowConsoleTab {
        let console = try #require(controller.openFlowConsole(at: .requirements))
        let kept = kept
        console.tell = { heading, body in kept.told.append("\(heading): \(body)") }
        console.confirmProposal = { _ in Issue.record("asked to confirm, which no test said to expect"); return false }
        console.askReason = { _ in Issue.record("asked for a reason, which no test said to expect"); return nil }
        console.confirmUninstall = { Issue.record("asked to uninstall, which no test said to expect"); return false }
        console.askSanction = { _, _, _ in Issue.record("asked what it is the standard way to do, which no test said to expect"); return nil }
        return console
    }

    @Test("Only a fresh simulation and human approval can promote a chat standard")
    func ruleAssistantAdoption() async throws {
        let (controller, folder) = try window([
            "lib.py": "def log_event(message):\n    print(message)\n",
            "old.py": "def legacy(message):\n    print(message)\n",
            "usage.py": "from lib import log_event\nlog_event('ok')\n",
        ])
        let root = folder.top.path
        let home = root + "/.home"
        try FileManager.default.createDirectory(atPath: home, withIntermediateDirectories: true)
        try Self.git(["init", "-q", "-b", "main"], in: root, home: home)
        try Self.git(["add", "lib.py", "old.py", "usage.py"], in: root, home: home)
        try Self.git(["commit", "-q", "-m", "first"], in: root, home: home)
        let program = Self.repository.appendingPathComponent("engine/target/debug/drift-chat").path
        let env = Self.environment(home)
        let script = folder.top.appendingPathComponent(".home/scan")
        try folder.write(".home/scan", """
        #!/bin/sh
        export HOME="\(home)" GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL="\(env["GIT_CONFIG_GLOBAL"]!)"
        export DRIFT_PACKS="\(Self.repository.path)/packs" DRIFT_GRAMMARS="\(Self.repository.path)/build/grammars"
        exec "\(program)"
        """)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
        let run = ChatExchange()
        var response: [String: Any]?
        try run.start(helper: script, root: root, draft: ["rules": ["goal": "", "path": "usage.py", "provider": "", "model": ""]]) { row in
            if let choices = row["choices"] as? [String], let choice = choices.firstIndex(where: { $0.contains("lib.py::log_event") }) {
                run.chooseStandard(choice + 1)
            } else { response = row }
        }
        try await waitOnMain(seconds: 10) { response != nil }
        let answer = try #require(response)
        let expected = try JSONDecoder().decode(RulePreview.self, from: JSONSerialization.data(withJSONObject: answer))
        let tab = try console(controller)
        tab.show(.capabilities)
        var approvals = 0
        tab.confirmProposal = { _ in approvals += 1; return approvals == 2 }
        var stale = answer
        stale["blocking"] = ["stale"]
        tab.reviewStandard(try JSONDecoder().decode(RulePreview.self, from: JSONSerialization.data(withJSONObject: stale)))
        try await waitOnMain(seconds: 8) { tab.caps.working == nil }
        #expect(approvals == 0)
        #expect(folder.read(".drift/flow.toml").isEmpty)
        tab.reviewStandard(expected)
        try await waitOnMain(seconds: 8) { tab.caps.working == nil }
        #expect(approvals == 1)
        #expect(folder.read(".drift/flow.toml").isEmpty)
        tab.reviewStandard(expected)
        try await waitOnMain(seconds: 8) { approvals == 2 || tab.caps.working == nil }
        #expect(approvals == 2)
        #expect(folder.read(".drift/flow.toml").contains("lib.py::log_event"))
        #expect(!folder.read(".drift/accepted.toml").isEmpty)
    }

    private func settle(_ controller: EditorWindowController) throws {
        controller.checkArchitectureIfDue(at: Date().addingTimeInterval(60))
        try controller.finishCheckingArchitecture()
    }

    private func click(_ console: FlowConsoleTab, _ name: String) throws {
        let button = try #require(console.control(name) as? NSButton, "no \(name)")
        button.performClick(nil)
    }

    private func text(_ console: FlowConsoleTab, _ name: String) -> String? {
        (console.control(name) as? NSTextField)?.stringValue
    }

    private func type(_ text: String, into name: String, of console: FlowConsoleTab) throws {
        let field = try #require(console.control(name) as? NSTextField, "no \(name)")
        field.stringValue = text
        _ = field.sendAction(field.action, to: field.target)
    }

    private func choose(_ title: @escaping (String) -> Bool, in name: String, of console: FlowConsoleTab) throws {
        let popup = try #require(console.control(name) as? NSPopUpButton, "no \(name)")
        let index = try #require(popup.itemTitles.firstIndex(where: title), "\(popup.itemTitles)")
        popup.selectItem(at: index)
        _ = popup.sendAction(popup.action, to: popup.target)
    }

    @Test("A rule is written with the form, what it would violate shown first; its violation is allowed with a reason, and taken back")
    func formAndAccepting() throws {
        let (controller, folder) = try window()
        let console = try console(controller)
        #expect(console.control("census.take") != nil)
        try click(console, "requirements.add")
        try choose({ $0 == Assertions.Kind.onlyHere.title }, in: "requirement.form.kind", of: console)
        try type("Encryption has one way", into: "requirement.form.name", of: console)
        try choose({ $0.contains("cipher") }, in: "requirement.form.calls", of: console)
        // Without a place, it says what it needs, and saves nothing.
        try click(console, "requirement.form.preview")
        #expect(console.message == "Choose what the calls are of, and add a place, first")
        try type("app/crypto.py::seal", into: "requirement.form.place", of: console)
        #expect(text(console, "requirement.form.place.0") == "app/crypto.py::seal")
        #expect(text(console, "requirement.form.reads_as")?.contains("app/crypto.py::seal") == true)

        try click(console, "requirement.form.preview")
        try console.finishCensus()
        #expect(text(console, "requirement.form.preview.said") == "What it would violate: 1 call today, which you can allow as an exception once it is saved")
        #expect((console.control("requirement.form.preview.0") as? ClickLabel)?.stringValue.hasPrefix("billing/export.py:5") == true)

        try click(console, "requirement.form.save")
        #expect(folder.read(".drift/flow.toml").contains("calls = \"cipher\""))
        #expect(console.message == "Encryption has one way is written")
        try settle(controller)
        #expect(text(console, "requirement.0.standing") == "1 violated")

        // Accepting asks why; with no reason, nothing is allowed.
        console.askReason = { _ in "  " }
        let finding = try #require(console.control("requirement.0.break.0")?.menu)
        #expect(finding.item(withTitle: "Copy Location") != nil)
        #expect(finding.item(withTitle: "Recheck Rules") != nil)
        #expect(finding.item(withTitle: "Allow...") == nil)
        try click(console, "requirement.0.break.0.accept")
        #expect(console.message == "Not allowed: a violation is allowed with a reason")
        #expect(folder.read(".drift/accepted.toml").isEmpty)
        var asked = ""
        console.askReason = { body in
            asked = body
            return "the export is rewritten next month"
        }
        try click(console, "requirement.0.break.0.accept")
        #expect(asked.hasSuffix("Why is it allowed?"))
        #expect(folder.read(".drift/accepted.toml").contains("the export is rewritten next month"))
        try settle(controller)
        #expect(text(console, "requirement.0.standing") == "Holds\(Assertions.dot)1 allowed")
        console.show(pane: .accepted)
        #expect(text(console, "accepted.0.detail")?.contains("the export is rewritten next month") == true)

        // Taken back, the gate holds it again.
        try click(console, "accepted.0.remove")
        #expect(console.message == "The violation is no longer allowed: the commit check blocks it again")
        try settle(controller)
        #expect(text(console, "accepted.none") == "Nothing is allowed: every violation blocks.")
        console.show(pane: .assertions)
        #expect(text(console, "requirement.0.standing") == "1 violated")
        #expect(kept.told == [])
    }

    @Test("A scan lists each way the folder does a thing; one made the standard way writes the rule, and allows what violates it as an exception")
    func census() throws {
        let (controller, folder) = try window()
        let console = try console(controller)
        try click(console, "census.take")
        try console.finishCensus()
        let family = try #require((0 ..< 20).first { (console.control("census.\($0)") as? NSButton)?.title.contains("(cipher)") == true })
        // Shut until asked for: one line says it, and none of its ways is drawn.
        let found = try #require(console.census?.families[family])
        #expect((console.control("census.\(family)") as? NSButton)?.title.hasPrefix("\u{25B8}") == true)
        #expect(text(console, "census.\(family).counts") == Assertions.soft(found.summary))
        #expect(console.control("census.\(family).way.0") == nil && console.control("census.\(family).callee.0") == nil)
        try click(console, "census.\(family)")
        #expect((console.control("census.\(family)") as? NSButton)?.title.hasPrefix("\u{25BE}") == true)
        // Open: what it calls, most called first with how often, then its ways.
        let calls = Assertions.calleeRows(found, all: false)
        #expect(text(console, "census.\(family).callees") == Assertions.whatItCalls(found))
        #expect(text(console, "census.\(family).callee.0") == Assertions.soft(calls.rows[0].said))
        #expect(text(console, "census.\(family).callee.0.calls") == "\(calls.rows[0].calls)")
        #expect(text(console, "census.\(family).ways") == Assertions.waysHeading(found))
        let way = try #require((0 ..< 5).first { (console.control("census.\(family).way.\($0)") as? ClickLabel)?.stringValue == "seal" })
        #expect(text(console, "census.\(family).way.\(way).file") == Assertions.soft("app/crypto.py"))
        var asked: Assertions.Confirm?
        console.confirmProposal = { confirm in
            asked = confirm
            return true
        }
        try click(console, "census.\(family).way.\(way).choose")
        #expect(asked?.button == "Write and Allow 1")
        let rules = folder.read(".drift/flow.toml")
        #expect(rules.contains("[[require]]") && rules.contains("calls = \"cipher\"") && rules.contains("kind = \"sanctioned\""))
        #expect(folder.read(".drift/accepted.toml").contains(Assertions.whyBefore))
        #expect(console.message == "One way to encrypt is written. 1 violation allowed in .drift/accepted.toml")
        try settle(controller)
        #expect(text(console, "requirement.0.standing") == "Holds\(Assertions.dot)1 allowed")
        #expect(kept.told == [])
        // The way chosen is said as chosen, and no way of its family is offered again.
        console.show(pane: .ways)
        #expect(text(console, "census.\(family).chosen")?.contains("One way to encrypt") == true)
        // It has left what there is to choose: listed after the rest, shut, and not counted.
        #expect(text(console, "census.done") == Assertions.alreadyStandardized(1))
        let panes = try #require(console.control("requirements.panes") as? NSSegmentedControl)
        let families = try #require(console.census?.families.count)
        #expect(panes.label(forSegment: 2) == Assertions.Pane.ways.tab(families - 1))
        #expect(console.control("census.\(family).way.\(way)") == nil)
        try click(console, "census.\(family)")
        #expect(text(console, "census.\(family).way.\(way).is") == Assertions.theOneWay)
        for index in 0 ..< 5 {
            #expect(console.control("census.\(family).way.\(index).choose") == nil)
        }
        // Taken out, its ways are offered again.
        try click(console, "census.\(family).chosen.stop")
        #expect(!folder.read(".drift/flow.toml").contains("calls = \"cipher\""))
        #expect(console.control("census.\(family).chosen") == nil)
        #expect(console.control("census.done") == nil)
        #expect(console.control("census.\(family).way.\(way).choose") != nil)
    }

    @Test("Make This the Standard Way... in words of one's own marks the function, and opens the form to finish; none is guessed")
    func sanctionInOwnWords() throws {
        let (controller, folder) = try window(["app/auth.py": "def check(user):\n    return user.ok\n"])
        let console = try console(controller)
        controller.openFile("app/auth.py")
        controller.goTo(TextPosition(line: 1, column: 4))
        var offered: [String] = ["?"]
        console.askSanction = { heading, _, titles in
            #expect(heading == "Make check the Standard Way")
            offered = titles
            return .words("check the login")
        }
        controller.makeSanctionedWay(nil)
        try console.finishCensus()
        #expect(offered == [])
        let rules = folder.read(".drift/flow.toml")
        #expect(rules.contains("[[mark]]") && rules.contains("kind = \"check-the-login\""))
        #expect(!rules.contains("[[require]]"))
        #expect(console.message == "check is marked as check-the-login. Say what must go through it, and Add")
        #expect(console.draft?.through == "check-the-login")
        #expect(console.control("requirement.form.save") != nil)
    }

    @Test("Make This the Standard Way... needs a function at the caret, in a folder")
    func sanctionNeedsAFunction() throws {
        let (controller, _) = try window(["app/auth.py": "x = 1\n"])
        controller.openFile("app/auth.py")
        controller.makeSanctionedWay(nil)
        #expect(controller.flowConsoles.isEmpty)
        for action in [#selector(EditorWindowController.makeSanctionedWay(_:)), #selector(EditorWindowController.showGateStatus(_:))] {
            #expect(controller.validateMenuItem(NSMenuItem(title: "", action: action, keyEquivalent: "")))
        }
    }

    /// git with settings of the test's own, never this Mac's.
    private static func git(_ arguments: [String], in folder: String, home: String) throws {
        let ran = Assertions.run("/usr/bin/env", ["git"] + arguments, in: folder, environment: environment(home))
        try #require(ran.exit == 0, "git \(arguments): \(ran.err)")
    }

    private static func environment(_ home: String) -> [String: String] {
        ["HOME": home, "GIT_CONFIG_GLOBAL": "\(home)/gitconfig", "GIT_CONFIG_NOSYSTEM": "1", "GIT_AUTHOR_NAME": "Ada",
         "GIT_AUTHOR_EMAIL": "ada@example.com", "GIT_COMMITTER_NAME": "Ada", "GIT_COMMITTER_EMAIL": "ada@example.com"]
    }

    @Test("Commit Check Status: the commit check is read, installed and taken out through drift-check, off the main thread")
    func gate() throws {
        let (controller, folder) = try window(["app/auth.py": "def check(user):\n    return user.ok\n"])
        let root = folder.top.path
        let home = root + "/.home"
        try FileManager.default.createDirectory(atPath: home, withIntermediateDirectories: true)
        try Data("[user]\n\tname = Ada\n\temail = ada@example.com\n".utf8).write(to: URL(fileURLWithPath: home + "/gitconfig"))
        try Self.git(["init", "-q", "-b", "main"], in: root, home: home)
        try Self.git(["add", "app"], in: root, home: home)
        try Self.git(["commit", "-q", "-m", "first"], in: root, home: home)
        let program = Self.repository.appendingPathComponent("engine/target/debug/drift-check").path
        try #require(FileManager.default.isExecutableFile(atPath: program))

        controller.showGateStatus(nil)
        let console = try #require(controller.focusedConsole)
        #expect(console.section == .requirements)
        let kept = kept
        console.tell = { heading, body in kept.told.append("\(heading): \(body)") }
        console.helper = Assertions.GateHelper(program: program, environment: Self.environment(home))
        console.gateProgram = { Assertions.GateProgram(path: program, said: nil) }
        console.readStands()
        console.finishGateWork()
        #expect(text(console, "gate.title")?.hasSuffix("The commit check is off") == true)
        #expect(text(console, "seal.title")?.hasSuffix("Not signed off") == true)

        try click(console, "gate.install")
        #expect(console.message == "Turning on the commit check")
        console.finishGateWork()
        #expect(kept.told == [])
        #expect(console.message == "The commit check is on: a commit that newly violates a rule is refused here")
        #expect(text(console, "gate.title")?.hasSuffix("The commit check is on") == true)
        #expect(FileManager.default.fileExists(atPath: root + "/.git/hooks/pre-commit"))
        // What it says in a sentence shows; the rest waits under Details.
        #expect(text(console, "gate.summary") == "Every commit of main made since was checked.")
        #expect(console.control("gate.lines") == nil)
        try click(console, "gate.details")
        #expect(text(console, "gate.lines")?.hasPrefix("pre-commit, reference-transaction and pre-push") == true)

        var asked = false
        console.confirmUninstall = {
            asked = true
            return false
        }
        try click(console, "gate.uninstall")
        #expect(asked)
        #expect(text(console, "gate.title")?.hasSuffix("The commit check is on") == true)
        console.confirmUninstall = { true }
        try click(console, "gate.uninstall")
        console.finishGateWork()
        #expect(console.message == "The commit check is off: nothing checks a commit here")
        #expect(text(console, "gate.title")?.hasSuffix("The commit check is off") == true)
    }

    @Test("Hooks that name a drift command from before the commit check say so, and are put right by a click")
    func hooksOfAnOldLauncher() throws {
        let (controller, folder) = try window(["app/auth.py": "x = 1\n"])
        let root = folder.top.path
        let home = root + "/.home"
        try FileManager.default.createDirectory(atPath: home, withIntermediateDirectories: true)
        try Self.git(["init", "-q", "-b", "main"], in: root, home: home)
        let old = home + "/drift"
        try Data("#!/bin/sh\necho \"drift: $1 does not exist\" >&2\nexit 66\n".utf8).write(to: URL(fileURLWithPath: old))
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: old)
        let program = Self.repository.appendingPathComponent("engine/target/debug/drift-check").path
        let helper = Assertions.GateHelper(program: program, environment: Self.environment(home))
        #expect(helper.run(["gate", "install", "--program", old], in: root).exit == 0)

        let console = try console(controller)
        console.helper = helper
        console.gateProgram = { Assertions.GateProgram(path: program, said: nil) }
        console.readStands()
        console.finishGateWork()
        #expect(text(console, "gate.title")?.hasSuffix("The commit check is NOT in place") == true)
        #expect(text(console, "gate.lines")?.contains("pre-commit: its program \(old) cannot run the commit check") == true)
        try click(console, "gate.install")
        console.finishGateWork()
        #expect(text(console, "gate.title")?.hasSuffix("The commit check is on") == true)
    }

    @Test("Outside a repository the strip says so, and offers nothing to install")
    func noRepository() throws {
        let (controller, folder) = try window(["app/auth.py": "x = 1\n"])
        let console = try console(controller)
        let program = Self.repository.appendingPathComponent("engine/target/debug/drift-check").path
        console.helper = Assertions.GateHelper(program: program, environment: Self.environment(folder.top.path))
        console.readStands()
        console.finishGateWork()
        #expect(text(console, "gate.title")?.hasSuffix("This folder is not in a git repository") == true)
        #expect(console.control("gate.install") == nil)
    }

    // MARK: The page

    private func parts(_ console: FlowConsoleTab) throws -> [String] {
        let control = try #require(console.control("requirements.panes") as? NSSegmentedControl)
        return (0 ..< control.segmentCount).map { control.label(forSegment: $0) ?? "" }
    }

    @Test("The page opens on how things stand and its three parts; with nothing asserted it offers Standardize and Add a Rule")
    func thePageOpensOnHowThingsStand() throws {
        let (controller, _) = try window()
        let console = try console(controller)
        #expect(console.pane == .assertions)
        #expect(text(console, "stand.assertions.title") == "No rules yet")
        #expect(console.control("gate.title") != nil && console.control("seal.title") != nil)
        #expect(try parts(console) == ["Rules", "Allowed Exceptions", "Standardize"])
        // The census and the accepted are not drawn until asked for.
        #expect(console.control("census.said") == nil && console.control("accepted.none") == nil)
        #expect(console.control("requirements.add") != nil)
        // No form until one is asked for.
        #expect(console.control("requirement.form.save") == nil)
        try click(console, "census.take")
        #expect(console.pane == .ways)
        try console.finishCensus()
        #expect(try parts(console).last?.hasPrefix("Standardize (") == true)
        console.show(pane: .accepted)
        #expect(text(console, "accepted.none") == "Nothing is allowed: every violation blocks.")
        #expect(console.control("census.take") == nil)
        // The Overview says the same of how things stand.
        console.show(.overview)
        #expect(text(console, "stand.assertions.title") == "No rules yet")
        try click(console, "overview.requirements")
        #expect(console.section == .requirements && console.pane == .accepted)
        #expect(kept.told == [])
    }

    @Test("A way made the standard way shows its rule: a row that holds, its allowed exceptions under it on asking")
    func anAssertionThatHoldsIsARow() throws {
        let (controller, _) = try window()
        let console = try console(controller)
        try click(console, "census.take")
        try console.finishCensus()
        let family = try #require((0 ..< 20).first { (console.control("census.\($0)") as? NSButton)?.title.contains("(cipher)") == true })
        try click(console, "census.\(family)")
        let way = try #require((0 ..< 5).first { (console.control("census.\(family).way.\($0)") as? ClickLabel)?.stringValue == "seal" })
        console.confirmProposal = { _ in true }
        try click(console, "census.\(family).way.\(way).choose")
        // Where the assertion just written is.
        #expect(console.pane == .assertions)
        try settle(controller)
        // The family whose standard was just chosen is no longer one to choose.
        let left = (console.census?.families.count ?? 0) - 1
        #expect(try parts(console) == ["Rules (1)", "Allowed Exceptions (1)", Assertions.Pane.ways.tab(left)])
        #expect(text(console, "stand.assertions.title") == "The rule holds")
        #expect(text(console, "requirement.0.name") == "One way to encrypt")
        #expect(console.control("requirement.0.break.0") == nil)
        #expect((console.control("requirement.0.toggle") as? NSButton)?.title.hasSuffix("1 violation") == true)
        try click(console, "requirement.0.toggle")
        #expect((console.control("requirement.0.break.0") as? ClickLabel)?.stringValue.contains(Assertions.soft("billing/export.py:5")) == true)
        try click(console, "requirement.0.toggle")
        #expect(console.control("requirement.0.break.0") == nil)
        #expect(kept.told == [])
    }

    @Test("A name being typed is kept when the kind of rule is chosen next")
    func theNameOutlivesAChoice() throws {
        let (controller, _) = try window()
        let console = try console(controller)
        try click(console, "requirements.add")
        let field = try #require(console.control("requirement.form.name") as? NSTextField)
        field.selectText(nil)
        let editor = try #require(field.currentEditor() as? NSTextView)
        editor.insertText("One way", replacementRange: NSRange(location: 0, length: editor.string.utf16.count))
        try choose({ $0 == Assertions.Kind.onlyHere.title }, in: "requirement.form.kind", of: console)
        #expect(text(console, "requirement.form.name") == "One way")
        #expect(text(console, "requirement.form.problems")?.contains("Give it a name") == false)
    }

    @Test("How things stand is readable in a narrow console: text over buttons, none cut or squeezed", arguments: [680.0, 760, 1000, 1400])
    func theCardReflows(width: Double) throws {
        let (controller, folder) = try window()
        let root = folder.top.path
        let home = root + "/.home"
        try FileManager.default.createDirectory(atPath: home, withIntermediateDirectories: true)
        try Self.git(["init", "-q", "-b", "main"], in: root, home: home)
        let program = Self.repository.appendingPathComponent("engine/target/debug/drift-check").path
        let console = try console(controller)
        console.helper = Assertions.GateHelper(program: program, environment: Self.environment(home))
        console.gateProgram = { Assertions.GateProgram(path: program, said: nil) }
        controller.window?.setContentSize(NSSize(width: width, height: 664))
        controller.window?.layoutIfNeeded()
        console.readStands()
        console.finishGateWork()
        try click(console, "gate.install")
        console.finishGateWork()
        console.rebuild(keepScroll: false)
        controller.window?.layoutIfNeeded()
        let title = try #require(console.control("gate.title") as? NSTextField)
        var above: NSView? = title
        while let view = above, !(view is ConsoleCard) { above = view.superview }
        let card = try #require(above)
        #expect(card.frame.width <= console.view.detail.contentSize.width)
        for name in ["gate.title", "gate.summary", "seal.title", "seal.summary", "stand.assertions.title"] {
            let field = try #require(console.control(name) as? NSTextField, "no \(name)")
            let frame = field.convert(field.bounds, to: card)
            #expect(card.bounds.contains(frame), "\(name) \(frame) in \(card.bounds)")
            #expect(frame.width >= min(120, field.attributedStringValue.size().width), "\(name) is \(frame.width) wide")
            // All of it is there: as tall as its words need at that width.
            let needs = field.cell?.cellSize(forBounds: NSRect(x: 0, y: 0, width: frame.width, height: 10000)).height ?? 0
            #expect(frame.height >= needs - 1, "\(name) \(frame.height) of \(needs)")
        }
        for name in ["gate.uninstall", "gate.details", "seal.start"] {
            guard let button = console.control(name) as? NSButton else { continue }
            let frame = button.convert(button.bounds, to: card)
            #expect(card.bounds.contains(frame), "\(name) \(frame) in \(card.bounds)")
            #expect(frame.width >= button.intrinsicContentSize.width - 1, "\(name) is cut")
        }
    }

    @Test("A form nobody typed in says what it still needs on one quiet line; once typed in, what is wrong is a warning")
    func aFormWarnsOnlyOnceTypedIn() throws {
        let (controller, _) = try window()
        let console = try console(controller)
        try click(console, "requirements.add")
        let problems = try #require(console.control("requirement.form.problems") as? NSTextField)
        #expect(problems.stringValue.hasPrefix("Still needed: Give it a name"))
        #expect(!problems.stringValue.contains("\u{26A0}\u{FE0E}"))
        #expect((console.control("requirement.form.save") as? NSButton)?.isEnabled == false)
        try type("Encryption has one way", into: "requirement.form.name", of: console)
        let after = try #require(console.control("requirement.form.problems") as? NSTextField)
        #expect(after.stringValue.hasPrefix("\u{26A0}\u{FE0E}"))
        #expect(!after.stringValue.contains("Give it a name"))
        // Closed and opened again, it is as nobody typed in it.
        try click(console, "requirement.form.cancel")
        #expect(console.control("requirement.form.save") == nil)
        try click(console, "requirements.add")
        #expect(text(console, "requirement.form.problems")?.hasPrefix("Still needed:") == true)
    }

    // MARK: A large folder

    /// A folder whose cipher is called `n` ways: a function of its own in
    /// each of `n` files.
    private func many(_ n: Int) throws -> (EditorWindowController, FlowFolder) {
        var files: [String: String] = [:]
        for index in 0 ..< n {
            files["app/part\(index).py"] = "from cryptography.fernet import Fernet\n\n\ndef seal\(index)(key, data):\n    return Fernet(key).encrypt(data)\n"
        }
        return try window(files)
    }

    /// The buttons under `view`.
    private func buttons(in view: NSView) -> Int {
        view.subviews.reduce(view is NSButton ? 1 : 0) { $0 + buttons(in: $1) }
    }

    @Test("What a family calls is listed five at first, most called first, and all of it on asking")
    func whatAFamilyCallsIsListed() throws {
        let names = ["md5", "sha1", "sha224", "sha256", "sha384", "sha512", "blake2b"]
        var source = "import hashlib\n\n"
        for (index, name) in names.enumerated() {
            source += "\ndef digest\(index)(data):\n"
            // The later the more often: the list is not the order written.
            for _ in 0 ... index { source += "    hashlib.\(name)(data)\n" }
            source += "    return data\n"
        }
        let (controller, _) = try window(["app/digests.py": source])
        let console = try console(controller)
        try click(console, "census.take")
        try console.finishCensus()
        let family = try #require(console.census?.families.firstIndex { $0.callees.count > Assertions.calleesAtFirst })
        let found = try #require(console.census?.families[family])
        try click(console, "census.\(family)")
        let top = Assertions.calleeRows(found, all: false)
        let all = Assertions.calleeRows(found, all: true)
        #expect(top.rows.map(\.calls) == top.rows.map(\.calls).sorted(by: >))
        for (index, row) in top.rows.enumerated() {
            #expect(text(console, "census.\(family).callee.\(index)") == Assertions.soft(row.said))
            #expect(text(console, "census.\(family).callee.\(index).calls") == "\(row.calls)")
        }
        #expect(console.control("census.\(family).callee.\(Assertions.calleesAtFirst)") == nil)
        #expect((console.control("census.\(family).callees.more") as? NSButton)?.title == "Show All \(all.rows.count)")
        try click(console, "census.\(family).callees.more")
        #expect(text(console, "census.\(family).callee.\(all.rows.count - 1)") == Assertions.soft(all.rows[all.rows.count - 1].said))
        #expect((console.control("census.\(family).callees.more") as? NSButton)?.title == "Show Top \(Assertions.calleesAtFirst)")
        try click(console, "census.\(family).callees.more")
        #expect(console.control("census.\(family).callee.\(Assertions.calleesAtFirst)") == nil)
        #expect(kept.told == [])
    }

    @Test("A scan of hundreds of ways is shown ten at a time, with more on asking, and drawn once")
    func aLargeCensus() throws {
        let (controller, _) = try many(240)
        let console = try console(controller)
        try click(console, "census.take")
        // Under way: said where it is, and its button waits.
        #expect((console.control("census.take") as? NSButton)?.isEnabled == false)
        #expect(text(console, "census.progress")?.hasPrefix("Counting the ways") == true)
        try console.finishCensus()
        let family = try #require((0 ..< 20).first { (console.control("census.\($0)") as? NSButton)?.title.contains("(cipher)") == true })
        try click(console, "census.\(family)")
        // The most called first, ten of them, and what is left said.
        #expect(console.control("census.\(family).way.9") != nil)
        #expect(console.control("census.\(family).way.10") == nil)
        #expect(text(console, "census.\(family).more.said") == "230 more, less called")
        #expect((console.control("census.\(family).more") as? NSButton)?.title == "Show 50 More")
        // Not a button a way: the page holds a few dozen, not hundreds.
        #expect(buttons(in: console.view) < 40)
        // Drawn once: what else changes leaves it as it is.
        let drawn = console.partsDrawn["census"]
        console.reload()
        console.rebuild(keepScroll: true)
        #expect(console.partsDrawn["census"] == drawn)
        // Asking for more shows fifty more, where they are.
        try click(console, "census.\(family).more")
        #expect(console.control("census.\(family).way.59") != nil)
        #expect(console.control("census.\(family).way.60") == nil)
        #expect(text(console, "census.\(family).more.said") == "180 more, less called")
        #expect(kept.told == [])
    }

    @Test("Hundreds of violations made exceptions at once are listed a part at a time")
    func manyBreaksAccepted() throws {
        let (controller, folder) = try many(120)
        let console = try console(controller)
        try click(console, "census.take")
        try console.finishCensus()
        let family = try #require((0 ..< 20).first { (console.control("census.\($0)") as? NSButton)?.title.contains("(cipher)") == true })
        try click(console, "census.\(family)")
        var asked: Assertions.Confirm?
        console.confirmProposal = { confirm in
            asked = confirm
            return true
        }
        try click(console, "census.\(family).way.0.choose")
        #expect(asked?.button == "Write and Allow 119")
        #expect(asked?.parts.count == 119)
        #expect(asked?.parts.first.map { $0.what.hasPrefix("Fernet  in seal") && $0.place.hasPrefix("app/part") } == true)
        #expect(folder.read(".drift/accepted.toml").contains(Assertions.whyBefore))
        try settle(controller)
        // The accepted: ten, and the rest counted.
        console.show(pane: .accepted)
        #expect(console.control("accepted.9") != nil)
        #expect(console.control("accepted.10") == nil)
        #expect(text(console, "accepted.more.said") == "109 more")
        #expect(buttons(in: console.view) < 120)
        // Under the assertion, once its row is opened: fifty, and how
        // many more there are.
        console.show(pane: .assertions)
        #expect(console.control("requirement.0.break.0") == nil)
        try click(console, "requirement.0.toggle")
        #expect(console.control("requirement.0.break.49") != nil)
        #expect(console.control("requirement.0.break.50") == nil)
        #expect(text(console, "requirement.0.more") == "and 69 more: Flow > Check Rules lists every one")
        #expect(buttons(in: console.view) < 120)
        #expect(kept.told == [])
    }

    /// The views under `view`.
    private func views(in view: NSView) -> Int {
        view.subviews.reduce(1) { $0 + views(in: $1) }
    }

    @Test("A folder of two thousand ways draws each part of the page quickly, and only the part shown")
    func aLargeFolderDrawsQuickly() throws {
        let (controller, _) = try many(2000)
        let console = try console(controller)
        try click(console, "census.take")
        try console.finishCensus()
        let family = try #require((0 ..< 20).first { (console.control("census.\($0)") as? NSButton)?.title.contains("(cipher)") == true })
        try click(console, "census.\(family)")
        console.confirmProposal = { _ in true }
        try click(console, "census.\(family).way.0.choose")
        try settle(controller)
        let clock = ContinuousClock()
        for pane in Assertions.Pane.allCases {
            console.show(pane: pane)
            // Drawn again from nothing, as after a change of width.
            console.forgetParts()
            let took = clock.measure { console.rebuild(keepScroll: true) }
            let again = clock.measure { console.rebuild(keepScroll: true) }
            let count = views(in: console.view.stack)
            print("console draw: \(pane.rawValue) \(took) then \(again), \(count) views")
            #expect(took < .milliseconds(250), "\(pane.rawValue) took \(took)")
            #expect(again < .milliseconds(250), "\(pane.rawValue) took \(again) again")
            #expect(count < 700, "\(pane.rawValue) has \(count) views")
        }
        // The row opened: fifty of its breaks, not two thousand.
        console.show(pane: .assertions)
        try click(console, "requirement.0.toggle")
        let open = clock.measure { console.rebuild(keepScroll: true) }
        print("console draw: row open \(open), \(views(in: console.view.stack)) views")
        #expect(open < .milliseconds(250))
        #expect(views(in: console.view.stack) < 700)
        #expect(kept.told == [])
    }
}

extension AssertionsConsoleWindowTests {
    @Test("Legacy helper checkboxes start unchecked and display the existing and unresolved callers")
    func legacyHelperChoices() throws {
        let input = """
        {"capability":"config","legacy":[
          {"helper":"shop/legacy.py::read","callers":["jobs.py:3"],"ambiguous":["unclear.py:2"]},
          {"helper":"shop/other.py::value","callers":[],"ambiguous":[]}
        ]}
        """
        let proposal = try JSONDecoder().decode(CapabilitiesConsole.Proposal.self, from: Data(input.utf8))
        let alert = FlowConsoleTab.confirmAlert(proposal.confirm().shown)
        let buttons = FlowConsoleTab.legacyChoices(proposal.legacy, in: alert)
        #expect(buttons.map(\.title) == ["shop/legacy.py::read", "shop/other.py::value"])
        #expect(buttons.allSatisfy { $0.state == .off })
        let content = try #require(alert.accessoryView as? NSStackView)
        let scroll = try #require(content.arrangedSubviews.last as? NSScrollView)
        let list = try #require(scroll.documentView as? NSStackView)
        let lines = list.arrangedSubviews.compactMap { ($0 as? NSTextField)?.stringValue }
        #expect(lines == ["Keep jobs.py:3\nUnresolved unclear.py:2", "No existing calls"])
        buttons.first?.state = .on
        #expect(buttons.filter { $0.state == .on }.map(\.title) == ["shop/legacy.py::read"])
    }
}
