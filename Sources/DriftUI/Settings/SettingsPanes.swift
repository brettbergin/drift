import AppKit
import DriftCore

// What each category of the Settings window shows. A category's
// settings (`SettingsCatalog`) are drawn as a form, a control for each
// by its kind; what a category has besides is made here.

extension SettingsWindowController {
    // MARK: Parts

    func note(_ text: String) -> NSTextField {
        let label = NSTextField(wrappingLabelWithString: text)
        label.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        label.textColor = .secondaryLabelColor
        label.preferredMaxLayoutWidth = 560
        return label
    }

    func heading(_ text: String) -> NSTextField {
        let label = NSTextField(labelWithString: text)
        label.font = .systemFont(ofSize: NSFont.systemFontSize, weight: .semibold)
        return label
    }

    func button(_ title: String, named name: String, _ run: @escaping () -> Void) -> NSButton {
        let action = keep(SettingsAction { _ in run() })
        let button = NSButton(title: title, target: action, action: #selector(SettingsAction.fire(_:)))
        register(button, as: name)
        return button
    }

    func row(_ views: [NSView]) -> NSStackView {
        let row = NSStackView(views: views)
        row.orientation = .horizontal
        row.spacing = 8
        return row
    }

    func credentialViews() -> [NSView] {
        var views: [NSView] = [heading("Personal API keys"), note("Save directly to the macOS Keychain. Each key is separate from your editor settings.")]
        for (id, name) in [("anthropic", "Anthropic"), ("openai", "OpenAI")] {
            let field = NSSecureTextField()
            field.placeholderString = name + " API key"
            field.setAccessibilityLabel(name + " API key")
            field.widthAnchor.constraint(equalToConstant: 245).isActive = true
            register(field, as: "ai.key." + id)
            let status = note("")
            let save = button("Save to Keychain", named: "ai.save." + id) {
                let key = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
                guard !key.isEmpty, field.isEnabled else { status.stringValue = "Enter an API key first."; return }
                field.stringValue = ""
                field.isEnabled = false
                status.stringValue = "Saving…"
                let helper = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/drift-chat")
                do {
                    try ChatExchange().start(helper: helper, root: "/", draft: ["save_key": id, "key": key]) { result in
                        field.isEnabled = true
                        status.stringValue = result["stored"] as? Bool == true
                            ? name + " key saved." : "Couldn’t save the key. Check the key and Keychain access."
                    }
                } catch {
                    field.isEnabled = true
                    status.stringValue = "Couldn’t start the chat helper."
                }
            }
            views += [row([field, save]), status]
        }
        return views
    }

    // MARK: The form

    /// A control for each of `fields`, each under its name and over a
    /// line saying what it does.
    func form(_ fields: [SettingsField]) -> NSView {
        let grid = NSGridView(numberOfColumns: 2, rows: 0)
        grid.rowSpacing = 6
        grid.columnSpacing = 12
        grid.column(at: 0).xPlacement = .trailing
        grid.rowAlignment = .firstBaseline
        for field in fields {
            let control = control(for: field)
            if case .toggle = field.kind {
                grid.addRow(with: [NSGridCell.emptyContentView, control])
            } else {
                grid.addRow(with: [NSTextField(labelWithString: field.title + ":"), control])
            }
            let help = grid.addRow(with: [NSGridCell.emptyContentView, note(field.help)])
            help.bottomPadding = 8
        }
        return grid
    }

    private func control(for field: SettingsField) -> NSView {
        let name = field.setting
        let value = value(of: name)
        switch field.kind {
        case .toggle:
            let action = keep(SettingsAction { [weak self] sender in
                guard let box = sender as? NSButton else { return }
                self?.change(name, to: .boolean(box.state == .on), in: .config)
            })
            let box = NSButton(checkboxWithTitle: field.title, target: action, action: #selector(SettingsAction.fire(_:)))
            box.state = value == .boolean(true) ? .on : .off
            register(box, as: name)
            return box

        case let .number(min, max, step, whole):
            let number: Double = switch value {
            case let .integer(number): Double(number)
            case let .float(number): number
            default: min
            }
            let text = NSTextField(string: Self.written(number))
            text.alignment = .right
            text.widthAnchor.constraint(equalToConstant: 76).isActive = true
            let stepper = NSStepper()
            stepper.minValue = min
            stepper.maxValue = max
            stepper.increment = step
            stepper.doubleValue = number
            stepper.valueWraps = false
            func take(_ asked: Double) {
                var asked = Swift.min(Swift.max(asked, min), max)
                if whole { asked = asked.rounded() }
                // To the step's own precision, so 0.9 + 0.01 is 0.91.
                asked = (asked * 1000).rounded() / 1000
                text.stringValue = Self.written(asked)
                stepper.doubleValue = asked
                change(name, to: asked == asked.rounded() ? .integer(Int64(asked)) : .float(asked), in: .config)
            }
            let typed = keep(SettingsAction { [weak text] _ in
                guard let text else { return }
                take(Double(text.stringValue.trimmingCharacters(in: .whitespaces)) ?? number)
            })
            text.target = typed
            text.action = #selector(SettingsAction.fire(_:))
            let stepped = keep(SettingsAction { [weak stepper] _ in
                guard let stepper else { return }
                take(stepper.doubleValue)
            })
            stepper.target = stepped
            stepper.action = #selector(SettingsAction.fire(_:))
            register(text, as: name)
            register(stepper, as: name + ".stepper")
            return row([text, stepper])

        case let .choice(choices):
            return popup(name, choices.map { ($0.value, $0.title) }, value: value)

        case .font:
            var families = Self.monospacedFamilies.map { ($0, $0) }
            families.insert(("", "System Monospaced"), at: 0)
            return popup(name, families, value: value)

        case .theme:
            return popup(name, Themes.all(in: context.location).map { ($0.name, $0.name) }, value: value, missing: " (not found)")

        case .color:
            let well = NSColorWell()
            if #available(macOS 13.0, *) { well.colorWellStyle = .minimal }
            well.widthAnchor.constraint(equalToConstant: 44).isActive = true
            well.heightAnchor.constraint(equalToConstant: 24).isActive = true
            var set = false
            if case let .string(text) = value, let color = RGBColor(hex: text) {
                well.color = NSColor(color)
                set = true
            } else {
                well.color = .separatorColor
            }
            let picked = keep(SettingsAction { [weak self] sender in
                guard let well = sender as? NSColorWell, let hex = well.color.hexText else { return }
                self?.change(name, to: .string(hex), in: .config)
            })
            well.target = picked
            well.action = #selector(SettingsAction.fire(_:))
            register(well, as: name)
            let automatic = button("Automatic", named: name + ".automatic") { [weak self] in self?.set(name, to: nil) }
            automatic.isEnabled = set
            return row([well, automatic, NSTextField(labelWithString: set ? "" : "Follows the theme")])
        }
    }

    /// A pop-up of `items`, each what the file says and what is shown,
    /// on the one `value` is. A value that is none of them is listed
    /// too, so that opening the window changes nothing.
    private func popup(_ name: String, _ items: [(value: String, title: String)], value: TOMLValue, missing: String = "") -> NSPopUpButton {
        var items = items
        var current = ""
        switch value {
        case let .string(text): current = text
        case let .array(values):
            // A list of fonts: the first is the one that is asked for.
            if case let .string(first)? = values.first { current = first }
        default: break
        }
        if !items.contains(where: { $0.value == current }) { items.append((current, current + missing)) }
        let popup = NSPopUpButton()
        for item in items {
            popup.addItem(withTitle: item.title)
            popup.lastItem?.representedObject = item.value
        }
        popup.selectItem(at: items.firstIndex { $0.value == current } ?? 0)
        let action = keep(SettingsAction { [weak self] sender in
            guard let chosen = (sender as? NSPopUpButton)?.selectedItem?.representedObject as? String else { return }
            self?.change(name, to: .string(chosen), in: .config)
        })
        popup.target = action
        popup.action = #selector(SettingsAction.fire(_:))
        register(popup, as: name)
        return popup
    }

    private static func written(_ number: Double) -> String {
        number == number.rounded() ? String(Int(number)) : String(number)
    }

    /// The families of fonts whose characters are all one width.
    static let monospacedFamilies: [String] = {
        let manager = NSFontManager.shared
        return manager.availableFontFamilies.filter { family in
            guard !family.hasPrefix(".") else { return false }
            return manager.font(withFamily: family, traits: [], weight: 5, size: 12)?.isFixedPitch ?? false
        }
    }()

    // MARK: General

    func generalViews() -> [NSView] {
        let location = context.location
        let folder = NSTextField(labelWithString: location.directory.path)
        folder.isSelectable = true
        folder.lineBreakMode = .byTruncatingMiddle
        folder.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
        folder.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        folder.widthAnchor.constraint(lessThanOrEqualToConstant: 640).isActive = true
        register(folder, as: "general.folder")
        func open(_ file: SettingsFile, _ title: String, _ name: String) -> NSButton {
            button(title, named: name) { [weak self] in
                guard let self else { return }
                onOpenFile?(file.url(in: context.location))
            }
        }
        let reveal = button("Show in Finder", named: "general.reveal") {
            NSWorkspace.shared.activateFileViewerSelecting([location.directory])
        }
        let applying = [
            heading("Applying"),
            note(
                "A change made here waits until you press Apply, and Revert forgets what is waiting. "
                    + "Restore Defaults puts the category in front back to what drift comes with, and waits for Apply too."
            ),
        ]
        guard location.database == nil else {
            let kept = note(
                "In drift's settings database, beside what drift comes with: every window, and every drift that is "
                    + "running, takes in a change within a second of its being made, and Restore Defaults takes yours away. "
                    + "A config.toml, keys.toml, theme.toml, or a theme's file in themes/, put in the folder below, is taken "
                    + "into the database and renamed .imported. drift ctl config.export writes out what you have set, and "
                    + "drift ctl config.load takes it in, on this Mac or another."
            )
            register(kept, as: "general.kept")
            return [heading("Where your settings are kept"), kept, heading("The folder files are taken in from"), folder, row([reveal])]
                + applying
        }
        return [
            heading("Where the settings are kept"),
            folder,
            note(
                "Everything this window sets is written to the files in that folder: config.toml, keys.toml, and "
                    + "theme.toml. They can still be edited by hand: drift reads a file again the moment it is saved, "
                    + "and this window leaves what it does not change as it is written."
            ),
            row([
                reveal,
                open(.config, "Open config.toml", "general.open_config"),
                open(.keys, "Open keys.toml", "general.open_keys"),
                open(.theme, "Open theme.toml", "general.open_theme"),
            ]),
        ] + applying
    }

    // MARK: Syntax colors

    /// The theme's colors for the mode the app is showing, as they
    /// would be with what is waiting applied.
    private var shownColors: ThemeColors {
        let dark = NSApp.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        let settings = settings
        return Themes.named(dark ? settings.themeDark : settings.themeLight, in: context.location)
            ?? Themes.builtIn.first?.colors ?? ThemeColors.plain
    }

    func syntaxViews() -> [NSView] {
        let overrides = ThemeOverrides(file: document(.theme))
        let colors = shownColors
        let grid = NSGridView(numberOfColumns: 4, rows: 0)
        grid.rowSpacing = 6
        grid.columnSpacing = 14
        grid.rowAlignment = .none
        grid.column(at: 0).xPlacement = .trailing
        for role in SyntaxRole.allCases {
            let name = role.rawValue
            let well = NSColorWell()
            if #available(macOS 13.0, *) { well.colorWellStyle = .minimal }
            well.widthAnchor.constraint(equalToConstant: 44).isActive = true
            well.heightAnchor.constraint(equalToConstant: 22).isActive = true
            well.color = NSColor(colors.color(for: role, overrides: overrides))
            let picked = keep(SettingsAction { [weak self] sender in
                guard let well = sender as? NSColorWell, let hex = well.color.hexText else { return }
                self?.change("syntax.\(name)", to: .string(hex), in: .theme)
                (self?.control("syntax.\(name).reset") as? NSButton)?.isEnabled = true
            })
            well.target = picked
            well.action = #selector(SettingsAction.fire(_:))
            register(well, as: "syntax.\(name)")

            let slanted = keep(SettingsAction { [weak self] sender in
                guard let box = sender as? NSButton else { return }
                self?.change("italic.\(name)", to: .boolean(box.state == .on), in: .theme)
                (self?.control("syntax.\(name).reset") as? NSButton)?.isEnabled = true
            })
            let italic = NSButton(checkboxWithTitle: "Italic", target: slanted, action: #selector(SettingsAction.fire(_:)))
            italic.state = overrides.isItalic(role) ? .on : .off
            register(italic, as: "italic.\(name)")

            let reset = button("Reset", named: "syntax.\(name).reset") { [weak self] in
                guard let self else { return }
                change("syntax.\(name)", to: nil, in: .theme)
                change("italic.\(name)", to: nil, in: .theme)
                rebuildPane()
            }
            reset.controlSize = .small
            reset.isEnabled = overrides.syntax[role] != nil || overrides.italic[role] != nil

            let title = NSTextField(labelWithString: name.prefix(1).uppercased() + name.dropFirst())
            let cells = grid.addRow(with: [title, well, italic, reset])
            cells.yPlacement = .center
        }
        return [
            note(
                "Each kind of source text takes a color of the theme. A color chosen here stays that color when the "
                    + "theme changes; Reset gives the role back to the theme. The colors shown are for the theme in use now."
            ),
            grid,
        ]
    }

    // MARK: Languages, extensions, updates

    /// How wide a server's command, and what is said of how it stands,
    /// are in the Languages category.
    private static let serverColumn: CGFloat = 260

    func languagesViews() -> [NSView] {
        let servers = SettingsEntriesView(
            owner: self, file: .config, prefix: "servers.", defaults: [],
            nameHint: "pyright.settings.python.analysis.typeCheckingMode", valueHint: "\"strict\""
        )
        entryViews["servers"] = servers
        return [
            heading("Servers by language"),
            note(
                "The servers each language's pack names, the first tried first. drift starts the first it finds in the "
                    + "project or on your shell's search path. When none is found and drift ships with the first, drift gets "
                    + "it, once, into ~/Library/Application Support/drift/servers. A command typed here is how drift starts "
                    + "that server instead; emptied, the pack's own is used."
            ),
            serverGrid(),
            heading("Servers' settings"),
            note(
                "A server is named as its language's pack names it (Project > Show Language Servers lists the ones "
                    + "running). name.command is how it is started, as a list: [\"clangd\", \"--background-index\"]. "
                    + "Anything under name.settings is the server's own to read. A value is written as a config file "
                    + "writes one: words in quotes, a number, true or false, or a list."
            ),
            servers,
        ]
    }

    /// A row for each server the packs name: its language, its name,
    /// the command it is started with, which can be typed over, and
    /// under it how it stands. Three columns, so that a row fits the
    /// pane.
    private func serverGrid() -> NSView {
        let grid = NSGridView(numberOfColumns: 3, rows: 0)
        grid.rowSpacing = 10
        grid.columnSpacing = 10
        grid.rowAlignment = .firstBaseline
        let gets = value(of: "languages.get_servers") != .boolean(false)
        guard !context.servers.isEmpty else {
            return note("drift could not list the servers: its engine has not started.")
        }
        var language = ""
        for server in context.servers {
            let title = NSTextField(labelWithString: server.language == language ? "" : server.title)
            title.font = .systemFont(ofSize: NSFont.systemFontSize, weight: .medium)
            language = server.language
            let name = NSTextField(labelWithString: server.name)
            let setting = "servers.\(server.name).command"
            let written: String = switch value(of: setting) {
            case let .array(words): LanguageServers.Known.written(words.compactMap { if case let .string(word) = $0 { word } else { nil } })
            default: LanguageServers.Known.written(server.command)
            }
            let command = NSTextField(string: written)
            command.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
            command.placeholderString = LanguageServers.Known.written(server.command)
            command.widthAnchor.constraint(equalToConstant: Self.serverColumn).isActive = true
            let typed = keep(SettingsAction { [weak self, weak command] _ in
                guard let self, let command else { return }
                let words = LanguageServers.Known.words(command.stringValue)
                change(setting, to: words.isEmpty ? nil : .array(words.map { .string($0) }), in: .config)
            })
            command.target = typed
            command.action = #selector(SettingsAction.fire(_:))
            command.cell?.sendsActionOnEndEditing = true
            register(command, as: setting)
            let standing = NSTextField(wrappingLabelWithString: server.standing(bin: context.serverBin, gets: gets))
            standing.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
            standing.textColor = .secondaryLabelColor
            standing.preferredMaxLayoutWidth = Self.serverColumn
            standing.isSelectable = true
            let both = TopBaselineStack(views: [command, standing])
            both.orientation = .vertical
            both.alignment = .leading
            both.spacing = 3
            grid.addRow(with: [title, name, both])
        }
        return grid
    }

    func extensionsViews() -> [NSView] {
        // What each feature declares, each at its own value until the
        // file gives it another.
        var declared: [(name: String, value: TOMLValue)] = []
        for program in context.features.sorted(by: { $0.id < $1.id }) {
            for (key, value) in program.settings.sorted(by: { $0.key < $1.key }) {
                declared.append(("\(program.id).\(key)", value))
            }
        }
        let features = SettingsEntriesView(
            owner: self, file: .config, prefix: "features.", defaults: declared, nameHint: "todo.item", valueHint: "\"Task\""
        )
        entryViews["features"] = features
        return [
            heading("Features' settings"),
            note(
                "A feature's settings are named by its id and the setting: todo.item. What a feature declares is "
                    + "listed at its own value until you give it another; a value must be the kind of thing the feature's own is."
            ),
            features,
        ]
    }

    func updatesViews() -> [NSView] {
        let version = NSTextField(labelWithString: context.version.isEmpty ? "This drift was not built as a release." : "This is drift \(context.version).")
        register(version, as: "updates.version")
        return [
            version,
            button("Check for Updates Now", named: "updates.check_now") { [weak self] in self?.onCheckForUpdates?() },
            note("Checking now asks whether or not drift checks by itself."),
        ]
    }

    // MARK: Project

    /// The folders of the window in front, on the one whose settings
    /// are shown; choosing another shows its.
    /// The Flow category, under its settings: each folder's own rules
    /// are in its Flow Console.
    func flowViews() -> [NSView] {
        var views: [NSView] = [
            heading("Each folder's own"),
            note(
                "What Flow looks for in a folder, what the folder requires of its paths, what has been said of them, "
                    + "and how far a look goes are in the folder's Flow Console, kept in its .drift/flow.toml."
            ),
        ]
        guard let folder = projectFolder else {
            let none = note("No folder is open in the window in front. Open a folder, and its Flow Console is here.")
            register(none, as: "flow.none")
            return views + [none]
        }
        views += [
            folderChooser(named: "flow.folder"),
            row([
                button("Open Flow Console", named: "flow.console") { [weak self] in self?.onOpenFlowConsole?(folder, .overview) },
                button("Sources & Sinks", named: "flow.console.rules") { [weak self] in self?.onOpenFlowConsole?(folder, .rules) },
                button("Requirements", named: "flow.console.requirements") { [weak self] in
                    self?.onOpenFlowConsole?(folder, .requirements)
                },
            ]),
        ]
        return views
    }

    func folderChooser(named name: String) -> NSView {
        let chooser = NSPopUpButton()
        for path in context.folders {
            chooser.addItem(withTitle: (path as NSString).abbreviatingWithTildeInPath)
            chooser.lastItem?.representedObject = path
        }
        chooser.selectItem(at: projectFolder.flatMap(context.folders.firstIndex(of:)) ?? 0)
        let chose = keep(SettingsAction { [weak self] sender in
            guard let path = (sender as? NSPopUpButton)?.selectedItem?.representedObject as? String else { return }
            self?.selectProject(path)
        })
        chooser.target = chose
        chooser.action = #selector(SettingsAction.fire(_:))
        // A long path is cut in its middle, not left to widen the window.
        (chooser.cell as? NSPopUpButtonCell)?.lineBreakMode = .byTruncatingMiddle
        chooser.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        chooser.widthAnchor.constraint(lessThanOrEqualToConstant: 560).isActive = true
        register(chooser, as: name)
        return row([NSTextField(labelWithString: "Folder:"), chooser])
    }

    func projectViews() -> [NSView] {
        guard let folder = projectFolder else {
            let none = note("No folder is open in the window in front. Open a folder, and its own settings are here.")
            register(none, as: "project.none")
            return [none]
        }
        var views: [NSView] = [folderChooser(named: "project.folder")]

        // Language servers: .drift/servers.toml.
        let servers = SettingsEntriesView(
            owner: self, file: .projectServers(folder: folder), prefix: "servers.", defaults: [],
            nameHint: "pyright.settings.python.venvPath", valueHint: "\".venv\""
        )
        entryViews["project.servers"] = servers
        views += [
            heading("Language servers in this folder"),
            note(
                "Kept in the folder's .drift/servers.toml, and laid over your own settings for the servers of this "
                    + "folder, a setting at a time. A folder cannot say how a server is started: a command here is ignored."
            ),
            servers,
        ]

        // Flow: the folder's Flow Console.
        let drift = URL(fileURLWithPath: folder, isDirectory: true).appendingPathComponent(".drift", isDirectory: true)
        views += [
            heading("Flow in this folder"),
            note(
                "What Flow looks for in this folder, what it requires of its paths, what has been said of them, and how far "
                    + "a look goes are in the folder's Flow Console (Flow > Flow Console), kept in its .drift/flow.toml."
            ),
            row([
                button("Open Flow Console", named: "project.flow_console") { [weak self] in
                    self?.onOpenFlowConsole?(folder, .overview)
                },
                button("Open flow.toml", named: "project.open_flow") { [weak self] in
                    self?.onOpenFile?(drift.appendingPathComponent("flow.toml"))
                },
                button("Open flow-reviews.toml", named: "project.open_reviews") { [weak self] in
                    self?.onOpenFile?(drift.appendingPathComponent("flow-reviews.toml"))
                },
                button("Open servers.toml", named: "project.open_servers") { [weak self] in
                    self?.onOpenFile?(drift.appendingPathComponent("servers.toml"))
                },
            ]),
        ]
        return views
    }
}

extension NSColor {
    /// The color as a config file writes one, `#rrggbb`, if it can be
    /// said in red, green, and blue.
    var hexText: String? {
        guard let color = usingColorSpace(.sRGB) else { return nil }
        func channel(_ value: CGFloat) -> Int { Int((min(max(value, 0), 1) * 255).rounded()) }
        return String(format: "#%02x%02x%02x", channel(color.redComponent), channel(color.greenComponent), channel(color.blueComponent))
    }
}

/// A vertical stack whose first baseline is its first view's: in a
/// grid row lined up by baselines, the labels beside it line up with
/// the top line of it.
private final class TopBaselineStack: NSStackView {
    override var firstBaselineOffsetFromTop: CGFloat {
        // The first view is at the top: the stack has no insets.
        arrangedSubviews.first?.firstBaselineOffsetFromTop ?? 0
    }
}
