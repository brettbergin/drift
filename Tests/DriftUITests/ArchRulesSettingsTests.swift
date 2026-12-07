import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The Architecture Rules category of the Settings window: a folder's
/// marks and requirements, a row for each, changed, added to, and
/// taken out; nothing written until Apply, and then only what was
/// changed, into the same `.drift/flow.toml` a person may keep by hand.
@MainActor
@Suite("Architecture rules in the Settings window")
struct ArchRulesSettingsTests {
    private static let rules = """
    # Our rules.
    tests = true

    # Who is asking.
    [[mark]]
    name = "Login check"   # the decorator too
    kind = "auth"
    symbols = ["require_login", "*.require_login"]

    [[require]]
    name = "Handlers check the login before the database"
    from = "request"      # sources
    to = "sql"
    through = "auth"
    message = "call require_login first"

    [[require]]
    name = "Nothing reaches eval"
    from = "*"
    to = "eval"

    """

    /// A Settings window on config files of its own and on folders
    /// under the same temporary root.
    @MainActor
    private final class Fixture {
        let root: URL
        let location: DriftConfigLocation
        var applied: [[SettingsFile]] = []
        var opened: [URL] = []
        var found: [String: ArchRules.Progress] = [:]
        var catalog: Flow.Catalog?
        private(set) var controller: SettingsWindowController!

        init() throws {
            root = FileManager.default.temporaryDirectory
                .appendingPathComponent("drift-settings-rules-\(UUID().uuidString)", isDirectory: true)
            location = DriftConfigLocation(directory: root.appendingPathComponent("config/drift", isDirectory: true))
            try FileManager.default.createDirectory(at: location.directory, withIntermediateDirectories: true)
        }

        /// A folder under the root, with `rules` as its own if given.
        func folder(_ name: String, rules: String? = nil) throws -> String {
            let folder = root.appendingPathComponent(name, isDirectory: true)
            try FileManager.default.createDirectory(at: folder.appendingPathComponent(".drift"), withIntermediateDirectories: true)
            if let rules { try Data(rules.utf8).write(to: folder.appendingPathComponent(".drift/flow.toml")) }
            return folder.path
        }

        /// The window, on `folders`, showing the category.
        func open(_ folders: [String]) -> SettingsWindowController {
            controller = SettingsWindowController(context: .init(location: location, folders: folders))
            controller.onApply = { [weak self] in self?.applied.append($0) }
            controller.onOpenFile = { [weak self] in self?.opened.append($0) }
            controller.architectureFound = { [weak self] in self?.found[$0] }
            controller.flowCatalog = { [weak self] _ in self?.catalog }
            controller.select(.architecture)
            return controller
        }

        func rules(of folder: String) -> String {
            (try? String(contentsOfFile: folder + "/.drift/flow.toml", encoding: .utf8)) ?? ""
        }

        deinit {
            try? FileManager.default.removeItem(at: root)
        }
    }

    private func type(_ text: String, in controller: SettingsWindowController, _ name: String) throws {
        let field = try #require(controller.control(name) as? NSTextField, "\(name)")
        field.stringValue = text
        _ = field.sendAction(field.action, to: field.target)
    }

    private func choose(_ value: String, in controller: SettingsWindowController, _ name: String) throws {
        let popup = try #require(controller.control(name) as? NSPopUpButton, "\(name)")
        let index = try #require(popup.itemArray.firstIndex { $0.representedObject as? String == value }, "\(value) in \(name)")
        popup.selectItem(at: index)
        _ = popup.sendAction(popup.action, to: popup.target)
    }

    private func values(_ controller: SettingsWindowController, _ name: String) -> [String] {
        (controller.control(name) as? NSPopUpButton)?.itemArray.compactMap { $0.representedObject as? String } ?? []
    }

    private func chosen(_ controller: SettingsWindowController, _ name: String) -> String? {
        (controller.control(name) as? NSPopUpButton)?.selectedItem?.representedObject as? String
    }

    private func text(_ controller: SettingsWindowController, _ name: String) -> String? {
        (controller.control(name) as? NSTextField)?.stringValue
    }

    private func press(_ controller: SettingsWindowController, _ name: String) throws {
        try #require(controller.control(name) as? NSButton, "\(name)").performClick(nil)
    }

    // MARK: Showing

    @Test("The category shows the folder's marks and requirements, a row for each, as the file says them")
    func shows() throws {
        let fixture = try Fixture()
        let app = try fixture.folder("app", rules: Self.rules)
        let controller = fixture.open([app])
        #expect(controller.titleLabel.stringValue == "Architecture Rules")
        #expect(text(controller, "architecture.mark.0.name") == "Login check")
        #expect(text(controller, "architecture.mark.0.kind") == "auth")
        #expect(text(controller, "architecture.mark.0.symbols") == "require_login, *.require_login")
        #expect(controller.control("architecture.mark.1.name") == nil)

        #expect(text(controller, "architecture.require.0.name") == "Handlers check the login before the database")
        #expect(chosen(controller, "architecture.require.0.from") == "request")
        #expect(chosen(controller, "architecture.require.0.to") == "sql")
        #expect(chosen(controller, "architecture.require.0.through") == "auth")
        #expect(text(controller, "architecture.require.0.message") == "call require_login first")
        #expect(text(controller, "architecture.require.1.name") == "Nothing reaches eval")
        #expect(chosen(controller, "architecture.require.1.from") == "*")
        #expect(chosen(controller, "architecture.require.1.through") == "", "no mark: no path may go")
        #expect(text(controller, "architecture.require.1.message") == "")
        #expect(controller.control("architecture.require.2.name") == nil)
        #expect(!controller.hasChanges, "showing changes nothing")
        #expect(!controller.applyButton.isEnabled)
    }

    @Test("From, To and Passing offer the kinds and names the folder's catalog has, and its marks; what the file says that is none of them is still shown")
    func pickers() throws {
        let fixture = try Fixture()
        let odd = Self.rules.replacingOccurrences(of: "to = \"eval\"", with: "to = \"evil\"")
        let app = try fixture.folder("app", rules: odd)
        fixture.catalog = try JSONDecoder().decode(Flow.Catalog.self, from: Data("""
        {"languages": [{"pack": "python", "family": "python",
          "sources": [{"name": "Flask request data", "kind": "request"}, {"name": "The queue", "kind": "queue"}],
          "sinks": [{"name": "SQL execution", "kind": "sql"}, {"name": "eval", "kind": "eval"}],
          "marks": [{"name": "Login check", "kind": "auth"}]}], "problems": []}
        """.utf8))
        let controller = fixture.open([app])
        #expect(values(controller, "architecture.require.0.from") == ["*", "queue", "request", "Flask request data", "The queue"])
        #expect(values(controller, "architecture.require.0.to") == ["*", "eval", "sql", "SQL execution"])
        #expect(values(controller, "architecture.require.0.through") == ["", "*", "auth", "Login check"])
        #expect(values(controller, "architecture.require.1.to") == ["*", "eval", "sql", "SQL execution", "evil"])
        #expect(chosen(controller, "architecture.require.1.to") == "evil")
        #expect((controller.control("architecture.require.1.to") as? NSPopUpButton)?.titleOfSelectedItem == "evil (not known)")
        #expect((controller.control("architecture.require.1.from") as? NSPopUpButton)?.titleOfSelectedItem == "Any source")
        #expect(!controller.hasChanges)
    }

    @Test("With no catalog to ask, the pickers offer the packs' kinds")
    func standardPickers() throws {
        let fixture = try Fixture()
        let controller = fixture.open([try fixture.folder("app", rules: Self.rules)])
        #expect(values(controller, "architecture.require.0.from") == ["*", "argv", "browser", "environment", "file", "input", "request"])
        #expect(values(controller, "architecture.require.0.to").contains("sql"))
    }

    @Test("With no folder open, the category says so")
    func noFolder() throws {
        let fixture = try Fixture()
        let controller = fixture.open([])
        #expect(controller.control("architecture.none") != nil)
        #expect(controller.control("architecture.mark.add") == nil)
    }

    // MARK: Changing

    @Test("A change waits for Apply, which writes only what changed: the file's comments and its other lines stay")
    func applies() throws {
        let fixture = try Fixture()
        let app = try fixture.folder("app", rules: Self.rules)
        let controller = fixture.open([app])
        try choose("command", in: controller, "architecture.require.0.to")
        try type("ask who it is first", in: controller, "architecture.require.0.message")
        try choose("auth", in: controller, "architecture.require.1.through")
        try type("require_login", in: controller, "architecture.mark.0.symbols")
        #expect(controller.hasChanges)
        #expect(controller.applyButton.isEnabled)
        #expect(controller.statusLabel.stringValue == "Changes wait until you press Apply.")
        #expect(fixture.rules(of: app) == Self.rules, "nothing is written before Apply")

        controller.apply()
        #expect(fixture.applied == [[.projectFlow(folder: app)]])
        #expect(fixture.rules(of: app) == Self.rules
            .replacingOccurrences(of: "to = \"sql\"", with: "to = \"command\"")
            .replacingOccurrences(of: "call require_login first", with: "ask who it is first")
            .replacingOccurrences(of: "to = \"eval\"\n", with: "to = \"eval\"\nthrough = \"auth\"\n")
            .replacingOccurrences(of: "[\"require_login\", \"*.require_login\"]", with: "[\"require_login\"]"))
        #expect(!controller.hasChanges)
        #expect(chosen(controller, "architecture.require.0.to") == "command", "and the rows show the file again")
    }

    @Test("What was written in the file by hand while a change waited is kept when it is applied")
    func byHand() throws {
        let fixture = try Fixture()
        let app = try fixture.folder("app", rules: Self.rules)
        let controller = fixture.open([app])
        try choose("", in: controller, "architecture.require.0.through")
        let edited = Self.rules.replacingOccurrences(of: "# Who is asking.", with: "# Who is asking, and how.") + "\n# more to come\n"
        try Data(edited.utf8).write(to: URL(fileURLWithPath: app + "/.drift/flow.toml"))
        controller.apply()
        #expect(fixture.rules(of: app) == edited.replacingOccurrences(of: "through = \"auth\"\n", with: ""))
    }

    @Test("Revert forgets what waits, and the rows show the file again")
    func reverts() throws {
        let fixture = try Fixture()
        let app = try fixture.folder("app", rules: Self.rules)
        let controller = fixture.open([app])
        try type("Renamed", in: controller, "architecture.require.1.name")
        try press(controller, "architecture.mark.add")
        #expect(controller.control("architecture.mark.1.name") != nil)
        controller.revert()
        #expect(text(controller, "architecture.require.1.name") == "Nothing reaches eval")
        #expect(controller.control("architecture.mark.1.name") == nil)
        #expect(!controller.hasChanges)
        #expect(fixture.rules(of: app) == Self.rules)
    }

    // MARK: Adding and taking out

    @Test("A mark and a requirement are added as rows, and written under the last of their kind; a folder with no file is given one")
    func adds() throws {
        let fixture = try Fixture()
        let app = try fixture.folder("app")
        let controller = fixture.open([app])
        #expect(controller.control("architecture.mark.0.name") == nil)
        try press(controller, "architecture.mark.add")
        #expect(text(controller, "architecture.mark.0.name") == "New mark")
        #expect(text(controller, "architecture.mark.0.kind") == "auth")
        try type("Login check", in: controller, "architecture.mark.0.name")
        try type("require_login, *.require_login", in: controller, "architecture.mark.0.symbols")

        try press(controller, "architecture.require.add")
        #expect(text(controller, "architecture.require.0.name") == "New rule")
        #expect(chosen(controller, "architecture.require.0.from") == "request")
        #expect(chosen(controller, "architecture.require.0.to") == "sql")
        #expect(chosen(controller, "architecture.require.0.through") == "auth", "the mark that waits can be passed already")
        try type("Logins are checked", in: controller, "architecture.require.0.name")
        #expect(!FileManager.default.fileExists(atPath: app + "/.drift/flow.toml"))

        controller.apply()
        #expect(fixture.rules(of: app) == """
        [[mark]]
        name = "Login check"
        kind = "auth"
        symbols = ["require_login", "*.require_login"]

        [[require]]
        name = "Logins are checked"
        from = "request"
        to = "sql"
        through = "auth"

        """)
    }

    @Test("A mark's word typed over is offered to the requirements at once")
    func kinds() throws {
        let fixture = try Fixture()
        let controller = fixture.open([try fixture.folder("app", rules: Self.rules)])
        try type("login", in: controller, "architecture.mark.0.kind")
        #expect(values(controller, "architecture.require.1.through") == ["", "*", "login", "Login check"])
        // The requirement that named the old word still says it.
        #expect(values(controller, "architecture.require.0.through") == ["", "*", "login", "Login check", "auth"])
        #expect(chosen(controller, "architecture.require.0.through") == "auth")
    }

    @Test("An entry the engine would refuse the file for is not applied: Apply waits, and says what is missing")
    func refused() throws {
        let fixture = try Fixture()
        let app = try fixture.folder("app", rules: Self.rules)
        let controller = fixture.open([app])
        try press(controller, "architecture.mark.add")
        #expect(controller.hasChanges)
        #expect(!controller.applyButton.isEnabled)
        #expect(controller.statusLabel.stringValue == "The mark \"New mark\" names nothing to call: give it a name, as require_login.")
        controller.apply()
        #expect(fixture.rules(of: app) == Self.rules, "nothing is written")
        #expect(fixture.applied.isEmpty)

        try type("check_login", in: controller, "architecture.mark.1.symbols")
        #expect(controller.applyButton.isEnabled)
        try type("Nothing reaches eval", in: controller, "architecture.require.0.name")
        #expect(!controller.applyButton.isEnabled)
        #expect(controller.statusLabel.stringValue == "Two requirements are called \"Nothing reaches eval\".")
        try type("Handlers check", in: controller, "architecture.require.0.name")
        controller.apply()
        #expect(ArchRuleEdit.marks(in: fixture.rules(of: app)).map(\.name) == ["Login check", "New mark"])
        #expect(ArchRuleEdit.requirements(in: fixture.rules(of: app)).map(\.name) == ["Handlers check", "Nothing reaches eval"])
    }

    @Test("What the footer says is all there to read, however long")
    func footerShowsItAll() throws {
        let fixture = try Fixture()
        let app = try fixture.folder("app", rules: Self.rules)
        let controller = fixture.open([app])
        try press(controller, "architecture.mark.add")
        let label = controller.statusLabel
        controller.window?.layoutIfNeeded()
        let said = label.stringValue
        try #require(said.hasPrefix("The mark \"New mark\" names nothing to call"))
        let needed = try #require(label.cell).cellSize(forBounds: NSRect(x: 0, y: 0, width: label.frame.width, height: 1000))
        #expect(needed.height <= label.frame.height + 0.5, "every line of it is shown")
        #expect(label.frame.maxX <= controller.revertButton.frame.minX)
        #expect(label.toolTip == said)
    }

    @Test("The footer's buttons keep their size: the message takes the room between them")
    func footerButtonsKeepTheirSize() throws {
        let fixture = try Fixture()
        let controller = fixture.open([try fixture.folder("app", rules: Self.rules)])
        controller.window?.layoutIfNeeded()
        let content = try #require(controller.window?.contentView)
        for button in [controller.applyButton, controller.revertButton] {
            #expect(button.frame.width < 140, "\(button.title) is \(button.frame.width) wide")
        }
        #expect(abs(controller.applyButton.frame.maxX - (content.bounds.width - 20)) < 1, "Apply is at the right")
    }

    @Test("What is wrong with a file written by hand does not stop a change to it")
    func alreadyWrong() throws {
        let fixture = try Fixture()
        let wrong = Self.rules + "\n[[mark]]\nname = \"Unfinished\"\nkind = \"auth\"\n"
        let app = try fixture.folder("app", rules: wrong)
        let controller = fixture.open([app])
        try choose("command", in: controller, "architecture.require.0.to")
        #expect(controller.applyButton.isEnabled)
        controller.apply()
        #expect(fixture.rules(of: app) == wrong.replacingOccurrences(of: "to = \"sql\"", with: "to = \"command\""))
    }

    @Test("Remove takes a row out, and on Apply its entry with the blank line that set it off")
    func removes() throws {
        let fixture = try Fixture()
        let app = try fixture.folder("app", rules: Self.rules)
        let controller = fixture.open([app])
        try press(controller, "architecture.require.0.remove")
        #expect(text(controller, "architecture.require.0.name") == "Nothing reaches eval")
        #expect(controller.control("architecture.require.1.name") == nil)
        try press(controller, "architecture.mark.0.remove")
        #expect(controller.control("architecture.mark.0.name") == nil)
        #expect(fixture.rules(of: app) == Self.rules)
        controller.apply()
        // A comment over an entry is a person's, and is left.
        #expect(fixture.rules(of: app) == "# Our rules.\ntests = true\n\n# Who is asking.\n\n[[require]]\nname = \"Nothing reaches eval\"\nfrom = \"*\"\nto = \"eval\"\n")
    }

    // MARK: How the rules stand

    @Test("How many rules are broken is said as a window's check last found it, and again when a check ends")
    func counted() throws {
        let fixture = try Fixture()
        let app = try fixture.folder("app", rules: Self.rules)
        let controller = fixture.open([app])
        #expect(text(controller, "architecture.standing") == "Not checked yet: the rules are checked in a window with this folder in front.")
        #expect(text(controller, "architecture.require.0.standing") == "")

        func found(_ first: Int, _ second: Int, problems: [String] = []) -> ArchRules.Progress {
            ArchRules.Progress(requirements: [
                .init(name: "Handlers check the login before the database", from: "request", to: "sql", through: "auth", broken: first),
                .init(name: "Nothing reaches eval", from: "*", to: "eval", through: nil, broken: second),
            ], problems: problems)
        }
        fixture.found[app] = found(2, 0)
        controller.architectureChecked()
        #expect(text(controller, "architecture.standing") == "1 of 2 rules are broken, by 2 paths.")
        #expect(text(controller, "architecture.require.0.standing") == "2 paths break it")
        #expect(text(controller, "architecture.require.1.standing") == "holds")
        #expect(controller.control("architecture.problems")?.isHidden == true)

        // A change that waits has not been checked: the count says so.
        try choose("command", in: controller, "architecture.require.0.to")
        #expect(text(controller, "architecture.standing") == "1 of 2 rules are broken, by 2 paths. Counted before the changes that wait for Apply.")

        // Applied, and checked again by the window on the folder.
        controller.apply()
        fixture.found[app] = found(0, 0, problems: ["the requirement \"X\" is to \"evil\", which no sink is called or is of"])
        controller.architectureChecked()
        #expect(text(controller, "architecture.standing") == "All 2 rules hold: no path breaks one.")
        #expect(text(controller, "architecture.require.0.standing") == "holds")
        #expect(text(controller, "architecture.problems") == "the requirement \"X\" is to \"evil\", which no sink is called or is of")
        #expect(controller.control("architecture.problems")?.isHidden == false)
    }

    @Test("A check that ends while a name is being typed loses nothing typed")
    func checkedWhileTyping() throws {
        let fixture = try Fixture()
        let controller = fixture.open([try fixture.folder("app", rules: Self.rules)])
        let field = try #require(controller.control("architecture.require.0.name") as? NSTextField)
        field.stringValue = "Half a na"
        controller.architectureChecked()
        #expect(controller.control("architecture.require.0.name") === field)
        #expect(field.stringValue == "Half a na")
    }

    @Test("A folder that requires nothing says so, and each folder of the window has rules of its own")
    func folders() throws {
        let fixture = try Fixture()
        let app = try fixture.folder("app", rules: Self.rules)
        let lib = try fixture.folder("lib")
        let controller = fixture.open([app, lib])
        #expect((controller.control("architecture.folder") as? NSPopUpButton)?.numberOfItems == 2)
        controller.selectProject(lib)
        #expect(text(controller, "architecture.standing") == "This folder requires nothing yet.")
        #expect(controller.control("architecture.require.0.name") == nil)
        try press(controller, "architecture.require.add")
        #expect(text(controller, "architecture.standing") == "Nothing is required yet: what is here waits for Apply.")
        controller.apply()
        #expect(ArchRuleEdit.requirements(in: fixture.rules(of: lib)).map(\.name) == ["New rule"])
        #expect(fixture.rules(of: app) == Self.rules)
        try press(controller, "architecture.open_flow")
        #expect(fixture.opened.map(\.path) == [lib + "/.drift/flow.toml"])
    }

    @Test("Project points to the category")
    func fromProject() throws {
        let fixture = try Fixture()
        let controller = fixture.open([try fixture.folder("app", rules: Self.rules)])
        controller.select(.project)
        try press(controller, "project.architecture")
        #expect(controller.selected == .architecture)
        #expect(controller.sidebar.selectedRow == SettingsCatalog.categories.count - 1)
    }
}
