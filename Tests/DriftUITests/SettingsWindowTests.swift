import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The Settings window: categories down the side, the chosen one's
/// settings beside them, and nothing written to a file until Apply.
/// Every test has config files of its own in a temporary folder.
@MainActor
@Suite("Settings window")
struct SettingsWindowTests {
    init() { _ = NSApplication.shared }

    /// A window on a config folder of its own, and what it asked for.
    @MainActor
    private final class Fixture {
        let root: URL
        let location: DriftConfigLocation
        var applied: [[SettingsFile]] = []
        var opened: [URL] = []
        var checks = 0
        private(set) var controller: SettingsWindowController!

        init(
            config: String? = nil, keys: String? = nil, theme: String? = nil, folders: [String] = [], features: [FeatureProgram] = [],
            servers: [LanguageServers.Known] = [], database: (any SettingsDatabase)? = nil
        ) throws {
            root = FileManager.default.temporaryDirectory
                .appendingPathComponent("drift-settings-window-\(UUID().uuidString)", isDirectory: true)
            location = DriftConfigLocation(directory: root.appendingPathComponent("config/drift", isDirectory: true), database: database)
            try FileManager.default.createDirectory(at: location.themes, withIntermediateDirectories: true)
            if let config { try Data(config.utf8).write(to: location.config) }
            if let keys { try Data(keys.utf8).write(to: location.keys) }
            if let theme { try Data(theme.utf8).write(to: location.theme) }
            make(folders: folders, features: features, servers: servers)
        }

        func make(folders: [String] = [], features: [FeatureProgram] = [], servers: [LanguageServers.Known] = []) {
            controller = SettingsWindowController(context: .init(
                location: location, folders: folders, version: "9.9.9", features: features, servers: servers, serverBin: "/drift/bin"
            ))
            controller.onApply = { [weak self] in self?.applied.append($0) }
            controller.onOpenFile = { [weak self] in self?.opened.append($0) }
            controller.onCheckForUpdates = { [weak self] in self?.checks += 1 }
        }

        /// A folder under the root, to stand for a project.
        func folder(_ name: String) throws -> String {
            let folder = root.appendingPathComponent(name, isDirectory: true)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            return folder.path
        }

        func text(_ file: SettingsFile) -> String {
            (try? String(contentsOf: file.url(in: location), encoding: .utf8)) ?? ""
        }

        var settings: Settings { Settings(file: location.readConfig()) }

        deinit {
            try? FileManager.default.removeItem(at: root)
        }
    }

    private func key(_ characters: String, code: UInt16, _ flags: NSEvent.ModifierFlags) throws -> NSEvent {
        try #require(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: 0, context: nil,
            characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code
        ))
    }

    // MARK: The window

    @Test("Zoom preserves unsaved settings and scales rows created after changing categories")
    func settingsZoom() throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        controller.select(.ai)
        controller.set("appearance.font_size", to: .integer(18))
        let setup = try #require(controller.control("ai.copilot"))
        let theme = EditorTheme.standard.withFontSize(21)
        controller.restyle(theme)
        controller.restyle(theme)
        #expect(controller.control("ai.copilot") === setup)
        #expect(controller.titleLabel.font?.pointSize == 30)
        #expect(controller.sidebar.rowHeight == 42)
        controller.select(.keys)
        #expect(controller.keysView?.table.rowHeight == 33)
        controller.restyle(.standard)
        #expect(controller.titleLabel.font?.pointSize == 20)
        #expect(controller.keysView?.table.rowHeight == 22)
        #expect(controller.hasChanges && fixture.applied.isEmpty)
    }

    @Test("Copilot offers browser sign-in without separate software or settings changes")
    func copilotSetup() throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        controller.select(.ai)
        let window = try #require(controller.window)
        let setup = try #require(controller.control("ai.copilot"))
        let clip = controller.paneScroll.contentView
        for width in [880, 720] {
            window.setContentSize(NSSize(width: width, height: 620))
            window.layoutIfNeeded()
            func checkLayout(_ view: NSView) throws {
                let bounds = view.convert(view.bounds, to: clip)
                #expect(bounds.minX >= 0 && bounds.maxX <= clip.bounds.width)
                if let field = view as? NSTextField {
                    let size = try #require(field.cell).cellSize(forBounds: NSRect(x: 0, y: 0, width: field.frame.width, height: 1000))
                    #expect(field.frame.height + 0.5 >= size.height, "\(field.stringValue) is cut off")
                }
                try view.subviews.forEach(checkLayout)
            }
            try checkLayout(setup)
        }
        for key in ["sdk", "node", "cli"] {
            #expect(controller.control("ai.copilot." + key) == nil)
        }
        #expect((controller.control("ai.copilot.login") as? NSButton)?.title == "Sign in with GitHub")
        #expect((controller.control("ai.copilot.check") as? NSButton)?.isEnabled == true)
        #expect((controller.control("ai.copilot.status") as? NSTextField)?.stringValue.contains("GitHub") == true)
        #expect(!controller.hasChanges && fixture.text(.config).isEmpty)
    }

    @Test("Check Setup runs only on request outside a project and supports retry")
    func copilotCheck() async throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        let script = fixture.root.appendingPathComponent("check")
        controller.copilotHelper = script
        controller.select(.ai)
        let check = try #require(controller.control("ai.copilot.check") as? NSButton)
        let status = try #require(controller.control("ai.copilot.status") as? NSTextField)
        let stub = #"""
        #!/bin/sh
        read -r request || exit 1
        [ "$PWD" = / ] && [ "$request" = '{"copilot_setup":true}' ] || exit 2
        """#
        for success in [false, true] {
            let reply = success ? #"{"action":"done","signed_in":true}"# : #"{"error":"Copilot SDK is missing."}"#
            try Data((stub + "\necho '\(reply)'\n").utf8).write(to: script)
            try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
            check.performClick(nil)
            #expect(check.title == "Cancel")
            try await waitOnMain(seconds: 3) { check.title == "Check Setup" }
            #expect(status.stringValue.contains(success ? "Load Models" : "SDK is missing"))
            #expect(!controller.hasChanges)
        }
        check.performClick(nil)
        check.performClick(nil)
        #expect(status.stringValue.contains("cancelled"))
        controller.select(.general)
        #expect(controller.control("ai.copilot.check") == nil)
    }

    @Test("Only an explicit sign-in opens GitHub, keeps the helper alive and allows cancellation")
    func copilotBrowser() async throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        let script = fixture.root.appendingPathComponent("login")
        controller.copilotHelper = script
        var opened: [String] = []
        controller.openCopilotURL = { opened.append($0.host ?? ""); return true }
        controller.select(.ai)
        let login = try #require(controller.control("ai.copilot.login") as? NSButton)
        let check = try #require(controller.control("ai.copilot.check") as? NSButton)
        let status = try #require(controller.control("ai.copilot.status") as? NSTextField)
        #expect(opened.isEmpty)
        for host in ["github.com.invalid", "github.com"] {
            let stub = #"""
            #!/bin/sh
            read -r request || exit 1
            [ "$PWD" = / ] && [ "$request" = '{"copilot_login":true}' ] || exit 2
            echo '{"copilot_url":"https://\#(host)/login/oauth/authorize?state=private"}'
            read -r stop || exit 3
            """#
            try Data((stub + "\n").utf8).write(to: script)
            try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
            login.performClick(nil)
            #expect(!login.isEnabled)
            try await waitOnMain(seconds: 3) { !opened.isEmpty || login.isEnabled }
            #expect(!status.stringValue.contains("private"))
            if host == "github.com" {
                #expect(opened == ["github.com"])
                #expect(check.title == "Cancel")
                check.performClick(nil)
                #expect(status.stringValue.contains("cancelled"))
            } else {
                #expect(opened.isEmpty && login.isEnabled)
            }
        }
        #expect(!controller.hasChanges)
    }

    @Test("AI settings keep provider and local port together until Apply")
    func aiConfiguration() throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        let ai = try #require(SettingsCatalog.categories.first { $0.title == "AI" })
        controller.select(ai.id)
        for id in ["openai","anthropic"] {
            #expect(controller.control("ai.key." + id) is NSSecureTextField)
            #expect(controller.control("ai.save." + id) is NSButton)
        }
        let provider = try #require(controller.control("ai.provider") as? NSPopUpButton)
        let port = try #require(controller.control("ai.local_port") as? NSTextField)
        #expect(provider.itemTitles == ["GitHub Copilot", "Anthropic", "OpenAI", "Local"])
        #expect(provider.titleOfSelectedItem == "GitHub Copilot" && port.stringValue == "1234")
        provider.selectItem(withTitle: "Local")
        _ = provider.sendAction(provider.action, to: provider.target)
        port.stringValue = "11434"
        _ = port.sendAction(port.action, to: port.target)
        #expect(fixture.text(.config).isEmpty)
        controller.apply()
        #expect(fixture.text(.config).contains("provider = \"local\""))
        #expect(fixture.text(.config).contains("local_port = 11434"))
        #expect(fixture.settings.diagnostics.isEmpty)
        #expect(fixture.settings.aiProvider == .local && fixture.settings.localPort == 11434)
        let invalid = Settings(file: TOMLDocument.parse("ai.provider = \"other\"\nai.local_port = 65536"))
        #expect(invalid.diagnostics.count == 2)
        #expect(invalid.aiProvider == .copilot && invalid.localPort == 1234)
    }

    @Test("The side lists every category in order, and the first is shown")
    func side() throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        #expect(controller.window?.title == "Settings")
        #expect(controller.sidebar.numberOfRows == SettingsCatalog.categories.count)
        let titles = (0..<controller.sidebar.numberOfRows).map { row in
            (controller.sidebar.view(atColumn: 0, row: row, makeIfNecessary: true) as? NSTableCellView)?.textField?.stringValue
        }
        #expect(titles == [
            "General", "Editor", "Appearance", "Syntax Colors", "Keys", "Git", "AI", "Languages", "Extensions", "Updates", "Project",
            "Flow",
        ])
        #expect(controller.selected == .general)
        #expect(controller.sidebar.selectedRow == 0)
        #expect(controller.titleLabel.stringValue == "General")
    }

    @Test("Choosing a category in the side shows its settings beside it, a control for each")
    func choosing() throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        for (row, category) in SettingsCatalog.categories.enumerated() {
            controller.sidebar.selectRowIndexes([row], byExtendingSelection: false)
            #expect(controller.selected == category.id)
            #expect(controller.titleLabel.stringValue == category.title)
            #expect(controller.summaryLabel.stringValue == category.summary)
            for field in category.fields {
                #expect(controller.control(field.setting) != nil, "\(field.setting)")
            }
            // And none of another category's.
            for other in SettingsCatalog.categories where other.id != category.id {
                for field in other.fields { #expect(controller.control(field.setting) == nil, "\(field.setting) under \(category.title)") }
            }
        }
        controller.select(.git)
        #expect(controller.sidebar.selectedRow == 5)
    }

    @Test("A window put in front during a test run cannot be seen")
    func unseen() throws {
        let fixture = try Fixture()
        let window = try #require(fixture.controller.window)
        window.makeKeyAndOrderFront(nil)
        defer { window.orderOut(nil) }
        #expect(window.alphaValue == 0)
    }

    // MARK: Apply

    @Test("A control shows what the file says, or the setting's standard value")
    func shows() throws {
        let fixture = try Fixture(config: "[editor]\nsoft_wrap = true\n\n[appearance]\ncursor = \"underline\"\nfont_size = 17\n")
        let controller = fixture.controller!
        controller.select(.editor)
        #expect((controller.control("editor.soft_wrap") as? NSButton)?.state == .on)
        controller.select(.git)
        #expect((controller.control("git.enabled") as? NSButton)?.state == .on, "the standard value")
        controller.select(.appearance)
        #expect((controller.control("appearance.cursor") as? NSPopUpButton)?.titleOfSelectedItem == "Underline")
        #expect((controller.control("appearance.font_size") as? NSTextField)?.stringValue == "17")
        #expect((controller.control("appearance.padding_x") as? NSTextField)?.stringValue == "12")
        #expect((controller.control("appearance.background_opacity") as? NSTextField)?.stringValue == "0.92")
        #expect((controller.control("appearance.theme_dark") as? NSPopUpButton)?.titleOfSelectedItem == "Drift Dark")
    }

    @Test("A change waits: no file is written until Apply, which then writes it and says which file")
    func applying() throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        #expect(!controller.applyButton.isEnabled)
        #expect(!controller.revertButton.isEnabled)

        controller.select(.editor)
        let box = try #require(controller.control("editor.soft_wrap") as? NSButton)
        #expect(box.state == .off)
        box.performClick(nil)
        #expect(box.state == .on)
        #expect(controller.hasChanges)
        #expect(controller.applyButton.isEnabled)
        #expect(controller.revertButton.isEnabled)
        #expect(controller.statusLabel.stringValue == "Changes wait until you press Apply.")
        #expect(!FileManager.default.fileExists(atPath: fixture.location.config.path), "nothing is written before Apply")
        #expect(!fixture.settings.softWrap)
        #expect(fixture.applied.isEmpty)

        controller.applyButton.performClick(nil)
        #expect(fixture.text(.config) == "[editor]\nsoft_wrap = true\n")
        #expect(fixture.settings.softWrap)
        #expect(fixture.applied == [[.config]])
        #expect(!controller.hasChanges)
        #expect(!controller.applyButton.isEnabled)
        #expect(controller.statusLabel.stringValue == "")
        #expect((controller.control("editor.soft_wrap") as? NSButton)?.state == .on, "the pane shows what was applied")
    }

    @Test("A change stays waiting while other categories are looked at")
    func acrossCategories() throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        controller.select(.editor)
        (controller.control("editor.soft_wrap") as? NSButton)?.performClick(nil)
        controller.select(.git)
        (controller.control("git.enabled") as? NSButton)?.performClick(nil)
        controller.select(.editor)
        #expect((controller.control("editor.soft_wrap") as? NSButton)?.state == .on)
        controller.apply()
        #expect(fixture.settings.softWrap)
        #expect(!fixture.settings.usesGit)
        #expect(fixture.applied == [[.config]])
    }

    @Test("Revert forgets what is waiting, and the controls go back to what the file says")
    func reverting() throws {
        let fixture = try Fixture(config: "[git]\nenabled = false\n")
        let controller = fixture.controller!
        controller.select(.git)
        let box = try #require(controller.control("git.enabled") as? NSButton)
        #expect(box.state == .off)
        box.performClick(nil)
        #expect(controller.hasChanges)
        controller.revertButton.performClick(nil)
        #expect(!controller.hasChanges)
        #expect(controller.draft.changes.isEmpty)
        #expect((controller.control("git.enabled") as? NSButton)?.state == .off)
        #expect(fixture.text(.config) == "[git]\nenabled = false\n")
        #expect(fixture.applied.isEmpty)
    }

    @Test("Applying leaves the rest of a file kept by hand as it is written")
    func keepsTheFile() throws {
        let text = "# mine\n\n[editor]\nsoft_wrap = false   # as I like it\n\n[servers.clangd]\ncommand = [\"clangd\"]\n"
        let fixture = try Fixture(config: text)
        let controller = fixture.controller!
        controller.select(.editor)
        (controller.control("editor.soft_wrap") as? NSButton)?.performClick(nil)
        controller.apply()
        #expect(fixture.text(.config) == text.replacingOccurrences(of: "= false ", with: "= true "))
    }

    @Test("Restore Defaults puts the category's settings back to what drift has with no file, once applied")
    func defaults() throws {
        let fixture = try Fixture(config: "[appearance]\nfont_size = 20\ncursor = \"block\"\n\n[git]\nenabled = false\n")
        let controller = fixture.controller!
        controller.select(.general)
        #expect(!controller.defaultsButton.isEnabled, "there is nothing of General's to put back")
        controller.select(.appearance)
        #expect(controller.defaultsButton.isEnabled)
        controller.defaultsButton.performClick(nil)
        #expect((controller.control("appearance.font_size") as? NSTextField)?.stringValue == "14")
        #expect((controller.control("appearance.cursor") as? NSPopUpButton)?.titleOfSelectedItem == "Bar")
        #expect(fixture.settings.fontSize == 20, "like any change, it waits")
        controller.apply()
        #expect(fixture.text(.config) == "[git]\nenabled = false\n")
        #expect(fixture.settings.fontSize == 14)
        #expect(!fixture.settings.usesGit, "another category's is left alone")
    }

    // MARK: Controls

    @Test("A number is kept to its bounds, and written whole when it is whole")
    func numbers() throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        controller.select(.appearance)
        func type(_ text: String, into name: String) throws -> String {
            let field = try #require(controller.control(name) as? NSTextField)
            field.stringValue = text
            _ = field.sendAction(field.action, to: field.target)
            return field.stringValue
        }
        #expect(try type("16", into: "appearance.font_size") == "16")
        #expect(try type("500", into: "appearance.padding_x") == "200")
        #expect(try type("0.5", into: "appearance.background_opacity") == "0.5")
        #expect(try type("7", into: "appearance.background_opacity") == "1")
        #expect(try type("words", into: "appearance.line_height") == "10", "what is not a number changes nothing")
        let stepper = try #require(controller.control("appearance.padding_y.stepper") as? NSStepper)
        stepper.doubleValue += 1
        _ = stepper.sendAction(stepper.action, to: stepper.target)
        #expect((controller.control("appearance.padding_y") as? NSTextField)?.stringValue == "11")
        controller.apply()
        let settings = fixture.settings
        #expect(settings.diagnostics.isEmpty, "\(settings.diagnostics)")
        #expect(settings.fontSize == 16)
        #expect(settings.paddingX == 200)
        #expect(settings.paddingY == 11)
        #expect(settings.backgroundOpacity == 1)
        #expect(fixture.text(.config).contains("font_size = 16\n"))
    }

    @Test("A choice, a font, and a theme are each one of a list, and a theme of your own is among them")
    func choices() throws {
        let fixture = try Fixture(config: "[appearance]\ntheme_light = \"Gone\"\nfont_family = [\"No Such Font 123\", \"Menlo\"]\n")
        try Data("background = \"#010203\"\n".utf8).write(to: fixture.location.themes.appendingPathComponent("Mine.toml"))
        let controller = fixture.controller!
        controller.select(.appearance)

        let dark = try #require(controller.control("appearance.theme_dark") as? NSPopUpButton)
        #expect(dark.itemTitles.contains("Mine"))
        #expect(Themes.builtIn.allSatisfy { dark.itemTitles.contains($0.name) })
        let light = try #require(controller.control("appearance.theme_light") as? NSPopUpButton)
        #expect(light.titleOfSelectedItem == "Gone (not found)", "a theme that is not there is still what the file says")

        dark.selectItem(withTitle: "Mine")
        _ = dark.sendAction(dark.action, to: dark.target)
        let cursor = try #require(controller.control("appearance.cursor") as? NSPopUpButton)
        cursor.selectItem(withTitle: "Hollow block")
        _ = cursor.sendAction(cursor.action, to: cursor.target)

        let font = try #require(controller.control("appearance.font_family") as? NSPopUpButton)
        #expect(font.titleOfSelectedItem == "No Such Font 123", "the first of a list is the one asked for")
        #expect(font.itemTitles.first == "System Monospaced")
        #expect(font.itemTitles.contains("Menlo"))
        font.selectItem(withTitle: "Menlo")
        _ = font.sendAction(font.action, to: font.target)

        controller.apply()
        let settings = fixture.settings
        #expect(settings.diagnostics.isEmpty, "\(settings.diagnostics)")
        #expect(settings.themeDark == "Mine")
        #expect(settings.themeLight == "Gone")
        #expect(settings.cursor == .blockHollow)
        #expect(settings.fontFamilies == ["Menlo"])
    }

    @Test("A color is picked, or left to drift")
    func colors() throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        controller.select(.appearance)
        let well = try #require(controller.control("appearance.divider_color") as? NSColorWell)
        #expect((controller.control("appearance.divider_color.automatic") as? NSButton)?.isEnabled == false)
        well.color = NSColor(srgbRed: 0x11 / 255, green: 0x22 / 255, blue: 0x33 / 255, alpha: 1)
        _ = well.sendAction(well.action, to: well.target)
        controller.apply()
        #expect(fixture.settings.dividerColor == RGBColor(red: 0x11, green: 0x22, blue: 0x33))
        let automatic = try #require(controller.control("appearance.divider_color.automatic") as? NSButton)
        #expect(automatic.isEnabled)
        automatic.performClick(nil)
        controller.apply()
        #expect(fixture.settings.dividerColor == nil)
        #expect(fixture.text(.config) == "")
    }

    // MARK: Syntax colors

    @Test("A syntax role is given a color and a slant in theme.toml, and Reset gives it back to the theme")
    func syntax() throws {
        let fixture = try Fixture(theme: "[syntax]\ncomment = \"#778899\"\n")
        let controller = fixture.controller!
        controller.select(.syntax)
        for role in SyntaxRole.allCases {
            #expect(controller.control("syntax.\(role.rawValue)") is NSColorWell, "\(role)")
            #expect(controller.control("italic.\(role.rawValue)") is NSButton, "\(role)")
        }
        #expect((controller.control("syntax.comment") as? NSColorWell)?.color.hexText == "#778899")
        #expect((controller.control("syntax.comment.reset") as? NSButton)?.isEnabled == true)
        #expect((controller.control("syntax.keyword.reset") as? NSButton)?.isEnabled == false)
        // The theme's own color for a keyword: Mocha's pink.
        #expect((controller.control("syntax.keyword") as? NSColorWell)?.color.hexText == "#f5c2e7")
        #expect((controller.control("italic.parameter") as? NSButton)?.state == .on)
        #expect((controller.control("italic.keyword") as? NSButton)?.state == .off)

        let well = try #require(controller.control("syntax.keyword") as? NSColorWell)
        well.color = NSColor(srgbRed: 1, green: 0x79 / 255, blue: 0xC6 / 255, alpha: 1)
        _ = well.sendAction(well.action, to: well.target)
        (controller.control("italic.keyword") as? NSButton)?.performClick(nil)
        (controller.control("syntax.comment.reset") as? NSButton)?.performClick(nil)
        #expect(fixture.text(.theme) == "[syntax]\ncomment = \"#778899\"\n", "nothing is written before Apply")
        controller.apply()

        let overrides = ThemeOverrides(file: fixture.location.readTheme())
        #expect(overrides.diagnostics.isEmpty)
        #expect(overrides.syntax == [.keyword: .fixed(RGBColor(red: 0xFF, green: 0x79, blue: 0xC6))])
        #expect(overrides.italic == [.keyword: true])
        #expect(fixture.applied == [[.theme]])

        controller.restoreDefaults()
        controller.apply()
        #expect(fixture.text(.theme) == "")
    }

    // MARK: Keys

    @Test("Every command is listed with its key, and the list can be searched")
    func keysListed() throws {
        let fixture = try Fixture(keys: "[pane]\nsplit_right = \"cmd+k\"\n")
        let controller = fixture.controller!
        controller.select(.keys)
        let keys = try #require(controller.keysView)
        #expect(keys.rows.map(\.command) == MainMenu.commands.map(\.id))
        #expect(keys.table.numberOfRows == MainMenu.commands.count)
        let split = try #require(keys.rows.first { $0.command == "pane.split_right" })
        #expect(split.title == "Split Right")
        #expect(split.key == KeyChord("cmd+k"))
        #expect(split.changed)
        #expect(keys.rows.first { $0.command == "app.quit" }?.key == KeyChord("cmd+q"))
        #expect(keys.rows.first { $0.command == "app.settings" }?.key == KeyChord("cmd+,"))

        keys.filter("split")
        #expect(!keys.rows.isEmpty)
        #expect(keys.rows.allSatisfy { $0.title.lowercased().contains("split") || $0.command.contains("split") })
        keys.filter("cmd+q")
        #expect(keys.rows.map(\.command) == ["app.quit"])
        keys.filter("")
        #expect(keys.rows.count == MainMenu.commands.count)
    }

    @Test("Clicking a command's key and pressing a new one gives it that key, once applied")
    func recording() throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        controller.window?.makeKeyAndOrderFront(nil)
        defer { controller.window?.orderOut(nil) }
        controller.select(.keys)
        let keys = try #require(controller.keysView)
        let row = try #require(keys.rows.firstIndex { $0.command == "file.open_folder" })
        #expect(keys.rows[row].key == nil)

        // A key pressed while no command waits for one is not taken.
        #expect(!keys.table.performKeyEquivalent(with: try key("j", code: 38, [.command, .shift])))
        #expect(!controller.hasChanges)

        keys.record(row: row)
        #expect(keys.recording == "file.open_folder")
        #expect(keys.recordButton.title == "Press a Key...")
        // A key typing needs is not one a command can have.
        keys.table.keyDown(with: try key("j", code: 38, []))
        #expect(keys.recording == "file.open_folder")
        #expect(keys.message.stringValue == "A key for a command needs Command or Control held, or is a function key.")

        #expect(keys.table.performKeyEquivalent(with: try key("j", code: 38, [.command, .shift])))
        #expect(keys.recording == nil)
        #expect(keys.rows[row].key == KeyChord("cmd+shift+j"))
        #expect(keys.rows[row].changed)
        #expect(!FileManager.default.fileExists(atPath: fixture.location.keys.path), "nothing is written before Apply")

        controller.apply()
        #expect(fixture.applied == [[.keys]])
        let keymap = Keymap(defaults: MainMenu.keymapDefaults, file: fixture.location.readKeys())
        #expect(keymap.diagnostics.isEmpty, "\(keymap.diagnostics)")
        #expect(keymap.key(for: "file.open_folder") == KeyChord("cmd+shift+j"))
    }

    @Test("Escape leaves a command's key as it is")
    func recordingCalledOff() throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        controller.select(.keys)
        let keys = try #require(controller.keysView)
        let row = try #require(keys.rows.firstIndex { $0.command == "pane.split_right" })
        keys.record(row: row)
        keys.table.keyDown(with: try key("\u{1B}", code: 53, []))
        #expect(keys.recording == nil)
        #expect(keys.rows[row].key == KeyChord("cmd+d"))
        #expect(!controller.hasChanges)
    }

    @Test("A key another command has is taken from it, and the window says so")
    func conflict() throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        controller.select(.keys)
        let keys = try #require(controller.keysView)
        let row = try #require(keys.rows.firstIndex { $0.command == "file.open_folder" })
        let chord = try #require(KeyChord("cmd+d"))
        keys.assign(chord, row: row)
        #expect(keys.message.stringValue == "\u{2318}D was Split Right's, which now has no key.")
        #expect(keys.rows.first { $0.command == "pane.split_right" }?.key == nil)
        controller.apply()
        let keymap = Keymap(defaults: MainMenu.keymapDefaults, file: fixture.location.readKeys())
        #expect(keymap.diagnostics.isEmpty, "\(keymap.diagnostics)")
        #expect(keymap.key(for: "file.open_folder") == KeyChord("cmd+d"))
        #expect(keymap.key(for: "pane.split_right") == nil)
    }

    @Test("A command can be left with no key, and Reset gives it back the one it has by itself")
    func noKeyAndReset() throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        controller.select(.keys)
        let keys = try #require(controller.keysView)
        let row = try #require(keys.rows.firstIndex { $0.command == "app.quit" })
        keys.table.selectRowIndexes([row], byExtendingSelection: false)
        #expect(keys.clearButton.isEnabled)
        #expect(!keys.resetButton.isEnabled)
        keys.clearButton.performClick(nil)
        #expect(keys.rows[row].key == nil)
        controller.apply()
        #expect(fixture.text(.keys) == "[app]\nquit = \"\"\n")

        let again = try #require(controller.keysView)
        again.table.selectRowIndexes([row], byExtendingSelection: false)
        #expect(again.resetButton.isEnabled)
        again.resetButton.performClick(nil)
        #expect(again.rows[row].key == KeyChord("cmd+q"))
        controller.apply()
        #expect(fixture.text(.keys) == "")
    }

    // MARK: Lists of named values

    @Test("Each server's row fits the pane: its command and how it stands are all there to read")
    func serverRowsFit() throws {
        let servers = [
            LanguageServers.Known(
                language: "bash", title: "Bash", name: "bash-language-server", command: ["bash-language-server", "start"],
                install: "npm install -g bash-language-server"
            ),
            LanguageServers.Known(
                language: "typescript", title: "TypeScript", name: "typescript-language-server",
                command: ["typescript-language-server", "--stdio"], install: "npm install -g typescript-language-server typescript"
            ),
        ]
        let fixture = try Fixture(servers: servers)
        let controller = fixture.controller!
        controller.select(.languages)
        controller.window?.layoutIfNeeded()
        let pane = try #require(controller.paneScroll.documentView)
        let width = controller.paneScroll.contentView.bounds.width
        var labels: [NSTextField] = []
        func walk(_ view: NSView) {
            if let field = view as? NSTextField { labels.append(field) }
            view.subviews.forEach(walk)
        }
        walk(pane)
        let standing = labels.filter { $0.stringValue.hasPrefix("Not installed") }
        #expect(standing.count == 2)
        for label in labels where !label.stringValue.isEmpty {
            let frame = label.convert(label.bounds, to: controller.paneScroll.contentView)
            #expect(frame.maxX <= width, "\(label.stringValue) runs past the pane")
            let needed = try #require(label.cell).cellSize(forBounds: NSRect(x: 0, y: 0, width: label.frame.width, height: 1000))
            if !label.isEditable {
                #expect(needed.height <= label.frame.height + 0.5, "\(label.stringValue) is cut off")
            }
        }
    }

    @Test("A language server's command and settings are added, written over, and taken out")
    func servers() throws {
        let fixture = try Fixture(config: "[servers.clangd]\ncommand = [\"clangd\"]\n")
        let controller = fixture.controller!
        controller.select(.languages)
        let servers = try #require(controller.entryViews["servers"])
        #expect(servers.rows == [.init(name: "clangd.command", value: .array([.string("clangd")]), written: true)])

        #expect(!servers.add(name: "pyright", value: "1"), "a name needs the server's and the setting's")
        #expect(!servers.message.stringValue.isEmpty)
        #expect(servers.add(name: "pyright.settings.python.analysis.typeCheckingMode", value: "\"strict\""))
        #expect(servers.add(name: "pyright.settings.python.venv", value: "bare words"))
        servers.setValue("[\"clangd\", \"--background-index\"]", row: 0)
        #expect(servers.rows.count == 3)
        controller.apply()

        let file = try #require(fixture.location.readConfig())
        #expect(file["servers.clangd.command"] == .array([.string("clangd"), .string("--background-index")]))
        #expect(file["servers.pyright.settings.python.analysis.typeCheckingMode"] == .string("strict"))
        #expect(file["servers.pyright.settings.python.venv"] == .string("bare words"), "what is not a value is words")
        #expect(fixture.settings.diagnostics.isEmpty, "\(fixture.settings.diagnostics)")

        let again = try #require(controller.entryViews["servers"])
        again.table.selectRowIndexes([0], byExtendingSelection: false)
        again.removeButton.performClick(nil)
        controller.apply()
        #expect(fixture.location.readConfig()?["servers.clangd.command"] == nil)
        #expect(fixture.location.readConfig()?["servers.pyright.settings.python.venv"] != nil)
    }

    @Test("What a feature declares is listed at its own value until the file gives it another")
    func features() throws {
        let program = FeatureProgram(
            name: "todo", folder: URL(fileURLWithPath: "/features/todo"), run: ["todo"], id: "todo",
            settings: ["item": .string("Task"), "mark_saved": .boolean(true)], permissions: nil
        )
        let fixture = try Fixture(config: "[features.todo]\nmark_saved = false\n", features: [program])
        let controller = fixture.controller!
        controller.select(.extensions)
        #expect(controller.control("control.socket") != nil)
        let features = try #require(controller.entryViews["features"])
        #expect(features.rows == [
            .init(name: "todo.item", value: .string("Task"), written: false),
            .init(name: "todo.mark_saved", value: .boolean(false), written: true),
        ])
        features.setValue("\"Chore\"", row: 0)
        features.remove(row: 1)
        #expect(features.rows == [
            .init(name: "todo.item", value: .string("Chore"), written: true),
            .init(name: "todo.mark_saved", value: .boolean(true), written: false),
        ])
        controller.apply()
        #expect(fixture.text(.config) == "[features.todo]\nitem = \"Chore\"\n")
    }

    // MARK: Updates, general, project

    @Test("Updates has how often drift asks, and a button that asks now")
    func updates() throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        controller.select(.updates)
        #expect((controller.control("updates.check") as? NSButton)?.state == .on)
        #expect((controller.control("updates.version") as? NSTextField)?.stringValue == "This is drift 9.9.9.")
        let interval = try #require(controller.control("updates.interval_minutes") as? NSTextField)
        #expect(interval.stringValue == "60")
        interval.stringValue = "15"
        _ = interval.sendAction(interval.action, to: interval.target)
        (controller.control("updates.check_now") as? NSButton)?.performClick(nil)
        #expect(fixture.checks == 1)
        #expect(fixture.settings.updateIntervalMinutes == 60, "asking now applies nothing")
        controller.apply()
        #expect(fixture.settings.updateIntervalMinutes == 15)
        #expect(fixture.text(.config) == "[updates]\ninterval_minutes = 15\n")
    }

    @Test("General says where the files are, and opens each")
    func general() throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        #expect((controller.control("general.folder") as? NSTextField)?.stringValue == fixture.location.directory.path)
        (controller.control("general.open_config") as? NSButton)?.performClick(nil)
        (controller.control("general.open_keys") as? NSButton)?.performClick(nil)
        (controller.control("general.open_theme") as? NSButton)?.performClick(nil)
        #expect(fixture.opened == [fixture.location.config, fixture.location.keys, fixture.location.theme])
    }

    @Test("With a database, General says the settings are kept in it and opens no file, and Apply keeps a change there")
    func generalKept() throws {
        let database = InMemorySettingsDatabase()
        let fixture = try Fixture(database: database)
        let controller = fixture.controller!
        #expect((controller.control("general.folder") as? NSTextField)?.stringValue == fixture.location.directory.path)
        #expect(controller.control("general.open_config") == nil)
        #expect(controller.control("general.open_keys") == nil)
        #expect(controller.control("general.open_theme") == nil)
        let said = try #require(controller.control("general.kept") as? NSTextField).stringValue
        #expect(said.contains("settings database") && said.contains("config.export") && said.contains(".imported"))

        controller.select(.editor)
        let wrap = try #require(controller.control("editor.soft_wrap") as? NSButton)
        wrap.performClick(nil)
        controller.apply()
        #expect(fixture.applied == [[.config]])
        #expect(database.entries("setting").map(\.name) == ["editor.soft_wrap"])
        #expect(fixture.settings.softWrap)
        #expect(!FileManager.default.fileExists(atPath: fixture.location.config.path), "no file is written")
    }

    @Test("With no folder open, Project says so")
    func noProject() throws {
        let fixture = try Fixture()
        let controller = fixture.controller!
        controller.select(.project)
        #expect(controller.control("project.none") != nil)
        #expect(controller.control("project.flow_console") == nil)
        #expect(controller.projectFolder == nil)
    }

    @Test("Project sets a folder's own files, under its .drift, and leaves the rest of them as written")
    func project() throws {
        let fixture = try Fixture()
        let app = try fixture.folder("app")
        let lib = try fixture.folder("lib")
        try FileManager.default.createDirectory(atPath: app + "/.drift", withIntermediateDirectories: true)
        let rules = "disable = [\"Template rendering\"]\n\n[[sink]]\nname = \"Our own shell\"\nkind = \"command\"\nsymbols = [\"run_shell\"]\n"
        try Data(rules.utf8).write(to: URL(fileURLWithPath: app + "/.drift/flow.toml"))
        fixture.make(folders: [app, lib])
        let controller = fixture.controller!
        controller.select(.project)
        #expect(controller.projectFolder == app)
        #expect((controller.control("project.folder") as? NSPopUpButton)?.numberOfItems == 2)

        // What Flow looks for is the folder's Flow Console's.
        var consoles: [(String, FlowConsole.Section)] = []
        controller.onOpenFlowConsole = { consoles.append(($0, $1)) }
        (controller.control("project.flow_console") as? NSButton)?.performClick(nil)
        #expect(consoles.map(\.0) == [app])
        #expect(consoles.map(\.1) == [.overview])
        let servers = try #require(controller.entryViews["project.servers"])
        #expect(servers.add(name: "pyright.settings.python.venvPath", value: "\".venv\""))
        #expect(!FileManager.default.fileExists(atPath: app + "/.drift/servers.toml"))

        controller.apply()
        #expect(Set(fixture.applied.flatMap(\.self)) == [.projectServers(folder: app)])
        #expect(try String(contentsOfFile: app + "/.drift/flow.toml", encoding: .utf8) == rules)
        #expect(
            try String(contentsOfFile: app + "/.drift/servers.toml", encoding: .utf8)
                == "[servers.pyright.settings.python]\nvenvPath = \".venv\"\n"
        )
        #expect(!FileManager.default.fileExists(atPath: fixture.location.config.path), "your own settings are not touched")

        // The other folder has files of its own.
        controller.selectProject(lib)
        #expect(controller.projectFolder == lib)
        #expect(controller.entryViews["project.servers"]?.rows.isEmpty == true)
        (controller.control("project.open_flow") as? NSButton)?.performClick(nil)
        #expect(fixture.opened.map(\.path) == [lib + "/.drift/flow.toml"])
        #expect(!FileManager.default.fileExists(atPath: lib + "/.drift"), "looking makes nothing")
    }

    @Test("Opened again for another window, Project shows that window's folders and what is waiting still waits")
    func updated() throws {
        let fixture = try Fixture()
        let app = try fixture.folder("app")
        let controller = fixture.controller!
        controller.select(.editor)
        (controller.control("editor.soft_wrap") as? NSButton)?.performClick(nil)
        controller.update(context: .init(location: fixture.location, folders: [app], version: "9.9.9"))
        #expect(controller.projectFolder == app)
        #expect(controller.hasChanges)
        #expect((controller.control("editor.soft_wrap") as? NSButton)?.state == .on)
        controller.update(context: .init(location: fixture.location, folders: [], version: "9.9.9"))
        #expect(controller.projectFolder == nil)
    }
}

/// The look, made from drift's own settings and themes.
@MainActor
@Suite("The look from the settings")
struct SettingsLookTests {
    init() { _ = NSApplication.shared }

    private func hex(_ color: NSColor) -> String? {
        color.withAlphaComponent(1).hexText
    }

    @Test("With no file the look is drift's own: its dark theme, at its opacity, with a bar for a cursor")
    func standard() {
        let look = EditorTheme.look(settings: Settings(), location: nil)
        #expect(hex(look.theme.background) == "#0a0a0a")
        #expect(abs(look.theme.background.alphaComponent - 0.92) < 0.001)
        #expect(hex(look.theme.text) == "#cdd6f4")
        #expect(hex(look.theme.caret) == "#89b4fa")
        #expect(look.theme.cursorStyle == .bar)
        #expect(look.theme.font.pointSize == 14)
        #expect(look.theme.padding == CGPoint(x: 12, y: 10))
        #expect(abs(look.theme.lineSpacing - 0.1) < 0.001)
        #expect(look.appearance == Settings().appearance { Themes.named($0, in: nil) })
    }

    @Test("The settings' theme, font, and spacing are the look's")
    func asked() {
        let settings = Settings(file: TOMLDocument.parse("""
        [appearance]
        theme_dark = "Nord"
        theme_light = "Nord"
        font_family = "Menlo"
        font_size = 12
        line_height = 0
        padding_x = 3
        padding_y = 4
        background_opacity = 1
        cursor = "underline"
        divider_color = "#112233"
        unfocused_pane_opacity = 0.5
        """))
        let theme = EditorTheme.look(settings: settings, location: nil).theme
        #expect(hex(theme.background) == "#2e3440")
        #expect(theme.background.alphaComponent == 1)
        #expect(hex(theme.text) == "#d8dee9")
        #expect(theme.font.familyName == "Menlo")
        #expect(theme.font.pointSize == 12)
        #expect(theme.lineSpacing == 0)
        #expect(theme.padding == CGPoint(x: 3, y: 4))
        #expect(theme.cursorStyle == .underline)
        #expect(hex(theme.divider) == "#112233")
        #expect(theme.unfocusedOpacity == 0.5)
    }

    @Test("A theme of your own, in the themes folder, is found by its name")
    func yours() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("drift-look-\(UUID().uuidString)")
        let location = DriftConfigLocation(directory: directory)
        try FileManager.default.createDirectory(at: location.themes, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }
        try Data("background = \"#010203\"\nforeground = \"#f0f1f2\"\n".utf8).write(to: location.themes.appendingPathComponent("Mine.toml"))
        let settings = Settings(file: TOMLDocument.parse("appearance.theme_dark = \"Mine\"\nappearance.theme_light = \"Mine\""))
        let theme = EditorTheme.look(settings: settings, location: location).theme
        #expect(hex(theme.background) == "#010203")
        #expect(hex(theme.text) == "#f0f1f2")
    }

    @Test("A theme there is none of leaves drift's own colors, and the rest of the look as asked")
    func missing() {
        let settings = Settings(file: TOMLDocument.parse("[appearance]\ntheme_dark = \"Gone\"\ntheme_light = \"Gone\"\nfont_size = 18\n"))
        let theme = EditorTheme.look(settings: settings, location: nil).theme
        #expect(hex(theme.background) == hex(EditorTheme.standard.background))
        #expect(theme.font.pointSize == 18)
    }
}

/// Where the Settings window is in the menus.
@MainActor
@Suite("Settings in the menus")
struct SettingsMenuTests {
    @Test("Settings is in the drift menu on Cmd+comma, and in the File menu, and both open the same window")
    func items() throws {
        let menu = MainMenu.build(keymap: Keymap(defaults: MainMenu.keymapDefaults, file: nil))
        let app = try #require(MainMenu.item(for: "app.settings", in: menu))
        let file = try #require(MainMenu.item(for: "file.settings", in: menu))
        #expect(app.title == "Settings...")
        #expect(file.title == "Settings...")
        #expect(app.keyEquivalent == ",")
        #expect(app.keyEquivalentModifierMask == [.command])
        #expect(file.keyEquivalent.isEmpty)
        #expect(app.action == file.action)
        #expect(app.action == #selector(AppActions.showSettings(_:)))
        #expect(app.menu?.title == "drift")
        #expect(file.menu?.title == "File")
    }
}
